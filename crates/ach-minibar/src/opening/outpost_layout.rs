//! Bounded defensive outpost layout planning over immutable public terrain,
//! owned base footprints, and factory-egress reservations.
//!
//! Generates up to three deterministic, explained layout families for a cluster
//! of economy structures (metal extractor + solar/wind power) paired with static
//! defense(s), without altering placement policies, tactical physics, or
//! guessing hidden opponent state.

use crate::opening::{DefenseSiting, ProposedFootprint, wind_expectation};
use crate::{AdapterError, err};
use ach_core::opening::BuildFacing;
use ach_core::{ActorSnapshot, Point2, UnitId};
use minibar::construction::factory_exit_geometry;
use minibar::occupancy::{CellLayers, OccupancyGrid, OccupantId};
use minibar::placement::{
    BuildFacing as NativeFacing, PlacementRequest, snap_position, validate_placement,
};
use minibar::range_envelope::{TargetKind, horizontal_reach};
use minibar::{
    CompiledMap, GridRouter, RouteRequest, RouteStatus, Terrain, UnitDef, Vec2, WeaponDef,
    WorldCatalog,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const CELL: f32 = 16.0;
const ROUTE_BUDGET: usize = 4096;
const MAX_APPROACH_WAYPOINTS: usize = 128;
const DEFAULT_CLUSTER_RADIUS: f32 = 192.0;
const DEFAULT_MIN_EXPLOSION_GAP: f32 = 8.0;
const DEFAULT_MIN_WIND_AVERAGE: f32 = 8.0;
const MAX_POWER_COUNT: usize = 6;
const DUAL_TURRET_MIN_SEPARATION: f32 = 96.0;
const DUAL_TURRET_MIN_ANGLE_RAD: f32 = 0.55;
const BOUNDARY_CLEARANCE_MIN: f32 = 48.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WindExpectationSpec {
    /// Wind range is unknown or unverified; firm solar floor is required.
    Unknown,
    /// Caller supplies an explicit map wind `[min, max]` range.
    ExpectedRange { min: f32, max: f32 },
    /// Load and verify wind speed from map JSON via [`wind_expectation`].
    MapJson { path: PathBuf, min: f32, max: f32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerLayoutSpec {
    pub solar_definition: Option<String>,
    pub wind_definition: Option<String>,
    pub wind: WindExpectationSpec,
    pub count: usize,
    pub min_wind_average: f32,
}

impl PowerLayoutSpec {
    pub fn with_solar(solar_definition: impl Into<String>, count: usize) -> Self {
        Self {
            solar_definition: Some(solar_definition.into()),
            wind_definition: None,
            wind: WindExpectationSpec::Unknown,
            count,
            min_wind_average: DEFAULT_MIN_WIND_AVERAGE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutpostLayoutRequest {
    pub builder: UnitId,
    pub target_metal_node: Option<Point2>,
    pub mex_definition: Option<String>,
    pub power: PowerLayoutSpec,
    pub light_turret_definition: Option<String>,
    pub primary_battery_definition: Option<String>,
    pub choke_focus: Option<Point2>,
    pub enemy_prior: Point2,
    pub reserved: Vec<ProposedFootprint>,
    pub cluster_radius: f32,
    pub min_explosion_gap: f32,
}

impl OutpostLayoutRequest {
    pub fn new(builder: UnitId, enemy_prior: Point2, power: PowerLayoutSpec) -> Self {
        Self {
            builder,
            target_metal_node: None,
            mex_definition: None,
            power,
            light_turret_definition: None,
            primary_battery_definition: None,
            choke_focus: None,
            enemy_prior,
            reserved: Vec::new(),
            cluster_radius: DEFAULT_CLUSTER_RADIUS,
            min_explosion_gap: DEFAULT_MIN_EXPLOSION_GAP,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LayoutAlternativeKind {
    ClusteredSingleDefense,
    ClusteredDualDefense,
    ChokePrimaryBattery,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepRole {
    MetalExtractor,
    Power,
    Defense,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutPlacementStep {
    pub step_index: usize,
    pub role: StepRole,
    pub definition: String,
    pub position: Point2,
    pub facing: BuildFacing,
    /// Route from the previous builder position to the post-placement-clear build position.
    /// A stationary builder has a single point.
    pub builder_route: Vec<Point2>,
    pub travel_seconds: f32,
    pub build_seconds: f32,
    pub egress_allowed: bool,
    pub covered_outpost_assets: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BallisticCertification {
    LineOfSightVerified,
    GravityArcUnqualified,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WeaponCoverageSummary {
    pub definition: String,
    pub weapon_type: String,
    pub source_height: f32,
    pub target_height: f32,
    pub height_delta: f32,
    pub nominal_range: f32,
    pub height_adjusted_reach: f32,
    pub covers_all_outpost_assets: bool,
    pub covers_avenue: bool,
    pub ballistic_certification: BallisticCertification,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpacingRiskSummary {
    pub min_center_distance: f32,
    pub min_edge_gap: f32,
    pub max_pair_blast_radius: f32,
    pub chain_explosion_risk: bool,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerPolicyMode {
    FirmSolarFloor,
    WindWithSolarFloor,
    WindOnly,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PowerMixDecision {
    pub mode: PowerPolicyMode,
    pub wind_allowed: bool,
    pub expected_wind_min: f32,
    pub expected_wind_max: f32,
    pub expected_wind_average: f32,
    pub planned_units: Vec<String>,
    pub firm_energy_per_sec: f32,
    pub expected_wind_energy_min: f32,
    pub expected_wind_energy_avg: f32,
    pub expected_wind_energy_max: f32,
    pub rationale: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResourceAccountingSummary {
    pub total_metal_cost: f32,
    pub total_energy_cost: f32,
    pub total_build_time: f32,
    pub total_build_seconds: f32,
    pub total_travel_seconds: f32,
    pub streaming_metal_per_sec: f32,
    pub streaming_energy_per_sec: f32,
    pub steady_metal_income_per_sec: f32,
    pub firm_energy_income_per_sec: f32,
    pub expected_wind_energy_min: f32,
    pub expected_wind_energy_avg: f32,
    pub expected_wind_energy_max: f32,
    pub energy_upkeep_per_sec: f32,
    pub net_firm_energy_per_sec: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LayoutAlternative {
    pub kind: LayoutAlternativeKind,
    pub steps: Vec<LayoutPlacementStep>,
    pub weapon_coverage: Vec<WeaponCoverageSummary>,
    pub spacing: SpacingRiskSummary,
    pub resources: ResourceAccountingSummary,
    pub egress_corridors_checked: usize,
    pub summary: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectionReason {
    MissingUnitDefinition,
    MissingPowerOption,
    MissingChokeFocus,
    BuilderCannotBuildUnit,
    InaccessibleByBuilder,
    NoLegalPlacementSite,
    FactoryEgressBlocked,
    NoWeaponCoverage,
    DualDefenseSeparationFailed,
    ExposedBoundaryNoSafeSite,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FamilyRejection {
    pub kind: LayoutAlternativeKind,
    pub reason: RejectionReason,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutpostLayoutReport {
    pub wind_policy: PowerMixDecision,
    pub alternatives: Vec<LayoutAlternative>,
    pub rejections: Vec<FamilyRejection>,
    pub has_legal_layout: bool,
    pub summary: String,
}

#[derive(Clone, Copy)]
struct KnownBox {
    min: Vec2,
    max: Vec2,
    top: f32,
    movement: bool,
    fire: bool,
    reservation: bool,
}

#[derive(Clone)]
struct BuilderApproach {
    waypoints: Vec<Vec2>,
    travel_seconds: f32,
}

impl BuilderApproach {
    fn endpoint(&self) -> Vec2 {
        *self
            .waypoints
            .last()
            .expect("builder approach includes its endpoint")
    }
}

#[derive(Clone)]
struct PlacedStep {
    role: StepRole,
    definition: String,
    def: UnitDef,
    position: Vec2,
    facing: BuildFacing,
    approach: BuilderApproach,
    build_seconds: f32,
    egress_allowed: bool,
    egress_corridors: usize,
    covered_outpost_assets: usize,
    target_metal_yield: f32,
}

#[derive(Clone)]
struct ResolvedPowerPlan {
    decision: PowerMixDecision,
    units: Vec<(String, UnitDef)>,
}

struct BuilderContext {
    start: Vec2,
    speed: f32,
    radius: f32,
    reach_base: f32,
    build_speed: f32,
    movement_class: String,
    terrain: Terrain,
    build_options: BTreeSet<String>,
}

pub struct OutpostLayoutPlanner {
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
    siting: DefenseSiting,
    terrains: Mutex<BTreeMap<String, Terrain>>,
}

impl OutpostLayoutPlanner {
    pub fn new(map: Arc<CompiledMap>, catalog: Arc<WorldCatalog>) -> Self {
        Self {
            siting: DefenseSiting::new(Arc::clone(&map), Arc::clone(&catalog)),
            map,
            catalog,
            terrains: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn plan(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
    ) -> Result<OutpostLayoutReport, AdapterError> {
        snapshot.validate()?;
        if snapshot.map_size != Point2::new(self.map.width, self.map.depth)
            || !request.enemy_prior.finite()
            || !self
                .map
                .contains(request.enemy_prior.x, request.enemy_prior.z)
            || request
                .target_metal_node
                .is_some_and(|p| !p.finite() || !self.map.contains(p.x, p.z))
            || request
                .choke_focus
                .is_some_and(|p| !p.finite() || !self.map.contains(p.x, p.z))
        {
            return Err(err("invalid outpost layout request context"));
        }

        let builder_ctx = self.resolve_builder(snapshot, request.builder)?;
        let base_boxes = self.initial_boxes(snapshot, &request.reserved);
        let base_grid = self.build_grid(&base_boxes)?;
        if !body_clear(
            &self.map,
            &builder_ctx.terrain,
            &base_grid,
            builder_ctx.start,
            builder_ctx.radius,
        ) {
            return Ok(self.empty_start_blocked(request));
        }

        let power_plan = self.resolve_power_plan(&request.power, &builder_ctx)?;
        let (mex_unit, anchor_pos, anchor_yield, mex_rejection) =
            self.resolve_mex_anchor(snapshot, request, &builder_ctx, &base_boxes, &base_grid)?;

        if let Some(reason) = mex_rejection {
            return Ok(OutpostLayoutReport {
                wind_policy: power_plan.decision,
                alternatives: Vec::new(),
                rejections: all_requested_kinds(request)
                    .into_iter()
                    .map(|kind| FamilyRejection {
                        kind,
                        reason: reason.0,
                        detail: reason.1.clone(),
                    })
                    .collect(),
                has_legal_layout: false,
                summary: reason.1,
            });
        }

        if power_plan.units.is_empty() && mex_unit.is_none() {
            return Ok(self.reject_all(
                power_plan.decision,
                request,
                RejectionReason::MissingPowerOption,
                "neither a legal power mix nor a target metal extractor could be resolved",
            ));
        }
        if power_plan.units.is_empty() && request.power.count > 0 {
            return Ok(self.reject_all(
                power_plan.decision.clone(),
                request,
                RejectionReason::MissingPowerOption,
                &power_plan.decision.rationale,
            ));
        }

        let base_cluster = self.plan_economy_cluster(
            snapshot,
            request,
            &builder_ctx,
            &base_boxes,
            anchor_pos,
            mex_unit.as_ref(),
            anchor_yield,
            &power_plan.units,
        );

        let cluster_steps = match base_cluster {
            Ok(steps) => steps,
            Err(rej) => {
                return Ok(self.reject_all(power_plan.decision, request, rej.0, &rej.1));
            }
        };

        let mut alternatives = Vec::new();
        let mut rejections = Vec::new();
        let focus_point = cluster_centroid(&cluster_steps);

        if let Some(light_def) = request.light_turret_definition.as_deref() {
            match self.plan_clustered_single_defense(
                snapshot,
                request,
                &builder_ctx,
                &base_boxes,
                &cluster_steps,
                &power_plan.decision,
                light_def,
                focus_point,
            ) {
                Ok(alt) => alternatives.push(alt),
                Err((reason, detail)) => rejections.push(FamilyRejection {
                    kind: LayoutAlternativeKind::ClusteredSingleDefense,
                    reason,
                    detail,
                }),
            }

            match self.plan_clustered_dual_defense(
                snapshot,
                request,
                &builder_ctx,
                &base_boxes,
                &cluster_steps,
                &power_plan.decision,
                light_def,
                focus_point,
            ) {
                Ok(alt) => alternatives.push(alt),
                Err((reason, detail)) => rejections.push(FamilyRejection {
                    kind: LayoutAlternativeKind::ClusteredDualDefense,
                    reason,
                    detail,
                }),
            }
        }

        if let Some(primary_def) = request.primary_battery_definition.as_deref() {
            match self.plan_choke_primary_battery(
                snapshot,
                request,
                &builder_ctx,
                &base_boxes,
                &cluster_steps,
                &power_plan.decision,
                primary_def,
            ) {
                Ok(alt) => alternatives.push(alt),
                Err((reason, detail)) => rejections.push(FamilyRejection {
                    kind: LayoutAlternativeKind::ChokePrimaryBattery,
                    reason,
                    detail,
                }),
            }
        }

        let has_legal_layout = !alternatives.is_empty();
        let summary = if has_legal_layout {
            format!(
                "Generated {} legal outpost alternative(s) ({} rejected); power policy: {:?}.",
                alternatives.len(),
                rejections.len(),
                power_plan.decision.mode
            )
        } else {
            format!(
                "No legal outpost layout available: {}.",
                rejections
                    .first()
                    .map_or("all candidate families failed constraints", |r| r
                        .detail
                        .as_str())
            )
        };

        Ok(OutpostLayoutReport {
            wind_policy: power_plan.decision,
            alternatives,
            rejections,
            has_legal_layout,
            summary,
        })
    }

    fn empty_start_blocked(&self, request: &OutpostLayoutRequest) -> OutpostLayoutReport {
        let decision = PowerMixDecision {
            mode: PowerPolicyMode::Unavailable,
            wind_allowed: false,
            expected_wind_min: 0.0,
            expected_wind_max: 0.0,
            expected_wind_average: 0.0,
            planned_units: Vec::new(),
            firm_energy_per_sec: 0.0,
            expected_wind_energy_min: 0.0,
            expected_wind_energy_avg: 0.0,
            expected_wind_energy_max: 0.0,
            rationale: "builder start cell is not clear for its body radius".into(),
        };
        self.reject_all(
            decision,
            request,
            RejectionReason::InaccessibleByBuilder,
            "builder start position lacks movement clearance for its body radius",
        )
    }

    fn reject_all(
        &self,
        decision: PowerMixDecision,
        request: &OutpostLayoutRequest,
        reason: RejectionReason,
        detail: &str,
    ) -> OutpostLayoutReport {
        let rejections = all_requested_kinds(request)
            .into_iter()
            .map(|kind| FamilyRejection {
                kind,
                reason,
                detail: detail.to_string(),
            })
            .collect();
        OutpostLayoutReport {
            wind_policy: decision,
            alternatives: Vec::new(),
            rejections,
            has_legal_layout: false,
            summary: detail.to_string(),
        }
    }

    fn terrain_for(&self, class: &str) -> Result<Terrain, AdapterError> {
        let mut cache = self
            .terrains
            .lock()
            .map_err(|_| err("terrain cache unavailable"))?;
        if let Some(existing) = cache.get(class) {
            return Ok(existing.clone());
        }
        let terrain = self.map.to_tactical_terrain(class, CELL).map_err(err)?;
        cache.insert(class.to_string(), terrain.clone());
        Ok(terrain)
    }

    fn resolve_builder(
        &self,
        snapshot: &ActorSnapshot,
        builder: UnitId,
    ) -> Result<BuilderContext, AdapterError> {
        let own = snapshot
            .own(builder)
            .ok_or_else(|| err("outpost builder is not owned"))?;
        let (_, def) = self
            .catalog
            .get_by_name(&own.definition)
            .ok_or_else(|| err("unknown outpost builder definition"))?;
        if !own.active || own.health <= 0.0 || !def.strategic.is_builder {
            return Err(err("selected unit is not an active builder"));
        }
        let speed = def.movement.max_speed;
        let radius = def.movement.radius;
        let build_speed = def.strategic.build_speed.max(1.0);
        if !speed.is_finite() || speed <= 0.0 || !radius.is_finite() || radius <= 0.0 {
            return Err(err("builder movement characteristics are invalid"));
        }
        let movement_class = snapshot
            .own_movement_classes
            .get(&builder)
            .cloned()
            .or_else(|| def.strategic.movement_class.clone())
            .ok_or_else(|| err("builder movement class is unknown"))?;
        let terrain = self.terrain_for(&movement_class)?;
        Ok(BuilderContext {
            start: Vec2::new(own.position.x, own.position.z),
            speed,
            radius,
            reach_base: def.strategic.build_distance,
            build_speed,
            movement_class,
            terrain,
            build_options: def.strategic.build_options.iter().cloned().collect(),
        })
    }

    fn resolve_power_plan(
        &self,
        spec: &PowerLayoutSpec,
        builder: &BuilderContext,
    ) -> Result<ResolvedPowerPlan, AdapterError> {
        let count = spec.count.min(MAX_POWER_COUNT);
        let (wind_allowed, avg_wind, min_wind, max_wind, wind_reason) =
            evaluate_wind_policy(&spec.wind, spec.min_wind_average)?;

        let solar = spec.solar_definition.as_deref().and_then(|name| {
            builder
                .build_options
                .contains(name)
                .then(|| {
                    self.catalog
                        .get_by_name(name)
                        .map(|(_, d)| (name.to_string(), d.clone()))
                })
                .flatten()
        });
        let wind = spec.wind_definition.as_deref().and_then(|name| {
            builder
                .build_options
                .contains(name)
                .then(|| {
                    self.catalog
                        .get_by_name(name)
                        .filter(|(_, d)| d.strategic.wind_generator > 0.0)
                        .map(|(_, d)| (name.to_string(), d.clone()))
                })
                .flatten()
        });

        if count == 0 {
            return Ok(ResolvedPowerPlan {
                decision: PowerMixDecision {
                    mode: PowerPolicyMode::Unavailable,
                    wind_allowed,
                    expected_wind_min: min_wind,
                    expected_wind_max: max_wind,
                    expected_wind_average: avg_wind,
                    planned_units: Vec::new(),
                    firm_energy_per_sec: 0.0,
                    expected_wind_energy_min: 0.0,
                    expected_wind_energy_avg: 0.0,
                    expected_wind_energy_max: 0.0,
                    rationale: "zero power generators requested".into(),
                },
                units: Vec::new(),
            });
        }

        let mut units = Vec::with_capacity(count);
        let (mode, rationale) = if wind_allowed {
            match (&wind, &solar) {
                (Some(w), Some(s)) if count >= 2 => {
                    // Always preserve a firm solar floor alongside wind variance.
                    units.push(s.clone());
                    for _ in 1..count {
                        units.push(w.clone());
                    }
                    (
                        PowerPolicyMode::WindWithSolarFloor,
                        format!(
                            "{wind_reason} Pairing 1 {} firm solar floor with {} {} wind unit(s); wind output varies across [{min_wind:.1}, {max_wind:.1}].",
                            s.0,
                            count - 1,
                            w.0
                        ),
                    )
                }
                (Some(w), _) => {
                    for _ in 0..count {
                        units.push(w.clone());
                    }
                    (
                        PowerPolicyMode::WindOnly,
                        format!(
                            "{wind_reason} Using {} {} unit(s); no solar floor available so energy varies across wind [{min_wind:.1}, {max_wind:.1}].",
                            count, w.0
                        ),
                    )
                }
                (None, Some(s)) => {
                    for _ in 0..count {
                        units.push(s.clone());
                    }
                    (
                        PowerPolicyMode::FirmSolarFloor,
                        format!(
                            "{wind_reason} No buildable wind turbine supplied; falling back to firm solar {}.",
                            s.0
                        ),
                    )
                }
                (None, None) => {
                    return Ok(ResolvedPowerPlan {
                        decision: PowerMixDecision {
                            mode: PowerPolicyMode::Unavailable,
                            wind_allowed,
                            expected_wind_min: min_wind,
                            expected_wind_max: max_wind,
                            expected_wind_average: avg_wind,
                            planned_units: Vec::new(),
                            firm_energy_per_sec: 0.0,
                            expected_wind_energy_min: 0.0,
                            expected_wind_energy_avg: 0.0,
                            expected_wind_energy_max: 0.0,
                            rationale:
                                "builder cannot construct any configured solar or wind generator"
                                    .into(),
                        },
                        units: Vec::new(),
                    });
                }
            }
        } else if let Some(s) = solar {
            for _ in 0..count {
                units.push(s.clone());
            }
            (
                PowerPolicyMode::FirmSolarFloor,
                format!(
                    "{wind_reason} Refusing wind generation and using {} firm {} solar unit(s).",
                    count, s.0
                ),
            )
        } else {
            return Ok(ResolvedPowerPlan {
                decision: PowerMixDecision {
                    mode: PowerPolicyMode::Unavailable,
                    wind_allowed: false,
                    expected_wind_min: min_wind,
                    expected_wind_max: max_wind,
                    expected_wind_average: avg_wind,
                    planned_units: Vec::new(),
                    firm_energy_per_sec: 0.0,
                    expected_wind_energy_min: 0.0,
                    expected_wind_energy_avg: 0.0,
                    expected_wind_energy_max: 0.0,
                    rationale: format!(
                        "{wind_reason} Wind disallowed and no firm solar fallback is available."
                    ),
                },
                units: Vec::new(),
            });
        };

        let firm_energy_per_sec: f32 = units
            .iter()
            .map(|(_, d)| d.strategic.energy_make.max(0.0))
            .sum();
        let wind_cap: f32 = units
            .iter()
            .map(|(_, d)| d.strategic.wind_generator.max(0.0))
            .sum();
        let (min_ratio, avg_ratio, max_ratio) = wind_ratios(min_wind, avg_wind, max_wind);

        Ok(ResolvedPowerPlan {
            decision: PowerMixDecision {
                mode,
                wind_allowed,
                expected_wind_min: min_wind,
                expected_wind_max: max_wind,
                expected_wind_average: avg_wind,
                planned_units: units.iter().map(|(n, _)| n.clone()).collect(),
                firm_energy_per_sec,
                expected_wind_energy_min: wind_cap * min_ratio,
                expected_wind_energy_avg: wind_cap * avg_ratio,
                expected_wind_energy_max: wind_cap * max_ratio,
                rationale,
            },
            units,
        })
    }

    fn resolve_mex_anchor(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        base_boxes: &[KnownBox],
        base_grid: &OccupancyGrid,
    ) -> Result<
        (
            Option<(String, UnitDef)>,
            Vec2,
            f32,
            Option<(RejectionReason, String)>,
        ),
        AdapterError,
    > {
        let Some(mex_name) = request.mex_definition.as_deref() else {
            let anchor = request
                .target_metal_node
                .or(request.choke_focus)
                .map_or(builder.start, |p| Vec2::new(p.x, p.z));
            return Ok((None, anchor, 0.0, None));
        };

        if !builder.build_options.contains(mex_name) {
            return Ok((
                None,
                builder.start,
                0.0,
                Some((
                    RejectionReason::BuilderCannotBuildUnit,
                    format!("builder cannot construct metal extractor '{mex_name}'"),
                )),
            ));
        }
        let Some((_, mex_def)) = self.catalog.get_by_name(mex_name) else {
            return Ok((
                None,
                builder.start,
                0.0,
                Some((
                    RejectionReason::MissingUnitDefinition,
                    format!("metal extractor definition '{mex_name}' is not in catalog"),
                )),
            ));
        };
        if !mex_def.strategic.is_building || mex_def.strategic.extracts_metal <= 0.0 {
            return Ok((
                None,
                builder.start,
                0.0,
                Some((
                    RejectionReason::MissingUnitDefinition,
                    format!("'{mex_name}' is not a valid metal extractor definition"),
                )),
            ));
        }

        let target = if let Some(pt) = request.target_metal_node {
            Vec2::new(pt.x, pt.z)
        } else if let Some(nearest) = self.map.metal_nodes.iter().min_by(|a, b| {
            Vec2::new(a.x, a.z)
                .distance(builder.start)
                .total_cmp(&Vec2::new(b.x, b.z).distance(builder.start))
        }) {
            Vec2::new(nearest.x, nearest.z)
        } else {
            return Ok((
                None,
                builder.start,
                0.0,
                Some((
                    RejectionReason::NoLegalPlacementSite,
                    "map exposes no metal node for extractor placement".into(),
                )),
            ));
        };

        let snapped = snap_position(target, mex_def.strategic.footprint, NativeFacing::South);
        let yield_val =
            self.map
                .metal_yield_at(snapped.x, snapped.z, mex_def.strategic.extract_range);

        // Quick accessibility check for the target area so plateau/choke blocks fail explicitly.
        let route_grid = self.build_route_grid(base_boxes, &builder.terrain, builder.radius)?;
        let mut router = GridRouter::new();
        let reach = builder.reach_base + footprint_half_extent(mex_def);
        if self
            .measure_approach(
                &mut router,
                base_grid,
                &route_grid,
                builder,
                builder.start,
                snapped,
                reach,
                self.placed_box(mex_def, snapped, BuildFacing::South),
            )
            .is_none()
        {
            return Ok((
                None,
                snapped,
                yield_val,
                Some((
                    RejectionReason::InaccessibleByBuilder,
                    format!(
                        "metal node near ({:.0}, {:.0}) is unreachable by builder movement class '{}'",
                        snapped.x, snapped.z, builder.movement_class
                    ),
                )),
            ));
        }

        // Check factory egress reservations before general placement validation so
        // exit-apron blocks surface explicitly as FactoryEgressBlocked rather than NoLegalPlacementSite.
        let proposed = ProposedFootprint {
            definition: mex_name.to_string(),
            position: Point2::new(snapped.x, snapped.z),
            facing: BuildFacing::South,
        };
        let egress = self
            .siting
            .factory_egress_check(snapshot, &proposed, &request.reserved)?;
        if !egress.allowed {
            return Ok((
                None,
                snapped,
                yield_val,
                Some((
                    RejectionReason::FactoryEgressBlocked,
                    format!(
                        "metal extractor at ({:.0}, {:.0}) blocks factory egress: {}",
                        snapped.x, snapped.z, egress.reason
                    ),
                )),
            ));
        }
        let req = PlacementRequest::from_unit_def(
            OccupantId(u64::MAX),
            mex_def,
            snapped,
            NativeFacing::South,
        );
        if validate_placement(
            &self.map,
            base_grid,
            &req,
            CellLayers::building(mex_def.movement.collision_height()),
        )
        .is_err()
        {
            return Ok((
                None,
                snapped,
                yield_val,
                Some((
                    RejectionReason::NoLegalPlacementSite,
                    format!(
                        "target metal site near ({:.0}, {:.0}) fails terrain/occupancy placement validation",
                        snapped.x, snapped.z
                    ),
                )),
            ));
        }

        Ok((
            Some((mex_name.to_string(), mex_def.clone())),
            snapped,
            yield_val,
            None,
        ))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Cluster construction sequences existing map constraints, builder reachability, and egress reservations."
    )]
    fn plan_economy_cluster(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        base_boxes: &[KnownBox],
        anchor: Vec2,
        mex: Option<&(String, UnitDef)>,
        mex_yield: f32,
        power_units: &[(String, UnitDef)],
    ) -> Result<Vec<PlacedStep>, (RejectionReason, String)> {
        let mut boxes = base_boxes.to_vec();
        let mut steps = Vec::new();
        let mut current_pos = builder.start;
        let mut reserved = request.reserved.clone();
        let mut router = GridRouter::new();

        if let Some((mex_name, mex_def)) = mex {
            let grid = self
                .build_grid(&boxes)
                .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;
            let route_grid = self
                .build_route_grid(&boxes, &builder.terrain, builder.radius)
                .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;
            let reach = builder.reach_base + footprint_half_extent(mex_def);
            let footprint = self.placed_box(mex_def, anchor, BuildFacing::South);
            let approach = self
                .measure_approach(
                    &mut router,
                    &grid,
                    &route_grid,
                    builder,
                    current_pos,
                    anchor,
                    reach,
                    footprint,
                )
                .ok_or_else(|| {
                    (
                        RejectionReason::InaccessibleByBuilder,
                        format!(
                            "builder cannot reach MEX site ({:.0}, {:.0})",
                            anchor.x, anchor.z
                        ),
                    )
                })?;
            let proposed = ProposedFootprint {
                definition: mex_name.clone(),
                position: Point2::new(anchor.x, anchor.z),
                facing: BuildFacing::South,
            };
            let egress = self
                .siting
                .factory_egress_check(snapshot, &proposed, &reserved)
                .map_err(|e| (RejectionReason::FactoryEgressBlocked, e.to_string()))?;
            if !egress.allowed {
                return Err((
                    RejectionReason::FactoryEgressBlocked,
                    format!("MEX blocks factory egress: {}", egress.reason),
                ));
            }
            boxes.push(footprint);
            reserved.push(proposed);
            current_pos = approach.endpoint();
            steps.push(PlacedStep {
                role: StepRole::MetalExtractor,
                definition: mex_name.clone(),
                def: mex_def.clone(),
                position: anchor,
                facing: BuildFacing::South,
                approach,
                build_seconds: mex_def.strategic.build_time / builder.build_speed,
                egress_allowed: egress.allowed,
                egress_corridors: egress.corridors.len(),
                covered_outpost_assets: 0,
                target_metal_yield: mex_yield,
            });
        }

        let retreat = direction(
            Vec2::new(request.enemy_prior.x, request.enemy_prior.z),
            anchor,
        );
        for (idx, (power_name, power_def)) in power_units.iter().enumerate() {
            let mut router = GridRouter::new();
            let grid = self
                .build_grid(&boxes)
                .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;
            let route_grid = self
                .build_route_grid(&boxes, &builder.terrain, builder.radius)
                .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;
            let candidate = self.find_power_site(
                snapshot,
                request,
                builder,
                &mut router,
                &grid,
                &route_grid,
                &steps,
                &reserved,
                anchor,
                retreat,
                current_pos,
                power_name,
                power_def,
                idx,
            )?;
            boxes.push(self.placed_box(power_def, candidate.position, candidate.facing));
            reserved.push(ProposedFootprint {
                definition: power_name.clone(),
                position: Point2::new(candidate.position.x, candidate.position.z),
                facing: candidate.facing,
            });
            current_pos = candidate.approach.endpoint();
            steps.push(candidate);
        }

        Ok(steps)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Power siting searches deterministic rings with placement, explosion-spacing, egress, and route checks."
    )]
    fn find_power_site(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        router: &mut GridRouter,
        grid: &OccupancyGrid,
        route_grid: &OccupancyGrid,
        prior_steps: &[PlacedStep],
        reserved: &[ProposedFootprint],
        anchor: Vec2,
        retreat: Vec2,
        builder_pos: Vec2,
        definition: &str,
        def: &UnitDef,
        slot_index: usize,
    ) -> Result<PlacedStep, (RejectionReason, String)> {
        let base_angle = retreat.z.atan2(retreat.x);
        let max_radius = request.cluster_radius.max(80.0);
        let mut rings = vec![64.0, 96.0, 128.0, 160.0, max_radius];
        rings.sort_by(|a, b| a.total_cmp(b));
        rings.dedup();

        let mut egress_blocked = 0usize;
        let mut unreachable = 0usize;
        let reach = builder.reach_base + footprint_half_extent(def);
        let mut best_blast_fallback: Option<PlacedStep> = None;

        for ring in rings {
            for step in 0..16 {
                let offset = if step % 2 == 0 {
                    (step / 2) as f32 * 0.35
                } else {
                    -((step / 2 + 1) as f32) * 0.35
                };
                let angle = base_angle + offset + (slot_index as f32 * 0.25);
                let probe = anchor + Vec2::new(angle.cos(), angle.sin()) * ring;
                if !self.map.contains(probe.x, probe.z) {
                    continue;
                }
                let facing = facing_from_direction(
                    Vec2::new(request.enemy_prior.x, request.enemy_prior.z) - probe,
                );
                let snapped = snap_position(probe, def.strategic.footprint, native(facing));
                if !self.map.contains(snapped.x, snapped.z) {
                    continue;
                }
                let req = PlacementRequest::from_unit_def(
                    OccupantId(u64::MAX),
                    def,
                    snapped,
                    native(facing),
                );
                if validate_placement(
                    &self.map,
                    grid,
                    &req,
                    CellLayers::building(def.movement.collision_height()),
                )
                .is_err()
                {
                    continue;
                }
                let proposed = ProposedFootprint {
                    definition: definition.to_string(),
                    position: Point2::new(snapped.x, snapped.z),
                    facing,
                };
                let egress = match self
                    .siting
                    .factory_egress_check(snapshot, &proposed, reserved)
                {
                    Ok(check) => check,
                    Err(_) => continue,
                };
                if !egress.allowed {
                    egress_blocked += 1;
                    continue;
                }
                let Some(approach) = self.measure_approach(
                    router,
                    grid,
                    route_grid,
                    builder,
                    builder_pos,
                    snapped,
                    reach,
                    self.placed_box(def, snapped, facing),
                ) else {
                    unreachable += 1;
                    continue;
                };

                let candidate = PlacedStep {
                    role: StepRole::Power,
                    definition: definition.to_string(),
                    def: def.clone(),
                    position: snapped,
                    facing,
                    approach,
                    build_seconds: def.strategic.build_time / builder.build_speed,
                    egress_allowed: true,
                    egress_corridors: egress.corridors.len(),
                    covered_outpost_assets: 0,
                    target_metal_yield: 0.0,
                };

                if !creates_chain_blast(prior_steps, &candidate, request.min_explosion_gap.max(0.0))
                {
                    return Ok(candidate);
                }
                if best_blast_fallback.is_none() {
                    best_blast_fallback = Some(candidate);
                }
            }
        }

        if let Some(fallback) = best_blast_fallback {
            return Ok(fallback);
        }

        if egress_blocked > 0 && unreachable == 0 {
            Err((
                RejectionReason::FactoryEgressBlocked,
                format!(
                    "all candidate power placements for '{definition}' near ({:.0}, {:.0}) conflict with factory egress corridors",
                    anchor.x, anchor.z
                ),
            ))
        } else if unreachable > 0 {
            Err((
                RejectionReason::InaccessibleByBuilder,
                format!(
                    "power sites around ({:.0}, {:.0}) are unreachable by builder movement class '{}'",
                    anchor.x, anchor.z, builder.movement_class
                ),
            ))
        } else {
            Err((
                RejectionReason::NoLegalPlacementSite,
                format!(
                    "no legal placement site found for '{definition}' within cluster radius {:.0}",
                    max_radius
                ),
            ))
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Assembles full cluster + single turret layout with coverage, egress, spacing, and economy summaries."
    )]
    fn plan_clustered_single_defense(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        base_boxes: &[KnownBox],
        cluster_steps: &[PlacedStep],
        power_decision: &PowerMixDecision,
        turret_name: &str,
        focus: Vec2,
    ) -> Result<LayoutAlternative, (RejectionReason, String)> {
        let turret_def = self.validate_defense_unit(builder, turret_name)?;
        let mut boxes = base_boxes.to_vec();
        let mut reserved = request.reserved.clone();
        for s in cluster_steps {
            boxes.push(self.placed_box(&s.def, s.position, s.facing));
            reserved.push(ProposedFootprint {
                definition: s.definition.clone(),
                position: Point2::new(s.position.x, s.position.z),
                facing: s.facing,
            });
        }
        let candidates = self.gather_defense_steps(
            snapshot,
            request,
            builder,
            &boxes,
            &reserved,
            cluster_steps,
            turret_name,
            &turret_def,
            focus,
            cluster_last_pos(builder.start, cluster_steps),
        )?;

        let chosen = candidates
            .into_iter()
            .filter(|(step, _)| step.covered_outpost_assets > 0)
            .max_by(|(a, a_cov), (b, b_cov)| {
                a.covered_outpost_assets
                    .cmp(&b.covered_outpost_assets)
                    .then_with(|| a_cov.covers_avenue.cmp(&b_cov.covers_avenue))
                    .then_with(|| b.approach.travel_seconds.total_cmp(&a.approach.travel_seconds))
            })
            .ok_or_else(|| {
                (
                    RejectionReason::ExposedBoundaryNoSafeSite,
                    format!(
                        "no legal '{turret_name}' site covers the outpost cluster near ({:.0}, {:.0}) without violating map boundary or line of sight",
                        focus.x, focus.z
                    ),
                )
            })?;

        let covers_all = chosen.1.covers_all_outpost_assets;
        let mut all_steps = cluster_steps.to_vec();
        all_steps.push(chosen.0);
        Ok(self.finalize_alternative(
            LayoutAlternativeKind::ClusteredSingleDefense,
            all_steps,
            vec![chosen.1],
            power_decision,
            request.min_explosion_gap,
            format!(
                "Compact cluster protected by 1 {} covering {} outpost asset(s); lower upfront metal cost and shorter builder walk at higher single-point-of-failure risk.",
                turret_name,
                covers_all
            ),
        ))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Assembles dual-turret cluster layout enforcing spatial separation and overlapping defense coverage."
    )]
    fn plan_clustered_dual_defense(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        base_boxes: &[KnownBox],
        cluster_steps: &[PlacedStep],
        power_decision: &PowerMixDecision,
        turret_name: &str,
        focus: Vec2,
    ) -> Result<LayoutAlternative, (RejectionReason, String)> {
        let turret_def = self.validate_defense_unit(builder, turret_name)?;
        let mut boxes = base_boxes.to_vec();
        let mut reserved = request.reserved.clone();
        for s in cluster_steps {
            boxes.push(self.placed_box(&s.def, s.position, s.facing));
            reserved.push(ProposedFootprint {
                definition: s.definition.clone(),
                position: Point2::new(s.position.x, s.position.z),
                facing: s.facing,
            });
        }
        let first_pool = self.gather_defense_steps(
            snapshot,
            request,
            builder,
            &boxes,
            &reserved,
            cluster_steps,
            turret_name,
            &turret_def,
            focus,
            cluster_last_pos(builder.start, cluster_steps),
        )?;

        let blast_sep = turret_def
            .strategic
            .death_explosion
            .as_ref()
            .filter(|e| e.damage > 0.0)
            .map_or(0.0, |e| e.radius * 2.0 + request.min_explosion_gap.max(0.0));
        let min_sep = DUAL_TURRET_MIN_SEPARATION.max(blast_sep);

        let mut best_pair: Option<(
            PlacedStep,
            WeaponCoverageSummary,
            PlacedStep,
            WeaponCoverageSummary,
            usize,
        )> = None;
        for (first, first_cov) in first_pool.iter().take(12) {
            if first.covered_outpost_assets == 0 {
                continue;
            }
            let mut boxes2 = boxes.clone();
            boxes2.push(self.placed_box(&first.def, first.position, first.facing));
            let mut reserved2 = reserved.clone();
            reserved2.push(ProposedFootprint {
                definition: first.definition.clone(),
                position: Point2::new(first.position.x, first.position.z),
                facing: first.facing,
            });

            let Ok(second_pool) = self.gather_defense_steps(
                snapshot,
                request,
                builder,
                &boxes2,
                &reserved2,
                cluster_steps,
                turret_name,
                &turret_def,
                focus,
                first.approach.endpoint(),
            ) else {
                continue;
            };

            for (second, second_cov) in second_pool {
                if second.covered_outpost_assets == 0 {
                    continue;
                }
                if first.position.distance(second.position) < min_sep {
                    continue;
                }
                if angle_between(first.position - focus, second.position - focus)
                    < DUAL_TURRET_MIN_ANGLE_RAD
                {
                    continue;
                }
                let union_assets = count_union_covered(
                    &self.map,
                    &builder.terrain,
                    &boxes2,
                    &turret_def,
                    first,
                    &second,
                    cluster_steps,
                );
                let score = (
                    union_assets,
                    first_cov.covers_avenue as usize + second_cov.covers_avenue as usize,
                );
                let replace = match &best_pair {
                    None => true,
                    Some((bf, _, bs, _, best_u)) => {
                        score.0 > *best_u
                            || (score.0 == *best_u
                                && (bf.approach.travel_seconds + bs.approach.travel_seconds)
                                    > (first.approach.travel_seconds
                                        + second.approach.travel_seconds))
                    }
                };
                if replace {
                    best_pair = Some((
                        first.clone(),
                        first_cov.clone(),
                        second,
                        second_cov,
                        union_assets,
                    ));
                }
            }
        }

        let (first, first_cov, second, second_cov, union_assets) = best_pair.ok_or_else(|| {
            (
                RejectionReason::DualDefenseSeparationFailed,
                format!(
                    "could not place two spatially separated '{turret_name}' turrets (>= {min_sep:.0} elmos apart) covering the outpost cluster"
                ),
            )
        })?;

        let mut all_steps = cluster_steps.to_vec();
        all_steps.push(first);
        all_steps.push(second);
        Ok(self.finalize_alternative(
            LayoutAlternativeKind::ClusteredDualDefense,
            all_steps,
            vec![first_cov, second_cov],
            power_decision,
            request.min_explosion_gap,
            format!(
                "Dual-{} flank layout (>= {min_sep:.0} elmos apart) jointly covers {}/{} cluster structures and cross-fires enemy approach; higher metal/build cost in exchange for AoE resilience.",
                turret_name,
                union_assets,
                cluster_steps.len()
            ),
        ))
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Places cluster plus elevated choke primary battery using DefenseSiting and weapon envelope checks."
    )]
    fn plan_choke_primary_battery(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        base_boxes: &[KnownBox],
        cluster_steps: &[PlacedStep],
        power_decision: &PowerMixDecision,
        battery_name: &str,
    ) -> Result<LayoutAlternative, (RejectionReason, String)> {
        let Some(choke_pt) = request.choke_focus else {
            return Err((
                RejectionReason::MissingChokeFocus,
                "primary choke battery requires an explicit choke_focus coordinate".into(),
            ));
        };
        let battery_def = self.validate_defense_unit(builder, battery_name)?;
        let choke = Vec2::new(choke_pt.x, choke_pt.z);

        let mut boxes = base_boxes.to_vec();
        let mut reserved = request.reserved.clone();
        for s in cluster_steps {
            boxes.push(self.placed_box(&s.def, s.position, s.facing));
            reserved.push(ProposedFootprint {
                definition: s.definition.clone(),
                position: Point2::new(s.position.x, s.position.z),
                facing: s.facing,
            });
        }

        let candidates = self.gather_defense_steps(
            snapshot,
            request,
            builder,
            &boxes,
            &reserved,
            cluster_steps,
            battery_name,
            &battery_def,
            choke,
            cluster_last_pos(builder.start, cluster_steps),
        )?;

        let chosen = candidates
            .into_iter()
            .filter(|(step, cov)| {
                let target_ok = cov.covers_avenue || step.covered_outpost_assets > 0;
                target_ok && step.position.distance(choke) <= 260.0
            })
            .max_by(|(a, a_cov), (b, b_cov)| {
                a_cov
                    .height_delta
                    .total_cmp(&b_cov.height_delta)
                    .then_with(|| a_cov.covers_avenue.cmp(&b_cov.covers_avenue))
                    .then_with(|| a.covered_outpost_assets.cmp(&b.covered_outpost_assets))
                    .then_with(|| b.approach.travel_seconds.total_cmp(&a.approach.travel_seconds))
            })
            .ok_or_else(|| {
                (
                    RejectionReason::NoWeaponCoverage,
                    format!(
                        "no reachable, egress-safe site for primary battery '{battery_name}' holds line of sight over choke ({:.0}, {:.0})",
                        choke.x, choke.z
                    ),
                )
            })?;

        let mut all_steps = cluster_steps.to_vec();
        all_steps.push(chosen.0);
        let note = match chosen.1.ballistic_certification {
            BallisticCertification::GravityArcUnqualified => {
                "Primary choke battery has ballistic gravity arc; line-of-sight clearance does not certify full projectile arc."
            }
            BallisticCertification::LineOfSightVerified => {
                "Primary choke battery holds verified 3D line of sight over choke approach."
            }
        };
        Ok(self.finalize_alternative(
            LayoutAlternativeKind::ChokePrimaryBattery,
            all_steps,
            vec![chosen.1.clone()],
            power_decision,
            request.min_explosion_gap,
            format!(
                "Forward {battery_name} anchored near choke ({:.0}, {:.0}) with elevation delta {:+.1} and reach {:.0} elmos. {note}",
                choke.x,
                choke.z,
                chosen.1.height_delta,
                chosen.1.height_adjusted_reach
            ),
        ))
    }

    fn validate_defense_unit(
        &self,
        builder: &BuilderContext,
        definition: &str,
    ) -> Result<UnitDef, (RejectionReason, String)> {
        if !builder.build_options.contains(definition) {
            return Err((
                RejectionReason::BuilderCannotBuildUnit,
                format!("builder cannot construct static defense '{definition}'"),
            ));
        }
        let Some((_, def)) = self.catalog.get_by_name(definition) else {
            return Err((
                RejectionReason::MissingUnitDefinition,
                format!("defense '{definition}' is missing from catalog"),
            ));
        };
        if !def.strategic.is_building || primary_weapon(def).is_none() {
            return Err((
                RejectionReason::MissingUnitDefinition,
                format!("'{definition}' has no automatic static weapon"),
            ));
        }
        Ok(def.clone())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Combines DefenseSiting seeds with cumulative grid validation, egress reservations, builder travel, and weapon envelope diagnostics."
    )]
    fn gather_defense_steps(
        &self,
        snapshot: &ActorSnapshot,
        request: &OutpostLayoutRequest,
        builder: &BuilderContext,
        boxes: &[KnownBox],
        reserved: &[ProposedFootprint],
        cluster_steps: &[PlacedStep],
        defense_name: &str,
        defense_def: &UnitDef,
        focus: Vec2,
        builder_from: Vec2,
    ) -> Result<Vec<(PlacedStep, WeaponCoverageSummary)>, (RejectionReason, String)> {
        let grid = self
            .build_grid(boxes)
            .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;
        let route_grid = self
            .build_route_grid(boxes, &builder.terrain, builder.radius)
            .map_err(|e| (RejectionReason::NoLegalPlacementSite, e.to_string()))?;

        // Reuse DefenseSiting candidates_near when builder has public route, then supplement
        // with deterministic local probes around focus on the cumulative cluster occupancy grid.
        let mut seeds: Vec<(Vec2, BuildFacing)> = Vec::new();
        if let Ok(siting_candidates) = self.siting.candidates_near(
            snapshot,
            request.builder,
            defense_name,
            request.enemy_prior,
            Point2::new(focus.x, focus.z),
        ) {
            for c in siting_candidates {
                seeds.push((Vec2::new(c.position.x, c.position.z), c.facing));
            }
        }

        let weapon = primary_weapon(defense_def).ok_or_else(|| {
            (
                RejectionReason::MissingUnitDefinition,
                format!("'{defense_name}' has no primary weapon"),
            )
        })?;
        let prior = Vec2::new(request.enemy_prior.x, request.enemy_prior.z);
        for ring in [72.0, 120.0, 168.0, 224.0] {
            for idx in 0..12 {
                let angle = idx as f32 * (std::f32::consts::TAU / 12.0);
                let probe = focus + Vec2::new(angle.cos(), angle.sin()) * ring;
                if self.map.contains(probe.x, probe.z) {
                    seeds.push((probe, facing_for_weapon(probe, prior, weapon)));
                }
            }
        }

        let mut seen = BTreeSet::new();
        let mut router = GridRouter::new();
        let mut results = Vec::new();
        let mut saw_egress_block = false;
        let mut saw_unreachable = false;
        let reach = builder.reach_base + footprint_half_extent(defense_def);
        let avenue_probe = if let Some(choke) = request.choke_focus {
            Vec2::new(choke.x, choke.z)
        } else {
            focus + direction(focus, prior) * weapon.range.min(180.0)
        };

        for (raw_pos, face) in seeds {
            let snapped = snap_position(raw_pos, defense_def.strategic.footprint, native(face));
            if !self.map.contains(snapped.x, snapped.z) {
                continue;
            }
            if !seen.insert((snapped.x as i32, snapped.z as i32, native(face).to_u8())) {
                continue;
            }
            // Refuse exposed cliff/edge sites hugging map border outside safe build margin when no cover exists.
            if snapped.x < BOUNDARY_CLEARANCE_MIN * 0.25
                || snapped.z < BOUNDARY_CLEARANCE_MIN * 0.25
                || snapped.x > self.map.width - BOUNDARY_CLEARANCE_MIN * 0.25
                || snapped.z > self.map.depth - BOUNDARY_CLEARANCE_MIN * 0.25
            {
                continue;
            }

            let proposed = ProposedFootprint {
                definition: defense_name.to_string(),
                position: Point2::new(snapped.x, snapped.z),
                facing: face,
            };
            let egress = match self
                .siting
                .factory_egress_check(snapshot, &proposed, reserved)
            {
                Ok(check) => check,
                Err(_) => continue,
            };
            if !egress.allowed {
                saw_egress_block = true;
                continue;
            }

            let req = PlacementRequest::from_unit_def(
                OccupantId(u64::MAX),
                defense_def,
                snapped,
                native(face),
            );
            if validate_placement(
                &self.map,
                &grid,
                &req,
                CellLayers::building(defense_def.movement.collision_height()),
            )
            .is_err()
            {
                continue;
            }

            let Some(approach) = self.measure_approach(
                &mut router,
                &grid,
                &route_grid,
                builder,
                builder_from,
                snapped,
                reach,
                self.placed_box(defense_def, snapped, face),
            ) else {
                saw_unreachable = true;
                continue;
            };

            let covered_count = cluster_steps
                .iter()
                .filter(|asset| {
                    covers_target(
                        &self.map,
                        &builder.terrain,
                        boxes,
                        defense_def,
                        snapped,
                        face,
                        asset.position,
                    )
                })
                .count();
            let covers_avenue = self.map.contains(avenue_probe.x, avenue_probe.z)
                && covers_target(
                    &self.map,
                    &builder.terrain,
                    boxes,
                    defense_def,
                    snapped,
                    face,
                    avenue_probe,
                );

            let source_height = self.map.ground_height(snapped.x, snapped.z)
                + weapon
                    .firing_origin
                    .map_or_else(|| defense_def.movement.collision_mid_y(), |o| o[1]);
            let target_height = self.map.ground_height(avenue_probe.x, avenue_probe.z);
            let reach_at_target =
                horizontal_reach(weapon, source_height, target_height, TargetKind::Position);
            let ballistic = if weapon.weapon_type.eq_ignore_ascii_case("Cannon")
                && weapon.projectile_gravity > 0.0
                && !weapon.hitscan
            {
                BallisticCertification::GravityArcUnqualified
            } else {
                BallisticCertification::LineOfSightVerified
            };

            let summary = WeaponCoverageSummary {
                definition: defense_name.to_string(),
                weapon_type: weapon.weapon_type.clone(),
                source_height,
                target_height,
                height_delta: source_height - target_height,
                nominal_range: weapon.range,
                height_adjusted_reach: reach_at_target,
                covers_all_outpost_assets: covered_count == cluster_steps.len() && !cluster_steps.is_empty(),
                covers_avenue,
                ballistic_certification: ballistic,
                note: match ballistic {
                    BallisticCertification::GravityArcUnqualified => {
                        "Gravity-arc Cannon reach computed via range envelope; ballistic arc remains unqualified across terrain elevation.".into()
                    }
                    BallisticCertification::LineOfSightVerified => {
                        "3D straight-line sight and yaw/angle envelope verified over public terrain and known static boxes.".into()
                    }
                },
            };

            let step = PlacedStep {
                role: StepRole::Defense,
                definition: defense_name.to_string(),
                def: defense_def.clone(),
                position: snapped,
                facing: face,
                approach,
                build_seconds: defense_def.strategic.build_time / builder.build_speed,
                egress_allowed: true,
                egress_corridors: egress.corridors.len(),
                covered_outpost_assets: covered_count,
                target_metal_yield: 0.0,
            };
            results.push((step, summary));
        }

        if results.is_empty() {
            if saw_egress_block && !saw_unreachable {
                return Err((
                    RejectionReason::FactoryEgressBlocked,
                    format!(
                        "candidate sites for '{defense_name}' near ({:.0}, {:.0}) are blocked by factory egress corridors",
                        focus.x, focus.z
                    ),
                ));
            }
            if saw_unreachable {
                return Err((
                    RejectionReason::InaccessibleByBuilder,
                    format!(
                        "candidate sites for '{defense_name}' near ({:.0}, {:.0}) are unreachable by builder '{}'",
                        focus.x, focus.z, builder.movement_class
                    ),
                ));
            }
            return Err((
                RejectionReason::NoLegalPlacementSite,
                format!(
                    "no legal build site found for '{defense_name}' near ({:.0}, {:.0})",
                    focus.x, focus.z
                ),
            ));
        }

        Ok(results)
    }

    fn finalize_alternative(
        &self,
        kind: LayoutAlternativeKind,
        steps: Vec<PlacedStep>,
        weapon_coverage: Vec<WeaponCoverageSummary>,
        power_decision: &PowerMixDecision,
        min_explosion_gap: f32,
        summary: String,
    ) -> LayoutAlternative {
        let spacing = compute_spacing_risk(&steps, min_explosion_gap.max(0.0));
        let resources = compute_resource_summary(&steps, power_decision);
        let egress_corridors_checked = steps.iter().map(|s| s.egress_corridors).max().unwrap_or(0);
        let public_steps = steps
            .into_iter()
            .enumerate()
            .map(|(step_index, s)| LayoutPlacementStep {
                step_index,
                role: s.role,
                definition: s.definition,
                position: Point2::new(s.position.x, s.position.z),
                facing: s.facing,
                builder_route: s
                    .approach
                    .waypoints
                    .into_iter()
                    .map(|p| Point2::new(p.x, p.z))
                    .collect(),
                travel_seconds: s.approach.travel_seconds,
                build_seconds: s.build_seconds,
                egress_allowed: s.egress_allowed,
                covered_outpost_assets: s.covered_outpost_assets,
            })
            .collect();

        LayoutAlternative {
            kind,
            steps: public_steps,
            weapon_coverage,
            spacing,
            resources,
            egress_corridors_checked,
            summary,
        }
    }

    fn initial_boxes(
        &self,
        snapshot: &ActorSnapshot,
        reserved: &[ProposedFootprint],
    ) -> Vec<KnownBox> {
        let mut boxes = Vec::new();
        for feature in &self.map.static_blockers {
            boxes.push(KnownBox {
                min: Vec2::new(feature.min_x, feature.min_z),
                max: Vec2::new(feature.max_x, feature.max_z),
                top: feature.y + feature.fire_height,
                movement: feature.blocks_movement,
                fire: feature.blocks_fire,
                reservation: feature.blocks_movement,
            });
        }
        for unit in &snapshot.units {
            if unit.health > 0.0
                && let Some((_, d)) = self.catalog.get_by_name(&unit.definition)
                && d.strategic.is_building
            {
                boxes.push(self.definition_box(
                    d,
                    Vec2::new(unit.position.x, unit.position.z),
                    0.0,
                ));
                boxes.extend(self.exit_boxes(
                    d,
                    Vec2::new(unit.position.x, unit.position.z),
                    0.0,
                    None,
                ));
            }
        }
        for r in reserved {
            if let Some((_, d)) = self.catalog.get_by_name(&r.definition) {
                boxes.push(self.placed_box(d, Vec2::new(r.position.x, r.position.z), r.facing));
            }
        }
        boxes
    }

    fn placed_box(&self, d: &UnitDef, position: Vec2, facing: BuildFacing) -> KnownBox {
        let rot = native(facing).rotated_footprint(d.strategic.footprint);
        let hx = rot[0] as f32 * 8.0;
        let hz = rot[1] as f32 * 8.0;
        KnownBox {
            min: position - Vec2::new(hx, hz),
            max: position + Vec2::new(hx, hz),
            top: self.map.ground_height(position.x, position.z)
                + d.movement.collision_vertical_bounds(0.0).1,
            movement: true,
            fire: d.movement.blocks_fire,
            reservation: true,
        }
    }

    fn definition_box(&self, d: &UnitDef, position: Vec2, error: f32) -> KnownBox {
        let half = d.strategic.footprint.iter().copied().max().unwrap_or(1) as f32 * 8.0 + error;
        KnownBox {
            min: position - Vec2::new(half, half),
            max: position + Vec2::new(half, half),
            top: self.map.ground_height(position.x, position.z)
                + d.movement.collision_vertical_bounds(0.0).1,
            movement: true,
            fire: d.movement.blocks_fire,
            reservation: true,
        }
    }

    fn exit_boxes(
        &self,
        d: &UnitDef,
        position: Vec2,
        error: f32,
        known_facing: Option<NativeFacing>,
    ) -> Vec<KnownBox> {
        if !d.strategic.is_factory {
            return Vec::new();
        }
        let radius = d
            .strategic
            .build_options
            .iter()
            .filter_map(|name| self.catalog.get_by_name(name))
            .map(|(_, product)| product.movement.radius)
            .fold(0.0, f32::max);
        [
            NativeFacing::East,
            NativeFacing::South,
            NativeFacing::West,
            NativeFacing::North,
        ]
        .into_iter()
        .filter(|face| known_facing.is_none_or(|known| known == *face))
        .map(|face| {
            let geometry = factory_exit_geometry(
                position,
                d.strategic.footprint,
                face,
                d.strategic.build_constraints.yardmap.as_deref(),
                radius,
            );
            let margin = radius + error;
            KnownBox {
                min: Vec2::new(
                    geometry.pad.x.min(geometry.goal.x) - margin,
                    geometry.pad.z.min(geometry.goal.z) - margin,
                ),
                max: Vec2::new(
                    geometry.pad.x.max(geometry.goal.x) + margin,
                    geometry.pad.z.max(geometry.goal.z) + margin,
                ),
                top: 0.0,
                movement: false,
                fire: false,
                reservation: true,
            }
        })
        .collect()
    }

    fn build_grid(&self, boxes: &[KnownBox]) -> Result<OccupancyGrid, AdapterError> {
        let mut grid = OccupancyGrid::new(self.map.width, self.map.depth, CELL).map_err(err)?;
        for (index, b) in boxes.iter().enumerate() {
            let (left, top, right, bottom) = box_cells(*b, &grid);
            let layers = CellLayers {
                blocks_movement: b.movement,
                fire_height: b.fire.then_some(b.top),
                construction_reservation: b.reservation,
                factory_yard: false,
            };
            grid.add_occupant(
                OccupantId(index as u64 + 1),
                None,
                (top..bottom).flat_map(|z| (left..right).map(move |x| ((x, z), layers))),
            );
        }
        Ok(grid)
    }

    fn build_route_grid(
        &self,
        boxes: &[KnownBox],
        terrain: &Terrain,
        radius: f32,
    ) -> Result<OccupancyGrid, AdapterError> {
        let expanded: Vec<_> = boxes
            .iter()
            .map(|b| KnownBox {
                min: b.min - Vec2::new(radius, radius),
                max: b.max + Vec2::new(radius, radius),
                ..*b
            })
            .collect();
        let mut route_grid = self.build_grid(&expanded)?;
        let mut unsafe_cells = Vec::new();
        for row in 0..route_grid.rows() {
            for col in 0..route_grid.cols() {
                let center = Vec2::new((col as f32 + 0.5) * CELL, (row as f32 + 0.5) * CELL);
                if !terrain.is_passable_with_radius(
                    center,
                    radius + CELL * std::f32::consts::FRAC_1_SQRT_2,
                ) {
                    unsafe_cells.push(((col, row), CellLayers::MOVEMENT_ONLY));
                }
            }
        }
        route_grid.add_occupant(OccupantId(u64::MAX - 1), None, unsafe_cells);
        Ok(route_grid)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Builder approach needs terrain, occupancy, and the proposed footprint."
    )]
    fn measure_approach(
        &self,
        router: &mut GridRouter,
        grid: &OccupancyGrid,
        route_grid: &OccupancyGrid,
        builder: &BuilderContext,
        start: Vec2,
        site: Vec2,
        reach: f32,
        footprint: KnownBox,
    ) -> Option<BuilderApproach> {
        let clear = |point, radius| body_clear(&self.map, &builder.terrain, grid, point, radius);
        if !clear(start, builder.radius) {
            return None;
        }
        let (left, top, right, bottom) = box_cells(footprint, grid);
        let min = Vec2::new(left as f32 * CELL, top as f32 * CELL);
        let max = Vec2::new(right as f32 * CELL, bottom as f32 * CELL);
        let can_build = |point: Vec2| {
            let closest = Vec2::new(point.x.clamp(min.x, max.x), point.z.clamp(min.z, max.z));
            point.distance(site) <= reach && point.distance(closest) > builder.radius
        };
        if can_build(start) {
            return Some(BuilderApproach {
                waypoints: vec![start],
                travel_seconds: 0.0,
            });
        }

        let trace = |waypoints: &[Vec2]| {
            trace_builder_approach(
                start,
                waypoints,
                builder.radius,
                builder.speed,
                clear,
                can_build,
            )
        };
        let mut route_to = |goal| {
            let route = router.find_route(
                &self.map,
                route_grid,
                &RouteRequest::new(start, goal, &builder.movement_class)
                    .with_radius(builder.radius)
                    .with_budget(ROUTE_BUDGET),
            );
            if !matches!(
                route.status,
                RouteStatus::Complete | RouteStatus::Partial | RouteStatus::AlreadyAtGoal
            ) {
                return None;
            }
            trace(&route.waypoints)
        };
        if let Some(approach) = route_to(site) {
            return Some(approach);
        }

        // When the builder starts inside the future footprint or the center route
        // cannot approach the site, check a bounded set of explicit standoffs.
        let heading = direction(site, start);
        let angle = heading.z.atan2(heading.x);
        let mut nearest_standoff = None;
        for dist in [reach * 0.5, reach * 0.999] {
            for index in 0..8 {
                let a = angle + index as f32 * std::f32::consts::FRAC_PI_4;
                let candidate = site + Vec2::new(a.cos(), a.sin()) * dist;
                if !can_build(candidate) || !clear(candidate, builder.radius) {
                    continue;
                }
                if let Some(approach) = trace(&[candidate]) {
                    return Some(approach);
                }
                let distance = start.distance(candidate);
                if nearest_standoff.is_none_or(|(_, best)| distance < best) {
                    nearest_standoff = Some((candidate, distance));
                }
            }
        }
        nearest_standoff.and_then(|(candidate, _)| route_to(candidate))
    }
}

fn all_requested_kinds(request: &OutpostLayoutRequest) -> Vec<LayoutAlternativeKind> {
    let mut kinds = Vec::new();
    if request.light_turret_definition.is_some() {
        kinds.push(LayoutAlternativeKind::ClusteredSingleDefense);
        kinds.push(LayoutAlternativeKind::ClusteredDualDefense);
    }
    if request.primary_battery_definition.is_some() {
        kinds.push(LayoutAlternativeKind::ChokePrimaryBattery);
    }
    if kinds.is_empty() {
        kinds.push(LayoutAlternativeKind::ClusteredSingleDefense);
    }
    kinds
}

fn evaluate_wind_policy(
    spec: &WindExpectationSpec,
    min_wind_average: f32,
) -> Result<(bool, f32, f32, f32, String), AdapterError> {
    match spec {
        WindExpectationSpec::Unknown => Ok((
            false,
            0.0,
            0.0,
            0.0,
            "Map wind range is unknown/unverified; wind generators disallowed.".into(),
        )),
        WindExpectationSpec::ExpectedRange { min, max } => {
            if !min.is_finite() || !max.is_finite() || *min < 0.0 || *max < *min {
                return Err(err("invalid wind speed range"));
            }
            let avg = 0.5 * (*min + *max);
            let allowed = avg >= min_wind_average && *max > 0.0;
            let note = if allowed {
                format!(
                    "Explicit wind expectation [{min:.1}, {max:.1}] (avg {avg:.1}) permits wind power."
                )
            } else {
                format!(
                    "Low expected wind [{min:.1}, {max:.1}] (avg {avg:.1} < {min_wind_average:.1}) rejects wind generators."
                )
            };
            Ok((allowed, avg, *min, *max, note))
        }
        WindExpectationSpec::MapJson { path, min, max } => {
            let (allowed_by_map, avg) = wind_expectation(path, *min, *max)?;
            let allowed = allowed_by_map && avg >= min_wind_average;
            let note = if allowed {
                format!("Map JSON wind [{min:.1}, {max:.1}] (avg {avg:.1}) permits wind power.")
            } else {
                format!(
                    "Map JSON wind [{min:.1}, {max:.1}] (avg {avg:.1}) fails minimum wind policy ({min_wind_average:.1})."
                )
            };
            Ok((allowed, avg, *min, *max, note))
        }
    }
}

fn wind_ratios(min_w: f32, avg_w: f32, max_w: f32) -> (f32, f32, f32) {
    // BAR/MiniBAR wind turbines scale nominally against a 25.0 speed cap.
    const SCALE: f32 = 25.0;
    (
        (min_w / SCALE).clamp(0.0, 1.0),
        (avg_w / SCALE).clamp(0.0, 1.0),
        (max_w / SCALE).clamp(0.0, 1.0),
    )
}

fn native(facing: BuildFacing) -> NativeFacing {
    match facing {
        BuildFacing::East => NativeFacing::East,
        BuildFacing::West => NativeFacing::West,
        BuildFacing::North => NativeFacing::North,
        BuildFacing::South => NativeFacing::South,
    }
}

fn direction(from: Vec2, to: Vec2) -> Vec2 {
    let delta = to - from;
    if delta.length() > 0.001 {
        delta * (1.0 / delta.length())
    } else {
        Vec2::new(1.0, 0.0)
    }
}

fn facing_from_direction(dir: Vec2) -> BuildFacing {
    if dir.x.abs() >= dir.z.abs() {
        if dir.x >= 0.0 {
            BuildFacing::East
        } else {
            BuildFacing::West
        }
    } else if dir.z >= 0.0 {
        BuildFacing::South
    } else {
        BuildFacing::North
    }
}

fn facing_for_weapon(site: Vec2, prior: Vec2, weapon: &WeaponDef) -> BuildFacing {
    let delta = prior - site;
    let main = weapon.main_direction.unwrap_or([0.0, 0.0, 1.0]);
    let local_angle = main[0].atan2(main[2]);
    let target = delta.z.atan2(delta.x) - local_angle;
    [
        BuildFacing::East,
        BuildFacing::South,
        BuildFacing::West,
        BuildFacing::North,
    ]
    .into_iter()
    .min_by(|a, b| {
        let da = (native(*a).heading() - target)
            .sin()
            .atan2((native(*a).heading() - target).cos())
            .abs();
        let db = (native(*b).heading() - target)
            .sin()
            .atan2((native(*b).heading() - target).cos())
            .abs();
        da.total_cmp(&db)
    })
    .unwrap_or(BuildFacing::South)
}

fn primary_weapon(def: &UnitDef) -> Option<&WeaponDef> {
    def.weapons
        .iter()
        .filter(|w| w.damage > 0.0 && w.range > 0.0 && !w.manual_fire && !w.is_shield)
        .max_by(|a, b| a.paper_dps().total_cmp(&b.paper_dps()))
}

fn footprint_half_extent(def: &UnitDef) -> f32 {
    def.strategic.footprint.iter().copied().max().unwrap_or(0) as f32 * 8.0
}

fn cluster_centroid(steps: &[PlacedStep]) -> Vec2 {
    if steps.is_empty() {
        return Vec2::new(0.0, 0.0);
    }
    let sum = steps
        .iter()
        .fold(Vec2::new(0.0, 0.0), |acc, s| acc + s.position);
    sum * (1.0 / steps.len() as f32)
}

fn cluster_last_pos(fallback: Vec2, steps: &[PlacedStep]) -> Vec2 {
    steps.last().map_or(fallback, |s| s.approach.endpoint())
}

fn angle_between(a: Vec2, b: Vec2) -> f32 {
    let la = a.length();
    let lb = b.length();
    if la <= 0.001 || lb <= 0.001 {
        return 0.0;
    }
    let cos = ((a.x * b.x + a.z * b.z) / (la * lb)).clamp(-1.0, 1.0);
    cos.acos()
}

fn creates_chain_blast(existing: &[PlacedStep], candidate: &PlacedStep, min_gap: f32) -> bool {
    let cand_blast = candidate
        .def
        .strategic
        .death_explosion
        .as_ref()
        .filter(|e| e.damage > 0.0)
        .map_or(0.0, |e| e.radius);
    existing.iter().any(|other| {
        let other_blast = other
            .def
            .strategic
            .death_explosion
            .as_ref()
            .filter(|e| e.damage > 0.0)
            .map_or(0.0, |e| e.radius);
        let threshold = cand_blast.max(other_blast);
        threshold > 0.0 && other.position.distance(candidate.position) < threshold + min_gap
    })
}

fn compute_spacing_risk(steps: &[PlacedStep], min_gap_margin: f32) -> SpacingRiskSummary {
    if steps.len() < 2 {
        return SpacingRiskSummary {
            min_center_distance: 0.0,
            min_edge_gap: 0.0,
            max_pair_blast_radius: 0.0,
            chain_explosion_risk: false,
            warning: None,
        };
    }

    let mut min_center = f32::INFINITY;
    let mut min_edge = f32::INFINITY;
    let mut max_blast = 0.0_f32;
    let mut risk = false;

    for i in 0..steps.len() {
        for j in (i + 1)..steps.len() {
            let a = &steps[i];
            let b = &steps[j];
            let dist = a.position.distance(b.position);
            min_center = min_center.min(dist);

            let ra = footprint_half_extent(&a.def);
            let rb = footprint_half_extent(&b.def);
            min_edge = min_edge.min(dist - ra - rb);

            let blast_a = a
                .def
                .strategic
                .death_explosion
                .as_ref()
                .filter(|e| e.damage > 0.0)
                .map_or(0.0, |e| e.radius);
            let blast_b = b
                .def
                .strategic
                .death_explosion
                .as_ref()
                .filter(|e| e.damage > 0.0)
                .map_or(0.0, |e| e.radius);
            let pair_blast = blast_a.max(blast_b);
            max_blast = max_blast.max(pair_blast);
            if pair_blast > 0.0 && dist < pair_blast + min_gap_margin {
                risk = true;
            }
        }
    }

    let warning = risk.then(|| {
        format!(
            "Cluster pair separation ({min_center:.1} elmos) sits within death-explosion chain risk ({max_blast:.1} + {min_gap_margin:.1} elmos)."
        )
    });

    SpacingRiskSummary {
        min_center_distance: min_center,
        min_edge_gap: min_edge,
        max_pair_blast_radius: max_blast,
        chain_explosion_risk: risk,
        warning,
    }
}

fn compute_resource_summary(
    steps: &[PlacedStep],
    power: &PowerMixDecision,
) -> ResourceAccountingSummary {
    let total_metal_cost: f32 = steps.iter().map(|s| s.def.metal_cost).sum();
    let total_energy_cost: f32 = steps.iter().map(|s| s.def.energy_cost).sum();
    let total_build_time: f32 = steps.iter().map(|s| s.def.strategic.build_time).sum();
    let total_build_seconds: f32 = steps.iter().map(|s| s.build_seconds).sum();
    let total_travel_seconds: f32 = steps.iter().map(|s| s.approach.travel_seconds).sum();

    let streaming_metal_per_sec = if total_build_seconds > 0.0 {
        total_metal_cost / total_build_seconds
    } else {
        0.0
    };
    let streaming_energy_per_sec = if total_build_seconds > 0.0 {
        total_energy_cost / total_build_seconds
    } else {
        0.0
    };

    let steady_metal_income_per_sec: f32 = steps
        .iter()
        .map(|s| {
            let extraction = if s.role == StepRole::MetalExtractor {
                s.target_metal_yield
            } else {
                0.0
            };
            extraction + s.def.strategic.metal_make - s.def.strategic.metal_upkeep
        })
        .sum();
    let firm_energy_income_per_sec: f32 = steps
        .iter()
        .map(|s| s.def.strategic.energy_make.max(0.0))
        .sum();
    let energy_upkeep_per_sec: f32 = steps
        .iter()
        .map(|s| s.def.strategic.energy_upkeep.max(0.0))
        .sum();

    ResourceAccountingSummary {
        total_metal_cost,
        total_energy_cost,
        total_build_time,
        total_build_seconds,
        total_travel_seconds,
        streaming_metal_per_sec,
        streaming_energy_per_sec,
        steady_metal_income_per_sec,
        firm_energy_income_per_sec,
        expected_wind_energy_min: power.expected_wind_energy_min,
        expected_wind_energy_avg: power.expected_wind_energy_avg,
        expected_wind_energy_max: power.expected_wind_energy_max,
        energy_upkeep_per_sec,
        net_firm_energy_per_sec: firm_energy_income_per_sec - energy_upkeep_per_sec,
    }
}

fn count_union_covered(
    map: &CompiledMap,
    terrain: &Terrain,
    boxes: &[KnownBox],
    turret_def: &UnitDef,
    first: &PlacedStep,
    second: &PlacedStep,
    assets: &[PlacedStep],
) -> usize {
    assets
        .iter()
        .filter(|asset| {
            covers_target(
                map,
                terrain,
                boxes,
                turret_def,
                first.position,
                first.facing,
                asset.position,
            ) || covers_target(
                map,
                terrain,
                boxes,
                turret_def,
                second.position,
                second.facing,
                asset.position,
            )
        })
        .count()
}

fn box_cells(b: KnownBox, grid: &OccupancyGrid) -> (u32, u32, u32, u32) {
    (
        (b.min.x.max(0.0) / CELL).floor() as u32,
        (b.min.z.max(0.0) / CELL).floor() as u32,
        ((b.max.x / CELL).ceil() as u32).min(grid.cols()),
        ((b.max.z / CELL).ceil() as u32).min(grid.rows()),
    )
}

fn body_clear(
    map: &CompiledMap,
    terrain: &Terrain,
    grid: &OccupancyGrid,
    p: Vec2,
    radius: f32,
) -> bool {
    if !terrain.is_passable_with_radius(p, radius)
        || !map.contains(p.x - radius, p.z - radius)
        || !map.contains(p.x + radius, p.z + radius)
    {
        return false;
    }
    let left = ((p.x - radius) / CELL).floor() as u32;
    let right = ((p.x + radius) / CELL).floor() as u32;
    let top = ((p.z - radius) / CELL).floor() as u32;
    let bottom = ((p.z + radius) / CELL).floor() as u32;
    for z in top..=bottom {
        for x in left..=right {
            let nearest = Vec2::new(
                p.x.clamp(x as f32 * CELL, (x + 1) as f32 * CELL),
                p.z.clamp(z as f32 * CELL, (z + 1) as f32 * CELL),
            );
            if nearest.distance(p) <= radius && grid.is_movement_blocked_cell(x, z) {
                return false;
            }
        }
    }
    true
}

fn trace_builder_approach(
    start: Vec2,
    waypoints: &[Vec2],
    radius: f32,
    speed: f32,
    clear: impl Fn(Vec2, f32) -> bool,
    can_build: impl Fn(Vec2) -> bool,
) -> Option<BuilderApproach> {
    let mut traversed = vec![start];
    let mut previous = start;
    let mut length = 0.0;
    for &end in waypoints.iter().take(MAX_APPROACH_WAYPOINTS - 1) {
        let distance = previous.distance(end);
        if distance == 0.0 {
            continue;
        }
        let steps = (distance / 4.0).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let point = previous + (end - previous) * (step as f32 / steps as f32);
            let midpoint = previous + (end - previous) * ((step as f32 - 0.5) / steps as f32);
            // The expanded body at the midpoint encloses the sweep of this interval.
            if !clear(midpoint, radius + distance / (2.0 * steps as f32)) {
                return None;
            }
            if can_build(point) {
                traversed.push(point);
                return Some(BuilderApproach {
                    waypoints: traversed,
                    travel_seconds: (length + previous.distance(point)) / speed,
                });
            }
        }
        traversed.push(end);
        length += distance;
        previous = end;
    }
    None
}

fn covers_target(
    map: &CompiledMap,
    terrain: &Terrain,
    boxes: &[KnownBox],
    definition: &UnitDef,
    source: Vec2,
    face: BuildFacing,
    target: Vec2,
) -> bool {
    definition.weapons.iter().any(|w| {
        if w.damage <= 0.0 || w.range <= 0.0 || w.manual_fire || w.is_shield {
            return false;
        }
        if !w.only_target_categories.is_empty()
            && !w.only_target_categories.iter().any(|c| {
                [
                    "ALL", "LAND", "SURFACE", "NOTAIR", "NOTSUB", "NOTSHIP", "MOBILE",
                ]
                .iter()
                .any(|k| c.eq_ignore_ascii_case(k))
            })
        {
            return false;
        }
        let heading = native(face).heading();
        let origin = w
            .firing_origin
            .unwrap_or([0.0, definition.movement.collision_mid_y(), 0.0]);
        let source_y = map.ground_height(source.x, source.z) + origin[1];
        let source = source
            + Vec2::new(
                heading.cos() * origin[2] - heading.sin() * origin[0],
                heading.sin() * origin[2] + heading.cos() * origin[0],
            );
        let target_y = map.ground_height(target.x, target.z);
        if source.distance(target) > horizontal_reach(w, source_y, target_y, TargetKind::Position) {
            return false;
        }
        let delta = target - source;
        let axis = if w.turret {
            w.main_direction.unwrap_or([0.0, 0.0, 1.0])
        } else {
            [0.0, 0.0, 1.0]
        };
        let world_axis = [
            axis[2] * heading.cos() - axis[0] * heading.sin(),
            axis[1],
            axis[2] * heading.sin() + axis[0] * heading.cos(),
        ];
        let length = (delta.length_squared() + (target_y - source_y).powi(2)).sqrt();
        let axis_length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        let half_angle = if w.turret {
            w.max_angle_difference.map(|angle| angle.to_radians() * 0.5)
        } else {
            Some(if w.fire_tolerance > 0.0 {
                w.fire_tolerance
            } else {
                5_f32.to_radians()
            })
        };
        if let Some(half_angle) = half_angle
            && (axis_length <= 0.0
                || length <= 0.0
                || (delta.x * world_axis[0]
                    + (target_y - source_y) * world_axis[1]
                    + delta.z * world_axis[2])
                    / (length * axis_length)
                    < half_angle.cos())
        {
            return false;
        }
        let yaw = (delta.z.atan2(delta.x) - heading)
            .sin()
            .atan2((delta.z.atan2(delta.x) - heading).cos())
            .abs();
        if w.turret_yaw_limit_degrees
            .is_some_and(|limit| yaw > limit.to_radians())
            || (!w.turret && yaw > w.fire_tolerance.max(0.001))
        {
            return false;
        }
        if !terrain.has_line_of_sight_3d(source, source_y, target, target_y, 0.0) {
            return false;
        }
        let steps = (source.distance(target) / 8.0).ceil().max(1.0) as usize;
        for step in 1..steps {
            let t = step as f32 / steps as f32;
            let p = source + delta * t;
            let y = source_y + (target_y - source_y) * t;
            if boxes.iter().any(|b| {
                // Do not let the target building's own bounding box occlude ground-level LOS to itself.
                let is_target_box = target.x >= b.min.x
                    && target.x <= b.max.x
                    && target.z >= b.min.z
                    && target.z <= b.max.z;
                !is_target_box
                    && b.fire
                    && p.x >= b.min.x
                    && p.x <= b.max.x
                    && p.z >= b.min.z
                    && p.z <= b.max.z
                    && y <= b.top
            }) {
                return false;
            }
        }
        true
    })
}
