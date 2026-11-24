use ach_core::CoreError;
use ach_core::policy::DensePolicy;

#[test]
fn hidden_policy_inference_uses_documented_flat_parameter_layout() {
    // Hidden row: [bias, input weights]. Output rows: [bias, hidden weights].
    let policy = DensePolicy {
        schema_version: 1,
        feature_schema: "test-v1".into(),
        input_names: vec!["x".into()],
        action_names: vec!["left".into(), "right".into()],
        hidden: 1,
        parameters: vec![0.0, 0.5, 1.0, 2.0, -1.0, 4.0],
    };

    let h = 0.5_f32.tanh();
    let logits = policy.logits(&[1.0]).unwrap();
    assert!((logits[0] - (1.0 + 2.0 * h)).abs() < 1e-6);
    assert!((logits[1] - (-1.0 + 4.0 * h)).abs() < 1e-6);
}

#[test]
fn linear_policy_masks_actions_and_breaks_ties_by_first_index() {
    let mut policy = DensePolicy::zeroed(
        "test-v1",
        vec!["x".into()],
        vec!["first".into(), "second".into(), "third".into()],
        0,
    )
    .unwrap();
    // Each linear output is [bias, x weight].
    policy.parameters = vec![2.0, 0.0, 2.0, 0.0, 3.0, 0.0];
    assert_eq!(policy.choose(&[4.0], &[true, true, false]), Ok(0));
    assert_eq!(policy.choose(&[4.0], &[false, true, false]), Ok(1));
    assert_eq!(
        policy.choose(&[4.0], &[false, false, false]),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn checkpoint_json_round_trip_is_exact_and_validated() {
    let mut policy = DensePolicy::zeroed(
        "platoon-features-v1",
        vec!["distance".into(), "health".into()],
        vec!["direct".into(), "screen".into()],
        2,
    )
    .unwrap();
    policy.parameters[0] = 0.25;
    policy.parameters[7] = -0.5;

    let json = policy.to_json().unwrap();
    let loaded = DensePolicy::from_json(&json).unwrap();
    assert_eq!(loaded, policy);
    assert_eq!(loaded.to_json().unwrap(), json);
}

#[test]
fn malformed_dimensions_nonfinite_values_and_unknown_versions_are_rejected() {
    let mut policy = DensePolicy::zeroed("schema", vec!["x".into()], vec!["go".into()], 0).unwrap();
    policy.parameters.pop();
    assert_eq!(policy.validate(), Err(CoreError::InvalidInput));

    let mut policy = DensePolicy::zeroed("schema", vec!["x".into()], vec!["go".into()], 0).unwrap();
    policy.parameters[0] = f32::INFINITY;
    assert_eq!(policy.validate(), Err(CoreError::InvalidInput));
    assert_eq!(policy.to_json(), Err(CoreError::InvalidInput));

    let unsupported = r#"{"schema_version":7,"feature_schema":"s","input_names":["x"],"action_names":["go"],"hidden":0,"parameters":[0.0,0.0]}"#;
    assert_eq!(
        DensePolicy::from_json(unsupported),
        Err(CoreError::UnsupportedSchema)
    );
    assert_eq!(
        DensePolicy::from_json("not json"),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn invalid_names_schema_and_input_vectors_are_rejected() {
    let mut policy = DensePolicy::zeroed("schema", vec!["x".into()], vec!["go".into()], 0).unwrap();
    assert_eq!(policy.logits(&[]), Err(CoreError::InvalidInput));
    assert_eq!(policy.logits(&[f32::NAN]), Err(CoreError::InvalidInput));

    policy.action_names.push("go".into());
    assert_eq!(policy.validate(), Err(CoreError::InvalidInput));
    assert_eq!(
        DensePolicy::zeroed(" ", vec!["x".into()], vec!["go".into()], 0),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(
        DensePolicy::zeroed("schema", vec!["x".into()], vec!["".into()], 0),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn large_hidden_layers_64_and_128_validate_evaluate_and_roundtrip_json() {
    for hidden in [64_usize, 128] {
        let input_names: Vec<String> = (0..92).map(|i| format!("in_{i}")).collect();
        let action_names: Vec<String> = (0..4).map(|i| format!("act_{i}")).collect();
        let mut policy =
            DensePolicy::zeroed("large-hidden-test", input_names, action_names, hidden).unwrap();
        for (i, param) in policy.parameters.iter_mut().enumerate() {
            *param = (((i % 29) as f32) - 14.0) * 0.015;
        }
        policy.validate().unwrap();
        let inputs: Vec<f32> = (0..92).map(|i| ((i as f32) - 45.0) * 0.02).collect();
        let logits = policy.logits(&inputs).unwrap();
        assert_eq!(logits.len(), 4);
        assert!(logits.iter().all(|v| v.is_finite()));
        let chosen = policy.choose(&inputs, &[false, true, true, false]).unwrap();
        assert!(chosen == 1 || chosen == 2);

        let json = policy.to_json().unwrap();
        let decoded = DensePolicy::from_json(&json).unwrap();
        assert_eq!(decoded, policy);
        assert_eq!(decoded.logits(&inputs).unwrap(), logits);
    }
}
