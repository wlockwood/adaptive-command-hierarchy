//! Deterministic opening objectives from legal actor observations only.
use ach_core::strategic_opening::StrategicIntent;
use ach_core::{opening::ConstructionCapability, team::*, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[path = "protected_sites.rs"]
mod protected_sites;
pub use protected_sites::{ConstructionSecurityConfig, ProtectedSiteRequest};
#[path = "commitment_policy.rs"]
mod commitment_policy;
#[path = "strategic_operations.rs"]
mod strategic_operations;
#[path = "supply_readiness.rs"]
mod supply_readiness;
pub use commitment_policy::{CommitmentChoice, OpeningCommitmentReport};
#[cfg(test)]
#[path = "commitment_policy_tests.rs"]
mod commitment_policy_tests;

/// Current ready force shortfall of one actual objective. Pending factory or
/// reset work is deliberately absent from this value.
#[derive(Clone, Debug)]
pub struct OpeningSupplyDemandView {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub priority: u8,
    pub expires: Tick,
    pub ready_shortfall: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct OpeningOperationsConfig {
    pub authority: Region,
    /// A declared public starting-region prior, never a live enemy position.
    pub enemy_survey: Region,
    pub deadline: Tick,
    pub scout_definitions: Vec<String>,
    pub defend_value: f64,
    pub raid_value: f64,
    pub seed: u64,
}

pub struct OpeningOperations {
    config: OpeningOperationsConfig,
    capabilities: Arc<BTreeMap<String, ConstructionCapability>>,
    specs: BTreeMap<PlatoonId, PlatoonSpec>,
    assets: BTreeMap<UnitId, PlatoonId>,
    raid: Option<PlatoonId>,
    closed_raids: BTreeSet<UnitId>,
    next_id: u64,
    last_tick: Option<Tick>,
    scout_blockers: BTreeSet<(UnitId, &'static str)>,
    protected_sites: BTreeMap<JobId, protected_sites::ProtectedSiteState>,
    strategic_intent: Option<StrategicIntent>,
    strategic_planning: bool,
    ingress_witness_capture: bool,
    supply_readiness: Option<supply_readiness::SupplyReadiness>,
    commitment: Option<commitment_policy::CommitmentPolicy>,
}

impl OpeningOperations {
    pub fn new(
        config: OpeningOperationsConfig,
        capabilities: Arc<BTreeMap<String, ConstructionCapability>>,
    ) -> Result<Self, CoreError> {
        if !config.authority.valid()
            || config.authority.radius <= 0.
            || !config.enemy_survey.valid()
            || config.enemy_survey.radius <= 0.
            || config.authority.center.distance(config.enemy_survey.center)
                + config.enemy_survey.radius
                > config.authority.radius + 0.01
            || config.deadline.0 == 0
            || !config.defend_value.is_finite()
            || config.defend_value <= 0.
            || !config.raid_value.is_finite()
            || config.raid_value <= 0.
            || config
                .scout_definitions
                .iter()
                .any(|name| name.trim().is_empty())
            || capabilities
                .values()
                .any(|c| !c.extracts_metal.is_finite() || c.extracts_metal < 0.)
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            config,
            capabilities,
            specs: Default::default(),
            assets: Default::default(),
            raid: None,
            closed_raids: Default::default(),
            next_id: 1,
            last_tick: None,
            scout_blockers: Default::default(),
            protected_sites: Default::default(),
            strategic_intent: None,
            strategic_planning: false,
            ingress_witness_capture: false,
            supply_readiness: None,
            commitment: None,
        })
    }

    pub fn with_ingress_witness_capture(mut self, enabled: bool) -> Self {
        self.ingress_witness_capture = enabled;
        self
    }

    pub fn specs(&self) -> impl Iterator<Item = &PlatoonSpec> {
        self.specs.values()
    }

    /// Call after TeamRuntime::step for this exact snapshot. Reauthorize any
    /// already-produced commands after this call: explicit reserve handoffs may
    /// advance epochs before native emission.
    pub fn update(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<Vec<DecisionEvent>, CoreError> {
        s.validate()?;
        if self.last_tick.is_some_and(|tick| s.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        self.last_tick = Some(s.tick);
        let mut events = vec![];
        let missions = team.missions();
        for (id, order, status, reason) in &missions {
            if !self.specs.contains_key(id) || !status.terminal() {
                continue;
            }
            team.retire_opening_platoon(*id, s.tick)?;
            if self.raid == Some(*id) {
                if let Some(target) = order.target {
                    self.closed_raids.insert(target);
                }
                self.raid = None;
            }
            self.assets.retain(|_, owner| owner != id);
            self.specs.remove(id);
            events.push(event(
                "opening_mission_retired",
                Some(order.key()),
                order.target,
                format!("platoon {}: {status:?}; {reason:?}", id.0),
            ));
        }
        if s.tick >= self.config.deadline {
            return Ok(events);
        }

        let economic: Vec<_> = s
            .units
            .iter()
            .filter(|u| {
                u.active
                    && u.health > 0.
                    && u.speed == 0.
                    && (u.role == UnitRole::Factory
                        || self
                            .capabilities
                            .get(&u.definition)
                            .is_some_and(|c| c.extracts_metal > 0.))
            })
            .map(|u| (u.id, u.position))
            .collect();
        for (target, position) in economic {
            if self.assets.contains_key(&target)
                || self.has_pending_asset_guard(target)
                || team.missions().len() >= 32
            {
                continue;
            }
            // Respect any parent-managed objective already defending this asset.
            if team
                .missions()
                .iter()
                .any(|(_, o, _, _)| o.kind == MissionKind::Defend && o.target == Some(target))
            {
                continue;
            }
            let Some(spec) = self.make_spec(team, s, MissionKind::Defend, target, position)? else {
                continue;
            };
            let id = spec.id;
            team.add_opening_platoon(spec.clone(), s)?;
            self.assets.insert(target, id);
            self.specs.insert(id, spec);
            let order = team
                .missions()
                .into_iter()
                .find(|(p, ..)| *p == id)
                .ok_or(CoreError::Missing)?
                .1;
            events.push(event(
                "opening_mission_created",
                Some(order.key()),
                Some(target),
                format!("platoon {}: Defend exact economic asset", id.0),
            ));
        }
        if self.raid.is_none()
            && !self.protected_sites.values().any(|site| !site.stopped)
            && team.missions().len() < 32
            && !team
                .missions()
                .iter()
                .any(|(_, order, status, _)| order.kind == MissionKind::Raid && !status.terminal())
        {
            // Catalog facts rank an identified current contact; they never
            // discover a hidden entity or turn remembered positions into proof.
            let target = s
                .current_contacts()
                .filter(|c| !self.strategic_planning || s.profile_for_contact(c).is_some())
                .filter(|c| {
                    !self.closed_raids.contains(&c.id) && self.config.authority.contains(c.position)
                })
                .filter(|c| {
                    !team
                        .missions()
                        .iter()
                        .any(|(_, o, _, _)| o.kind == MissionKind::Raid && o.target == Some(c.id))
                })
                .min_by_key(|c| (self.contact_rank(c, s), c.id))
                .cloned();
            if let Some(target) = target {
                if let Some(spec) =
                    self.make_spec(team, s, MissionKind::Raid, target.id, target.position)?
                {
                    let id = spec.id;
                    team.add_opening_platoon(spec.clone(), s)?;
                    self.raid = Some(id);
                    self.specs.insert(id, spec);
                    let order = team
                        .missions()
                        .into_iter()
                        .find(|(p, ..)| *p == id)
                        .ok_or(CoreError::Missing)?
                        .1;
                    events.push(event(
                        "opening_mission_created",
                        Some(order.key()),
                        Some(target.id),
                        format!("platoon {}: Raid legally observed asset/contact", id.0),
                    ));
                }
            }
        }

        self.clean_jobs(team, s, &mut events)?;
        let scouts: Vec<_> = s
            .units
            .iter()
            .filter(|u| {
                u.active
                    && u.health > 0.
                    && u.role == UnitRole::Combat
                    && self.config.scout_definitions.contains(&u.definition)
            })
            .map(|u| u.id)
            .collect();
        for scout in scouts {
            let destination = match team.assignments().assignment(scout) {
                Some(Some(id))
                    if self.specs.contains_key(&id) && !self.is_construction_guard(id) =>
                {
                    Some(id)
                }
                Some(None) => self
                    .specs
                    .values()
                    .filter(|p| !self.is_construction_guard(p.id))
                    .filter(|p| p.settings.mission == MissionKind::Defend)
                    .min_by_key(|p| {
                        (
                            s.own(p.settings.target.unwrap_or(UnitId(0)))
                                .is_none_or(|u| u.role != UnitRole::Factory),
                            p.id,
                        )
                    })
                    .map(|p| p.id),
                _ => None,
            };
            let Some(destination) = destination else {
                continue;
            };
            let mut spec = self.specs[&destination].clone();
            if spec.settings.scouting.jobs.iter().any(|job| {
                job.unit == scout
                    && job.active_at(s.tick)
                    && job.kind == ScoutJobKind::Reconnaissance
            }) {
                continue;
            }
            if !target_available(&spec, s) {
                self.blocked(scout, "target_contact_unavailable", &mut events);
                continue;
            }
            if team.assignments().assignment(scout) == Some(None) {
                if team.transfer_reserve(scout, destination, s.tick).is_err() {
                    self.blocked(scout, "reserve_handoff_pending", &mut events);
                    continue;
                }
            }
            spec.members = living_members(team, destination, s);
            spec.settings
                .scouting
                .jobs
                .retain(|job| spec.members.contains(&job.unit));
            spec.settings.scouting.policy = ScoutingPolicy::Evasive;
            spec.settings.scouting.seed = self.config.seed;
            spec.settings.scouting.jobs.push(ScoutJob {
                unit: scout,
                kind: ScoutJobKind::Reconnaissance,
                from: s.tick,
                until: Some(self.config.deadline),
                area: Some(self.config.enemy_survey),
            });
            revise(team, &spec, s)?;
            self.specs.insert(destination, spec);
            self.scout_blockers.retain(|(unit, _)| *unit != scout);
            let key = team
                .missions()
                .into_iter()
                .find(|(id, ..)| *id == destination)
                .map(|(_, o, _, _)| o.key());
            events.push(event("opening_scout_assigned", key, Some(scout), format!("platoon {}: explicit reconnaissance over public survey prior; native reset remains required", destination.0)));
        }
        events.extend(self.reapply_strategic_allocation(team, s)?);
        // The protected-site allocator serves guards first when they exist.
        // Without guards, the same allocator also serves opt-in Strategy under
        // Fixed allocation; only free reserves can cross its ownership path.
        if self.active_strategic_intent(s.tick).is_some()
            && !self.protected_sites.values().any(|site| !site.stopped)
        {
            let ordinary = self.ordinary_allocation_specs(team, s);
            for spec in ordinary {
                self.fill_ordinary_combat(team, s, &spec, &mut events)?;
            }
        }
        self.refresh_commitment(team, s)?;
        Ok(events)
    }

    fn blocked(&mut self, unit: UnitId, reason: &'static str, events: &mut Vec<DecisionEvent>) {
        if self.scout_blockers.insert((unit, reason)) {
            events.push(event(
                "opening_scout_deferred",
                None,
                Some(unit),
                reason.into(),
            ));
        }
    }

    fn clean_jobs(
        &mut self,
        team: &mut TeamRuntime,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
    ) -> Result<(), CoreError> {
        let ids: Vec<_> = self.specs.keys().copied().collect();
        for id in ids {
            let mut spec = self.specs[&id].clone();
            let before = spec.settings.scouting.jobs.len();
            let members = living_members(team, id, s);
            spec.settings
                .scouting
                .jobs
                .retain(|job| members.contains(&job.unit));
            if before == spec.settings.scouting.jobs.len() || !target_available(&spec, s) {
                continue;
            }
            spec.members = members;
            revise(team, &spec, s)?;
            self.specs.insert(id, spec);
            events.push(event(
                "opening_scout_jobs_reconciled",
                None,
                None,
                format!("platoon {}: removed dead or unassigned scout jobs", id.0),
            ));
        }
        Ok(())
    }

    fn contact_rank(&self, contact: &Contact, s: &ActorSnapshot) -> u8 {
        let Some(name) = &contact.identity else {
            return 2;
        };
        if s.profiles
            .get(name)
            .is_some_and(|p| p.role == UnitRole::Factory)
        {
            0
        } else if self
            .capabilities
            .get(name)
            .is_some_and(|c| c.extracts_metal > 0.)
        {
            1
        } else {
            2
        }
    }

    fn make_spec(
        &mut self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        kind: MissionKind,
        target: UnitId,
        position: Point2,
    ) -> Result<Option<PlatoonSpec>, CoreError> {
        if !self.config.authority.contains(position) {
            return Ok(None);
        }
        let base = if kind == MissionKind::Defend {
            s.own(target)
        } else {
            s.units
                .iter()
                .filter(|u| {
                    u.active
                        && u.health > 0.
                        && matches!(u.role, UnitRole::Factory | UnitRole::Builder)
                })
                .min_by_key(|u| (u.role != UnitRole::Factory, u.id))
        };
        let Some(base) = base else {
            return Ok(None);
        };
        let Some(assembly) = self.assembly(base, s) else {
            return Ok(None);
        };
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
        let objective = Region {
            center: position,
            radius: 350.0f32.min(
                (self.config.authority.radius - self.config.authority.center.distance(position))
                    .max(0.),
            ),
        };
        let settings = BotConfig {
            mission: kind,
            target: Some(target),
            region: self.config.authority,
            rally: assembly.center,
            arrival_radius: assembly.radius,
            deadline: self.config.deadline,
            expires: self.config.deadline,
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
            ingress_witness_capture: self.ingress_witness_capture,
            destruction_evidence: DestructionEvidence::Witnessed,
            request_reinforcement: false,
            budget: ResourceAmount::default(),
            ..Default::default()
        };
        let (priority, desired_combat_value) = self.strategic_allocation(kind, s.tick);
        Ok(Some(PlatoonSpec {
            id,
            settings,
            members: vec![],
            priority,
            objective_region: objective,
            assembly_region: assembly,
            desired_combat_value,
        }))
    }

    fn assembly(&self, base: &OwnUnit, s: &ActorSnapshot) -> Option<Region> {
        let heading = (self.config.enemy_survey.center.z - base.position.z)
            .atan2(self.config.enemy_survey.center.x - base.position.x);
        let footprint = self.capabilities.get(&base.definition).map_or(0., |c| {
            (c.footprint[0] as f32).hypot(c.footprint[1] as f32) * 8.
        });
        let body = s
            .profiles
            .get(&base.definition)
            .map_or(footprint, |p| footprint.max(p.combat.radius));
        for radius in [256.0f32, 128., 64., 32.] {
            if s.map_size.x < 2. * radius || s.map_size.z < 2. * radius {
                continue;
            }
            let distance = 300.0f32.max(body + radius + 32.);
            for offset in [0.0f32, 45., -45., 90., -90., 135., -135., 180.] {
                let angle = heading + offset.to_radians();
                let center = Point2::new(
                    (base.position.x + angle.cos() * distance).clamp(radius, s.map_size.x - radius),
                    (base.position.z + angle.sin() * distance).clamp(radius, s.map_size.z - radius),
                );
                if center.distance(base.position) > radius + body
                    && center.distance(self.config.authority.center) + radius
                        <= self.config.authority.radius + 0.01
                {
                    return Some(Region { center, radius });
                }
            }
        }
        None
    }
}

fn living_members(team: &TeamRuntime, id: PlatoonId, s: &ActorSnapshot) -> Vec<UnitId> {
    team.assignments()
        .members(Some(id))
        .into_iter()
        .filter(|id| s.own(*id).is_some_and(|u| u.active && u.health > 0.))
        .collect()
}

fn revise(team: &mut TeamRuntime, spec: &PlatoonSpec, s: &ActorSnapshot) -> Result<(), CoreError> {
    let mut revision = spec.clone();
    // Empty means retain authoritative membership. Its loss history may still
    // contain dead units; TeamRuntime fills the live roster itself before
    // validating scout jobs. This never requests a membership change.
    revision.members.clear();
    team.update_opening_platoon(revision, s)
}

fn target_available(spec: &PlatoonSpec, s: &ActorSnapshot) -> bool {
    spec.settings.target.is_some_and(|id| {
        if spec.settings.mission == MissionKind::Defend {
            s.own(id).is_some_and(|u| u.active && u.health > 0.)
        } else {
            s.current_contacts().any(|c| c.id == id)
        }
    })
}

fn event(
    name: &str,
    mission: Option<MissionKey>,
    unit: Option<UnitId>,
    detail: String,
) -> DecisionEvent {
    DecisionEvent {
        tier: Tier::Operations,
        event: name.into(),
        mission,
        unit,
        detail,
    }
}
