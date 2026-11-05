//! Public-geometry regressions; no native World or simulation is constructed.
use ach_core::*;
use ach_minibar::{observation, opening::*, terrain_knowledge};
use minibar::{CompiledMap, MapSource, WorldCatalog};

fn fixture(builder_position: Point2) -> (ActorSnapshot, CompiledMap, WorldCatalog) {
    let value = serde_json::json!({"map_name":"construction safety regression", "map_size":[4096,4096], "water_level":-10,
        "terrain":{"heights":vec![vec![10.;65];65], "movement_classes":{"BOT3":vec![vec![true;64];64]}},
        "metal_spots":[],"geothermal_spots":[]});
    let mut map = CompiledMap::compile(
        MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/catalog.json");
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&path)
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let class = catalog
        .get_by_name("armck")
        .unwrap()
        .1
        .strategic
        .movement_class
        .as_ref()
        .unwrap();
    if !map
        .passability
        .iter()
        .any(|layer| layer.movement_class == *class)
    {
        let mut layer = map.passability[0].clone();
        layer.movement_class = class.clone();
        map.passability.push(layer);
    }
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(4096., 4096.));
    s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    for d in catalog.definitions() {
        s.profiles.insert(d.name.clone(), observation::profile(d));
    }
    add(&mut s, &catalog, 1, "armck", builder_position);
    (s, map, catalog)
}
fn add(s: &mut ActorSnapshot, catalog: &WorldCatalog, id: u64, name: &str, position: Point2) {
    let d = catalog.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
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
    if let Some(class) = &d.strategic.movement_class {
        s.own_movement_classes.insert(UnitId(id), class.clone());
    }
}
fn assess(
    s: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    position: Point2,
) -> ConstructionSiteAssessment {
    assess_construction_site(
        s,
        map,
        catalog,
        UnitId(1),
        "armsolar",
        position,
        opening::BuildFacing::East,
        Point2::new(1024., 1024.),
        &ConstructionSafetyConfig::default(),
        &[],
        &[],
    )
    .unwrap()
}

#[test]
fn identified_unarmed_enemy_buildings_obstruct_current_and_remembered_placement() {
    for visibility in [Visibility::LineOfSight, Visibility::Remembered] {
        let (mut s, map, catalog) = fixture(Point2::new(900., 1032.));
        s.contacts.push(Contact {
            id: UnitId(90),
            position: Point2::new(1032., 1032.),
            identity: Some("armmex".into()),
            health_fraction: None,
            visibility,
            age_seconds: 0.,
            position_error: 0.,
        });
        assert_eq!(
            assess(&s, &map, &catalog, Point2::new(1032., 1032.)).status,
            ConstructionSiteStatus::NoPlacement
        );
    }
}

#[test]
fn already_in_build_range_still_requires_a_clear_actual_builder_body() {
    let (mut s, map, catalog) = fixture(Point2::new(1016., 1032.));
    add(&mut s, &catalog, 2, "armlab", Point2::new(992., 1032.));
    assert_eq!(
        assess(&s, &map, &catalog, Point2::new(1160., 1032.)).status,
        ConstructionSiteStatus::NoRoute
    );
}

#[test]
fn builder_overlapping_the_prospective_footprint_is_not_an_admitted_build_stance() {
    let site = Point2::new(1032., 1032.);
    let (s, map, catalog) = fixture(site);
    let result = assess(&s, &map, &catalog, site);
    assert_eq!(result.status, ConstructionSiteStatus::NeedsReposition);
    assert!(
        !result.dispatchable(),
        "construction still waits for a fresh clear stance"
    );
    let goal = *result.route.last().unwrap();
    let target = catalog.get_by_name("armsolar").unwrap().1;
    let [x, z] =
        minibar::placement::BuildFacing::East.rotated_footprint(target.strategic.footprint);
    let (x, z) = (x as f32 * 8., z as f32 * 8.);
    let gap = (goal.x - goal.x.clamp(site.x - x, site.x + x))
        .hypot(goal.z - goal.z.clamp(site.z - z, site.z + z));
    assert!(gap > catalog.get_by_name("armck").unwrap().1.movement.radius);
}

#[test]
fn completed_factory_keeps_exit_space_without_a_pending_reservation() {
    let (mut s, map, catalog) = fixture(Point2::new(2240., 2152.));
    add(&mut s, &catalog, 2, "armlab", Point2::new(2048., 2048.));
    assert_eq!(
        assess(&s, &map, &catalog, Point2::new(2056., 2152.)).status,
        ConstructionSiteStatus::NoPlacement
    );
}

#[test]
fn nearly_destroyed_escort_cannot_count_its_full_purchase_price_as_site_security() {
    let (mut s, map, catalog) = fixture(Point2::new(1928., 1032.));
    add(&mut s, &catalog, 2, "armwar", Point2::new(2056., 1160.));
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .health = 1.;
    let cfg = ConstructionSafetyConfig {
        home_radius: 100.,
        ..Default::default()
    };
    let result = assess_construction_site(
        &s,
        &map,
        &catalog,
        UnitId(1),
        "armsolar",
        Point2::new(2056., 1032.),
        opening::BuildFacing::East,
        Point2::new(1024., 1024.),
        &cfg,
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(result.status, ConstructionSiteStatus::NeedsEscort);
    assert!(result.escort_value < cfg.min_escort_value);
}

#[test]
fn a_threat_reaching_only_the_outer_prospective_footprint_blocks_admission() {
    let (mut s, map, catalog) = fixture(Point2::new(900., 1032.));
    let builder_radius = catalog.get_by_name("armck").unwrap().1.movement.radius;
    let footprint = catalog
        .get_by_name("armsolar")
        .unwrap()
        .1
        .strategic
        .footprint;
    let site_radius = (footprint[0] as f32 * 8.).hypot(footprint[1] as f32 * 8.);
    assert!(site_radius > builder_radius);
    let reach = s.profiles["armpw"].range;
    let target = Point2::new(1032., 1032.);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(
            target.x + reach + 32. + (builder_radius + site_radius) * 0.5,
            target.z,
        ),
        identity: Some("armpw".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    assert_eq!(
        assess(&s, &map, &catalog, target).status,
        ConstructionSiteStatus::UnsafeThreat
    );
    s.contacts[0].position.x = target.x + reach + 32. + site_radius + 32.;
    assert!(assess(&s, &map, &catalog, target).dispatchable());
}

fn expansion_source(
    side: usize,
) -> (
    ActorSnapshot,
    CompiledMap,
    WorldCatalog,
    Vec<OpeningBuildStep>,
) {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening");
    let mut config: OpeningConfig =
        serde_json::from_slice(&std::fs::read(base.join("expansion/open-rolling.json")).unwrap())
            .unwrap();
    config.adaptive_energy.as_mut().unwrap().wind_contract_path =
        base.join("wind-inputs/wind-contract.json");
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&base.join("wind-inputs/catalog.json"))
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let map = CompiledMap::load_path(&base.join("expansion/open-map.json"), Default::default())
        .unwrap()
        .0;
    let mut s = ActorSnapshot::empty(side as u8, Tick(0), Point2::new(map.width, map.depth));
    s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    for d in catalog.definitions() {
        s.profiles.insert(d.name.clone(), observation::profile(d));
    }
    add(&mut s, &catalog, 1, "armcom", config.starts[side].position);
    let plans = rolling_bootstrap(
        &prepare_energy_plan(&config, side, &s, &map, &catalog)
            .unwrap()
            .0,
    );
    (s, map, catalog, plans)
}

#[test]
fn actual_opening_factory_route_ignores_unbuilt_power_plots_but_reserves_their_placement() {
    let (mut s, map, catalog, plans) = expansion_source(0);
    let factory = plans.iter().position(|p| p.definition == "armlab").unwrap();
    assert_eq!(plans[factory].position, Point2::new(1120., 736.));
    for (index, plan) in plans.iter().enumerate().take(factory) {
        if plan.kind == OpeningStepKind::Build {
            add(
                &mut s,
                &catalog,
                10 + index as u64,
                &plan.definition,
                plan.position,
            );
        }
    }
    s.tick = Tick(764);
    let reserved = plans
        .iter()
        .skip(factory + 1)
        .filter(|p| p.kind == OpeningStepKind::Build)
        .map(|p| ProposedFootprint {
            definition: p.definition.clone(),
            position: p.position,
            facing: p.facing,
        })
        .collect::<Vec<_>>();
    let result = assess_construction_site(
        &s,
        &map,
        &catalog,
        UnitId(1),
        "armlab",
        plans[factory].position,
        plans[factory].facing,
        Point2::new(640., 768.),
        &ConstructionSafetyConfig::default(),
        &[],
        &reserved,
    )
    .unwrap();
    assert!(
        result.dispatchable(),
        "actual tick764 factory admission: {result:?}"
    );
    assert!(
        result.route.len() > 1,
        "factory requires actual movement from the original commander position"
    );
    let claimed = [ProposedFootprint {
        definition: "armlab".into(),
        position: plans[factory].position,
        facing: plans[factory].facing,
    }];
    assert_eq!(
        assess_construction_site(
            &s,
            &map,
            &catalog,
            UnitId(1),
            "armlab",
            plans[factory].position,
            plans[factory].facing,
            Point2::new(640., 768.),
            &ConstructionSafetyConfig::default(),
            &[],
            &claimed
        )
        .unwrap()
        .status,
        ConstructionSiteStatus::NoPlacement
    );
}

#[test]
fn actual_late_wind_and_constructor_exit_stances_remain_physically_reachable() {
    let (mut s, map, catalog, plans) = expansion_source(1);
    s.units[0].position = Point2::new(3361.928, 3366.099);
    let pending = plans
        .iter()
        .enumerate()
        .filter(|(_, p)| p.definition == "armwin")
        .nth(4)
        .unwrap()
        .0;
    for (index, plan) in plans.iter().enumerate().take(pending) {
        if plan.kind == OpeningStepKind::Build {
            add(
                &mut s,
                &catalog,
                10 + index as u64,
                &plan.definition,
                plan.position,
            );
        }
    }
    let reserved = plans
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            *i != pending
                && p.kind == OpeningStepKind::Build
                && (*i > pending || p.definition == "armlab")
        })
        .map(|(_, p)| ProposedFootprint {
            definition: p.definition.clone(),
            position: p.position,
            facing: p.facing,
        })
        .collect::<Vec<_>>();
    s.tick = Tick(1979);
    let target = &plans[pending];
    let result = assess_construction_site(
        &s,
        &map,
        &catalog,
        UnitId(1),
        &target.definition,
        target.position,
        target.facing,
        Point2::new(3456., 3328.),
        &ConstructionSafetyConfig::default(),
        &[],
        &reserved,
    )
    .unwrap();
    assert_eq!(
        result.status,
        ConstructionSiteStatus::NeedsReposition,
        "the recorded commander clips the completed mex footprint and cannot build in that stance"
    );
    assert!(!result.dispatchable());
    let escaped = *result.route.last().unwrap();
    let mex = Point2::new(3328., 3328.);
    let distance_to_mex = |p: Point2| {
        (p.x - p.x.clamp(mex.x - 32., mex.x + 32.)).hypot(p.z - p.z.clamp(mex.z - 32., mex.z + 32.))
    };
    assert!(distance_to_mex(escaped) > catalog.get_by_name("armcom").unwrap().1.movement.radius);
    assert!(
        distance_to_mex(result.route[0].toward(escaped, result.route[0].distance(escaped) * 0.5))
            >= distance_to_mex(result.route[0])
    );
    s.units[0].position = escaped;
    let reassessed = assess_construction_site(
        &s,
        &map,
        &catalog,
        UnitId(1),
        &target.definition,
        target.position,
        target.facing,
        Point2::new(3456., 3328.),
        &ConstructionSafetyConfig::default(),
        &[],
        &reserved,
    )
    .unwrap();
    assert!(
        reassessed.dispatchable(),
        "late wind after proved reposition: {reassessed:?}"
    );
    add(&mut s, &catalog, 100, "armck", Point2::new(2900.5, 3360.));
    // The native constructor exits 75.5 from a half-width48 lab. Its radius
    //13.5 clears the real rectangle; a circumscribed lab circle falsely fails.
    let result = assess_construction_site(
        &s,
        &map,
        &catalog,
        UnitId(100),
        "armwin",
        Point2::new(2792., 3240.),
        opening::BuildFacing::East,
        Point2::new(3456., 3328.),
        &ConstructionSafetyConfig {
            require_forward_escort: false,
            ..Default::default()
        },
        &[],
        &[],
    )
    .unwrap();
    assert!(
        result.dispatchable(),
        "actual constructor exit stance: {result:?}"
    );
}

#[test]
fn recorded_right_and_left_factory_exits_connect_to_clear_search_cells() {
    for mirrored in [false, true] {
        for inactive_flea in [false, true] {
            let p = |x, z| {
                if mirrored {
                    Point2::new(4096. - x, 4096. - z)
                } else {
                    Point2::new(x, z)
                }
            };
            let (mut s, map, catalog) = fixture(p(939.5, 736.));
            for (id, name, x, z) in [
                (2, "armlab", 864., 736.),
                (3, "armmex", 768., 768.),
                (4, "armsolar", 776., 872.),
                (5, "armwin", 680., 680.),
                (6, "armwin", 776., 680.),
                (7, "armwin", 664., 888.),
                (8, "armwin", 584., 680.),
                (9, "armwin", 584., 776.),
                (10, "armrad", 1120., 1056.),
                (11, "armllt", 656., 832.),
            ] {
                add(&mut s, &catalog, id, name, p(x, z));
            }
            if inactive_flea {
                add(&mut s, &catalog, 12, "armflea", p(916., 736.));
                s.units
                    .iter_mut()
                    .find(|u| u.id == UnitId(12))
                    .unwrap()
                    .active = false;
            }
            let assess = |s: &ActorSnapshot| {
                assess_construction_site(
                    s,
                    &map,
                    &catalog,
                    UnitId(1),
                    "armwin",
                    p(832., 960.),
                    opening::BuildFacing::East,
                    p(640., 768.),
                    &ConstructionSafetyConfig::default(),
                    &[],
                    &[],
                )
                .unwrap()
            };
            let result = assess(&s);
            if inactive_flea {
                assert_eq!(
                    result.status,
                    ConstructionSiteStatus::NeedsReposition,
                    "actual Flea radius10 touches constructor13.5 at23.5 separation: mirrored={mirrored} {result:?}"
                );
                let goal = *result.route.last().unwrap();
                assert!(goal.distance(p(916., 736.)) > 23.5);
                s.units[0].position = goal;
            } else {
                assert!(
                    result.dispatchable(),
                    "clear actual factory exit: mirrored={mirrored} {result:?}"
                );
            }
            let after = assess(&s);
            assert!(
                after.dispatchable(),
                "recorded exit route after clearance: mirrored={mirrored} inactive_flea={inactive_flea} {after:?}"
            );
            assert!(
                after.route.len() > 1,
                "the constructor must receive a real route into build reach"
            );
        }
    }
}

#[test]
fn snapped_extractor_nearest_node_cannot_fall_through_owned_or_planned_claims() {
    for claim in ["active", "zero_health_frame", "planned", "disclosed_enemy"] {
        let (mut s, mut map, catalog) = fixture(Point2::new(1168., 864.));
        map.metal_nodes = vec![
            minibar::map::ResourceNode {
                x: 1024.,
                y: 10.,
                z: 1024.,
                yield_value: 2.,
            },
            minibar::map::ResourceNode {
                x: 1408.,
                y: 10.,
                z: 1024.,
                yield_value: 3.,
            },
        ];
        s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
        let mut reserved = vec![];
        if claim == "planned" {
            reserved.push(ProposedFootprint {
                definition: "armmex".into(),
                position: Point2::new(1024., 1024.),
                facing: opening::BuildFacing::East,
            });
        } else if claim == "disclosed_enemy" {
            s.contacts.push(Contact {
                id: UnitId(90),
                position: Point2::new(1024., 1024.),
                identity: Some("armmex".into()),
                health_fraction: None,
                visibility: Visibility::LineOfSight,
                age_seconds: 0.,
                position_error: 0.,
            });
        } else {
            add(&mut s, &catalog, 2, "armmex", Point2::new(1024., 1024.));
            if claim == "zero_health_frame" {
                s.units[1].active = false;
                s.units[1].health = 0.;
            }
        }
        // Unsnapped1217 is closer to node1; native footprint snapping chooses
        // midpoint1216, whose equal-distance tie belongs to source node0.
        assert_eq!(map.nearest_metal_node(1217., 1024., 500.), Some(1));
        assert_eq!(map.nearest_metal_node(1216., 1024., 500.), Some(0));
        let result = assess_construction_site(
            &s,
            &map,
            &catalog,
            UnitId(1),
            "armmex",
            Point2::new(1217., 1024.),
            opening::BuildFacing::East,
            Point2::new(1024., 1024.),
            &ConstructionSafetyConfig::default(),
            &[],
            &reserved,
        )
        .unwrap();
        assert_eq!(
            result.status,
            ConstructionSiteStatus::NoPlacement,
            "claim {claim}: {result:?}"
        );
        let other = assess_construction_site(
            &s,
            &map,
            &catalog,
            UnitId(1),
            "armmex",
            Point2::new(1408., 1024.),
            opening::BuildFacing::East,
            Point2::new(1024., 1024.),
            &ConstructionSafetyConfig::default(),
            &[],
            &reserved,
        )
        .unwrap();
        assert!(
            other.dispatchable(),
            "distinct nearest node remains available, claim {claim}: {other:?}"
        );
    }
}
