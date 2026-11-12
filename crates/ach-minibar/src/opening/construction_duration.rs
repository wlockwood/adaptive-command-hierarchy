//! Plan-time estimate only; no authority, actor, source query or live deadline.
use ach_core::{JobId, Tick};
use serde::{Deserialize, Serialize};
pub(super) fn zero(value: &u64) -> bool {
    *value == 0
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DurationBasis {
    ConstantObservedRates,
    UnavailableMetalThroughput,
    UnavailableEnergyThroughput,
    ArithmeticUnavailable,
    MissingForecastFacts,
    InvalidSourceFacts,
}
/// Exact cached planning inputs, retained only when their provenance and
/// numeric validity are known. No second source collection is performed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionDurationInputs {
    pub observed_at: Tick,
    pub travel_seconds: f64,
    pub source_work_seconds: f64,
    pub source_cost: ach_core::ResourceAmount,
    pub stocks: ach_core::ResourceAmount,
    pub income: ach_core::ResourceAmount,
    pub upkeep: ach_core::ResourceAmount,
    pub other_nominal_construction_demand: ach_core::ResourceAmount,
}
/// Passive values of the three gates actually used at selected-plan append.
/// A matching stored tick alone never implies a native rate observation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionForecastProvenance {
    pub physical_tick: Tick,
    pub snapshot_tick: Tick,
    pub capture_tick_matches_snapshot: bool,
    pub native_rates_known: bool,
    pub committed_demand_known: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConstructionDurationRecord {
    pub tick: Tick,
    pub job: JobId,
    pub nominal_deadline_ticks: u64,
    pub revised_deadline_ticks: Option<u64>,
    pub applied_deadline_ticks: u64,
    pub estimated_work_seconds: Option<f64>,
    pub basis: DurationBasis,
    pub cap_limited: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<ConstructionDurationInputs>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forecast_provenance: Option<ConstructionForecastProvenance>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Amount {
    metal: f64,
    energy: f64,
}
impl Amount {
    fn valid(self) -> bool {
        [self.metal, self.energy]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Input {
    travel_seconds: f64,
    nominal_work_seconds: f64,
    source_cost: Amount,
    stocks: Amount,
    existing_income: Amount,
    upkeep: Amount,
    other_nominal_demand: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Basis {
    ConstantObservedRates,
    UnavailableMetalThroughput,
    UnavailableEnergyThroughput,
    ArithmeticUnavailable,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Estimate {
    deadline_ticks: Option<u64>,
    nominal_deadline_ticks: Option<u64>,
    estimated_work_seconds: Option<f64>,
    basis: Basis,
}

fn bounded_ticks(travel: f64, work: f64) -> Option<u64> {
    let raw = ((travel + work + 20.) * 30.).ceil();
    raw.is_finite().then(|| raw.clamp(900., 9000.) as u64)
}

fn estimate(input: &Input) -> Result<Estimate, &'static str> {
    if !input.travel_seconds.is_finite()
        || input.travel_seconds < 0.
        || !input.nominal_work_seconds.is_finite()
        || input.nominal_work_seconds <= 0.
        || ![
            input.source_cost,
            input.stocks,
            input.existing_income,
            input.upkeep,
            input.other_nominal_demand,
        ]
        .iter()
        .all(|v| v.valid())
    {
        return Err("invalid source duration or forecast");
    }
    let nominal = bounded_ticks(input.travel_seconds, input.nominal_work_seconds);
    let fallback = |basis| Estimate {
        deadline_ticks: None,
        nominal_deadline_ticks: nominal,
        estimated_work_seconds: None,
        basis,
    };
    if nominal.is_none() {
        return Ok(fallback(Basis::ArithmeticUnavailable));
    }
    let mut work = input.nominal_work_seconds;
    let mut draining_stock_constraints = [None, None];
    for (dimension, (cost, stocks, income, upkeep, other, unavailable)) in [
        (
            input.source_cost.metal,
            input.stocks.metal,
            input.existing_income.metal,
            input.upkeep.metal,
            input.other_nominal_demand.metal,
            Basis::UnavailableMetalThroughput,
        ),
        (
            input.source_cost.energy,
            input.stocks.energy,
            input.existing_income.energy,
            input.upkeep.energy,
            input.other_nominal_demand.energy,
            Basis::UnavailableEnergyThroughput,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        // A solar with no energy cost is not delayed by others' energy demand.
        if cost == 0. {
            continue;
        }
        // Stocks are observed NOW, not promised on arrival. Account for
        // constant background drain while travelling. Ignore positive stock
        // accumulation because this input has no storage-capacity guarantee.
        let drain_rate = other + upkeep - income;
        if !drain_rate.is_finite() {
            return Ok(fallback(Basis::ArithmeticUnavailable));
        }
        let travel_drain = drain_rate.max(0.) * input.travel_seconds;
        if !travel_drain.is_finite() {
            return Ok(fallback(Basis::ArithmeticUnavailable));
        }
        let arrival_stocks = (stocks - travel_drain).max(0.);
        let required = cost + other * input.nominal_work_seconds;
        if !required.is_finite() {
            return Ok(fallback(Basis::ArithmeticUnavailable));
        }
        let remaining = (required - arrival_stocks).max(0.);
        let net = income - upkeep;
        if net <= 0. {
            if remaining > 0. {
                return Ok(fallback(unavailable));
            }
            draining_stock_constraints[dimension] =
                Some((arrival_stocks, required, -net, unavailable));
            continue;
        }
        if remaining == 0. {
            continue;
        }
        let seconds = remaining / net;
        if !seconds.is_finite() {
            return Ok(fallback(Basis::ArithmeticUnavailable));
        }
        work = work.max(seconds);
    }
    // Upkeep is a constant observed rate, unlike proportionally shared build
    // demand. Recheck it across the FULL work duration, including a delay
    // imposed by the other resource. Never clip a negative net rate to zero.
    for (stocks, required, drain, unavailable) in draining_stock_constraints.into_iter().flatten() {
        let total = required + drain * work;
        if !total.is_finite() {
            return Ok(fallback(Basis::ArithmeticUnavailable));
        }
        if total > stocks {
            return Ok(fallback(unavailable));
        }
    }
    let Some(deadline) = bounded_ticks(input.travel_seconds, work) else {
        return Ok(fallback(Basis::ArithmeticUnavailable));
    };
    Ok(Estimate {
        deadline_ticks: Some(deadline),
        nominal_deadline_ticks: nominal,
        estimated_work_seconds: Some(work),
        basis: Basis::ConstantObservedRates,
    })
}


/// Called once for the already chosen offer, at the existing plan append point.
pub(super) fn new_plan_record(
    tick: Tick,
    job: JobId,
    nominal: u64,
    offer: &crate::opening::EconomicConstructionOffer,
    forecast: &crate::opening::EconomicForecast,
    source_work: Option<f64>,
    forecast_known: bool,
) -> ConstructionDurationRecord {
    let mut record = ConstructionDurationRecord {
        tick,
        job,
        nominal_deadline_ticks: nominal,
        revised_deadline_ticks: None,
        applied_deadline_ticks: nominal,
        estimated_work_seconds: None,
        basis: DurationBasis::MissingForecastFacts,
        cap_limited: false,
        inputs: None,
        forecast_provenance: None,
    };
    if !forecast_known {
        return record;
    }
    let Some(work) = source_work else {
        record.basis = DurationBasis::InvalidSourceFacts;
        return record;
    };
    let amount = |v: ach_core::ResourceAmount| Amount {
        metal: v.metal,
        energy: v.energy,
    };
    let input = Input {
        travel_seconds: offer.travel_seconds,
        nominal_work_seconds: work,
        source_cost: amount(offer.source_cost),
        stocks: amount(forecast.stocks),
        existing_income: amount(forecast.income),
        upkeep: amount(forecast.upkeep),
        other_nominal_demand: amount(forecast.committed),
    };
    let Ok(result) = estimate(&input) else {
        record.basis = DurationBasis::InvalidSourceFacts;
        return record;
    };
    record.inputs = Some(ConstructionDurationInputs {
        observed_at: tick,
        travel_seconds: offer.travel_seconds,
        source_work_seconds: work,
        source_cost: offer.source_cost,
        stocks: forecast.stocks,
        income: forecast.income,
        upkeep: forecast.upkeep,
        other_nominal_construction_demand: forecast.committed,
    });
    record.basis = match result.basis {
        Basis::ConstantObservedRates => DurationBasis::ConstantObservedRates,
        Basis::UnavailableMetalThroughput => DurationBasis::UnavailableMetalThroughput,
        Basis::UnavailableEnergyThroughput => DurationBasis::UnavailableEnergyThroughput,
        Basis::ArithmeticUnavailable => DurationBasis::ArithmeticUnavailable,
    };
    record.estimated_work_seconds = result.estimated_work_seconds;
    record.revised_deadline_ticks = result.deadline_ticks;
    if let Some(ticks) = result.deadline_ticks {
        record.applied_deadline_ticks = ticks;
        let seconds = offer.travel_seconds
            + result
                .estimated_work_seconds
                .expect("revised duration has work")
            + 20.;
        record.cap_limited = seconds * 30. > 9000.;
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    const ZERO: Amount = Amount {
        metal: 0.,
        energy: 0.,
    };
    fn source_mex() -> Input {
        Input {
            travel_seconds: 3.4,
            nominal_work_seconds: 1800. / 300.,
            source_cost: Amount {
                metal: 50.,
                energy: 500.,
            },
            stocks: ZERO,
            existing_income: Amount {
                metal: 4.,
                energy: 115.8,
            },
            upkeep: Amount {
                metal: 0.,
                energy: 0.,
            },
            other_nominal_demand: Amount {
                metal: 50. * 80. / 1800. + 2. * 54. * 150. / 1650.,
                energy: 500. * 80. / 1800. + 2. * 900. * 150. / 1650.,
            },
        }
    }
    #[test]
    fn source_priced_contention_reproduces_nominal_underestimate_without_native_claim() {
        let input = source_mex();
        let before = input;
        let result = estimate(&input).unwrap();
        assert_eq!(result.nominal_deadline_ticks, Some(900));
        assert!(result.deadline_ticks.unwrap() > 1600 && result.deadline_ticks.unwrap() < 1700);
        assert!(result.estimated_work_seconds.unwrap() > 30.);
        assert_eq!(input, before, "estimate cannot mutate funds or work");
        eprintln!(
            "SOURCE_PLANNING_ONLY {:?}; no actual future completion or priority guarantee",
            result
        );
    }
    #[test]
    fn ample_stocks_preserve_existing_full_power_deadline() {
        let mut input = source_mex();
        input.stocks = Amount {
            metal: 1000.,
            energy: 10000.,
        };
        let result = estimate(&input).unwrap();
        assert_eq!(result.deadline_ticks, result.nominal_deadline_ticks);
        assert_eq!(result.estimated_work_seconds, Some(6.));
    }
    #[test]
    fn each_resource_can_independently_limit_the_estimate() {
        let mut input = source_mex();
        input.other_nominal_demand = ZERO;
        input.existing_income = Amount {
            metal: 1.,
            energy: 10000.,
        };
        assert_eq!(estimate(&input).unwrap().estimated_work_seconds, Some(50.));
        input.existing_income = Amount {
            metal: 10000.,
            energy: 5.,
        };
        assert_eq!(estimate(&input).unwrap().estimated_work_seconds, Some(100.));
    }
    #[test]
    fn upkeep_and_more_contention_cannot_shorten_a_reliable_estimate() {
        let mut input = source_mex();
        let original = estimate(&input).unwrap().deadline_ticks.unwrap();
        input.upkeep.metal = 1.;
        assert!(estimate(&input).unwrap().deadline_ticks.unwrap() >= original);
        input.other_nominal_demand.metal += 5.;
        assert!(estimate(&input).unwrap().deadline_ticks.unwrap() > original);
    }
    #[test]
    fn free_resource_dimension_does_not_invent_a_constraint() {
        let mut input = source_mex();
        input.source_cost.energy = 0.;
        input.existing_income.energy = 0.;
        input.other_nominal_demand.energy = 1e6;
        assert_eq!(
            estimate(&input).unwrap().basis,
            Basis::ConstantObservedRates
        );
    }
    #[test]
    fn unavailable_throughput_is_explicit_and_does_not_recommend_a_deadline() {
        let mut input = source_mex();
        input.existing_income.metal = 0.;
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::UnavailableMetalThroughput);
        assert_eq!(result.deadline_ticks, None);
        assert_eq!(result.estimated_work_seconds, None);
        assert_eq!(result.nominal_deadline_ticks, Some(900));
        input.existing_income.metal = 4.;
        input.existing_income.energy = 0.;
        assert_eq!(
            estimate(&input).unwrap().basis,
            Basis::UnavailableEnergyThroughput
        );
    }
    #[test]
    fn invalid_inputs_and_arithmetic_overflow_do_not_fabricate_supply() {
        let mut input = source_mex();
        input.travel_seconds = f64::NAN;
        assert!(estimate(&input).is_err());
        input = source_mex();
        input.nominal_work_seconds = 0.;
        assert!(estimate(&input).is_err());
        input = source_mex();
        input.source_cost.energy = -1.;
        assert!(estimate(&input).is_err());
        input = source_mex();
        input.other_nominal_demand.metal = f64::MAX;
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::ArithmeticUnavailable);
        assert_eq!(result.deadline_ticks, None);
    }
    #[test]
    fn original_finite_bounds_and_thirty_hz_rounding_are_preserved() {
        let mut input = source_mex();
        input.stocks = Amount {
            metal: 1000.,
            energy: 10000.,
        };
        input.other_nominal_demand = ZERO;
        input.travel_seconds = 0.;
        input.nominal_work_seconds = 1.;
        assert_eq!(estimate(&input).unwrap().deadline_ticks, Some(900));
        input.nominal_work_seconds = 31.01;
        assert_eq!(estimate(&input).unwrap().deadline_ticks, Some(1531));
        input.nominal_work_seconds = 1000.;
        assert_eq!(estimate(&input).unwrap().deadline_ticks, Some(9000));
    }

    #[test]
    fn travel_cannot_spend_the_same_current_stock_twice() {
        let mut input = source_mex();
        input.travel_seconds = 100.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 100.,
            energy: 0.,
        };
        input.stocks = Amount {
            metal: 200.,
            energy: 0.,
        };
        input.existing_income = ZERO;
        input.other_nominal_demand = Amount {
            metal: 5.,
            energy: 0.,
        };
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::UnavailableMetalThroughput);
        assert_eq!(result.deadline_ticks, None);
    }
    #[test]
    fn finite_travel_overflow_does_not_fabricate_a_bounded_deadline() {
        let mut input = source_mex();
        input.travel_seconds = f64::MAX;
        input.stocks = Amount {
            metal: 1000.,
            energy: 10000.,
        };
        input.other_nominal_demand = ZERO;
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::ArithmeticUnavailable);
        assert_eq!(result.deadline_ticks, None);
        assert_eq!(result.nominal_deadline_ticks, None);
    }
    #[test]
    fn bounded_background_drain_reduces_stock_before_work() {
        let mut input = source_mex();
        input.travel_seconds = 10.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 100.,
            energy: 0.,
        };
        input.stocks = Amount {
            metal: 120.,
            energy: 0.,
        };
        input.existing_income = Amount {
            metal: 2.,
            energy: 0.,
        };
        input.other_nominal_demand = Amount {
            metal: 5.,
            energy: 0.,
        };
        assert_eq!(estimate(&input).unwrap().estimated_work_seconds, Some(30.));
    }
    #[test]
    fn unbounded_storage_accumulation_during_travel_is_not_promised() {
        let mut input = source_mex();
        input.travel_seconds = 100.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 100.,
            energy: 0.,
        };
        input.stocks = ZERO;
        input.existing_income = Amount {
            metal: 2.,
            energy: 0.,
        };
        input.other_nominal_demand = ZERO;
        assert_eq!(estimate(&input).unwrap().estimated_work_seconds, Some(50.));
    }

    #[test]
    fn negative_net_upkeep_cannot_spend_stocks_already_needed_for_work() {
        let mut input = source_mex();
        input.travel_seconds = 0.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 0.,
            energy: 10.,
        };
        input.stocks = Amount {
            metal: 0.,
            energy: 15.,
        };
        input.existing_income = ZERO;
        input.upkeep = Amount {
            metal: 0.,
            energy: 1.,
        };
        input.other_nominal_demand = ZERO;
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::UnavailableEnergyThroughput);
        assert_eq!(result.deadline_ticks, None);
    }
    #[test]
    fn another_resource_delay_revalidates_negative_net_upkeep() {
        let mut input = source_mex();
        input.travel_seconds = 0.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 100.,
            energy: 10.,
        };
        input.stocks = Amount {
            metal: 0.,
            energy: 50.,
        };
        input.existing_income = Amount {
            metal: 2.,
            energy: 0.,
        };
        input.upkeep = Amount {
            metal: 0.,
            energy: 2.,
        };
        input.other_nominal_demand = ZERO;
        let result = estimate(&input).unwrap();
        assert_eq!(result.basis, Basis::UnavailableEnergyThroughput);
        assert_eq!(result.deadline_ticks, None);
    }
    #[test]
    fn sufficient_stock_can_cover_negative_net_upkeep_for_full_work() {
        let mut input = source_mex();
        input.travel_seconds = 0.;
        input.nominal_work_seconds = 10.;
        input.source_cost = Amount {
            metal: 0.,
            energy: 10.,
        };
        input.stocks = Amount {
            metal: 0.,
            energy: 25.,
        };
        input.existing_income = ZERO;
        input.upkeep = Amount {
            metal: 0.,
            energy: 1.,
        };
        input.other_nominal_demand = ZERO;
        assert_eq!(estimate(&input).unwrap().estimated_work_seconds, Some(10.));
    }
}
