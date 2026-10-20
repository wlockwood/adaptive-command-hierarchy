use crate::*;
#[derive(Default)]
pub struct PlatoonController {
    reports: Vec<SquadReport>,
    occupation: std::collections::BTreeMap<MissionKey, bool>,
}
impl PlatoonController {
    pub fn consume_reports(&mut self, reports: &[SquadReport]) {
        self.reports = reports.to_vec();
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
        if r.progress >= 1.0 && !r.status.terminal() && (s.tick <= order.deadline || protection) {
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
        r
    }
    pub fn assignment(
        &self,
        order: &MissionOrder,
        squad: SquadId,
        units: Vec<UnitId>,
    ) -> SquadAssignment {
        SquadAssignment {
            units,
            key: order.key(),
            squad,
            revision: order.revision,
            kind: order.kind,
            anchor: Point2::new(
                order.region.center.x,
                order.region.center.z + (squad.0.saturating_sub(1)) as f32 * 40.0,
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
