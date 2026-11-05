//! Actual V4 actor-query regression; no World or invented future motion.
use super::*;
use serde_json::Value;

struct Fixture {
    snapshot: ActorSnapshot,
    lanes: FactoryReleaseLanes,
    order: MissionOrder,
    proposal: CommandProposal,
    station: Point2,
    measured_unbounded_length: f64,
}
fn actual(tick: u64) -> Fixture {
    use crate::factory_release_lanes::{FactoryReleaseLane, FactoryStaticBodyBounds};
    let file: Value = serde_json::from_str(include_str!(
        "../tests/fixtures/actual-factory-ingress-v4.json"
    ))
    .unwrap();
    let v = file["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["snapshot"]["tick"] == tick)
        .unwrap();
    let point = |p: &Value| serde_json::from_value::<Point2>(p.clone()).unwrap();
    let bounds = |b: &Value| FactoryStaticBodyBounds {
        min: point(&b["min"]),
        max: point(&b["max"]),
    };
    let l = &v["lanes"];
    Fixture {
        snapshot: serde_json::from_value(v["snapshot"].clone()).unwrap(),
        lanes: FactoryReleaseLanes {
            tick: Tick(tick),
            lanes: l["lanes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| FactoryReleaseLane {
                    factory: UnitId(b["factory"].as_u64().unwrap()),
                    start: point(&b["start"]),
                    end: point(&b["end"]),
                    product_radius: b["product_radius"].as_f64().unwrap() as f32,
                })
                .collect(),
            static_bodies: Some(
                l["static_bodies"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| (UnitId(b["unit"].as_u64().unwrap()), bounds(b)))
                    .collect(),
            ),
            public_map_rectangles: Some(
                l["public_map_rectangles"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(bounds)
                    .collect(),
            ),
        },
        order: serde_json::from_value(v["order"].clone()).unwrap(),
        proposal: serde_json::from_value(v["proposal"].clone()).unwrap(),
        station: point(&v["selected_final"]),
        measured_unbounded_length: v["expected_measured_unbounded_route"].as_f64().unwrap(),
    }
}
fn query(f: &Fixture) -> (Result<ReleaseIngress, IngressRefusal>, RouteFacts) {
    let mut facts = RouteFacts::default();
    let result = plan(
        &f.snapshot,
        &f.lanes,
        &f.order,
        &f.proposal,
        f.station,
        None,
        &mut facts,
    );
    (result, facts)
}

#[test]
fn actual_full_work_jam_has_a_complete_guarded_route_within_2048_before_deadline() {
    let f = actual(7380);
    assert_eq!(
        f.snapshot.own(f.proposal.command.unit()).unwrap().position,
        Point2::new(2900., 3360.)
    );
    assert_eq!(f.proposal.owner, ControllerId(1042));
    assert_eq!(f.proposal.epoch, 2);
    let (result, facts) = query(&f);
    let route = result.unwrap_or_else(|error| {
        panic!("actual measured legal route must fit bounded ingress: {error:?}")
    });
    assert!(facts.accepted && facts.query_issued && facts.error.is_none());
    assert_eq!(facts.length_cap, 2048.);
    let measured = facts.measured_length.unwrap();
    assert!((measured - f.measured_unbounded_length).abs() < 1e-6);
    assert!(measured > 1024. && measured <= 2048.);
    assert_eq!(facts.expansion_cap, 8192);
    assert_eq!(facts.waypoint_cap, 128);
    assert!(facts.expanded.unwrap() <= 8192 && route.path.len() <= 128);
    assert_eq!(route.path.first().copied(), facts.from);
    assert_eq!(route.path.last().copied(), Some(f.station));
    assert_ne!(route.first_waypoint, facts.from.unwrap());
    assert_eq!(
        (route.proof.owner, route.proof.epoch, route.proof.mission),
        (f.proposal.owner, f.proposal.epoch, f.order.key())
    );
    let guard = QuietStationGuard::new(&f.snapshot, &f.lanes);
    assert!(route.path.windows(2).all(|e| guard.allows_segment(
        f.proposal.command.unit(),
        e[0],
        e[1]
    ) && f.lanes.allows_transit_segment(
        facts.from.unwrap(),
        e[0],
        e[1],
        12.
    )));
    let _ = facts;
}

#[test]
fn actual_late_query_still_refuses_when_complete_path_cannot_meet_authority() {
    let f = actual(8970);
    let (result, facts) = query(&f);
    assert!(matches!(
        result,
        Err(IngressRefusal::TravelTimeExceedsAuthority)
    ));
    assert!(facts.query_issued && !facts.accepted);
    assert!((facts.measured_length.unwrap() - f.measured_unbounded_length).abs() < 1e-6);
}

#[test]
fn actual_layout_far_asset_cannot_turn_the_ingress_bound_into_unlimited_travel() {
    let mut f = actual(7380);
    let id = f.order.target.unwrap();
    let old = f.snapshot.own(id).unwrap().position;
    let new = Point2::new(512., 512.);
    f.snapshot
        .units
        .iter_mut()
        .find(|u| u.id == id)
        .unwrap()
        .position = new;
    let b = f
        .lanes
        .static_bodies
        .as_mut()
        .unwrap()
        .get_mut(&id)
        .unwrap();
    for p in [&mut b.min, &mut b.max] {
        p.x += new.x - old.x;
        p.z += new.z - old.z;
    }
    f.station = Point2::new(512., 720.);
    let (result, facts) = query(&f);
    assert!(matches!(result, Err(IngressRefusal::RouteQueryFailed(_))));
    assert!(facts.query_issued && !facts.accepted && facts.measured_length.is_none());
    assert_eq!(facts.length_cap, 2048.);
    assert!(facts.straight_distance.unwrap() > 2048.);
}

#[test]
fn actual_layout_known_body_and_unknown_geometry_remain_fail_closed() {
    for mode in 0..3 {
        let mut f = actual(7380);
        match mode {
            0 => {
                f.lanes.public_map_rectangles.as_mut().unwrap().push(
                    crate::factory_release_lanes::FactoryStaticBodyBounds {
                        min: Point2::new(2890., 3350.),
                        max: Point2::new(2910., 3370.),
                    },
                );
            }
            1 => f.lanes.static_bodies = None,
            _ => f.lanes.public_map_rectangles = None,
        }
        let (result, facts) = query(&f);
        assert!(
            matches!(result, Err(IngressRefusal::RouteQueryFailed(_))),
            "body/unknown mode{mode}"
        );
        assert!(!facts.accepted);
    }
}

#[test]
fn actual_layout_mission_constraint_targeting_and_pursuit_are_never_relaxed() {
    let mut f = actual(7380);
    f.order.constraints = vec![HardConstraint::StayWithin {
        region: Region {
            center: f.snapshot.own(f.proposal.command.unit()).unwrap().position,
            radius: 100.,
        },
    }];
    let (result, facts) = query(&f);
    assert!(matches!(
        result,
        Err(IngressRefusal::StationIllegalForMission)
    ));
    assert!(!facts.query_issued);
    for mode in 0..2 {
        let mut f = actual(7380);
        if let CoreCommand::CombatIntent {
            target, pursuit, ..
        } = &mut f.proposal.command
        {
            if mode == 0 {
                *target = Some(Target::Entity {
                    unit: f.order.target.unwrap(),
                });
            } else {
                *pursuit = true;
            }
        }
        let (result, facts) = query(&f);
        assert!(matches!(result, Err(IngressRefusal::NotEligible(_))));
        assert!(!facts.query_issued && !facts.accepted);
    }
}
