//! Factory layout qualification uses immutable public geometry, never a World.
use ach_core::{opening::BuildFacing, *};
use ach_minibar::{fixtures, opening::*};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::sync::Arc;

fn fixture(vehicle: bool) -> (ActorSnapshot, Arc<CompiledMap>, Arc<WorldCatalog>) {
    let value = serde_json::json!({"map_name":"factory egress public fixture","map_size":[2048,2048],"water_level":-10,
        "terrain":{"heights":vec![vec![10.;33];33],"movement_classes":{"BOT":vec![vec![true;64];64],"TANK":vec![vec![true;64];64]}},"metal_spots":[],"geothermal_spots":[]});
    let map = CompiledMap::compile(
        MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let mut product = fixtures::synthetic_unit("product", 0.);
    product.movement.radius = if vehicle { 24. } else { 10. };
    product.strategic.movement_class = Some(if vehicle { "TANK" } else { "BOT" }.into());
    let mut factory = fixtures::synthetic_factory();
    factory.name = "lab".into();
    factory.strategic.footprint = [6, 6];
    factory.strategic.build_options = vec!["product".into()];
    let mut structure = fixtures::synthetic_unit("plot", 0.);
    structure.strategic.is_mobile = false;
    structure.strategic.is_building = true;
    structure.strategic.movement_class = None;
    structure.strategic.footprint = [4, 4];
    structure.movement.max_speed = 0.;
    let catalog = Arc::new(WorldCatalog::new(vec![factory, product, structure]).unwrap());
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2048., 2048.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "lab".into(),
        position: Point2::new(512., 1024.),
        health: 1000.,
        max_health: 1000.,
        active: true,
        role: UnitRole::Factory,
        range: 0.,
        speed: 0.,
    });
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
    (s, Arc::new(map), catalog)
}
fn plot(x: f32, z: f32) -> ProposedFootprint {
    ProposedFootprint {
        definition: "plot".into(),
        position: Point2::new(x, z),
        facing: BuildFacing::East,
    }
}

#[test]
fn actual_front_apron_blocks_a_plot_beyond_the_old_release_line_for_every_facing() {
    for (heading, x, z) in [
        (0., 672., 1024.),
        (std::f32::consts::FRAC_PI_2, 512., 1184.),
        (std::f32::consts::PI, 352., 1024.),
        (-std::f32::consts::FRAC_PI_2, 512., 864.),
    ] {
        let (mut s, map, catalog) = fixture(false);
        s.own_kinematics.get_mut(&UnitId(1)).unwrap().heading = heading;
        let mut planner = FactoryEgressPlanner::new(map, catalog);
        let rejected = planner.check_placement(&s, &plot(x, z), &[]).unwrap();
        assert!(
            !rejected.allowed,
            "front plot must preserve the full apron: {rejected:?}"
        );
        assert!(rejected.reason.contains("apron"));
        assert!(
            planner
                .check_placement(&s, &plot(1600., 1600.), &[])
                .unwrap()
                .allowed
        );
    }
}

#[test]
fn cache_ignores_ticks_mobiles_and_remote_outposts_but_tracks_side_heading_and_pending_layout() {
    let (mut s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let first = planner
        .check_placement(&s, &plot(1600., 1600.), &[])
        .unwrap();
    assert!(first.allowed);
    assert!(!first.corridors.is_empty());
    s.tick = Tick(20);
    let mut mobile = s.units[0].clone();
    mobile.id = UnitId(5);
    mobile.role = UnitRole::Combat;
    mobile.definition = "product".into();
    mobile.speed = 50.;
    s.units.push(mobile);
    let warm = planner
        .check_placement(&s, &plot(1648., 1600.), &[])
        .unwrap();
    assert!(warm.allowed);
    assert!(warm.stats.cache_hits > 0);
    assert_eq!(warm.stats.searches, 0);
    let remote = plot(1800., 200.);
    assert!(
        planner
            .check_placement(&s, &plot(1600., 1600.), &[remote])
            .unwrap()
            .allowed
    );
    let pending = plot(672., 1024.);
    assert!(
        !planner
            .check_placement(&s, &plot(1600., 1600.), &[pending])
            .unwrap()
            .allowed
    );
    s.side = 1;
    s.own_kinematics.get_mut(&UnitId(1)).unwrap().heading = std::f32::consts::PI;
    let other = planner
        .check_placement(&s, &plot(672., 1024.), &[])
        .unwrap();
    assert!(
        other.allowed,
        "the other side's west front must not inherit east-front cache rejection"
    );
    for n in 0..80 {
        let _ = planner
            .check_placement(
                &s,
                &plot(1500., 1500.),
                &[plot(1800., 200. + n as f32 * 16.)],
            )
            .unwrap();
    }
    assert!(
        planner
            .check_placement(&s, &plot(1500., 1500.), &[])
            .unwrap()
            .stats
            .cache_entries
            <= 64
    );
}

#[test]
fn vehicle_products_use_their_own_mask_and_widest_radius_not_a_bot_corridor() {
    let (s, map, catalog) = fixture(false);
    let mut bot = FactoryEgressPlanner::new(map.clone(), catalog);
    assert!(
        bot.check_placement(&s, &plot(1600., 1600.), &[])
            .unwrap()
            .allowed
    );
    let (s, mut map, catalog) = fixture(true);
    let layer = Arc::make_mut(&mut map)
        .passability
        .iter_mut()
        .find(|p| p.movement_class == "TANK")
        .unwrap();
    let mut serialized = serde_json::to_value(&*layer).unwrap();
    for value in serialized["bits"].as_array_mut().unwrap() {
        *value = serde_json::json!(0);
    }
    *layer = serde_json::from_value(serialized).unwrap();
    let mut tank = FactoryEgressPlanner::new(map, catalog);
    let denied = tank.check_placement(&s, &plot(1600., 1600.), &[]).unwrap();
    assert!(!denied.allowed);
    assert!(denied.reason.contains("TANK"));
    assert!(denied.stats.expanded_nodes <= 4096);
    let (s, map, catalog) = fixture(true);
    let mut tank = FactoryEgressPlanner::new(map, catalog);
    assert!(
        !tank
            .check_placement(&s, &plot(672., 1088.), &[])
            .unwrap()
            .allowed,
        "wide vehicle body plus margin must reserve more apron width"
    );
}

#[test]
fn new_tank_factory_requires_ground_passability_inside_its_release_yard() {
    let (mut s, mut map, catalog) = fixture(true);
    s.units.clear();
    s.own_kinematics.clear();
    let layer = Arc::make_mut(&mut map)
        .passability
        .iter_mut()
        .find(|p| p.movement_class == "TANK")
        .unwrap();
    let index = 32_usize * 64 + 16; //32-unit mask cell containing only the source pad.
    let mut serialized = serde_json::to_value(&*layer).unwrap();
    let word = serialized["bits"][index / 64].as_u64().unwrap();
    serialized["bits"][index / 64] = serde_json::json!(word & !(1_u64 << (index % 64)));
    *layer = serde_json::from_value(serialized).unwrap();
    let candidate = ProposedFootprint {
        definition: "lab".into(),
        position: Point2::new(512., 1024.),
        facing: BuildFacing::East,
    };
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let denied = planner.check_placement(&s, &candidate, &[]).unwrap();
    assert!(
        !denied.allowed,
        "clear terrain beyond release cannot substitute for an impassable TANK yard: {denied:?}"
    );
    assert!(denied.reason.contains("TANK"));
}

#[test]
fn unknown_facing_is_explicit_and_an_air_only_menu_does_not_invent_a_land_corridor() {
    let (mut s, map, catalog) = fixture(false);
    s.own_kinematics.clear();
    let mut planner = FactoryEgressPlanner::new(map.clone(), catalog.clone());
    let check = planner
        .check_placement(&s, &plot(1600., 1600.), &[])
        .unwrap();
    assert!(check.allowed);
    assert!(check.reason.contains("unknown"));
    assert_eq!(check.corridors.len(), 4);
    assert!(
        !planner
            .check_placement(&s, &plot(352., 1024.), &[])
            .unwrap()
            .allowed
    );
    let mut definitions = catalog.definitions().to_vec();
    let product = definitions
        .iter_mut()
        .find(|d| d.name == "product")
        .unwrap();
    product.strategic.movement_class = None;
    product.flight = Some(minibar::model::FlightDef {
        cruise_altitude: 100.,
        minimum_speed: 0.,
        attack_run: false,
        hover: true,
        turn_radius: None,
    });
    let mut air = FactoryEgressPlanner::new(map, Arc::new(WorldCatalog::new(definitions).unwrap()));
    let check = air.check_placement(&s, &plot(672., 1024.), &[]).unwrap();
    assert!(check.allowed);
    assert!(check.corridors.is_empty());
}

#[test]
fn a_connected_closed_ring_beyond_the_apron_cannot_claim_an_unchecked_partial_exit() {
    let (s, map, catalog) = fixture(false);
    let mut definitions = catalog.definitions().to_vec();
    let mut wall = definitions
        .iter()
        .find(|d| d.name == "plot")
        .unwrap()
        .clone();
    wall.name = "wall".into();
    wall.strategic.footprint = [4, 20];
    definitions.push(wall);
    let mut planner =
        FactoryEgressPlanner::new(map, Arc::new(WorldCatalog::new(definitions).unwrap()));
    let mut reserved = vec![];
    for z in (704..=1344).step_by(64) {
        reserved.push(ProposedFootprint {
            definition: "wall".into(),
            position: Point2::new(960., z as f32),
            facing: BuildFacing::South,
        });
    }
    for x in (320..=960).step_by(64) {
        reserved.push(ProposedFootprint {
            definition: "wall".into(),
            position: Point2::new(x as f32, 704.),
            facing: BuildFacing::East,
        });
        reserved.push(ProposedFootprint {
            definition: "wall".into(),
            position: Point2::new(x as f32, 1344.),
            facing: BuildFacing::East,
        });
    }
    for z in (704..=1344).step_by(64) {
        reserved.push(ProposedFootprint {
            definition: "wall".into(),
            position: Point2::new(320., z as f32),
            facing: BuildFacing::South,
        });
    }
    let check = planner
        .check_placement(&s, &plot(1800., 1800.), &reserved)
        .unwrap();
    assert!(!check.allowed, "{check:?}");
    assert!(check.stats.expanded_nodes <= 4096);
}

#[test]
fn nearby_but_spaced_base_ring_is_not_misreported_as_an_exterior_goal() {
    let (s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let mut ring = vec![];
    for z in (736..=1312).step_by(64) {
        ring.push(plot(224., z as f32));
        ring.push(plot(800., z as f32));
    }
    for x in (224..=800).step_by(64) {
        ring.push(plot(x as f32, 736.));
        ring.push(plot(x as f32, 1312.));
    }
    let check = planner
        .check_placement(&s, &plot(1800., 1800.), &ring)
        .unwrap();
    assert!(
        !check.allowed,
        "the nearby enclosed base must not treat the clear apron tip as outside: {check:?}"
    );
    assert!(check.stats.expanded_nodes <= 4096);
}

#[test]
fn bounded_bent_route_is_replanned_for_a_candidate_and_then_cached() {
    let (s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let wall = (896..=1152)
        .step_by(64)
        .map(|z| plot(800., z as f32))
        .collect::<Vec<_>>();
    let before = planner
        .check_placement(&s, &plot(1800., 1800.), &wall)
        .unwrap();
    assert!(before.allowed, "{before:?}");
    let corridor = &before.corridors[0];
    assert!(
        corridor.waypoints.len() > 2,
        "wall requires a real bend beyond the apron"
    );
    let point = *corridor
        .waypoints
        .iter()
        .find(|p| p.x > 740. || (p.z - 1024.).abs() > 100.)
        .unwrap();
    let candidate = plot(point.x, point.z);
    let changed = planner.check_placement(&s, &candidate, &wall).unwrap();
    assert!(changed.stats.expanded_nodes <= 4096);
    let warm = planner.check_placement(&s, &candidate, &wall).unwrap();
    assert_eq!(warm.allowed, changed.allowed);
    assert_eq!(warm.stats.searches, 0);
    assert!(warm.stats.cache_hits > 0);
}

#[test]
fn exterior_disk_checks_a_new_disconnected_plot_beyond_the_existing_base() {
    let (s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let side = (640..=1024)
        .step_by(64)
        .map(|x| plot(x as f32, 1120.))
        .collect::<Vec<_>>();
    let baseline = planner
        .check_placement(&s, &plot(1800., 1800.), &side)
        .unwrap();
    assert!(baseline.allowed, "{baseline:?}");
    let old = *baseline.corridors[0].waypoints.last().unwrap();
    let candidate = plot(old.x + 77., old.z + 80.);
    let snapped = minibar::placement::snap_position(
        minibar::Vec2::new(candidate.position.x, candidate.position.z),
        [4, 4],
        minibar::BuildFacing::East,
    );
    let distance = |p: Point2| {
        (p.x - p.x.clamp(snapped.x - 32., snapped.x + 32.))
            .hypot(p.z - p.z.clamp(snapped.z - 32., snapped.z + 32.))
    };
    assert!(distance(old) < 64. + baseline.corridors[0].radius);
    let after = planner.check_placement(&s, &candidate, &side).unwrap();
    assert!(
        after.allowed,
        "a bounded alternative exterior remains available: {after:?}"
    );
    assert!(
        after
            .corridors
            .iter()
            .all(|c| distance(*c.waypoints.last().unwrap()) >= 64. + c.radius)
    );
}

#[test]
fn no_ground_factory_does_not_require_an_unrelated_routing_grid() {
    let (mut s, mut map, catalog) = fixture(false);
    s.units.clear();
    s.own_kinematics.clear();
    Arc::make_mut(&mut map).width = 32768.;
    s.map_size.x = 32768.;
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let check = planner
        .check_placement(&s, &plot(1600., 1600.), &[])
        .unwrap();
    assert!(check.allowed, "{check:?}");
    assert!(check.corridors.is_empty());
}

#[test]
fn current_layout_inspection_serializes_real_factory_geometry_without_a_candidate() {
    let (s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let first = planner.inspect_layout(&s, &[]).unwrap();
    assert!(first.allowed);
    assert_eq!(first.corridors[0].factory, Some(UnitId(1)));
    assert_eq!(
        first.corridors[0].release_prefix.unwrap()[0],
        Point2::new(512., 1024.)
    );
    assert_eq!(first.corridors[0].release_radius, Some(10.));
    assert_eq!(first.corridors[0].radius, 26.);
    let mut legacy = serde_json::to_value(&first.corridors[0]).unwrap();
    legacy.as_object_mut().unwrap().remove("release_prefix");
    legacy.as_object_mut().unwrap().remove("release_radius");
    let unproved: FactoryEgressCorridor = serde_json::from_value(legacy).unwrap();
    assert_eq!(unproved.release_prefix, None);
    assert_eq!(unproved.release_radius, None);
    let roundtrip: FactoryEgressCheck =
        serde_json::from_value(serde_json::to_value(&first).unwrap()).unwrap();
    assert_eq!(
        roundtrip.corridors[0].waypoints,
        first.corridors[0].waypoints
    );
    let cached = planner.inspect_layout(&s, &[]).unwrap();
    assert!(cached.allowed);
    assert_eq!(cached.stats.searches, 0);
    assert!(cached.stats.cache_hits > 0);
}

#[test]
#[ignore = "release-only public-geometry microbenchmark; run explicitly with --release --ignored --nocapture"]
fn release_egress_cold_and_warm_microbenchmark() {
    let (s, map, catalog) = fixture(false);
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    let start = std::time::Instant::now();
    for n in 0..128 {
        assert!(
            planner
                .check_placement(
                    &s,
                    &plot(1600., 1600.),
                    &[plot(1800., 100. + n as f32 * 8.)]
                )
                .unwrap()
                .allowed
        );
    }
    let cold = start.elapsed();
    let _ = planner
        .check_placement(&s, &plot(1600., 1600.), &[])
        .unwrap();
    let start = std::time::Instant::now();
    for _ in 0..10000 {
        let check = planner
            .check_placement(&s, &plot(1600., 1600.), &[])
            .unwrap();
        assert!(check.allowed);
        assert_eq!(check.stats.searches, 0);
    }
    eprintln!("egress cold128={cold:?} warm10000={:?}", start.elapsed());
}
