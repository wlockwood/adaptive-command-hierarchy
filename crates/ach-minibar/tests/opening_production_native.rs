//! Source-unit qualification, not an opening training episode.
use std::sync::Arc;
use minibar::{BuildFacing,Vec2,World,WorldCatalog,WorldConfig,WorldEvent};

#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn completed_source_llt_fires_at_a_legally_visible_enemy_factory() {
    ach_minibar::opening::register_native_call("B","source-llt-construction-and-legal-firing",1020,"source commander builds LLT; after completion an explicit static enemy target is spawned in LOS/range; actual launch and damage required").unwrap();
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/inputs");
    let catalog=Arc::new(WorldCatalog::new(minibar::catalog::load_catalog(&root.join("catalog.json")).unwrap().units.into_values().collect()).unwrap());
    let (map,_)=minibar::MapSource::from_json(&std::fs::read_to_string(root.join("flat-map.json")).unwrap(),minibar::map::HelloMapOptions::default()).unwrap();
    let mut w=World::new(Arc::new(minibar::CompiledMap::compile(map).unwrap()),catalog,WorldConfig::default()).unwrap();
    w.teams[0].base_storage=minibar::economy::Resources::new(500.0,500.0);
    let builder=w.spawn_active(0,w.catalog.id("armcom").unwrap(),Vec2::new(640.0,768.0),BuildFacing::East).unwrap();
    w.enqueue_action(minibar::QueuedAction {side:0,sequence:1,apply_at_tick:0,action:minibar::StrategyAction::Build {builder,definition:"armllt".into(),position:Vec2::new(1008.0,960.0),facing:BuildFacing::East,mode:minibar::OrderMode::Replace}});
    let mut tower=None;
    for _ in 0..900 {w.step();if let Some(entity)=w.events.iter().find_map(|e|match e {WorldEvent::EntityActivated {entity}=>Some(*entity),_=>None}) {tower=Some(entity);break;}}
    let tower=tower.expect("source LLT must complete and activate");
    assert_eq!(w.catalog.get(w.entities.get(tower).unwrap().definition).unwrap().name,"armllt");
    let target=w.spawn_active(1,w.catalog.id("armlab").unwrap(),Vec2::new(1328.0,960.0),BuildFacing::West).unwrap();
    w.enable_combat(1104,"commanderbot",16.0).unwrap();
    let mut damaged=false;
    for _ in 0..120 {w.step();damaged|=w.events.iter().any(|e|matches!(e,WorldEvent::CombatDamage {entity,amount,..} if *entity==target&&*amount>0.0));}
    assert!(w.weapon_shot_sequences(tower).unwrap().iter().sum::<u64>()>0,"completed LLT must actually launch");
    assert!(damaged,"native damage to the visible factory must be observed");
}
