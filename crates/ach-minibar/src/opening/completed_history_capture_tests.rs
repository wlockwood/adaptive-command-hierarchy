//! Completed-result capture tests; no World or runtime is constructed.
use super::*;

#[test]
fn completed_history_profile_config_is_explicitly_opt_in() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut authored: serde_json::Value =
        serde_json::from_slice(&std::fs::read(source).unwrap()).unwrap();
    let off: OpeningConfig = serde_json::from_value(authored.clone()).unwrap();
    assert!(
        serde_json::to_value(off)
            .unwrap()
            .get("completed_history_capture")
            .is_none()
    );
    authored["completed_history_capture"] = serde_json::json!("bounded_v1");
    let parsed: OpeningConfig = serde_json::from_value(authored).unwrap();
    assert_eq!(
        serde_json::to_value(parsed).unwrap()["completed_history_capture"],
        "bounded_v1"
    );
}

fn side(side: u8, objectives: usize, closures: usize) -> OpeningSideResult {
    let region = Region {
        center: Point2::new(50., 50.),
        radius: 100.,
    };
    OpeningSideResult {
        side,
        initial_resources: ResourceAmount::new(1000., 1000.),
        initial_storage: ResourceAmount::new(1000., 1000.),
        economy: EconomyOutcome {
            metal_generated: 17.,
            energy_generated: 23.,
            metal_spent: 11.,
            energy_spent: 13.,
            metal_overflow: 0.,
            energy_overflow: 0.,
            metal_stored: 1006.,
            energy_stored: 1010.,
            idle_builder_seconds: 2.,
            stalled_build_power_seconds: 3.,
        },
        generation: vec![],
        jobs: vec![],
        rejected: 0,
        unresolved: 1,
        plan_completed: false,
        units: vec![],
        objectives: (0..objectives)
            .map(|index| {
                let mut mission = MissionOrder::new(
                    MissionId(1),
                    index as u32 + 1,
                    MissionKind::Defend,
                    Tick(index as u64),
                    Tick(9000),
                    region,
                );
                mission.target = Some(UnitId(17));
                OpeningObjective {
                    platoon: PlatoonId(index as u64),
                    mission,
                    actor_status: MissionStatus::Canceled,
                    actor_reason: Some(TerminalReason::Superseded),
                    physical_success: Some(false),
                }
            })
            .collect(),
        mission_closures: (0..closures)
            .map(|index| {
                (
                    PlatoonId(index as u64),
                    MissionClosure {
                        mission: MissionKey {
                            id: MissionId(1),
                            revision: index as u32 + 1,
                        },
                        status: MissionStatus::Canceled,
                        reason: TerminalReason::Superseded,
                    },
                )
            })
            .collect(),
        completed_history_capture: None,
        temporal: ach_core::opening_temporal::TemporalOpening::new(30)
            .unwrap()
            .result(),
        temporal_score: None,
        energy_opening: None,
        commander_travel: 27.,
        builder_utilization: BuilderUtilization::default(),
        builder_assignments: vec![],
        economic_decisions: vec![],
        construction_duration_estimates: vec![],
        construction_duration_estimates_omitted: 0,
        resource_coupled_power_forecasts: vec![],
        resource_coupled_power_forecasts_omitted: 0,
        build_priority_events: vec![],
        factory_egress: None,
        construction_risk: vec![],
        investment_decisions: vec![],
        investment_refill_budget: None,
        investment_offer_census: None,
        investment_site_witnesses: None,
        construction_safety: None,
        safe_power_siting: None,
        macro_strategy: None,
        capability_supply: None,
        selective_commitment: None,
        combat_policy_report: None,
    }
}

fn result(a: usize, b: usize) -> OpeningResult {
    OpeningResult {
        schema_version: 1,
        name: "completed-history-pure-fixture".into(),
        seed: 17,
        ticks: 9000,
        sides: vec![side(0, a, b), side(1, 3, 2)],
        events: vec![],
        issued_actions: 123,
        rejected_actions: 0,
        replay: None,
        samples: vec![],
        decisions: vec![],
        referee: OpeningReferee::default(),
        construction_trace: None,
        release_trace: None,
        strategy_diagnostic: None,
    }
}

#[test]
fn completed_history_default_off_preserves_entire_over_limit_result_wire() {
    let mut result = result(4097, 8193);
    let before = serde_json::to_vec(&result).unwrap();
    completed_history_capture::apply(None, &mut result);
    assert_eq!(serde_json::to_vec(&result).unwrap(), before);
    assert_eq!(result.sides[0].objectives.len(), 4097);
    assert_eq!(result.sides[0].mission_closures.len(), 8193);
    assert!(
        serde_json::to_value(&result).unwrap()["sides"][0]
            .get("completed_history_capture")
            .is_none()
    );
}

#[test]
fn completed_history_on_retains_original_prefix_and_discloses_each_omission() {
    let mut result = result(4101, 8200);
    let before = result.clone();
    completed_history_capture::apply(Some(CompletedHistoryCaptureProfile::BoundedV1), &mut result);
    let report = result.sides[0].completed_history_capture.unwrap();
    assert_eq!(
        report.objectives,
        CompletedHistoryCount {
            original: 4101,
            retained: 4096,
            omitted: 5
        }
    );
    assert_eq!(
        report.mission_closures,
        CompletedHistoryCount {
            original: 8200,
            retained: 8192,
            omitted: 8
        }
    );
    assert_eq!(
        serde_json::to_value(&result.sides[0].objectives).unwrap(),
        serde_json::to_value(&before.sides[0].objectives[..4096]).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&result.sides[0].mission_closures).unwrap(),
        serde_json::to_value(&before.sides[0].mission_closures[..8192]).unwrap()
    );
    assert_eq!(
        result.sides[1]
            .completed_history_capture
            .unwrap()
            .objectives,
        CompletedHistoryCount {
            original: 3,
            retained: 3,
            omitted: 0
        }
    );
    // The original completed result remains full. Only its owned output copy
    // changed, and every other result/side field compares exactly.
    let mut actual = serde_json::to_value(&result).unwrap();
    let mut expected = serde_json::to_value(&before).unwrap();
    for value in [&mut actual, &mut expected] {
        for side in value["sides"].as_array_mut().unwrap() {
            for key in [
                "objectives",
                "mission_closures",
                "completed_history_capture",
            ] {
                side.as_object_mut().unwrap().remove(key);
            }
        }
    }
    assert_eq!(actual, expected);
    assert_eq!(before.sides[0].objectives.len(), 4101);
    assert_eq!(before.sides[0].mission_closures.len(), 8200);
}

#[test]
fn completed_history_reapplication_cannot_hide_prior_omissions() {
    let mut result = result(4097, 8193);
    completed_history_capture::apply(Some(CompletedHistoryCaptureProfile::BoundedV1), &mut result);
    let before = serde_json::to_vec(&result).unwrap();
    completed_history_capture::apply(Some(CompletedHistoryCaptureProfile::BoundedV1), &mut result);
    assert_eq!(serde_json::to_vec(&result).unwrap(), before);
}

#[test]
fn completed_history_exact_caps_and_empty_histories_have_zero_omissions() {
    for (objectives, closures) in [(0, 0), (4095, 8191), (4096, 8192)] {
        let mut result = result(objectives, closures);
        completed_history_capture::apply(
            Some(CompletedHistoryCaptureProfile::BoundedV1),
            &mut result,
        );
        let report = result.sides[0].completed_history_capture.unwrap();
        assert_eq!(report.objectives.original, objectives);
        assert_eq!(report.mission_closures.original, closures);
        assert_eq!(report.objectives.omitted, 0);
        assert_eq!(report.mission_closures.omitted, 0);
    }
    assert!(
        serde_json::from_value::<CompletedHistoryCaptureProfile>(serde_json::json!("unbounded"))
            .is_err()
    );
}
