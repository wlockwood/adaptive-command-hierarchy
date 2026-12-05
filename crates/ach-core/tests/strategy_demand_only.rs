use ach_core::{ResourceAmount, Tick, strategic_opening::*, strategy_policy};

fn observation(tick: u64) -> StrategicInput {
    let used = ResourceAmount::new(900., 6000.);
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(18000),
        stocks: ResourceAmount::new(130., 550.),
        net_energy_flow: 4.,
        lifetime_limit: ResourceAmount::new(3000., 15000.),
        lifetime_used: used,
        baseline_charge: Some(used),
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
fn full_posture_probe_is_exact_tick_and_retains_normal_dwell() {
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        posture_policy: Some(strategy_policy::identity_model().unwrap()),
        ..Default::default()
    }).unwrap();
    actor.enable_full_posture_probe(Tick(6000), 2).unwrap();
    let altered = actor.decide(observation(6000)).unwrap();
    assert_eq!(altered.policy.unwrap().action, 2);
    assert_eq!(altered.intent.unwrap().posture, StrategicPosture::ApplyPressure);
    assert!(actor.multiwave_demand(Tick(6000)).is_none());
    let later = actor.decide(observation(6500)).unwrap().policy.unwrap();
    assert_eq!(later.action, later.baseline);
}

#[test]
fn full_posture_probe_cannot_override_an_emergency_or_seek_another_poll() {
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        posture_policy: Some(strategy_policy::identity_model().unwrap()),
        ..Default::default()
    }).unwrap();
    actor.enable_full_posture_probe(Tick(6000), 2).unwrap();
    let mut input = observation(6000);
    input.urgent_defense = true;
    let forced = actor.decide(input).unwrap().policy.unwrap();
    assert!(forced.forced());
    assert_eq!(forced.action, forced.baseline);
    let later = actor.decide(observation(6500)).unwrap().policy.unwrap();
    assert_eq!(later.action, later.baseline);
}

#[test]
fn raid_only_probe_preserves_scripted_intent_and_expires_after_300_ticks() {
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        posture_policy: Some(strategy_policy::identity_model().unwrap()),
        ..Default::default()
    }).unwrap();
    let mut control = actor.clone();
    actor.enable_raid_demand_probe(Tick(6000), 2).unwrap();
    let mut input = observation(6000);
    input.defense_shortfall = Some(100.);
    let baseline = control.decide(input.clone()).unwrap().intent.unwrap();
    let branch = actor.decide(input).unwrap();
    assert_eq!(branch.intent.unwrap(), baseline);
    assert_eq!(branch.policy.unwrap().action, 2);
    let demand = actor.multiwave_demand(Tick(6299)).unwrap();
    assert_eq!(demand.defense_multiplier, baseline.defense_demand_multiplier);
    assert_eq!(demand.raid_multiplier, 1.5);
    assert!(actor.multiwave_demand(Tick(6300)).is_none());

    let mut emergency = observation(6100);
    emergency.urgent_defense = true;
    actor.decide(emergency).unwrap();
    assert!(actor.multiwave_demand(Tick(6100)).is_none());
}

#[test]
fn identity_keeps_scripted_decisions_across_wave_boundaries() {
    let mut scripted = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    let mut identity = scripted.clone();
    identity.enable_multiwave_demand_only(None).unwrap();
    for tick in [0, 5700, 5999, 6000, 11999, 12000, 16499, 16500, 18000] {
        let baseline = scripted.decide(observation(tick)).unwrap();
        let mut evaluated = identity.decide(observation(tick)).unwrap();
        if let Some(policy) = evaluated.policy.take() {
            assert_eq!(policy.action, policy.baseline);
        }
        assert_eq!(baseline, evaluated);
    }
}

#[test]
fn learned_demand_is_bounded_without_changing_scripted_intents() {
    let action = strategy_policy::POSTURES
        .iter()
        .position(|posture| *posture == StrategicPosture::ApplyPressure)
        .unwrap();
    let mut model = strategy_policy::identity_model().unwrap();
    model.parameters[action * (model.input_names.len() + 1)] = 64.;
    let mut scripted = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    let mut actor = StrategicController::new(StrategicOpeningConfig {
        posture_policy: Some(model),
        ..Default::default()
    })
    .unwrap();
    actor.enable_multiwave_demand_only(None).unwrap();
    for (tick, changed, expiry) in [
        (4800, true, Some(6000)),
        (5250, false, Some(6000)),
        (6000, true, Some(12000)),
        (6450, false, Some(12000)),
        (12000, true, Some(16500)),
        (16350, false, Some(16500)),
        (16500, false, None),
    ] {
        let mut input = observation(tick);
        input.visible_opportunity = true;
        input.stocks.metal = 10.;
        let baseline = scripted.decide(input.clone()).unwrap().intent.unwrap();
        let decision = actor.decide(input).unwrap();
        let policy = decision.policy.unwrap();
        assert_eq!(policy.action != policy.baseline, changed);
        assert_eq!(decision.intent.unwrap(), baseline);
        let demand = actor.multiwave_demand(Tick(tick));
        assert_eq!(demand.map(|lease| lease.expires), expiry.map(Tick));
        if let Some(lease) = demand {
            assert_eq!(lease.raid_multiplier, 1.5);
            assert!(actor.multiwave_demand(lease.expires).is_none());
        }
    }
}

#[test]
fn a_forced_probe_uses_the_original_legal_poll_and_does_not_retarget() {
    let mut actor = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    actor
        .enable_multiwave_demand_only(Some((Tick(6300), 2)))
        .unwrap();
    let base = actor.decide(observation(6000)).unwrap();
    let mut input = observation(6300);
    input.visible_opportunity = false;
    let gated = actor.decide(input).unwrap().policy.unwrap();
    assert!(!gated.mask[2]);
    assert_eq!(gated.action, gated.baseline);
    let next = actor.decide(observation(6500)).unwrap().policy.unwrap();
    assert_eq!(next.action, next.baseline);
    let base = base.policy.unwrap();
    assert_eq!(base.action, base.baseline);
}

#[test]
fn loss_of_accounting_revokes_the_lease_without_reopening_the_wave() {
    let mut actor = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    actor
        .enable_multiwave_demand_only(Some((Tick(6000), 2)))
        .unwrap();
    actor.decide(observation(6000)).unwrap();
    assert!(actor.multiwave_demand(Tick(6010)).is_some());
    let mut lost = observation(6010);
    lost.category_charges = None;
    assert_eq!(
        actor.decide(lost).unwrap().outcome,
        DecisionOutcome::Deferred
    );
    assert!(actor.multiwave_demand(Tick(6010)).is_none());
    let later = actor.decide(observation(6300)).unwrap().policy.unwrap();
    assert!(later.forced());
}
