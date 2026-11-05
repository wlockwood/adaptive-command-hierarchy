use ach_core::{strategic_opening::*, whole_job_allocation::*, *};
fn amount(m: f64, e: f64) -> ResourceAmount {
    ResourceAmount::new(m, e)
}
fn input() -> StrategicInput {
    StrategicInput {
        tick: Tick(0),
        horizon: Tick(9000),
        stocks: amount(100., 2000.),
        net_energy_flow: 10.,
        lifetime_limit: amount(100., 2000.),
        lifetime_used: ResourceAmount::default(),
        baseline_charge: Some(ResourceAmount::default()),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: true,
        bootstrap_economy: None,
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: true,
        urgent_defense: false,
        anonymous_contacts: 0,
    }
}
#[test]
fn controller_whole_job_source_gate_is_off_by_default() {
    let mut c = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
    c.decide(input()).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: amount(100., 2000.),
        expires: Tick(9000),
    };
    assert!(c.whole_job_frame(Tick(0), 1, 1, [1; 32], &grant).is_err());
}

fn ready(mut i: StrategicInput) -> (StrategicController, AllocationInput, QuoteKey) {
    let mut c = StrategicController::new(StrategicOpeningConfig {
        assignment: StrategicAssignment::MilitaryFirst,
        whole_job_allocation: true,
        ..Default::default()
    })
    .unwrap();
    i.visible_opportunity = true;
    c.decide(i.clone()).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: i.lifetime_limit,
        expires: i.horizon,
    };
    let frame = c.whole_job_frame(i.tick, 1, 1, [1; 32], &grant).unwrap();
    let key = QuoteKey {
        candidate: 1,
        demand: 1,
        revision: 1,
        producer: UnitId(5),
        owner: ControllerId(3),
        epoch: 1,
        definition: "armpw".into(),
        count: 1,
    };
    let q = WholeJobQuote {
        key: key.clone(),
        frame,
        expires: Tick(8500),
        cost: amount(54., 900.),
        non_money_qualified: true,
    };
    let products = vec![SourceProduct {
        definition: "armpw".into(),
        category: MacroCategory::Military,
        unit_cost: q.cost,
        capabilities: Some(vec![capability_supply::Capability::GroundCombat]),
    }];
    let demands = vec![Demand {
        id: 1,
        revision: 1,
        category: MacroCategory::Military,
        priority: 200,
        expires: Tick(8500),
        capabilities: vec![capability_supply::Capability::GroundCombat],
    }];
    let pending = i
        .bootstrap_economy
        .map_or(ResourceAmount::default(), |x| x.unreserved_cost);
    let allocation = c
        .whole_job_input(
            frame,
            pending,
            products,
            demands,
            [
                QuoteFeedback::known(frame, vec![]),
                QuoteFeedback::known(frame, vec![q]),
            ],
        )
        .unwrap();
    (c, allocation, key)
}
#[test]
fn authoritative_controller_admits_exact_caps_and_charge_without_posture_renewal() {
    let mut i = input();
    i.lifetime_limit = amount(58., 2000.);
    let (mut c, a, key) = ready(i.clone());
    let before = c.intent().unwrap().clone();
    assert_eq!(a.priorities, [1, 2]);
    assert_eq!(a.caps.military.metal, 43.5);
    let receipt = c.admit_whole_job(&a, &key, JobId(7)).unwrap();
    assert_eq!(receipt.transfer.unwrap().amount, amount(10.5, 0.));
    assert_eq!(c.current_charges().military, amount(54., 900.));
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(0)),
        Some(amount(0., 600.))
    );
    let after = c.intent().unwrap();
    assert_eq!(
        (
            after.epoch,
            after.revision,
            after.valid_until,
            after.posture
        ),
        (
            before.epoch,
            before.revision,
            before.valid_until,
            before.posture
        )
    );
    assert!(
        !c.check_admission(JobId(8), MacroCategory::Military, amount(1., 0.), Tick(150))
            .allowed(),
        "unused previews/admission must not renew decision clock"
    );
    assert!(c.admit_whole_job(&a, &key, JobId(8)).is_err());
    assert_eq!(c.current_charges().military, amount(54., 900.));
}
#[test]
fn authoritative_input_rejects_forged_priority_caps_baseline_and_pending() {
    let mut i = input();
    i.lifetime_limit = amount(58., 2000.);
    let (mut c, a, key) = ready(i);
    let before = c.intent().unwrap().clone();
    for field in 0..4 {
        let mut forged = a.clone();
        match field {
            0 => forged.priorities = [2, 1],
            1 => {
                forged.caps.military.metal += 1.;
                forged.caps.economy.metal -= 1.;
            }
            2 => forged.baseline.metal += 1.,
            _ => forged.pending_mandatory.metal += 1.,
        }
        assert!(c.admit_whole_job(&forged, &key, JobId(7)).is_err());
        assert_eq!(c.intent(), Some(&before));
        assert_eq!(c.current_charges(), CategoryAmounts::default());
    }
}
#[test]
fn pending_mandatory_is_split_once_and_contradiction_cannot_saturate() {
    let mut i = input();
    i.lifetime_limit = amount(100., 3000.);
    i.lifetime_used = amount(10., 100.);
    i.baseline_charge = Some(i.lifetime_used);
    i.bootstrap_economy = Some(BootstrapEconomyInput {
        construction_ready: true,
        unreserved_cost: amount(20., 200.),
    });
    let mut c = StrategicController::new(StrategicOpeningConfig {
        whole_job_allocation: true,
        bootstrap_economy: true,
        ..Default::default()
    })
    .unwrap();
    c.decide(i.clone()).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: i.lifetime_limit,
        expires: i.horizon,
    };
    let frame = c.whole_job_frame(Tick(0), 1, 1, [1; 32], &grant).unwrap();
    let a = c
        .whole_job_input(
            frame,
            amount(20., 200.),
            vec![],
            vec![],
            [
                QuoteFeedback::known(frame, vec![]),
                QuoteFeedback::known(frame, vec![]),
            ],
        )
        .unwrap();
    assert_eq!(a.baseline, amount(10., 100.));
    assert_eq!(a.pending_mandatory, amount(20., 200.));
    assert_eq!(
        a.baseline.plus(a.pending_mandatory).plus(a.caps.total()),
        i.lifetime_limit
    );
    assert!(
        c.whole_job_input(frame, amount(40., 400.), vec![], vec![], a.feedback.clone())
            .is_err()
    );
    // Actual mandatory submission moves pending to the real baseline, no new capacity.
    i.tick = Tick(150);
    i.lifetime_used = amount(30., 300.);
    i.baseline_charge = Some(i.lifetime_used);
    i.bootstrap_economy.as_mut().unwrap().unreserved_cost = ResourceAmount::default();
    c.decide(i.clone()).unwrap();
    assert!(
        c.whole_job_input(frame, amount(20., 200.), vec![], vec![], a.feedback)
            .is_err()
    );
    let fresh = c.whole_job_frame(i.tick, 2, 1, [1; 32], &grant).unwrap();
    let b = c
        .whole_job_input(
            fresh,
            ResourceAmount::default(),
            vec![],
            vec![],
            [
                QuoteFeedback::known(fresh, vec![]),
                QuoteFeedback::known(fresh, vec![]),
            ],
        )
        .unwrap();
    assert_eq!(b.baseline, amount(30., 300.));
    assert_eq!(b.caps, a.caps);
}
#[test]
fn partial_cancel_invalidates_old_quote_and_unknown_accounting_blocks_new_frame() {
    let mut i = input();
    i.lifetime_limit = amount(100., 3000.);
    let (mut c, old, _) = ready(i);
    assert!(
        c.admit(
            JobId(20),
            MacroCategory::Military,
            amount(10., 100.),
            Tick(0)
        )
        .allowed()
    );
    c.reconcile_charge(JobId(20), Some(amount(3., 30.)))
        .unwrap();
    assert!(
        c.whole_job_input(
            old.frame,
            old.pending_mandatory,
            old.products.clone(),
            old.demands.clone(),
            old.feedback.clone()
        )
        .is_err()
    );
    assert_eq!(c.current_charges().military, amount(3., 30.));
    c.reconcile_charge(JobId(20), None).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: amount(100., 3000.),
        expires: Tick(9000),
    };
    assert!(c.whole_job_frame(Tick(0), 2, 1, [1; 32], &grant).is_err());
}

#[test]
fn original_longer_ledger_grant_does_not_extend_strategy_admission_horizon() {
    let mut c = StrategicController::new(StrategicOpeningConfig {
        whole_job_allocation: true,
        ..Default::default()
    })
    .unwrap();
    c.decide(input()).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: input().lifetime_limit,
        expires: Tick(9001),
    };
    assert_eq!(
        c.whole_job_frame(Tick(0), 1, 1, [1; 32], &grant)
            .unwrap()
            .expires,
        Tick(9001)
    );
    let short = Authorization {
        expires: Tick(8999),
        ..grant.clone()
    };
    assert!(c.whole_job_frame(Tick(0), 1, 1, [1; 32], &short).is_err());
    assert!(
        c.whole_job_frame(Tick(9000), 1, 1, [1; 32], &grant)
            .is_err()
    );
}

#[test]
fn funded_whole_job_frame_requires_exact_original_bound_ledger_expiry() {
    let mut c = StrategicController::new(StrategicOpeningConfig {
        whole_job_allocation: true,
        cash_backed_authorization: Some(budget_funding::CashBackedAuthorizationConfig {
            max_limit: amount(200., 4000.),
            interval_ticks: 150,
            minimum_increment: amount(1., 1.),
            max_records: 16,
        }),
        ..Default::default()
    })
    .unwrap();
    c.decide(input()).unwrap();
    let grant = Authorization {
        id: AuthorizationId(1),
        limit: input().lifetime_limit,
        expires: Tick(9001),
    };
    let mut ledger = BudgetLedger::default();
    ledger.grant(grant.clone()).unwrap();
    c.bind_funding_authorization(&ledger, grant.id).unwrap();
    assert!(c.whole_job_frame(Tick(0), 1, 1, [1; 32], &grant).is_ok());
    for expiry in [9000, 9002] {
        let changed = Authorization {
            expires: Tick(expiry),
            ..grant.clone()
        };
        assert!(c.whole_job_frame(Tick(0), 1, 1, [1; 32], &changed).is_err());
    }
}
