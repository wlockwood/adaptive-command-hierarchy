//! Production feature and checkpoint contract, not a native rollout.
use ach_core::{
    opening_investment::{ACTION_NAMES, INPUT_NAMES, INVESTMENT_SCHEMA},
    policy::DensePolicy,
};
use ach_train::opening_ppo::*;
fn policy(value: bool) -> DensePolicy {
    DensePolicy::zeroed(
        INVESTMENT_SCHEMA,
        INPUT_NAMES.iter().map(|n| n.to_string()).collect(),
        if value {
            vec!["value".into()]
        } else {
            ACTION_NAMES.iter().map(|n| n.to_string()).collect()
        },
        0,
    )
    .unwrap()
}
fn state() -> OpeningPpoState {
    let mut s = OpeningPpoState::new(
        OpeningPpoConfig::new("boundary-v1"),
        policy(false),
        policy(true),
        4,
        7,
    )
    .unwrap();
    s.budget_mut().reserve(4).unwrap();
    s
}
fn episode() -> OpeningEpisode {
    OpeningEpisode {
        episode_id: "e".into(),
        pair_key: "p".into(),
        side: 0,
        horizon_ticks: 9000,
        decision_interval_ticks: 90,
        actor_update_index: 0,
        feature_schema: INVESTMENT_SCHEMA.into(),
        action_names: ACTION_NAMES.iter().map(|n| n.to_string()).collect(),
        reward_contract: "boundary-v1".into(),
        reward: Some(1.),
        rejected_orders: 0,
        unresolved_jobs: 0,
        steps: vec![OpeningStep {
            side: 0,
            tick: 90,
            inputs: vec![0.; INPUT_NAMES.len()],
            mask: [true, true, false, false],
            action: 1,
            log_probability: -(2_f32).ln(),
            behavior: DecisionBehavior::Sampled,
        }],
    }
}
fn refs() -> ReferenceCache {
    let mut r = ReferenceCache::default();
    r.insert(PairedReference {
        pair_key: "p".into(),
        side: 0,
        horizon_ticks: 9000,
        decision_interval_ticks: 90,
        reward_contract: "boundary-v1".into(),
        reward: Some(0.),
        rejected_orders: 0,
        unresolved_jobs: 0,
    })
    .unwrap();
    r
}
#[test]
fn production_checkpoint_rejects_wrong_input_names_even_with_matching_shape() {
    let mut actor = policy(false);
    let mut critic = policy(true);
    actor.input_names[0] = "enemy_stock".into();
    critic.input_names = actor.input_names.clone();
    assert!(
        OpeningPpoState::new(OpeningPpoConfig::new("boundary-v1"), actor, critic, 4, 7).is_err()
    );
}
#[test]
fn normalized_inputs_outside_the_opening_contract_refuse_atomically() {
    let mut s = state();
    let before = s.to_json().unwrap();
    let mut e = episode();
    e.steps[0].inputs[0] = 1.01;
    assert!(s.update(&[e], &refs()).is_err());
    assert_eq!(s.to_json().unwrap(), before);
}
#[test]
fn checkpoint_update_index_cannot_exceed_completed_episode_budget() {
    let mut v: serde_json::Value = serde_json::from_str(&state().to_json().unwrap()).unwrap();
    v["updates"] = u64::MAX.into();
    assert!(OpeningPpoState::from_json(&v.to_string()).is_err());
}
#[test]
fn checkpoint_negative_adam_variance_is_refused_before_continuation() {
    let mut v: serde_json::Value = serde_json::from_str(&state().to_json().unwrap()).unwrap();
    v["actor_optimizer"]["second_moment"][0] = (-1.).into();
    assert!(OpeningPpoState::from_json(&v.to_string()).is_err());
}
#[test]
fn finite_opening_rollout_tail_is_accepted_and_moves_the_rewarded_actor_class() {
    let mut actor = policy(false);
    let stride = INPUT_NAMES.len() + 1;
    actor.parameters[stride] = -120.;
    let mut s = OpeningPpoState::new(
        OpeningPpoConfig::new("boundary-v1"),
        actor,
        policy(true),
        1,
        7,
    )
    .unwrap();
    s.budget_mut().reserve(1).unwrap();
    let mut e = episode();
    let logits =
        ach_core::opening_investment::model_logits_f64(s.actor(), &e.steps[0].inputs).unwrap();
    let lp = ach_core::opening_investment::masked_log_probabilities_f64(&logits, &e.steps[0].mask)
        .unwrap()[1];
    assert!(lp.is_finite());
    e.steps[0].log_probability = lp as f32;
    let before = s.actor().parameters[stride];
    let report = s.update(&[e], &refs()).unwrap();
    assert!(report.actor_optimizer_steps > 0);
    assert!(report.approx_kl.is_finite());
    assert!(s.actor().parameters[stride] > before);
}

#[test]
fn trusted_training_matches_checked_updates_across_minibatches_and_epochs() {
    use ach_train::gradient::{Adam, ppo_loss_and_gradient_precise, value_loss_and_gradient};

    let mut config = OpeningPpoConfig::new("boundary-v1");
    config.advantage_scale = 2.0;
    config.entropy_coefficient = 0.04;
    config.epochs = 3;
    config.minibatch_size = 1;
    let mut actor = policy(false);
    let mut critic = policy(true);
    let mut actor_optimizer = Adam::new(actor.parameters.len());
    let mut critic_optimizer = Adam::new(critic.parameters.len());
    let mut s = OpeningPpoState::new(config.clone(), actor.clone(), critic.clone(), 1, 7).unwrap();
    s.budget_mut().reserve(1).unwrap();
    let mut e = episode();
    e.reward = Some(3.0);
    e.steps[0].inputs[0] = 0.25;
    let mut second = e.steps[0].clone();
    second.tick += 90;
    e.steps.push(second);
    let mut references = ReferenceCache::default();
    references
        .insert(PairedReference {
            pair_key: "p".into(),
            side: 0,
            horizon_ticks: 9000,
            decision_interval_ticks: 90,
            reward_contract: "boundary-v1".into(),
            reward: Some(1.0),
            rejected_orders: 0,
            unresolved_jobs: 0,
        })
        .unwrap();
    // Identical decisions make shuffle order irrelevant. Hand-derived targets:
    // actor advantage (3 - 1) / 2 = 1; critic return 3 / 2 = 1.5.
    for _ in 0..config.epochs {
        for step in &e.steps {
            let (_, gradient) = ppo_loss_and_gradient_precise(
                &actor,
                &step.inputs,
                &step.mask,
                step.action,
                step.log_probability,
                1.0,
                config.clip,
                config.entropy_coefficient,
            )
            .unwrap();
            actor_optimizer
                .update(
                    &mut actor.parameters,
                    &gradient,
                    config.actor_learning_rate,
                    config.max_grad_norm,
                )
                .unwrap();
        }
        for step in &e.steps {
            let (_, gradient) = value_loss_and_gradient(&critic, &step.inputs, 1.5).unwrap();
            critic_optimizer
                .update(
                    &mut critic.parameters,
                    &gradient,
                    config.critic_learning_rate,
                    config.max_grad_norm,
                )
                .unwrap();
        }
    }
    let report = s.update(&[e], &references).unwrap();
    assert_eq!(report.actor_optimizer_steps, 6);
    assert_eq!(report.critic_optimizer_steps, 6);
    assert_eq!(s.actor().parameters, actor.parameters);
    assert_eq!(s.critic().parameters, critic.parameters);
}
