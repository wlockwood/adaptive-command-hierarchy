//! Construction admission from legal actor knowledge and immutable public map.
use super::{ProposedFootprint, ThreatScan, segment_clear};
use ach_core::{
    opening::BuildFacing,
    terrain::{TerrainObstacle, TerrainService},
    *,
};
use minibar::{
    CompiledMap, GridRouter, RouteRequest, RouteStatus, Vec2, WorldCatalog, occupancy::*, placement,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConstructionSafetyConfig {
    pub home_radius: f32,
    pub escort_radius: f32,
    pub min_escort_value: f64,
    pub lost_site_cooldown_ticks: u64,
    pub require_forward_escort: bool,
}
impl Default for ConstructionSafetyConfig {
    fn default() -> Self {
        Self {
            home_radius: 700.,
            escort_radius: 320.,
            min_escort_value: 70.,
            lost_site_cooldown_ticks: 900,
            require_forward_escort: true,
        }
    }
}

/// The fixed commander leash depends only on authored/public facts. Share this
/// exact predicate with preparation so impossible fixed jobs fail before World.
pub(super) fn commander_outside_home(
    producer: &str,
    home: Point2,
    site: Point2,
    cfg: &ConstructionSafetyConfig,
) -> bool {
    producer == "armcom" && home.distance(site) > cfg.home_radius
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LostConstructionSite {
    pub position: Point2,
    pub tick: Tick,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionSiteStatus {
    HomeClear,
    EscortedClear,
    NeedsEscort,
    CommanderTether,
    UnsafeThreat,
    LostSiteCooldown,
    NoRoute,
    NoPlacement,
    NeedsReposition,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionSiteAssessment {
    pub status: ConstructionSiteStatus,
    pub route: Vec<Point2>,
    pub travel_seconds: f64,
    pub escort_value: f64,
}
impl ConstructionSiteAssessment {
    pub fn dispatchable(&self) -> bool {
        matches!(
            self.status,
            ConstructionSiteStatus::HomeClear | ConstructionSiteStatus::EscortedClear
        )
    }
}
fn native(f: BuildFacing) -> placement::BuildFacing {
    match f {
        BuildFacing::East => placement::BuildFacing::East,
        BuildFacing::West => placement::BuildFacing::West,
        BuildFacing::North => placement::BuildFacing::North,
        BuildFacing::South => placement::BuildFacing::South,
    }
}
pub(super) fn public_boxes(
    s: &ActorSnapshot,
    m: &CompiledMap,
    c: &WorldCatalog,
    skip: UnitId,
    _reserved: &[ProposedFootprint],
) -> Vec<(Point2, f32, f32)> {
    let mut boxes = m
        .static_blockers
        .iter()
        .filter(|b| b.blocks_movement)
        .map(|b| {
            (
                Point2::new((b.min_x + b.max_x) * 0.5, (b.min_z + b.max_z) * 0.5),
                (b.max_x - b.min_x) * 0.5,
                (b.max_z - b.min_z) * 0.5,
            )
        })
        .collect::<Vec<_>>();
    for u in s.units.iter().filter(|u| u.id != skip && u.health > 0.) {
        if let Some((_, d)) = c.get_by_name(&u.definition)
            && d.strategic.is_building {
                let half = d.strategic.footprint[0].max(d.strategic.footprint[1]) as f32 * 8.;
                boxes.push((u.position, half, half));
            }
    }
    // Identified remembered static structures remain legal conservative
    // obstructions. Their uncertainty expands the footprint, never identifies
    // an anonymous echo or queries current hidden occupancy.
    for contact in &s.contacts {
        let Some((_, definition)) = contact
            .identity
            .as_ref()
            .and_then(|name| c.get_by_name(name))
        else {
            continue;
        };
        if definition.strategic.is_building {
            let half = definition.strategic.footprint[0].max(definition.strategic.footprint[1])
                as f32
                * 8.
                + contact.position_error;
            boxes.push((contact.position, half, half));
        }
    }
    boxes
}

type BodyBox = (Point2, f32, f32);

fn mobile_frame_bodies(s: &ActorSnapshot, c: &WorldCatalog, skip: UnitId) -> Vec<TerrainObstacle> {
    s.units
        .iter()
        .filter(|u| u.id != skip && !u.active)
        .filter_map(|u| {
            c.get_by_name(&u.definition)
                .filter(|(_, d)| !d.strategic.is_building)
                .map(|(_, d)| TerrainObstacle {
                    center: u.position,
                    radius: d.movement.radius,
                })
        })
        .collect()
}

fn body_segment_clear(a: Point2, b: Point2, radius: f32, body: &BodyBox) -> bool {
    let (center, x, z) = *body;
    let min = [f64::from(center.x - x), f64::from(center.z - z)];
    let max = [f64::from(center.x + x), f64::from(center.z + z)];
    let start = [f64::from(a.x), f64::from(a.z)];
    let end = [f64::from(b.x), f64::from(b.z)];
    let delta = [end[0] - start[0], end[1] - start[1]];
    let mut enter = 0.0_f64;
    let mut leave = 1.0_f64;
    let mut intersects = true;
    for axis in 0..2 {
        if delta[axis] == 0. {
            if start[axis] < min[axis] || start[axis] > max[axis] {
                intersects = false;
                break;
            }
        } else {
            let t1 = (min[axis] - start[axis]) / delta[axis];
            let t2 = (max[axis] - start[axis]) / delta[axis];
            enter = enter.max(t1.min(t2));
            leave = leave.min(t1.max(t2));
            if enter > leave {
                intersects = false;
                break;
            }
        }
    }
    if intersects {
        return false;
    }
    let endpoint_distance = |p: [f64; 2]| {
        (p[0] - p[0].clamp(min[0], max[0])).powi(2) + (p[1] - p[1].clamp(min[1], max[1])).powi(2)
    };
    let mut distance = endpoint_distance(start).min(endpoint_distance(end));
    let length_squared = delta[0].powi(2) + delta[1].powi(2);
    for corner in [
        [min[0], min[1]],
        [min[0], max[1]],
        [max[0], min[1]],
        [max[0], max[1]],
    ] {
        let t = if length_squared == 0. {
            0.
        } else {
            (((corner[0] - start[0]) * delta[0] + (corner[1] - start[1]) * delta[1])
                / length_squared)
                .clamp(0., 1.)
        };
        distance = distance.min(
            (corner[0] - start[0] - delta[0] * t).powi(2)
                + (corner[1] - start[1] - delta[1] * t).powi(2),
        );
    }
    distance > f64::from(radius).powi(2)
}

struct BodyRouting<'a, F: Fn(Point2, Point2) -> bool> {
    map: &'a CompiledMap,
    service: TerrainService<'a>,
    class: &'a str,
    start: Point2,
    radius: f32,
    boxes: Vec<BodyBox>,
    circles: Vec<TerrainObstacle>,
    existing_boxes: usize,
    grid: OccupancyGrid,
    router: GridRouter,
    permit: &'a F,
}

impl<'a, F: Fn(Point2, Point2) -> bool> BodyRouting<'a, F> {
    fn new(
        s: &'a ActorSnapshot,
        map: &'a CompiledMap,
        catalog: &WorldCatalog,
        builder: UnitId,
        extra: &[BodyBox],
        permit: &'a F,
        mask_permission: bool,
    ) -> Result<Self, CoreError> {
        s.validate()?;
        if s.map_size != Point2::new(map.width, map.depth) {
            return Err(CoreError::InvalidInput);
        }
        let own = s
            .own(builder)
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
            .ok_or(CoreError::InvalidTarget)?;
        let definition = catalog
            .get_by_name(&own.definition)
            .ok_or(CoreError::UnknownIdentity)?
            .1;
        let radius = definition.movement.radius;
        if !radius.is_finite() || radius <= 0. {
            return Err(CoreError::InvalidInput);
        }
        let class = s
            .own_movement_classes
            .get(&builder)
            .ok_or(CoreError::MissingPrerequisite)?;
        let service = s
            .known_terrain
            .as_ref()
            .ok_or(CoreError::MissingPrerequisite)?
            .service()
            .map_err(|_| CoreError::InvalidInput)?;
        let mut boxes = public_boxes(s, map, catalog, builder, &[]);
        let existing_boxes = boxes.len();
        boxes.extend_from_slice(extra);
        let circles = mobile_frame_bodies(s, catalog, builder);
        let mut grid_boxes = boxes.clone();
        grid_boxes.extend(
            circles
                .iter()
                .map(|circle| (circle.center, circle.radius, circle.radius)),
        );
        let grid = body_grid(map, &grid_boxes)?;
        let mut query = Self {
            map,
            service,
            class,
            start: own.position,
            radius,
            boxes,
            circles,
            existing_boxes,
            grid,
            router: GridRouter::new(),
            permit,
        };
        if mask_permission {
            let mut blocked = vec![];
            for row in 0..query.grid.rows() {
                for col in 0..query.grid.cols() {
                    let center = Point2::new((col as f32 + 0.5) * 16., (row as f32 + 0.5) * 16.);
                    if !(query.permit)(center, center) {
                        blocked.push(((col, row), CellLayers::MOVEMENT_ONLY));
                    }
                }
            }
            query.grid.add_occupant(OccupantId(u64::MAX), None, blocked);
        }
        Ok(query)
    }

    fn clear(&self, a: Point2, b: Point2) -> bool {
        self.clear_radius(a, b, self.radius)
    }

    fn clear_radius(&self, a: Point2, b: Point2, radius: f32) -> bool {
        let terrain = self
            .service
            .segment_with_obstacles_passable(self.class, a, b, radius, &self.circles)
            .ok()
            == Some(Some(true));
        let body = self
            .boxes
            .iter()
            .find(|body| !body_segment_clear(a, b, radius, body));
        (self.permit)(a, b) && terrain && body.is_none()
    }

    fn connectors(&self, point: Point2, from_start: bool) -> Vec<Point2> {
        let col = (point.x / 16.).floor();
        let row = (point.z / 16.).floor();
        let radius = self.radius + 16. * std::f32::consts::FRAC_1_SQRT_2;
        let mut points = vec![];
        for z in -2..=2 {
            for x in -2..=2 {
                let center =
                    Point2::new((col + x as f32 + 0.5) * 16., (row + z as f32 + 0.5) * 16.);
                if self.clear_radius(center, center, radius)
                    && if from_start {
                        self.clear(point, center)
                    } else {
                        self.clear(center, point)
                    }
                {
                    points.push(center);
                }
            }
        }
        points.sort_by(|a, b| {
            point
                .distance(*a)
                .total_cmp(&point.distance(*b))
                .then_with(|| a.x.total_cmp(&b.x))
                .then_with(|| a.z.total_cmp(&b.z))
        });
        points
    }

    /// A prospective project has no physical body yet. Escape its reservation
    /// using only current real obstacles, then require a completely clear
    /// final station inside source build reach. This never borrows the shallow
    /// actual-body escape allowance: actual start/body/whole-chord clearance
    /// must already hold. Construction remains deferred until fresh admission.
    fn reposition_from_prospective(&self, site: Point2, reach: f32) -> Option<Point2> {
        const MAX_ESCAPE: f32 = 96.;
        let prospective = &self.boxes[self.existing_boxes..];
        if !reach.is_finite()
            || reach < 0.
            || prospective
                .iter()
                .all(|body| body_segment_clear(self.start, self.start, self.radius, body))
            || !self.boxes[..self.existing_boxes]
                .iter()
                .all(|body| body_segment_clear(self.start, self.start, self.radius, body))
            || !(self.permit)(self.start, self.start)
            || self
                .service
                .segment_with_obstacles_passable(
                    self.class,
                    self.start,
                    self.start,
                    self.radius,
                    &self.circles,
                )
                .ok()
                != Some(Some(true))
        {
            return None;
        }
        let mut candidates = Vec::new();
        for body in prospective
            .iter()
            .filter(|body| !body_segment_clear(self.start, self.start, self.radius, body))
        {
            let (center, x, z) = *body;
            let nearest = Point2::new(
                self.start.x.clamp(center.x - x, center.x + x),
                self.start.z.clamp(center.z - z, center.z + z),
            );
            let dx = self.start.x - nearest.x;
            let dz = self.start.z - nearest.z;
            let distance = dx.hypot(dz);
            if distance > 0. {
                candidates.push(Point2::new(
                    nearest.x + dx / distance * (self.radius + 4.),
                    nearest.z + dz / distance * (self.radius + 4.),
                ));
            }
            // An unbuilt footprint may contain the builder's center. Unlike a
            // real structure, crossing its interior does not cross any body.
            candidates.extend([
                Point2::new(center.x - x - self.radius - 4., self.start.z),
                Point2::new(center.x + x + self.radius + 4., self.start.z),
                Point2::new(self.start.x, center.z - z - self.radius - 4.),
                Point2::new(self.start.x, center.z + z + self.radius + 4.),
            ]);
        }
        for distance in [16., 32., 48., 64.] {
            for (x, z) in [
                (1., 0.),
                (-1., 0.),
                (0., 1.),
                (0., -1.),
                (1., 1.),
                (1., -1.),
                (-1., 1.),
                (-1., -1.),
            ] {
                candidates.push(Point2::new(
                    self.start.x + x * distance,
                    self.start.z + z * distance,
                ));
            }
        }
        candidates.sort_by(|a, b| {
            self.start
                .distance(*a)
                .total_cmp(&self.start.distance(*b))
                .then_with(|| a.x.total_cmp(&b.x))
                .then_with(|| a.z.total_cmp(&b.z))
        });
        candidates.into_iter().find(|goal| {
            let cell = Point2::new(
                (goal.x / 16.).floor() * 16. + 8.,
                (goal.z / 16.).floor() * 16. + 8.,
            );
            goal.distance(self.start) <= MAX_ESCAPE
                && goal.distance(site) <= reach
                && self.clear(*goal, *goal)
                && self.clear(cell, cell)
                && (self.permit)(self.start, *goal)
                && self
                    .service
                    .segment_with_obstacles_passable(
                        self.class,
                        self.start,
                        *goal,
                        self.radius,
                        &self.circles,
                    )
                    .ok()
                    == Some(Some(true))
                && self.boxes[..self.existing_boxes]
                    .iter()
                    .all(|body| body_segment_clear(self.start, *goal, self.radius, body))
        })
    }

    fn reposition(&self) -> Option<Point2> {
        if !(self.permit)(self.start, self.start)
            || self
                .service
                .segment_with_obstacles_passable(
                    self.class,
                    self.start,
                    self.start,
                    self.radius,
                    &[],
                )
                .ok()
                != Some(Some(true))
            || self.boxes[self.existing_boxes..]
                .iter()
                .any(|body| !body_segment_clear(self.start, self.start, self.radius, body))
        {
            return None;
        }
        let blocking = self.boxes[..self.existing_boxes]
            .iter()
            .filter(|body| !body_segment_clear(self.start, self.start, self.radius, body))
            .collect::<Vec<_>>();
        let blocking_circles = self
            .circles
            .iter()
            .filter(|circle| self.start.distance(circle.center) <= circle.radius + self.radius)
            .collect::<Vec<_>>();
        if blocking.is_empty() && blocking_circles.is_empty() {
            return None;
        }
        let mut candidates = vec![];
        for (center, x, z) in blocking {
            let nearest = Point2::new(
                self.start.x.clamp(center.x - x, center.x + x),
                self.start.z.clamp(center.z - z, center.z + z),
            );
            let dx = self.start.x - nearest.x;
            let dz = self.start.z - nearest.z;
            let distance = dx.hypot(dz);
            // Correct shallow corner/edge clipping, never authorize crossing
            // the interior of a structure whose center already contains us.
            if distance == 0. {
                return None;
            }
            candidates.push(Point2::new(
                nearest.x + dx / distance * (self.radius + 4.),
                nearest.z + dz / distance * (self.radius + 4.),
            ));
        }
        for circle in blocking_circles {
            let dx = self.start.x - circle.center.x;
            let dz = self.start.z - circle.center.z;
            let distance = dx.hypot(dz);
            if distance <= circle.radius {
                return None;
            }
            let reach = circle.radius + self.radius + 4.;
            candidates.push(Point2::new(
                circle.center.x + dx / distance * reach,
                circle.center.z + dz / distance * reach,
            ));
        }
        for distance in [16., 32., 48., 64.] {
            for (x, z) in [
                (1., 0.),
                (-1., 0.),
                (0., 1.),
                (0., -1.),
                (1., 1.),
                (1., -1.),
                (-1., 1.),
                (-1., -1.),
            ] {
                candidates.push(Point2::new(
                    self.start.x + x * distance,
                    self.start.z + z * distance,
                ));
            }
        }
        candidates.sort_by(|a, b| {
            self.start
                .distance(*a)
                .total_cmp(&self.start.distance(*b))
                .then_with(|| a.x.total_cmp(&b.x))
                .then_with(|| a.z.total_cmp(&b.z))
        });
        candidates.into_iter().find(|goal| {
            let cell = Point2::new(
                (goal.x / 16.).floor() * 16. + 8.,
                (goal.z / 16.).floor() * 16. + 8.,
            );
            self.clear(*goal, *goal)
                && self.clear(cell, cell)
                && (self.permit)(self.start, *goal)
                && self
                    .service
                    .segment_with_obstacles_passable(
                        self.class,
                        self.start,
                        *goal,
                        self.radius,
                        &[],
                    )
                    .ok()
                    == Some(Some(true))
                && self.boxes.iter().all(|body| {
                    if body_segment_clear(self.start, self.start, self.radius, body) {
                        body_segment_clear(self.start, *goal, self.radius, body)
                    } else {
                        let (center, x, z) = *body;
                        let nearest = Point2::new(
                            self.start.x.clamp(center.x - x, center.x + x),
                            self.start.z.clamp(center.z - z, center.z + z),
                        );
                        // Distance to a convex rectangle along a line is convex.
                        // A nonnegative initial radial derivative proves that
                        // inherited penetration cannot worsen anywhere on it.
                        f64::from(self.start.x - nearest.x) * f64::from(goal.x - self.start.x)
                            + f64::from(self.start.z - nearest.z) * f64::from(goal.z - self.start.z)
                            >= 0.
                            && body_segment_clear(*goal, *goal, self.radius, body)
                    }
                })
                && self.circles.iter().all(|circle| {
                    if self.start.distance(circle.center) > circle.radius + self.radius {
                        self.service
                            .segment_with_obstacles_passable(
                                self.class,
                                self.start,
                                *goal,
                                self.radius,
                                std::slice::from_ref(circle),
                            )
                            .ok()
                            == Some(Some(true))
                    } else {
                        f64::from(self.start.x - circle.center.x) * f64::from(goal.x - self.start.x)
                            + f64::from(self.start.z - circle.center.z)
                                * f64::from(goal.z - self.start.z)
                            >= 0.
                            && goal.distance(circle.center) > circle.radius + self.radius
                    }
                })
        })
    }

    fn route(&mut self, goal: Point2) -> Option<Vec<Point2>> {
        let origin = if self.clear(self.start, self.start) {
            self.start
        } else {
            self.reposition()?
        };
        if !self.clear(goal, goal) {
            return None;
        }
        // A straight segment is accepted only by the complete continuous body,
        // terrain and caller-permission proof, before any discretized search.
        if self.clear(origin, goal) {
            let mut points = vec![self.start];
            if origin != self.start {
                points.push(origin);
            }
            if goal != origin {
                points.push(goal);
            }
            return Some(points);
        }
        let starts = self.connectors(origin, true);
        let goals = self.connectors(goal, false);
        let mut pairs = starts
            .into_iter()
            .flat_map(|start| goals.iter().copied().map(move |end| (start, end)))
            .collect::<Vec<_>>();
        pairs.sort_by(|(a, b), (c, d)| {
            let price = |start: Point2, end: Point2| {
                origin.distance(start) + start.distance(end) + end.distance(goal)
            };
            price(*a, *b)
                .total_cmp(&price(*c, *d))
                .then_with(|| a.x.total_cmp(&c.x))
                .then_with(|| a.z.total_cmp(&c.z))
                .then_with(|| b.x.total_cmp(&d.x))
                .then_with(|| b.z.total_cmp(&d.z))
        });
        let mut remaining = 4096;
        for (start, end) in pairs {
            if remaining == 0 {
                break;
            }
            let path = self.router.find_route(
                self.map,
                &self.grid,
                &RouteRequest::new(
                    Vec2::new(start.x, start.z),
                    Vec2::new(end.x, end.z),
                    self.class,
                )
                // Native smoothing samples cell centers. Price every cell's
                // half-diagonal too, so a center-clear shortcut cannot graze
                // the actual circular body through a rectangle corner.
                .with_radius(self.radius + 16. * std::f32::consts::FRAC_1_SQRT_2)
                .with_budget(remaining)
                .with_allow_partial(false),
            );
            remaining = remaining.saturating_sub(path.nodes_expanded);
            if !matches!(
                path.status,
                RouteStatus::Complete | RouteStatus::AlreadyAtGoal
            ) {
                continue;
            }
            let mut points = vec![origin];
            for point in path.waypoints.into_iter().map(|p| Point2::new(p.x, p.z)) {
                if points.last() != Some(&point) {
                    points.push(point);
                }
            }
            if points.last() != Some(&end) {
                continue;
            }
            if points.last() != Some(&goal) {
                points.push(goal);
            }
            if !points
                .windows(2)
                .all(|segment| self.clear(segment[0], segment[1]))
            {
                continue;
            }
            if origin != self.start {
                points.insert(0, self.start);
            }
            return Some(points);
        }
        None
    }
}

fn body_grid(map: &CompiledMap, boxes: &[BodyBox]) -> Result<OccupancyGrid, CoreError> {
    let mut grid =
        OccupancyGrid::new(map.width, map.depth, 16.).map_err(|_| CoreError::InvalidInput)?;
    for (index, (p, x, z)) in boxes.iter().enumerate() {
        let rows = ((p.z - z).max(0.) / 16.).floor() as u32
            ..((p.z + z) / 16.).ceil().min(grid.rows() as f32) as u32;
        let cols = ((p.x - x).max(0.) / 16.).floor() as u32
            ..((p.x + x) / 16.).ceil().min(grid.cols() as f32) as u32;
        grid.add_occupant(
            OccupantId(1 + index as u64),
            None,
            rows.flat_map(|row| {
                cols.clone()
                    .map(move |col| ((col, row), CellLayers::MOVEMENT_ONLY))
            }),
        );
    }
    Ok(grid)
}

/// Public, existing-body-only route with exact circular-builder clearance
/// against known rectangles and public terrain. An inherited shallow overlap
/// requires a separately proved monotonic egress to a fully clear first goal;
/// all later endpoints/segments must be clear. The caller supplies whole-segment
/// threat/escape permission. No World, occupancy preview or unchecked fallback.
pub(super) fn body_route(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    builder: UnitId,
    goal: Point2,
    permit: impl Fn(Point2, Point2) -> bool,
) -> Result<Option<Vec<Point2>>, CoreError> {
    Ok(BodyRouting::new(s, map, catalog, builder, &[], &permit, true)?.route(goal))
}

fn factory_exit_boxes(
    s: &ActorSnapshot,
    c: &WorldCatalog,
    reserved: &[ProposedFootprint],
) -> Vec<(Point2, f32, f32)> {
    let mut boxes = vec![];
    let mut append =
        |position: Point2, definition: &minibar::UnitDef, facing: placement::BuildFacing| {
            let radius = definition
                .strategic
                .build_options
                .iter()
                .filter_map(|name| c.get_by_name(name))
                .map(|(_, unit)| unit.movement.radius)
                .fold(0., f32::max);
            let exit = minibar::construction::factory_exit_geometry(
                Vec2::new(position.x, position.z),
                definition.strategic.footprint,
                facing,
                definition.strategic.build_constraints.yardmap.as_deref(),
                radius,
            );
            boxes.push((
                Point2::new(
                    (exit.pad.x + exit.goal.x) * 0.5,
                    (exit.pad.z + exit.goal.z) * 0.5,
                ),
                (exit.pad.x - exit.goal.x).abs() * 0.5 + radius,
                (exit.pad.z - exit.goal.z).abs() * 0.5 + radius,
            ));
        };
    for own in s.units.iter().filter(|u| u.health > 0.) {
        let Some((_, definition)) = c
            .get_by_name(&own.definition)
            .filter(|(_, d)| d.strategic.is_factory)
        else {
            continue;
        };
        let known_facing = super::placement::own_static_facing(s, own.id).map(native);
        // Own kinematics disclose static heading. If absent/noncardinal, retain
        // the conservative fallback instead of guessing a front.
        for facing in [
            placement::BuildFacing::East,
            placement::BuildFacing::West,
            placement::BuildFacing::North,
            placement::BuildFacing::South,
        ] {
            if known_facing.is_some_and(|known| known != facing) {
                continue;
            }
            append(own.position, definition, facing);
        }
    }
    for proposal in reserved {
        if let Some((_, definition)) = c
            .get_by_name(&proposal.definition)
            .filter(|(_, d)| d.strategic.is_factory)
        {
            append(proposal.position, definition, native(proposal.facing));
        }
    }
    boxes
}
#[allow(clippy::too_many_arguments)]
pub fn assess_construction_site(
    s: &ActorSnapshot,
    m: &CompiledMap,
    c: &WorldCatalog,
    builder: UnitId,
    definition: &str,
    position: Point2,
    facing: BuildFacing,
    home: Point2,
    cfg: &ConstructionSafetyConfig,
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
) -> Result<ConstructionSiteAssessment, CoreError> {
    assess_construction_site_with_capture(s, m, c, builder, definition, position, facing, home, cfg, losses, reserved, None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn assess_construction_site_with_capture(
    s: &ActorSnapshot,
    m: &CompiledMap,
    c: &WorldCatalog,
    builder: UnitId,
    definition: &str,
    position: Point2,
    facing: BuildFacing,
    home: Point2,
    cfg: &ConstructionSafetyConfig,
    losses: &[LostConstructionSite],
    reserved: &[ProposedFootprint],
    mut capture: Option<&mut super::construction_safety_capture::ConstructionSafetyTrace>,
) -> Result<ConstructionSiteAssessment, CoreError> {
    s.validate()?;
    let result = |status, route, seconds, value| ConstructionSiteAssessment {
        status,
        route,
        travel_seconds: seconds,
        escort_value: value,
    };
    if !position.finite()
        || !home.finite()
        || !cfg.home_radius.is_finite()
        || cfg.home_radius <= 0.
        || !cfg.escort_radius.is_finite()
        || cfg.escort_radius <= 0.
        || !cfg.min_escort_value.is_finite()
        || cfg.min_escort_value < 0.
    {
        return Err(CoreError::InvalidInput);
    }
    let own = s
        .own(builder)
        .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
        .ok_or(CoreError::InvalidTarget)?;
    let (_, b) = c
        .get_by_name(&own.definition)
        .ok_or(CoreError::UnknownIdentity)?;
    let (_, target) = c
        .get_by_name(definition)
        .ok_or(CoreError::UnknownIdentity)?;
    if !b.strategic.build_options.iter().any(|n| n == definition) || !target.strategic.is_building {
        return Err(CoreError::InvalidTarget);
    }
    if let Some(trace) = capture.as_deref_mut() {
        trace.requested_site = Some(position);
        trace.facing = Some(facing);
    }
    let snapped = placement::snap_position(
        Vec2::new(position.x, position.z),
        target.strategic.footprint,
        native(facing),
    );
    let position = Point2::new(snapped.x, snapped.z);
    if let Some(trace) = capture.as_deref_mut() {
        trace.builder(own, b.movement.radius);
        trace.actual_site = Some(position);
    }
    if target.strategic.extracts_metal > 0.
        && let Some(node) =
            m.nearest_metal_node(position.x, position.z, target.strategic.extract_range)
        {
            let owns_node = |position: Point2, definition: &minibar::UnitDef| {
                definition.strategic.extracts_metal > 0.
                    && m.nearest_metal_node(
                        position.x,
                        position.z,
                        definition.strategic.extract_range,
                    ) == Some(node)
            };
            let own_claim = s.units.iter().any(|unit| {
                c.get_by_name(&unit.definition)
                    .is_some_and(|(_, definition)| owns_node(unit.position, definition))
            });
            let contact_claim = s.contacts.iter().any(|contact| {
                contact
                    .identity
                    .as_ref()
                    .and_then(|name| c.get_by_name(name))
                    .is_some_and(|(_, definition)| owns_node(contact.position, definition))
            });
            let planned_claim = reserved.iter().any(|proposal| {
                c.get_by_name(&proposal.definition)
                    .is_some_and(|(_, definition)| {
                        let snapped = placement::snap_position(
                            Vec2::new(proposal.position.x, proposal.position.z),
                            definition.strategic.footprint,
                            native(proposal.facing),
                        );
                        owns_node(Point2::new(snapped.x, snapped.z), definition)
                    })
            });
            if own_claim || contact_claim || planned_claim {
                // Native binds the closest discrete node first. A farther
                // unclaimed node cannot substitute, even within extract reach.
                return Ok(result(ConstructionSiteStatus::NoPlacement, vec![], 0., 0.));
            }
        }
    if losses.iter().any(|l| {
        l.position.distance(position) < 96.
            && s.tick.0.saturating_sub(l.tick.0) < cfg.lost_site_cooldown_ticks
    }) {
        return Ok(result(
            ConstructionSiteStatus::LostSiteCooldown,
            vec![],
            0.,
            0.,
        ));
    }
    let forward = home.distance(position) > cfg.home_radius;
    if commander_outside_home(&own.definition, home, position, cfg) {
        return Ok(result(
            ConstructionSiteStatus::CommanderTether,
            vec![],
            0.,
            0.,
        ));
    }
    // The closed scenario catalog is public. Bound an anonymous echo without
    // selecting a hidden identity, including static weapons as possibilities.
    let unknown = c
        .definitions()
        .iter()
        .flat_map(|d| d.weapons.iter())
        .filter(|w| w.damage > 0.)
        .map(|w| w.range)
        .fold(0., f32::max);
    use super::construction_safety_capture::{SafetyThreatScan, SafetyBoundProvenance, SafetyRefusalBranch};
    let body_capture = capture.as_deref_mut().map(|trace| {
        trace.body_scan.insert(SafetyThreatScan::new(Some(unknown), SafetyBoundProvenance::ClosedCatalogDamagingMaximum))
    });
    let ThreatScan::Discs(discs) = super::builder_work::scan_threats_with_capture(s, b.movement.radius, Some(unknown), body_capture)? else {
        if let Some(trace) = capture.as_deref_mut() { trace.refusal_branch = SafetyRefusalBranch::BodyScanUnbounded; }
        return Ok(result(ConstructionSiteStatus::UnsafeThreat, vec![], 0., 0.));
    };
    // A builder can stand outside a weapon envelope while the wider planned
    // building intersects it. Keep travel clearance sized to the actual moving
    // body, and independently protect the complete prospective footprint.
    let [site_x, site_z] = native(facing).rotated_footprint(target.strategic.footprint);
    let site_radius = (site_x as f32 * 8.).hypot(site_z as f32 * 8.);
    let site_capture = capture.as_deref_mut().map(|trace| {
        trace.site_radius = Some(site_radius);
        trace.rotated_site_footprint = Some([site_x as u32, site_z as u32]);
        trace.site_scan.insert(SafetyThreatScan::new(Some(unknown), SafetyBoundProvenance::ClosedCatalogDamagingMaximum))
    });
    let ThreatScan::Discs(site_discs) = super::builder_work::scan_threats_with_capture(s, site_radius, Some(unknown), site_capture)? else {
        if let Some(trace) = capture.as_deref_mut() { trace.refusal_branch = SafetyRefusalBranch::SiteScanUnbounded; }
        return Ok(result(ConstructionSiteStatus::UnsafeThreat, vec![], 0., 0.));
    };
    if !construction_threat_sites_clear(&discs, &site_discs, position, own.position, capture) {
        return Ok(result(ConstructionSiteStatus::UnsafeThreat, vec![], 0., 0.));
    }
    let mut placement_boxes = public_boxes(s, m, c, builder, &[]);
    placement_boxes.extend(
        mobile_frame_bodies(s, c, builder)
            .iter()
            .map(|circle| (circle.center, circle.radius, circle.radius)),
    );
    for proposal in reserved {
        if let Some((_, definition)) = c.get_by_name(&proposal.definition) {
            let [x, z] = native(proposal.facing).rotated_footprint(definition.strategic.footprint);
            placement_boxes.push((proposal.position, x as f32 * 8., z as f32 * 8.));
        }
    }
    placement_boxes.extend(factory_exit_boxes(s, c, reserved));
    let grid = body_grid(m, &placement_boxes)?;
    let request = placement::PlacementRequest::from_unit_def(
        OccupantId(u64::MAX),
        target,
        Vec2::new(position.x, position.z),
        native(facing),
    );
    if placement::validate_placement(
        m,
        &grid,
        &request,
        CellLayers::building(target.movement.collision_height()),
    )
    .is_err()
    {
        return Ok(result(ConstructionSiteStatus::NoPlacement, vec![], 0., 0.));
    }
    // Only actual bodies and this prospective project block movement. Future
    // plots and factory exits reserve construction space, not physical transit.
    let [target_x, target_z] = native(facing).rotated_footprint(target.strategic.footprint);
    let permit = |a, b| segment_clear(&discs, a, b);
    let mut routing = BodyRouting::new(
        s,
        m,
        c,
        builder,
        &[(position, target_x as f32 * 8., target_z as f32 * 8.)],
        &permit,
        !discs.is_empty(),
    )?;
    let reach = b.strategic.build_distance
        + target.strategic.footprint[0].max(target.strategic.footprint[1]) as f32 * 8.
        - 4.;
    if !routing.clear(own.position, own.position) {
        let reposition = routing.reposition().or_else(|| {
            (b.movement.max_speed > 0.)
                .then(|| routing.reposition_from_prospective(position, reach))
                .flatten()
        });
        if let Some(goal) = reposition {
            let seconds =
                f64::from(own.position.distance(goal)) / f64::from(b.movement.max_speed.max(0.01));
            return Ok(result(
                ConstructionSiteStatus::NeedsReposition,
                vec![own.position, goal],
                seconds,
                0.,
            ));
        }
        return Ok(result(ConstructionSiteStatus::NoRoute, vec![], 0., 0.));
    }
    let mut route = None;
    if own.position.distance(position) <= reach {
        route = Some((vec![own.position], 0.));
    } else {
        let bearing = (own.position.z - position.z).atan2(own.position.x - position.x);
        for offset in [0.0_f32, 45., -45., 90., -90., 135., -135., 180.] {
            let angle = bearing + offset.to_radians();
            let goal = Point2::new(
                position.x + angle.cos() * reach,
                position.z + angle.sin() * reach,
            );
            if let Some(path) = routing.route(goal) {
                let length = path
                    .windows(2)
                    .map(|segment| f64::from(segment[0].distance(segment[1])))
                    .sum::<f64>();
                let seconds = length / f64::from(b.movement.max_speed.max(0.01));
                if route.as_ref().is_none_or(|(_, old)| seconds < *old) {
                    route = Some((path, seconds));
                }
            }
        }
    }
    let Some((route, seconds)) = route else {
        return Ok(result(ConstructionSiteStatus::NoRoute, vec![], 0., 0.));
    };
    let escorts = s
        .units
        .iter()
        .filter(|u| {
            u.active
                && u.health > 0.
                && u.role == UnitRole::Combat
                && u.definition != "armflea"
                && u.range > 0.
                && u.position.distance(position) <= cfg.escort_radius
        })
        .filter_map(|u| s.profiles.get(&u.definition).map(|p| (u, p)))
        .filter(|(_, p)| {
            p.role == UnitRole::Combat
                && p.range > 0.
                && (p.damage > 0. || p.combat.nominal_dps > 0.)
        })
        .map(|(u, p)| {
            (p.cost.metal + p.cost.energy / 60.)
                * f64::from((u.health / u.max_health).clamp(0., 1.))
        })
        .sum::<f64>();
    Ok(result(
        if !forward {
            ConstructionSiteStatus::HomeClear
        } else if !cfg.require_forward_escort || escorts >= cfg.min_escort_value {
            ConstructionSiteStatus::EscortedClear
        } else {
            ConstructionSiteStatus::NeedsEscort
        },
        route,
        seconds,
        escorts,
    ))
}

/// Original ordered predicates; a sink only names the already returned branch.
pub(super) fn construction_threat_sites_clear(
    body: &[super::ThreatDisc], site: &[super::ThreatDisc], position: Point2, builder: Point2,
    mut capture: Option<&mut super::construction_safety_capture::ConstructionSafetyTrace>,
) -> bool {
    use super::construction_safety_capture::SafetyRefusalBranch as B;
    if !segment_clear(site, position, position) {
        if let Some(trace) = capture.as_deref_mut() { trace.refusal_branch = B::SiteFootprint; }
        return false;
    }
    if !segment_clear(body, position, position) {
        if let Some(trace) = capture.as_deref_mut() { trace.refusal_branch = B::SiteCenter; }
        return false;
    }
    if !segment_clear(body, builder, builder) {
        if let Some(trace) = capture { trace.refusal_branch = B::BuilderCenter; }
        return false;
    }
    true
}
