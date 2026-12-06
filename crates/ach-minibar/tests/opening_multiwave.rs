use ach_minibar::opening::OpeningConfig;
use serde_json::{Value, json};

fn fixture() -> Value {
    serde_json::from_str(include_str!(
        "../../../examples/bar-opening/expansion/open-rolling.json"
    ))
    .unwrap()
}

fn valid(wire: &Value) -> bool {
    serde_json::from_value::<OpeningConfig>(wire.clone())
        .is_ok_and(|config| config.validate().is_ok())
}

#[test]
fn the_long_opening_requires_schema_two_and_exactly_18000_ticks() {
    let mut wire = fixture();
    assert!(valid(&wire));
    wire["max_ticks"] = json!(18000);
    assert!(!valid(&wire));
    wire["schema_version"] = json!(2);
    assert!(valid(&wire));
    for ticks in [9000, 17999, 18001] {
        wire["max_ticks"] = json!(ticks);
        assert!(!valid(&wire));
    }
}

#[test]
fn schema_one_preserves_wire_and_rejects_multiwave_options() {
    let wire = fixture();
    let config: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    assert!(
        serde_json::to_value(config)
            .unwrap()
            .get("multiwave")
            .is_none()
    );
    let mut with_option = wire;
    with_option["multiwave"] = json!({"strategy_demand_only": true});
    assert!(!valid(&with_option));
}

#[test]
fn factory_ready_operations_poll_requires_opt_in_schema_two_delivery() {
    let mut wire: Value = serde_json::from_str(include_str!(
        "../../../examples/bar-opening/strategic-supply-v1/normal.json"
    )).unwrap();
    wire["multiwave"] = json!({"factory_ready_operations_poll": true});
    assert!(!valid(&wire));
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    wire["observed_capability_delivery"] = json!(true);
    assert!(valid(&wire));
    wire["multiwave"]["factory_ready_operations_poll"] = json!(false);
    let config: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    assert!(serde_json::to_value(config).unwrap()["multiwave"].get("factory_ready_operations_poll").is_none());
    wire["multiwave"]["factory_ready_operations_poll"] = json!(true);
    wire["observed_capability_delivery"] = json!(false);
    assert!(!valid(&wire));
}

#[test]
fn probes_reject_unavailable_layers_actions_and_ticks() {
    let mut wire = fixture();
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    wire["multiwave"] =
        json!({"probes": [{"layer": "operations", "tick": 1000, "action": 1}, null]});
    assert!(!valid(&wire));
    wire["multiwave"] =
        json!({"probes": [{"layer": "quartermaster", "tick": 18000, "action": 4}, null]});
    assert!(!valid(&wire));
}

#[test]
fn only_operations_accepts_an_optional_bounded_hold() {
    let mut wire: Value = serde_json::from_str(include_str!(
        "../../../examples/bar-opening/strategic-supply-v1/normal.json"
    ))
    .unwrap();
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    wire["multiwave"] =
        json!({"probes": [{"layer": "operations", "tick": 6000, "action": 1}, null]});
    let config: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    config.validate().unwrap();
    assert!(
        serde_json::to_value(config).unwrap()["multiwave"]["probes"][0]
            .get("hold_ticks")
            .is_none()
    );

    wire["multiwave"]["probes"][0]["hold_ticks"] = json!(600);
    assert!(valid(&wire));
    for ticks in [0, 601] {
        wire["multiwave"]["probes"][0]["hold_ticks"] = json!(ticks);
        assert!(!valid(&wire));
    }

    let mut quartermaster = fixture();
    quartermaster["schema_version"] = json!(2);
    quartermaster["max_ticks"] = json!(18000);
    quartermaster["investment_policy"] = json!({"behavior": "greedy", "seed": 1});
    quartermaster["multiwave"] =
        json!({"probes": [{"layer": "quartermaster", "tick": 6000, "action": 1}, null]});
    assert!(valid(&quartermaster));
    quartermaster["multiwave"]["probes"][0]["hold_ticks"] = json!(600);
    assert!(!valid(&quartermaster));
}

#[test]
fn v2_proves_the_full_investment_cadence_against_its_own_trace_bound() {
    let mut wire = fixture();
    wire["adaptive_economy"]["interval_ticks"] = json!(30);
    wire["investment_policy"] = json!({"behavior": "greedy", "seed": 1});
    wire["max_ticks"] = json!(9000);
    assert!(!valid(&wire));
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    assert!(valid(&wire));
    wire["adaptive_economy"]["interval_ticks"] = json!(10);
    assert!(!valid(&wire));
}

#[test]
fn an_explicit_demand_mode_requires_at_least_one_strategy_service() {
    let mut wire = fixture();
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    wire["multiwave"] = json!({"strategy_demand_only": true});
    assert!(!valid(&wire));
}

#[test]
fn full_posture_probe_requires_v2_identity_and_matching_checkpoint() {
    let mut wire: Value = serde_json::from_str(include_str!(
        "../../../examples/bar-opening/strategic-supply-v1/normal.json"
    ))
    .unwrap();
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    wire["multiwave"] = json!({
        "strategy_audit_tick": 6000,
        "probes": [{"layer": "strategy_full", "tick": 6000, "action": 1}, null]
    });
    assert!(!valid(&wire));
    wire["macro_strategy_per_side"][0]["posture_policy"] =
        json!(ach_core::strategy_policy::identity_model_v2().unwrap());
    assert!(valid(&wire));
    wire["multiwave"]["strategy_audit_tick"] = json!(6001);
    assert!(!valid(&wire));
    wire["multiwave"]["strategy_audit_tick"] = json!(6000);
    wire["multiwave"]["strategy_demand_only"] = json!(true);
    assert!(!valid(&wire));
}

#[test]
fn wave2_caps_require_schema2_a_side_economy_and_bounded_increases() {
    let mut wire = fixture();
    let limits = json!({
        "max_expansions": 6,
        "max_defenses": 8,
        "max_power_topups": 4
    });
    wire["multiwave"] = json!({"wave2_investment_limits": [limits.clone(), null]});
    assert!(!valid(&wire));
    wire["schema_version"] = json!(2);
    wire["max_ticks"] = json!(18000);
    assert!(valid(&wire));
    for (field, value) in [
        ("max_expansions", 5),
        ("max_expansions", 13),
        ("max_defenses", 9),
        ("max_power_topups", 9),
    ] {
        let mut invalid = limits.clone();
        invalid[field] = json!(value);
        wire["multiwave"]["wave2_investment_limits"][0] = invalid;
        assert!(!valid(&wire), "{field} = {value}");
    }
    let mut unchanged = limits.clone();
    unchanged["max_defenses"] = json!(3);
    wire["multiwave"]["wave2_investment_limits"][0] = unchanged;
    assert!(!valid(&wire));

    wire["multiwave"]["wave2_investment_limits"][0] = limits;
    let economy = std::mem::take(&mut wire["adaptive_economy"]);
    wire["adaptive_economy_per_side"] = json!([null, economy.clone()]);
    assert!(!valid(&wire));
    wire["adaptive_economy_per_side"] = json!([economy, null]);
    assert!(valid(&wire));
}
