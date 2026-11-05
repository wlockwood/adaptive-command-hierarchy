//! Pure host dispatch checks; never construct or step a World. Native readiness reader is compile-checked only.
use super::*;
use ach_core::{armed_refuge::ArmedDefinitionTable,team::refuge_intake::RefugeIntake,*};

fn fixture() -> (MiniBarStrategy,ActorSnapshot,RefugeIntake) {
    let cfg=serde_json::from_value(serde_json::json!({"mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted"})).unwrap();
    let mut bot=HierarchyBot::new(cfg).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();
    let mut s=ActorSnapshot::empty(0,Tick(7),Point2::new(1024.,1024.));
    s.profiles.insert("walker".into(),UnitProfile {name:"walker".into(),health:100.,cost:ResourceAmount::new(10.,100.),
        build_time:1.,build_power:0.,speed:40.,range:100.,damage:10.,role:UnitRole::Combat,build_options:vec![],
        combat:CombatProfile {radius:8.,..Default::default()}});
    for id in [1,2] {s.units.push(OwnUnit {id:UnitId(id),definition:"walker".into(),position:Point2::new(250.,200.+id as f32*40.),
        health:100.,max_health:100.,active:true,role:UnitRole::Combat,range:100.,speed:40.});}
    let table=ArmedDefinitionTable {catalog_sha256:"a".repeat(64),definitions:Default::default()};
    let intake=RefugeIntake::from_adapter(&s,&table,&[],&[],24.,30,256).unwrap();
    (MiniBarStrategy::new(bot),s,intake)
}

#[test]
fn actual_update_dispatch_consumes_the_supplied_current_intake_once_without_world() {
    let (mut host,s,intake)=fixture();host.supply_snapshot(s);
    host.refuge_intake=Some(intake);let supplied=host.snapshot.take().unwrap();
    host.step_bot(&supplied,&Default::default()).unwrap();
    assert!(host.refuge_intake.is_none());let evaluation=host.bot.refuge_evaluation().unwrap();
    assert_eq!(evaluation.request.observed_at,Tick(7));assert!(evaluation.assessment.recommended.is_none());
    assert!(host.bot.refuge_parent_proposal().is_none(),"no useful support is a truthful consumed result");
}

#[test]
fn new_snapshot_drops_stale_pending_intake_and_default_dispatch_keeps_command_report_parity() {
    let (mut host,mut s,intake)=fixture();host.supply_snapshot(s.clone());host.refuge_intake=Some(intake);
    s.tick=Tick(8);host.supply_snapshot(s.clone());assert!(host.refuge_intake.is_none());
    let supplied=host.snapshot.take().unwrap();let actual=host.step_bot(&supplied,&Default::default()).unwrap();
    assert!(host.bot.refuge_evaluation().is_none());
    let (mut control,_,_)=fixture();control.supply_snapshot(s);let supplied=control.snapshot.take().unwrap();
    let expected=control.step_bot(&supplied,&Default::default()).unwrap();
    assert_eq!(serde_json::to_vec(&actual.commands).unwrap(),serde_json::to_vec(&expected.commands).unwrap());
    assert_eq!(serde_json::to_vec(&actual.decision).unwrap(),serde_json::to_vec(&expected.decision).unwrap());
}
