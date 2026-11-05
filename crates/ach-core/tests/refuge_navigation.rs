//! Captured current-peer block versus distant coarse waypoint; source-only.
use ach_core::*;
use ach_core::brains::refuge_formation as formation;
use std::collections::BTreeMap;
fn frame(tick:u64)->(ActorSnapshot,MissionOrder,Vec<UnitId>,Roster){
 let trace:serde_json::Value=serde_json::from_str(include_str!("fixtures/refuge-navigation-410-440.json")).unwrap();
 let row=trace["frames"].as_array().unwrap().iter().find(|f|f["tick"]==tick).unwrap();
 let mut s:ActorSnapshot=serde_json::from_value(trace["snapshot_template"].clone()).unwrap();s.tick=Tick(tick);s.contacts.clear();
 for u in &mut s.units{let r=row["own"].as_array().unwrap().iter().find(|r|r["id"]==u.id.0).unwrap();u.position=serde_json::from_value(r["position"].clone()).unwrap();u.health=r["health"].as_f64().unwrap()as f32;u.active=r["active"].as_bool().unwrap();}
 s.own_kinematics=serde_json::from_value(row["actor_kinematics"].clone()).unwrap();s.own_ground_motion=serde_json::from_value(row["actor_ground_motion"].clone()).unwrap();s.own_ground_updates=serde_json::from_value(row["actor_ground_updates"].clone()).unwrap();s.own_static_occupancy=serde_json::from_value(row["actor_static_occupancy"].clone()).unwrap();s.own_route_grid=serde_json::from_value(row["actor_route_grid"].clone()).unwrap();s.validate().unwrap();
 let order:MissionOrder=serde_json::from_value(trace["order"].clone()).unwrap();let ids:Vec<UnitId>=serde_json::from_value(trace["cohort"].clone()).unwrap();let mut roster=Roster::default();
 for id in &ids{let r=row["controlled_ownership"].as_array().unwrap().iter().find(|r|r["unit"]==id.0).unwrap();roster.insert(*id,ControllerId(r["owner"].as_u64().unwrap()),UnitRole::Combat).unwrap();assert_eq!(roster.token(*id).unwrap().epoch,r["epoch"].as_u64().unwrap());}
 (s,order,ids,roster)
}
fn chord_circle_distance(from:Point2,to:Point2,center:Point2)->f64{
 let dx=f64::from(to.x)-f64::from(from.x);let dz=f64::from(to.z)-f64::from(from.z);let t=(((f64::from(center.x)-f64::from(from.x))*dx+(f64::from(center.z)-f64::from(from.z))*dz)/(dx*dx+dz*dz)).clamp(0.,1.);(f64::from(from.x)+t*dx-f64::from(center.x)).hypot(f64::from(from.z)+t*dz-f64::from(center.z))
}
#[test]
fn captured411_needs_local_clear_detour_instead_of_distant_coarse_reversal(){
 let(s,o,ids,roster)=frame(411);let id=UnitId(4294967296);let from=s.own(id).unwrap().position;let SuccessCondition::SettleFormation{stations,..}=&o.success else{panic!()};let goal=stations.iter().find(|p|p.unit==id).unwrap().position;let peer=s.own(UnitId(4294967297)).unwrap();let margin=chord_circle_distance(from,goal,peer.position)-26.;assert!(margin<0.,"captured peer genuinely blocks direct chord");
 let layer=s.known_terrain.as_ref().unwrap().passability.iter().find(|p|p.movement_class=="tank2").unwrap();assert!(layer.passable.iter().all(|p|*p),"captured disclosed terrain is wholly passable; no finer terrain invented");
 let(commands,_)=formation::commands(&o,&s,&ids,&roster,&BTreeMap::new(),&mut 0).unwrap();let command=commands.iter().find(|p|p.command.unit()==id).unwrap();let CoreCommand::CombatIntent{destination:Some(to),..}=command.command else{panic!("bounded solver must admit a currently clear local detour")};
 eprintln!("CAPTURED411 current={from:?} original_station={goal:?} actual_source_waypoint={to:?} peer_margin={margin}; no World");
 assert!(to.distance(goal)<from.distance(goal),"captured411 must make a bounded local body detour; remote coarse corner reverses progress: {to:?}");
 assert_eq!(o.deadline,Tick(1740));assert_eq!(o.expires,Tick(1800));
}
