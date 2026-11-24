//! Exact stopped member 22 actor frames after local/corridor cap exhaustion.
use super::*;
use serde_json::{Value, from_value};

fn case() -> ([ActorSnapshot; 2], MissionOrder, FormationStation, OwnershipToken) {
    let evidence: Value = serde_json::from_str(include_str!("refuge_slot1_budget.json")).unwrap();
    let template: Value =
        serde_json::from_str(include_str!("../fixtures/refuge-native53-storage-v1.json")).unwrap();
    let order: MissionOrder = from_value(evidence["order"].clone()).unwrap();
    let SuccessCondition::SettleFormation { stations, .. } = &order.success else {
        panic!("exact captured station scope")
    };
    let id = UnitId(evidence["unit"].as_u64().unwrap());
    let station = stations.iter().find(|p| p.unit == id).unwrap().clone();
    let source = evidence["frames"].as_array().unwrap();
    let token = OwnershipToken {
        owner: ControllerId(source[0]["owner"]["owner"].as_u64().unwrap()),
        epoch: source[0]["owner"]["epoch"].as_u64().unwrap(),
    };
    let snapshots = [0, 1].map(|i| {
        let row = &source[i];
        let mut s: ActorSnapshot = from_value(template["snapshot"].clone()).unwrap();
        s.tick = Tick(row["tick"].as_u64().unwrap());
        for raw in row["own"].as_array().unwrap() {
            let own = s.units.iter_mut().find(|own| own.id.0 == raw[0]).unwrap();
            own.position = from_value(raw[1].clone()).unwrap();
            own.health = raw[2].as_f64().unwrap() as f32;
            own.active = raw[3].as_bool().unwrap();
        }
        s.own_kinematics = from_value(row["actor_kinematics"].clone()).unwrap();
        s.own_ground_motion = from_value(row["actor_ground_motion"].clone()).unwrap();
        s.own_ground_updates = from_value(row["actor_ground_updates"].clone()).unwrap();
        s.own_static_occupancy = from_value(row["actor_static_occupancy"].clone()).unwrap();
        s.own_route_grid = from_value(row["actor_route_grid"].clone()).unwrap();
        s.contacts = from_value(row["actor_contacts"].clone()).unwrap();
        s.validate().unwrap();
        s
    });
    (snapshots, order, station, token)
}

fn run(
    ledger: &mut RefugeNavigationLedger,
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    station: &FormationStation,
    token: OwnershipToken,
) -> Option<Point2> {
    let terrain = snapshot.known_terrain.as_ref().unwrap().service().unwrap();
    ledger.waypoint(&terrain, snapshot, order, station, token, &Default::default())
}

#[test]
fn repeated_exact_stopped_route_refusal_preserves_room_for_bounded_roadmap() {
    let ([before, next], order, station, token) = case();
    let mut ledger = RefugeNavigationLedger::default();
    assert_eq!(run(&mut ledger, &before, &order, &station, token), None);
    let blocked = &ledger.reports[&station.unit];
    assert_eq!(blocked.candidate_paths, MAX_TOTAL_PATHS);
    assert_eq!(blocked.discovery_operations, 0);
    assert_eq!(blocked.reason, "bounded_roadmap_unavailable_unknown");

    assert_eq!(run(&mut ledger, &next, &order, &station, token),
        Some(Point2::new(1820.467, 910.98987)));
    let report = &ledger.reports[&station.unit];
    assert_eq!(report.reason, "bounded_current_body_roadmap");
    assert_eq!(report.remaining.len(), 27);
    assert_eq!(report.remaining.last(), Some(&station.position));
    assert!(report.candidate_paths <= MAX_TOTAL_PATHS);
    assert!(report.segment_queries <= MAX_SEGMENTS);
    assert!(report.discovery_operations > 0);
    let paths_before = ledger.discovery_paths;
    let segments_before = ledger.discovery_segments;
    run(&mut ledger, &next, &order, &station, token);
    assert!(ledger.discovery_paths <= paths_before);
    assert!(ledger.discovery_segments <= segments_before);
}

#[test]
fn new_or_unknown_stop_intents_do_not_reorder_corridor_budget() {
    for unknown_stop in [false, true] {
        let ([before, mut next], order, station, token) = case();
        let mut ledger = RefugeNavigationLedger::default();
        assert_eq!(run(&mut ledger, &before, &order, &station, token), None);
        let mut next_token = token;
        if unknown_stop {
            next.own_ground_motion.remove(&station.unit);
        } else {
            next_token.epoch += 1;
        }
        assert_eq!(run(&mut ledger, &next, &order, &station, next_token), None);
        assert_eq!(ledger.reports[&station.unit].candidate_paths, MAX_TOTAL_PATHS);
        assert_eq!(ledger.reports[&station.unit].discovery_operations, 0);
    }
}
