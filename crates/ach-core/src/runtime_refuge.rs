//! Parent destination permission and actual native reset barrier for Withdraw.
use super::*;
use crate::team::refuge_destination::*;

pub(super) struct RefugeReset {
    token: OwnershipToken,
    deadline: Tick,
    sent: bool,
    cancel: bool,
    fire_clear: bool,
    failed: bool,
    cleanup: bool,
    closed: bool,
}
pub(super) struct RefugeAuthorityLifetime {
    order: MissionOrder,
    bindings: Vec<(UnitId, OwnershipToken)>,
    closed: bool,
    support: Option<RefugeSupportBinding>,
    escapes:crate::brains::refuge_formation::RefugeEscapeLedger,
    navigation:crate::brains::refuge_formation::RefugeNavigationLedger,
}
pub(super) struct RefugeSupportBinding {
    unit: UnitId,
    definition: String,
    position: Point2,
    radius: f32,
    range: f32,
    footprint: crate::static_footprint::StaticFootprint,
    occupancy:Option<OwnStaticOccupancy>,
}
impl RefugeSupportBinding {
    fn valid(&self, s: &ActorSnapshot) -> bool {
        s.own(self.unit).is_some_and(|u| {
            u.active
                && u.health > 0.
                && u.role == UnitRole::Structure
                && u.speed == 0.
                && u.definition == self.definition
                && u.position == self.position
        }) && self.occupancy.as_ref().is_none_or(|f|s.own_static_occupancy.get(&self.unit)==Some(f) && f.valid_for(s,self.unit))
            && s.profiles.get(&self.definition).is_some_and(|p| {
            p.name == self.definition
                && p.role == UnitRole::Structure
                && p.combat.radius == self.radius
                && p.range == self.range
                && p.combat.static_footprint == Some(self.footprint)
        })
    }
}

impl HierarchyBot {
    pub(crate) fn enable_named_rescue_subordinate(&mut self) -> Result<(), CoreError> {
        if self.binding.is_none()
            || self
                .book
                .active()
                .is_none_or(|o| o.kind != MissionKind::Withdraw)
        {
            return Err(CoreError::AuthorityViolation);
        }
        self.rescue_post_transfer = true;
        Ok(())
    }
    /// Explicit parent delegation. `automatic` permits Operations to select
    /// fresh assessed owned support; false requires a separate exact permission.
    pub fn enable_refuge_destinations(
        &mut self,
        config: RefugeHysteresis,
        automatic: bool,
    ) -> Result<(), CoreError> {
        if self.binding.is_some()
            || self.config.mission != MissionKind::Withdraw
            || self.config.orderly_withdrawal.is_legacy()
            || self.refuge_destination.is_some()
        {
            return Err(CoreError::AuthorityViolation);
        }
        self.refuge_destination =
            Some(RefugeDestinationState::new(config).map_err(|_| CoreError::InvalidInput)?);
        self.refuge_automatic = automatic;
        Ok(())
    }
    pub fn refuge_controlled_cohort(&self) -> Vec<UnitId> {
        self.members
            .values()
            .flatten()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
    /// Separate explicit permission for a named physical deployment goal.
    pub fn enable_refuge_settlement_destinations(
        &mut self,
        config: RefugeHysteresis,
        automatic: bool,
    ) -> Result<(), CoreError> {
        self.enable_refuge_destinations(config, automatic)?;
        self.refuge_settlement = true;
        Ok(())
    }
    pub fn refuge_requires_settlement(&self) -> bool {
        self.refuge_settlement
    }
    /// Read-only consumed evidence linked to the real accepted revision. This
    /// survives clearing of the transient recommendation and never refreshes it.
    pub fn refuge_acknowledged_evaluation(&self) -> Option<&AcknowledgedRefugeEvaluation> {
        self.refuge_destination.as_ref()?.acknowledged_evaluation()
    }
    pub fn authorize_refuge_destination(
        &mut self,
        now: Tick,
        authorization: RefugeDestinationAuthorization,
    ) -> Result<RefugeDestinationReceipt, CoreError> {
        if self.last_tick != Some(now)
            || self.binding.is_some()
            || self
                .refuge_authority
                .as_ref()
                .is_some_and(|authority| authority.closed)
            || self
                .rescue_parent
                .as_ref()
                .is_some_and(|r| r.is_effect_in_flight())
        {
            return Err(CoreError::AuthorityViolation);
        }
        let evaluation = self.refuge_evaluation.as_ref().ok_or(CoreError::Missing)?;
        let cohort = self.refuge_controlled_cohort();
        if cohort.is_empty()
            || evaluation.request.withdrawing != cohort
            || cohort.iter().any(|id| {
                self.roster.token(*id).is_none_or(|t| {
                    !self.members.iter().any(|(squad, units)| {
                        units.contains(id) && self.squad_owner(*squad) == t.owner
                    })
                })
            })
        {
            return Err(CoreError::AuthorityViolation);
        }
        let support = if self.refuge_settlement {
            let snapshot = self
                .refuge_intake_snapshot
                .as_ref()
                .filter(|s| s.tick == now)
                .ok_or(CoreError::Missing)?;
            let unit = snapshot
                .own(authorization.support)
                .filter(|u| {
                    u.active && u.health > 0. && u.role == UnitRole::Structure && u.speed == 0.
                })
                .ok_or(CoreError::Missing)?;
            let profile = snapshot
                .profiles
                .get(&unit.definition)
                .ok_or(CoreError::Missing)?;
            Some(RefugeSupportBinding {
                unit: unit.id,
                definition: unit.definition.clone(),
                position: unit.position,
                radius: profile.combat.radius,
                range: profile.range,
                occupancy:if self.refuge_settlement {Some(snapshot.own_static_occupancy.get(&unit.id).filter(|f|f.valid_for(snapshot,unit.id)).cloned().ok_or(CoreError::Missing)?)}else{None},
                footprint: profile
                    .combat
                    .static_footprint
                    .filter(|f| f.valid())
                    .ok_or(CoreError::Missing)?,
            })
        } else {
            None
        };
        let state = self.refuge_destination.as_mut().ok_or(CoreError::Missing)?;
        let receipt = if self.refuge_settlement {
            let snapshot = self
                .refuge_intake_snapshot
                .as_ref()
                .filter(|s| s.tick == now)
                .ok_or(CoreError::Missing)?;
            state.apply_settled(
                &mut self.book,
                evaluation,
                authorization,
                &self.roster,
                snapshot,
            )
        } else {
            state.apply(&mut self.book, evaluation, authorization, &self.roster, now)
        }
        .map_err(|_| CoreError::AuthorityViolation)?;
        self.config.rally = receipt.after.rally;
        if let SuccessCondition::Reach { region }
        | SuccessCondition::SettleFormation { region, .. } = receipt.after.success
        {
            self.config.arrival_radius = region.radius;
        }
        let deadline = Tick(now.0.saturating_add(30))
            .min(receipt.after.deadline)
            .min(receipt.after.expires);
        for &(unit, token) in &receipt.resets {
            self.refuge_resets.insert(
                unit,
                RefugeReset {
                    token,
                    deadline,
                    sent: false,
                    cancel: false,
                    fire_clear: false,
                    failed: false,
                    cleanup: false,
                    closed: false,
                },
            );
        }
        self.refuge_authority = Some(RefugeAuthorityLifetime {
            order: receipt.after.clone(),
            bindings: receipt.resets.clone(),
            closed: false,
            support,
            escapes:Default::default(),
            navigation:Default::default(),
        });
        self.last_report = None;
        self.refuge_evaluation = None;
        self.rescue_evidence = None;
        Ok(receipt)
    }
    pub(super) fn refuge_tactics_gated(&self, unit: UnitId) -> bool {
        self.refuge_resets.contains_key(&unit)
            || (self.rescue_post_transfer
                && self
                    .binding
                    .as_ref()
                    .is_some_and(|b| b.blocked.contains(&unit)))
    }
    pub(super) fn refuge_formation_commands(
        &mut self,
        order: &MissionOrder,
        s: &ActorSnapshot,
        mut staged: Vec<CommandProposal>,
        terminal: bool,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        if !matches!(order.success, SuccessCondition::SettleFormation { .. }) {
            return Ok(staged);
        }
        let controlled = self.refuge_controlled_cohort();
        staged.retain(|p| !controlled.contains(&p.command.unit()));
        let authorized = !terminal
            && self.refuge_settlement
            && self.refuge_authority.as_ref().is_some_and(|a| {
                !a.closed
                    && a.order == *order
                    && a.bindings.iter().map(|(u, _)| *u).collect::<Vec<_>>() == controlled
                    && a.bindings
                        .iter()
                        .all(|(u, t)| self.roster.token(*u) == Some(*t))
            })
            && controlled.iter().all(|u| !self.refuge_tactics_gated(*u));
        if authorized {
            let SuccessCondition::SettleFormation { stations, .. } = &order.success else {
                unreachable!()
            };
            let guards = crate::brains::refuge_formation::movement_guards(s, stations);
            let authority=self.refuge_authority.as_mut().expect("authorized current refuge");
            let (commands, report) = crate::brains::refuge_formation::commands_with_recovery(
                order,
                s,
                &controlled,
                &self.roster,
                &guards,
                &mut self.next_proposal,
                &mut authority.escapes,
                &mut authority.navigation,
            )?;
            events.push(event(
                Tier::Platoon,
                "armed_refuge_formation",
                Some(order.key()),
                plan_detail(&report)?,
            ));
            staged.extend(commands);
        }
        Ok(staged)
    }
    pub(super) fn refuge_escape_completion_ready(&self,key:MissionKey)->bool {
        self.refuge_authority.as_ref().filter(|a|a.order.key()==key).is_none_or(|a|a.escapes.completion_ready())
    }
    /// Bounded current authority ledger for passive qualification/diagnosis.
    /// A proposal is reported separately from an actual native acknowledgment.
    pub fn refuge_escape_reports(&self)->Vec<crate::brains::refuge_formation::EscapeReport>{
        self.refuge_authority.as_ref().map(|a|a.escapes.reports()).unwrap_or_default()
    }
    pub fn refuge_navigation_reports(&self)->Vec<crate::brains::refuge_formation::NavigationReport>{
        self.refuge_authority.as_ref().map(|a|a.navigation.reports()).unwrap_or_default()
    }
    /// Retain stronger pending Cancels; never resubmit a command discarded
    /// by reset/refusal/binding gates. Pair holds invalidate old cache ONCE.
    pub(super) fn refuge_recovery_pending_gate(&mut self,s:&ActorSnapshot){
        if let Some(a)=self.refuge_authority.as_mut().filter(|a|!a.closed){
            self.scheduler
                .mark_solo_initial_cancel_delivery(a.escapes.solo_initial_cancel_ids(s.tick));
            let units=a.escapes.participant_units();
            if units.is_empty(){return}
            let reset=a.escapes.take_pair_cache_resets();
            self.scheduler.forget_primary_cache(&reset);
            let cancels=self.scheduler.pending_cancel_ids(&units);
            let current=a.escapes.current_recovery_ids(s.tick);
            a.escapes.conflicting_cancel(&cancels,s.tick);
            let conflict=a.escapes.conflict_units(s.tick);
            let converted=self.scheduler.cancel_pending_recovery_moves(&conflict,&current);
            a.escapes.converted_cancels(s.tick,&converted);
            let cancels=self.scheduler.pending_cancel_ids(&units);
            let mut allowed=a.escapes.current_recovery_ids(s.tick);allowed.extend(cancels.keys().copied());
            self.scheduler.gate_pending_units(&units,&allowed);
            self.scheduler.mark_paired_cancel_delivery(cancels.keys().copied().collect());
        }
    }
    pub fn refuge_pair_reports(&self)->Vec<serde_json::Value>{self.refuge_authority.as_ref().map(|a|a.escapes.paired_reports()).unwrap_or_default()}
    pub(super) fn refuge_recovery_issued(&mut self,s:&ActorSnapshot,commands:&[CommandProposal]) {
        if let Some(a)=self.refuge_authority.as_mut().filter(|a|!a.closed){a.escapes.issued(s,commands);a.navigation.issued(&a.order,s,commands);}
    }
    pub(super) fn refuge_escape_guards(&self,o:&MissionOrder,s:&ActorSnapshot,commands:&[CommandProposal],guards:&mut BTreeMap<UnitId,crate::terrain_route_guards::RouteMovementGuard>){
        if let Some(a)=self.refuge_authority.as_ref().filter(|a|!a.closed&&a.order==*o){a.escapes.prequalify(o,s,commands,guards);}
    }
    pub(super) fn refuge_recovery_tick(&mut self,o:&MissionOrder,s:&ActorSnapshot,events:&mut Vec<DecisionEvent>)->Result<Vec<CommandProposal>,CoreError>{
        if !self.refuge_settlement || !self.refuge_resets.is_empty(){return Ok(vec![])}
        let current=self.refuge_controlled_cohort();
        let Some(a)=self.refuge_authority.as_mut().filter(|a|!a.closed&&a.order==*o
            && current==a.bindings.iter().map(|(id,_)|*id).collect::<Vec<_>>()
            && a.bindings.iter().all(|(id,t)|self.roster.token(*id)==Some(*t))) else{return Ok(vec![])};
        for id in a.escapes.participant_units(){a.navigation.invalidate(id);}
        let commands=crate::brains::refuge_formation::recovery_tick(o,s,&self.roster,&mut self.next_proposal,&mut a.escapes)?;
        if !commands.is_empty(){events.push(event(Tier::Unit,"armed_refuge_recovery_tick",Some(o.key()),plan_detail(&a.escapes.reports())?));}
        Ok(commands)
    }
    pub(super) fn acknowledge_refuge_resets(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        events: &mut Vec<DecisionEvent>,
        acks: &mut Vec<OrderAck>,
    ) {
        if let Some(a)=self.refuge_authority.as_mut().filter(|a|!a.closed){
            a.escapes.observe(&a.order,s,&self.roster,feedback);
        }
        for result in &feedback.commands {
            let Some((unit, cancel)) = self.refuge_controls.remove(&result.proposal) else {
                continue;
            };
            if let Some(reset) = self.refuge_resets.get_mut(&unit) {
                if reset.closed {
                    continue;
                }
                if !result.accepted
                    || s.tick >= reset.deadline
                    || self.roster.token(unit) != Some(reset.token)
                {
                    reset.failed = true;
                } else if cancel {
                    reset.cancel = true;
                } else {
                    reset.fire_clear = true;
                }
            }
        }
        let mut initial_failed = false;
        for (&unit, reset) in &mut self.refuge_resets {
            if reset.closed {
                continue;
            }
            if s.tick >= reset.deadline || self.roster.token(unit) != Some(reset.token) {
                reset.failed = true;
            }
            if !reset.cleanup && reset.failed {
                initial_failed = true;
            }
            if reset.cleanup && (reset.failed || (reset.cancel && reset.fire_clear)) {
                reset.closed = true;
                events.push(event(Tier::Operations,if reset.failed {"armed_refuge_cleanup_blocked"}else {"armed_refuge_cleanup_acknowledged"},
                    self.book.active().map(MissionOrder::key),format!("unit={}; exact current-token native cancel/fire-clear; movement authority remains closed",unit.0)));
            }
        }
        if self.refuge_settlement {
            self.finish_refuge_initial_barrier(events);
        }
        let reassess=self.refuge_settlement && self.refuge_automatic && self.refuge_resets.is_empty()
            && self.refuge_authority.as_ref().is_some_and(|a|!a.closed && self.book.active()==Some(&a.order)
                && self.refuge_controlled_cohort()==a.bindings.iter().map(|(u,_)|*u).collect::<Vec<_>>()
                && a.bindings.iter().all(|(u,t)|self.roster.token(*u)==Some(*t) && s.own(*u).is_some_and(|u|u.active && u.health>0.))
                && matches!(&a.order.success,SuccessCondition::SettleFormation {stations,..}
                    if crate::brains::refuge_formation::named_bodies_unchanged(s,stations))
                && (a.support.as_ref().is_some_and(|p|!p.valid(s)) || matches!(&a.order.success,
                    SuccessCondition::SettleFormation {stations,..} if !crate::brains::refuge_formation::targets_clear(s,stations))));
        if reassess {
            // A fresh exact alternative may consume the separately delegated
            // finite switch allowance. It never drops an unavailable member.
            let _ = self.drive_refuge_destination(s, events, acks);
        }
        let initial_ready = self
            .refuge_resets
            .values()
            .all(|r| !r.cleanup && !r.failed && r.cancel && r.fire_clear);
        let closure=self.refuge_authority.as_ref().filter(|a|!a.closed).and_then(|authority| {
            let o=&authority.order;
            let exact=self.book.active()==Some(o)
                && self.refuge_controlled_cohort()==authority.bindings.iter().map(|(unit,_)|*unit).collect::<Vec<_>>()
                && authority.bindings.iter().all(|(unit,token)|
                self.roster.token(*unit)==Some(*token) && s.own(*unit).is_some_and(|u|u.active && u.health>0.));
            let reason=if s.tick>=o.deadline {Some(TerminalReason::DeadlineExceeded)}
                else if s.tick>=o.expires {Some(TerminalReason::Expired)}
                else if !exact || initial_failed || authority.support.as_ref().is_some_and(|p|!p.valid(s))
                    || matches!(&o.success,SuccessCondition::SettleFormation {stations,..} if !crate::brains::refuge_formation::targets_clear(s,stations)) {Some(TerminalReason::EvidenceUnavailable)}
                else if self.book.state().terminal() {self.book.reason().or(Some(TerminalReason::EvidenceUnavailable))}
                else if matches!(o.success,SuccessCondition::Reach {region} if authority.bindings.iter().all(|(unit,_)|
                    s.own(*unit).is_some_and(|u|u.active && u.health>0. && region.contains(u.position))))
                    || initial_ready && authority.escapes.completion_ready() && matches!(o.success,SuccessCondition::SettleFormation {..}) && crate::brains::refuge_formation::inspect(o,s,&authority.bindings.iter().map(|(u,_)|*u).collect::<Vec<_>>()).settled {Some(TerminalReason::ObjectiveMet)}
                else {None};
            reason.map(|reason|(reason,o.key(),authority.bindings.clone()))
        });
        if let Some((reason, key, bindings)) = closure {
            self.refuge_authority.as_mut().unwrap().closed = true;
            if !self.book.state().terminal() && self.book.active().is_some_and(|o| o.key() == key) {
                let mut report = MissionReport::status(
                    key,
                    if reason == TerminalReason::ObjectiveMet {
                        MissionStatus::Completed
                    } else {
                        MissionStatus::Failed
                    },
                );
                report.terminal_reason = Some(reason);
                let _ = self.book.report(report);
            }
            for (unit, token) in bindings {
                self.refuge_controls.retain(|_, (old, _)| *old != unit);
                let owned = self.roster.token(unit) == Some(token)
                    && s.own(unit).is_some_and(|u| u.active && u.health > 0.);
                self.refuge_resets.insert(
                    unit,
                    RefugeReset {
                        token,
                        deadline: Tick(s.tick.0.saturating_add(30)),
                        sent: false,
                        cancel: false,
                        fire_clear: false,
                        failed: !owned,
                        cleanup: true,
                        closed: !owned,
                    },
                );
                events.push(event(Tier::Operations,if owned {"armed_refuge_cleanup_requested"}else {"armed_refuge_cleanup_owner_unavailable"},
                    Some(key),format!("unit={}; reason={reason:?}; one finite native cancel/fire-clear cleanup; no renewed movement",unit.0)));
            }
            return;
        }
        self.finish_refuge_initial_barrier(events);
    }
    fn finish_refuge_initial_barrier(&mut self, events: &mut Vec<DecisionEvent>) {
        // The full cohort barrier closes together, including when every body
        // already occupies its requested station before any native answer.
        if !self.refuge_resets.is_empty()
            && self.refuge_resets.values().all(|reset| {
                !reset.cleanup && !reset.closed && !reset.failed && reset.cancel && reset.fire_clear
            })
        {
            let ready = self
                .refuge_resets
                .iter()
                .map(|(&unit, r)| (unit, r.token))
                .collect::<Vec<_>>();
            for (unit, token) in ready {
                if self
                    .refuge_destination
                    .as_mut()
                    .is_none_or(|state| state.reset_ready(unit, token).is_err())
                {
                    return;
                }
            }
            self.refuge_resets.clear();
            events.push(event(
                Tier::Operations,
                "armed_refuge_reset_ready",
                self.book.active().map(MissionOrder::key),
                "every current-token native cancel/fire-clear ACK received for the complete cohort"
                    .into(),
            ));
        }
    }
    pub(super) fn drive_refuge_destination(
        &mut self,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
        acks: &mut Vec<OrderAck>,
    ) -> Result<(), CoreError> {
        if self.refuge_destination.is_none() || self.book.state().terminal() {
            return Ok(());
        }
        let Some(active) = self.book.active().cloned() else {
            return Ok(());
        };
        let cohort = self.refuge_controlled_cohort();
        if let Some(intake) = self.refuge_intake.as_ref() {
            match intake.evaluate(s, &active, &cohort) {
                Ok(evaluation) => self.refuge_evaluation = Some(evaluation),
                Err(reason) => {
                    self.refuge_refusal = Some(reason);
                    self.refuge_evaluation = None;
                }
            }
        } else {
            self.refuge_evaluation = None;
            return Ok(());
        }
        if !self.refuge_automatic || !self.refuge_resets.is_empty() {
            return Ok(());
        }
        let Some(evaluation) = self.refuge_evaluation.as_ref() else {
            return Ok(());
        };
        let Some(index) = evaluation.assessment.recommended else {
            events.push(event(
                Tier::Operations,
                "no_useful_armed_refuge",
                Some(active.key()),
                format!(
                    "{:?}; exposure/fire/arrival unknown",
                    evaluation.assessment.no_useful_support
                ),
            ));
            return Ok(());
        };
        let site = &evaluation.request.sites[index];
        let id = AuthorizationId(self.refuge_next_authorization);
        self.refuge_next_authorization = self
            .refuge_next_authorization
            .checked_add(1)
            .ok_or(CoreError::InvalidInput)?;
        let permission = RefugeDestinationAuthorization {
            id,
            parent: active.parent,
            mission: active.key(),
            roster_revision: active.roster_revision,
            support: site.support,
            arrival: site.arrival,
            observed_at: s.tick,
            expires: evaluation
                .assessment
                .evidence_expires
                .min(evaluation.request.evidence_expires),
        };
        match self.authorize_refuge_destination(s.tick, permission) {
            Ok(receipt) => {
                acks.push(receipt.ack);
                events.push(event(Tier::Operations,"armed_refuge_destination_acknowledged",Some(receipt.after.key()),
                    format!("support={}; same full cohort; rally/Reach revised; exposure/useful fire/arrival unknown",receipt.support.0)));
            }
            Err(reason) => {
                events.push(event(Tier::Operations,"armed_refuge_revision_not_applied",Some(active.key()),
                    format!("parent/scope/reset/hysteresis gate: {reason:?}; current destination unchanged; support/fire/arrival not established")));
            }
        }
        Ok(())
    }
    /// These controls bypass semantic command deduplication: both exact native
    /// answers are required for this new barrier, even if an old clear matched.
    pub(super) fn issue_refuge_resets(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        let mut commands = vec![];
        for (&unit, reset) in &mut self.refuge_resets {
            if reset.sent || reset.failed || reset.closed {
                continue;
            }
            if self.roster.token(unit) != Some(reset.token) || s.tick >= reset.deadline {
                reset.failed = true;
                continue;
            }
            for (cancel, command) in [
                (true, CoreCommand::CancelOrders { unit }),
                (false, CoreCommand::SetFireTarget { unit, target: None }),
            ] {
                self.next_proposal = self
                    .next_proposal
                    .checked_add(1)
                    .ok_or(CoreError::InvalidInput)?;
                let id = ProposalId(self.next_proposal);
                let proposal = CommandProposal {
                    id,
                    owner: reset.token.owner,
                    epoch: reset.token.epoch,
                    mission: None,
                    valid_until: reset.deadline,
                    command,
                };
                self.roster.authorize(&proposal)?;
                self.refuge_controls.insert(id, (unit, cancel));
                commands.push(proposal);
            }
            reset.sent = true;
        }
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brains::refuge_formation::captured_solo_recovery_frame;
    use crate::{armed_refuge::*, team::refuge_intake::RefugeEvaluation};
    fn bot_and_evaluation() -> (HierarchyBot, ActorSnapshot, RefugeDestinationAuthorization) {
        let mut bot = HierarchyBot::new(
            serde_json::from_value(serde_json::json!({
            "mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted",
            "region":{"center":{"x":500.,"z":500.},"radius":700.},"rally":{"x":100.,"z":700.},
            "deadline":500,"expires":550,"budget":{"metal":0.,"energy":0.}}))
            .unwrap(),
        )
        .unwrap();
        bot.enable_refuge_destinations(Default::default(), false)
            .unwrap();
        let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 1024.));
        s.profiles.insert(
            "walker".into(),
            UnitProfile {
                name: "walker".into(),
                health: 100.,
                cost: ResourceAmount::new(10., 100.),
                build_time: 1.,
                build_power: 0.,
                speed: 40.,
                range: 100.,
                damage: 10.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 5.,
                    ..Default::default()
                },
            },
        );
        for id in [1, 2] {
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: "walker".into(),
                position: Point2::new(200. + id as f32 * 40., 200.),
                health: 100.,
                max_health: 100.,
                active: true,
                role: UnitRole::Combat,
                range: 100.,
                speed: 40.,
            });
        }
        bot.step(&s, &Default::default()).unwrap();
        let active = bot.book.active().unwrap();
        let arrival = Region {
            center: Point2::new(600., 600.),
            radius: 30.,
        };
        let request = RefugeRequest {
            mission: active.key(),
            roster_revision: active.roster_revision,
            observed_at: s.tick,
            evidence_expires: Tick(40),
            withdrawing: vec![UnitId(1), UnitId(2)],
            spacing: 20.,
            sites: vec![RefugeSite {
                support: UnitId(50),
                arrival,
                entry: arrival.center,
                stations: vec![],
                route: RefugeRoute::KnownClear,
            }],
        };
        let assessment = ArmedRefugeAssessment {
            mission: active.key(),
            roster_revision: active.roster_revision,
            observed_at: s.tick,
            evidence_expires: Tick(40),
            candidates: vec![RefugeCandidate {
                support: UnitId(50),
                failure: None,
                margin: Some(100.),
            }],
            recommended: Some(0),
            no_useful_support: None,
            exposure_unknown: true,
        };
        let a = RefugeDestinationAuthorization {
            id: AuthorizationId(1),
            parent: active.parent,
            mission: active.key(),
            roster_revision: active.roster_revision,
            support: UnitId(50),
            arrival,
            observed_at: s.tick,
            expires: Tick(35),
        };
        bot.refuge_evaluation = Some(RefugeEvaluation::destination_fixture(request, assessment));
        (bot, s, a)
    }

    fn solo_recovery_behind_cached_cancel() -> (HierarchyBot, ActorSnapshot, CommandProposal) {
        let (s, order, station, token, _, issued) = captured_solo_recovery_frame(318);
        let recovery = issued
            .into_iter()
            .find(|proposal| proposal.id == ProposalId(1956))
            .unwrap();
        let old = CommandProposal {
            id: ProposalId(1955),
            ..recovery.clone()
        };
        let (mut bot, _, _) = bot_and_evaluation();
        bot.roster = Roster::default();
        bot.roster
            .insert(station.unit, token.owner, UnitRole::Combat)
            .unwrap();
        bot.scheduler = Scheduler::default();
        bot.scheduler.set_mission(Some(order.key()));
        bot.scheduler.submit(old.clone());
        assert_eq!(bot.scheduler.drain(Tick(317), &bot.roster)[0].id, old.id);
        bot.scheduler
            .acknowledge(CommandResult {
                proposal: old.id,
                accepted: true,
                reason: None,
            })
            .unwrap();

        let mut escapes = crate::brains::refuge_formation::RefugeEscapeLedger::default();
        let command = escapes
            .command(&order, &s, &station, token, &Default::default())
            .unwrap();
        assert_eq!(command, recovery.command);
        escapes.proposal(station.unit, recovery.id, &command, s.tick);
        bot.refuge_authority = Some(RefugeAuthorityLifetime {
            order, bindings: vec![(station.unit, token)], closed: false,
            support: None, escapes, navigation: Default::default(),
        });
        bot.scheduler.submit(recovery.clone());
        (bot, s, recovery)
    }

    #[test]
    fn cached_ordinary_cancel_does_not_suppress_first_solo_recovery_delivery() {
        let (mut bot, s, recovery) = solo_recovery_behind_cached_cancel();
        bot.refuge_recovery_pending_gate(&s);
        let issued = bot.scheduler.drain(s.tick, &bot.roster);
        assert_eq!(
            issued.iter().map(|proposal| proposal.id).collect::<Vec<_>>(),
            [recovery.id]
        );
        bot.refuge_recovery_issued(&s, &issued);
        assert!(!bot.refuge_escape_reports()[0].initial_cancel.ack);

        let (next, _, _, _, feedback, _) = captured_solo_recovery_frame(319);
        bot.acknowledge_refuge_resets(&next, &feedback, &mut Vec::new(), &mut Vec::new());
        assert!(bot.refuge_escape_reports()[0].initial_cancel.ack);
        bot.scheduler
            .acknowledge(CommandResult {
                proposal: recovery.id,
                accepted: true,
                reason: None,
            })
            .unwrap();
        bot.scheduler.submit(CommandProposal {
            id: ProposalId(1957),
            ..recovery
        });
        bot.refuge_recovery_pending_gate(&next);
        assert!(bot.scheduler.drain(next.tick, &bot.roster).is_empty());
    }

    #[test]
    fn old_solo_cancel_ack_cannot_acknowledge_the_fresh_recovery_stop() {
        let (mut bot, s, recovery) = solo_recovery_behind_cached_cancel();
        bot.refuge_recovery_pending_gate(&s);
        let issued = bot.scheduler.drain(s.tick, &bot.roster);
        assert!(issued.iter().any(|proposal| proposal.id == recovery.id));
        bot.refuge_recovery_issued(&s, &issued);

        let (next, _, _, _, _, _) = captured_solo_recovery_frame(319);
        let stale_feedback = AdapterFeedback {
            commands: vec![CommandResult {
                proposal: ProposalId(1955),
                accepted: true,
                reason: None,
            }],
            ..Default::default()
        };
        bot.acknowledge_refuge_resets(&next, &stale_feedback, &mut Vec::new(), &mut Vec::new());
        let report = &bot.refuge_escape_reports()[0];
        assert!(!report.initial_cancel.ack);
        assert_eq!(report.reason, "initial_cancel_ack_missing");
    }

    #[test]
    fn exact_solo_recovery_delivery_cannot_revive_discarded_stale_or_foreign_commands() {
        for case in ["discarded", "stale", "closed", "foreign"] {
            let (mut bot, mut s, recovery) = solo_recovery_behind_cached_cancel();
            let unit = recovery.command.unit();
            match case {
                "discarded" => bot.scheduler.discard_pending_units(&BTreeSet::from([unit])),
                "stale" => s.tick = Tick(s.tick.0 + 1),
                "closed" => bot.refuge_authority.as_mut().unwrap().closed = true,
                "foreign" => {
                    bot.roster.remove(unit);
                    bot.roster.insert(unit, ControllerId(999), UnitRole::Combat).unwrap();
                }
                _ => unreachable!(),
            }
            bot.refuge_recovery_pending_gate(&s);
            assert!(bot.scheduler.drain(s.tick, &bot.roster).is_empty(), "{case}");
            assert!(bot.refuge_escape_reports()[0].initial_cancel.issued.is_none());
        }
    }
    #[test]
    fn actual_bot_rejects_partial_and_foreign_cohorts_before_destination_mutation() {
        for foreign in [false, true] {
            let (mut bot, s, a) = bot_and_evaluation();
            let before = bot.book.active().cloned();
            if foreign {
                bot.roster
                    .insert(UnitId(3), ControllerId(99), UnitRole::Combat)
                    .unwrap();
                bot.refuge_evaluation
                    .as_mut()
                    .unwrap()
                    .request
                    .withdrawing
                    .push(UnitId(3));
            } else {
                bot.refuge_evaluation
                    .as_mut()
                    .unwrap()
                    .request
                    .withdrawing
                    .pop();
            }
            assert!(bot.authorize_refuge_destination(s.tick, a).is_err());
            assert_eq!(bot.book.active(), before.as_ref());
        }
    }
    #[test]
    fn exact_native_cancel_and_fire_clear_answers_gate_actual_bot_execution() {
        let (mut bot, mut s, a) = bot_and_evaluation();
        bot.authorize_refuge_destination(s.tick, a).unwrap();
        s.tick = Tick(11);
        let first = bot.step(&s, &Default::default()).unwrap();
        assert_eq!(first.commands.len(), 4);
        assert!(first.commands.iter().all(|p| matches!(
            p.command,
            CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
        )));
        let mut answers = first
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect::<Vec<_>>();
        let missing = answers.pop().unwrap();
        s.tick = Tick(12);
        let held = bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: answers,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(
            held.commands.iter().all(|p| p.command.unit() != UnitId(2)),
            "missing second native answer stays gated"
        );
        s.tick = Tick(13);
        bot.step(
            &s,
            &AdapterFeedback {
                commands: vec![missing],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(bot.refuge_resets.is_empty());
        assert_eq!(bot.book.active().unwrap().revision, 2);
    }
    #[test]
    fn rejected_destination_reset_issues_one_fresh_cleanup_barrier_and_never_resumes_movement() {
        let (mut bot, mut s, a) = bot_and_evaluation();
        bot.authorize_refuge_destination(s.tick, a).unwrap();
        s.tick = Tick(11);
        let controls = bot.step(&s, &Default::default()).unwrap().commands;
        let answers = controls
            .iter()
            .enumerate()
            .map(|(i, p)| CommandResult {
                proposal: p.id,
                accepted: i != 0,
                reason: None,
            })
            .collect();
        s.tick = Tick(12);
        let cleanup = bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: answers,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(
            cleanup.commands.len(),
            4,
            "failed initial revision reset needs new-token stop/clear cleanup for the whole cohort"
        );
        assert!(
            cleanup
                .commands
                .iter()
                .all(|p| !controls.iter().any(|old| old.id == p.id)
                    && matches!(
                        p.command,
                        CoreCommand::CancelOrders { .. }
                            | CoreCommand::SetFireTarget { target: None, .. }
                    ))
        );
        s.tick = Tick(13);
        let after = bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: cleanup
                        .commands
                        .iter()
                        .map(|p| CommandResult {
                            proposal: p.id,
                            accepted: true,
                            reason: None,
                        })
                        .collect(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(after.commands.is_empty());
        assert!(bot.status().terminal());
        for tick in [50, 500] {
            s.tick = Tick(tick);
            assert!(
                bot.step(&s, &Default::default())
                    .unwrap()
                    .commands
                    .is_empty()
            );
        }
    }
    #[test]
    fn expired_reset_ignores_late_old_answers_and_only_fresh_cleanup_answers_close_it() {
        let (mut bot, mut s, a) = bot_and_evaluation();
        bot.authorize_refuge_destination(s.tick, a).unwrap();
        s.tick = Tick(11);
        let original = bot.step(&s, &Default::default()).unwrap().commands;
        s.tick = Tick(40);
        let cleanup = bot.step(&s, &Default::default()).unwrap().commands;
        assert_eq!(cleanup.len(), 4);
        s.tick = Tick(41);
        let late = bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: original
                        .iter()
                        .map(|p| CommandResult {
                            proposal: p.id,
                            accepted: true,
                            reason: None,
                        })
                        .collect(),
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(late.commands.is_empty());
        assert!(
            bot.refuge_resets
                .values()
                .all(|r| r.cleanup && !r.closed && !r.cancel && !r.fire_clear)
        );
        s.tick = Tick(42);
        bot.step(
            &s,
            &AdapterFeedback {
                commands: cleanup
                    .iter()
                    .map(|p| CommandResult {
                        proposal: p.id,
                        accepted: true,
                        reason: None,
                    })
                    .collect(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            bot.refuge_resets
                .values()
                .all(|r| r.closed && !r.failed && r.cancel && r.fire_clear)
        );
        assert!(bot.status().terminal());
    }
    #[test]
    fn cleanup_never_uses_a_retired_token_and_deadline_stops_an_executing_destination() {
        let (mut bot, mut s, a) = bot_and_evaluation();
        bot.authorize_refuge_destination(s.tick, a).unwrap();
        s.tick = Tick(11);
        let original = bot.step(&s, &Default::default()).unwrap().commands;
        let token = bot.roster.token(UnitId(2)).unwrap();
        bot.roster
            .transfer(UnitId(2), token, ControllerId(99), Tick(12))
            .unwrap();
        s.tick = Tick(12);
        let cleanup = bot.step(&s, &Default::default()).unwrap().commands;
        assert_eq!(cleanup.len(), 2);
        assert!(cleanup.iter().all(|p| p.command.unit() == UnitId(1)));
        assert!(bot.refuge_resets[&UnitId(2)].closed && bot.refuge_resets[&UnitId(2)].failed);
        assert!(original.iter().any(|p| p.command.unit() == UnitId(2)));

        let (mut bot, mut s, a) = bot_and_evaluation();
        bot.authorize_refuge_destination(s.tick, a).unwrap();
        s.tick = Tick(11);
        let controls = bot.step(&s, &Default::default()).unwrap().commands;
        s.tick = Tick(12);
        let ready_step = bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: controls
                        .iter()
                        .map(|p| CommandResult {
                            proposal: p.id,
                            accepted: true,
                            reason: None,
                        })
                        .collect(),
                    ..Default::default()
                },
            )
            .unwrap();
        s.tick = Tick(18);
        let moving = bot.step(&s, &Default::default()).unwrap();
        assert!(
            ready_step
                .commands
                .iter()
                .chain(&moving.commands)
                .any(|p| matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        ..
                    }
                ))
        );
        s.tick = Tick(500);
        let stopped = bot.step(&s, &Default::default()).unwrap();
        assert_eq!(stopped.commands.len(), 4);
        assert!(stopped.commands.iter().all(|p| matches!(
            p.command,
            CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
        )));
        assert_eq!(bot.book.reason(), Some(TerminalReason::DeadlineExceeded));
    }
}
