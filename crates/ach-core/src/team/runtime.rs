use super::platoon::PlatoonRuntime;
use super::*;
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

#[path = "opening.rs"]
mod opening;
pub use opening::{OpeningAllocationUpdate, PreparedOpeningPlatoon};
#[path = "reserve_runtime.rs"]
mod reserve_runtime;
use reserve_runtime::DeliveryRuntime;
#[path = "rescue_execution.rs"]
mod rescue_execution;
pub use rescue_execution::*;

struct TransferReset {
    token: OwnershipToken,
    deadline: Tick,
    sent: bool,
    canceled: bool,
    cleared: bool,
    failed: bool,
    reported: bool,
}

struct ArrivalProgress {
    platoon: PlatoonId,
    region: Region,
    estimated_tick: Option<Tick>,
    late_reported: bool,
}

/// One authoritative team, with persistent explicitly assigned tactical contexts.
pub struct TeamRuntime {
    rescue_mode: bool,
    rescue_initial_cap: Option<ResourceAmount>,
    rescue_executions: BTreeMap<PlatoonId, RescueExecution>,
    rescue_pending_controls: Vec<CommandProposal>,
    rescue_observation: Option<ActorSnapshot>,
    release_lanes: crate::factory_release_lanes::FactoryReleaseLanes,
    opening: bool,
    /// Only explicit allocation metadata updates opt into priority overrides.
    opening_allocation_priorities: BTreeMap<PlatoonId, u8>,
    next_opening_mission: u64,
    retired_opening_ids: BTreeSet<PlatoonId>,
    retired_opening_missions: Vec<(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )>,
    pending_opening_closures: BTreeMap<PlatoonId, Vec<MissionClosure>>,
    opening_closures: Vec<(PlatoonId, MissionClosure)>,
    config: TeamConfig,
    roster: Roster,
    assignments: TeamAssignments,
    identities: ControllerIds,
    proposals: ProposalIds,
    contexts: BTreeMap<PlatoonId, PlatoonRuntime>,
    squad_opening_choice_seen: bool,
    squad_deferred_choice: crate::squad_policy::DeferredSquadChoice,
    squad_post_contact_spent: bool,
    inflight: BTreeMap<ProposalId, PlatoonId>,
    reset_inflight: BTreeMap<ProposalId, (UnitId, bool)>,
    pending_resets: BTreeMap<UnitId, TransferReset>,
    arrivals: BTreeMap<UnitId, ArrivalProgress>,
    request_times: BTreeMap<(PlatoonId, MissionKey), Tick>,
    history_cursor: usize,
    reserve_owner: Option<ControllerId>,
    reserve_formation: FormationExecutor,
    reserve_scheduler: Scheduler,
    last_tick: Option<Tick>,
    identity: Option<(u8, Point2)>,
    ledger: BudgetLedger,
    /// Present only for `AllocationPolicy::ReserveByDeliveryV1`; every legacy mode keeps `None`.
    delivery: Option<DeliveryRuntime>,
    pub quartermaster: crate::brains::quartermaster::QuartermasterController,
}

impl TeamRuntime {
    /// Current legal own-factory no-parking facts; no ownership is transferred.
    pub fn set_opening_factory_release_lanes(
        &mut self,
        lanes: crate::factory_release_lanes::FactoryReleaseLanes,
    ) -> Result<(), CoreError> {
        self.release_lanes = Default::default();
        lanes.validate()?;
        self.release_lanes = lanes;
        Ok(())
    }
    pub fn new(config: TeamConfig) -> Result<Self, CoreError> {
        config.validate()?;
        Self::with_config(config, false)
    }

    fn with_config(mut config: TeamConfig, opening: bool) -> Result<Self, CoreError> {
        config.platoons.sort_by_key(|p| p.id);
        config.reserve.sort();
        let config_allocation = config.allocation;
        Ok(Self {
            rescue_mode: false,
            rescue_initial_cap: None,
            rescue_executions: Default::default(),
            rescue_pending_controls: Default::default(),
            rescue_observation: None,
            release_lanes: Default::default(),
            opening,
            opening_allocation_priorities: Default::default(),
            next_opening_mission: config.platoons.len() as u64 + 1,
            retired_opening_ids: Default::default(),
            retired_opening_missions: Default::default(),
            pending_opening_closures: Default::default(),
            opening_closures: Default::default(),
            config,
            roster: Default::default(),
            assignments: Default::default(),
            identities: Default::default(),
            proposals: Default::default(),
            contexts: Default::default(),
            squad_opening_choice_seen: false,
            squad_deferred_choice: Default::default(),
            squad_post_contact_spent: false,
            inflight: Default::default(),
            reset_inflight: Default::default(),
            pending_resets: Default::default(),
            arrivals: Default::default(),
            request_times: Default::default(),
            history_cursor: 0,
            reserve_owner: None,
            reserve_formation: Default::default(),
            reserve_scheduler: Default::default(),
            last_tick: None,
            identity: None,
            ledger: Default::default(),
            delivery: config_allocation.delivery_enabled()
                .then(DeliveryRuntime::new),
            quartermaster: Default::default(),
        })
    }
    pub fn roster(&self) -> &Roster {
        &self.roster
    }
    pub fn assignments(&self) -> &TeamAssignments {
        &self.assignments
    }
    /// Explicit parent Operations handoff. The allocator only calls this for
    /// qualified reserve candidates; receiving tactics wait for native resets.
    pub fn transfer_reserve(
        &mut self,
        unit: UnitId,
        destination: PlatoonId,
        tick: Tick,
    ) -> Result<AssignmentTransfer, CoreError> {
        // A manual handoff would bypass the ledgered episode; the mode has no untracked path.
        if self.delivery_active() || self.rescue_mode {
            return Err(CoreError::UnsupportedConstraint);
        }
        if self.last_tick != Some(tick)
            || self.pending_resets.contains_key(&unit)
            || self.assignments.assignment(unit) != Some(None)
        {
            return Err(CoreError::AuthorityViolation);
        }
        let token = self.roster.token(unit).ok_or(CoreError::Missing)?;
        token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?;
        if Some(token.owner) != self.reserve_owner {
            return Err(CoreError::NotOwner);
        }
        let context = self
            .contexts
            .get_mut(&destination)
            .ok_or(CoreError::Missing)?;
        if context.worker.status().terminal()
            || context
                .worker
                .mission()
                .is_none_or(|o| tick >= o.deadline.min(o.expires))
        {
            return Err(CoreError::Expired);
        }
        let owner = context.receive(unit, &mut self.identities, &mut self.assignments)?;
        let assembly = context.spec.assembly_region;
        let transfer = self.assignments.transfer(
            unit,
            token,
            Some(destination),
            owner,
            tick,
            &mut self.roster,
        )?;
        self.pending_resets.insert(
            unit,
            TransferReset {
                token: self.roster.token(unit).ok_or(CoreError::Missing)?,
                deadline: Tick(tick.0.saturating_add(30)),
                sent: false,
                canceled: false,
                cleared: false,
                failed: false,
                reported: false,
            },
        );
        self.arrivals.insert(
            unit,
            ArrivalProgress {
                platoon: destination,
                region: assembly,
                estimated_tick: None,
                late_reported: false,
            },
        );
        Ok(transfer)
    }
    pub fn all_terminal(&self) -> bool {
        !self.opening
            && !self.contexts.is_empty()
            && self.contexts.values().all(|c| c.worker.status().terminal())
            && self.rescue_executions.values().all(|e|e.original.worker.status().terminal())
    }
    pub fn missions(
        &self,
    ) -> Vec<(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )> {
        self.contexts
            .iter()
            .filter_map(|(&id, c)| {
                c.worker
                    .mission()
                    .cloned()
                    .map(|order| (id, order, c.worker.status(), c.worker.status_reason()))
            })
            .collect()
    }
    pub fn formation_profile(&self) -> (u128, u128, u64, u64) {
        self.contexts
            .values()
            .map(|c| c.worker.formation_profile())
            .fold((0, 0, 0, 0), |a, b| {
                (a.0 + b.0, a.1 + b.1, a.2 + b.2, a.3 + b.3)
            })
    }
    fn initialize(&mut self, s: &ActorSnapshot) -> Result<(), CoreError> {
        let expected: BTreeSet<_> = self
            .config
            .platoons
            .iter()
            .flat_map(|p| p.members.iter())
            .chain(self.config.reserve.iter())
            .copied()
            .collect();
        let actual: BTreeSet<_> = s
            .units
            .iter()
            .filter(|u| u.role == UnitRole::Combat && u.active && u.health > 0.)
            .map(|u| u.id)
            .collect();
        if let Some(cap)=self.rescue_initial_cap {
            let total=actual.iter().map(|id|s.own(*id).and_then(|u|s.profiles.get(&u.definition)).map(|p|p.cost)
                .ok_or(CoreError::Missing)).collect::<Result<Vec<_>,_>>()?.iter()
                .fold(ResourceAmount::default(),|sum,value|sum.plus(*value));
            if !total.valid() || !cap.covers(total) {return Err(CoreError::BudgetUnavailable);}
        }
        if (!self.opening && actual != expected) || (self.opening && !expected.is_subset(&actual)) {
            return Err(CoreError::AuthorityViolation);
        }
        for p in &self.config.platoons {
            if self.rescue_mode && p.settings.mission == MissionKind::Withdraw {
                continue;
            }
            if self.opening && p.settings.mission == MissionKind::Hold {
                continue;
            }
            let target = p.settings.target.ok_or(CoreError::InvalidTarget)?;
            let position = if p.settings.mission == MissionKind::Defend {
                s.own(target)
                    .filter(|u| {
                        u.active
                            && u.health > 0.
                            && u.role != UnitRole::Combat
                            && (u.speed == 0. || (self.opening && u.role == UnitRole::Builder))
                    })
                    .map(|u| u.position)
            } else {
                s.current_contacts()
                    .find(|c| c.id == target)
                    .map(|c| c.position)
            }
            .ok_or(CoreError::InvalidTarget)?;
            if !p.objective_region.contains(position) {
                return Err(CoreError::InvalidTarget);
            }
        }
        let mut roster = Roster::default();
        let mut assignments = TeamAssignments::default();
        let mut identities = ControllerIds::default();
        let mut contexts = BTreeMap::new();
        let reserve_owner = identities.allocate()?;
        assignments.bind_controller(reserve_owner, None)?;
        for (index, spec) in self.config.platoons.iter().enumerate() {
            let mut context = PlatoonRuntime::new_with_loss_cap(
                spec.clone(),
                MissionId(index as u64 + 1),
                &mut identities,
                &mut assignments,
                &mut roster,
                s,
                self.opening,
                self.rescue_initial_cap.map(|cap|cap.metal),
            )?;
            if self.opening {
                context.worker.enable_opening_wait_for_reserves()?;
            }
            if self.rescue_mode {
                context.worker.bind_team_rescue_reach_names(&context.spec.members)?;
            }
            contexts.insert(spec.id, context);
        }
        let reserves: Vec<_> = if self.opening {
            actual
                .difference(
                    &self
                        .config
                        .platoons
                        .iter()
                        .flat_map(|p| p.members.iter())
                        .copied()
                        .collect(),
                )
                .copied()
                .collect()
        } else {
            self.config.reserve.clone()
        };
        for id in reserves {
            roster.insert(id, reserve_owner, UnitRole::Combat)?;
            assignments.register(id, None, &roster)?;
        }
        for unit in s.units.iter().filter(|u| u.role != UnitRole::Combat) {
            roster.insert(unit.id, ControllerId(3), unit.role)?;
        }
        let mut ledger = BudgetLedger::default();
        let expires = self
            .config
            .platoons
            .iter()
            .map(|p| p.settings.expires)
            .max()
            .or(if self.opening {
                Some(Tick(u64::MAX))
            } else {
                None
            })
            .ok_or(CoreError::Missing)?;
        ledger.grant(Authorization {
            id: AuthorizationId(1),
            limit: self.config.budget,
            expires,
        })?;
        self.roster = roster;
        self.assignments = assignments;
        self.identities = identities;
        self.contexts = contexts;
        self.reserve_owner = Some(reserve_owner);
        self.ledger = ledger;
        if self.opening {
            // Opening membership is authoritative in TeamAssignments, not an
            // initial supplied-force list that becomes stale after production.
            self.config.reserve.clear();
        }
        Ok(())
    }
    pub fn step(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<TeamStep, CoreError> {
        self.execute(s, feedback, false, &[])
    }

    /// Step an opening team with mission-bound allocation metadata already
    /// applied for this observation. Validation of the entire batch precedes
    /// ownership, delivery, and reserve allocation for the new tick.
    pub fn step_with_opening_allocation(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        updates: &[OpeningAllocationUpdate],
    ) -> Result<TeamStep, CoreError> {
        if !self.opening {
            return Err(CoreError::AuthorityViolation);
        }
        self.execute(s, feedback, false, updates)
    }
    pub fn observe_final(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<TeamDecision, CoreError> {
        self.execute(s, feedback, true, &[]).map(|out| out.decision)
    }

    fn execute(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        final_observation: bool,
        opening_updates: &[OpeningAllocationUpdate],
    ) -> Result<TeamStep, CoreError> {
        s.validate()?;
        if self
            .identity
            .is_some_and(|identity| identity != (s.side, s.map_size))
        {
            return Err(CoreError::InvalidInput);
        }
        if self.last_tick.is_some_and(|t| s.tick <= t) {
            return Err(CoreError::InvalidInput);
        }
        if !opening_updates.is_empty() {
            self.apply_opening_allocation_batch(opening_updates, s.tick)?;
        }
        if self.reserve_owner.is_none() {
            self.initialize(s)?;
        }
        self.release_lanes = self.release_lanes.current(s);
        self.last_tick = Some(s.tick);
        self.identity = Some((s.side, s.map_size));
        let mut operations = vec![];
        // Delivery observations must see ownership before synchronize_units can drop a dead unit's token.
        let delivery_pre = self.delivery_pre_tokens();
        self.synchronize_units(s, &mut operations)?;
        let mut by_platoon: BTreeMap<PlatoonId, Vec<CommandResult>> = BTreeMap::new();
        let mut delivery_feedback = vec![];
        for result in &feedback.commands {
            if let Some(control) = self.delivery_route_result(result) {
                delivery_feedback.push(control);
            } else if let Some((unit, cancel)) = self.reset_inflight.remove(&result.proposal) {
                if let Some(reset) = self.pending_resets.get_mut(&unit) {
                    if !result.accepted || s.tick >= reset.deadline {
                        reset.failed = true;
                    } else if cancel {
                        reset.canceled = true;
                    } else {
                        reset.cleared = true;
                    }
                }
            } else if let Some(platoon) = self.inflight.remove(&result.proposal) {
                by_platoon.entry(platoon).or_default().push(result.clone());
            } else {
                let _ = self.reserve_scheduler.acknowledge(result.clone());
            }
        }
        let ready: Vec<_> = self
            .pending_resets
            .iter()
            .filter_map(|(&unit, r)| (r.canceled && r.cleared && !r.failed).then_some(unit))
            .collect();
        for unit in ready {
            self.pending_resets.remove(&unit);
            operations.push(operation(
                s.tick,
                "transfer_ready",
                Some(unit),
                "native movement/fire reset acknowledged",
            ));
        }
        for (&unit, r) in &mut self.pending_resets {
            if s.tick >= r.deadline {
                r.failed = true;
            }
            if r.failed && !r.reported {
                r.reported = true;
                operations.push(operation(
                    s.tick,
                    "transfer_blocked",
                    Some(unit),
                    "native reset rejected or acknowledgment unavailable",
                ));
            }
        }
        let mut commands = vec![];
        let mut decisions = vec![];
        self.rescue_observe(s,feedback,&mut operations);
        if !final_observation {
            commands.extend(self.take_prepared_rescue_controls(s.tick)?);
            commands.extend(self.reset_commands(s)?);
        }
        // Explicit own-unit lifecycle facts (ACH-1222) are validated against THIS snapshot before the delivery
        // frame reads them, so an own loss is certified in the same step the unit first goes missing.
        if let Some(delivery) = self.delivery.as_mut() {
            let summary = delivery.own_losses.ingest(s, &feedback.own_lifecycle);
            if summary != Default::default() {
                operations.push(operation(
                    s.tick,
                    "own_lifecycle",
                    None,
                    &format!(
                        "destroyed={} reclaimed={} duplicate={} refused={}",
                        summary.destroyed, summary.reclaimed, summary.duplicate, summary.refused
                    ),
                ));
            }
        }
        // ReserveByDeliveryV1: one prepared interval step BEFORE any tactical generation, so a unit that is
        // pending delivery, quarantined, or joined this very tick never reaches a receiver's planners.
        commands.extend(self.delivery_step(
            s,
            &delivery_pre,
            delivery_feedback,
            final_observation,
            &mut operations,
        )?);
        let delivery_gate = self.delivery_gated(s.tick);
        let rescue_gate = self.rescue_gated();
        for (&id, context) in &mut self.contexts {
            let assigned = self
                .assignments
                .members(Some(id))
                .into_iter()
                .filter(|u| s.own(*u).is_some_and(|u| u.active && u.health > 0.))
                .filter(|u| !delivery_gate.contains(u))
                .collect();
            let mut binding = context.binding(assigned);
            binding.blocked = self.pending_resets.keys().copied().collect();
            binding.blocked.extend(rescue_gate.iter().copied());
            context.worker.update_binding(binding);
            context
                .worker
                .set_opening_factory_release_lanes(self.release_lanes.clone());
            let local = AdapterFeedback {
                commands: by_platoon.remove(&id).unwrap_or_default(),
                production: vec![],
                destructions: if context.spec.settings.destruction_evidence
                    == DestructionEvidence::Witnessed
                {
                    feedback.destructions.clone()
                } else {
                    vec![]
                },
                own_lifecycle: vec![],
            };
            context.worker.squad_opening_choice_seen = self.squad_opening_choice_seen;
            context.worker.squad_deferred_choice = self.squad_deferred_choice;
            context.worker.squad_post_contact_spent = self.squad_post_contact_spent;
            let step = self.proposals.using_counter(|counter| {
                context.worker.step_subordinate(
                    s,
                    &local,
                    &mut self.roster,
                    counter,
                    final_observation,
                )
            });
            self.squad_opening_choice_seen = context.worker.squad_opening_choice_seen;
            self.squad_deferred_choice = context.worker.squad_deferred_choice;
            self.squad_post_contact_spent = context.worker.squad_post_contact_spent;
            let mut step = step?;
            if let Some(mut closures) = self.pending_opening_closures.remove(&id) {
                closures.append(&mut step.decision.closures);
                step.decision.closures = closures;
            }
            for command in &step.commands {
                self.roster.authorize(command)?;
                if self.assignments.assignment(command.command.unit()) != Some(Some(id)) {
                    return Err(CoreError::AuthorityViolation);
                }
                self.inflight.insert(command.id, id);
            }
            commands.extend(step.commands);
            decisions.push(PlatoonDecision {
                platoon: id,
                decision: step.decision,
                squad_owners: context
                    .owners
                    .iter()
                    .map(|(&squad, &owner)| PlatoonSquadOwner { squad, owner })
                    .collect(),
                scout_owner: context.scout_owner,
            });
        }
        if !final_observation
            && self.config.allocation == AllocationPolicy::ReserveByShortfall
            && s.tick.0.is_multiple_of(self.config.operations_interval)
        {
            self.allocate(s, &mut operations)?;
        }
        if !final_observation {
            // Allocation sees the current legal reports, then resets new owners.
            // No recipient can emit tactics for a newly transferred unit this tick.
            commands.extend(self.reset_commands(s)?);
            commands.extend(self.hold_reserve(s, &mut operations)?);
        }
        self.observe_arrivals(s, &mut operations);
        let assignments = self.assignment_views(s);
        let transfers = self.assignments.history()[self.history_cursor..].to_vec();
        self.history_cursor = self.assignments.history().len();
        if self.rescue_mode {self.rescue_observation=Some(s.clone());}
        Ok(TeamStep {
            commands,
            decision: TeamDecision {
                tick: s.tick,
                side: s.side,
                operations,
                platoons: decisions,
                transfers,
                assignments,
                reserve_delivery: self.delivery.as_ref().and_then(|d| d.report.clone()),
                rescue: (!self.rescue_executions.is_empty()).then(||self.rescue_reports()),
            },
        })
    }

    fn allocate(
        &mut self,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let missions = self.missions();
        let mut qualification = if self.opening {
            super::qualification::qualify_opening_reserves(
                &self.config,
                &self.assignments,
                s,
                &missions,
                &self.opening_allocation_priorities,
            )?
        } else {
            qualify_reserves(&self.config, &self.assignments, s, &missions)?
        };
        if self.opening {
            qualification
                .candidates
                .retain(|candidate| !self.pending_resets.contains_key(&candidate.unit));
        }
        let active: BTreeSet<_> = missions
            .iter()
            .filter(|(_, order, status, _)| {
                !status.terminal() && s.tick < order.deadline.min(order.expires)
            })
            .map(|(id, order, _, _)| (*id, order.key()))
            .collect();
        let unmet: BTreeSet<_> = qualification
            .requests
            .iter()
            .map(|r| (r.platoon, r.mission))
            .collect();
        self.request_times.retain(|key, _| {
            active.contains(key)
                && (unmet.contains(key)
                    || qualification
                        .blockers
                        .iter()
                        .any(|(platoon, _, _)| *platoon == key.0))
        });
        for request in &mut qualification.requests {
            request.issued = *self
                .request_times
                .entry((request.platoon, request.mission))
                .or_insert(s.tick);
        }

        for (platoon, unit, why) in &qualification.blockers {
            events.push(operation(
                s.tick,
                "reserve_blocked",
                Some(*unit),
                &format!("platoon {}: {}", platoon.0, why),
            ));
        }
        let allocations = super::operations::allocate_reserves(
            &qualification.requests,
            &qualification.candidates,
        )?;
        for request in &qualification.requests {
            events.push(DecisionEvent {
                tier: Tier::Operations,
                event: "reserve_request".into(),
                mission: Some(request.mission),
                unit: None,
                detail: format!(
                    "platoon {} source-value shortfall {:.3}, requested tick {}",
                    request.platoon.0, request.shortfall, request.issued.0
                ),
            });
        }
        for allocation in &allocations {
            let estimate = qualification
                .candidates
                .iter()
                .find(|c| c.unit == allocation.unit && c.platoon == allocation.platoon)
                .ok_or(CoreError::Missing)?
                .eta_seconds;
            self.transfer_reserve(allocation.unit, allocation.platoon, s.tick)?;
            if let Some(progress) = self.arrivals.get_mut(&allocation.unit) {
                progress.estimated_tick = Some(Tick(
                    s.tick.0.saturating_add((estimate * 30.).ceil() as u64),
                ));
            }
            events.push(DecisionEvent {
                tier: Tier::Operations,
                event: "reserve_transfer".into(),
                mission: Some(allocation.mission),
                unit: Some(allocation.unit),
                detail: format!(
                    "platoon {} credited source value {:.3}; public route ETA {:.3}s; native reset and observed assembly arrival separate",
                    allocation.platoon.0, allocation.credited_value, estimate
                ),
            });
        }
        for request in &qualification.requests {
            let credited: f64 = allocations
                .iter()
                .filter(|a| a.platoon == request.platoon)
                .map(|a| a.credited_value)
                .sum();
            if credited >= request.shortfall {
                self.request_times
                    .remove(&(request.platoon, request.mission));
            }
            if credited < request.shortfall {
                events.push(DecisionEvent{tier:Tier::Operations,event:"reserve_blocked".into(),mission:Some(request.mission),unit:None,detail:format!("platoon {} residual source-value shortfall {:.3}; no remaining qualified reserve",request.platoon.0,request.shortfall-credited)});
            }
        }
        Ok(())
    }

    fn observe_arrivals(&mut self, s: &ActorSnapshot, events: &mut Vec<DecisionEvent>) {
        let mut done = vec![];
        for (&unit, progress) in &mut self.arrivals {
            let Some(own) = s.own(unit).filter(|u| u.active && u.health > 0.) else {
                events.push(operation(
                    s.tick,
                    "reserve_arrival_lost",
                    Some(unit),
                    &format!(
                        "platoon {} reinforcement lost before assembly arrival",
                        progress.platoon.0
                    ),
                ));
                done.push(unit);
                continue;
            };
            if progress.region.contains(own.position) {
                events.push(operation(s.tick,"reserve_arrived",Some(unit),&format!("platoon {} observed inside assembly at tick {}; native reset status separate",progress.platoon.0,s.tick.0)));
                done.push(unit);
            } else if !progress.late_reported
                && progress.estimated_tick.is_some_and(|tick| s.tick > tick)
            {
                progress.late_reported = true;
                events.push(operation(s.tick,"reserve_eta_elapsed",Some(unit),&format!("platoon {} has not reached assembly by its public route estimate; not credited as arrived",progress.platoon.0)));
            }
        }
        for unit in done {
            self.arrivals.remove(&unit);
        }
    }

    fn assignment_views(&self, s: &ActorSnapshot) -> Vec<TeamUnitAssignment> {
        let mut result = vec![];
        let rescue_gate=self.rescue_gated();
        let mut platoons: Vec<_> = std::iter::once(None)
            .chain(self.contexts.keys().copied().map(Some))
            .collect();
        if self.opening {
            // Lost members of retired contexts stay in the accounting channel.
            platoons.extend(self.retired_opening_ids.iter().copied().map(Some));
        }
        for platoon in platoons {
            for unit in self.assignments.members(platoon) {
                let alive = s.own(unit).is_some_and(|u| u.active && u.health > 0.);
                result.push(TeamUnitAssignment {
                    unit,
                    platoon,
                    state: if !alive {
                        TeamAssignmentState::Lost
                    } else if self.pending_resets.contains_key(&unit)
                        || rescue_gate.contains(&unit)
                        || self
                            .delivery
                            .as_ref()
                            .is_some_and(|d| d.gated.contains(&unit))
                    {
                        TeamAssignmentState::Transferring
                    } else if platoon.is_some() {
                        TeamAssignmentState::Assigned
                    } else {
                        TeamAssignmentState::Reserve
                    },
                });
            }
        }
        result.sort_by_key(|r| r.unit);
        result
    }

    fn synchronize_units(
        &mut self,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let alive: BTreeSet<_> = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.)
            .map(|u| u.id)
            .collect();
        for record in self.roster.records() {
            if !alive.contains(&record.unit) {
                self.roster.remove(record.unit);
                self.pending_resets.remove(&record.unit);
                for c in self.contexts.values_mut() {
                    c.remove(record.unit);
                }
            }
        }
        for u in s.units.iter().filter(|u| u.active && u.health > 0.) {
            if self.roster.token(u.id).is_some() {
                continue;
            }
            // A delivery episode that already closed keeps its outcome. A unit that reappears must not be
            // re-registered (that would duplicate its assignment) nor regain a token: it stays quarantined.
            if self.delivery_retains(u.id) || self.rescue_retains(u.id) {
                continue;
            }
            if u.role == UnitRole::Combat {
                let owner = self.reserve_owner.ok_or(CoreError::Missing)?;
                self.roster.insert(u.id, owner, u.role)?;
                self.assignments.register(u.id, None, &self.roster)?;
                events.push(operation(
                    s.tick,
                    "new_unit_reserved",
                    Some(u.id),
                    "unassigned owned combat unit entered explicit reserve",
                ));
            } else {
                self.roster.insert(u.id, ControllerId(3), u.role)?;
            }
        }
        Ok(())
    }

    fn reset_commands(&mut self, s: &ActorSnapshot) -> Result<Vec<CommandProposal>, CoreError> {
        let mut commands = vec![];
        for (&unit, reset) in &mut self.pending_resets {
            if reset.sent || reset.failed {
                continue;
            }
            for (cancel, command) in [
                (true, CoreCommand::CancelOrders { unit }),
                (false, CoreCommand::SetFireTarget { unit, target: None }),
            ] {
                let p = CommandProposal {
                    id: self.proposals.allocate()?,
                    owner: reset.token.owner,
                    epoch: reset.token.epoch,
                    mission: None,
                    valid_until: reset.deadline,
                    command,
                };
                self.roster.authorize(&p)?;
                self.reset_inflight.insert(p.id, (unit, cancel));
                commands.push(p);
            }
            reset.sent = true;
        }
        let _ = s;
        Ok(commands)
    }

    fn hold_reserve(
        &mut self,
        s: &ActorSnapshot,
        operations: &mut Vec<DecisionEvent>,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        let members: Vec<_> = self
            .assignments
            .members(None)
            .into_iter()
            .filter(|id| !self.pending_resets.contains_key(id))
            .filter(|id| s.own(*id).is_some_and(|u| u.active && u.health > 0.))
            .collect();
        if members.is_empty() {
            return Ok(vec![]);
        }
        let region = self.config.reserve_region;
        let assignment = SquadAssignment {
            units: members.clone(),
            key: MissionKey {
                id: MissionId(0),
                revision: 1,
            },
            squad: SquadId(0),
            revision: 1,
            kind: MissionKind::Hold,
            anchor: region.center,
            region,
            rally: region.center,
            target: None,
            deadline: Tick(u64::MAX),
            expires: Tick(u64::MAX),
            may_retreat: false,
            preset_revision: 1,
        };
        self.reserve_formation
            .select(FormationMode::Hold, &assignment, &members, s.tick);
        let formation = self.reserve_formation.execute(s);
        let owner = self.reserve_owner.ok_or(CoreError::Missing)?;
        let mut proposals = self.proposals.using_counter(|counter| {
            Ok(crate::brains::unit::UnitExecutor.propose(
                &formation,
                &mut crate::brains::unit::ExecutionContext {
                    roster: &self.roster,
                    expected_owner: owner,
                    mission: None,
                    valid_until: Tick(s.tick.0.saturating_add(30)),
                    next_id: counter,
                },
            ))
        })?;
        let blocked = crate::factory_release_lanes::adjust_reserve_stations(
            s,
            region,
            &self.release_lanes,
            &mut proposals,
        );
        for unit in blocked {
            operations.push(operation(
                s.tick,
                "factory_release_lane_station_blocked",
                Some(unit),
                "reserve owner found no proven clear station; retained obstruction, requested stop",
            ));
        }
        if self.delivery.is_some() {
            for proposal in &mut proposals {
                let unit=proposal.command.unit();
                if !reserve_delivery_geometry::startup_motion_known(s,unit) {
                    proposal.command=CoreCommand::CancelOrders {unit};
                    operations.push(operation(s.tick,"reserve_motion_pending",Some(unit),
                        "drive scalar unknown; reserve owner requested native braking before admission"));
                }
            }
        }
        for p in proposals {
            self.reserve_scheduler.submit(p);
        }
        Ok(self.reserve_scheduler.drain(s.tick, &self.roster))
    }
}

fn operation(_tick: Tick, name: &str, unit: Option<UnitId>, detail: &str) -> DecisionEvent {
    DecisionEvent {
        tier: Tier::Operations,
        event: name.into(),
        mission: None,
        unit,
        detail: detail.into(),
    }
}

#[cfg(test)]
mod release_lane_tests {
    use super::*;

    #[test]
    fn reserve_release_lane_never_moves_a_pending_reset_member() {
        let (s, lanes) = crate::factory_release_lanes::tests::captured_release_fixture();
        let mut team = TeamRuntime::new_opening(TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: Region {
                center: s.units[0].position,
                radius: 256.,
            },
            allocation: AllocationPolicy::Fixed,
            operations_interval: 15,
            budget: ResourceAmount::default(),
        })
        .unwrap();
        team.initialize(&s).unwrap();
        team.set_opening_factory_release_lanes(lanes).unwrap();
        let token = team.roster.token(UnitId(1)).unwrap();
        team.pending_resets.insert(
            UnitId(1),
            TransferReset {
                token,
                deadline: Tick(9030),
                sent: false,
                canceled: false,
                cleared: false,
                failed: false,
                reported: false,
            },
        );
        let mut events = vec![];
        assert!(team.hold_reserve(&s, &mut events).unwrap().is_empty());
        assert_eq!(team.roster.token(UnitId(1)).unwrap(), token);
        assert!(events.is_empty());
    }
}
