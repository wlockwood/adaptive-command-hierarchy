//! Finite native protocol qualification. Every executed test registers a call.
use ach_minibar::fixtures;
use minibar::strategy::{CancelTarget, QueuedAction};
use minibar::{BuildFacing, EntityId, OrderMode, StrategyAction, Vec2, World, WorldCatalog, WorldConfig, WorldEvent};
use std::sync::{Arc, Mutex};

static RECEIPT: Mutex<()> = Mutex::new(());
fn register(case: &str, ticks: u64) {
    let _guard = RECEIPT.lock().unwrap();
    ach_minibar::opening::register_native_call("A",case,ticks,"preregistered assertions in opening_native.rs").unwrap();
}
#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn mirrored_source_builds_use_the_same_snapped_site_for_reach_and_placement() {
    use ach_minibar::opening::{OpeningConfig,run_opening};
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/scenarios/construction-smoke.json");
    let mut config:OpeningConfig=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    register("source-mirrored-solar-snapping-regression",config.max_ticks);
    let result=run_opening(&config).unwrap();
    for side in result.sides {
        assert_eq!(side.jobs.len(),2);
        for job in side.jobs {assert_eq!(job.state,ach_core::opening::ConstructionState::Completed,"side {} failed {}",side.side,job.definition);assert!(job.activated&&job.productive);}
        assert!(side.economy.energy_generated>1800.0);
    }
}
fn world() -> (World, EntityId) {
    let mut builder = fixtures::synthetic_unit("builder", 0.0);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.build_options = vec!["solar".into()];
    builder.strategic.build_speed = 30.0;
    builder.strategic.build_distance = 100.0;
    builder.strategic.metal_make = 2.0;
    builder.strategic.energy_make = 30.0;
    let mut solar = fixtures::synthetic_unit("solar", 0.0);
    solar.weapons.clear();
    solar.movement.max_speed = 0.0;
    solar.strategic.is_building = true;
    solar.strategic.is_mobile = false;
    solar.strategic.footprint = [2, 2];
    solar.strategic.energy_upkeep = -20.0;
    let catalog = Arc::new(WorldCatalog::new(vec![builder,solar]).unwrap());
    let mut world = World::new(fixtures::flat_map(1024.0,512.0),catalog,WorldConfig::default()).unwrap();
    let builder = world.spawn_active(0,world.catalog.id("builder").unwrap(),Vec2::new(96.0,256.0),BuildFacing::East).unwrap();
    (world,builder)
}
fn command(world: &mut World, side: u8, sequence: u64, action: StrategyAction) {
    world.enqueue_action(QueuedAction {side,sequence,apply_at_tick:world.tick,action});
}
#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn executed_build_has_correlated_project_and_unplaced_cancel_is_owned() {
    register("build-execution-and-unplaced-owned-cancel", 4);
    let (mut w,builder) = world();
    command(&mut w,0,1,StrategyAction::Build {builder,definition:"solar".into(),position:Vec2::new(864.0,256.0),facing:BuildFacing::East,mode:OrderMode::Replace});
    w.step();
    let project = w.events.iter().find_map(|event| match event { WorldEvent::BuildExecuted {side:0,sequence:1,builder:who,project_id} if *who==builder => *project_id, _=>None }).expect("result-bearing project receipt");
    assert!(w.project_entity(project).is_none());
    command(&mut w,1,1,StrategyAction::Cancel {target:CancelTarget::ProjectId {project_id:project}});
    w.step();
    assert_eq!(minibar::strategy::ActionWorld::project_owner(&w,project),Some(0),"enemy cannot cancel owned unplaced project");
    command(&mut w,0,2,StrategyAction::Cancel {target:CancelTarget::ProjectId {project_id:project}});
    w.step();
    assert!(w.construction.get(project).is_none());
    assert!(w.events.iter().any(|event| matches!(event,WorldEvent::ProjectCanceled {project_id,side:0,spent_metal,spent_energy} if *project_id==project && *spent_metal==0.0 && *spent_energy==0.0)));
}
#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn generation_evidence_is_opt_in_and_matches_actual_gather() {
    register("per-asset-generation-reconciles", 31);
    let (mut w,builder) = world();
    w.step();
    assert!(!w.events.iter().any(|e| matches!(e,WorldEvent::ResourceGenerated {..})));
    w.set_generation_evidence_enabled(true);
    let before = w.teams[0].economy.metal.stats.generated;
    let mut metal = 0.0;
    let mut energy = 0.0;
    for _ in 0..30 { w.step(); for event in &w.events { if let WorldEvent::ResourceGenerated {entity,side:0,metal:m,energy:e}=event {assert_eq!(*entity,builder);metal+=m;energy+=e;} } }
    assert!((metal-2.0).abs()<1e-5);
    assert!((energy-30.0).abs()<1e-4);
    assert!((w.teams[0].economy.metal.stats.generated-before-metal).abs()<1e-8);
}
#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn orphan_frame_cancel_keeps_sunk_spend_and_frame_loss_has_final_receipt() {
    register("orphan-cancel-and-same-tick-final-loss", 6);
    let (mut w,builder)=world();
    command(&mut w,0,1,StrategyAction::Build {builder,definition:"solar".into(),position:Vec2::new(176.0,256.0),facing:BuildFacing::East,mode:OrderMode::Replace});
    w.step();
    let (project,frame)=w.events.iter().find_map(|e|match e {WorldEvent::ProjectPlaced {project_id,entity}=>Some((*project_id,*entity)),_=>None}).unwrap();
    let native=w.construction.get(project).unwrap();let expected=native.spec.cost.scaled(native.progress);
    assert!(expected.metal>0.0);
    w.destroy_entity(builder);
    assert_eq!(minibar::strategy::ActionWorld::project_owner(&w,project),Some(0));
    command(&mut w,0,2,StrategyAction::Cancel {target:CancelTarget::ProjectId {project_id:project}});
    w.step();
    assert!(w.entities.get(frame).is_none());
    assert!(w.events.iter().any(|e|matches!(e,WorldEvent::ProjectCanceled {project_id,spent_metal,spent_energy,..} if *project_id==project&&(*spent_metal-expected.metal).abs()<1e-9&&(*spent_energy-expected.energy).abs()<1e-9)));
    // A second independent project in this same episode verifies final native
    // progress is carried before destruction removes the construction record.
    let replacement=w.spawn_active(0,w.catalog.id("builder").unwrap(),Vec2::new(96.0,256.0),BuildFacing::East).unwrap();
    command(&mut w,0,3,StrategyAction::Build {builder:replacement,definition:"solar".into(),position:Vec2::new(176.0,256.0),facing:BuildFacing::East,mode:OrderMode::Replace});
    w.step();
    let (project,frame)=w.events.iter().find_map(|e|match e {WorldEvent::ProjectPlaced {project_id,entity}=>Some((*project_id,*entity)),_=>None}).unwrap();
    let native=w.construction.get(project).unwrap();let expected=native.spec.cost.scaled(native.progress);
    w.destroy_entity(frame);
    assert!(w.construction.get(project).is_none());
    assert!(w.events.iter().any(|e|matches!(e,WorldEvent::ProjectLost {project_id,spent_metal,spent_energy,..} if *project_id==project&&(*spent_metal-expected.metal).abs()<1e-9&&(*spent_energy-expected.energy).abs()<1e-9)));
}
#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn unreachable_builder_cannot_cross_a_forbidden_movement_mask() {
    register("unreachable-builder-route-does-not-travel-directly", 600);
    let (mut w,builder)=world();
    let value=serde_json::json!({"map_name":"blocked builder route","map_size":[1024,512],"terrain":{"heights":[[0,0],[0,0]],"movement_classes":{"BOT":[[true,false],[true,false]]}},"metal_spots":[],"geothermal_spots":[]});
    w.map=Arc::new(minibar::CompiledMap::compile(minibar::MapSource::from_hello_json(&value.to_string(),minibar::map::HelloMapOptions::default()).unwrap()).unwrap());
    command(&mut w,0,1,StrategyAction::Build {builder,definition:"solar".into(),position:Vec2::new(864.0,256.0),facing:BuildFacing::East,mode:OrderMode::Replace});
    let mut placed=false;
    for _ in 0..600 {w.step();placed|=w.events.iter().any(|e|matches!(e,WorldEvent::ProjectPlaced {..}));}
    assert!(w.entities.get(builder).unwrap().position.x<512.0);
    assert!(!placed,"a builder may not cross the mask to construct on unreachable ground");
}
