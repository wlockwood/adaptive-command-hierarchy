// Production guarantee under test: OpeningHost::update_inner is reached only through
// StrategyController::poll, which skips any observation with tick < next_update_tick and
// afterwards sets next_update_tick strictly past the polled tick. Duplicate and stale
// callbacks therefore never reach RefillBudget::admit; these tests drive that actual path.
fn refill_sched_state(c: &StrategyController<OpeningHost>) -> (usize, usize, usize) {
    let h = c.strategy();
    (
        h.plans.len(),
        h.economic_steps.len(),
        h.economic_decisions.len(),
    )
}
#[test]
fn refill_budget_sched_duplicate_and_stale_polls_on_a_wake_tick_charge_and_select_once() {
    let (mut h, s) = refill_economic_host(true);
    refill_budget_set(&mut h, 3);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s.clone());
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    let after_first = refill_sched_state(&c);
    assert_eq!(
        after_first.1, 1,
        "one real economic offer from the admitted pass"
    );
    let first = refill_budget_counters(&c);
    assert_eq!((first.admitted, first.remaining), (1, 2));
    let mut stale = s.clone();
    stale.tick = Tick(s.tick.0 - 1);
    for snapshot in [s.clone(), s.clone(), stale] {
        assert!(
            reposition_wake_poll(&mut c, snapshot).is_empty(),
            "duplicate or stale callback must not run the Host"
        );
    }
    assert_eq!(refill_sched_state(&c), after_first, "no second selection");
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (1, 2));
    assert_eq!(
        counters.repeated_or_stale, 0,
        "the controller stops them before the budget is consulted"
    );
}
#[test]
fn refill_budget_sched_duplicate_and_stale_polls_on_a_periodic_tick_run_once_and_charge_nothing() {
    let (mut h, mut s) = refill_economic_host(true);
    refill_budget_set(&mut h, 2);
    let interval = h.economic.as_ref().unwrap().interval_ticks;
    s.tick = Tick(interval);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s.clone());
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    let after_first = refill_sched_state(&c);
    let first = refill_budget_counters(&c);
    assert_eq!(
        (first.admitted, first.remaining, first.coincident_periodic),
        (0, 2, 1)
    );
    let mut stale = s.clone();
    stale.tick = Tick(interval - 1);
    for snapshot in [s.clone(), s.clone(), stale] {
        assert!(reposition_wake_poll(&mut c, snapshot).is_empty());
    }
    assert_eq!(
        refill_sched_state(&c),
        after_first,
        "periodic pass ran exactly once"
    );
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.coincident_periodic), (0, 1));
    assert_eq!(counters.repeated_or_stale, 0);
}
#[test]
fn refill_budget_sched_skipped_cadence_ticks_coalesce_a_wake_into_one_charge() {
    let (mut h, mut s) = refill_economic_host(true);
    refill_budget_set(&mut h, 5);
    let (health, speed, class) = {
        let d = h.siting.catalog.get_by_name("armck").unwrap().1;
        (
            d.health,
            d.movement.max_speed,
            d.strategic.movement_class.clone().unwrap(),
        )
    };
    let mut c = StrategyController::new(0, StrategyCadence::new(4, 0).unwrap(), h);
    reposition_wake_poll(&mut c, s.clone());
    assert_eq!(refill_budget_counters(&c).admitted, 1);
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
    for tick in 17..20 {
        s.tick = Tick(tick);
        assert!(
            reposition_wake_poll(&mut c, s.clone()).is_empty(),
            "tick {tick} is not a decision tick"
        );
        assert_eq!(refill_budget_counters(&c).admitted, 1);
    }
    s.tick = Tick(20);
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        refill_budget_counters(&c).admitted,
        2,
        "one charge for the whole skipped span"
    );
}
#[test]
fn refill_budget_sched_completion_is_not_a_wake_and_activation_charges_one_real_economic_pass() {
    let (mut h, mut s) = refill_economic_host(true);
    refill_bridge_job(&mut h, 16);
    refill_budget_set(&mut h, 5);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s.clone());
    assert_eq!(
        refill_budget_counters(&c).admitted,
        0,
        "builder is busy; nothing to wake"
    );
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
    reposition_wake_poll(&mut c, s.clone());
    assert_eq!(
        refill_budget_counters(&c).admitted,
        0,
        "completion before activation"
    );
    assert!(
        c.strategy()
            .economic_decisions
            .iter()
            .all(|r| r.tick != Tick(17))
    );
    s.tick = Tick(18);
    c.strategy_mut()
        .bridge
        .record(JobId(42), s.tick, E::Activated { frame: UnitId(42) })
        .unwrap();
    reposition_wake_poll(&mut c, s.clone());
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (1, 4));
    assert_eq!(counters.exhausted_at_tick, None);
    s.tick = Tick(19);
    reposition_wake_poll(&mut c, s);
    assert_eq!(
        refill_budget_counters(&c).admitted,
        1,
        "income or progress never charges"
    );
}
#[test]
fn refill_budget_sched_blocked_candidate_is_charged_and_does_not_leak_a_second_charge() {
    // Bootstrap gate: no active armck and no bootstrap proof, so the admitted pass declines
    // inside append_economic_work. The unit was charged before that decline.
    let (mut h, mut s) = refill_economic_host(true);
    s.units[0].definition = "armcom".into();
    refill_budget_set(&mut h, 3);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s.clone());
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(c.strategy().economic_steps.is_empty());
    assert!(c.strategy().bridge.jobs().next().is_none());
    let counters = refill_budget_counters(&c);
    assert_eq!((counters.admitted, counters.remaining), (1, 2));
    // The same blocked state on later ticks with no new wake charges nothing.
    for tick in 17..20 {
        s.tick = Tick(tick);
        reposition_wake_poll(&mut c, s.clone());
    }
    assert_eq!(refill_budget_counters(&c).admitted, 1);
}
#[test]
fn refill_budget_sched_exhausted_budget_leaves_the_periodic_pass_identical_to_unmetered() {
    let run = |metered: bool| {
        let (mut h, mut s) = refill_economic_host(true);
        let interval = h.economic.as_ref().unwrap().interval_ticks;
        if metered {
            refill_budget_set(&mut h, 1);
            let _ = h.refill_budget.admit(15, true, false); // spend the only unit
        }
        s.tick = Tick(interval);
        let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
        reposition_wake_poll(&mut c, s);
        assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
        let decisions = c
            .strategy()
            .economic_decisions
            .iter()
            .map(|r| (r.tick, r.decision.clone()))
            .collect::<Vec<_>>();
        (refill_sched_state(&c), decisions)
    };
    assert_eq!(
        run(true),
        run(false),
        "exhaustion must not change periodic selection"
    );
}
