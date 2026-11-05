//! Contract-gated static path-query evidence, never a layout qualification receipt.
use super::{OpeningConfig, OpeningInputReceipts, OpeningStepKind, PreparedOpening};
use crate::{AdapterError, err};
use ach_core::{Point2, opening::BuildFacing};
use minibar::construction::factory_exit_geometry;
use minibar::learn::content_hash::sha256;
use minibar::occupancy::{CellLayers, OccupancyGrid, OccupantId};
use minibar::placement::{BuildFacing as NativeFacing, snap_position};
use minibar::{CompiledMap, GridRouter, RouteRequest, RouteStatus, UnitDef, Vec2};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const CELL: f32 = 16.;
const MAX_GRID_CELLS: f32 = 1_048_576.;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningPathSearchPolicy {
    #[default]
    ActualRadius,
    InflatedGridHalfDiagonal,
}
impl OpeningPathSearchPolicy {
    fn radius(self, actual: f32) -> f32 {
        match self {
            Self::ActualRadius => actual,
            Self::InflatedGridHalfDiagonal => actual + CELL * std::f32::consts::SQRT_2 * 0.5,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningPathContract {
    pub schema_version: u32,
    pub purpose: String,
    pub max_calls: u64,
    pub max_captures: u64,
    pub expectations: Vec<String>,
    pub max_queries: usize,
    pub max_search_nodes: usize,
    pub max_waypoints: usize,
    #[serde(default)]
    pub search_policy: OpeningPathSearchPolicy,
    pub not_after_unix_seconds: u64,
    pub scenario_sha256: String,
    pub map_sha256: String,
    pub catalog_sha256: String,
    pub executable_sha256: String,
    #[serde(default)]
    pub wind_contract_sha256: Option<String>,
    pub output_path: std::path::PathBuf,
}

impl OpeningPathContract {
    pub fn validate_shape(&self) -> Result<(), AdapterError> {
        let hash = |s: &str| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if self.schema_version != 1
            || self.purpose != "opening_layout_paths_v1"
            || self.max_calls != 1
            || self.max_captures != 0
            || self.expectations.is_empty()
            || self.expectations.iter().any(|s| s.trim().is_empty())
            || !(1..=2048).contains(&self.max_queries)
            || !(1..=65_536).contains(&self.max_search_nodes)
            || !(2..=4096).contains(&self.max_waypoints)
            || self.not_after_unix_seconds == 0
            || [
                &self.scenario_sha256,
                &self.map_sha256,
                &self.catalog_sha256,
                &self.executable_sha256,
            ]
            .iter()
            .any(|s| !hash(s))
            || self.wind_contract_sha256.as_ref().is_some_and(|s| !hash(s))
            || self.output_path.as_os_str().is_empty()
            || self
                .output_path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(err(
                "path contract needs purpose, one finite call, no captures, bounded queries/search/waypoints, exact SHA256 inputs and unambiguous output",
            ));
        }
        Ok(())
    }
}

/// Non-clone capability: only the explicit registrar can create a query call.
pub struct RegisteredOpeningPathCall {
    contract: OpeningPathContract,
    contract_sha256: String,
    effective_config_sha256: String,
    ordinal: u64,
}
impl RegisteredOpeningPathCall {
    pub fn call_number(&self) -> u64 {
        self.ordinal
    }
    pub fn verify_input_copies(&self, directory: &Path) -> Result<(), AdapterError> {
        verify_path_copies(&self.contract, &self.contract_sha256, directory)
    }
    /// Admission check only. Synchronous preparation has finite internal
    /// searches but cannot be cancelled by this token once it has started.
    pub fn ensure_preparation_admission(&self) -> Result<(), AdapterError> {
        check_admission_at(now()?, self.contract.not_after_unix_seconds)
    }
}
fn verify_path_copies(
    contract: &OpeningPathContract,
    identity: &str,
    directory: &Path,
) -> Result<(), AdapterError> {
    let mut expected: Vec<(&str, &str)> = vec![
        ("scenario.json", &contract.scenario_sha256),
        ("map.json", &contract.map_sha256),
        ("catalog.json", &contract.catalog_sha256),
        ("path-contract.json", identity),
    ];
    if let Some(wind) = &contract.wind_contract_sha256 {
        expected.push(("wind-contract.json", wind));
    }
    for (name, hash) in expected {
        if file_hash(&directory.join(name))? != hash {
            return Err(err(format!(
                "retained {name} differs from registered path input; call remains consumed"
            )));
        }
    }
    Ok(())
}
fn scenario_base(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
fn file_hash(path: &Path) -> Result<String, AdapterError> {
    Ok(sha256(&std::fs::read(path).map_err(err)?))
}
fn now() -> Result<u64, AdapterError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_secs())
}
fn new_output(path: &Path) -> Result<PathBuf, AdapterError> {
    if path.components().any(|c| matches!(c, Component::ParentDir)) || path.exists() {
        return Err(err("output must be new and contain no parent traversal"));
    }
    let name = path
        .file_name()
        .ok_or_else(|| err("output requires a directory name"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(parent.canonicalize().map_err(err)?.join(name))
}
/// Charge before preparation: prepare_opening can itself make egress queries.
pub fn register_opening_path_call(
    contract_path: &Path,
    scenario_path: &Path,
    config: &OpeningConfig,
    executable: &Path,
    output: &Path,
) -> Result<RegisteredOpeningPathCall, AdapterError> {
    let contract_path = contract_path.canonicalize().map_err(err)?;
    let bytes = std::fs::read(&contract_path).map_err(err)?;
    let contract: OpeningPathContract = serde_json::from_slice(&bytes).map_err(err)?;
    contract.validate_shape()?;
    check_admission_at(now()?, contract.not_after_unix_seconds)?;
    let declared = if contract.output_path.is_absolute() {
        contract.output_path.clone()
    } else {
        contract_path.parent().unwrap().join(&contract.output_path)
    };
    if new_output(output)? != new_output(&declared)? {
        return Err(err("path contract output binding differs"));
    }
    let source = std::fs::read(scenario_path).map_err(err)?;
    let mut expected: OpeningConfig = serde_json::from_slice(&source).map_err(err)?;
    expected.resolve_paths(scenario_base(scenario_path));
    if serde_json::to_vec(&expected).map_err(err)? != serde_json::to_vec(config).map_err(err)? {
        return Err(err("resolved config differs from exact scenario"));
    }
    for (path, expected) in [
        (scenario_path, &contract.scenario_sha256),
        (config.map_path.as_path(), &contract.map_sha256),
        (config.catalog_path.as_path(), &contract.catalog_sha256),
        (executable, &contract.executable_sha256),
    ] {
        if file_hash(path)? != *expected {
            return Err(err(format!(
                "path contract input drift: {}",
                path.display()
            )));
        }
    }
    let wind = config
        .adaptive_energy
        .as_ref()
        .map(|p| file_hash(&p.wind_contract_path))
        .transpose()?;
    if wind != contract.wind_contract_sha256 {
        return Err(err("path contract wind input mismatch"));
    }
    let contract_sha256 = sha256(&bytes);
    let ordinal = super::register_manifest_call(
        &contract_path,
        config.qualification_stage.as_str(),
        &format!("opening-layout-paths:{}", config.name),
        config.max_ticks,
        false,
    )?;
    if file_hash(&contract_path)? != contract_sha256 {
        return Err(err(
            "path contract changed during registration; call remains consumed",
        ));
    }
    Ok(RegisteredOpeningPathCall {
        contract,
        contract_sha256,
        effective_config_sha256: sha256(&serde_json::to_vec(config).map_err(err)?),
        ordinal,
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct OpeningPathProfile {
    pub definition: String,
    pub movement_class: String,
    pub radius: f32,
}
fn profile(definition: &UnitDef) -> Result<OpeningPathProfile, AdapterError> {
    let class = definition
        .strategic
        .movement_class
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| err(format!("unknown movement profile: {}", definition.name)))?;
    if definition.flight.is_some()
        || definition.strategic.is_building
        || definition.strategic.is_factory
        || !definition.strategic.is_builder
        || !definition.movement.radius.is_finite()
        || definition.movement.radius <= 0.
        || definition.movement.max_speed <= 0.
    {
        return Err(err(format!(
            "unsupported mobile builder geometry: {}",
            definition.name
        )));
    }
    Ok(OpeningPathProfile {
        definition: definition.name.clone(),
        movement_class: class.clone(),
        radius: definition.movement.radius,
    })
}
fn facing(f: BuildFacing) -> NativeFacing {
    match f {
        BuildFacing::East => NativeFacing::East,
        BuildFacing::West => NativeFacing::West,
        BuildFacing::North => NativeFacing::North,
        BuildFacing::South => NativeFacing::South,
    }
}
fn vector(p: Point2) -> Vec2 {
    Vec2::new(p.x, p.z)
}
fn point(p: Vec2) -> Point2 {
    Point2::new(p.x, p.z)
}
#[derive(Clone)]
struct Body {
    id: OccupantId,
    min: Vec2,
    max: Vec2,
}
fn add_body(grid: &mut OccupancyGrid, body: &Body) -> Result<(), AdapterError> {
    let min_col = (body.min.x / CELL).floor().max(0.) as u32;
    let min_row = (body.min.z / CELL).floor().max(0.) as u32;
    let max_col = ((body.max.x / CELL).ceil() as u32)
        .saturating_sub(1)
        .min(grid.cols().saturating_sub(1));
    let max_row = ((body.max.z / CELL).ceil() as u32)
        .saturating_sub(1)
        .min(grid.rows().saturating_sub(1));
    if !grid.add_occupant(
        body.id,
        None,
        (min_row..=max_row).flat_map(|row| {
            (min_col..=max_col).map(move |col| ((col, row), CellLayers::MOVEMENT_ONLY))
        }),
    ) {
        return Err(err("static body occupancy unavailable"));
    }
    Ok(())
}
fn base_grid(map: &CompiledMap) -> Result<OccupancyGrid, AdapterError> {
    let mut grid = OccupancyGrid::new(map.width, map.depth, CELL).map_err(err)?;
    for (i, b) in map
        .static_blockers
        .iter()
        .enumerate()
        .filter(|(_, b)| b.blocks_movement)
    {
        add_body(
            &mut grid,
            &Body {
                id: OccupantId(i as u64 + 1),
                min: Vec2::new(b.min_x, b.min_z),
                max: Vec2::new(b.max_x, b.max_z),
            },
        )?;
    }
    Ok(grid)
}
#[derive(Clone, Copy)]
struct CellGeometry {
    cols: u32,
    rows: u32,
    cell_x: f32,
    cell_z: f32,
}
fn capsule_cells_clear(
    g: CellGeometry,
    start: Vec2,
    end: Vec2,
    radius: f32,
    mut open: impl FnMut(u32, u32) -> bool,
) -> bool {
    if g.cols == 0
        || g.rows == 0
        || !g.cell_x.is_finite()
        || !g.cell_z.is_finite()
        || g.cell_x <= 0.
        || g.cell_z <= 0.
        || !radius.is_finite()
        || radius < 0.
        || ![start.x, start.z, end.x, end.z]
            .iter()
            .all(|v| v.is_finite())
    {
        return false;
    }
    let (sx, sz, r) = (f64::from(g.cell_x), f64::from(g.cell_z), f64::from(radius));
    let low_x = f64::from(start.x.min(end.x)) - r;
    let low_z = f64::from(start.z.min(end.z)) - r;
    let high_x = f64::from(start.x.max(end.x)) + r;
    let high_z = f64::from(start.z.max(end.z)) + r;
    if low_x < 0.
        || low_z < 0.
        || high_x > f64::from(g.cols) * sx
        || high_z > f64::from(g.rows) * sz
    {
        return false;
    }
    // Include the cell immediately before an exactly touched boundary too.
    let first_col = ((low_x / sx).floor() as u32).saturating_sub(1);
    let first_row = ((low_z / sz).floor() as u32).saturating_sub(1);
    let last_col = ((high_x / sx).floor() as u32).min(g.cols - 1);
    let last_row = ((high_z / sz).floor() as u32).min(g.rows - 1);
    for row in first_row..=last_row {
        for col in first_col..=last_col {
            let min = [f64::from(col) * sx, f64::from(row) * sz];
            let max = [min[0] + sx, min[1] + sz];
            if segment_rectangle_distance_squared(start, end, min, max) <= r * r && !open(col, row)
            {
                return false;
            }
        }
    }
    true
}
/// Distance from a closed segment to a closed axis-aligned cell rectangle.
/// This scalar geometry helper performs no map, router or World operation.
fn segment_rectangle_distance_squared(start: Vec2, end: Vec2, min: [f64; 2], max: [f64; 2]) -> f64 {
    let a = [f64::from(start.x), f64::from(start.z)];
    let b = [f64::from(end.x), f64::from(end.z)];
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut enter, mut leave, mut intersects) = (0.0_f64, 1.0_f64, true);
    for axis in 0..2 {
        if d[axis] == 0. {
            if a[axis] < min[axis] || a[axis] > max[axis] {
                intersects = false;
                break;
            }
        } else {
            let p = (min[axis] - a[axis]) / d[axis];
            let q = (max[axis] - a[axis]) / d[axis];
            enter = enter.max(p.min(q));
            leave = leave.min(p.max(q));
            if enter > leave {
                intersects = false;
                break;
            }
        }
    }
    if intersects {
        return 0.;
    }
    let point_distance = |p: [f64; 2]| {
        (p[0] - p[0].clamp(min[0], max[0])).powi(2) + (p[1] - p[1].clamp(min[1], max[1])).powi(2)
    };
    let mut distance = point_distance(a).min(point_distance(b));
    let length = d[0] * d[0] + d[1] * d[1];
    for p in [
        [min[0], min[1]],
        [min[0], max[1]],
        [max[0], min[1]],
        [max[0], max[1]],
    ] {
        let t = if length == 0. {
            0.
        } else {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length).clamp(0., 1.)
        };
        distance =
            distance.min((p[0] - a[0] - d[0] * t).powi(2) + (p[1] - a[1] - d[1] * t).powi(2));
    }
    distance
}
fn collect_deadline_rows<W, R>(
    work: Vec<W>,
    mut expired: impl FnMut() -> bool,
    mut visit: impl FnMut(W, bool) -> (R, bool),
) -> (Vec<R>, bool) {
    let mut rows = vec![];
    let mut stopped = false;
    for item in work {
        let admitted = !stopped && !expired();
        let (row, defer_remaining) = visit(item, admitted);
        stopped |= !admitted || defer_remaining;
        rows.push(row);
    }
    (rows, stopped)
}
fn check_admission_at(current: u64, deadline: u64) -> Result<(), AdapterError> {
    if current >= deadline {
        Err(err(
            "path admission deadline expired; call remains consumed",
        ))
    } else {
        Ok(())
    }
}
// Conservative static clearance check, including exact endpoints. Native
// GridRouter's same-cell fast path does not itself establish endpoint clearance.
fn position_clear(
    map: &CompiledMap,
    grid: &OccupancyGrid,
    p: Vec2,
    profile: &OpeningPathProfile,
    ignore: Option<OccupantId>,
) -> bool {
    static_segment_clear(map, grid, p, p, profile, ignore)
}
fn static_segment_clear(
    map: &CompiledMap,
    grid: &OccupancyGrid,
    start: Vec2,
    end: Vec2,
    profile: &OpeningPathProfile,
    ignore: Option<OccupantId>,
) -> bool {
    static_segment_failure(map, grid, start, end, profile, ignore).is_none()
}
#[derive(Clone, Debug, Serialize)]
pub struct OpeningPathClearanceFailure {
    pub kind: &'static str,
    pub segment_start: Point2,
    pub segment_end: Point2,
    pub cell: Option<[u32; 2]>,
    pub cell_size: Option<[f32; 2]>,
    pub occupants: Vec<OpeningPathOccupant>,
}
#[derive(Clone, Debug, Serialize)]
pub struct OpeningPathOccupant {
    pub occupant_id: u64,
    pub provenance: &'static str,
    pub static_blocker_index: Option<usize>,
}
fn failure(kind: &'static str, start: Vec2, end: Vec2) -> OpeningPathClearanceFailure {
    OpeningPathClearanceFailure {
        kind,
        segment_start: point(start),
        segment_end: point(end),
        cell: None,
        cell_size: None,
        occupants: vec![],
    }
}
fn occupant_provenance(id: u64) -> OpeningPathOccupant {
    OpeningPathOccupant {
        occupant_id: id,
        provenance: if id >= 100_000 {
            "solid_factory_footprint_overapproximation"
        } else {
            "map_static_blocker"
        },
        static_blocker_index: (id > 0 && id < 100_000).then(|| (id - 1) as usize),
    }
}
fn static_segment_failure(
    map: &CompiledMap,
    grid: &OccupancyGrid,
    start: Vec2,
    end: Vec2,
    profile: &OpeningPathProfile,
    ignore: Option<OccupantId>,
) -> Option<OpeningPathClearanceFailure> {
    let r = profile.radius;
    if [start, end]
        .iter()
        .any(|p| p.x - r < 0. || p.z - r < 0. || p.x + r > map.width || p.z + r > map.depth)
    {
        return Some(failure("map_edge", start, end));
    }
    let Some(layer) = map.movement_layer(&profile.movement_class) else {
        return Some(failure("missing_movement_layer", start, end));
    };
    let terrain = CellGeometry {
        cols: layer.cols,
        rows: layer.rows,
        cell_x: layer.cell_size_x,
        cell_z: layer.cell_size_z,
    };
    let mut blocked = None;
    if !capsule_cells_clear(terrain, start, end, r, |col, row| {
        let open = layer.is_passable(
            (col as f32 + 0.5) * layer.cell_size_x,
            (row as f32 + 0.5) * layer.cell_size_z,
        );
        if !open {
            blocked = Some([col, row]);
        }
        open
    }) {
        let mut detail = failure("terrain_cell", start, end);
        detail.cell = blocked;
        detail.cell_size = Some([terrain.cell_x, terrain.cell_z]);
        return Some(detail);
    }
    let occupancy = CellGeometry {
        cols: grid.cols(),
        rows: grid.rows(),
        cell_x: grid.cell_size(),
        cell_z: grid.cell_size(),
    };
    let mut occupants = vec![];
    if !capsule_cells_clear(occupancy, start, end, r, |col, row| {
        let open = grid.cell(col, row).is_some_and(|cell| {
            occupants = cell
                .contributions
                .iter()
                .filter(|c| Some(c.occupant_id) != ignore && c.layers.blocks_movement)
                .map(|c| occupant_provenance(c.occupant_id.0))
                .collect();
            occupants.is_empty()
        });
        if !open {
            blocked = Some([col, row]);
        }
        open
    }) {
        let mut detail = failure("occupancy_cell", start, end);
        detail.cell = blocked;
        detail.cell_size = Some([occupancy.cell_x, occupancy.cell_z]);
        detail.occupants = occupants;
        return Some(detail);
    }
    None
}
#[cfg(test)]
fn sampled_segment(
    start: Vec2,
    end: Vec2,
    radius: f32,
    mut clear: impl FnMut(Vec2) -> bool,
) -> bool {
    let count = (start.distance(end) / radius.max(1.).min(CELL * 0.5))
        .ceil()
        .max(1.) as usize;
    (0..=count).all(|i| clear(start + (end - start) * (i as f32 / count as f32)))
}
#[derive(Clone)]
struct Origin {
    side: u8,
    kind: &'static str,
    position: Vec2,
    profile: OpeningPathProfile,
    prefix: Vec<Vec2>,
    factory: Option<Body>,
    factory_source: Option<OpeningPathFactory>,
}
fn origins(prepared: &PreparedOpening) -> Result<Vec<Origin>, AdapterError> {
    let mut result = vec![];
    for side in 0..2 {
        let start = &prepared.effective.starts[side];
        let commander = prepared
            .catalog
            .get_by_name(&start.definition)
            .ok_or_else(|| err("commander definition missing"))?
            .1;
        result.push(Origin {
            side: side as u8,
            kind: "commander_start",
            position: vector(start.position),
            profile: profile(commander)?,
            prefix: vec![],
            factory: None,
            factory_source: None,
        });
        let mut builders = BTreeMap::new();
        let mut factories = 0;
        for (index, job) in prepared.preview().sides[side]
            .bootstrap_jobs
            .iter()
            .enumerate()
        {
            let definition = prepared
                .catalog
                .get_by_name(&job.definition)
                .ok_or_else(|| err("prepared job definition missing"))?
                .1;
            if job.kind != OpeningStepKind::Build || !definition.strategic.is_factory {
                continue;
            }
            factories += 1;
            if factories > 8 || definition.strategic.footprint.contains(&0) {
                return Err(err("unsupported factory count or footprint"));
            }
            let face = facing(job.facing);
            let location =
                snap_position(vector(job.position), definition.strategic.footprint, face);
            let [cols, rows] = face.rotated_footprint(definition.strategic.footprint);
            if let Some(yard) = &definition.strategic.build_constraints.yardmap {
                minibar::placement::Yardmap::parse(
                    yard,
                    definition.strategic.footprint[0],
                    definition.strategic.footprint[1],
                )
                .map_err(err)?;
            }
            let body = Body {
                id: OccupantId(100_000 + (side * 256 + index) as u64),
                min: location - Vec2::new(cols as f32 * 8., rows as f32 * 8.),
                max: location + Vec2::new(cols as f32 * 8., rows as f32 * 8.),
            };
            let mut products = 0;
            for name in &definition.strategic.build_options {
                let d = prepared
                    .catalog
                    .get_by_name(name)
                    .ok_or_else(|| err("factory product definition missing"))?
                    .1;
                if !d.strategic.is_builder || d.strategic.is_factory {
                    continue;
                }
                products += 1;
                if products > 16 {
                    return Err(err("factory builder profile limit"));
                }
                let p = profile(d)?;
                builders.insert(p.definition.clone(), p.clone());
                let geometry = factory_exit_geometry(
                    location,
                    definition.strategic.footprint,
                    face,
                    definition.strategic.build_constraints.yardmap.as_deref(),
                    p.radius,
                );
                let exterior = geometry.goal + geometry.direction * (64. + p.radius + CELL);
                result.push(Origin {
                    side: side as u8,
                    kind: "factory_builder_pad",
                    position: geometry.pad,
                    profile: p,
                    prefix: vec![geometry.pad, geometry.goal, exterior],
                    factory: Some(body.clone()),
                    factory_source: Some(OpeningPathFactory {
                        definition: definition.name.clone(),
                        prepared_job_index: index,
                        position: point(location),
                        facing: job.facing,
                        rotated_footprint: [cols, rows],
                        source_yardmap_present: definition
                            .strategic
                            .build_constraints
                            .yardmap
                            .is_some(),
                        occupancy_projection: "solid_rotated_footprint_overapproximation",
                    }),
                });
            }
            if products == 0 {
                return Err(err(
                    "factory has no source-defined mobile builder release geometry",
                ));
            }
        }
        if factories == 0 {
            return Err(err("no prepared factory release geometry for side"));
        }
        for (_, p) in builders {
            result.push(Origin {
                side: side as u8,
                kind: "builder_at_commander_start_probe",
                position: vector(start.position),
                profile: p,
                prefix: vec![],
                factory: None,
                factory_source: None,
            });
        }
    }
    Ok(result)
}

#[derive(Clone, Debug, Serialize)]
pub struct OpeningPathFactory {
    pub definition: String,
    pub prepared_job_index: usize,
    pub position: Point2,
    pub facing: BuildFacing,
    pub rotated_footprint: [u16; 2],
    pub source_yardmap_present: bool,
    pub occupancy_projection: &'static str,
}
#[derive(Debug, Serialize)]
pub struct OpeningNodePath {
    pub side: u8,
    pub origin_kind: &'static str,
    pub profile: OpeningPathProfile,
    pub search_policy: OpeningPathSearchPolicy,
    pub search_radius: f32,
    pub origin: Point2,
    pub factory_source: Option<OpeningPathFactory>,
    pub metal_node_index: usize,
    pub metal_node: Point2,
    pub query_start: Point2,
    pub release_prefix: Vec<Point2>,
    pub release_prefix_clear: Option<bool>,
    pub status: &'static str,
    pub reachable_in_static_model: Option<bool>,
    pub route_status: Option<RouteStatus>,
    pub nodes_expanded: usize,
    pub path_length: Option<f32>,
    pub waypoints: Vec<Point2>,
    pub candidate_path_length: Option<f32>,
    pub candidate_waypoints: Vec<Point2>,
    pub candidate_waypoints_truncated: bool,
    pub clearance_failure: Option<OpeningPathClearanceFailure>,
}
fn retain_candidate(
    points: &[Vec2],
    length: f32,
    limit: usize,
) -> (Vec<Point2>, Option<f32>, bool) {
    (
        points.iter().take(limit).copied().map(point).collect(),
        Some(length),
        points.len() > limit,
    )
}
fn candidate_failure(
    points: &[Vec2],
    goal: Vec2,
    mut check: impl FnMut(Vec2, Vec2) -> Option<OpeningPathClearanceFailure>,
) -> Option<OpeningPathClearanceFailure> {
    if points.last() != Some(&goal) {
        return Some(failure(
            "endpoint_mismatch",
            points.last().copied().unwrap_or(goal),
            goal,
        ));
    }
    points.windows(2).find_map(|p| check(p[0], p[1]))
}
#[derive(Debug, Serialize)]
pub struct OpeningPathEvidence {
    pub schema_version: u32,
    pub kind: &'static str,
    pub qualification_call: u64,
    pub contract_sha256: String,
    pub inputs: OpeningInputReceipts,
    pub source_scenario_sha256: String,
    pub executable_sha256: String,
    pub prepared_plan_sha256: String,
    pub native_map_name: String,
    pub native_map_content_hash: String,
    pub native_world_constructed: bool,
    pub native_router_queries: usize,
    pub collection_complete: bool,
    pub deferred_rows: usize,
    pub incomplete_reason: Option<&'static str>,
    pub admission_deadline_unix_seconds: u64,
    pub finished_after_admission_deadline: Option<bool>,
    pub metal_nodes: usize,
    pub routes: Vec<OpeningNodePath>,
    pub limitations: Vec<&'static str>,
}
/// Consume the registered call capability. This constructs no World and emits
/// raw static evidence only; it never writes a layout qualification receipt.
pub fn query_prepared_opening_paths(
    prepared: &PreparedOpening,
    call: RegisteredOpeningPathCall,
) -> Result<OpeningPathEvidence, AdapterError> {
    let input = &prepared.preview().inputs;
    if input.map_sha256 != call.contract.map_sha256
        || input.catalog_sha256 != call.contract.catalog_sha256
        || input.wind_contract_sha256 != call.contract.wind_contract_sha256
        || input.config_sha256 != call.effective_config_sha256
    {
        return Err(err("prepared path inputs drifted after call registration"));
    }
    let map = &prepared.map;
    if map.metal_field.is_some()
        || map.metal_nodes.is_empty()
        || map.metal_nodes.len() > 128
        || map.static_blockers.len() > 4096
        || (map.width / CELL).ceil() * (map.depth / CELL).ceil() > MAX_GRID_CELLS
    {
        return Err(err("unsupported/bounded discrete-metal static map"));
    }
    let starts = origins(prepared)?;
    if starts
        .len()
        .checked_mul(map.metal_nodes.len())
        .is_none_or(|n| n > call.contract.max_queries)
    {
        return Err(err(
            "all-node query count exceeds contract; no subset queried",
        ));
    }
    for start in &starts {
        if map.movement_layer(&start.profile.movement_class).is_none() {
            return Err(err(format!(
                "native map has no source movement class {}",
                start.profile.movement_class
            )));
        }
    }
    let base = base_grid(map)?;
    let grids = starts
        .iter()
        .map(|origin| {
            let mut grid = base.clone();
            if let Some(body) = &origin.factory {
                add_body(&mut grid, body)?;
            }
            Ok(grid)
        })
        .collect::<Result<Vec<_>, AdapterError>>()?;
    let work = starts
        .iter()
        .enumerate()
        .flat_map(|(origin, _)| (0..map.metal_nodes.len()).map(move |node| (origin, node)))
        .collect();
    let clock_failed = Cell::new(false);
    let expired = || match now() {
        Ok(current) => check_admission_at(current, call.contract.not_after_unix_seconds).is_err(),
        Err(_) => {
            clock_failed.set(true);
            true
        }
    };
    let mut queries = 0;
    let (routes, stopped) = collect_deadline_rows(
        work,
        || expired(),
        |(origin_index, i), admitted| {
            let origin = &starts[origin_index];
            let grid = &grids[origin_index];
            let node = &map.metal_nodes[i];
            let start = origin.prefix.last().copied().unwrap_or(origin.position);
            let goal = Vec2::new(node.x, node.z);
            let mut row = OpeningNodePath {
                side: origin.side,
                origin_kind: origin.kind,
                profile: origin.profile.clone(),
                search_policy: call.contract.search_policy,
                search_radius: call.contract.search_policy.radius(origin.profile.radius),
                origin: point(origin.position),
                factory_source: origin.factory_source.clone(),
                metal_node_index: i,
                metal_node: point(goal),
                query_start: point(start),
                release_prefix: origin.prefix.iter().copied().map(point).collect(),
                release_prefix_clear: None,
                status: "unqueried",
                reachable_in_static_model: None,
                route_status: None,
                nodes_expanded: 0,
                path_length: None,
                waypoints: vec![],
                candidate_path_length: None,
                candidate_waypoints: vec![],
                candidate_waypoints_truncated: false,
                clearance_failure: None,
            };
            if !admitted {
                row.status = "deferred_deadline";
                return (row, true);
            }
            let prefix_failure = origin.prefix.windows(2).find_map(|p| {
                static_segment_failure(
                    map,
                    grid,
                    p[0],
                    p[1],
                    &origin.profile,
                    origin.factory.as_ref().map(|b| b.id),
                )
            });
            let prefix_clear = (!origin.prefix.is_empty()).then_some(prefix_failure.is_none());
            row.release_prefix_clear = prefix_clear;
            if prefix_clear == Some(false) {
                row.status = "blocked_release_prefix";
                row.reachable_in_static_model = Some(false);
                row.clearance_failure = prefix_failure;
            } else if let Some(detail) =
                static_segment_failure(map, grid, start, start, &origin.profile, None).or_else(
                    || static_segment_failure(map, grid, goal, goal, &origin.profile, None),
                )
            {
                row.status = "blocked_static_endpoint";
                row.reachable_in_static_model = Some(false);
                row.clearance_failure = Some(detail);
            } else {
                // Admit immediately before each explicit native search as well as
                // before the probe. An in-flight synchronous search is not cancelled.
                if expired() {
                    row.status = "deferred_deadline";
                    return (row, true);
                }
                let route = GridRouter::new().find_route(
                    map,
                    grid,
                    &RouteRequest::new(start, goal, &origin.profile.movement_class)
                        .with_radius(row.search_radius)
                        .with_budget(call.contract.max_search_nodes)
                        .with_allow_partial(false),
                );
                queries += 1;
                row.route_status = Some(route.status);
                row.nodes_expanded = route.nodes_expanded;
                let mut points = vec![start];
                points.extend(route.waypoints.iter().copied());
                (
                    row.candidate_waypoints,
                    row.candidate_path_length,
                    row.candidate_waypoints_truncated,
                ) = retain_candidate(&points, route.path_length, call.contract.max_waypoints);
                if points.len() + origin.prefix.len() > call.contract.max_waypoints {
                    row.status = "waypoint_limit";
                } else if matches!(
                    route.status,
                    RouteStatus::Complete | RouteStatus::AlreadyAtGoal
                ) {
                    let detail = candidate_failure(&points, goal, |a, b| {
                        static_segment_failure(map, grid, a, b, &origin.profile, None)
                    });
                    if let Some(detail) = detail {
                        row.status = "static_clearance_unverified";
                        row.clearance_failure = Some(detail);
                    } else {
                        row.status = "reachable_static_query";
                        row.reachable_in_static_model = Some(true);
                        row.path_length = Some(
                            route.path_length
                                + origin
                                    .prefix
                                    .windows(2)
                                    .map(|p| p[0].distance(p[1]))
                                    .sum::<f32>(),
                        );
                        row.waypoints = origin
                            .prefix
                            .iter()
                            .chain(points.iter())
                            .copied()
                            .map(point)
                            .collect();
                    }
                } else if route.nodes_expanded >= call.contract.max_search_nodes {
                    row.status = "search_budget_exhausted";
                } else if matches!(
                    call.contract.search_policy,
                    OpeningPathSearchPolicy::InflatedGridHalfDiagonal
                ) {
                    row.status = "inflated_search_no_verified_candidate";
                } else {
                    row.status = "unreachable_static_query";
                    row.reachable_in_static_model = Some(false);
                }
            }
            (row, false)
        },
    );
    let deferred_rows = routes
        .iter()
        .filter(|r| r.status == "deferred_deadline")
        .count();
    let finished_after_deadline = now()
        .ok()
        .map(|current| current >= call.contract.not_after_unix_seconds);
    Ok(OpeningPathEvidence {
        schema_version: 1,
        kind: "opening-layout-path-evidence",
        qualification_call: call.ordinal,
        contract_sha256: call.contract_sha256,
        inputs: input.clone(),
        source_scenario_sha256: call.contract.scenario_sha256,
        executable_sha256: call.contract.executable_sha256,
        prepared_plan_sha256: prepared.preview().plan_sha256.clone(),
        native_map_name: map.map_name.clone(),
        native_map_content_hash: map.content_hash.clone(),
        native_world_constructed: false,
        native_router_queries: queries,
        collection_complete: !stopped,
        deferred_rows,
        incomplete_reason: if stopped {
            Some(if clock_failed.get() {
                "clock_unavailable"
            } else {
                "admission_deadline"
            })
        } else {
            None
        },
        admission_deadline_unix_seconds: call.contract.not_after_unix_seconds,
        finished_after_admission_deadline: finished_after_deadline,
        metal_nodes: map.metal_nodes.len(),
        routes,
        limitations: vec![
            "Static native GridRouter/CompiledMap/OccupancyGrid query, not actual-World motion or a layout qualification receipt.",
            "Source movement masks are authoritative for this query; no passability is invented from height or an unknown movement class.",
            "Start probes use static map blockers only; builder-at-start is a geometry probe, not a spawned unit.",
            "Factory occupancy is the SOLID RECTANGLE of the rotated source footprint, not native yardmap cell layers; c/i/y/e open cells are blocked by this overapproximation. Other buildings and live mobiles are absent.",
            "Negative rows and path lengths describe that solid-rectangle projection, not native yardmap parity or live World unreachability.",
            "Own factory is excluded only along the source pad-to-goal-to-exterior prefix; ordinary routes retain its body.",
            "Clearance enumerates every mask and occupancy cell intersected by the swept collision disk using actual cell dimensions; private live World release/motion parity is unproven.",
            "Deadlines are admission checks immediately before preparation, probes and explicit route searches. In-flight synchronous preparation/search cannot be cancelled here; strict wall cutoffs belong to the owned process wrapper. Completed rows survive, remaining rows defer as unknown.",
            "Preparation may make bounded egress queries; native_router_queries counts only this diagnostic's explicit GridRouter calls.",
            "Search/waypoint limits are unknown reachability, not negative proof. AR-04/AR-06 full-run review remains separate.",
        ],
    })
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    #[test]
    fn unknown_candidate_keeps_bounded_raw_waypoints_and_length() {
        let points = [
            Vec2::new(31., 31.),
            Vec2::new(31.5, 31.),
            Vec2::new(64., 31.),
        ];
        let (saved, length, truncated) = retain_candidate(&points, 33., 2);
        assert_eq!(saved.len(), 2);
        assert_eq!(length, Some(33.));
        assert!(truncated);
        let detail = candidate_failure(&points, points[2], |a, b| {
            Some(failure("terrain_cell", a, b))
        })
        .unwrap();
        assert_eq!(detail.kind, "terrain_cell");
        assert_eq!(detail.segment_start.x, 31.);
        assert_eq!(detail.segment_end.x, 31.5);
        assert_eq!(
            saved[0].x, 31.,
            "unknown classification cannot discard raw candidate"
        );
    }
    #[test]
    fn endpoint_failure_precedes_segment_checks_and_occupants_disclose_projection() {
        let points = [Vec2::new(16., 16.), Vec2::new(24., 24.)];
        let detail = candidate_failure(&points, Vec2::new(32., 32.), |_, _| {
            panic!("mismatched endpoint is first")
        })
        .unwrap();
        assert_eq!(detail.kind, "endpoint_mismatch");
        let factory = occupant_provenance(100_004);
        assert_eq!(
            factory.provenance,
            "solid_factory_footprint_overapproximation"
        );
        assert_eq!(factory.static_blocker_index, None);
        let blocker = occupant_provenance(3);
        assert_eq!(blocker.provenance, "map_static_blocker");
        assert_eq!(blocker.static_blocker_index, Some(2));
    }
    #[test]
    fn inflated_search_is_explicit_and_does_not_change_actual_collision_radius() {
        let actual = 13.5;
        assert_eq!(contract().search_policy.radius(actual), actual);
        let inflated = OpeningPathSearchPolicy::InflatedGridHalfDiagonal.radius(actual);
        assert!((inflated - (actual + CELL * std::f32::consts::SQRT_2 * 0.5)).abs() < 0.00001);
        assert_eq!(actual, 13.5);
    }
    #[test]
    fn unknown_search_policy_is_rejected_by_pure_contract_parser() {
        let mut value = serde_json::to_value(contract()).unwrap();
        value["search_policy"] = serde_json::json!("pretend_world_parity");
        assert!(serde_json::from_value::<OpeningPathContract>(value).is_err());
    }
    #[test]
    fn negative_fixture_json_deserializes_without_native_preparation() {
        for blocked_slope in [false, true] {
            let source = serde_json::from_value::<minibar::map::MapSource>(
                super::native_fixtures::fixture_source_json(blocked_slope),
            );
            assert!(source.is_ok(), "negative fixture schema: {source:?}");
            assert!(!source.unwrap().content_hash.is_empty());
        }
    }
    fn contract() -> OpeningPathContract {
        serde_json::from_value(serde_json::json!({
            "schema_version":1,"purpose":"opening_layout_paths_v1","max_calls":1,"max_captures":0,
            "expectations":["raw native static route evidence"],"max_queries":128,"max_search_nodes":4096,
            "max_waypoints":1024,"not_after_unix_seconds":2000000000u64,
            "scenario_sha256":"a".repeat(64),"map_sha256":"b".repeat(64),"catalog_sha256":"c".repeat(64),
            "executable_sha256":"d".repeat(64),"output_path":"new-output"
        })).unwrap()
    }
    #[test]
    fn finite_explicit_path_contract_shape_is_accepted_without_query() {
        contract().validate_shape().unwrap();
    }
    #[test]
    fn missing_profile_or_unbounded_contract_is_rejected_before_query() {
        for change in 0..4 {
            let mut c = contract();
            match change {
                0 => c.max_queries = 0,
                1 => c.max_search_nodes = usize::MAX,
                2 => c.max_captures = 1,
                _ => c.map_sha256 = "missing".into(),
            }
            assert!(c.validate_shape().is_err());
        }
    }
    #[test]
    fn source_commander_and_armck_profiles_are_distinct_without_query() {
        let catalog = minibar::catalog::load_catalog(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../examples/bar-opening/inputs/catalog.json"),
        )
        .unwrap();
        let commander = profile(&catalog.units["armcom"]).unwrap();
        let builder = profile(&catalog.units["armck"]).unwrap();
        assert_eq!(
            (commander.movement_class.as_str(), commander.radius),
            ("commanderbot", 14.)
        );
        assert_eq!(
            (builder.movement_class.as_str(), builder.radius),
            ("bot2", 13.5)
        );
        let mut unknown = catalog.units["armck"].clone();
        unknown.strategic.movement_class = None;
        assert!(profile(&unknown).is_err());
    }
    #[test]
    fn blocked_pad_prefix_is_not_replaced_by_a_clear_exterior_suffix() {
        let g = factory_exit_geometry(Vec2::new(64., 64.), [4, 4], NativeFacing::South, None, 13.5);
        let obstacle = g.pad + g.direction * 24.;
        let clear = |p: Vec2| p.distance(obstacle) > 14.;
        let exterior = g.goal + g.direction * 96.;
        assert!(!sampled_segment(g.pad, g.goal, 13.5, clear));
        assert!(sampled_segment(g.goal, exterior, 13.5, clear));
        assert!(g.pad.z < g.goal.z && g.goal.z < exterior.z);
    }
    #[test]
    fn contract_and_new_output_reject_ambiguous_paths_without_registration() {
        let mut c = contract();
        c.output_path = "a/../b".into();
        assert!(c.validate_shape().is_err());
        assert!(new_output(Path::new("a/../b")).is_err());
        let mut value = serde_json::to_value(contract()).unwrap();
        value["unexpected"] = "not accepted".into();
        assert!(serde_json::from_value::<OpeningPathContract>(value).is_err());
    }
    #[test]
    fn bare_scenario_base_matches_cli_without_query() {
        assert_eq!(scenario_base(Path::new("scenario.json")), Path::new("."));
        assert_eq!(
            scenario_base(Path::new("cases/scenario.json")),
            Path::new("cases")
        );
    }
    #[test]
    fn copied_input_drift_is_refused_before_preparation() {
        let directory = std::env::temp_dir().join(format!(
            "ach-path-copy-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&directory).unwrap();
        let mut c = contract();
        c.scenario_sha256 = sha256(b"scenario");
        c.map_sha256 = sha256(b"map");
        c.catalog_sha256 = sha256(b"catalog");
        for (name, bytes) in [
            ("scenario.json", b"scenario".as_slice()),
            ("map.json", b"map".as_slice()),
            ("catalog.json", b"catalog".as_slice()),
            ("path-contract.json", b"contract".as_slice()),
        ] {
            std::fs::write(directory.join(name), bytes).unwrap();
        }
        verify_path_copies(&c, &sha256(b"contract"), &directory).unwrap();
        std::fs::write(directory.join("map.json"), b"changed").unwrap();
        let refused = verify_path_copies(&c, &sha256(b"contract"), &directory).is_err();
        for name in [
            "scenario.json",
            "map.json",
            "catalog.json",
            "path-contract.json",
        ] {
            std::fs::remove_file(directory.join(name)).unwrap();
        }
        std::fs::remove_dir(&directory).unwrap();
        assert!(
            refused,
            "mutated retained input must fail before any native preparation/query"
        );
    }
    #[test]
    fn diagonal_blocked_cell_intersects_both_same_cell_disks() {
        let g = CellGeometry {
            cols: 4,
            rows: 4,
            cell_x: 16.,
            cell_z: 16.,
        };
        for x in [31., 31.5] {
            assert!(!capsule_cells_clear(
                g,
                Vec2::new(x, 31.),
                Vec2::new(x, 31.),
                13.5,
                |c, r| (c, r) != (2, 2)
            ));
        }
    }
    #[test]
    fn anisotropic_layer_geometry_is_checked() {
        let g = CellGeometry {
            cols: 4,
            rows: 8,
            cell_x: 32.,
            cell_z: 8.,
        };
        assert!(!capsule_cells_clear(
            g,
            Vec2::new(31., 7.),
            Vec2::new(31.5, 7.),
            2.,
            |c, r| (c, r) != (1, 1)
        ));
    }
    #[test]
    fn thin_cell_between_endpoint_disks_is_still_checked() {
        let tiny = CellGeometry {
            cols: 32,
            rows: 8,
            cell_x: 0.125,
            cell_z: 0.5,
        };
        assert!(!capsule_cells_clear(
            tiny,
            Vec2::new(1., 1.),
            Vec2::new(2., 1.),
            0.1,
            |c, r| (c, r) != (12, 2)
        ));
    }
    #[test]
    fn deadline_retains_completed_and_explicit_remaining_rows() {
        let mut admissions = 0;
        let mut queries = 0;
        let (rows, incomplete) = collect_deadline_rows(
            vec![0, 1, 2],
            || {
                admissions += 1;
                admissions > 1
            },
            |id, admit| {
                if admit {
                    queries += 1;
                    ((id, "complete"), false)
                } else {
                    ((id, "deferred_deadline"), true)
                }
            },
        );
        assert_eq!(
            rows,
            vec![
                (0, "complete"),
                (1, "deferred_deadline"),
                (2, "deferred_deadline")
            ]
        );
        assert!(incomplete);
        assert_eq!(queries, 1);
    }
    #[test]
    fn expiry_during_admitted_work_latches_remaining_as_unknown() {
        let mut queries = 0;
        let (rows, incomplete) = collect_deadline_rows(
            vec![0, 1, 2],
            || false,
            |id, admit| {
                if admit {
                    queries += 1;
                    ((id, "native_result_retained"), true)
                } else {
                    ((id, "deferred_deadline"), true)
                }
            },
        );
        assert_eq!(
            rows,
            vec![
                (0, "native_result_retained"),
                (1, "deferred_deadline"),
                (2, "deferred_deadline")
            ]
        );
        assert!(incomplete);
        assert_eq!(queries, 1);
    }
    #[test]
    fn expiry_during_input_copy_prevents_preparation_admission() {
        assert!(check_admission_at(90, 100).is_ok());
        let mut prepared = false;
        if check_admission_at(101, 100).is_ok() {
            prepared = true;
        }
        assert!(
            !prepared,
            "registration-time admission must not permit preparation after copying exhausts deadline"
        );
        assert!(check_admission_at(100, 100).is_err());
    }
}

#[cfg(test)]
mod native_fixtures {
    use super::*;
    pub(super) fn fixture_source_json(blocked_slope: bool) -> serde_json::Value {
        let passable = (0..256)
            .map(|i| !blocked_slope || i % 16 != 8)
            .collect::<Vec<_>>();
        serde_json::json!({
            "source_version":1,"map_name":"explicit native negative fixture",
            "content_hash":format!("synthetic:ach-1182-negative-fixture-v2:blocked-slope={blocked_slope}"),
            "width":256,"depth":256,
            "heights":{"cols":2,"rows":2,"origin_x":0,"origin_z":0,"step_x":256,"step_z":256,"values":[0,256,0,256]},
            "passability":[{"movement_class":"bot2","cols":16,"rows":16,"cell_size_x":16,"cell_size_z":16,"passable":passable}],
            "water_level":0,"static_blockers":[],"metal_nodes":[],"continuous_metal":null,"geothermal_nodes":[],"wind_min":0,"wind_max":0,"tidal":0
        })
    }
    fn fixture(blocked_slope: bool) -> CompiledMap {
        let source = serde_json::from_value(fixture_source_json(blocked_slope)).unwrap();
        CompiledMap::compile(source).unwrap()
    }
    #[test]
    #[ignore = "requires a NEW explicit three-call opening_path_negative_fixtures_v1 native contract"]
    fn named_slope_obstacle_and_blocked_release_prefix() {
        let contract = PathBuf::from(
            std::env::var_os("ACH_OPENING_PATH_TEST_CONTRACT")
                .expect("explicit new native contract"),
        );
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&contract).unwrap()).unwrap();
        assert_eq!(value["purpose"], "opening_path_negative_fixtures_v1");
        let p = OpeningPathProfile {
            definition: "armck".into(),
            movement_class: "bot2".into(),
            radius: 13.5,
        };
        for (case, slope, wall) in [
            ("named-slope-mask", true, false),
            ("static-wall", false, true),
        ] {
            super::super::register_manifest_call(&contract, "A", case, 1, false).unwrap();
            let map = fixture(slope);
            let mut grid = base_grid(&map).unwrap();
            if wall {
                add_body(
                    &mut grid,
                    &Body {
                        id: OccupantId(1),
                        min: Vec2::new(128., 0.),
                        max: Vec2::new(144., 256.),
                    },
                )
                .unwrap();
            }
            let route = GridRouter::new().find_route(
                &map,
                &grid,
                &RouteRequest::new(Vec2::new(32., 128.), Vec2::new(224., 128.), "bot2")
                    .with_radius(p.radius)
                    .with_allow_partial(false)
                    .with_budget(4096),
            );
            assert_eq!(route.status, RouteStatus::Unreachable);
        }
        super::super::register_manifest_call(&contract, "A", "factory-blocked-prefix", 1, false)
            .unwrap();
        let map = fixture(false);
        let mut grid = base_grid(&map).unwrap();
        let own = OccupantId(100);
        add_body(
            &mut grid,
            &Body {
                id: own,
                min: Vec2::new(32., 32.),
                max: Vec2::new(96., 96.),
            },
        )
        .unwrap();
        add_body(
            &mut grid,
            &Body {
                id: OccupantId(2),
                min: Vec2::new(60., 84.),
                max: Vec2::new(68., 92.),
            },
        )
        .unwrap();
        let g = factory_exit_geometry(
            Vec2::new(64., 64.),
            [4, 4],
            NativeFacing::South,
            None,
            p.radius,
        );
        assert!(!sampled_segment(g.pad, g.goal, p.radius, |v| {
            position_clear(&map, &grid, v, &p, Some(own))
        }));
        assert!(sampled_segment(
            g.goal,
            g.goal + g.direction * 96.,
            p.radius,
            |v| position_clear(&map, &grid, v, &p, Some(own))
        ));
    }
}
