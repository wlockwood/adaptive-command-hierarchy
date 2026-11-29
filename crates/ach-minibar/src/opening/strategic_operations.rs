//! Strategic allocation consumes only ordinary, already-lawful opening objectives.
use super::*;
use std::borrow::Cow;

#[cfg(test)]
mod multiwave_tests {
    use super::*;
    use ach_core::strategic_opening::MultiwaveDemand;

    #[test]
    fn demand_lease_updates_rank_and_allocation_without_revising_strategic_authority() {
        let (mut ops, mut team, mut s) = commitment_policy_tests::fixture();
        let intent = ops.strategic_intent.clone().unwrap();
        let missions = team.missions();
        let initial = ops.project_candidates(&team, &s).unwrap();
        let demand = MultiwaveDemand {
            expires: Tick(1),
            defense_multiplier: 0.5,
            raid_multiplier: 1.75,
        };
        let events = ops
            .set_strategic_intent_with_multiwave_demand(&mut team, &s, &intent, Some(demand))
            .unwrap();
        assert!(!events.is_empty());
        assert_eq!(ops.strategic_intent.as_ref(), Some(&intent));
        for (id, order, _, _) in &missions {
            let spec = &ops.specs[id];
            let (priority, desired) = ops.strategic_allocation(order.kind, s.tick);
            assert_eq!(
                (spec.priority, spec.desired_combat_value),
                (priority, desired)
            );
        }
        let changed = ops.project_candidates(&team, &s).unwrap();
        assert_eq!(changed.intent, initial.intent);
        assert!(changed.ranking_input.candidates.iter().any(|candidate| {
            initial.ranking_input.candidates.iter().any(|before| {
                candidate.id == before.id
                    && candidate.required_force_value != before.required_force_value
            })
        }));
        assert!(
            ops.set_multiwave_demand(&mut team, &s, Some(demand))
                .unwrap()
                .is_empty()
        );

        s.tick = demand.expires;
        assert_eq!(
            ops.strategic_allocation(MissionKind::Raid, s.tick),
            (
                intent.raid_priority,
                ops.config.raid_value * intent.raid_demand_multiplier
            )
        );
        let step = ops
            .step_team(&mut team, &s, &AdapterFeedback::default())
            .unwrap();
        assert!(
            step.decision
                .operations
                .iter()
                .any(|event| event.event == "opening_strategic_allocation")
        );
        assert!(ops.multiwave_demand.is_none());
        for (id, order, _, _) in &missions {
            let spec = &ops.specs[id];
            let (priority, desired) = ops.strategic_allocation(order.kind, s.tick);
            assert_eq!(
                (spec.priority, spec.desired_combat_value),
                (priority, desired)
            );
        }
        assert_eq!(ops.strategic_intent.as_ref(), Some(&intent));
        assert_eq!(
            team.missions()
                .iter()
                .map(|(_, order, ..)| order.key())
                .collect::<Vec<_>>(),
            missions
                .iter()
                .map(|(_, order, ..)| order.key())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn an_invalid_allocation_batch_does_not_advance_the_team_tick() {
        let (_, mut team, mut s) = commitment_policy_tests::fixture();
        let missions = team.missions();
        let (platoon, order, _, _) = &missions[0];
        let valid = OpeningAllocationUpdate {
            platoon: *platoon,
            mission: order.key(),
            priority: 42,
            desired_combat_value: 100.,
        };
        let mut invalid = OpeningAllocationUpdate {
            platoon: missions[1].0,
            mission: missions[1].1.key(),
            ..valid
        };
        invalid.mission.revision += 1;
        s.tick = Tick(1);
        assert_eq!(
            team.step_with_opening_allocation(&s, &AdapterFeedback::default(), &[valid, invalid]),
            Err(CoreError::StaleRevision)
        );
        assert!(
            team.step_with_opening_allocation(&s, &AdapterFeedback::default(), &[valid])
                .is_ok()
        );
    }
}

impl OpeningOperations {
    pub(crate) fn step_team(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<TeamStep, CoreError> {
        if !self.multiwave_demand_expired(s.tick) {
            return team.step(s, feedback);
        }
        let updates = self.strategic_allocation_updates(team, s.tick)?;
        let mut step = team.step_with_opening_allocation(s, feedback, &updates)?;
        self.multiwave_demand = None;
        for update in updates {
            step.decision
                .operations
                .push(self.record_strategic_allocation(update)?);
        }
        self.refresh_commitment(team, s)?;
        Ok(step)
    }

    pub fn supply_demand_views(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<Vec<OpeningSupplyDemandView>, CoreError> {
        team.validate_opening_observation(s)?;
        if self.last_tick != Some(s.tick) {
            return Err(CoreError::StaleRevision);
        }
        let mut views = vec![];
        for (id, order, status, _) in team.missions() {
            if self.is_construction_guard(id)
                || status.terminal()
                || s.tick >= order.deadline.min(order.expires)
                || !matches!(order.kind, MissionKind::Defend | MissionKind::Raid)
            {
                continue;
            }
            let Some(spec) = self.specs.get(&id) else {
                views.push(OpeningSupplyDemandView {
                    platoon: id,
                    mission: order.key(),
                    priority: 0,
                    expires: order.deadline.min(order.expires),
                    ready_shortfall: None,
                });
                continue;
            };
            // Identity schedules capability against an existing lawful mission.
            // It certifies neither current presence nor tactical readiness.
            let ground = order.kind == MissionKind::Defend
                || order
                    .target
                    .is_some_and(|target| known_ground_supply_target(s, target));
            let gap = ground
                .then(|| self.ready_shortfall(team, s, spec))
                .flatten();
            views.push(OpeningSupplyDemandView {
                platoon: id,
                mission: order.key(),
                priority: self.new_allocation_priority(id, order.key(), spec.priority, s.tick),
                expires: order.deadline.min(order.expires),
                ready_shortfall: gap,
            });
        }
        Ok(views)
    }

    fn ready_shortfall(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        spec: &PlatoonSpec,
    ) -> Option<f64> {
        let ready = team
            .assignments()
            .members(Some(spec.id))
            .into_iter()
            .try_fold(0., |sum, unit| {
                Some(sum + self.ready_source_value(team, s, unit)?)
            })?;
        let gap = (spec.desired_combat_value - ready).max(0.);
        gap.is_finite().then_some(gap)
    }

    pub(crate) fn defense_confirmed_satisfied(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        platoon: PlatoonId,
        mission: MissionKey,
    ) -> bool {
        team.validate_opening_observation(s).is_ok()
            && !self.is_construction_guard(platoon)
            && team.missions().iter().any(|(id, order, status, _)| {
                *id == platoon
                    && order.key() == mission
                    && !status.terminal()
                    && order.kind == MissionKind::Defend
                    && s.tick < order.expires.min(order.deadline)
                    && order
                        .target
                        .and_then(|target| s.own(target))
                        .is_some_and(|unit| unit.active && unit.health > 0.)
            })
            && self
                .specs
                .get(&platoon)
                .is_some_and(|spec| self.ready_shortfall(team, s, spec) == Some(0.))
    }

    /// Mark the opt-in parent boundary before bootstrap can create objectives.
    pub fn enable_strategic_planning(&mut self) {
        self.strategic_planning = true;
    }

    pub fn set_strategic_intent(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        intent: &StrategicIntent,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        self.set_strategic_intent_with_multiwave_demand(
            team,
            s,
            intent,
            self.active_multiwave_demand(s.tick),
        )
    }

    pub(crate) fn set_strategic_intent_with_multiwave_demand(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        intent: &StrategicIntent,
        demand: Option<MultiwaveDemand>,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        team.validate_opening_observation(s)?;
        intent.validate(s.tick)?;
        if self.last_tick.is_some_and(|tick| s.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        for value in [
            self.config.defend_value * intent.defense_demand_multiplier,
            self.config.raid_value * intent.raid_demand_multiplier,
        ] {
            if !value.is_finite() || value <= 0. {
                return Err(CoreError::InvalidInput);
            }
        }
        if let Some(previous) = &self.strategic_intent {
            if intent.epoch < previous.epoch || intent.revision < previous.revision {
                return Err(CoreError::StaleRevision);
            }
            if intent.epoch == previous.epoch && intent != previous {
                return Err(CoreError::ConflictingRevision);
            }
        }
        self.validate_multiwave_demand(demand, s.tick)?;
        self.enable_strategic_planning();
        self.strategic_intent = Some(intent.clone());
        self.multiwave_demand = demand;
        self.reapply_strategic_allocation(team, s)
    }

    pub(crate) fn set_multiwave_demand(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        demand: Option<MultiwaveDemand>,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        // Compare the stored lease so clearing one still refreshes persisted
        // allocation when the live lookup has already filtered it as expired.
        if self.multiwave_demand == demand {
            return Ok(vec![]);
        }
        team.validate_opening_observation(s)?;
        if self.last_tick.is_some_and(|tick| s.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        self.validate_multiwave_demand(demand, s.tick)?;
        self.multiwave_demand = demand;
        self.reapply_strategic_allocation(team, s)
    }

    fn validate_multiwave_demand(
        &self,
        demand: Option<MultiwaveDemand>,
        tick: Tick,
    ) -> Result<(), CoreError> {
        if let Some(demand) = demand {
            if demand.expires <= tick || demand.expires > self.config.deadline {
                return Err(CoreError::InvalidInput);
            }
            for value in [
                self.config.defend_value * demand.defense_multiplier,
                self.config.raid_value * demand.raid_multiplier,
            ] {
                if !value.is_finite() || value <= 0. {
                    return Err(CoreError::InvalidInput);
                }
            }
        }
        Ok(())
    }

    pub fn strategic_shortfalls(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<(Option<f64>, Option<f64>), CoreError> {
        team.validate_opening_observation(s)?;
        if self.last_tick.is_some_and(|tick| s.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        // A complete, validated query with no active request has known zero
        // demand. Unknown own support facts, in contrast, propagate None.
        let mut defense = Some(0.);
        let mut raid = Some(0.);
        for (id, order, status, _) in team.missions() {
            if self.is_construction_guard(id)
                || status.terminal()
                || s.tick >= order.deadline.min(order.expires)
            {
                continue;
            }
            let total = match order.kind {
                MissionKind::Defend => &mut defense,
                MissionKind::Raid => &mut raid,
                _ => continue,
            };
            let Some(spec) = self.specs.get(&id) else {
                *total = None;
                continue;
            };
            let mut assigned = Some(0.);
            for unit in team.assignments().members(Some(id)) {
                let value = self.ready_source_value(team, s, unit);
                assigned = assigned.zip(value).map(|(a, b)| a + b);
            }
            *total = total.zip(assigned).and_then(|(sum, value)| {
                let gap = (spec.desired_combat_value - value).max(0.);
                (gap.is_finite() && (sum + gap).is_finite()).then_some(sum + gap)
            });
        }
        Ok((defense, raid))
    }

    pub(super) fn reapply_strategic_allocation(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        if self.strategic_intent.is_none() {
            return Ok(vec![]);
        }
        team.validate_opening_observation(s)?;
        let mut events = vec![];
        for update in self.strategic_allocation_updates(team, s.tick)? {
            team.update_opening_allocation(
                update.platoon,
                update.priority,
                update.desired_combat_value,
                s.tick,
            )?;
            events.push(self.record_strategic_allocation(update)?);
        }
        self.refresh_commitment(team, s)?;
        Ok(events)
    }

    fn strategic_allocation_updates(
        &self,
        team: &TeamRuntime,
        tick: Tick,
    ) -> Result<Vec<OpeningAllocationUpdate>, CoreError> {
        if self.strategic_intent.is_none() {
            return Ok(vec![]);
        }
        let missions = team.missions();
        let mut updates = vec![];
        for spec in self
            .specs
            .values()
            .filter(|p| !self.is_construction_guard(p.id))
        {
            let (_, order, status, _) = missions
                .iter()
                .find(|(id, ..)| *id == spec.id)
                .ok_or(CoreError::Missing)?;
            if status.terminal()
                || tick >= order.deadline.min(order.expires)
                || !matches!(
                    spec.settings.mission,
                    MissionKind::Defend | MissionKind::Raid
                )
            {
                continue;
            }
            let (priority, desired) = self.strategic_allocation(spec.settings.mission, tick);
            if spec.priority != priority || spec.desired_combat_value != desired {
                updates.push(OpeningAllocationUpdate {
                    platoon: spec.id,
                    mission: order.key(),
                    priority,
                    desired_combat_value: desired,
                });
            }
        }
        Ok(updates)
    }

    fn record_strategic_allocation(
        &mut self,
        update: OpeningAllocationUpdate,
    ) -> Result<DecisionEvent, CoreError> {
        let spec = self
            .specs
            .get_mut(&update.platoon)
            .ok_or(CoreError::Missing)?;
        spec.priority = update.priority;
        spec.desired_combat_value = update.desired_combat_value;
        Ok(event(
            "opening_strategic_allocation",
            Some(update.mission),
            None,
            format!(
                "platoon {}: effective allocation priority {}; desired source value {:.3}; mission order unchanged",
                update.platoon.0, update.priority, update.desired_combat_value
            ),
        ))
    }

    pub(super) fn active_strategic_intent(&self, tick: Tick) -> Option<&StrategicIntent> {
        self.strategic_intent
            .as_ref()
            .filter(|intent| intent.validate(tick).is_ok())
    }

    fn active_multiwave_demand(&self, tick: Tick) -> Option<MultiwaveDemand> {
        self.multiwave_demand.filter(|demand| tick < demand.expires)
    }

    pub(super) fn multiwave_demand_expired(&self, tick: Tick) -> bool {
        self.multiwave_demand
            .is_some_and(|demand| tick >= demand.expires)
    }

    pub(super) fn effective_strategic_intent(
        &self,
        tick: Tick,
    ) -> Option<Cow<'_, StrategicIntent>> {
        let intent = self.active_strategic_intent(tick)?;
        match self.active_multiwave_demand(tick) {
            Some(demand) => {
                let mut effective = intent.clone();
                effective.defense_demand_multiplier = demand.defense_multiplier;
                effective.raid_demand_multiplier = demand.raid_multiplier;
                Some(Cow::Owned(effective))
            }
            None => Some(Cow::Borrowed(intent)),
        }
    }

    pub(super) fn strategic_allocation(&self, kind: MissionKind, tick: Tick) -> (u8, f64) {
        let defense = kind == MissionKind::Defend;
        let base = if defense {
            self.config.defend_value
        } else {
            self.config.raid_value
        };
        match self.effective_strategic_intent(tick) {
            Some(intent) if defense => (
                intent.defense_priority,
                base * intent.defense_demand_multiplier,
            ),
            Some(intent) => (intent.raid_priority, base * intent.raid_demand_multiplier),
            None => (if defense { 100 } else { 180 }, base),
        }
    }

    pub(crate) fn ready_source_value(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        unit: UnitId,
    ) -> Option<f64> {
        if s.own(unit).is_none()
            && self
                .supply_readiness
                .as_ref()
                .is_some_and(|facts| facts.losses.is_destroyed(unit))
        {
            return Some(0.);
        }
        team.roster().token(unit)?;
        let own = s.own(unit)?;
        if let Some(observed_mission) = self.observed_supply_readiness.get(&unit) {
            let matched = observed_mission.is_some_and(|key| {
                team.assignments()
                    .assignment(unit)
                    .flatten()
                    .is_some_and(|platoon| {
                        team.missions().iter().any(|(id, order, status, _)| {
                            *id == platoon && order.key() == key && !status.terminal()
                        })
                    })
            });
            if !matched {
                return Some(0.);
            }
        }
        if !own.active
            || own.health <= 0.
            || own.role != UnitRole::Combat
            || self.config.scout_definitions.contains(&own.definition)
            || self
                .supply_readiness
                .as_ref()
                .is_some_and(|facts| !facts.ground_definitions.contains(&own.definition))
        {
            return Some(0.);
        }
        let profile = s.profiles.get(&own.definition)?;
        if profile.role != UnitRole::Combat {
            return None;
        }
        if profile.range <= 0. || (profile.damage <= 0. && profile.combat.nominal_dps <= 0.) {
            return Some(0.);
        }
        let value = (profile.cost.metal + profile.cost.energy / 60.)
            * f64::from((own.health / own.max_health).clamp(0., 1.));
        if !value.is_finite() || value < 0. {
            return None;
        }
        Some(if team.opening_member_ready(unit) {
            value
        } else {
            0.
        })
    }
}

/// Positive capability identity for scheduling only. Current contacts retain
/// the existing classification; remembered mobile/anonymous/unknown sources
/// remain unknown. A known grounded static source keeps its identity even when
/// current presence, fire/recon readiness and position currency are unknown.
pub(super) fn known_ground_supply_target(s: &ActorSnapshot, target: UnitId) -> bool {
    s.contacts
        .iter()
        .find(|c| c.id == target)
        .is_some_and(|contact| {
            s.profile_for_contact(contact).is_some_and(|p| {
                if contact.current() {
                    p.combat.ground_movement
                        || matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                } else {
                    matches!(
                        contact.visibility,
                        Visibility::Ghost | Visibility::Remembered
                    ) && p.speed == 0.
                        && p.combat.ground_movement
                        && matches!(p.role, UnitRole::Factory | UnitRole::Structure)
                }
            })
        })
}

#[cfg(test)]
#[path = "supply_target_identity_tests.rs"]
mod supply_target_identity_tests;
