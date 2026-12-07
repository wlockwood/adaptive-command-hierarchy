use ach_core::strategy_policy_v3::{identity_model, anchored_model, typed_features, doctrine, validate_model, INPUT_NAMES, ACTION_NAMES};

#[test]
fn reactive_selection_requires_v3_and_is_bound_to_a_tick() {
    use ach_core::{Tick, strategic_opening::{StrategicController, StrategicOpeningConfig}};
    let mut legacy = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    assert!(legacy.set_reactive_selection(Tick(0), 1).is_err());
    let mut v3 = StrategicController::new(StrategicOpeningConfig {
        doctrine_actuation: true, posture_policy: Some(identity_model().unwrap()), ..Default::default()
    }).unwrap();
    assert!(v3.set_reactive_selection(Tick(0), 5).is_err());
    assert!(v3.set_reactive_selection(Tick(0), 1).is_ok());
}

#[test]
fn reactive_selection_actuates_a_legal_doctrine() {
    use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy::StrategyActorObservationsV2};
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        doctrine_actuation: true, posture_policy: Some(identity_model().unwrap()), ..Default::default()
    }).unwrap();
    actor.set_actor_observations_v3(Tick(0), StrategyActorObservationsV3 {
        v2: StrategyActorObservationsV2 { net_metal_flow: 2., friendly_economy_count: 1,
            friendly_combat_value: 100., visible_hostile_combat_count: 1,
            visible_hostile_economy_count: 0, first_contact_tick: Some(Tick(0)),
            recent_casualty_metal: 0. }, turrets: 0, mobile_combat: 1, commander_seen: false,
    }).unwrap();
    actor.set_reactive_selection(Tick(0), 1).unwrap();
    let decision = actor.decide(StrategicInput {
        tick: Tick(0), horizon: Tick(9000), stocks: ResourceAmount::new(130., 550.),
        net_energy_flow: 4., lifetime_limit: ResourceAmount::new(3000., 15000.),
        lifetime_used: ResourceAmount::new(900., 6000.), baseline_charge: Some(ResourceAmount::new(900., 6000.)),
        category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true, bootstrap_economy: None,
        defense_shortfall: Some(0.), raid_shortfall: Some(0.), visible_opportunity: true,
        urgent_defense: false, anonymous_contacts: 0,
    }).unwrap();
    let policy = decision.policy.unwrap();
    assert!(policy.mask[1]);
    assert_eq!(policy.action, 1);
    assert!(policy.applies_doctrine);
    assert_eq!(decision.intent.unwrap().doctrine_action, Some(1));
}

#[test]
fn reactive_preference_cannot_bypass_the_visible_target_mask() {
    use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy::StrategyActorObservationsV2};
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        doctrine_actuation: true, posture_policy: Some(identity_model().unwrap()), ..Default::default()
    }).unwrap();
    actor.set_actor_observations_v3(Tick(0), StrategyActorObservationsV3 {
        v2: StrategyActorObservationsV2 { net_metal_flow: 2., friendly_economy_count: 1,
            friendly_combat_value: 100., visible_hostile_combat_count: 0,
            visible_hostile_economy_count: 0, first_contact_tick: None, recent_casualty_metal: 0. },
        turrets: 0, mobile_combat: 0, commander_seen: false,
    }).unwrap();
    actor.set_reactive_selection(Tick(0), 2).unwrap();
    let decision = actor.decide(StrategicInput {
        tick: Tick(0), horizon: Tick(9000), stocks: ResourceAmount::new(130., 550.),
        net_energy_flow: 4., lifetime_limit: ResourceAmount::new(3000., 15000.),
        lifetime_used: ResourceAmount::new(900., 6000.), baseline_charge: Some(ResourceAmount::new(900., 6000.)),
        category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true, bootstrap_economy: None,
        defense_shortfall: Some(0.), raid_shortfall: Some(0.), visible_opportunity: false,
        urgent_defense: false, anonymous_contacts: 0,
    }).unwrap();
    let policy = decision.policy.unwrap();
    assert!(!policy.mask[2]);
    assert_ne!(policy.action, 2);
}

#[test]
fn v3_identity_reproduces_each_baseline_anchor() {
    let model = identity_model().unwrap();
    assert_eq!(model.action_names, ACTION_NAMES);
    assert_eq!(model.input_names, INPUT_NAMES);
    assert_eq!(&INPUT_NAMES[..32], &ach_core::strategy_policy::INPUT_NAMES_V2);
    let anchors = [21, 22, 23, 36, 24];
    for (expected, anchor) in anchors.into_iter().enumerate() {
        let mut inputs = vec![0.; INPUT_NAMES.len()];
        inputs[anchor] = 1.;
        assert_eq!(model.choose(&inputs, &[true; 5]).unwrap(), expected);
    }
}

#[test]
fn wider_v3_anchors_preserve_every_teacher_choice() {
    for hidden in [16, 32] {
        let model = anchored_model(hidden).unwrap();
        for (expected, anchor) in [21, 22, 23, 36, 24].into_iter().enumerate() {
            let mut inputs = vec![0.; INPUT_NAMES.len()];
            inputs[anchor] = 1.;
            assert_eq!(model.choose(&inputs, &[true; 5]).unwrap(), expected);
        }
    }
}

#[test]
fn typed_features_preserve_v2_prefix_and_separate_hostile_categories() {
    let mut v2 = [0.; 32];
    v2[21] = 1.;
    let features = typed_features(&v2, 2, 3, true, false, false).unwrap();
    assert_eq!(&features[..32], &v2);
    assert!((features[32] - 0.2_f32.tanh()).abs() < 1e-6);
    assert!((features[33] - 0.3_f32.tanh()).abs() < 1e-6);
    assert_eq!(features[34], 1.);
    assert_eq!(&features[35..], &[0., 0.]);
    v2[0] = f32::NAN;
    assert!(typed_features(&v2, 0, 0, false, false, false).is_err());
}

#[test]
fn doctrine_profiles_encode_distinct_physical_preferences_and_energy_allocation() {
    let eco = doctrine(0).unwrap();
    let defense = doctrine(1).unwrap();
    let raider = doctrine(2).unwrap();
    let siege = doctrine(3).unwrap();
    let energy = doctrine(4).unwrap();
    assert_eq!(eco.construction_preference, &["armmex", "armsolar", "armwin", "armllt"]);
    assert_eq!(defense.construction_preference[0], "armllt");
    assert_eq!(defense.factory_preference, &["armwar", "armpw"]);
    assert_eq!(raider.factory_preference[0], "armpw");
    assert_eq!(siege.factory_preference, &["armrock", "armwar", "armpw"]);
    assert_eq!(energy.construction_preference[0], "armsolar");
    assert_eq!((energy.economy_share, energy.military_share), (0.65, 0.35));
    assert_eq!((defense.defense_priority, defense.defense_multiplier), (210, 1.6));
    assert_eq!((raider.raid_priority, raider.raid_multiplier), (190, 1.6));
    assert!(doctrine(5).is_err());
}

#[test]
fn v3_model_validation_rejects_misordered_or_legacy_schemas() {
    let mut model = identity_model().unwrap();
    assert!(validate_model(&model).is_ok());
    model.action_names.swap(0, 1);
    assert!(validate_model(&model).is_err());
    let legacy = ach_core::strategy_policy::identity_model_v2().unwrap();
    assert!(validate_model(&legacy).is_err());
    let mut model = identity_model().unwrap();
    model.parameters[18] = 0.1;
    assert!(validate_model(&model).is_err());
}

#[test]
fn v3_identity_preserves_scripted_controller_and_requires_current_observations() {
    use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy::StrategyActorObservationsV2};
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    let mut scripted = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        doctrine_actuation: true, posture_policy: Some(identity_model().unwrap()),
        ..Default::default()
    }).unwrap();
    for tick in [0, 150, 300, 450] {
        let input = StrategicInput {
            tick: Tick(tick), horizon: Tick(9000), stocks: ResourceAmount::new(130., 550.),
            net_energy_flow: 4., lifetime_limit: ResourceAmount::new(3000., 15000.),
            lifetime_used: ResourceAmount::new(900., 6000.),
            baseline_charge: Some(ResourceAmount::new(900., 6000.)),
            category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true,
            bootstrap_economy: None, defense_shortfall: Some(0.), raid_shortfall: Some(0.),
            visible_opportunity: true, urgent_defense: false, anonymous_contacts: 0,
        };
        actor.set_actor_observations_v3(Tick(tick), StrategyActorObservationsV3 {
            v2: StrategyActorObservationsV2 { net_metal_flow: 2., friendly_economy_count: 1,
                friendly_combat_value: 100., visible_hostile_combat_count: 1,
                visible_hostile_economy_count: 0, first_contact_tick: Some(Tick(0)),
                recent_casualty_metal: 0. },
            turrets: 0, mobile_combat: 0, commander_seen: true,
        }).unwrap();
        let expected = scripted.decide(input.clone()).unwrap();
        let mut actual = actor.decide(input).unwrap();
        let policy = actual.policy.take().unwrap();
        assert_eq!(policy.action, policy.baseline);
        assert!(!policy.applies_doctrine);
        assert_eq!(policy.mask.len(), 5);
        assert_eq!(policy.inputs_v3.as_ref().unwrap()[34], 1.);
        let encoded = serde_json::to_vec(&policy).unwrap();
        assert_eq!(serde_json::from_slice::<ach_core::strategy_policy::StrategyPolicyDecision>(&encoded).unwrap(), policy);
        assert_eq!(expected, actual);
    }
}

#[test]
fn v3_overrides_apply_requested_doctrine_and_energy_preserves_military_capacity() {
    use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy::StrategyActorObservationsV2};
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    for action in 0..5 {
        let mut model = identity_model().unwrap();
        model.parameters[action * (INPUT_NAMES.len() + 1)] = 64.;
        let mut actor = StrategicController::new(StrategicOpeningConfig {
            doctrine_actuation: true, posture_policy: Some(model), ..Default::default()
        }).unwrap();
        actor.set_actor_observations_v3(Tick(0), StrategyActorObservationsV3 {
            v2: StrategyActorObservationsV2 { net_metal_flow: 2., friendly_economy_count: 1,
                friendly_combat_value: 100., visible_hostile_combat_count: 1,
                visible_hostile_economy_count: 0, first_contact_tick: Some(Tick(0)),
                recent_casualty_metal: 0. },
            turrets: 1, mobile_combat: 0, commander_seen: false,
        }).unwrap();
        let input = StrategicInput {
            tick: Tick(0), horizon: Tick(9000), stocks: ResourceAmount::new(130., 550.),
            net_energy_flow: 4., lifetime_limit: ResourceAmount::new(3000., 15000.),
            lifetime_used: ResourceAmount::new(900., 6000.),
            baseline_charge: Some(ResourceAmount::new(900., 6000.)),
            category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true,
            bootstrap_economy: None, defense_shortfall: Some(if action == 1 { 50. } else { 0. }),
            raid_shortfall: Some(0.), visible_opportunity: true, urgent_defense: false, anonymous_contacts: 0,
        };
        let result = actor.decide(input).unwrap();
        let policy = result.policy.unwrap();
        assert_eq!(policy.action, action);
        assert!(policy.applies_doctrine);
        assert_eq!(actor.active_doctrine(), Some(action));
        let intent = result.intent.unwrap();
        assert_eq!(intent.doctrine_action, Some(action));
        let profile = doctrine(action).unwrap();
        assert_eq!((intent.defense_priority, intent.raid_priority), (profile.defense_priority, profile.raid_priority));
        assert_eq!((intent.defense_demand_multiplier, intent.raid_demand_multiplier),
                   (profile.defense_multiplier, profile.raid_multiplier));
        assert!((intent.caps.military.metal - 2100. * profile.military_share).abs() < 1e-8);
    }
}

#[test]
fn v3_nonidentity_emergencies_apply_forced_defense_or_energy_doctrine() {
    use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy::StrategyActorObservationsV2};
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    for urgent in [false, true] {
        let mut model = identity_model().unwrap();
        model.parameters[0] = 1.;
        let mut actor = StrategicController::new(StrategicOpeningConfig {
            doctrine_actuation: true, posture_policy: Some(model), ..Default::default()
        }).unwrap();
        actor.set_actor_observations_v3(Tick(0), StrategyActorObservationsV3 {
            v2: StrategyActorObservationsV2 { net_metal_flow: 0., friendly_economy_count: 0,
                friendly_combat_value: 0., visible_hostile_combat_count: 0,
                visible_hostile_economy_count: 0, first_contact_tick: None, recent_casualty_metal: 0. },
            turrets: 0, mobile_combat: 0, commander_seen: false,
        }).unwrap();
        let result = actor.decide(StrategicInput {
            tick: Tick(0), horizon: Tick(9000), stocks: ResourceAmount::new(100., 1.),
            net_energy_flow: -10., lifetime_limit: ResourceAmount::new(1000., 10000.),
            lifetime_used: ResourceAmount::default(), baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true, bootstrap_economy: None,
            defense_shortfall: Some(0.), raid_shortfall: Some(0.), visible_opportunity: false,
            urgent_defense: urgent, anonymous_contacts: 0,
        }).unwrap();
        let expected = if urgent { 1 } else { 4 };
        assert_eq!(actor.active_doctrine(), Some(expected));
        assert!(result.policy.unwrap().applies_doctrine);
        if !urgent { assert!((result.intent.unwrap().caps.military.metal - 350.).abs() < 1e-8); }
    }
}
