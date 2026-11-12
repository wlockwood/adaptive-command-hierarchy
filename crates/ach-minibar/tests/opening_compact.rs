//! Pure public geometry planning. No World is constructed or stepped.
use ach_core::{ActorSnapshot, OwnUnit, Point2, Tick, UnitId, UnitRole, opening::BuildFacing};
use ach_minibar::{
    fixtures,
    opening::{ProposedFootprint, plan_compact_power},
};
use minibar::{
    CompiledMap, MapSource, Vec2, WorldCatalog,
    placement::{BuildFacing as NativeFacing, snap_position},
};

fn map(passable: bool, cliffs: bool) -> CompiledMap {
    let heights: Vec<Vec<f32>> = (0..17)
        .map(|x| {
            (0..17)
                .map(|z| {
                    if cliffs && (x + z) % 2 == 1 {
                        1000.
                    } else {
                        0.
                    }
                })
                .collect()
        })
        .collect();
    let value = serde_json::json!({"map_name":"compact public fixture","map_size":[1024,1024],"water_level":-10,
        "terrain":{"heights":heights,"movement_classes":{"BOT":vec![vec![passable;32];32]}},
        "metal_spots":[{"x":384,"z":512,"worth":2000}],"geothermal_spots":[]});
    CompiledMap::compile(
        MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
    )
    .unwrap()
}
fn catalog(reach: f32) -> WorldCatalog {
    let mut builder = fixtures::synthetic_unit("armcom", 0.);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.build_distance = reach;
    builder.strategic.build_options = vec![
        "armmex".into(),
        "armsolar".into(),
        "armwin".into(),
        "armllt".into(),
        "armlab".into(),
    ];
    let building = |name: &str, footprint: [u16; 2]| {
        let mut unit = fixtures::synthetic_unit(name, 0.);
        unit.weapons.clear();
        unit.strategic.is_mobile = false;
        unit.strategic.is_building = true;
        unit.strategic.movement_class = None;
        unit.strategic.footprint = footprint;
        unit.strategic.build_constraints.max_slope = Some(0.1);
        unit.movement.max_speed = 0.;
        unit.movement.radius = 8.;
        unit
    };
    let mut mex = building("armmex", [4, 4]);
    mex.strategic.extracts_metal = 0.001;
    mex.strategic.extract_range = 64.;
    let mut solar = building("armsolar", [6, 6]);
    solar.strategic.energy_make = 20.;
    let mut wind = building("armwin", [3, 3]);
    wind.strategic.wind_generator = 1.;
    let mut llt = building("armllt", [3, 3]);
    llt.weapons = fixtures::synthetic_unit("gun", 500.).weapons;
    llt.weapons[0].firing_origin = Some([0., 100., 0.]);
    let mut lab = building("armlab", [6, 6]);
    lab.strategic.is_factory = true;
    lab.strategic.build_options = vec!["armcom".into()];
    WorldCatalog::new(vec![builder, mex, solar, wind, llt, lab]).unwrap()
}
fn snapshot() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armcom".into(),
        position: Point2::new(256., 512.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed: 50.,
    });
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    s
}
fn facing(f: BuildFacing) -> NativeFacing {
    match f {
        BuildFacing::East => NativeFacing::East,
        BuildFacing::South => NativeFacing::South,
        BuildFacing::West => NativeFacing::West,
        BuildFacing::North => NativeFacing::North,
    }
}
fn bounds(catalog: &WorldCatalog, name: &str, p: Point2, f: BuildFacing) -> (f32, f32, f32, f32) {
    let d = catalog.get_by_name(name).unwrap().1;
    let [x, z] = facing(f).rotated_footprint(d.strategic.footprint);
    (
        p.x - x as f32 * 8.,
        p.z - z as f32 * 8.,
        p.x + x as f32 * 8.,
        p.z + z as f32 * 8.,
    )
}
fn separated(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32), gap: f32) -> bool {
    a.2 + gap <= b.0 || b.2 + gap <= a.0 || a.3 + gap <= b.1 || b.3 + gap <= a.1
}

#[test]
fn four_solars_cluster_with_planned_mex_and_one_tower_at_zero_commander_travel() {
    let (map, catalog, s) = (map(true, false), catalog(384.), snapshot());
    let mex = Point2::new(384., 512.);
    let definitions = vec!["armsolar".to_owned(); 4];
    let plan = plan_compact_power(
        &map,
        &catalog,
        &s,
        UnitId(1),
        mex,
        &definitions,
        &[],
        Point2::new(960., 512.),
    )
    .unwrap();
    assert_eq!(plan.sites.len(), 4);
    assert_eq!(plan.defense_site.definition, "armllt");
    assert_eq!(plan.estimated_travel, 0.);
    assert!(plan.cluster_radius > 0. && plan.cluster_radius < 400.);
    assert!(!plan.reason.is_empty());
    let mut placed = vec![("armmex", mex, BuildFacing::East)];
    for (definition, position, face) in &plan.sites {
        assert_eq!(definition, "armsolar");
        let d = catalog.get_by_name(definition).unwrap().1;
        assert_eq!(
            snap_position(
                Vec2::new(position.x, position.z),
                d.strategic.footprint,
                facing(*face)
            ),
            Vec2::new(position.x, position.z)
        );
        assert!(position.distance(mex) < 400.);
        let own = bounds(&catalog, definition, *position, *face);
        for (name, position, face) in &placed {
            assert!(separated(
                own,
                bounds(&catalog, name, *position, *face),
                16.
            ));
        }
        placed.push((definition, *position, *face));
    }
    let defense = &plan.defense_site;
    for (name, position, face) in &placed {
        let b = bounds(&catalog, name, *position, *face);
        let radius = ((b.2 - b.0) * 0.5).hypot((b.3 - b.1) * 0.5);
        assert!(position.distance(defense.position) + radius <= 500.);
        assert!(separated(
            bounds(
                &catalog,
                &defense.definition,
                defense.position,
                defense.facing
            ),
            b,
            16.
        ));
    }
}

#[test]
fn mixed_power_is_deterministic_and_requested_order_is_preserved() {
    let (map, catalog, s) = (map(true, false), catalog(160.), snapshot());
    let definitions = vec!["armsolar".into(), "armwin".into(), "armwin".into()];
    let a = plan_compact_power(
        &map,
        &catalog,
        &s,
        UnitId(1),
        Point2::new(384., 512.),
        &definitions,
        &[],
        Point2::new(960., 512.),
    )
    .unwrap();
    let b = plan_compact_power(
        &map,
        &catalog,
        &s,
        UnitId(1),
        Point2::new(384., 512.),
        &definitions,
        &[],
        Point2::new(960., 512.),
    )
    .unwrap();
    assert_eq!(a, b);
    assert_eq!(
        a.sites.iter().map(|s| s.0.clone()).collect::<Vec<_>>(),
        definitions
    );
    assert!(a.estimated_travel.is_finite() && a.estimated_travel >= 0.);
    let value = serde_json::to_value(&a).unwrap();
    assert!(value.get("sites").is_some());
    assert!(value.get("defense_site").is_some());
}

#[test]
fn future_factory_footprint_and_actual_facing_exit_remain_reserved() {
    let (map, catalog, s) = (map(true, false), catalog(384.), snapshot());
    let reserved = ProposedFootprint {
        definition: "armlab".into(),
        position: Point2::new(272., 400.),
        facing: BuildFacing::South,
    };
    let plan = plan_compact_power(
        &map,
        &catalog,
        &s,
        UnitId(1),
        Point2::new(384., 512.),
        &vec!["armsolar".into(); 3],
        std::slice::from_ref(&reserved),
        Point2::new(960., 512.),
    )
    .unwrap();
    let lab = catalog.get_by_name("armlab").unwrap().1;
    let exit = minibar::construction::factory_exit_geometry(
        Vec2::new(reserved.position.x, reserved.position.z),
        lab.strategic.footprint,
        NativeFacing::South,
        None,
        5.,
    );
    let corridor = (
        exit.pad.x.min(exit.goal.x) - 5.,
        exit.pad.z.min(exit.goal.z) - 5.,
        exit.pad.x.max(exit.goal.x) + 5.,
        exit.pad.z.max(exit.goal.z) + 5.,
    );
    for (name, p, f) in plan.sites.iter().cloned().chain(std::iter::once((
        plan.defense_site.definition,
        plan.defense_site.position,
        plan.defense_site.facing,
    ))) {
        let b = bounds(&catalog, &name, p, f);
        assert!(separated(
            b,
            bounds(
                &catalog,
                &reserved.definition,
                reserved.position,
                reserved.facing
            ),
            16.
        ));
        assert!(separated(b, corridor, 0.));
    }
}

#[test]
fn blocked_movement_cliffs_and_unknown_inputs_fail_without_scattering_fallback() {
    let (catalog, s) = (catalog(160.), snapshot());
    let definitions = vec!["armsolar".into(); 3];
    let mex = Point2::new(384., 512.);
    let prior = Point2::new(960., 512.);
    assert!(
        plan_compact_power(
            &map(false, false),
            &catalog,
            &s,
            UnitId(1),
            mex,
            &definitions,
            &[],
            prior
        )
        .is_err()
    );
    assert!(
        plan_compact_power(
            &map(true, true),
            &catalog,
            &s,
            UnitId(1),
            mex,
            &definitions,
            &[],
            prior
        )
        .is_err()
    );
    for definitions in [
        vec![],
        vec!["missing".into()],
        vec!["armmex".into()],
        vec!["armsolar".into(); 10],
    ] {
        assert!(
            plan_compact_power(
                &map(true, false),
                &catalog,
                &s,
                UnitId(1),
                mex,
                &definitions,
                &[],
                prior
            )
            .is_err()
        );
    }
    assert!(
        plan_compact_power(
            &map(true, false),
            &catalog,
            &s,
            UnitId(99),
            mex,
            &definitions,
            &[],
            prior
        )
        .is_err()
    );
    let mut unknown = s.clone();
    unknown.own_movement_classes.clear();
    assert!(
        plan_compact_power(
            &map(true, false),
            &catalog,
            &unknown,
            UnitId(1),
            mex,
            &definitions,
            &[],
            prior
        )
        .is_err()
    );
}

#[test]
fn complete_reservation_blocks_the_cluster_instead_of_overlapping() {
    let (map, catalog, s) = (map(true, false), catalog(384.), snapshot());
    let reservations: Vec<_> = (0..9)
        .flat_map(|x| {
            (0..9).map(move |z| ProposedFootprint {
                definition: "armlab".into(),
                position: Point2::new(64. + 112. * x as f32, 64. + 112. * z as f32),
                facing: BuildFacing::South,
            })
        })
        .collect();
    assert!(
        plan_compact_power(
            &map,
            &catalog,
            &s,
            UnitId(1),
            Point2::new(384., 512.),
            &vec!["armsolar".into(); 3],
            &reservations,
            Point2::new(960., 512.)
        )
        .is_err()
    );
}

/// Source-real public geometry fixture: exact map/catalog/start/plan records,
/// but no World, native entities, physics step or qualification call.
fn actual_source_plans(case: &str) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scenario = root.join(format!(
        "examples/bar-opening/scenarios/opening-adaptive-{case}.json"
    ));
    let mut config: ach_minibar::opening::OpeningConfig =
        serde_json::from_slice(&std::fs::read(&scenario).unwrap()).unwrap();
    config.resolve_paths(scenario.parent().unwrap());
    let (source, _) = MapSource::from_json(
        &std::fs::read_to_string(&config.map_path).unwrap(),
        Default::default(),
    )
    .unwrap();
    let map = CompiledMap::compile(source).unwrap();
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&config.catalog_path)
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let commander = catalog.get_by_name("armcom").unwrap().1;
    assert_eq!(commander.strategic.build_distance, 145.);
    assert_eq!(commander.movement.radius, 14.);
    assert_eq!(
        catalog
            .get_by_name("armllt")
            .unwrap()
            .1
            .weapons
            .iter()
            .filter(|w| !w.manual_fire && w.damage > 0.)
            .map(|w| w.range)
            .fold(0., f32::max),
        430.
    );
    let mut failures = vec![];
    for side in 0..2 {
        let mut snapshot =
            ActorSnapshot::empty(side as u8, Tick(0), Point2::new(map.width, map.depth));
        snapshot.units.push(OwnUnit {
            id: UnitId(1),
            definition: commander.name.clone(),
            position: config.starts[side].position,
            health: commander.health,
            max_health: commander.health,
            active: true,
            role: UnitRole::Builder,
            range: 0.,
            speed: commander.movement.max_speed,
        });
        snapshot.own_movement_classes.insert(
            UnitId(1),
            commander.strategic.movement_class.clone().unwrap(),
        );
        match ach_minibar::opening::prepare_energy_plan(&config, side, &snapshot, &map, &catalog) {
            Ok((plan, decision)) => {
                let powers: Vec<_> = plan
                    .iter()
                    .filter(|s| s.definition == "armsolar" || s.definition == "armwin")
                    .collect();
                assert_eq!(
                    powers.len(),
                    decision.early_power.len() + decision.later_power.len()
                );
                let expected = match case {
                    "no-wind" => (4, 0),
                    "variable-wind" => (1, 5),
                    "high-wind" => (1, 3),
                    _ => unreachable!(),
                };
                assert_eq!(
                    (
                        powers.iter().filter(|p| p.definition == "armsolar").count(),
                        powers.iter().filter(|p| p.definition == "armwin").count(),
                    ),
                    expected,
                    "{case} side {side}: retain the actual public wind mix"
                );
                assert!(decision.estimated_builder_travel.is_finite());
                let llt = plan.iter().find(|s| s.definition == "armllt").unwrap();
                for p in powers.iter().copied().chain(std::iter::once(&plan[0])) {
                    let b = bounds(&catalog, &p.definition, p.position, p.facing);
                    let radius = ((b.2 - b.0) * 0.5).hypot((b.3 - b.1) * 0.5);
                    assert!(
                        p.position.distance(llt.position) + radius <= 430.,
                        "{case} side {side}: source LLT range must still cover every footprint"
                    );
                    assert!(separated(
                        b,
                        bounds(&catalog, &llt.definition, llt.position, llt.facing),
                        16.
                    ));
                }
            }
            Err(error) => failures.push(format!("{case} side {side}: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn source_variable_wind_both_sides_have_full_cluster_coverage_and_access() {
    actual_source_plans("variable-wind");
}

#[test]
fn source_high_wind_both_sides_have_full_cluster_coverage_and_access() {
    actual_source_plans("high-wind");
}

#[test]
fn source_no_wind_both_sides_keep_the_four_solar_plan() {
    actual_source_plans("no-wind");
}
