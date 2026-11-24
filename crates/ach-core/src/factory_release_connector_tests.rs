//! Source-isolated public-final-geometry regression, not a native replay.
//! The original9000 deadline is expired. Only the explicitly synthetic renewed
//! authority tests route representation; no earlier poses are reconstructed.
use super::*;
use serde_json::Value;

struct Fixture {
    snapshot: ActorSnapshot,
    lanes: FactoryReleaseLanes,
    order: MissionOrder,
    proposal: CommandProposal,
    station: Point2,
}

fn fixture(renewed: bool) -> Fixture {
    use crate::factory_release_lanes::{FactoryReleaseLane, FactoryStaticBodyBounds};
    let value: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/factory-release-connector-public-final-v1.json"
    )).unwrap();
    let snapshot: ActorSnapshot = serde_json::from_value(value["snapshot"].clone()).unwrap();
    snapshot.validate().unwrap();
    snapshot.known_terrain.as_ref().unwrap().validate().unwrap();
    let point = |v: &Value| serde_json::from_value::<Point2>(v.clone()).unwrap();
    let bounds = |v: &Value| FactoryStaticBodyBounds { min: point(&v["min"]), max: point(&v["max"]) };
    let raw = &value["lanes"];
    let lanes = FactoryReleaseLanes {
        tick: Tick(9000),
        lanes: raw["lanes"].as_array().unwrap().iter().map(|v| FactoryReleaseLane {
            factory: UnitId(v["factory"].as_u64().unwrap()),
            start: point(&v["start"]), end: point(&v["end"]),
            product_radius: v["product_radius"].as_f64().unwrap() as f32,
        }).collect(),
        static_bodies: Some(raw["static_bodies"].as_array().unwrap().iter()
            .map(|v| (UnitId(v["unit"].as_u64().unwrap()), bounds(v))).collect()),
        public_map_rectangles: Some(raw["public_map_rectangles"].as_array().unwrap().iter().map(bounds).collect()),
    };
    lanes.validate().unwrap();
    let mut order: MissionOrder = serde_json::from_value(value["original_order"].clone()).unwrap();
    let mut proposal: CommandProposal = serde_json::from_value(value["original_proposal"].clone()).unwrap();
    if renewed {
        // Synthetic test authority; this is never attributed to the old run.
        let deadline = Tick(value["synthetic_renewed_deadline"].as_u64().unwrap());
        order.deadline = deadline;
        order.expires = deadline;
        order.success = SuccessCondition::ProtectUntil { target: order.target.unwrap(), tick: deadline };
        proposal.valid_until = deadline;
        order.validate(snapshot.tick).unwrap();
    }
    Fixture { snapshot, lanes, order, proposal, station: point(&value["selected_final"]) }
}

fn query(f: &Fixture) -> (Result<ReleaseIngress, IngressRefusal>, RouteFacts) {
    let mut facts = RouteFacts::default();
    let result = plan(&f.snapshot, &f.lanes, &f.order, &f.proposal, f.station, None, &mut facts);
    (result, facts)
}

#[test]
fn factory_release_connector_original_final_authority_is_expired() {
    let f = fixture(false);
    let (result, facts) = query(&f);
    assert!(matches!(result, Err(IngressRefusal::NotEligible(EligibilityRefusal::OrderOrProposalExpired))));
    assert!(!facts.query_issued);
}

#[test]
fn factory_release_connector_synthetic_renewed_authority_clears_captured_aisle() {
    let f = fixture(true);
    let own = f.snapshot.own(f.proposal.command.unit()).unwrap();
    assert_eq!(own.position, Point2::new(1230., 576.));
    assert!(f.snapshot.own(UnitId(4294967318)).is_some_and(|u| !u.active && u.position == Point2::new(1206.,576.)));
    let (result, facts) = query(&f);
    let route = result.unwrap_or_else(|error| panic!("guarded narrow-aisle first connector must be representable: {error:?}; facts={facts:?}"));
    assert!(facts.accepted && facts.query_issued);
    assert!(route.path.len() <= MAX_INGRESS_WAYPOINTS);
    assert!(facts.expanded.unwrap() <= MAX_INGRESS_EXPANDED);
    assert!(facts.measured_length.unwrap() <= MAX_INGRESS_LENGTH);
    assert_eq!(route.path.first(), Some(&own.position));
    assert_eq!(route.path.last(), Some(&f.station));
    assert!(route.first_waypoint.x > own.position.x);
    let guard = QuietStationGuard::new(&f.snapshot, &f.lanes);
    assert!(route.path.windows(2).all(|e| guard.allows_segment(own.id, e[0], e[1])
        && f.lanes.allows_transit_segment(own.position,e[0],e[1],12.)
        && legal_point(&f.order,e[0]) && legal_point(&f.order,e[1])));
    assert_eq!((route.proof.owner,route.proof.epoch,route.proof.mission),
        (ControllerId(1041),2,f.order.key()));
}

#[test]
fn factory_release_connector_stale_lanes_and_mission_refuse_before_search() {
    let mut f = fixture(true);
    f.lanes.tick = Tick(8999);
    let (result, facts) = query(&f);
    assert!(matches!(result, Err(IngressRefusal::NotEligible(EligibilityRefusal::LanesStale))));
    assert!(!facts.query_issued);
    f.lanes.tick = f.snapshot.tick;
    f.proposal.mission.as_mut().unwrap().revision += 1;
    let (result, facts) = query(&f);
    assert!(matches!(result, Err(IngressRefusal::NotEligible(EligibilityRefusal::ProposalMissionMismatch))));
    assert!(!facts.query_issued);
}

#[test]
fn factory_release_connector_does_not_ignore_inactive_frame_or_blocked_prefix() {
    let mut f = fixture(true);
    f.snapshot.units.iter_mut().find(|u| u.id == UnitId(4294967318)).unwrap().position = Point2::new(1250.,576.);
    assert!(query(&f).0.is_err(), "meaningful initial body overlap is not a separating edge");
    let mut f = fixture(true);
    f.lanes.public_map_rectangles.as_mut().unwrap().push(crate::factory_release_lanes::FactoryStaticBodyBounds {
        min: Point2::new(1238.,570.), max: Point2::new(1242.,582.),
    });
    assert!(query(&f).0.is_err(), "all nominated prefixes cross this public movement blocker");
}

#[test]
fn factory_release_connector_unknown_contacts_and_missing_class_stay_unknown() {
    let mut f = fixture(true);
    f.snapshot.contacts.push(Contact { id: UnitId(999), position: Point2::new(3000.,3000.), identity: None,
        health_fraction: None, visibility: Visibility::Radar, age_seconds: 0., position_error: 32. });
    let (result, facts) = query(&f);
    assert!(result.is_err());
    assert!(facts.refused_edges.unknown_contact > 0);
    assert_eq!(facts.refused_edges.first_unknown_contact, Some(UnitId(999)));
    let mut f = fixture(true);
    f.snapshot.own_movement_classes.remove(&f.proposal.command.unit());
    let (result, facts) = query(&f);
    assert!(matches!(result, Err(IngressRefusal::MovementClassUnknown)));
    assert!(!facts.query_issued);
}

#[test]
fn factory_release_connector_proof_is_same_owner_epoch_and_current_snapshot_only() {
    let f = fixture(true);
    let route = query(&f).0.unwrap_or_else(|e| panic!("connector prerequisite: {e:?}"));
    let own = f.snapshot.own(f.proposal.command.unit()).unwrap();
    assert!(route.proof.matches(&f.snapshot,&f.proposal,f.order.key(),own.position,route.first_waypoint));
    for changed in [CommandProposal {owner:ControllerId(3),..f.proposal.clone()},
        CommandProposal {epoch:3,..f.proposal.clone()}] {
        assert!(!route.proof.matches(&f.snapshot,&changed,f.order.key(),own.position,route.first_waypoint));
        assert!(!route.cohort.matches(&f.snapshot,&f.order,&changed));
    }
    let mut changed = f.snapshot.clone();
    changed.tick = Tick(9001);
    assert!(!route.proof.matches(&changed,&f.proposal,f.order.key(),own.position,route.first_waypoint));
    let mut changed = f.snapshot.clone();
    changed.units.iter_mut().find(|u|u.id == UnitId(4294967318)).unwrap().position.x += 1.;
    assert!(!route.proof.matches(&changed,&f.proposal,f.order.key(),own.position,route.first_waypoint));
}

#[test]
fn factory_release_connector_old_api_and_nonempty_original_connections_are_unchanged() {
    let f = fixture(true);
    let service = f.snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    let guard = QuietStationGuard::new(&f.snapshot,&f.lanes);
    let start = f.snapshot.own(f.proposal.command.unit()).unwrap().position;
    let calls = std::cell::Cell::new(0);
    let allows = |a,b| {
        calls.set(calls.get()+1);
        f.lanes.allows_transit_segment(start,a,b,12.) && guard.allows_segment(f.proposal.command.unit(),a,b)
    };
    assert_eq!(service.route_with_constraints("bot2",start,f.station,12.,&[],&[],allows),Err(crate::terrain::TerrainError::NoRoute));
    assert_eq!(calls.get(),52,"original empty-list API retains the captured endpoint representation");
    let start = Point2::new(160.,160.);
    let goal = Point2::new(600.,600.);
    let old = service.route_with_constraints("bot2",start,goal,12.,&[],&[],|_,_|true).unwrap();
    let unused = Point2::new(4090.,4090.);
    let extra = service.route_with_constraints_and_start_connectors("bot2",start,goal,12.,&[],&[],&[unused],|a,b| {
        assert!(!(a==start && b==unused),"usable original connector must not consult extra candidates");
        true
    }).unwrap();
    assert_eq!(serde_json::to_vec(&old).unwrap(),serde_json::to_vec(&extra).unwrap());
}

#[test]
fn factory_release_connector_prefix_is_priced_and_cannot_extend_deadline() {
    let f = fixture(true);
    let route = query(&f).0.unwrap_or_else(|e|panic!("connector prerequisite: {e:?}"));
    let measured: f64 = route.path.windows(2).map(|e| {
        (f64::from(e[1].x)-f64::from(e[0].x)).hypot(f64::from(e[1].z)-f64::from(e[0].z))
    }).sum();
    let facts = query(&f).1;
    assert!((measured-facts.measured_length.unwrap()).abs()<1e-6);
    assert!(measured>facts.straight_distance.unwrap());
    let mut short = fixture(true);
    short.order.deadline=Tick(9001);short.order.expires=Tick(9001);
    short.order.success=SuccessCondition::ProtectUntil {target:short.order.target.unwrap(),tick:Tick(9001)};
    short.proposal.valid_until=Tick(9001);
    short.order.validate(short.snapshot.tick).unwrap();
    assert!(matches!(query(&short).0,Err(IngressRefusal::TravelTimeExceedsAuthority)));
}

#[test]
fn factory_release_connector_shared_expansion_budget_is_not_reset_on_diagonal_retry() {
    // Synthetic directed guard: cardinal search exhausts exactly half the grid;
    // a diagonal could cross the seam, but cannot replenish the spent budget.
    let f = fixture(true);
    let mut map = (**f.snapshot.known_terrain.as_ref().unwrap()).clone();
    let layer=&mut map.passability[0];layer.cols=128;layer.rows=128;
    layer.cell_size_x=32.;layer.cell_size_z=32.;layer.passable=vec![true;128*128];
    let service=map.service().unwrap();
    let start=Point2::new(16.1,16.1);let connector=Point2::new(48.1,16.1);let goal=Point2::new(2096.,16.);
    let calls=std::cell::Cell::new(0);
    let result=service.route_with_constraints_and_start_connectors("bot2",start,goal,1.,&[],&[],&[connector],|a,b| {
        calls.set(calls.get()+1);
        if a==start {return b==connector;}
        !((a.x<2048.) != (b.x<2048.) && a.z==b.z)
    });
    assert_eq!(result,Err(crate::terrain::TerrainError::SearchLimit));
    assert!(calls.get()<=4*8192+256,"second search must not get another expansion allowance");
}

#[test]
fn factory_release_connector_rejects_unbounded_or_nonfinite_nominations() {
    let f=fixture(true);let service=f.snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    for points in [vec![Point2::new(128.,128.);5],vec![Point2::new(f32::NAN,128.)]] {
        assert_eq!(service.route_with_constraints_and_start_connectors("bot2",Point2::new(160.,160.),
            Point2::new(600.,600.),12.,&[],&[],&points,|_,_|panic!("invalid nomination must refuse before edge calls")),
            Err(crate::terrain::TerrainError::InvalidQuery));
    }
}

fn sampled08_fixture(renewed: bool) -> Fixture {
    use crate::factory_release_lanes::{FactoryReleaseLane, FactoryStaticBodyBounds};
    let value: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/factory-release-sampled08-public-final-v1.json"
    )).unwrap();
    let snapshot: ActorSnapshot = serde_json::from_value(value["snapshot"].clone()).unwrap();
    snapshot.validate().unwrap();
    snapshot.known_terrain.as_ref().unwrap().validate().unwrap();
    let point = |v: &Value| serde_json::from_value::<Point2>(v.clone()).unwrap();
    let bounds = |v: &Value| FactoryStaticBodyBounds { min: point(&v["min"]), max: point(&v["max"]) };
    let raw = &value["lanes"];
    let lanes = FactoryReleaseLanes {
        tick: Tick(9000),
        lanes: raw["lanes"].as_array().unwrap().iter().map(|v| FactoryReleaseLane {
            factory: UnitId(v["factory"].as_u64().unwrap()),
            start: point(&v["start"]), end: point(&v["end"]),
            product_radius: v["product_radius"].as_f64().unwrap() as f32,
        }).collect(),
        static_bodies: Some(raw["static_bodies"].as_array().unwrap().iter()
            .map(|v| (UnitId(v["unit"].as_u64().unwrap()), bounds(v))).collect()),
        public_map_rectangles: Some(raw["public_map_rectangles"].as_array().unwrap().iter().map(bounds).collect()),
    };
    lanes.validate().unwrap();
    let mut order: MissionOrder = serde_json::from_value(value["original_order"].clone()).unwrap();
    let mut proposal: CommandProposal = serde_json::from_value(value["original_proposal"].clone()).unwrap();
    if renewed {
        // Synthetic test authority; this is never attributed to the old run.
        let deadline = Tick(value["synthetic_renewed_deadline"].as_u64().unwrap());
        order.deadline = deadline;
        order.expires = deadline;
        order.success = SuccessCondition::ProtectUntil { target: order.target.unwrap(), tick: deadline };
        proposal.valid_until = deadline;
        order.validate(snapshot.tick).unwrap();
    }
    Fixture { snapshot, lanes, order, proposal, station: point(&value["selected_final"]) }
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
#[test]
fn factory_release_sampled08_legacy_connector_vocabulary_preserves_captured_refusals() {
    let f=sampled08_fixture(true);
    let own=f.snapshot.own(f.proposal.command.unit()).unwrap();
    assert_eq!(own.id,UnitId(8589934592));
    assert_eq!(own.position,Point2::new(2872.068603515625,594.6461181640625));
    assert_eq!(f.proposal.owner,ControllerId(1039));assert_eq!(f.proposal.epoch,2);
    let frame=f.snapshot.own(UnitId(4294967314)).unwrap();assert!(!frame.active);
    // Preserve the captured refusal under the literal primary-only API.
    let service=f.snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    let guard=QuietStationGuard::new(&f.snapshot,&f.lanes);
    let edges=std::cell::Cell::new(EdgeRefusals::default());
    let result=service.route_with_constraints_and_start_connectors("bot2",own.position,f.station,12.,&[],&[],
        &start_connectors(&f.lanes,own.position,12.,None),|a,b| {
            let mut e=edges.get();e.calls+=1;
            let allowed=if !(legal_point(&f.order,a)&&legal_point(&f.order,b)) {e.illegal_for_mission+=1;false}
                else if f64::from(own.position.distance(a))>MAX_INGRESS_LENGTH||f64::from(own.position.distance(b))>MAX_INGRESS_LENGTH {e.displacement_over_cap+=1;false}
                else if !f.lanes.allows_transit_segment(own.position,a,b,12.) {e.lane_transit+=1;false}
                else if !guard.allows_segment(own.id,a,b) {e.body_guard+=1;false} else {true};
            edges.set(e);allowed
        });
    eprintln!("SAMPLED08_FINAL_PUBLIC_GEOMETRY_LEGACY_ONLY {:?}",edges.get());
    assert_eq!(result,Err(crate::terrain::TerrainError::NoRoute));
    assert_eq!(edges.get().calls,60);assert_eq!(edges.get().body_guard,36);
    assert_eq!(edges.get().lane_transit,22);
    let expired=sampled08_fixture(false);let(result,facts)=query(&expired);
    assert!(matches!(result,Err(IngressRefusal::NotEligible(EligibilityRefusal::OrderOrProposalExpired))));
    assert!(!facts.query_issued);
}

#[test]
fn factory_release_sampled08_secondary_connector_represents_guarded_corner_escape() {
    let mut f=sampled08_fixture(true);
    // Explicit synthetic 60-second authority at final9000. This is not the
    // expired original run's authority, nor an earlier pose reconstruction.
    f.order.deadline=Tick(10800);f.order.expires=Tick(10800);
    f.order.success=SuccessCondition::ProtectUntil{target:f.order.target.unwrap(),tick:Tick(10800)};
    f.proposal.valid_until=Tick(10800);f.order.validate(f.snapshot.tick).unwrap();
    let(result,facts)=query(&f);
    let route=result.unwrap_or_else(|e|panic!("bounded generic lane-normal connector must represent a guarded escape: {e:?}; {facts:?}"));
    let own=f.snapshot.own(f.proposal.command.unit()).unwrap();
    assert_eq!(route.path.first(),Some(&own.position));assert_eq!(route.path.last(),Some(&f.station));
    assert_eq!(route.first_waypoint.x,own.position.x);assert!(route.first_waypoint.z>own.position.z);
    let guard=QuietStationGuard::new(&f.snapshot,&f.lanes);
    assert!(route.path.windows(2).all(|e|guard.allows_segment(own.id,e[0],e[1])
        && f.lanes.allows_transit_segment(own.position,e[0],e[1],12.)
        && legal_point(&f.order,e[0])&&legal_point(&f.order,e[1])));
    assert!(facts.accepted&&facts.query_issued);
    assert!(facts.expanded.unwrap()<=MAX_INGRESS_EXPANDED);
    assert!(route.path.len()<=MAX_INGRESS_WAYPOINTS);
    assert!(facts.measured_length.unwrap()<=MAX_INGRESS_LENGTH);
    assert!(facts.measured_length.unwrap()/f64::from(own.speed)<=60.);
    assert_eq!((route.proof.owner,route.proof.epoch,route.proof.mission),(ControllerId(1039),2,f.order.key()));
}

#[test]
fn factory_release_secondary_never_displaces_original_or_primary_success() {
    let f=fixture(true);
    let service=f.snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    let original=Point2::new(160.,160.);let goal=Point2::new(600.,600.);
    let unused=Point2::new(4090.,4090.);
    let count_old=std::cell::Cell::new(0);let count_new=std::cell::Cell::new(0);
    let old=service.route_with_constraints("bot2",original,goal,12.,&[],&[],|_,_|{count_old.set(count_old.get()+1);true}).unwrap();
    let new=service.route_with_constraints_and_start_connector_fallbacks("bot2",original,goal,12.,&[],&[],&[],&[unused],|a,b|{
        assert_ne!((a,b),(original,unused));count_new.set(count_new.get()+1);true
    }).unwrap();
    assert_eq!(serde_json::to_vec(&old).unwrap(),serde_json::to_vec(&new).unwrap());
    assert_eq!(count_old.get(),count_new.get());
    let own=f.snapshot.own(f.proposal.command.unit()).unwrap();
    let primary=start_connectors(&f.lanes,own.position,12.,None);
    let guard=QuietStationGuard::new(&f.snapshot,&f.lanes);
    let old_calls=std::cell::Cell::new(0);let new_calls=std::cell::Cell::new(0);
    let allows=|a,b|f.lanes.allows_transit_segment(own.position,a,b,12.)&&guard.allows_segment(own.id,a,b);
    let old=service.route_with_constraints_and_start_connectors("bot2",own.position,f.station,12.,&[],&[],&primary,|a,b|{
        old_calls.set(old_calls.get()+1);allows(a,b)
    }).unwrap();
    let new=service.route_with_constraints_and_start_connector_fallbacks("bot2",own.position,f.station,12.,&[],&[],&primary,&[unused],|a,b|{
        assert_ne!((a,b),(own.position,unused));new_calls.set(new_calls.get()+1);allows(a,b)
    }).unwrap();
    assert_eq!(serde_json::to_vec(&old).unwrap(),serde_json::to_vec(&new).unwrap());
    assert_eq!(old_calls.get(),new_calls.get());
}

#[test]
fn factory_release_secondary_invalid_input_refuses_before_predicate() {
    let f=fixture(true);let service=f.snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    for secondary in [vec![Point2::new(128.,128.);9],vec![Point2::new(f32::NAN,128.)]] {
        assert_eq!(service.route_with_constraints_and_start_connector_fallbacks("bot2",Point2::new(160.,160.),
            Point2::new(600.,600.),12.,&[],&[],&[],&secondary,|_,_|panic!("invalid secondary must be refused before guard")),
            Err(crate::terrain::TerrainError::InvalidQuery));
    }
}

#[test]
fn factory_release_secondary_keeps_blocked_body_and_short_authority_negative() {
    let mut f=sampled08_fixture(true);
    let own=f.snapshot.own(f.proposal.command.unit()).unwrap().position;
    f.snapshot.units.iter_mut().find(|u|u.id==UnitId(4294967306)).unwrap().position=Point2::new(own.x+1.,own.z);
    assert!(query(&f).0.is_err(),"secondary cannot jump over a meaningful existing overlap");
    let mut f=sampled08_fixture(true);
    f.order.deadline=Tick(9001);f.order.expires=Tick(9001);
    f.order.success=SuccessCondition::ProtectUntil{target:f.order.target.unwrap(),tick:Tick(9001)};
    f.proposal.valid_until=Tick(9001);f.order.validate(f.snapshot.tick).unwrap();
    assert!(matches!(query(&f).0,Err(IngressRefusal::TravelTimeExceedsAuthority)));
}

#[test]
fn factory_release_secondary_uses_same_shared_expansion_ledger() {
    let f=fixture(true);let mut map=(**f.snapshot.known_terrain.as_ref().unwrap()).clone();
    let layer=&mut map.passability[0];layer.cols=128;layer.rows=128;
    layer.cell_size_x=32.;layer.cell_size_z=32.;layer.passable=vec![true;128*128];
    let service=map.service().unwrap();
    let start=Point2::new(16.1,16.1);let connector=Point2::new(48.1,16.1);let goal=Point2::new(2096.,16.);
    let calls=std::cell::Cell::new(0);
    let result=service.route_with_constraints_and_start_connector_fallbacks("bot2",start,goal,1.,&[],&[],&[],&[connector],|a,b|{
        calls.set(calls.get()+1);if a==start{return b==connector;}
        !((a.x<2048.)!=(b.x<2048.)&&a.z==b.z)
    });
    assert_eq!(result,Err(crate::terrain::TerrainError::SearchLimit));
    assert!(calls.get()<=4*8192+512,"diagonal retry cannot replenish secondary discovery");
}
