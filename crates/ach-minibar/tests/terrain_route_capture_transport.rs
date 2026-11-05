//! Pure compact transport acceptance. No World or native process is constructed.
use ach_core::{*, terrain_choice_capture::SelectionRecord};
use ach_minibar::{compact_route_selections, CompactRouteSelection};

#[test]
fn actual_runtime_identifier_strings_survive_compact_capture() {
    // Captured from the real runtime plan_detail formatter, rather than a
    // direct serde_json serialization that bypasses its identifier handling.
    let runtime: serde_json::Value = serde_json::from_str(include_str!(
        "golden/route_selection_runtime.json"
    )).unwrap();
    assert!(runtime["unit"].is_string());
    assert!(runtime["proposal_id"].is_string());
    let mut record = DecisionRecord {
        schema_version: 1, tick: Tick(0), side: 0, mission: None,
        reports: vec![], squads: vec![], events: vec![DecisionEvent {
            tier: Tier::Unit, event: "terrain_navigation".into(), mission: None,
            unit: None, detail: serde_json::json!({"selections": [runtime.clone()]}).to_string(),
        }], proposed: 0, suppressed: 0, issued: vec![], deferred: vec![],
        feedback: Default::default(), order_acks: vec![], closures: vec![],
        ownership: vec![], team: None,
    };
    let rows = compact_route_selections(&record);
    assert_eq!(rows.len(), 1, "actual selected routes must not disappear at the event boundary");
    assert_eq!(rows[0].selection.unit, runtime["unit"].as_str().unwrap().parse::<u64>().unwrap());
    assert_eq!(rows[0].selection.proposal_id, Some(runtime["proposal_id"].as_str().unwrap().parse().unwrap()));
    assert!(rows[0].final_issued.is_none());

    let mut wide = runtime.clone();
    wide["unit"] = u64::MAX.to_string().into();
    wide["proposal_id"] = (u64::MAX - 1).to_string().into();
    record.events[0].detail = serde_json::json!({"selections": [wide]}).to_string();
    let rows = compact_route_selections(&record);
    assert_eq!(rows[0].selection.unit, u64::MAX);
    assert_eq!(rows[0].selection.proposal_id, Some(u64::MAX - 1));

    for (field, invalid) in [("unit", "-1"), ("unit", "+1"), ("unit", "18446744073709551616"),
                              ("proposal_id", "1.5"), ("proposal_id", " 1") ] {
        let mut bad = runtime.clone();
        bad[field] = invalid.into();
        record.events[0].detail = serde_json::json!({"selections": [bad]}).to_string();
        assert!(compact_route_selections(&record).is_empty(), "invalid {field}: {invalid}");
    }
}

#[test]
fn compact_selection_round_trip_keeps_exact_final_host_proposal_correlation() {
    let selection = SelectionRecord {
        schema: "ach-route-selection-capture-v1".into(), selection_id: 77,
        unit: 1, tick: 90, mission_key: 100, mission_id: Some(4), mission_revision: Some(2),
        owner: 11, epoch: 3, refresh_index: 1, inputs: vec![0.; 31], mask: [true, true],
        polyline_hashes: [Some(1), Some(2)], candidates_distinct: true,
        rule_choice: Some(0), applied_action: Some(1), pin_status: "applied".into(),
        proposal_id: Some(9), proposed_waypoint: Some(Point2::new(300., 200.)), path_facts: None,
    };
    let command = CommandProposal {
        id: ProposalId(9), owner: ControllerId(11), epoch: 3,
        mission: Some(MissionKey { id: MissionId(4), revision: 2 }), valid_until: Tick(100),
        command: CoreCommand::CombatIntent { unit: UnitId(1), destination: selection.proposed_waypoint,
            target: None, pursuit: false },
    };
    let detail = serde_json::json!({"selections": [selection]}).to_string();
    let mut record = DecisionRecord {
        schema_version: 1, tick: Tick(90), side: 0, mission: None,
        reports: vec![], squads: vec![], events: vec![DecisionEvent { tier: Tier::Unit,
            event: "terrain_navigation".into(), mission: command.mission, unit: None, detail }],
        proposed: 1, suppressed: 0, issued: vec![command.clone()], deferred: vec![],
        feedback: Default::default(), order_acks: vec![], closures: vec![], ownership: vec![], team: None,
    };
    let rows = compact_route_selections(&record);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].final_issued, Some(command));
    let bytes = serde_json::to_vec(&rows).unwrap();
    let decoded: Vec<CompactRouteSelection> = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(decoded, rows);
    // Child/preauthorization proposals or suppressed output cannot imply final issue.
    record.issued.clear();
    assert!(compact_route_selections(&record)[0].final_issued.is_none());
    record.issued = rows[0].final_issued.clone().into_iter().collect();
    // Reused proposal IDs alone never join a different mission, revision or owner.
    record.issued[0].mission.as_mut().unwrap().id = MissionId(5);
    assert!(compact_route_selections(&record)[0].final_issued.is_none());
    record.issued[0].mission.as_mut().unwrap().id = MissionId(4);
    record.issued[0].epoch += 1;
    assert!(compact_route_selections(&record)[0].final_issued.is_none());
}
