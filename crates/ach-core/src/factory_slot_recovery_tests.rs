use super::*;
use serde_json::Value;
use std::collections::BTreeSet;
fn decode<T:serde::de::DeserializeOwned>(v:&Value)->T {serde_json::from_value(v.clone()).unwrap()}
fn uid(v:&Value)->UnitId {UnitId(v.as_u64().unwrap_or_else(||v.as_str().unwrap().parse().unwrap()))}
fn scene()->(Vec<SlotRequest>,Vec<(Point2,Point2,f32)>) {
 let v:Value=serde_json::from_slice(include_bytes!("../tests/fixtures/factory-slot-pocket.json")).unwrap();
 let requests=v["requests"].as_array().unwrap().iter().map(|r|SlotRequest {
 unit:uid(&r["unit"]),preferred:decode(&r["preferred"]),radius:decode(&r["radius"]),boundary_margin:decode(&r["boundary_margin"]),
 firing_limit:decode(&r["firing_limit"]),minimum_firing_distance:decode(&r["minimum_firing_distance"]),exclusion_zones:decode(&r["exclusion_zones"]),
 movement_limit:decode(&r["movement_limit"]),path_start:decode(&r["path_start"]),fixed:decode(&r["fixed"]),forward_limit:decode(&r["forward_limit"]),allow_annulus_recovery:decode(&r["allow_annulus_recovery"])}).collect();
 let lanes=v["lanes"].as_array().unwrap().iter().map(|x|(decode(&x["start"]),decode(&x["end"]),decode(&x["product_radius"]))).collect();
 (requests,lanes)
}
const PAWN:UnitId=UnitId(4294967336);
fn region()->Region {Region{center:Point2::new(2048.,2048.),radius:5792.6187}}
fn allowed(r:&SlotRequest,p:Point2,lanes:&[(Point2,Point2,f32)])->bool {
 r.unit!=PAWN||lanes.iter().all(|(a,b,radius)|segment_distance(*a,*b,p)>f64::from(*radius)+f64::from(r.radius)+f64::from(20.01_f32))
}
#[test]fn exact_captured_factory_request_recovers_legal_pocket_without_changing_reservations() {
 let (requests,lanes)=scene();
 for approach in [false,true] {
  let old=allocate_slots_with_predicate(&requests,region(),Point2::new(4096.,4096.),96.,approach,|r,p|allowed(r,p,&lanes));
  assert!(!old.positions.contains_key(&PAWN));
  let new=allocate_slots_with_recovery(&requests,region(),Point2::new(4096.,4096.),96.,approach,|r,p|allowed(r,p,&lanes),&BTreeSet::from([PAWN]));
  let point=*new.positions.get(&PAWN).expect("a legal factory exit station exists outside the radial samples");
  assert!(point.distance(Point2::new(768.,768.))<=256.);
  assert!(allowed(requests.iter().find(|r|r.unit==PAWN).unwrap(),point,&lanes));
  for (unit,p) in &old.positions {assert_eq!(new.positions.get(unit),Some(p));}
  assert!(new.positions.iter().filter(|(u,_)|**u!=PAWN).all(|(_,p)|point.distance(*p)>=96.));
 }
}
#[test]fn empty_recovery_is_exact_and_candidate_refusal_remains_absolute() {
 let (requests,lanes)=scene();
 let old=allocate_slots_with_predicate(&requests,region(),Point2::new(4096.,4096.),96.,false,|r,p|allowed(r,p,&lanes));
 let same=allocate_slots_with_recovery(&requests,region(),Point2::new(4096.,4096.),96.,false,|r,p|allowed(r,p,&lanes),&BTreeSet::new());
 assert_eq!(old,same);
 let refused=allocate_slots_with_recovery(&requests,region(),Point2::new(4096.,4096.),96.,false,|r,_|r.unit!=PAWN,&BTreeSet::from([PAWN]));
 assert!(!refused.positions.contains_key(&PAWN));
}
#[test]fn recovery_adds_at_most_289_candidate_checks_for_one_explicit_unit() {
 let (requests,lanes)=scene();let old_calls=std::cell::Cell::new(0usize);let new_calls=std::cell::Cell::new(0usize);
 let _=allocate_slots_with_predicate(&requests,region(),Point2::new(4096.,4096.),96.,false,|r,p|{old_calls.set(old_calls.get()+1);allowed(r,p,&lanes)});
 let _=allocate_slots_with_recovery(&requests,region(),Point2::new(4096.,4096.),96.,false,|r,p|{new_calls.set(new_calls.get()+1);allowed(r,p,&lanes)},&BTreeSet::from([PAWN]));
 assert!(new_calls.get()>old_calls.get());assert!(new_calls.get()<=old_calls.get()+289);
}
