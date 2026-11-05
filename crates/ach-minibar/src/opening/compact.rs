//! Bounded commander-opening layout search over public facts and declared proposals.
//! Proposed footprints are local reservations, never observed or spawned entities.
use crate::{AdapterError, err};
use ach_core::{ActorSnapshot, Point2, UnitId, UnitRole, opening::BuildFacing};
use minibar::{
    CompiledMap, GridRouter, RouteRequest, RouteStatus, Terrain, UnitDef, Vec2, WeaponDef,
    WorldCatalog,
    occupancy::{CellLayers, OccupancyGrid, OccupantId},
    placement::{BuildFacing as Facing, PlacementRequest, snap_position, validate_placement},
    range_envelope::{TargetKind, horizontal_reach},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;

const CELL: f32 = 16.;
const GAP: f32 = 16.;
const BEAM: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposedFootprint {
    pub definition: String,
    pub position: Point2,
    pub facing: BuildFacing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompactPowerPlan {
    pub sites: Vec<(String, Point2, BuildFacing)>,
    pub defense_site: ProposedFootprint,
    pub reason: String,
    /// Total commander route distance, with construction stopping at build reach.
    pub estimated_travel: f32,
    /// Maximum mex-relative center distance plus footprint circumradius.
    pub cluster_radius: f32,
}

#[derive(Clone, Copy)]
struct Bounds {
    min: Vec2,
    max: Vec2,
    top: f32,
    fire: bool,
}
impl Bounds {
    fn separated(self, other: Self, gap: f32) -> bool {
        self.max.x + gap <= other.min.x
            || other.max.x + gap <= self.min.x
            || self.max.z + gap <= other.min.z
            || other.max.z + gap <= self.min.z
    }
    fn clears(self, point: Vec2, radius: f32) -> bool {
        let nearest = Vec2::new(
            point.x.clamp(self.min.x, self.max.x),
            point.z.clamp(self.min.z, self.max.z),
        );
        point.distance(nearest) > radius
    }
}
#[derive(Clone)]
struct Site {
    proposal: ProposedFootprint,
    bounds: Bounds,
    radius: f32,
}
#[derive(Clone)]
struct Partial {
    sites: Vec<Site>,
    /// Retain a real, source-qualified LLT reservation throughout the search.
    /// A later tall power building may occlude an earlier target.
    defenses: Vec<Site>,
    station: Vec2,
    travel: f32,
    extent: f32,
}

fn native(f: BuildFacing) -> Facing {
    match f {
        BuildFacing::East => Facing::East,
        BuildFacing::South => Facing::South,
        BuildFacing::West => Facing::West,
        BuildFacing::North => Facing::North,
    }
}
fn vector(p: Point2) -> Vec2 {
    Vec2::new(p.x, p.z)
}
fn point(p: Vec2) -> Point2 {
    Point2::new(p.x, p.z)
}
fn definition<'a>(catalog: &'a WorldCatalog, name: &str) -> Result<&'a UnitDef, AdapterError> {
    catalog
        .get_by_name(name)
        .map(|(_, d)| d)
        .ok_or_else(|| err(format!("compact planner: unknown definition {name}")))
}
fn site(map: &CompiledMap, d: &UnitDef, position: Vec2, facing: BuildFacing) -> Site {
    let face = native(facing);
    let position = snap_position(position, d.strategic.footprint, face);
    let [x, z] = face.rotated_footprint(d.strategic.footprint);
    let half = Vec2::new(x as f32 * 8., z as f32 * 8.);
    Site {
        proposal: ProposedFootprint {
            definition: d.name.clone(),
            position: point(position),
            facing,
        },
        bounds: Bounds {
            min: position - half,
            max: position + half,
            top: map.ground_height(position.x, position.z) + d.movement.collision_height(),
            fire: d.movement.blocks_fire,
        },
        radius: half.length(),
    }
}
fn grid(map: &CompiledMap, boxes: &[Bounds]) -> Result<OccupancyGrid, AdapterError> {
    let mut grid = OccupancyGrid::new(map.width, map.depth, CELL).map_err(err)?;
    for (index, bounds) in boxes.iter().enumerate() {
        let left = (bounds.min.x.max(0.) / CELL).floor() as u32;
        let top = (bounds.min.z.max(0.) / CELL).floor() as u32;
        let right = ((bounds.max.x / CELL).ceil() as u32).min(grid.cols());
        let bottom = ((bounds.max.z / CELL).ceil() as u32).min(grid.rows());
        grid.add_occupant(
            OccupantId(index as u64 + 1),
            None,
            (top..bottom).flat_map(|z| {
                (left..right).map(move |x| ((x, z), CellLayers::building(bounds.top)))
            }),
        );
    }
    Ok(grid)
}
fn valid(map: &CompiledMap, catalog: &WorldCatalog, base: &OccupancyGrid, site: &Site) -> bool {
    let Ok(d) = definition(catalog, &site.proposal.definition) else {
        return false;
    };
    validate_placement(
        map,
        base,
        &PlacementRequest::from_unit_def(
            OccupantId(u64::MAX),
            d,
            vector(site.proposal.position),
            native(site.proposal.facing),
        ),
        CellLayers::building(d.movement.collision_height()),
    )
    .is_ok()
}
fn clear(map: &CompiledMap, terrain: &Terrain, boxes: &[Bounds], p: Vec2, radius: f32) -> bool {
    terrain.is_passable_with_radius(p, radius)
        && map.contains(p.x - radius, p.z - radius)
        && map.contains(p.x + radius, p.z + radius)
        && boxes.iter().all(|bounds| bounds.clears(p, radius))
}
fn segment_clear(
    map: &CompiledMap,
    terrain: &Terrain,
    boxes: &[Bounds],
    a: Vec2,
    b: Vec2,
    radius: f32,
) -> bool {
    let steps = (a.distance(b) / 4.).ceil().max(1.) as usize;
    (0..=steps).all(|i| {
        clear(
            map,
            terrain,
            boxes,
            a + (b - a) * (i as f32 / steps as f32),
            radius,
        )
    })
}

/// Find a legal construction station; no proposal is moved through an obstacle.
#[allow(clippy::too_many_arguments)]
fn approach(
    map: &CompiledMap,
    terrain: &Terrain,
    boxes: &[Bounds],
    occupancy: &OccupancyGrid,
    class: &str,
    start: Vec2,
    target: &Site,
    reach: f32,
    radius: f32,
    router: &mut GridRouter,
) -> Option<(Vec2, f32)> {
    let goal = vector(target.proposal.position);
    if start.distance(goal) <= reach && target.bounds.clears(start, radius) {
        return Some((start, 0.));
    }
    if !target.bounds.clears(start, radius) {
        return None;
    }
    let distance = start.distance(goal);
    let station = start + (goal - start) * ((distance - reach).max(0.) / distance.max(0.001));
    if target.bounds.clears(station, radius)
        && segment_clear(map, terrain, boxes, start, station, radius)
    {
        return Some((station, start.distance(station)));
    }
    let route = router.find_route(
        map,
        occupancy,
        &RouteRequest::new(start, goal, class)
            .with_radius(radius)
            .with_allow_partial(true)
            .with_budget(4096),
    );
    if !matches!(
        route.status,
        RouteStatus::Complete | RouteStatus::Partial | RouteStatus::AlreadyAtGoal
    ) {
        return None;
    }
    let mut previous = start;
    let mut length = 0.;
    for end in route.waypoints {
        let distance = previous.distance(end);
        let steps = (distance / 4.).ceil().max(1.) as usize;
        for i in 1..=steps {
            let p = previous + (end - previous) * (i as f32 / steps as f32);
            if !clear(map, terrain, boxes, p, radius) {
                return None;
            }
            if p.distance(goal) <= reach && target.bounds.clears(p, radius) {
                return Some((p, length + distance * i as f32 / steps as f32));
            }
        }
        length += distance;
        previous = end;
    }
    None
}
fn reach(builder: &UnitDef, target: &Site) -> f32 {
    builder.strategic.build_distance
        + ((target.bounds.max.x - target.bounds.min.x) * 0.5)
            .max((target.bounds.max.z - target.bounds.min.z) * 0.5)
}
fn primary(d: &UnitDef) -> Option<&WeaponDef> {
    d.weapons
        .iter()
        .filter(|w| w.damage > 0. && w.range > 0. && !w.manual_fire && !w.is_shield)
        .max_by(|a, b| a.paper_dps().total_cmp(&b.paper_dps()))
}

fn known_bounds(
    map: &CompiledMap,
    catalog: &WorldCatalog,
    snapshot: &ActorSnapshot,
) -> Result<Vec<Bounds>, AdapterError> {
    let mut boxes: Vec<_> = map
        .static_blockers
        .iter()
        .map(|b| Bounds {
            min: Vec2::new(b.min_x, b.min_z),
            max: Vec2::new(b.max_x, b.max_z),
            top: b.y + b.fire_height,
            fire: b.blocks_fire,
        })
        .collect();
    for u in snapshot.units.iter().filter(|u| u.health > 0.) {
        let d = definition(catalog, &u.definition)?;
        if !d.strategic.is_building {
            continue;
        }
        // Existing facing is undisclosed: reserve both possible footprint axes.
        let side = d.strategic.footprint[0].max(d.strategic.footprint[1]) as f32 * 8.;
        let center = vector(u.position);
        boxes.push(Bounds {
            min: center - Vec2::new(side, side),
            max: center + Vec2::new(side, side),
            top: map.ground_height(center.x, center.z) + d.movement.collision_height(),
            fire: d.movement.blocks_fire,
        });
    }
    for c in &snapshot.contacts {
        let Some(name) = &c.identity else {
            continue;
        };
        let d = definition(catalog, name)?;
        if !d.strategic.is_building {
            continue;
        }
        let half =
            d.strategic.footprint[0].max(d.strategic.footprint[1]) as f32 * 8. + c.position_error;
        let center = vector(c.position);
        boxes.push(Bounds {
            min: center - Vec2::new(half, half),
            max: center + Vec2::new(half, half),
            top: map.ground_height(center.x, center.z) + d.movement.collision_height(),
            fire: d.movement.blocks_fire,
        });
    }
    Ok(boxes)
}

fn reservation(
    map: &CompiledMap,
    catalog: &WorldCatalog,
    p: &ProposedFootprint,
) -> Result<Vec<Bounds>, AdapterError> {
    let d = definition(catalog, &p.definition)?;
    if !p.position.finite() || !d.strategic.is_building {
        return Err(err("compact planner: invalid proposed footprint"));
    }
    let s = site(map, d, vector(p.position), p.facing);
    // Only prospective physical footprints constrain builder transit. Factory
    // corridors are checked separately as placement reservations, never walls.
    Ok(vec![s.bounds])
}
fn power_sites(
    map: &CompiledMap,
    catalog: &WorldCatalog,
    occupancy: &OccupancyGrid,
    d: &UnitDef,
    mex: Vec2,
    start: Vec2,
    radius: f32,
) -> Vec<Site> {
    let mut sites = vec![];
    let mut seen = BTreeSet::new();
    for stride in [96., 112.] {
        for x in -2..=2 {
            for z in -2..=2 {
                for face in [BuildFacing::East, BuildFacing::South] {
                    let s = site(
                        map,
                        d,
                        mex + Vec2::new(x as f32 * stride, z as f32 * stride),
                        face,
                    );
                    let key = (
                        s.bounds.min.x as i32,
                        s.bounds.min.z as i32,
                        s.bounds.max.x as i32,
                        s.bounds.max.z as i32,
                    );
                    if seen.insert(key)
                        && s.bounds.clears(start, radius)
                        && valid(map, catalog, occupancy, &s)
                    {
                        sites.push(s);
                    }
                }
            }
        }
    }
    sites
}
fn compare(a: &Partial, b: &Partial) -> std::cmp::Ordering {
    a.travel
        .total_cmp(&b.travel)
        .then_with(|| a.extent.total_cmp(&b.extent))
        .then_with(|| {
            a.sites
                .iter()
                .map(|s| {
                    (
                        s.proposal.position.x as i32,
                        s.proposal.position.z as i32,
                        native(s.proposal.facing).to_u8(),
                    )
                })
                .cmp(b.sites.iter().map(|s| {
                    (
                        s.proposal.position.x as i32,
                        s.proposal.position.z as i32,
                        native(s.proposal.facing).to_u8(),
                    )
                }))
        })
}

fn clears_factory_aprons(site: &Site, aprons: &[super::FactoryEgressBounds]) -> bool {
    aprons.iter().all(|a| {
        site.bounds.max.x <= a.min.x
            || a.max.x <= site.bounds.min.x
            || site.bounds.max.z <= a.min.z
            || a.max.z <= site.bounds.min.z
    })
}

/// Plan the explicit first-mex power cluster without a live World or placement oracle.
#[allow(clippy::too_many_arguments)]
pub fn plan_compact_power(
    map: &CompiledMap,
    catalog: &WorldCatalog,
    snapshot: &ActorSnapshot,
    builder: UnitId,
    mex: Point2,
    definitions: &[String],
    reserved: &[ProposedFootprint],
    enemy_prior: Point2,
) -> Result<CompactPowerPlan, AdapterError> {
    snapshot.validate()?;
    if snapshot.tick.0 != 0
        || snapshot.map_size != Point2::new(map.width, map.depth)
        || !mex.finite()
        || !enemy_prior.finite()
        || definitions.is_empty()
        || definitions.len() > 9
        || reserved.len() > 256
    {
        return Err(err("compact planner: invalid opening request"));
    }
    let own = snapshot
        .own(builder)
        .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
        .ok_or_else(|| err("compact planner: active owned builder required"))?;
    let builder_def = definition(catalog, &own.definition)?;
    if !builder_def.strategic.is_builder
        || builder_def.strategic.build_distance <= 0.
        || builder_def.movement.radius <= 0.
        || own.speed <= 0.
    {
        return Err(err("compact planner: unknown construction body or reach"));
    }
    let class = snapshot
        .own_movement_classes
        .get(&builder)
        .ok_or_else(|| err("compact planner: movement class unknown"))?;
    let terrain = map.to_tactical_terrain(class, CELL).map_err(err)?;
    let mex_def = definition(catalog, "armmex")?;
    let tower_def = definition(catalog, "armllt")?;
    if mex_def.strategic.extracts_metal <= 0. || primary(tower_def).is_none() {
        return Err(err(
            "compact planner: source mex/automatic LLT capability required",
        ));
    }
    for name in definitions
        .iter()
        .map(String::as_str)
        .chain(["armmex", "armllt"])
    {
        if !builder_def
            .strategic
            .build_options
            .iter()
            .any(|option| option == name)
        {
            return Err(err(format!(
                "compact planner: builder menu excludes {name}"
            )));
        }
        let d = definition(catalog, name)?;
        if !d.strategic.is_building {
            return Err(err("compact planner: static footprint required"));
        }
    }
    for name in definitions {
        let d = definition(catalog, name)?;
        if d.strategic.is_factory
            || d.strategic.extracts_metal > 0.
            || !(d.strategic.energy_make > 0.
                || d.strategic.energy_upkeep < 0.
                || d.strategic.wind_generator > 0.)
        {
            return Err(err(
                "compact planner: requested definition is not power generation",
            ));
        }
    }
    let start = vector(own.position);
    let radius = builder_def.movement.radius;
    // One immutable context and bounded cache per opening layout search. The
    // common runtime shares its context through DefenseSiting instead.
    let mut egress =
        super::FactoryEgressPlanner::new(Arc::new(map.clone()), Arc::new(catalog.clone()));
    let aprons = egress.reserved_aprons(snapshot, reserved).map_err(err)?;
    let mut base = known_bounds(map, catalog, snapshot)?;
    for p in reserved {
        base.extend(reservation(map, catalog, p)?);
    }
    if !clear(map, &terrain, &base, start, radius) {
        return Err(err(
            "compact planner: initial body station blocked or unknown",
        ));
    }
    let base_grid = grid(map, &base)?;
    let mex = site(map, mex_def, vector(mex), BuildFacing::East);
    if !valid(map, catalog, &base_grid, &mex) {
        return Err(err("compact planner: initial mex site unavailable"));
    }
    if !egress
        .check_placement(snapshot, &mex.proposal, reserved)
        .map_err(err)?
        .allowed
    {
        return Err(err(
            "compact planner: initial mex blocks land-factory egress",
        ));
    }
    let center = vector(mex.proposal.position);
    let mut router = GridRouter::new();
    let (station, travel) = approach(
        map,
        &terrain,
        &base,
        &base_grid,
        class,
        start,
        &mex,
        reach(builder_def, &mex),
        radius,
        &mut router,
    )
    .ok_or_else(|| err("compact planner: no body-clear route to initial mex build reach"))?;
    base.push(mex.bounds);
    let placement_grid = grid(map, &base)?;
    let weapon = primary(tower_def).expect("validated primary");
    let mut defenses = vec![];
    for x in -4..=4 {
        for z in -4..=4 {
            for face in [
                BuildFacing::East,
                BuildFacing::South,
                BuildFacing::West,
                BuildFacing::North,
            ] {
                let tower = site(
                    map,
                    tower_def,
                    center + Vec2::new(x as f32 * 56., z as f32 * 56.),
                    face,
                );
                if tower.bounds.clears(start, radius)
                    && clears_factory_aprons(&tower, &aprons)
                    && base.iter().all(|b| tower.bounds.separated(*b, GAP))
                    && valid(map, catalog, &base_grid, &tower)
                    && covers(map, &terrain, weapon, tower_def, &tower, &mex, &base)
                {
                    defenses.push(tower);
                }
            }
        }
    }
    if defenses.is_empty() {
        return Err(err(
            "compact planner: no source LLT site covers the initial mex",
        ));
    }
    let mut candidates = std::collections::BTreeMap::new();
    for name in definitions {
        if !candidates.contains_key(name) {
            candidates.insert(
                name.clone(),
                power_sites(
                    map,
                    catalog,
                    &placement_grid,
                    definition(catalog, name)?,
                    center,
                    start,
                    radius,
                ),
            );
        }
    }
    for sites in candidates.values_mut() {
        sites.retain(|site| clears_factory_aprons(site, &aprons));
    }
    let mut beam = vec![Partial {
        sites: vec![],
        defenses,
        station,
        travel,
        extent: mex.radius,
    }];
    for name in definitions {
        let mut next = vec![];
        for state in &beam {
            let mut boxes = base.clone();
            boxes.extend(state.sites.iter().map(|s| s.bounds));
            let occupancy = grid(map, &boxes)?;
            for candidate in &candidates[name] {
                if !boxes
                    .iter()
                    .all(|bounds| candidate.bounds.separated(*bounds, GAP))
                {
                    continue;
                }
                let Some((station, distance)) = approach(
                    map,
                    &terrain,
                    &boxes,
                    &occupancy,
                    class,
                    state.station,
                    candidate,
                    reach(builder_def, candidate),
                    radius,
                    &mut router,
                ) else {
                    continue;
                };
                let mut child = state.clone();
                child.sites.push(candidate.clone());
                // Qualify coverage before pruning by construction travel. In
                // particular, a short route must not eliminate the only layout
                // whose wind generators leave every LLT firing line clear.
                let mut proposed_boxes = boxes.clone();
                proposed_boxes.push(candidate.bounds);
                child.defenses.retain(|tower| {
                    tower.bounds.separated(candidate.bounds, GAP)
                        && std::iter::once(&mex)
                            .chain(child.sites.iter())
                            .all(|target| {
                                covers(
                                    map,
                                    &terrain,
                                    weapon,
                                    tower_def,
                                    tower,
                                    target,
                                    &proposed_boxes,
                                )
                            })
                });
                if child.defenses.is_empty() {
                    continue;
                }
                child.station = station;
                child.travel += distance;
                child.extent = child
                    .extent
                    .max(center.distance(vector(candidate.proposal.position)) + candidate.radius);
                next.push(child);
            }
        }
        next.sort_by(compare);
        // Qualify ranked cumulative layouts, never the thousands of raw inner
        // candidates/coverage pairs. No rejected layout can enter the beam.
        let mut qualified = vec![];
        for state in next.into_iter().take(64) {
            let Some((candidate, previous)) = state.sites.split_last() else {
                continue;
            };
            let mut proposed = reserved.to_vec();
            proposed.push(mex.proposal.clone());
            proposed.extend(previous.iter().map(|site| site.proposal.clone()));
            if egress
                .check_placement(snapshot, &candidate.proposal, &proposed)
                .map_err(err)?
                .allowed
            {
                qualified.push(state);
                if qualified.len() == BEAM {
                    break;
                }
            }
        }
        beam = qualified;
        if beam.is_empty() {
            return Err(err(
                "compact planner: no separated reachable cluster retaining source LLT coverage in bounded 96/112 grid",
            ));
        }
    }
    let mut best: Option<(Partial, Site)> = None;
    let mut final_egress_checks = 0;
    for state in beam {
        let mut boxes = base.clone();
        boxes.extend(state.sites.iter().map(|s| s.bounds));
        let occupancy = grid(map, &boxes)?;
        for tower in &state.defenses {
            let Some((station, distance)) = approach(
                map,
                &terrain,
                &boxes,
                &occupancy,
                class,
                state.station,
                tower,
                reach(builder_def, tower),
                radius,
                &mut router,
            ) else {
                continue;
            };
            let mut scored = state.clone();
            scored.station = station;
            scored.travel += distance;
            if best
                .as_ref()
                .is_none_or(|(old, _)| compare(&scored, old).is_lt())
            {
                if final_egress_checks >= 64 {
                    continue;
                }
                final_egress_checks += 1;
                let mut proposed = reserved.to_vec();
                proposed.push(mex.proposal.clone());
                proposed.extend(state.sites.iter().map(|site| site.proposal.clone()));
                if !egress
                    .check_placement(snapshot, &tower.proposal, &proposed)
                    .map_err(err)?
                    .allowed
                {
                    continue;
                }
                best = Some((scored, tower.clone()));
            }
        }
    }
    let (state, tower) = best.ok_or_else(|| {
        err("compact planner: no single source LLT has qualified full-cluster coverage and access")
    })?;
    Ok(CompactPowerPlan {
        sites: state
            .sites
            .iter()
            .map(|s| {
                (
                    s.proposal.definition.clone(),
                    s.proposal.position,
                    s.proposal.facing,
                )
            })
            .collect(),
        defense_site: tower.proposal,
        estimated_travel: state.travel,
        cluster_radius: state.extent,
        reason: format!(
            "Bounded 96/112-grid beam search: {:.1} total commander route distance including first mex and LLT, {:.1} mex-relative cluster radius; 16-unit footprint gaps; source-sized factory aprons and cumulative exterior routes retained. At most 64 ranked egress checks per beam depth and 64 final defense checks. Source LLT range/arc and public static line checks cover every proposed power footprint plus mex. This is static coverage/access evidence, not native steering, wind output or future shots. Public enemy prior ({:.0},{:.0}) is not observed enemy state.",
            state.travel, state.extent, enemy_prior.x, enemy_prior.z
        ),
    })
}

fn covers(
    map: &CompiledMap,
    terrain: &Terrain,
    weapon: &WeaponDef,
    tower_def: &UnitDef,
    tower: &Site,
    target: &Site,
    boxes: &[Bounds],
) -> bool {
    if !weapon.only_target_categories.is_empty()
        && !weapon.only_target_categories.iter().any(|c| {
            [
                "ALL", "LAND", "SURFACE", "NOTAIR", "NOTSUB", "NOTSHIP", "MOBILE",
            ]
            .iter()
            .any(|v| c.eq_ignore_ascii_case(v))
        })
    {
        return false;
    }
    let heading = native(tower.proposal.facing).heading();
    let origin = weapon
        .firing_origin
        .unwrap_or([0., tower_def.movement.collision_mid_y(), 0.]);
    let center = vector(tower.proposal.position);
    let source = center
        + Vec2::new(
            heading.cos() * origin[2] - heading.sin() * origin[0],
            heading.sin() * origin[2] + heading.cos() * origin[0],
        );
    let source_y = map.ground_height(center.x, center.z) + origin[1];
    let goal = vector(target.proposal.position);
    let target_y = map.ground_height(goal.x, goal.z);
    if source.distance(goal) + target.radius
        > weapon.range.min(horizontal_reach(
            weapon,
            source_y,
            target_y,
            TargetKind::Position,
        ))
    {
        return false;
    }
    let delta = goal - source;
    let axis = if weapon.turret {
        weapon.main_direction.unwrap_or([0., 0., 1.])
    } else {
        [0., 0., 1.]
    };
    let world_axis = [
        axis[2] * heading.cos() - axis[0] * heading.sin(),
        axis[1],
        axis[2] * heading.sin() + axis[0] * heading.cos(),
    ];
    let length = (delta.length_squared() + (target_y - source_y).powi(2)).sqrt();
    let axis_length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let half_angle = if weapon.turret {
        weapon.max_angle_difference.map(|a| a.to_radians() * 0.5)
    } else {
        Some(weapon.fire_tolerance.max(0.001))
    };
    if half_angle.is_some_and(|angle| {
        axis_length <= 0.
            || length <= 0.
            || (delta.x * world_axis[0]
                + (target_y - source_y) * world_axis[1]
                + delta.z * world_axis[2])
                / (length * axis_length)
                < angle.cos()
    }) {
        return false;
    }
    let yaw = (delta.z.atan2(delta.x) - heading)
        .sin()
        .atan2((delta.z.atan2(delta.x) - heading).cos())
        .abs();
    if weapon
        .turret_yaw_limit_degrees
        .is_some_and(|limit| yaw > limit.to_radians())
        || (!weapon.turret && yaw > weapon.fire_tolerance.max(0.001))
    {
        return false;
    }
    if !terrain.has_line_of_sight_3d(source, source_y, goal, target_y, 0.) {
        return false;
    }
    let steps = (source.distance(goal) / 4.).ceil().max(1.) as usize;
    (1..steps).all(|i| {
        let t = i as f32 / steps as f32;
        let p = source + delta * t;
        let y = source_y + (target_y - source_y) * t;
        !boxes.iter().any(|b| {
            b.fire
                && !(b.min == target.bounds.min && b.max == target.bounds.max)
                && p.x >= b.min.x
                && p.x <= b.max.x
                && p.z >= b.min.z
                && p.z <= b.max.z
                && y <= b.top
        })
    })
}
