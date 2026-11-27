//! Pure preparation/validation: zero Worlds, including the opponent's queue.
use ach_minibar::opening::{OpeningConfig, prepare_opening};
use serde_json::{Value, json};

fn baseline() -> OpeningConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/strategic-v1/normal-economy.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config
}
fn wire(enabled: bool) -> Value {
    let mut value = serde_json::to_value(baseline()).unwrap();
    value["macro_strategy_per_side"][0]["feasible_supply"] = json!(enabled);
    value
}
#[test]
fn feasible_supply_preserves_bootstrap_and_fixed_opponent_exactly() {
    let old = prepare_opening(&baseline()).unwrap();
    let config: OpeningConfig = serde_json::from_value(wire(true)).expect("explicit feasible supply must be supported");
    config.validate().unwrap();
    let prepared = prepare_opening(&config).unwrap();
    let a = &old.preview().sides;
    let b = &prepared.preview().sides;
    assert_eq!(a[0].required_initial_jobs, b[0].required_initial_jobs);
    assert_eq!(serde_json::to_value(&a[0].bootstrap_jobs).unwrap(), serde_json::to_value(&b[0].bootstrap_jobs).unwrap());
    assert_eq!(b[0].host_jobs.len(), b[0].bootstrap_jobs.len(), "only new discretionary supply is dynamic");
    assert!(a[0].host_jobs.len() > a[0].bootstrap_jobs.len());
    assert_eq!(serde_json::to_value(&a[1]).unwrap(), serde_json::to_value(&b[1]).unwrap());
}
#[test]
fn explicit_off_preserves_wire_and_preparation() {
    let base = baseline();
    let off: OpeningConfig = serde_json::from_value(wire(false)).unwrap();
    assert_eq!(serde_json::to_value(&off).unwrap(), serde_json::to_value(&base).unwrap());
    assert_eq!(serde_json::to_value(prepare_opening(&off).unwrap().preview()).unwrap(),
               serde_json::to_value(prepare_opening(&base).unwrap().preview()).unwrap());
}
#[test]
fn feasible_supply_refuses_disabled_continuation() {
    let mut value = wire(true);
    value["continued_production"] = json!(false);
    let config: OpeningConfig = serde_json::from_value(value).unwrap();
    let error = config.validate().unwrap_err();
    assert!(error.0.contains("feasible supply requires continued_production"), "{error}");
}

#[test]
fn observed_delivery_requires_feasible_supply_and_omits_default_off() {
    let original = serde_json::to_value(baseline()).unwrap();
    assert!(original.get("observed_capability_delivery").is_none());
    let mut invalid = original;
    invalid["observed_capability_delivery"] = json!(true);
    let config: OpeningConfig = serde_json::from_value(invalid).unwrap();
    assert!(config.validate().unwrap_err().0.contains("requires feasible supply"));
    let mut enabled = wire(true);
    enabled["observed_capability_delivery"] = json!(true);
    let config: OpeningConfig = serde_json::from_value(enabled).unwrap();
    config.validate().unwrap();
}

#[test]
fn surplus_reserve_reuse_is_opt_in_and_requires_observed_delivery() {
    let mut value = wire(true);
    assert!(value.get("reuse_surplus_reserve").is_none());
    value["reuse_surplus_reserve"] = json!(true);
    let config: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    assert!(config.validate().unwrap_err().0.contains("requires observed capability delivery"));
    value["observed_capability_delivery"] = json!(true);
    let config: OpeningConfig = serde_json::from_value(value).unwrap();
    config.validate().unwrap();
}

#[test]
fn surplus_operations_poll_requires_explicit_reuse_and_an_actor() {
    let mut value = wire(true);
    assert!(value.get("poll_operations_on_surplus").is_none());
    value["poll_operations_on_surplus"] = json!(true);
    value["observed_capability_delivery"] = json!(true);
    let validate = |value: &Value| {
        serde_json::from_value::<OpeningConfig>(value.clone())
            .unwrap()
            .validate()
    };
    assert!(
        validate(&value)
            .unwrap_err()
            .0
            .contains("require reserve reuse")
    );
    value["reuse_surplus_reserve"] = json!(true);
    assert!(
        validate(&value)
            .unwrap_err()
            .0
            .contains("and an Operations policy")
    );
    value["operations_policy_per_side"] =
        json!([ach_core::operations_policy::identity_model().unwrap(), null]);
    validate(&value).unwrap();
}

#[test]
fn learned_operations_is_side_scoped_and_validates_the_checkpoint() {
    let model = ach_core::operations_policy::identity_model().unwrap();
    let mut value = wire(true);
    assert!(value.get("operations_policy_per_side").is_none());
    value["operations_policy_per_side"] = json!([null, model]);
    let config: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    assert!(config.validate().unwrap_err().0.contains("side1"));
    value["operations_policy_per_side"] = json!([model, null]);
    let config: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    config.validate().unwrap();
    assert_eq!(serde_json::to_value(config).unwrap(), value);
    value["operations_policy_per_side"][0]["feature_schema"] = json!("wrong-schema");
    assert!(serde_json::from_value::<OpeningConfig>(value).unwrap().validate().is_err());
}
