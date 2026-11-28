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
    /// Capture/export only. False retains the historical display-frame budget.
    /// This never changes native simulation, observation polling or policy.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replay_full_rate: bool,
    /// Explicit public Native Factory definition facts; Legacy preserves old observations.
    #[serde(skip_serializing_if = "ObservationProfile::is_legacy")]
    pub observation_profile: ObservationProfile,
    pub map_size: Point2,
    pub starting_resources: ResourceAmount,
    /// Optional native capacity; absent preserves historical native defaults,
    /// including clamping starting resources to those capacities.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_storage: Option<ResourceAmount>,
    pub block_factory_exit: bool,
    pub catalog_path: Option<PathBuf>,
    pub map_path: Option<PathBuf>,
    pub spawns: Vec<SpawnConfig>,
    #[serde(skip_serializing_if = "no_mission_targets")]
    pub mission_targets: [Option<String>; 2],
    /// Opt-in per-side scout assignments by spawn name (see `BotConfig::scouting`).
    #[serde(skip_serializing_if = "no_scout_assignments")]
    pub scout_assignments: [Vec<ScoutAssignmentSpec>; 2],
    #[serde(skip_serializing_if = "no_teams")]
    pub teams: [Option<crate::team::TeamScenario>; 2],
    #[serde(skip_serializing_if = "no_armed_refuges")]
    pub armed_refuge: [Option<crate::refuge_host::ArmedRefugeHostConfig>;2],
    pub bots: [BotConfig; 2],
    pub sensors: [SensorConfig; 2],
}
fn no_teams(teams: &[Option<crate::team::TeamScenario>; 2]) -> bool {
    teams.iter().all(Option::is_none)
}
fn no_armed_refuges(configs:&[Option<crate::refuge_host::ArmedRefugeHostConfig>;2])->bool {configs.iter().all(Option::is_none)}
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
            replay_full_rate: false,
            observation_profile: ObservationProfile::Legacy,
            map_size: Point2::new(1024.0, 512.0),
            starting_resources: ResourceAmount::new(1000.0, 1000.0),
            base_storage: None,
            block_factory_exit: false,
            catalog_path: None,
            map_path: None,
            mission_targets: [None, None],
            teams: [None, None],
            armed_refuge: [None,None],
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
pub struct EconomyOutcome {
    /// Native generated income includes overflow; initial stock is excluded.
    pub metal_generated: f64,
    pub energy_generated: f64,
    pub metal_spent: f64,
    pub energy_spent: f64,
    pub metal_overflow: f64,
    pub energy_overflow: f64,
    pub metal_stored: f64,
    pub energy_stored: f64,
    pub idle_builder_seconds: f64,
    pub stalled_build_power_seconds: f64,
}
impl From<&minibar::world::WorldTeam> for EconomyOutcome {
    fn from(team: &minibar::world::WorldTeam) -> Self {
        Self {
            metal_generated: team.economy.metal.stats.generated,
            energy_generated: team.economy.energy.stats.generated,
            metal_spent: team.economy.metal.stats.spent,
            energy_spent: team.economy.energy.stats.spent,
            metal_overflow: team.economy.metal.stats.overflow,
            energy_overflow: team.economy.energy.stats.overflow,
            metal_stored: team.economy.metal.stored,
            energy_stored: team.economy.energy.stored,
            idle_builder_seconds: team.metrics.idle_builder_seconds,
            stalled_build_power_seconds: team.metrics.stalled_build_power_seconds,
        }
    }
}
/// Source UnitDef resource costs, kept separate for audit and future profiles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResourceTotals {
    pub metal: f64,
    pub energy: f64,
}

/// Referee-only active combat-unit accounting. Recon definitions currently
/// classified as Combat are included; this does not infer scout job history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CombatValueOutcome {
    pub initial: ResourceTotals,
    pub lost: ResourceTotals,
    pub surviving: ResourceTotals,
    /// Minimum initial combat UnitDef (metal + energy / 60). Zero-cost
    /// units force a zero timing budget, preserving casualty ordering.
    pub minimum_initial_unit_value: f64,
}

/// Additional referee-side damage and asset evidence. The health-weighted
/// combat value is a physical damage proxy, not a prediction of fighting power.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CombatReadinessOutcome {
    /// None means health or catalog data was invalid or unavailable.
    pub health_weighted_surviving: Option<ResourceTotals>,
    /// Health-weighted value of the exact initial roster only; historical
    /// records without identity-backed evidence leave this unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_combat_health_weighted_surviving: Option<ResourceTotals>,
    /// Combat losses outside the initial roster, tracked by entity identity.
    /// None means the initial roster was unavailable; do not infer zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinforcement_combat_lost: Option<ResourceTotals>,
    /// Losses of entities classified outside combat (builders, factories and
    /// structures), including reinforcements, without replacement credit.
    pub noncombat_lost: ResourceTotals,
    pub noncombat_losses: usize,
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
    /// Presentation/training evidence only, absent in older summaries. This
    /// is whole-side accounting, not victim attribution or mex-only revenue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub economy: Option<EconomyOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_value: Option<CombatValueOutcome>,
    /// Absent from historical summaries; never infer full health from absence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_readiness: Option<CombatReadinessOutcome>,
}

/// Referee objective result. Resource losses belong to the assignment at destruction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlatoonOutcome {
    pub side: u8,
    pub platoon: PlatoonId,
    pub mission: MissionOrder,
    pub success: bool,
    pub objective_success_tick: Option<u64>,
    pub actor_completed: bool,
    pub actor_status: MissionStatus,
    pub actor_reason: Option<TerminalReason>,
    pub surviving_units: usize,
    pub losses: usize,
    pub lost_resources: ResourceTotals,
}
/// Whole-side accounting occurs once even when multiple objectives share it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TeamOutcome {
    pub side: u8,
    pub success: bool,
    pub actor_completed: bool,
    pub surviving_units: usize,
    pub losses: usize,
    pub reserve_losses: usize,
    pub economy: EconomyOutcome,
    pub combat_value: CombatValueOutcome,
    /// Final actor-only delivery accounting, separate from referee losses.
    /// Legacy allocation modes preserve their previous encoded shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_delivery: Option<ach_core::team::ReserveDeliveryReport>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platoon_outcomes: Vec<PlatoonOutcome>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub team_outcomes: Vec<TeamOutcome>,
    pub issued_actions: usize,
    /// Counts emitted by each controller; absent in historical summaries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issued_actions_by_side: Option<[usize; 2]>,
    pub proposed: usize,
    pub suppressed: usize,
    pub rejected: usize,
    pub completion_disagreements: usize,
    pub tiers: std::collections::BTreeMap<Tier, usize>,
}
impl EpisodeSummary {
    /// Use the frozen episode-wide count or a side-specific count for a new contract.
    /// Missing historical side counts must not silently become zero or total counts.
    pub fn actions_for_reward(&self, side: usize, side_specific: bool) -> Option<usize> {
        if side >= 2 {
            return None;
        }
        if side_specific {
            self.issued_actions_by_side.map(|counts| counts[side])
        } else {
            Some(self.issued_actions)
        }
    }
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
    /// Opt-in (ACH-1093) per-stage controller and host timers. Absent unless
    /// the run was requested with `run_metrics_profiled`, so default metrics
    /// output is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller_stages: Option<serde_json::Value>,
}

/// Host-loop timers that the three coarse `ProfileTimes` scopes leave
/// uncovered. Reads the clock only when enabled.
#[derive(Default)]
struct HostStages {
    enabled: bool,
    ns: [u128; HOST_STAGES.len()],
}
const HOST_STAGES: [&str; 7] = [
    "observation_query",
    "snapshot_conversion",
    "supply_snapshot",
    "pending_feedback",
    "destruction_feedback",
    "supply_feedback",
    "objective_check",
];
impl HostStages {
    fn start(&self) -> Option<Instant> {
        self.enabled.then(Instant::now)
    }
    fn stop(&mut self, stage: usize, started: Option<Instant>) {
        if let Some(started) = started {
            self.ns[stage] += started.elapsed().as_nanos();
        }
    }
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

/// Referee summary and opt-in formation evidence without replay frames,
/// command retention or per-tick state hashing.
#[derive(Clone, Debug, PartialEq)]
pub struct SquadPolicyEpisode {
    pub summary: EpisodeSummary,
    pub objective_success_ticks: [Option<u64>; 2],
    pub final_state_hash: u64,
    pub traces: [Vec<ach_core::squad_policy::SquadExecutionTrace>; 2],
    pub platoon_decisions: [usize; 2],
}

/// Sparse measurements of own combat motion and line-of-sight engagement.
#[derive(Clone, Debug, PartialEq)]
pub struct SquadMotionSample {
    pub tick: Tick,
    pub units: Vec<SquadMotionUnit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SquadMotionUnit {
    pub id: UnitId,
    pub position: Point2,
    pub nearest_visible_contact_in_weapon_ranges: Option<f32>,
}

/// Referee-only episode state captured alongside actor policy queries for dense
/// training-time reward shaping. Never exposed to the acting core.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolicyStepSnapshot {
    pub side: u8,
    pub tick: u64,
    pub own_combat_value: f64,
    pub enemy_combat_value: f64,
    pub own_lost_value: f64,
    pub enemy_lost_value: f64,
    pub protected_asset_health_fraction: Option<f32>,
    pub raid_target_damage_fraction: Option<f32>,
    pub objective_succeeded: bool,
}

/// Native episode outcomes and compact, actor-visible policy decisions.
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyEpisode {
    pub summary: EpisodeSummary,
    /// First referee success tick for each retained mission revision, if any.
    pub objective_success_ticks: [Option<u64>; 2],
    pub final_state_hash: u64,
    pub decisions: Vec<ach_core::platoon_policy::PolicyDecision>,
    pub step_snapshots: Vec<PolicyStepSnapshot>,
    pub final_step_snapshots: [Option<PolicyStepSnapshot>; 2],
    pub route_selections: Vec<CompactRouteSelection>,
    /// Opt-in native execution evidence (ACH-1220). `None` unless the run asked for it.
    pub route_execution: Option<crate::route_execution::RouteExecutionTrace>,
}

/// Selection plus the final core host authorization, not native movement proof.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompactRouteSelection {
    pub side: u8,
    pub selection: ach_core::terrain_choice_capture::SelectionRecord,
    pub final_issued: Option<ach_core::CommandProposal>,
}

/// Retain route evidence in compact episodes without full decision/replay rows.
pub fn compact_route_selections(record: &DecisionRecord) -> Vec<CompactRouteSelection> {
    record
        .events
        .iter()
        .filter(|event| event.event == "terrain_navigation")
        .filter_map(|event| serde_json::from_str::<serde_json::Value>(&event.detail).ok())
        .flat_map(|value| {
            value
                .get("selections")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default()
        })
        .filter_map(|value| {
            serde_json::from_value::<ach_core::terrain_choice_capture::SelectionRecord>(value).ok()
        })
        .map(|selection| {
            let final_issued = record
                .issued
                .iter()
                .find(|p| {
                    Some(p.id.0) == selection.proposal_id
                        && p.command.unit().0 == selection.unit
                        && p.owner.0 == selection.owner
                        && p.epoch == selection.epoch
                        && p.mission.is_some_and(|m| {
                            Some(m.id.0) == selection.mission_id
                                && Some(u64::from(m.revision)) == selection.mission_revision
                        })
                })
                .cloned();
            CompactRouteSelection {
                side: record.side,
                selection,
                final_issued,
            }
        })
        .collect()
}

/// Parsed map and unit catalog shared by repeated runs of a scenario family.
/// The map, catalog path, map path, map size, and sensor inputs are frozen at
/// construction. File contents are a snapshot: changes on disk after `new`
/// do not affect this prepared episode.
#[derive(Clone)]
pub struct PreparedEpisode {
    refuge_configs:[Option<crate::refuge_host::ArmedRefugeHostConfig>;2],
    refuge_tables:[Option<ach_core::armed_refuge::ArmedDefinitionTable>;2],
    consumed_catalog_sha256:Option<String>,
    consumed_map_sha256:Option<String>,
    map_size: Point2,
    catalog_path: Option<PathBuf>,
    map_path: Option<PathBuf>,
    sensors: [SensorConfig; 2],
    map: Arc<minibar::CompiledMap>,
    catalog: Arc<WorldCatalog>,
    known_terrain: Arc<TerrainKnowledge>,
    /// Immutable public map feature footprints, built once with the terrain (ACH-1219).
    known_blockers: Arc<ach_core::static_blockers::StaticBlockerInventory>,
}

impl PreparedEpisode {
    pub fn new(c: &EpisodeConfig) -> Result<Self, AdapterError> {
        Self::prepare(c, None)
    }

    /// Binds a prepared native episode to the exact map and catalog bytes consumed.
    pub fn new_with_input_hashes(
        c: &EpisodeConfig,
        map_sha256: &str,
        catalog_sha256: &str,
    ) -> Result<Self, AdapterError> {
        if c.map_path.is_none() || c.catalog_path.is_none() {
            return Err(err("pinned native inputs require external map and catalog"));
        }
        Self::prepare(c, Some((map_sha256, catalog_sha256)))
    }

    fn prepare(c: &EpisodeConfig, hashes: Option<(&str, &str)>) -> Result<Self, AdapterError> {
        c.validate()?;
        let mut consumed_map_sha256=None;
        let map = if let Some(path) = &c.map_path {
            let json = std::fs::read_to_string(path).map_err(err)?;
            if c.bots[0].terrain_headroom_capture || hashes.is_some() {
                let digest = minibar::learn::content_hash::sha256(json.as_bytes());
                if hashes.is_some_and(|(expected, _)| digest != expected) {
                    return Err(err("pinned map hash differs from consumed native input"));
                }
                consumed_map_sha256 = Some(digest);
            }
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
        // Every policy/team episode enables native combat with this exact
        // default class, including stationary definitions without a class.
        if map.movement_layer("BOT").is_none() {
            return Err(err("public map lacks native combat startup default movement class BOT"));
        }
        let mut consumed_catalog_sha256=None;
        let defs = if let Some(path) = &c.catalog_path {
            let catalog=if c.armed_refuge.iter().any(Option::is_some) || c.bots[0].terrain_headroom_capture || hashes.is_some() {
                let (catalog,hash)=crate::refuge_host::load_pinned_catalog(path)?;
                if hashes.is_some_and(|(_, expected)| hash != expected) {
                    return Err(err("pinned catalog hash differs from consumed native input"));
                }
                consumed_catalog_sha256=Some(hash);catalog
            } else {minibar::catalog::load_catalog(path).map_err(err)?};
            catalog.units.into_values().collect()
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
        let known_terrain = crate::terrain_knowledge::from_compiled_map(&map)?;
        let known_blockers = crate::terrain_knowledge::static_blocker_inventory(&map);
        let mut refuge_tables=[None,None];
        for (side, refuge_table) in refuge_tables.iter_mut().enumerate() {
            if let Some(config)=&c.armed_refuge[side] {
                if consumed_catalog_sha256.as_ref()!=Some(&config.catalog_sha256) {return Err(err("armed refuge catalog pin differs from exact consumed source bytes"));}
                let json=std::fs::read_to_string(&config.definition_table_path).map_err(err)?;
                *refuge_table=Some(ach_core::armed_refuge::ArmedDefinitionTable::from_export_json(&json,&config.catalog_sha256)
                    .map_err(|_|err("invalid pinned armed refuge definition table"))?);
            }
        }
        Ok(Self {
            refuge_configs:c.armed_refuge.clone(),refuge_tables,consumed_catalog_sha256,consumed_map_sha256,
            map_size: c.map_size,
            catalog_path: c.catalog_path.clone(),
            map_path: c.map_path.clone(),
            sensors: c.sensors.clone(),
            map,
            catalog,
            known_terrain,
            known_blockers,
        })
    }

    fn validate_frozen_inputs(&self, c: &EpisodeConfig) -> Result<(), AdapterError> {
        c.validate()?;
        if self.map_size != c.map_size
            || self.catalog_path != c.catalog_path
            || self.refuge_configs != c.armed_refuge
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

    /// Resolve legal initial team membership/targets without advancing the world.
    pub fn resolve_initial_teams(
        &self,
        c: &EpisodeConfig,
    ) -> Result<[Option<ach_core::team::TeamConfig>; 2], AdapterError> {
        let (world, _, _, names) = build_world_with_prepared(c, self)?;
        let mut teams = [None, None];
        for (side, resolved) in teams.iter_mut().enumerate() {
            if let Some(team) = &c.teams[side] {
                let mut snapshot = observation::from_observation_with_terrain(
                    &world,
                    &world.observation(side as u8).map_err(err)?,
                    Arc::clone(&self.known_terrain),
                )?;
                c.apply_observation_profile(&world.catalog, &mut snapshot)?;
                *resolved = Some(team.resolve(&names, &snapshot)?);
            }
        }
        Ok(teams)
    }

    /// Verify standalone mission targets against the actual initial actor views.
    pub fn validate_initial_targets(&self, c: &EpisodeConfig) -> Result<(), AdapterError> {
        let (world, targets, _, _) = build_world_with_prepared(c, self)?;
        for (side, target) in targets.into_iter().enumerate() {
            if c.teams[side].is_some() {
                continue;
            }
            if c.bots[side].mission == MissionKind::Defend && target.is_none() {
                return Err(err("DEFEND requires an explicit named protected target"));
            }
            if c.bots[side].mission == MissionKind::Raid && target.is_some() {
                let mut snapshot = observation::from_observation_with_public_map(
                    &world,
                    &world.observation(side as u8).map_err(err)?,
                    Arc::clone(&self.known_terrain),
                    Arc::clone(&self.known_blockers),
                )?;
                c.apply_observation_profile(&world.catalog, &mut snapshot)?;
                validate_named_raid_visibility(target, &snapshot)?;
            }
        }
        Ok(())
    }

    pub fn run(&self, c: &EpisodeConfig) -> Result<EpisodeResult, AdapterError> {
        self.validate_frozen_inputs(c)?;
        run_prepared(c, self, true, false, false)
            .map(|run| run.full.expect("full evidence requested"))
    }

    pub fn run_metrics(&self, c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
        self.validate_frozen_inputs(c)?;
        let run = run_prepared(c, self, false, false, false)?;
        Ok(EpisodeMetrics {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            profile: run.profile,
        })
    }

    pub fn run_squad_policy_episode(
        &self,
        c: &EpisodeConfig,
    ) -> Result<SquadPolicyEpisode, AdapterError> {
        self.run_squad_policy_with_motion(c, None)
    }

    pub fn run_squad_policy_episode_with_motion(
        &self,
        c: &EpisodeConfig,
    ) -> Result<(SquadPolicyEpisode, Vec<SquadMotionSample>), AdapterError> {
        let mut motion = Vec::new();
        let episode = self.run_squad_policy_with_motion(c, Some(&mut motion))?;
        Ok((episode, motion))
    }

    fn run_squad_policy_with_motion(
        &self,
        c: &EpisodeConfig,
        motion: Option<&mut Vec<SquadMotionSample>>,
    ) -> Result<SquadPolicyEpisode, AdapterError> {
        if c.teams.iter().any(Option::is_some) || !c.bots.iter().any(|bot| bot.squad_trace) {
            return Err(err("squad capture requires an opted-in standalone bot"));
        }
        self.validate_frozen_inputs(c)?;
        let run = run_prepared_with_trace(c, self, false, false, false, false, None, None, motion)?;
        Ok(SquadPolicyEpisode {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            traces: run.squad_traces,
            platoon_decisions: run.platoon_decisions,
        })
    }

    /// Same episode as `run_metrics`, with opt-in observe-only controller
    /// stage timers and host-loop timers reported in
    /// `profile.controller_stages` (ACH-1093). Configuration identity,
    /// decisions, commands and state hashes are identical to `run_metrics`.
    pub fn run_metrics_profiled(&self, c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
        self.validate_frozen_inputs(c)?;
        let run = run_prepared(c, self, false, false, true)?;
        Ok(EpisodeMetrics {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            profile: run.profile,
        })
    }

    pub fn run_policy_episode(&self, c: &EpisodeConfig) -> Result<PolicyEpisode, AdapterError> {
        if c.teams.iter().any(Option::is_some) {
            return Err(err(
                "team scenarios are not supported by current PPO training",
            ));
        }
        self.validate_frozen_inputs(c)?;
        let run = run_prepared(c, self, false, true, false)?;
        Ok(PolicyEpisode {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            decisions: run.policy_decisions,
            step_snapshots: run.step_snapshots,
            final_step_snapshots: run.final_step_snapshots,
            route_selections: run.route_selections,
            route_execution: run.route_execution,
        })
    }

    /// `run_policy_episode` plus a capture-only correlation of every route selection with native acceptance and
    /// observed own motion (ACH-1220). It changes no control, observation or RNG: the same episode run both ways has
    /// the same summary, hash and decisions.
    pub fn run_policy_episode_with_route_execution(
        &self,
        c: &EpisodeConfig,
    ) -> Result<PolicyEpisode, AdapterError> {
        if c.teams.iter().any(Option::is_some) {
            return Err(err(
                "team scenarios are not supported by current PPO training",
            ));
        }
        self.validate_frozen_inputs(c)?;
        let run = run_prepared_with(c, self, false, true, false, true)?;
        Ok(PolicyEpisode {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            decisions: run.policy_decisions,
            step_snapshots: run.step_snapshots,
            final_step_snapshots: run.final_step_snapshots,
            route_selections: run.route_selections,
            route_execution: run.route_execution,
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

#[cfg(test)]
mod squad_motion_tests {
    use super::*;

    #[test]
    fn opening_squad_actor_gets_one_free_delegated_decision() {
        use ach_core::squad_policy::identity_model_with_role;

        let mut config = EpisodeConfig {
            max_ticks: 120,
            ..EpisodeConfig::default()
        };
        config.bots[0].initial_squad_size = 1;
        config.bots[0].platoon_policy = ach_core::PlatoonPolicy::Coordinated;
        config.bots[0].squad_trace = true;
        config.spawns[2].position = Point2::new(280.0, 200.0);
        config.spawns[3].position = Point2::new(280.0, 240.0);
        let identity = identity_model_with_role().unwrap();
        config.bots[0].squad_model = Some(identity.clone());
        let prepared = PreparedEpisode::new(&config).unwrap();
        let baseline = prepared.run_squad_policy_episode(&config).unwrap();

        let mut actor = identity;
        actor.feature_schema = "ach-squad-policy-v3".into();
        config.bots[0].squad_model = Some(actor.clone());
        assert_eq!(prepared.run_squad_policy_episode(&config).unwrap(), baseline);

        let first = baseline.traces[0]
            .iter()
            .filter_map(|trace| trace.decision.as_ref())
            .find(|decision| decision.mask.iter().filter(|&&legal| legal).count() > 1)
            .unwrap();
        let alternative = usize::from(first.action == 0);
        let width = actor.input_names.len() + 1;
        actor.parameters[alternative * width] = 10.0;
        config.bots[0].squad_model = Some(actor);
        let learned = prepared.run_squad_policy_episode(&config).unwrap();
        let mut choices = learned.traces[0]
            .iter()
            .filter_map(|trace| trace.decision.as_ref())
            .filter(|decision| decision.mask.iter().filter(|&&legal| legal).count() > 1)
            .peekable();
        let opening = choices.next().unwrap();
        assert_eq!(opening.action, alternative);
        assert!(choices.peek().is_some());
        assert_eq!(opening.inputs[29..].iter().sum::<f32>(), 1.0);
        for choice in choices {
            let tactical = (0..5)
                .find(|&index| choice.mask[index] && choice.inputs[24 + index] == 1.0)
                .or_else(|| choice.mask.iter().position(|&legal| legal))
                .unwrap();
            assert_eq!(choice.action, tactical);
        }
    }

    #[test]
    fn squad_motion_capture_preserves_native_outcomes_and_choices() {
        let mut config = EpisodeConfig {
            max_ticks: 60,
            ..EpisodeConfig::default()
        };
        config.bots[0].squad_trace = true;
        let prepared = PreparedEpisode::new(&config).unwrap();
        let plain = prepared.run_squad_policy_episode(&config).unwrap();
        let (captured, motion) = prepared
            .run_squad_policy_episode_with_motion(&config)
            .unwrap();
        assert_eq!(plain, captured);
        assert_eq!(motion[0].tick, Tick(0));
        assert!(!motion[0].units.is_empty());
        assert!(
            motion
                .windows(2)
                .all(|pair| pair[1].tick.0 - pair[0].tick.0 == 15)
        );
    }
}

struct PreparedRun {
    summary: EpisodeSummary,
    objective_success_ticks: [Option<u64>; 2],
    final_state_hash: u64,
    profile: ProfileTimes,
    full: Option<EpisodeResult>,
    squad_traces: [Vec<ach_core::squad_policy::SquadExecutionTrace>; 2],
    platoon_decisions: [usize; 2],
    policy_decisions: Vec<ach_core::platoon_policy::PolicyDecision>,
    step_snapshots: Vec<PolicyStepSnapshot>,
    final_step_snapshots: [Option<PolicyStepSnapshot>; 2],
    route_selections: Vec<CompactRouteSelection>,
    route_execution: Option<crate::route_execution::RouteExecutionTrace>,
    headroom_capture: Option<crate::route_headroom_capture::CaptureReport>,
}

fn squad_motion_sample(snapshot: &ActorSnapshot) -> SquadMotionSample {
    let mut units: Vec<_> = snapshot
        .units
        .iter()
        .filter(|unit| unit.active && unit.role == UnitRole::Combat)
        .map(|unit| SquadMotionUnit {
            id: unit.id,
            position: unit.position,
            nearest_visible_contact_in_weapon_ranges: (unit.range > 0.0)
                .then(|| {
                    snapshot
                        .contacts
                        .iter()
                        .filter(|contact| contact.visibility == Visibility::LineOfSight)
                        .map(|contact| unit.position.distance(contact.position) / unit.range)
                        .min_by(f32::total_cmp)
                })
                .flatten(),
        })
        .collect();
    units.sort_unstable_by_key(|unit| unit.id);
    SquadMotionSample {
        tick: snapshot.tick,
        units,
    }
}

fn capture_step_snapshot(
    w: &World,
    c: &EpisodeConfig,
    losses: &crate::evaluation::LossLedger,
    targets: &[Option<UnitId>; 2],
    target_health_progress: &[Option<TargetHealthProgress>; 2],
    succeeded: bool,
    side: usize,
) -> PolicyStepSnapshot {
    let val = |r: ResourceTotals| r.metal + r.energy / 60.0;
    let own_side = side as u8;
    let enemy_side = 1 - own_side;
    let protected_asset_health_fraction = if c.bots[side].mission == MissionKind::Defend {
        targets[side].map(|target| {
            w.entities
                .get(minibar::EntityId::from_raw(target.0))
                .filter(|u| u.owner == own_side && u.is_active())
                .and_then(|u| {
                    w.catalog
                        .get(u.definition)
                        .map(|d| (u.health / d.health as f64) as f32)
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0)
        })
    } else {
        None
    };
    let raid_target_damage_fraction = if c.bots[side].mission == MissionKind::Raid {
        target_health_progress[side].map(TargetHealthProgress::fraction)
    } else {
        None
    };
    PolicyStepSnapshot {
        side: own_side,
        tick: w.tick,
        own_combat_value: val(crate::evaluation::combat_resources(w, own_side)),
        enemy_combat_value: val(crate::evaluation::combat_resources(w, enemy_side)),
        own_lost_value: val(losses.resources(own_side)),
        enemy_lost_value: val(losses.resources(enemy_side)),
        protected_asset_health_fraction,
        raid_target_damage_fraction,
        objective_succeeded: succeeded,
    }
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
        .effective_bots()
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
        .effective_bots()
        .any(|bot| bot.combat_execution == CombatExecution::Synchronized)
    {
        return Err(err(
            "shared fire targets require the coordinated episode executor on both sides",
        ));
    }
    Ok(())
}

impl EpisodeConfig {
    /// Apply this episode's explicit observation migration before controller intake.
    /// Pure public-catalog projection; callers may use it without constructing World.
    pub fn apply_observation_profile(
        &self,
        catalog: &minibar::WorldCatalog,
        snapshot: &mut ActorSnapshot,
    ) -> Result<(), AdapterError> {
        observation::apply_observation_profile(catalog, snapshot, self.observation_profile)
    }

    pub fn effective_bots(&self) -> impl Iterator<Item = &BotConfig> {
        self.bots
            .iter()
            .enumerate()
            .flat_map(|(side, b)| match &self.teams[side] {
                Some(t) => t.platoons.iter().map(|p| &p.settings).collect::<Vec<_>>(),
                None => vec![b],
            })
    }
    pub fn validate(&self) -> Result<(), AdapterError> {
        for side in 0..2 {
            if let Some(config)=&self.armed_refuge[side] {
                config.validate()?;
                if self.catalog_path.is_none() || self.teams[side].is_some()
                    || self.bots[side].mission!=MissionKind::Withdraw || self.bots[side].orderly_withdrawal.is_legacy()
                    || self.bots[side].scouting.policy!=ach_core::scouting::ScoutingPolicy::Off {
                    return Err(err("armed refuge needs a pinned external catalog and standalone orderly Withdraw without detached scouts"));
                }
            }
        }
        if self.schema_version != 1 {
            return Err(err("unsupported scenario schema_version"));
        }
        if self.name.is_empty()
            || !self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !self.starting_resources.valid()
            || self.base_storage.is_some_and(|capacity| !capacity.valid())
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
        for side in 0..2 {
            if self.teams[side].is_some()
                && (self.mission_targets[side].is_some()
                    || !self.scout_assignments[side].is_empty())
            {
                return Err(err(
                    "team mode conflicts with legacy mission_targets/scout_assignments",
                ));
            }
        }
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
        for b in self.effective_bots() {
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
    let (world, targets, jobs, _) = build_world_with_prepared(c, &prepared)?;
    Ok((world, targets, jobs))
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

type BuiltWorld = (
    World,
    [Option<UnitId>; 2],
    NamedJobs,
    BTreeMap<String, (u8, UnitId)>,
);
fn build_world_with_prepared(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
) -> Result<BuiltWorld, AdapterError> {
    prepared.validate_frozen_inputs(c)?;
    let config = WorldConfig {
        starting_resources: minibar::economy::Resources::new(
            c.starting_resources.metal,
            c.starting_resources.energy,
        ),
        base_storage: c.base_storage.map_or_else(
            || WorldConfig::default().base_storage,
            |capacity| minibar::economy::Resources::new(capacity.metal, capacity.energy),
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
        c.effective_bots()
            .any(|bot| bot.destruction_evidence == DestructionEvidence::Witnessed),
    );
    for (side, bot) in c.bots.iter().enumerate() {
        w.set_idle_arc_alignment_enabled(
            side as u8,
            c.teams[side].is_none() && bot.idle_arc_alignment,
        );
    }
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
    let names = named
        .into_iter()
        .map(|((side, name), id)| (name, (side, id)))
        .collect();
    Ok((w, targets, jobs, names))
}
/// One separately registered native episode with a bounded passive source trace.
pub fn run_episode_with_headroom_capture(c:&EpisodeConfig,path:&std::path::Path)
    ->Result<(EpisodeMetrics,crate::route_headroom_capture::CaptureReport),AdapterError> {
    if c.max_ticks==0 || c.max_ticks>30000 || c.teams.iter().any(Option::is_some)
        || !c.bots[0].terrain_headroom_capture || c.bots[1].terrain_headroom_capture
        || c.bots[0].cadences.execution!=15 || c.bots[0].request_reinforcement
        || c.bots[0].coherent_terrain_execution.is_some() {
        return Err(err("headroom capture requires declared ordinary single-mover30000/15 contract"));
    }
    let prepared = PreparedEpisode::new(c)?;
    if prepared.initial_combat_count(c, 0)? != 1 {
        return Err(err(
            "exactly one actual initial controlled combat mover required",
        ));
    }
    let run = run_prepared_with_trace(
        c,
        &prepared,
        false,
        false,
        false,
        false,
        None,
        Some(path),
        None,
    )?;
    let mut capture = run
        .headroom_capture
        .ok_or_else(|| err("headroom capture missing"))?;
    capture.consumed_catalog_sha256 = prepared.consumed_catalog_sha256.clone();
    capture.consumed_map_sha256 = prepared.consumed_map_sha256.clone();
    Ok((
        EpisodeMetrics {
            summary: run.summary,
            objective_success_ticks: run.objective_success_ticks,
            final_state_hash: run.final_state_hash,
            profile: run.profile,
        },
        capture,
    ))
}
pub fn run_episode(c: &EpisodeConfig) -> Result<EpisodeResult, AdapterError> {
    PreparedEpisode::new(c)?.run(c)
}
/// Diagnostic-only exact actor-input capture for one standard team. The
/// scenario, control cadence, physics and RNG remain unchanged. Trace output
/// is separate from the normal create-new result directory.
pub fn run_episode_with_team_input_trace(c:&EpisodeConfig,directory:&std::path::Path)->Result<EpisodeResult,AdapterError> {
    run_episode_with_team_input_trace_capacity(c,directory,crate::team_host::input_trace::MAX_TRACE_BYTES)
}
pub fn run_episode_with_team_input_trace_capacity(c:&EpisodeConfig,directory:&std::path::Path,capacity:usize)->Result<EpisodeResult,AdapterError> {
    crate::team_host::input_trace::validate_trace_capacity(capacity)?;
    if c.teams.iter().filter(|t|t.is_some()).count()!=1 {
        return Err(err("team input trace requires exactly one standard team"));
    }
    let prepared=PreparedEpisode::new(c)?;
    prepared.validate_frozen_inputs(c)?;
    if let Some(parent)=directory.parent() {std::fs::create_dir_all(parent).map_err(err)?;}
    std::fs::create_dir(directory).map_err(err)?;
    run_prepared_with_trace(
        c,
        &prepared,
        true,
        false,
        false,
        false,
        Some((directory, capacity)),
        None,
        None,
    )
    .map(|run| run.full.expect("full evidence requested"))
}

pub fn run_episode_metrics(c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
    PreparedEpisode::new(c)?.run_metrics(c)
}

/// `run_episode_metrics` with the opt-in ACH-1093 controller stage timers.
pub fn run_episode_metrics_profiled(c: &EpisodeConfig) -> Result<EpisodeMetrics, AdapterError> {
    PreparedEpisode::new(c)?.run_metrics_profiled(c)
}

#[cfg(test)]
#[path = "profile_native_qualification.rs"]
mod profile_native_qualification;

fn run_prepared(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
    retain_evidence: bool,
    retain_policy: bool,
    profile_stages: bool,
) -> Result<PreparedRun, AdapterError> {
    run_prepared_with(
        c,
        prepared,
        retain_evidence,
        retain_policy,
        profile_stages,
        false,
    )
}

fn run_prepared_with(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
    retain_evidence: bool,
    retain_policy: bool,
    profile_stages: bool,
    route_execution: bool,
) -> Result<PreparedRun, AdapterError> {
    run_prepared_with_trace(
        c,
        prepared,
        retain_evidence,
        retain_policy,
        profile_stages,
        route_execution,
        None,
        None,
        None,
    )
}

fn validate_named_raid_visibility(
    target: Option<UnitId>,
    snapshot: &ActorSnapshot,
) -> Result<(), AdapterError> {
    if target.is_some_and(|id| !snapshot.current_contacts().any(|contact| contact.id == id)) {
        return Err(err(
            "named RAID target must be disclosed at initial observation; adjust briefing/scenario or use untargeted search raid",
        ));
    }
    Ok(())
}

#[expect(clippy::too_many_arguments, reason = "Prepared execution has independent retention and optional evidence trace controls.")]
fn run_prepared_with_trace(
    c: &EpisodeConfig,
    prepared: &PreparedEpisode,
    retain_evidence: bool,
    retain_policy: bool,
    profile_stages: bool,
    route_execution: bool,
    team_trace: Option<(&std::path::Path, usize)>,
    headroom_trace: Option<&std::path::Path>,
    mut squad_motion: Option<&mut Vec<SquadMotionSample>>,
) -> Result<PreparedRun, AdapterError> {
    let run_started = Instant::now();
    let (mut w, targets, scout_jobs, names) = build_world_with_prepared(c, prepared)?;
    let initial_combat_value: [ResourceTotals; 2] =
        std::array::from_fn(|side| crate::evaluation::combat_resources(&w, side as u8));
    let initial_combat_rosters = std::array::from_fn::<_, 2, _>(|side| crate::evaluation::initial_combat_roster(&w, side as u8));
    let minimum_initial_unit_value: [f64; 2] =
        std::array::from_fn(|side| crate::evaluation::minimum_combat_value(&w, side as u8));
    let known_terrain = Arc::clone(&prepared.known_terrain);
    let known_blockers = Arc::clone(&prepared.known_blockers);
    let mut controllers = vec![];
    for side in 0..2 {
        let mut config = c.bots[side as usize].clone();
        config.target = targets[side as usize];
        config
            .scouting
            .jobs
            .extend(scout_jobs[side as usize].iter().cloned());
        if c.teams[side as usize].is_none()
            && config.mission == MissionKind::Defend
            && config.target.is_none()
        {
            return Err(err("DEFEND requires an explicit named protected target"));
        }
        controllers.push(StrategyController::new(
            side,
            StrategyCadence::EVERY_TICK,
            if let Some(team) = &c.teams[side as usize] {
                let mut snapshot = observation::from_observation_with_terrain(
                    &w,
                    &w.observation(side).map_err(err)?,
                    Arc::clone(&known_terrain),
                )?;
                c.apply_observation_profile(&w.catalog, &mut snapshot)?;
                let resolved=team.resolve(&names,&snapshot)?;
                let host=if let Some((directory,capacity))=team_trace {
                    crate::team_host::MiniBarTeamStrategy::new_with_input_trace_capacity(resolved,&directory.join(format!("team-side-{side}.jsonl")),capacity)?
                } else {crate::team_host::MiniBarTeamStrategy::new(resolved)?};
                crate::side_host::EpisodeHost::Team(host)
            } else {
                let mut bot = HierarchyBot::new(config)?;
                if let Some(refuge)=&c.armed_refuge[side as usize] {
                    if refuge.settled_formation {bot.enable_refuge_settlement_destinations(refuge.hysteresis,refuge.authorize_reach_revision)?;}
                    else {bot.enable_refuge_destinations(refuge.hysteresis,refuge.authorize_reach_revision)?;}
                }
                if profile_stages {
                    bot.enable_stage_profile();
                }
                crate::side_host::EpisodeHost::Legacy(MiniBarStrategy::new(bot))
            },
        ));
    }
    let mut losses = crate::evaluation::LossLedger::default();
    let mut team_evaluation = crate::team_evaluation::TeamEvaluation::default();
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
    let mut squad_traces = [Vec::new(), Vec::new()];
    let mut platoon_decisions = [0, 0];
    let mut policy_decisions = Vec::new();
    let mut step_snapshots = Vec::new();
    let mut route_selections = Vec::new();
    let mut route_recorder =
        route_execution.then(crate::route_execution::RouteExecutionRecorder::new);
    let mut headroom_recorder=headroom_trace.map(crate::route_headroom_capture::HeadroomRecorder::create).transpose().map_err(err)?;
    let mut state_hashes = retain_evidence.then(Vec::new);
    let mut actions = retain_evidence.then(Vec::new);
    let mut issued_actions = 0usize;
    let mut issued_actions_by_side = [0usize; 2];
    let mut proposed = 0usize;
    let mut suppressed = 0usize;
    let mut tiers = BTreeMap::new();
    let mut times = ProfileTimes::default();
    let mut host = HostStages {
        enabled: profile_stages,
        ..Default::default()
    };
    let loop_started = Instant::now();
    let mut rejected = 0;
    let mut violations = [0usize; 2];
    let mut revisions = [0u32; 2];
    let mut objective_success = [false; 2];
    let mut objective_success_ticks = [None; 2];
    let mission_horizon = c
        .effective_bots()
        .map(|b| b.deadline.0)
        .max()
        .expect("two sides");
    let limit = c.max_ticks.min(mission_horizon);
    let mut early_terminal = false;
    while w.tick < limit {
        for (side, controller) in controllers.iter_mut().enumerate() {
            let t = Instant::now();
            let h = host.start();
            let o = w.observation(side as u8).map_err(err)?;
            host.stop(0, h);
            let h = host.start();
            let mut snapshot = observation::from_observation_with_public_map(
                &w,
                &o,
                Arc::clone(&known_terrain),
                Arc::clone(&known_blockers),
            )?;
            c.apply_observation_profile(&w.catalog, &mut snapshot)?;
            if w.tick == 0 && c.teams[side].is_none() && c.bots[side].mission == MissionKind::Raid {
                validate_named_raid_visibility(targets[side], &snapshot)?;
            }
            times.observation_ns += t.elapsed().as_nanos();
            host.stop(1, h);
            let h = host.start();
            if let Some(motion) = &mut squad_motion
                && side == 0
                && w.tick.is_multiple_of(15)
            {
                motion.push(squad_motion_sample(&snapshot));
            }
            if let Some(recorder)=&mut headroom_recorder {recorder.on_snapshot(side as u8,&snapshot);}
            if let Some(recorder) = &mut route_recorder {
                recorder.on_snapshot(side as u8, &snapshot);
            }
            controller.strategy_mut().supply_snapshot(snapshot);
            if let Some(refuge)=&c.armed_refuge[side] {
                let crate::side_host::EpisodeHost::Legacy(strategy)=controller.strategy_mut() else {return Err(err("armed refuge standalone host missing"));};
                strategy.supply_owned_refuge_intake(&w,prepared.refuge_tables[side].as_ref().ok_or_else(||err("armed refuge frozen table missing"))?,
                    prepared.consumed_catalog_sha256.as_deref().ok_or_else(||err("armed refuge consumed catalog pin missing"))?,
                    refuge.spacing,refuge.validity_ticks,refuge.query_budget)?;
            }
            host.stop(2, h);
            let t = Instant::now();
            let commands = controller.poll(&o);
            times.controller_ns += t.elapsed().as_nanos();
            if let Some(e) = controller.strategy_mut().take_error() {
                return Err(e);
            }
            if let Some(step) = controller.strategy_mut().take_last() {
                if c.bots[side].squad_trace {
                    platoon_decisions[side] += usize::from(step.policy_decision.is_some());
                    for event in step.decision.events.iter().filter(|event| event.event == "squad_policy") {
                        squad_traces[side].push(serde_json::from_str(&event.detail).map_err(err)?);
                    }
                }
                if let Some(recorder)=&mut headroom_recorder {
                    let episode_host=controller.strategy();
                    recorder.on_decision(side as u8,&step.decision,&|id|episode_host.sequence_for_proposal(id));
                }
                if let Some(recorder) = &mut route_recorder {
                    let episode_host = controller.strategy();
                    recorder.on_decision(side as u8, &step.decision, &|id| {
                        episode_host.sequence_for_proposal(id)
                    });
                }
                if retain_policy {
                    route_selections.extend(compact_route_selections(&step.decision));
                }
                if retain_policy && let Some(trace) = step.policy_decision {
                    policy_decisions.push(trace);
                    step_snapshots.push(capture_step_snapshot(
                        &w,
                        c,
                        &losses,
                        &targets,
                        &target_health_progress,
                        objective_success[side],
                        side,
                    ));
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
            issued_actions_by_side[side] += commands.len();
            if let Some(actions) = &mut actions {
                actions.extend(commands.iter().cloned());
            }
            w.enqueue_actions(commands);
        }
        let t = Instant::now();
        team_evaluation.before_step(&w, &controllers);
        losses.before_step(&w);
        w.step();
        losses.after_step(&w);
        team_evaluation.after_step(&w, &controllers, &losses);
        for (side, progress) in target_health_progress.iter_mut().enumerate() {
            let (Some(target), Some(progress)) = (targets[side], progress.as_mut()) else {
                continue;
            };
            if !controllers[side]
                .strategy()
                .legacy()
                .and_then(|bot| bot.mission())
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
            let side_host = controller.strategy_mut();
            let h = host.start();
            let (commands, production) = side_host.feedback(&w, side as u8);
            if let Some(recorder)=&mut headroom_recorder {recorder.on_native_results(side as u8,w.tick,&commands);}
            if let Some(recorder) = &mut route_recorder {
                recorder.on_native_results(side as u8, w.tick, &commands);
            }
            host.stop(3, h);
            let h = host.start();
            let destructions = crate::evidence::destruction_feedback(
                &mut w,
                side as u8,
                side_host.destruction_evidence(),
                side_host.pre_step_los(),
            );
            let own_lifecycle = side_host.own_lifecycle_feedback(&w, side as u8);
            host.stop(4, h);
            let h = host.start();
            side_host.supply_feedback(AdapterFeedback {
                commands,
                production,
                destructions,
                own_lifecycle,
            });
            host.stop(5, h);
            let h = host.start();
            if let Some(o) = side_host.legacy().and_then(|bot| bot.mission()) {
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
            host.stop(6, h);
        }
        if let Some(hashes) = &mut state_hashes {
            hashes.push((w.tick, w.state_hash()));
        }
        if controllers
            .iter()
            .all(|controller| controller.strategy().all_terminal())
        {
            early_terminal = true;
            break;
        }
    }
    let loop_ns = loop_started.elapsed().as_nanos();
    // The last step can reach a deadline or deliver an acknowledgment between
    // controller cadences. Observe that state through the same legal boundary.
    for (side, controller) in controllers.iter_mut().enumerate() {
        let decision = controller.strategy_mut().finish(&w, side as u8)?;
        if let Some(recorder)=&mut headroom_recorder {
            let episode_host=controller.strategy();
            recorder.on_decision(side as u8,&decision,&|id|episode_host.sequence_for_proposal(id));
        }
        proposed += decision.proposed;
        suppressed += decision.suppressed;
        for event in &decision.events {
            *tiers.entry(event.tier).or_insert(0) += 1;
        }
        if let Some(records) = &mut decisions {
            records.push(decision);
        }
    }
    if profile_stages {
        let scope_cost = ach_core::stage_profile::measure_scope_cost_ns(20_000);
        let sides: Vec<serde_json::Value> = controllers
            .iter()
            .map(|controller| {
                controller
                    .strategy()
                    .legacy()
                    .and_then(|bot| bot.stage_profile())
                    .and_then(|profile| serde_json::to_value(profile.report(Some(scope_cost))).ok())
                    // Team hosts own several controllers: unavailable, not zero.
                    .unwrap_or(serde_json::Value::Null)
            })
            .collect();
        let covered = times.observation_ns
            + times.controller_ns
            + times.world_ns
            + host.ns[2..].iter().sum::<u128>();
        let stage_ns: serde_json::Map<String, serde_json::Value> = HOST_STAGES
            .iter()
            .zip(host.ns)
            .map(|(name, ns)| ((*name).to_string(), serde_json::Value::from(ns as u64)))
            .collect();
        times.controller_stages = Some(serde_json::json!({
            "schema_version": ach_core::stage_profile::SCHEMA_VERSION,
            "sides": sides,
            "host": {
                "loop_wall_ns": loop_ns as u64,
                "observation_ns_overlap": "observation_query and snapshot_conversion are subsets of observation_ns",
                "stage_ns": stage_ns,
                "run_prepared_wall_ns_before_outcomes": run_started.elapsed().as_nanos() as u64,
                "residual_ns": loop_ns.saturating_sub(covered) as u64,
                "covered_ns": covered as u64,
                "unavailable": ["process_start_load_teardown", "state_hash_series"],
            },
        }));
    }
    let terminated = early_terminal || w.tick >= mission_horizon;
    let truncated = !terminated && w.tick >= c.max_ticks;
    let mut outcomes = vec![];
    let mut jobs = vec![];
    for (side, controller) in controllers.iter().enumerate() {
        let Some(bot) = controller.strategy().legacy() else {
            let profile = controller.strategy().formation_profile();
            times.formation_selection_ns += profile.0;
            times.formation_execution_ns += profile.1;
            times.formation_selections += profile.2;
            times.formation_executions += profile.3;
            if retain_evidence {
                jobs.push(None);
            }
            continue;
        };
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
            economy: Some(EconomyOutcome::from(&w.teams[side])),
            combat_value: Some(CombatValueOutcome {
                initial: initial_combat_value[side],
                lost: losses.resources(side as u8),
                surviving: crate::evaluation::combat_resources(&w, side as u8),
                minimum_initial_unit_value: minimum_initial_unit_value[side],
            }),
            combat_readiness: Some(CombatReadinessOutcome {
                health_weighted_surviving: crate::evaluation::combat_health_weighted_resources(&w, side as u8),
                initial_combat_health_weighted_surviving: initial_combat_rosters[side].as_ref().and_then(|ids| crate::evaluation::initial_combat_health_weighted_resources(&w, side as u8, ids)),
                reinforcement_combat_lost: initial_combat_rosters[side].as_ref().map(|ids| losses.reinforcement_resources(side as u8, ids)),
                noncombat_lost: losses.noncombat_resources(side as u8),
                noncombat_losses: losses.noncombat_count(side as u8),
            }),
        });
        if retain_evidence {
            jobs.push(job);
        }
    }
    let (platoon_outcomes, team_outcomes) = team_evaluation.finish(
        &w,
        &controllers,
        &losses,
        initial_combat_value,
        minimum_initial_unit_value,
    )?;
    let summary = EpisodeSummary {
        schema_version: 1,
        name: c.name.clone(),
        seed: c.seed,
        ticks: w.tick,
        terminated,
        truncated,
        outcomes: outcomes.clone(),
        platoon_outcomes: platoon_outcomes.clone(),
        team_outcomes,
        issued_actions,
        issued_actions_by_side: Some(issued_actions_by_side),
        proposed,
        suppressed,
        rejected,
        completion_disagreements: outcomes
            .iter()
            .filter(|o| o.success != o.actor_completed)
            .count()
            + platoon_outcomes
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
    let final_step_snapshots = std::array::from_fn(|side| {
        retain_policy.then(|| {
            let succeeded = outcomes
                .iter()
                .find(|o| o.side as usize == side)
                .is_some_and(|o| o.success)
                || objective_success[side];
            capture_step_snapshot(
                &w,
                c,
                &losses,
                &targets,
                &target_health_progress,
                succeeded,
                side,
            )
        })
    });
    let headroom_capture=headroom_recorder.map(|recorder|recorder.finish(&summary));
    Ok(PreparedRun {
        summary,
        objective_success_ticks,
        final_state_hash,
        profile: times,
        full,
        squad_traces,
        platoon_decisions,
        policy_decisions,
        step_snapshots,
        final_step_snapshots,
        route_selections,
        route_execution: route_recorder.map(|recorder| recorder.finish()),
        headroom_capture,
    })
}
pub(crate) fn production_feedback(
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

#[cfg(test)]
mod idle_arc_alignment_wiring_tests {
    use super::*;

    #[test]
    fn source_legrail_idle_turning_is_distinct_from_existing_armart_yaw_alignment() {
        for side in 0..2 {
            for definition in ["legrail", "armart"] {
                let run = |enabled| {
                    let mut c = EpisodeConfig {
                        catalog_path: Some(
                            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                                .join("tests/fixtures/source-idle-arc-catalog.json"),
                        ),
                        spawns: vec![
                            SpawnConfig {
                                name: Some("gunner".into()),
                                side,
                                definition: definition.into(),
                                position: Point2::new(if side == 0 { 500. } else { 200. }, 400.),
                                health_fraction: 1.,
                            },
                            SpawnConfig {
                                name: Some("target".into()),
                                side: 1 - side,
                                definition: "armlab".into(),
                                position: Point2::new(if side == 0 { 200. } else { 500. }, 400.),
                                health_fraction: 1.,
                            },
                        ],
                        ..EpisodeConfig::default()
                    };
                    c.bots[side as usize].idle_arc_alignment = enabled;
                    for bot in &mut c.bots {
                        bot.product = "armpw".into();
                        bot.region = Region {
                            center: Point2::new(c.map_size.x * 0.5, c.map_size.z * 0.5),
                            radius: 2048.,
                        };
                    }
                    let prepared = PreparedEpisode::new(&c).unwrap();
                    let mut world = build_world_with_prepared(&c, &prepared).unwrap().0;
                    let gunner = world
                        .entities
                        .iter()
                        .find(|(_, u)| u.owner == side)
                        .unwrap()
                        .0;
                    let target = world
                        .entities
                        .iter()
                        .find(|(_, u)| u.owner != side)
                        .unwrap()
                        .0;
                    let start = world.entities.get(gunner).unwrap().position;
                    let mut hashes = vec![];
                    for _ in 0..600 {
                        world.step();
                        hashes.push(world.state_hash());
                        assert_eq!(
                            world.entities.get(gunner).unwrap().position,
                            start,
                            "idle alignment must not translate actual {definition}"
                        );
                    }
                    (hashes, world.entities.get(target).unwrap().health)
                };
                let (off, off_health) = run(false);
                let (on, on_health) = run(true);
                if definition == "legrail" {
                    assert_eq!(
                        off_health, 2900.,
                        "off restricted rail must not fire backwards"
                    );
                    assert!(
                        on_health < off_health,
                        "actual rail must turn and damage a ground target"
                    );
                    assert_ne!(off, on);
                } else {
                    assert_eq!(
                        off, on,
                        "armart already has native yaw-limit hull alignment"
                    );
                    assert!(off_health < 2900.);
                    assert_eq!(off_health, on_health);
                }
            }
        }
    }

    #[allow(clippy::field_reassign_with_default)]
    fn trace(side: u8, flags: Option<[bool; 2]>) -> Vec<(u64, f32, f64)> {
        let mut c = EpisodeConfig::default();
        c.spawns = vec![
            SpawnConfig {
                name: None,
                side,
                definition: "fixture-ranger".into(),
                position: Point2::new(if side == 0 { 180.0 } else { 100.0 }, 200.0),
                health_fraction: 1.0,
            },
            SpawnConfig {
                name: None,
                side: 1 - side,
                definition: "fixture-foe".into(),
                position: Point2::new(if side == 0 { 100.0 } else { 180.0 }, 200.0),
                health_fraction: 1.0,
            },
        ];
        if let Some(flags) = flags {
            let mut value = serde_json::to_value(&c).unwrap();
            for (index, enabled) in flags.into_iter().enumerate() {
                value["bots"][index]["idle_arc_alignment"] = enabled.into();
            }
            c = serde_json::from_value(value).unwrap();
        }
        let mut prepared = PreparedEpisode::new(&c).unwrap();
        let mut gunner = fixtures::synthetic_unit("fixture-ranger", 150.0);
        gunner.movement.turn_rate = 90.0;
        gunner.weapons[0].max_angle_difference = Some(60.0);
        let mut victim = fixtures::synthetic_unit("fixture-foe", 0.0);
        victim.weapons.clear();
        victim.movement.max_speed = 0.0;
        victim.health = 100_000.0;
        prepared.catalog = Arc::new(WorldCatalog::new(vec![gunner, victim]).unwrap());
        let mut world = build_world_with_prepared(&c, &prepared).unwrap().0;
        let shooter = world
            .entities
            .iter()
            .find(|(_, unit)| unit.owner == side)
            .unwrap()
            .0;
        let target = world
            .entities
            .iter()
            .find(|(_, unit)| unit.owner != side)
            .unwrap()
            .0;
        let position = world.entities.get(shooter).unwrap().position;
        (0..150)
            .map(|_| {
                world.step();
                let unit = world.entities.get(shooter).unwrap();
                assert_eq!(
                    unit.position, position,
                    "idle alignment must not translate the unit"
                );
                (
                    world.state_hash(),
                    unit.heading,
                    world.entities.get(target).unwrap().health,
                )
            })
            .collect()
    }

    #[test]
    fn idle_arc_alignment_reaches_each_owning_side_and_preserves_default_off_worlds() {
        for side in 0..2 {
            let default = trace(side, None);
            let off = trace(side, Some([false, false]));
            assert_eq!(
                default, off,
                "explicit off must retain every default native state hash"
            );
            let mut flags = [false; 2];
            flags[(1 - side) as usize] = true;
            assert_eq!(
                default,
                trace(side, Some(flags)),
                "opponent flag must not enable this side"
            );
            flags[(1 - side) as usize] = false;
            flags[side as usize] = true;
            let on = trace(side, Some(flags));
            assert!(default.iter().all(|(_, _, health)| *health == 100_000.0));
            assert_ne!(
                on.last().unwrap().1,
                default.last().unwrap().1,
                "enabled owning side must really turn"
            );
            assert!(
                on.last().unwrap().2 < 100_000.0,
                "turning must permit real native fire"
            );
        }
    }
}
