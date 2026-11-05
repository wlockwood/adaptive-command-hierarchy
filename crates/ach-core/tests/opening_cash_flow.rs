use ach_core::{CoreError, ResourceAmount, opening_policy::CashFlow};

fn flow() -> CashFlow {
    CashFlow {
        stocks: ResourceAmount::new(1000., 1000.),
        income_per_second: ResourceAmount::new(10., 100.),
        upkeep_per_second: ResourceAmount::new(0., 0.),
        committed_per_second: ResourceAmount::new(0., 0.),
    }
}

#[test]
fn streaming_construction_can_start_above_storage_sized_total_cost() {
    let cash = flow();
    // A 100-second project would require 5,200 energy in total, more than
    // storage. Its streamed demand is affordable without banking that total.
    assert!(cash.can_start(ResourceAmount::new(5., 52.), 8.).unwrap());
    assert!(cash.can_start(ResourceAmount::new(5., 52.), 100.).unwrap());
}

#[test]
fn metal_and_energy_shortfalls_cannot_pay_for_each_other() {
    for (stocks, income, demand) in [
        (
            ResourceAmount::new(0., 1_000_000.),
            ResourceAmount::new(1., 1000.),
            ResourceAmount::new(2., 0.),
        ),
        (
            ResourceAmount::new(1_000_000., 0.),
            ResourceAmount::new(1000., 1.),
            ResourceAmount::new(0., 2.),
        ),
    ] {
        let cash = CashFlow {
            stocks,
            income_per_second: income,
            ..flow()
        };
        assert!(!cash.can_start(demand, 8.).unwrap());
    }
}

#[test]
fn existing_upkeep_and_all_commitments_use_the_same_bank() {
    let cash = CashFlow {
        stocks: ResourceAmount::new(0., 8.),
        income_per_second: ResourceAmount::new(0., 10.),
        upkeep_per_second: ResourceAmount::new(0., 8.),
        committed_per_second: ResourceAmount::new(0., 2.),
    };
    assert!(cash.can_start(ResourceAmount::new(0., 1.), 8.).unwrap());
    assert!(!cash.can_start(ResourceAmount::new(0., 1.01), 8.).unwrap());
    let short_upkeep = CashFlow {
        upkeep_per_second: ResourceAmount::new(0., 12.),
        ..cash
    };
    // Even starting a free discretionary job is infeasible while existing
    // upkeep and construction would consume more energy than this bank covers.
    assert!(
        !short_upkeep
            .can_start(ResourceAmount::default(), 8.)
            .unwrap()
    );
}

#[test]
fn finite_window_can_use_banked_resources_without_clipping_negative_income() {
    let cash = CashFlow {
        stocks: ResourceAmount::new(8., 16.),
        income_per_second: ResourceAmount::default(),
        upkeep_per_second: ResourceAmount::new(1., 2.),
        committed_per_second: ResourceAmount::default(),
    };
    assert!(cash.can_start(ResourceAmount::default(), 8.).unwrap());
    assert!(!cash.can_start(ResourceAmount::default(), 8.1).unwrap());
    assert!(!cash.can_start(ResourceAmount::new(0.1, 0.), 8.).unwrap());
}

#[test]
fn forecasts_neither_mutate_native_stocks_nor_credit_projected_income() {
    let cash = flow();
    let before = cash.clone();
    for _ in 0..5 {
        assert!(cash.can_start(ResourceAmount::new(1., 20.), 8.).unwrap());
    }
    assert_eq!(cash, before);
    assert_eq!(cash.stocks, ResourceAmount::new(1000., 1000.));
    assert!(cash.can_start(ResourceAmount::new(1., 20.), 0.).unwrap());
}

#[test]
fn invalid_numbers_are_rejected_in_every_resource_channel() {
    for bad in [-1., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for energy in [false, true] {
            let amount = if energy {
                ResourceAmount::new(0., bad)
            } else {
                ResourceAmount::new(bad, 0.)
            };
            for field in 0..4 {
                let mut cash = flow();
                match field {
                    0 => cash.stocks = amount,
                    1 => cash.income_per_second = amount,
                    2 => cash.upkeep_per_second = amount,
                    _ => cash.committed_per_second = amount,
                }
                assert_eq!(
                    cash.can_start(ResourceAmount::default(), 8.),
                    Err(CoreError::InvalidInput)
                );
            }
            assert_eq!(flow().can_start(amount, 8.), Err(CoreError::InvalidInput));
        }
        assert_eq!(
            flow().can_start(ResourceAmount::default(), bad),
            Err(CoreError::InvalidInput)
        );
    }
}

#[test]
fn nonfinite_arithmetic_never_qualifies_a_job() {
    let cash = CashFlow {
        income_per_second: ResourceAmount::new(f64::MAX, 0.),
        ..flow()
    };
    assert_eq!(
        cash.can_start(ResourceAmount::default(), 8.),
        Err(CoreError::InvalidInput)
    );
    let cash = CashFlow {
        committed_per_second: ResourceAmount::new(f64::MAX, 0.),
        ..flow()
    };
    assert_eq!(
        cash.can_start(ResourceAmount::default(), 8.),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn reservation_holds_back_a_cheaper_stream_that_would_starve_a_larger_ready_step() {
    // ACH-1120 shape: stock 0, income 4 metal/s. An 85-metal, 8-second LLT
    // demands 10.625 metal/s; a 50-metal, 8-second extractor demands 6.25.
    let cash = CashFlow {
        stocks: ResourceAmount::new(40., 1000.),
        income_per_second: ResourceAmount::new(4., 100.),
        upkeep_per_second: ResourceAmount::new(0., 0.),
        committed_per_second: ResourceAmount::new(0., 0.),
    };
    let large = ResourceAmount::new(85. / 8., 680. / 8.);
    let small = ResourceAmount::new(50. / 8., 0.);
    assert!(!cash.can_start(large, 8.).unwrap(), "large step is blocked");
    assert!(
        cash.can_start(small, 8.).unwrap(),
        "without a reservation the small step passes"
    );
    let held = cash.with_reserved(large).unwrap();
    assert!(
        !held.can_start(small, 8.).unwrap(),
        "with the large step's demand reserved, the small one waits"
    );
    // Reserving changes nothing about the bank itself.
    assert_eq!(held.stocks, cash.stocks);
    assert_eq!(held.income_per_second, cash.income_per_second);
}

#[test]
fn a_step_that_cannot_start_even_with_a_full_bank_must_not_reserve() {
    let cash = CashFlow {
        stocks: ResourceAmount::new(0., 0.),
        income_per_second: ResourceAmount::new(1., 10.),
        upkeep_per_second: ResourceAmount::new(0., 0.),
        committed_per_second: ResourceAmount::new(0., 0.),
    };
    let capacity = ResourceAmount::new(100., 100.);
    // 200 metal/s over 8 s needs 1600 metal, far above a 100-metal bank.
    assert!(
        !cash
            .satisfiable_with_full_bank(capacity, ResourceAmount::new(200., 0.), 8.)
            .unwrap()
    );
    // 10 metal/s needs 80 minus 8 income: a full bank covers it.
    assert!(
        cash.satisfiable_with_full_bank(capacity, ResourceAmount::new(10., 0.), 8.)
            .unwrap()
    );
}

#[test]
fn reservation_rejects_invalid_amounts() {
    let cash = flow();
    assert_eq!(
        cash.with_reserved(ResourceAmount::new(f64::NAN, 0.)),
        Err(CoreError::InvalidInput)
    );
}
