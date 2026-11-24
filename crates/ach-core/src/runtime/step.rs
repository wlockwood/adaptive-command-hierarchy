//! Ordered runtime stages. The frame owns only this step's output and coordination state.
use super::*;
use crate::stage_profile::{Stage, scope};

#[derive(Default)]
pub(super) struct StepFrame {
    pub(super) initial: bool,
    pub(super) closure_start: usize,
    pub(super) active: Option<MissionOrder>,
    pub(super) policy_decision: Option<crate::platoon_policy::PolicyDecision>,
    pub(super) events: Vec<DecisionEvent>,
    pub(super) reports: Vec<MissionReport>,
    pub(super) order_acks: Vec<OrderAck>,
    pub(super) squad_reports: Vec<SquadReport>,
    pub(super) proposed: usize,
    pub(super) suppressed: usize,
    pub(super) commands: Vec<CommandProposal>,
    pub(super) navigation_events: BTreeMap<ProposalId, DecisionEvent>,
    pub(super) positioning_focus: Option<Option<UnitId>>,
    pub(super) coherent_navigation: Option<(
        Vec<CommandProposal>,
        Option<crate::terrain_navigation::TerrainNavigationReport>,
    )>,
    pub(super) coherent_record: Option<coherent_execution::CoherentRecord>,
    pub(super) progress_held: BTreeSet<UnitId>,
    pub(super) rescue_cancels: Vec<(UnitId, ProposalId)>,
}
#[derive(Clone, Copy)]
pub(super) struct TacticalTick<'a> {
    pub(super) order: &'a MissionOrder,
    pub(super) snapshot: &'a ActorSnapshot,
    pub(super) full: &'a ActorSnapshot,
    pub(super) terminal: bool,
}

impl HierarchyBot {
    pub(super) fn step_inner(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<BotStep, CoreError> {
        let profiling = self
            .stage_profile
            .is_some()
            .then(crate::stage_profile::Session::begin);
        self.step_validate(s)?;
        let mut frame = self.step_housekeeping(s, feedback)?;
        self.step_cadence(s, feedback, &mut frame)?;
        self.step_active(s, &mut frame)?;
        self.step_dispatch(s, &mut frame)?;
        self.step_trace(s, feedback, frame, profiling)
    }
    fn step_validate(&mut self, s: &ActorSnapshot) -> Result<(), CoreError> {
        let validating = scope(Stage::Validate);
        self.rescue_evidence = None;
        crate::coherent_terrain::validate(&self.config)?;
        self.config.raid_maneuver_anchor.validate(&self.config)?;
        if self.config.coherent_terrain_execution.is_some()
            && (self.terrain_refusal.configured()
                || self.config.recover_progress_v1
                || self.refuge_settlement
                || self.refuge_intake.is_some()
                || self.rescue_parent.is_some()
                || self
                    .book
                    .active()
                    .is_some_and(|o| matches!(o.success, SuccessCondition::SettleFormation { .. })))
        {
            return Err(CoreError::InvalidInput);
        }
        s.validate()?;
        if self.last_tick.is_some_and(|t| s.tick <= t) {
            return Err(CoreError::InvalidInput);
        }
        drop(validating);
        Ok(())
    }
    fn step_housekeeping(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<StepFrame, CoreError> {
        let housekeeping = scope(Stage::Housekeeping);
        self.last_tick = Some(s.tick);
        self.scheduler.invalidate_fire_targets(s, &self.roster);
        let mut frame = StepFrame {
            closure_start: self.book.closures().len(),
            ..Default::default()
        };
        for result in &feedback.commands {
            let _ = self.scheduler.acknowledge(result.clone());
            self.shared_fire.acknowledge(result);
            self.station_roles.acknowledge(result);
            self.terrain_refusal.acknowledge(s.tick, result);
            if self.config.recover_progress_v1 {
                self.progress_recovery.acknowledge(result);
            }
        }
        if self.config.destruction_evidence == DestructionEvidence::Witnessed {
            self.platoon.consume_destructions(&feedback.destructions, s);
        }
        if let Some(rescue) = self.rescue_parent.as_mut() {
            rescue.acknowledge(&feedback.commands);
        }
        self.acknowledge_refuge_resets(s, feedback, &mut frame.events, &mut frame.order_acks);
        self.reconcile_members(s);
        if self.opening_wait_for_reserves && self.binding.is_some() {
            self.book.set_opening_legal_targets(s);
        } else {
            self.book.set_legal_targets(s);
        }
        frame.initial = !self.started;
        for u in &s.units {
            if self.binding.is_none() && self.roster.token(u.id).is_none() {
                let owner = if frame.initial
                    && u.role == UnitRole::Combat
                    && self.config.scouting.policy == crate::scouting::ScoutingPolicy::Evasive
                    && self
                        .config
                        .scouting
                        .active_job(u.id, s.tick)
                        .is_some_and(|j| j.kind == crate::scouting::ScoutJobKind::Reconnaissance)
                {
                    self.scout_home.insert(u.id, SquadId(1));
                    self.scout_owner()
                } else if frame.initial && u.role == UnitRole::Combat {
                    let squad = SquadId(
                        (self.members.values().map(Vec::len).sum::<usize>()
                            / self.config.initial_squad_size) as u64
                            + 1,
                    );
                    self.members.entry(squad).or_default().push(u.id);
                    self.squads.entry(squad).or_default();
                    self.squad_owner(squad)
                } else {
                    ControllerId(3)
                };
                self.roster.insert(u.id, owner, u.role)?;
            }
        }
        self.started = true;
        drop(housekeeping);
        Ok(frame)
    }
    fn step_cadence(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        frame: &mut StepFrame,
    ) -> Result<(), CoreError> {
        let cadence = scope(Stage::Cadence);
        if self.binding.is_none()
            && (frame.initial || s.tick.0.is_multiple_of(self.config.cadences.strategy))
        {
            let d = self.strategy.update(&self.config, s);
            if frame.initial {
                self.ledger.grant(d.authorization)?;
            }
            frame.events.push(event(
                Tier::Strategy,
                "directive",
                None,
                format!("{:?}; standing envelope", d.doctrine),
            ));
        }
        // Evaluate deadlines before expiry, including ticks off the ordinary
        // platoon cadence. A missed goal is a failed mission with a reason.
        if self.book.active().is_some_and(|o| {
            s.tick >= o.deadline || matches!(o.success, SuccessCondition::ProtectUntil { .. })
        }) {
            self.evaluate_report(s, &mut frame.reports, &mut frame.events);
        }
        if self.book.expire(s.tick) {
            frame.events.push(event(
                Tier::Operations,
                "expired",
                self.book.active().map(MissionOrder::key),
                "standing safety fallback".into(),
            ));
        }
        if self.binding.is_none()
            && !self.book.state().terminal()
            && (frame.initial || s.tick.0.is_multiple_of(self.config.cadences.operations))
        {
            if let Some(o) = self.operations.order(
                &self.config,
                s,
                self.book.active(),
                self.last_report.as_ref(),
            ) {
                let ack = self.book.apply(o.clone(), s.tick);
                if ack.result == AckResult::Accepted {
                    self.last_report = None;
                    frame.events.push(event(
                        Tier::Operations,
                        "mission_accepted",
                        Some(o.key()),
                        format!("{:?}", o.kind),
                    ));
                }
                frame.order_acks.push(ack);
            }
            if self
                .book
                .active()
                .is_some_and(|o| o.kind == MissionKind::Withdraw)
            {
                self.request = None;
            }
            if self.config.request_reinforcement
                && self.request.is_none()
                && self
                    .book
                    .active()
                    .is_some_and(|o| o.kind != MissionKind::Withdraw)
            {
                self.request = Some(CapabilityRequest {
                    id: RequestId(1),
                    revision: 1,
                    product: self.config.product.clone(),
                    deadline: self
                        .config
                        .delivery_deadline
                        .unwrap_or(self.config.deadline),
                    rally: self.config.rally,
                });
                frame.events.push(event(
                    Tier::Operations,
                    "capability_request",
                    self.book.active().map(MissionOrder::key),
                    self.config.product.clone(),
                ));
            }
        }
        if frame.initial || s.tick.0.is_multiple_of(self.config.cadences.platoon) {
            self.evaluate_report(s, &mut frame.reports, &mut frame.events);
        }
        if self.book.state().terminal() {
            self.request = None;
        }
        if self.rescue_parent.is_some() {
            self.drive_rescue_parent(
                s,
                &mut frame.events,
                &mut frame.order_acks,
                &mut frame.rescue_cancels,
                &mut frame.proposed,
            )?;
        }
        self.drive_refuge_destination(s, &mut frame.events, &mut frame.order_acks)?;
        self.withdraw_transferred_supply(&mut frame.events);
        let supply = if self.binding.is_none() {
            self.quartermaster.update(
                &SupplyInput {
                    snapshot: s,
                    request: self.request.as_ref(),
                    feedback,
                    due: frame.initial
                        || s.tick.0.is_multiple_of(self.config.cadences.quartermaster),
                },
                &mut self.ledger,
            )
        } else {
            Default::default()
        };
        if self.binding.is_none()
            && (frame.initial || !supply.events.is_empty() || supply.blocker.is_some())
        {
            frame.events.push(event(
                Tier::Quartermaster,
                "supply",
                None,
                format!("{:?} {:?}", supply.events, supply.blocker),
            ));
        }
        for unit in supply.delivered {
            if let Some(old) = self
                .roster
                .token(unit)
                .filter(|t| t.owner == ControllerId(3))
            {
                let squad = *self.members.keys().next().unwrap_or(&SquadId(1));
                self.roster
                    .transfer(unit, old, self.squad_owner(squad), s.tick)?;
                self.members.entry(squad).or_default().push(unit);
                self.squads.entry(squad).or_default();
                frame.events.push(DecisionEvent {
                    tier: Tier::Quartermaster,
                    event: "handoff".into(),
                    mission: self.book.active().map(MissionOrder::key),
                    unit: Some(unit),
                    detail: "delivery acknowledged; squad owns unit".into(),
                });
            }
        }
        for command in supply.commands {
            if let Some(token) = self
                .roster
                .token(command.unit())
                .filter(|t| t.owner == ControllerId(3))
            {
                self.next_proposal = self
                    .next_proposal
                    .checked_add(1)
                    .ok_or(CoreError::InvalidInput)?;
                let id = ProposalId(self.next_proposal);
                if matches!(
                    command,
                    CoreCommand::QueueProduction { .. } | CoreCommand::CancelProduction { .. }
                ) {
                    self.quartermaster.mark_proposal(id);
                }
                self.scheduler.submit(CommandProposal {
                    id,
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: None,
                    valid_until: Tick(s.tick.0.saturating_add(30)),
                    command,
                });
                frame.proposed += 1;
            }
        }
        drop(cadence);
        Ok(())
    }
    fn step_active(&mut self, s: &ActorSnapshot, frame: &mut StepFrame) -> Result<(), CoreError> {
        let active = self.book.active().cloned();
        if let Some(order) = &active {
            let terminal = self.book.state().terminal();
            let full = s;
            let scouting = scope(Stage::Scout);
            let mut scouts = self.sync_scouts(order, terminal, full, &mut frame.events);
            scouts.retain(|scout| {
                !self.refuge_tactics_gated(scout.unit)
                    && !self
                        .rescue_parent
                        .as_ref()
                        .is_some_and(|r| r.tactics_gated(scout.unit))
            });
            drop(scouting);
            let detached: BTreeSet<UnitId> = scouts.iter().map(|v| v.unit).collect();
            let platoon_view = self.tactical_observation(full, &detached);
            let s = platoon_view.as_ref();
            let tick = TacticalTick {
                order,
                snapshot: s,
                full,
                terminal,
            };
            self.step_platoon_plan(tick, frame)?;
            self.scheduler.set_region(Some(order.region));
            self.scheduler
                .set_mission(if terminal { None } else { Some(order.key()) });
            if frame.initial || s.tick.0.is_multiple_of(self.config.cadences.execution) {
                self.step_execution(tick, &scouts, frame)?;
            } else if !terminal && self.refuge_settlement {
                // Escapes own an explicit per-frame safety lease. They cannot
                // inherit the ordinary six/fifteen-frame execution cadence.
                // Their current body/terrain/mission/guardian + braking proof
                // is complete before these owner-checked proposals are staged.
                for command in self.refuge_recovery_tick(order, s, &mut frame.events)? {
                    self.scheduler.submit(command);
                }
            }
        }
        frame.active = active;
        Ok(())
    }
    fn step_dispatch(&mut self, s: &ActorSnapshot, frame: &mut StepFrame) -> Result<(), CoreError> {
        let sharing = scope(Stage::SharedFire);
        let fire_proposals = self.shared_fire_proposals(s, frame.initial, frame.positioning_focus);
        if !self.config.shared_fire_target.is_off()
            && (frame.initial || s.tick.0.is_multiple_of(self.config.cadences.execution))
        {
            let focus = self.shared_focus.map(|(_, focus)| focus);
            let held = self.approach_pacer.held_units();
            let units: Vec<_> = s.units.iter().filter(|u|u.role==UnitRole::Combat).map(|unit| {
                let request = fire_proposals.iter().find(|p|p.command.unit()==unit.id);
                let reason = if request.is_some() { "requested" }
                    else if !unit.active || unit.health<=0. { "inactive" }
                    else if !self.members.values().any(|members|members.contains(&unit.id)) { "not_member" }
                    else if !self.members.iter().any(|(squad,members)|members.contains(&unit.id) && matches!(self.plan_intents.get(squad),Some(ExecutionIntent::Assault|ExecutionIntent::Engage|ExecutionIntent::Support))) { "not_engagement" }
                    else if held.contains(&unit.id) { "approach_held" }
                    else if focus.is_none() { "no_legal_focus" }
                    else if !s.profiles.contains_key(&unit.definition) { "unknown_profile" }
                    else if s.profiles[&unit.definition].combat.front_limited { "front_limited" }
                    else { "outside_individual_eligibility" };
                serde_json::json!({"unit":unit.id.0.to_string(),"reason":reason,"range":unit.range})
            }).collect();
            frame.events.push(event(
                Tier::Unit,
                "shared_fire_selection",
                frame.active.as_ref().map(MissionOrder::key),
                plan_detail(
                    &serde_json::json!({"focus":focus.map(|id|id.0.to_string()),"units":units}),
                )?,
            ));
        }
        drop(sharing);
        frame.proposed += fire_proposals.len();
        for proposal in &fire_proposals {
            self.scheduler.submit(proposal.clone());
        }
        let before = self.scheduler.suppressed;
        // Every command source, including shared fire, has submitted. Refusal gates
        // the unit here so an off-cadence or secondary channel cannot revive it.
        let refusal_order = self.book.active().filter(|_| !self.book.state().terminal());
        let (refusal_commands, refusal) = self.terrain_refusal.process(
            refusal_order,
            s,
            &self.roster,
            &mut self.next_proposal,
            false,
        )?;
        if let Some(refusal) = refusal {
            if refusal.gated {
                self.scheduler
                    .discard_pending_units(&BTreeSet::from([refusal.request.unit]));
                frame.reports.push(MissionReport {
                    mission: refusal.request.mission,
                    status: MissionStatus::Blocked,
                    kind: ReportKind::Refusal,
                    feasibility: Feasibility::Unknown,
                    basis: Basis::Rule,
                    progress: 0.,
                    blocker: None,
                    recommended: None,
                    terminal_reason: None,
                });
            }
            frame.events.push(DecisionEvent {
                tier: Tier::Unit,
                event: "terrain_refusal".into(),
                mission: Some(refusal.request.mission),
                unit: Some(refusal.request.unit),
                detail: plan_detail(&refusal)?,
            });
        }
        frame.proposed += refusal_commands.len();
        for proposal in refusal_commands {
            self.scheduler.submit(proposal);
        }
        let draining = scope(Stage::SchedulerDrain);
        if let Some(binding) = &self.binding {
            self.scheduler.discard_pending_units(&binding.blocked);
        }
        if let Some(rescue) = &self.rescue_parent {
            let gated = self
                .roster
                .records()
                .into_iter()
                .map(|record| record.unit)
                .filter(|unit| rescue.tactics_gated(*unit))
                .collect();
            let allowed = frame.rescue_cancels.iter().map(|(_, id)| *id).collect();
            self.scheduler.gate_pending_units(&gated, &allowed);
        }
        self.scheduler
            .discard_pending_units(&self.refuge_resets.keys().copied().collect());
        self.refuge_recovery_pending_gate(s);
        frame.commands = self.scheduler.drain(s.tick, &self.roster);
        let refuge_controls = self.issue_refuge_resets(s)?;
        frame.proposed += refuge_controls.len();
        frame.commands.extend(refuge_controls);
        drop(draining);
        if let Some(rescue) = self.rescue_parent.as_mut() {
            // Only cancels the scheduler actually released count as issued: a suppressed duplicate or a stale
            // token leaves its unit unacknowledged and the barrier fails closed.
            let issued: Vec<_> = frame
                .rescue_cancels
                .iter()
                .filter(|(_, id)| frame.commands.iter().any(|p| p.id == *id))
                .copied()
                .collect();
            rescue.barrier_issued(s.tick, &issued);
        }
        self.shared_fire.issued(&frame.commands);
        self.station_roles.issued(&frame.commands);
        self.terrain_refusal.issued(s.tick, &frame.commands);
        self.refuge_recovery_issued(s, &frame.commands);
        if self.config.recover_progress_v1 {
            self.progress_recovery.issued(&frame.commands);
        }
        for proposal in fire_proposals {
            let unit = proposal.command.unit();
            let target = match proposal.command {
                CoreCommand::SetFireTarget { target, .. } => target,
                _ => None,
            };
            let contact = target.and_then(|id| s.current_contacts().find(|c| c.id == id));
            frame.events.push(DecisionEvent { tier:Tier::Unit,event:"shared_fire_target".into(),mission:proposal.mission,unit:Some(unit),detail:plan_detail(&serde_json::json!({"focus":target.map(|id|id.0.to_string()),"request":if target.is_some(){"set"}else{"clear"},"delivery":if frame.commands.iter().any(|p|p.id==proposal.id){"issued"}else{"suppressed"},"range":s.own(unit).map(|u|u.range),"distance":contact.and_then(|c|s.own(unit).map(|u|u.position.distance(c.position))),"contact_error":contact.map(|c|c.position_error)}))? });
        }
        for command in &frame.commands {
            if let Some(event) = frame.navigation_events.remove(&command.id) {
                frame.events.push(event);
            }
        }
        if let Some(mut record) = frame.coherent_record.take() {
            record.finalize(&frame.commands);
            frame.events.push(event(
                Tier::Unit,
                "coherent_terrain_execution",
                self.book.active().map(MissionOrder::key),
                plan_detail(&record)?,
            ));
        }
        frame.suppressed = self.scheduler.suppressed - before;
        Ok(())
    }
    fn step_trace(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        frame: StepFrame,
        profiling: Option<crate::stage_profile::Session>,
    ) -> Result<BotStep, CoreError> {
        let tracing = scope(Stage::TraceBuild);
        let decision = DecisionRecord {
            schema_version: 1,
            tick: s.tick,
            side: s.side,
            mission: frame.active,
            reports: frame.reports,
            squads: frame.squad_reports,
            events: frame.events,
            proposed: frame.proposed,
            suppressed: frame.suppressed,
            issued: frame.commands.clone(),
            deferred: vec![],
            feedback: feedback.clone(),
            order_acks: frame.order_acks,
            closures: self.book.closures()[frame.closure_start..].to_vec(),
            ownership: self.roster.records(),
            team: None,
        };
        drop(tracing);
        if let Some(sample) = profiling.and_then(crate::stage_profile::Session::finish)
            && let Some(profile) = self.stage_profile.as_mut()
        {
            let class = if frame.initial || s.tick.0.is_multiple_of(self.config.cadences.execution)
            {
                crate::stage_profile::TickClass::Execution
            } else {
                crate::stage_profile::TickClass::Other
            };
            profile.record(
                class,
                crate::stage_profile::StepMeta {
                    tick: s.tick.0,
                    units: s.units.len(),
                    contacts: s.contacts.len(),
                },
                &sample,
            );
        }
        self.refresh_rescue_evidence(s);
        Ok(BotStep {
            commands: frame.commands,
            decision,
            policy_decision: frame.policy_decision,
        })
    }
}
