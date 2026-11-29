//! Dynamic contexts for commander-start openings. All commands and membership
//! continue through the team's original roster and identity allocators.
use super::*;
use crate::opening::ConstructionId;

/// Allocation metadata for an exact live opening objective.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningAllocationUpdate {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub priority: u8,
    pub desired_combat_value: f64,
}

/// A fully validated, exclusively borrowed opening-context transaction.
/// Preparation constructs only a NEW worker; existing tactical contexts are
/// never cloned. Drop aborts. No release/split or live-policy authority is added.
#[must_use = "commit the prepared context or drop it to abort without side effects"]
pub struct PreparedOpeningPlatoon<'a> {
    team: &'a mut TeamRuntime,
    context: PlatoonRuntime,
    config: TeamConfig,
    identities: ControllerIds,
    assignments: TeamAssignments,
    roster: Roster,
    next_mission: u64,
    resets: Vec<(UnitId, TransferReset)>,
    arrivals: Vec<(UnitId, ArrivalProgress)>,
}
impl PreparedOpeningPlatoon<'_> {
    /// Move the already-validated draft into its borrowed team. All logical
    /// errors were checked during prepare; no fallible call remains here.
    pub fn commit(self) {
        let Self {
            team,
            context,
            config,
            identities,
            assignments,
            roster,
            next_mission,
            resets,
            arrivals,
        } = self;
        team.roster = roster;
        team.assignments = assignments;
        team.identities = identities;
        team.contexts.insert(context.spec.id, context);
        team.config = config;
        team.next_opening_mission = next_mission;
        team.pending_resets.extend(resets);
        team.arrivals.extend(arrivals);
    }
}

impl TeamRuntime {
    /// Require this exact legal observation to have reached the opening team.
    pub fn validate_opening_observation(&self, snapshot: &ActorSnapshot) -> Result<(), CoreError> {
        self.opening_snapshot(snapshot)
    }

    /// Whether the authoritative team has finished resetting this live member.
    pub fn opening_member_ready(&self, unit: UnitId) -> bool {
        self.opening
            && self.roster.token(unit).is_some()
            && !self.pending_resets.contains_key(&unit)
    }

    pub fn opening_assembly_region(&self, platoon: PlatoonId) -> Option<Region> {
        if !self.opening {
            return None;
        }
        self.contexts.get(&platoon).map(|context| context.spec.assembly_region)
    }

    /// Change only live allocation metadata. The mission order, tactical
    /// context, authoritative membership, ownership epochs and resets persist.
    pub fn update_opening_allocation(
        &mut self,
        id: PlatoonId,
        priority: u8,
        desired_combat_value: f64,
        tick: Tick,
    ) -> Result<(), CoreError> {
        if !self.opening || self.last_tick != Some(tick) {
            return Err(CoreError::AuthorityViolation);
        }
        let index = self.validate_opening_allocation(id, desired_combat_value)?;
        self.apply_opening_allocation(index, id, priority, desired_combat_value);
        Ok(())
    }

    fn validate_opening_allocation(
        &self,
        id: PlatoonId,
        desired_combat_value: f64,
    ) -> Result<usize, CoreError> {
        if id.0 == 0 || !desired_combat_value.is_finite() || desired_combat_value <= 0. {
            return Err(CoreError::InvalidInput);
        }
        let context = self.contexts.get(&id).ok_or(CoreError::Missing)?;
        if context.worker.status().terminal() {
            return Err(CoreError::TerminalMission);
        }
        self.config
            .platoons
            .iter()
            .position(|p| p.id == id)
            .ok_or(CoreError::Missing)
    }

    fn apply_opening_allocation(
        &mut self,
        index: usize,
        id: PlatoonId,
        priority: u8,
        desired_combat_value: f64,
    ) {
        self.config.platoons[index].priority = priority;
        self.config.platoons[index].desired_combat_value = desired_combat_value;
        let context = self
            .contexts
            .get_mut(&id)
            .expect("validated opening allocation");
        context.spec.priority = priority;
        context.spec.desired_combat_value = desired_combat_value;
        self.opening_allocation_priorities.insert(id, priority);
    }

    pub(super) fn apply_opening_allocation_batch(
        &mut self,
        updates: &[OpeningAllocationUpdate],
        tick: Tick,
    ) -> Result<(), CoreError> {
        let mut platoons = BTreeSet::new();
        let mut indices = Vec::with_capacity(updates.len());
        for update in updates {
            if !platoons.insert(update.platoon) {
                return Err(CoreError::Duplicate);
            }
            let index =
                self.validate_opening_allocation(update.platoon, update.desired_combat_value)?;
            let order = self.contexts[&update.platoon]
                .worker
                .mission()
                .ok_or(CoreError::Missing)?;
            if order.key() != update.mission {
                return Err(CoreError::StaleRevision);
            }
            if tick >= order.deadline.min(order.expires) {
                return Err(CoreError::Expired);
            }
            indices.push(index);
        }
        for (update, index) in updates.iter().zip(indices) {
            self.apply_opening_allocation(
                index,
                update.platoon,
                update.priority,
                update.desired_combat_value,
            );
        }
        Ok(())
    }

    pub fn new_opening(config: TeamConfig) -> Result<Self, CoreError> {
        config.validate_opening()?;
        Self::with_config(config, true)
    }

    /// Call after observing this tick through `step`, so newly released units
    /// already belong to the authoritative reserve. Only reserves may be named
    /// as initial members; an empty context waits for future releases.
    pub fn add_opening_platoon(
        &mut self,
        spec: PlatoonSpec,
        snapshot: &ActorSnapshot,
    ) -> Result<(), CoreError> {
        self.prepare_opening_platoon(spec, snapshot)?.commit();
        Ok(())
    }

    /// Validate and construct an opening-only reserve context without changing
    /// this team. The returned borrow prevents any intervening team mutation;
    /// dropping the capsule discards its draft, while commit cannot fail.
    pub fn prepare_opening_platoon(
        &mut self,
        spec: PlatoonSpec,
        snapshot: &ActorSnapshot,
    ) -> Result<PreparedOpeningPlatoon<'_>, CoreError> {
        self.opening_snapshot(snapshot)?;
        if self.contexts.contains_key(&spec.id) || self.retired_opening_ids.contains(&spec.id) {
            return Err(CoreError::Duplicate);
        }
        if self.contexts.len() >= 32 {
            return Err(CoreError::InvalidInput);
        }
        let mut candidate = self.config.clone();
        candidate.platoons.push(spec.clone());
        candidate.validate_opening()?;
        validate_target(&spec, snapshot)?;
        for unit in &spec.members {
            if self.assignments.assignment(*unit) != Some(None)
                || self.pending_resets.contains_key(unit)
                || snapshot
                    .own(*unit)
                    .is_none_or(|u| !u.active || u.health <= 0. || u.role != UnitRole::Combat)
            {
                return Err(CoreError::AuthorityViolation);
            }
            let token = self.roster.token(*unit).ok_or(CoreError::Missing)?;
            if Some(token.owner) != self.reserve_owner {
                return Err(CoreError::NotOwner);
            }
            token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?;
        }
        let mission = MissionId(self.next_opening_mission);
        let next = self
            .next_opening_mission
            .checked_add(1)
            .ok_or(CoreError::InvalidInput)?;
        let mut identities = self.identities.clone();
        let mut assignments = self.assignments.clone();
        let mut roster = self.roster.clone();
        // Construct the context without inserting already-enrolled reserves a
        // second time. Transfer them below through the qualified epoch pipeline.
        let members = spec.members.clone();
        let mut empty = spec.clone();
        empty.members.clear();
        let mut context = PlatoonRuntime::new(
            empty,
            mission,
            &mut identities,
            &mut assignments,
            &mut roster,
            snapshot,
            true,
        )?;
        context.worker.enable_opening_wait_for_reserves()?;
        context.spec = spec;
        let id = context.spec.id;
        let mut resets = Vec::with_capacity(members.len());
        let mut arrivals = Vec::with_capacity(members.len());
        for unit in members {
            // Same reserve receive/transfer checks as transfer_reserve, on the
            // private draft. Existing workers and actual registries are untouched.
            if self.delivery_active() {
                return Err(CoreError::UnsupportedConstraint);
            }
            if self.last_tick != Some(snapshot.tick)
                || self.pending_resets.contains_key(&unit)
                || assignments.assignment(unit) != Some(None)
            {
                return Err(CoreError::AuthorityViolation);
            }
            let token = roster.token(unit).ok_or(CoreError::Missing)?;
            token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?;
            if Some(token.owner) != self.reserve_owner {
                return Err(CoreError::NotOwner);
            }
            if context.worker.status().terminal()
                || context
                    .worker
                    .mission()
                    .is_none_or(|order| snapshot.tick >= order.deadline.min(order.expires))
            {
                return Err(CoreError::Expired);
            }
            let owner = context.receive(unit, &mut identities, &mut assignments)?;
            assignments.transfer(unit, token, Some(id), owner, snapshot.tick, &mut roster)?;
            resets.push((
                unit,
                TransferReset {
                    token: roster.token(unit).ok_or(CoreError::Missing)?,
                    deadline: Tick(snapshot.tick.0.saturating_add(30)),
                    sent: false,
                    canceled: false,
                    cleared: false,
                    failed: false,
                    reported: false,
                },
            ));
            arrivals.push((
                unit,
                ArrivalProgress {
                    platoon: id,
                    region: context.spec.assembly_region,
                    estimated_tick: None,
                    late_reported: false,
                },
            ));
        }
        candidate.platoons.sort_by_key(|p| p.id);
        Ok(PreparedOpeningPlatoon {
            team: self,
            context,
            config: candidate,
            identities,
            assignments,
            roster,
            next_mission: next,
            resets,
            arrivals,
        })
    }

    /// Revise a live objective without replacing its tactical context or any
    /// member's owner/epoch. A terminal mission must be retired, not reopened.
    /// Empty `members` means retain current membership, never remove it.
    pub fn update_opening_platoon(
        &mut self,
        mut spec: PlatoonSpec,
        snapshot: &ActorSnapshot,
    ) -> Result<(), CoreError> {
        self.opening_snapshot(snapshot)?;
        let context = self.contexts.get(&spec.id).ok_or(CoreError::Missing)?;
        if context.worker.status().terminal() {
            return Err(CoreError::TerminalMission);
        }
        let assigned = self.assignments.members(Some(spec.id));
        let requested: BTreeSet<_> = spec.members.iter().copied().collect();
        if !spec.members.is_empty()
            && (requested != assigned || requested.len() != spec.members.len())
        {
            return Err(CoreError::AuthorityViolation);
        }
        spec.members = assigned
            .into_iter()
            .filter(|id| self.roster.token(*id).is_some())
            .collect();
        let mut candidate = self.config.clone();
        let entry = candidate
            .platoons
            .iter_mut()
            .find(|p| p.id == spec.id)
            .ok_or(CoreError::Missing)?;
        *entry = spec.clone();
        candidate.validate_opening()?;
        validate_target(&spec, snapshot)?;
        let previous = context.worker.mission().ok_or(CoreError::Missing)?.clone();
        spec.settings.rally = spec.assembly_region.center;
        spec.settings.arrival_radius = spec.assembly_region.radius;
        let mut order = crate::brains::operations::OperationsController
            .order(&spec.settings, snapshot, None, None)
            .ok_or(CoreError::Missing)?;
        order.id = previous.id;
        order.revision = previous
            .revision
            .checked_add(1)
            .ok_or(CoreError::InvalidInput)?;
        order.recipient = previous.recipient;
        order.priority = spec.priority;
        order.roster_revision = previous.roster_revision;
        super::super::platoon::opening_objective(&spec, &mut order);
        let context = self.contexts.get_mut(&spec.id).ok_or(CoreError::Missing)?;
        let closures =
            context
                .worker
                .revise_opening_subordinate(spec.settings.clone(), order, snapshot)?;
        self.opening_closures
            .extend(closures.iter().cloned().map(|closure| (spec.id, closure)));
        self.pending_opening_closures
            .entry(spec.id)
            .or_default()
            .extend(closures);
        context.spec = spec;
        self.config = candidate;
        Ok(())
    }

    /// Explicit Operations retirement returns only this context's live members
    /// to reserve. Every ownership change invalidates old commands and requires
    /// a new native movement/fire reset before reserve or recipient tactics.
    pub fn retire_opening_platoon(&mut self, id: PlatoonId, tick: Tick) -> Result<(), CoreError> {
        if !self.opening || self.last_tick != Some(tick) {
            return Err(CoreError::AuthorityViolation);
        }
        if !self.contexts.contains_key(&id) {
            return Err(CoreError::Missing);
        }
        let reserve = self.reserve_owner.ok_or(CoreError::Missing)?;
        let members: Vec<_> = self
            .assignments
            .members(Some(id))
            .into_iter()
            .filter_map(|unit| self.roster.token(unit).map(|token| (unit, token)))
            .collect();
        for (_, token) in &members {
            token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?;
        }
        self.contexts
            .get_mut(&id)
            .ok_or(CoreError::Missing)?
            .worker
            .retire_opening_subordinate()?;
        for (unit, token) in members {
            self.assignments
                .transfer(unit, token, None, reserve, tick, &mut self.roster)?;
            self.reset_inflight
                .retain(|_, (reset_unit, _)| *reset_unit != unit);
            self.arrivals.remove(&unit);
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
        }
        let context = self.contexts.remove(&id).ok_or(CoreError::Missing)?;
        let order = context.worker.mission().ok_or(CoreError::Missing)?.clone();
        let closure = MissionClosure {
            mission: order.key(),
            status: context.worker.status(),
            reason: context.worker.status_reason().ok_or(CoreError::Missing)?,
        };
        self.opening_closures.push((id, closure));
        self.retired_opening_missions.push((
            id,
            order,
            context.worker.status(),
            context.worker.status_reason(),
        ));
        self.retired_opening_ids.insert(id);
        self.config.platoons.retain(|p| p.id != id);
        self.opening_allocation_priorities.remove(&id);
        self.inflight.retain(|_, owner| *owner != id);
        self.request_times.retain(|(owner, _), _| *owner != id);
        self.pending_opening_closures.remove(&id);
        Ok(())
    }

    /// Archived terminal outcomes survive context retirement and ID reuse is
    /// forbidden. Active `missions()` remains the allocator's input.
    pub fn retired_opening_missions(
        &self,
    ) -> &[(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )] {
        &self.retired_opening_missions
    }

    /// Parent revision/retirement outcomes, including revisions retired before
    /// another tactical step could publish them in a decision record.
    pub fn opening_mission_closures(&self) -> &[(PlatoonId, MissionClosure)] {
        &self.opening_closures
    }

    pub fn quartermaster_proposal(
        &mut self,
        command: CoreCommand,
        epoch: u64,
        valid_until: Tick,
    ) -> Result<CommandProposal, CoreError> {
        if !self.opening || self.last_tick.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        if self.last_tick.is_some_and(|tick| valid_until <= tick) {
            return Err(CoreError::Expired);
        }
        let proposal = CommandProposal {
            id: self.proposals.allocate()?,
            owner: ControllerId(3),
            epoch,
            mission: None,
            valid_until,
            command,
        };
        self.roster.authorize(&proposal)?;
        Ok(proposal)
    }

    pub fn register_opening_project(
        &mut self,
        project: ConstructionId,
        job: JobId,
        epoch: u64,
    ) -> Result<(), CoreError> {
        if !self.opening || self.last_tick.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        self.roster.register_construction(project, job, epoch)
    }

    pub fn forget_opening_project(&mut self, project: ConstructionId) {
        if self.opening {
            self.roster.forget_construction(project);
        }
    }

    pub fn register_opening_build_priority_assignment(
        &mut self,
        builder: UnitId,
        project: ConstructionId,
        epoch: u64,
    ) -> Result<(), CoreError> {
        if !self.opening {
            return Err(CoreError::AuthorityViolation);
        }
        self.roster
            .register_build_priority_assignment(builder, project, epoch)
    }
    pub fn forget_opening_build_priority_assignment(&mut self, builder: UnitId) {
        if self.opening {
            self.roster.forget_build_priority_assignment(builder);
        }
    }

    fn opening_snapshot(&self, snapshot: &ActorSnapshot) -> Result<(), CoreError> {
        snapshot.validate()?;
        if !self.opening
            || self.last_tick != Some(snapshot.tick)
            || self.identity != Some((snapshot.side, snapshot.map_size))
        {
            return Err(CoreError::AuthorityViolation);
        }
        Ok(())
    }
}

fn validate_target(spec: &PlatoonSpec, snapshot: &ActorSnapshot) -> Result<(), CoreError> {
    if spec.settings.mission == MissionKind::Hold && spec.settings.target.is_none() {
        return Ok(());
    }
    let target = spec.settings.target.ok_or(CoreError::InvalidTarget)?;
    let position = if spec.settings.mission == MissionKind::Defend {
        snapshot
            .own(target)
            .filter(|u| {
                u.active
                    && u.health > 0.
                    && u.role != UnitRole::Combat
                    && (u.speed == 0. || u.role == UnitRole::Builder)
            })
            .map(|u| u.position)
    } else {
        snapshot
            .current_contacts()
            .find(|c| c.id == target)
            .map(|c| c.position)
    }
    .ok_or(CoreError::InvalidTarget)?;
    if !spec.objective_region.contains(position) {
        return Err(CoreError::InvalidTarget);
    }
    Ok(())
}

#[cfg(test)]
#[path = "opening_transaction_tests.rs"]
mod transaction_tests;

/// Exclusive preparation of exactly the selected opening command batch. No live
/// proposal ID is consumed until commit; dropping this value is a true no-op.
pub struct PreparedQuartermasterBatch<'a> {
    team: &'a mut TeamRuntime,
    proposals: Vec<CommandProposal>,
    next_ids: super::ProposalIds,
}
impl PreparedQuartermasterBatch<'_> {
    pub fn proposals(&self) -> &[CommandProposal] {
        &self.proposals
    }
    pub fn commit(self) -> Vec<CommandProposal> {
        self.team.proposals = self.next_ids;
        self.proposals
    }
}
impl TeamRuntime {
    pub fn prepare_quartermaster_batch(
        &mut self,
        commands: Vec<(CoreCommand, u64, Tick)>,
    ) -> Result<PreparedQuartermasterBatch<'_>, CoreError> {
        if !self.opening || self.last_tick.is_none() || commands.is_empty() || commands.len() > 2 {
            return Err(CoreError::AuthorityViolation);
        }
        let mut next_ids = self.proposals.clone();
        let mut proposals = Vec::with_capacity(commands.len());
        for (command, epoch, valid_until) in commands {
            if self.last_tick.is_some_and(|tick| valid_until <= tick) {
                return Err(CoreError::Expired);
            }
            let proposal = CommandProposal {
                id: next_ids.allocate()?,
                owner: ControllerId(3),
                epoch,
                mission: None,
                valid_until,
                command,
            };
            self.roster.authorize(&proposal)?;
            proposals.push(proposal);
        }
        Ok(PreparedQuartermasterBatch {
            team: self,
            proposals,
            next_ids,
        })
    }
}
