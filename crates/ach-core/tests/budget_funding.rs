use ach_core::{budget_funding::*, strategic_opening::*, *};

fn amount(n: f64) -> ResourceAmount {
    ResourceAmount::new(n, n)
}
fn ledger() -> BudgetLedger {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: amount(100.),
        expires: Tick(1000),
    })
    .unwrap();
    l.reserve(
        ReservationRequest {
            id: ReservationId(1),
            authorization: AuthorizationId(1),
            owner: ControllerId(3),
            amount: amount(80.),
        },
        Tick(0),
    )
    .unwrap();
    l.commit(ReservationId(1), Tick(0)).unwrap();
    l.record_spend(ReservationId(1), amount(20.)).unwrap();
    l
}
fn config() -> CashBackedAuthorizationConfig {
    CashBackedAuthorizationConfig {
        max_limit: amount(1000.),
        interval_ticks: 1,
        minimum_increment: amount(1.),
        max_records: 16,
    }
}
fn observation(l: &BudgetLedger, tick: u64, stock: f64) -> FundingObservation {
    FundingObservation {
        tick: Tick(tick),
        evidence_tick: Some(Tick(tick)),
        ledger: l.funding_snapshot(AuthorizationId(1)),
        stocks: Some(amount(stock)),
        capacity: Some(amount(1000.)),
        accounting_known: true,
    }
}
fn input(l: &BudgetLedger, tick: u64) -> StrategicInput {
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(1000),
        stocks: amount(120.),
        net_energy_flow: 0.,
        lifetime_limit: l.authorization(AuthorizationId(1)).unwrap().limit,
        lifetime_used: l.used(AuthorizationId(1)),
        baseline_charge: Some(l.used(AuthorizationId(1))),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: true,
        bootstrap_economy: None,
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: false,
        urgent_defense: false,
        anonymous_contacts: 0,
    }
}
fn parent(l: &BudgetLedger) -> StrategicController {
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(config()),
        ..Default::default()
    })
    .unwrap();
    c.decide(input(l, 0)).unwrap();
    c.bind_funding_authorization(l, AuthorizationId(1)).unwrap();
    c
}

#[test]
fn backing_counts_paid_not_unpaid_reservations_and_clips_capacity() {
    let l = ledger();
    let s = l.funding_snapshot(AuthorizationId(1)).unwrap();
    assert_eq!(s.paid, amount(20.));
    assert_eq!(s.used, amount(80.));
    let mut p = FundingPolicy::new(config()).unwrap();
    let q = p.poll(observation(&l, 1, 120.)).unwrap().increase.unwrap();
    assert_eq!(q.limit, amount(140.));
    let mut p = FundingPolicy::new(config()).unwrap();
    let mut o = observation(&l, 1, 1000.);
    o.capacity = Some(amount(100.));
    assert_eq!(p.poll(o).unwrap().increase.unwrap().limit, amount(120.));
}

#[test]
fn paired_amendment_preserves_original_grant_spend_and_demands_fresh_arbitration() {
    let mut l = ledger();
    let mut c = parent(&l);
    let mut p = FundingPolicy::new(config()).unwrap();
    let q = p.poll(observation(&l, 1, 120.)).unwrap().increase.unwrap();
    assert!(c.apply_funded_authorization(&mut l, &q, Tick(1)).unwrap());
    assert_eq!(
        l.authorization(AuthorizationId(1)).unwrap().limit,
        amount(140.)
    );
    assert_eq!(
        l.authorization(AuthorizationId(1)).unwrap().expires,
        Tick(1000)
    );
    assert_eq!(l.reservation_charge(ReservationId(1)), Some(amount(80.)));
    assert_eq!(
        l.funding_snapshot(AuthorizationId(1)).unwrap().paid,
        amount(20.)
    );
    assert!(
        c.available_new_allowance(MacroCategory::Economy, Tick(1))
            .is_none()
    );
    c.decide(input(&l, 1)).unwrap();
    assert!(
        c.check_admission(JobId(20), MacroCategory::Economy, amount(20.), Tick(1))
            .allowed()
    );
    assert!(!c.apply_funded_authorization(&mut l, &q, Tick(1)).unwrap());
    assert!(
        c.check_admission(JobId(20), MacroCategory::Economy, amount(20.), Tick(1))
            .allowed()
    );
}

#[test]
fn amendment_observation_is_a_floor_for_fresh_arbitration() {
    let mut l = ledger();
    let mut c = parent(&l);
    let mut p = FundingPolicy::new(config()).unwrap();
    let q = p
        .poll(observation(&l, 100, 120.))
        .unwrap()
        .increase
        .unwrap();
    c.apply_funded_authorization(&mut l, &q, Tick(100)).unwrap();
    assert!(c.decide(input(&l, 1)).is_err());
    assert!(
        c.available_new_allowance(MacroCategory::Economy, Tick(100))
            .is_none()
    );
    c.decide(input(&l, 100)).unwrap();
    assert!(
        c.available_new_allowance(MacroCategory::Economy, Tick(100))
            .is_some()
    );
}

#[test]
fn unchanged_stock_new_holds_payments_and_cancel_do_not_credit_twice() {
    let mut l = ledger();
    let mut c = parent(&l);
    let mut p = FundingPolicy::new(config()).unwrap();
    let q = p.poll(observation(&l, 1, 120.)).unwrap().increase.unwrap();
    c.apply_funded_authorization(&mut l, &q, Tick(1)).unwrap();
    l.reserve(
        ReservationRequest {
            id: ReservationId(2),
            authorization: AuthorizationId(1),
            owner: ControllerId(3),
            amount: amount(50.),
        },
        Tick(1),
    )
    .unwrap();
    l.commit(ReservationId(2), Tick(1)).unwrap();
    assert!(p.poll(observation(&l, 2, 120.)).unwrap().increase.is_none());
    l.record_spend(ReservationId(2), amount(30.)).unwrap();
    assert!(p.poll(observation(&l, 3, 90.)).unwrap().increase.is_none());
    assert_eq!(l.cancel(ReservationId(1)).unwrap(), amount(60.));
    assert!(p.poll(observation(&l, 4, 90.)).unwrap().increase.is_none());
    // A real recovered deposit can be spent once; repeated stock is not income.
    let q = p.poll(observation(&l, 5, 100.)).unwrap().increase.unwrap();
    assert_eq!(q.limit, amount(150.));
    c.apply_funded_authorization(&mut l, &q, Tick(5)).unwrap();
    assert!(p.poll(observation(&l, 6, 100.)).unwrap().increase.is_none());
}

#[test]
fn invalid_stale_expired_wrong_price_and_out_of_order_quotes_are_atomic() {
    for case in [
        "paid", "unbacked", "revision", "stale", "expired", "wrong_id",
    ] {
        let mut l = ledger();
        let mut c = parent(&l);
        let mut p = FundingPolicy::new(config()).unwrap();
        let mut q = p.poll(observation(&l, 1, 120.)).unwrap().increase.unwrap();
        let mut now = Tick(1);
        match case {
            "paid" => q.paid = amount(30.),
            "unbacked" => q.limit = amount(141.),
            "revision" => q.revision = 2,
            "stale" => now = Tick(2),
            "expired" => {
                q.observed_tick = Tick(1000);
                now = Tick(1000);
            }
            _ => q.authorization = AuthorizationId(2),
        }
        assert!(
            c.apply_funded_authorization(&mut l, &q, now).is_err(),
            "{case}"
        );
        assert_eq!(
            l.authorization(AuthorizationId(1)).unwrap().limit,
            amount(100.)
        );
        assert_eq!(c.current_lifetime_limit(), Some(amount(100.)));
        assert_eq!(l.funding_snapshot(AuthorizationId(1)).unwrap().revision, 0);
    }
}

#[test]
fn hard_maximum_and_components_are_independent() {
    let l = ledger();
    let mut cfg = config();
    cfg.max_limit = ResourceAmount::new(130., 1000.);
    let mut p = FundingPolicy::new(cfg).unwrap();
    let mut o = observation(&l, 1, 1000.);
    o.stocks = Some(ResourceAmount::new(120., 1000.));
    assert_eq!(
        p.poll(o).unwrap().increase.unwrap().limit,
        ResourceAmount::new(130., 1000.)
    );
    let mut cfg = config();
    cfg.minimum_increment = ResourceAmount::new(25., 250.);
    let mut p = FundingPolicy::new(cfg).unwrap();
    assert_eq!(
        p.poll(observation(&l, 1, 120.))
            .unwrap()
            .increase
            .unwrap()
            .limit,
        ResourceAmount::new(140., 100.)
    );
}

#[test]
fn unknown_shared_or_invalid_observations_create_no_permission() {
    for case in [
        "unknown",
        "stocks",
        "capacity",
        "negative",
        "shared",
        "evidence",
        "stale_evidence",
    ] {
        let mut l = ledger();
        if case == "shared" {
            l.grant(Authorization {
                id: AuthorizationId(2),
                limit: amount(100.),
                expires: Tick(1000),
            })
            .unwrap();
        }
        let mut o = observation(&l, 1, 120.);
        match case {
            "unknown" => o.accounting_known = false,
            "stocks" => o.stocks = None,
            "capacity" => o.capacity = None,
            "negative" => o.stocks = Some(amount(-1.)),
            "evidence" => o.evidence_tick = None,
            "stale_evidence" => o.evidence_tick = Some(Tick(0)),
            _ => assert!(o.ledger.is_none()),
        }
        let mut p = FundingPolicy::new(config()).unwrap();
        assert!(p.poll(o).unwrap().increase.is_none(), "{case}");
    }
}

#[test]
fn source_capped_paid_does_not_turn_numerical_overshoot_into_backing() {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: amount(100.),
        expires: Tick(1000),
    })
    .unwrap();
    l.reserve(
        ReservationRequest {
            id: ReservationId(1),
            authorization: AuthorizationId(1),
            owner: ControllerId(3),
            amount: amount(20.),
        },
        Tick(0),
    )
    .unwrap();
    l.commit(ReservationId(1), Tick(0)).unwrap();
    l.record_spend(ReservationId(1), amount(20. + 1e-8))
        .unwrap();
    assert_eq!(
        l.funding_snapshot(AuthorizationId(1)).unwrap().paid,
        amount(20.)
    );
}

#[test]
fn neither_opt_in_nor_raw_changed_input_can_bypass_registered_amendment() {
    let l = ledger();
    let mut c = parent(&l);
    let mut i = input(&l, 1);
    i.lifetime_limit = amount(140.);
    assert!(c.decide(i).is_err());
    assert!(
        serde_json::to_value(StrategicOpeningConfig::default())
            .unwrap()
            .get("cash_backed_authorization")
            .is_none()
    );
}

#[test]
fn unchanged_original_component_remains_a_permission_floor() {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: ResourceAmount::new(100., 100_000.),
        expires: Tick(1000),
    })
    .unwrap();
    let mut cfg = config();
    cfg.max_limit.energy = 100_000.;
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(cfg.clone()),
        ..Default::default()
    })
    .unwrap();
    c.decide(input(&l, 0)).unwrap();
    let mut p = FundingPolicy::new(cfg).unwrap();
    c.bind_funding_authorization(&l, AuthorizationId(1))
        .unwrap();
    let q = p.poll(observation(&l, 1, 200.)).unwrap().increase.unwrap();
    assert_eq!(q.limit, ResourceAmount::new(200., 100_000.));
    assert!(c.apply_funded_authorization(&mut l, &q, Tick(1)).unwrap());
}

#[test]
fn initial_controller_limit_cannot_exceed_the_declared_funding_maximum() {
    let l = ledger();
    let mut cfg = config();
    cfg.max_limit = amount(50.);
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(cfg),
        ..Default::default()
    })
    .unwrap();
    assert!(c.decide(input(&l, 0)).is_err());
}

#[test]
fn funded_parent_requires_its_explicit_original_root_identity() {
    let mut l = ledger();
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(config()),
        ..Default::default()
    })
    .unwrap();
    c.decide(input(&l, 0)).unwrap();
    let mut policy = FundingPolicy::new(config()).unwrap();
    let quote = policy
        .poll(observation(&l, 1, 120.))
        .unwrap()
        .increase
        .unwrap();
    assert!(
        c.apply_funded_authorization(&mut l, &quote, Tick(1))
            .is_err()
    );
    c.bind_funding_authorization(&l, AuthorizationId(1))
        .unwrap();
    let mut other = BudgetLedger::default();
    other
        .grant(Authorization {
            id: AuthorizationId(2),
            limit: amount(100.),
            expires: Tick(1000),
        })
        .unwrap();
    other
        .reserve(
            ReservationRequest {
                id: ReservationId(1),
                authorization: AuthorizationId(2),
                owner: ControllerId(3),
                amount: amount(80.),
            },
            Tick(0),
        )
        .unwrap();
    other.commit(ReservationId(1), Tick(0)).unwrap();
    other.record_spend(ReservationId(1), amount(20.)).unwrap();
    let forged = FundingIncrease {
        authorization: AuthorizationId(2),
        ..quote
    };
    assert!(
        c.bind_funding_authorization(&other, AuthorizationId(2))
            .is_err()
    );
    assert!(
        c.apply_funded_authorization(&mut other, &forged, Tick(1))
            .is_err()
    );
    assert_eq!(
        other.authorization(AuthorizationId(2)).unwrap().limit,
        amount(100.)
    );
    assert!(
        c.apply_funded_authorization(&mut l, &quote, Tick(1))
            .unwrap()
    );
}

#[test]
fn grant_expiry_may_cover_the_shorter_parent_horizon_without_being_extended() {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: amount(100.),
        expires: Tick(1001),
    })
    .unwrap();
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(config()),
        ..Default::default()
    })
    .unwrap();
    c.decide(input(&l, 0)).unwrap();
    assert!(c.bind_funding_authorization(&l, AuthorizationId(1)).is_ok());
    let mut policy = FundingPolicy::new(config()).unwrap();
    let quote = policy
        .poll(observation(&l, 1, 120.))
        .unwrap()
        .increase
        .unwrap();
    c.apply_funded_authorization(&mut l, &quote, Tick(1))
        .unwrap();
    assert_eq!(
        l.authorization(AuthorizationId(1)).unwrap().expires,
        Tick(1001)
    );
    c.decide(input(&l, 1)).unwrap();
    assert!(
        c.available_new_allowance(MacroCategory::Economy, Tick(1000))
            .is_none()
    );
    assert_eq!(
        c.apply_funded_authorization(&mut l, &quote, Tick(1000)),
        Err(CoreError::Expired)
    );
    let mut changed = BudgetLedger::default();
    changed
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: quote.limit,
            expires: Tick(1002),
        })
        .unwrap();
    assert!(
        c.bind_funding_authorization(&changed, AuthorizationId(1))
            .is_err()
    );
    let mut short = BudgetLedger::default();
    short
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: amount(100.),
            expires: Tick(999),
        })
        .unwrap();
    let mut c = StrategicController::new(StrategicOpeningConfig {
        cash_backed_authorization: Some(config()),
        ..Default::default()
    })
    .unwrap();
    c.decide(input(&short, 0)).unwrap();
    assert!(
        c.bind_funding_authorization(&short, AuthorizationId(1))
            .is_err()
    );
}
