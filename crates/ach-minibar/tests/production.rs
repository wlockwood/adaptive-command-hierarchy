use ach_core::brains::quartermaster::{CancelReason, JobStage, SupplyJob};
use ach_core::*;
use ach_minibar::*;

const COST: ResourceAmount = ResourceAmount::new(40.0, 20.0);

fn config(name: &str) -> EpisodeConfig {
    let mut c = EpisodeConfig {
        name: name.into(),
        ..Default::default()
    };
    c.bots[0].request_reinforcement = true;
    c.bots[0].delivery_deadline = Some(Tick(180));
    c.spawns.push(SpawnConfig {
        name: None,
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(100.0, 350.0),
        health_fraction: 1.0,
    });
    c
}

fn job(r: &EpisodeResult) -> &SupplyJob {
    r.jobs[0].as_ref().expect("the Quartermaster took a job")
}

/// Quartermaster events, in order, with the tick they happened on.
fn supply(r: &EpisodeResult) -> Vec<(u64, String)> {
    r.decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| {
            d.events
                .iter()
                .filter(|e| e.tier == Tier::Quartermaster && e.event == "supply")
                .map(move |e| (d.tick.0, e.detail.clone()))
        })
        .collect()
}
fn first_tick(r: &EpisodeResult, needle: &str) -> Option<u64> {
    supply(r)
        .into_iter()
        .find(|(_, d)| d.contains(needle))
        .map(|(t, _)| t)
}
fn handoffs(r: &EpisodeResult) -> Vec<(u64, UnitId)> {
    r.decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| {
            d.events
                .iter()
                .filter(|e| e.event == "handoff")
                .filter_map(move |e| e.unit.map(|u| (d.tick.0, u)))
        })
        .collect()
}
fn close_to(a: ResourceAmount, b: ResourceAmount) -> bool {
    (a.metal - b.metal).abs() < 0.5 && (a.energy - b.energy).abs() < 0.5
}
fn issued(r: &EpisodeResult, f: impl Fn(&CoreCommand) -> bool) -> usize {
    r.decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| &d.issued)
        .filter(|p| f(&p.command))
        .count()
}
fn queued_production(r: &EpisodeResult) -> usize {
    issued(r, |c| matches!(c, CoreCommand::QueueProduction { .. }))
}
fn canceled_production(r: &EpisodeResult) -> usize {
    issued(r, |c| matches!(c, CoreCommand::CancelProduction { .. }))
}
/// A canceled, failed or refused job must leave no extra unit behind and
/// never hand anything to a squad.
fn assert_nothing_delivered(r: &EpisodeResult) {
    assert!(!r.summary.outcomes[0].delivered);
    assert!(handoffs(r).is_empty(), "handoff after the job ended");
    assert_eq!(
        r.summary.outcomes[0].surviving_units, 2,
        "no stray unit may join the force"
    );
    assert!(first_tick(r, "delivery_acknowledged").is_none());
}
fn refusal(r: &EpisodeResult) -> String {
    supply(r)
        .into_iter()
        .find(|(_, d)| d.contains("request_refused"))
        .expect("refusal reported")
        .1
}

#[test]
fn real_factory_release_arrival_and_acknowledged_handoff() {
    let mut c = config("synthetic-reinforcement");
    c.bots[0].delivery_deadline = None;
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Delivered);
    assert!(r.summary.outcomes[0].delivered);
    assert!(
        job.accounting_errors.is_empty(),
        "{:?}",
        job.accounting_errors
    );

    // Queue acceptance, factory release and acknowledged delivery are three
    // separate facts, in this order.
    let accepted = first_tick(&r, "queue_accepted").expect("queue accepted");
    let released = first_tick(&r, "factory_released").expect("factory released");
    let delivered = first_tick(&r, "delivery_acknowledged").expect("delivery acknowledged");
    assert!(accepted < released, "acceptance is not release");
    assert!(released < delivered, "release is not delivery");
    let handoff = handoffs(&r);
    assert_eq!(handoff.len(), 1);
    assert!(handoff[0].0 >= delivered);
    assert_eq!(Some(handoff[0].1), job.unit);

    // The whole cost was spent and nothing was left reserved.
    assert!(close_to(job.spent, COST), "{:?}", job.spent);
    assert!(close_to(job.released, ResourceAmount::default()));
    assert!(!job.late);
    // The exit was briefly blocked on the way out; that passed, and the job
    // does not carry the stale blocker after delivery.
    assert!(first_tick(&r, "production_blocked").is_some());
    assert!(first_tick(&r, "blocker_cleared:ExitBlocked").is_some());
    assert_eq!(job.blocker, None);

    // One command writer: the Quartermaster steers the unit until the
    // handoff tick, then only its squad does.
    let unit = job.unit.unwrap();
    let writers: Vec<_> = r
        .decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| d.issued.iter().map(move |p| (d.tick.0, p)))
        .filter(|(_, p)| p.command.unit() == unit)
        .collect();
    assert!(!writers.is_empty());
    for (tick, p) in writers {
        if tick < handoff[0].0 {
            assert_eq!(
                p.owner,
                ControllerId(3),
                "tick {tick}: transit has one writer"
            );
        } else {
            assert_ne!(
                p.owner,
                ControllerId(3),
                "tick {tick}: Quartermaster kept writing"
            );
        }
    }
}

#[test]
fn blocked_exit_completes_construction_without_release_or_handoff() {
    let mut c = config("blocked-exit");
    c.block_factory_exit = true;
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Canceled);
    assert_eq!(job.cancel_reason, Some(CancelReason::DeadlinePassed));
    assert_eq!(job.blocker, Some(Blocker::ExitBlocked));
    assert!(
        first_tick(&r, "production_blocked").is_some(),
        "blocker reported"
    );
    assert!(first_tick(&r, "factory_released").is_none());
    assert_nothing_delivered(&r);

    // Construction finished, so its cost was spent and nothing is refunded.
    assert!(close_to(job.spent, COST), "{:?}", job.spent);
    assert!(close_to(job.released, ResourceAmount::default()));
    // The finished unit cannot be canceled out of the factory, and the
    // Quartermaster says so rather than claiming a clean cancel.
    assert!(job.release_pending);
    assert!(first_tick(&r, "cancel_may_be_ineffective").is_some());
    assert!(
        job.accounting_errors.is_empty(),
        "{:?}",
        job.accounting_errors
    );
}

#[test]
fn resource_stall_cancels_at_the_deadline_and_releases_all_authorization() {
    let mut c = config("resource-stall");
    c.starting_resources = ResourceAmount::default();
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Canceled);
    assert_eq!(job.cancel_reason, Some(CancelReason::DeadlinePassed));
    assert!(
        close_to(job.spent, ResourceAmount::default()),
        "{:?}",
        job.spent
    );
    assert!(close_to(job.released, COST), "{:?}", job.released);
    assert!(!job.release_pending, "an unstarted project really cancels");
    assert!(
        first_tick(&r, "queue_accepted").is_some(),
        "queued is not built"
    );
    assert!(first_tick(&r, "factory_released").is_none());
    assert_eq!(canceled_production(&r), 1, "one cancel, not one per tick");
    let cancel_tick = first_tick(&r, "cancel_requested").unwrap();
    assert!(
        (180..=182).contains(&cancel_tick),
        "cancel at the deadline, got {cancel_tick}"
    );
    assert_nothing_delivered(&r);
    assert!(
        job.accounting_errors.is_empty(),
        "{:?}",
        job.accounting_errors
    );
}

#[test]
fn partial_construction_keeps_actual_spend_and_releases_only_the_rest() {
    let mut c = config("partial-spend");
    c.starting_resources = ResourceAmount::new(20.0, 10.0);
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Canceled);
    assert!(
        job.spent.metal > 1.0,
        "some construction happened: {:?}",
        job.spent
    );
    assert!(
        job.spent.metal < COST.metal - 1.0,
        "but not all: {:?}",
        job.spent
    );
    // Spend plus release accounts for exactly the reservation.
    assert!(
        close_to(job.spent.plus(job.released), COST),
        "spent {:?} + released {:?}",
        job.spent,
        job.released
    );
    assert_nothing_delivered(&r);
}

#[test]
fn offer_that_cannot_arrive_in_time_is_refused_with_no_reservation_or_queue() {
    let mut c = config("late-offer");
    c.bots[0].delivery_deadline = Some(Tick(50));
    let r = run_episode(&c).unwrap();
    assert!(r.jobs[0].is_none(), "no job, so nothing reserved");
    assert_eq!(queued_production(&r), 0);
    assert!(
        r.actions
            .iter()
            .all(|a| !matches!(a.action, minibar::StrategyAction::FactoryQueue { .. })),
        "the factory was never asked to build"
    );
    let detail = refusal(&r);
    assert!(
        detail.contains("eta_after_deadline") && detail.contains("DeliveryTooLate"),
        "{detail}"
    );
    assert_nothing_delivered(&r);
}

#[test]
fn missing_factory_and_unknown_product_are_blockers_not_jobs() {
    let mut c = config("no-factory");
    c.spawns.retain(|s| s.definition != "fixture-factory");
    let r = run_episode(&c).unwrap();
    assert!(r.jobs[0].is_none());
    assert_eq!(queued_production(&r), 0);
    let detail = refusal(&r);
    assert!(
        detail.contains("no_capable_factory") && detail.contains("MissingPrerequisite"),
        "{detail}"
    );

    let mut c = config("unknown-product");
    c.bots[0].product = "no-such-unit".into();
    let r = run_episode(&c).unwrap();
    assert!(r.jobs[0].is_none());
    assert!(refusal(&r).contains("product_not_producible"));
}

#[test]
fn a_destroyed_factory_fails_the_job_at_once_and_keeps_only_the_actual_spend() {
    let mut c = config("factory-destroyed");
    // Half the resources: construction is under way, and stalled, when the
    // factory is shot down.
    c.starting_resources = ResourceAmount::new(20.0, 10.0);
    // A frail factory with two enemy gunners next to it, held there by their
    // own mission so they stay in range.
    c.spawns.retain(|s| s.side == 0);
    for s in c.spawns.iter_mut() {
        if s.definition == "fixture-factory" {
            s.health_fraction = 0.1;
        }
    }
    for z in [350.0, 330.0] {
        c.spawns.push(SpawnConfig {
            name: None,
            side: 1,
            definition: "fixture-foe".into(),
            position: Point2::new(140.0, z),
            health_fraction: 1.0,
        });
    }
    c.bots[1].region = Region {
        center: Point2::new(140.0, 340.0),
        radius: 60.0,
    };
    c.bots[1].rally = Point2::new(140.0, 340.0);
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Failed);
    assert_eq!(job.blocker, Some(Blocker::MissingPrerequisite));
    let lost = first_tick(&r, "factory_lost").expect("loss reported");
    let queued = first_tick(&r, "queue_accepted").expect("production had started");
    assert!(
        queued + 10 < lost && lost < 170,
        "mid-production, well before the deadline: queued {queued}, lost {lost}"
    );
    assert!(
        job.spent.metal > 1.0,
        "construction had begun: {:?}",
        job.spent
    );
    assert!(
        close_to(job.spent.plus(job.released), COST),
        "spent {:?} + released {:?}",
        job.spent,
        job.released
    );
    assert_eq!(
        canceled_production(&r),
        0,
        "nothing to cancel on a dead factory"
    );
    assert!(first_tick(&r, "factory_released").is_none());
    assert!(handoffs(&r).is_empty());
}

#[test]
fn canceled_production_runs_are_deterministic() {
    let mut c = config("determinism");
    c.starting_resources = ResourceAmount::default();
    let a = run_episode(&c).unwrap();
    let b = run_episode(&c).unwrap();
    assert_eq!(a.state_hashes, b.state_hashes);
    assert_eq!(a.decisions, b.decisions);
}

/// What the engine really spent on side 0, found by replaying the exact
/// orders the bot issued into a fresh world.
fn engine_spend(c: &EpisodeConfig, r: &EpisodeResult) -> ResourceAmount {
    let mut w = build_world(c).unwrap();
    let mut ordered = r.actions.clone();
    ordered.sort_by_key(|a| (a.apply_at_tick, a.side, a.sequence));
    let mut next = 0;
    while w.tick < r.summary.ticks {
        w.observation(0).unwrap();
        w.observation(1).unwrap();
        while next < ordered.len() && ordered[next].apply_at_tick <= w.tick {
            w.enqueue_action(ordered[next].clone());
            next += 1;
        }
        w.step();
    }
    ResourceAmount::new(
        w.teams[0].economy.metal.stats.spent,
        w.teams[0].economy.energy.stats.spent,
    )
}

#[test]
fn a_factory_killed_mid_build_with_live_resources_is_charged_its_actual_spend() {
    let mut c = config("factory-killed-live");
    // Isolate accounting after a deliberately scripted suicidal factory rush.
    // Current tactical force/spacing guards may correctly refuse this attack.
    c.bots[1].combat_execution = ach_core::CombatExecution::Historical;
    // Full stock, so construction runs at full speed and is well under way
    // when the factory is shot down. Enemy gunners walk into range and fire
    // as soon as they arrive (tick ~14 of a ~30 tick build).
    c.spawns.retain(|s| s.side == 0);
    for s in c.spawns.iter_mut() {
        if s.definition == "fixture-factory" {
            s.health_fraction = 0.01;
        }
    }
    for z in [350.0, 330.0] {
        c.spawns.push(SpawnConfig {
            name: None,
            side: 1,
            definition: "fixture-foe".into(),
            position: Point2::new(190.0, z),
            health_fraction: 1.0,
        });
    }
    c.bots[1].region = Region {
        center: Point2::new(140.0, 340.0),
        radius: 60.0,
    };
    c.bots[1].rally = Point2::new(140.0, 340.0);
    let r = run_episode(&c).unwrap();
    let job = job(&r);
    assert_eq!(job.stage, JobStage::Failed, "{:?}", supply(&r));
    assert!(
        job.accounting_errors.is_empty(),
        "{:?}",
        job.accounting_errors
    );
    let actual = engine_spend(&c, &r);
    assert!(
        actual.metal > 1.0 && actual.metal < COST.metal - 1.0,
        "the factory should die part-way through the build, spent {actual:?}"
    );
    // The job is charged what the engine really spent, not a guess made
    // before the factory died, and the rest goes back to the budget.
    assert!(
        close_to(job.spent, actual),
        "job charged {:?}, engine spent {actual:?}",
        job.spent
    );
    assert!(close_to(job.spent.plus(job.released), COST));
    assert!(first_tick(&r, "factory_released").is_none());
    assert!(handoffs(&r).is_empty());
}
