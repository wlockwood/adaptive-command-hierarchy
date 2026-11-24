// Included by the actual converter fixture; no World or native episode.
fn side_scope_fixture(local_economy: bool) -> Fixture {
    let mut f = Fixture::new();
    let cfg = &mut f.manifest["resolved_config"];
    let policy = cfg["investment_policy"].take();
    cfg["investment_policy_per_side"] = json!([policy, null]);
    if local_economy {
        let economy = cfg["adaptive_economy"].take();
        cfg["adaptive_economy_per_side"] = json!([economy, null]);
    }
    f
}
#[test]
fn side_scope_evidence_resolves_the_focal_policy_with_global_or_local_economy() {
    for local in [false, true] {
        let f = side_scope_fixture(local);
        let converted = f.convert(|_| {}).unwrap();
        assert_eq!(converted.episode.side, 0);
        assert_eq!(converted.episode.steps.len(), 1);
        assert!(converted.reference.is_some());
    }
}
#[test]
fn side_scope_evidence_accepts_runtime_omission_for_disabled_opponent() {
    let mut f = side_scope_fixture(true);
    f.result["sides"][1]
        .as_object_mut()
        .unwrap()
        .remove("investment_decisions");
    assert!(f.convert(|_| {}).is_ok());
}

#[test]
fn side_scope_evidence_accepts_omitted_disabled_opponent_economic_trace() {
    let mut f = side_scope_fixture(true);
    let opponent = f.result["sides"][1].as_object_mut().unwrap();
    opponent.remove("investment_decisions");
    opponent.remove("economic_decisions");
    let evidence = f.convert(|_| {}).unwrap();
    assert_eq!(evidence.episode.side, 0);
    assert_eq!(evidence.episode.steps.len(), 1);
    assert_eq!(evidence.actor_samples, 0);
}

#[test]
fn side_scope_evidence_omitted_focal_economic_trace_cannot_validate_a_spend() {
    let mut f = side_scope_fixture(true);
    f.result["sides"][0].as_object_mut().unwrap().remove("economic_decisions");
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn side_scope_evidence_omitted_focal_decisions_never_become_learning_samples() {
    let mut f = side_scope_fixture(false);
    f.result["sides"][0]
        .as_object_mut()
        .unwrap()
        .remove("investment_decisions");
    assert!(f.convert(|_| {}).unwrap_err().contains("missing or oversized investment trace"));
    f.manifest["resolved_config"]["investment_policy_per_side"] =
        json!([null,{"behavior":"teacher","seed":17}]);
    assert!(f.convert(|_| {}).unwrap_err().contains("no investment policy"));
}
#[test]
fn side_scope_evidence_never_substitutes_the_opponents_model() {
    let mut f = side_scope_fixture(true);
    let mut other = f.actor.clone();
    other["parameters"][0] = json!(0.75);
    f.manifest["resolved_config"]["investment_policy_per_side"][0]["model"] = f.actor.clone();
    f.manifest["resolved_config"]["investment_policy_per_side"][1] =
        json!({"behavior":"greedy","seed":99,"model":other.clone()});
    f.manifest["resolved_config"]["adaptive_economy_per_side"][1] = json!({"interval_ticks":120});
    assert!(f.convert(|_| {}).is_ok());
    f.manifest["resolved_config"]["investment_policy_per_side"][1]["model"] = f.actor.clone();
    f.manifest["resolved_config"]["investment_policy_per_side"][0]["model"] = other;
    assert!(f.convert(|_| {}).unwrap_err().contains("actor differs"));
}
#[test]
fn side_scope_evidence_disabled_focal_policy_cannot_fall_back_to_the_other_side() {
    let mut f = side_scope_fixture(false);
    f.manifest["resolved_config"]["investment_policy_per_side"] =
        json!([null,{"behavior":"teacher","seed":17}]);
    assert!(f.convert(|_| {}).unwrap_err().contains("investment policy"));
}
#[test]
fn side_scope_evidence_rejects_global_and_local_policy_or_economy_ambiguity() {
    for policy in [true, false] {
        let mut f = Fixture::new();
        let cfg = &mut f.manifest["resolved_config"];
        if policy {
            cfg["investment_policy_per_side"] = json!([{"behavior":"teacher","seed":17},null]);
        } else {
            cfg["adaptive_economy_per_side"] = json!([{"interval_ticks":90},null]);
        }
        assert!(f.convert(|_| {}).is_err(), "ambiguous policy={policy}");
    }
}
#[test]
fn side_scope_evidence_uses_only_the_focal_decision_clock() {
    let mut f = side_scope_fixture(true);
    f.manifest["resolved_config"]["adaptive_economy_per_side"][1] = json!({"interval_ticks":120});
    assert!(f.convert(|_| {}).is_ok());
    f.manifest["resolved_config"]["adaptive_economy_per_side"][0]["interval_ticks"] = json!(30);
    assert!(f.convert(|_| {}).is_err());
}
#[test]
fn side_scope_evidence_rejects_unsupported_event_driven_learning_clock() {
    let mut f = Fixture::new();
    f.manifest["resolved_config"]["builder_scheduling"] = json!({"event_driven_refill":true});
    assert!(f.convert(|_| {}).is_err());
}

#[test]
fn side_scope_evidence_rejects_impossible_opponent_policy_and_legacy_economy_scope() {
    for case in [
        "disabled_opponent_economy",
        "invalid_opponent_model",
        "oversized_opponent_clock",
        "legacy_local_economy",
    ] {
        let mut f = side_scope_fixture(true);
        f.manifest["resolved_config"]["investment_policy_per_side"][1] =
            json!({"behavior":"greedy","seed":91});
        match case {
            "disabled_opponent_economy" => {}
            "invalid_opponent_model" => {
                f.manifest["resolved_config"]["adaptive_economy_per_side"][1] =
                    json!({"interval_ticks":90});
                let mut model = f.actor.clone();
                model["feature_schema"] = json!("wrong-schema");
                f.manifest["resolved_config"]["investment_policy_per_side"][1]["model"] = model;
            }
            "oversized_opponent_clock" => {
                f.manifest["resolved_config"]["adaptive_economy_per_side"][1] =
                    json!({"interval_ticks":1})
            }
            _ => {
                f.manifest["resolved_config"]["investment_policy"] =
                    json!({"behavior":"teacher","seed":17});
                f.manifest["resolved_config"]
                    .as_object_mut()
                    .unwrap()
                    .remove("investment_policy_per_side");
            }
        }
        assert!(f.convert(|_| {}).is_err(), "{case}");
    }
}
