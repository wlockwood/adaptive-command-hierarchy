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
