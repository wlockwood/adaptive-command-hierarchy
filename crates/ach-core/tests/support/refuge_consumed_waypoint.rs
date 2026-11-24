//! Native frame 1979 retained-head regression. No World construction.
use super::*;
use serde_json::{Value, from_value};

fn fixture() -> (RefugeNavigationLedger, ActorSnapshot, MissionOrder, FormationStation, OwnershipToken) {
    captured_fixture(false)
}

fn captured_fixture(first: bool) -> (RefugeNavigationLedger, ActorSnapshot, MissionOrder,
                                    FormationStation, OwnershipToken) {
    let row: Value =
        serde_json::from_str(include_str!("refuge_native53_consumed_waypoint.json")).unwrap();
    let row = if first { &row["first_consumed_cadence"] } else { &row };
    let storage: Value =
        serde_json::from_str(include_str!("../fixtures/refuge-native53-storage-v1.json")).unwrap();
    let mut s: ActorSnapshot = from_value(storage["snapshot"].clone()).unwrap();
    s.tick = Tick(row["tick"].as_u64().unwrap());
    for unit in row["units"].as_array().unwrap() {
        let own = s.units.iter_mut().find(|own| own.id.0 == unit[0]).unwrap();
        own.position = from_value(unit[1].clone()).unwrap();
        own.health = unit[2].as_f64().unwrap() as f32;
        own.active = unit[3].as_bool().unwrap();
    }
    s.own_kinematics = from_value(row["actor_kinematics"].clone()).unwrap();
    s.own_ground_motion = from_value(row["actor_ground_motion"].clone()).unwrap();
    s.own_ground_updates = from_value(row["actor_ground_updates"].clone()).unwrap();
    s.own_static_occupancy = from_value(row["actor_static_occupancy"].clone()).unwrap();
    s.own_route_grid = from_value(row["actor_route_grid"].clone()).unwrap();
    s.contacts = from_value(row["actor_contacts"].clone()).unwrap();
    s.validate().unwrap();
    let order: MissionOrder = from_value(row["order"].clone()).unwrap();
    let SuccessCondition::SettleFormation { stations, .. } = &order.success else {
        panic!("captured settlement order")
    };
    let unit = UnitId(row["mover"].as_u64().unwrap());
    let station = stations.iter().find(|station| station.unit == unit).unwrap().clone();
    let token = OwnershipToken {
        owner: ControllerId(row["owner"]["owner"].as_u64().unwrap()),
        epoch: row["owner"]["epoch"].as_u64().unwrap(),
    };
    let nav = &row["nav"];
    let mut ledger = RefugeNavigationLedger {
        order: Some(order.clone()),
        generation: nav["generation"].as_u64().unwrap(),
        ..Default::default()
    };
    ledger.routes.insert(unit, Intent {
        token,
        station: station.clone(),
        points: from_value(nav["remaining"].clone()).unwrap(),
        cursor: nav["cursor"].as_u64().unwrap() as usize,
        generation: ledger.generation,
        proposed: None,
        issued: from_value(nav["issued"].clone()).unwrap(),
        roadmap: nav.get("discovery").is_some(),
        consumed_prefix: false,
    });
    (ledger, s, order, station, token)
}

#[test]
fn native_consumed_waypoint_replans_without_skipping_a_blocked_chord() {
    for first in [true, false] {
        check_consumed_waypoint(captured_fixture(first));
    }
}

fn check_consumed_waypoint(
    (mut ledger, s, order, station, token):
        (RefugeNavigationLedger, ActorSnapshot, MissionOrder, FormationStation, OwnershipToken),
) {
    let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
    let guard = RouteMovementGuard::default();
    let original = ledger.routes[&station.unit].clone();
    let old_head = original.points[original.cursor];
    let context = Context::new(&terrain, &s, &order, &station, &guard).unwrap();
    assert!(context.from.distance(old_head) < 0.5);
    assert!(s.own_ground_motion[&station.unit].braking_only);
    assert!(s.own_ground_motion[&station.unit].route_destination.is_none());
    assert!(!context.admit(&[context.from, station.position], &mut Work::default()));
    assert!(context.admit(&[context.from, old_head, station.position], &mut Work::default()));

    assert!(original.stopped_inside_consumed_head(&s, context.from));
    let next = ledger.waypoint(&terrain, &s, &order, &station, token, &guard).unwrap();
    assert_ne!(next, old_head, "{:?}", ledger.reports[&station.unit]);
    assert_ne!(next, station.position, "the fresh direct chord is still blocked");
    assert!(!inside_native_waypoint_radius(context.from, next));
    let report = &ledger.reports[&station.unit];
    assert!(report.generation > original.generation);
    assert!(report.candidate_paths <= MAX_TOTAL_PATHS);
    assert!(report.segment_queries <= MAX_SEGMENTS);
    let mut path = vec![context.from];
    path.extend_from_slice(&report.remaining);
    assert!(context.admit_roadmap(&path, &mut Work::default()));
    assert_eq!(path.last(), Some(&station.position));
    eprintln!("retained frame {} fresh guarded path {path:?}", s.tick.0);
}

#[test]
fn live_unknown_or_outside_radius_heads_keep_existing_retention() {
    for case in ["live", "motion_unknown", "velocity_unknown", "stale_update", "outside_radius", "unissued"] {
        let (mut ledger, mut s, order, station, token) = fixture();
        let old_head = ledger.routes[&station.unit].points[0];
        match case {
            "live" => {
                let motion = s.own_ground_motion.get_mut(&station.unit).unwrap();
                motion.braking_only = false;
                motion.route_destination = Some(old_head);
            }
            "motion_unknown" => { s.own_ground_motion.remove(&station.unit); }
            "velocity_unknown" => {
                s.own_kinematics.get_mut(&station.unit).unwrap().realized_velocity = None;
            }
            "stale_update" => {
                s.own_ground_updates.get_mut(&station.unit).unwrap().observed_at = Tick(s.tick.0 - 1);
            }
            "outside_radius" => {
                let own = s.units.iter_mut().find(|u| u.id == station.unit).unwrap();
                own.position = Point2::new(
                    old_head.x + (own.position.x - old_head.x) * 1.15,
                    old_head.z + (own.position.z - old_head.z) * 1.15,
                );
                assert!(own.position.distance(old_head) > 0.5);
            }
            "unissued" => ledger.routes.get_mut(&station.unit).unwrap().issued = None,
            _ => unreachable!(),
        }
        let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
        assert_eq!(
            ledger.waypoint(&terrain, &s, &order, &station, token, &Default::default()),
            Some(old_head),
            "{case}",
        );
    }
}

#[test]
fn total_refusal_does_not_make_a_consumed_prefix_reusable() {
    let (mut ledger, mut s, order, station, token) = fixture();
    let head = ledger.routes[&station.unit].points[0];
    let fixed = RouteMovementGuard { fixed: true, ..Default::default() };
    let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
    assert_eq!(ledger.waypoint(&terrain, &s, &order, &station, token, &fixed), None);
    assert_eq!(ledger.reports[&station.unit].waypoint, None);
    s.own_ground_motion.remove(&station.unit);
    let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
    let next = ledger.waypoint(&terrain, &s, &order, &station, token, &Default::default()).unwrap();
    assert_ne!(next, head);
    assert!(!inside_native_waypoint_radius(s.own(station.unit).unwrap().position, next));
}
