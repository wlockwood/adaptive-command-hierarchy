//! Immutable public terrain facts and bounded, engine-independent queries.
//!
//! Height samples never imply passability or a combat bonus. Explicit movement
//! masks are authoritative; dynamic units/features and native routing remain
//! separate. Validate once and reuse a borrowed service across queries.
use crate::{ActorSnapshot, Point2, Region, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

pub const TERRAIN_SCHEMA_VERSION: u32 = 1;
pub const MAX_TERRAIN_CELLS: usize = 262_144;
pub const MAX_TERRAIN_LAYERS: usize = 32;
pub const MAX_TERRAIN_TOTAL_CELLS: usize = 2_097_152;
pub const MAX_METAL_NODES: usize = 4096;
pub const MAX_TERRAIN_OBSTACLES: usize = 1024;
const MAX_ROUTE_EXPANSIONS: usize = 65_536;
/// Only the explicit missing-start-connector branch pays this shared allowance.
const MAX_START_CONNECTORS: usize = 4;
const MAX_SECONDARY_START_CONNECTORS: usize = 8;
const MAX_CONNECTOR_EXPANSIONS: usize = 8192;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElevationGrid {
    pub cols: u32,
    pub rows: u32,
    pub origin_x: f32,
    pub origin_z: f32,
    pub step_x: f32,
    pub step_z: f32,
    /// Row-major samples: values[z * cols + x]. Samples describe points.
    pub values: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementLayer {
    pub movement_class: String,
    pub cols: u32,
    pub rows: u32,
    /// Area cells start at (0,0); cell lookup floors world coordinate / size.
    pub cell_size_x: f32,
    pub cell_size_z: f32,
    pub passable: Vec<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicMetalNode {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Source-disclosed yield; not a metal/energy exchange rate.
    pub yield_value: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainKnowledge {
    pub schema_version: u32,
    pub map_size: Point2,
    pub heights: ElevationGrid,
    pub passability: Vec<MovementLayer>,
    pub metal_nodes: Vec<PublicMetalNode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainError {
    InvalidMap,
    InvalidQuery,
    UnknownMovementClass,
    UnknownThreat,
    NoRoute,
    SearchLimit,
}
impl std::fmt::Display for TerrainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for TerrainError {}

fn count(cols: u32, rows: u32) -> Option<usize> {
    let n = (cols as usize).checked_mul(rows as usize)?;
    (cols > 0 && rows > 0 && n <= MAX_TERRAIN_CELLS).then_some(n)
}
fn positive(value: f32) -> bool {
    value.is_finite() && value > 0.0
}
fn extent_equal(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5 * b.max(1.0)
}

impl TerrainKnowledge {
    /// Full validation scans every sample/mask/node. Do this once at trusted
    /// acquisition/host preparation, not for every 30 Hz actor snapshot.
    pub fn validate(&self) -> Result<(), TerrainError> {
        let invalid = TerrainError::InvalidMap;
        if self.schema_version != TERRAIN_SCHEMA_VERSION
            || !self.map_size.finite()
            || self.map_size.x <= 0.0
            || self.map_size.z <= 0.0
            || self.map_size.x > 10_000_000.0
            || self.map_size.z > 10_000_000.0
            || self.passability.len() > MAX_TERRAIN_LAYERS
            || self.metal_nodes.len() > MAX_METAL_NODES
        {
            return Err(invalid);
        }
        let h = &self.heights;
        if count(h.cols, h.rows) != Some(h.values.len())
            || !positive(h.step_x)
            || !positive(h.step_z)
            || !h.origin_x.is_finite()
            || !h.origin_z.is_finite()
            || h.origin_x < 0.0
            || h.origin_z < 0.0
            || h.values
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 10_000_000.0)
        {
            return Err(invalid);
        }
        let hx = f64::from(h.origin_x) + f64::from(h.cols - 1) * f64::from(h.step_x);
        let hz = f64::from(h.origin_z) + f64::from(h.rows - 1) * f64::from(h.step_z);
        if hx > f64::from(self.map_size.x) || hz > f64::from(self.map_size.z) {
            return Err(invalid);
        }
        let mut total = h.values.len();
        let mut classes = BTreeSet::new();
        for layer in &self.passability {
            if count(layer.cols, layer.rows) != Some(layer.passable.len())
                || layer.movement_class.is_empty()
                || layer.movement_class.len() > 128
                || !classes.insert(&layer.movement_class)
                || !positive(layer.cell_size_x)
                || !positive(layer.cell_size_z)
                || !extent_equal(
                    f64::from(layer.cols) * f64::from(layer.cell_size_x),
                    f64::from(self.map_size.x),
                )
                || !extent_equal(
                    f64::from(layer.rows) * f64::from(layer.cell_size_z),
                    f64::from(self.map_size.z),
                )
            {
                return Err(invalid);
            }
            total = total.checked_add(layer.passable.len()).ok_or(invalid)?;
            if total > MAX_TERRAIN_TOTAL_CELLS {
                return Err(invalid);
            }
        }
        for node in &self.metal_nodes {
            if !node.x.is_finite()
                || !node.y.is_finite()
                || !node.z.is_finite()
                || !node.yield_value.is_finite()
                || node.x < 0.0
                || node.z < 0.0
                || node.x > self.map_size.x
                || node.z > self.map_size.z
                || node.yield_value < 0.0
            {
                return Err(invalid);
            }
        }
        Ok(())
    }

    /// Validates once for this immutable borrow. Retain the service for a batch
    /// of queries; recreating it repeats full validation by design.
    pub fn service(&self) -> Result<TerrainService<'_>, TerrainError> {
        self.validate()?;
        Ok(TerrainService { map: self })
    }

    /// O(1) bilinear elevation lookup without repeating full map validation.
    pub fn elevation_at(&self, point: Point2) -> Option<f32> {
        if !point.finite()
            || point.x < 0.0
            || point.z < 0.0
            || point.x > self.map_size.x
            || point.z > self.map_size.z
        {
            return None;
        }
        let h = &self.heights;
        if h.cols == 0
            || h.rows == 0
            || !positive(h.step_x)
            || !positive(h.step_z)
            || !h.origin_x.is_finite()
            || !h.origin_z.is_finite()
            || (h.cols as usize).checked_mul(h.rows as usize) != Some(h.values.len())
        {
            return None;
        }
        let x = (f64::from(point.x) - f64::from(h.origin_x)) / f64::from(h.step_x);
        let z = (f64::from(point.z) - f64::from(h.origin_z)) / f64::from(h.step_z);
        if x < 0.0 || z < 0.0 || x > f64::from(h.cols - 1) || z > f64::from(h.rows - 1) {
            return None;
        }
        let x0 = x.floor() as usize;
        let z0 = z.floor() as usize;
        let x1 = (x0 + 1).min(h.cols as usize - 1);
        let z1 = (z0 + 1).min(h.rows as usize - 1);
        let tx = x - x0 as f64;
        let tz = z - z0 as f64;
        let v = |cx: usize, cz: usize| f64::from(h.values[cz * h.cols as usize + cx]);
        let value = (v(x0, z0) * (1.0 - tx) + v(x1, z0) * tx) * (1.0 - tz)
            + (v(x0, z1) * (1.0 - tx) + v(x1, z1) * tx) * tz;
        value.is_finite().then_some(value as f32)
    }

    /// O(1) passability cell lookup without repeating full map validation.
    pub fn cell_passable_at(&self, class: &str, point: Point2) -> Option<bool> {
        if !point.finite() {
            return None;
        }
        let layer = self
            .passability
            .iter()
            .find(|l| l.movement_class == class)?;
        if !positive(layer.cell_size_x)
            || !positive(layer.cell_size_z)
            || (layer.cols as usize).checked_mul(layer.rows as usize) != Some(layer.passable.len())
        {
            return None;
        }
        let cell = cell(layer, point)?;
        layer
            .passable
            .get(cell.row as usize * layer.cols as usize + cell.col as usize)
            .copied()
    }
}

/// A legal contact-derived route penalty. Private fields prevent a caller
/// constructing referee threat geometry through this public API.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DisclosedThreat {
    source: UnitId,
    observed_at: Tick,
    center: Point2,
    radius: f32,
    penalty_per_world_unit: f32,
}
impl DisclosedThreat {
    pub fn from_contact(
        snapshot: &ActorSnapshot,
        source: UnitId,
        penalty_per_world_unit: f32,
    ) -> Result<Self, TerrainError> {
        if !penalty_per_world_unit.is_finite() || penalty_per_world_unit < 0.0 {
            return Err(TerrainError::InvalidQuery);
        }
        let contact = snapshot
            .current_contacts()
            .find(|c| c.id == source)
            .ok_or(TerrainError::UnknownThreat)?;
        let profile = snapshot
            .profile_for_contact(contact)
            .ok_or(TerrainError::UnknownThreat)?;
        let radius = profile.range + contact.position_error;
        if !contact.position.finite()
            || !radius.is_finite()
            || profile.range < 0.0
            || contact.position_error < 0.0
        {
            return Err(TerrainError::InvalidQuery);
        }
        Ok(Self {
            source,
            observed_at: snapshot.tick,
            center: contact.position,
            radius,
            penalty_per_world_unit,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridCell {
    pub col: u32,
    pub row: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TerrainRoute {
    pub waypoints: Vec<Point2>,
    pub cells: Vec<GridCell>,
    pub length: f64,
    pub straight_line_distance: f64,
    pub detour_ratio: f64,
    pub threat_cost: f64,
    pub weighted_cost: f64,
    pub expanded: usize,
}

/// Actor-known own static-body geometry for one local query. Callers supply
/// only disclosed own bodies; the service has no access to hidden occupancy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainObstacle {
    pub center: Point2,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HighGroundCandidate {
    pub position: Point2,
    pub elevation: f32,
    pub local_relief: f32,
    pub known_neighbors: u8,
}

/// Local axial spans and one-step exits, not a global bottleneck proof.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChokeDiagnostics {
    pub cell: GridCell,
    pub body_clear: bool,
    pub axial_passable_width_x: f32,
    pub axial_passable_width_z: f32,
    pub exits: Vec<GridCell>,
}

pub struct TerrainService<'a> {
    map: &'a TerrainKnowledge,
}

impl TerrainService<'_> {
    pub fn elevation(&self, point: Point2) -> Option<f32> {
        self.map.elevation_at(point)
    }

    fn layer(&self, class: &str) -> Result<&MovementLayer, TerrainError> {
        self.map
            .passability
            .iter()
            .find(|l| l.movement_class == class)
            .ok_or(TerrainError::UnknownMovementClass)
    }

    /// None means missing movement class, never assumed passable. Map-edge and
    /// blocked-cell clearance are conservative circular-body static geometry.
    pub fn passable(
        &self,
        class: &str,
        point: Point2,
        radius: f32,
    ) -> Result<Option<bool>, TerrainError> {
        query(point, radius)?;
        Ok(self
            .map
            .passability
            .iter()
            .find(|l| l.movement_class == class)
            .map(|l| self.segment_clear(l, point, point, radius)))
    }

    /// Full circular-body clearance along a straight public-map segment.
    /// Missing classes remain unknown. This does not test dynamic occupancy,
    /// threat rings or tactical permission; the caller must retain those guards.
    pub(crate) fn segment_passable(
        &self,
        class: &str,
        start: Point2,
        end: Point2,
        radius: f32,
    ) -> Result<Option<bool>, TerrainError> {
        self.segment_with_obstacles_passable(class, start, end, radius, &[])
    }

    /// Full circular-body clearance against public terrain and supplied own
    /// static bodies. Tangency is blocked. Missing movement classes stay unknown.
    /// Obstacles are query-local and never modify the immutable terrain map.
    pub fn segment_with_obstacles_passable(
        &self,
        class: &str,
        start: Point2,
        end: Point2,
        radius: f32,
        obstacles: &[TerrainObstacle],
    ) -> Result<Option<bool>, TerrainError> {
        query(start, radius)?;
        query(end, radius)?;
        validate_obstacles(obstacles)?;
        Ok(self
            .map
            .passability
            .iter()
            .find(|layer| layer.movement_class == class)
            .map(|layer| self.segment_with_obstacles_clear(layer, start, end, radius, obstacles)))
    }

    fn segment_with_obstacles_clear(
        &self,
        layer: &MovementLayer,
        start: Point2,
        end: Point2,
        radius: f32,
        obstacles: &[TerrainObstacle],
    ) -> bool {
        self.segment_clear(layer, start, end, radius)
            && obstacles.iter().all(|obstacle| {
                let clearance = f64::from(radius) + f64::from(obstacle.radius);
                segment_point_distance2(start, end, obstacle.center) > clearance * clearance
            })
    }

    fn segment_clear(
        &self,
        layer: &MovementLayer,
        start: Point2,
        end: Point2,
        radius: f32,
    ) -> bool {
        let r = f64::from(radius);
        let size = self.map.map_size;
        if [start, end].iter().any(|p| {
            p.x < radius
                || p.z < radius
                || f64::from(p.x) + r > f64::from(size.x)
                || f64::from(p.z) + r > f64::from(size.z)
                || p.x >= size.x
                || p.z >= size.z
        }) {
            return false;
        }
        if cell(layer, start).is_none() || cell(layer, end).is_none() {
            return false;
        }
        // Include lower-edge tangencies as well as upper-edge tangencies;
        // ordinary floor on the lower bound would be asymmetric when mirrored.
        let x0 = (((start.x.min(end.x) - radius) / layer.cell_size_x).ceil() - 1.0).max(0.0) as u32;
        let z0 = (((start.z.min(end.z) - radius) / layer.cell_size_z).ceil() - 1.0).max(0.0) as u32;
        let x1 = (((start.x.max(end.x) + radius) / layer.cell_size_x).floor() as u32)
            .min(layer.cols - 1);
        let z1 = (((start.z.max(end.z) + radius) / layer.cell_size_z).floor() as u32)
            .min(layer.rows - 1);
        for row in z0..=z1 {
            for col in x0..=x1 {
                if layer.passable[(row * layer.cols + col) as usize] {
                    continue;
                }
                let min = (
                    f64::from(col) * f64::from(layer.cell_size_x),
                    f64::from(row) * f64::from(layer.cell_size_z),
                );
                let max = (
                    min.0 + f64::from(layer.cell_size_x),
                    min.1 + f64::from(layer.cell_size_z),
                );
                if segment_rectangle_distance2(start, end, min, max) <= r * r {
                    return false;
                }
            }
        }
        true
    }

    /// Cardinal grid search forbids diagonal corner cutting. Native dynamic
    /// occupancy, speed/turning, line of fire and timing are not predicted.
    pub fn route(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
    ) -> Result<TerrainRoute, TerrainError> {
        self.route_with_obstacles(class, start, goal, radius, threats, &[])
    }

    /// Bounded cardinal grid search with query-local own static-body circles.
    /// Every endpoint, cell connector and edge clears the complete body corridor.
    /// Like `route`, this is conservative cell-center routing, not a continuous
    /// geometry planner: a blocked required cell center can yield `NoRoute`.
    pub fn route_with_obstacles(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
        obstacles: &[TerrainObstacle],
    ) -> Result<TerrainRoute, TerrainError> {
        self.route_search(
            class,
            start,
            goal,
            radius,
            threats,
            obstacles,
            |_, _| true,
            false,
            false,
            &[],
            &[],
            &std::cell::Cell::new(0),
        )
    }

    /// Searches only edges and endpoint connectors accepted by the caller's
    /// segment guard, in addition to terrain/body clearance. This lets a caller
    /// retain an original mission origin or firing ring throughout the search.
    /// The predicate must be stable for this query and validate the entire
    /// directed segment, rather than only its destination. Search/storage bounds
    /// match `route_with_obstacles`. If a required endpoint connector is blocked,
    /// tries at most 24 neighboring centers within two cells on each axis.
    /// These fallback connectors retain full segment checks and are priced with
    /// their physical length and disclosed threat cost in the shortest search.
    /// A cardinal `NoRoute` retries once with eight neighbors, checking the full
    /// body corridor on diagonals. Existing successful cardinal routes are kept.
    /// Each pass has the existing expansion bound; `SearchLimit` is final.
    #[allow(clippy::too_many_arguments)]
    pub fn route_with_constraints<F>(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
        obstacles: &[TerrainObstacle],
        allows_segment: F,
    ) -> Result<TerrainRoute, TerrainError>
    where
        F: Fn(Point2, Point2) -> bool,
    {
        self.route_with_constraints_and_start_connectors(
            class, start, goal, radius, threats, obstacles, &[], allows_segment,
        )
    }

    /// An explicit bounded repair for an empty original start-connector set.
    /// At most four nominated first vertices may connect to the same grid.
    /// Every prefix and connector retains both terrain and caller segment
    /// checks, and its complete cost/path participates in search. Existing
    /// successful endpoint connections never consult the nominations.
    /// The new branch shares 8192 actual expansions across both search modes;
    /// normal/empty-list queries retain the original per-pass backend bound.
    #[allow(clippy::too_many_arguments)]
    pub fn route_with_constraints_and_start_connectors<F>(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
        obstacles: &[TerrainObstacle],
        start_connectors: &[Point2],
        allows_segment: F,
    ) -> Result<TerrainRoute, TerrainError>
    where
        F: Fn(Point2, Point2) -> bool,
    {
        self.route_with_constraints_and_start_connector_fallbacks(
            class, start, goal, radius, threats, obstacles, start_connectors, &[], allows_segment,
        )
    }

    /// A second bounded vocabulary, consulted only when the original start
    /// cells AND all four primary nominations produce no grid connection.
    /// No old positive is displaced; every prefix retains the same full guard,
    /// cost and shared8192 expansion allowance. Secondary vertices are first
    /// vertices, never unchecked chains through primary nominations.
    #[allow(clippy::too_many_arguments)]
    pub fn route_with_constraints_and_start_connector_fallbacks<F>(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
        obstacles: &[TerrainObstacle],
        start_connectors: &[Point2],
        secondary_start_connectors: &[Point2],
        allows_segment: F,
    ) -> Result<TerrainRoute, TerrainError>
    where
        F: Fn(Point2, Point2) -> bool,
    {
        if start_connectors.len() > MAX_START_CONNECTORS
            || start_connectors.iter().any(|p| !p.finite())
            || secondary_start_connectors.len() > MAX_SECONDARY_START_CONNECTORS
            || secondary_start_connectors.iter().any(|p| !p.finite())
        {
            return Err(TerrainError::InvalidQuery);
        }
        let connector_expansions = std::cell::Cell::new(0);
        let cardinal = self.route_search(
            class,
            start,
            goal,
            radius,
            threats,
            obstacles,
            &allows_segment,
            true,
            false,
            start_connectors,
            secondary_start_connectors,
            &connector_expansions,
        );
        if cardinal == Err(TerrainError::NoRoute) {
            self.route_search(
                class,
                start,
                goal,
                radius,
                threats,
                obstacles,
                allows_segment,
                true,
                true,
                start_connectors,
                secondary_start_connectors,
                &connector_expansions,
            )
        } else {
            cardinal
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn route_search<F>(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
        obstacles: &[TerrainObstacle],
        allows_segment: F,
        allow_endpoint_fallback: bool,
        allow_diagonal: bool,
        start_connectors: &[Point2],
        secondary_start_connectors: &[Point2],
        connector_expansions: &std::cell::Cell<usize>,
    ) -> Result<TerrainRoute, TerrainError>
    where
        F: Fn(Point2, Point2) -> bool,
    {
        let _profile = crate::stage_profile::scope(crate::stage_profile::Stage::RouteSearch);
        query(start, radius)?;
        query(goal, radius)?;
        validate_obstacles(obstacles)?;
        if threats.len() > 256 {
            return Err(TerrainError::InvalidQuery);
        }
        let layer = self.layer(class)?;
        if !self.segment_with_obstacles_clear(layer, start, start, radius, obstacles)
            || !self.segment_with_obstacles_clear(layer, goal, goal, radius, obstacles)
        {
            return Err(TerrainError::NoRoute);
        }
        let from = cell(layer, start).ok_or(TerrainError::NoRoute)?;
        let to = cell(layer, goal).ok_or(TerrainError::NoRoute)?;
        if from == to
            && self.segment_with_obstacles_clear(layer, start, goal, radius, obstacles)
            && allows_segment(start, goal)
        {
            return Ok(route_facts(vec![start, goal], vec![from], 0, threats));
        }
        let endpoint_cells = |point: Point2, own: GridCell, outgoing: bool| {
            let connects = |candidate| {
                let center = cell_center(layer, candidate);
                let (a, b) = if outgoing {
                    (point, center)
                } else {
                    (center, point)
                };
                self.segment_with_obstacles_clear(layer, a, b, radius, obstacles)
                    && allows_segment(a, b)
            };
            if connects(own) {
                return vec![own];
            }
            let mut candidates = vec![];
            if allow_endpoint_fallback {
                for row in own.row.saturating_sub(2)..=(own.row + 2).min(layer.rows - 1) {
                    for col in own.col.saturating_sub(2)..=(own.col + 2).min(layer.cols - 1) {
                        let candidate = GridCell { col, row };
                        if candidate != own && connects(candidate) {
                            candidates.push(candidate);
                        }
                    }
                }
            }
            candidates
        };
        let from_cells = endpoint_cells(start, from, true);
        let mut from_paths: Vec<_> = from_cells.iter().map(|&cell| (cell, None)).collect();
        // Never replace a usable original connector or introduce a new owner
        // predicate. The caller supplies nominations, not accepted waypoints.
        if from_paths.is_empty() {
            for &connector in start_connectors {
                if connector == start
                    || !self.segment_with_obstacles_clear(layer, start, connector, radius, obstacles)
                    || !allows_segment(start, connector)
                {
                    continue;
                }
                let Some(at) = cell(layer, connector) else { continue; };
                from_paths.extend(endpoint_cells(connector, at, true).into_iter()
                    .map(|cell| (cell, Some(connector))));
            }
        }
        // Only complete absence of a primary connection opens the second
        // tier. A primary route search failure is not another connector retry.
        if from_paths.is_empty() {
            for &connector in secondary_start_connectors {
                if connector == start
                    || !self.segment_with_obstacles_clear(layer, start, connector, radius, obstacles)
                    || !allows_segment(start, connector)
                {
                    continue;
                }
                let Some(at) = cell(layer, connector) else { continue; };
                from_paths.extend(endpoint_cells(connector, at, true).into_iter()
                    .map(|cell| (cell, Some(connector))));
            }
        }
        let to_cells = endpoint_cells(goal, to, false);
        if from_paths.is_empty() || to_cells.is_empty() {
            return Err(TerrainError::NoRoute);
        }
        let connector_fallback = from_cells.is_empty();
        let fallback = connector_fallback || from_cells != [from] || to_cells != [to];
        let count = layer.passable.len();
        // A synthetic final node makes terminal connector costs part of Dijkstra
        // ordering. Strict queries retain the original single-goal early return.
        let search_count = count + usize::from(fallback);
        let mut scores = vec![f64::INFINITY; search_count];
        let mut previous = vec![usize::MAX; search_count];
        let last = index(layer, to);
        let mut heap = BinaryHeap::new();
        let mut prefixes = BTreeMap::new();
        for (source, connector) in from_paths {
            let first = index(layer, source);
            let center = cell_center(layer, source);
            let cost = if let Some(connector) = connector {
                distance(start, connector) + threat_cost(start, connector, threats)
                    + distance(connector, center) + threat_cost(connector, center, threats)
            } else if fallback {
                distance(start, center) + threat_cost(start, center, threats)
            } else {
                0.0
            };
            if cost < scores[first] {
                scores[first] = cost;
                if let Some(connector) = connector { prefixes.insert(first, connector); }
                heap.push(SearchNode { cost, index: first });
            }
        }
        // Candidate enumeration is row-major, hence sorted by cell index.
        let goals: Vec<_> = to_cells
            .into_iter()
            .map(|destination| {
                let center = cell_center(layer, destination);
                (
                    index(layer, destination),
                    distance(center, goal) + threat_cost(center, goal, threats),
                )
            })
            .collect();
        let mut expanded = 0;
        while let Some(node) = heap.pop() {
            if node.cost > scores[node.index] {
                continue;
            }
            let completed = if fallback {
                node.index == count
            } else {
                node.index == last
            };
            if !(fallback && completed) {
                if connector_fallback {
                    let spent = connector_expansions.get();
                    if spent >= MAX_CONNECTOR_EXPANSIONS {
                        return Err(TerrainError::SearchLimit);
                    }
                    connector_expansions.set(spent + 1);
                }
                expanded += 1;
                if expanded > MAX_ROUTE_EXPANSIONS {
                    return Err(TerrainError::SearchLimit);
                }
            }
            if completed {
                let mut cells = vec![];
                let mut at = if fallback { previous[count] } else { last };
                loop {
                    cells.push(GridCell {
                        col: at as u32 % layer.cols,
                        row: at as u32 / layer.cols,
                    });
                    if previous[at] == usize::MAX {
                        break;
                    }
                    at = previous[at];
                }
                cells.reverse();
                let mut points = vec![start];
                if let Some(&connector) = prefixes.get(&at)
                    && points.last() != Some(&connector)
                {
                    points.push(connector);
                }
                for c in &cells {
                    let p = cell_center(layer, *c);
                    if points.last() != Some(&p) {
                        points.push(p);
                    }
                }
                if points.last() != Some(&goal) {
                    points.push(goal);
                }
                return Ok(route_facts(points, cells,
                    if connector_fallback { connector_expansions.get() } else { expanded }, threats));
            }
            if fallback
                && let Ok(goal_index) = goals.binary_search_by_key(&node.index, |entry| entry.0)
            {
                let cost = node.cost + goals[goal_index].1;
                if cost < scores[count] {
                    scores[count] = cost;
                    previous[count] = node.index;
                    heap.push(SearchNode { cost, index: count });
                }
            }
            let here = GridCell {
                col: node.index as u32 % layer.cols,
                row: node.index as u32 / layer.cols,
            };
            let origin = cell_center(layer, here);
            let mut next_cells = neighbors(layer, here);
            if allow_diagonal {
                for dz in [-1i64, 1] {
                    for dx in [-1i64, 1] {
                        let col = i64::from(here.col) + dx;
                        let row = i64::from(here.row) + dz;
                        if col >= 0
                            && row >= 0
                            && col < i64::from(layer.cols)
                            && row < i64::from(layer.rows)
                        {
                            next_cells.push(GridCell {
                                col: col as u32,
                                row: row as u32,
                            });
                        }
                    }
                }
            }
            for next in next_cells {
                let destination = cell_center(layer, next);
                if !self.segment_with_obstacles_clear(layer, origin, destination, radius, obstacles)
                    || !allows_segment(origin, destination)
                {
                    continue;
                }
                let cost = node.cost
                    + distance(origin, destination)
                    + threat_cost(origin, destination, threats);
                let n = index(layer, next);
                if cost < scores[n] {
                    scores[n] = cost;
                    previous[n] = node.index;
                    heap.push(SearchNode { cost, index: n });
                }
            }
        }
        Err(TerrainError::NoRoute)
    }

    /// Always includes the shortest static grid route; adds a distinct legal
    /// risk-weighted route when supplied evidence changes the path. Returned
    /// physical length/detour exposes the price of the alternative.
    pub fn route_candidates(
        &self,
        class: &str,
        start: Point2,
        goal: Point2,
        radius: f32,
        threats: &[DisclosedThreat],
    ) -> Result<Vec<TerrainRoute>, TerrainError> {
        let baseline = self.route(class, start, goal, radius, &[])?;
        let mut routes = vec![route_facts(
            baseline.waypoints,
            baseline.cells,
            baseline.expanded,
            threats,
        )];
        if !threats.is_empty() {
            let alternative = self.route(class, start, goal, radius, threats)?;
            if alternative.waypoints != routes[0].waypoints {
                routes.push(alternative);
            }
        }
        Ok(routes)
    }

    /// Enumerates locally higher, statically reachable-body sample positions.
    /// This does not claim route reachability, tactical superiority or bonus damage.
    pub fn high_ground_candidates(
        &self,
        class: &str,
        region: Region,
        radius: f32,
        limit: usize,
    ) -> Result<Vec<HighGroundCandidate>, TerrainError> {
        query(region.center, radius)?;
        if !region.valid() || limit == 0 || limit > 128 {
            return Err(TerrainError::InvalidQuery);
        }
        let layer = self.layer(class)?;
        let h = &self.map.heights;
        let mut facts = vec![];
        for row in 0..h.rows {
            for col in 0..h.cols {
                let point = Point2::new(
                    h.origin_x + col as f32 * h.step_x,
                    h.origin_z + row as f32 * h.step_z,
                );
                if !region.contains(point) || !self.segment_clear(layer, point, point, radius) {
                    continue;
                }
                let value = h.values[(row * h.cols + col) as usize];
                let mut count = 0u8;
                let mut sum = 0.0f64;
                let mut higher = false;
                for dz in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let x = i64::from(col) + dx;
                        let z = i64::from(row) + dz;
                        if (dx == 0 && dz == 0)
                            || x < 0
                            || z < 0
                            || x >= i64::from(h.cols)
                            || z >= i64::from(h.rows)
                        {
                            continue;
                        }
                        let neighbor = h.values[(z as u32 * h.cols + x as u32) as usize];
                        higher |= neighbor > value;
                        sum += f64::from(neighbor);
                        count += 1;
                    }
                }
                if count > 0 && !higher && f64::from(value) > sum / f64::from(count) {
                    facts.push(HighGroundCandidate {
                        position: point,
                        elevation: value,
                        local_relief: (f64::from(value) - sum / f64::from(count)) as f32,
                        known_neighbors: count,
                    });
                }
            }
        }
        facts.sort_by(|a, b| {
            b.elevation
                .total_cmp(&a.elevation)
                .then(b.local_relief.total_cmp(&a.local_relief))
                .then(a.position.x.total_cmp(&b.position.x))
                .then(a.position.z.total_cmp(&b.position.z))
        });
        facts.truncate(limit);
        Ok(facts)
    }

    pub fn choke_diagnostics(
        &self,
        class: &str,
        point: Point2,
        radius: f32,
    ) -> Result<ChokeDiagnostics, TerrainError> {
        query(point, radius)?;
        let layer = self.layer(class)?;
        let at = cell(layer, point).ok_or(TerrainError::InvalidQuery)?;
        let open = |c: GridCell| layer.passable[index(layer, c)];
        let mut widths = [0u32; 2];
        if open(at) {
            for (axis, width) in widths.iter_mut().enumerate() {
                *width = 1;
                for sign in [-1i64, 1] {
                    let mut x = i64::from(at.col);
                    let mut z = i64::from(at.row);
                    loop {
                        if axis == 0 {
                            x += sign;
                        } else {
                            z += sign;
                        }
                        if x < 0
                            || z < 0
                            || x >= i64::from(layer.cols)
                            || z >= i64::from(layer.rows)
                            || !open(GridCell {
                                col: x as u32,
                                row: z as u32,
                            })
                        {
                            break;
                        }
                        *width += 1;
                    }
                }
            }
        }
        let body_clear = self.segment_clear(layer, point, point, radius);
        let exits = if body_clear {
            neighbors(layer, at)
                .into_iter()
                .filter(|c| self.segment_clear(layer, point, cell_center(layer, *c), radius))
                .collect()
        } else {
            vec![]
        };
        Ok(ChokeDiagnostics {
            cell: at,
            body_clear,
            axial_passable_width_x: widths[0] as f32 * layer.cell_size_x,
            axial_passable_width_z: widths[1] as f32 * layer.cell_size_z,
            exits,
        })
    }
}

fn query(point: Point2, radius: f32) -> Result<(), TerrainError> {
    if point.finite() && radius.is_finite() && radius >= 0.0 {
        Ok(())
    } else {
        Err(TerrainError::InvalidQuery)
    }
}
fn validate_obstacles(obstacles: &[TerrainObstacle]) -> Result<(), TerrainError> {
    if obstacles.len() > MAX_TERRAIN_OBSTACLES
        || obstacles.iter().any(|obstacle| {
            !obstacle.center.finite() || !obstacle.radius.is_finite() || obstacle.radius < 0.0
        })
    {
        Err(TerrainError::InvalidQuery)
    } else {
        Ok(())
    }
}

fn segment_point_distance2(start: Point2, end: Point2, point: Point2) -> f64 {
    let dx = f64::from(end.x) - f64::from(start.x);
    let dz = f64::from(end.z) - f64::from(start.z);
    let px = f64::from(point.x) - f64::from(start.x);
    let pz = f64::from(point.z) - f64::from(start.z);
    let length2 = dx * dx + dz * dz;
    let t = if length2 > 0.0 {
        ((px * dx + pz * dz) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (px - t * dx).powi(2) + (pz - t * dz).powi(2)
}
fn index(layer: &MovementLayer, cell: GridCell) -> usize {
    (cell.row * layer.cols + cell.col) as usize
}
fn cell(layer: &MovementLayer, point: Point2) -> Option<GridCell> {
    if point.x < 0.0 || point.z < 0.0 {
        return None;
    }
    let col = (point.x / layer.cell_size_x).floor() as u32;
    let row = (point.z / layer.cell_size_z).floor() as u32;
    (col < layer.cols && row < layer.rows).then_some(GridCell { col, row })
}
fn cell_center(layer: &MovementLayer, cell: GridCell) -> Point2 {
    Point2::new(
        (cell.col as f32 + 0.5) * layer.cell_size_x,
        (cell.row as f32 + 0.5) * layer.cell_size_z,
    )
}
fn neighbors(layer: &MovementLayer, cell: GridCell) -> Vec<GridCell> {
    let mut cells = vec![];
    if cell.col > 0 {
        cells.push(GridCell {
            col: cell.col - 1,
            row: cell.row,
        });
    }
    if cell.col + 1 < layer.cols {
        cells.push(GridCell {
            col: cell.col + 1,
            row: cell.row,
        });
    }
    if cell.row > 0 {
        cells.push(GridCell {
            col: cell.col,
            row: cell.row - 1,
        });
    }
    if cell.row + 1 < layer.rows {
        cells.push(GridCell {
            col: cell.col,
            row: cell.row + 1,
        });
    }
    cells
}
fn distance(a: Point2, b: Point2) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.z) - f64::from(b.z))
}

#[derive(Clone, Copy, PartialEq)]
struct SearchNode {
    cost: f64,
    index: usize,
}
impl Eq for SearchNode {}
impl PartialOrd for SearchNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for SearchNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then(other.index.cmp(&self.index))
    }
}

fn route_facts(
    waypoints: Vec<Point2>,
    cells: Vec<GridCell>,
    expanded: usize,
    threats: &[DisclosedThreat],
) -> TerrainRoute {
    let length = waypoints
        .windows(2)
        .map(|p| distance(p[0], p[1]))
        .sum::<f64>();
    let threat_cost = waypoints
        .windows(2)
        .map(|p| threat_cost(p[0], p[1], threats))
        .sum();
    let straight_line_distance = waypoints
        .first()
        .zip(waypoints.last())
        .map_or(0.0, |(a, b)| distance(*a, *b));
    TerrainRoute {
        waypoints,
        cells,
        length,
        straight_line_distance,
        detour_ratio: if straight_line_distance > 0.0 {
            length / straight_line_distance
        } else {
            1.0
        },
        threat_cost,
        weighted_cost: length + threat_cost,
        expanded,
    }
}

/// Prices fixed path geometry against the supplied current disclosed threats,
/// without searching or changing waypoints. No map/class claim is inferred.
/// Work is bounded to the maximum route waypoint count and 256 threats.
pub fn path_threat_cost(
    waypoints: &[Point2],
    threats: &[DisclosedThreat],
) -> Result<f64, TerrainError> {
    if waypoints.len() > MAX_ROUTE_EXPANSIONS + 2
        || threats.len() > 256
        || waypoints.iter().any(|point| !point.finite())
    {
        return Err(TerrainError::InvalidQuery);
    }
    let cost: f64 = waypoints
        .windows(2)
        .map(|pair| threat_cost(pair[0], pair[1], threats))
        .sum();
    if cost.is_finite() {
        Ok(cost)
    } else {
        Err(TerrainError::InvalidQuery)
    }
}

fn threat_cost(start: Point2, end: Point2, threats: &[DisclosedThreat]) -> f64 {
    let dx = f64::from(end.x) - f64::from(start.x);
    let dz = f64::from(end.z) - f64::from(start.z);
    let a = dx * dx + dz * dz;
    if a <= 0.0 {
        return 0.0;
    }
    threats
        .iter()
        .map(|t| {
            let x = f64::from(start.x) - f64::from(t.center.x);
            let z = f64::from(start.z) - f64::from(t.center.z);
            let b = 2.0 * (x * dx + z * dz);
            let c = x * x + z * z - f64::from(t.radius).powi(2);
            let discriminant = b * b - 4.0 * a * c;
            if discriminant <= 0.0 {
                return 0.0;
            }
            let lo = ((-b - discriminant.sqrt()) / (2.0 * a)).clamp(0.0, 1.0);
            let hi = ((-b + discriminant.sqrt()) / (2.0 * a)).clamp(0.0, 1.0);
            (hi - lo).max(0.0) * a.sqrt() * f64::from(t.penalty_per_world_unit)
        })
        .sum()
}

fn segment_rectangle_distance2(
    start: Point2,
    end: Point2,
    min: (f64, f64),
    max: (f64, f64),
) -> f64 {
    let a = (f64::from(start.x), f64::from(start.z));
    let b = (f64::from(end.x), f64::from(end.z));
    let delta = (b.0 - a.0, b.1 - a.1);
    let mut lo = 0.0f64;
    let mut hi = 1.0f64;
    let mut intersects = true;
    for (origin, direction, lower, upper) in
        [(a.0, delta.0, min.0, max.0), (a.1, delta.1, min.1, max.1)]
    {
        if direction == 0.0 {
            if origin < lower || origin > upper {
                intersects = false;
                break;
            }
        } else {
            let x = (lower - origin) / direction;
            let y = (upper - origin) / direction;
            lo = lo.max(x.min(y));
            hi = hi.min(x.max(y));
            if lo > hi {
                intersects = false;
                break;
            }
        }
    }
    if intersects {
        return 0.0;
    }
    let point_rect = |p: (f64, f64)| {
        (p.0 - p.0.clamp(min.0, max.0)).powi(2) + (p.1 - p.1.clamp(min.1, max.1)).powi(2)
    };
    let mut best = point_rect(a).min(point_rect(b));
    let length2 = delta.0 * delta.0 + delta.1 * delta.1;
    for corner in [
        (min.0, min.1),
        (min.0, max.1),
        (max.0, min.1),
        (max.0, max.1),
    ] {
        let t = if length2 > 0.0 {
            (((corner.0 - a.0) * delta.0 + (corner.1 - a.1) * delta.1) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        best = best
            .min((corner.0 - a.0 - t * delta.0).powi(2) + (corner.1 - a.1 - t * delta.1).powi(2));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_terrain() -> TerrainKnowledge {
        TerrainKnowledge {
            schema_version: TERRAIN_SCHEMA_VERSION,
            map_size: Point2::new(256.0, 256.0),
            heights: ElevationGrid {
                cols: 3,
                rows: 3,
                origin_x: 0.0,
                origin_z: 0.0,
                step_x: 128.0,
                step_z: 128.0,
                values: vec![0.0, 10.0, 20.0, 30.0, 60.0, 90.0, 40.0, 80.0, 120.0],
            },
            passability: vec![MovementLayer {
                movement_class: "BOT".into(),
                cols: 4,
                rows: 4,
                cell_size_x: 64.0,
                cell_size_z: 64.0,
                passable: vec![
                    true, true, true, true, //
                    true, false, true, true, //
                    true, true, false, true, //
                    true, true, true, true,
                ],
            }],
            metal_nodes: Vec::new(),
        }
    }

    #[test]
    fn elevation_at_matches_terrain_service_across_interior_boundary_and_oob() {
        let terrain = sample_terrain();
        let service = terrain.service().unwrap();
        let probes = [
            Point2::new(0.0, 0.0),
            Point2::new(64.0, 64.0),
            Point2::new(128.0, 128.0),
            Point2::new(192.0, 192.0),
            Point2::new(256.0, 256.0),
            Point2::new(-1.0, 64.0),
            Point2::new(64.0, 257.0),
            Point2::new(f32::NAN, 64.0),
        ];
        for p in probes {
            assert_eq!(terrain.elevation_at(p), service.elevation(p));
        }
    }

    #[test]
    fn cell_passable_at_handles_passable_blocked_unknown_and_oob() {
        let terrain = sample_terrain();
        assert_eq!(
            terrain.cell_passable_at("BOT", Point2::new(32.0, 32.0)),
            Some(true)
        );
        assert_eq!(
            terrain.cell_passable_at("BOT", Point2::new(96.0, 96.0)),
            Some(false)
        );
        assert_eq!(
            terrain.cell_passable_at("BOT", Point2::new(160.0, 160.0)),
            Some(false)
        );
        assert_eq!(
            terrain.cell_passable_at("HOVER", Point2::new(32.0, 32.0)),
            None
        );
        assert_eq!(
            terrain.cell_passable_at("BOT", Point2::new(256.0, 32.0)),
            None
        );
        assert_eq!(
            terrain.cell_passable_at("BOT", Point2::new(-0.1, 32.0)),
            None
        );
    }
}
