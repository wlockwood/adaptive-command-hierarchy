//! Conditional current-rate planning only. No command, funding or safety authority.
use ach_core::{ResourceAmount, Tick};
use serde::{Deserialize, Serialize};

pub(super) const MAX_RECIPES: usize = 64;
const MAX_ENDPOINTS: usize = 8192;
const MAX_OPERATIONS: u64 = 1_000_000;
pub(super) const MAX_RECORDS: usize = 1024;
pub(super) const MAX_RECORD_BYTES: usize = 32768;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerRecipe {
    pub job: u64,
    pub producer: u64,
    pub cost: ResourceAmount,
    pub remaining: f64,
    /// Fraction of the source recipe per second, at currently counted power.
    pub fraction_per_second: f64,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerForecastBasis {
    ConstantObservedRates,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerStorageBasis {
    NoOverflowPrefix,
    FiniteStorageIntervalDeficit,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OwnPowerConsumer {
    pub unit: u64,
    pub definition: u32,
    pub paid_cloak_active: bool,
}
#[derive(Clone, Debug)]
pub(super) struct CurrentOwnPowerConsumers {
    pub tick: u64,
    pub known: bool,
    pub units: std::collections::BTreeMap<u64, OwnPowerConsumer>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerForecastOutcome {
    EstimatedNotEnergyLimited,
    NotEstablished,
    Unavailable,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerForecastReason {
    None,
    CurrentRecipeFacts,
    CurrentRateFacts,
    CurrentConsumerFacts,
    StorageModelUnavailable,
    Bounds,
    Arithmetic,
    NotApplicable,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PowerForecastRecord {
    pub tick: Tick,
    pub physical_tick: u64,
    pub basis: PowerForecastBasis,
    pub outcome: PowerForecastOutcome,
    pub reason: PowerForecastReason,
    pub legacy_power_needed: bool,
    pub horizon_seconds: f64,
    pub stocks: ResourceAmount,
    pub income: ResourceAmount,
    pub upkeep: ResourceAmount,
    pub capacity: ResourceAmount,
    pub current_recipe_facts_known: bool,
    pub current_rate_facts_known: bool,
    pub current_consumer_facts_known: bool,
    pub current_consumer_capture_tick: Option<u64>,
    pub current_own_consumers: Vec<OwnPowerConsumer>,
    pub storage_basis: Option<PowerStorageBasis>,
    pub metal_budget_intercept: Option<f64>,
    pub metal_budget_slope: Option<f64>,
    pub starting_energy_floor: Option<f64>,
    pub minimum_margin: Option<f64>,
    pub minimum_at_seconds: Option<f64>,
    pub numerical_allowance: Option<f64>,
    pub endpoints: usize,
    pub operations: u64,
    pub recipes: Vec<PowerRecipe>,
}
impl PowerForecastRecord {
    pub(super) fn suppresses_power(&self) -> bool {
        self.outcome == PowerForecastOutcome::EstimatedNotEnergyLimited
    }
}

fn nonnegative(v: f64) -> bool {
    v.is_finite() && v >= 0.
}
fn operation(ops: &mut u64) -> Result<(), PowerForecastReason> {
    if *ops >= MAX_OPERATIONS {
        return Err(PowerForecastReason::Bounds);
    }
    *ops += 1;
    Ok(())
}

fn bounded_sort<T>(
    values: &mut [T],
    ops: &mut u64,
    compare: impl Fn(&T, &T) -> std::cmp::Ordering,
) -> Result<(), PowerForecastReason> {
    for i in 1..values.len() {
        let mut j = i;
        while j > 0 {
            operation(ops)?;
            if compare(&values[j - 1], &values[j]).is_le() {
                break;
            }
            operation(ops)?;
            values.swap(j - 1, j);
            j -= 1;
        }
    }
    Ok(())
}
fn finite(v: f64) -> Result<f64, PowerForecastReason> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(PowerForecastReason::Arithmetic)
    }
}

/// Exact fractional-knapsack envelope in real arithmetic; finite arithmetic
/// uncertainty is charged against the margin, never converted into knownness.
fn estimate(r: &mut PowerForecastRecord) -> Result<(), PowerForecastReason> {
    if !r.current_recipe_facts_known {
        return Err(PowerForecastReason::CurrentRecipeFacts);
    }
    if !r.current_rate_facts_known {
        return Err(PowerForecastReason::CurrentRateFacts);
    }
    if !r.current_consumer_facts_known {
        return Err(PowerForecastReason::CurrentConsumerFacts);
    }
    if !nonnegative(r.horizon_seconds) || r.horizon_seconds == 0. {
        return Err(PowerForecastReason::NotApplicable);
    }
    if r.recipes.len() > MAX_RECIPES {
        return Err(PowerForecastReason::Bounds);
    }
    if ![r.stocks, r.income, r.upkeep, r.capacity]
        .iter()
        .all(|x| x.valid())
    {
        return Err(PowerForecastReason::CurrentRateFacts);
    }
    let net_e = finite(r.income.energy - r.upkeep.energy)?;
    if r.stocks.energy > r.capacity.energy {
        return Err(PowerForecastReason::StorageModelUnavailable);
    }
    let observed_net_m = finite(r.income.metal - r.upkeep.metal)?.max(0.);
    let overflow_possible =
        finite(r.stocks.energy + net_e.max(0.) * r.horizon_seconds)? > r.capacity.energy;
    let (metal_intercept, net_m) = if overflow_possible {
        r.storage_basis = Some(PowerStorageBasis::FiniteStorageIntervalDeficit);
        (
            finite(r.stocks.metal + observed_net_m * r.horizon_seconds)?,
            0.,
        )
    } else {
        r.storage_basis = Some(PowerStorageBasis::NoOverflowPrefix);
        (r.stocks.metal, observed_net_m)
    };
    // Original remaining/rate caps + ALL H metal overbound any later interval.
    // min(E0,C) is proof notation; inconsistent E0>C already declined above.
    let energy_floor = r.stocks.energy.min(r.capacity.energy);
    r.metal_budget_intercept = Some(metal_intercept);
    r.metal_budget_slope = Some(net_m);
    r.starting_energy_floor = Some(energy_floor);
    let mut jobs = Vec::with_capacity(r.recipes.len());
    let mut saturation = vec![0., r.horizon_seconds];
    for j in &r.recipes {
        operation(&mut r.operations)?;
        if !j.cost.valid()
            || !nonnegative(j.remaining)
            || j.remaining > 1.
            || !nonnegative(j.fraction_per_second)
            || j.fraction_per_second == 0.
        {
            return Err(PowerForecastReason::CurrentRecipeFacts);
        }
        let ratio = if j.cost.metal == 0. {
            f64::INFINITY
        } else {
            finite(j.cost.energy / j.cost.metal)?
        };
        if j.cost.energy > 0. && j.cost.metal > 0. && ratio == 0. {
            return Err(PowerForecastReason::Arithmetic);
        }
        let t = finite(j.remaining / j.fraction_per_second)?;
        if t > 0. && t < r.horizon_seconds {
            saturation.push(t);
        }
        jobs.push((j, ratio));
    }
    bounded_sort(&mut jobs, &mut r.operations, |a, b| {
        b.1.total_cmp(&a.1).then_with(|| a.0.job.cmp(&b.0.job))
    })?;
    bounded_sort(&mut saturation, &mut r.operations, f64::total_cmp)?;
    for _ in &saturation {
        operation(&mut r.operations)?;
    }
    saturation.dedup();
    let mut endpoints = saturation.clone();
    for pair in saturation.windows(2) {
        let mid = (pair[0] + pair[1]) * 0.5;
        let (mut slope, mut intercept) = (0., 0.);
        for (j, _) in &jobs {
            operation(&mut r.operations)?;
            if j.cost.metal == 0. {
                continue;
            }
            if finite(j.fraction_per_second * mid)? < j.remaining {
                slope = finite(slope + finite(j.cost.metal * j.fraction_per_second)?)?;
            } else {
                intercept = finite(intercept + finite(j.cost.metal * j.remaining)?)?;
            }
            let denominator = finite(slope - net_m)?;
            if denominator != 0. {
                let cross = finite((metal_intercept - intercept) / denominator)?;
                if cross > pair[0] && cross < pair[1] {
                    endpoints.push(cross);
                }
            }
            if endpoints.len() > MAX_ENDPOINTS {
                return Err(PowerForecastReason::Bounds);
            }
        }
    }
    bounded_sort(&mut endpoints, &mut r.operations, f64::total_cmp)?;
    for _ in &endpoints {
        operation(&mut r.operations)?;
    }
    endpoints.dedup();
    r.endpoints = endpoints.len();
    let (mut margin, mut at) = (f64::INFINITY, 0.);
    let mut scale = 1_f64.max(r.stocks.energy);
    for t in endpoints {
        let mut metal = finite(metal_intercept + net_m * t)?;
        let mut demand = 0.;
        for (j, _) in &jobs {
            operation(&mut r.operations)?;
            let available = j.remaining.min(finite(j.fraction_per_second * t)?);
            let fraction = if j.cost.metal == 0. {
                available
            } else {
                available.min(finite(metal / j.cost.metal)?)
            };
            let spent = finite(j.cost.metal * fraction)?;
            metal = (metal - spent).max(0.);
            demand = finite(demand + finite(j.cost.energy * fraction)?)?;
        }
        let supply = finite(energy_floor + net_e * t)?;
        scale = scale.max(supply.abs()).max(demand);
        let m = finite(supply - demand)?;
        if m < margin {
            margin = m;
            at = t;
        }
    }
    // Deliberately larger than the bounded arithmetic's ordinary roundoff;
    // tiny/subnormal/error-dominated cases retain the original policy.
    let allowance = finite(scale * 1e-9 * (r.operations as f64 + 1.))?;
    r.minimum_margin = Some(margin);
    r.minimum_at_seconds = Some(at);
    r.numerical_allowance = Some(allowance);
    r.outcome = if margin > allowance {
        PowerForecastOutcome::EstimatedNotEnergyLimited
    } else {
        PowerForecastOutcome::NotEstablished
    };
    Ok(())
}

pub(super) fn forecast(mut record: PowerForecastRecord) -> PowerForecastRecord {
    if let Err(reason) = estimate(&mut record) {
        record.outcome = PowerForecastOutcome::Unavailable;
        record.reason = reason;
    }
    record
}

#[cfg(test)]
mod tests {
    use super::*;
    fn recipe(job: u64, metal: f64, energy: f64, remaining: f64, rate: f64) -> PowerRecipe {
        PowerRecipe {
            job,
            producer: job,
            cost: ResourceAmount::new(metal, energy),
            remaining,
            fraction_per_second: rate,
        }
    }
    fn record(recipes: Vec<PowerRecipe>) -> PowerForecastRecord {
        PowerForecastRecord {
            tick: Tick(6480),
            physical_tick: 6480,
            basis: PowerForecastBasis::ConstantObservedRates,
            outcome: PowerForecastOutcome::Unavailable,
            reason: PowerForecastReason::None,
            legacy_power_needed: true,
            horizon_seconds: 2.,
            stocks: ResourceAmount::new(10., 50.),
            income: ResourceAmount::new(0., 40.),
            upkeep: ResourceAmount::default(),
            capacity: ResourceAmount::new(1000., 1000.),
            current_recipe_facts_known: true,
            current_rate_facts_known: true,
            current_consumer_facts_known: true,
            current_consumer_capture_tick: Some(6480),
            current_own_consumers: vec![],
            storage_basis: None,
            metal_budget_intercept: None,
            metal_budget_slope: None,
            starting_energy_floor: None,
            minimum_margin: None,
            minimum_at_seconds: None,
            numerical_allowance: None,
            endpoints: 0,
            operations: 0,
            recipes,
        }
    }
    #[test]
    fn power_model_interior_minimum_defeats_endpoint_sampling() {
        let r = forecast(record(vec![recipe(1, 10., 100., 1., 1.)]));
        assert_eq!(r.outcome, PowerForecastOutcome::NotEstablished);
        assert_eq!(r.minimum_margin, Some(-10.));
        assert_eq!(r.minimum_at_seconds, Some(1.));
    }
    #[test]
    fn power_model_zero_metal_energy_work_is_not_discarded() {
        let mut r = record(vec![recipe(1, 0., 100., 1., 1.)]);
        r.stocks.metal = 0.;
        r.income.energy = 0.;
        assert_eq!(forecast(r).outcome, PowerForecastOutcome::NotEstablished);
    }
    #[test]
    fn power_model_heterogeneous_ratios_are_not_averaged() {
        let mut r = record(vec![
            recipe(1, 100., 1., 1., 1.),
            recipe(2, 1., 100., 1., 1.),
        ]);
        r.stocks = ResourceAmount::new(1., 50.);
        r.income.energy = 0.;
        r.horizon_seconds = 1.;
        assert_eq!(forecast(r).minimum_margin, Some(-50.));
    }
    #[test]
    fn power_model_remaining_work_ends_demand_and_free_energy_recipe_is_safe() {
        let mut r = record(vec![
            recipe(1, 1., 100., 0.1, 1.),
            recipe(2, 100., 0., 1., 1.),
        ]);
        r.stocks.energy = 20.;
        r.income.energy = 0.;
        assert_eq!(
            forecast(r).outcome,
            PowerForecastOutcome::EstimatedNotEnergyLimited
        );
    }
    #[test]
    fn power_model_metal_prefix_crossing_is_an_interior_endpoint() {
        let mut r = record(vec![recipe(1, 10., 100., 1., 1.)]);
        r.stocks = ResourceAmount::new(5., 40.);
        r.income.energy = 20.;
        let r = forecast(r);
        assert_eq!(r.minimum_at_seconds, Some(0.5));
        assert_eq!(r.minimum_margin, Some(0.));
    }
    #[test]
    fn power_model_storage_unknown_and_current_coverage_fallbacks_are_typed() {
        let mut r = record(vec![]);
        r.capacity.energy = 40.;
        assert_eq!(
            forecast(r).reason,
            PowerForecastReason::StorageModelUnavailable
        );
        for dimension in 0..3 {
            let mut r = record(vec![]);
            match dimension {
                0 => r.current_recipe_facts_known = false,
                1 => r.current_rate_facts_known = false,
                _ => r.current_consumer_facts_known = false,
            }
            assert_eq!(forecast(r).outcome, PowerForecastOutcome::Unavailable);
        }
    }
    #[test]
    fn power_model_bounds_and_finite_arithmetic_never_certify_truncated_work() {
        let r = record((0..65).map(|j| recipe(j, 1., 1., 1., 1.)).collect());
        assert_eq!(forecast(r).reason, PowerForecastReason::Bounds);
        for bad in [f64::NAN, f64::INFINITY, -1., 0.] {
            let r = record(vec![recipe(1, 1., 1., 1., bad)]);
            assert_eq!(forecast(r).outcome, PowerForecastOutcome::Unavailable);
        }
        let mut r = record(vec![recipe(1, f64::MIN_POSITIVE, f64::MAX, 1., 1.)]);
        r.capacity.energy = f64::MAX;
        assert_eq!(forecast(r).reason, PowerForecastReason::Arithmetic);
    }
    #[test]
    fn power_model_64_rows_have_bounded_endpoint_and_operation_ledger() {
        let mut r = record(
            (1..=64)
                .map(|j| recipe(j, j as f64, 100., 1., 1. / j as f64))
                .collect(),
        );
        r.horizon_seconds = 64.;
        r.capacity.energy = 10000.;
        let r = forecast(r);
        assert_ne!(r.outcome, PowerForecastOutcome::Unavailable);
        assert!(r.endpoints <= 8192 && r.operations <= 1_000_000);
    }
    #[test]
    fn power_storage_hoarded_metal_counterexample_defeats_prefix_only_test() {
        let mut r = record(vec![recipe(1, 10., 1000., 1., 1.)]);
        r.stocks = ResourceAmount::new(0., 80.);
        r.income = ResourceAmount::new(1., 100.);
        r.capacity.energy = 100.;
        r.horizon_seconds = 10.;
        let r = forecast(r);
        assert_eq!(
            r.storage_basis,
            Some(PowerStorageBasis::FiniteStorageIntervalDeficit)
        );
        assert_eq!(r.metal_budget_intercept, Some(10.));
        assert_eq!(r.metal_budget_slope, Some(0.));
        assert_eq!(r.minimum_margin, Some(-820.));
        assert_eq!(r.minimum_at_seconds, Some(1.));
        assert_eq!(r.outcome, PowerForecastOutcome::NotEstablished);
    }
    #[test]
    fn power_storage_zero_and_negative_net_energy_are_not_clipped() {
        for net in [0., -2.] {
            let mut r = record(vec![recipe(1, 1., 10., 1., 1.)]);
            r.stocks.energy = 50.;
            r.capacity.energy = 50.;
            r.income.energy = 0.;
            r.upkeep.energy = -net;
            let r = forecast(r);
            assert_eq!(r.storage_basis, Some(PowerStorageBasis::NoOverflowPrefix));
            assert_eq!(r.minimum_margin, Some(40. + net * 2.));
        }
    }
    #[test]
    fn power_storage_zero_metal_work_remains_in_any_interval_bound() {
        let mut r = record(vec![recipe(1, 0., 1000., 1., 1.)]);
        r.capacity.energy = 50.;
        let r = forecast(r);
        assert_eq!(
            r.storage_basis,
            Some(PowerStorageBasis::FiniteStorageIntervalDeficit)
        );
        assert_eq!(r.outcome, PowerForecastOutcome::NotEstablished);
    }
    #[test]
    fn power_storage_strict_operation_exhaustion_is_unavailable_before_next_step() {
        let mut r = record(vec![recipe(1, 1., 10., 1., 1.)]);
        r.operations = MAX_OPERATIONS;
        let r = forecast(r);
        assert_eq!(r.reason, PowerForecastReason::Bounds);
        assert_eq!(r.operations, MAX_OPERATIONS);
    }
}
