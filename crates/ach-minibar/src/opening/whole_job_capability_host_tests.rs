use super::*;
#[test]
fn whole_job_real_executor_admits_exact_source_frontline_from_cached_supply() {
    let (mut h, mut s) = fixture_config(
        |config| {
            config.continued_production = true;
            config.macro_strategy_per_side = Some([
                Some(ach_core::strategic_opening::StrategicOpeningConfig {
                    assignment: ach_core::strategic_opening::StrategicAssignment::MilitaryFirst,
                    whole_job_allocation: true,
                    feasible_supply: true,
                    bootstrap_economy: true,
                    ..Default::default()
                }),
                None,
            ]);
        },
        |host| {
            host.ledger_limit = ResourceAmount::new(58., 2000.);
            host.ledger = BudgetLedger::default();
            host.ledger
                .grant(Authorization {
                    id: AuthorizationId(1),
                    limit: host.ledger_limit,
                    expires: host.limit,
                })
                .unwrap();
        },
    );
    s.tick = Tick(90);
    h.snapshot = Some(s.clone());
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), h);
    let actions = executor_poll(&mut controller, &s);
    let host = controller.strategy();
    let report = host.macro_planner.as_ref().unwrap().report();
    assert_eq!(
        report.whole_job_allocations.len(),
        1,
        "{:?}",
        host.capability_supply.as_ref().unwrap().report()
    );
    let transfer = report.whole_job_allocations[0]
        .decision
        .transfer
        .as_ref()
        .unwrap();
    assert_eq!(
        transfer.receiver,
        ach_core::strategic_opening::MacroCategory::Military
    );
    assert_eq!(transfer.quote.key.definition, "armpw");
    assert_eq!(transfer.quote.cost, s.profiles["armpw"].cost);
    assert_eq!(transfer.amount.metal, 10.5);
    assert_eq!(host.ledger.used(AuthorizationId(1)), transfer.quote.cost);
    assert_eq!(host.bridge.jobs().count(), 1);
    assert!(!actions.is_empty());
}

#[test]
fn whole_job_passive_capture_setting_is_bounded_and_wired_from_prepared() {
    let _ = fixture_config(
        |config| {
            config.continued_production = true;
            config.capture_capability_supply_records = Some(8192);
            config.macro_strategy_per_side.as_mut().unwrap()[0]
                .as_mut()
                .unwrap()
                .feasible_supply = true;
        },
        |host| {
            assert_eq!(
                host.capability_supply
                    .as_ref()
                    .unwrap()
                    .report()
                    .capture_record_limit,
                Some(8192)
            )
        },
    );
    let runtime = CapabilitySupplyRuntime::new(vec![], 1);
    assert!(
        serde_json::to_value(runtime.report())
            .unwrap()
            .get("capture_record_limit")
            .is_none()
    );
    for limit in [0, 8193] {
        assert!(
            CapabilitySupplyRuntime::new(vec![], 1)
                .with_capture_limit(Some(limit))
                .is_err()
        );
    }
    assert_eq!(
        MAX_RECORDS, 256,
        "request/policy bound must remain unchanged"
    );
}
#[test]
fn whole_job_passive_capture_retention_does_not_change_real_host_actions_or_state() {
    let (mut ordinary, mut s) = executor_fixture("armpw");
    let (mut expanded, _) = executor_fixture("armpw");
    let runtime = expanded.strategy_mut().capability_supply.take().unwrap();
    expanded.strategy_mut().capability_supply =
        Some(runtime.with_capture_limit(Some(8192)).unwrap());
    for i in 0..300 {
        s.tick = Tick(2 + i * 30);
        let a = executor_poll(&mut ordinary, &s);
        let b = executor_poll(&mut expanded, &s);
        assert_eq!(
            serde_json::to_value(a).unwrap(),
            serde_json::to_value(b).unwrap()
        );
        let a = ordinary.strategy();
        let b = expanded.strategy();
        assert_eq!(
            serde_json::to_value(&a.plans).unwrap(),
            serde_json::to_value(&b.plans).unwrap()
        );
        assert_eq!(a.submitted, b.submitted);
        assert_eq!(
            a.bridge.jobs().cloned().collect::<Vec<_>>(),
            b.bridge.jobs().cloned().collect::<Vec<_>>()
        );
        let ra = a.capability_supply.as_ref().unwrap();
        let rb = b.capability_supply.as_ref().unwrap();
        assert_eq!(
            serde_json::to_value(
                ra.requests
                    .values()
                    .map(|r| r.demand.clone())
                    .collect::<Vec<_>>()
            )
            .unwrap(),
            serde_json::to_value(
                rb.requests
                    .values()
                    .map(|r| r.demand.clone())
                    .collect::<Vec<_>>()
            )
            .unwrap()
        );
        assert_eq!(
            serde_json::to_value(ra.report().work).unwrap(),
            serde_json::to_value(rb.report().work).unwrap()
        );
        assert_eq!(
            a.macro_planner.as_ref().unwrap().controller.intent(),
            b.macro_planner.as_ref().unwrap().controller.intent()
        );
        assert_eq!(
            a.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .current_charges(),
            b.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .current_charges()
        );
        assert_eq!(
            serde_json::to_value(&a.investment.decisions).unwrap(),
            serde_json::to_value(&b.investment.decisions).unwrap()
        );
    }
    let a = ordinary
        .strategy()
        .capability_supply
        .as_ref()
        .unwrap()
        .report();
    let b = expanded
        .strategy()
        .capability_supply
        .as_ref()
        .unwrap()
        .report();
    assert_eq!(a.records.len(), 256);
    assert!(a.records_truncated);
    assert!(b.records.len() > 256);
    assert!(!b.records_truncated);
}
