use ach_core::{JobId, ResourceAmount, Tick, strategic_opening::*};

fn amount(n: f64) -> ResourceAmount {
    ResourceAmount::new(n, n)
}
fn config() -> StrategicOpeningConfig {
    StrategicOpeningConfig {
        assignment: StrategicAssignment::MilitaryFirst,
        bootstrap_economy: true,
        ..Default::default()
    }
}
fn input(tick: u64) -> StrategicInput {
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(9000),
        stocks: amount(100.),
        net_energy_flow: 10.,
        lifetime_limit: amount(1000.),
        lifetime_used: amount(200.),
        baseline_charge: Some(amount(200.)),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: false,
        bootstrap_economy: Some(BootstrapEconomyInput {
            construction_ready: true,
            unreserved_cost: amount(300.),
        }),
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: true,
        urgent_defense: false,
        anonymous_contacts: 0,
    }
}

#[test]
fn early_phase_protects_unreserved_prefix_and_never_authorizes_military() {
    let mut c = StrategicController::new(config()).unwrap();
    let d = c.decide(input(0)).unwrap();
    let intent = d.intent.unwrap();
    assert_eq!(intent.posture, StrategicPosture::ExpandEconomy);
    assert_eq!(intent.caps.economy, amount(500.));
    assert_eq!(intent.caps.military, amount(0.));
    assert_eq!(
        c.available_new_allowance(MacroCategory::Economy, Tick(0)),
        Some(amount(500.))
    );
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(0)),
        None
    );
    assert!(
        !c.check_admission(JobId(20), MacroCategory::Military, amount(0.), Tick(0))
            .allowed()
    );
    assert!(
        !c.check_admission(JobId(20), MacroCategory::Economy, amount(501.), Tick(0))
            .allowed()
    );
    assert!(
        c.admit(JobId(20), MacroCategory::Economy, amount(100.), Tick(0))
            .allowed()
    );
}

#[test]
fn prepared_dispatch_transfers_authorization_without_double_spending() {
    let mut c = StrategicController::new(config()).unwrap();
    c.decide(input(0)).unwrap();
    assert!(
        c.admit(JobId(20), MacroCategory::Economy, amount(100.), Tick(0))
            .allowed()
    );
    for (tick, base, pending) in [(1, 350., 150.), (2, 500., 0.)] {
        let mut i = input(tick);
        i.baseline_charge = Some(amount(base));
        i.lifetime_used = amount(base + 100.);
        i.category_charges = Some(c.current_charges());
        i.bootstrap_economy.as_mut().unwrap().unreserved_cost = amount(pending);
        assert_ne!(c.decide(i).unwrap().outcome, DecisionOutcome::Deferred);
        assert_eq!(
            c.available_new_allowance(MacroCategory::Economy, Tick(tick)),
            Some(amount(400.))
        );
        assert!(
            !c.check_admission(JobId(21), MacroCategory::Economy, amount(401.), Tick(tick))
                .allowed()
        );
    }
}

#[test]
fn missing_unready_urgent_and_unfunded_proofs_withhold_the_phase() {
    for case in ["missing", "unready", "urgent", "unfunded"] {
        let mut c = StrategicController::new(config()).unwrap();
        let mut i = input(0);
        match case {
            "missing" => i.bootstrap_economy = None,
            "unready" => i.bootstrap_economy.as_mut().unwrap().construction_ready = false,
            "urgent" => i.urgent_defense = true,
            _ => i.bootstrap_economy.as_mut().unwrap().unreserved_cost = amount(900.),
        }
        assert_eq!(
            c.decide(i).unwrap().outcome,
            DecisionOutcome::Deferred,
            "{case}"
        );
        assert!(
            !c.check_admission(JobId(20), MacroCategory::Economy, amount(1.), Tick(0))
                .allowed()
        );
    }
}

#[test]
fn unexplained_protected_obligation_increase_blocks_existing_authority() {
    let mut c = StrategicController::new(config()).unwrap();
    c.decide(input(0)).unwrap();
    let mut i = input(1);
    i.bootstrap_economy.as_mut().unwrap().unreserved_cost = amount(301.);
    assert_eq!(
        c.decide(i).unwrap().reason,
        StrategicReason::UnknownAccounting
    );
    assert!(
        !c.check_admission(JobId(20), MacroCategory::Economy, amount(1.), Tick(1))
            .allowed()
    );
}

#[test]
fn full_bootstrap_immediately_resumes_normal_strategy_without_dwell() {
    let mut c = StrategicController::new(config()).unwrap();
    c.decide(input(0)).unwrap();
    let mut i = input(1);
    i.bootstrap_ready = true;
    i.baseline_charge = Some(amount(500.));
    i.lifetime_used = amount(500.);
    i.bootstrap_economy.as_mut().unwrap().unreserved_cost = amount(0.);
    let d = c.decide(i.clone()).unwrap();
    assert_eq!(d.outcome, DecisionOutcome::Decided);
    assert_eq!(d.intent.unwrap().posture, StrategicPosture::ApplyPressure);
    assert!(
        c.check_admission(JobId(20), MacroCategory::Military, amount(100.), Tick(1))
            .allowed()
    );
    i.tick = Tick(2);
    i.bootstrap_ready = false;
    assert_eq!(
        c.decide(i).unwrap().reason,
        StrategicReason::BootstrapIncomplete
    );
}

#[test]
fn legacy_default_serialization_and_readiness_remain_unchanged() {
    let cfg = StrategicOpeningConfig::default();
    assert!(
        serde_json::to_value(&cfg)
            .unwrap()
            .get("bootstrap_economy")
            .is_none()
    );
    let mut i = input(0);
    i.bootstrap_economy = None;
    assert!(
        serde_json::to_value(&i)
            .unwrap()
            .get("bootstrap_economy")
            .is_none()
    );
    let mut c = StrategicController::new(cfg).unwrap();
    assert_eq!(
        c.decide(i).unwrap().reason,
        StrategicReason::BootstrapIncomplete
    );
}
