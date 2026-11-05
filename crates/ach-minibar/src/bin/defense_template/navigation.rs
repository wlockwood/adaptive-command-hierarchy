//! Actor-side routes derived only from public terrain and the actor's own body.
use minibar::{
    CellLayers, CompiledMap, GridRouter, OccupancyGrid, OccupantId, RouteRequest, RouteStatus,
    Terrain, UnitDef, Vec2,
};
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

const CELL: f32 = 16.0;
// Policy steering clearance, not a change to the unit's physical body. The
// margin accommodates turning and advancing a waypoint within four elmos.
const STEERING_MARGIN: f32 = 8.0;
const ARRIVAL: f32 = 4.0;
const SEARCH_BUDGET: usize = 250_000;

type LayerKey = (String, u32);

struct Layer {
    terrain: Terrain,
    occupancy: OccupancyGrid,
    // RouteCache does not identify its occupancy grid; never share a router
    // between differently eroded public layers with possibly equal epochs.
    router: GridRouter,
}

struct Journey {
    layer: LayerKey,
    goal: Vec2,
    waypoints: VecDeque<Vec2>,
}

pub struct PublicTerrainRoutes {
    map: Arc<CompiledMap>,
    layers: BTreeMap<LayerKey, Layer>,
    journeys: BTreeMap<u64, Journey>,
}

impl PublicTerrainRoutes {
    pub fn new(map: Arc<CompiledMap>) -> Self {
        Self {
            map,
            layers: BTreeMap::new(),
            journeys: BTreeMap::new(),
        }
    }

    pub fn destination(
        &mut self,
        entity: u64,
        definition: &UnitDef,
        position: Vec2,
        goal: Vec2,
    ) -> Result<Vec2, String> {
        let radius = definition.movement.radius;
        if !radius.is_finite()
            || radius < 0.0
            || ![position.x, position.z, goal.x, goal.z]
                .iter()
                .all(|v| v.is_finite())
        {
            return Err("public terrain routing requires finite positions and body radius".into());
        }
        let class = definition
            .strategic
            .movement_class
            .as_ref()
            .ok_or("public terrain routing requires a movement class")?;
        let key = (class.clone(), radius.to_bits());
        if !self.layers.contains_key(&key) {
            let terrain = self
                .map
                .to_tactical_terrain(class, CELL)
                .map_err(|e| e.to_string())?;
            let mut occupancy = OccupancyGrid::new(self.map.width, self.map.depth, CELL)?;
            let mut blocked = Vec::new();
            for row in 0..terrain.rows {
                for col in 0..terrain.cols {
                    let center = Vec2::new((col as f32 + 0.5) * CELL, (row as f32 + 0.5) * CELL);
                    if !terrain.is_passable_with_radius(center, radius + STEERING_MARGIN) {
                        blocked.push(((col as u32, row as u32), CellLayers::MOVEMENT_ONLY));
                    }
                }
            }
            occupancy.add_occupant(OccupantId(1), None, blocked);
            self.layers.insert(
                key.clone(),
                Layer {
                    terrain,
                    occupancy,
                    router: GridRouter::new(),
                },
            );
        }
        let layer = self.layers.get_mut(&key).unwrap();
        if let Some(journey) = self.journeys.get_mut(&entity)
            && journey.layer == key
            && journey.goal == goal
        {
            advance_waypoints(&mut journey.waypoints, &layer.terrain, position, radius);
            let next = journey.waypoints.front().copied().unwrap_or(goal);
            if segment_clear(&layer.terrain, position, next, radius) {
                return Ok(next);
            }
        }
        let points = if segment_clear(&layer.terrain, position, goal, radius) {
            vec![goal]
        } else {
            let start = connector(layer, position, radius)
                .ok_or("public terrain route has no body-clear start connector")?;
            let end = connector(layer, goal, radius)
                .ok_or("public terrain route has no body-clear goal connector")?;
            let route = layer.router.find_route(
                &self.map,
                &layer.occupancy,
                &RouteRequest::new(start, end, class.clone())
                    .with_radius(0.0)
                    .with_budget(SEARCH_BUDGET)
                    .with_allow_partial(false),
            );
            if !matches!(
                route.status,
                RouteStatus::Complete | RouteStatus::AlreadyAtGoal
            ) {
                return Err(format!(
                    "public terrain route is {:?}; no goal fallback",
                    route.status
                ));
            }
            let mut points = vec![start];
            points.extend(route.waypoints);
            points.push(goal);
            let mut from = position;
            for &to in &points {
                if !segment_clear(&layer.terrain, from, to, radius) {
                    return Err("public terrain route smoothing fails swept body clearance".into());
                }
                from = to;
            }
            points
        };
        let mut waypoints: VecDeque<_> = points.into_iter().collect();
        advance_waypoints(&mut waypoints, &layer.terrain, position, radius);
        let next = waypoints.front().copied().unwrap_or(goal);
        self.journeys.insert(
            entity,
            Journey {
                layer: key,
                goal,
                waypoints,
            },
        );
        Ok(next)
    }
}

fn advance_waypoints(points: &mut VecDeque<Vec2>, terrain: &Terrain, position: Vec2, radius: f32) {
    while points
        .front()
        .is_some_and(|p| position.distance(*p) <= ARRIVAL)
    {
        // Advancing early must not cut across a raster corner. When the short
        // diagonal is unsafe, continue all the way to the existing waypoint.
        if points
            .get(1)
            .is_some_and(|p| !segment_clear(terrain, position, *p, radius))
        {
            break;
        }
        points.pop_front();
    }
}

/// Connect an exact source position to a nearby eroded cell without crossing
/// terrain. This lets a source-valid spawn start closer to a bank than the
/// conservative steering margin, without clearing any physical terrain cells.
fn connector(layer: &Layer, position: Vec2, radius: f32) -> Option<Vec2> {
    let (col, row) = layer.occupancy.coord_to_cell(position.x, position.z)?;
    let mut candidates = Vec::new();
    for dr in -4..=4 {
        for dc in -4..=4 {
            let (c, r) = (col as i32 + dc, row as i32 + dr);
            if c < 0
                || r < 0
                || c >= layer.terrain.cols as i32
                || r >= layer.terrain.rows as i32
                || layer.occupancy.is_movement_blocked_cell(c as u32, r as u32)
            {
                continue;
            }
            let center = Vec2::new((c as f32 + 0.5) * CELL, (r as f32 + 0.5) * CELL);
            candidates.push(center);
        }
    }
    candidates.sort_by(|a, b| {
        position
            .distance_squared(*a)
            .total_cmp(&position.distance_squared(*b))
            .then_with(|| a.x.total_cmp(&b.x))
            .then_with(|| a.z.total_cmp(&b.z))
    });
    candidates
        .into_iter()
        .find(|&p| segment_clear(&layer.terrain, position, p, radius))
}

/// Exact swept-circle versus blocked raster rectangles, with a sampled native
/// footprint check as an additional guard. Centre-cell LOS alone misses the
/// radius-11 / cell-16 mismatch this adapter exists to avoid.
fn segment_clear(terrain: &Terrain, from: Vec2, to: Vec2, radius: f32) -> bool {
    if !terrain.is_passable_with_radius(from, radius)
        || !terrain.is_passable_with_radius(to, radius)
    {
        return false;
    }
    let cell = terrain.cell_size;
    let min_col = ((from.x.min(to.x) - radius).max(0.0) / cell).floor() as usize;
    let min_row = ((from.z.min(to.z) - radius).max(0.0) / cell).floor() as usize;
    let max_col = (((from.x.max(to.x) + radius) / cell).floor() as usize).min(terrain.cols - 1);
    let max_row = (((from.z.max(to.z) + radius) / cell).floor() as usize).min(terrain.rows - 1);
    for row in min_row..=max_row {
        let Some((first, last)) =
            capsule_row_columns(from, to, radius, cell, row, min_col, max_col)
        else {
            continue;
        };
        for col in first..=last {
            if terrain.passable[row * terrain.cols + col] {
                continue;
            }
            let min = Vec2::new(col as f32 * cell, row as f32 * cell);
            let max = min + Vec2::new(cell, cell);
            if segment_rectangle_distance_squared(from, to, min, max) <= radius * radius {
                return false;
            }
        }
    }
    let samples = (from.distance(to) / 4.0).ceil().max(1.0) as usize;
    (0..=samples).all(|i| {
        terrain.is_passable_with_radius(from + (to - from) * (i as f32 / samples as f32), radius)
    })
}

fn capsule_row_columns(
    from: Vec2,
    to: Vec2,
    radius: f32,
    cell: f32,
    row: usize,
    min_col: usize,
    max_col: usize,
) -> Option<(usize, usize)> {
    // A colliding rectangle must be within radius of a segment point whose Z
    // lies in this row expanded by radius. Restricting the segment to that Z
    // interval gives a conservative X band. Exact circle/rectangle distance
    // below remains authoritative; padding only admits extra candidates.
    let padding = 0.01;
    let low = row as f32 * cell - radius - padding;
    let high = (row + 1) as f32 * cell + radius + padding;
    let dz = to.z - from.z;
    let (enter, leave) = if dz.abs() <= f32::EPSILON {
        if from.z < low || from.z > high {
            return None;
        }
        (0.0, 1.0)
    } else {
        let a = (low - from.z) / dz;
        let b = (high - from.z) / dz;
        let enter = a.min(b).max(0.0);
        let leave = a.max(b).min(1.0);
        if enter > leave {
            return None;
        }
        (enter, leave)
    };
    let x0 = from.x + (to.x - from.x) * enter;
    let x1 = from.x + (to.x - from.x) * leave;
    let first = (((x0.min(x1) - radius - padding).max(0.0) / cell).floor() as usize).max(min_col);
    let last = (((x0.max(x1) + radius + padding) / cell).floor() as usize).min(max_col);
    (first <= last).then_some((first, last))
}

fn point_segment_distance_squared(point: Vec2, from: Vec2, to: Vec2) -> f32 {
    let delta = to - from;
    let length = delta.length_squared();
    let projection = if length == 0.0 {
        0.0
    } else {
        (((point.x - from.x) * delta.x + (point.z - from.z) * delta.z) / length).clamp(0.0, 1.0)
    };
    point.distance_squared(from + delta * projection)
}

fn segment_rectangle_distance_squared(from: Vec2, to: Vec2, min: Vec2, max: Vec2) -> f32 {
    let mut enter = 0.0_f32;
    let mut leave = 1.0_f32;
    for (a, b, lo, hi) in [(from.x, to.x, min.x, max.x), (from.z, to.z, min.z, max.z)] {
        let delta = b - a;
        if delta.abs() < f32::EPSILON {
            if a < lo || a > hi {
                enter = 2.0;
            }
        } else {
            let p = (lo - a) / delta;
            let q = (hi - a) / delta;
            enter = enter.max(p.min(q));
            leave = leave.min(p.max(q));
        }
    }
    if enter <= leave {
        return 0.0;
    }
    let mut distance = from
        .distance_squared(Vec2::new(
            from.x.clamp(min.x, max.x),
            from.z.clamp(min.z, max.z),
        ))
        .min(to.distance_squared(Vec2::new(
            to.x.clamp(min.x, max.x),
            to.z.clamp(min.z, max.z),
        )));
    for corner in [min, max, Vec2::new(min.x, max.z), Vec2::new(max.x, min.z)] {
        distance = distance.min(point_segment_distance_squared(corner, from, to));
    }
    distance
}

#[cfg(test)]
mod tests {
    use super::*;
    use minibar::map::{MapSource, PassabilitySource, ScalarGridSource};
    use minibar::occupancy::OccupancyGrid;
    use minibar::{GridRouter, RouteRequest};

    #[test]
    fn capsule_rows_prune_diagonal_area_without_losing_any_exact_collision() {
        let from = Vec2::new(20.0, 20.0);
        let to = Vec2::new(230.0, 170.0);
        let mut candidates = 0;
        for row in 0..12 {
            let bounds = capsule_row_columns(from, to, 11.0, 16.0, row, 0, 15);
            if let Some((first, last)) = bounds {
                candidates += last - first + 1;
            }
            for col in 0..16 {
                let min = Vec2::new(col as f32 * 16.0, row as f32 * 16.0);
                if segment_rectangle_distance_squared(from, to, min, min + Vec2::new(16.0, 16.0))
                    <= 121.0
                {
                    assert!(bounds.is_some_and(|(first, last)| (first..=last).contains(&col)));
                }
            }
        }
        assert!(
            candidates < 100,
            "diagonal must visit a band, not its full AABB: {candidates}"
        );
    }

    #[test]
    fn capsule_clearance_matches_brute_force_on_randomized_segments() {
        let terrain = map(false).to_tactical_terrain("bot2", 16.0).unwrap();
        let mut seed = 1753_u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((seed >> 32) as u32) as f32 / u32::MAX as f32
        };
        for _ in 0..1000 {
            let from = Vec2::new(next() * 256.0, next() * 192.0);
            let to = Vec2::new(next() * 256.0, next() * 192.0);
            let radius = next() * 20.0;
            let mut brute = terrain.is_passable_with_radius(from, radius)
                && terrain.is_passable_with_radius(to, radius);
            if brute {
                for row in 0..terrain.rows {
                    for col in 0..terrain.cols {
                        if !terrain.passable[row * terrain.cols + col] {
                            let min = Vec2::new(col as f32 * 16.0, row as f32 * 16.0);
                            if segment_rectangle_distance_squared(
                                from,
                                to,
                                min,
                                min + Vec2::new(16.0, 16.0),
                            ) <= radius * radius
                            {
                                brute = false;
                            }
                        }
                    }
                }
                let samples = (from.distance(to) / 4.0).ceil().max(1.0) as usize;
                brute &= (0..=samples).all(|i| {
                    terrain.is_passable_with_radius(
                        from + (to - from) * (i as f32 / samples as f32),
                        radius,
                    )
                });
            }
            assert_eq!(
                segment_clear(&terrain, from, to, radius),
                brute,
                "from={from:?},to={to:?},radius={radius}"
            );
        }
    }

    fn map(sealed: bool) -> Arc<CompiledMap> {
        let mut passable = vec![true; 16 * 12];
        for row in 0..12 {
            if sealed || (3..8).contains(&row) {
                passable[row * 16 + 6] = false;
            }
        }
        Arc::new(
            CompiledMap::compile(MapSource {
                source_version: 1,
                map_name: "public body clearance".into(),
                content_hash: format!("test:{sealed}"),
                width: 256.0,
                depth: 192.0,
                water_level: 0.0,
                heights: ScalarGridSource {
                    cols: 2,
                    rows: 2,
                    origin_x: 0.0,
                    origin_z: 0.0,
                    step_x: 256.0,
                    step_z: 192.0,
                    values: vec![0.0; 4],
                },
                passability: vec![PassabilitySource {
                    movement_class: "bot2".into(),
                    cols: 16,
                    rows: 12,
                    cell_size_x: 16.0,
                    cell_size_z: 16.0,
                    passable,
                }],
                metal_nodes: vec![],
                continuous_metal: None,
                geothermal_nodes: vec![],
                static_blockers: vec![],
                wind_min: None,
                wind_max: None,
                tidal: None,
                provenance: Default::default(),
            })
            .unwrap(),
        )
    }

    fn pawn() -> UnitDef {
        let mut definition = UnitDef::default();
        definition.strategic.movement_class = Some("bot2".into());
        definition.movement.radius = 11.0;
        definition
    }

    fn clear(terrain: &minibar::model::Terrain, from: Vec2, to: Vec2) -> bool {
        let steps = (from.distance(to) / 1.0).ceil().max(1.0) as usize;
        (0..=steps).all(|i| {
            terrain.is_passable_with_radius(from + (to - from) * (i as f32 / steps as f32), 11.0)
        })
    }

    #[test]
    fn public_waypoints_avoid_the_cell_center_router_corner_clearance_gap() {
        let map = map(false);
        let terrain = map.to_tactical_terrain("bot2", 16.0).unwrap();
        let start = Vec2::new(40.0, 40.0);
        let goal = Vec2::new(216.0, 40.0);
        let native = GridRouter::new().find_route(
            &map,
            &OccupancyGrid::new(256.0, 192.0, 16.0).unwrap(),
            &RouteRequest::new(start, goal, "bot2").with_radius(11.0),
        );
        assert!(
            native
                .waypoints
                .windows(2)
                .any(|s| !clear(&terrain, s[0], s[1])),
            "fixture must reproduce the original body-clearance mismatch"
        );
        let mut planner = PublicTerrainRoutes::new(map);
        let mut position = start;
        let mut detoured = false;
        for _ in 0..100 {
            let next = planner.destination(7, &pawn(), position, goal).unwrap();
            assert!(
                clear(&terrain, position, next),
                "unsafe segment {position:?} -> {next:?}"
            );
            detoured |= (next.z - start.z).abs() > 1.0;
            position = next;
            if position.distance(goal) <= 4.0 {
                break;
            }
        }
        assert!(detoured);
        assert!(position.distance(goal) <= 4.0);
    }

    #[test]
    fn changing_public_goal_replaces_cached_waypoints() {
        let mut planner = PublicTerrainRoutes::new(map(false));
        let start = Vec2::new(40.0, 40.0);
        planner
            .destination(7, &pawn(), start, Vec2::new(216.0, 40.0))
            .unwrap();
        let new_goal = Vec2::new(40.0, 152.0);
        assert_eq!(
            planner.destination(7, &pawn(), start, new_goal).unwrap(),
            new_goal
        );
    }

    #[test]
    fn unreachable_public_goal_is_an_explicit_error() {
        let mut planner = PublicTerrainRoutes::new(map(true));
        assert!(
            planner
                .destination(7, &pawn(), Vec2::new(40.0, 88.0), Vec2::new(216.0, 88.0))
                .is_err()
        );
    }
}
