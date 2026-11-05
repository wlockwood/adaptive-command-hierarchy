use ach_minibar::opening::OpeningConfig;

fn base() -> serde_json::Value {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}
#[test]
fn teacher_instrumentation_is_opt_in_and_does_not_require_a_model_file() {
    let mut c = base();
    c["investment_policy"] = serde_json::json!({"behavior":"teacher","seed":17});
    let cfg: OpeningConfig = serde_json::from_value(c).unwrap();
    cfg.validate().unwrap();
}
#[test]
fn legacy_config_omits_the_optional_policy_after_roundtrip() {
    let c: OpeningConfig = serde_json::from_value(base()).unwrap();
    assert!(
        serde_json::to_value(c)
            .unwrap()
            .get("investment_policy")
            .is_none()
    );
}
#[test]
fn investment_policy_rejects_a_platoon_model_instead_of_silently_using_it() {
    let mut c = base();
    c["investment_policy"] = serde_json::json!({"behavior":"sampled","seed":17,
        "model":{"schema_version":1,"feature_schema":"ach-platoon-features-v3","input_names":["a"],
        "action_names":["direct","screen","pincer","regroup"],"hidden":0,"parameters":[0.,0.,0.,0.,0.,0.,0.,0.]}});
    let parsed = serde_json::from_value::<OpeningConfig>(c);
    assert!(parsed.is_err() || parsed.unwrap().validate().is_err());
}
