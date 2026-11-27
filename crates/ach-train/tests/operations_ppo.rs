use ach_core::operations_policy::{
    ACTION_COUNT, ACTION_DEFEND_URGENT, ACTION_DEFER, ACTION_NAMES, ACTION_RAID_PRIMARY,
    ACTION_RECON, FEATURE_COUNT, OPERATIONS_POLICY_SCHEMA, OperationsRng, identity_model,
    new_model,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_train::operations_ppo::{
    OperationsEpisode, OperationsPpoConfig, OperationsPpoState, OperationsStep,
    TabletopAdmissionOffer, TabletopAdmissionWindow, TabletopDeliveryOutcome,
    TabletopSupplyObjective, evaluate_tabletop_suite, simulate_tabletop_episode,
    standard_tabletop_suite,
};

#[test]
fn calibrated_delivery_keeps_realized_time_hidden_and_requires_on_time_assembly() {
    use ach_core::operations_policy::{INPUT_NAMES, zeroed_model};

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.max_steps = 8;
    scenario.raid.as_mut().unwrap().deadline_step = 6;
    scenario.assets.clear();
    scenario.supply_delivery_steps = 2;
    let mut actor = zeroed_model(0).unwrap();
    actor.parameters[ACTION_RAID_PRIMARY * (FEATURE_COUNT + 1)] = 16.0;
    let arrival = INPUT_NAMES
        .iter()
        .position(|&name| name == "recent_delivery_arrived")
        .unwrap();
    let run = |outcome| {
        let mut scenario = scenario.clone();
        scenario.realized_delivery = Some(outcome);
        simulate_tabletop_episode(
            &scenario,
            &actor,
            PolicyBehavior::Greedy,
            &mut OperationsRng::new(3),
            "delivery-test",
            "calibrated-test",
            0,
        )
        .unwrap()
    };
    let early = run(TabletopDeliveryOutcome::ReadyAfter(3));
    let exactly_at_deadline = run(TabletopDeliveryOutcome::ReadyAfter(6));
    let unobserved = run(TabletopDeliveryOutcome::NoReadyAssembly);

    assert_eq!(early.steps[0].action, ACTION_RAID_PRIMARY);
    assert_eq!(early.steps[0].step_reward, 0.0);
    assert_eq!(early.steps[..3], exactly_at_deadline.steps[..3]);
    assert_eq!(early.steps[..3], unobserved.steps[..3]);
    assert_eq!(early.steps[3].inputs[arrival], 1.0);
    for episode in [exactly_at_deadline, unobserved] {
        assert!(episode.steps.iter().all(|step| step.inputs[arrival] == 0.0));
    }
}

#[test]
fn scoped_operations_deferral_stops_new_admissions_and_preserves_existing_paid_work() {
    use ach_core::operations_policy::INPUT_NAMES;

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.max_steps = 8;
    scenario.route_supply_by_objective = true;
    scenario.supply_delivery_steps = 2;
    scenario.realized_delivery = Some(TabletopDeliveryOutcome::ReadyAfter(3));
    scenario.raid = None;
    scenario.assets[0].threat_urgency = 2;
    scenario.assets[0].deadline_step = 7;
    scenario.assets[0].attack_arrives_step = 7;
    let mut secondary = scenario.assets[0].clone();
    secondary.id += 1;
    secondary.threat_urgency = 1;
    scenario.assets.push(secondary);
    let pending = INPUT_NAMES.iter().position(|&name| name == "pending_supply_requests_scale").unwrap();
    let arrival = INPUT_NAMES.iter().position(|&name| name == "recent_delivery_arrived").unwrap();
    let teacher = identity_model().unwrap();
    let mut defer_after_first_admission = teacher.clone();
    defer_after_first_admission.parameters[1 + pending] = 200.0;
    let run = |actor| simulate_tabletop_episode(
        &scenario, actor, PolicyBehavior::Greedy, &mut OperationsRng::new(3),
        "scoped-defer", "scoped-test", 0,
    ).unwrap();
    let baseline = run(&teacher);
    let alternate = run(&defer_after_first_admission);
    assert!(baseline.steps[1].inputs[pending] > 0.0);
    assert!(baseline.steps[2].inputs[pending] > baseline.steps[1].inputs[pending]);
    assert_eq!(alternate.steps[1].action, ACTION_DEFER);
    assert_eq!(alternate.steps[2].inputs[pending], baseline.steps[1].inputs[pending]);
    assert_eq!(alternate.steps[3].inputs[arrival], 1.0);
}

#[test]
fn windowed_scoped_operations_ignore_unfunded_choices_and_keep_critic_credit() {
    use ach_core::operations_policy::INPUT_NAMES;

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.route_supply_by_objective = true;
    scenario.admission_schedule = Some(vec![]);
    let actor = identity_model().unwrap();
    let contract = "window-test";
    let episode = simulate_tabletop_episode(
        &scenario,
        &actor,
        PolicyBehavior::Sampled,
        &mut OperationsRng::new(3),
        "no-funded-offers",
        contract,
        0,
    )
    .unwrap();
    let pending = INPUT_NAMES
        .iter()
        .position(|&name| name == "pending_supply_requests_scale")
        .unwrap();
    assert!(episode.steps[0].legal_count() > 1);
    assert!(
        episode
            .steps
            .iter()
            .all(|step| step.actor_credit == Some(false) && step.inputs[pending] == 0.0)
    );
    let mut state =
        OperationsPpoState::new_from_actor(OperationsPpoConfig::new(contract), actor, 1, 11)
            .unwrap();
    state.budget_mut().reserve(1).unwrap();
    let report = state.update(&[episode]).unwrap();
    assert_eq!(report.actor_samples, 0);
    assert_eq!(report.actor_optimizer_steps, 0);
    assert!(report.critic_optimizer_steps > 0);
}

#[test]
fn windowed_admissions_distinguish_destinations_and_preserve_paid_pending_work() {
    use ach_core::operations_policy::INPUT_NAMES;

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.max_steps = 8;
    scenario.assets[0].deadline_step = 8;
    scenario.assets[0].attack_arrives_step = 7;
    scenario.raid.as_mut().unwrap().deadline_step = 8;
    scenario.route_supply_by_objective = true;
    let offer = |objective| TabletopAdmissionOffer {
        objective,
        forecast_steps: 2,
        outcome: TabletopDeliveryOutcome::ReadyAfter(3),
    };
    scenario.admission_schedule = Some(vec![
        TabletopAdmissionWindow {
            step: 0,
            offers: vec![
                offer(TabletopSupplyObjective::DefendPrimary),
                offer(TabletopSupplyObjective::Raid),
            ],
        },
        TabletopAdmissionWindow {
            step: 1,
            offers: vec![offer(TabletopSupplyObjective::DefendPrimary)],
        },
    ]);
    let identity = identity_model().unwrap();
    let mut defend = identity.clone();
    defend.parameters[ACTION_DEFEND_URGENT * (FEATURE_COUNT + 1)] = 100.0;
    let run = |actor| {
        simulate_tabletop_episode(
            &scenario,
            actor,
            PolicyBehavior::Greedy,
            &mut OperationsRng::new(3),
            "competing-offers",
            "window-test",
            0,
        )
        .unwrap()
    };
    let ordinary = run(&identity);
    let alternate = run(&defend);
    assert_eq!(ordinary.steps[0].action, ACTION_RAID_PRIMARY);
    assert_eq!(alternate.steps[0].action, ACTION_DEFEND_URGENT);
    assert_eq!(ordinary.steps[0].actor_credit, Some(true));
    assert_eq!(alternate.steps[0].actor_credit, Some(true));
    assert_eq!(alternate.steps[1].actor_credit, Some(false));
    assert_eq!(alternate.steps[2].actor_credit, Some(false));
    let pending = INPUT_NAMES
        .iter()
        .position(|&name| name == "pending_supply_requests_scale")
        .unwrap();
    let arrival = INPUT_NAMES
        .iter()
        .position(|&name| name == "recent_delivery_arrived")
        .unwrap();
    assert!(alternate.steps[2].inputs[pending] > 0.0);
    assert_eq!(
        alternate.steps[2].inputs[pending],
        alternate.steps[1].inputs[pending]
    );
    assert_eq!(alternate.steps[3].inputs[arrival], 1.0);
    assert!(alternate.steps[3].step_reward > 0.2);
}

#[test]
fn windowed_no_ready_assembly_is_hidden_from_operations_until_resolution() {
    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.assets.clear();
    scenario.max_steps = 8;
    scenario.raid.as_mut().unwrap().deadline_step = 8;
    scenario.route_supply_by_objective = true;
    let run = |outcome| {
        let mut scenario = scenario.clone();
        scenario.admission_schedule = Some(vec![TabletopAdmissionWindow {
            step: 0,
            offers: vec![TabletopAdmissionOffer {
                objective: TabletopSupplyObjective::Raid,
                forecast_steps: 2,
                outcome,
            }],
        }]);
        simulate_tabletop_episode(
            &scenario,
            &identity_model().unwrap(),
            PolicyBehavior::Greedy,
            &mut OperationsRng::new(3),
            "latent-offer",
            "window-test",
            0,
        )
        .unwrap()
    };
    let early = run(TabletopDeliveryOutcome::ReadyAfter(3));
    let absent = run(TabletopDeliveryOutcome::NoReadyAssembly);
    assert_eq!(early.steps[..3], absent.steps[..3]);
    assert_ne!(early.steps[3], absent.steps[3]);
}

#[test]
fn windowed_delivery_observes_assembly_before_crediting_effect() {
    use ach_core::operations_policy::INPUT_NAMES;

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.assets.clear();
    scenario.max_steps = 8;
    scenario.raid.as_mut().unwrap().deadline_step = 8;
    scenario.route_supply_by_objective = true;
    let run = |effect_after| {
        let mut scenario = scenario.clone();
        scenario.admission_schedule = Some(vec![TabletopAdmissionWindow {
            step: 0,
            offers: vec![TabletopAdmissionOffer {
                objective: TabletopSupplyObjective::Raid,
                forecast_steps: 2,
                outcome: TabletopDeliveryOutcome::ReadyThenEffect {
                    ready_after: 3,
                    effect_after,
                },
            }],
        }]);
        simulate_tabletop_episode(
            &scenario,
            &identity_model().unwrap(),
            PolicyBehavior::Greedy,
            &mut OperationsRng::new(3),
            "observed-effect",
            "window-test",
            0,
        )
    };
    let effective = run(Some(5)).unwrap();
    let quiet = run(None).unwrap();
    let arrival = INPUT_NAMES
        .iter()
        .position(|&name| name == "recent_delivery_arrived")
        .unwrap();
    let pending = INPUT_NAMES
        .iter()
        .position(|&name| name == "pending_supply_requests_scale")
        .unwrap();
    assert_eq!(effective.steps[..5], quiet.steps[..5]);
    assert_eq!(quiet.steps[3].inputs[arrival], 1.0);
    assert_eq!(quiet.steps[3].inputs[pending], 0.0);
    assert_eq!(quiet.steps[3].step_reward, 0.0);
    assert_eq!(quiet.steps[5].inputs[arrival], 0.0);
    assert!(effective.steps[5].step_reward > quiet.steps[5].step_reward);
    assert!(run(Some(2)).is_err());
}

#[test]
fn windowed_single_offer_has_no_credit_when_agreement_admits_the_same_work() {
    use ach_core::operations_policy::INPUT_NAMES;

    let mut scenario = standard_tabletop_suite().remove(2);
    scenario.assets.clear();
    scenario.max_steps = 8;
    let objective = scenario.raid.as_mut().unwrap();
    objective.deadline_step = 8;
    objective.strategic_value = 1.0;
    scenario.route_supply_by_objective = true;
    scenario.admission_schedule = Some(vec![TabletopAdmissionWindow {
        step: 0,
        offers: vec![TabletopAdmissionOffer {
            objective: TabletopSupplyObjective::Raid,
            forecast_steps: 2,
            outcome: TabletopDeliveryOutcome::ReadyAfter(3),
        }],
    }]);
    let identity = identity_model().unwrap();
    let mut raid = identity.clone();
    raid.parameters[ACTION_RAID_PRIMARY * (FEATURE_COUNT + 1)] = 100.0;
    let run = |actor| {
        simulate_tabletop_episode(
            &scenario,
            actor,
            PolicyBehavior::Greedy,
            &mut OperationsRng::new(3),
            "same-sole-offer",
            "window-test",
            0,
        )
        .unwrap()
    };
    let ordinary = run(&identity);
    let alternate = run(&raid);
    assert_eq!(ordinary.steps[0].action, ACTION_DEFER);
    assert_eq!(alternate.steps[0].action, ACTION_RAID_PRIMARY);
    assert_eq!(ordinary.steps[0].actor_credit, Some(false));
    assert_eq!(alternate.steps[0].actor_credit, Some(false));
    let pending = INPUT_NAMES
        .iter()
        .position(|&name| name == "pending_supply_requests_scale")
        .unwrap();
    assert!(ordinary.steps[1].inputs[pending] > 0.0);
    assert_eq!(ordinary.steps[1].inputs, alternate.steps[1].inputs);
    assert_eq!(
        ordinary.steps[0].step_reward,
        alternate.steps[0].step_reward
    );
}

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
            actor_credit: None,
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
