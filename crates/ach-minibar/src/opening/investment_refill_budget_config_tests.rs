// Configuration and actual Host construction using the investment-scope fixtures.
fn refill_allowance_wire(allowance: Option<u64>) -> serde_json::Value {
    let mut wire = investment_scope_wire();
    wire["builder_scheduling"]["event_driven_refill"] = serde_json::json!(true);
    if let Some(n) = allowance {
        wire["builder_scheduling"]["investment_refill_allowance"] = serde_json::json!(n);
    }
    wire
}
fn refill_allowance_verdict(wire: serde_json::Value) -> Result<(), String> {
    let cfg: OpeningConfig = serde_json::from_value(wire).map_err(|e| e.to_string())?;
    cfg.validate().map_err(|e| e.to_string())
}
fn refill_allowance_periodic_bound(wire: &serde_json::Value) -> u64 {
    let cfg: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    cfg.max_ticks / cfg.economy_for(0).unwrap().interval_ticks + 1
}
#[test]
fn refill_allowance_absent_keeps_the_compatibility_refusal() {
    let error = refill_allowance_verdict(refill_allowance_wire(None)).unwrap_err();
    assert!(error.contains("separate decision budget"), "{error}");
}
#[test]
fn refill_allowance_declared_with_teacher_is_accepted_and_meters_only_the_investing_side() {
    let wire = refill_allowance_wire(Some(8));
    refill_allowance_verdict(wire.clone()).unwrap();
    // investment_scope_wire enables the Teacher policy on side 0 only.
    let investing = investment_scope_host(wire.clone(), 0);
    assert!(investing.refill_budget.is_metered());
    assert_eq!(investing.refill_budget.counters().unwrap().configured, 8);
    let other = investment_scope_host(wire, 1);
    assert!(!other.refill_budget.is_metered());
    assert!(other.refill_budget.counters().is_none());
}
#[test]
fn refill_allowance_requires_refill_and_a_teacher_policy() {
    let mut wire = refill_allowance_wire(Some(8));
    wire["builder_scheduling"]["event_driven_refill"] = serde_json::json!(false);
    let error = refill_allowance_verdict(wire).unwrap_err();
    assert!(error.contains("requires event_driven_refill"), "{error}");
    let mut wire = refill_allowance_wire(Some(8));
    wire["investment_policy_per_side"] = serde_json::json!([null, null]);
    let error = refill_allowance_verdict(wire).unwrap_err();
    assert!(error.contains("Teacher investment policy"), "{error}");
}
#[test]
fn refill_allowance_learned_policies_stay_refused_even_with_an_allowance() {
    for behavior in ["greedy", "sampled"] {
        let mut wire = refill_allowance_wire(Some(8));
        wire["investment_policy_per_side"] =
            serde_json::json!([{"behavior": behavior, "seed": 17}, null]);
        let error = refill_allowance_verdict(wire).unwrap_err();
        assert!(
            error.contains("separate decision budget"),
            "{behavior}: {error}"
        );
    }
}
#[test]
fn refill_allowance_bounds_zero_overflow_and_periodic_plus_refill_arithmetic() {
    let wire = refill_allowance_wire(Some(1));
    let periodic = refill_allowance_periodic_bound(&wire);
    assert!(periodic < 256, "fixture must leave room: {periodic}");
    for bad in [0, 256, 257, u64::MAX] {
        assert!(
            refill_allowance_verdict(refill_allowance_wire(Some(bad))).is_err(),
            "{bad}"
        );
    }
    // Exactly full is allowed; one more decision is not.
    refill_allowance_verdict(refill_allowance_wire(Some(256 - periodic))).unwrap();
    let error = refill_allowance_verdict(refill_allowance_wire(Some(257 - periodic))).unwrap_err();
    assert!(error.contains("plus refill allowance"), "{error}");
}
#[test]
fn refill_allowance_default_serialization_is_unchanged_and_declared_value_round_trips() {
    let off: crate::opening::BuilderScheduling = Default::default();
    assert!(
        serde_json::to_value(&off)
            .unwrap()
            .get("investment_refill_allowance")
            .is_none()
    );
    let on: crate::opening::BuilderScheduling = serde_json::from_value(
        serde_json::json!({"event_driven_refill": true, "investment_refill_allowance": 5}),
    )
    .unwrap();
    assert_eq!(on.investment_refill_allowance, Some(5));
    assert_eq!(
        serde_json::to_value(&on).unwrap()["investment_refill_allowance"],
        5
    );
    // The legacy configuration (no allowance) still parses to the exact default field.
    let legacy: crate::opening::BuilderScheduling =
        serde_json::from_value(serde_json::json!({"event_driven_refill": true})).unwrap();
    assert_eq!(legacy.investment_refill_allowance, None);
}

#[test]
fn refill_allowance_learned_policy_on_either_side_is_refused_beside_a_teacher() {
    let teacher = serde_json::json!({"behavior": "teacher", "seed": 17});
    for behavior in ["greedy", "sampled"] {
        let learned = serde_json::json!({"behavior": behavior, "seed": 18});
        for sides in [
            [teacher.clone(), learned.clone()],
            [learned, teacher.clone()],
        ] {
            let mut wire = refill_allowance_wire(Some(8));
            wire["investment_policy_per_side"] = serde_json::json!(sides);
            let error = refill_allowance_verdict(wire).unwrap_err();
            assert!(
                error.contains("separate decision budget"),
                "{behavior}: {error}"
            );
        }
    }
}
#[test]
fn refill_allowance_two_teacher_sides_are_both_metered() {
    let mut wire = refill_allowance_wire(Some(8));
    wire["investment_policy_per_side"] = serde_json::json!([
        {"behavior": "teacher", "seed": 17},
        {"behavior": "teacher", "seed": 18}
    ]);
    refill_allowance_verdict(wire.clone()).unwrap();
    for side in [0, 1] {
        let host = investment_scope_host(wire.clone(), side);
        assert_eq!(
            host.refill_budget.counters().unwrap().configured,
            8,
            "side {side}"
        );
    }
}
#[test]
fn refill_allowance_does_not_excuse_an_oversized_periodic_bound() {
    // 9000 / 30 + 1 = 301 periodic opportunities exceed 256 before any allowance counts.
    let mut wire = refill_allowance_wire(Some(1));
    wire["adaptive_economy"]["interval_ticks"] = serde_json::json!(30);
    let error = refill_allowance_verdict(wire).unwrap_err();
    assert!(
        error.contains("exceeds 256") && error.contains("301"),
        "{error}"
    );
}
#[test]
fn refill_allowance_wire_must_be_a_nonnegative_integer_and_null_is_absent() {
    for bad in [
        serde_json::json!(-1),
        serde_json::json!(1.5),
        serde_json::json!("8"),
        serde_json::json!(true),
    ] {
        let mut wire = refill_allowance_wire(None);
        wire["builder_scheduling"]["investment_refill_allowance"] = bad.clone();
        assert!(
            serde_json::from_value::<OpeningConfig>(wire).is_err(),
            "{bad}"
        );
    }
    let mut wire = refill_allowance_wire(None);
    wire["builder_scheduling"]["investment_refill_allowance"] = serde_json::Value::Null;
    let cfg: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(cfg.builder_scheduling.investment_refill_allowance, None);
    let error = refill_allowance_verdict(wire).unwrap_err();
    assert!(error.contains("separate decision budget"), "{error}");
    // Re-serializing never emits the field when it is absent or null.
    assert!(
        serde_json::to_value(&cfg).unwrap()["builder_scheduling"]
            .get("investment_refill_allowance")
            .is_none()
    );
}
