use ach_core::{policy::DensePolicy, strategic_opening::*, strategy_policy::*, *};

fn observation(tick: u64) -> StrategicInput {
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(9000),
        stocks: ResourceAmount::new(130., 550.),
        net_energy_flow: 4.,
        lifetime_limit: ResourceAmount::new(3000., 15000.),
        lifetime_used: ResourceAmount::new(900., 6000.),
        baseline_charge: Some(ResourceAmount::new(900., 6000.)),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: true,
        bootstrap_economy: None,
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: true,
        urgent_defense: false,
        anonymous_contacts: 2,
    }
}

#[test]
fn v2_identity_preserves_scripted_choices_and_captures_actor_observations() {
    let mut scripted = controller(None);
    let mut actor = controller(Some(identity_model_v2().unwrap()));
    for tick in [0, 150, 300, 450] {
        let input = observation(tick);
        actor.set_actor_observations_v2(Tick(tick), StrategyActorObservationsV2 {
            net_metal_flow: 3.0,
            friendly_economy_count: 4,
            friendly_combat_value: 300.0,
            visible_hostile_combat_count: 2,
            visible_hostile_economy_count: 1,
            first_contact_tick: Some(Tick(tick.min(120))),
            recent_casualty_metal: 50.0,
        }).unwrap();
        let expected = scripted.decide(input.clone()).unwrap();
        let mut actual = actor.decide(input).unwrap();
        if let Some(policy) = actual.policy.take() {
            assert_eq!(policy.action, policy.baseline);
            assert_eq!(policy.inputs_v2.as_ref().unwrap().len(), 32);
        }
        assert_eq!(expected, actual);
    }
}

#[test]
fn v2_rejects_missing_stale_or_invalid_actor_observations() {
    let mut actor = controller(Some(identity_model_v2().unwrap()));
    assert!(actor.decide(observation(0)).is_err());
    let mut actor = controller(Some(identity_model_v2().unwrap()));
    let mut observations = StrategyActorObservationsV2 {
        net_metal_flow: 0., friendly_economy_count: 0, friendly_combat_value: 0.,
        visible_hostile_combat_count: 0, visible_hostile_economy_count: 0,
        first_contact_tick: None, recent_casualty_metal: 0.,
    };
    observations.net_metal_flow = f64::NAN;
    assert!(actor.set_actor_observations_v2(Tick(0), observations.clone()).is_err());
    observations.net_metal_flow = 0.;
    actor.set_actor_observations_v2(Tick(0), observations).unwrap();
    assert!(actor.decide(observation(1)).is_err());
}

#[test]
fn v1_policy_telemetry_does_not_gain_v2_fields() {
    let mut actor = controller(Some(identity_model().unwrap()));
    let decision = actor.decide(observation(0)).unwrap().policy.unwrap();
    let serialized = serde_json::to_value(decision).unwrap();
    assert!(serialized.get("inputs_v2").is_none());
    assert_eq!(serialized["inputs"].as_array().unwrap().len(), 25);
}

#[test]
fn legacy_policy_telemetry_rejects_non_four_action_arrays() {
    let mut actor = controller(Some(identity_model().unwrap()));
    let decision = actor.decide(observation(0)).unwrap().policy.unwrap();
    let mut value = serde_json::to_value(decision).unwrap();
    value["mask"].as_array_mut().unwrap().push(serde_json::json!(false));
    assert!(serde_json::from_value::<StrategyPolicyDecision>(value).is_err());
    let decision = controller(Some(identity_model().unwrap())).decide(observation(0)).unwrap().policy.unwrap();
    let mut value = serde_json::to_value(decision).unwrap();
    value["applies_doctrine"] = serde_json::json!(false);
    assert!(serde_json::from_value::<StrategyPolicyDecision>(value).is_err());
}

fn controller(posture_policy: Option<DensePolicy>) -> StrategicController {
    StrategicController::new(StrategicOpeningConfig {
        posture_policy,
        ..Default::default()
    })
    .unwrap()
}

#[test]
fn identity_keeps_scripted_intents_and_reasons_across_all_gates() {
    let mut scripted = controller(None);
    let mut actor = controller(Some(identity_model().unwrap()));
    for tick in [0, 120, 150, 300, 305, 450, 600, 750, 9000] {
        let mut input = observation(tick);
        input.bootstrap_ready = tick != 0;
        input.defense_shortfall = match tick {
            150 => Some(75.),
            600 => None,
            _ => Some(0.),
        };
        input.raid_shortfall = Some(if tick == 300 { 45. } else { 0. });
        input.urgent_defense = tick == 305;
        if tick == 450 {
            input.net_energy_flow = -12.;
            input.stocks.energy = 10.;
        }
        let baseline = scripted.decide(input.clone()).unwrap();
        let mut learned = actor.decide(input).unwrap();
        if let Some(decision) = learned.policy.take() {
            assert_eq!(decision.action, decision.baseline);
            assert!(decision.mask[decision.action]);
        }
        assert_eq!(baseline, learned);
    }
}

#[test]
fn override_changes_only_eligible_postures_and_caps() {
    let mut policy = identity_model().unwrap();
    let width = policy.input_names.len() + 1;
    policy.parameters[2 * width] = 64.;
    let mut actor = controller(Some(policy));
    let first = actor.decide(observation(0)).unwrap();
    let intent = first.intent.unwrap();
    assert_eq!(intent.posture, StrategicPosture::ApplyPressure);
    assert_eq!(first.reason, StrategicReason::LearnedPolicy);
    assert!((intent.caps.economy.metal - 525.).abs() < 1e-8);
    assert_eq!(intent.caps.total(), ResourceAmount::new(2100., 9000.));

    let locked = actor.decide(observation(150)).unwrap();
    assert_eq!(locked.policy.unwrap().mask, [false, false, true, false]);

    let mut alarm = observation(151);
    alarm.urgent_defense = true;
    let interrupted = actor.decide(alarm).unwrap();
    assert_eq!(
        interrupted.intent.unwrap().posture,
        StrategicPosture::ReinforceDefense
    );
    assert_eq!(
        interrupted.policy.unwrap().mask,
        [false, true, false, false]
    );

    let mut lost_accounting = observation(300);
    lost_accounting.category_charges = None;
    let blocked = actor.decide(lost_accounting).unwrap();
    assert_eq!(blocked.reason, StrategicReason::UnknownAccounting);
    assert!(blocked.policy.is_none());
    assert!(
        !actor
            .admit(
                JobId(1),
                MacroCategory::Economy,
                ResourceAmount::new(1., 1.),
                Tick(300)
            )
            .allowed()
    );
}

#[test]
fn wrong_schema_is_rejected_before_strategy_runs() {
    let mut policy = identity_model().unwrap();
    policy.input_names.swap(0, 1);
    assert!(
        StrategicController::new(StrategicOpeningConfig {
            posture_policy: Some(policy),
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn anonymous_contacts_do_not_authorize_pressure_and_energy_emergency_interrupts() {
    let mut policy = identity_model().unwrap();
    let width = policy.input_names.len() + 1;
    policy.parameters[2 * width] = 64.;
    let mut actor = controller(Some(policy));
    let mut input = observation(0);
    input.visible_opportunity = false;
    let first = actor.decide(input).unwrap();
    assert_eq!(
        first.intent.unwrap().posture,
        StrategicPosture::ExpandEconomy
    );
    assert!(!first.policy.unwrap().mask[2]);

    let mut input = observation(1);
    input.stocks.energy = 4.;
    input.net_energy_flow = -5.;
    let alarm = actor.decide(input).unwrap();
    assert_eq!(
        alarm.intent.unwrap().posture,
        StrategicPosture::RecoverEnergy
    );
    assert_eq!(alarm.policy.unwrap().mask, [false, false, false, true]);
}
