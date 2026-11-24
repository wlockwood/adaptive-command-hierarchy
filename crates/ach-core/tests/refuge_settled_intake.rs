//! Source-only initial owned geometry and declared current hostile context.
//! The historical raw omits complete own contact DTOs, so this is not exact input replay.
use ach_core::*;
use ach_core::armed_refuge::*;
use serde_json::Value;
use std::collections::BTreeMap;
fn fixture()->(ActorSnapshot,BotConfig,Vec<UnitId>,Vec<ReadinessFact>){
 let raw:Value=serde_json::from_str(include_str!("fixtures/refuge-settled-intake-25.json")).unwrap();let s:ActorSnapshot=serde_json::from_value(raw["snapshot"].clone()).unwrap();s.validate().unwrap();let c=serde_json::from_value(raw["config"].clone()).unwrap();let ids=serde_json::from_value(raw["cohort"].clone()).unwrap();let readiness=raw["readiness"].as_array().unwrap().iter().map(|r|ReadinessFact{unit:UnitId(r["unit"].as_u64().unwrap()),definition:"armhlt".into(),weapon:0,observed_at:s.tick,expires:Tick(r["expires"].as_u64().unwrap()),ready:r["ready"].as_bool().unwrap()}).collect();(s,c,ids,readiness)
}
#[test]
fn captured25_current_body_detours_can_be_assessed_before_destination_authority(){
 let(s,c,ids,readiness)=fixture();assert_eq!(ids.len(),25);assert_eq!(readiness.len(),4);assert!(readiness.iter().all(|r|r.ready));
 let table=ArmedDefinitionTable{catalog_sha256:"5d9cd6db075042f033839e21b1f44f7410297ce3c37f7b79eea6d43aff489040".into(),definitions:BTreeMap::from([("armhlt".into(),vec![DefinitionWeapon{index:0,range:620.}])])};
 for support in s.units.iter().filter(|u|u.role==UnitRole::Structure){
  let(arrival,named)=brains::refuge_formation::support_layout(&s,&ids,support.id,96.).unwrap();let site=RefugeSite{support:support.id,arrival,entry:named[0].position,stations:named.iter().map(|p|RefugeStation{unit:p.unit,radius:p.radius,position:p.position}).collect(),route:RefugeRoute::Unknown};let mut budget=256;let mut local=armed_refuge_adapter::RefugeLocalRouteBudget::default();let original:MissionOrder=serde_json::from_value(serde_json::from_str::<Value>(include_str!("fixtures/refuge-settled-intake-25.json")).unwrap()["order"].clone()).unwrap();let e=armed_refuge_adapter::measure_settled_site_route_budgeted(&s,&original,&site,&mut budget,&mut local);eprintln!("FULL_SITE_DIAG {:?} last_path={:?}",e.diagnostic(support.id),e.units.last());
  assert_eq!(e.route,RefugeRoute::KnownClear);assert_eq!(e.units.len(),25);assert!(e.units.iter().all(|u|u.physical_static_shapes.admission_clear()==Some(true)&&u.current_bodies_clear==Some(true)));
  if support.id==UnitId(4294967322){let id=UnitId(4294967313);let target=site.stations.iter().find(|p|p.unit==id).unwrap().position;let direct=terrain_choice_facts::measure_path_shapes(&s,id,15.5,&[s.own(id).unwrap().position,target]);assert_eq!(direct.admission_clear(),Some(false));let actual=e.units.iter().find(|u|u.unit==id).unwrap();assert!(actual.used_local_fallback);assert!(actual.physical_static_shapes.min_margin.unwrap()>0.);assert_eq!(actual.current_bodies_clear,Some(true));}
 }
 let intake=team::refuge_intake::RefugeIntake::from_owned_support_settled(&s,&table,&ids,&readiness,96.,30,256).unwrap();let mut bot=HierarchyBot::new(c).unwrap();bot.enable_refuge_settlement_destinations(Default::default(),true).unwrap();let step=bot.step_with_refuge(&s,&AdapterFeedback::default(),&intake).unwrap();
 let evaluated=bot.refuge_evaluation().or_else(||bot.refuge_acknowledged_evaluation().map(|a|&a.evaluation)).unwrap();assert_eq!(evaluated.request.withdrawing,ids);assert!(evaluated.budget.queries<=256);eprintln!("SOURCE25 assessment={:?} route_budget={:?}",evaluated.assessment,evaluated.budget);eprintln!("SITE_DIAGNOSTICS {:?}",evaluated.route_diagnostics);
 assert!(evaluated.assessment.recommended.is_some(),"A finite fully current-body-clear route must be considered before requiring accepted SettleFormation. Actual {:?}",evaluated.assessment.candidates);
 let route=evaluated.route.as_ref().unwrap();assert_eq!(route.units.len(),25);
 assert!(route.units.iter().all(|u|u.physical_static_shapes.admission_clear()==Some(true)&&u.current_bodies_clear==Some(true)));
 assert_eq!(evaluated.route_diagnostics.len(),4);assert!(evaluated.route_diagnostics.iter().all(|r|r.completed_members==25&&r.route==RefugeRoute::KnownClear));
 let rejected=route.units.iter().find(|u|u.unit==UnitId(4294967319)).unwrap();assert!(rejected.rejected_coarse_shapes.as_ref().unwrap().min_margin.unwrap() < -2.);
 assert!(rejected.used_local_fallback);assert!(rejected.physical_static_shapes.min_margin.unwrap()>78.);
 assert!(matches!(step.decision.mission.as_ref().unwrap().success,SuccessCondition::SettleFormation{..}),"actual parent destination acknowledgment must still create the named goal");
 assert_eq!(step.decision.mission.as_ref().unwrap().deadline,Tick(1740));assert_eq!(step.decision.mission.as_ref().unwrap().expires,Tick(1800));
}
fn source_order()->MissionOrder{serde_json::from_value(serde_json::from_str::<Value>(include_str!("fixtures/refuge-settled-intake-25.json")).unwrap()["order"].clone()).unwrap()}
fn site(s:&ActorSnapshot,ids:&[UnitId])->RefugeSite{
 let support=s.units.iter().find(|u|u.role==UnitRole::Structure).unwrap().id;let(arrival,named)=brains::refuge_formation::support_layout(s,ids,support,96.).unwrap();RefugeSite{support,arrival,entry:named[0].position,stations:named.into_iter().map(|p|RefugeStation{unit:p.unit,radius:p.radius,position:p.position}).collect(),route:RefugeRoute::Unknown}
}
#[test]
fn legacy_routes_remain_blocked_and_settled_work_is_shared_and_fail_closed(){
 use armed_refuge_adapter::*;let(s,_,ids,_)=fixture();let site=site(&s,&ids);let o=source_order();let old=measure_site_route(&s,&o,&site);assert_eq!(old.route,RefugeRoute::Blocked);assert_eq!(old.coarse_queries,3);assert_eq!(old.local_candidate_paths,0);
 let mut q=0;let mut local=RefugeLocalRouteBudget::default();let before=local.remaining();let no_query=measure_settled_site_route_budgeted(&s,&o,&site,&mut q,&mut local);assert_eq!(no_query.route,RefugeRoute::Unknown);assert_eq!(no_query.failure,Some(RefugeRouteFailure::CoarseQueryBudget));assert_eq!(local.remaining(),before);
 let mut q=256;let mut limited=RefugeLocalRouteBudget::with_limits(1,1);let first=measure_settled_site_route_budgeted(&s,&o,&site,&mut q,&mut limited);assert_eq!(first.route,RefugeRoute::Unknown);assert!(first.local_budget_deferred);assert_eq!(first.local_candidate_paths,1);assert_eq!(first.local_segment_checks,1);
 let second=measure_settled_site_route_budgeted(&s,&o,&site,&mut q,&mut limited);assert_eq!(second.route,RefugeRoute::Unknown);assert_eq!(second.local_candidate_paths,0);assert!(second.local_budget_deferred);assert!(q<256);
}
#[test]
fn unknown_owned_shape_does_not_become_a_known_route(){
 use armed_refuge_adapter::*;let(mut s,_,ids,_)=fixture();let site=site(&s,&ids);s.own_static_occupancy.clear();let mut q=256;let mut local=RefugeLocalRouteBudget::default();let e=measure_settled_site_route_budgeted(&s,&source_order(),&site,&mut q,&mut local);assert_eq!(e.route,RefugeRoute::Unknown);assert!(matches!(e.failure,Some(RefugeRouteFailure::LocalFactsUnknown|RefugeRouteFailure::PhysicalFactsUnknown)));assert!(e.units.len()<25);
}
#[test]
fn original_threat_floor_is_not_relaxed_to_admit_a_body_clear_shortcut(){
 use armed_refuge_adapter::*;let(s,_,_,_)=fixture();let id=UnitId(4294967296);let target=Point2::new(2140.,600.);let site=RefugeSite{support:UnitId(4294967321),arrival:Region{center:target,radius:32.},entry:target,stations:vec![RefugeStation{unit:id,radius:15.,position:target}],route:RefugeRoute::Unknown};
 let origin=s.own(id).unwrap().position;let original=terrain_choice_facts::measure_path_shapes(&s,id,15.,&[origin,target]);assert_eq!(original.admission_clear(),Some(true));
 // The unchanged source guard anchors recovery to the actual original pose.
 // This owned unit starts180inside a325range disc; target131.4686would move
 // still closer. Neither a direct chord nor ANY final edge can waive that floor.
 let mut guard=terrain_route_guards::RouteMovementGuard::default();
 for c in s.current_contacts(){if let Some(p)=s.profile_for_contact(c).filter(|p|p.range>0.&&p.damage>0.){guard.minimum_ranges.push((c.position,p.range+c.position_error));}}
 let distance=|a:Point2,b:Point2|(f64::from(a.x)-f64::from(b.x)).hypot(f64::from(a.z)-f64::from(b.z));
 let &(center,radius)=guard.minimum_ranges.iter().find(|(center,radius)|distance(target,*center)+0.001<f64::from(*radius).min(distance(origin,*center))).unwrap();
 assert_eq!(radius,325.);assert_eq!(distance(origin,center),180.);assert!((distance(target,center)-131.46862743635836).abs()<1e-9);
 assert!(!guard.allows_segment(origin,origin,target));assert!(!guard.allows_segment(origin,target,target));
 let mut q=256;let mut local=RefugeLocalRouteBudget::default();let e=measure_settled_site_route_budgeted(&s,&source_order(),&site,&mut q,&mut local);
 eprintln!("UNCHANGED_THREAT_FLOOR source_radius={radius} original_floor={} target_distance={} {:?}",distance(origin,center),distance(target,center),e.diagnostic(site.support));
 // Bounded new vocabulary exhaustion is Unknown, not a complete NoRoute proof.
 // Keep the exact refusal: no returned chain, original coarseNoRoute and the
 // finite local-search-limit reason. A neutral Unknown alone is insufficient.
 assert_eq!(e.route,RefugeRoute::Unknown);assert_ne!(e.route,RefugeRoute::KnownClear);assert_eq!(e.failure,Some(RefugeRouteFailure::LocalRouteSearchLimit));
 assert_eq!(e.coarse_failure,Some(RefugeRouteFailure::CoarseNoRoute));assert!(e.local_budget_deferred);assert_eq!(e.failed_unit,Some(id));assert!(e.units.is_empty());assert!(e.local_candidate_paths>0&&e.discovery_operations>0);assert_eq!(e.coarse_queries,1);
}
#[test]
fn actual_coarse_search_limit_remains_unknown_without_local_work(){
 use armed_refuge_adapter::*;let(mut s,_,_,_)=fixture();s.contacts.clear();s.units.iter_mut().find(|u|u.id==UnitId(4294967296)).unwrap().position=Point2::new(48.,48.);let terrain=std::sync::Arc::make_mut(s.known_terrain.as_mut().unwrap());terrain.passability=vec![terrain::MovementLayer{movement_class:"bot3".into(),cols:256,rows:512,cell_size_x:12.,cell_size_z:3.,passable:vec![true;256*512]}];
 let target=Point2::new(3000.,1450.);let site=RefugeSite{support:UnitId(4294967321),arrival:Region{center:target,radius:32.},entry:target,stations:vec![RefugeStation{unit:UnitId(4294967296),radius:15.,position:target}],route:RefugeRoute::Unknown};let mut q=256;let mut local=RefugeLocalRouteBudget::default();let e=measure_settled_site_route_budgeted(&s,&source_order(),&site,&mut q,&mut local);assert_eq!(e.route,RefugeRoute::Unknown);assert_eq!(e.failure,Some(RefugeRouteFailure::CoarseSearchLimit));assert_eq!(e.local_candidate_paths,0);assert_eq!(e.coarse_queries,1);
}
#[test]
fn seeded_heterogeneous_53_body_capacity_is_source_only_and_stays_bounded(){
 let raw:Value=serde_json::from_str(include_str!("fixtures/refuge-settled-intake-53-source.json")).unwrap();let ids:Vec<UnitId>=serde_json::from_value(raw["cohort"].clone()).unwrap();assert_eq!(ids.len(),53);
 let table=ArmedDefinitionTable{catalog_sha256:"5d9cd6db075042f033839e21b1f44f7410297ce3c37f7b79eea6d43aff489040".into(),definitions:BTreeMap::from([("armhlt".into(),vec![DefinitionWeapon{index:0,range:620.}])])};
 for seed in [7_u64,1048,1399]{
  let mut s:ActorSnapshot=serde_json::from_value(raw["snapshot"].clone()).unwrap();let mut state=seed;for(i,id)in ids.iter().enumerate(){state=state.wrapping_mul(6364136223846793005).wrapping_add(1);let jitter=(state%9)as f32-4.;s.units.iter_mut().find(|u|u.id==*id).unwrap().position=Point2::new(2280.+(i%8)as f32*80.+jitter,160.+(i/8)as f32*160.-jitter);}
  let readiness=s.units.iter().filter(|u|u.role==UnitRole::Structure).map(|u|ReadinessFact{unit:u.id,definition:u.definition.clone(),weapon:0,observed_at:s.tick,expires:Tick(30),ready:true}).collect::<Vec<_>>();let intake=team::refuge_intake::RefugeIntake::from_owned_support_settled(&s,&table,&ids,&readiness,96.,30,256).unwrap();let mut bot=HierarchyBot::new(serde_json::from_value(raw["config"].clone()).unwrap()).unwrap();bot.enable_refuge_settlement_destinations(Default::default(),true).unwrap();let begun=std::time::Instant::now();let _=bot.step_with_refuge(&s,&AdapterFeedback::default(),&intake).unwrap();let e=bot.refuge_evaluation().or_else(||bot.refuge_acknowledged_evaluation().map(|a|&a.evaluation)).unwrap();eprintln!("SOURCE_ONLY_53 seed={seed} elapsed_us={} budget={:?} diagnostics={:?}",begun.elapsed().as_micros(),e.budget,e.route_diagnostics);assert!(e.assessment.recommended.is_some());let route=e.route.as_ref().unwrap();assert_eq!(route.units.len(),53);assert!(route.units.iter().all(|u|u.physical_static_shapes.admission_clear()==Some(true)&&u.current_bodies_clear==Some(true)));assert!(e.budget.queries<=256&&e.budget.local_candidate_paths<=8192&&e.budget.local_segment_checks<=24576);
 }
}
