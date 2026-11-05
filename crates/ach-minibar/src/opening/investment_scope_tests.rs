// Included in investment_runner::tests. Exercises actual Host construction.
fn investment_scope_wire() -> serde_json::Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut cfg: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-rolling.json")).unwrap()).unwrap();
    cfg.resolve_paths(&root);
    let mut wire = serde_json::to_value(cfg).unwrap();
    wire["investment_policy"] = serde_json::Value::Null;
    wire["investment_policy_per_side"] = serde_json::json!([
        {"behavior":"teacher", "seed":17}, null
    ]);
    wire
}
fn investment_scope_host(wire: serde_json::Value, side: u8) -> OpeningHost {
    let cfg: OpeningConfig = serde_json::from_value(wire).unwrap();
    cfg.validate().unwrap();
    let fixture = host(false);
    OpeningHost::new(
        side,
        &cfg,
        Arc::new(BTreeMap::new()),
        fixture.siting.clone(),
    )
    .unwrap()
}
#[test]
fn investment_scope_only_the_selected_host_records_policy_decisions() {
    let wire = investment_scope_wire();
    for side in [0, 1] {
        let mut h = investment_scope_host(wire.clone(), side);
        let s = ActorSnapshot::empty(side, Tick(2070), Point2::new(4096., 4096.));
        assert_eq!(
            h.choose_investment_offer(
                &s,
                &forecast(),
                &[offer("armsolar"), offer("armmex")],
                &BTreeSet::new()
            )
            .unwrap(),
            Some(0)
        );
        assert_eq!(h.investment.enabled(), side == 0);
        assert_eq!(h.investment.decisions.len(), if side == 0 { 1 } else { 0 });
        if side == 0 {
            assert_eq!(h.investment.decisions[0].side, 0);
            assert_eq!(h.investment.decisions[0].action, policy::ACTION_POWER);
        }
    }
}
#[test]
fn investment_scope_can_select_side_one_without_enabling_side_zero() {
    let mut wire = investment_scope_wire();
    wire["investment_policy_per_side"] = serde_json::json!([null,{"behavior":"teacher","seed":91}]);
    for side in [0, 1] {
        let h = investment_scope_host(wire.clone(), side);
        assert_eq!(h.investment.enabled(), side == 1);
        assert_eq!(
            h.investment.config.as_ref().map(|p| p.seed),
            if side == 1 { Some(91) } else { None }
        );
    }
}
#[test]
fn investment_scope_explicit_null_never_falls_back_and_ambiguity_is_rejected() {
    let mut wire = investment_scope_wire();
    wire["investment_policy_per_side"] = serde_json::json!([null, null]);
    assert!(!investment_scope_host(wire.clone(), 0).investment.enabled());
    wire["investment_policy"] = serde_json::json!({"behavior":"teacher","seed":18});
    let cfg: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(cfg.validate().is_err());
}
#[test]
fn investment_scope_side_local_economy_and_periodic_budget_are_required() {
    for mode in ["disabled_economy", "too_many", "event_clock"] {
        let mut wire = investment_scope_wire();
        let economy = wire["adaptive_economy"].take();
        wire["adaptive_economy_per_side"] = serde_json::json!([economy, null]);
        match mode {
            "disabled_economy" => wire["adaptive_economy_per_side"][0] = serde_json::Value::Null,
            "too_many" => {
                wire["adaptive_economy_per_side"][0]["interval_ticks"] = serde_json::json!(1)
            }
            _ => wire["builder_scheduling"]["event_driven_refill"] = serde_json::json!(true),
        }
        let cfg: OpeningConfig = serde_json::from_value(wire).unwrap();
        assert!(cfg.validate().is_err(), "{mode}");
    }
    let mut wire = investment_scope_wire();
    let economy = wire["adaptive_economy"].take();
    wire["adaptive_economy_per_side"] = serde_json::json!([economy, null]);
    assert!(investment_scope_host(wire, 0).investment.enabled());
}
#[test]
fn investment_scope_can_run_under_the_scripted_side_local_macro_parent() {
    let mut wire = investment_scope_wire();
    wire["macro_strategy_per_side"] = serde_json::json!([{"assignment":"economy_first"},null]);
    let h = investment_scope_host(wire, 0);
    assert!(h.investment.enabled() && h.macro_planner.is_some());
}
#[test]
fn investment_scope_absent_field_preserves_legacy_both_sides_and_serialization() {
    let mut wire = investment_scope_wire();
    wire.as_object_mut()
        .unwrap()
        .remove("investment_policy_per_side");
    wire["investment_policy"] = serde_json::json!({"behavior":"teacher","seed":23});
    let cfg: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    assert!(
        serde_json::to_value(&cfg)
            .unwrap()
            .get("investment_policy_per_side")
            .is_none()
    );
    for side in [0, 1] {
        let h = investment_scope_host(wire.clone(), side);
        assert!(h.investment.enabled());
        assert_eq!(h.investment.config.as_ref().unwrap().seed, 23);
    }
}
