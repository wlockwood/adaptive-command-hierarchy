use ach_core::operations_policy::{
    ACTION_COUNT, ACTION_DEFEND_URGENT, ACTION_DEFER, ACTION_NAMES, ACTION_RAID_PRIMARY,
    ACTION_RECON, FEATURE_COUNT, OPERATIONS_POLICY_SCHEMA, OperationsRng, identity_model,
    new_model,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_train::operations_ppo::{
    OperationsEpisode, OperationsPpoConfig, OperationsPpoState, OperationsStep,
    evaluate_tabletop_suite, simulate_tabletop_episode, standard_tabletop_suite,
};

#[test]
fn validates_episodes_and_rejects_mismatched_log_probs_or_masks() {
    let model = new_model(16, 11).unwrap();
    let cfg = OperationsPpoConfig::new("ops-tabletop-v1");
    let mut state = OperationsPpoState::new_from_actor(cfg, model, 64, 9).unwrap();
    let suite = standard_tabletop_suite();
    let mut rng = OperationsRng::new(100);

    let valid = simulate_tabletop_episode(
        &suite[0],
        state.actor(),
        PolicyBehavior::Sampled,
        &mut rng,
        "ep-valid",
        "ops-tabletop-v1",
        state.updates(),
    )
    .unwrap();

    // Tampered log probability must be rejected atomically without spending budget or mutating actor.
    let mut bad_lp = valid.clone();
    if let Some(step) = bad_lp.steps.iter_mut().find(|s| s.actor_eligible()) {
        step.log_probability -= 0.5;
    }
    state.budget_mut().reserve(1).unwrap();
    let before_actor = state.actor().clone();
    assert!(state.update(&[bad_lp]).is_err());
    assert_eq!(state.actor(), &before_actor);
    assert_eq!(state.updates(), 0);

    // Masked action must be rejected.
    let mut bad_mask = OperationsEpisode {
        episode_id: "ep-bad-mask".into(),
        scenario_id: "s".into(),
        horizon_ticks: 300,
        decision_interval_ticks: 150,
        actor_update_index: 0,
        feature_schema: OPERATIONS_POLICY_SCHEMA.into(),
        action_names: ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        reward_contract: "ops-tabletop-v1".into(),
        total_reward: Some(0.0),
        steps: vec![OperationsStep {
            tick: 0,
            inputs: vec![0.0; FEATURE_COUNT],
            mask: [true, false, false, false, false],
            action: ACTION_RAID_PRIMARY,
            log_probability: 0.0,
            behavior: PolicyBehavior::Sampled,
            step_reward: 0.0,
        }],
    };
    assert!(state.update(&[bad_mask.clone()]).is_err());
    bad_mask.steps[0].mask = [false; ACTION_COUNT];
    bad_mask.steps[0].action = ACTION_DEFER;
    assert!(state.update(&[bad_mask]).is_err());

    // Valid update succeeds and advances updates & completed budget.
    let report = state.update(&[valid]).unwrap();
    assert_eq!(report.update_index, 0);
    assert_eq!(report.episodes, 1);
    assert_eq!(state.updates(), 1);
    assert_eq!(state.budget().completed(), 1);
}

#[test]
fn tabletop_ppo_improves_from_random_xavier_across_all_four_regimes() {
    let suite = standard_tabletop_suite();
    let contract = "ops-tabletop-v1";
    let init_actor = new_model(32, 7).unwrap();
    let initial_score = evaluate_tabletop_suite(&init_actor, &suite, contract).unwrap();

    let mut cfg = OperationsPpoConfig::new(contract);
    cfg.actor_learning_rate = 0.005;
    cfg.critic_learning_rate = 0.01;
    cfg.entropy_coefficient = 0.025;
    cfg.epochs = 4;
    cfg.minibatch_size = 32;
    cfg.max_episodes_per_update = 64;

    let iterations = 60_usize;
    let rollouts_per_scenario = 6_usize;
    let batch_size = suite.len() * rollouts_per_scenario;
    let total_budget = (iterations * batch_size) as u64;

    let mut state = OperationsPpoState::new_from_actor(cfg, init_actor, total_budget, 42).unwrap();
    let mut rng = OperationsRng::new(12345);

    let mut best_score = initial_score;
    let mut best_actor = state.actor().clone();

    for iter in 0..iterations {
        state.budget_mut().reserve(batch_size as u64).unwrap();
        let mut batch = Vec::with_capacity(batch_size);
        for (sc_idx, sc) in suite.iter().enumerate() {
            for r in 0..rollouts_per_scenario {
                let ep = simulate_tabletop_episode(
                    sc,
                    state.actor(),
                    PolicyBehavior::Sampled,
                    &mut rng,
                    &format!("it{iter}-sc{sc_idx}-r{r}"),
                    contract,
                    state.updates(),
                )
                .unwrap();
                batch.push(ep);
            }
        }
        let report = state.update(&batch).unwrap();
        assert!(report.actor_loss.is_finite());
        assert!(report.critic_loss.is_finite());
        let eval_score = evaluate_tabletop_suite(state.actor(), &suite, contract).unwrap();
        if eval_score > best_score {
            best_score = eval_score;
            best_actor = state.actor().clone();
        }
    }

    let final_score = evaluate_tabletop_suite(state.actor(), &suite, contract).unwrap();
    let baseline_score = evaluate_tabletop_suite(&identity_model().unwrap(), &suite, contract).unwrap();
    assert!(
        best_score > initial_score + 0.5 && final_score > initial_score + 0.5,
        "expected strong tabletop PPO learning: initial={initial_score:.3}, final={final_score:.3}, best={best_score:.3}, baseline={baseline_score:.3}"
    );

    // Check regime-specific behaviors learned by best_actor:
    // 1. TwoFrontArbitration: defends urgent threatened factory at step 0.
    let ep_two_front = simulate_tabletop_episode(
        &suite[0],
        &best_actor,
        PolicyBehavior::Greedy,
        &mut OperationsRng::new(0),
        "verify-two-front",
        contract,
        0,
    )
    .unwrap();
    assert_eq!(
        ep_two_front.steps[0].action, ACTION_DEFEND_URGENT,
        "expected urgent defend first in two-front scenario"
    );

    // 2. RadarDiscoveryThenRaid: recons radar-only contact first, then raids once disclosed.
    let ep_radar = simulate_tabletop_episode(
        &suite[1],
        &best_actor,
        PolicyBehavior::Greedy,
        &mut OperationsRng::new(0),
        "verify-radar",
        contract,
        0,
    )
    .unwrap();
    assert_eq!(
        ep_radar.steps[0].action, ACTION_RECON,
        "expected recon first on radar-only contact"
    );
    assert!(
        ep_radar.steps[1..].iter().any(|s| s.action == ACTION_RAID_PRIMARY),
        "expected raid after recon disclosure"
    );

    // 3. ProducibleSupplyDelivery: requests supply on step 0 rather than deferring.
    let ep_supply = simulate_tabletop_episode(
        &suite[2],
        &best_actor,
        PolicyBehavior::Greedy,
        &mut OperationsRng::new(0),
        "verify-supply",
        contract,
        0,
    )
    .unwrap();
    assert!(
        matches!(ep_supply.steps[0].action, ACTION_DEFEND_URGENT | ACTION_RAID_PRIMARY),
        "expected capability request on producible shortfall, got {}",
        ep_supply.steps[0].action
    );

    // 4. UnaffordableOrLateDefer: defers rather than sending doomed/unaffordable requests.
    let ep_defer = simulate_tabletop_episode(
        &suite[3],
        &best_actor,
        PolicyBehavior::Greedy,
        &mut OperationsRng::new(0),
        "verify-defer",
        contract,
        0,
    )
    .unwrap();
    assert_eq!(
        ep_defer.steps[0].action, ACTION_DEFER,
        "expected defer on unaffordable trap scenario"
    );
}
