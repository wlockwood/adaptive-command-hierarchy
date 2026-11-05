//! Named rescue children committed with the authoritative team objects.
//! The original context is retained separately and never credited from child arrival.
use super::*;
use crate::team::rescue_evidence::{CapturedRescueEvidence, OriginalRescueObligation};
use crate::team::rescue_parent::{ParentDecision, ParentResponse};

#[derive(Clone, Copy, Debug)]
pub struct RescueGroupOrder {
    pub platoon: PlatoonId,
    pub arrival: Region,
    pub deadline: Tick,
    pub expires: Tick,
}

pub(super) struct RescueExecution {
    pub(super) original: PlatoonRuntime,
    seal: OriginalRescueObligation,
    authorization: AuthorizationId,
    child: PlatoonId,
    residual: PlatoonId,
    tokens: BTreeMap<UnitId, OwnershipToken>,
    released: BTreeSet<UnitId>,
    until: Tick,
    reset_ready: bool,
    stopped: bool,
    cleanup_started: bool,
    ended_groups: BTreeSet<PlatoonId>,
    cleanup_units: BTreeSet<UnitId>,
    losses: crate::own_lifecycle::OwnLossLedger,
    report: RescueExecutionReport,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RescueExecutionReport {
    pub original: MissionKey,
    pub authorization: AuthorizationId,
    pub child: MissionKey,
    pub residual: MissionKey,
    pub released: Vec<UnitId>,
    pub abandoned_protected: Vec<UnitId>,
    pub abandoned_value: ResourceAmount,
    pub full_replacement_cap: ResourceAmount,
    pub certified_loss: ResourceAmount,
    pub child_arrived: Vec<UnitId>,
    pub certified_lost: Vec<UnitId>,
    pub unavailable: Vec<UnitId>,
    pub reclaimed: Vec<UnitId>,
    pub child_authority_closed: bool,
    pub residual_authority_closed: bool,
    pub native_reset_pending: Vec<UnitId>,
    pub native_reset_failed: Vec<UnitId>,
    pub original_closure: Option<MissionClosure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residual_loss_closure: Option<MissionClosure>,
    pub reset_ready: bool,
    pub stopped: bool,
    pub reason: Option<String>,
}

#[must_use = "commit the prepared split or drop it to leave every live object unchanged"]
pub struct PreparedRescueSplit<'a> {
    team: &'a mut TeamRuntime,
    source: PlatoonId,
    child: PlatoonRuntime,
    residual: PlatoonRuntime,
    seal: OriginalRescueObligation,
    authorization: AuthorizationId,
    roster: Roster,
    assignments: TeamAssignments,
    identities: ControllerIds,
    proposals: ProposalIds,
    controls: Vec<CommandProposal>,
    config: TeamConfig,
    next_mission: u64,
    resets: Vec<(UnitId, TransferReset)>,
    report: RescueExecutionReport,
    until: Tick,
}
impl PreparedRescueSplit<'_> {
    /// Every fallible check and worker construction ran against private drafts.
    /// This exclusive borrow makes the prepared source impossible to change.
    pub fn commit(self) {
        let Self {
            team,
            source,
            child,
            residual,
            seal,
            authorization,
            roster,
            assignments,
            identities,
            proposals,
            controls,
            config,
            next_mission,
            resets,
            report,
            until,
        } = self;
        let original = team
            .contexts
            .remove(&source)
            .expect("exclusively prepared source");
        let tokens = resets
            .iter()
            .map(|(unit, reset)| (*unit, reset.token))
            .collect();
        let execution = RescueExecution {
            original,
            seal,
            authorization,
            child: child.spec.id,
            residual: residual.spec.id,
            tokens,
            released: report.released.iter().copied().collect(),
            until,
            reset_ready: false,
            stopped: false,
            cleanup_started: false,
            ended_groups: Default::default(),
            cleanup_units: Default::default(),
            losses: Default::default(),
            report,
        };
        team.contexts.insert(child.spec.id, child);
        team.contexts.insert(residual.spec.id, residual);
        team.roster = roster;
        team.assignments = assignments;
        team.identities = identities;
        team.config = config;
        team.proposals = proposals;
        team.rescue_pending_controls.extend(controls);
        team.next_opening_mission = next_mission;
        team.pending_resets.extend(resets);
        team.rescue_executions.insert(source, execution);
    }
}

impl TeamRuntime {
    /// Consume committed transfers for same-step host reporting. Direct Core
    /// callers may instead leave them for the next ordinary team observation.
    pub fn take_rescue_transfers(
        &mut self,
        now: Tick,
    ) -> Result<Vec<AssignmentTransfer>, CoreError> {
        if !self.rescue_mode || self.last_tick != Some(now) {
            return Err(CoreError::AuthorityViolation);
        }
        let transfers = self.assignments.history()[self.history_cursor..].to_vec();
        self.history_cursor = self.assignments.history().len();
        Ok(transfers)
    }
    /// Commands were allocated and authorized on the private transaction draft.
    /// Taking them marks actual dispatch; unmatched pre-dispatch ACKs are ignored.
    pub fn take_prepared_rescue_controls(
        &mut self,
        now: Tick,
    ) -> Result<Vec<CommandProposal>, CoreError> {
        if self.last_tick != Some(now) {
            return Err(CoreError::AuthorityViolation);
        }
        let mut controls = std::mem::take(&mut self.rescue_pending_controls);
        controls.retain(|proposal| {
            now < proposal.valid_until
                && self.roster.authorize(proposal).is_ok()
                && self
                    .pending_resets
                    .get(&proposal.command.unit())
                    .is_some_and(|reset| {
                        reset.sent
                            && reset.deadline == proposal.valid_until
                            && reset.token.owner == proposal.owner
                            && reset.token.epoch == proposal.epoch
                    })
        });
        for proposal in &controls {
            self.reset_inflight.insert(
                proposal.id,
                (
                    proposal.command.unit(),
                    matches!(proposal.command, CoreCommand::CancelOrders { .. }),
                ),
            );
        }
        Ok(controls)
    }
    pub fn rescue_reports(&self) -> Vec<RescueExecutionReport> {
        self.rescue_executions
            .values()
            .map(|e| e.report.clone())
            .collect()
    }
    pub fn rescue_current_assignments(
        &self,
        s: &ActorSnapshot,
    ) -> Result<Vec<TeamUnitAssignment>, CoreError> {
        if !self.rescue_mode
            || self.last_tick != Some(s.tick)
            || self.rescue_observation.as_ref() != Some(s)
        {
            return Err(CoreError::AuthorityViolation);
        }
        Ok(self.assignment_views(s))
    }
    pub(super) fn rescue_gated(&self) -> BTreeSet<UnitId> {
        self.rescue_executions
            .values()
            .flat_map(|e| {
                e.tokens.keys().copied().filter(|unit| {
                    e.stopped
                        || !e.reset_ready
                        || e.ended_groups.contains(&if e.released.contains(unit) {
                            e.child
                        } else {
                            e.residual
                        })
                })
            })
            .collect()
    }
    pub(super) fn rescue_retains(&self, unit: UnitId) -> bool {
        self.rescue_executions
            .values()
            .any(|e| e.tokens.contains_key(&unit))
    }
    pub(super) fn rescue_observe(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        events: &mut Vec<DecisionEvent>,
    ) {
        for execution in self.rescue_executions.values_mut() {
            let record = &mut execution.report;
            if record.original_closure.is_none() {
                match execution.seal.observe_original_reach(s) {
                    Ok(progress) => {
                        if let Some(closure) = progress.terminal {
                            if execution
                                .original
                                .worker
                                .close_team_rescue_original(closure.clone())
                                .is_ok()
                            {
                                events.push(operation(
                                    s.tick,
                                    "rescue_original_closed",
                                    None,
                                    &format!("{:?}", closure),
                                ));
                                record.original_closure = Some(closure);
                            }
                        }
                    }
                    Err(_) => {
                        execution.stopped = true;
                        record.reason = Some("original_observation_invalid".into());
                    }
                }
            }
            let own_events = feedback
                .own_lifecycle
                .iter()
                .filter(|e| execution.tokens.contains_key(&e.unit))
                .copied()
                .collect::<Vec<_>>();
            execution.losses.ingest(s, &own_events);
            record.certified_lost = execution
                .seal
                .units()
                .iter()
                .filter(|u| execution.losses.is_destroyed(u.binding.unit))
                .map(|u| u.binding.unit)
                .collect();
            record.certified_loss = execution
                .seal
                .units()
                .iter()
                .filter(|u| execution.losses.is_destroyed(u.binding.unit))
                .fold(ResourceAmount::default(), |sum, u| sum.plus(u.replacement));
            record.unavailable = execution
                .seal
                .units()
                .iter()
                .filter(|u| {
                    s.own(u.binding.unit)
                        .is_none_or(|own| !own.active || own.health <= 0.)
                        && !execution.losses.is_destroyed(u.binding.unit)
                        && !execution.losses.is_reclaimed(u.binding.unit)
                })
                .map(|u| u.binding.unit)
                .collect();
            record.reclaimed = execution
                .seal
                .units()
                .iter()
                .filter(|u| execution.losses.is_reclaimed(u.binding.unit))
                .map(|u| u.binding.unit)
                .collect();
            // Certified death of an explicitly abandoned protected member
            // ends its own residual promise. It cannot revoke the separately
            // accepted survivor mission, nor erase/renew the shared cap.
            let abandoned_loss = record
                .certified_lost
                .iter()
                .any(|u| record.abandoned_protected.contains(u));
            let mut residual_closed_for_loss = false;
            let mut reason = None;
            if abandoned_loss && !execution.ended_groups.contains(&execution.residual) {
                let closed = self
                    .contexts
                    .get_mut(&execution.residual)
                    .and_then(|context| {
                        let mission = context.worker.mission()?.key();
                        let closure = MissionClosure {
                            mission,
                            status: MissionStatus::Failed,
                            reason: TerminalReason::LostForce,
                        };
                        context
                            .worker
                            .close_team_rescue_original(closure.clone())
                            .ok()?;
                        Some(closure)
                    });
                if let Some(closure) = closed {
                    execution.ended_groups.insert(execution.residual);
                    residual_closed_for_loss = true;
                    record.residual_loss_closure = Some(closure);
                } else {
                    reason = Some("residual_loss_closure_failed");
                }
            }
            if s.tick >= execution.until {
                reason = Some("parent_review_expired");
            }
            if !record.unavailable.is_empty() {
                reason = Some("own_member_unavailable");
            }
            if record
                .certified_lost
                .iter()
                .any(|u| !record.abandoned_protected.contains(u))
            {
                reason = Some("certified_own_loss");
            }
            if !record.reclaimed.is_empty() {
                reason = Some("own_member_reclaimed");
            }
            if !record.full_replacement_cap.covers(record.certified_loss) {
                reason = Some("loss_budget_exhausted");
            }
            for sealed in execution.seal.units() {
                let unit = sealed.binding.unit;
                if let Some(own) = s.own(unit).filter(|u| u.active && u.health > 0.) {
                    let destination = if execution.released.contains(&unit) {
                        execution.child
                    } else {
                        execution.residual
                    };
                    if self.roster.token(unit) != execution.tokens.get(&unit).copied()
                        || self.assignments.assignment(unit) != Some(Some(destination))
                        || own.definition != sealed.definition
                        || s.profiles
                            .get(&own.definition)
                            .is_none_or(|p| p.cost != sealed.replacement)
                    {
                        reason = Some("post_transfer_authority_changed");
                    }
                }
                // Only a certified, explicitly abandoned dead member has no
                // remaining native authority to reset. Every live child and
                // residual member still retains the ordinary reset fences.
                if !(record.abandoned_protected.contains(&unit)
                    && execution.losses.is_destroyed(unit))
                    && self.pending_resets.get(&unit).is_some_and(|r| r.failed)
                {
                    reason = Some("native_reset_failed");
                }
            }
            if let Some(reason) = reason {
                if !execution.stopped {
                    events.push(operation(s.tick, "rescue_stopped", None, reason));
                }
                execution.stopped = true;
                record.reason = Some(reason.into());
            }
            if !execution.stopped
                && !execution.reset_ready
                && execution.tokens.keys().all(|unit| {
                    record.abandoned_protected.contains(unit)
                        && execution.losses.is_destroyed(*unit)
                        || !self.pending_resets.contains_key(unit)
                            && self.roster.token(*unit) == execution.tokens.get(unit).copied()
                            && s.own(*unit).is_some_and(|u| u.active && u.health > 0.)
                })
            {
                execution.reset_ready = true;
                record.reset_ready = true;
                events.push(operation(s.tick,"rescue_release_executing",None,"both new-token native reset acknowledgments received for every live named member; certified abandoned dead members hold no remaining residual movement authority"));
            }
            if execution.reset_ready && !execution.stopped && s.tick < execution.until {
                if let Some(context) = self.contexts.get(&execution.child) {
                    if let Some(order) = context.worker.mission() {
                        if let SuccessCondition::Reach { region } = order.success
                            && s.tick < order.deadline.min(order.expires)
                            && !execution.ended_groups.contains(&execution.child)
                        {
                            for &unit in &execution.released {
                                if !record.child_arrived.contains(&unit)
                                    && s.own(unit).is_some_and(|u| {
                                        u.active && u.health > 0. && region.contains(u.position)
                                    })
                                {
                                    record.child_arrived.push(unit);
                                }
                            }
                            record.child_arrived.sort();
                        }
                    }
                }
            }
            // Each independent child retains only its OWN finite authority.
            // Current named Reach catches completion before a worker can issue
            // terminal fallback movement in the same step.
            for group in [execution.child, execution.residual] {
                let Some(context) = self.contexts.get(&group) else {
                    continue;
                };
                let Some(order) = context.worker.mission() else {
                    continue;
                };
                let members = execution
                    .tokens
                    .keys()
                    .copied()
                    .filter(|unit| execution.released.contains(unit) == (group == execution.child))
                    .collect::<Vec<_>>();
                let reached = execution.reset_ready
                    && matches!(order.success,SuccessCondition::Reach {region}
                    if members.iter().all(|unit|s.own(*unit).is_some_and(|u|u.active && u.health>0. && region.contains(u.position))));
                if (residual_closed_for_loss && group == execution.residual)
                    || ((context.worker.status().terminal()
                        || s.tick >= order.deadline.min(order.expires)
                        || reached)
                        && execution.ended_groups.insert(group))
                {
                    events.push(operation(
                        s.tick,
                        "rescue_group_authority_closed",
                        None,
                        &format!(
                            "platoon={}; own finite order ended; certified_abandoned_loss={}; cleanup requested; other child's authority unchanged",
                            group.0,residual_closed_for_loss && group==execution.residual
                        ),
                    ));
                    for unit in members {
                        if !execution.cleanup_units.insert(unit) {
                            continue;
                        }
                        self.reset_inflight.retain(|_, (old, _)| *old != unit);
                        let token = execution.tokens[&unit];
                        if self.roster.token(unit) == Some(token)
                            && s.own(unit).is_some_and(|u| u.active && u.health > 0.)
                        {
                            self.pending_resets.insert(
                                unit,
                                TransferReset {
                                    token,
                                    deadline: Tick(s.tick.0.saturating_add(30)),
                                    sent: false,
                                    canceled: false,
                                    cleared: false,
                                    failed: false,
                                    reported: false,
                                },
                            );
                        } else {
                            self.pending_resets.remove(&unit);
                        }
                    }
                }
            }
            if execution.stopped && !execution.cleanup_started {
                execution.cleanup_started = true;
                for (&unit, &token) in &execution.tokens {
                    if !execution.cleanup_units.insert(unit) {
                        continue;
                    }
                    self.reset_inflight.retain(|_, (old, _)| *old != unit);
                    if self.roster.token(unit) == Some(token)
                        && s.own(unit).is_some_and(|u| u.active && u.health > 0.)
                    {
                        self.pending_resets.insert(
                            unit,
                            TransferReset {
                                token,
                                deadline: Tick(s.tick.0.saturating_add(30)),
                                sent: false,
                                canceled: false,
                                cleared: false,
                                failed: false,
                                reported: false,
                            },
                        );
                    } else {
                        self.pending_resets.remove(&unit);
                    }
                }
            }
            record.stopped = execution.stopped;
            record.reset_ready = execution.reset_ready && !execution.stopped;
            record.child_authority_closed =
                execution.stopped || execution.ended_groups.contains(&execution.child);
            record.residual_authority_closed =
                execution.stopped || execution.ended_groups.contains(&execution.residual);
            record.native_reset_pending = execution
                .tokens
                .keys()
                .copied()
                .filter(|unit| self.pending_resets.contains_key(unit))
                .collect();
            record.native_reset_failed = execution
                .tokens
                .keys()
                .copied()
                .filter(|unit| self.pending_resets.get(unit).is_some_and(|r| r.failed))
                .collect();
        }
    }
    pub fn rescue_capture(
        &self,
        platoon: PlatoonId,
        s: &ActorSnapshot,
    ) -> Result<CapturedRescueEvidence, CoreError> {
        if !self.rescue_mode
            || self.last_tick != Some(s.tick)
            || self.rescue_observation.as_ref() != Some(s)
        {
            return Err(CoreError::AuthorityViolation);
        }
        let context = self.contexts.get(&platoon).ok_or(CoreError::Missing)?;
        let original = context.worker.mission().ok_or(CoreError::Missing)?;
        let cohort = self
            .assignments
            .members(Some(platoon))
            .iter()
            .map(|unit| {
                self.roster
                    .token(*unit)
                    .map(|token| crate::team::rescue_authority::RescueUnitBinding {
                        unit: *unit,
                        token,
                        platoon: Some(platoon),
                        mission_recipient: original.recipient,
                    })
                    .ok_or(CoreError::NotOwner)
            })
            .collect::<Result<Vec<_>, _>>()?;
        context.worker.capture_team_rescue(original, s, &cohort)
    }
    pub fn prepare_survivor_release(
        &mut self,
        platoon: PlatoonId,
        s: &ActorSnapshot,
        evidence: &CapturedRescueEvidence,
        response: ParentResponse,
        child_request: RescueGroupOrder,
        residual_request: RescueGroupOrder,
    ) -> Result<PreparedRescueSplit<'_>, CoreError> {
        if !self.rescue_mode
            || self.last_tick != Some(s.tick)
            || self.rescue_executions.len() >= 32
            || self.rescue_executions.contains_key(&platoon)
            || self.rescue_executions.values().any(|e| {
                e.authorization == response.authorization_id
                    || e.child == platoon
                    || e.residual == platoon
            })
            || child_request.platoon == residual_request.platoon
            || self.contexts.len() > 31
        {
            return Err(CoreError::AuthorityViolation);
        }
        s.validate()?;
        for request in [child_request, residual_request] {
            if request.platoon.0 == 0
                || self.contexts.contains_key(&request.platoon)
                || self.rescue_executions.contains_key(&request.platoon)
                || !request.arrival.valid()
                || request.arrival.radius <= 0.
            {
                return Err(CoreError::InvalidInput);
            }
        }
        let fresh = self.rescue_capture(platoon, s)?;
        evidence
            .revalidate(&fresh, s.tick)
            .map_err(|_| CoreError::Expired)?;
        if evidence
            .cohort()
            .iter()
            .any(|b| self.pending_resets.contains_key(&b.unit))
        {
            return Err(CoreError::AuthorityViolation);
        }
        let source = self.contexts.get(&platoon).ok_or(CoreError::Missing)?;
        let seal = OriginalRescueObligation::seal(
            evidence,
            source.worker.mission_book(),
            &self.assignments,
            &self.roster,
            s.tick,
        )
        .map_err(|_| CoreError::UnsupportedConstraint)?;
        let ParentDecision::Release {
            released,
            abandoned_protected,
            ..
        } = &response.decision
        else {
            return Err(CoreError::UnsupportedConstraint);
        };
        let SuccessCondition::Reach {
            region: original_arrival,
        } = seal.original().success
        else {
            return Err(CoreError::UnsupportedConstraint);
        };
        if residual_request.arrival != original_arrival {
            return Err(CoreError::AuthorityViolation);
        }
        let mut identities = self.identities.clone();
        let child_recipient = identities.allocate()?;
        let residual_recipient = identities.allocate()?;
        let child_mission = MissionId(self.next_opening_mission);
        let residual_mission = MissionId(
            self.next_opening_mission
                .checked_add(1)
                .ok_or(CoreError::InvalidInput)?,
        );
        let next_mission = self
            .next_opening_mission
            .checked_add(2)
            .ok_or(CoreError::InvalidInput)?;
        let value = |released_group: bool| {
            seal.units()
                .iter()
                .filter(|u| released.contains(&u.binding.unit) == released_group)
                .fold(ResourceAmount::default(), |sum, u| sum.plus(u.replacement))
        };
        let make_order =
            |request: RescueGroupOrder, id, recipient, metal| -> Result<MissionOrder, CoreError> {
                let mut order = evidence.active().clone();
                order.id = id;
                order.revision = 1;
                order.recipient = recipient;
                order.roster_revision = order
                    .roster_revision
                    .checked_add(1)
                    .ok_or(CoreError::InvalidInput)?;
                order.issued = s.tick;
                order.deadline = request.deadline;
                order.expires = request.expires;
                order.rally = request.arrival.center;
                order.success = SuccessCondition::Reach {
                    region: request.arrival,
                };
                order.max_expected_loss_metal = metal;
                Ok(order)
            };
        let child_order = make_order(
            child_request,
            child_mission,
            child_recipient,
            value(true).metal,
        )?;
        let residual_order = make_order(
            residual_request,
            residual_mission,
            residual_recipient,
            value(false).metal,
        )?;
        let plan = seal
            .prepare_named_split(
                evidence,
                source.worker.mission_book(),
                &self.assignments,
                &self.roster,
                &response,
                child_order.clone(),
                residual_order.clone(),
                s.tick,
            )
            .map_err(|_| CoreError::AuthorityViolation)?;
        let mut assignments = self.assignments.clone();
        let mut roster = self.roster.clone();
        let make_spec = |request: RescueGroupOrder, members: Vec<UnitId>| {
            let mut spec = source.spec.clone();
            spec.id = request.platoon;
            spec.members = members;
            spec.assembly_region = request.arrival;
            spec.objective_region = request.arrival;
            spec.settings.rally = request.arrival.center;
            spec.settings.arrival_radius = request.arrival.radius;
            spec.settings.deadline = request.deadline;
            spec.settings.expires = request.expires;
            spec
        };
        let mut child = PlatoonRuntime::released_group(
            make_spec(
                child_request,
                plan.released().iter().map(|u| u.binding.unit).collect(),
            ),
            child_order.clone(),
            &mut identities,
            &mut assignments,
            &mut roster,
            s,
        )?;
        let mut residual = PlatoonRuntime::released_group(
            make_spec(
                residual_request,
                plan.retained().iter().map(|u| u.binding.unit).collect(),
            ),
            residual_order.clone(),
            &mut identities,
            &mut assignments,
            &mut roster,
            s,
        )?;
        child
            .worker
            .bind_team_rescue_reach_names(&child.spec.members)?;
        residual
            .worker
            .bind_team_rescue_reach_names(&residual.spec.members)?;
        // Both new MissionBooks have actually accepted these exact parent orders.
        if child.worker.mission() != Some(&child_order)
            || residual.worker.mission() != Some(&residual_order)
        {
            return Err(CoreError::ConflictingRevision);
        }
        let until = response.review_tick.min(response.authorization_expires);
        let reset_deadline =
            Tick(s.tick.0.checked_add(30).ok_or(CoreError::InvalidInput)?).min(until);
        let resets = seal
            .units()
            .iter()
            .map(|u| {
                Ok((
                    u.binding.unit,
                    TransferReset {
                        token: roster.token(u.binding.unit).ok_or(CoreError::Missing)?,
                        deadline: reset_deadline,
                        sent: true,
                        canceled: false,
                        cleared: false,
                        failed: false,
                        reported: false,
                    },
                ))
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        let mut proposals = self.proposals.clone();
        let mut controls = Vec::with_capacity(resets.len() * 2);
        for &(unit, ref reset) in &resets {
            for command in [
                CoreCommand::CancelOrders { unit },
                CoreCommand::SetFireTarget { unit, target: None },
            ] {
                let proposal = CommandProposal {
                    id: proposals.allocate()?,
                    owner: reset.token.owner,
                    epoch: reset.token.epoch,
                    mission: None,
                    valid_until: reset_deadline,
                    command,
                };
                roster.authorize(&proposal)?;
                controls.push(proposal);
            }
        }
        let report = RescueExecutionReport {
            original: seal.original().key(),
            authorization: response.authorization_id,
            child: child_order.key(),
            residual: residual_order.key(),
            released: released.clone(),
            abandoned_protected: abandoned_protected.clone(),
            abandoned_value: plan.abandoned_value(),
            full_replacement_cap: seal.total(),
            certified_loss: Default::default(),
            child_arrived: vec![],
            certified_lost: vec![],
            unavailable: vec![],
            reclaimed: vec![],
            child_authority_closed: false,
            residual_authority_closed: false,
            native_reset_pending: resets.iter().map(|(unit, _)| *unit).collect(),
            native_reset_failed: vec![],
            original_closure: None,
            residual_loss_closure: None,
            reset_ready: false,
            stopped: false,
            reason: None,
        };
        let mut config = self.config.clone();
        config.platoons.retain(|p| p.id != platoon);
        config
            .platoons
            .extend([child.spec.clone(), residual.spec.clone()]);
        config.platoons.sort_by_key(|p| p.id);
        Ok(PreparedRescueSplit {
            team: self,
            source: platoon,
            child,
            residual,
            seal,
            authorization: response.authorization_id,
            roster,
            assignments,
            identities,
            proposals,
            controls,
            config,
            next_mission,
            resets,
            report,
            until,
        })
    }
    /// Explicit single withdrawal context; legacy supplied/opening modes are unchanged.
    pub fn new_withdrawal_rescue(
        spec: PlatoonSpec,
        full_replacement_cap: ResourceAmount,
    ) -> Result<Self, CoreError> {
        if !full_replacement_cap.valid()
            || spec.id.0 == 0
            || spec.settings.mission != MissionKind::Withdraw
            || spec.settings.orderly_withdrawal.is_legacy()
            || spec.settings.target.is_some()
            || spec.members.is_empty()
            || spec.members.len() > 128
            || spec.members.iter().any(|id| id.0 == 0)
            || spec.members.iter().copied().collect::<BTreeSet<_>>().len() != spec.members.len()
            || spec.assembly_region != spec.objective_region
            || !spec.objective_region.valid()
            || spec.objective_region.radius <= 0.
            || spec
                .objective_region
                .center
                .distance(spec.settings.region.center)
                + spec.objective_region.radius
                > spec.settings.region.radius
            || !spec.desired_combat_value.is_finite()
            || spec.desired_combat_value <= 0.
            || spec.settings.request_reinforcement
            || spec.settings.budget != ResourceAmount::default()
            || !spec.settings.scouting.jobs.is_empty()
        {
            return Err(CoreError::UnsupportedConstraint);
        }
        let mut settings = spec.settings.clone();
        settings.rally = spec.assembly_region.center;
        settings.arrival_radius = spec.assembly_region.radius;
        HierarchyBot::new(settings)?;
        let config = TeamConfig {
            schema_version: 1,
            reserve: vec![],
            reserve_region: spec.assembly_region,
            platoons: vec![spec],
            allocation: AllocationPolicy::Fixed,
            operations_interval: 15,
            budget: Default::default(),
        };
        let mut team = Self::with_config(config, false)?;
        team.rescue_mode = true;
        team.rescue_initial_cap = Some(full_replacement_cap);
        Ok(team)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spec() -> PlatoonSpec {
        let settings: BotConfig = serde_json::from_value(serde_json::json!({
            "mission":"withdraw", "platoon_policy":"coordinated", "orderly_withdrawal":"escorted",
            "initial_squad_size":2, "deadline":300, "expires":330,"budget":{"metal":0.,"energy":0.},
            "region":{"center":{"x":512.,"z":512.},"radius":700.},
            "rally":{"x":700.,"z":700.},"arrival_radius":30.
        }))
        .unwrap();
        PlatoonSpec {
            id: PlatoonId(1),
            members: vec![UnitId(1), UnitId(2)],
            priority: 1,
            objective_region: Region {
                center: settings.rally,
                radius: 30.,
            },
            assembly_region: Region {
                center: settings.rally,
                radius: 30.,
            },
            desired_combat_value: 20.,
            settings,
        }
    }
    fn snapshot(tick: u64) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024., 1024.));
        for (id, speed) in [(1, 20.), (2, 80.)] {
            let name = format!("unit{id}");
            let price = ResourceAmount::new(id as f64 * 10., id as f64 * 100.);
            s.profiles.insert(
                name.clone(),
                UnitProfile {
                    name: name.clone(),
                    health: 100.,
                    cost: price,
                    build_time: 1.,
                    build_power: 0.,
                    speed,
                    range: 100.,
                    damage: 10.,
                    role: UnitRole::Combat,
                    build_options: vec![],
                    combat: CombatProfile {
                        radius: 5.,
                        nominal_dps: 10.,
                        ..Default::default()
                    },
                },
            );
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: name,
                position: Point2::new(100. + id as f32 * 50., 100.),
                health: 100.,
                max_health: 100.,
                active: true,
                role: UnitRole::Combat,
                speed,
                range: 100.,
            });
        }
        s
    }
    fn response(e: &CapturedRescueEvidence) -> ParentResponse {
        use crate::team::{
            rescue::UnknownFact::*,
            rescue_parent::{OriginalObjective, UnknownRiskConsent},
        };
        let order = e.active();
        ParentResponse {
            authorization_id: AuthorizationId(5),
            directive_revision: 1,
            assessment_digest: 12,
            parent: order.parent,
            mission: order.key(),
            roster_revision: order.roster_revision,
            cohort: e.cohort().to_vec(),
            mission_expires: order.expires,
            mission_deadline: order.deadline,
            evidence_observed_at: e.observed_at(),
            evidence_expires: e.expires(),
            authorization_expires: Tick(100),
            review_tick: Tick(90),
            decision: ParentDecision::Release {
                released: vec![UnitId(2)],
                abandoned_protected: vec![UnitId(1)],
                consent: Some(UnknownRiskConsent {
                    accepted_unknown: vec![
                        PursuerForce,
                        PursuerPosition,
                        PathSafety,
                        DestinationSupport,
                        SupportArrival,
                        EscapeBounds,
                        LossRisk,
                        LossValue,
                    ],
                }),
            },
            objective: OriginalObjective {
                success: e.original().success.clone(),
                cohort_retained: true,
            },
            prices: e.assessment().source_prices.unwrap(),
            loss_budget: ResourceAmount::new(30., 300.),
        }
    }
    fn destinations() -> (RescueGroupOrder, RescueGroupOrder) {
        (
            RescueGroupOrder {
                platoon: PlatoonId(2),
                arrival: Region {
                    center: Point2::new(600., 600.),
                    radius: 30.,
                },
                deadline: Tick(90),
                expires: Tick(100),
            },
            RescueGroupOrder {
                platoon: PlatoonId(3),
                arrival: Region {
                    center: Point2::new(700., 700.),
                    radius: 30.,
                },
                deadline: Tick(90),
                expires: Tick(100),
            },
        )
    }
    #[test]
    fn split_commit_creates_two_real_workers_and_transfers_named_epochs_atomically() {
        let mut team =
            TeamRuntime::new_withdrawal_rescue(spec(), ResourceAmount::new(30., 300.)).unwrap();
        let s = snapshot(0);
        team.step(&s, &Default::default()).unwrap();
        let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
        let response = response(&e);
        let before = team.roster.records();
        let history = team.assignments.history().len();
        let (child, residual) = destinations();
        let prepared = team
            .prepare_survivor_release(PlatoonId(1), &s, &e, response.clone(), child, residual)
            .unwrap();
        drop(prepared);
        assert_eq!(team.roster.records(), before);
        assert_eq!(team.assignments.history().len(), history);
        team.prepare_survivor_release(PlatoonId(1), &s, &e, response, child, residual)
            .unwrap()
            .commit();
        assert!(!team.contexts.contains_key(&PlatoonId(1)));
        assert_eq!(team.contexts.len(), 2);
        assert_eq!(
            team.assignments.assignment(UnitId(2)),
            Some(Some(PlatoonId(2)))
        );
        assert_eq!(
            team.assignments.assignment(UnitId(1)),
            Some(Some(PlatoonId(3)))
        );
        for old in before {
            assert_eq!(team.roster.token(old.unit).unwrap().epoch, old.epoch + 1);
        }
        assert_eq!(team.pending_resets.len(), 2);
    }
    fn committed() -> (TeamRuntime, ActorSnapshot) {
        let mut team =
            TeamRuntime::new_withdrawal_rescue(spec(), ResourceAmount::new(30., 300.)).unwrap();
        let s = snapshot(0);
        team.step(&s, &Default::default()).unwrap();
        let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
        let (child, residual) = destinations();
        team.prepare_survivor_release(PlatoonId(1), &s, &e, response(&e), child, residual)
            .unwrap()
            .commit();
        (team, s)
    }
    #[test]
    fn certified_abandoned_loss_closes_only_residual_and_child_reaches_under_its_own_authority() {
        let (mut team, mut s) = committed();
        s.tick = Tick(1);
        let resets = team.step(&s, &Default::default()).unwrap().commands;
        s.tick = Tick(2);
        team.step(
            &s,
            &AdapterFeedback {
                commands: resets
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
        assert!(team.rescue_reports()[0].reset_ready);
        s.tick = Tick(3);
        s.units.retain(|u| u.id != UnitId(1));
        let lost = crate::own_lifecycle::OwnLifecycleEvent {
            unit: UnitId(1),
            side: 0,
            tick: Tick(3),
            kind: crate::own_lifecycle::OwnLifecycleKind::Destroyed,
        };
        let step = team
            .step(
                &s,
                &AdapterFeedback {
                    own_lifecycle: vec![lost],
                    ..Default::default()
                },
            )
            .unwrap();
        let report = &team.rescue_reports()[0];
        assert!(
            !report.stopped,
            "an explicitly abandoned protected loss must not cancel the independently authorized surviving child"
        );
        assert!(report.residual_authority_closed);
        assert!(!report.child_authority_closed);
        assert_eq!(report.certified_loss, ResourceAmount::new(10., 100.));
        assert_eq!(report.full_replacement_cap, ResourceAmount::new(30., 300.));
        assert!(step.commands.iter().any(|p| matches!(
            p.command,
            CoreCommand::CombatIntent {
                unit: UnitId(2),
                destination: Some(_),
                ..
            }
        )));
        assert_eq!(
            team.contexts[&PlatoonId(3)].worker.status(),
            MissionStatus::Failed
        );
        s.tick = Tick(4);
        team.step(
            &s,
            &AdapterFeedback {
                own_lifecycle: vec![lost],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            team.rescue_reports()[0].certified_loss,
            ResourceAmount::new(10., 100.)
        );
        s.tick = Tick(5);
        s.units[0].position = Point2::new(600., 600.);
        team.step(&s, &Default::default()).unwrap();
        let report = &team.rescue_reports()[0];
        assert_eq!(report.child_arrived, vec![UnitId(2)]);
        assert!(report.original_closure.is_none());
        assert!(report.child_authority_closed);
        s.tick = Tick(300);
        team.step(&s, &Default::default()).unwrap();
        assert_eq!(
            team.rescue_reports()[0]
                .original_closure
                .as_ref()
                .unwrap()
                .status,
            MissionStatus::Failed
        );
    }
    #[test]
    fn certified_abandoned_loss_before_reset_never_waives_both_live_child_native_answers() {
        let (mut team, mut s) = committed();
        s.tick = Tick(1);
        s.units.retain(|u| u.id != UnitId(1));
        let lost = crate::own_lifecycle::OwnLifecycleEvent {
            unit: UnitId(1),
            side: 0,
            tick: Tick(1),
            kind: crate::own_lifecycle::OwnLifecycleKind::Destroyed,
        };
        let first = team
            .step(
                &s,
                &AdapterFeedback {
                    own_lifecycle: vec![lost],
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!team.rescue_reports()[0].stopped);
        assert!(!team.rescue_reports()[0].reset_ready);
        let controls = first
            .commands
            .iter()
            .filter(|p| p.command.unit() == UnitId(2))
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 2);
        assert!(controls.iter().all(|p| matches!(
            p.command,
            CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
        )));
        s.tick = Tick(2);
        let second = team
            .step(
                &s,
                &AdapterFeedback {
                    commands: vec![CommandResult {
                        proposal: controls[0].id,
                        accepted: true,
                        reason: None,
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(!team.rescue_reports()[0].reset_ready);
        assert!(
            second
                .commands
                .iter()
                .all(|p| !matches!(p.command, CoreCommand::CombatIntent { .. }))
        );
        s.tick = Tick(3);
        team.step(
            &s,
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: controls[1].id,
                    accepted: true,
                    reason: None,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(team.rescue_reports()[0].reset_ready);
        assert!(!team.rescue_reports()[0].stopped);
    }
    #[test]
    fn protected_loss_with_three_named_residual_members_keeps_child_live_through_residual_cleanup()
    {
        for before_reset in [false, true] {
            let mut spec = spec();
            spec.members.extend([UnitId(3), UnitId(4)]);
            let mut s = snapshot(0);
            for (id, speed) in [(3, 60.), (4, 55.)] {
                let mut p = s.profiles["unit2"].clone();
                p.name = format!("unit{id}");
                p.speed = speed;
                p.cost = ResourceAmount::new(id as f64 * 10., id as f64 * 100.);
                let mut u = s.units[1].clone();
                u.id = UnitId(id);
                u.definition = p.name.clone();
                u.speed = speed;
                u.position.x += id as f32 * 50.;
                s.profiles.insert(p.name.clone(), p);
                s.units.push(u);
            }
            let mut team =
                TeamRuntime::new_withdrawal_rescue(spec, ResourceAmount::new(100., 1000.)).unwrap();
            team.step(&s, &Default::default()).unwrap();
            let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
            let mut response = response(&e);
            response.loss_budget = ResourceAmount::new(100., 1000.);
            let (child, residual) = destinations();
            team.prepare_survivor_release(PlatoonId(1), &s, &e, response, child, residual)
                .unwrap()
                .commit();
            if !before_reset {
                s.tick = Tick(1);
                let controls = team.step(&s, &Default::default()).unwrap().commands;
                s.tick = Tick(2);
                team.step(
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
                assert!(team.rescue_reports()[0].reset_ready);
            }
            s.tick = Tick(if before_reset { 1 } else { 3 });
            s.units.retain(|u| u.id != UnitId(1));
            let lost = crate::own_lifecycle::OwnLifecycleEvent {
                unit: UnitId(1),
                side: 0,
                tick: s.tick,
                kind: crate::own_lifecycle::OwnLifecycleKind::Destroyed,
            };
            let step = team
                .step(
                    &s,
                    &AdapterFeedback {
                        own_lifecycle: vec![lost],
                        ..Default::default()
                    },
                )
                .unwrap();
            let mut child_motion = step.commands.iter().any(|p| {
                matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        unit: UnitId(2),
                        destination: Some(_),
                        ..
                    }
                )
            });
            let controls = step
                .commands
                .iter()
                .filter(|p| {
                    matches!(
                        p.command,
                        CoreCommand::CancelOrders { .. }
                            | CoreCommand::SetFireTarget { target: None, .. }
                    )
                })
                .collect::<Vec<_>>();
            for unit in [UnitId(3), UnitId(4)] {
                assert_eq!(
                    controls.iter().filter(|p| p.command.unit() == unit).count(),
                    2
                );
            }
            assert!(!team.rescue_reports()[0].stopped);
            assert!(team.rescue_reports()[0].residual_authority_closed);
            assert!(!team.rescue_reports()[0].child_authority_closed);
            s.tick = Tick(s.tick.0 + 1);
            let cleanup_step = team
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
            child_motion |= cleanup_step.commands.iter().any(|p| {
                matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        unit: UnitId(2),
                        destination: Some(_),
                        ..
                    }
                )
            });
            s.tick = Tick(6);
            let ongoing = team.step(&s, &Default::default()).unwrap();
            let report = &team.rescue_reports()[0];
            assert!(!report.stopped);
            assert!(report.reset_ready);
            assert_eq!(report.certified_loss, ResourceAmount::new(10., 100.));
            assert_eq!(
                report.full_replacement_cap,
                ResourceAmount::new(100., 1000.)
            );
            child_motion |= ongoing.commands.iter().any(|p| {
                matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        unit: UnitId(2),
                        destination: Some(_),
                        ..
                    }
                )
            });
            assert!(
                child_motion,
                "a live child received movement authority after the residual loss; ordinary semantic dedup may suppress later identical proposals"
            );
            assert!(!team.rescue_gated().contains(&UnitId(2)));
            assert!(ongoing.commands.iter().all(|p| !matches!(
                p.command,
                CoreCommand::CombatIntent {
                    unit: UnitId(3) | UnitId(4),
                    ..
                }
            )));
            assert_eq!(
                team.contexts[&PlatoonId(3)].worker.status(),
                MissionStatus::Failed
            );
            s.tick = Tick(7);
            s.units
                .iter_mut()
                .find(|u| u.id == UnitId(2))
                .unwrap()
                .position = Point2::new(600., 600.);
            team.step(&s, &Default::default()).unwrap();
            assert_eq!(team.rescue_reports()[0].child_arrived, vec![UnitId(2)]);
            assert!(team.rescue_reports()[0].original_closure.is_none());
        }
    }
    #[test]
    fn both_native_resets_are_required_before_actual_child_tactics_and_ready_receipt() {
        let (mut team, mut s) = committed();
        s.tick = Tick(1);
        let reset = team.step(&s, &Default::default()).unwrap();
        assert_eq!(reset.commands.len(), 4);
        assert!(reset.commands.iter().all(|p| matches!(
            p.command,
            CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
        )));
        let answers = reset
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect::<Vec<_>>();
        s.tick = Tick(2);
        team.step(
            &s,
            &AdapterFeedback {
                commands: answers,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(team.rescue_reports()[0].reset_ready);
    }
    #[test]
    fn review_expiry_stops_children_and_only_full_original_arrival_closes_original() {
        let (mut team, mut s) = committed();
        s.tick = Tick(90);
        team.step(&s, &Default::default()).unwrap();
        let report = &team.rescue_reports()[0];
        assert!(report.stopped);
        assert!(report.original_closure.is_none());
        assert!(!team.all_terminal());
        s.tick = Tick(300);
        team.step(&s, &Default::default()).unwrap();
        assert_eq!(
            team.rescue_reports()[0]
                .original_closure
                .as_ref()
                .unwrap()
                .status,
            MissionStatus::Failed
        );
    }
    #[test]
    fn late_controller_or_control_allocator_failure_and_stale_epoch_leave_live_objects_unchanged() {
        for failure in 0..3 {
            let mut team =
                TeamRuntime::new_withdrawal_rescue(spec(), ResourceAmount::new(30., 300.)).unwrap();
            let s = snapshot(0);
            team.step(&s, &Default::default()).unwrap();
            match failure {
                0 => team.identities = ControllerIds::new(u64::MAX).unwrap(),
                1 => team.proposals = ProposalIds::new(u64::MAX).unwrap(),
                _ => {
                    let token = team.roster.token(UnitId(2)).unwrap();
                    team.roster.commit_prepared_transfer(
                        UnitId(2),
                        OwnershipToken {
                            owner: token.owner,
                            epoch: u64::MAX,
                        },
                    );
                }
            }
            let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
            let before = team.roster.records();
            let history = team.assignments.history().len();
            let (child, residual) = destinations();
            assert!(
                team.prepare_survivor_release(PlatoonId(1), &s, &e, response(&e), child, residual)
                    .is_err()
            );
            assert_eq!(team.roster.records(), before);
            assert_eq!(team.assignments.history().len(), history);
            assert_eq!(team.contexts.len(), 1);
            assert!(team.rescue_executions.is_empty());
            assert!(team.rescue_pending_controls.is_empty());
        }
    }
    #[test]
    fn changed_post_transfer_epoch_never_dispatches_stale_prepared_controls_or_tactics() {
        let (mut team, mut s) = committed();
        let token = team.roster.token(UnitId(2)).unwrap();
        team.roster
            .transfer(UnitId(2), token, ControllerId(99), Tick(1))
            .unwrap();
        s.tick = Tick(1);
        let step = team.step(&s, &Default::default()).unwrap();
        assert!(step.commands.iter().all(|p| p.command.unit() != UnitId(2)));
        assert!(team.rescue_reports()[0].stopped);
        assert!(!team.rescue_reports()[0].reset_ready);
    }
    #[test]
    fn certified_own_destruction_spends_sealed_value_and_missing_rows_never_become_losses() {
        for certified in [false, true] {
            let (mut team, mut s) = committed();
            s.tick = Tick(1);
            s.units.retain(|u| u.id != UnitId(1));
            let feedback = AdapterFeedback {
                own_lifecycle: if certified {
                    vec![crate::own_lifecycle::OwnLifecycleEvent {
                        unit: UnitId(1),
                        side: 0,
                        tick: Tick(1),
                        kind: crate::own_lifecycle::OwnLifecycleKind::Destroyed,
                    }]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            team.step(&s, &feedback).unwrap();
            let report = &team.rescue_reports()[0];
            if certified {
                assert!(!report.stopped);
                assert!(report.residual_authority_closed);
                assert_eq!(report.certified_loss, ResourceAmount::new(10., 100.));
                assert!(report.unavailable.is_empty());
            } else {
                assert!(report.stopped);
                assert_eq!(report.certified_loss, ResourceAmount::default());
                assert_eq!(report.unavailable, vec![UnitId(1)]);
            }
            assert_eq!(report.full_replacement_cap, ResourceAmount::new(30., 300.));
            assert!(report.original_closure.is_none());
        }
    }
    #[test]
    fn child_physical_arrival_never_completes_original_named_reach() {
        let (mut team, mut s) = committed();
        s.tick = Tick(1);
        let controls = team.step(&s, &Default::default()).unwrap().commands;
        s.tick = Tick(2);
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position = Point2::new(600., 600.);
        let feedback = AdapterFeedback {
            commands: controls
                .iter()
                .map(|p| CommandResult {
                    proposal: p.id,
                    accepted: true,
                    reason: None,
                })
                .collect(),
            ..Default::default()
        };
        team.step(&s, &feedback).unwrap();
        let report = &team.rescue_reports()[0];
        assert_eq!(report.child_arrived, vec![UnitId(2)]);
        assert!(report.original_closure.is_none());
        assert!(!team.all_terminal());
    }
    #[test]
    fn explicit_withdrawal_team_has_a_live_entry_point_without_changing_legacy_validation() {
        let spec = spec();
        assert!(
            TeamRuntime::new_withdrawal_rescue(spec.clone(), ResourceAmount::new(30., 300.))
                .is_ok()
        );
        assert!(
            TeamRuntime::new(TeamConfig {
                schema_version: 1,
                platoons: vec![spec],
                reserve: vec![],
                reserve_region: Region {
                    center: Point2::new(512., 512.),
                    radius: 500.
                },
                allocation: AllocationPolicy::Fixed,
                operations_interval: 15,
                budget: Default::default()
            })
            .is_err()
        );
    }
    #[test]
    fn same_tick_replacement_snapshot_cannot_substitute_for_the_actual_observed_source() {
        let mut team =
            TeamRuntime::new_withdrawal_rescue(spec(), ResourceAmount::new(30., 300.)).unwrap();
        let mut s = snapshot(0);
        team.step(&s, &Default::default()).unwrap();
        assert!(team.rescue_capture(PlatoonId(1), &s).is_ok());
        s.units[0].position.x += 1.;
        assert!(team.rescue_capture(PlatoonId(1), &s).is_err());
    }
    #[test]
    fn reclaim_before_or_after_reset_is_not_loss_and_never_advances_release_authority() {
        for already_ready in [false, true] {
            let (mut team, mut s) = committed();
            s.tick = Tick(1);
            let controls = team.step(&s, &Default::default()).unwrap().commands;
            let all_answers = controls
                .iter()
                .map(|p| CommandResult {
                    proposal: p.id,
                    accepted: true,
                    reason: None,
                })
                .collect::<Vec<_>>();
            if already_ready {
                s.tick = Tick(2);
                team.step(
                    &s,
                    &AdapterFeedback {
                        commands: all_answers.clone(),
                        ..Default::default()
                    },
                )
                .unwrap();
                assert!(team.rescue_reports()[0].reset_ready);
            }
            s.tick = Tick(if already_ready { 3 } else { 2 });
            s.units.retain(|u| u.id != UnitId(2));
            let answers = if already_ready {
                vec![]
            } else {
                controls
                    .iter()
                    .filter(|p| p.command.unit() == UnitId(1))
                    .map(|p| CommandResult {
                        proposal: p.id,
                        accepted: true,
                        reason: None,
                    })
                    .collect()
            };
            team.step(
                &s,
                &AdapterFeedback {
                    commands: answers,
                    own_lifecycle: vec![crate::own_lifecycle::OwnLifecycleEvent {
                        unit: UnitId(2),
                        side: 0,
                        tick: s.tick,
                        kind: crate::own_lifecycle::OwnLifecycleKind::Reclaimed,
                    }],
                    ..Default::default()
                },
            )
            .unwrap();
            let report = &team.rescue_reports()[0];
            assert!(report.stopped);
            assert!(!report.reset_ready);
            assert_eq!(report.certified_loss, ResourceAmount::default());
            assert!(report.original_closure.is_none());
        }
    }
    #[test]
    fn child_deadline_and_same_step_arrival_close_only_that_groups_authority() {
        for arrival in [false, true] {
            let mut team =
                TeamRuntime::new_withdrawal_rescue(spec(), ResourceAmount::new(30., 300.)).unwrap();
            let mut s = snapshot(0);
            team.step(&s, &Default::default()).unwrap();
            let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
            let (mut child, residual) = destinations();
            child.deadline = Tick(12);
            team.prepare_survivor_release(PlatoonId(1), &s, &e, response(&e), child, residual)
                .unwrap()
                .commit();
            s.tick = Tick(1);
            let controls = team.step(&s, &Default::default()).unwrap().commands;
            s.tick = Tick(2);
            team.step(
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
            s.tick = Tick(6);
            let moving = team.step(&s, &Default::default()).unwrap();
            assert!(
                moving.commands.iter().any(|p| p.command.unit() == UnitId(2)
                    && matches!(
                        p.command,
                        CoreCommand::CombatIntent {
                            destination: Some(_),
                            ..
                        }
                    )),
                "child must first enter actual tactical execution"
            );
            s.tick = Tick(if arrival { 7 } else { 12 });
            if arrival {
                s.units
                    .iter_mut()
                    .find(|u| u.id == UnitId(2))
                    .unwrap()
                    .position = child.arrival.center;
            }
            let step = team.step(&s, &Default::default()).unwrap();
            let report = &team.rescue_reports()[0];
            assert!(report.child_authority_closed);
            assert!(!report.residual_authority_closed);
            let ended = step
                .commands
                .iter()
                .filter(|p| p.command.unit() == UnitId(2))
                .collect::<Vec<_>>();
            assert_eq!(ended.len(), 2);
            assert_eq!(
                ended
                    .iter()
                    .filter(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
                    .count(),
                1
            );
            assert_eq!(
                ended
                    .iter()
                    .filter(|p| matches!(
                        p.command,
                        CoreCommand::SetFireTarget { target: None, .. }
                    ))
                    .count(),
                1
            );
            assert!(report.original_closure.is_none());
            if !arrival {
                s.tick = Tick(13);
                s.units
                    .iter_mut()
                    .find(|u| u.id == UnitId(2))
                    .unwrap()
                    .position = child.arrival.center;
                team.step(&s, &Default::default()).unwrap();
                assert!(
                    team.rescue_reports()[0].child_arrived.is_empty(),
                    "arrival after the child's own deadline is not credited"
                );
            }
        }
    }
    #[test]
    fn reappearing_original_id_never_gets_a_new_reserve_token_or_ordinary_tactics() {
        let (mut team, mut s) = committed();
        let unit = s.units.iter().find(|u| u.id == UnitId(2)).unwrap().clone();
        s.tick = Tick(1);
        s.units.retain(|u| u.id != unit.id);
        team.step(&s, &Default::default()).unwrap();
        s.tick = Tick(2);
        s.units.push(unit);
        s.units.sort_by_key(|u| u.id);
        let step = team.step(&s, &Default::default()).unwrap();
        assert!(team.roster.token(UnitId(2)).is_none());
        assert!(step.commands.iter().all(|p| p.command.unit() != UnitId(2)));
        assert!(team.rescue_reports()[0].stopped);
        assert_eq!(
            step.decision
                .assignments
                .iter()
                .find(|a| a.unit == UnitId(2))
                .unwrap()
                .state,
            TeamAssignmentState::Transferring
        );
    }
}
