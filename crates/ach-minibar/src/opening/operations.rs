//! Deterministic opening objectives from legal actor observations only.
use ach_core::strategic_opening::{MultiwaveDemand, StrategicIntent};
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
#[path = "learned_operations.rs"]
mod learned_operations;
pub use commitment_policy::{CommitmentChoice, OpeningCommitmentReport};
pub use learned_operations::MultiwaveOperationsPoll;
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

pub(crate) struct ObservedSupplyBinding {
    pub mission: MissionKey,
    pub historical: bool,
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
    multiwave_demand: Option<MultiwaveDemand>,
    strategic_planning: bool,
    ingress_witness_capture: bool,
    combat_egress_recovery: bool,
    supply_readiness: Option<supply_readiness::SupplyReadiness>,
    observed_supply_readiness: BTreeMap<UnitId, Option<MissionKey>>,
    bound_supply_missions: BTreeMap<UnitId, ObservedSupplyBinding>,
    commitment: Option<commitment_policy::CommitmentPolicy>,
    learned: Option<learned_operations::LearnedOperations>,
    combat_policies: Option<super::OpeningCombatPolicies>,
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
            multiwave_demand: None,
            strategic_planning: false,
            ingress_witness_capture: false,
            combat_egress_recovery: false,
            supply_readiness: None,
            observed_supply_readiness: BTreeMap::new(),
            bound_supply_missions: BTreeMap::new(),
            commitment: None,
            learned: None,
            combat_policies: None,
        })
    }

    pub fn with_ingress_witness_capture(mut self, enabled: bool) -> Self {
        self.ingress_witness_capture = enabled;
        self
    }

    pub(crate) fn with_combat_egress_recovery(mut self, enabled: bool) -> Self {
        self.combat_egress_recovery = enabled;
        self
    }

    pub(crate) fn set_combat_policies(&mut self, policies: super::OpeningCombatPolicies) {
        self.combat_policies = Some(policies);
    }

    pub(crate) fn set_observed_supply_readiness(
        &mut self,
        readiness: BTreeMap<UnitId, Option<MissionKey>>,
    ) {
        self.observed_supply_readiness = readiness;
    }

    pub(crate) fn set_bound_supply_missions(
        &mut self,
        bound: BTreeMap<UnitId, ObservedSupplyBinding>,
    ) {
        self.bound_supply_missions = bound;
    }

    /// Read-only actor-legal candidate projection over current OpeningOperations state.
    pub fn project_candidates(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Result<super::operations_candidates::OperationsCandidateReport, CoreError> {
        self.project_candidates_with_policy(team, s, self.learned.as_ref())
    }

    fn project_candidates_with_policy(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
        policy: Option<&learned_operations::LearnedOperations>,
    ) -> Result<super::operations_candidates::OperationsCandidateReport, CoreError> {
        use super::operations_candidates::{
            CandidateInputs, CandidateProjectionConfig, OperationBinding, ProductionFact,
            PublicTravel, ReadyForce, RouteFact, project_candidates,
        };
        use ach_core::capability_supply::Capability;
        use ach_core::operations_ranking::ObjectiveKind;

        team.validate_opening_observation(s)?;
        let mut bindings = Vec::new();
        let mut seen_bindings = BTreeSet::new();
        for (id, order, status, _) in team.missions() {
            if self.is_construction_guard(id)
                || status.terminal()
                || !matches!(order.kind, MissionKind::Defend | MissionKind::Raid)
            {
                continue;
            }
            let Some(target) = order.target else {
                continue;
            };
            let kind = if order.kind == MissionKind::Defend {
                ObjectiveKind::DefendAsset
            } else {
                ObjectiveKind::Raid
            };
            if !seen_bindings.insert((kind, target)) {
                continue;
            }
            let pending = policy
                .and_then(|learned| learned.pending_by_platoon.get(&id).copied())
                .unwrap_or(0.0);
            let ready_shortfall = self.specs.get(&id).and_then(|spec| {
                let mut ready = Some(0.0);
                for unit in team.assignments().members(Some(id)) {
                    ready = ready
                        .zip(self.ready_source_value(team, s, unit))
                        .map(|(a, b)| a + b);
                }
                ready.and_then(|value| {
                    let gap = if pending > 0.0 {
                        0.0
                    } else {
                        (spec.desired_combat_value - value).max(0.0)
                    };
                    let gap = if gap <= 1e-6 { 0.0 } else { gap };
                    gap.is_finite().then_some(gap)
                })
            });
            bindings.push(OperationBinding {
                kind,
                target,
                mission: order.key(),
                expires: order.deadline.min(order.expires),
                ready_shortfall,
            });
        }
        let extractor_definitions: BTreeSet<String> = self
            .capabilities
            .iter()
            .filter(|(_, c)| c.extracts_metal > 0.0)
            .map(|(name, _)| name.clone())
            .collect();

        let mut ready_value = Some(0.0_f64);
        let mut ready_caps = BTreeSet::new();
        let mut speed_sum = 0.0_f64;
        let mut speed_count = 0usize;
        for unit in team.assignments().members(None) {
            if !team.opening_member_ready(unit) || self.observed_supply_readiness.contains_key(&unit)
            {
                continue;
            }
            let Some(own) = s.own(unit) else {
                ready_value = None;
                continue;
            };
            if !own.active || own.health <= 0.0 || own.role != UnitRole::Combat {
                continue;
            }
            if self.config.scout_definitions.contains(&own.definition) {
                ready_caps.insert(Capability::Recon);
                continue;
            }
            if self
                .supply_readiness
                .as_ref()
                .is_some_and(|facts| !facts.ground_definitions.contains(&own.definition))
            {
                continue;
            }
            let Some(profile) = s.profiles.get(&own.definition) else {
                ready_value = None;
                continue;
            };
            if profile.role != UnitRole::Combat {
                ready_value = None;
                continue;
            }
            if profile.range <= 0.0 || (profile.damage <= 0.0 && profile.combat.nominal_dps <= 0.0) {
                continue;
            }
            let unit_val = (profile.cost.metal + profile.cost.energy / 60.0)
                * f64::from((own.health / own.max_health).clamp(0.0, 1.0));
            if !unit_val.is_finite() || unit_val < 0.0 {
                ready_value = None;
                continue;
            }
            ready_caps.insert(Capability::GroundCombat);
            ready_value = ready_value.map(|v| v + unit_val);
            if own.speed.is_finite() && own.speed > 0.0 {
                speed_sum += f64::from(own.speed);
                speed_count += 1;
            }
        }
        let force_speed = if speed_count > 0 {
            Some((speed_sum / speed_count as f64) as f32)
        } else {
            let mean = |ground_only: bool| {
                s.profiles
                    .values()
                    .filter(|p| {
                        p.role == UnitRole::Combat
                            && (!ground_only || p.combat.ground_movement)
                            && p.speed.is_finite()
                            && p.speed > 0.0
                    })
                    .fold((0.0_f64, 0usize), |(sum, count), p| {
                        (sum + f64::from(p.speed), count + 1)
                    })
            };
            let (sum, count) = {
                let ground = mean(true);
                if ground.1 > 0 { ground } else { mean(false) }
            };
            Some(if count > 0 {
                (sum / count as f64) as f32
            } else {
                50.0
            })
        };
        let origin = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0 && self.config.authority.contains(u.position))
            .min_by_key(|u| (u.role != UnitRole::Factory, u.role != UnitRole::Builder, u.id))
            .map(|u| u.position)
            .unwrap_or(self.config.authority.center);
        let mut routes = BTreeMap::new();
        for u in s
            .units
            .iter()
            .filter(|u| {
                u.active
                    && u.health > 0.0
                    && u.speed == 0.0
                    && (u.role == UnitRole::Factory || extractor_definitions.contains(&u.definition))
                    && self.config.authority.contains(u.position)
            })
            .take(super::operations_candidates::MAX_SCANNED_ASSETS)
        {
            routes.insert(
                u.id,
                RouteFact::Feasible {
                    length: origin.distance(u.position).max(1.0),
                },
            );
        }
        for c in s
            .current_contacts()
            .filter(|c| self.config.authority.contains(c.position))
            .take(super::operations_candidates::MAX_SCANNED_CONTACTS)
        {
            routes.insert(
                c.id,
                RouteFact::Feasible {
                    length: origin.distance(c.position).max(1.0),
                },
            );
        }
        let travel = PublicTravel {
            force_speed,
            routes,
            survey_route: Some(RouteFact::Feasible {
                length: origin.distance(self.config.enemy_survey.center).max(1.0),
            }),
        };
        let empty = BTreeMap::<Capability, ProductionFact>::new();
        let producible = policy.map_or(&empty, |policy| &policy.production);
        let delivery_eta_seconds = if ready_value.unwrap_or(0.0) > 0.0 {
            Some(1.0)
        } else {
            producible
                .get(&Capability::GroundCombat)
                .and_then(|p| p.eta_seconds)
                .or(Some(12.0))
        };
        let ready = ReadyForce {
            value: ready_value,
            capabilities: Some(ready_caps),
            delivery_eta_seconds,
        };
        let intent = self.effective_strategic_intent(s.tick);
        let inputs = CandidateInputs {
            snapshot: s,
            authority: self.config.authority,
            enemy_survey: self.config.enemy_survey,
            deadline: self.config.deadline,
            bindings: &bindings,
            closed_raid_targets: &self.closed_raids,
            extractor_definitions: &extractor_definitions,
            travel: &travel,
            intent: intent.as_deref(),
            ready: &ready,
            producible,
        };
        let mut config = CandidateProjectionConfig::default();
        if policy.is_some() {
            config.defend_force_value = self.config.defend_value;
            config.raid_force_value = self.config.raid_value;
        }
        project_candidates(&config, &inputs)
    }

    pub(super) fn plan_candidates_for_feedback(
        &self,
        team: &TeamRuntime,
        s: &ActorSnapshot,
    ) -> Vec<ach_core::operations_continuity::PlanCandidate> {
        use super::operations_candidates::{Feasibility as CandFeasibility, ObjectiveSource, ShortfallClass};
        use ach_core::operations_continuity::PlanCandidate;
        use ach_core::operations_ranking::ObjectiveKind;

        let Ok(report) = self.project_candidates_with_policy(team, s, self.learned_override()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for cand in &report.candidates {
            let kind = match cand.source.kind {
                ObjectiveKind::DefendAsset => MissionKind::Defend,
                ObjectiveKind::Raid => MissionKind::Raid,
                ObjectiveKind::Recon | ObjectiveKind::Defer => continue,
            };
            let feasibility = match &cand.feasibility {
                CandFeasibility::Executable => Feasibility::Feasible,
                CandFeasibility::Shortfall(ctx)
                    if matches!(
                        ctx.class,
                        ShortfallClass::ForceGap | ShortfallClass::ProducibleCapability
                    ) =>
                {
                    Feasibility::AtRisk
                }
                _ => continue,
            };
            if !cand.ranked.net_score.is_finite() || cand.ranked.net_score <= 0.0 {
                continue;
            }
            let mission_id = cand
                .source
                .mission
                .map_or_else(|| MissionId(cand.source.objective.0.max(1)), |m| m.id);
            let protected_asset = match cand.source.source {
                ObjectiveSource::OwnAsset(unit) => Some(unit),
                _ => None,
            };
            let emergency = report
                .ranking_input
                .candidates
                .iter()
                .find(|c| c.id == cand.source.objective)
                .is_some_and(|c| c.critical_defense_urgency > 0);
            out.push(PlanCandidate {
                mission_id,
                kind,
                score: cand.ranked.net_score,
                switch_cost: 0.0,
                emergency,
                protected_asset,
                feasibility,
                expires: cand.ranked.deadline,
                deadline: cand.ranked.deadline,
            });
            if out.len() >= 32 {
                break;
            }
        }
        out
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

        if self.multiwave_demand_expired(s.tick) {
            events.extend(self.set_multiwave_demand(team, s, None)?);
        }
        self.poll_learned_policy(team, s, &mut events)?;
        let mut economic: Vec<_> = s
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
        if let Some(learned) = self.learned_override() {
            economic.sort_by_key(|(target, _)| !learned.selects(MissionKind::Defend, Some(*target)));
        }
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
                .filter(|c| self.learned_selects(MissionKind::Raid, Some(c.id), s))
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
            if let Some(target) = target
                && let Some(spec) =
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
            if self.learned_override().is_some_and(|p| !p.recon_selected()) {
                continue;
            }
            if !target_available(&spec, s) {
                self.blocked(scout, "target_contact_unavailable", &mut events);
                continue;
            }
            if team.assignments().assignment(scout) == Some(None)
                && team.transfer_reserve(scout, destination, s.tick).is_err() {
                    self.blocked(scout, "reserve_handoff_pending", &mut events);
                    continue;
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
        let mut settings = BotConfig {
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
            terrain_combat_egress_recovery: self.combat_egress_recovery,
            ingress_witness_capture: self.ingress_witness_capture,
            destruction_evidence: DestructionEvidence::Witnessed,
            request_reinforcement: false,
            budget: ResourceAmount::default(),
            ..Default::default()
        };
        if let Some(policies) = &self.combat_policies {
            settings.platoon_policy = PlatoonPolicy::Learned;
            settings.platoon_model = Some(policies.platoon.clone());
            settings.policy_trace = true;
            settings.selector = SelectorPolicy::Tactical;
            settings.squad_model = Some(match &policies.squad {
                Some(model) => model.clone(),
                None => ach_core::squad_policy::identity_model()?,
            });
            settings.squad_trace = true;
        }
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
        let position = if spec.settings.mission == MissionKind::Defend {
            s.own(id)
                .filter(|u| u.active && u.health > 0.)
                .map(|u| u.position)
        } else {
            s.current_contacts().find(|c| c.id == id).map(|c| c.position)
        };
        // TeamRuntime requires the target to remain in the objective region
        // even when only the scout jobs are changing.
        position.is_some_and(|p| spec.objective_region.contains(p))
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
