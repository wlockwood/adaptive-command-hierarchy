use std::collections::BTreeMap;

use ach_core::{BuilderWorkKind, CoreError, ResourceAmount, Tick, UnitId};
pub use ach_core::{build_priority, opening, opening_policy};
use build_priority::{BuildPriorityProjectStatus, BuildPriorityReason};
use opening::ConstructionId;

use ach_core::build_power_allocation::{
    AllocationConfig, AllocationEconomy, AllocationIdleReason, AllocationInput,
    BuildPowerAllocator, BuilderAgentSpec, WorkDetail, WorkId, WorkOffer,
};

fn builder(id: u64, power: f64) -> BuilderAgentSpec {
    BuilderAgentSpec {
        builder: UnitId(id),
        build_power: power,
        speed: 36.0,
        alive: true,
        active: true,
        busy_primary: false,
        safe_origin: true,
        current_project: None,
        currently_working: false,
    }
}

fn econ(
    stocks: (f64, f64),
    income: (f64, f64),
    committed: (f64, f64),
    reserve: (f64, f64),
) -> AllocationEconomy {
    AllocationEconomy {
        stocks: ResourceAmount::new(stocks.0, stocks.1),
        income_per_second: ResourceAmount::new(income.0, income.1),
        upkeep_per_second: ResourceAmount::default(),
        committed_per_second: ResourceAmount::new(committed.0, committed.1),
        capacity: ResourceAmount::new(1000.0, 1000.0),
        repair_cost_factor: ResourceAmount::default(),
        authorized_reserve: ResourceAmount::new(reserve.0, reserve.1),
    }
}

fn assist_offer(
    target: u64,
    project: u64,
    remaining_work: f64,
    cost_per_power: (f64, f64),
    existing_assistants: usize,
    max_assistants: Option<usize>,
    urgency: u8,
) -> WorkOffer {
    WorkOffer {
        detail: WorkDetail::Assist {
            target: UnitId(target),
            project: ConstructionId(project),
            status: BuildPriorityProjectStatus::Active,
            progress: 0.25,
            remaining_work,
            cost_per_power: ResourceAmount::new(cost_per_power.0, cost_per_power.1),
            existing_assistants,
            max_assistants,
            urgency,
        },
        owned: true,
        live: true,
        default_safe: true,
        default_travel_seconds: 1.0,
        safe_by_builder: BTreeMap::new(),
        travel_seconds_by_builder: BTreeMap::new(),
    }
}

#[test]
fn surplus_builders_fan_out_across_competing_jobs() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    assert_eq!(alloc.config(), &AllocationConfig::default());
    let input = AllocationInput {
        tick: Tick(30),
        limit: Tick(9000),
        economy: econ((300.0, 600.0), (15.0, 60.0), (0.0, 0.0), (0.0, 0.0)),
        builders: vec![builder(1, 80.0), builder(2, 80.0), builder(3, 80.0)],
        offers: vec![
            assist_offer(100, 10, 600.0, (0.02, 0.05), 0, Some(2), 1),
            WorkOffer {
                detail: WorkDetail::ProductionHandoff {
                    producer: UnitId(200),
                    queued_work: 500.0,
                    cost_per_power: ResourceAmount::new(0.02, 0.04),
                    existing_assistants: 0,
                    max_assistants: Some(2),
                    urgency: 0,
                },
                owned: true,
                live: true,
                default_safe: true,
                default_travel_seconds: 1.0,
                safe_by_builder: BTreeMap::new(),
                travel_seconds_by_builder: BTreeMap::new(),
            },
        ],
    };

    let plan = alloc.plan(&input).unwrap();
    assert_eq!(plan.assignments.len(), 3);
    let assist_count = plan
        .assignments
        .values()
        .filter(|a| matches!(a.work, WorkId::Assist { .. }))
        .count();
    let handoff_count = plan
        .assignments
        .values()
        .filter(|a| matches!(a.work, WorkId::ProductionHandoff { .. }))
        .count();
    assert_eq!(
        assist_count, 2,
        "primary urgent build respects assistant cap"
    );
    assert_eq!(
        handoff_count, 1,
        "surplus builder fans out to queued factory production"
    );
}

#[test]
fn energy_starvation_blocks_draining_work_and_routes_to_reclaim_or_free_repair() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let input = AllocationInput {
        tick: Tick(30),
        limit: Tick(9000),
        // Critical energy starvation (-8 E/s net, 0 energy stock); large fake metal stock & fake reserve.
        economy: AllocationEconomy {
            stocks: ResourceAmount::new(200.0, 0.0),
            income_per_second: ResourceAmount::new(10.0, 5.0),
            upkeep_per_second: ResourceAmount::new(0.0, 13.0),
            committed_per_second: ResourceAmount::default(),
            capacity: ResourceAmount::new(1000.0, 1000.0),
            repair_cost_factor: ResourceAmount::default(),
            authorized_reserve: ResourceAmount::new(500.0, 5000.0),
        },
        builders: vec![builder(1, 80.0), builder(2, 80.0), builder(3, 80.0)],
        offers: vec![
            assist_offer(100, 10, 600.0, (0.05, 0.5), 0, Some(3), 1),
            WorkOffer {
                detail: WorkDetail::Reclaim {
                    target: UnitId(300),
                    recoverable: ResourceAmount::new(0.0, 180.0),
                    estimated_work: 200.0,
                    disclosed: true,
                    urgency: 0,
                },
                owned: false,
                live: true,
                default_safe: true,
                default_travel_seconds: 1.5,
                safe_by_builder: BTreeMap::new(),
                travel_seconds_by_builder: BTreeMap::new(),
            },
            WorkOffer {
                detail: WorkDetail::Repair {
                    target: UnitId(400),
                    health_fraction: 0.4,
                    remaining_work: 300.0,
                    full_cost: ResourceAmount::new(120.0, 200.0),
                    build_time: 120.0,
                    existing_assistants: 0,
                    max_assistants: Some(1),
                    urgency: 1,
                },
                owned: true,
                live: true,
                default_safe: true,
                default_travel_seconds: 1.0,
                safe_by_builder: BTreeMap::new(),
                travel_seconds_by_builder: BTreeMap::new(),
            },
        ],
    };

    let plan = alloc.plan(&input).unwrap();
    // Builder 1 & 2 cover energy reclaim (max 1) + free repair (max 1); builder 3 gets EnergyStarved on costly Assist!
    assert_eq!(plan.assignments.len(), 2);
    assert!(
        plan.assignments
            .values()
            .any(|p| matches!(p.command, BuilderWorkKind::Reclaim { .. })),
        "energy reclaim selected during energy starvation"
    );
    assert!(
        plan.assignments
            .values()
            .any(|p| matches!(p.command, BuilderWorkKind::Repair { .. })),
        "zero-cost repair remains eligible during energy starvation"
    );
    assert!(
        !plan
            .assignments
            .values()
            .any(|p| matches!(p.command, BuilderWorkKind::Assist { .. })),
        "draining Assist must NOT use authorized_reserve as spendable energy cash"
    );
    assert_eq!(
        plan.idle_builders.get(&UnitId(3)).map(|d| d.reason),
        Some(AllocationIdleReason::EnergyStarved)
    );
}

#[test]
fn authorized_reserve_is_never_reinterpreted_as_upfront_cash() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let input = AllocationInput {
        tick: Tick(15),
        limit: Tick(9000),
        // Zero native stocks/income, huge authorized_reserve -> must STILL fail affordability.
        economy: econ((0.0, 0.0), (0.0, 0.0), (0.0, 0.0), (10_000.0, 50_000.0)),
        builders: vec![builder(1, 100.0)],
        offers: vec![assist_offer(100, 10, 400.0, (0.05, 0.2), 0, Some(1), 2)],
    };
    let plan = alloc.plan(&input).unwrap();
    assert!(plan.assignments.is_empty());
    assert_eq!(
        plan.idle_builders.get(&UnitId(1)).map(|d| d.reason),
        Some(AllocationIdleReason::EnergyStarved)
    );
}

#[test]
fn urgent_defense_preempts_ordinary_work_and_never_promotes_all_builders() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let econ_ok = econ((400.0, 800.0), (20.0, 80.0), (0.0, 0.0), (0.0, 0.0));

    // Tick 30: Builders work on low-urgency project 1.
    let plan1 = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ_ok.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0), builder(3, 80.0)],
            offers: vec![assist_offer(101, 1, 1200.0, (0.01, 0.01), 0, Some(3), 0)],
        })
        .unwrap();
    assert_eq!(plan1.assignments.len(), 3);
    assert!(plan1.assignments.values().all(|p| !p.high_priority));

    // Tick 45 (< min_dwell_ticks=45 elapsed since 30): high-urgency (urgency=3) defense appears.
    // Up to MAX_BUILDERS (=2, and < all 3 eligible builders!) get promoted; 3rd builder NEVER becomes high priority.
    let plan2 = alloc
        .plan(&AllocationInput {
            tick: Tick(45),
            limit: Tick(9000),
            economy: econ_ok,
            builders: vec![builder(1, 80.0), builder(2, 80.0), builder(3, 80.0)],
            offers: vec![
                assist_offer(101, 1, 1200.0, (0.01, 0.01), 0, Some(3), 0),
                assist_offer(102, 2, 1000.0, (0.01, 0.01), 0, Some(3), 3),
            ],
        })
        .unwrap();

    let high_count = plan2
        .assignments
        .values()
        .filter(|p| p.high_priority)
        .count();
    assert!(high_count >= 1 && high_count <= 2);
    assert!(
        high_count < plan2.assignments.len(),
        "must never send every builder to high priority"
    );
    assert!(
        plan2
            .priority_changes
            .iter()
            .all(|c| !c.high || c.expires > Tick(45) && c.expires <= Tick(9000))
    );
}

#[test]
fn lost_builder_releases_priority_and_remaining_builders_recover_work() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let econ_ok = econ((400.0, 800.0), (20.0, 80.0), (0.0, 0.0), (0.0, 0.0));

    let p1 = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ_ok.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![
                assist_offer(102, 2, 500.0, (0.01, 0.01), 0, Some(1), 2),
                assist_offer(103, 3, 500.0, (0.01, 0.01), 0, Some(1), 0),
            ],
        })
        .unwrap();
    let high_builder = p1
        .priority_changes
        .iter()
        .find(|c| c.high)
        .expect("one builder promoted on urgent job")
        .builder;
    let survivor = if high_builder == UnitId(1) {
        UnitId(2)
    } else {
        UnitId(1)
    };

    // High-priority builder is lost on tick 60!
    let mut lost_spec = builder(high_builder.0, 80.0);
    lost_spec.alive = false;
    lost_spec.active = false;
    let p2 = alloc
        .plan(&AllocationInput {
            tick: Tick(60),
            limit: Tick(9000),
            economy: econ_ok,
            builders: vec![lost_spec, builder(survivor.0, 80.0)],
            offers: vec![
                assist_offer(102, 2, 500.0, (0.01, 0.01), 0, Some(1), 2),
                assist_offer(103, 3, 500.0, (0.01, 0.01), 0, Some(1), 0),
            ],
        })
        .unwrap();

    assert!(p2.priority_changes.iter().any(|c| {
        c.builder == high_builder && !c.high && c.reason == BuildPriorityReason::Lost
    }));
    assert_eq!(
        p2.idle_builders.get(&high_builder).map(|d| d.reason),
        Some(AllocationIdleReason::LostOrInactive)
    );
    assert_eq!(
        p2.assignments.get(&survivor).map(|w| w.work),
        Some(WorkId::Assist {
            target: UnitId(102),
            project: ConstructionId(2),
        }),
        "surviving builder picks up orphaned urgent project"
    );
}

#[test]
fn assistant_saturation_and_already_covered_work_report_idle_reasons() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let plan = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((500.0, 900.0), (20.0, 80.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            // Remaining work = 120; 1 builder finishes within 1.5s, cap=1 so builder 2 hits saturation!
            offers: vec![assist_offer(100, 10, 120.0, (0.01, 0.01), 0, Some(1), 1)],
        })
        .unwrap();

    assert_eq!(plan.assignments.len(), 1);
    assert_eq!(plan.idle_builders.len(), 1);
    let reason = plan.idle_builders.values().next().unwrap().reason;
    assert_eq!(reason, AllocationIdleReason::AssistantSaturated);
}

#[test]
fn repair_vs_reclaim_chooses_higher_safe_marginal_value() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let plan = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((300.0, 600.0), (15.0, 50.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![
                WorkOffer {
                    detail: WorkDetail::Reclaim {
                        target: UnitId(301),
                        recoverable: ResourceAmount::new(80.0, 0.0),
                        estimated_work: 100.0,
                        disclosed: true,
                        urgency: 0,
                    },
                    owned: false,
                    live: true,
                    default_safe: true,
                    default_travel_seconds: 2.0,
                    safe_by_builder: BTreeMap::new(),
                    travel_seconds_by_builder: BTreeMap::new(),
                },
                WorkOffer {
                    detail: WorkDetail::Repair {
                        target: UnitId(302),
                        health_fraction: 0.25,
                        remaining_work: 300.0,
                        full_cost: ResourceAmount::new(200.0, 200.0),
                        build_time: 100.0,
                        existing_assistants: 0,
                        max_assistants: Some(1),
                        urgency: 1,
                    },
                    owned: true,
                    live: true,
                    default_safe: true,
                    default_travel_seconds: 1.0,
                    safe_by_builder: BTreeMap::new(),
                    travel_seconds_by_builder: BTreeMap::new(),
                },
            ],
        })
        .unwrap();

    assert!(matches!(
        plan.assignments.get(&UnitId(1)).map(|p| p.work),
        Some(WorkId::Repair {
            target: UnitId(302)
        })
    ));
}

#[test]
fn anti_thrash_hysteresis_holds_valid_assignment_until_dwell_and_margin_clear() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let eco = econ((400.0, 800.0), (20.0, 80.0), (0.0, 0.0), (0.0, 0.0));

    // Tick 10: assigns to project 1 (travel=1.5s, work=500).
    let mut offer1 = assist_offer(101, 1, 500.0, (0.01, 0.01), 0, Some(2), 0);
    offer1.default_travel_seconds = 1.5;
    let p1 = alloc
        .plan(&AllocationInput {
            tick: Tick(10),
            limit: Tick(9000),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0)],
            offers: vec![offer1.clone()],
        })
        .unwrap();
    assert_eq!(
        p1.assignments.get(&UnitId(1)).map(|p| p.work),
        Some(WorkId::Assist {
            target: UnitId(101),
            project: ConstructionId(1),
        })
    );

    // Tick 25 (< min_dwell 45): slightly closer non-emergency project 2 appears (travel=1.0s).
    // Hysteresis must keep builder on project 1!
    let mut offer2 = assist_offer(102, 2, 500.0, (0.01, 0.01), 0, Some(2), 0);
    offer2.default_travel_seconds = 1.0;
    let p2 = alloc
        .plan(&AllocationInput {
            tick: Tick(25),
            limit: Tick(9000),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0)],
            offers: vec![offer1.clone(), offer2],
        })
        .unwrap();
    let kept = p2.assignments.get(&UnitId(1)).unwrap();
    assert_eq!(
        kept.work,
        WorkId::Assist {
            target: UnitId(101),
            project: ConstructionId(1),
        }
    );
    assert!(kept.kept_by_hysteresis);

    // Tick 70 (>= min_dwell 45 elapsed): higher-value project 3 exceeds 1.25x margin -> switches cleanly.
    let mut offer3 = assist_offer(103, 3, 600.0, (0.01, 0.01), 0, Some(2), 1);
    offer3.default_travel_seconds = 0.5;
    let p3 = alloc
        .plan(&AllocationInput {
            tick: Tick(70),
            limit: Tick(9000),
            economy: eco,
            builders: vec![builder(1, 80.0)],
            offers: vec![offer1, offer3],
        })
        .unwrap();
    assert_eq!(
        p3.assignments.get(&UnitId(1)).map(|p| p.work),
        Some(WorkId::Assist {
            target: UnitId(103),
            project: ConstructionId(3),
        })
    );
}

#[test]
fn temporary_high_priority_releases_on_complete_cancel_and_deadline() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let eco = econ((400.0, 800.0), (20.0, 80.0), (0.0, 0.0), (0.0, 0.0));

    // Case A: Completion release.
    let p1 = alloc
        .plan(&AllocationInput {
            tick: Tick(10),
            limit: Tick(500),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![assist_offer(101, 1, 400.0, (0.01, 0.01), 0, Some(1), 2)],
        })
        .unwrap();
    let leased_b = p1.priority_changes.iter().find(|c| c.high).unwrap().builder;

    let mut done_offer = assist_offer(101, 1, 0.0, (0.01, 0.01), 0, Some(1), 2);
    if let WorkDetail::Assist {
        status, progress, ..
    } = &mut done_offer.detail
    {
        *status = BuildPriorityProjectStatus::Complete;
        *progress = 1.0;
    }
    let p2 = alloc
        .plan(&AllocationInput {
            tick: Tick(40),
            limit: Tick(500),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![done_offer],
        })
        .unwrap();
    assert!(p2.priority_changes.iter().any(|c| {
        c.builder == leased_b && !c.high && c.reason == BuildPriorityReason::Complete
    }));

    // Case B: Cancel and Deadline release after cooldown passes (tick 40 + 300 = 340).
    let mut alloc2 = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let q1 = alloc2
        .plan(&AllocationInput {
            tick: Tick(100),
            limit: Tick(450),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![assist_offer(201, 11, 800.0, (0.01, 0.01), 0, Some(1), 2)],
        })
        .unwrap();
    let leased_b2 = q1.priority_changes.iter().find(|c| c.high).unwrap().builder;
    let mut cancel_offer = assist_offer(201, 11, 800.0, (0.01, 0.01), 0, Some(1), 2);
    if let WorkDetail::Assist { status, .. } = &mut cancel_offer.detail {
        *status = BuildPriorityProjectStatus::Canceled;
    }
    let q2 = alloc2
        .plan(&AllocationInput {
            tick: Tick(120),
            limit: Tick(450),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![cancel_offer],
        })
        .unwrap();
    assert!(q2.priority_changes.iter().any(|c| {
        c.builder == leased_b2 && !c.high && c.reason == BuildPriorityReason::Canceled
    }));

    // Case C: Explicit deadline expiration at limit/lease expiry.
    let mut alloc3 = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let mut advancing = assist_offer(301, 21, 1200.0, (0.01, 0.01), 0, Some(1), 2);
    let r1 = alloc3
        .plan(&AllocationInput {
            tick: Tick(10),
            limit: Tick(1200),
            economy: eco.clone(),
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![advancing.clone()],
        })
        .unwrap();
    let prom = r1.priority_changes.iter().find(|c| c.high).unwrap();
    let expires = prom.expires;
    if let WorkDetail::Assist { progress, .. } = &mut advancing.detail {
        *progress = 0.65;
    }
    let r2 = alloc3
        .plan(&AllocationInput {
            tick: expires,
            limit: Tick(1200),
            economy: eco,
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![advancing],
        })
        .unwrap();
    assert!(r2.priority_changes.iter().any(|c| {
        c.builder == prom.builder && !c.high && c.reason == BuildPriorityReason::Expired
    }));
}

#[test]
fn idle_diagnostics_report_busy_unsafe_travel_and_non_monotonic_tick_fails() {
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let mut b1 = builder(1, 80.0);
    b1.busy_primary = true;
    let mut b2 = builder(2, 80.0);
    b2.safe_origin = false;
    let b3 = builder(3, 80.0);

    let mut far_offer = assist_offer(500, 50, 300.0, (0.01, 0.01), 0, Some(2), 0);
    far_offer.default_travel_seconds = 15.0; // > horizon 8.0s

    let plan = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (15.0, 50.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![b1, b2, b3],
            offers: vec![far_offer.clone()],
        })
        .unwrap();

    assert_eq!(
        plan.idle_builders.get(&UnitId(1)).map(|d| d.reason),
        Some(AllocationIdleReason::BusyPrimary)
    );
    assert_eq!(
        plan.idle_builders.get(&UnitId(2)).map(|d| d.reason),
        Some(AllocationIdleReason::OriginUnsafe)
    );
    assert_eq!(
        plan.idle_builders.get(&UnitId(3)).map(|d| d.reason),
        Some(AllocationIdleReason::TravelTooLong)
    );

    // Repeated/stale tick fails closed cleanly.
    let err = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (15.0, 50.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(3, 80.0)],
            offers: vec![far_offer],
        })
        .unwrap_err();
    assert_eq!(err, CoreError::InvalidInput);
}

#[test]
fn cumulative_reclaim_headroom_and_shared_assistant_budgets_never_overcommit() {
    // 1. Cumulative reclaim headroom: spare metal = 600, two 400-metal reclaims cannot both run.
    let mut alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let mut headroom_econ = econ((400.0, 500.0), (0.0, 50.0), (0.0, 0.0), (0.0, 0.0));
    headroom_econ.capacity = ResourceAmount::new(1000.0, 1000.0);
    let reclaim_a = WorkOffer {
        detail: WorkDetail::Reclaim {
            target: UnitId(701),
            recoverable: ResourceAmount::new(400.0, 0.0),
            estimated_work: 200.0,
            disclosed: true,
            urgency: 0,
        },
        owned: false,
        live: true,
        default_safe: true,
        default_travel_seconds: 1.0,
        safe_by_builder: BTreeMap::new(),
        travel_seconds_by_builder: BTreeMap::new(),
    };
    let reclaim_b = WorkOffer {
        detail: WorkDetail::Reclaim {
            target: UnitId(702),
            recoverable: ResourceAmount::new(400.0, 0.0),
            estimated_work: 200.0,
            disclosed: true,
            urgency: 0,
        },
        owned: false,
        live: true,
        default_safe: true,
        default_travel_seconds: 1.0,
        safe_by_builder: BTreeMap::new(),
        travel_seconds_by_builder: BTreeMap::new(),
    };

    let reclaim_plan = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: headroom_econ,
            builders: vec![builder(1, 80.0), builder(2, 80.0)],
            offers: vec![reclaim_a.clone(), reclaim_b.clone()],
        })
        .unwrap();
    assert_eq!(
        reclaim_plan.assignments.len(),
        1,
        "cumulative 400+400 reclaim must not overflow 600 spare storage"
    );
    assert_eq!(reclaim_plan.idle_builders.len(), 1);

    // Next tick with only 300 spare storage cleanly emits HeadroomFull for a 400 reclaim.
    let mut full_econ = econ((700.0, 500.0), (0.0, 50.0), (0.0, 0.0), (0.0, 0.0));
    full_econ.capacity = ResourceAmount::new(1000.0, 1000.0);
    let full_plan = alloc
        .plan(&AllocationInput {
            tick: Tick(35),
            limit: Tick(9000),
            economy: full_econ,
            builders: vec![builder(1, 80.0)],
            offers: vec![reclaim_b],
        })
        .unwrap();
    assert!(full_plan.assignments.is_empty());
    assert_eq!(
        full_plan.idle_builders.get(&UnitId(1)).map(|d| d.reason),
        Some(AllocationIdleReason::HeadroomFull)
    );

    // 2. Simultaneous assistants share one remaining_work budget.
    let mut work_alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let covered_plan = work_alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((500.0, 500.0), (50.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 100.0), builder(2, 100.0)],
            offers: vec![assist_offer(100, 10, 500.0, (0.02, 0.02), 0, Some(4), 0)],
        })
        .unwrap();
    assert_eq!(covered_plan.assignments.len(), 1);
    assert_eq!(
        covered_plan.idle_builders.get(&UnitId(2)).map(|d| d.reason),
        Some(AllocationIdleReason::WorkAlreadyCovered)
    );

    // 3. Simultaneous assistants share cumulative streaming cash drain against stocks/income.
    let mut cash_alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let cash_plan = cash_alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            // Drain per 100-BP builder: (2.0 M/s, 2.0 E/s). Stock 0.5 + income 1.8 = 2.3/s (fits 1, not 2!).
            economy: econ((0.5, 500.0), (1.8, 100.0), (0.0, 0.0), (500.0, 500.0)),
            builders: vec![builder(1, 100.0), builder(2, 100.0)],
            offers: vec![assist_offer(101, 11, 2000.0, (0.02, 0.02), 0, Some(4), 0)],
        })
        .unwrap();
    assert_eq!(cash_plan.assignments.len(), 1);
    assert_eq!(
        cash_plan.idle_builders.get(&UnitId(2)).map(|d| d.reason),
        Some(AllocationIdleReason::MetalStarved)
    );
}

#[test]
fn same_tick_corrected_retry_and_zero_weight_skip_work_cleanly() {
    let mut cfg = AllocationConfig::default();
    cfg.repair_weight = 0.0;
    let mut alloc = BuildPowerAllocator::new(cfg).unwrap();

    // Past/equal limit rejected without advancing last_tick.
    let err_limit = alloc
        .plan(&AllocationInput {
            tick: Tick(50),
            limit: Tick(50),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![assist_offer(100, 10, 400.0, (0.01, 0.02), 0, Some(2), 0)],
        })
        .unwrap_err();
    assert_eq!(err_limit, CoreError::InvalidInput);

    // Duplicate builder rejected with ConflictingRevision without advancing last_tick.
    let err_dup = alloc
        .plan(&AllocationInput {
            tick: Tick(50),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0), builder(1, 80.0)],
            offers: vec![assist_offer(100, 10, 400.0, (0.01, 0.02), 0, Some(2), 0)],
        })
        .unwrap_err();
    assert_eq!(err_dup, CoreError::ConflictingRevision);

    let err_drain = alloc
        .plan(&AllocationInput {
            tick: Tick(50),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![assist_offer(
                100,
                10,
                400.0,
                (f64::MAX, 0.02),
                0,
                Some(2),
                0,
            )],
        })
        .unwrap_err();
    assert_eq!(err_drain, CoreError::InvalidInput);

    // Corrected retry at the SAME Tick(50) succeeds, and 0-weight Repair is skipped cleanly!
    let zero_repair = WorkOffer {
        detail: WorkDetail::Repair {
            target: UnitId(300),
            health_fraction: 0.4,
            remaining_work: 300.0,
            full_cost: ResourceAmount::new(100.0, 1000.0),
            build_time: 200.0,
            existing_assistants: 0,
            max_assistants: Some(2),
            urgency: 1,
        },
        owned: true,
        live: true,
        default_safe: true,
        default_travel_seconds: 1.0,
        safe_by_builder: BTreeMap::new(),
        travel_seconds_by_builder: BTreeMap::new(),
    };
    let ok_plan = alloc
        .plan(&AllocationInput {
            tick: Tick(50),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![
                zero_repair,
                assist_offer(100, 10, 400.0, (0.01, 0.02), 0, Some(2), 0),
            ],
        })
        .unwrap();
    assert_eq!(
        ok_plan.assignments.get(&UnitId(1)).map(|a| a.work),
        Some(WorkId::Assist {
            target: UnitId(100),
            project: ConstructionId(10),
        })
    );
}

#[test]
fn priority_lease_persists_high_flag_expires_at_limit_and_caps_busy_primaries() {
    // 1. Held tick preserves high_priority=true; expiry at clamped limit fires Expired;
    // Complete/Canceled release works cleanly.
    let mut cfg = AllocationConfig::default();
    cfg.reserve_ordinary_builder = false;
    let mut alloc = BuildPowerAllocator::new(cfg).unwrap();
    let offer = assist_offer(100, 10, 800.0, (0.01, 0.02), 0, Some(2), 2);

    let p1 = alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(150),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![offer.clone()],
        })
        .unwrap();
    assert_eq!(p1.priority_changes.len(), 1);
    assert!(p1.priority_changes[0].high);
    assert_eq!(p1.priority_changes[0].expires, Tick(150));
    assert!(p1.assignments[&UnitId(1)].high_priority);

    // Next tick (90 < 150) with progress: no delta event emitted, yet high_priority MUST stay true!
    let mut prog_offer = offer.clone();
    if let WorkDetail::Assist { progress, .. } = &mut prog_offer.detail {
        *progress = 0.5;
    }
    let p2 = alloc
        .plan(&AllocationInput {
            tick: Tick(90),
            limit: Tick(300),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![prog_offer.clone()],
        })
        .unwrap();
    assert!(p2.priority_changes.is_empty());
    assert!(p2.assignments[&UnitId(1)].high_priority);

    // At tick 150 (reaches original lease limit), lease MUST expire with Expired!
    let p3 = alloc
        .plan(&AllocationInput {
            tick: Tick(150),
            limit: Tick(300),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![prog_offer],
        })
        .unwrap();
    assert_eq!(p3.priority_changes.len(), 1);
    assert!(!p3.priority_changes[0].high);
    assert_eq!(p3.priority_changes[0].reason, BuildPriorityReason::Expired);
    assert!(!p3.assignments[&UnitId(1)].high_priority);

    // 2. Complete & Canceled stop conditions trigger explicit releases cleanly.
    let mut stop_alloc = BuildPowerAllocator::new(AllocationConfig {
        reserve_ordinary_builder: false,
        ..AllocationConfig::default()
    })
    .unwrap();
    let s1 = stop_alloc
        .plan(&AllocationInput {
            tick: Tick(10),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![offer],
        })
        .unwrap();
    assert!(s1.assignments[&UnitId(1)].high_priority);

    let mut completed_offer = assist_offer(100, 10, 0.0, (0.01, 0.02), 0, Some(2), 2);
    if let WorkDetail::Assist {
        status, progress, ..
    } = &mut completed_offer.detail
    {
        *status = BuildPriorityProjectStatus::Complete;
        *progress = 1.0;
    }
    let s2 = stop_alloc
        .plan(&AllocationInput {
            tick: Tick(40),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![builder(1, 80.0)],
            offers: vec![completed_offer],
        })
        .unwrap();
    assert_eq!(s2.priority_changes.len(), 1);
    assert!(!s2.priority_changes[0].high);
    assert_eq!(s2.priority_changes[0].reason, BuildPriorityReason::Complete);

    // 3. Busy primary builders count toward total live active builders for reserve_ordinary_builder cap!
    let mut busy_alloc = BuildPowerAllocator::new(AllocationConfig::default()).unwrap();
    let mut b1 = builder(1, 80.0);
    b1.busy_primary = true;
    b1.current_project = Some(ConstructionId(10));
    b1.currently_working = true;
    let mut b2 = builder(2, 80.0);
    b2.busy_primary = true;
    b2.current_project = Some(ConstructionId(11));
    b2.currently_working = true;
    let busy_plan = busy_alloc
        .plan(&AllocationInput {
            tick: Tick(30),
            limit: Tick(9000),
            economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
            builders: vec![b1, b2],
            offers: vec![
                assist_offer(100, 10, 500.0, (0.01, 0.02), 0, Some(2), 2),
                assist_offer(101, 11, 500.0, (0.01, 0.02), 0, Some(2), 2),
            ],
        })
        .unwrap();
    assert_eq!(
        busy_plan.priority_changes.iter().filter(|c| c.high).count(),
        1,
        "at least one of the two busy-primary active builders must remain ordinary"
    );
}

#[test]
fn busy_primary_needs_owned_live_project_and_safe_origin_for_priority() {
    for (owned, live, safe_origin) in [
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        let mut allocator = BuildPowerAllocator::default();
        let mut primary = builder(1, 80.0);
        primary.busy_primary = true;
        primary.current_project = Some(ConstructionId(10));
        primary.currently_working = true;
        primary.safe_origin = safe_origin;
        let mut offer = assist_offer(100, 10, 500.0, (0.01, 0.02), 0, Some(2), 2);
        offer.owned = owned;
        offer.live = live;

        let plan = allocator
            .plan(&AllocationInput {
                tick: Tick(30),
                limit: Tick(9000),
                economy: econ((300.0, 500.0), (20.0, 100.0), (0.0, 0.0), (0.0, 0.0)),
                builders: vec![primary],
                offers: vec![offer],
            })
            .unwrap();
        assert!(
            plan.priority_changes.is_empty(),
            "owned={owned}, live={live}, safe_origin={safe_origin}"
        );
    }
}
