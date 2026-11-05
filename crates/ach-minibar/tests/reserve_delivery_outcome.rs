//! Compact outcome schema acceptance only; no World or native episode.
use ach_core::{Tick, team::ReserveDeliveryReport};
use ach_minibar::TeamOutcome;
use serde_json::{Value, json};

fn legacy_outcome() -> Value {
    json!({
        "side": 0, "success": false, "actor_completed": false,
        "surviving_units": 3, "losses": 0, "reserve_losses": 0,
        "economy": {
            "metal_generated": 0.0, "energy_generated": 0.0,
            "metal_spent": 0.0, "energy_spent": 0.0,
            "metal_overflow": 0.0, "energy_overflow": 0.0,
            "metal_stored": 0.0, "energy_stored": 0.0,
            "idle_builder_seconds": 0.0, "stalled_build_power_seconds": 0.0
        },
        "combat_value": {
            "initial": {"metal": 300.0, "energy": 0.0},
            "lost": {"metal": 0.0, "energy": 0.0},
            "surviving": {"metal": 300.0, "energy": 0.0},
            "minimum_initial_unit_value": 100.0
        }
    })
}

#[test]
fn legacy_team_outcome_roundtrips_with_exactly_the_previous_field_set() {
    let original = legacy_outcome();
    let decoded: TeamOutcome = serde_json::from_value(original.clone()).unwrap();
    assert!(decoded.reserve_delivery.is_none());
    assert_eq!(serde_json::to_value(decoded).unwrap(), original);
}

#[test]
fn optional_delivery_is_the_same_compact_report_and_never_referee_loss_credit() {
    let original = legacy_outcome();
    let mut outcome: TeamOutcome = serde_json::from_value(original.clone()).unwrap();
    let report = ReserveDeliveryReport {
        tick: Tick(60),
        transfers: 2,
        counts: [1, 0, 0, 1, 0],
        admitted_values: [100., 0., 0., 100., 0.],
        pending_value: 100.,
        cleanup: [0, 0, 1, 0, 0],
        holdback_value: None,
        holdback_reasons: vec!["protected_threat_unknown".into()],
        ..Default::default()
    };
    outcome.reserve_delivery = Some(report.clone());
    let mut encoded = serde_json::to_value(outcome).unwrap();
    assert_eq!(
        encoded["reserve_delivery"],
        serde_json::to_value(&report).unwrap()
    );
    encoded.as_object_mut().unwrap().remove("reserve_delivery");
    assert_eq!(
        encoded, original,
        "actor failure cannot rewrite referee losses"
    );
}
