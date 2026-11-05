use ach_core::{opening_investment::*, platoon_policy::PolicyBehavior};
use ach_train::gradient::{ppo_loss_and_gradient_precise, supervised_loss_and_gradient};

fn context() -> InvestmentContext {
    serde_json::from_value(serde_json::json!({
        "side": 0, "tick": 0, "horizon_ticks": 1,
        "stocks": {"metal":0.0,"energy":0.0},
        "capacity": {"metal":0.0,"energy":0.0},
        "income": {"metal":0.0,"energy":0.0},
        "upkeep": {"metal":0.0,"energy":0.0},
        "committed": {"metal":0.0,"energy":0.0},
        "remaining_authorization": {"metal":0.0,"energy":0.0},
        "expected_wind":0.0,"wind_allowed":true,
        "active_builders":0,"idle_builders":0,"mex_count":0,"power_count":0,
        "llt_count":0,"factory_count":0,"combat_units":0,"current_contacts":0,
        "contacts_near_assets":0,"commander_health_fraction":1.0,
        "offers":[{"class":"mex","source_cost":{"metal":0.0,"energy":0.0},
            "expected_return":0.0,"travel_seconds":0.0,"escort_value":0.0,
            "site_status":"home_clear"}]
    }))
    .unwrap()
}

#[test]
fn opening_rollout_and_learner_agree_despite_f32_cancellation() {
    let mut model = zeroed_model(0).unwrap();
    // Both named features are exactly one. f32 accumulation loses the +1.
    model.parameters[0] = 100_000_000.0;
    model.parameters[1 + 12] = 1.0; // wind_allowed
    model.parameters[1 + 24] = -100_000_000.0; // baseline_mex
    let decision = decide(
        &model,
        &context(),
        PolicyBehavior::Greedy,
        &mut InvestmentRng::new(1),
    )
    .unwrap();
    assert_eq!(model.logits(&decision.inputs).unwrap()[0], 0.0);
    assert_eq!(decision.logits[0], 1.0);
    assert_eq!(decision.action, ACTION_DEFER);
    let (learner_loss, _) =
        supervised_loss_and_gradient(&model, &decision.inputs, &decision.mask, decision.action)
            .unwrap();
    let core_logp =
        masked_log_probabilities_f64(&decision.logits, &decision.mask).unwrap()[decision.action];
    assert_eq!(core_logp, -learner_loss);
    assert_eq!(decision.log_probability, core_logp as f32);
    decision.validate().unwrap();
}

#[test]
fn opening_hidden_activations_and_output_logits_preserve_learner_precision() {
    let mut model = zeroed_model(1).unwrap();
    model.parameters[0] = 100_000_000.0;
    model.parameters[1 + 12] = 1.0;
    model.parameters[1 + 24] = -100_000_000.0;
    let output = FEATURE_COUNT + 1;
    model.parameters[output] = -76_159_416.0;
    model.parameters[output + 1] = 100_000_000.0;
    let decision = decide(
        &model,
        &context(),
        PolicyBehavior::Teacher,
        &mut InvestmentRng::new(1),
    )
    .unwrap();
    assert_eq!(
        decision.logits[0],
        -76_159_416.0 + 100_000_000.0 * 1.0_f64.tanh()
    );
    let (learner_loss, _) =
        supervised_loss_and_gradient(&model, &decision.inputs, &decision.mask, ACTION_MEX).unwrap();
    let core_logp =
        masked_log_probabilities_f64(&decision.logits, &decision.mask).unwrap()[ACTION_MEX];
    assert_eq!(core_logp, -learner_loss);
    decision.validate().unwrap();
}

#[test]
fn precise_ppo_keeps_finite_minus_120_tail_trainable() {
    let mut model = zeroed_model(0).unwrap();
    let row = FEATURE_COUNT + 1;
    model.parameters[ACTION_MEX * row] = -120.0;
    let inputs = investment_features(&context()).unwrap();
    let mask = [true, true, false, false];
    let (loss, gradient) =
        ppo_loss_and_gradient_precise(&model, &inputs, &mask, ACTION_MEX, -120.0, 1.0, 0.2, 0.0)
            .unwrap();
    assert_eq!(loss, -1.0);
    assert_eq!(gradient[ACTION_MEX * row], -1.0);
    assert_eq!(gradient[ACTION_DEFER * row], 1.0);
    assert!(gradient[2 * row..].iter().all(|g| *g == 0.0));
    assert!(gradient.iter().all(|g| g.is_finite()));
    let (entropy_loss, entropy_gradient) =
        ppo_loss_and_gradient_precise(&model, &inputs, &mask, ACTION_MEX, -120.0, 1.0, 0.2, 0.01)
            .unwrap();
    assert!(entropy_loss.is_finite());
    assert!(entropy_gradient.iter().all(|g| g.is_finite()));
    assert_eq!(entropy_gradient[ACTION_MEX * row], -1.0);
}
