//! Pure opening configuration/preparation; no World or native episode.
use ach_minibar::opening::{OpeningConfig, prepare_opening};
use serde_json::{Value, json};

fn baseline() -> OpeningConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config.continued_production = false;
    config
}

fn scoped() -> Value {
    let mut wire = serde_json::to_value(baseline()).unwrap();
    let economy = wire["adaptive_economy"].take();
    wire["adaptive_economy_per_side"] = json!([economy, null]);
    wire["macro_strategy_per_side"] = json!([{"assignment":"economy_first"}, null]);
    wire
}

#[test]
fn absent_macro_option_preserves_legacy_wire_and_prepared_program() {
    let config = baseline();
    let wire = serde_json::to_value(&config).unwrap();
    assert!(wire.get("macro_strategy_per_side").is_none());
    let mut explicit = wire.clone();
    explicit["macro_strategy_per_side"] = Value::Null;
    let other: OpeningConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(serde_json::to_value(&other).unwrap(), wire);
    assert_eq!(
        serde_json::to_value(prepare_opening(&config).unwrap().preview()).unwrap(),
        serde_json::to_value(prepare_opening(&other).unwrap().preview()).unwrap()
    );
}

#[test]
fn explicit_candidate_scope_does_not_enable_the_fixed_opponent() {
    let config: OpeningConfig = serde_json::from_value(scoped()).unwrap();
    config.validate().unwrap();
    assert!(config.macro_for(0).is_some());
    assert!(config.macro_for(1).is_none());
    assert!(config.macro_for(2).is_none());
    assert!(config.economy_for(1).is_none());
    let output = prepare_opening(&config).unwrap();
    assert_eq!(output.preview().sides.len(), 2);
}

#[test]
fn macro_requires_real_side_local_economy_and_both_peer_services() {
    for (key, value) in [
        ("builder_work", json!(false)),
        ("operations", json!(false)),
        ("adaptive_economy_per_side", json!([null, null])),
    ] {
        let mut wire = scoped();
        wire[key] = value;
        let config: OpeningConfig = serde_json::from_value(wire).unwrap();
        assert!(config.validate().is_err(), "invalid peer setting {key}");
    }
}

#[test]
fn macro_rejects_malformed_config_and_unscoped_investment_selector() {
    for bad in [
        json!([{"decision_interval_ticks":0}, null]),
        json!([{"assignment":"economy_first", "unknown":true}, null]),
        json!([null]),
    ] {
        let mut wire = scoped();
        wire["macro_strategy_per_side"] = bad;
        match serde_json::from_value::<OpeningConfig>(wire) {
            Ok(config) => assert!(config.validate().is_err()),
            Err(_) => {}
        }
    }
    let mut wire = scoped();
    wire["investment_policy"] = json!({"behavior":"greedy", "seed":1});
    let config: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(config.validate().is_err());
}
