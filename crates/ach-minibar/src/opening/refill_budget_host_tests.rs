// Conditional Host fixtures with supplied current facts and an immutable map.
fn refill_budget_set(h: &mut OpeningHost, allowance: u64) {
    h.refill_budget =
        super::super::super::investment_refill_budget::RefillBudget::new(Some(allowance)).unwrap();
}
fn refill_budget_counters(
    c: &StrategyController<OpeningHost>,
) -> super::super::super::RefillCounters {
    let counters = c.strategy().refill_budget.counters().unwrap();
    assert!(counters.reconciles(), "{counters:?}");
    counters
}
#[test]
fn refill_budget_admitted_wake_offers_power_off_cadence_and_charges_once() {
    let (mut h, s) = refill_economic_host(true);
    refill_budget_set(&mut h, 3);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(c.strategy().economic_steps.len(), 1);
    let counters = refill_budget_counters(&c);
    assert_eq!(
        (counters.configured, counters.admitted, counters.remaining),
        (3, 1, 2)
    );
    assert!(!counters.exhausted);
}
#[test]
fn refill_budget_exhausted_allowance_suppresses_the_extra_economic_pass() {
    let (mut h, s) = refill_economic_host(true);
    refill_budget_set(&mut h, 1);
    // Spend the only unit on an earlier wake tick.
    let _ = h.refill_budget.admit(15, true, false);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(
        c.strategy().economic_steps.is_empty(),
        "exhausted allowance must not run the off-cadence economic pass"
    );
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (1, 0));
    assert!(counters.exhausted);
    assert_eq!(counters.exhausted_at_tick, Some(15));
    assert_eq!(counters.suppressed_after_exhaustion, 1);
}
#[test]
fn refill_budget_charges_an_admitted_pass_even_when_it_selects_nothing() {
    let (mut h, s) = refill_economic_host(true);
    h.ledger_limit = ResourceAmount::default();
    refill_budget_set(&mut h, 2);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(c.strategy().economic_steps.is_empty());
    assert!(c.strategy().bridge.jobs().next().is_none());
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (1, 1));
}
#[test]
fn refill_budget_wake_on_the_periodic_cadence_is_not_charged() {
    let (mut h, mut s) = refill_economic_host(true);
    refill_budget_set(&mut h, 2);
    let interval = h.economic.as_ref().unwrap().interval_ticks;
    s.tick = Tick(interval);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s);
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (0, 2));
    assert_eq!(counters.coincident_periodic, 1);
}
#[test]
fn refill_budget_completion_charges_only_after_activation() {
    let (mut h, mut s) = refill_host(true);
    refill_bridge_job(&mut h, 16);
    refill_budget_set(&mut h, 5);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    assert_eq!(refill_budget_counters(&c).admitted, 0);
    s.tick = Tick(17);
    c.strategy_mut()
        .bridge
        .record(
            JobId(42),
            s.tick,
            E::Completed {
                project: ach_core::opening::ConstructionId(42),
                frame: UnitId(42),
            },
        )
        .unwrap();
    assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    assert_eq!(
        refill_budget_counters(&c).admitted,
        0,
        "completion before activation is not a wake and charges nothing"
    );
    s.tick = Tick(18);
    c.strategy_mut()
        .bridge
        .record(JobId(42), s.tick, E::Activated { frame: UnitId(42) })
        .unwrap();
    assert_eq!(refill_repairs(&reposition_wake_poll(&mut c, s.clone())), 1);
    assert_eq!(refill_budget_counters(&c).admitted, 1);
    s.tick = Tick(19);
    assert!(reposition_wake_poll(&mut c, s).is_empty());
    assert_eq!(
        refill_budget_counters(&c).admitted,
        1,
        "income does not charge"
    );
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
}
#[test]
fn refill_budget_new_builder_charges_once_and_a_repeated_tick_never_charges_again() {
    let (mut h, mut s) = refill_host(true);
    refill_budget_set(&mut h, 5);
    let (health, speed, class) = {
        let d = h.siting.catalog.get_by_name("armck").unwrap().1;
        (
            d.health,
            d.movement.max_speed,
            d.strategic.movement_class.clone().unwrap(),
        )
    };
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert_eq!(refill_repairs(&reposition_wake_poll(&mut c, s.clone())), 1);
    assert_eq!(refill_budget_counters(&c).admitted, 1);
    s.tick = Tick(17);
    s.units.push(OwnUnit {
        id: UnitId(4),
        definition: "armck".into(),
        position: Point2::new(640., 1056.),
        health,
        max_health: health,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed,
    });
    s.own_movement_classes.insert(UnitId(4), class);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(refill_budget_counters(&c).admitted, 2);
    // A repeated callback for the already-decided tick cannot charge or admit again.
    let again = c.strategy_mut().refill_budget.admit(17, true, false);
    assert!(!again.refill());
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.repeated_or_stale), (2, 1));
}
#[test]
fn refill_budget_exhaustion_does_not_stop_unrelated_builder_utility() {
    let (mut h, s) = refill_host(true);
    refill_budget_set(&mut h, 1);
    let _ = h.refill_budget.admit(1, true, false);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        refill_repairs(&actions),
        1,
        "builder repair utility still follows the raw wake after exhaustion"
    );
    assert_eq!(refill_budget_counters(&c).suppressed_after_exhaustion, 1);
}
#[test]
fn refill_budget_unmetered_host_is_the_previous_behavior_with_no_new_output() {
    let (h, s) = refill_economic_host(true);
    assert!(!h.refill_budget.is_metered());
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(c.strategy().economic_steps.len(), 1);
    assert!(c.strategy().refill_budget.counters().is_none());
}
include!("refill_budget_scheduler_tests.rs");
