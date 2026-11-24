use ach_core::policy::DensePolicy;
use ach_train::gradient::{
    Adam, action_distribution, ppo_loss_and_gradient, supervised_loss_and_gradient,
    value_loss_and_gradient,
};

fn policy(hidden: usize, outputs: usize) -> DensePolicy {
    let mut model = DensePolicy::zeroed(
        "gradient-test-v1",
        vec!["x".into(), "y".into()],
        (0..outputs).map(|i| format!("a{i}")).collect(),
        hidden,
    )
    .unwrap();
    for (index, parameter) in model.parameters.iter_mut().enumerate() {
        *parameter = (index as f32 - 2.0) * 0.07;
    }
    model
}

#[test]
fn supervised_gradients_match_finite_differences_with_and_without_hidden_layer() {
    for hidden in [0, 2] {
        let model = policy(hidden, 3);
        let inputs = [0.37, -0.61];
        let mask = [true, false, true];
        let (loss, gradient) = supervised_loss_and_gradient(&model, &inputs, &mask, 2).unwrap();
        assert!(loss.is_finite());
        let objective = |candidate: &DensePolicy| {
            supervised_loss_and_gradient(candidate, &inputs, &mask, 2)
                .unwrap()
                .0
        };
        for (index, derivative) in gradient.iter().enumerate() {
            let epsilon = 1.0e-3;
            let mut plus = model.clone();
            plus.parameters[index] += epsilon;
            let mut minus = model.clone();
            minus.parameters[index] -= epsilon;
            let numeric = (objective(&plus) - objective(&minus)) / f64::from(2.0 * epsilon);
            assert!((numeric - f64::from(*derivative)).abs() < 2.5e-3);
        }
    }
}

#[test]
fn supervised_loss_and_gradient_remain_finite_when_target_probability_underflows_f32() {
    let mut model = DensePolicy::zeroed(
        "gradient-test-v1",
        vec!["x".into()],
        vec!["target".into(), "winner".into()],
        0,
    )
    .unwrap();
    model.parameters = vec![0.0, 0.0, 200.0, 0.0];
    let inputs = [0.0];
    let mask = [true, true];

    let (loss, gradient) = supervised_loss_and_gradient(&model, &inputs, &mask, 0).unwrap();

    assert!(loss.is_finite());
    assert!((loss - 200.0).abs() < 1.0e-10);
    assert_eq!(gradient, vec![-1.0, 0.0, 1.0, 0.0]);
    assert_eq!(action_distribution(&model, &inputs, &mask).unwrap()[0], 0.0);
}

#[test]
fn ppo_policy_and_entropy_gradients_match_finite_differences() {
    for hidden in [0, 2] {
        let model = policy(hidden, 3);
        let inputs = [0.4, -0.2];
        let mask = [true, false, true];
        let probability = action_distribution(&model, &inputs, &mask).unwrap()[2];
        let old_log_prob = probability.ln() - 0.08;
        let args = (2, old_log_prob, 0.7, 0.2, 0.13);
        let (_, analytic) = ppo_loss_and_gradient(
            &model, &inputs, &mask, args.0, args.1, args.2, args.3, args.4,
        )
        .unwrap();
        for (index, analytic_gradient) in analytic.iter().enumerate() {
            let epsilon = 1.0e-3;
            let mut plus = model.clone();
            plus.parameters[index] += epsilon;
            let mut minus = model.clone();
            minus.parameters[index] -= epsilon;
            let objective = |candidate: &DensePolicy| {
                ppo_loss_and_gradient(
                    candidate, &inputs, &mask, args.0, args.1, args.2, args.3, args.4,
                )
                .unwrap()
                .0
            };
            let numeric = (objective(&plus) - objective(&minus)) / f64::from(2.0 * epsilon);
            let tolerance = 3.0e-3_f64.max(numeric.abs() * 4.0e-3);
            assert!((numeric - f64::from(*analytic_gradient)).abs() < tolerance);
        }
    }
}

#[test]
fn ppo_clipped_branch_tracks_advantage_sign_and_single_action_has_zero_gradient() {
    let model = policy(0, 2);
    let inputs = [0.1, 0.3];
    let mask = [true, true];
    let probs = action_distribution(&model, &inputs, &mask).unwrap();
    let logp = probs[0].ln();
    let positive_clipped =
        ppo_loss_and_gradient(&model, &inputs, &mask, 0, logp - 0.5, 1.0, 0.2, 0.0)
            .unwrap()
            .1;
    let negative_unclipped =
        ppo_loss_and_gradient(&model, &inputs, &mask, 0, logp - 0.5, -1.0, 0.2, 0.0)
            .unwrap()
            .1;
    let negative_clipped =
        ppo_loss_and_gradient(&model, &inputs, &mask, 0, logp + 0.5, -1.0, 0.2, 0.0)
            .unwrap()
            .1;
    let positive_unclipped =
        ppo_loss_and_gradient(&model, &inputs, &mask, 0, logp + 0.5, 1.0, 0.2, 0.0)
            .unwrap()
            .1;
    assert!(positive_clipped.iter().all(|g| g.abs() < 1.0e-6));
    assert!(negative_clipped.iter().all(|g| g.abs() < 1.0e-6));
    assert!(negative_unclipped.iter().any(|g| g.abs() > 1.0e-5));
    assert!(positive_unclipped.iter().any(|g| g.abs() > 1.0e-5));
    let one_action = ppo_loss_and_gradient(&model, &inputs, &[false, true], 1, 0.0, 1.0, 0.2, 0.3)
        .unwrap()
        .1;
    assert!(one_action.iter().all(|g| g.abs() < 1.0e-6));
}

#[test]
fn value_gradients_cover_linear_and_hidden_networks() {
    for hidden in [0, 2] {
        let mut model = policy(hidden, 1);
        let inputs = [0.4, -0.25];
        let (loss, gradient) = value_loss_and_gradient(&model, &inputs, 0.8).unwrap();
        assert!(loss > 0.0);
        for (index, analytic_gradient) in gradient.iter().enumerate() {
            let epsilon = 1.0e-3;
            model.parameters[index] += epsilon;
            let plus = value_loss_and_gradient(&model, &inputs, 0.8).unwrap().0;
            model.parameters[index] -= 2.0 * epsilon;
            let minus = value_loss_and_gradient(&model, &inputs, 0.8).unwrap().0;
            model.parameters[index] += epsilon;
            let numeric = (plus - minus) / f64::from(2.0 * epsilon);
            assert!((numeric - f64::from(*analytic_gradient)).abs() < 2.0e-3);
        }
    }
}

#[test]
fn masked_softmax_and_invalid_targets_are_checked() {
    let model = policy(1, 3);
    let inputs = [0.2, -0.4];
    let probabilities = action_distribution(&model, &inputs, &[true, false, true]).unwrap();
    assert_eq!(probabilities[1], 0.0);
    assert!((probabilities.iter().sum::<f32>() - 1.0).abs() < 1.0e-6);
    assert!(action_distribution(&model, &inputs, &[false, false, false]).is_err());
    assert!(supervised_loss_and_gradient(&model, &inputs, &[true, false, true], 1).is_err());
    assert!(
        ppo_loss_and_gradient(&model, &inputs, &[true, false, true], 1, 0.0, 1.0, 0.2, 0.0)
            .is_err()
    );
    assert!(action_distribution(&model, &[f32::NAN, 0.0], &[true, true, true]).is_err());
}

#[test]
fn adam_checkpoint_resume_matches_and_descends_a_small_value_loss() {
    let mut parameters = [0.0_f32, 0.0, 0.0];
    let mut adam = Adam::new(parameters.len());
    let inputs = [1.0, 0.0];
    let make_model = |params: &[f32]| DensePolicy {
        schema_version: 1,
        feature_schema: "adam-test".into(),
        input_names: vec!["x".into(), "y".into()],
        action_names: vec!["value".into()],
        hidden: 0,
        parameters: params.to_vec(),
    };
    let initial_loss = value_loss_and_gradient(&make_model(&parameters), &inputs, 1.0)
        .unwrap()
        .0;
    for _ in 0..10 {
        let model = make_model(&parameters);
        let (_, gradient) = value_loss_and_gradient(&model, &inputs, 1.0).unwrap();
        adam.update(&mut parameters, &gradient, 0.1, 1.0).unwrap();
    }
    let before_resume = parameters;
    let saved = serde_json::to_vec(&adam).unwrap();
    let mut resumed: Adam = serde_json::from_slice(&saved).unwrap();
    let model = make_model(&parameters);
    let (_, gradient) = value_loss_and_gradient(&model, &inputs, 1.0).unwrap();
    let mut direct_parameters = parameters;
    let mut resumed_parameters = parameters;
    adam.update(&mut direct_parameters, &gradient, 0.1, 1.0)
        .unwrap();
    resumed
        .update(&mut resumed_parameters, &gradient, 0.1, 1.0)
        .unwrap();
    assert_eq!(direct_parameters, resumed_parameters);
    assert_eq!(adam, resumed);
    assert!(before_resume[1] > 0.0);
    let final_loss = value_loss_and_gradient(&make_model(&before_resume), &inputs, 1.0)
        .unwrap()
        .0;
    assert!(final_loss < initial_loss);
}

#[test]
fn hidden_64_ppo_and_value_gradients_match_finite_differences() {
    let mut model = policy(64, 4);
    for (index, parameter) in model.parameters.iter_mut().enumerate() {
        *parameter = (((index % 17) as f32) - 8.0) * 0.025;
    }
    let inputs = [0.4, -0.25];
    let mask = [true, false, true, true];
    let probability = action_distribution(&model, &inputs, &mask).unwrap()[2];
    let old_log_prob = probability.ln() - 0.05;
    let (_, ppo_analytic) =
        ppo_loss_and_gradient(&model, &inputs, &mask, 2, old_log_prob, 0.7, 0.2, 0.08).unwrap();

    let total = model.parameters.len();
    let step = (total / 16).max(1);
    let mut sample_indices: Vec<usize> = (0..total).step_by(step).take(16).collect();
    if *sample_indices.last().unwrap() != total - 1 {
        sample_indices.push(total - 1);
    }

    for &index in &sample_indices {
        let epsilon = 1.0e-3_f32;
        let mut plus = model.clone();
        plus.parameters[index] += epsilon;
        let mut minus = model.clone();
        minus.parameters[index] -= epsilon;
        let loss_plus =
            ppo_loss_and_gradient(&plus, &inputs, &mask, 2, old_log_prob, 0.7, 0.2, 0.08)
                .unwrap()
                .0;
        let loss_minus =
            ppo_loss_and_gradient(&minus, &inputs, &mask, 2, old_log_prob, 0.7, 0.2, 0.08)
                .unwrap()
                .0;
        let numeric = (loss_plus - loss_minus) / f64::from(2.0 * epsilon);
        let tolerance = 3.0e-3_f64.max(numeric.abs() * 4.0e-3);
        assert!(
            (numeric - f64::from(ppo_analytic[index])).abs() < tolerance,
            "ppo grad mismatch at {index}: numeric={numeric} analytic={}",
            ppo_analytic[index]
        );
    }

    let mut value_model = policy(64, 1);
    for (index, parameter) in value_model.parameters.iter_mut().enumerate() {
        *parameter = (((index % 13) as f32) - 6.0) * 0.03;
    }
    let (_, value_analytic) = value_loss_and_gradient(&value_model, &inputs, 0.8).unwrap();
    let v_total = value_model.parameters.len();
    let v_step = (v_total / 16).max(1);
    let v_indices: Vec<usize> = (0..v_total).step_by(v_step).take(16).collect();
    for &index in &v_indices {
        let epsilon = 1.0e-3_f32;
        value_model.parameters[index] += epsilon;
        let plus = value_loss_and_gradient(&value_model, &inputs, 0.8)
            .unwrap()
            .0;
        value_model.parameters[index] -= 2.0 * epsilon;
        let minus = value_loss_and_gradient(&value_model, &inputs, 0.8)
            .unwrap()
            .0;
        value_model.parameters[index] += epsilon;
        let numeric = (plus - minus) / f64::from(2.0 * epsilon);
        let tolerance = 3.0e-3_f64.max(numeric.abs() * 4.0e-3);
        assert!(
            (numeric - f64::from(value_analytic[index])).abs() < tolerance,
            "value grad mismatch at {index}: numeric={numeric} analytic={}",
            value_analytic[index]
        );
    }
}
