use crate::*;
#[derive(Default)]
pub struct PlatoonController {
    reports: Vec<SquadReport>,
    occupation: std::collections::BTreeMap<MissionKey, bool>,
    evidence: EvidenceBook,
}
impl PlatoonController {
    pub fn consume_reports(&mut self, reports: &[SquadReport]) {
        self.reports = reports.to_vec();
    }
    /// Ingest trusted witnessed destructions from the adapter. Runtime callers
    /// control whether this opt-in evidence path is enabled.
    pub fn consume_destructions(
        &mut self,
        events: &[WitnessedDestruction],
        snapshot: &ActorSnapshot,
    ) {
        self.evidence.ingest(events, snapshot);
    }
    pub fn report(
        &mut self,
        order: &MissionOrder,
        s: &ActorSnapshot,
        assigned: &[UnitId],
    ) -> MissionReport {
        let own: Vec<_> = assigned
            .iter()
            .filter_map(|id| s.own(*id))
            .filter(|u| u.active)
            .collect();
        let mut r = MissionReport::status(order.key(), MissionStatus::Active);
        r.feasibility = Feasibility::Feasible;
        let hp: f32 = own.iter().map(|u| u.health).sum();
        let max: f32 = own.iter().map(|u| u.max_health).sum();
        let protection = matches!(order.success, SuccessCondition::ProtectUntil { .. });
        if own.is_empty() && !protection {
            r.status = MissionStatus::Failed;
            r.feasibility = Feasibility::Infeasible;
            r.blocker = Some(Blocker::InsufficientForce);
            r.terminal_reason = Some(TerminalReason::LostForce);
        } else if !own.is_empty()
            && own.iter().all(|u| u.range <= 0.0)
            && s.current_contacts().next().is_some()
        {
            r.status = MissionStatus::Blocked;
            r.feasibility = Feasibility::Infeasible;
            r.blocker = Some(Blocker::NoCapability);
        } else if matches!(order.kind, MissionKind::Hold | MissionKind::Defend)
            && (max == 0.0 || hp / max < 0.40)
            && s.current_contacts().count() >= own.len()
        {
            r.status = MissionStatus::AtRisk;
            r.kind = ReportKind::Recommendation;
            r.feasibility = Feasibility::AtRisk;
            r.blocker = Some(Blocker::InsufficientForce);
            r.recommended = (order.kind != MissionKind::Defend).then_some(MissionKind::Withdraw);
        } else if s.current_contacts().any(|c| c.identity.is_none()) {
            r.feasibility = Feasibility::Unknown;
        }
        if r.blocker.is_none() {
            r.blocker = self
                .reports
                .iter()
                .filter(|r| r.assignment == order.key())
                .find_map(|r| r.blocker);
        }
        r.progress = match &order.success {
            SuccessCondition::ProtectUntil { target, tick } => {
                if s.own(*target).is_none_or(|u| !u.active || u.health <= 0.0) {
                    r.status = MissionStatus::Failed;
                    r.feasibility = Feasibility::Infeasible;
                    r.terminal_reason = Some(TerminalReason::TargetLost);
                    0.0
                } else {
                    (s.tick.0.saturating_sub(order.issued.0) as f32
                        / tick.0.saturating_sub(order.issued.0).max(1) as f32)
                        .min(1.0)
                }
            }
            SuccessCondition::Reach { region } => {
                own.iter().filter(|u| region.contains(u.position)).count() as f32
                    / own.len().max(1) as f32
            }
            SuccessCondition::SettleFormation { .. } => {
                let settlement=crate::brains::refuge_formation::inspect(order,s,assigned);
                if settlement.settled {1.} else {(settlement.at_station as f32/settlement.named.max(1) as f32).min(0.99)}
            }
            SuccessCondition::OccupyUntil { tick, region } => {
                let controlled = own.iter().any(|u| region.contains(u.position))
                    && !s.current_contacts().any(|e| region.contains(e.position));
                let continuous = self
                    .occupation
                    .entry(order.key())
                    .or_insert(s.tick <= order.issued);
                *continuous &= controlled;
                if *continuous {
                    (s.tick.0.saturating_sub(order.issued.0) as f32
                        / tick.0.saturating_sub(order.issued.0).max(1) as f32)
                        .min(1.0)
                } else {
                    0.0
                }
            }
            SuccessCondition::Destroy { .. } | SuccessCondition::Attrition { .. } => {
                // A missing contact is not evidence of death. This POC has
                // no legal enemy death notification, so keep the uncertainty.
                r.feasibility = Feasibility::Unknown;
                0.0
            }
        };
        let completion_in_time=if matches!(order.success,SuccessCondition::SettleFormation {..}) {
            s.tick<order.deadline && s.tick<order.expires
        }else {s.tick<=order.deadline || protection};
        if r.progress >= 1.0 && !r.status.terminal() && completion_in_time {
            r.status = MissionStatus::Completed;
            r.terminal_reason = Some(TerminalReason::ObjectiveMet);
        } else if !r.status.terminal() && s.tick >= order.deadline {
            r.status = MissionStatus::Failed;
            r.terminal_reason = Some(
                if matches!(
                    order.success,
                    SuccessCondition::Destroy { .. } | SuccessCondition::Attrition { .. }
                ) {
                    TerminalReason::EvidenceUnavailable
                } else {
                    TerminalReason::DeadlineExceeded
                },
            );
        }
        if let Some(progress) = self.evidence_progress(order, s) {
            r.basis = Basis::Rule;
            r.status = MissionStatus::Completed;
            r.kind = ReportKind::Status;
            r.feasibility = Feasibility::Feasible;
            r.progress = progress;
            r.blocker = None;
            r.recommended = None;
            r.terminal_reason = Some(TerminalReason::ObjectiveMet);
        }
        r
    }

    fn evidence_progress(&self, order: &MissionOrder, snapshot: &ActorSnapshot) -> Option<f32> {
        let in_window = |event: &&WitnessedDestruction| {
            event.tick <= snapshot.tick
                && order.issued <= event.tick
                && event.tick <= order.deadline.min(order.expires)
        };
        match &order.success {
            SuccessCondition::Destroy { target } => self
                .evidence
                .iter()
                .filter(in_window)
                .any(|event| event.victim == *target)
                .then_some(1.0),
            SuccessCondition::Attrition {
                region,
                min_enemy_losses,
            } => {
                let count = self
                    .evidence
                    .iter()
                    .filter(in_window)
                    .filter(|event| {
                        event.role == UnitRole::Combat
                            && event.pre_step_position.is_some_and(|p| region.contains(p))
                    })
                    .count();
                (*min_enemy_losses > 0 && count >= *min_enemy_losses as usize).then_some(1.0)
            }
            _ => None,
        }
    }
    /// Largest distance the defense anchor may leave the protected asset to
    /// reach an interception or firing position. This is the "do not chase"
    /// bound; squad spacing is added on top of it.
    pub const ASSET_LEASH: f32 = 256.0;
    /// Distance between neighboring squads' anchors (the historical spacing).
    pub const SQUAD_SPACING: f32 = 40.0;
    /// Spacing steps before squad numbers wrap, bounding the offset from the
    /// asset at `MAX_SPACING_STEPS * SQUAD_SPACING`.
    pub const MAX_SPACING_STEPS: u64 = 4;
    /// Asset leash plus bounded squad spacing and a two-column slot margin.
    pub const EXECUTION_LEASH: f32 =
        Self::ASSET_LEASH + Self::MAX_SPACING_STEPS as f32 * Self::SQUAD_SPACING + 64.0;
    /// A contact threatens the asset when it is within its identified weapon
    /// range plus this closing margin.
    const THREAT_MARGIN: f32 = 64.0;
    /// Current contacts older than this are not used for positioning.
    const MAX_CONTACT_AGE: f32 = 2.0;
    /// Intercept anchors snap to this grid so a moving contact does not
    /// re-issue the anchor (and reset the formation) on every tick.
    const ANCHOR_GRID: f32 = 32.0;
    /// Fraction of the shortest member range the squad stands from the threat.
    const STANDOFF: f32 = 0.65;

    /// Apply protection bounds after formation selection too: aggressive
    /// selectors must not chase beyond the observed asset's defense envelope.
    pub(crate) fn bound_defense_commands(
        &self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        let SuccessCondition::ProtectUntil { target, .. } = order.success else {
            return commands;
        };
        if order.kind != MissionKind::Defend
            || order.target != Some(target)
            || snapshot.tick < order.issued
            || snapshot.tick >= order.deadline.min(order.expires)
        {
            return commands;
        }
        let Some(asset) = snapshot.own(target).filter(|u| u.active && u.health > 0.0) else {
            return commands;
        };
        commands
            .into_iter()
            .map(|mut proposal| {
                if let CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } = &mut proposal.command
                {
                    if asset.position.distance(*goal) <= Self::EXECUTION_LEASH
                        && order.region.contains(*goal)
                        && goal.clamp(snapshot.map_size) == *goal
                    {
                        return proposal;
                    }
                    let candidate = asset.position.toward(
                        *goal,
                        asset.position.distance(*goal).min(Self::EXECUTION_LEASH),
                    );
                    let at = order
                        .region
                        .constrain(candidate.clamp(snapshot.map_size))
                        .clamp(snapshot.map_size);
                    if order.region.contains(at)
                        && at.distance(asset.position) <= Self::EXECUTION_LEASH + 0.01
                    {
                        *goal = at;
                    } else {
                        // An impossible region/asset intersection grants no chase.
                        proposal.command = CoreCommand::CancelOrders { unit: *unit };
                    }
                }
                proposal
            })
            .collect()
    }

    /// Assignment for a squad using only the legal actor snapshot.
    ///
    /// An active Defend/ProtectUntil mission anchors on the exact live own
    /// protected asset (ProtectUntil target, which must equal `order.target`),
    /// offset by bounded squad spacing. If an identified, current, combat
    /// contact can reach the asset, the anchor steps from the asset toward the
    /// nearest such contact to a firing position for the squad's shortest
    /// live member range, never farther than `ASSET_LEASH` and never farther
    /// than the contact itself. Unidentified, remembered, ghost, stale,
    /// non-combat, or own-id contacts are ignored. The result is kept inside
    /// the mission region and the map; if no such point exists the historical
    /// anchor is used. A missing/dead/inactive asset yields the historical
    /// assignment (and no target when the order contradicts itself), never a
    /// different asset. Every other mission, and Defend outside its window,
    /// returns exactly `assignment`.
    pub fn assignment_observed(
        &self,
        order: &MissionOrder,
        squad: SquadId,
        units: Vec<UnitId>,
        snapshot: &ActorSnapshot,
    ) -> SquadAssignment {
        let mut assignment = self.assignment(order, squad, units);
        let SuccessCondition::ProtectUntil { target, .. } = order.success else {
            return assignment;
        };
        if order.kind != MissionKind::Defend
            || snapshot.tick < order.issued
            || snapshot.tick >= order.deadline.min(order.expires)
        {
            return assignment;
        }
        if order.target != Some(target) {
            assignment.target = None;
            return assignment;
        }
        let Some(asset) = snapshot
            .own(target)
            .filter(|u| u.active && u.health > 0.0 && u.position.finite())
        else {
            return assignment;
        };
        let asset_at = asset.position;
        let reach = assignment
            .units
            .iter()
            .filter_map(|id| snapshot.own(*id))
            .filter(|u| u.active && u.health > 0.0 && u.range > 0.0)
            .map(|u| u.range)
            .fold(f32::INFINITY, f32::min);
        let threat = snapshot
            .current_contacts()
            .filter(|c| {
                c.age_seconds <= Self::MAX_CONTACT_AGE
                    && c.position.finite()
                    && snapshot.own(c.id).is_none()
            })
            .filter_map(|c| Some((c, snapshot.profile_for_contact(c)?)))
            .filter(|(c, p)| {
                p.role == UnitRole::Combat
                    && c.position.distance(asset_at) <= p.range + Self::THREAT_MARGIN
            })
            .map(|(c, _)| c)
            .min_by(|a, b| {
                a.position
                    .distance(asset_at)
                    .total_cmp(&b.position.distance(asset_at))
                    .then_with(|| a.id.cmp(&b.id))
            });
        let mut point = asset_at;
        if let Some(contact) = threat
            && reach.is_finite()
        {
            let gap = contact.position.distance(asset_at);
            let step = (gap - reach * Self::STANDOFF).clamp(0.0, Self::ASSET_LEASH);
            if step > 0.0 {
                let p = asset_at.toward(contact.position, step);
                let snapped = Point2::new(
                    (p.x / Self::ANCHOR_GRID).round() * Self::ANCHOR_GRID,
                    (p.z / Self::ANCHOR_GRID).round() * Self::ANCHOR_GRID,
                );
                point = asset_at.toward(snapped, asset_at.distance(snapped).min(Self::ASSET_LEASH));
            }
        }
        let spacing = (squad.0.saturating_sub(1) % (Self::MAX_SPACING_STEPS + 1)) as f32
            * Self::SQUAD_SPACING;
        let anchor = Point2::new(point.x, point.z + spacing);
        let in_map = |p: Point2| {
            p.finite()
                && p.x >= 0.0
                && p.z >= 0.0
                && p.x <= snapshot.map_size.x
                && p.z <= snapshot.map_size.z
        };
        let legal = |p: Point2| order.region.contains(p) && in_map(p);
        // Map first, then region; re-clamp to the map once more because
        // pulling in to the region can leave a point just outside it.
        let clamp_map = |p: Point2| p.clamp(snapshot.map_size);
        let anchor = clamp_map(order.region.constrain(clamp_map(anchor)));
        if legal(anchor) {
            assignment.anchor = anchor;
        }
        assignment
    }
    pub fn assignment(
        &self,
        order: &MissionOrder,
        squad: SquadId,
        units: Vec<UnitId>,
    ) -> SquadAssignment {
        let anchor_region = if order.kind == MissionKind::Hold {
            match order.success {
                SuccessCondition::OccupyUntil { region, .. } => region,
                _ => order.region,
            }
        } else {
            order.region
        };
        SquadAssignment {
            units,
            key: order.key(),
            squad,
            revision: order.revision,
            kind: order.kind,
            anchor: Point2::new(
                anchor_region.center.x,
                anchor_region.center.z + (squad.0.saturating_sub(1)) as f32 * 40.0,
            ),
            region: order.region,
            rally: order.rally,
            target: order.target,
            deadline: order.deadline,
            expires: order.expires,
            may_retreat: order
                .deviations
                .contains(&PermittedDeviation::EmergencyRetreat),
            preset_revision: 1,
        }
    }
}
