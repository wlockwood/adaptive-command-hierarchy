use super::config::{Config, Facing, Mission, enters_region};
use minibar::economy::Resources;
use minibar::strategy::ObservationPolicy;
use minibar::{
    BuildFacing, CompiledMap, EntityId, GridRouter, RouteRequest, RouteStatus, UnitDef, Vec2,
    World, WorldCatalog, WorldConfig, WorldEvent,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Cost {
    pub metal: f64,
    pub energy: f64,
    pub build_work: f64,
}
impl Cost {
    fn add(&mut self, d: &UnitDef) {
        self.metal += f64::from(d.metal_cost);
        self.energy += f64::from(d.energy_cost);
        self.build_work += f64::from(d.strategic.build_time);
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Extractor {
    pub node_index: usize,
    pub entity: u64,
    pub expected_metal_per_second: f64,
    pub metal_generated: f64,
    pub survived: bool,
    pub productive_seconds: f64,
}
impl Extractor {
    fn generation(&mut self, metal: f64) {
        self.metal_generated += metal;
        if self.expected_metal_per_second > 0.0 {
            self.productive_seconds += metal / self.expected_metal_per_second;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::attacker::renew_route;
    use super::*;
    #[test]
    fn production_time_includes_final_generation_tick_even_if_extractor_dies() {
        let mut ex = Extractor {
            node_index: 7,
            entity: 42,
            expected_metal_per_second: 8.6,
            metal_generated: 0.0,
            survived: false,
            productive_seconds: 0.0,
        };
        ex.generation(8.6 / 30.0);
        ex.generation(8.6 / 30.0);
        assert!((ex.productive_seconds - 2.0 / 30.0).abs() < 1e-9);
        assert!((ex.metal_generated - 8.6 * ex.productive_seconds).abs() < 1e-9);
        assert!(!ex.survived);
        assert_eq!((ex.node_index, ex.entity), (7, 42));
    }
    #[test]
    fn continuous_metal_requires_disjoint_extraction_disks() {
        assert!(
            reject_overlapping_extraction(&[Vec2::new(0.0, 0.0), Vec2::new(200.0, 0.0)], 120.0)
                .is_err()
        );
        assert!(
            reject_overlapping_extraction(&[Vec2::new(0.0, 0.0), Vec2::new(240.0, 0.0)], 120.0)
                .is_ok()
        );
    }
    #[test]
    fn exhausted_partial_routes_are_renewed_but_active_routes_are_kept() {
        assert!(renew_route(true, 0, 100.0, 16.0));
        assert!(!renew_route(true, 3, 100.0, 16.0));
        assert!(!renew_route(true, 0, 5.0, 16.0));
        assert!(renew_route(false, 3, 100.0, 16.0));
    }
    #[test]
    fn motor_stall_with_a_progress_making_referee_route_is_not_defense_success() {
        assert!(route_stall(0.0, RouteStatus::Complete, 400.0, 16.0));
        assert!(route_stall(0.0, RouteStatus::Partial, 400.0, 16.0));
        assert!(!route_stall(0.0, RouteStatus::Partial, 8.0, 16.0));
        assert!(!route_stall(20.0, RouteStatus::Complete, 400.0, 16.0));
    }
    #[test]
    fn transit_stall_clock_restarts_for_shooting_and_new_itinerary_legs() {
        let mut checkpoint = None;
        let a = Vec2::new(100.0, 0.0);
        let b = Vec2::new(0.0, 100.0);
        let pos = Vec2::new(0.0, 0.0);
        assert_eq!(transit_displacement(&mut checkpoint, 0, pos, Some(a)), None);
        assert_eq!(
            transit_displacement(&mut checkpoint, 299, pos, Some(a)),
            None
        );
        assert_eq!(
            transit_displacement(&mut checkpoint, 300, pos, Some(a)),
            Some(0.0)
        );
        assert_eq!(transit_displacement(&mut checkpoint, 301, pos, None), None);
        assert_eq!(
            transit_displacement(&mut checkpoint, 600, pos, Some(b)),
            None
        );
        assert_eq!(
            transit_displacement(&mut checkpoint, 899, pos, Some(b)),
            None
        );
        assert_eq!(
            transit_displacement(&mut checkpoint, 900, pos, Some(b)),
            Some(0.0)
        );
        assert_eq!(
            transit_displacement(&mut checkpoint, 901, pos, Some(a)),
            None
        );
    }
}
#[derive(Serialize)]
pub struct Accessibility {
    entity: u64,
    route_status: String,
    route_length: Option<f32>,
    estimated_seconds: Option<f32>,
}
#[derive(Clone, Debug, Serialize)]
struct TrackUnit {
    entity: u64,
    side: u8,
    definition: String,
    position: [f32; 2],
    health: f64,
    shots: u64,
}
#[derive(Serialize)]
pub struct Frame {
    tick: u64,
    units: Vec<TrackUnit>,
}
#[derive(Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub case_id: String,
    pub seed: u64,
    pub ticks: u64,
    pub attacker_policy: &'static str,
    pub external_energy_income: f64,
    pub extractor_radius: f32,
    pub defense_cost: Cost,
    pub defense_losses: Resources,
    pub attacker_losses: Resources,
    pub extractor_losses: Resources,
    pub extractors: Vec<Extractor>,
    pub damage_to_attackers: f64,
    pub damage_to_defenses: f64,
    pub damage_to_extractors: f64,
    pub breakthroughs: usize,
    pub first_entry_tick: Option<u64>,
    pub denial_seconds: f64,
    pub defense_shots: Option<u64>,
    pub defense_shots_lower_bound: u64,
    pub firing_defenses: Option<usize>,
    pub firing_defenses_lower_bound: usize,
    pub armed_defenses: usize,
    pub fitness_qualified: bool,
    pub unresolved_entry_deaths: usize,
    pub route_stalled_attackers: usize,
    pub navigation_errors: Vec<String>,
    pub accessibility: Vec<Accessibility>,
    pub actions_rejected: u64,
    pub energy_consumed: f64,
    pub frames: Vec<Frame>,
    pub final_state_hash: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Defense,
    Attacker,
    Extractor,
}
struct Initial {
    group: Group,
    cost: Resources,
    health: f64,
    armed: bool,
}
impl Facing {
    fn native(self) -> BuildFacing {
        match self {
            Self::East => BuildFacing::East,
            Self::West => BuildFacing::West,
            Self::North => BuildFacing::North,
            Self::South => BuildFacing::South,
        }
    }
}
fn vec(p: [f32; 2]) -> Vec2 {
    Vec2::new(p[0], p[1])
}
fn point(p: Vec2) -> [f32; 2] {
    [p.x, p.z]
}
fn frame(w: &World) -> Frame {
    Frame {
        tick: w.tick,
        units: w
            .entities
            .iter()
            .filter(|(_, e)| e.is_active())
            .map(|(id, e)| TrackUnit {
                entity: id.to_raw(),
                side: e.owner,
                definition: w.catalog.get(e.definition).unwrap().name.clone(),
                position: point(e.position),
                health: e.health,
                shots: w.weapon_shot_sequences(id).unwrap_or_default().iter().sum(),
            })
            .collect(),
    }
}

/// Called only after the CLI has consumed a preregistered, finite run slot.
pub fn evaluate(c: &Config) -> Result<Report, String> {
    c.validate()?;
    let (map, _) =
        CompiledMap::load_path(&c.map_path, Default::default()).map_err(|e| e.to_string())?;
    let map = Arc::new(map);
    let catalog = load_catalog_for_map(c, &map)?;
    evaluate_loaded(c, map, catalog)
}

pub(super) fn validate_radius(c: &Config, map: &CompiledMap) -> Result<(), String> {
    if let (Some(request), Some(native)) = (c.extractor_radius, map.provenance.extractor_radius)
        && (request - native).abs() > 0.001
    {
        return Err("request radius disagrees with map provenance".into());
    }
    Ok(())
}

pub(super) fn load_catalog_for_map(
    c: &Config,
    map: &CompiledMap,
) -> Result<Arc<WorldCatalog>, String> {
    validate_radius(c, map)?;
    let loaded = minibar::catalog::load_catalog(&c.catalog_path)?;
    let mut definitions: Vec<_> = loaded.units.into_values().collect();
    // The engine takes the extraction radius from the map, not the unit file.
    if let Some(radius) = map.provenance.extractor_radius.or(c.extractor_radius) {
        for d in &mut definitions {
            if d.strategic.extracts_metal > 0.0 {
                d.strategic.extract_range = radius;
            }
        }
    }
    Ok(Arc::new(
        WorldCatalog::new(definitions).map_err(|e| e.to_string())?,
    ))
}

/// Immutable inputs can be shared; every trial constructs a completely new World.
pub(super) fn evaluate_loaded(
    c: &Config,
    map: Arc<CompiledMap>,
    catalog: Arc<WorldCatalog>,
) -> Result<Report, String> {
    c.validate()?;
    validate_radius(c, &map)?;
    validate_map(c, &map, &catalog)?;
    let extractor_radius = catalog
        .get_by_name(&c.extractor_definition)
        .map(|(_, d)| d.strategic.extract_range)
        .unwrap_or(0.0);
    if let Some(field) = &map.metal_field {
        if (field.extractor_radius - extractor_radius).abs() > 0.001 {
            return Err(
                "catalog/request extraction radius differs from continuous-metal field".into(),
            );
        }
        let centers = c
            .protected_nodes
            .iter()
            .map(|&index| {
                let node = map
                    .metal_nodes
                    .get(index)
                    .ok_or("protected node outside map list")?;
                let d = catalog
                    .get_by_name(&c.extractor_definition)
                    .ok_or("unknown extractor")?
                    .1;
                Ok(minibar::placement::snap_position(
                    Vec2::new(node.x, node.z),
                    d.strategic.footprint,
                    BuildFacing::West,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        reject_overlapping_extraction(&centers, extractor_radius)?;
    }
    let config = WorldConfig {
        base_income: Resources::new(0.0, c.energy_income),
        observation_policy: ObservationPolicy::Filtered {
            line_of_sight_range: 0.0,
            radar_range: 0.0,
            radar_position_resolution: 96.0,
            remember_last_seen: false,
        },
        ..Default::default()
    };
    let mut w = World::new_with_static_features(map, catalog, config).map_err(|e| e.to_string())?;
    let mut initial = BTreeMap::new();
    let mut extractors = Vec::new();
    let mut cost = Cost::default();
    for &node_index in &c.protected_nodes {
        let node = w
            .map
            .metal_nodes
            .get(node_index)
            .ok_or("protected node outside map list")?;
        let d = w.catalog.get_by_name(&c.extractor_definition).unwrap().1;
        let position = minibar::placement::snap_position(
            Vec2::new(node.x, node.z),
            d.strategic.footprint,
            BuildFacing::West,
        );
        if w.map
            .nearest_metal_node(position.x, position.z, d.strategic.extract_range)
            != Some(node_index)
        {
            return Err(format!(
                "snapped extractor no longer selects source node {node_index}"
            ));
        }
        let expected = f64::from(d.strategic.extracts_metal)
            * f64::from(
                w.map
                    .metal_yield_at(position.x, position.z, d.strategic.extract_range),
            );
        let id = spawn(
            &mut w,
            0,
            &c.extractor_definition,
            position,
            BuildFacing::West,
            Group::Extractor,
            &mut initial,
        )?;
        extractors.push(Extractor {
            node_index,
            entity: id.to_raw(),
            expected_metal_per_second: expected,
            metal_generated: 0.0,
            survived: true,
            productive_seconds: 0.0,
        });
    }
    for p in &c.defenders {
        let d = w
            .catalog
            .get_by_name(&p.definition)
            .ok_or_else(|| format!("unknown defense {}", p.definition))?
            .1;
        cost.add(d);
        let pos = minibar::placement::snap_position(
            vec(p.position),
            d.strategic.footprint,
            p.facing.native(),
        );
        spawn(
            &mut w,
            0,
            &p.definition,
            pos,
            p.facing.native(),
            Group::Defense,
            &mut initial,
        )?;
    }
    let mut attackers = Vec::new();
    for p in &c.attackers {
        let id = spawn(
            &mut w,
            1,
            &p.definition,
            vec(p.position),
            p.facing.native(),
            Group::Attacker,
            &mut initial,
        )?;
        attackers.push(id);
    }
    // Accessibility is measured without the candidate defense, so naturally
    // inaccessible sites are distinguishable from blockage introduced by it.
    let bare = minibar::occupancy::OccupancyGrid::new(w.map.width, w.map.depth, 16.0)?;
    let mut router = GridRouter::new();
    let accessibility = attackers
        .iter()
        .map(|&id| {
            let e = w.entities.get(id).unwrap();
            let d = w.catalog.get(e.definition).unwrap();
            let route = router.find_route(
                &w.map,
                &bare,
                &RouteRequest::new(
                    e.position,
                    vec(c.attack_goal),
                    d.strategic.movement_class.clone().unwrap(),
                )
                .with_radius(d.movement.radius)
                .with_budget(250_000),
            );
            let complete = matches!(
                route.status,
                RouteStatus::Complete | RouteStatus::AlreadyAtGoal
            );
            Accessibility {
                entity: id.to_raw(),
                route_status: format!("terrain_only:{:?}", route.status),
                route_length: complete.then_some(route.path_length),
                estimated_seconds: complete.then_some(route.path_length / d.movement.max_speed),
            }
        })
        .collect();
    w.enable_combat(c.seed, &c.movement_class, 16.0)
        .map_err(|e| e.to_string())?;
    w.set_generation_evidence_enabled(true);
    w.set_witnessed_destruction_enabled(c.enhanced_attacker);
    let mut controller = super::attacker::AttackController::new(c, Arc::clone(&w.map), &attackers);
    let mut report = Report {
        schema_version: 1,
        case_id: c.case_id.clone(),
        seed: c.seed,
        ticks: c.max_ticks,
        attacker_policy: if c.campaign_attacker {
            "public-terrain-itinerary-v6"
        } else if c.enhanced_attacker {
            "public-terrain-itinerary-v5"
        } else {
            "visible-contact-route-v2"
        },
        external_energy_income: c.energy_income,
        extractor_radius,
        defense_cost: cost,
        defense_losses: Resources::ZERO,
        attacker_losses: Resources::ZERO,
        extractor_losses: Resources::ZERO,
        extractors,
        damage_to_attackers: 0.0,
        damage_to_defenses: 0.0,
        damage_to_extractors: 0.0,
        breakthroughs: 0,
        first_entry_tick: None,
        denial_seconds: c.max_ticks as f64 / 30.0,
        defense_shots: Some(0),
        defense_shots_lower_bound: 0,
        firing_defenses: Some(0),
        firing_defenses_lower_bound: 0,
        fitness_qualified: true,
        unresolved_entry_deaths: 0,
        route_stalled_attackers: 0,
        navigation_errors: Vec::new(),
        armed_defenses: c
            .defenders
            .iter()
            .filter(|p| {
                !w.catalog
                    .get_by_name(&p.definition)
                    .unwrap()
                    .1
                    .weapons
                    .is_empty()
            })
            .count(),
        accessibility,
        actions_rejected: 0,
        energy_consumed: 0.0,
        frames: Vec::new(),
        final_state_hash: String::new(),
    };
    let mut crossed = BTreeSet::new();
    let mut dead = BTreeSet::new();
    let mut shot_counts = BTreeMap::new();
    let mut health: BTreeMap<_, _> = initial.iter().map(|(id, i)| (*id, i.health)).collect();
    let mut previous: BTreeMap<_, _> = attackers
        .iter()
        .map(|id| (*id, w.entities.get(*id).unwrap().position))
        .collect();
    let mut route_checkpoints = previous.clone();
    let mut transit_checkpoints: BTreeMap<EntityId, Option<TransitCheckpoint>> = BTreeMap::new();
    let mut stalled = BTreeSet::new();
    let mut referee_router = GridRouter::new();
    if c.sample_stride > 0 {
        report.frames.push(frame(&w));
    }
    for _ in 0..c.max_ticks {
        if w.tick % if c.enhanced_attacker { 4 } else { 30 } == 0 {
            controller.update(&mut w, c, &attackers)?;
        }
        // Preserve launch counters immediately before a shooter can die.
        sample_shots(&w, &initial, &mut shot_counts);
        w.step();
        sample_shots(&w, &initial, &mut shot_counts);
        for event in &w.events {
            match event {
                WorldEvent::ResourceGenerated {
                    entity,
                    side: 0,
                    metal,
                    ..
                } => {
                    if let Some(ex) = report
                        .extractors
                        .iter_mut()
                        .find(|e| e.entity == entity.to_raw())
                    {
                        ex.generation(*metal);
                    }
                }
                WorldEvent::CombatDamage {
                    entity,
                    remaining_health,
                    ..
                } => {
                    if let Some(i) = initial.get(entity) {
                        let old = *health.get(entity).unwrap_or(&i.health);
                        let actual = (old - remaining_health.max(0.0)).max(0.0).min(old);
                        *health.get_mut(entity).unwrap() = remaining_health.max(0.0);
                        match i.group {
                            Group::Defense => report.damage_to_defenses += actual,
                            Group::Attacker => report.damage_to_attackers += actual,
                            Group::Extractor => report.damage_to_extractors += actual,
                        }
                    }
                }
                WorldEvent::EntityDestroyed { entity } => {
                    if let Some(i) = initial.get(entity)
                        && dead.insert(*entity)
                    {
                        match i.group {
                            Group::Defense => report.defense_losses += i.cost,
                            Group::Attacker => report.attacker_losses += i.cost,
                            Group::Extractor => report.extractor_losses += i.cost,
                        }
                    }
                }
                _ => {}
            }
        }
        report.actions_rejected += w
            .action_decisions
            .iter()
            .filter(|d| d.result.is_err())
            .count() as u64;
        for ex in &mut report.extractors {
            let id = EntityId::from_raw(ex.entity);
            ex.survived = w.entities.get(id).is_some_and(|e| e.is_active());
        }
        if let Mission::DenyRegion { min, max } = c.mission {
            let death_positions: BTreeMap<_, _> = w
                .events
                .iter()
                .filter_map(|event| {
                    if let WorldEvent::WreckCreated { source, wreck } = event {
                        w.entities.get(*wreck).map(|e| (*source, e.position))
                    } else {
                        None
                    }
                })
                .collect();
            let just_died: BTreeSet<_> = w
                .events
                .iter()
                .filter_map(|event| {
                    if let WorldEvent::EntityDestroyed { entity } = event {
                        Some(*entity)
                    } else {
                        None
                    }
                })
                .collect();
            for &id in &attackers {
                if let Some(endpoint) = w
                    .entities
                    .get(id)
                    .map(|e| e.position)
                    .or_else(|| death_positions.get(&id).copied())
                {
                    let from = previous.insert(id, endpoint).unwrap_or(endpoint);
                    if enters_region(point(from), point(endpoint), min, max) && crossed.insert(id) {
                        report.first_entry_tick.get_or_insert(w.tick);
                    }
                } else if just_died.contains(&id) && !crossed.contains(&id) {
                    report.unresolved_entry_deaths += 1;
                    report.fitness_qualified = false;
                }
            }
        }
        if c.enhanced_attacker || w.tick % 300 == 0 {
            for &id in &attackers {
                // Qualification and the recorded stalled-ID set are monotone.
                // Repeating the same expensive referee search cannot restore
                // qualification or change this unit's recorded outcome.
                if stalled.contains(&id) {
                    continue;
                }
                let Some(e) = w.entities.get(id) else {
                    continue;
                };
                let d = w.catalog.get(e.definition).unwrap();
                let (goal, displacement) = if c.enhanced_attacker {
                    let active = !crossed.contains(&id)
                        && controller.transit_required(
                            id,
                            e.position,
                            d.weapons.iter().map(|w| w.range).fold(0.0_f32, f32::max),
                        );
                    let goal = controller.goal(id).filter(|_| active);
                    let displacement = transit_displacement(
                        transit_checkpoints.entry(id).or_default(),
                        w.tick,
                        e.position,
                        goal,
                    );
                    let (Some(goal), Some(displacement)) = (goal, displacement) else {
                        continue;
                    };
                    (goal, displacement)
                } else {
                    let old = route_checkpoints
                        .insert(id, e.position)
                        .unwrap_or(e.position);
                    (vec(c.attack_goal), old.distance(e.position))
                };
                if displacement < 1.0 && e.position.distance(goal) > d.movement.radius + 8.0 {
                    // Referee-only diagnosis: authoritative occupancy never feeds
                    // the attacker policy or its candidate/target selection.
                    let route = referee_router.find_route(
                        &w.map,
                        &w.occupancy,
                        &RouteRequest::new(
                            e.position,
                            goal,
                            d.strategic.movement_class.clone().unwrap(),
                        )
                        .with_radius(d.movement.radius)
                        .with_budget(250_000)
                        .with_allow_partial(true),
                    );
                    if route_stall(
                        displacement,
                        route.status,
                        route.path_length,
                        d.movement.radius,
                    ) {
                        stalled.insert(id);
                        report.fitness_qualified = false;
                    }
                }
            }
        }
        if c.sample_stride > 0 && (w.tick % c.sample_stride == 0 || w.tick == c.max_ticks) {
            report.frames.push(frame(&w));
        }
    }
    report.breakthroughs = crossed.len();
    report.route_stalled_attackers = stalled.len();
    report.navigation_errors = controller.errors();
    if !report.navigation_errors.is_empty() {
        report.fitness_qualified = false;
    }
    report.denial_seconds = report.first_entry_tick.unwrap_or(c.max_ticks) as f64 / 30.0;
    report.defense_shots_lower_bound = shot_counts.values().sum();
    report.firing_defenses_lower_bound = shot_counts.values().filter(|n| **n > 0).count();
    let armed_died = dead
        .iter()
        .any(|id| initial[id].group == Group::Defense && initial[id].armed);
    report.defense_shots = (!armed_died).then_some(report.defense_shots_lower_bound);
    report.firing_defenses = (!armed_died).then_some(report.firing_defenses_lower_bound);
    report.energy_consumed = w.teams[0].economy.energy.stats.spent;
    report.final_state_hash = format!("{:016x}", w.state_hash());
    Ok(report)
}

fn spawn(
    w: &mut World,
    side: u8,
    name: &str,
    position: Vec2,
    facing: BuildFacing,
    group: Group,
    initial: &mut BTreeMap<EntityId, Initial>,
) -> Result<EntityId, String> {
    let (def, d) = w
        .catalog
        .get_by_name(name)
        .ok_or_else(|| format!("unknown unit {name}"))?;
    let record = Initial {
        group,
        cost: Resources::new(f64::from(d.metal_cost), f64::from(d.energy_cost)),
        health: f64::from(d.health),
        armed: !d.weapons.is_empty(),
    };
    let id = w
        .spawn_active(side, def, position, facing)
        .map_err(|e| format!("invalid placement for {name} at {position:?}: {e}"))?;
    initial.insert(id, record);
    Ok(id)
}
fn validate_map(c: &Config, map: &CompiledMap, catalog: &WorldCatalog) -> Result<(), String> {
    let inside = |p: [f32; 2]| p[0] >= 0.0 && p[1] >= 0.0 && p[0] < map.width && p[1] < map.depth;
    if map.movement_layer(&c.movement_class).is_none() || !inside(c.attack_goal) {
        return Err("map missing requested movement class or attack goal outside map".into());
    }
    if let Mission::DenyRegion { min, max } = c.mission {
        if !inside(min) || max[0] > map.width || max[1] > map.depth {
            return Err("region outside map".into());
        }
        if !enters_region(c.attack_goal, c.attack_goal, min, max) {
            return Err("denial attack goal must be inside the scored region".into());
        }
    }
    let mut terrain = BTreeMap::new();
    for p in &c.attackers {
        let (_, d) = catalog
            .get_by_name(&p.definition)
            .ok_or_else(|| format!("unknown attacker {}", p.definition))?;
        let class = d
            .strategic
            .movement_class
            .as_ref()
            .ok_or("attacker lacks movement class")?;
        if !d.strategic.is_mobile
            || d.movement.max_speed <= 0.0
            || map.movement_layer(class).is_none()
        {
            return Err("attacker must be mobile with an exact map movement layer".into());
        }
        if !terrain.contains_key(class) {
            terrain.insert(
                class.clone(),
                map.to_tactical_terrain(class, 16.0)
                    .map_err(|e| e.to_string())?,
            );
        }
        if !inside(p.position)
            || !terrain[class].is_passable_with_radius(vec(p.position), d.movement.radius)
        {
            return Err("attacker spawn lacks body clearance".into());
        }
    }
    for p in &c.defenders {
        let (_, d) = catalog
            .get_by_name(&p.definition)
            .ok_or_else(|| format!("unknown defense {}", p.definition))?;
        if d.strategic.is_mobile && c.allow_mobile_defenders {
            let class = d.strategic.movement_class.as_ref().ok_or("mobile defender lacks movement class")?;
            if d.movement.max_speed <= 0.0 || map.movement_layer(class).is_none() || !inside(p.position)
                || !map.to_tactical_terrain(class, 16.0).map_err(|e| e.to_string())?
                    .is_passable_with_radius(vec(p.position), d.movement.radius)
            {
                return Err("mobile defender requires its exact movement layer and body clearance".into());
            }
        } else if !d.strategic.is_building || d.strategic.is_mobile || d.strategic.extracts_metal > 0.0 {
            return Err("defenders must be static defenses; extractors use protected_nodes".into());
        }
    }
    if !c.protected_nodes.is_empty() {
        let (_, d) = catalog
            .get_by_name(&c.extractor_definition)
            .ok_or("unknown extractor")?;
        if d.strategic.extracts_metal <= 0.0 || !d.strategic.is_building {
            return Err("protected definition must be a native extractor".into());
        }
    }
    Ok(())
}
fn sample_shots(
    w: &World,
    initial: &BTreeMap<EntityId, Initial>,
    counts: &mut BTreeMap<EntityId, u64>,
) {
    for (id, i) in initial {
        if i.group == Group::Defense
            && let Some(shots) = w.weapon_shot_sequences(*id)
        {
            counts
                .entry(*id)
                .and_modify(|v| *v = (*v).max(shots.iter().sum()))
                .or_insert_with(|| shots.iter().sum());
        }
    }
}

fn reject_overlapping_extraction(centers: &[Vec2], radius: f32) -> Result<(), String> {
    for (i, a) in centers.iter().enumerate() {
        if centers[i + 1..]
            .iter()
            .any(|b| a.distance(*b) < radius * 2.0)
        {
            return Err("overlapping continuous-metal extraction disks require shared-depth accounting; choose disjoint sites".into());
        }
    }
    Ok(())
}
fn route_stall(displacement: f32, status: RouteStatus, length: f32, radius: f32) -> bool {
    displacement < 1.0
        && matches!(status, RouteStatus::Complete | RouteStatus::Partial)
        && length > radius * 2.0 + 16.0
}
#[derive(Clone, Copy)]
struct TransitCheckpoint {
    tick: u64,
    position: Vec2,
    goal: Vec2,
}
fn transit_displacement(
    checkpoint: &mut Option<TransitCheckpoint>,
    tick: u64,
    position: Vec2,
    goal: Option<Vec2>,
) -> Option<f32> {
    let Some(goal) = goal else {
        *checkpoint = None;
        return None;
    };
    let old = *checkpoint;
    let current = TransitCheckpoint {
        tick,
        position,
        goal,
    };
    match old {
        Some(old) if old.goal.distance_squared(goal) <= 0.01 && tick >= old.tick => {
            if tick - old.tick >= 300 {
                *checkpoint = Some(current);
                Some(old.position.distance(position))
            } else {
                None
            }
        }
        _ => {
            *checkpoint = Some(current);
            None
        }
    }
}
