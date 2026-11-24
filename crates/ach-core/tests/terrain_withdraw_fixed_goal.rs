//! Portable source-only lifetime control; no World, ACK or movement simulation.
use ach_core::*;
use std::sync::Arc;

const FIXTURE: &str = include_str!("fixtures/route-withdraw-fixed-goal-v1.json");

#[test]
fn existing_withdraw_direct_keeps_actual_hierarchy_goal_fixed_under_moving_contacts() {
    let fixture: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    for pin in ["shortest", "safer"] {
        let mut config = fixture["bot"].clone();
        config["terrain_route_pin"] = pin.into();
        let mut bot = HierarchyBot::new(serde_json::from_value(config).unwrap()).unwrap();
        let goal: Point2 = serde_json::from_value(fixture["bot"]["rally"].clone()).unwrap();
        let mut keys = Vec::new();
        let mut contact_positions = Vec::new();
        for slice in fixture["snapshots"].as_array().unwrap() {
            let mut snapshot = ActorSnapshot::empty(0, Tick(slice["tick"].as_u64().unwrap()),
                serde_json::from_value(fixture["map_size"].clone()).unwrap());
            snapshot.units = serde_json::from_value(slice["units"].clone()).unwrap();
            snapshot.contacts = serde_json::from_value(slice["contacts"].clone()).unwrap();
            snapshot.profiles = serde_json::from_value(slice["profiles"].clone()).unwrap();
            for pair in slice["movement_classes"].as_array().unwrap() {
                snapshot.own_movement_classes.insert(UnitId(pair[0].as_u64().unwrap()), pair[1].as_str().unwrap().into());
            }
            snapshot.known_terrain = Some(Arc::new(serde_json::from_value(fixture["terrain"].clone()).unwrap()));
            snapshot.known_static_blockers = Some(Arc::new(ach_core::static_blockers::StaticBlockerInventory::known(snapshot.map_size, vec![])));
            snapshot.validate().unwrap();
            contact_positions.push(snapshot.contacts[0].position);
            let actual = bot.step(&snapshot, &AdapterFeedback::default()).unwrap();
            let mission = actual.decision.mission.as_ref().unwrap();
            assert_eq!(mission.kind, MissionKind::Withdraw);
            assert_eq!(mission.target, None);
            assert_eq!(mission.rally, goal);
            assert!(matches!(mission.success, SuccessCondition::Reach {region} if region.center == goal && region.radius == 64.));
            let report: serde_json::Value = serde_json::from_str(&actual.decision.events.iter()
                .find(|e|e.event == "terrain_navigation").expect("actual full-Hierarchy terrain producer").detail).unwrap();
            let evidence = &report["producer_evidence"];
            assert_eq!(evidence["overflow"], false);
            let updates = evidence["updates"].as_array().unwrap();
            assert_eq!(updates.len(), 1, "one actual controlled mover, no synthetic route query");
            let update = &updates[0];
            assert_eq!(update["goal"], serde_json::json!([goal.x,goal.z]));
            let selections = report["selections"].as_array().unwrap();
            assert_eq!(selections.len(), 1);
            assert_eq!(selections[0]["candidates_distinct"], true, "source fixture must exercise a real two-action choice");
            assert_eq!(selections[0]["mask"], serde_json::json!([true,true]));
            assert_eq!(selections[0]["pin_status"], "applied", "stable goal alone is not evidence of an active pin");
            keys.push(serde_json::json!([update["owner"],update["epoch"],update["pin_class_hash"],update["pin_goal_bits"],mission.key()]));
            println!("ACH1257_WITHDRAW_SOURCE {}", serde_json::json!({"pin":pin,"tick":snapshot.tick,"mission":mission,
                "actual_input_commands":evidence["input_commands"],"actual_report":report,
                "native_acceptance":"not_simulated","native_motion":"not_simulated"}));
        }
        assert!(contact_positions[0].distance(contact_positions[1]) > 40.);
        assert_eq!(keys[0], keys[1], "ordinary original key stays equal because actual upstream goal is fixed");
    }
}
