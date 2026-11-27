use ach_core::opening_investment::{self, ACTION_COUNT, INPUT_NAMES, INVESTMENT_SCHEMA};
use ach_train::native_retention::NativeRetention;
use serde_json::{Value, json};

fn defense_witness() -> Value {
    let mut inputs = vec![0.0; INPUT_NAMES.len()];
    inputs[INPUT_NAMES
        .iter()
        .position(|name| *name == "baseline_llt")
        .unwrap()] = 1.0;
    json!({"inputs": inputs, "mask": [true, false, false, true], "teacher_action": 3})
}

fn parse(witness: Value) -> Result<NativeRetention, String> {
    let bytes = serde_json::to_vec(&json!({
        "schema": "ach-native-policy-retention-v1",
        "feature_schema": INVESTMENT_SCHEMA,
        "witnesses": [witness],
    }))
    .unwrap();
    NativeRetention::parse(&bytes, INVESTMENT_SCHEMA, INPUT_NAMES.len(), ACTION_COUNT)
}

#[test]
fn accepts_identity_but_rejects_a_greedy_defer_and_ignores_masked_logits() {
    let gate = parse(defense_witness()).unwrap();
    let model = opening_investment::identity_model().unwrap();
    assert_eq!(gate.count(), 1);
    assert!(
        gate.accepts(&model, opening_investment::model_logits_f64)
            .unwrap()
    );
    // A masked action can rank above every legal action.
    assert!(
        gate.accepts(&model, |_, _| Ok(vec![0., 99., 99., 1.]))
            .unwrap()
    );
    // The native masked greedy actor breaks ties in action order.
    assert!(
        !gate
            .accepts(&model, |_, _| Ok(vec![1., 0., 0., 1.]))
            .unwrap()
    );
    assert!(
        !gate
            .accepts(&model, |_, _| Ok(vec![2., 0., 0., 1.]))
            .unwrap()
    );
}

#[test]
fn refuses_unknown_schema_or_illegal_and_incomplete_observations() {
    let mut witness = defense_witness();
    witness["teacher_action"] = json!(2);
    assert!(parse(witness).is_err());
    let mut witness = defense_witness();
    witness["inputs"] = json!([0.0]);
    assert!(parse(witness).is_err());
    let mut witness = defense_witness();
    witness["mask"] = json!([false, true, false, true]);
    assert!(parse(witness).is_err());
    let bytes = br#"{"schema":"unknown","feature_schema":"other","witnesses":[]}"#;
    assert!(
        NativeRetention::parse(bytes, INVESTMENT_SCHEMA, INPUT_NAMES.len(), ACTION_COUNT).is_err()
    );
}
