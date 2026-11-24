use ach_core::{ActorSnapshot, OwnKinematics, OwnUnit, Point2, Tick, UnitId, UnitRole};
use ach_minibar::opening::*;
use minibar::map::{
    MAP_SOURCE_VERSION, MapProvenance, PassabilitySource, ResourceNode, ScalarGridSource,
};
use minibar::model::{
    BuildConstraints, DeathExplosionDef, MovementDef, StrategicDef, UnitDef, WeaponDef,
};
use minibar::placement::BuildFacing;
use minibar::range_envelope::RangeModel;
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const MOVE_CLASS: &str = "KBOT2";

fn build_catalog(cannon_battery: bool) -> Arc<WorldCatalog> {
    build_catalog_with_reach(cannon_battery, 130.0)
}

fn build_catalog_with_reach(cannon_battery: bool, build_distance: f32) -> Arc<WorldCatalog> {
    let mut defs = Vec::new();

    let builder = UnitDef {
        name: "armck".into(),
        health: 540.0,
        metal_cost: 110.0,
        energy_cost: 1600.0,
        strategic: StrategicDef {
            build_time: 3400.0,
            build_distance,
            build_speed: 80.0,
            is_builder: true,
            is_mobile: true,
            footprint: [2, 2],
            movement_class: Some(MOVE_CLASS.into()),
            build_options: vec![
                "armmex".into(),
                "armsolar".into(),
                "armwin".into(),
                "armllt".into(),
                "armhlt".into(),
            ],
            ..StrategicDef::default()
        },
        movement: MovementDef {
            max_speed: 36.0,
            radius: 12.0,
            ..MovementDef::default()
        },
        ..UnitDef::default()
    };
    defs.push(builder);

    let mex = UnitDef {
        name: "armmex".into(),
        health: 170.0,
        metal_cost: 50.0,
        energy_cost: 500.0,
        strategic: StrategicDef {
            build_time: 1800.0,
            is_building: true,
            extracts_metal: 1.0,
            extract_range: 64.0,
            energy_upkeep: 3.0,
            footprint: [3, 3],
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 24.0,
            height: 24.0,
            ..MovementDef::default()
        },
        ..UnitDef::default()
    };
    defs.push(mex);

    let solar = UnitDef {
        name: "armsolar".into(),
        health: 320.0,
        metal_cost: 150.0,
        energy_cost: 0.0,
        strategic: StrategicDef {
            build_time: 2600.0,
            is_building: true,
            energy_make: 20.0,
            footprint: [4, 4],
            death_explosion: Some(DeathExplosionDef {
                damage: 45.0,
                radius: 40.0,
                edge_effectiveness: 0.5,
            }),
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 32.0,
            height: 28.0,
            ..MovementDef::default()
        },
        ..UnitDef::default()
    };
    defs.push(solar);

    let wind = UnitDef {
        name: "armwin".into(),
        health: 176.0,
        metal_cost: 40.0,
        energy_cost: 175.0,
        strategic: StrategicDef {
            build_time: 1600.0,
            is_building: true,
            wind_generator: 25.0,
            footprint: [3, 3],
            death_explosion: Some(DeathExplosionDef {
                damage: 90.0,
                radius: 80.0,
                edge_effectiveness: 0.6,
            }),
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 24.0,
            height: 44.0,
            ..MovementDef::default()
        },
        ..UnitDef::default()
    };
    defs.push(wind);

    let llt = UnitDef {
        name: "armllt".into(),
        health: 585.0,
        metal_cost: 85.0,
        energy_cost: 680.0,
        strategic: StrategicDef {
            build_time: 2660.0,
            is_building: true,
            footprint: [2, 2],
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 16.0,
            height: 60.0,
            ..MovementDef::default()
        },
        weapons: vec![WeaponDef {
            name: "armllt_laser".into(),
            damage: 75.0,
            range: 430.0,
            reload: 0.48,
            weapon_type: "BeamLaser".into(),
            hitscan: true,
            turret: true,
            firing_origin: Some([0.0, 52.0, 0.0]),
            range_model: RangeModel::Recoil,
            ..WeaponDef::default()
        }],
        ..UnitDef::default()
    };
    defs.push(llt);

    let battery_weapon = if cannon_battery {
        WeaponDef {
            name: "choke_cannon".into(),
            damage: 220.0,
            range: 620.0,
            reload: 1.8,
            weapon_type: "Cannon".into(),
            projectile_speed: 340.0,
            projectile_gravity: 160.0,
            hitscan: false,
            turret: true,
            firing_origin: Some([0.0, 48.0, 0.0]),
            range_model: RangeModel::Recoil,
            ..WeaponDef::default()
        }
    } else {
        WeaponDef {
            name: "armhlt_laser".into(),
            damage: 180.0,
            range: 620.0,
            reload: 1.2,
            weapon_type: "BeamLaser".into(),
            hitscan: true,
            turret: true,
            firing_origin: Some([0.0, 56.0, 0.0]),
            range_model: RangeModel::Recoil,
            ..WeaponDef::default()
        }
    };
    let hlt = UnitDef {
        name: "armhlt".into(),
        health: 2200.0,
        metal_cost: 440.0,
        energy_cost: 4400.0,
        strategic: StrategicDef {
            build_time: 9000.0,
            is_building: true,
            footprint: [3, 3],
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 24.0,
            height: 64.0,
            ..MovementDef::default()
        },
        weapons: vec![battery_weapon],
        ..UnitDef::default()
    };
    defs.push(hlt);

    let lab = UnitDef {
        name: "armlab".into(),
        health: 2600.0,
        metal_cost: 620.0,
        energy_cost: 1200.0,
        strategic: StrategicDef {
            build_time: 6500.0,
            is_building: true,
            is_factory: true,
            footprint: [6, 6],
            build_options: vec!["armck".into()],
            build_constraints: BuildConstraints {
                yardmap: Some("oooooo oooooo oooooo yyyyyy yyyyyy yyyyyy".into()),
                ..BuildConstraints::default()
            },
            ..StrategicDef::default()
        },
        movement: MovementDef {
            radius: 48.0,
            height: 40.0,
            ..MovementDef::default()
        },
        ..UnitDef::default()
    };
    defs.push(lab);

    Arc::new(WorldCatalog::new(defs).expect("catalog"))
}

fn compile_grid_map(
    cols: u32,
    rows: u32,
    heights: Vec<f32>,
    passable: Vec<bool>,
    metal_nodes: Vec<ResourceNode>,
) -> Arc<CompiledMap> {
    let cell = 16.0;
    let source = MapSource {
        source_version: MAP_SOURCE_VERSION,
        map_name: "test-outpost".into(),
        content_hash: "test-hash".into(),
        width: cols as f32 * cell,
        depth: rows as f32 * cell,
        water_level: -10.0,
        heights: ScalarGridSource {
            cols,
            rows,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: cell,
            step_z: cell,
            values: heights,
        },
        passability: vec![PassabilitySource {
            movement_class: MOVE_CLASS.into(),
            cols,
            rows,
            cell_size_x: cell,
            cell_size_z: cell,
            passable,
        }],
        metal_nodes,
        continuous_metal: None,
        geothermal_nodes: Vec::new(),
        static_blockers: Vec::new(),
        wind_min: None,
        wind_max: None,
        tidal: None,
        provenance: MapProvenance::default(),
    };
    Arc::new(CompiledMap::compile(source).expect("compile synthetic map"))
}

fn base_snapshot(width: f32, depth: f32, units: Vec<OwnUnit>) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(width, depth));
    snapshot.units = units;
    snapshot
}

fn builder_unit(id: u64, x: f32, z: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "armck".into(),
        position: Point2::new(x, z),
        health: 540.0,
        max_health: 540.0,
        active: true,
        role: UnitRole::Builder,
        range: 130.0,
        speed: 36.0,
    }
}

fn mex_footprint_fixture(passable: Vec<bool>, build_distance: f32) -> OutpostLayoutReport {
    let map = compile_grid_map(
        64,
        64,
        vec![20.0; 64 * 64],
        passable,
        vec![ResourceNode {
            x: 328.0,
            y: 20.0,
            z: 328.0,
            yield_value: 2.0,
        }],
    );
    let planner = OutpostLayoutPlanner::new(
        Arc::clone(&map),
        build_catalog_with_reach(false, build_distance),
    );
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 328.0, 328.0)]);
    let mut request = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(880.0, 328.0),
        PowerLayoutSpec::with_solar("armsolar", 1),
    );
    request.mex_definition = Some("armmex".into());
    request.target_metal_node = Some(Point2::new(328.0, 328.0));
    request.light_turret_definition = Some("armllt".into());
    planner.plan(&snapshot, &request).expect("plan")
}

#[test]
fn builder_inside_future_mex_footprint_must_move_before_construction() {
    let report = mex_footprint_fixture(vec![true; 64 * 64], 130.0);
    assert!(report.has_legal_layout, "{:?}", report.rejections);
    for alternative in report.alternatives {
        let extractor = &alternative.steps[0];
        assert_eq!(extractor.role, StepRole::MetalExtractor);
        // The builder starts at center. Its 12-unit body must leave the 24-unit
        // half-footprint, so motion of at least 36 units must be charged at speed 36.
        assert!(extractor.travel_seconds >= 1.0, "{extractor:?}");
    }
}

#[test]
fn builder_cannot_jump_from_future_mex_footprint_to_a_separate_passable_pocket() {
    let mut passable = vec![true; 64 * 64];
    for cell in 18..=22 {
        passable[18 * 64 + cell] = false;
        passable[22 * 64 + cell] = false;
        passable[cell * 64 + 18] = false;
        passable[cell * 64 + 22] = false;
    }
    let report = mex_footprint_fixture(passable, 130.0);
    assert!(!report.has_legal_layout, "{:?}", report.alternatives);
    assert_eq!(report.rejections.len(), 2);
    assert!(
        report.rejections.iter().all(|r| {
            r.reason == RejectionReason::InaccessibleByBuilder && r.detail.contains("metal node")
        }),
        "{:?}",
        report.rejections
    );
}

#[test]
fn clear_standoff_beyond_build_reach_does_not_qualify_the_mex() {
    // Flat terrain lets the builder move, but center reach (8 + 24 = 32)
    // is shorter than the minimum body-clear distance (24 + 12 = 36).
    let report = mex_footprint_fixture(vec![true; 64 * 64], 8.0);
    assert!(!report.has_legal_layout, "{:?}", report.alternatives);
    assert_eq!(report.rejections.len(), 2);
    assert!(
        report.rejections.iter().all(|r| {
            r.reason == RejectionReason::InaccessibleByBuilder && r.detail.contains("metal node")
        }),
        "{:?}",
        report.rejections
    );
}

fn footprint_half_extent(step: &LayoutPlacementStep) -> f32 {
    match step.definition.as_str() {
        "armmex" => 24.0,
        "armsolar" => 32.0,
        "armllt" => 16.0,
        unexpected => panic!("unexpected fixture unit {unexpected}"),
    }
}

fn footprint_body_clear(point: Point2, step: &LayoutPlacementStep) -> bool {
    let half_extent = footprint_half_extent(step);
    let closest = Point2::new(
        point
            .x
            .clamp(step.position.x - half_extent, step.position.x + half_extent),
        point
            .z
            .clamp(step.position.z - half_extent, step.position.z + half_extent),
    );
    point.distance(closest) > 12.0
}

fn assert_builder_route(alternative: &LayoutAlternative, start: Point2) {
    let mut previous_endpoint = start;
    let mut total_seconds = 0.0;
    for (index, step) in alternative.steps.iter().enumerate() {
        assert_eq!(step.builder_route.first().copied(), Some(previous_endpoint));
        let endpoint = *step.builder_route.last().expect("build endpoint");
        assert!(endpoint.distance(step.position) <= 130.0 + footprint_half_extent(step));
        assert!(footprint_body_clear(endpoint, step));
        let mut length = 0.0;
        for pair in step.builder_route.windows(2) {
            let segment_length = pair[0].distance(pair[1]);
            length += segment_length;
            let samples = (segment_length / 2.0).ceil().max(1.0) as usize;
            for sample in 0..=samples {
                let t = sample as f32 / samples as f32;
                let probe = Point2::new(
                    pair[0].x + t * (pair[1].x - pair[0].x),
                    pair[0].z + t * (pair[1].z - pair[0].z),
                );
                assert!(
                    alternative.steps[..index]
                        .iter()
                        .all(|prior| footprint_body_clear(probe, prior)),
                    "route to step {index} crosses an existing footprint at {probe:?}"
                );
            }
        }
        assert!((step.travel_seconds - length / 36.0).abs() < 1e-4);
        total_seconds += step.travel_seconds;
        previous_endpoint = endpoint;
    }
    assert!((alternative.resources.total_travel_seconds - total_seconds).abs() < 1e-4);
}

#[test]
fn route_accounts_for_a_wall_detour_then_continues_through_both_defenses() {
    let mut passable = vec![true; 64 * 64];
    // Closed at the map's north edge; the builder must go around the tip at z=576.
    for row in 0..36 {
        for col in 18..21 {
            passable[row * 64 + col] = false;
        }
    }
    let map = compile_grid_map(
        64,
        64,
        vec![20.0; 64 * 64],
        passable,
        vec![ResourceNode {
            x: 568.0,
            y: 20.0,
            z: 344.0,
            yield_value: 2.0,
        }],
    );
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), build_catalog(false));
    let start = Point2::new(176.0, 344.0);
    let snapshot = base_snapshot(
        map.width,
        map.depth,
        vec![builder_unit(1, start.x, start.z)],
    );
    let mut request = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(900.0, 900.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    request.mex_definition = Some("armmex".into());
    request.target_metal_node = Some(Point2::new(568.0, 344.0));
    request.light_turret_definition = Some("armllt".into());

    let report = planner.plan(&snapshot, &request).expect("plan");
    let dual = report
        .alternatives
        .iter()
        .find(|a| a.kind == LayoutAlternativeKind::ClusteredDualDefense)
        .unwrap_or_else(|| panic!("dual defense missing: {:?}", report.rejections));
    let mex = &dual.steps[0];
    assert!(mex.builder_route.iter().any(|point| point.z > 576.0));
    let end = *mex.builder_route.last().expect("MEX build endpoint");
    assert!(mex.travel_seconds * 36.0 > start.distance(end) + 100.0);
    assert_eq!(
        dual.steps.iter().map(|step| step.role).collect::<Vec<_>>(),
        [
            StepRole::MetalExtractor,
            StepRole::Power,
            StepRole::Power,
            StepRole::Defense,
            StepRole::Defense
        ],
    );
    assert_builder_route(dual, start);
}

#[test]
fn flat_no_wind_uses_firm_solar_and_builds_bounded_alternatives() {
    let cols = 64;
    let rows = 64;
    let map = compile_grid_map(
        cols,
        rows,
        vec![20.0; (cols * rows) as usize],
        vec![true; (cols * rows) as usize],
        vec![ResourceNode {
            x: 360.0,
            y: 20.0,
            z: 360.0,
            yield_value: 2.0,
        }],
    );
    let catalog = build_catalog(false);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), Arc::clone(&catalog));
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 240.0, 240.0)]);

    let mut req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(880.0, 880.0),
        PowerLayoutSpec {
            solar_definition: Some("armsolar".into()),
            wind_definition: Some("armwin".into()),
            wind: WindExpectationSpec::ExpectedRange { min: 0.0, max: 2.0 },
            count: 2,
            min_wind_average: 8.0,
        },
    );
    req.mex_definition = Some("armmex".into());
    req.target_metal_node = Some(Point2::new(360.0, 360.0));
    req.light_turret_definition = Some("armllt".into());

    let report = planner.plan(&snapshot, &req).expect("plan");
    assert!(
        report.has_legal_layout,
        "expected legal layout, got summary={:?}, rejections={:?}",
        report.summary, report.rejections
    );
    assert_eq!(report.wind_policy.mode, PowerPolicyMode::FirmSolarFloor);
    assert!(!report.wind_policy.wind_allowed);
    assert_eq!(
        report.wind_policy.planned_units,
        vec!["armsolar".to_string(), "armsolar".to_string()]
    );
    assert!((report.wind_policy.firm_energy_per_sec - 40.0).abs() < 1e-3);

    assert_eq!(report.alternatives.len(), 2);
    let single = &report.alternatives[0];
    assert_eq!(single.kind, LayoutAlternativeKind::ClusteredSingleDefense);
    assert_eq!(single.steps.len(), 4);
    assert!(single.resources.steady_metal_income_per_sec > 0.0);
    assert!(single.resources.streaming_metal_per_sec > 0.0);
    assert!(single.resources.total_travel_seconds >= 0.0);
    assert!(single.steps.iter().all(|s| s.egress_allowed));

    let dual = &report.alternatives[1];
    assert_eq!(dual.kind, LayoutAlternativeKind::ClusteredDualDefense);
    assert_eq!(dual.steps.len(), 5);
    assert!(dual.resources.total_metal_cost > single.resources.total_metal_cost);
    let d1 = dual.steps[3].position;
    let d2 = dual.steps[4].position;
    assert!(d1.distance(d2) >= 96.0);
    assert_builder_route(dual, Point2::new(240.0, 240.0));
}

#[test]
fn strong_wind_allows_wind_with_solar_floor_and_honors_explosion_spacing() {
    let cols = 64;
    let rows = 64;
    let map = compile_grid_map(
        cols,
        rows,
        vec![20.0; (cols * rows) as usize],
        vec![true; (cols * rows) as usize],
        vec![ResourceNode {
            x: 360.0,
            y: 20.0,
            z: 360.0,
            yield_value: 2.0,
        }],
    );
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let wind_path = std::env::temp_dir().join(format!("ach_1302_wind_{unique}.json"));
    let mut lookup = vec![serde_json::json!({"min": 10.0, "max": 25.0, "expected": 17.5})];
    for _ in 1..450 {
        lookup.push(serde_json::json!({"min": 0.0, "max": 25.0, "expected": 12.5}));
    }
    let wind_json = serde_json::json!({
        "schema_version": 1,
        "disable_mean_below": 5.0,
        "source_wind_cap": 25.0,
        "average_lookup": lookup,
    });
    std::fs::write(&wind_path, wind_json.to_string()).expect("write wind json");

    let catalog = build_catalog(false);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), Arc::clone(&catalog));
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 240.0, 240.0)]);

    let mut req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(880.0, 880.0),
        PowerLayoutSpec {
            solar_definition: Some("armsolar".into()),
            wind_definition: Some("armwin".into()),
            wind: WindExpectationSpec::MapJson {
                path: wind_path.clone(),
                min: 10.0,
                max: 25.0,
            },
            count: 3,
            min_wind_average: 8.0,
        },
    );
    req.mex_definition = Some("armmex".into());
    req.target_metal_node = Some(Point2::new(360.0, 360.0));
    req.light_turret_definition = Some("armllt".into());

    let report = planner.plan(&snapshot, &req).expect("plan");
    let _ = std::fs::remove_file(&wind_path);

    assert!(report.has_legal_layout);
    assert_eq!(report.wind_policy.mode, PowerPolicyMode::WindWithSolarFloor);
    assert!(report.wind_policy.wind_allowed);
    assert_eq!(
        report.wind_policy.planned_units,
        vec![
            "armsolar".to_string(),
            "armwin".to_string(),
            "armwin".to_string()
        ]
    );
    assert!(report.wind_policy.firm_energy_per_sec >= 20.0);
    assert!(
        report.wind_policy.expected_wind_energy_max > report.wind_policy.expected_wind_energy_min
    );

    let single = &report.alternatives[0];
    assert!(
        !single.spacing.chain_explosion_risk,
        "wind turbines should avoid blast-radius chain risk when open ground exists: {:?}",
        single.spacing
    );
}

#[test]
fn elevated_choke_qualifies_primary_battery_with_honest_cannon_ballistics() {
    let cols = 64;
    let rows = 64;
    let mut heights = vec![20.0; (cols * rows) as usize];
    // Elevated ridge shelf near (560, 560) looking down onto choke (640, 640).
    for r in 30..38 {
        for c in 30..38 {
            heights[(r * cols + c) as usize] = 85.0;
        }
    }
    let map = compile_grid_map(
        cols,
        rows,
        heights,
        vec![true; (cols * rows) as usize],
        vec![ResourceNode {
            x: 320.0,
            y: 20.0,
            z: 320.0,
            yield_value: 2.0,
        }],
    );
    let catalog = build_catalog(true);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), catalog);
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 240.0, 240.0)]);

    let mut req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(900.0, 900.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    req.mex_definition = Some("armmex".into());
    req.target_metal_node = Some(Point2::new(320.0, 320.0));
    req.light_turret_definition = Some("armllt".into());
    req.primary_battery_definition = Some("armhlt".into());
    req.choke_focus = Some(Point2::new(660.0, 660.0));

    let report = planner.plan(&snapshot, &req).expect("plan");
    let battery = report
        .alternatives
        .iter()
        .find(|a| a.kind == LayoutAlternativeKind::ChokePrimaryBattery)
        .unwrap_or_else(|| {
            panic!(
                "choke primary battery alternative missing: summary={:?}, alts={:?}, rejections={:?}",
                report.summary,
                report.alternatives.iter().map(|a| a.kind).collect::<Vec<_>>(),
                report.rejections
            )
        });
    let cov = &battery.weapon_coverage[0];
    assert_eq!(cov.weapon_type, "Cannon");
    assert_eq!(
        cov.ballistic_certification,
        BallisticCertification::GravityArcUnqualified
    );
    assert!(cov.height_delta > 0.0);
    assert!(cov.height_adjusted_reach > cov.nominal_range);
}

#[test]
fn inaccessible_plateau_returns_honest_no_layout_rejection() {
    let cols = 64;
    let rows = 64;
    let mut heights = vec![20.0; (cols * rows) as usize];
    let mut passable = vec![true; (cols * rows) as usize];
    // Surrounded plateau centered at (640, 640) surrounded by an impassable cliff ring.
    for r in 30..50 {
        for c in 30..50 {
            let idx = (r * cols + c) as usize;
            heights[idx] = 120.0;
            if r == 30 || r == 49 || c == 30 || c == 49 {
                passable[idx] = false;
            }
        }
    }
    let map = compile_grid_map(
        cols,
        rows,
        heights,
        passable,
        vec![ResourceNode {
            x: 640.0,
            y: 120.0,
            z: 640.0,
            yield_value: 2.5,
        }],
    );
    let catalog = build_catalog(false);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), Arc::clone(&catalog));
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 200.0, 200.0)]);

    let mut req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(900.0, 900.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    req.mex_definition = Some("armmex".into());
    req.target_metal_node = Some(Point2::new(640.0, 640.0));
    req.light_turret_definition = Some("armllt".into());

    let report = planner.plan(&snapshot, &req).expect("plan");
    assert!(!report.has_legal_layout);
    assert!(report.alternatives.is_empty());
    assert!(
        report
            .rejections
            .iter()
            .all(|r| r.reason == RejectionReason::InaccessibleByBuilder)
    );
}

#[test]
fn exposed_node_outside_passable_support_refuses_silently_substituting_illegal_sites() {
    let cols = 64;
    let rows = 64;
    let mut passable = vec![true; (cols * rows) as usize];
    // Carve an isolated tiny impassable moat around the corner node except a 1-cell neck
    // right at map corner (1000, 1000), leaving no legal turret coverage pocket.
    for r in 52..64 {
        for c in 52..64 {
            if !(r == 62 && c == 62) {
                passable[(r * cols + c) as usize] = false;
            }
        }
    }
    let map = compile_grid_map(
        cols,
        rows,
        vec![20.0; (cols * rows) as usize],
        passable,
        vec![ResourceNode {
            x: 992.0,
            y: 20.0,
            z: 992.0,
            yield_value: 2.0,
        }],
    );
    let catalog = build_catalog(false);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), Arc::clone(&catalog));
    let snapshot = base_snapshot(map.width, map.depth, vec![builder_unit(1, 200.0, 200.0)]);

    let mut req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(1010.0, 1010.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    req.mex_definition = Some("armmex".into());
    req.target_metal_node = Some(Point2::new(992.0, 992.0));
    req.light_turret_definition = Some("armllt".into());

    let report = planner.plan(&snapshot, &req).expect("plan");
    assert!(!report.has_legal_layout);
    assert!(report.alternatives.is_empty());
    assert!(!report.rejections.is_empty());
}

#[test]
fn constrained_base_with_factory_egress_never_seals_factory_exit_corridor() {
    let cols = 64;
    let rows = 64;
    let map = compile_grid_map(
        cols,
        rows,
        vec![20.0; (cols * rows) as usize],
        vec![true; (cols * rows) as usize],
        vec![ResourceNode {
            x: 320.0,
            y: 20.0,
            z: 240.0,
            yield_value: 2.0,
        }],
    );
    let catalog = build_catalog(false);
    let planner = OutpostLayoutPlanner::new(Arc::clone(&map), Arc::clone(&catalog));

    let mut snapshot = base_snapshot(
        map.width,
        map.depth,
        vec![
            builder_unit(1, 220.0, 200.0),
            OwnUnit {
                id: UnitId(2),
                definition: "armlab".into(),
                position: Point2::new(320.0, 320.0),
                health: 2600.0,
                max_health: 2600.0,
                active: true,
                role: UnitRole::Factory,
                range: 0.0,
                speed: 0.0,
            },
        ],
    );
    snapshot.own_kinematics.insert(
        UnitId(2),
        OwnKinematics {
            heading: BuildFacing::South.heading(),
            realized_velocity: None,
        },
    );

    // Put a spot directly inside the factory exit apron on the south edge (320, 408) -> must reject!
    let mut blocked_req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(880.0, 880.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    // Test egress refusal when target node lies squarely inside factory south exit apron.
    let apron_map = compile_grid_map(
        cols,
        rows,
        vec![20.0; (cols * rows) as usize],
        vec![true; (cols * rows) as usize],
        vec![ResourceNode {
            x: 320.0,
            y: 20.0,
            z: 408.0,
            yield_value: 2.0,
        }],
    );
    let apron_planner = OutpostLayoutPlanner::new(Arc::clone(&apron_map), catalog);
    blocked_req.mex_definition = Some("armmex".into());
    blocked_req.target_metal_node = Some(Point2::new(320.0, 408.0));
    blocked_req.light_turret_definition = Some("armllt".into());

    let blocked_report = apron_planner.plan(&snapshot, &blocked_req).expect("plan");
    assert!(!blocked_report.has_legal_layout);
    assert!(
        blocked_report
            .rejections
            .iter()
            .all(|r| r.reason == RejectionReason::FactoryEgressBlocked),
        "expected FactoryEgressBlocked rejections, got {:?}",
        blocked_report.rejections
    );

    // When target node sits cleanly behind/north of the factory (320, 200), layout succeeds
    // and every planned step passes factory egress checks.
    let mut valid_req = OutpostLayoutRequest::new(
        UnitId(1),
        Point2::new(880.0, 880.0),
        PowerLayoutSpec::with_solar("armsolar", 2),
    );
    valid_req.mex_definition = Some("armmex".into());
    valid_req.target_metal_node = Some(Point2::new(320.0, 200.0));
    valid_req.light_turret_definition = Some("armllt".into());

    let ok_report = planner.plan(&snapshot, &valid_req).expect("plan");
    assert!(ok_report.has_legal_layout);
    for alt in &ok_report.alternatives {
        assert!(alt.steps.iter().all(|s| s.egress_allowed));
    }
}
