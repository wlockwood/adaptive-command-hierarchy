//! One combined synthetic protocol episode; not a BAR balance or opening claim.
//! This file prepares a preregistered test. Only the root executes native steps.
use ach_minibar::fixtures;
use minibar::economy::Resources;
use minibar::model::{CorpseDef, ReclaimDef};
use minibar::strategy::{CancelTarget, QueuedAction, ReclaimTarget};
use minibar::{
    BuildFacing, ObservationPolicy, OrderMode, StrategyAction, Vec2, World, WorldCatalog,
    WorldConfig, WorldEvent,
};
use std::sync::Arc;

fn command(world: &mut World, sequence: &mut u64, action: StrategyAction) {
    world.enqueue_action(QueuedAction {
        side: 0,
        sequence: *sequence,
        apply_at_tick: world.tick,
        action,
    });
    *sequence += 1;
}
fn step(world: &mut World) {
    assert!(
        world.tick < 900,
        "registered utility horizon exhausted: tick={} projects={:?}",
        world.tick,
        world
            .construction
            .projects()
            .map(|p| (p.id, p.progress))
            .collect::<Vec<_>>()
    );
    world.step();
    assert!(
        world.action_decisions.iter().all(|d| d.result.is_ok()),
        "native action rejection: {:?}",
        world.action_decisions
    );
}

#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn one_registered_synthetic_world_repairs_reclaims_and_accelerates_owned_construction() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../runs/ach-1123/qualification-manifest.json");
    ach_minibar::opening::register_manifest_call(
        &manifest,
        "A",
        "synthetic-builder-utility-protocol",
        900,
        false,
    )
    .unwrap();
    let mut builder = fixtures::synthetic_unit("synthetic-utility-builder", 0.0);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.can_assist = true;
    builder.strategic.build_speed = 30.0;
    builder.strategic.build_distance = 100.0;
    builder.strategic.sight_distance = Some(0.0);
    builder.strategic.radar_radius = Some(0.0);
    builder.strategic.build_options = vec!["synthetic-utility-structure".into()];
    let mut target = fixtures::synthetic_unit("synthetic-repair-target", 0.0);
    target.weapons.clear();
    target.strategic.build_time = 60.0;
    target.strategic.corpse = Some(CorpseDef {
        name: "synthetic-utility-wreck".into(),
        reclaim: ReclaimDef {
            reclaimable: true,
            reclaim_time: 60.0,
            metal: 180.0,
            energy: 90.0,
        },
        ..Default::default()
    });
    let mut structure = fixtures::synthetic_unit("synthetic-utility-structure", 0.0);
    structure.weapons.clear();
    structure.movement.max_speed = 0.0;
    structure.strategic.is_building = true;
    structure.strategic.is_mobile = false;
    structure.strategic.footprint = [2, 2];
    structure.strategic.can_be_assisted = true;
    structure.strategic.build_time = 300.0;
    structure.metal_cost = 90.0;
    structure.energy_cost = 45.0;
    let catalog = Arc::new(WorldCatalog::new(vec![builder, target, structure]).unwrap());
    let mut world = World::new(
        fixtures::flat_map(1024.0, 512.0),
        catalog,
        WorldConfig {
            starting_resources: Resources::ZERO,
            base_income: Resources::ZERO,
            repair_cost_factor: Resources::ZERO,
            observation_policy: ObservationPolicy::Filtered {
                line_of_sight_range: 0.0,
                radar_range: 0.0,
                radar_position_resolution: 0.0,
                remember_last_seen: false,
            },
            ..Default::default()
        },
    )
    .unwrap();
    let builder_def = world.catalog.id("synthetic-utility-builder").unwrap();
    let primary = world
        .spawn_active(0, builder_def, Vec2::new(96.0, 128.0), BuildFacing::East)
        .unwrap();
    let helper = world
        .spawn_active(0, builder_def, Vec2::new(96.0, 160.0), BuildFacing::East)
        .unwrap();
    let target = world
        .spawn_active(
            0,
            world.catalog.id("synthetic-repair-target").unwrap(),
            Vec2::new(128.0, 128.0),
            BuildFacing::East,
        )
        .unwrap();
    world.entities.get_mut(target).unwrap().health = 100.0;
    let mut sequence = 1;
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Repair {
            entities: vec![primary],
            target,
            mode: OrderMode::Replace,
        },
    );
    while world.entities.get(target).unwrap().health < 200.0 - 1e-8 {
        step(&mut world);
    }
    assert_eq!(world.teams[0].economy.metal.stats.spent, 0.0);
    assert_eq!(world.teams[0].economy.energy.stats.spent, 0.0);
    assert_eq!(world.teams[0].economy.metal.stored, 0.0);
    assert_eq!(world.teams[0].economy.energy.stored, 0.0);
    assert!((world.teams[0].metrics.health_repaired - 100.0).abs() < 1e-7);
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Cancel {
            target: CancelTarget::Orders { entity: primary },
        },
    );
    assert!(world.destroy_entity(target));
    let observation = world.observation(0).unwrap();
    let feature = observation
        .entities
        .iter()
        .find(|e| e.reclaim_resources.is_some())
        .expect("featureVisibility3 legally discloses exact reclaim metadata");
    let wreck = feature.id;
    assert_eq!(feature.reclaim_resources, Some(Resources::new(180.0, 90.0)));
    assert_eq!(feature.reclaim_time, Some(60.0));
    assert!(
        observation
            .entities
            .iter()
            .filter(|e| e.id != wreck)
            .all(|e| e.reclaim_resources.is_none() && e.reclaim_time.is_none())
    );
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Reclaim {
            entities: vec![primary],
            target: ReclaimTarget::Entity { entity: wreck },
            mode: OrderMode::Replace,
        },
    );
    let mut reclaimed = false;
    while world.entities.get(wreck).is_some() {
        step(&mut world);
        reclaimed |= world
            .events
            .iter()
            .any(|e| matches!(e,WorldEvent::Reclaimed{entity,side:0} if *entity==wreck));
    }
    assert!(reclaimed);
    assert_eq!(world.teams[0].economy.metal.stored, 180.0);
    assert_eq!(world.teams[0].economy.energy.stored, 90.0);
    assert!(
        world
            .observation(0)
            .unwrap()
            .entities
            .iter()
            .all(|e| e.id != wreck)
    );
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Cancel {
            target: CancelTarget::Orders { entity: primary },
        },
    );
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Build {
            builder: primary,
            definition: "synthetic-utility-structure".into(),
            position: Vec2::new(176.0, 128.0),
            facing: BuildFacing::East,
            mode: OrderMode::Replace,
        },
    );
    step(&mut world);
    let (project, frame) = world
        .events
        .iter()
        .find_map(|e| match e {
            WorldEvent::ProjectPlaced { project_id, entity } => Some((*project_id, *entity)),
            _ => None,
        })
        .expect("owned placed build frame");
    let before = world.construction.get(project).unwrap().progress;
    for _ in 0..30 {
        step(&mut world);
    }
    let solo = world.construction.get(project).unwrap().progress - before;
    assert!(
        (solo - 0.1).abs() < 1e-5,
        "synthetic declared solo rate: {solo}"
    );
    command(
        &mut world,
        &mut sequence,
        StrategyAction::Assist {
            entities: vec![helper],
            target: frame,
            mode: OrderMode::Replace,
        },
    );
    let before = world.construction.get(project).unwrap().progress;
    for _ in 0..30 {
        step(&mut world);
    }
    let assisted = world.construction.get(project).unwrap().progress - before;
    assert!(
        (assisted - 2.0 * solo).abs() < 1e-5,
        "two actual builders must double work: solo={solo}, assisted={assisted}"
    );
    while !world.entities.get(frame).is_some_and(|u| u.is_active()) {
        step(&mut world);
    }
    assert!((world.teams[0].economy.metal.stats.spent - 90.0).abs() < 1e-6);
    assert!((world.teams[0].economy.energy.stats.spent - 45.0).abs() < 1e-6);
    assert!((world.teams[0].economy.metal.stored - 90.0).abs() < 1e-6);
    assert!((world.teams[0].economy.energy.stored - 45.0).abs() < 1e-6);
    assert_eq!(world.teams[0].metrics.metal_reclaimed, 180.0);
    assert_eq!(world.teams[0].metrics.energy_reclaimed, 90.0);
}
