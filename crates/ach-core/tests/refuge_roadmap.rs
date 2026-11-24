//! Portable source-only exact53/eight-site diagnostic, not native settlement.
use ach_core::{armed_refuge::*,armed_refuge_adapter::*,*};

fn fixture()->(ActorSnapshot,MissionOrder,Vec<RefugeSite>){
    let v:serde_json::Value=serde_json::from_str(include_str!("fixtures/refuge-roadmap-53-v1.json")).unwrap();
    let s:ActorSnapshot=serde_json::from_value(v["snapshot"].clone()).unwrap();s.validate().unwrap();
    let order=serde_json::from_value(v["order"].clone()).unwrap();
    let sites=v["sites"].as_array().unwrap().iter().map(|row|{
        let stations=row["stations"].as_array().unwrap().iter().map(|p|RefugeStation{unit:UnitId(p["unit"].as_u64().unwrap()),position:serde_json::from_value(p["position"].clone()).unwrap(),radius:p["radius"].as_f64().unwrap()as f32}).collect::<Vec<_>>();
        RefugeSite{support:UnitId(row["support"].as_u64().unwrap()),arrival:serde_json::from_value(row["arrival"].clone()).unwrap(),entry:stations[0].position,stations,route:RefugeRoute::Unknown}
    }).collect();(s,order,sites)
}

#[test]
fn refuge_roadmap_two_full_53_member_sites_fit_original_shared_route_bounds(){
    let(s,order,sites)=fixture();assert_eq!(sites.len(),8);
    let mut coarse=MAX_ROUTE_QUERIES_PER_ASSESSMENT;
    let mut local=RefugeLocalRouteBudget::default();let mut complete=vec![];let mut operations=0;let mut long=false;
    for site in &sites{
        let e=measure_settled_site_route_budgeted(&s,&order,site,&mut coarse,&mut local);
        eprintln!("ROADMAP_SOURCE_ONLY {:?}",e.diagnostic(site.support));
        operations+=e.discovery_operations;long|=e.units.iter().any(|u|u.complete_polyline.len()>4);
        if e.route==RefugeRoute::KnownClear{
            assert_eq!(e.units.len(),53);
            assert!(e.units.iter().all(|u|u.current_bodies_clear==Some(true)&&u.physical_static_shapes.admission_clear()==Some(true)));
            complete.push(site.support);
        }
    }
    assert_eq!(complete,vec![UnitId(4294967351),UnitId(4294967352)],"incremental source target; other sites remain honest Unknown/deferred");
    assert!(coarse<=256);let remaining=local.remaining();assert!(remaining.0<=8192&&remaining.1<=24576);
    assert!(long);assert_eq!(operations,local.discovery_operations());assert!(operations>0&&operations<=4_194_304);assert!(local.discovery_scratch_capacity_bytes()<=2*1024*1024);
}

#[test]
fn refuge_roadmap_discovery_exhaustion_is_unknown_and_shared_across_sites(){
    let(s,order,sites)=fixture();let mut coarse=256;
    let mut local=RefugeLocalRouteBudget::with_discovery_limit(8192,24576,32);
    let first=measure_settled_site_route_budgeted(&s,&order,&sites[2],&mut coarse,&mut local);
    assert_eq!(first.route,RefugeRoute::Unknown);assert_eq!(first.failure,Some(RefugeRouteFailure::DiscoveryWorkBudget));assert_eq!(local.discovery_remaining(),0);
    let before=local.discovery_operations();let second=measure_settled_site_route_budgeted(&s,&order,&sites[3],&mut coarse,&mut local);
    assert_eq!(second.route,RefugeRoute::Unknown);assert_eq!(second.failure,Some(RefugeRouteFailure::DiscoveryWorkBudget));assert_eq!(local.discovery_operations(),before);
}

#[test]
fn refuge_roadmap_unknown_static_pose_never_becomes_new_graph_permission(){
    let(mut s,order,sites)=fixture();s.own_static_occupancy.clear();let mut coarse=256;let mut local=RefugeLocalRouteBudget::default();
    let e=measure_settled_site_route_budgeted(&s,&order,&sites[2],&mut coarse,&mut local);
    assert_eq!(e.route,RefugeRoute::Unknown);assert_eq!(e.discovery_operations,0);
}

#[test]
fn refuge_roadmap_exhausted_shared_ledger_stays_unknown_on_next_site(){
    let(s,order,sites)=fixture();let mut coarse=256;let mut local=RefugeLocalRouteBudget::with_limits(0,0);
    for site in sites.iter().take(2){let e=measure_settled_site_route_budgeted(&s,&order,site,&mut coarse,&mut local);
        assert_eq!(e.route,RefugeRoute::Unknown);assert!(e.local_budget_deferred);assert_eq!(local.remaining(),(0,0));
    }
}
