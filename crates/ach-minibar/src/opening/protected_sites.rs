//! Opt-in construction objectives over real actor observations. A mission's
//! existence never certifies that a site is safe for a builder to enter.
use super::*;
use ach_core::terrain::{MAX_TERRAIN_OBSTACLES, TerrainObstacle};

#[derive(Clone, Debug, PartialEq)]
pub struct ProtectedSiteRequest {
    pub job: JobId,
    pub builder: UnitId,
    pub definition: String,
    pub position: Point2,
    pub frame: Option<UnitId>,
    pub finished: bool,
    /// True only for a successful completed job, never cancellation or loss.
    pub completed: bool,
}

#[derive(Clone, Debug)]
pub struct ConstructionSecurityConfig {
    /// Declared own starting position, fixed independently of moving builders.
    pub home_center: Point2,
    pub home_radius: f32,
    pub escort_radius: f32,
    pub min_escort_value: f64,
    /// Absolute lifetime starts when a job first requests protection. Arrival,
    /// force loss and late nanoframes do not restart this clock.
    pub deadline_ticks: u64,
}

impl Default for ConstructionSecurityConfig {
    fn default() -> Self {
        Self {
            home_center: Point2::new(0., 0.),
            home_radius: 450.,
            escort_radius: 300.,
            min_escort_value: 70.,
            deadline_ticks: 900,
        }
    }
}

pub(super) struct ProtectedSiteState {
    request: ProtectedSiteRequest,
    platoon: Option<PlatoonId>,
    deadline: Tick,
    seen_frame: bool,
    pub(super) stopped: bool,
    blocker: Option<&'static str>,
    completed_at: Option<Tick>,
}

impl OpeningOperations {
    pub(super) fn has_pending_asset_guard(&self, target: UnitId) -> bool {
        self.protected_sites.values().any(|state| {
            !state.stopped && state.platoon.is_some() && state.request.frame == Some(target)
        })
    }

    pub(crate) fn is_construction_guard(&self, id: PlatoonId) -> bool {
        self.protected_sites
            .values()
            .any(|site| site.platoon == Some(id))
    }

    /// Opt-in parent Operations. Call after `TeamRuntime::step` and `update`
    /// for this exact observation, with Fixed allocation in protected mode.
    /// Reauthorize commands after any transfers. Dispatch safety must inspect
    /// actual own combat near the site, never a creation or allocation event.
    pub fn update_construction_security(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        requests: &[ProtectedSiteRequest],
        config: &ConstructionSecurityConfig,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        s.validate()?;
        if self.last_tick.is_some_and(|tick| s.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        if !config.home_center.finite()
            || !config.home_radius.is_finite()
            || config.home_radius < 0.
            || !config.escort_radius.is_finite()
            || config.escort_radius <= 0.
            || !config.min_escort_value.is_finite()
            || config.min_escort_value <= 0.
            || config.deadline_ticks == 0
        {
            return Err(CoreError::InvalidInput);
        }
        let mut jobs = BTreeSet::new();
        let mut builders = BTreeSet::new();
        for request in requests {
            if request.job.0 == 0
                || request.builder.0 == 0
                || request.definition.trim().is_empty()
                || (request.completed && !request.finished)
                || !request.position.finite()
                || request.position.clamp(s.map_size) != request.position
                || !self.config.authority.contains(request.position)
                || request
                    .frame
                    .is_some_and(|id| id.0 == 0 || id == request.builder)
            {
                return Err(CoreError::InvalidInput);
            }
            // Historical completed jobs may retain the constructor identity.
            // Only simultaneous live requests compete for that actor; job
            // identities remain unique across the entire supplied history.
            if !jobs.insert(request.job) || (!request.finished && !builders.insert(request.builder))
            {
                return Err(CoreError::Duplicate);
            }
        }
        self.last_tick = Some(s.tick);
        let mut events = vec![];
        let removed: Vec<_> = self
            .protected_sites
            .keys()
            .filter(|job| !jobs.contains(job))
            .copied()
            .collect();
        for job in removed {
            let mut state = self
                .protected_sites
                .remove(&job)
                .ok_or(CoreError::Missing)?;
            let retired = self.retire_guard(team, s, &mut state, "request_removed", &mut events);
            if retired.is_err() {
                // A failed retirement must stay retryable, never orphan the
                // live mission by forgetting which job owns it.
                self.protected_sites.insert(job, state);
            }
            retired?;
        }
        // Retire completed protection before allocating/revising any live job.
        // Otherwise a reused builder could temporarily acquire two exact
        // Defend targets, or its retired force would miss the new allocation.
        let mut ordered: Vec<_> = requests.iter().collect();
        ordered.sort_by_key(|request| (!request.finished, request.job));
        for request in ordered {
            if request.position.distance(config.home_center) <= config.home_radius {
                if let Some(mut state) = self.protected_sites.remove(&request.job) {
                    let retired =
                        self.retire_guard(team, s, &mut state, "home_construction", &mut events);
                    if retired.is_err() {
                        self.protected_sites.insert(request.job, state);
                    }
                    retired?;
                }
                continue;
            }
            let mut state = self
                .protected_sites
                .remove(&request.job)
                .unwrap_or_else(|| ProtectedSiteState {
                    request: request.clone(),
                    platoon: None,
                    deadline: Tick(s.tick.0.saturating_add(config.deadline_ticks))
                        .min(self.config.deadline),
                    seen_frame: false,
                    stopped: false,
                    blocker: None,
                    completed_at: None,
                });
            let live_builder = s
                .own(request.builder)
                .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Builder);
            let frame = request.frame.and_then(|id| s.own(id));
            let frame_valid = frame.is_some_and(|u| {
                u.health > 0.
                    && u.definition == request.definition
                    && matches!(u.role, UnitRole::Factory | UnitRole::Structure)
                    && u.position.distance(request.position) <= config.escort_radius
            });
            let changed = state.request.builder != request.builder
                || state.request.definition != request.definition
                || state.request.position != request.position
                || (state.seen_frame && state.request.frame != request.frame);
            let live_guard = state.platoon.is_some_and(|id| {
                self.assigned_value(team, s, id) > 0.
                    && team
                        .missions()
                        .iter()
                        .any(|(p, _, status, _)| *p == id && !status.terminal())
            });
            let completed_economic = request.completed
                && frame_valid
                && frame.is_some_and(|u| {
                    u.role == UnitRole::Factory
                        || self
                            .capabilities
                            .get(&u.definition)
                            .is_some_and(|c| c.extracts_metal > 0.)
                });
            let another_defense = team.missions().iter().any(|(id, order, ..)| {
                Some(*id) != state.platoon
                    && order.kind == MissionKind::Defend
                    && order.target == request.frame
            });
            let handoff = !changed
                && completed_economic
                && live_guard
                && !another_defense
                && state
                    .completed_at
                    .is_none_or(|first| s.tick.0 <= first.0.saturating_add(2))
                && s.tick < state.deadline;
            let active_handoff = handoff && frame.is_some_and(|u| u.active);
            let waiting_activation = handoff
                && !active_handoff
                && live_builder
                && s.tick.0 <= state.completed_at.unwrap_or(s.tick).0.saturating_add(2);
            let reason = if changed {
                Some("assignment_changed")
            } else if request.finished || (frame_valid && frame.is_some_and(|u| u.active)) {
                Some("completed")
            } else if !live_builder {
                Some("builder_lost")
            } else if frame.is_some() && !frame_valid {
                Some("frame_identity_invalid")
            } else if state.seen_frame && frame.is_none() {
                Some("frame_lost")
            } else if s.tick >= state.deadline {
                Some("escort_deadline")
            } else if state.platoon.is_some_and(|id| {
                team.missions()
                    .iter()
                    .find(|(p, ..)| *p == id)
                    .is_none_or(|(_, _, status, _)| status.terminal())
            }) {
                Some("guard_mission_terminal")
            } else {
                None
            };
            // Reinsert the state before propagating any error: it is the only
            // record tying a staged mission to its job and absolute deadline.
            // Dropping it would orphan the mission (no longer a construction
            // guard, never retired) and later renew the deadline.
            let advanced = if state.stopped {
                Ok(())
            } else if active_handoff {
                self.complete_guard(team, s, &mut state, request, &mut events)
            } else if waiting_activation {
                state.completed_at.get_or_insert(s.tick);
                state.request = request.clone();
                state.seen_frame = true;
                Ok(())
            } else if let Some(reason) = reason {
                let retired = self.retire_guard(team, s, &mut state, reason, &mut events);
                if retired.is_ok() {
                    state.stopped = true;
                    if matches!(reason, "escort_deadline" | "guard_mission_terminal") {
                        events.push(event(
                            "construction_security_unavailable",
                            None,
                            Some(request.builder),
                            format!(
                                "job {}: {reason}; deadline {}; request suppressed until removed",
                                request.job.0, state.deadline.0
                            ),
                        ));
                    }
                }
                retired
            } else {
                state.request = request.clone();
                state.seen_frame |= frame_valid;
                self.ensure_guard(team, s, config, &mut state, &mut events)
            };
            self.protected_sites.insert(request.job, state);
            advanced?;
        }
        events.extend(self.reapply_strategic_allocation(team, s)?);
        // Guarded-mode explicit allocation also keeps ordinary objectives
        // supplied when the caller selects Fixed to preserve scout exclusions.
        let normal = self.ordinary_allocation_specs(team, s);
        for spec in normal {
            self.fill_ordinary_combat(team, s, &spec, &mut events)?;
        }
        self.refresh_commitment(team, s)?;
        Ok(events)
    }

    fn complete_guard(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        state: &mut ProtectedSiteState,
        request: &ProtectedSiteRequest,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let id = state.platoon.ok_or(CoreError::Missing)?;
        let target = request.frame.ok_or(CoreError::Missing)?;
        let mut spec = self.specs.get(&id).cloned().ok_or(CoreError::Missing)?;
        spec.settings.mission = MissionKind::Defend;
        spec.settings.target = Some(target);
        spec.priority = 100;
        spec.desired_combat_value = self.config.defend_value;
        spec.objective_region = Region {
            center: s.own(target).ok_or(CoreError::Missing)?.position,
            radius: 0.,
        };
        // Keep the construction deadline and assembly, and change only the
        // objective through the team's transactional revision path. No roster
        // transfer or reset is needed; failure retains the original job state.
        revise(team, &spec, s)?;
        self.specs.insert(id, spec);
        self.assets.insert(target, id);
        state.request = request.clone();
        state.platoon = None;
        state.stopped = true;
        events.push(event(
            "construction_security_asset_handoff",
            None,
            Some(target),
            format!(
                "job {} platoon {}: completed asset; retained escort membership and deadline {}",
                request.job.0, id.0, state.deadline.0
            ),
        ));
        Ok(())
    }

    fn retire_guard(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        state: &mut ProtectedSiteState,
        reason: &str,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let retired = state.platoon;
        if let Some(id) = retired {
            if team.missions().iter().any(|(p, ..)| *p == id) {
                team.retire_opening_platoon(id, s.tick)?;
            }
            self.specs.remove(&id);
            // Forget the mission only after the team has actually released it,
            // so a failed retirement remains retryable.
            state.platoon = None;
        }
        events.push(event(
            "construction_security_retired",
            None,
            Some(state.request.builder),
            format!(
                "job {} platoon {:?}: {reason}",
                state.request.job.0, retired
            ),
        ));
        Ok(())
    }

    fn ensure_guard(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        config: &ConstructionSecurityConfig,
        state: &mut ProtectedSiteState,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let position = state.request.position;
        if state.platoon.is_none() {
            if team.missions().len() >= 32 {
                if state.blocker != Some("context_limit") {
                    events.push(event(
                        "construction_security_deferred",
                        None,
                        Some(state.request.builder),
                        format!("job {}: context_limit", state.request.job.0),
                    ));
                    state.blocker = Some("context_limit");
                }
                return Ok(());
            }
            let site = Region {
                center: position,
                radius: config.escort_radius.min(
                    (self.config.authority.radius
                        - self.config.authority.center.distance(position))
                    .max(0.),
                ),
            };
            if site.radius <= 0. {
                // A site on the very edge of the declared authority has no
                // region a guard could legally occupy. Suppress only this job;
                // it must never abort protection for every other site.
                state.stopped = true;
                events.push(event(
                    "construction_security_unavailable",
                    None,
                    Some(state.request.builder),
                    format!(
                        "job {}: site_outside_escort_authority; request suppressed until removed",
                        state.request.job.0
                    ),
                ));
                return Ok(());
            }
            let occupied: BTreeSet<_> = team
                .missions()
                .iter()
                .map(|(id, ..)| *id)
                .chain(team.retired_opening_missions().iter().map(|(id, ..)| *id))
                .collect();
            let id = loop {
                let id = PlatoonId(self.next_id);
                self.next_id = self.next_id.checked_add(1).ok_or(CoreError::InvalidInput)?;
                if !occupied.contains(&id) {
                    break id;
                }
            };
            let spec = PlatoonSpec {
                id,
                settings: BotConfig {
                    mission: MissionKind::Hold,
                    target: None,
                    region: self.config.authority,
                    rally: position,
                    arrival_radius: site.radius,
                    deadline: state.deadline,
                    expires: state.deadline,
                    cadences: Cadences {
                        execution: 15,
                        ..Default::default()
                    },
                    initial_squad_size: 4,
                    platoon_policy: PlatoonPolicy::Coordinated,
                    combat_execution: CombatExecution::Coordinated,
                    surround_transit: SurroundTransit::Separated,
                    station_recovery: StationRecovery::Supported,
                    terrain_navigation: TerrainNavigation::Shortest,
                    terrain_combat_egress_recovery: self.combat_egress_recovery,
                    ingress_witness_capture: self.ingress_witness_capture,
                    destruction_evidence: DestructionEvidence::Witnessed,
                    request_reinforcement: false,
                    budget: ResourceAmount::default(),
                    ..Default::default()
                },
                members: vec![],
                priority: 220,
                objective_region: site,
                assembly_region: site,
                desired_combat_value: config.min_escort_value,
            };
            team.add_opening_platoon(spec.clone(), s)?;
            self.specs.insert(id, spec);
            state.platoon = Some(id);
            events.push(event(
                "construction_security_staged",
                None,
                Some(state.request.builder),
                format!(
                    "job {} platoon {}: occupy public site; actual arrival required; deadline {}",
                    state.request.job.0, id.0, state.deadline.0
                ),
            ));
        }
        let id = state.platoon.ok_or(CoreError::Missing)?;
        let mut spec = self.specs.get(&id).cloned().ok_or(CoreError::Missing)?;
        if state.seen_frame && spec.settings.mission != MissionKind::Defend {
            // ProtectUntil requires an active exact own asset. Nanoframes are
            // inactive; the current active builder is the honest escort target.
            spec.settings.mission = MissionKind::Defend;
            spec.settings.target = Some(state.request.builder);
            spec.objective_region = self.config.authority;
            revise(team, &spec, s)?;
            self.specs.insert(id, spec.clone());
            events.push(event(
                "construction_security_protecting_builder",
                None,
                Some(state.request.builder),
                format!(
                    "job {} platoon {}: observed real frame {:?}; protect active builder",
                    state.request.job.0, id.0, state.request.frame
                ),
            ));
        }
        let assigned = self.assigned_value(team, s, id);
        let guard_key = team
            .missions()
            .into_iter()
            .find(|(p, ..)| *p == id)
            .map(|(_, o, ..)| o.key());
        let reserve_value: f64 = s
            .units
            .iter()
            .filter(|u| team.assignments().assignment(u.id) == Some(None))
            .filter(|u| {
                guard_key.is_none_or(|key| {
                    !self.reserve_unit_bound_to_other_live_mission(team, s, u.id, key)
                })
            })
            .filter(|u| qualified_eta(u, &spec, s).is_some())
            .filter_map(|u| self.combat_value(u, s))
            .sum();
        if assigned + reserve_value < spec.desired_combat_value {
            if let Some(raid) = self.raid.take() {
                // No direct platoon-to-platoon reparenting: retirement returns
                // reserves and the normal native reset acknowledgment gates
                // subsequent transfer_reserve calls.
                team.retire_opening_platoon(raid, s.tick)?;
                self.specs.remove(&raid);
                events.push(event(
                    "construction_security_raid_retasked",
                    None,
                    None,
                    format!(
                        "job {}: retired raid platoon {}; awaiting reserve reset",
                        state.request.job.0, raid.0
                    ),
                ));
            } else {
                self.retask_lower_priority_defense(
                    team,
                    s,
                    &spec,
                    assigned + reserve_value,
                    state.request.job.0,
                    events,
                )?;
            }
        }
        self.fill_combat(team, s, &spec, events)?;
        let local_value: f64 = team
            .assignments()
            .members(Some(id))
            .iter()
            .filter_map(|unit| s.own(*unit))
            .filter(|u| u.position.distance(position) <= config.escort_radius)
            .filter_map(|u| self.combat_value(u, s))
            .sum();
        let blocker = if local_value >= config.min_escort_value {
            "observed_guard_presence"
        } else if self.assigned_value(team, s, id) >= config.min_escort_value {
            "guard_arrival_pending"
        } else {
            "insufficient_qualified_combat_or_reset_pending"
        };
        if state.blocker != Some(blocker) {
            state.blocker = Some(blocker);
            events.push(event("construction_security_evidence", None, Some(state.request.builder),
                format!("job {}: {blocker}; observed local guard value {:.3}; required {:.3}; deadline {}",
                    state.request.job.0, local_value, config.min_escort_value, state.deadline.0)));
        }
        Ok(())
    }

    /// The admission minimum is a discrete floor: a guard one unit short of it is not an escort. Reserve
    /// handoff is the only way platoons gain units (no direct platoon-to-platoon transfer), so when the guard's
    /// own units plus the free reserve cannot reach the floor, retire just enough STRICTLY lower-priority
    /// Defend platoons to return the shortfall to the reserve. Never when total eligible value still cannot
    /// reach the floor (scarce force stays refused and reported), never a platoon whose asset has a known or
    /// unidentified contact within reach, and never the construction guards themselves. Each unit is counted
    /// once; retired platoons are recreated by the ordinary asset lifecycle and refill after the guard.
    fn retask_lower_priority_defense(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        guard: &PlatoonSpec,
        available: f64,
        job: u64,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let shortfall = guard.desired_combat_value - available;
        let mut donors: Vec<(u8, PlatoonId, f64)> = self
            .specs
            .values()
            .filter(|d| {
                d.id != guard.id
                    && d.priority < guard.priority
                    && d.settings.mission == MissionKind::Defend
                    && !self.is_construction_guard(d.id)
                    && !self.defense_under_threat(d, s)
            })
            .map(|d| (d.priority, d.id, self.assigned_value(team, s, d.id)))
            .filter(|(.., value)| *value > 0.)
            .collect();
        let total: f64 = donors.iter().map(|d| d.2).sum();
        if total + 1e-6 < shortfall {
            return Ok(());
        }
        donors.sort_by_key(|(priority, id, _)| (*priority, *id));
        let mut covered = 0.;
        for (_, id, value) in donors {
            if covered + 1e-6 >= shortfall {
                break;
            }
            team.retire_opening_platoon(id, s.tick)?;
            self.specs.remove(&id);
            self.assets.retain(|_, owner| *owner != id);
            covered += value;
            events.push(event(
                "construction_security_lower_priority_retasked",
                None,
                None,
                format!(
                    "job {job}: guard short by {shortfall:.3} of {:.3}; retired lower-priority defense platoon {} (value {value:.3}); awaiting reserve reset",
                    guard.desired_combat_value, id.0
                ),
            ));
        }
        Ok(())
    }

    /// A contact whose weapon reach (or an unknown reach) covers the defended objective keeps its defense.
    fn defense_under_threat(&self, defense: &PlatoonSpec, s: &ActorSnapshot) -> bool {
        s.current_contacts().any(|contact| {
            let reach = s
                .profile_for_contact(contact)
                .map_or(f32::INFINITY, |profile| profile.range.max(0.));
            contact.position.distance(defense.objective_region.center)
                <= reach + defense.objective_region.radius + contact.position_error
        })
    }

    fn combat_value(&self, own: &OwnUnit, s: &ActorSnapshot) -> Option<f64> {
        if !own.active
            || own.health <= 0.
            || own.role != UnitRole::Combat
            || self.config.scout_definitions.contains(&own.definition)
        {
            return None;
        }
        let p = s.profiles.get(&own.definition)?;
        if p.role != UnitRole::Combat
            || p.range <= 0.
            || (p.damage <= 0. && p.combat.nominal_dps <= 0.)
        {
            return None;
        }
        let value = (p.cost.metal + p.cost.energy / 60.)
            * f64::from((own.health / own.max_health).clamp(0., 1.));
        (value.is_finite() && value > 0.).then_some(value)
    }

    fn assigned_value(&self, team: &TeamRuntime, s: &ActorSnapshot, id: PlatoonId) -> f64 {
        team.assignments()
            .members(Some(id))
            .iter()
            .filter_map(|unit| s.own(*unit))
            .filter_map(|own| self.combat_value(own, s))
            .sum()
    }

    /// Positively source-qualified ordinary ground commitment. Pending reset
    /// remains nominal commitment here, never ready strength.
    pub(super) fn ordinary_ground_value(&self, own: &OwnUnit, s: &ActorSnapshot) -> Option<f64> {
        if !self
            .supply_readiness
            .as_ref()?
            .ground_definitions
            .contains(&own.definition)
        {
            return None;
        }
        self.combat_value(own, s)
    }

    pub(super) fn fill_combat(
        &self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        spec: &PlatoonSpec,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        self.fill_combat_inner(team, s, spec, events, false)
    }

    pub(super) fn fill_ordinary_combat(
        &self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        spec: &PlatoonSpec,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        self.fill_combat_inner(team, s, spec, events, true)
    }

    pub(super) fn reserve_unit_bound_to_other_live_mission(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        unit: UnitId,
        target_mission: MissionKey,
    ) -> bool {
        let Some(binding) = self.bound_supply_missions.get(&unit) else {
            return false;
        };
        let bound_mission = binding.mission;
        if bound_mission == target_mission {
            return false;
        }
        team.missions().iter().any(|(_, order, status, _)| {
            !status.terminal()
                && s.tick < order.deadline.min(order.expires)
                && order.key() == bound_mission
        })
    }

    fn fill_combat_inner(
        &self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        spec: &PlatoonSpec,
        events: &mut Vec<DecisionEvent>,
        ordinary: bool,
    ) -> Result<(), CoreError> {
        let Some((_, order, status, _)) = team
            .missions()
            .into_iter()
            .find(|(id, ..)| *id == spec.id)
        else {
            return Ok(());
        };
        if status.terminal() || s.tick >= order.deadline.min(order.expires) {
            return Ok(());
        }
        let mission_key = order.key();
        let selective = self.commitment.is_some() && ordinary;
        let uncredited_binding = |unit: &UnitId| {
            self.bound_supply_missions
                .get(unit)
                .filter(|_| self.observed_supply_readiness.get(unit) == Some(&None))
        };
        let mut value: f64 = team
            .assignments()
            .members(Some(spec.id))
            .iter()
            .filter(|id| {
                // Keep current in-flight commitments, but a superseded delivery
                // cannot fill the nominal slot and also remain unready for supply.
                !uncredited_binding(id)
                    .is_some_and(|binding| binding.historical || binding.mission != mission_key)
            })
            .filter_map(|id| s.own(*id))
            .filter_map(|own| {
                if selective {
                    self.ordinary_ground_value(own, s)
                } else {
                    self.combat_value(own, s)
                }
            })
            .sum();
        let mut candidates: Vec<_> = s
            .units
            .iter()
            .filter(|own| team.assignments().assignment(own.id) == Some(None))
            .filter(|own| !self.reserve_unit_bound_to_other_live_mission(team, s, own.id, mission_key))
            .filter(|own| {
                !uncredited_binding(&own.id)
                    .is_some_and(|binding| binding.historical && binding.mission == mission_key)
            })
            .filter_map(|own| {
                Some((
                    own,
                    if selective {
                        self.ordinary_ground_value(own, s)?
                    } else {
                        self.combat_value(own, s)?
                    },
                ))
            })
            .filter_map(|(own, value)| Some((own.id, value, qualified_eta(own, spec, s)?)))
            .collect();
        candidates.sort_by(|a, b| a.2.total_cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
        for (unit, credit, eta) in candidates {
            if value + 1e-6 >= spec.desired_combat_value {
                break;
            }
            if team.transfer_reserve(unit, spec.id, s.tick).is_ok() {
                value += credit;
                events.push(event("construction_operations_combat_allocated", None, Some(unit),
                    format!("platoon {} priority {}: source value {:.3}; public route ETA {:.3}s; reset and arrival still required", spec.id.0, spec.priority, credit, eta)));
            }
        }
        Ok(())
    }
}

fn qualified_eta(own: &OwnUnit, spec: &PlatoonSpec, s: &ActorSnapshot) -> Option<f64> {
    let p = s.profiles.get(&own.definition)?;
    let speed = own.speed.min(p.speed);
    if speed <= 0. || p.combat.radius <= 0. {
        return None;
    }
    let service = s.known_terrain.as_ref()?.service().ok()?;
    let class = s.own_movement_classes.get(&own.id)?;
    let mut bodies = vec![];
    for unit in s
        .units
        .iter()
        .filter(|u| u.health > 0. && matches!(u.role, UnitRole::Factory | UnitRole::Structure))
    {
        let radius = s.profiles.get(&unit.definition)?.combat.radius;
        if radius <= 0. {
            return None;
        }
        bodies.push(TerrainObstacle {
            center: unit.position,
            radius,
        });
    }
    for contact in s.current_contacts() {
        if let Some(profile) = s
            .profile_for_contact(contact)
            .filter(|p| p.speed == 0. && matches!(p.role, UnitRole::Factory | UnitRole::Structure))
        {
            if profile.combat.radius <= 0. {
                return None;
            }
            bodies.push(TerrainObstacle {
                center: contact.position,
                radius: profile.combat.radius + contact.position_error,
            });
        }
    }
    if bodies.len() > MAX_TERRAIN_OBSTACLES {
        return None;
    }
    let assembly = spec.assembly_region;
    let nearest = if assembly.contains(own.position) {
        own.position
    } else {
        assembly.center.toward(own.position, assembly.radius)
    };
    let eta = [nearest, assembly.center]
        .into_iter()
        .filter_map(|goal| {
            service
                .route_with_constraints(
                    class,
                    own.position,
                    goal,
                    p.combat.radius,
                    &[],
                    &bodies,
                    |a, b| spec.settings.region.contains(a) && spec.settings.region.contains(b),
                )
                .ok()
                .map(|route| route.length / f64::from(speed) + 1. / 30.)
        })
        .min_by(f64::total_cmp)?;
    (eta < spec.settings.deadline.0.saturating_sub(s.tick.0) as f64 / 30.).then_some(eta)
}
