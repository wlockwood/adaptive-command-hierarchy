//! Physical-tick temporal evidence for commander-start openings.
//!
//! Resources are native cumulative generation/overflow, excluding starting
//! stock, refunds and transfers. Right-end sums credit `cumulative_at_t * dt`
//! over `(t-1, t]`. Combat availability is a different clock: an active unit
//! observed at t can contribute only over the *next* interval. Thus a unit
//! released at the horizon earns no instantaneous army-time advantage.
//!
//! The host must include only active, completed, surviving mobile Combat units
//! in availability: never nanoframes, dead units, commanders, builders or static
//! defenses. Nominal DPS and remaining HP are declared proxies, not exact BAR
//! combat power. This module does not change or connect any trainer/reward.
use crate::{CoreError, ResourceAmount, Tick};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombatAvailability {
    pub nominal_dps: f64,
    pub remaining_hp: f64,
}

impl CombatAvailability {
    fn valid(self) -> bool {
        self.nominal_dps.is_finite()
            && self.nominal_dps >= 0.
            && self.remaining_hp.is_finite()
            && self.remaining_hp >= 0.
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemporalOpeningResult {
    pub schema_version: u32,
    pub ticks_per_second: u32,
    pub observed_through_tick: Option<Tick>,
    pub elapsed_seconds: f64,
    pub cumulative_generated: ResourceAmount,
    pub cumulative_overflow: ResourceAmount,
    pub usable_generated: ResourceAmount,
    /// Generated resource-seconds, not terminal bank or a second income reward.
    pub metal_generated_time: f64,
    pub energy_generated_time: f64,
    /// Right-end integral of max(cumulative generation - overflow, 0).
    pub metal_usable_time: f64,
    pub energy_usable_time: f64,
    pub metal_overflow_time: f64,
    pub energy_overflow_time: f64,
    /// Left-end integrals of the previously observed active-mobile proxies.
    pub combat_dps_seconds: f64,
    pub combat_hp_seconds: f64,
}

impl TemporalOpeningResult {
    fn valid(&self) -> bool {
        self.schema_version == 1
            && self.ticks_per_second > 0
            && self.cumulative_generated.valid()
            && self.cumulative_overflow.valid()
            && self.usable_generated.valid()
            && [
                self.elapsed_seconds,
                self.metal_generated_time,
                self.energy_generated_time,
                self.metal_usable_time,
                self.energy_usable_time,
                self.metal_overflow_time,
                self.energy_overflow_time,
                self.combat_dps_seconds,
                self.combat_hp_seconds,
            ]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.)
    }

    /// Optional declared four-channel score. Callers must freeze normalizers and
    /// weights before outcomes; no resource exchange or reward default exists.
    /// Gross generation, rate and overflow are diagnostics, not duplicate score
    /// channels. This leaves the underlying measurements and legacy code intact.
    pub fn score(&self, config: &TemporalScoreConfig) -> Result<TemporalScore, CoreError> {
        if self.observed_through_tick.is_none() {
            return Err(CoreError::MissingPrerequisite);
        }
        if !self.valid() || !config.normalizers.valid(true) || !config.weights.valid(false) {
            return Err(CoreError::InvalidInput);
        }
        let normalized = TemporalChannels {
            usable_metal: self.metal_usable_time / config.normalizers.usable_metal,
            usable_energy: self.energy_usable_time / config.normalizers.usable_energy,
            combat_dps: self.combat_dps_seconds / config.normalizers.combat_dps,
            combat_hp: self.combat_hp_seconds / config.normalizers.combat_hp,
        };
        let weighted = TemporalChannels {
            usable_metal: normalized.usable_metal * config.weights.usable_metal,
            usable_energy: normalized.usable_energy * config.weights.usable_energy,
            combat_dps: normalized.combat_dps * config.weights.combat_dps,
            combat_hp: normalized.combat_hp * config.weights.combat_hp,
        };
        let total = weighted.usable_metal
            + weighted.usable_energy
            + weighted.combat_dps
            + weighted.combat_hp;
        if !normalized.valid(false) || !weighted.valid(false) || !total.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        Ok(TemporalScore {
            schema_version: 1,
            normalized,
            weighted,
            total,
        })
    }
}

/// No defaults: callers must explicitly declare every channel's scale/weight.
/// Normalizers have resource-seconds / DPS-seconds / HP-seconds units matching
/// their measured AUC; the resulting normalized components are dimensionless.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemporalChannels {
    pub usable_metal: f64,
    pub usable_energy: f64,
    pub combat_dps: f64,
    pub combat_hp: f64,
}

impl TemporalChannels {
    fn valid(self, positive: bool) -> bool {
        [
            self.usable_metal,
            self.usable_energy,
            self.combat_dps,
            self.combat_hp,
        ]
        .iter()
        .all(|value| value.is_finite() && if positive { *value > 0. } else { *value >= 0. })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemporalScoreConfig {
    pub normalizers: TemporalChannels,
    pub weights: TemporalChannels,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemporalScore {
    pub schema_version: u32,
    pub normalized: TemporalChannels,
    pub weighted: TemporalChannels,
    pub total: f64,
}

#[derive(Clone, Debug)]
pub struct TemporalOpening {
    result: TemporalOpeningResult,
    previous_combat: CombatAvailability,
}

impl TemporalOpening {
    pub fn new(ticks_per_second: u32) -> Result<Self, CoreError> {
        if ticks_per_second == 0 {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            result: TemporalOpeningResult {
                schema_version: 1,
                ticks_per_second,
                observed_through_tick: None,
                elapsed_seconds: 0.,
                cumulative_generated: ResourceAmount::default(),
                cumulative_overflow: ResourceAmount::default(),
                usable_generated: ResourceAmount::default(),
                metal_generated_time: 0.,
                energy_generated_time: 0.,
                metal_usable_time: 0.,
                energy_usable_time: 0.,
                metal_overflow_time: 0.,
                energy_overflow_time: 0.,
                combat_dps_seconds: 0.,
                combat_hp_seconds: 0.,
            },
            previous_combat: CombatAvailability::default(),
        })
    }

    pub fn result(&self) -> TemporalOpeningResult {
        self.result
    }

    /// Observe once at native tick zero, then once after *every* physical step.
    /// Missing/skipped/duplicate/retrograde ticks are errors, never interpolated.
    /// Rejected evidence changes neither metrics nor the expected next tick.
    pub fn observe(
        &mut self,
        tick: Tick,
        cumulative_generated: ResourceAmount,
        cumulative_overflow: ResourceAmount,
        combat: CombatAvailability,
    ) -> Result<(), CoreError> {
        if !cumulative_generated.valid() || !cumulative_overflow.valid() || !combat.valid() {
            return Err(CoreError::InvalidInput);
        }
        let mut candidate = self.result;
        if let Some(last) = self.result.observed_through_tick {
            if tick <= last {
                return Err(CoreError::StaleRevision);
            }
            if last.0.checked_add(1) != Some(tick.0) {
                return Err(CoreError::InvalidInput);
            }
            let old_generated = self.result.cumulative_generated;
            let old_overflow = self.result.cumulative_overflow;
            if cumulative_generated.metal < old_generated.metal
                || cumulative_generated.energy < old_generated.energy
                || cumulative_overflow.metal < old_overflow.metal
                || cumulative_overflow.energy < old_overflow.energy
            {
                return Err(CoreError::InvalidInput);
            }
            let dt = 1. / f64::from(self.result.ticks_per_second);
            candidate.metal_generated_time += cumulative_generated.metal * dt;
            candidate.energy_generated_time += cumulative_generated.energy * dt;
            candidate.metal_overflow_time += cumulative_overflow.metal * dt;
            candidate.energy_overflow_time += cumulative_overflow.energy * dt;
            candidate.metal_usable_time +=
                (cumulative_generated.metal - cumulative_overflow.metal).max(0.) * dt;
            candidate.energy_usable_time +=
                (cumulative_generated.energy - cumulative_overflow.energy).max(0.) * dt;
            candidate.combat_dps_seconds += self.previous_combat.nominal_dps * dt;
            candidate.combat_hp_seconds += self.previous_combat.remaining_hp * dt;
        } else if tick != Tick(0)
            || cumulative_generated != ResourceAmount::default()
            || cumulative_overflow != ResourceAmount::default()
        {
            return Err(CoreError::MissingPrerequisite);
        }
        candidate.observed_through_tick = Some(tick);
        candidate.elapsed_seconds = tick.0 as f64 / f64::from(candidate.ticks_per_second);
        candidate.cumulative_generated = cumulative_generated;
        candidate.cumulative_overflow = cumulative_overflow;
        candidate.usable_generated = ResourceAmount::new(
            (cumulative_generated.metal - cumulative_overflow.metal).max(0.),
            (cumulative_generated.energy - cumulative_overflow.energy).max(0.),
        );
        if !candidate.valid() {
            return Err(CoreError::InvalidInput);
        }
        self.result = candidate;
        self.previous_combat = combat;
        Ok(())
    }
}
