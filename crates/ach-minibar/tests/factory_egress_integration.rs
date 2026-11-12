//! Real source catalog and public geometry only; no World or native stepping.
use ach_core::*;
use ach_minibar::{observation, opening::*, terrain_knowledge};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::{collections::BTreeMap, sync::Arc};

fn fixture() -> (ActorSnapshot, Arc<CompiledMap>, Arc<WorldCatalog>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/catalog.json");
    let catalog = Arc::new(
        WorldCatalog::new(
            minibar::catalog::load_catalog(&root)
                .unwrap()
                .units
                .into_values()
                .collect(),
        )
        .unwrap(),
    );
    let classes = catalog
        .definitions()
        .iter()
        .filter_map(|d| d.strategic.movement_class.clone())
        .map(|name| (name, vec![vec![true; 64]; 64]))
        .collect::<BTreeMap<_, _>>();
    let value = serde_json::json!({"map_name":"source factory egress integration","map_size":[4096,4096],"water_level":-10,
        "terrain":{"heights":vec![vec![10.;65];65],"movement_classes":classes},"metal_spots":[{"x":768,"z":768,"worth":2000}],"geothermal_spots":[]});
    let map = Arc::new(
        CompiledMap::compile(
            MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
        )
        .unwrap(),
    );
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(4096., 4096.));
    snapshot.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    for (id, name, position) in [
        (1, "armcom", Point2::new(640., 768.)),
        (2, "armlab", Point2::new(1024., 1024.)),
    ] {
        let d = catalog.get_by_name(name).unwrap().1;
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position,
            health: d.health,
            max_health: d.health,
            active: true,
            role: observation::role(d),
            range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
            speed: d.movement.max_speed,
        });
        snapshot.own_kinematics.insert(
            UnitId(id),
            OwnKinematics {
                heading: 0.,
                realized_velocity: None,
            },
        );
        if let Some(class) = &d.strategic.movement_class {
            snapshot
                .own_movement_classes
                .insert(UnitId(id), class.clone());
        }
    }
    for d in catalog.definitions() {
        snapshot
            .profiles
            .insert(d.name.clone(), observation::profile(d));
    }
    (snapshot, map, catalog)
}

#[test]
fn shared_placement_gate_protects_apron_beyond_the_old_release_lane() {
    let (snapshot, map, catalog) = fixture();
    let siting = DefenseSiting::new(map, catalog);
    let mut proposal = ProposedFootprint {
        definition: "armsolar".into(),
        position: Point2::new(1200., 1024.),
        facing: opening::BuildFacing::East,
    };
    let blocked = siting
        .factory_egress_check(&snapshot, &proposal, &[])
        .unwrap();
    assert!(
        !blocked.allowed,
        "must not wall the front after the short release lane: {}",
        blocked.reason
    );
    proposal.position = Point2::new(768., 1024.);
    assert!(
        siting
            .factory_egress_check(&snapshot, &proposal, &[])
            .unwrap()
            .allowed
    );
}

#[test]
fn ordinary_defense_candidates_leave_source_factory_egress_usable() {
    let (snapshot, map, catalog) = fixture();
    let siting = DefenseSiting::new(map, catalog);
    let candidates = siting
        .candidates_near(
            &snapshot,
            UnitId(1),
            "armllt",
            Point2::new(2300., 1024.),
            Point2::new(1200., 1024.),
        )
        .unwrap();
    assert!(
        !candidates.is_empty(),
        "legal positions must remain available beside/behind the route"
    );
    for candidate in candidates {
        let proposal = ProposedFootprint {
            definition: "armllt".into(),
            position: candidate.position,
            facing: candidate.facing,
        };
        assert!(
            siting
                .factory_egress_check(&snapshot, &proposal, &[])
                .unwrap()
                .allowed
        );
    }
}

#[test]
fn compact_power_and_its_final_defense_preserve_cumulative_factory_egress() {
    let (mut snapshot, map, catalog) = fixture();
    snapshot.tick = Tick(0);
    snapshot.units.retain(|u| u.id == UnitId(1));
    snapshot.own_kinematics.retain(|id, _| *id == UnitId(1));
    let factory = ProposedFootprint {
        definition: "armlab".into(),
        position: Point2::new(1024., 768.),
        facing: opening::BuildFacing::East,
    };
    let definitions = vec!["armsolar".into(); 4];
    let plan = plan_compact_power(
        &map,
        &catalog,
        &snapshot,
        UnitId(1),
        Point2::new(768., 768.),
        &definitions,
        std::slice::from_ref(&factory),
        Point2::new(3000., 768.),
    )
    .unwrap();
    let mut proposed = vec![
        factory,
        ProposedFootprint {
            definition: "armmex".into(),
            position: Point2::new(768., 768.),
            facing: opening::BuildFacing::East,
        },
    ];
    proposed.extend(
        plan.sites
            .iter()
            .map(|(definition, position, facing)| ProposedFootprint {
                definition: definition.clone(),
                position: *position,
                facing: *facing,
            }),
    );
    let siting = DefenseSiting::new(map, catalog);
    let result = siting
        .factory_egress_check(&snapshot, &plan.defense_site, &proposed)
        .unwrap();
    assert!(
        result.allowed,
        "returned complete layout must keep exit: {}",
        result.reason
    );
}

#[test]
#[ignore = "release-only public geometry timing; no World or simulation"]
fn measure_source_factory_with_many_mobile_units_and_static_buildings() {
    let (mut snapshot, map, catalog) = fixture();
    let pawn = catalog.get_by_name("armpw").unwrap().1;
    for index in 0..200 {
        snapshot.units.push(OwnUnit {
            id: UnitId(100 + index),
            definition: "armpw".into(),
            position: Point2::new(
                1400. + (index % 20) as f32 * 32.,
                1600. + (index / 20) as f32 * 32.,
            ),
            health: pawn.health,
            max_health: pawn.health,
            active: true,
            role: UnitRole::Combat,
            range: 180.,
            speed: pawn.movement.max_speed,
        });
    }
    let solar = catalog.get_by_name("armsolar").unwrap().1;
    for index in 0..50 {
        snapshot.units.push(OwnUnit {
            id: UnitId(500 + index),
            definition: "armsolar".into(),
            position: Point2::new(
                256. + (index % 8) as f32 * 96.,
                1856. + (index / 8) as f32 * 96.,
            ),
            health: solar.health,
            max_health: solar.health,
            active: true,
            role: UnitRole::Structure,
            range: 0.,
            speed: 0.,
        });
    }
    let proposal = ProposedFootprint {
        definition: "armsolar".into(),
        position: Point2::new(768., 1024.),
        facing: opening::BuildFacing::East,
    };
    let start = std::time::Instant::now();
    for _ in 0..40 {
        let mut planner = FactoryEgressPlanner::new(map.clone(), catalog.clone());
        let check = planner.check_placement(&snapshot, &proposal, &[]).unwrap();
        assert!(check.allowed, "{}", check.reason);
    }
    let cold = start.elapsed();
    let mut planner = FactoryEgressPlanner::new(map, catalog);
    assert!(
        planner
            .check_placement(&snapshot, &proposal, &[])
            .unwrap()
            .allowed
    );
    let mut micros = Vec::with_capacity(1000);
    let mut searches = 0;
    for _ in 0..1000 {
        let start = std::time::Instant::now();
        let check = planner.check_placement(&snapshot, &proposal, &[]).unwrap();
        assert!(check.allowed);
        searches += check.stats.searches;
        micros.push(start.elapsed().as_secs_f64() * 1e6);
    }
    micros.sort_by(f64::total_cmp);
    eprintln!(
        "source_factory_252_owned cold_mean_us={:.3} warm_mean_us={:.3} warm_p95_us={:.3} warm_searches={searches}",
        cold.as_secs_f64() * 1e6 / 40.,
        micros.iter().sum::<f64>() / 1000.,
        micros[949]
    );
    assert_eq!(searches, 0);
}
