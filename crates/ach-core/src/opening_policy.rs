//! Pure opening commitment checks. Forecast production is a policy assumption,
//! not generated resources, bank deposits, refunds or investment authorization.
use crate::{CoreError, ResourceAmount};

/// `after` orders work attempts, not the continued survival of their products.
/// A lost Pawn must not stop later factory work. Actual producer existence and
/// capability are checked separately; unresolved execution never authorizes it.
pub fn predecessor_resolved(
    job: &crate::opening::ConstructionJob,
    require_productive: bool,
) -> bool {
    use crate::opening::ConstructionState as S;
    let finished = (job.completed_tick().is_some() && job.activated())
        || matches!(job.state(), S::Canceled | S::Lost | S::Rejected);
    finished && (!require_productive || job.productive())
}

/// Average demand inside a finite window. A short job cannot consume its full
/// nominal rate after it has finished; never reserve more than remaining cost.
pub fn bounded_demand(
    remaining: ResourceAmount,
    nominal_seconds: f64,
    window_seconds: f64,
) -> Result<ResourceAmount, CoreError> {
    if !remaining.valid()
        || !nominal_seconds.is_finite()
        || nominal_seconds < 0.0
        || !window_seconds.is_finite()
        || window_seconds < 0.0
    {
        return Err(CoreError::InvalidInput);
    }
    let duration = nominal_seconds.max(window_seconds);
    if duration <= 0.0 {
        return Err(CoreError::InvalidInput);
    }
    let rate = remaining.scale(1.0 / duration);
    if !rate.valid() {
        return Err(CoreError::InvalidInput);
    }
    Ok(rate)
}

/// One shared economy snapshot for every simultaneous opening job. Rates are
/// nonnegative gross quantities, in native units per simulated second. Callers
/// must include all active construction/production demand in `committed_per_second`.
#[derive(Clone, Debug, PartialEq)]
pub struct CashFlow {
    pub stocks: ResourceAmount,
    pub income_per_second: ResourceAmount,
    pub upkeep_per_second: ResourceAmount,
    pub committed_per_second: ResourceAmount,
}

impl CashFlow {
    /// The same snapshot with extra per-second demand held back for earlier
    /// ready work. A reservation is a policy limit on later starts; it never
    /// creates, moves or spends native resources.
    pub fn with_reserved(&self, reserved_per_second: ResourceAmount) -> Result<Self, CoreError> {
        if !reserved_per_second.valid() || !self.committed_per_second.valid() {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            committed_per_second: self.committed_per_second.plus(reserved_per_second),
            ..self.clone()
        })
    }

    /// Whether a blocked step could ever start: true only if it would pass with
    /// the bank full. A step that cannot start even then must not reserve cash,
    /// or it would starve everything behind it forever.
    pub fn satisfiable_with_full_bank(
        &self,
        capacity: ResourceAmount,
        additional_per_second: ResourceAmount,
        window_seconds: f64,
    ) -> Result<bool, CoreError> {
        Self {
            stocks: capacity,
            ..self.clone()
        }
        .can_start(additional_per_second, window_seconds)
    }

    /// Check both resources over a finite forecast window without changing the
    /// bank or the authorization ledger. Total lifetime project cost need not
    /// fit storage: construction consumes its streamed demand as income arrives.
    ///
    /// Existing upkeep deficits consume stock too; they are never clipped away.
    /// This is the ordinary discretionary-commitment gate. A caller can make an
    /// explicit policy exception for essential generation, but that exception
    /// does not create any native resources or bypass actual allocation.
    pub fn can_start(
        &self,
        additional_per_second: ResourceAmount,
        window_seconds: f64,
    ) -> Result<bool, CoreError> {
        if !self.stocks.valid()
            || !self.income_per_second.valid()
            || !self.upkeep_per_second.valid()
            || !self.committed_per_second.valid()
            || !additional_per_second.valid()
            || !window_seconds.is_finite()
            || window_seconds < 0.
        {
            return Err(CoreError::InvalidInput);
        }
        if window_seconds == 0. {
            return Ok(true);
        }
        let forecast = |stock: f64, income: f64, upkeep: f64, committed: f64, additional: f64| {
            let remaining = stock + (income - upkeep - committed - additional) * window_seconds;
            if !remaining.is_finite() {
                return Err(CoreError::InvalidInput);
            }
            Ok(remaining >= -1e-7)
        };
        // Evaluate both even when metal is short: invalid energy arithmetic is
        // invalid evidence rather than an ordinary affordability rejection.
        let metal = forecast(
            self.stocks.metal,
            self.income_per_second.metal,
            self.upkeep_per_second.metal,
            self.committed_per_second.metal,
            additional_per_second.metal,
        )?;
        let energy = forecast(
            self.stocks.energy,
            self.income_per_second.energy,
            self.upkeep_per_second.energy,
            self.committed_per_second.energy,
            additional_per_second.energy,
        )?;
        Ok(metal && energy)
    }
}
