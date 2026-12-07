use super::*;
use crate::opening::AdaptiveEconomyConfig;

pub(super) const INVESTMENT_RECORD_LIMIT: usize = 1024;
const WAVE2_START_TICK: u64 = 6000;
const WAVE2_END_TICK: u64 = 12000;
const MAX_OPERATIONS_HOLD_TICKS: u64 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MultiwaveLayer {
    Quartermaster,
    Operations,
    Strategy,
    StrategyFull,
    StrategyRaidDemand,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultiwaveProbe {
    pub layer: MultiwaveLayer,
    pub tick: Tick,
    pub action: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_ticks: Option<u64>,
}

/// Cumulative economic offer limits from Wave 2 onward.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wave2InvestmentLimits {
    pub max_expansions: usize,
    pub max_defenses: usize,
    pub max_power_topups: usize,
}

impl Wave2InvestmentLimits {
    fn apply(self, economy: &mut AdaptiveEconomyConfig) {
        economy.max_expansions = self.max_expansions;
        economy.max_defenses = self.max_defenses;
        economy.max_power_topups = self.max_power_topups;
    }

    pub(super) fn apply_when_due(
        pending: &mut Option<Self>,
        economy: &mut Option<AdaptiveEconomyConfig>,
        tick: Tick,
    ) {
        if tick.0 >= WAVE2_START_TICK
            && let Some(limits) = pending.take()
        {
            limits.apply(economy.as_mut().expect("validated Wave 2 side economy"));
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MultiwaveConfig {
    pub strategy_demand_only: bool,
    /// Schema 3 only: control side 1 from its own actor-visible snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reactive_opponent: Option<super::super::reactive_opponent::Style>,
    /// Wake Operations on a newly available, funded combat factory.
    #[serde(skip_serializing_if = "is_false")]
    pub factory_ready_operations_poll: bool,
    pub probes: [Option<MultiwaveProbe>; 2],
    /// Capture one pre-poll checkpoint, separate from the actor observation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strategy_audit_tick: Option<Tick>,
    /// Paid, independently released work outside the mandatory bootstrap.
    #[serde(skip_serializing_if = "continuations_empty")]
    pub continuations: [Vec<OpeningBuildStep>; 2],
    #[serde(skip_serializing_if = "wave2_limits_empty")]
    pub wave2_investment_limits: [Option<Wave2InvestmentLimits>; 2],
}

fn continuations_empty(continuations: &[Vec<OpeningBuildStep>; 2]) -> bool {
    continuations.iter().all(Vec::is_empty)
}

fn wave2_limits_empty(limits: &[Option<Wave2InvestmentLimits>; 2]) -> bool {
    limits.iter().all(Option::is_none)
}

#[cfg(test)]
mod reactive_config_tests {
    use super::*;
    #[test]
    fn legacy_multiwave_omits_reactive_style() {
        let legacy = MultiwaveConfig::default();
        assert!(legacy.reactive_opponent.is_none());
        assert!(serde_json::to_value(legacy).unwrap().get("reactive_opponent").is_none());
        let config: MultiwaveConfig = serde_json::from_value(serde_json::json!({
            "reactive_opponent": "early_raider"
        })).unwrap();
        assert_eq!(config.reactive_opponent, Some(super::super::super::reactive_opponent::Style::EarlyRaider));
    }
}

impl OpeningConfig {
    pub(in crate::opening) fn multiwave_continuations(&self, side: usize) -> &[OpeningBuildStep] {
        self.multiwave
            .as_ref()
            .map_or(&[], |multiwave| multiwave.continuations[side].as_slice())
    }

    pub(super) fn multiwave_probes(
        &self,
        side: usize,
        layer: MultiwaveLayer,
    ) -> Option<(Tick, usize)> {
        self.multiwave_probe_for(side, layer)
            .map(|probe| (probe.tick, probe.action))
    }

    pub(super) fn multiwave_probe_for(
        &self,
        side: usize,
        layer: MultiwaveLayer,
    ) -> Option<MultiwaveProbe> {
        let probe = self.multiwave.as_ref()?.probes[side]?;
        (probe.layer == layer).then_some(probe)
    }

    pub(super) fn wave2_investment_limits_for(&self, side: usize) -> Option<Wave2InvestmentLimits> {
        self.multiwave.as_ref()?.wave2_investment_limits[side]
    }

    pub(super) fn validate_multiwave(&self) -> Result<(), AdapterError> {
        let Some(multiwave) = &self.multiwave else {
            if self.schema_version == 3 {
                return Err(err("schema 3 requires a reactive opponent configuration"));
            }
            return Ok(());
        };
        if !matches!(self.schema_version, 2 | 3) {
            return Err(err("multiwave options require opening schema 2"));
        }
        if self.schema_version == 3 {
            if multiwave.reactive_opponent.is_none()
                || !self.macro_for(1).is_some_and(|config| config.doctrine_actuation
                    && config.feasible_supply && config.posture_policy.as_ref().is_some_and(|model|
                        model.feature_schema == ach_core::strategy_policy_v3::SCHEMA))
                || multiwave.strategy_demand_only
                || !multiwave.continuations[1].is_empty()
            {
                return Err(err("schema 3 requires a v3 feasible-supply reactive opponent on side 1"));
            }
        } else if multiwave.reactive_opponent.is_some() {
            return Err(err("reactive opponents require opening schema 3"));
        }
        if multiwave.factory_ready_operations_poll
            && (!self.operations || !self.observed_capability_delivery
                || !(0..2).any(|side| self.macro_for(side).is_some_and(|config| config.feasible_supply)))
        {
            return Err(err("factory-ready Operations polls require Operations and observed feasible supply"));
        }
        if multiwave.strategy_audit_tick.is_some_and(|tick| tick.0 >= self.max_ticks) {
            return Err(err("Strategy audit tick exceeds the opening horizon"));
        }
        if multiwave.strategy_demand_only
            && (!self.operations
                || !(0..2).any(|side| {
                    self.macro_for(side)
                        .is_some_and(|config| config.feasible_supply)
                }))
        {
            return Err(err(
                "multiwave Strategy demand requires Operations with feasible supply",
            ));
        }
        if multiwave.strategy_demand_only
            && (0..2).any(|side| {
                self.macro_for(side).is_some_and(|config| {
                    config.posture_policy.is_some() && !config.feasible_supply
                })
            })
        {
            return Err(err(
                "multiwave Strategy actors require feasible supply on their configured side",
            ));
        }
        for (side, jobs) in multiwave.continuations.iter().enumerate() {
            if jobs.len() > 64 {
                return Err(err(format!(
                    "too many schema 2 continuations for side {side}"
                )));
            }
            for job in jobs {
                if !job
                    .not_before_tick
                    .is_some_and(|tick| (WAVE2_START_TICK..WAVE2_END_TICK).contains(&tick))
                    || !job.after.as_ref().is_some_and(Vec::is_empty)
                    || job.require_previous_productive
                {
                    return Err(err(format!(
                        "schema 2 continuation for side {side} requires a Wave 2 release (6000..11999) and explicit independent after: []"
                    )));
                }
                if matches!(&job.siting, Some(OpeningSitePolicy::SafePower { .. })) {
                    return Err(err(
                        "SafePower is only supported in the mandatory bootstrap",
                    ));
                }
            }
        }
        for (side, limits) in multiwave.wave2_investment_limits.iter().enumerate() {
            let Some(limits) = limits else { continue };
            let economy = self.economy_for(side).ok_or_else(|| {
                err(format!(
                    "Wave 2 investment limits require a side {side} economy"
                ))
            })?;
            let initial = [
                economy.max_expansions,
                economy.max_defenses,
                economy.max_power_topups,
            ];
            let phased = [
                limits.max_expansions,
                limits.max_defenses,
                limits.max_power_topups,
            ];
            if phased == initial || phased.iter().zip(initial).any(|(&next, old)| next < old) {
                return Err(err(format!(
                    "Wave 2 investment limits must increase at least one side {side} limit without decreasing any"
                )));
            }
            let mut validated = economy.clone();
            limits.apply(&mut validated);
            validated.validate().map_err(|error| {
                err(format!("Wave 2 investment limits for side {side}: {error}"))
            })?;
        }
        for (side, probe) in multiwave.probes.iter().enumerate() {
            let Some(probe) = probe else { continue };
            let feasible_supply = self
                .macro_for(side)
                .is_some_and(|config| config.feasible_supply);
            let (available, action_count) = match probe.layer {
                MultiwaveLayer::Quartermaster => (
                    self.investment_for(side).is_some(),
                    opening_investment::ACTION_COUNT,
                ),
                MultiwaveLayer::Operations => (
                    self.operations && feasible_supply,
                    operations_policy::ACTION_COUNT,
                ),
                MultiwaveLayer::Strategy => (
                    self.operations && feasible_supply && multiwave.strategy_demand_only,
                    strategy_policy::ACTION_COUNT,
                ),
                MultiwaveLayer::StrategyFull | MultiwaveLayer::StrategyRaidDemand => (
                    self.operations && feasible_supply && !multiwave.strategy_demand_only
                        && multiwave.strategy_audit_tick == Some(probe.tick)
                        && self.macro_for(side).and_then(|config| config.posture_policy.as_ref())
                            .is_some_and(|model| {
                                strategy_policy::identity_model_v2().is_ok_and(|identity| *model == identity)
                            }),
                    strategy_policy::ACTION_COUNT,
                ),
            };
            if !available
                || probe.action >= action_count
                || strategic_opening::multiwave_window_end(probe.tick).is_none()
                || probe.hold_ticks.is_some_and(|ticks| {
                    probe.layer != MultiwaveLayer::Operations
                        || !(1..=MAX_OPERATIONS_HOLD_TICKS).contains(&ticks)
                })
            {
                return Err(err(format!("invalid schema 2 probe for side {side}")));
            }
        }
        Ok(())
    }

    pub(super) fn validate_multiwave_investment_bound(
        &self,
        interval_ticks: u64,
        refill_allowance: Option<u64>,
    ) -> Result<(), AdapterError> {
        use crate::opening::investment_refill_budget::{RefillBudget, periodic_upper_bound};
        let periodic = periodic_upper_bound(self.max_ticks, interval_ticks).map_err(err)?;
        // Keep the existing independent limit on event wakes. The longer
        // horizon has its own combined periodic and wake trace budget.
        RefillBudget::new(refill_allowance).map_err(err)?;
        if periodic
            .checked_add(refill_allowance.unwrap_or(0))
            .is_none_or(|total| total > INVESTMENT_RECORD_LIMIT as u64)
        {
            return Err(err(format!(
                "schema 2 investment trace exceeds {INVESTMENT_RECORD_LIMIT} bounded decision opportunities"
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave2_caps_activate_once_on_the_boundary_and_change_only_the_cumulative_limits() {
        let mut economy = Some(crate::opening::AdaptiveEconomyConfig::default());
        let original = serde_json::to_value(&economy).unwrap();
        let mut expected = original.clone();
        expected["max_defenses"] = 8.into();
        let mut pending = Some(Wave2InvestmentLimits {
            max_expansions: 6,
            max_defenses: 8,
            max_power_topups: 4,
        });

        Wave2InvestmentLimits::apply_when_due(&mut pending, &mut economy, Tick(5_999));
        assert!(pending.is_some());
        assert_eq!(serde_json::to_value(&economy).unwrap(), original);

        Wave2InvestmentLimits::apply_when_due(&mut pending, &mut economy, Tick(6_000));
        assert!(pending.is_none());
        assert_eq!(serde_json::to_value(&economy).unwrap(), expected);

        Wave2InvestmentLimits::apply_when_due(&mut pending, &mut economy, Tick(12_000));
        assert_eq!(serde_json::to_value(&economy).unwrap(), expected);
    }
}
