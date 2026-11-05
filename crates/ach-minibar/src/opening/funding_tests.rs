// Actual Host/Strategy/BudgetLedger integration using explicit legal-frame fixtures.
fn cash_funding_host(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, s) = ready_host(macro_core::StrategicAssignment::EconomyFirst);
    // Match the production host: grant survives the final observation while
    // the parent may authorize work only before the episode horizon.
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(ach_core::Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: Tick(h.limit.0 + 1),
        })
        .unwrap();
    h.macro_planner = Some(
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
            cash_backed_authorization: enabled.then_some(
                ach_core::budget_funding::CashBackedAuthorizationConfig {
                    max_limit: ResourceAmount::new(5000., 100000.),
                    interval_ticks: 150,
                    minimum_increment: ResourceAmount::new(25., 250.),
                    max_records: 16,
                },
            ),
            ..Default::default()
        })
        .unwrap(),
    );
    h.refresh_strategic(&s).unwrap();
    (h, s)
}
fn cash_funding_capture(h: &mut OpeningHost, s: &ActorSnapshot, side: u8, tick: Tick) {
    h.physical_tick = s.tick.0;
    h.macro_planner.as_mut().unwrap().capture_funding_economy(
        side,
        tick,
        ResourceAmount::new(1000., 1000.),
    );
}

#[test]
fn cash_funding_host_amends_same_grant_and_immediately_rearbitrates() {
    for enabled in [false, true] {
        let (mut h, mut s) = cash_funding_host(enabled);
        let original_expiry = h.ledger.authorization(AuthorizationId(1)).unwrap().expires;
        let mut step = h.plans[0].clone();
        step.definition = "armlab".into();
        assert!(!h.strategic_job_allowed(&s, h.plans.len(), &step).unwrap());
        s.tick = Tick(1);
        cash_funding_capture(&mut h, &s, 0, Tick(1));
        h.team.step(&s, &AdapterFeedback::default()).unwrap();
        h.refresh_strategic(&s).unwrap();
        assert_eq!(h.ledger_limit.metal, if enabled { 1000. } else { 400. });
        assert_eq!(
            h.ledger.authorization(AuthorizationId(1)).unwrap().expires,
            original_expiry
        );
        assert_eq!(
            h.strategic_job_allowed(&s, h.plans.len(), &step).unwrap(),
            enabled
        );
        let report = h.macro_planner.as_ref().unwrap().report();
        assert_eq!(report.cash_backed_authorization.is_some(), enabled);
        if enabled {
            let funding = report.cash_backed_authorization.unwrap();
            assert_eq!(funding.revision, 1);
            assert_eq!(
                funding.decisions.last().unwrap().outcome,
                ach_core::budget_funding::FundingOutcome::Applied
            );
            assert_eq!(
                h.macro_planner
                    .as_ref()
                    .unwrap()
                    .controller
                    .records()
                    .last()
                    .unwrap()
                    .tick,
                Tick(1)
            );
        }
    }
}

#[test]
fn cash_funding_missing_foreign_stale_or_unreconciled_capture_cannot_extend() {
    for case in ["missing", "foreign", "stale", "paid_tick", "shared"] {
        let (mut h, mut s) = cash_funding_host(true);
        s.tick = Tick(1);
        if case == "shared" {
            h.ledger
                .grant(ach_core::Authorization {
                    id: AuthorizationId(9),
                    limit: ResourceAmount::new(1., 1.),
                    expires: Tick(1000),
                })
                .unwrap();
        }
        if case != "missing" {
            cash_funding_capture(
                &mut h,
                &s,
                if case == "foreign" { 1 } else { 0 },
                if case == "stale" { Tick(0) } else { Tick(1) },
            );
        }
        if case == "paid_tick" {
            h.physical_tick = 0;
        }
        h.team.step(&s, &AdapterFeedback::default()).unwrap();
        h.refresh_strategic(&s).unwrap();
        assert_eq!(h.ledger_limit.metal, 400., "{case}");
        let report = h
            .macro_planner
            .as_ref()
            .unwrap()
            .report()
            .cash_backed_authorization
            .unwrap();
        assert_eq!(report.revision, 0);
        assert!(report.decisions.iter().all(|r| r.increase.is_none()));
    }
}

#[test]
fn cash_funding_unchanged_polls_neither_regrant_nor_renew_the_parent_round() {
    let (mut h, mut s) = cash_funding_host(true);
    s.tick = Tick(1);
    cash_funding_capture(&mut h, &s, 0, Tick(1));
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    let count = h.macro_planner.as_ref().unwrap().controller.records().len();
    let limit = h.ledger_limit;
    h.refresh_strategic(&s).unwrap();
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.records().len(),
        count
    );
    assert_eq!(h.ledger_limit, limit);
    s.tick = Tick(2);
    cash_funding_capture(&mut h, &s, 0, Tick(2));
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.records().len(),
        count
    );
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .report()
            .cash_backed_authorization
            .unwrap()
            .revision,
        1
    );
}

#[test]
fn cash_funding_unresolved_owned_work_withholds_growth_without_erasing_it() {
    let (mut h, mut s) = cash_funding_host(true);
    let (_, job, cost) = dispatched_job(&mut h, &s);
    h.bridge.record(job, Tick(0), E::Unresolved).unwrap();
    s.tick = Tick(1);
    cash_funding_capture(&mut h, &s, 0, Tick(1));
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert_eq!(h.ledger_limit.metal, 400.);
    assert_eq!(
        h.ledger.reservation_charge(ReservationId(job.0)),
        Some(cost)
    );
    let report = h
        .macro_planner
        .as_ref()
        .unwrap()
        .report()
        .cash_backed_authorization
        .unwrap();
    assert_eq!(report.revision, 0);
    assert!(report.decisions.iter().all(|r| r.increase.is_none()));
}

#[test]
fn cash_funding_opening_maximum_must_cover_the_original_grant() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/strategic-supply-v1/normal.json");
    let mut c: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    c.resolve_paths(path.parent().unwrap());
    c.macro_strategy_per_side.as_mut().unwrap()[0]
        .as_mut()
        .unwrap()
        .cash_backed_authorization =
        Some(ach_core::budget_funding::CashBackedAuthorizationConfig {
            max_limit: ResourceAmount::new(100., 100000.),
            interval_ticks: 150,
            minimum_increment: ResourceAmount::new(25., 250.),
            max_records: 128,
        });
    assert!(c.validate().is_err());
}
