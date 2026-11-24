// Shared timing under conditional source-backed current facts.
// The single admitted timing value is passed to begin_whole_job_frame_with_refill (accounting
// frame: whole_job.economic_due) and to append_economic_work (selection). After one update the
// frame's economic_due therefore equals the admission, and an exhausted allowance leaves the
// off-cadence tick quote-only with no job and no charge.
fn refill_budget_whole_job_poll(spend_first: bool) -> StrategyController<OpeningHost> {
    let (mut h, mut s) = whole_job_source_fixture();
    h.scheduling.event_driven_refill = true;
    h.refill_budget = crate::opening::investment_refill_budget::RefillBudget::new(Some(1)).unwrap();
    if spend_first {
        let _ = h.refill_budget.admit(100, true, false);
    }
    s.tick = Tick(181); // off every periodic boundary that divides 180
    h.snapshot = Some(s.clone());
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), h);
    let mut observation = whole_job_observation();
    observation.tick = s.tick.0;
    controller.poll(&observation);
    controller
}
#[test]
fn refill_budget_whole_job_frame_and_selection_share_the_admitted_charge() {
    let c = refill_budget_whole_job_poll(false);
    let h = c.strategy();
    assert!(h.error.is_none(), "{:?}", h.error);
    let counters = h.refill_budget.counters().unwrap();
    assert!(counters.reconciles(), "{counters:?}");
    assert_eq!((counters.admitted, counters.remaining), (1, 0));
    assert!(
        h.whole_job.economic_due,
        "the accounting frame consumed the admitted pass (and the pass reached selection)"
    );
}
#[test]
fn refill_budget_whole_job_exhausted_allowance_keeps_the_off_cadence_tick_quote_only() {
    let c = refill_budget_whole_job_poll(true);
    let h = c.strategy();
    assert!(h.error.is_none(), "{:?}", h.error);
    let counters = h.refill_budget.counters().unwrap();
    assert!(counters.reconciles(), "{counters:?}");
    assert_eq!(
        (counters.admitted, counters.suppressed_after_exhaustion),
        (1, 1)
    );
    assert!(
        !h.whole_job.economic_due,
        "frame and selection both see an off-cadence tick"
    );
    assert_eq!(h.bridge.jobs().count(), 0);
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
