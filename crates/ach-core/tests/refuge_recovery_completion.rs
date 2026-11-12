//! Source-only public runtime regression using actual captured own rows.
//! Admission/transport feedback is explicitly synthetic; no World is built.
use ach_core::*;
use ach_core::armed_refuge::*;
use serde_json::{Value,json};
use std::collections::BTreeMap;
fn snapshot(trace:&Value,row:&Value)->ActorSnapshot{
 let mut s:ActorSnapshot=serde_json::from_value(trace["snapshot_template"].clone()).unwrap();s.tick=Tick(row["tick"].as_u64().unwrap());s.contacts.clear();
 for u in &mut s.units{let r=row["own"].as_array().unwrap().iter().find(|r|r["id"]==u.id.0).unwrap();u.position=serde_json::from_value(r["position"].clone()).unwrap();u.health=r["health"].as_f64().unwrap()as f32;u.active=r["active"].as_bool().unwrap();}
 s.own_kinematics=serde_json::from_value(row["actor_kinematics"].clone()).unwrap();s.own_ground_motion=serde_json::from_value(row["actor_ground_motion"].clone()).unwrap();s.own_ground_updates=serde_json::from_value(row["actor_ground_updates"].clone()).unwrap();s.own_static_occupancy=serde_json::from_value(row["actor_static_occupancy"].clone()).unwrap();s.own_route_grid=serde_json::from_value(row["actor_route_grid"].clone()).unwrap();s.validate().unwrap();s
}
fn intake(s:&ActorSnapshot,row:&Value)->ach_core::team::refuge_intake::RefugeIntake{
 let table=ArmedDefinitionTable{catalog_sha256:"a".repeat(64),definitions:BTreeMap::from([("armhlt".into(),vec![DefinitionWeapon{index:0,range:620.}])])};
 let readiness=row["readiness"].as_array().unwrap().iter().filter(|f|f["unit"]==4294967309u64).map(|f|ReadinessFact{unit:UnitId(f["unit"].as_u64().unwrap()),definition:"armhlt".into(),weapon:0,observed_at:s.tick,expires:Tick(f["expires"].as_u64().unwrap()),ready:f["ready"].as_bool().unwrap()}).collect::<Vec<_>>();
 let cohort=s.units.iter().filter(|u|u.role==UnitRole::Combat).map(|u|u.id).collect::<Vec<_>>();
 ach_core::team::refuge_intake::RefugeIntake::from_owned_support_settled(s,&table,&cohort,&readiness,96.,30,256).unwrap()
}
#[test]
fn completed_actual_escape392_hands_off_original_pending_goal_to_final_scheduler393(){
 let trace:Value=serde_json::from_str(include_str!("fixtures/refuge-recovery-completion-v7.json")).unwrap();let mut bot=HierarchyBot::new(serde_json::from_value(trace["config"].clone()).unwrap()).unwrap();bot.enable_refuge_settlement_destinations(Default::default(),true).unwrap();let id=UnitId(4294967301);let mut feedback=AdapterFeedback::default();let mut key=None;let mut completed=false;let mut actual_waypoint=None;
 for row in trace["frames"].as_array().unwrap(){
  let s=snapshot(&trace,row);let step=bot.step_with_refuge(&s,&feedback,&intake(&s,row)).unwrap();
  let o=step.decision.mission.as_ref().unwrap();if !matches!(o.success,SuccessCondition::SettleFormation{..}){feedback=AdapterFeedback{commands:step.commands.iter().map(|p|CommandResult{proposal:p.id,accepted:true,reason:None}).collect(),..Default::default()};continue;}
  if key.is_none(){key=Some(o.key());let SuccessCondition::SettleFormation{stations,..}=&o.success else{unreachable!()};assert_eq!(serde_json::to_value(stations).unwrap(),trace["order"]["success"]["stations"],"same original named station geometry");eprintln!("SOURCE_REAL_GOAL_ACCEPTED tick{}",s.tick.0);}
  assert_eq!(o.key(),key.unwrap(),"no new mission revision/rearm");
  let report=bot.refuge_escape_reports().into_iter().find(|r|r.unit==id);if s.tick.0>=318 {let r=serde_json::to_value(report.as_ref().unwrap()).unwrap();if s.tick.0>=390{eprintln!("RUNTIME tick{} phase={} reason={} FINAL={}",s.tick.0,r["phase"],r["reason"],serde_json::to_string(&step.commands.iter().filter(|p|p.command.unit()==id).collect::<Vec<_>>()).unwrap());}
   if s.tick==Tick(392){assert_eq!(r["phase"],"completed");assert_eq!(r["pulses"],1);assert_eq!(r["started"],344);assert!(step.decision.closures.iter().all(|x|x.mission!=o.key()||x.status!=MissionStatus::Completed),"escape is not original station completion");completed=true;}
   if s.tick==Tick(393){assert!(completed);assert_eq!(r["phase"],"completed","terminal completion must survive next ordinary controller frame");assert!(step.decision.closures.iter().all(|x|x.mission!=o.key()||x.status!=MissionStatus::Completed));actual_waypoint=step.commands.iter().find(|p|p.command.unit()==id&&matches!(p.command,CoreCommand::CombatIntent{destination:Some(_),..})).cloned();assert!(actual_waypoint.is_some(),"ordinary waypoint must be FINAL-issued through hierarchy/scheduler toward unchanged original station; {:?}",step.commands);break;}
  }
  feedback=AdapterFeedback{commands:step.commands.iter().map(|p|CommandResult{proposal:p.id,accepted:true,reason:None}).collect(),..Default::default()};
 }
 assert!(completed&&actual_waypoint.is_some());eprintln!("SOURCE_RUNTIME_HANDOFF original_goal_pending=true completed392 ordinary_final_waypoint393={}",json!(actual_waypoint));
}
