//! Strategic allocation consumes only ordinary, already-lawful opening objectives.
use super::*;

impl OpeningOperations {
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
        self.enable_strategic_planning();
        self.strategic_intent = Some(intent.clone());
        self.reapply_strategic_allocation(team, s)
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
                || s.tick >= order.deadline.min(order.expires)
                || !matches!(
                    spec.settings.mission,
                    MissionKind::Defend | MissionKind::Raid
                )
            {
                continue;
            }
            let (priority, desired) = self.strategic_allocation(spec.settings.mission, s.tick);
            if spec.priority != priority || spec.desired_combat_value != desired {
                updates.push((spec.id, priority, desired, order.key()));
            }
        }
        let mut events = vec![];
        for (id, priority, desired, key) in updates {
            team.update_opening_allocation(id, priority, desired, s.tick)?;
            let spec = self.specs.get_mut(&id).ok_or(CoreError::Missing)?;
            spec.priority = priority;
            spec.desired_combat_value = desired;
            events.push(event("opening_strategic_allocation", Some(key), None,
                format!("platoon {}: effective allocation priority {}; desired source value {:.3}; mission order unchanged", id.0, priority, desired)));
        }
        self.refresh_commitment(team, s)?;
        Ok(events)
    }

    pub(super) fn active_strategic_intent(&self, tick: Tick) -> Option<&StrategicIntent> {
        self.strategic_intent
            .as_ref()
            .filter(|intent| intent.validate(tick).is_ok())
    }

    pub(super) fn strategic_allocation(&self, kind: MissionKind, tick: Tick) -> (u8, f64) {
        let defense = kind == MissionKind::Defend;
        let base = if defense {
            self.config.defend_value
        } else {
            self.config.raid_value
        };
        match self.active_strategic_intent(tick) {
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
