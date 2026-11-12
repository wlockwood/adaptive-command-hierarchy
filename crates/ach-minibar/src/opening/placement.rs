//! Bounded siting diagnostics from public terrain, owned assets and disclosed
//! static contacts. Coverage is a hypothesis for finite attack qualification.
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
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    sync::Mutex,
};

const CELL: f32 = 16.0;
const MAX_ASSETS: usize = 8;
const MAX_SEEDS: usize = 256;
const MAX_CANDIDATES: usize = 192;

#[derive(Clone, Debug, PartialEq)]
pub struct DefenseCandidate {
    pub position: Point2,
    pub facing: BuildFacing,
    pub covered_assets: usize,
    pub avenue_coverage: f32,
    pub travel_seconds: f32,
    pub reason: String,
}

pub struct DefenseSiting {
    pub(super) map: Arc<CompiledMap>,
    pub(super) catalog: Arc<WorldCatalog>,
    terrains: BTreeMap<String, Terrain>,
    egress: Mutex<super::FactoryEgressPlanner>,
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

fn native(facing: BuildFacing) -> NativeFacing {
    match facing {
        BuildFacing::East => NativeFacing::East,
        BuildFacing::West => NativeFacing::West,
        BuildFacing::North => NativeFacing::North,
        BuildFacing::South => NativeFacing::South,
    }
}
/// Static owned heading is disclosed by the adapter. Only source cardinal
/// headings identify a facing; missing/noncardinal facts stay unknown.
pub(super) fn own_static_facing(snapshot: &ActorSnapshot, unit: UnitId) -> Option<BuildFacing> {
    let heading = snapshot.own_kinematics.get(&unit)?.heading;
    if !heading.is_finite() {
        return None;
    }
    [
        BuildFacing::East,
        BuildFacing::South,
        BuildFacing::West,
        BuildFacing::North,
    ]
    .into_iter()
    .find(|f| {
        let delta = heading - native(*f).heading();
        delta.sin().atan2(delta.cos()).abs() < 0.001
    })
}
fn point(value: Vec2) -> Point2 {
    Point2::new(value.x, value.z)
}
fn vector(value: Point2) -> Vec2 {
    Vec2::new(value.x, value.z)
}
fn direction(from: Vec2, to: Vec2) -> Vec2 {
    let delta = to - from;
    if delta.length() > 0.001 {
        delta * (1.0 / delta.length())
    } else {
        Vec2::new(1.0, 0.0)
    }
}
fn primary(definition: &UnitDef) -> Option<&WeaponDef> {
    definition
        .weapons
        .iter()
        .filter(|w| w.damage > 0.0 && w.range > 0.0 && !w.manual_fire && !w.is_shield)
        .max_by(|a, b| a.paper_dps().total_cmp(&b.paper_dps()))
}
fn facing(position: Vec2, prior: Vec2, weapon: &WeaponDef) -> BuildFacing {
    let axis = if weapon.turret {
        weapon.main_direction.unwrap_or([0.0, 0.0, 1.0])
    } else {
        [0.0, 0.0, 1.0]
    };
    let bearing = (prior.z - position.z).atan2(prior.x - position.x) - axis[0].atan2(axis[2]);
    [
        BuildFacing::East,
        BuildFacing::South,
        BuildFacing::West,
        BuildFacing::North,
    ]
    .into_iter()
    .max_by(|a, b| {
        (native(*a).heading() - bearing)
            .cos()
            .total_cmp(&(native(*b).heading() - bearing).cos())
    })
    .unwrap()
}

impl DefenseSiting {
    pub fn new(map: Arc<CompiledMap>, catalog: Arc<WorldCatalog>) -> Self {
        // Public terrain materialization is reused across queries; it runs no
        // economy, actors or simulation and depends only on immutable map data.
        let terrains = map
            .passability
            .iter()
            .filter_map(|layer| {
                map.to_tactical_terrain(&layer.movement_class, CELL)
                    .ok()
                    .map(|terrain| (layer.movement_class.clone(), terrain))
            })
            .collect();
        let egress = Mutex::new(super::FactoryEgressPlanner::new(
            map.clone(),
            catalog.clone(),
        ));
        Self {
            map,
            catalog,
            terrains,
            egress,
        }
    }

    pub fn factory_egress_check(
        &self,
        snapshot: &ActorSnapshot,
        candidate: &super::ProposedFootprint,
        reserved: &[super::ProposedFootprint],
    ) -> Result<super::FactoryEgressCheck, AdapterError> {
        self.egress
            .lock()
            .map_err(|_| err("factory egress cache unavailable"))?
            .check_placement(snapshot, candidate, reserved)
            .map_err(err)
    }

    pub fn factory_egress_layout(
        &self,
        snapshot: &ActorSnapshot,
        reserved: &[super::ProposedFootprint],
    ) -> Result<super::FactoryEgressCheck, AdapterError> {
        self.egress
            .lock()
            .map_err(|_| err("factory egress cache unavailable"))?
            .inspect_layout(snapshot, reserved)
            .map_err(err)
    }

    pub fn candidates(
        &self,
        snapshot: &ActorSnapshot,
        builder: UnitId,
        definition: &str,
        enemy_prior: Point2,
    ) -> Result<Vec<DefenseCandidate>, AdapterError> {
        self.candidates_internal(snapshot, builder, definition, enemy_prior, None)
    }

    /// A caller-authored public approach/choke hint; not an enemy-state oracle.
    /// Focus candidates pass exactly the same build, body-route and line gates.
    pub fn candidates_near(
        &self,
        snapshot: &ActorSnapshot,
        builder: UnitId,
        definition: &str,
        enemy_prior: Point2,
        focus: Point2,
    ) -> Result<Vec<DefenseCandidate>, AdapterError> {
        self.candidates_internal(snapshot, builder, definition, enemy_prior, Some(focus))
    }

    fn candidates_internal(
        &self,
        snapshot: &ActorSnapshot,
        builder: UnitId,
        definition: &str,
        enemy_prior: Point2,
        focus: Option<Point2>,
    ) -> Result<Vec<DefenseCandidate>, AdapterError> {
        snapshot.validate()?;
        if snapshot.map_size != Point2::new(self.map.width, self.map.depth)
            || !enemy_prior.finite()
            || !self.map.contains(enemy_prior.x, enemy_prior.z)
            || focus.is_some_and(|p| !p.finite() || !self.map.contains(p.x, p.z))
        {
            return Err(err("invalid public siting context"));
        }
        let own = snapshot
            .own(builder)
            .ok_or_else(|| err("siting builder is not owned"))?;
        let (_, builder_def) = self
            .catalog
            .get_by_name(&own.definition)
            .ok_or_else(|| err("unknown owned builder definition"))?;
        let (_, defense) = self
            .catalog
            .get_by_name(definition)
            .ok_or_else(|| err("unknown defense definition"))?;
        if !own.active
            || own.health <= 0.0
            || !builder_def.strategic.is_builder
            || !defense.strategic.is_building
            || !builder_def
                .strategic
                .build_options
                .iter()
                .any(|name| name == definition)
        {
            return Err(err("builder cannot construct requested static defense"));
        }
        let weapon = primary(defense)
            .ok_or_else(|| err("requested defense has no automatic damaging weapon"))?;
        let class = snapshot
            .own_movement_classes
            .get(&builder)
            .or(builder_def.strategic.movement_class.as_ref())
            .ok_or_else(|| err("builder movement class is unknown"))?;
        let terrain = self
            .terrains
            .get(class)
            .ok_or_else(|| err("builder movement class has no public mask"))?;
        let speed = builder_def.movement.max_speed;
        let radius = builder_def.movement.radius;
        if !speed.is_finite() || speed <= 0.0 || !radius.is_finite() || radius <= 0.0 {
            return Err(err("builder body or speed is unknown"));
        }
        let start = vector(own.position);
        let prior = vector(enemy_prior);
        let boxes = self.known_boxes(snapshot);
        let grid = self.known_grid(&boxes)?;
        if !body_clear(&self.map, terrain, &grid, start, radius) {
            return Ok(vec![]);
        }
        let route_boxes: Vec<_> = boxes
            .iter()
            .map(|b| KnownBox {
                min: b.min - Vec2::new(radius, radius),
                max: b.max + Vec2::new(radius, radius),
                ..*b
            })
            .collect();
        let mut route_grid = self.known_grid(&route_boxes)?;
        // Router smoothing uses cell-center clearance. Mark full route cells
        // unsafe when any part of the actual body can overlap public terrain;
        // route around these cells instead of discovering a grazing shortcut
        // only during the final body check and rejecting a reachable shelf.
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
        let mut assets: Vec<_> = snapshot
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0)
            .filter(|u| {
                self.catalog
                    .get_by_name(&u.definition)
                    .is_some_and(|(_, d)| {
                        d.strategic.extracts_metal > 0.0 || d.strategic.is_factory
                    })
            })
            .collect();
        assets.sort_by_key(|u| u.id);
        assets.truncate(MAX_ASSETS);
        let mut seeds = Vec::new();
        if let Some(focus) = focus {
            let focus = vector(focus);
            seeds.push(focus);
            for radius in [80.0, 160.0] {
                for index in 0..8 {
                    let angle = index as f32 * std::f32::consts::FRAC_PI_4;
                    seeds.push(focus + Vec2::new(angle.cos(), angle.sin()) * radius);
                }
            }
        }
        let mut avenue = Vec::new();
        let mut approaches = Vec::new();
        for asset in &assets {
            let center = vector(asset.position);
            let toward = direction(center, prior);
            let across = Vec2::new(-toward.z, toward.x);
            for ring in [120.0, 220.0] {
                for index in 0..8 {
                    let angle = index as f32 * std::f32::consts::FRAC_PI_4;
                    seeds.push(center + Vec2::new(angle.cos(), angle.sin()) * ring);
                }
            }
            let mut protected = Vec::new();
            for lateral in [-64.0, 0.0, 64.0] {
                let probe = center + toward * 120.0 + across * lateral;
                if self.map.contains(probe.x, probe.z) {
                    protected.push(probe);
                }
            }
            approaches.push(protected);
            for distance in [160.0, 320.0, 480.0] {
                let probe = center + toward * distance;
                if self.map.contains(probe.x, probe.z) {
                    avenue.push(probe);
                }
                // Public avenue flanks also sample choke-adjacent shelves; no
                // enemy location, invisible blocker or elevation score is used.
                seeds.push(probe + across * 80.0);
                seeds.push(probe - across * 80.0);
            }
        }
        seeds.truncate(MAX_SEEDS);
        let mut seen = BTreeSet::new();
        let mut router = GridRouter::new();
        let mut result = Vec::new();
        let reach = builder_def.strategic.build_distance
            + defense
                .strategic
                .footprint
                .iter()
                .copied()
                .max()
                .unwrap_or(0) as f32
                * 8.0;
        for seed in seeds {
            let face = facing(seed, prior, weapon);
            let position = snap_position(seed, defense.strategic.footprint, native(face));
            let face = facing(position, prior, weapon);
            let position = snap_position(position, defense.strategic.footprint, native(face));
            if !seen.insert((position.x as i32, position.z as i32, native(face).to_u8())) {
                continue;
            }
            let request = PlacementRequest::from_unit_def(
                OccupantId(u64::MAX),
                defense,
                position,
                native(face),
            );
            if validate_placement(
                &self.map,
                &grid,
                &request,
                CellLayers::building(defense.movement.collision_height()),
            )
            .is_err()
            {
                continue;
            }
            let proposed = super::ProposedFootprint {
                definition: definition.into(),
                position: point(position),
                facing: face,
            };
            if !self.factory_egress_check(snapshot, &proposed, &[])?.allowed {
                continue;
            }
            let travel = if start.distance(position) <= reach {
                Some(0.0)
            } else {
                let route = router.find_route(
                    &self.map,
                    &route_grid,
                    &RouteRequest::new(start, position, class)
                        .with_radius(radius)
                        .with_budget(4096)
                        .with_allow_partial(true),
                );
                if !matches!(
                    route.status,
                    RouteStatus::Complete | RouteStatus::Partial | RouteStatus::AlreadyAtGoal
                ) || route
                    .waypoints
                    .last()
                    .is_none_or(|p| p.distance(position) > reach)
                {
                    None
                } else {
                    approach_length(
                        &self.map,
                        terrain,
                        &grid,
                        start,
                        &route.waypoints,
                        position,
                        reach,
                        radius,
                    )
                }
            };
            let Some(length) = travel else {
                continue;
            };
            let covered_assets = approaches
                .iter()
                .filter(|points| {
                    points
                        .iter()
                        .any(|p| coverage(&self.map, terrain, &boxes, defense, position, face, *p))
                })
                .count();
            let covered = avenue
                .iter()
                .filter(|p| coverage(&self.map, terrain, &boxes, defense, position, face, **p))
                .count();
            let avenue_coverage = if avenue.is_empty() {
                0.0
            } else {
                covered as f32 / avenue.len() as f32
            };
            let ballistic = defense.weapons.iter().any(|w| {
                w.weapon_type.eq_ignore_ascii_case("Cannon")
                    && w.projectile_gravity > 0.0
                    && !w.hitscan
            });
            result.push(DefenseCandidate {position:point(position),facing:face,covered_assets,avenue_coverage,travel_seconds:length/speed,
                reason:format!("Known-clear snapped site; reachable builder body; covers {covered_assets} asset approach(s) and {covered}/{} public avenue probes. {} No altitude score; coverage is diagnostic, not attack qualification.",avenue.len(),if ballistic {"Cannon reach follows catalog range model; straight-segment clearance is conservative and ballistic firing remains unqualified."}else{"Automatic ground-weapon reach and public terrain/known-static line checks."})});
        }
        result.sort_by(|a, b| {
            b.covered_assets
                .cmp(&a.covered_assets)
                .then_with(|| b.avenue_coverage.total_cmp(&a.avenue_coverage))
                .then_with(|| a.travel_seconds.total_cmp(&b.travel_seconds))
                .then_with(|| a.position.x.total_cmp(&b.position.x))
                .then_with(|| a.position.z.total_cmp(&b.position.z))
                .then_with(|| native(a.facing).to_u8().cmp(&native(b.facing).to_u8()))
        });
        result.truncate(MAX_CANDIDATES);
        Ok(result)
    }

    fn known_boxes(&self, snapshot: &ActorSnapshot) -> Vec<KnownBox> {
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
                    && d.strategic.is_building {
                        boxes.push(self.definition_box(d, vector(unit.position), 0.0));
                        boxes.extend(self.exit_boxes(
                            d,
                            vector(unit.position),
                            0.0,
                            own_static_facing(snapshot, unit.id).map(native),
                        ));
                    }
        }
        for contact in &snapshot.contacts {
            // Static ghosts remain conservative obstacles. Identified radar
            // sites expand by disclosed error; unknown/mobile echoes do not
            // magically reveal a static identity or footprint.
            if let Some((_, d)) = contact
                .identity
                .as_ref()
                .and_then(|name| self.catalog.get_by_name(name))
                && d.strategic.is_building {
                    boxes.push(self.definition_box(
                        d,
                        vector(contact.position),
                        contact.position_error,
                    ));
                    boxes.extend(self.exit_boxes(
                        d,
                        vector(contact.position),
                        contact.position_error,
                        None,
                    ));
                }
        }
        boxes
    }
    fn definition_box(&self, d: &UnitDef, position: Vec2, error: f32) -> KnownBox {
        // Undisclosed static facing uses a conservative square encompassing
        // either footprint orientation. Exit corridors are separate reservations.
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
            return vec![];
        }
        let radius = d
            .strategic
            .build_options
            .iter()
            .filter_map(|name| self.catalog.get_by_name(name))
            .map(|(_, product)| product.movement.radius)
            .fold(0.0, f32::max);
        // Own heading identifies the actual front. Unknown/enemy orientations
        // remain conservative; an enemy prior never supplies a facing.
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
    fn known_grid(&self, boxes: &[KnownBox]) -> Result<OccupancyGrid, AdapterError> {
        let mut grid = OccupancyGrid::new(self.map.width, self.map.depth, CELL).map_err(err)?;
        for (index, b) in boxes.iter().enumerate() {
            let left = (b.min.x.max(0.0) / CELL).floor() as u32;
            let top = (b.min.z.max(0.0) / CELL).floor() as u32;
            let right = ((b.max.x / CELL).ceil() as u32).min(grid.cols());
            let bottom = ((b.max.z / CELL).ceil() as u32).min(grid.rows());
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
#[expect(clippy::too_many_arguments, reason = "The route query binds map, terrain, occupancy, movement, endpoints, and footprint.")]
fn approach_length(
    map: &CompiledMap,
    terrain: &Terrain,
    grid: &OccupancyGrid,
    start: Vec2,
    waypoints: &[Vec2],
    goal: Vec2,
    reach: f32,
    radius: f32,
) -> Option<f32> {
    let mut previous = start;
    let mut length = 0.0;
    for &end in waypoints {
        let distance = previous.distance(end);
        let steps = (distance / 4.0).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let p = previous + (end - previous) * (step as f32 / steps as f32);
            if !body_clear(map, terrain, grid, p, radius) {
                return None;
            }
            if p.distance(goal) <= reach {
                return Some(length + distance * step as f32 / steps as f32);
            }
        }
        length += distance;
        previous = end;
    }
    None
}
fn coverage(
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
        let source_y = map.ground_height(source.x, source.z)
            + w.firing_origin
                .map_or_else(|| definition.movement.collision_mid_y(), |o| o[1]);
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
                b.fire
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
