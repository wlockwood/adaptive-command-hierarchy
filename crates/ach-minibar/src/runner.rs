use crate::*;
use ach_core::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub side: u8,
    pub definition: String,
    pub position: Point2,
    #[serde(default = "one")]
    pub health_fraction: f32,
}
fn one() -> f32 {
    1.0
}
/// Scenario-level scout job by stable spawn name; resolved to the unit's
/// native identifier after world construction. Never inferred from a definition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoutAssignmentSpec {
    pub name: String,
    pub job: ScoutJobKind,
    #[serde(default)]
    pub from: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Tick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Region>,
}
fn no_scout_assignments(jobs: &[Vec<ScoutAssignmentSpec>; 2]) -> bool {
    jobs.iter().all(Vec::is_empty)
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SensorConfig {
    pub sight: f32,
    pub radar: f32,
    pub error: f32,
}
impl Default for SensorConfig {
    fn default() -> Self {
        Self {
            sight: 450.0,
            radar: 0.0,
            error: 32.0,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EpisodeConfig {
    pub schema_version: u32,
    pub name: String,
    pub seed: u64,
    pub max_ticks: u64,
    pub map_size: Point2,
    pub starting_resources: ResourceAmount,
    pub block_factory_exit: bool,
    pub catalog_path: Option<PathBuf>,
    pub map_path: Option<PathBuf>,
    pub spawns: Vec<SpawnConfig>,
    #[serde(skip_serializing_if = "no_mission_targets")]
    pub mission_targets: [Option<String>; 2],
    /// Opt-in per-side scout assignments by spawn name (see `BotConfig::scouting`).
    #[serde(skip_serializing_if = "no_scout_assignments")]
    pub scout_assignments: [Vec<ScoutAssignmentSpec>; 2],
    pub bots: [BotConfig; 2],
    pub sensors: [SensorConfig; 2],
}
fn no_mission_targets(targets: &[Option<String>; 2]) -> bool {
    targets.iter().all(Option::is_none)
}
impl Default for EpisodeConfig {
    fn default() -> Self {
        let a = BotConfig::default();
        let b = BotConfig {
            region: Region {
                center: Point2::new(650.0, 200.0),
                radius: 230.0,
            },
            rally: Point2::new(800.0, 200.0),
            product: "fixture-foe".into(),
            ..BotConfig::default()
        };
        Self {
            schema_version: 1,
            name: "synthetic-hold".into(),
            seed: 7,
            max_ticks: 300,
            map_size: Point2::new(1024.0, 512.0),
            starting_resources: ResourceAmount::new(1000.0, 1000.0),
            block_factory_exit: false,
            catalog_path: None,
            map_path: None,
            mission_targets: [None, None],
            scout_assignments: [vec![], vec![]],
            spawns: vec![
                SpawnConfig {
                    name: None,
                    side: 0,
                    definition: "fixture-ranger".into(),
                    position: Point2::new(200.0, 200.0),
                    health_fraction: 1.0,
                },
                SpawnConfig {
                    name: None,
                    side: 0,
                    definition: "fixture-ranger".into(),
                    position: Point2::new(200.0, 240.0),
                    health_fraction: 1.0,
                },
                SpawnConfig {
                    name: None,
                    side: 1,
                    definition: "fixture-foe".into(),
                    position: Point2::new(650.0, 200.0),
                    health_fraction: 1.0,
                },
                SpawnConfig {
                    name: None,
                    side: 1,
                    definition: "fixture-foe".into(),
                    position: Point2::new(650.0, 240.0),
                    health_fraction: 1.0,
                },
            ],
            bots: [a, b],
            sensors: [SensorConfig::default(), SensorConfig::default()],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SideOutcome {
    pub side: u8,
    pub mission: MissionKind,
    pub success: bool,
    pub actor_completed: bool,
    pub actor_status: MissionStatus,
    pub actor_reason: Option<TerminalReason>,
    pub surviving_units: usize,
    pub losses: usize,
    pub delivered: bool,
    pub delivered_on_time: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_target: Option<UnitId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_target_health_fraction: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_target_health_deficit: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raid_target_damage_fraction: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
struct TargetHealthProgress {
    initial: f64,
    latest: f64,
    destroyed: bool,
}

impl TargetHealthProgress {
    fn fraction(self) -> f32 {
        let final_health = if self.destroyed { 0.0 } else { self.latest };
        ((self.initial - final_health).max(0.0) / self.initial).clamp(0.0, 1.0) as f32
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EpisodeSummary {
    pub schema_version: u32,
    pub name: String,
    pub seed: u64,
    pub ticks: u64,
    pub terminated: bool,
    pub truncated: bool,
    pub outcomes: Vec<SideOutcome>,
    pub issued_actions: usize,
    pub proposed: usize,
    pub suppressed: usize,
    pub rejected: usize,
    pub completion_disagreements: usize,
    pub tiers: std::collections::BTreeMap<Tier, usize>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProfileTimes {
    pub formation_selection_ns: u128,
    pub formation_execution_ns: u128,
    pub formation_selections: u64,
    pub formation_executions: u64,
    pub observation_ns: u128,
    pub controller_ns: u128,
    pub world_ns: u128,
}
pub struct EpisodeResult {
    pub summary: EpisodeSummary,
    /// First referee success tick for each retained mission revision, if any.
    pub objective_success_ticks: [Option<u64>; 2],
    pub decisions: Vec<DecisionRecord>,
    pub state_hashes: Vec<(u64, u64)>,
    pub actions: Vec<minibar::QueuedAction>,
    pub jobs: Vec<Option<ach_core::brains::quartermaster::SupplyJob>>,
    pub profile: ProfileTimes,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EpisodeMetrics {
    pub summary: EpisodeSummary,
    /// First referee success tick for each retained mission revision, if any.
    pub objective_success_ticks: [Option<u64>; 2],
    pub final_state_hash: u64,
    pub profile: ProfileTimes,
}

/// Native episode outcomes and compact, actor-visible policy decisions.
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyEpisode {
    pub summary: EpisodeSummary,
    /// First referee success tick for each retained mission revision, if any.
    pub objective_success_ticks: [Option<u64>; 2],
    pub final_state_hash: u64,
    pub decisions: Vec<ach_core::platoon_policy::PolicyDecision>,
}

/// Parsed map and unit catalog shared by repeated runs of a scenario family.
/// The map, catalog path, map path, map size, and sensor inputs are frozen at
/// construction. File contents are a snapshot: changes on disk after `new`
/// do not affect this prepared episode.
#[derive(Clone)]
pub struct PreparedEpisode {
    map_size: Point2,
    catalog_path: Option<PathBuf>,
    map_path: Option<PathBuf>,
    sensors: [SensorConfig; 2],
    map: Arc<minibar::CompiledMap>,
    catalog: Arc<WorldCatalog>,
}

impl PreparedEpisode {
    pub fn new(c: &EpisodeConfig) -> Result<Self, AdapterError> {
        c.validate()?;
        let map = if let Some(path) = &c.map_path {
            let json = std::fs::read_to_string(path).map_err(err)?;
            let (source, _) =
                minibar::MapSource::from_json(&json, minibar::map::HelloMapOptions::default())
                    .map_err(err)?;
            Arc::new(minibar::CompiledMap::compile(source).map_err(err)?)
        } else {
            fixtures::flat_map(c.map_size.x, c.map_size.z)
        };
        if map.width != c.map_size.x || map.depth != c.map_size.z {
            return Err(err("map_size must match the loaded map"));
        }
        let defs = if let Some(path) = &c.catalog_path {
            minibar::catalog::load_catalog(path)
                .map_err(err)?
                .units
                .into_values()
                .collect()
        } else {
            let mut ranger = fixtures::synthetic_unit("fixture-ranger", 100.0);
            let mut foe = fixtures::synthetic_unit("fixture-foe", 80.0);
            let mut factory = fixtures::synthetic_factory();
            for (d, sensor) in [(&mut ranger, &c.sensors[0]), (&mut foe, &c.sensors[1])] {
                d.strategic.sight_distance = Some(sensor.sight);
                d.strategic.radar_radius = Some(sensor.radar);
            }
            factory.strategic.sight_distance = Some(c.sensors[0].sight);
            factory.strategic.radar_radius = Some(c.sensors[0].radar);
            vec![ranger, foe, factory]
        };
        let catalog = Arc::new(WorldCatalog::new(defs).map_err(err)?);
        validate_catalog_inputs(c, &catalog)?;
        Ok(Self {
            map_size: c.map_size,
            catalog_path: c.catalog_path.clone(),
            map_path: c.map_path.clone(),
            sensors: c.sensors.clone(),
            map,
            catalog,
        })
    }

    fn validate_frozen_inputs(&self, c: &EpisodeConfig) -> Result<(), AdapterError> {
        c.validate()?;
        if self.map_size != c.map_size
            || self.catalog_path != c.catalog_path
            || self.map_path != c.map_path
            || self
                .sensors
                .iter()
                .zip(&c.sensors)
                .any(|(a, b)| a.sight != b.sight || a.radar != b.radar || a.error != b.error)
        {
            return Err(err(
                "prepared episode cannot be reused with different map_size, map_path, catalog_path or sensors",
            ));
        }
        validate_catalog_inputs(c, &self.catalog)
    }

    /// Counts the scenario's initial combat-role spawns for one side using the
    /// same role definition used by episode outcome metrics.
    pub fn initial_combat_count(&self, c: &EpisodeConfig, side: u8) -> Result<usize, AdapterError> {
        self.validate_frozen_inputs(c)?;
        if side > 1 {
            return Err(err("side must be 0 or 1"));
        }
        Ok(c.spawns
            .iter()
            .filter(|spawn| spawn.side == side)
            .filter(|spawn| {
                self.catalog
                    .id(&spawn.definition)
                    .and_then(|id| self.catalog.get(id))
                    .is_some_and(|definition| {
                        crate::observation::role(definition) == UnitRole::Combat
                    })
            })
            .count())
    }

    pub fn run(&self, c: &EpisodeConfig) -> Result<EpisodeResult, AdapterError> {
        self.validate_frozen_inputs(c)?;
        run_prepared(c, self, true, false).map(|run| run.full.expect("full evidence requested"))
    }

    pub fn run_metrics(&self, c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
        self.validate_frozen_inputs(c)?;
        let run = run_prepared(c, self, false, false)?;
        Ok(EpisodeMetrics {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            profile: run.profile,
        })
    }

    pub fn run_policy_episode(&self, c: &EpisodeConfig) -> Result<PolicyEpisode, AdapterError> {
        self.validate_frozen_inputs(c)?;
        let run = run_prepared(c, self, false, true)?;
        Ok(PolicyEpisode {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            decisions: run.policy_decisions,
        })
    }
}

#[cfg(test)]
mod initial_combat_count_tests {
    use super::*;

    #[test]
    fn counts_every_combat_role_and_excludes_factory_and_builder() {
        let mut config = EpisodeConfig::default();
        let mut prepared = PreparedEpisode::new(&config).unwrap();
        config.spawns = [
            (0, "manual-only"),
            (0, "unarmed-mobile"),
            (0, "fixture-factory"),
            (0, "builder"),
            (1, "unarmed-mobile"),
        ]
        .into_iter()
        .map(|(side, definition)| SpawnConfig {
            side,
            definition: definition.into(),
            position: Point2::new(200.0 + side as f32 * 400.0, 200.0),
            name: None,
            health_fraction: 1.0,
        })
        .collect();
        let mut manual = fixtures::synthetic_unit("manual-only", 100.0);
        manual.weapons[0].manual_fire = true;
        let mut unarmed = fixtures::synthetic_unit("unarmed-mobile", 0.0);
        unarmed.weapons.clear();
        let factory = fixtures::synthetic_factory();
        let mut builder = fixtures::synthetic_unit("builder", 0.0);
        builder.weapons.clear();
        builder.strategic.is_builder = true;

        prepared.catalog =
            Arc::new(WorldCatalog::new(vec![manual, unarmed, factory, builder]).unwrap());

        assert_eq!(prepared.initial_combat_count(&config, 0).unwrap(), 2);
        assert_eq!(prepared.initial_combat_count(&config, 1).unwrap(), 1);
    }
}

struct PreparedRun {
    summary: EpisodeSummary,
    objective_success_ticks: [Option<u64>; 2],
    final_state_hash: u64,
    profile: ProfileTimes,
    full: Option<EpisodeResult>,
    policy_decisions: Vec<ach_core::platoon_policy::PolicyDecision>,
}

fn record_success_tick(success: bool, tick: u64, first_tick: &mut Option<u64>) {
    if success {
        first_tick.get_or_insert(tick);
    }
}

#[cfg(test)]
mod success_clock_tests {
    use super::*;

    #[test]
    fn success_clock_preserves_zero_and_first_tick_and_ignores_failure() {
        let mut clock = None;
        record_success_tick(false, 0, &mut clock);
        assert_eq!(clock, None);
        record_success_tick(true, 0, &mut clock);
        assert_eq!(clock, Some(0));
        record_success_tick(true, 8, &mut clock);
        record_success_tick(false, 12, &mut clock);
        assert_eq!(clock, Some(0));
    }
}

/// Replays actual engine orders from the initial scenario, without any bot.
pub fn replay_actions(
    config: &EpisodeConfig,
    actions: &[minibar::QueuedAction],
    ticks: u64,
) -> Result<Vec<(u64, u64)>, AdapterError> {
    if ticks > config.max_ticks {
        return Err(err("replay exceeds scenario tick limit"));
    }
    let mut world = build_world(config)?;
    let mut ordered = actions.to_vec();
    ordered.sort_by_key(|a| (a.apply_at_tick, a.side, a.sequence));
    let mut index = 0;
    let mut hashes = vec![];
    while world.tick < ticks {
        world.observation(0).map_err(err)?;
        world.observation(1).map_err(err)?;
        while index < ordered.len() && ordered[index].apply_at_tick <= world.tick {
            world.enqueue_action(ordered[index].clone());
            index += 1;
        }
        world.step();
        hashes.push((world.tick, world.state_hash()));
    }
    Ok(hashes)
}
use minibar::placement::BuildFacing;
use minibar::{
    ObservationPolicy, StrategyCadence, StrategyController, Vec2, World, WorldCatalog, WorldConfig,
};
use std::{collections::BTreeMap, sync::Arc, time::Instant};

/// This adapter translates Set/Clear into the native independent preference,
/// rather than approximating it with an Attack order that could pursue.
pub const SUPPORTS_NONPURSUING_FIRE_TARGET: bool = true;

fn validate_fire_target_backend(
    config: &EpisodeConfig,
    supports_nonpursuing_fire_target: bool,
) -> Result<(), AdapterError> {
    if config
        .bots
        .iter()
        .all(|bot| bot.shared_fire_target.is_off())
    {
        return Ok(());
    }
    if !supports_nonpursuing_fire_target {
        return Err(err(
            "backend does not support independent nonpursuing fire targets",
        ));
    }
    // Executor identity is resolved across both sides. A synchronized opponent
    // would select complete-platoon-v4, outside the first shared-focus scope.
    if config
        .bots
        .iter()
        .any(|bot| bot.combat_execution == CombatExecution::Synchronized)
    {
        return Err(err(
            "shared fire targets require the coordinated episode executor on both sides",
        ));
    }
    Ok(())
}

impl EpisodeConfig {
    pub fn validate(&self) -> Result<(), AdapterError> {
        if self.schema_version != 1 {
            return Err(err("unsupported scenario schema_version"));
        }
        if self.name.is_empty()
            || !self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !self.starting_resources.valid()
            || self.max_ticks == 0
            || self.max_ticks > 1_000_000
            || !self.map_size.finite()
            || self.map_size.x < 64.0
            || self.map_size.z < 64.0
            || self.spawns.is_empty()
            || self.spawns.len() > 10_000
        {
            return Err(err("invalid scenario size, name or tick limit"));
        }
        validate_fire_target_backend(self, SUPPORTS_NONPURSUING_FIRE_TARGET)?;
        for (side, jobs) in self.scout_assignments.iter().enumerate() {
            for job in jobs {
                let known = self.spawns.iter().any(|spawn| {
                    spawn.side as usize == side && spawn.name.as_deref() == Some(job.name.as_str())
                });
                if !known {
                    return Err(err(format!(
                        "scout assignment names no side {side} spawn: {}",
                        job.name
                    )));
                }
                if self.bots[side].scouting.policy != ScoutingPolicy::Evasive {
                    return Err(err(
                        "scout assignments require the evasive scouting policy on that side",
                    ));
                }
            }
        }
        for b in &self.bots {
            // Scenario files use stable spawn names; core IDs are resolved only
            // after world construction. Legacy action-only replays may have an
            // unnamed DEFEND order, so validation must not start a controller.
            let mut check = b.clone();
            if check.mission == MissionKind::Defend && check.target.is_none() {
                check.target = Some(UnitId(0));
            }
            HierarchyBot::new(check)?;
            if b.region.center.clamp(self.map_size) != b.region.center {
                return Err(err("mission center outside map"));
            }
            if b.rally.clamp(self.map_size) != b.rally {
                return Err(err("mission rally outside map"));
            }
            if (self.map_path.is_some() || self.catalog_path.is_some())
                && [
                    Point2::new(0.0, 0.0),
                    Point2::new(self.map_size.x, 0.0),
                    Point2::new(0.0, self.map_size.z),
                    self.map_size,
                ]
                .iter()
                .any(|p| !b.region.contains(*p))
            {
                return Err(err(
                    "external maps and catalogs require authority covering the whole map; restricted terrain routes and custom mover leashes are not yet supported",
                ));
            }
        }
        for sensor in &self.sensors {
            if [sensor.sight, sensor.radar, sensor.error]
                .iter()
                .any(|v| !v.is_finite() || *v < 0.0)
            {
                return Err(err("invalid sensor range/error"));
            }
        }
        let mut names = std::collections::BTreeSet::new();
        for spawn in &self.spawns {
            if let Some(name) = &spawn.name
                && (name.trim().is_empty() || !names.insert(name))
            {
                return Err(err("spawn names must be nonempty and unique"));
            }
            if spawn.side > 1
                || spawn.position.clamp(self.map_size) != spawn.position
                || !spawn.position.finite()
                || !spawn.health_fraction.is_finite()
                || spawn.health_fraction <= 0.0
                || spawn.health_fraction > 1.0
            {
                return Err(err("invalid spawn position, side or health fraction"));
            }
        }
        if (0..2).any(|side| !self.spawns.iter().any(|s| s.side == side)) {
            return Err(err("scenario requires both sides"));
        }
        Ok(())
    }
}
pub fn build_world(c: &EpisodeConfig) -> Result<World, AdapterError> {
    Ok(build_world_with_targets(c)?.0)
}
type NamedJobs = [Vec<ScoutJob>; 2];
fn build_world_with_targets(
    c: &EpisodeConfig,
) -> Result<(World, [Option<UnitId>; 2], NamedJobs), AdapterError> {
    let prepared = PreparedEpisode::new(c)?;
    build_world_with_prepared(c, &prepared)
}

fn validate_catalog_inputs(c: &EpisodeConfig, catalog: &WorldCatalog) -> Result<(), AdapterError> {
    for (side, name) in c.mission_targets.iter().enumerate() {
        let Some(name) = name else { continue };
        let spawn = c
            .spawns
            .iter()
            .find(|s| s.name.as_ref() == Some(name))
            .ok_or_else(|| err(format!("missing mission target {name}")))?;
        let def = catalog
            .get(
                catalog
                    .id(&spawn.definition)
                    .ok_or_else(|| err("unknown target definition"))?,
            )
            .expect("catalog definition");
        match c.bots[side].mission {
            MissionKind::Defend => {
                if spawn.side as usize != side
                    || def.strategic.is_mobile
                    || def.movement.max_speed > 0.0
                    || crate::observation::role(def) == UnitRole::Combat
                    || !c.bots[side].region.contains(spawn.position)
                {
                    return Err(err(
                        "DEFEND target must be an own stationary noncombat asset within authority",
                    ));
                }
            }
            MissionKind::Raid if spawn.side as usize != side => {}
            _ => {
                return Err(err(
                    "named mission target requires DEFEND own asset or RAID enemy target",
                ));
            }
        }
    }
    for spawn in &c.spawns {
        if catalog.id(&spawn.definition).is_none() {
            return Err(err(format!(
                "unknown spawn definition {}",
                spawn.definition
            )));
        }
    }
    Ok(())
}

fn build_world_with_prepared(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
) -> Result<(World, [Option<UnitId>; 2], NamedJobs), AdapterError> {
    prepared.validate_frozen_inputs(c)?;
    let config = WorldConfig {
        starting_resources: minibar::economy::Resources::new(
            c.starting_resources.metal,
            c.starting_resources.energy,
        ),
        observation_policy: ObservationPolicy::Filtered {
            line_of_sight_range: 0.0,
            radar_range: 0.0,
            radar_position_resolution: c.sensors[0].error.max(c.sensors[1].error),
            remember_last_seen: true,
        },
        ..Default::default()
    };
    // Captured blockers must participate in native occupancy and fire
    // obstruction. The feature-aware constructor is identical on maps that
    // contain no blockers and preserves the catalog IDs of existing units.
    let mut w =
        World::new_with_static_features(prepared.map.clone(), prepared.catalog.clone(), config)
            .map_err(err)?;
    w.set_witnessed_destruction_enabled(
        c.bots
            .iter()
            .any(|bot| bot.destruction_evidence == DestructionEvidence::Witnessed),
    );
    let mut targets = [None, None];
    let mut named = std::collections::BTreeMap::new();
    for spawn in &c.spawns {
        let def = w.catalog.id(&spawn.definition).expect("validated");
        let id = w
            .spawn_active(
                spawn.side,
                def,
                Vec2::new(spawn.position.x, spawn.position.z),
                if spawn.side == 0 {
                    BuildFacing::East
                } else {
                    BuildFacing::West
                },
            )
            .map_err(err)?;
        let u = w.entities.get_mut(id).expect("spawned");
        u.health *= spawn.health_fraction as f64;
        if let Some(name) = &spawn.name {
            named.insert((spawn.side, name.clone()), UnitId(id.to_raw()));
        }
        for (side, name) in c.mission_targets.iter().enumerate() {
            if name.is_some() && name == &spawn.name {
                targets[side] = Some(UnitId(id.to_raw()));
            }
        }
    }
    if c.block_factory_exit {
        let factories: Vec<_> = w
            .entities
            .iter()
            .filter(|(_, u)| u.role == minibar::EntityRole::Factory)
            .map(|(id, _)| id)
            .collect();
        for factory in factories {
            w.set_factory_exit_blocked(factory, true).map_err(err)?;
        }
    }
    w.enable_combat(c.seed, "BOT", 16.0).map_err(err)?;
    let mut jobs: NamedJobs = [vec![], vec![]];
    for (side, specs) in c.scout_assignments.iter().enumerate() {
        for spec in specs {
            let unit = *named
                .get(&(side as u8, spec.name.clone()))
                .ok_or_else(|| err(format!("scout assignment names no spawn {}", spec.name)))?;
            jobs[side].push(ScoutJob {
                unit,
                kind: spec.job,
                from: spec.from,
                until: spec.until,
                area: spec.area,
            });
        }
    }
    Ok((w, targets, jobs))
}
pub fn run_episode(c: &EpisodeConfig) -> Result<EpisodeResult, AdapterError> {
    PreparedEpisode::new(c)?.run(c)
}

pub fn run_episode_metrics(c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
    PreparedEpisode::new(c)?.run_metrics(c)
}

fn run_prepared(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
    retain_evidence: bool,
    retain_policy: bool,
) -> Result<PreparedRun, AdapterError> {
    let (mut w, targets, scout_jobs) = build_world_with_prepared(c, prepared)?;
    let mut controllers = vec![];
    for side in 0..2 {
        let mut config = c.bots[side as usize].clone();
        config.target = targets[side as usize];
        config
            .scouting
            .jobs
            .extend(scout_jobs[side as usize].iter().cloned());
        if config.mission == MissionKind::Defend && config.target.is_none() {
            return Err(err("DEFEND requires an explicit named protected target"));
        }
        controllers.push(StrategyController::new(
            side,
            StrategyCadence::EVERY_TICK,
            MiniBarStrategy::new(HierarchyBot::new(config)?),
        ));
    }
    let mut losses = crate::evaluation::LossLedger::default();
    let mut target_health_progress: [Option<TargetHealthProgress>; 2] =
        std::array::from_fn(|side| {
            targets[side].and_then(|target| {
                w.entities
                    .get(minibar::EntityId::from_raw(target.0))
                    .map(|entity| TargetHealthProgress {
                        initial: entity.health,
                        latest: entity.health,
                        destroyed: false,
                    })
            })
        });
    let mut decisions = retain_evidence.then(Vec::new);
    let mut policy_decisions = Vec::new();
    let mut state_hashes = retain_evidence.then(Vec::new);
    let mut actions = retain_evidence.then(Vec::new);
    let mut issued_actions = 0usize;
    let mut proposed = 0usize;
    let mut suppressed = 0usize;
    let mut tiers = BTreeMap::new();
    let mut times = ProfileTimes::default();
    let mut rejected = 0;
    let mut violations = [0usize; 2];
    let mut revisions = [0u32; 2];
    let mut objective_success = [false; 2];
    let mut objective_success_ticks = [None; 2];
    let mission_horizon = c
        .bots
        .iter()
        .map(|b| b.deadline.0)
        .max()
        .expect("two sides");
    let limit = c.max_ticks.min(mission_horizon);
    let mut early_terminal = false;
    while w.tick < limit {
        for (side, controller) in controllers.iter_mut().enumerate() {
            let t = Instant::now();
            let o = w.observation(side as u8).map_err(err)?;
            let snapshot = observation::from_observation(&w, &o)?;
            if w.tick == 0
                && c.bots[side].mission == MissionKind::Raid
                && let Some(target) = targets[side]
                && !snapshot
                    .current_contacts()
                    .any(|contact| contact.id == target)
            {
                return Err(err(
                    "named RAID target must be disclosed at initial observation; adjust briefing/scenario or use untargeted search raid",
                ));
            }
            times.observation_ns += t.elapsed().as_nanos();
            controller.strategy_mut().supply_snapshot(snapshot);
            let t = Instant::now();
            let commands = controller.poll(&o);
            times.controller_ns += t.elapsed().as_nanos();
            if let Some(e) = controller.strategy_mut().error.take() {
                return Err(e);
            }
            if let Some(step) = controller.strategy_mut().last.take() {
                if retain_policy && let Some(trace) = step.policy_decision {
                    policy_decisions.push(trace);
                }
                proposed += step.decision.proposed;
                suppressed += step.decision.suppressed;
                for event in &step.decision.events {
                    *tiers.entry(event.tier).or_insert(0) += 1;
                }
                if let Some(records) = &mut decisions {
                    records.push(step.decision);
                }
            }
            issued_actions += commands.len();
            if let Some(actions) = &mut actions {
                actions.extend(commands.iter().cloned());
            }
            w.enqueue_actions(commands);
        }
        let t = Instant::now();
        losses.before_step(&w);
        w.step();
        losses.after_step(&w);
        for (side, progress) in target_health_progress.iter_mut().enumerate() {
            let (Some(target), Some(progress)) = (targets[side], progress.as_mut()) else {
                continue;
            };
            if !controllers[side]
                .strategy()
                .bot
                .mission()
                .is_some_and(|order| order.kind == MissionKind::Raid && w.tick <= order.deadline.0)
            {
                continue;
            }
            if let Some(entity) = w.entities.get(minibar::EntityId::from_raw(target.0)) {
                progress.latest = entity.health.max(0.0);
            } else if losses.contains_entity(target) {
                progress.destroyed = true;
                progress.latest = 0.0;
            }
        }
        times.world_ns += t.elapsed().as_nanos();
        rejected += w
            .action_decisions
            .iter()
            .filter(|d| d.result.is_err())
            .count();
        for (side, controller) in controllers.iter_mut().enumerate() {
            let host = controller.strategy_mut();
            let commands = host.pending.feedback(&w, side as u8);
            let production = production_feedback(
                &w,
                side as u8,
                host.bot.quartermaster.job.as_ref(),
                &mut host.production_project,
            );
            let destructions = crate::evidence::destruction_feedback(
                &mut w,
                side as u8,
                c.bots[side].destruction_evidence,
                host.pre_step_los.as_ref(),
            );
            host.supply_feedback(AdapterFeedback {
                commands,
                production,
                destructions,
            });
            if let Some(o) = host.bot.mission() {
                if revisions[side] != o.revision {
                    violations[side] = 0;
                    objective_success[side] = false;
                    objective_success_ticks[side] = None;
                    revisions[side] = o.revision;
                }
                if let SuccessCondition::OccupyUntil { region, .. } = o.success
                    && !crate::evaluation::controls_region(&w, side as u8, region)
                {
                    violations[side] += 1;
                }
                objective_success[side] |=
                    crate::evaluation::objective_met(&w, side as u8, o, &losses, violations[side]);
                record_success_tick(
                    objective_success[side],
                    w.tick,
                    &mut objective_success_ticks[side],
                );
            }
        }
        if let Some(hashes) = &mut state_hashes {
            hashes.push((w.tick, w.state_hash()));
        }
        if controllers
            .iter()
            .all(|controller| controller.strategy().bot.status().terminal())
        {
            early_terminal = true;
            break;
        }
    }
    // The last step can reach a deadline or deliver an acknowledgment between
    // controller cadences. Observe that state through the same legal boundary.
    for (side, controller) in controllers.iter_mut().enumerate() {
        let decision = controller.strategy_mut().finish(&w, side as u8)?;
        proposed += decision.proposed;
        suppressed += decision.suppressed;
        for event in &decision.events {
            *tiers.entry(event.tier).or_insert(0) += 1;
        }
        if let Some(records) = &mut decisions {
            records.push(decision);
        }
    }
    let terminated = early_terminal || w.tick >= mission_horizon;
    let truncated = !terminated && w.tick >= c.max_ticks;
    let mut outcomes = vec![];
    let mut jobs = vec![];
    for (side, controller) in controllers.iter().enumerate() {
        let bot = &controller.strategy().bot;
        let profile = bot.formation_profile();
        times.formation_selection_ns += profile.0;
        times.formation_execution_ns += profile.1;
        times.formation_selections += profile.2;
        times.formation_executions += profile.3;
        let order = bot.mission().ok_or_else(|| err("no mission was issued"))?;
        let own = crate::evaluation::combat_count(&w, side as u8);
        let success = objective_success[side]
            || crate::evaluation::objective_met(&w, side as u8, order, &losses, violations[side]);
        record_success_tick(success, w.tick, &mut objective_success_ticks[side]);
        let actor_status = bot.status();
        let actor_reason = bot.status_reason();
        let actor_completed = actor_status == MissionStatus::Completed;
        let job = bot.quartermaster.job.clone();
        let delivered = job
            .as_ref()
            .is_some_and(|j| j.stage == ach_core::brains::quartermaster::JobStage::Delivered);
        let protected_target = if c.bots[side].mission == MissionKind::Defend {
            targets[side]
        } else {
            None
        };
        let protected_target_health_fraction = protected_target.map(|target| {
            w.entities
                .get(minibar::EntityId::from_raw(target.0))
                .filter(|u| u.owner == side as u8 && u.is_active())
                .and_then(|u| {
                    w.catalog
                        .get(u.definition)
                        .map(|d| (u.health / d.health as f64) as f32)
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
        });
        let protected_target_health_deficit =
            protected_target_health_fraction.map(|final_health| {
                let initial = c
                    .spawns
                    .iter()
                    .find(|s| s.name == c.mission_targets[side])
                    .map_or(1.0, |s| s.health_fraction);
                (initial - final_health).max(0.0)
            });
        let raid_target_damage_fraction = (order.kind == MissionKind::Raid)
            .then(|| target_health_progress[side].map(TargetHealthProgress::fraction))
            .flatten();
        outcomes.push(SideOutcome {
            side: side as u8,
            mission: order.kind,
            success,
            actor_completed,
            actor_status,
            actor_reason,
            surviving_units: own,
            losses: losses.count(side as u8),
            delivered,
            delivered_on_time: delivered && job.as_ref().is_some_and(|j| !j.late),
            protected_target,
            protected_target_health_fraction,
            protected_target_health_deficit,
            raid_target_damage_fraction,
        });
        if retain_evidence {
            jobs.push(job);
        }
    }
    let summary = EpisodeSummary {
        schema_version: 1,
        name: c.name.clone(),
        seed: c.seed,
        ticks: w.tick,
        terminated,
        truncated,
        outcomes: outcomes.clone(),
        issued_actions,
        proposed,
        suppressed,
        rejected,
        completion_disagreements: outcomes
            .iter()
            .filter(|o| o.success != o.actor_completed)
            .count(),
        tiers,
    };
    let final_state_hash = if retain_evidence {
        state_hashes
            .as_ref()
            .and_then(|hashes| hashes.last())
            .map(|(_, hash)| *hash)
            .unwrap_or_else(|| w.state_hash())
    } else {
        w.state_hash()
    };
    let full = retain_evidence.then(|| EpisodeResult {
        summary: summary.clone(),
        objective_success_ticks,
        decisions: decisions.expect("retained decisions"),
        state_hashes: state_hashes.expect("retained hashes"),
        actions: actions.expect("retained actions"),
        jobs,
        profile: times.clone(),
    });
    Ok(PreparedRun {
        summary,
        objective_success_ticks,
        final_state_hash,
        profile: times,
        full,
        policy_decisions,
    })
}
fn production_feedback(
    w: &World,
    side: u8,
    job: Option<&ach_core::brains::quartermaster::SupplyJob>,
    tracked: &mut Option<(JobId, minibar::construction::ProjectId)>,
) -> Vec<ProductionEvent> {
    use minibar::{WorldEvent, construction::FactoryState};
    let Some(j) = job else {
        *tracked = None;
        return vec![];
    };
    let factory = minibar::EntityId::from_raw(j.factory.0);
    if tracked.is_some_and(|(id, _)| id != j.id) {
        *tracked = None;
    }
    if let Some(
        FactoryState::Constructing { project_id, .. }
        | FactoryState::Releasing { project_id, .. }
        | FactoryState::ExitBlocked { project_id, .. },
    ) = w.factory_state(factory)
    {
        *tracked = Some((j.id, *project_id));
    } else if tracked.is_none() {
        // This host dispatches one production job per side. A newly placed own
        // product identifies that job even if combat removed its factory in
        // the same step. Never inspect hostile construction or match by cost.
        let candidates: Vec<_> = w
            .events
            .iter()
            .filter_map(|event| {
                if let WorldEvent::ProjectPlaced { project_id, entity } = event
                    && let Some(unit) = w.entities.get(*entity)
                    && unit.owner == side
                    && w.catalog
                        .get(unit.definition)
                        .is_some_and(|d| d.name == j.request.product)
                {
                    Some(*project_id)
                } else {
                    None
                }
            })
            .collect();
        if candidates.len() == 1 {
            *tracked = Some((j.id, candidates[0]));
        }
    }
    let mut events = vec![];
    if let Some((_, project_id)) = tracked
        && let Some(p) = w.construction.get(*project_id)
    {
        events.push(ProductionEvent::Progress {
            job: j.id,
            progress: p.progress,
            spent: j.cost.scale(p.progress),
        });
    }
    if w.entities.get(factory).is_none_or(|e| e.owner != side) {
        events.push(ProductionEvent::Blocked {
            job: j.id,
            blocker: Blocker::MissingPrerequisite,
        });
        return events;
    }
    for e in &w.events {
        match e {
            WorldEvent::FactoryReleased { factory: f, entity } if *f == factory => {
                events.push(ProductionEvent::Released {
                    job: j.id,
                    unit: UnitId(entity.to_raw()),
                })
            }
            WorldEvent::FactoryExitBlocked { factory: f, .. } if *f == factory => {
                events.push(ProductionEvent::Blocked {
                    job: j.id,
                    blocker: Blocker::ExitBlocked,
                })
            }
            _ => {}
        }
    }
    events
}

#[cfg(test)]
mod feedback_tests {
    use super::*;

    #[test]
    fn factory_loss_still_reports_its_final_project_expenditure() {
        let mut config = EpisodeConfig::default();
        config.bots[0].request_reinforcement = true;
        config.spawns.push(SpawnConfig {
            name: None,
            side: 0,
            definition: "fixture-factory".into(),
            position: Point2::new(100.0, 350.0),
            health_fraction: 1.0,
        });
        let run = run_episode(&config).unwrap();
        let job = run.jobs[0].as_ref().unwrap();
        let mut world = build_world(&config).unwrap();
        let factory = minibar::EntityId::from_raw(job.factory.0);
        let product = world.catalog.id("fixture-ranger").unwrap();
        world.queue_factory(factory, product).unwrap();
        world.step();
        world.step();
        world.step();
        let project = match world.factory_state(factory).unwrap() {
            minibar::construction::FactoryState::Constructing { project_id, .. } => *project_id,
            state => panic!("{state:?}"),
        };
        // Construction advances before combat can destroy the factory. The
        // product's own project remains available after that factory disappears.
        let before = world.construction.get(project).unwrap().progress;
        let mut tracked = Some((job.id, project));
        world.step();
        assert!(world.construction.get(project).unwrap().progress > before);
        world.destroy_entity(factory);
        let actual = ResourceAmount::new(
            world.teams[0].economy.metal.stats.spent,
            world.teams[0].economy.energy.stats.spent,
        );
        let feedback = production_feedback(&world, 0, Some(job), &mut tracked);
        assert!(feedback.iter().any(|e|matches!(e,ProductionEvent::Progress{spent,..} if (spent.metal-actual.metal).abs()<1e-6 && (spent.energy-actual.energy).abs()<1e-6)),"{feedback:?}; actual {actual:?}");
    }
}

#[cfg(test)]
mod fire_target_preflight_tests {
    use super::*;

    #[test]
    fn an_enabled_side_rejects_a_synchronized_opponent_before_loading_inputs() {
        for side in 0..2 {
            let mut config = EpisodeConfig::default();
            config.bots[side].platoon_policy = PlatoonPolicy::Direct;
            config.bots[side].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
            assert!(config.validate().is_ok());
            config.bots[1 - side].combat_execution = CombatExecution::Synchronized;
            assert!(
                config
                    .validate()
                    .unwrap_err()
                    .to_string()
                    .contains("coordinated episode")
            );
            config.map_path = Some("missing-input-must-not-be-loaded.json".into());
            let error = match PreparedEpisode::new(&config) {
                Err(error) => error,
                Ok(_) => panic!("unsupported mixed executor was accepted"),
            };
            assert!(error.to_string().contains("coordinated episode"));
        }
    }

    #[test]
    fn absent_backend_capability_rejects_the_opt_in_but_keeps_off_compatible() {
        let mut config = EpisodeConfig::default();
        validate_fire_target_backend(&config, false).unwrap();
        config.bots[0].platoon_policy = PlatoonPolicy::Direct;
        config.bots[0].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
        assert!(
            validate_fire_target_backend(&config, false)
                .unwrap_err()
                .to_string()
                .contains("does not support")
        );
        validate_fire_target_backend(&config, SUPPORTS_NONPURSUING_FIRE_TARGET).unwrap();
    }
}
