use super::StrategicPosture;
use crate::Tick;
use crate::strategy_policy::{self, StrategyPolicyDecision, StrategySelection};
use serde::{Deserialize, Serialize};

pub const MULTIWAVE_TICKS: u64 = 18_000;

/// Bound demand changes to the production and response windows.
pub fn multiwave_window_end(tick: Tick) -> Option<Tick> {
    match tick.0 {
        0..=5999 => Some(Tick(6000)),
        6000..=11999 => Some(Tick(12000)),
        12000..=16499 => Some(Tick(16500)),
        _ => None,
    }
}

/// Demand-only projection applied by Operations until the end of a wave.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MultiwaveDemand {
    pub expires: Tick,
    pub defense_multiplier: f64,
    pub raid_multiplier: f64,
}

#[derive(Clone, Default)]
pub(super) struct DemandOnly {
    pub(super) probe: Option<(Tick, usize)>,
    used_window: Option<Tick>,
    active: Option<MultiwaveDemand>,
}

impl DemandOnly {
    pub(super) fn can_select(&self, tick: Tick) -> bool {
        multiwave_window_end(tick).is_some_and(|end| Some(end) != self.used_window)
    }

    pub(super) fn selection(&self, tick: Tick) -> StrategySelection {
        match self.probe {
            None => StrategySelection::Model,
            Some((at, action)) if at == tick => StrategySelection::Prefer(action),
            Some(_) => StrategySelection::Baseline,
        }
    }

    pub(super) fn accept(&mut self, decision: &StrategyPolicyDecision) {
        if decision.action != decision.baseline
            && let Some(expires) = multiwave_window_end(decision.tick)
        {
            let (defense_multiplier, raid_multiplier) =
                demand_multipliers(strategy_policy::POSTURES[decision.action]);
            self.used_window = Some(expires);
            self.active = Some(MultiwaveDemand {
                expires,
                defense_multiplier,
                raid_multiplier,
            });
        }
    }

    pub(super) fn revoke(&mut self) {
        self.active = None;
    }

    pub(super) fn active(&self, at: Tick) -> Option<MultiwaveDemand> {
        self.active.filter(|lease| at < lease.expires)
    }
}

pub(super) fn demand_multipliers(posture: StrategicPosture) -> (f64, f64) {
    match posture {
        StrategicPosture::ExpandEconomy => (1., 0.5),
        StrategicPosture::ReinforceDefense => (1.5, 0.5),
        StrategicPosture::ApplyPressure => (1., 1.5),
        StrategicPosture::SiegePush => (1., 1.5),
        StrategicPosture::RecoverEnergy => (1., 0.25),
    }
}
