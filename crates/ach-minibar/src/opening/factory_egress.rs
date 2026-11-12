//! Bounded prospective land-factory layout checks over immutable public maps.
//! Corridors reserve construction space; they never become movement orders,
//! observed assets, dynamic occupancy or enemy-identity guesses.
use super::ProposedFootprint;
use ach_core::{opening::BuildFacing, *};
use minibar::{
    CompiledMap, GridRouter, RouteRequest, RouteStatus, UnitDef, Vec2, WorldCatalog,
    construction::factory_exit_geometry, occupancy::*, placement::BuildFacing as Facing,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
};

const CELL: f32 = 16.;
const APRON: f32 = 128.;
const MARGIN: f32 = 16.;
const EXTERIOR: f32 = 64.;
const MAX_ROUTE: f32 = 1024.;
const MAX_NODES: usize = 4096;
const MAX_SEARCHES: usize = 64;
const MAX_LAYOUT: usize = 128;
const MAX_FACTORIES: usize = 8;
const MAX_CORRIDORS: usize = 32;
/// Nearby structures belong to the local base even across open yards. After
/// this seed, include connected structures with at most 128-unit edge gaps.
const BASE_SEED: f32 = 384.;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactoryEgressBounds {
    pub min: Point2,
    pub max: Point2,
}
impl FactoryEgressBounds {
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.z <= other.max.z
            && other.min.z <= self.max.z
    }
    fn key(self) -> [u32; 4] {
        [
            self.min.x.to_bits(),
            self.min.z.to_bits(),
            self.max.x.to_bits(),
            self.max.z.to_bits(),
        ]
    }
    fn union(self, other: Self) -> Self {
        Self {
            min: Point2::new(self.min.x.min(other.min.x), self.min.z.min(other.min.z)),
            max: Point2::new(self.max.x.max(other.max.x), self.max.z.max(other.max.z)),
        }
    }
    fn distance(self, p: Point2) -> f32 {
        (p.x - p.x.clamp(self.min.x, self.max.x)).hypot(p.z - p.z.clamp(self.min.z, self.max.z))
    }
    fn gap(self, other: Self) -> f32 {
        (other.min.x - self.max.x)
            .max(self.min.x - other.max.x)
            .max(0.)
            .hypot(
                (other.min.z - self.max.z)
                    .max(self.min.z - other.max.z)
                    .max(0.),
            )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FactoryEgressCorridor {
    pub factory: Option<UnitId>,
    pub factory_position: Point2,
    pub facing: BuildFacing,
    pub movement_class: String,
    pub radius: f32,
    /// Actual product body from the source build pad through the release line.
    /// The larger construction-margin radius applies only to `waypoints`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_prefix: Option<[Point2; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_radius: Option<f32>,
    pub apron: FactoryEgressBounds,
    pub waypoints: Vec<Point2>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FactoryEgressStats {
    pub cache_hits: usize,
    pub searches: usize,
    pub expanded_nodes: usize,
    pub cache_entries: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FactoryEgressCheck {
    pub allowed: bool,
    pub reason: String,
    pub stats: FactoryEgressStats,
    pub corridors: Vec<FactoryEgressCorridor>,
}

#[derive(Clone)]
struct Body {
    name: String,
    bounds: FactoryEgressBounds,
    base: bool,
}
#[derive(Clone)]
struct Factory {
    id: Option<UnitId>,
    name: String,
    position: Point2,
    facings: Vec<Facing>,
    body: usize,
    unknown: bool,
}
#[derive(Clone)]
struct Layout {
    bodies: Vec<Body>,
    factories: Vec<Factory>,
    side: u8,
}
#[derive(Clone, PartialEq, Eq)]
struct LayoutKey {
    side: u8,
    bodies: Vec<(String, [u32; 4], bool)>,
    factories: Vec<(u64, String, [u32; 2], Vec<u8>)>,
}
#[derive(Clone)]
struct Cached {
    allowed: bool,
    reason: String,
    corridors: Vec<FactoryEgressCorridor>,
}

/// One map/catalog generation. Holding immutable Arcs avoids hashing terrain
/// for every placement; construct a new planner when either source changes.
pub struct FactoryEgressPlanner {
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
    terrain: Option<Arc<TerrainKnowledge>>,
    features: Vec<FactoryEgressBounds>,
    base_grid: Option<OccupancyGrid>,
    cache: VecDeque<(LayoutKey, Cached)>,
}
impl FactoryEgressPlanner {
    pub fn new(map: Arc<CompiledMap>, catalog: Arc<WorldCatalog>) -> Self {
        let features = map
            .static_blockers
            .iter()
            .filter(|b| b.blocks_movement)
            .map(|b| FactoryEgressBounds {
                min: Point2::new(b.min_x, b.min_z),
                max: Point2::new(b.max_x, b.max_z),
            })
            .collect::<Vec<_>>();
        let bounded = (map.width / CELL).ceil() * (map.depth / CELL).ceil() <= 1_048_576.
            && features.len() <= 4096;
        let terrain = if bounded {
            crate::terrain_knowledge::from_compiled_map(&map).ok()
        } else {
            None
        };
        let base_grid = if bounded {
            make_grid(&map, &features).ok()
        } else {
            None
        };
        Self {
            map,
            catalog,
            terrain,
            features,
            base_grid,
            cache: VecDeque::new(),
        }
    }

    /// Qualify exactly the supplied actor layout, without inventing a candidate
    /// plot. Useful for recording current source geometry and bounded results.
    pub fn inspect_layout(
        &mut self,
        s: &ActorSnapshot,
        reserved: &[ProposedFootprint],
    ) -> Result<FactoryEgressCheck, CoreError> {
        let layout = self.layout(s, reserved)?;
        let mut stats = FactoryEgressStats::default();
        let result = self.cached_plan(&layout, &mut stats);
        stats.cache_entries = self.cache.len();
        Ok(FactoryEgressCheck {
            allowed: result.allowed,
            reason: result.reason,
            stats,
            corridors: result.corridors,
        })
    }

    /// Source-sized front rectangles for a cheap caller-side beam prefilter.
    /// This does not claim that the later route itself has been qualified.
    pub fn reserved_aprons(
        &self,
        s: &ActorSnapshot,
        reserved: &[ProposedFootprint],
    ) -> Result<Vec<FactoryEgressBounds>, CoreError> {
        let layout = self.layout(s, reserved)?;
        let mut result = vec![];
        for factory in &layout.factories {
            let profiles = self
                .profiles(factory)
                .map_err(|_| CoreError::MissingPrerequisite)?;
            if profiles.is_empty() {
                continue;
            }
            let widest = profiles.values().copied().fold(0., f32::max);
            for face in &factory.facings {
                result.push(self.apron(factory, *face, widest).0);
            }
        }
        Ok(result)
    }

    pub fn check_placement(
        &mut self,
        s: &ActorSnapshot,
        candidate: &ProposedFootprint,
        reserved: &[ProposedFootprint],
    ) -> Result<FactoryEgressCheck, CoreError> {
        let (_, definition) = self
            .catalog
            .get_by_name(&candidate.definition)
            .ok_or(CoreError::UnknownIdentity)?;
        if !definition.strategic.is_building {
            return Err(CoreError::InvalidTarget);
        }
        let candidate_bounds = proposal_bounds(candidate, definition)?;
        let is_factory = definition.strategic.is_factory;
        let mut plans = reserved.to_vec();
        if is_factory && !plans.contains(candidate) {
            plans.push(candidate.clone());
        }
        let base = self.layout(s, &plans)?;
        let mut stats = FactoryEgressStats::default();
        let baseline = self.cached_plan(&base, &mut stats);
        let result = if !baseline.allowed || is_factory {
            baseline
        } else if baseline
            .corridors
            .iter()
            .any(|c| c.apron.intersects(candidate_bounds))
        {
            Cached {
                allowed: false,
                reason: "candidate blocks a land-factory release apron".into(),
                corridors: baseline.corridors,
            }
        } else {
            let mut changed = base.clone();
            changed.bodies.push(Body {
                name: candidate.definition.clone(),
                bounds: candidate_bounds,
                base: true,
            });
            canonicalize(&mut changed);
            let obstructs = baseline.corridors.iter().any(|c| {
                c.waypoints
                    .windows(2)
                    .any(|p| !segment_clear(p[0], p[1], c.radius, candidate_bounds))
                    || c.release_prefix
                        .as_ref()
                        .zip(c.release_radius)
                        .is_some_and(|(p, r)| !segment_clear(p[0], p[1], r, candidate_bounds))
            });
            let endpoint = baseline.corridors.iter().any(|c| {
                candidate_bounds.distance(*c.waypoints.last().unwrap_or(&c.factory_position))
                    < EXTERIOR + c.radius
            });
            let interior = baseline.corridors.iter().any(|c| {
                changed
                    .factories
                    .iter()
                    .find(|f| f.id == c.factory && f.position == c.factory_position)
                    .is_some_and(|f| {
                        cluster(&changed, f)
                            .distance(*c.waypoints.last().unwrap_or(&c.factory_position))
                            < EXTERIOR + c.radius
                    })
            });
            if obstructs || interior || endpoint {
                self.cached_plan(&changed, &mut stats)
            } else {
                baseline
            }
        };
        stats.cache_entries = self.cache.len();
        Ok(FactoryEgressCheck {
            allowed: result.allowed,
            reason: result.reason,
            stats,
            corridors: result.corridors,
        })
    }

    fn layout(
        &self,
        s: &ActorSnapshot,
        reserved: &[ProposedFootprint],
    ) -> Result<Layout, CoreError> {
        s.validate()?;
        if s.map_size != Point2::new(self.map.width, self.map.depth) {
            return Err(CoreError::InvalidInput);
        }
        let mut layout = Layout {
            bodies: vec![],
            factories: vec![],
            side: s.side,
        };
        for own in s.units.iter().filter(|u| u.health > 0. || !u.active) {
            let Some((_, definition)) = self.catalog.get_by_name(&own.definition) else {
                if matches!(own.role, UnitRole::Factory | UnitRole::Structure) {
                    return Err(CoreError::UnknownIdentity);
                }
                continue;
            };
            if !definition.strategic.is_building {
                continue;
            }
            let known = s
                .own_kinematics
                .get(&own.id)
                .and_then(|k| heading_facing(k.heading));
            let remembered = reserved
                .iter()
                .find(|p| {
                    p.definition == own.definition
                        && proposal_bounds(p, definition).is_ok_and(|bounds| {
                            Point2::new(
                                (bounds.min.x + bounds.max.x) * 0.5,
                                (bounds.min.z + bounds.max.z) * 0.5,
                            ) == own.position
                        })
                })
                .map(|p| native(p.facing));
            let face = known.or_else(|| {
                if s.own_kinematics.contains_key(&own.id) {
                    None
                } else {
                    remembered
                }
            });
            let bounds = unit_bounds(own.position, definition, face);
            layout.bodies.push(Body {
                name: own.definition.clone(),
                bounds,
                base: true,
            });
            if definition.strategic.is_factory {
                layout.factories.push(Factory {
                    id: Some(own.id),
                    name: own.definition.clone(),
                    position: own.position,
                    facings: face.map_or_else(all_facings, |f| vec![f]),
                    body: 0,
                    unknown: face.is_none(),
                });
            }
        }
        for proposal in reserved {
            let definition = self
                .catalog
                .get_by_name(&proposal.definition)
                .ok_or(CoreError::UnknownIdentity)?
                .1;
            if !definition.strategic.is_building {
                return Err(CoreError::InvalidTarget);
            }
            let bounds = proposal_bounds(proposal, definition)?;
            let position = Point2::new(
                (bounds.min.x + bounds.max.x) * 0.5,
                (bounds.min.z + bounds.max.z) * 0.5,
            );
            let own_factory = layout
                .factories
                .iter()
                .any(|f| f.name == proposal.definition && f.position == position);
            if own_factory {
                continue;
            }
            layout.bodies.push(Body {
                name: proposal.definition.clone(),
                bounds,
                base: true,
            });
            if definition.strategic.is_factory
                && !layout
                    .factories
                    .iter()
                    .any(|f| f.name == proposal.definition && f.position == position)
            {
                layout.factories.push(Factory {
                    id: None,
                    name: proposal.definition.clone(),
                    position,
                    facings: vec![native(proposal.facing)],
                    body: 0,
                    unknown: false,
                });
            }
        }
        for contact in &s.contacts {
            let Some((_, definition)) = contact
                .identity
                .as_ref()
                .and_then(|name| self.catalog.get_by_name(name))
            else {
                continue;
            };
            if !definition.strategic.is_building {
                continue;
            }
            let mut bounds = unit_bounds(contact.position, definition, None);
            bounds.min.x -= contact.position_error;
            bounds.min.z -= contact.position_error;
            bounds.max.x += contact.position_error;
            bounds.max.z += contact.position_error;
            layout.bodies.push(Body {
                name: definition.name.clone(),
                bounds,
                base: false,
            });
        }
        canonicalize(&mut layout);
        Ok(layout)
    }

    fn profiles(&self, factory: &Factory) -> Result<BTreeMap<String, f32>, String> {
        let definition = self
            .catalog
            .get_by_name(&factory.name)
            .ok_or("factory source definition missing")?
            .1;
        let mut profiles: BTreeMap<String, f32> = BTreeMap::new();
        for name in &definition.strategic.build_options {
            let product = self
                .catalog
                .get_by_name(name)
                .ok_or_else(|| format!("unknown source product {name}"))?
                .1;
            if product.flight.is_some()
                || !product.strategic.is_mobile
                || product.strategic.is_building
                || product.movement.max_speed <= 0.
                || product
                    .strategic
                    .build_constraints
                    .min_water_depth
                    .is_some_and(|d| d > 0.)
            {
                continue;
            }
            let class = product
                .strategic
                .movement_class
                .as_ref()
                .ok_or_else(|| format!("ground product {name} has no movement class"))?;
            let upper = class.to_ascii_uppercase();
            if ["SHIP", "BOAT", "SUBMARINE", "AIR", "VTOL"]
                .iter()
                .any(|token| upper.contains(token))
            {
                continue;
            }
            if !product.movement.radius.is_finite() || product.movement.radius <= 0. {
                return Err(format!("invalid source radius for {name}"));
            }
            profiles
                .entry(class.clone())
                .and_modify(|r| *r = r.max(product.movement.radius))
                .or_insert(product.movement.radius);
        }
        Ok(profiles)
    }

    fn apron(
        &self,
        factory: &Factory,
        face: Facing,
        widest: f32,
    ) -> (FactoryEgressBounds, Point2, Point2, Point2) {
        let definition = self.catalog.get_by_name(&factory.name).unwrap().1;
        let geometry = factory_exit_geometry(
            Vec2::new(factory.position.x, factory.position.z),
            definition.strategic.footprint,
            face,
            definition.strategic.build_constraints.yardmap.as_deref(),
            widest,
        );
        let start = Point2::new(geometry.goal.x, geometry.goal.z);
        let pad = Point2::new(geometry.pad.x, geometry.pad.z);
        let end = Point2::new(
            start.x + geometry.direction.x * APRON,
            start.z + geometry.direction.z * APRON,
        );
        let width = widest + MARGIN;
        let bounds = if geometry.direction.x != 0. {
            FactoryEgressBounds {
                min: Point2::new(start.x.min(end.x), start.z - width),
                max: Point2::new(start.x.max(end.x), start.z + width),
            }
        } else {
            FactoryEgressBounds {
                min: Point2::new(start.x - width, start.z.min(end.z)),
                max: Point2::new(start.x + width, start.z.max(end.z)),
            }
        };
        (bounds, pad, start, end)
    }

    fn cached_plan(&mut self, layout: &Layout, stats: &mut FactoryEgressStats) -> Cached {
        let key = layout_key(layout);
        if let Some(index) = self.cache.iter().position(|(known, _)| *known == key) {
            let entry = self.cache.remove(index).unwrap();
            let answer = entry.1.clone();
            self.cache.push_back(entry);
            stats.cache_hits += 1;
            return answer;
        }
        let prior_work = (stats.expanded_nodes, stats.searches);
        let result = self.plan(layout, stats);
        // A second layout may inherit a partly spent per-check budget. Do not
        // permanently cache that incidental budget shortfall as a layout fact.
        if !result.allowed
            && (prior_work.0 > 0 || prior_work.1 > 0)
            && (stats.expanded_nodes >= MAX_NODES || stats.searches >= MAX_SEARCHES)
        {
            return result;
        }
        if self.cache.len() == 64 {
            self.cache.pop_front();
        }
        self.cache.push_back((key, result.clone()));
        result
    }

    fn plan(&self, layout: &Layout, stats: &mut FactoryEgressStats) -> Cached {
        let mut corridors = vec![];
        let fail = |reason: String, corridors: Vec<FactoryEgressCorridor>| Cached {
            allowed: false,
            reason,
            corridors,
        };
        let mut prepared_profiles = vec![];
        for factory in &layout.factories {
            let profiles = match self.profiles(factory) {
                Ok(p) => p,
                Err(e) => return fail(e, corridors),
            };
            if !profiles.is_empty() {
                prepared_profiles.push((factory, profiles));
            }
        }
        if prepared_profiles.is_empty() {
            return Cached {
                allowed: true,
                reason: "no land-factory corridor affected".into(),
                corridors,
            };
        }
        if layout.bodies.len() > MAX_LAYOUT || prepared_profiles.len() > MAX_FACTORIES {
            return fail(
                "factory egress public layout limit exceeded".into(),
                corridors,
            );
        }
        let Some(terrain) = &self.terrain else {
            return fail(
                "factory egress public terrain exceeds qualification limits".into(),
                corridors,
            );
        };
        let mut router = GridRouter::new();
        let mut native_cached = BTreeSet::new();
        let mut grid = None;
        for (factory, profiles) in prepared_profiles {
            let widest = profiles.values().copied().fold(0., f32::max);
            let base = cluster(layout, factory);
            for face in &factory.facings {
                if profiles.is_empty() {
                    continue;
                }
                let (apron, pad, start, end) = self.apron(factory, *face, widest);
                if layout
                    .bodies
                    .iter()
                    .enumerate()
                    .any(|(i, b)| i != factory.body && apron.intersects(b.bounds))
                    || self.features.iter().any(|b| apron.intersects(*b))
                {
                    return fail(
                        format!(
                            "{}factory apron is blocked at ({:.0},{:.0})",
                            if factory.unknown {
                                "unknown heading; conservative "
                            } else {
                                ""
                            },
                            factory.position.x,
                            factory.position.z
                        ),
                        corridors,
                    );
                }
                for (class, source_radius) in &profiles {
                    if corridors.len() >= MAX_CORRIDORS {
                        return fail(
                            "factory egress profile/facing limit exceeded".into(),
                            corridors,
                        );
                    }
                    if !terrain
                        .passability
                        .iter()
                        .any(|p| p.movement_class == *class)
                    {
                        return fail(
                            format!("factory egress movement mask missing: {class}"),
                            corridors,
                        );
                    }
                    let radius = source_radius + MARGIN;
                    let clear_at = |a: Point2, b: Point2, body_radius: f32, skip: Option<usize>| {
                        terrain_segment_clear(terrain, class, a, b, body_radius)
                            && self
                                .features
                                .iter()
                                .all(|body| segment_clear(a, b, body_radius, *body))
                            && layout.bodies.iter().enumerate().all(|(i, body)| {
                                Some(i) == skip || segment_clear(a, b, body_radius, body.bounds)
                            })
                    };
                    if !clear_at(pad, start, *source_radius, Some(factory.body)) {
                        return fail(
                            format!(
                                "factory source pad/release prefix terrain/body clearance unavailable for {class}"
                            ),
                            corridors,
                        );
                    }
                    let prefix_length = pad.distance(start);
                    let clear = |a, b, skip| clear_at(a, b, radius, skip);
                    if !clear(start, end, Some(factory.body)) {
                        return fail(
                            format!("factory apron terrain/body clearance unavailable for {class}"),
                            corridors,
                        );
                    }
                    let mut points = vec![start, end];
                    let exterior = |point: Point2| {
                        base.distance(point) >= EXTERIOR + radius
                            && layout
                                .bodies
                                .iter()
                                .all(|body| body.bounds.distance(point) >= EXTERIOR + radius)
                            && self
                                .features
                                .iter()
                                .all(|body| body.distance(point) >= EXTERIOR + radius)
                    };
                    if !exterior(end) {
                        let targets = exterior_goals(base, end, *face, radius);
                        let mut found = None;
                        for goal in targets {
                            if pad.distance(goal) > MAX_ROUTE
                                || !exterior(goal)
                                || !clear(goal, goal, None)
                            {
                                continue;
                            }
                            let route = if clear(end, goal, None) {
                                Some(vec![end, goal])
                            } else {
                                if grid.is_none() {
                                    let Some(mut prepared) = self.base_grid.clone() else {
                                        return fail(
                                            "factory egress grid unavailable".into(),
                                            corridors,
                                        );
                                    };
                                    add_bodies(
                                        &mut prepared,
                                        &layout.bodies.iter().map(|b| b.bounds).collect::<Vec<_>>(),
                                        10000,
                                    );
                                    grid = Some(prepared);
                                }
                                bounded_route(
                                    &mut router,
                                    &self.map,
                                    grid.as_ref().unwrap(),
                                    class,
                                    radius,
                                    end,
                                    goal,
                                    |a, b| clear(a, b, None),
                                    stats,
                                    &mut native_cached,
                                )
                            };
                            if let Some(route) = route {
                                let length = prefix_length
                                    + APRON
                                    + route.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
                                if length <= MAX_ROUTE && length <= 2. * pad.distance(goal).max(1.)
                                {
                                    found = Some(route);
                                    break;
                                }
                            }
                        }
                        let Some(route) = found else {
                            return fail(
                                format!(
                                    "bounded factory exterior route unavailable for {class}; nodes {}",
                                    stats.expanded_nodes
                                ),
                                corridors,
                            );
                        };
                        points.extend(route.into_iter().skip(1));
                    }
                    let length =
                        prefix_length + points.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>();
                    if length > MAX_ROUTE
                        || length > 2. * pad.distance(*points.last().unwrap()).max(1.)
                    {
                        return fail(
                            format!(
                                "factory pad-to-exterior route exceeds length/detour limit for {class}"
                            ),
                            corridors,
                        );
                    }
                    corridors.push(FactoryEgressCorridor {
                        factory: factory.id,
                        factory_position: factory.position,
                        facing: public(*face),
                        movement_class: class.clone(),
                        radius,
                        release_prefix: Some([pad, start]),
                        release_radius: Some(*source_radius),
                        apron,
                        waypoints: points,
                    });
                }
            }
        }
        Cached {
            allowed: true,
            reason: if layout.factories.iter().any(|f| f.unknown) {
                "qualified all four conservative fronts for unknown factory heading".into()
            } else if corridors.is_empty() {
                "no land-factory corridor affected".into()
            } else {
                "land-factory apron and short exterior route remain clear".into()
            },
            corridors,
        }
    }
}

fn native(f: BuildFacing) -> Facing {
    match f {
        BuildFacing::East => Facing::East,
        BuildFacing::West => Facing::West,
        BuildFacing::North => Facing::North,
        BuildFacing::South => Facing::South,
    }
}
fn public(f: Facing) -> BuildFacing {
    match f {
        Facing::East => BuildFacing::East,
        Facing::West => BuildFacing::West,
        Facing::North => BuildFacing::North,
        Facing::South => BuildFacing::South,
    }
}
fn all_facings() -> Vec<Facing> {
    vec![Facing::East, Facing::South, Facing::West, Facing::North]
}
fn heading_facing(heading: f32) -> Option<Facing> {
    all_facings()
        .into_iter()
        .find(|f| (heading - f.heading()).sin().abs() < 0.001 && (heading - f.heading()).cos() > 0.)
}
fn unit_bounds(position: Point2, d: &UnitDef, face: Option<Facing>) -> FactoryEgressBounds {
    let [x, z] = face.map_or_else(
        || {
            let m = d.strategic.footprint[0].max(d.strategic.footprint[1]);
            [m, m]
        },
        |f| f.rotated_footprint(d.strategic.footprint),
    );
    FactoryEgressBounds {
        min: Point2::new(position.x - x as f32 * 8., position.z - z as f32 * 8.),
        max: Point2::new(position.x + x as f32 * 8., position.z + z as f32 * 8.),
    }
}
fn proposal_bounds(p: &ProposedFootprint, d: &UnitDef) -> Result<FactoryEgressBounds, CoreError> {
    if !p.position.finite() || d.strategic.footprint.contains(&0) {
        return Err(CoreError::InvalidInput);
    }
    let snapped = minibar::placement::snap_position(
        Vec2::new(p.position.x, p.position.z),
        d.strategic.footprint,
        native(p.facing),
    );
    Ok(unit_bounds(
        Point2::new(snapped.x, snapped.z),
        d,
        Some(native(p.facing)),
    ))
}
fn canonicalize(layout: &mut Layout) {
    layout
        .bodies
        .sort_by(|a, b| (&a.name, a.bounds.key(), a.base).cmp(&(&b.name, b.bounds.key(), b.base)));
    layout
        .bodies
        .dedup_by(|a, b| a.name == b.name && a.bounds == b.bounds && a.base == b.base);
    layout.factories.sort_by_key(|f| {
        (
            f.id.map_or(0, |id| id.0),
            f.name.clone(),
            f.position.x.to_bits(),
            f.position.z.to_bits(),
        )
    });
    for factory in &mut layout.factories {
        factory.body = layout
            .bodies
            .iter()
            .position(|b| {
                b.name == factory.name
                    && b.bounds.min.x <= factory.position.x
                    && b.bounds.max.x >= factory.position.x
                    && b.bounds.min.z <= factory.position.z
                    && b.bounds.max.z >= factory.position.z
            })
            .unwrap_or(0);
    }
}
fn layout_key(layout: &Layout) -> LayoutKey {
    LayoutKey {
        side: layout.side,
        bodies: layout
            .bodies
            .iter()
            .map(|b| (b.name.clone(), b.bounds.key(), b.base))
            .collect(),
        factories: layout
            .factories
            .iter()
            .map(|f| {
                (
                    f.id.map_or(0, |id| id.0),
                    f.name.clone(),
                    [f.position.x.to_bits(), f.position.z.to_bits()],
                    f.facings.iter().map(|f| f.to_u8()).collect(),
                )
            })
            .collect(),
    }
}
fn cluster(layout: &Layout, factory: &Factory) -> FactoryEgressBounds {
    let mut selected = vec![false; layout.bodies.len()];
    let mut queue = vec![factory.body];
    selected[factory.body] = true;
    let mut bounds = layout.bodies[factory.body].bounds;
    for (index, body) in layout.bodies.iter().enumerate() {
        if !selected[index]
            && body.base
            && body.bounds.gap(layout.bodies[factory.body].bounds) <= BASE_SEED
        {
            selected[index] = true;
            queue.push(index);
            bounds = bounds.union(body.bounds);
        }
    }
    while let Some(index) = queue.pop() {
        for (next, body) in layout.bodies.iter().enumerate() {
            if !selected[next] && body.base && body.bounds.gap(layout.bodies[index].bounds) <= 128.
            {
                selected[next] = true;
                queue.push(next);
                bounds = bounds.union(body.bounds);
            }
        }
    }
    bounds
}

// The constructor validated this immutable public supplement once. Query only
// cells touched by this complete swept body, instead of rescanning all map
// heights/masks through TerrainKnowledge::service on every cold layout.
fn terrain_segment_clear(
    terrain: &TerrainKnowledge,
    class: &str,
    a: Point2,
    b: Point2,
    r: f32,
) -> bool {
    if [a, b].iter().any(|p| {
        !p.finite()
            || p.x < r
            || p.z < r
            || p.x + r > terrain.map_size.x
            || p.z + r > terrain.map_size.z
    }) {
        return false;
    }
    let Some(layer) = terrain
        .passability
        .iter()
        .find(|p| p.movement_class == class)
    else {
        return false;
    };
    let x0 = (((a.x.min(b.x) - r) / layer.cell_size_x).ceil() - 1.).max(0.) as u32;
    let z0 = (((a.z.min(b.z) - r) / layer.cell_size_z).ceil() - 1.).max(0.) as u32;
    let x1 = (((a.x.max(b.x) + r) / layer.cell_size_x).floor() as u32).min(layer.cols - 1);
    let z1 = (((a.z.max(b.z) + r) / layer.cell_size_z).floor() as u32).min(layer.rows - 1);
    for row in z0..=z1 {
        for col in x0..=x1 {
            if !layer.passable[(row * layer.cols + col) as usize]
                && !segment_clear(
                    a,
                    b,
                    r,
                    FactoryEgressBounds {
                        min: Point2::new(
                            col as f32 * layer.cell_size_x,
                            row as f32 * layer.cell_size_z,
                        ),
                        max: Point2::new(
                            (col + 1) as f32 * layer.cell_size_x,
                            (row + 1) as f32 * layer.cell_size_z,
                        ),
                    },
                )
            {
                return false;
            }
        }
    }
    true
}
fn exterior_goals(bounds: FactoryEgressBounds, end: Point2, face: Facing, r: f32) -> Vec<Point2> {
    let east = Point2::new((bounds.max.x + EXTERIOR + r + 1.).max(end.x), end.z);
    let west = Point2::new((bounds.min.x - EXTERIOR - r - 1.).min(end.x), end.z);
    let south = Point2::new(end.x, (bounds.max.z + EXTERIOR + r + 1.).max(end.z));
    let north = Point2::new(end.x, (bounds.min.z - EXTERIOR - r - 1.).min(end.z));
    match face {
        Facing::East => vec![east, south, north, west],
        Facing::South => vec![south, west, east, north],
        Facing::West => vec![west, north, south, east],
        Facing::North => vec![north, east, west, south],
    }
}
fn make_grid(
    map: &CompiledMap,
    bodies: &[FactoryEgressBounds],
) -> Result<OccupancyGrid, CoreError> {
    let mut grid =
        OccupancyGrid::new(map.width, map.depth, CELL).map_err(|_| CoreError::InvalidInput)?;
    add_bodies(&mut grid, bodies, 1);
    Ok(grid)
}
fn add_bodies(grid: &mut OccupancyGrid, bodies: &[FactoryEgressBounds], first: u64) {
    for (index, body) in bodies.iter().enumerate() {
        let rows = (body.min.z.max(0.) / CELL).floor() as u32
            ..(body.max.z / CELL).ceil().min(grid.rows() as f32) as u32;
        let cols = (body.min.x.max(0.) / CELL).floor() as u32
            ..(body.max.x / CELL).ceil().min(grid.cols() as f32) as u32;
        grid.add_occupant(
            OccupantId(first + index as u64),
            None,
            rows.flat_map(|row| {
                cols.clone()
                    .map(move |col| ((col, row), CellLayers::MOVEMENT_ONLY))
            }),
        );
    }
}

#[expect(clippy::too_many_arguments, reason = "The bounded route gate keeps geometry, movement, work ledger, and native cache explicit.")]
fn bounded_route(
    router: &mut GridRouter,
    map: &CompiledMap,
    grid: &OccupancyGrid,
    class: &str,
    radius: f32,
    start: Point2,
    goal: Point2,
    clear: impl Fn(Point2, Point2) -> bool,
    stats: &mut FactoryEgressStats,
    native_cached: &mut BTreeSet<(String, u16, [u32; 4])>,
) -> Option<Vec<Point2>> {
    let search_radius = radius + CELL * std::f32::consts::FRAC_1_SQRT_2;
    let connectors = |point: Point2, from: bool| {
        let mut points = vec![];
        for z in -2..=2 {
            for x in -2..=2 {
                let center = Point2::new(
                    ((point.x / CELL).floor() + x as f32 + 0.5) * CELL,
                    ((point.z / CELL).floor() + z as f32 + 0.5) * CELL,
                );
                if if from {
                    clear(point, center)
                } else {
                    clear(center, point)
                } {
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
        points.truncate(8);
        points
    };
    let starts = connectors(start, true);
    let goals = connectors(goal, false);
    let mut pairs = starts
        .into_iter()
        .flat_map(|a| goals.iter().copied().map(move |b| (a, b)))
        .collect::<Vec<_>>();
    pairs.sort_by(|(a, b), (c, d)| {
        (start.distance(*a) + a.distance(*b) + b.distance(goal))
            .total_cmp(&(start.distance(*c) + c.distance(*d) + d.distance(goal)))
    });
    for (a, b) in pairs {
        if stats.expanded_nodes >= MAX_NODES || stats.searches >= MAX_SEARCHES {
            return None;
        }
        stats.searches += 1;
        let key = (
            class.to_owned(),
            (search_radius.round() as u16).max(1),
            [a.x.to_bits(), a.z.to_bits(), b.x.to_bits(), b.z.to_bits()],
        );
        let cached = native_cached.contains(&key);
        let route = router.find_route(
            map,
            grid,
            &RouteRequest::new(Vec2::new(a.x, a.z), Vec2::new(b.x, b.z), class)
                .with_radius(search_radius)
                .with_budget(MAX_NODES - stats.expanded_nodes)
                .with_allow_partial(false),
        );
        // Native cached routes retain historical nodes_expanded metadata.
        // At most64queries fit this plan, below its512-entry native cache.
        if !cached {
            stats.expanded_nodes += route.nodes_expanded;
        }
        if route.status == RouteStatus::Complete {
            native_cached.insert(key);
        }
        if !matches!(
            route.status,
            RouteStatus::Complete | RouteStatus::AlreadyAtGoal
        ) {
            continue;
        }
        let mut points = vec![start];
        for p in route.waypoints {
            let p = Point2::new(p.x, p.z);
            if points.last() != Some(&p) {
                points.push(p);
            }
        }
        if points.last() != Some(&b) {
            continue;
        }
        if points.last() != Some(&goal) {
            points.push(goal);
        }
        if points.windows(2).all(|p| clear(p[0], p[1])) {
            return Some(points);
        }
    }
    None
}

// Exact distance between a segment and an axis-aligned rectangle. Every corner
// and endpoint is considered; tangency remains blocked for the circular body.
fn segment_clear(a: Point2, b: Point2, radius: f32, body: FactoryEgressBounds) -> bool {
    let lo = [f64::from(body.min.x), f64::from(body.min.z)];
    let hi = [f64::from(body.max.x), f64::from(body.max.z)];
    let a = [f64::from(a.x), f64::from(a.z)];
    let b = [f64::from(b.x), f64::from(b.z)];
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    let mut hit = true;
    for axis in 0..2 {
        if d[axis] == 0. {
            if a[axis] < lo[axis] || a[axis] > hi[axis] {
                hit = false;
                break;
            }
        } else {
            let t = (lo[axis] - a[axis]) / d[axis];
            let u = (hi[axis] - a[axis]) / d[axis];
            enter = enter.max(t.min(u));
            leave = leave.min(t.max(u));
            if enter > leave {
                hit = false;
                break;
            }
        }
    }
    if hit {
        return false;
    }
    let endpoint = |p: [f64; 2]| {
        (p[0] - p[0].clamp(lo[0], hi[0])).powi(2) + (p[1] - p[1].clamp(lo[1], hi[1])).powi(2)
    };
    let mut distance = endpoint(a).min(endpoint(b));
    let length = d[0] * d[0] + d[1] * d[1];
    for p in [
        [lo[0], lo[1]],
        [lo[0], hi[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
    ] {
        let t = if length == 0. {
            0.
        } else {
            (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / length).clamp(0., 1.)
        };
        distance =
            distance.min((p[0] - a[0] - d[0] * t).powi(2) + (p[1] - a[1] - d[1] * t).powi(2));
    }
    distance > f64::from(radius).powi(2)
}
