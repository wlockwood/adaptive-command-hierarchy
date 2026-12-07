use super::{ConstructionSubmission, OpeningBridge};
use super::{OpeningOperations, OpeningOperationsConfig};
use crate::{AdapterError, EconomyOutcome, commands::PendingActions, err};
use ach_core::opening::{
    BuildFacing, ConstructionEvent, ConstructionEventKind as E, ConstructionState as S,
};
use ach_core::team::{AllocationPolicy, TeamConfig, TeamRuntime};
use ach_core::*;
#[cfg(test)]
use minibar::WorldCatalog;
use minibar::{
    ActionEmitter, ObservationPolicy, Strategy, StrategyCadence, StrategyController,
    StrategyObservation, Vec2, World, WorldConfig,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};
#[path = "multiwave.rs"]
mod multiwave;
pub use multiwave::{MultiwaveConfig, MultiwaveLayer, MultiwaveProbe, Wave2InvestmentLimits};
#[path = "resource_coupled_power.rs"]
mod resource_coupled_power;
pub use resource_coupled_power::PowerForecastRecord;
#[path = "construction_duration.rs"]
mod construction_duration;
pub use construction_duration::{
    ConstructionDurationInputs, ConstructionDurationRecord, ConstructionForecastProvenance, DurationBasis,
};
#[path = "mandatory_power_siting.rs"]
mod mandatory_power_siting;
pub use mandatory_power_siting::{SafePowerRecord, SafePowerReport};
#[path = "adaptive_runner.rs"]
mod adaptive_runner;
#[path = "expansion_runner.rs"]
mod expansion_runner;
#[path = "investment_runner.rs"]
mod investment_runner;
#[path = "investment_site_witness.rs"]
pub(super) mod investment_site_witness;
pub use investment_site_witness::InvestmentSiteWitnesses;
#[path = "refill_wake.rs"]
mod refill_wake;
#[path = "whole_job_diagnostics.rs"]
mod whole_job_diagnostics;
pub use whole_job_diagnostics::{
    CandidateEvaluation, CurrentRefusal, EconomicEvaluation, EconomicResult, EvaluationStage,
    WholeJobEvaluation,
};
#[path = "whole_job_runner.rs"]
mod whole_job_runner;
pub use investment_runner::{InvestmentOfferCensus, OpeningInvestmentConfig};
#[path = "capability_runner.rs"]
mod capability_runner;
#[path = "operations_feedback_host.rs"]
mod operations_feedback_host;
pub use capability_runner::CapabilitySupplyReport;
#[path = "strategic_runner.rs"]
mod strategic_runner;
pub use strategic_runner::StrategicOpeningReport;
#[path = "risk_runner.rs"]
mod risk_runner;
pub use risk_runner::ConstructionRiskRecord;
#[path = "completed_history_capture.rs"]
mod completed_history_capture;
pub use completed_history_capture::{
    CompletedHistoryCapture, CompletedHistoryCaptureProfile, CompletedHistoryCount,
};
#[path = "capture_trace.rs"]
mod capture_trace;
#[path = "destruction_accounting.rs"]
mod destruction_accounting;
#[cfg(test)]
#[path = "economy_per_side_host_tests.rs"]
mod economy_per_side_host_tests;
#[cfg(test)]
#[path = "not_before_host_tests.rs"]
mod not_before_host_tests;
#[cfg(test)]
#[path = "preparation_host_tests.rs"]
mod preparation_host_tests;
#[cfg(test)]
#[path = "investment_colegality_readiness_tests.rs"]
mod investment_colegality_readiness_tests;
#[cfg(test)]
#[path = "investment_site_witness_tests.rs"]
mod investment_site_witness_tests;
#[cfg(test)]
#[path = "construction_safety_capture_tests.rs"]
mod construction_safety_capture_tests;
#[cfg(test)]
#[path = "bounded_builder_escape_host_tests.rs"]
mod bounded_builder_escape_host_tests;
#[cfg(test)]
#[path = "mandatory_power_siting_tests.rs"]
mod mandatory_power_siting_tests;
#[cfg(test)]
#[path = "preserve_authored_extractors_tests.rs"]
mod preserve_authored_extractors_tests;
pub use capture_trace::{OpeningConstructionTrace, OpeningTargetDamage};
#[path = "release_trace.rs"]
mod release_trace;
pub use release_trace::{ReleaseTrace, ReleaseTraceReport, ReleaseTraceSettings};

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommanderStart {
    pub definition: String,
    pub position: Point2,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningBuildStep {
    #[serde(default)]
    pub kind: OpeningStepKind,
    pub definition: String,
    pub position: Point2,
    pub facing: BuildFacing,
    pub deadline_ticks: u64,
    #[serde(default, alias = "builder_definition")]
    pub producer_definition: Option<String>,
    #[serde(default)]
    pub require_previous_productive: bool,
    #[serde(default)]
    pub after: Option<Vec<usize>>,
    #[serde(default)]
    pub siting: Option<OpeningSitePolicy>,
    /// Earliest ABSOLUTE simulation tick at which this step may be dispatched. It is a constant in this side's own
    /// authored plan (like `deadline_ticks`), not a deadline, trigger or observation: dependencies, affordability,
    /// producer availability and site policy are all still required, and nothing is skipped or reordered. Omitted when
    /// unset, so legacy configs, previews and their digests are byte-identical. Valid when `1 <= tick < max_ticks`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_before_tick: Option<u64>,
}
impl OpeningBuildStep {
    /// True once the absolute gate (if any) has been reached; an ungated step is always released.
    pub fn released_at(&self, tick: Tick) -> bool {
        self.not_before_tick.is_none_or(|gate| tick.0 >= gate)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OpeningSitePolicy {
    Coverage,
    Approach,
    SafePower {
        max_displacement: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wind_contract_path: Option<PathBuf>,
    },
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpeningStepKind {
    #[default]
    Build,
    Produce,
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub enum OpeningStage {
    #[default]
    A,
    B,
    C,
    D,
}
impl OpeningStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningCombatPolicies {
    pub platoon: ach_core::policy::DensePolicy,
    /// An omitted checkpoint uses the Tactical identity policy under Platoon authority.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub squad: Option<ach_core::policy::DensePolicy>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningConfig {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiwave: Option<MultiwaveConfig>,
    pub name: String,
    pub catalog_path: PathBuf,
    pub map_path: PathBuf,
    pub map_size: Point2,
    pub seed: u64,
    pub max_ticks: u64,
    pub starting_resources: ResourceAmount,
    pub total_starting_storage: ResourceAmount,
    pub investment_limit: ResourceAmount,
    pub decision_interval_ticks: u32,
    pub starts: [CommanderStart; 2],
    pub plans: [Vec<OpeningBuildStep>; 2],
    /// Keep authored mandatory extractor jobs in new rolling programs. This
    /// changes preparation only; original live admission and budgets still apply.
    #[serde(default, skip_serializing_if = "is_false")]
    pub preserve_authored_extractors: bool,
    #[serde(default)]
    pub capture_replay: bool,
    /// Capture every physical tick for exact command-time actor observations.
    #[serde(default, skip_serializing_if = "is_false")]
    pub full_rate_replay: bool,
    /// Passive construction progress/income and target damage, outside actor input.
    #[serde(default, skip_serializing_if = "is_false")]
    pub capture_construction_trace: bool,
    /// Passive compact factory-release and owner-decision evidence; outside observations and rewards. Needs no replay.
    #[serde(default, skip_serializing_if = "is_false")]
    pub capture_release_trace: bool,
    /// Bounded passive original-pass diagnostics, outside policy inputs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub capture_investment_offer_census: bool,
    /// Passive bounded original node/site/contact identities; outside actor inputs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub capture_investment_site_witnesses: bool,
    /// Passive bounded copies of original mandatory safety and monitor producers.
    #[serde(default, skip_serializing_if = "is_false")]
    pub capture_construction_safety: bool,
    /// Bounded extra safety-monitor endpoint nominations; omitted/false preserves legacy behavior.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bounded_builder_escape: bool,
    /// Passive capability receipt retention only; no request/work/policy capacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_capability_supply_records: Option<usize>,
    /// Count newly purchased capability only after observed post-reset arrival.
    #[serde(default, skip_serializing_if = "is_false")]
    pub observed_capability_delivery: bool,
    /// Opt-in reuse of an unassigned paid release after its defense demand is satisfied.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reuse_surplus_reserve: bool,
    /// Let a configured Operations actor see a confirmed surplus release before allocation.
    #[serde(default, skip_serializing_if = "is_false")]
    pub poll_operations_on_surplus: bool,
    /// Frozen Operations selectors, one opt-in checkpoint per side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operations_policy_per_side: Option<[Option<ach_core::policy::DensePolicy>; 2]>,
    /// Frozen combat selectors for newly created ordinary opening platoons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_policies_per_side: Option<[Option<OpeningCombatPolicies>; 2]>,
    /// Passive completed-result history projection; omission is explicit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_history_capture: Option<CompletedHistoryCaptureProfile>,
    #[serde(default)]
    pub combat_simulation: bool,
    #[serde(default)]
    pub operations: bool,
    #[serde(default)]
    pub qualification_stage: OpeningStage,
    #[serde(default)]
    pub scout_definitions: Vec<String>,
    #[serde(default)]
    pub adaptive_energy: Option<super::AdaptiveEnergyConfig>,
    #[serde(default)]
    pub builder_work: bool,
    /// Continue the factory queue after authored jobs; omitted preserves legacy behavior.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub continued_production: bool,
    /// Opt-in scheduling refinements; all off reproduces the frozen behavior.
    #[serde(default, skip_serializing_if = "super::BuilderScheduling::is_default")]
    pub builder_scheduling: super::BuilderScheduling,
    #[serde(default)]
    pub adaptive_economy: Option<super::AdaptiveEconomyConfig>,
    /// Explicit candidate/fixed-opponent isolation. None preserves the legacy
    /// global economy; a null side entry performs no adaptive economic work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adaptive_economy_per_side: Option<[Option<super::AdaptiveEconomyConfig>; 2]>,
    /// Optional scripted Strategy parent. A null side keeps its existing opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macro_strategy_per_side:
        Option<[Option<ach_core::strategic_opening::StrategicOpeningConfig>; 2]>,
    /// Explicit fitness scales/weights; legacy openings leave this unset.
    #[serde(default)]
    pub temporal_scoring: Option<ach_core::opening_temporal::TemporalScoreConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investment_policy: Option<OpeningInvestmentConfig>,
    /// Explicit actor scope; a null side keeps its deterministic selector.
    /// Cannot coexist with a non-null legacy shared policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investment_policy_per_side: Option<[Option<OpeningInvestmentConfig>; 2]>,
}
fn default_true() -> bool {
    true
}
fn is_true(value: &bool) -> bool {
    *value
}
impl OpeningConfig {
    pub fn investment_for(&self, side: usize) -> Option<&OpeningInvestmentConfig> {
        if side >= 2 {
            return None;
        }
        match &self.investment_policy_per_side {
            Some(sides) => sides[side].as_ref(),
            None => self.investment_policy.as_ref(),
        }
    }
    pub fn macro_for(
        &self,
        side: usize,
    ) -> Option<&ach_core::strategic_opening::StrategicOpeningConfig> {
        self.macro_strategy_per_side.as_ref()?.get(side)?.as_ref()
    }

    /// Resolve the explicit scope without falling back from a disabled side to
    /// the global setting. Call validate before preparing or running a config.
    pub fn economy_for(&self, side: usize) -> Option<&super::AdaptiveEconomyConfig> {
        if side >= 2 {
            return None;
        }
        match &self.adaptive_economy_per_side {
            Some(sides) => sides[side].as_ref(),
            None => self.adaptive_economy.as_ref(),
        }
    }

    pub fn validate(&self) -> Result<(), AdapterError> {
        self.validate_multiwave()?;
        for policies in self.combat_policies_per_side.iter().flatten().flatten() {
            if !self.operations || policies.platoon.feature_schema != ach_core::platoon_policy::FEATURE_SCHEMA_V4 {
                return Err(err("opening combat policies require Operations and a v4 Platoon checkpoint"));
            }
            ach_core::platoon_policy::validate_model(&policies.platoon).map_err(err)?;
            if let Some(squad) = &policies.squad {
                ach_core::squad_policy::validate_model(squad).map_err(err)?;
            }
        }
        for (side, model) in self.operations_policy_per_side.iter().flatten().enumerate() {
            if let Some(model) = model {
                if !self.operations || !self.macro_for(side).is_some_and(|c| c.feasible_supply) {
                    return Err(err(format!("side{side} Operations policy requires Operations and feasible supply")));
                }
                ach_core::operations_policy::validate_model(model).map_err(err)?;
            }
        }
        if self.observed_capability_delivery
            && !(0..2).any(|side| self.macro_for(side).is_some_and(|c| c.feasible_supply))
        {
            return Err(err("observed capability delivery requires feasible supply"));
        }
        if self.reuse_surplus_reserve && !self.observed_capability_delivery {
            return Err(err("surplus reserve reuse requires observed capability delivery"));
        }
        if self.poll_operations_on_surplus
            && (!self.reuse_surplus_reserve
                || self.operations_policy_per_side.as_ref()
                    .is_none_or(|actors| actors.iter().all(Option::is_none)))
        {
            return Err(err("surplus Operations polls require reserve reuse and an Operations policy"));
        }
        if self
            .capture_capability_supply_records
            .is_some_and(|n| !(1..=8192).contains(&n))
        {
            return Err(err(
                "capture_capability_supply_records must be within1..8192",
            ));
        }
        if self.investment_policy.is_some() && self.investment_policy_per_side.is_some() {
            return Err(err(
                "investment_policy and investment_policy_per_side are mutually exclusive",
            ));
        }
        if self.full_rate_replay && !self.capture_replay {
            return Err(err("full_rate_replay requires capture_replay"));
        }
        for side in 0..2 {
            if let Some(config) = self.macro_for(side) {
                config.validate().map_err(err)?;
                if config.doctrine_actuation && !matches!(self.schema_version, 2 | 3) {
                    return Err(err("doctrine actuation requires opening schema 2"));
                }
                if config.doctrine_actuation && !config.feasible_supply {
                    return Err(err("doctrine actuation requires feasible factory supply"));
                }
                if config.doctrine_actuation && self.multiwave.as_ref().is_some_and(|options| options.strategy_demand_only) {
                    return Err(err("doctrine actuation cannot use demand-only Strategy mode"));
                }
                if config
                    .cash_backed_authorization
                    .as_ref()
                    .is_some_and(|funding| {
                        funding.max_limit.metal < self.investment_limit.metal
                            || funding.max_limit.energy < self.investment_limit.energy
                    })
                {
                    return Err(err(
                        "cash-backed maximum must cover the original investment limit",
                    ));
                }
                if !self.builder_work || !self.operations || self.economy_for(side).is_none() {
                    return Err(err(
                        "macro strategy requires BuilderWork, Operations and that side's adaptive economy",
                    ));
                }
                if self.investment_policy.is_some() {
                    return Err(err(
                        "macro strategy with learned investment policy is not yet supported",
                    ));
                }
                if config.feasible_supply && !self.continued_production {
                    return Err(err("feasible supply requires continued_production"));
                }
            }
        }
        if self.adaptive_economy_per_side.is_some() {
            if self.adaptive_economy.is_some() {
                return Err(err(
                    "adaptive_economy and adaptive_economy_per_side are mutually exclusive",
                ));
            }
            if self.investment_policy.is_some() {
                return Err(err(
                    "investment policy with per-side adaptive economy is unsupported until investment scope is explicit",
                ));
            }
            if self.builder_scheduling.incremental_extractors.is_some() {
                return Err(err(
                    "per-side adaptive economy does not support the global incremental extractor planner",
                ));
            }
        }
        let refill_allowance = self.builder_scheduling.investment_refill_allowance;
        if refill_allowance.is_some() {
            if !self.builder_scheduling.event_driven_refill {
                return Err(err(
                    "investment_refill_allowance requires event_driven_refill",
                ));
            }
            if (0..2).all(|side| self.investment_for(side).is_none()) {
                return Err(err(
                    "investment_refill_allowance requires a Teacher investment policy",
                ));
            }
        }
        for side in 0..2 {
            if let Some(policy) = self.investment_for(side) {
                if self.builder_scheduling.event_driven_refill
                    && (refill_allowance.is_none()
                        || policy.behavior != ach_core::platoon_policy::PolicyBehavior::Teacher)
                {
                    return Err(err(
                        "event-driven refill with learned investment decisions requires a separate decision budget",
                    ));
                }
                policy.validate()?;
                let cfg = self.economy_for(side).ok_or_else(|| {
                    err(format!(
                        "side{side} investment policy requires adaptive economy"
                    ))
                })?;
                if matches!(self.schema_version, 2 | 3) {
                    self.validate_multiwave_investment_bound(cfg.interval_ticks, refill_allowance)?;
                } else if self.builder_scheduling.event_driven_refill {
                    // Periodic upper bound PLUS the declared allowance, checked.
                    super::investment_refill_budget::validate_decision_bound(
                        self.max_ticks,
                        cfg.interval_ticks,
                        refill_allowance,
                    )
                    .map_err(|error| err(error.to_string()))?;
                } else if self.max_ticks / cfg.interval_ticks.max(1) + 1 > 256 {
                    return Err(err(
                        "investment trace exceeds256 bounded decision opportunities",
                    ));
                }
            }
        }
        if let Some(economy) = &self.adaptive_economy {
            economy.validate()?;
            if !self.builder_work || !self.operations {
                return Err(err("adaptive economy requires builder work and Operations"));
            }
        }
        if let Some(sides) = &self.adaptive_economy_per_side {
            for (side, economy) in sides.iter().enumerate() {
                if let Some(economy) = economy {
                    economy
                        .validate()
                        .map_err(|error| err(format!("side{side} adaptive economy: {error}")))?;
                    if !self.builder_work || !self.operations {
                        return Err(err(format!(
                            "side{side} adaptive economy requires builder work and Operations"
                        )));
                    }
                }
            }
        }
        if self.builder_scheduling.reserve_ready_steps {
            return Err(err(
                "cash reservations are deprecated; use adaptive economy temporary builder priority",
            ));
        }
        if let Some(scoring) = &self.temporal_scoring {
            let mut clock = ach_core::opening_temporal::TemporalOpening::new(30)?;
            clock.observe(
                Tick(0),
                ResourceAmount::default(),
                ResourceAmount::default(),
                Default::default(),
            )?;
            clock.result().score(scoring)?;
        }
        let horizon_valid = match self.schema_version {
            1 => (1..=9000).contains(&self.max_ticks),
            2 | 3 => self.max_ticks == strategic_opening::MULTIWAVE_TICKS,
            _ => false,
        };
        if !horizon_valid
            || self.name.trim().is_empty()
            || !(1..=30).contains(&self.decision_interval_ticks)
            || !self.map_size.finite()
            || self.map_size.x <= 0.0
            || self.map_size.z <= 0.0
            || !self.starting_resources.valid()
            || !self.total_starting_storage.valid()
            || !self.total_starting_storage.covers(self.starting_resources)
            || !self.investment_limit.valid()
            || self.starting_resources != ResourceAmount::new(1000.0, 1000.0)
            || self.total_starting_storage != ResourceAmount::new(1000.0, 1000.0)
        {
            return Err(err(if self.schema_version == 2 {
                "schema 2 opening requires 18000 ticks, 1..30 decision interval and a qualified 1000/1000 commander start"
            } else {
                "opening requires schema1, 1..9000 ticks, 1..30 decision interval and a qualified 1000/1000 commander start"
            }));
        }
        let scheduling = &self.builder_scheduling;
        if !scheduling.is_default() && !self.builder_work {
            return Err(err("builder scheduling options require builder_work"));
        }
        let positive = |x: f64| x.is_finite() && x > 0.0;
        let floor = |x: f64| x.is_finite() && x >= 0.0;
        if scheduling.trip_budget.is_some_and(|b| {
            !positive(b.max_one_way_seconds)
                || !floor(b.min_reclaim_metal_per_second)
                || !floor(b.min_reclaim_energy_per_second)
        }) || scheduling.incremental_extractors.is_some_and(|x| {
            x.max_additional == 0
                || x.max_additional > 8
                || !positive(x.max_one_way_seconds)
                || !floor(x.min_seconds_after_completion)
        }) {
            return Err(err("invalid builder scheduling bounds"));
        }
        let inside = |p: Point2| {
            p.finite() && p.x >= 0.0 && p.z >= 0.0 && p.x < self.map_size.x && p.z < self.map_size.z
        };
        if self.operations
            && (!self.combat_simulation
                || self.scout_definitions.is_empty()
                || self.decision_interval_ticks != 1)
        {
            return Err(err(
                "opening Operations needs native combat, explicit scout definitions and per-tick team observation",
            ));
        }
        let step_deadline_limit = if matches!(self.schema_version, 2 | 3) { strategic_opening::MULTIWAVE_TICKS } else { 9000 };
        for side in 0..2 {
            let continuations = self.multiwave_continuations(side);
            if self.starts[side].definition.trim().is_empty()
                || !inside(self.starts[side].position)
                || self.plans[side].len() + continuations.len() > 64
            {
                return Err(err("invalid commander start or opening plan"));
            }
            for (index, step) in self.plans[side].iter().chain(continuations).enumerate() {
                if step.definition.trim().is_empty()
                    || !inside(step.position)
                    || step.deadline_ticks == 0
                    || step.deadline_ticks > step_deadline_limit
                {
                    return Err(err("invalid opening build step"));
                }
                if step
                    .after
                    .as_ref()
                    .is_some_and(|after| after.iter().any(|&dependency| dependency >= index))
                {
                    return Err(err("opening dependencies must refer to earlier steps"));
                }
                if step.siting.is_some() && step.kind != OpeningStepKind::Build {
                    return Err(err("site policy only applies to building construction"));
                }
                if let Some(OpeningSitePolicy::SafePower {max_displacement, wind_contract_path}) = &step.siting
                    && (!max_displacement.is_finite() || *max_displacement <= 0. || *max_displacement > 512.
                        || !matches!(step.definition.as_str(), "armsolar"|"corsolar"|"armwin"|"corwin")
                        || self.adaptive_energy.is_some() || self.economy_for(side).is_none()
                        || (matches!(step.definition.as_str(), "armwin"|"corwin") && wind_contract_path.is_none())
                        || wind_contract_path.as_ref().is_some_and(|p| p.as_os_str().is_empty()))
                    { return Err(err("SafePower needs mandatory Solar/Wind, bounded radius, original adaptive safety, explicit Wind contract, and no energy materializer")); }
                if step
                    .not_before_tick
                    .is_some_and(|gate| gate == 0 || gate >= self.max_ticks)
                {
                    return Err(err(
                        "opening not_before_tick must satisfy 1 <= tick < max_ticks",
                    ));
                }
            }
        }
        let contract = self.wind_contract_path();
        for step in self.plans.iter().flatten() {
            if let Some(OpeningSitePolicy::SafePower {wind_contract_path:Some(path),..})=&step.siting
                && Some(path.as_path()) != contract {return Err(err("all SafePower Wind contracts must be the same consumed path"));}
        }
        Ok(())
    }
    /// The single explicit source wind input, shared by preparation, retained copies and Native weather.
    pub fn wind_contract_path(&self) -> Option<&Path> {
        self.adaptive_energy.as_ref().map(|p| p.wind_contract_path.as_path()).or_else(|| {
            self.plans.iter().flatten().find_map(|s| match &s.siting {
                Some(OpeningSitePolicy::SafePower {wind_contract_path:Some(path),..})=>Some(path.as_path()),
                _=>None,
            })
        })
    }
    pub fn resolve_paths(&mut self, base: &Path) {
        if let Some(policy) = &mut self.adaptive_energy
            && policy.wind_contract_path.is_relative() {
                policy.wind_contract_path = base.join(&policy.wind_contract_path);
            }
        for step in self.plans.iter_mut().flatten() {
            if let Some(OpeningSitePolicy::SafePower {wind_contract_path:Some(path),..})=&mut step.siting
                && path.is_relative() {*path=base.join(&*path);}
        }
        for path in [&mut self.catalog_path, &mut self.map_path] {
            if path.is_relative() {
                *path = base.join(&*path);
            }
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningJobResult {
    pub job: JobId,
    pub builder: UnitId,
    pub definition: String,
    pub project: Option<ach_core::opening::ConstructionId>,
    pub frame: Option<UnitId>,
    pub state: S,
    pub progress: f64,
    pub spent: ResourceAmount,
    pub activated: bool,
    pub productive: bool,
    pub generated: ResourceAmount,
    pub completed_tick: Option<Tick>,
    pub first_income_tick: Option<Tick>,
    pub productive_ticks: u64,
    pub censored: bool,
    pub requested_position: Option<Point2>,
    pub requested_facing: Option<BuildFacing>,
    pub siting_reason: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningGeneration {
    pub unit: UnitId,
    pub definition: String,
    pub generated: ResourceAmount,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpeningCombatPolicyReport {
    pub platoon_polls: u64,
    pub squad_polls: u64,
    pub squad_dwell_violations: u64,
    pub squad_persistence_violations: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningSideResult {
    pub side: u8,
    pub initial_resources: ResourceAmount,
    pub initial_storage: ResourceAmount,
    pub economy: EconomyOutcome,
    pub generation: Vec<OpeningGeneration>,
    pub jobs: Vec<OpeningJobResult>,
    pub rejected: usize,
    pub unresolved: usize,
    pub plan_completed: bool,
    pub units: Vec<OpeningUnitResult>,
    pub objectives: Vec<OpeningObjective>,
    pub mission_closures: Vec<(PlatoonId, MissionClosure)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_history_capture: Option<CompletedHistoryCapture>,
    pub temporal: ach_core::opening_temporal::TemporalOpeningResult,
    pub temporal_score: Option<ach_core::opening_temporal::TemporalScore>,
    pub energy_opening: Option<super::EnergyOpeningDecision>,
    pub commander_travel: f64,
    pub builder_utilization: BuilderUtilization,
    pub builder_assignments: Vec<BuilderAssignment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub economic_decisions: Vec<EconomicDecisionRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub construction_duration_estimates: Vec<ConstructionDurationRecord>,
    #[serde(default, skip_serializing_if = "construction_duration::zero")]
    pub construction_duration_estimates_omitted: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resource_coupled_power_forecasts: Vec<PowerForecastRecord>,
    #[serde(default, skip_serializing_if = "construction_duration::zero")]
    pub resource_coupled_power_forecasts_omitted: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub build_priority_events: Vec<BuildPriorityEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_egress: Option<super::FactoryEgressCheck>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub construction_risk: Vec<ConstructionRiskRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub investment_decisions: Vec<ach_core::opening_investment::InvestmentDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investment_refill_budget: Option<super::RefillCounters>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investment_offer_census: Option<InvestmentOfferCensus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investment_site_witnesses: Option<InvestmentSiteWitnesses>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub construction_safety: Option<super::ConstructionSafetyCapture>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safe_power_siting: Option<SafePowerReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macro_strategy: Option<StrategicOpeningReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_supply: Option<CapabilitySupplyReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selective_commitment: Option<super::OpeningCommitmentReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_policy_report: Option<OpeningCombatPolicyReport>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EconomicDecisionRecord {
    pub tick: Tick,
    pub job: Option<JobId>,
    pub builder: Option<UnitId>,
    pub definition: String,
    pub position: Point2,
    pub decision: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuildPriorityEvent {
    pub tick: Tick,
    pub change: ach_core::build_priority::BuildPriorityChange,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BuilderUtilization {
    pub productive_builder_seconds: f64,
    pub travel_builder_seconds: f64,
    pub unassigned_builder_seconds: f64,
    pub assigned_nonproductive_builder_seconds: f64,
    pub productive_build_power_seconds: f64,
    pub available_build_power_seconds: f64,
    pub health_repaired: f64,
    pub metal_reclaimed: f64,
    pub energy_reclaimed: f64,
    /// Actual construction work on frames built by builders, in build-power
    /// seconds: progress gained x target build time, so it already reflects how
    /// much of each tick's request was funded and counts assistants once. It is
    /// not the nominal-power clock above, and excludes factory production,
    /// repair and reclaim. Present only when diagnostics are recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realized_build_power_seconds: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BuilderAssignment {
    pub tick: Tick,
    pub builder: UnitId,
    pub work: Option<BuilderWorkKind>,
    pub destination: Option<Point2>,
    pub reason: String,
    /// Why no work was found; absent for assignments and for frozen results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idle: Option<super::IdleReason>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningUnitResult {
    pub unit: UnitId,
    pub definition: String,
    pub role: UnitRole,
    pub position: Point2,
    pub health: f32,
    pub max_health: f32,
    pub active: bool,
    pub source_cost: ResourceAmount,
    pub owner: Option<ControllerId>,
    pub epoch: Option<u64>,
    pub platoon: Option<PlatoonId>,
    pub shots_fired: Option<u64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningObjective {
    pub platoon: PlatoonId,
    pub mission: MissionOrder,
    pub actor_status: MissionStatus,
    pub actor_reason: Option<TerminalReason>,
    pub physical_success: Option<bool>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningEvidence {
    pub side: u8,
    pub event: ConstructionEvent,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningResult {
    pub schema_version: u32,
    pub name: String,
    pub seed: u64,
    pub ticks: u64,
    pub sides: Vec<OpeningSideResult>,
    pub events: Vec<OpeningEvidence>,
    pub issued_actions: usize,
    pub rejected_actions: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay: Option<OpeningReplay>,
    pub samples: Vec<OpeningSample>,
    pub decisions: Vec<DecisionRecord>,
    pub referee: OpeningReferee,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub construction_trace: Option<OpeningConstructionTrace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_trace: Option<ReleaseTraceReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy_diagnostic: Option<serde_json::Value>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpeningReferee {
    pub damage_events: u64,
    pub damage_received: [f64; 2],
    pub destroyed_units: Vec<UnitId>,
    pub destructions: Vec<super::OpeningDestruction>,
    pub casualties: Vec<OpeningCasualty>,
    pub unattributed_casualties: Vec<super::OpeningDestruction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub neutral_destructions: Vec<super::OpeningDestruction>,
    pub native_combat_enabled: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningCasualty {
    pub tick: Tick,
    pub unit: UnitId,
    pub side: u8,
    pub definition: String,
    pub role: UnitRole,
    pub source_cost: ResourceAmount,
    pub was_active: bool,
    pub pre_step_platoon: Option<PlatoonId>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningSample {
    pub tick: u64,
    pub sides: Vec<OpeningSideSample>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningSideSample {
    pub side: u8,
    pub economy: EconomyOutcome,
    pub income: ResourceAmount,
    pub capacity: ResourceAmount,
    pub jobs: Vec<OpeningJobResult>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningReplay {
    pub sample_stride: u64,
    pub frames: Vec<crate::replay::ReplayFrame>,
    pub battlefield: crate::replay::ReplayBattlefield,
}

struct OpeningHost {
    side: u8,
    plans: Vec<OpeningBuildStep>,
    submitted: BTreeSet<usize>,
    snapshot: Option<ActorSnapshot>,
    bridge: OpeningBridge,
    pending: PendingActions,
    team: TeamRuntime,
    ledger: BudgetLedger,
    limit: Tick,
    ledger_limit: ResourceAmount,
    canceled: BTreeSet<JobId>,
    epochs: BTreeMap<JobId, u64>,
    reservations: BTreeMap<JobId, ReservationId>,
    definitions: BTreeMap<UnitId, String>,
    error: Option<AdapterError>,
    feedback: AdapterFeedback,
    retain_decisions: bool,
    decisions: Vec<DecisionRecord>,
    release_trace: Option<ReleaseTrace>,
    income: ResourceAmount,
    upkeep: ResourceAmount,
    physical_tick: u64,
    capabilities: Arc<BTreeMap<String, ach_core::opening::ConstructionCapability>>,
    operations: Option<OpeningOperations>,
    combat_policy_report: Option<OpeningCombatPolicyReport>,
    trace: super::OpeningTraceState,
    siting: Arc<super::DefenseSiting>,
    enemy_prior: Point2,
    sites: BTreeMap<JobId, (Point2, BuildFacing, Option<String>)>,
    builder_work: bool,
    utility: BTreeMap<UnitId, (super::BuilderWorkChoice, Tick)>,
    reclaim: Vec<super::ReclaimOpportunity>,
    capacity: ResourceAmount,
    utilization: BuilderUtilization,
    assignments: Vec<BuilderAssignment>,
    previous_positions: BTreeMap<UnitId, Point2>,
    previous_health: BTreeMap<UnitId, f64>,
    previous_reclaim: BTreeMap<UnitId, f64>,
    initial_plan_len: usize,
    previous_progress: BTreeMap<JobId, f64>,
    scheduling: super::BuilderScheduling,
    refill_wake: refill_wake::RefillWake,
    /// ACH-1306: finite extra-pass allowance; unmetered (exact old behavior) unless
    /// this side has an investment policy AND a declared allowance.
    refill_budget: super::investment_refill_budget::RefillBudget,
    /// Current, freshly assessed construction approaches without a bridge lease.
    primary_approaches: BTreeSet<UnitId>,
    /// Public metal-node indexes already tried, so a lost or rejected
    /// extractor is never retried at the same site.
    incremental_tried: BTreeSet<usize>,
    incremental_steps: BTreeMap<usize, usize>,
    last_idle: BTreeMap<UnitId, super::IdleReason>,
    realized_work: f64,
    economic: Option<super::AdaptiveEconomyConfig>,
    multiwave_economic_quota: bool,
    wave2_investment_limits: Option<Wave2InvestmentLimits>,
    home: Point2,
    economic_steps: BTreeMap<usize, super::EconomicConstructionOffer>,
    retired_offers: BTreeSet<usize>,
    economic_decisions: Vec<EconomicDecisionRecord>,
    construction_duration_estimates: Vec<ConstructionDurationRecord>,
    construction_duration_estimates_omitted: u64,
    current_own_power_consumers: Option<resource_coupled_power::CurrentOwnPowerConsumers>,
    resource_coupled_power_forecasts: Vec<PowerForecastRecord>,
    resource_coupled_power_forecasts_omitted: u64,
    duration_rates_known: bool,
    security_requests: BTreeMap<JobId, super::ProtectedSiteRequest>,
    lost_sites: BTreeMap<JobId, super::LostConstructionSite>,
    last_site_status: BTreeMap<usize, super::ConstructionSiteStatus>,
    last_egress_block: BTreeMap<usize, String>,
    lifetime_deferrals: BTreeSet<JobId>,
    priority: ach_core::build_priority::TemporaryBuildPriority,
    priority_events: Vec<BuildPriorityEvent>,
    current_projects: BTreeMap<UnitId, ach_core::opening::ConstructionId>,
    priority_seen: BTreeMap<UnitId, ach_core::opening::ConstructionId>,
    urgent_jobs: BTreeMap<JobId, u8>,
    expected_wind: f32,
    wind_allowed: bool,
    current_working: BTreeSet<UnitId>,
    retreating: BTreeSet<UnitId>,
    clearing_exits: BTreeSet<UnitId>,
    risk: risk_runner::RiskRuntime,
    expansion: expansion_runner::ExpansionRuntime,
    investment: investment_runner::InvestmentRuntime,
    construction_safety: Option<super::ConstructionSafetyCapture>,
    bounded_builder_escape: Option<super::bounded_builder_escape::Runtime>,
    safe_power_siting: Option<mandatory_power_siting::Runtime>,
    macro_planner: Option<strategic_runner::OpeningStrategicRuntime>,
    whole_job: whole_job_runner::WholeJobRuntime,
    capability_supply: Option<capability_runner::CapabilitySupplyRuntime>,
    delivery_feedback: operations_feedback_host::DeliveryFeedbackHost,
    delivery_native_effects: Vec<super::capability_delivery_facts::DeliveryNativeEffect>,
    delivery_native_truncated: bool,
}
impl OpeningHost {
    fn job_results(&self) -> Vec<OpeningJobResult> {
        let generation = self.bridge.generation();
        self.bridge
            .jobs()
            .map(|j| OpeningJobResult {
                job: j.job(),
                builder: j.builder(),
                definition: j.definition().into(),
                project: j.project(),
                frame: j.frame(),
                state: j.state(),
                progress: j.progress(),
                spent: j.spent(),
                activated: j.activated(),
                productive: j.productive(),
                generated: j
                    .frame()
                    .and_then(|id| generation.get(&id).copied())
                    .unwrap_or_default(),
                completed_tick: j.completed_tick(),
                first_income_tick: j.first_income_tick(),
                productive_ticks: j.productive_ticks(),
                censored: self.physical_tick >= self.limit.0
                    && !matches!(
                        j.state(),
                        S::Completed | S::Canceled | S::Lost | S::Rejected | S::Unresolved
                    ),
                requested_position: self.sites.get(&j.job()).map(|v| v.0),
                requested_facing: self.sites.get(&j.job()).map(|v| v.1),
                siting_reason: self.sites.get(&j.job()).and_then(|v| v.2.clone()),
            })
            .collect()
    }
    // Pure host-unit fixtures intentionally supply their own already arranged
    // plans/catalogs. Production entry points always use from_prepared below.
    #[cfg(test)]
    fn new(
        side: u8,
        config: &OpeningConfig,
        capabilities: Arc<BTreeMap<String, ach_core::opening::ConstructionCapability>>,
        siting: Arc<super::DefenseSiting>,
    ) -> Result<Self, AdapterError> {
        let bootstrap_jobs = config.plans[side as usize].clone();
        let mut host_jobs = bootstrap_jobs.clone();
        super::preparation::augment(config, side as usize, &mut host_jobs, &siting.catalog);
        let prepared = super::PreparedOpeningSide {
            side,
            required_initial_jobs: bootstrap_jobs.len(),
            declared_jobs: bootstrap_jobs.clone(),
            bootstrap_jobs,
            host_jobs,
            energy: None,
            stages: vec![],
        };
        let wind = if let Some(path) = config.wind_contract_path() {
            super::wind_expectation(
                path,
                siting.map.wind_min,
                siting.map.wind_max,
            )?
        } else {
            (siting.map.average_wind() >= 5., siting.map.average_wind())
        };
        Self::from_prepared(side, config, capabilities, siting, &prepared, wind)
    }
    fn from_prepared(
        side: u8,
        config: &OpeningConfig,
        capabilities: Arc<BTreeMap<String, ach_core::opening::ConstructionCapability>>,
        siting: Arc<super::DefenseSiting>,
        prepared: &super::PreparedOpeningSide,
        (wind_allowed, expected_wind): (bool, f32),
    ) -> Result<Self, AdapterError> {
        let economy = config.economy_for(side as usize);
        let mut ledger = BudgetLedger::default();
        ledger.grant(Authorization {
            id: AuthorizationId(1),
            limit: config.investment_limit,
            expires: Tick(config.max_ticks + 1),
        })?;
        let team = TeamRuntime::new_opening(TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: Region {
                center: config.starts[side as usize].position,
                radius: 400.0,
            },
            allocation: if economy.is_some() {
                AllocationPolicy::Fixed
            } else {
                AllocationPolicy::ReserveByShortfall
            },
            operations_interval: 30,
            budget: ResourceAmount::default(),
        })?;
        let multiwave = matches!(config.schema_version, 2 | 3);
        let mut operations = if config.operations {
            Some(
                OpeningOperations::new(
                    OpeningOperationsConfig {
                        authority: Region {
                            center: Point2::new(config.map_size.x / 2.0, config.map_size.z / 2.0),
                            radius: config.map_size.x.hypot(config.map_size.z),
                        },
                        enemy_survey: Region {
                            center: config.starts[1 - side as usize].position,
                            radius: 700.0,
                        },
                        deadline: Tick(config.max_ticks),
                        scout_definitions: config.scout_definitions.clone(),
                        defend_value: 70.0,
                        raid_value: 400.0,
                        seed: config.seed + u64::from(side),
                    },
                    capabilities.clone(),
                )?
                .with_ingress_witness_capture(config.capture_release_trace)
                .with_combat_egress_recovery(multiwave),
            )
        } else {
            None
        };
        let plans = prepared.host_jobs.clone();
        let side_index = usize::from(side);
        if let Some(policies) = config.combat_policies_per_side.as_ref().and_then(|models| models[side as usize].as_ref())
            && let Some(operations) = &mut operations
        {
            operations.set_combat_policies(policies.clone());
        }
        if let Some(operations) = &mut operations {
            let configured = config.operations_policy_per_side.as_ref()
                .and_then(|models| models[side_index].as_ref());
            let capture_polls = multiwave && config.macro_for(side_index).is_some_and(|c| c.feasible_supply);
            if let Some(model) = configured {
                operations.set_learned_policy(model.clone())?;
            } else if capture_polls {
                operations.set_learned_policy(operations_policy::identity_model()?)?;
            }
            if capture_polls {
                operations.configure_multiwave_probe(
                    config.multiwave_probe_for(side_index, MultiwaveLayer::Operations),
                )?;
            }
        }
        if config.macro_for(side as usize).is_some()
            && let Some(operations) = &mut operations
        {
            operations.enable_strategic_planning();
        }
        let capability_supply = if config
            .macro_for(side as usize)
            .is_some_and(|c| c.feasible_supply)
        {
            let bytes = serde_json::to_vec(siting.catalog.definitions()).map_err(err)?;
            let hash = minibar::learn::content_hash::sha256(&bytes);
            let revision = u64::from_str_radix(&hash[..16], 16).map_err(err)?;
            let products = super::source_capability_products(&siting.catalog);
            if let Some(operations) = &mut operations {
                operations.configure_supply_readiness(&products);
                if config
                    .macro_for(side as usize)
                    .is_some_and(|c| c.selective_commitment)
                {
                    operations
                        .configure_selective_commitment(siting.map.clone(), siting.catalog.clone());
                }
            }
            Some(
                capability_runner::CapabilitySupplyRuntime::new(products, revision)
                    .with_observed_delivery(config.observed_capability_delivery)
                    .with_multiwave_delivery(multiwave)
                    .with_factory_ready_poll(multiwave && config.multiwave.as_ref()
                        .is_some_and(|options| options.factory_ready_operations_poll))
                    .with_surplus_reuse(config.reuse_surplus_reserve)
                    .with_surplus_operations_poll(config.poll_operations_on_surplus)
                    .with_capture_limit(config.capture_capability_supply_records)?,
            )
        } else {
            None
        };
        let mut macro_planner = config.macro_for(side_index).cloned()
            .map(strategic_runner::OpeningStrategicRuntime::new).transpose()?;
        if config.schema_version == 3 && side == 1 && let Some(planner) = &mut macro_planner {
            planner.reactive_opponent = config.multiwave.as_ref()
                .and_then(|options| options.reactive_opponent)
                .map(|style| (style, config.seed));
        }
        if config.multiwave.as_ref().is_some_and(|config| config.strategy_demand_only)
            && let Some(planner) = &mut macro_planner
            && planner.config.feasible_supply
        {
            planner.controller.enable_multiwave_demand_only(config.multiwave_probes(side_index, MultiwaveLayer::Strategy))?;
        }
        if let Some((tick, action)) = config.multiwave_probes(side_index, MultiwaveLayer::StrategyFull)
            && let Some(planner) = &mut macro_planner
        {
            planner.controller.enable_full_posture_probe(tick, action)?;
        }
        if let Some((tick, action)) = config.multiwave_probes(side_index, MultiwaveLayer::StrategyRaidDemand)
            && let Some(planner) = &mut macro_planner
        {
            planner.controller.enable_raid_demand_probe(tick, action)?;
        }
        let initial_plan_len = prepared.required_initial_jobs;
        Ok(Self {
            side,
            plans,
            submitted: Default::default(),
            snapshot: None,
            bridge: OpeningBridge::new(side)?,
            pending: Default::default(),
            team,
            ledger,
            limit: Tick(config.max_ticks),
            ledger_limit: config.investment_limit,
            canceled: Default::default(),
            epochs: Default::default(),
            reservations: Default::default(),
            definitions: Default::default(),
            error: None,
            feedback: Default::default(),
            retain_decisions: config.capture_replay,
            decisions: vec![],
            release_trace: if config.capture_release_trace {
                ReleaseTrace::new(ReleaseTraceSettings::default()).ok()
            } else {
                None
            },
            income: ResourceAmount::default(),
            upkeep: ResourceAmount::default(),
            physical_tick: 0,
            capabilities,
            operations,
            combat_policy_report: config.combat_policies_per_side.as_ref()
                .and_then(|policies| policies[side as usize].as_ref()).map(|_| Default::default()),
            trace: Default::default(),
            siting: siting.clone(),
            enemy_prior: config.starts[1 - side as usize].position,
            sites: Default::default(),
            builder_work: config.builder_work,
            utility: Default::default(),
            reclaim: vec![],
            capacity: config.total_starting_storage,
            utilization: Default::default(),
            assignments: vec![],
            previous_positions: Default::default(),
            previous_health: Default::default(),
            previous_reclaim: Default::default(),
            initial_plan_len,
            previous_progress: Default::default(),
            scheduling: config.builder_scheduling.clone(),
            refill_wake: Default::default(),
            refill_budget: super::investment_refill_budget::RefillBudget::new(
                config
                    .investment_for(side as usize)
                    .and(config.builder_scheduling.investment_refill_allowance),
            )
            .map_err(err)?,
            primary_approaches: Default::default(),
            incremental_tried: Default::default(),
            incremental_steps: Default::default(),
            last_idle: Default::default(),
            realized_work: 0.0,
            economic: economy.cloned(),
            multiwave_economic_quota: multiwave,
            wave2_investment_limits: config.wave2_investment_limits_for(side_index),
            home: config.starts[side as usize].position,
            economic_steps: Default::default(),
            retired_offers: Default::default(),
            economic_decisions: vec![],
            construction_duration_estimates: vec![],
            construction_duration_estimates_omitted: 0,
            current_own_power_consumers: None,
            resource_coupled_power_forecasts: vec![],
            resource_coupled_power_forecasts_omitted: 0,
            duration_rates_known: false,
            security_requests: Default::default(),
            lost_sites: Default::default(),
            last_site_status: Default::default(),
            last_egress_block: Default::default(),
            lifetime_deferrals: Default::default(),
            priority: Default::default(),
            priority_events: vec![],
            current_projects: Default::default(),
            priority_seen: Default::default(),
            urgent_jobs: Default::default(),
            expected_wind,
            wind_allowed,
            current_working: Default::default(),
            retreating: Default::default(),
            clearing_exits: Default::default(),
            risk: risk_runner::RiskRuntime::new(
                economy.is_some_and(|c| c.risk_priced_continuation),
                &siting,
            )
            .with_commander(&config.starts[side as usize].definition),
            expansion: expansion_runner::ExpansionRuntime::new(
                economy.is_some_and(|c| c.observed_expansion_sites),
                &siting.map,
            )?,
            investment: investment_runner::InvestmentRuntime::new(
                config.investment_for(side as usize).cloned(),
                side,
                &config.starts[side as usize].definition,
            )?
            .with_census(config.capture_investment_offer_census)
            .with_site_witnesses(config.capture_investment_site_witnesses)
            .with_multiwave(multiwave, config.multiwave_probes(side_index, MultiwaveLayer::Quartermaster)),
            construction_safety: config.capture_construction_safety.then(super::ConstructionSafetyCapture::default),
            bounded_builder_escape: config.bounded_builder_escape.then(super::bounded_builder_escape::Runtime::default),
            safe_power_siting: prepared.bootstrap_jobs.iter().any(|p| matches!(&p.siting,Some(OpeningSitePolicy::SafePower{..}))).then(mandatory_power_siting::Runtime::default),
            capability_supply,
            delivery_feedback: operations_feedback_host::DeliveryFeedbackHost::default()
                .with_schema3_committed_continuity(config.schema_version == 3),
            delivery_native_effects: Vec::new(),
            delivery_native_truncated: false,
            whole_job: Default::default(),
            macro_planner,
        })
    }
    fn update_inner(&mut self, emitter: &mut ActionEmitter) -> Result<(), AdapterError> {
        self.primary_approaches.clear();
        let s = self
            .snapshot
            .as_ref()
            .ok_or_else(|| err("missing legal opening snapshot"))?
            .clone();
        Wave2InvestmentLimits::apply_when_due(
            &mut self.wave2_investment_limits,
            &mut self.economic,
            s.tick,
        );
        for u in &s.units {
            self.definitions.insert(u.id, u.definition.clone());
        }
        let feedback = std::mem::take(&mut self.feedback);
        self.observe_capability_feedback(&s, &feedback);
        let (release_lanes, release_lane_error) = match self
            .siting
            .factory_egress_layout(&s, &[])
            .and_then(|check| {
                super::opening_factory_release_lanes(
                    &s,
                    &check,
                    &self.siting.catalog,
                    &self.siting.map,
                )
                .map_err(err)
            }) {
            Ok(lanes) => (lanes, None),
            Err(error) => (
                ach_core::factory_release_lanes::FactoryReleaseLanes {
                    tick: s.tick,
                    ..Default::default()
                },
                Some(error.to_string()),
            ),
        };
        self.team
            .set_opening_factory_release_lanes(release_lanes)
            .map_err(err)?;
        let mut step = if let Some(operations) = &mut self.operations {
            operations.step_team(&mut self.team, &s, &feedback)?
        } else {
            self.team.step(&s, &feedback)?
        };
        if let Some(report) = &mut self.combat_policy_report {
            for event in step.decision.platoons.iter().flat_map(|p| &p.decision.events) {
                if event.event == "platoon_policy" {
                    report.platoon_polls += 1;
                } else if event.event == "squad_policy" {
                    let trace: ach_core::squad_policy::SquadExecutionTrace = serde_json::from_str(&event.detail).map_err(err)?;
                    report.squad_polls += u64::from(trace.decision.is_some());
                    report.squad_dwell_violations += u64::from(trace.dwell_violation);
                    report.squad_persistence_violations += u64::from(trace.persistence_violation);
                }
            }
        }
        self.observe_purchased_delivery(&s, &feedback, &step.decision, &step.commands)?;
        self.wake_operations_for_factory_ready(&s);
        if let Some(detail) = release_lane_error {
            step.decision.operations.push(DecisionEvent {
                tier: Tier::Operations,
                event: "factory_release_lane_facts_unavailable".into(),
                mission: None,
                unit: None,
                detail,
            });
        }
        self.refresh_operations_policy_supply(&s);
        if let Some(operations) = &mut self.operations {
            step.decision
                .operations
                .extend(operations.update(&mut self.team, &s)?);
        }
        step.decision
            .operations
            .extend(self.update_site_security(&s)?);
        step.decision.operations.extend(self.refresh_strategic(&s)?);
        self.capture_operations_source(&s, &step.decision.operations);
        let mut issued = vec![];
        for p in step.commands {
            if let Err(error) = self
                .team
                .roster()
                .authorize(&p)
                .map_err(err)
                .and_then(|_| self.pending.emit(&p, &s, emitter))
            {
                self.pending.reject(p.id, error.to_string());
            } else {
                issued.push(p);
            }
        }
        self.monitor_construction_safety(&s, emitter, &mut issued)?;
        self.clear_idle_factory_exits(&s, emitter, &mut issued)?;
        let overdue: Vec<_> = self
            .bridge
            .jobs()
            .filter(|j| {
                s.tick >= j.deadline()
                    // Full work can precede native factory release. Its
                    // construction project is already terminal and cannot be
                    // canceled. Keep the unresolved deadline evidence and wait
                    // for actual release/loss without issuing a stale command.
                    && j.progress() < 1.0
                    && !matches!(
                        j.state(),
                        S::Completed | S::Canceled | S::Lost | S::Rejected
                    )
                    && !self.canceled.contains(&j.job())
            })
            .filter_map(|j| j.project().map(|project| (j.job(), j.builder(), project)))
            .collect();
        for (job, builder, project) in overdue {
            let epoch = self.epochs[&job];
            self.team.register_opening_project(project, job, epoch)?;
            let p = self.team.quartermaster_proposal(
                CoreCommand::CancelConstruction {
                    builder,
                    project,
                    job,
                },
                epoch,
                self.limit,
            )?;
            self.pending.emit(&p, &s, emitter)?;
            self.canceled.insert(job);
            self.risk.approved.remove(&job);
            issued.push(p);
        }
        let wake = self.scheduling.event_driven_refill
            && self
                .refill_wake
                .observe(&s, &self.bridge, &self.retreating, &self.clearing_exits);
        // ACH-1306: decide (and charge) the wake's economic timing exactly once,
        // before the whole-job frame or any economic preparation/selection. The
        // frame and the selection below both consume this one value. Unmetered
        // (no declared allowance) it equals `wake`, i.e. the previous behavior.
        let periodic_due = self
            .economic
            .as_ref()
            .is_some_and(|cfg| s.tick.0.is_multiple_of(cfg.interval_ticks));
        let refill = self.refill_budget.admit(s.tick.0, wake, periodic_due).refill();
        self.begin_whole_job_frame_with_refill(&s, refill)?;
        if self.economic.is_some() {
            self.append_economic_work(&s, refill)?;
        } else {
            self.append_incremental_extractor(&s, wake)?;
        }
        // Dynamic construction competes by streamed demand and temporary priority.
        let mut order = (0..self.plans.len()).collect::<Vec<_>>();
        order.sort_by_key(|i| (!self.economic_steps.contains_key(i), *i));
        let mut queue = std::collections::VecDeque::from(order);
        let mut supply_polled = false;
        loop {
            let index = match queue.pop_front() {
                Some(index) => index,
                None if !supply_polled => {
                    supply_polled = true;
                    if self.try_dispatch_independent_factory_pair(&s,emitter,&mut issued)? {continue;}
                    queue.extend(self.append_capability_work(&s)?);
                    continue;
                }
                None => break,
            };
            if self.submitted.contains(&index) {
                continue;
            }
            if !self.plans[index].released_at(s.tick) {
                continue;
            }
            let mut step = self.plans[index].clone();
            let dependencies = step
                .after
                .clone()
                .unwrap_or_else(|| if index == 0 { vec![] } else { vec![index - 1] });
            if !dependencies.iter().all(|&i| {
                self.bridge
                    .job(JobId(1 + i as u64 + u64::from(self.side) * 1_000_000))
                    .is_some_and(|j| {
                        ach_core::opening_policy::predecessor_resolved(
                            j,
                            step.require_previous_productive,
                        )
                    })
            }) {
                continue;
            }
            let role = if step.kind == OpeningStepKind::Build {
                UnitRole::Builder
            } else {
                UnitRole::Factory
            };
            let builder = s
                .units
                .iter()
                .filter(|u| {
                    u.active
                        && self.capability_bound_producer(index, u.id)
                        && u.role == role
                        && self
                            .economic_steps
                            .get(&index)
                            .is_none_or(|offer| u.id == offer.builder)
                        && step
                            .producer_definition
                            .as_ref()
                            .is_none_or(|name| u.definition == *name)
                        && !self.bridge.builder_busy(u.id)
                        && !self.retreating.contains(&u.id)
                        && !self.clearing_exits.contains(&u.id)
                })
                .filter(|u| {
                    s.profiles
                        .get(&u.definition)
                        .is_some_and(|p| p.build_options.contains(&step.definition))
                })
                .min_by_key(|u| u.id)
                .map(|u| u.id);
            let Some(builder) = builder else {
                continue;
            };
            let is_safe_power=matches!(&step.siting,Some(OpeningSitePolicy::SafePower{..}));
            let mut already_admitted=false;
            let siting_reason = if is_safe_power {
                // Source-cost authorization precedes any new nomination work.
                let cost=s.profiles.get(&step.definition).ok_or_else(||err("missing public admission cost"))?.cost;
                if !self.ledger_limit.covers(self.ledger.used(AuthorizationId(1)).plus(cost)) {continue;}
                let Some((position,admitted))=self.choose_safe_power(&s,index,builder,&step,emitter,&mut issued)? else {continue;};
                step.position=position;
                already_admitted=admitted;
                if !admitted {continue;}
                Some("explicit bounded safe_power nomination; current original admission".into())
            } else if let Some(policy) = step.siting.clone() {
                if !s.tick.0.is_multiple_of(30) {
                    continue;
                }
                let candidates = match policy {
                    OpeningSitePolicy::Coverage => {
                        self.siting
                            .candidates(&s, builder, &step.definition, self.enemy_prior)?
                    }
                    OpeningSitePolicy::SafePower {..} => unreachable!("handled by original-admission goal branch"),
                    OpeningSitePolicy::Approach => self.siting.candidates_near(
                        &s,
                        builder,
                        &step.definition,
                        self.enemy_prior,
                        step.position,
                    )?,
                };
                let reservations = self.reservations_for(Some(index));
                let mut admissible = Vec::with_capacity(candidates.len());
                for candidate in candidates {
                    let proposal = super::ProposedFootprint {
                        definition: step.definition.clone(),
                        position: candidate.position,
                        facing: candidate.facing,
                    };
                    if self
                        .siting
                        .factory_egress_check(&s, &proposal, &reservations)?
                        .allowed
                    {
                        admissible.push(candidate);
                    }
                }
                let candidates = admissible;
                let candidate = match policy {
                    OpeningSitePolicy::SafePower {..} => unreachable!("handled by original-admission goal branch"),
                    OpeningSitePolicy::Coverage => candidates.first(),
                    OpeningSitePolicy::Approach => candidates.iter().min_by(|a, b| {
                        a.position
                            .distance(step.position)
                            .total_cmp(&b.position.distance(step.position))
                    }),
                };
                let Some(candidate) = candidate else {
                    continue;
                };
                step.position = candidate.position;
                step.facing = candidate.facing;
                Some(candidate.reason.clone())
            } else {
                None
            };
            let admission_cost = s
                .profiles
                .get(&step.definition)
                .ok_or_else(|| err("missing public admission cost"))?
                .cost;
            if !self
                .ledger_limit
                .covers(self.ledger.used(AuthorizationId(1)).plus(admission_cost))
            {
                let job = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
                if self.lifetime_deferrals.insert(job) {
                    self.economic_decisions.push(EconomicDecisionRecord {
                        tick: s.tick,
                        job: Some(job),
                        builder: Some(builder),
                        definition: step.definition.clone(),
                        position: step.position,
                        decision:
                            "deferred: remaining lifetime authorization does not cover source cost"
                                .into(),
                    });
                }
                continue;
            }
            if !is_safe_power && !self.strategic_job_allowed(&s, index, &step)? {
                continue;
            }
            if step.kind == OpeningStepKind::Build
                && !already_admitted
                && !self.admit_construction(&s, index, builder, &step, emitter, &mut issued)?
            {
                continue;
            }
            let profile = s
                .profiles
                .get(&step.definition)
                .ok_or_else(|| err("missing public build definition"))?;
            let power = s
                .profiles
                .get(&s.own(builder).expect("known producer").definition)
                .map_or(0.0, |p| p.build_power);
            if power <= 0.0 || profile.build_time <= 0.0 {
                return Err(err("opening producer or product has unknown build work"));
            }
            let cash = self.factory_dispatch_cash(&s,&self.bridge);
            let committed = cash.committed_per_second;
            let additional = ach_core::opening_policy::bounded_demand(
                profile.cost,
                profile.build_time / power,
                8.0,
            )?;
            if !cash.can_start(additional, 8.0)? {
                // A zero-energy generator can relieve a shortage but still needs
                // metal funding. Native resource allocation remains authoritative.
                let essential = step.kind == OpeningStepKind::Build && profile.cost.energy == 0.0;
                let metal_ok = s.resources.metal
                    + (self.income.metal - self.upkeep.metal - committed.metal - additional.metal)
                        * 8.0
                    >= -1e-7;
                let critical = self.economic.as_ref().is_some_and(|c| c.temporary_priority)
                    && step.kind == OpeningStepKind::Build
                    && matches!(
                        step.definition.as_str(),
                        "armmex" | "armwin" | "armsolar" | "armllt"
                    )
                    && (profile.cost.metal == 0.
                        || s.resources.metal > 0.
                        || self.income.metal > self.upkeep.metal)
                    && (profile.cost.energy == 0.
                        || s.resources.energy > 0.
                        || self.income.energy > self.upkeep.energy);
                if (!essential || !metal_ok) && !critical {
                    continue;
                }
            }
            let job = JobId(1 + index as u64 + u64::from(self.side) * 1_000_000);
            let reservation = ReservationId(job.0);
            if !self.strategic_job_allowed(&s, index, &step)? {
                continue;
            }
            if !self.capability_job_allowed(&s, index, builder)? {
                continue;
            }
            if self.whole_job_selected_transfer(&s, index) {
                self.dispatch_whole_job(
                    &s,
                    index,
                    builder,
                    &step,
                    siting_reason,
                    emitter,
                    &mut issued,
                )?;
                continue;
            }
            self.ledger.reserve(
                ReservationRequest {
                    id: reservation,
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: profile.cost,
                },
                s.tick,
            )?;
            self.ledger.commit(reservation, s.tick)?;
            let epoch = self
                .team
                .roster()
                .token(builder)
                .expect("own producer enrolled")
                .epoch;
            let command = if step.kind == OpeningStepKind::Build {
                CoreCommand::Build {
                    builder,
                    definition: step.definition.clone(),
                    position: step.position,
                    facing: step.facing,
                    job,
                }
            } else {
                CoreCommand::QueueProduction {
                    factory: builder,
                    definition: step.definition.clone(),
                    job,
                }
            };
            if self.utility.remove(&builder).is_some() {
                let cancel = self.team.quartermaster_proposal(
                    CoreCommand::CancelOrders { unit: builder },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&cancel, &s, emitter)?;
                issued.push(cancel);
                self.assignments.push(BuilderAssignment {
                    tick: s.tick,
                    builder,
                    work: None,
                    destination: None,
                    reason: "primary construction preempts utility work".into(),
                    idle: None,
                });
            }
            if let Err(error) = self.capability_before_emit(&s, index, builder, job) {
                self.retire_capability_unsubmitted(&s)?;
                return Err(error);
            }
            let valid_until = self
                .capability_job_deadline(index)
                .map_or(self.limit, |d| d.min(self.limit));
            let p = match self
                .team
                .quartermaster_proposal(command, epoch, valid_until)
            {
                Ok(proposal) => proposal,
                Err(error) => {
                    self.retire_capability_unsubmitted(&s)?;
                    return Err(error.into());
                }
            };
            if let Err(error) = self.pending.emit(&p, &s, emitter) {
                self.retire_capability_unsubmitted(&s)?;
                return Err(error);
            }
            self.record_capability_emitted(&s, index, &p);
            self.record_strategic_dispatch(&s, index, job)?;
            let sequence = self
                .pending
                .sequence_for_proposal(p.id)
                .ok_or_else(|| err("missing emitted build sequence"))?;
            let submission = ConstructionSubmission {
                job,
                builder,
                definition: step.definition,
                deadline: self
                    .capability_job_deadline(index)
                    .map_or(Tick(s.tick.0 + step.deadline_ticks), |d| {
                        d.min(Tick(s.tick.0 + step.deadline_ticks))
                    }),
                proposal: p.id,
                sequence,
                tick: s.tick,
            };
            if step.kind == OpeningStepKind::Build {
                self.sites
                    .insert(job, (step.position, step.facing, siting_reason));
            }
            if step.kind == OpeningStepKind::Build {
                self.bridge.register(submission)?;
            } else {
                self.bridge.register_production(submission)?;
            }
            self.epochs.insert(job, epoch);
            self.reservations.insert(job, reservation);
            self.submitted.insert(index);
            self.record_capability_dispatch(&s, index, job);
            if self.economic.as_ref().is_some_and(|c| c.temporary_priority)
                && step.kind == OpeningStepKind::Build
            {
                let urgency = self.economic_steps.get(&index).map_or_else(
                    || {
                        if matches!(self.plans[index].definition.as_str(), "armmex" | "armllt") {
                            2
                        } else {
                            0
                        }
                    },
                    |offer| offer.urgency,
                );
                if urgency > 0 {
                    self.urgent_jobs.insert(job, urgency);
                }
            }
            issued.push(p);
        }
        self.retire_capability_unsubmitted(&s)?;
        self.finish_whole_job_frame(&s);
        if self.builder_work && (wake || s.tick.0.is_multiple_of(15)) {
            self.assign_builder_work(&s, emitter, &mut issued)?;
        }
        self.update_build_priorities(&s, emitter, &mut issued)?;
        let trace_wants_decision = self
            .release_trace
            .as_ref()
            .is_some_and(ReleaseTrace::wants_decisions);
        if self.retain_decisions || trace_wants_decision {
            let record = crate::team_host::MiniBarTeamStrategy::record_with_ownership(
                step.decision,
                issued,
                feedback,
                self.team.roster().records(),
            );
            if trace_wants_decision
                && let Some(trace) = self.release_trace.as_mut()
                && let Ok(value) = serde_json::to_value(&record)
            {
                let cadences = self
                    .operations
                    .as_ref()
                    .map(|operations| {
                        operations
                            .specs()
                            .map(|spec| (spec.id.0, spec.settings.cadences.execution))
                            .collect()
                    })
                    .unwrap_or_default();
                trace.decision_json_with_cadences(&value, &cadences);
            }
            // Retention behavior is unchanged: the retention state is only touched when replay retains decisions.
            if self.retain_decisions && self.trace.retain(&record) {
                self.decisions.push(record);
            }
        }
        Ok(())
    }
    /// Opt-in: offer one extractor at an actual public resource site as an
    /// ordinary plan step. It then passes the same cash gate, lifetime ledger and
    /// bridge as every other step. An offer the gate does not take is expired at
    /// the next call and its site stays eligible; a submitted one is never retried.
    fn append_incremental_extractor(
        &mut self,
        s: &ActorSnapshot,
        refill: bool,
    ) -> Result<(), AdapterError> {
        let Some(cfg) = self.scheduling.incremental_extractors else {
            return Ok(());
        };
        if !refill && !s.tick.0.is_multiple_of(15) {
            return Ok(());
        }
        for (index, node) in std::mem::take(&mut self.incremental_steps) {
            if self.submitted.contains(&index) {
                self.incremental_tried.insert(node);
            } else {
                self.submitted.insert(index);
            }
        }
        if self.incremental_tried.len() >= cfg.max_additional
            || (0..self.initial_plan_len).any(|i| {
                self.plans[i].kind == OpeningStepKind::Build && !self.submitted.contains(&i)
            })
        {
            return Ok(());
        }
        let Some(extractor) = s.profiles.get("armmex") else {
            return Ok(());
        };
        let mut planned = ResourceAmount::default();
        for p in &self.plans {
            if let Some((_, d)) = self.siting.catalog.get_by_name(&p.definition) {
                planned = planned.plus(ResourceAmount::new(
                    f64::from(d.metal_cost),
                    f64::from(d.energy_cost),
                ));
            }
        }
        if !self.ledger_limit.covers(planned.plus(extractor.cost)) {
            return Ok(());
        }
        let busy: BTreeSet<UnitId> = s
            .units
            .iter()
            .filter(|u| self.bridge.builder_busy(u.id))
            .map(|u| u.id)
            .collect();
        let claimed: Vec<Point2> = self
            .plans
            .iter()
            .filter(|p| p.definition == "armmex")
            .map(|p| p.position)
            .collect();
        let Some(offer) = super::choose_incremental_extractor(&super::ExtractorContext {
            snapshot: s,
            catalog: &self.siting.catalog,
            config: cfg,
            local_unidentified_bound: self.scheduling.local_unidentified_bound,
            busy: &busy,
            tried: &self.incremental_tried,
            claimed: &claimed,
            horizon_tick: self.limit.0,
        })?
        else {
            return Ok(());
        };
        let (node, position, builder_definition) =
            (offer.node, offer.position, offer.builder_definition);
        let index = self.plans.len();
        self.plans.push(OpeningBuildStep {
            kind: OpeningStepKind::Build,
            definition: "armmex".into(),
            position,
            facing: BuildFacing::East,
            deadline_ticks: 3000.min(self.limit.0.saturating_sub(s.tick.0)).max(1),
            producer_definition: Some(builder_definition),
            require_previous_productive: false,
            after: Some(vec![]),
            siting: None,
            not_before_tick: None,
        });
        self.incremental_steps.insert(index, node);
        Ok(())
    }
    fn assign_builder_work(
        &mut self,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
        issued: &mut Vec<CommandProposal>,
    ) -> Result<(), AdapterError> {
        let mut busy = s
            .units
            .iter()
            .filter(|u| self.bridge.builder_busy(u.id))
            .map(|u| u.id)
            .collect::<BTreeSet<_>>();
        if self.scheduling.event_driven_refill {
            busy.extend(self.primary_approaches.iter().copied());
            // A primary construction approach can have emitted movement before
            // a bridge lease exists. Utility must not replace that movement.
            busy.extend(issued.iter().filter_map(|p| match &p.command {
                CoreCommand::CombatIntent { unit, .. }
                    if s.own(*unit).is_some_and(|u| u.role == UnitRole::Builder) =>
                {
                    Some(*unit)
                }
                _ => None,
            }));
        }
        let mut committed = ResourceAmount::default();
        for job in self.bridge.jobs().filter(|j| {
            self.bridge.builder_busy(j.builder())
                && !matches!(
                    j.state(),
                    S::Completed | S::Canceled | S::Lost | S::Rejected
                )
        }) {
            if let (Some(producer), Some(product)) =
                (s.own(job.builder()), s.profiles.get(job.definition()))
                && let Some(p) = s.profiles.get(&producer.definition) {
                    committed = committed.plus(ach_core::opening_policy::bounded_demand(
                        product.cost.scale((1.0 - job.progress()).max(0.0)),
                        product.build_time * (1.0 - job.progress()).max(0.0) / p.build_power,
                        1.0,
                    )?);
                }
        }
        self.utility.retain(|id, _| s.own(*id).is_some());
        let unfinished = self
            .bridge
            .jobs()
            .filter(|j| {
                j.progress() < 1.0
                    && !matches!(
                        j.state(),
                        S::Completed | S::Canceled | S::Lost | S::Rejected
                    )
            })
            .filter_map(|j| j.frame())
            .collect::<BTreeSet<_>>();
        for builder in s.units.iter().filter(|u| {
            u.active
                && u.role == UnitRole::Builder
                && !busy.contains(&u.id)
                && !self.clearing_exits.contains(&u.id)
                && !self.retreating.contains(&u.id)
        }) {
            let retained_demand = self
                .utility
                .iter()
                .filter(|(id, (choice, _))| **id != builder.id && choice.destination.is_none())
                .filter_map(|(id, (choice, _))| {
                    let BuilderWorkKind::Assist { target } = choice.work else {
                        return None;
                    };
                    if !unfinished.contains(&target) {
                        return None;
                    }
                    let product = s.own(target).and_then(|u| s.profiles.get(&u.definition))?;
                    let power = s
                        .own(*id)
                        .and_then(|u| s.profiles.get(&u.definition))?
                        .build_power;
                    (product.build_time > 0.0)
                        .then(|| product.cost.scale(power / product.build_time))
                })
                .fold(ResourceAmount::default(), |a, b| a.plus(b));
            let economy = super::BuilderWorkEconomy {
                capacity: self.capacity,
                income_per_second: self.income,
                upkeep_per_second: self.upkeep,
                committed_per_second: committed.plus(retained_demand),
                repair_cost_factor: ResourceAmount::default(),
            };
            let selection = super::select_builder_work_explained(
                s,
                &self.siting.map,
                &self.siting.catalog,
                builder.id,
                &busy,
                &self.reclaim,
                &unfinished,
                &economy,
                self.scheduling.selection(),
            )?;
            let (choice, idle) = (selection.choice, selection.idle);
            if self.scheduling.record_diagnostics {
                match &idle {
                    Some(reason) if self.last_idle.get(&builder.id) != Some(reason) => {
                        self.last_idle.insert(builder.id, reason.clone());
                        self.assignments.push(BuilderAssignment {
                            tick: s.tick,
                            builder: builder.id,
                            work: None,
                            destination: None,
                            reason: "idle reason changed".into(),
                            idle: Some(reason.clone()),
                        });
                    }
                    None => {
                        self.last_idle.remove(&builder.id);
                    }
                    _ => {}
                }
            }
            let old = self.utility.get(&builder.id);
            let changed = match (old, &choice) {
                (None, None) => false,
                (Some((a, _)), Some(b)) => {
                    a.work != b.work
                        || match (a.destination, b.destination) {
                            (None, None) => false,
                            (Some(a), Some(b)) => {
                                a.distance(b) > 16.0
                                    || (builder.position.distance(a) <= 2.0
                                        && builder.position.distance(b) > 0.5)
                            }
                            _ => true,
                        }
                }
                _ => true,
            };
            if !changed {
                continue;
            }
            let epoch = self
                .team
                .roster()
                .token(builder.id)
                .ok_or_else(|| err("unowned utility builder"))?
                .epoch;
            if old.is_some() {
                let p = self.team.quartermaster_proposal(
                    CoreCommand::CancelOrders { unit: builder.id },
                    epoch,
                    self.limit,
                )?;
                self.pending.emit(&p, s, emitter)?;
                issued.push(p);
            }
            self.utility.remove(&builder.id);
            if let Some(choice) = choice {
                let command = if let Some(destination) = choice.destination {
                    CoreCommand::CombatIntent {
                        unit: builder.id,
                        destination: Some(destination),
                        target: None,
                        pursuit: false,
                    }
                } else {
                    CoreCommand::BuilderWork {
                        builder: builder.id,
                        work: choice.work.clone(),
                    }
                };
                let p = self
                    .team
                    .quartermaster_proposal(command, epoch, self.limit)?;
                self.pending.emit(&p, s, emitter)?;
                issued.push(p);
                self.assignments.push(BuilderAssignment {
                    tick: s.tick,
                    builder: builder.id,
                    work: Some(choice.work.clone()),
                    destination: choice.destination,
                    reason: choice.reason.clone(),
                    idle: None,
                });
                self.utility.insert(builder.id, (choice, s.tick));
            } else {
                self.assignments.push(BuilderAssignment {
                    tick: s.tick,
                    builder: builder.id,
                    work: None,
                    destination: None,
                    reason: "no safe reachable affordable work with useful output".into(),
                    idle: None,
                });
            }
        }
        Ok(())
    }
    /// Hand the passive release trace this tick's already-recorded facts. Pure reading: nothing here reaches a
    /// controller, an observation or a reward, and nothing is sent to the engine.
    fn feed_release_trace(
        &mut self,
        w: &World,
        side: u8,
        events: &[ach_core::opening::ConstructionEvent],
    ) -> Result<(), AdapterError> {
        let Some(trace) = self.release_trace.as_ref() else {
            return Ok(());
        };
        if !trace.needs_inputs(events) {
            return Ok(());
        }
        // This tap runs AFTER World::step. The host's controller snapshot is
        // from before that step and must not be labelled with the new tick.
        // Read a fresh legal snapshot without modifying controller inputs.
        let snapshot = crate::actor_snapshot(w, side)?;
        let engine_released_frames: Vec<UnitId> = w
            .events
            .iter()
            .filter_map(|event| match event {
                minibar::WorldEvent::FactoryReleased { entity, .. } => {
                    Some(UnitId(entity.to_raw()))
                }
                _ => None,
            })
            .collect();
        let factories: BTreeSet<UnitId> = snapshot
            .units
            .iter()
            .filter(|u| u.role == UnitRole::Factory)
            .map(|u| u.id)
            .collect();
        let mut job_builders = BTreeMap::new();
        for event in events {
            if let Some(job) = self.bridge.job(event.job) {
                job_builders.insert(event.job, job.builder());
            }
        }
        let (bodies, controllers) = self.release_trace_facts(&snapshot);
        self.release_trace
            .as_mut()
            .expect("checked above")
            .observe(release_trace::TickInput {
                tick: Tick(w.tick),
                side,
                events,
                engine_released_frames: &engine_released_frames,
                job_builders: &job_builders,
                factories: &factories,
                bodies: &bodies,
                controllers: &controllers,
            });
        Ok(())
    }

    fn release_trace_facts(
        &self,
        snapshot: &ActorSnapshot,
    ) -> (
        Vec<release_trace::BodyFact>,
        BTreeMap<UnitId, release_trace::ControllerFact>,
    ) {
        let bodies: Vec<release_trace::BodyFact> = snapshot
            .units
            .iter()
            .map(|u| release_trace::BodyFact {
                unit: u.id,
                definition: u.definition.clone(),
                role: format!("{:?}", u.role).to_lowercase(),
                position: u.position,
                // The public unit profile's body radius; unavailable (None) when the profile does not state one.
                radius: snapshot
                    .profiles
                    .get(&u.definition)
                    .map(|p| p.combat.radius)
                    .filter(|r| r.is_finite() && *r > 0.0),
                active: u.active,
            })
            .collect();
        let missions = self.team.missions();
        let mut controllers = BTreeMap::new();
        for u in &snapshot.units {
            let token = self.team.roster().token(u.id);
            let platoon = self.team.assignments().assignment(u.id).flatten();
            let mission = platoon.and_then(|p| missions.iter().find(|m| m.0 == p));
            controllers.insert(
                u.id,
                release_trace::ControllerFact {
                    unit: Some(u.id),
                    owner: token.map(|t| t.owner),
                    epoch: token.map(|t| t.epoch),
                    platoon: platoon.map(|p| p.0),
                    mission: mission.map(|m| m.1.key()),
                    mission_kind: mission.map(|m| format!("{:?}", m.1.kind).to_lowercase()),
                    mission_status: mission.map(|m| format!("{:?}", m.2).to_lowercase()),
                },
            );
        }
        (bodies, controllers)
    }

    fn finish_release_trace(
        &mut self,
        w: &World,
        side: u8,
    ) -> Result<Option<ReleaseTraceReport>, AdapterError> {
        if self.release_trace.is_none() {
            return Ok(None);
        }
        // A fresh actor-owned final pose, with the real horizon tick. This tap
        // does not poll a controller, emit a command or alter the RNG.
        let snapshot = crate::actor_snapshot(w, side)?;
        let (bodies, controllers) = self.release_trace_facts(&snapshot);
        let trace = self.release_trace.take().expect("checked above");
        let input = release_trace::TickInput {
            tick: Tick(w.tick),
            side,
            events: &[],
            engine_released_frames: &[],
            job_builders: &BTreeMap::new(),
            factories: &BTreeSet::new(),
            bodies: &bodies,
            controllers: &controllers,
        };
        Ok(Some(trace.finish(&[input], Tick(w.tick))))
    }
    fn capture(&mut self, w: &World) -> Result<(), AdapterError> {
        self.physical_tick = w.tick;
        if let Some(runtime) = &mut self.macro_planner {
            runtime.capture_v2_own_losses(w, self.side);
        }
        let economy = &w.teams[self.side as usize].economy;
        self.income = ResourceAmount::new(
            economy.metal.income_per_second,
            economy.energy.income_per_second,
        );
        let rate_facts_known = std::cell::Cell::new(true);
        let power_enabled=self.economic.as_ref().is_some_and(|cfg|cfg.resource_coupled_power);
        let mut own_power_consumers=power_enabled.then(||resource_coupled_power::CurrentOwnPowerConsumers {
            tick:w.tick,known:true,units:BTreeMap::new(),
        });
        self.upkeep = w
            .entities
            .iter()
            .filter(|(_, u)| u.owner == self.side && u.is_active())
            .filter_map(|(id, u)| {
                if !u.enabled && !power_enabled {return None;}
                let definition = w.catalog.get(u.definition);
                if let Some(coverage)=own_power_consumers.as_mut() {
                    if coverage.units.len() >= 256 {coverage.known=false;}
                    else if let Some(d)=definition {
                        let stationary=d.strategic.cloak_cost;
                        let moving=d.strategic.cloak_cost_moving.unwrap_or(stationary);
                        if !stationary.is_finite() || stationary<0. || !moving.is_finite() || moving<0. {
                            coverage.known=false;
                        } else {
                            // Only the already proven OWN active generation is queried.
                            let paid_cloak_active=d.strategic.can_cloak && (stationary>0. || moving>0.)
                                && w.entity_is_cloaked(id);
                            coverage.units.insert(id.to_raw(),resource_coupled_power::OwnPowerConsumer {
                                unit:id.to_raw(),definition:u.definition.0,paid_cloak_active,
                                work:w.own_current_work(self.side,id).map(|work| {
                                    let (reclaim_target,unsupported_reclaim)=match work.reclaim_target {
                                        None=>(None,false),
                                        Some(minibar::strategy::ReclaimTarget::Entity{entity})=>(Some(entity.to_raw()),false),
                                        Some(minibar::strategy::ReclaimTarget::Area{..})=>(None,true),
                                    };
                                    resource_coupled_power::OwnWorkExpenseFacts {
                                        tick:work.tick,side:work.side,unit:work.unit.to_raw(),definition:work.definition.0,
                                        construction_project:work.construction_project,
                                        repair_target:work.repair_target.map(|x|x.to_raw()),reclaim_target,unsupported_reclaim,
                                    }
                                }),
                            });
                        }
                    } else {coverage.known=false;}
                }
                // Preserve the old upkeep eligibility and sum, including disabled units.
                if !u.enabled {return None;}
                if definition.is_none() {
                    rate_facts_known.set(false);
                }
                definition
            })
            .map(|d| {
                // Native BAR rates are signed: negative upkeep is production
                // already present in observed income, not an invalid expense.
                if !d.strategic.metal_upkeep.is_finite()
                    || !d.strategic.energy_upkeep.is_finite()
                {
                    rate_facts_known.set(false);
                }
                ResourceAmount::new(
                    d.strategic.metal_upkeep.max(0.0) as f64,
                    d.strategic.energy_upkeep.max(0.0) as f64,
                )
            })
            .fold(ResourceAmount::default(), |a, b| a.plus(b));
        self.current_own_power_consumers=own_power_consumers;
        self.duration_rates_known = rate_facts_known.get()
            && [
                self.income.metal,
                self.income.energy,
                self.upkeep.metal,
                self.upkeep.energy,
            ]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.);
        let feedback = self.pending.feedback(w, self.side);
        self.bridge.capture_step(w, &feedback)?;
        let progressed: BTreeSet<_> = self
            .bridge
            .jobs()
            .filter(|j| {
                j.progress() > self.previous_progress.get(&j.job()).copied().unwrap_or(0.0) + 1e-10
            })
            .map(|j| j.builder())
            .collect();
        if self.scheduling.record_diagnostics || self.economic.is_some() {
            self.realized_work += w
                .realized_build_work(self.side)
                .iter()
                .filter(|receipt| {
                    self.definitions
                        .get(&UnitId(receipt.builder.to_raw()))
                        .and_then(|name| w.catalog.get_by_name(name))
                        .is_some_and(|(_, d)| crate::observation::role(d) == UnitRole::Builder)
                })
                .map(|receipt| receipt.work)
                .sum::<f64>();
            self.utilization.realized_build_power_seconds = Some(self.realized_work);
        }
        self.current_projects = w
            .entities
            .iter()
            .filter(|(_, u)| u.owner == self.side && u.is_active())
            .filter_map(|(id, _)| {
                w.builder_task(id).map(|task| {
                    (
                        UnitId(id.to_raw()),
                        ach_core::opening::ConstructionId(task.project_id),
                    )
                })
            })
            .collect();
        self.current_working = w
            .entities
            .iter()
            .filter(|(_, u)| u.owner == self.side && u.is_active() && u.enabled && u.powered)
            .filter_map(|(id, _)| {
                w.builder_task(id)
                    .filter(|task| {
                        matches!(
                            task.state,
                            minibar::world::BuilderTaskState::Constructing
                                | minibar::world::BuilderTaskState::Assisting
                        )
                    })
                    .map(|_| UnitId(id.to_raw()))
            })
            .collect();
        for job in self.bridge.jobs().filter(|j| j.state() == S::Lost) {
            if let Some((position, _, _)) = self.sites.get(&job.job()) {
                self.lost_sites
                    .entry(job.job())
                    .or_insert(super::LostConstructionSite {
                        position: *position,
                        tick: Tick(w.tick),
                    });
            }
        }
        let progressed_frames: BTreeSet<_> = self
            .bridge
            .jobs()
            .filter(|j| {
                j.progress() > self.previous_progress.get(&j.job()).copied().unwrap_or(0.0) + 1e-10
            })
            .filter_map(|j| j.frame())
            .collect();
        self.previous_progress = self
            .bridge
            .jobs()
            .map(|j| (j.job(), j.progress()))
            .collect();
        for (id, u) in w
            .entities
            .iter()
            .filter(|(_, u)| u.owner == self.side && u.is_active())
        {
            let Some(d) = w.catalog.get(u.definition) else {
                continue;
            };
            if crate::observation::role(d) != UnitRole::Builder {
                continue;
            }
            let unit = UnitId(id.to_raw());
            let position = Point2::new(u.position.x, u.position.z);
            let power = d.strategic.build_speed as f64;
            self.utilization.available_build_power_seconds += power / 30.0;
            let travelled = self
                .previous_positions
                .get(&unit)
                .is_some_and(|p| p.distance(position) > 0.01);
            // Conservative eligibility proof. A completed project can remove
            // its task in this tick; that last interval is deliberately omitted.
            let construction_eligible = u.enabled
                && u.powered
                && w.builder_task(id).is_some_and(|task| {
                    matches!(
                        task.state,
                        minibar::world::BuilderTaskState::Constructing
                            | minibar::world::BuilderTaskState::Assisting
                    ) && w
                        .project_entity(task.project_id)
                        .and_then(|target| w.entities.get(target))
                        .is_some_and(|target| {
                            let reach = d.strategic.build_distance
                                + w.catalog.get(target.definition).map_or(0.0, |d| {
                                    d.strategic.footprint[0].max(d.strategic.footprint[1]) as f32
                                        * 8.0
                                });
                            u.position.distance(target.position) <= reach
                        })
                });
            let utility_productive=self.utility.get(&unit).is_some_and(|(choice,_)| {
                if choice.destination.is_some() || !u.enabled || !u.powered {return false;}
                let target=match choice.work {BuilderWorkKind::Assist{target}|BuilderWorkKind::Repair{target}|BuilderWorkKind::Reclaim{target}=>target};
                if !w.entities.get(minibar::EntityId::from_raw(target.0)).is_some_and(|target| {
                    let margin=if matches!(choice.work,BuilderWorkKind::Repair{..}) {w.catalog.get(target.definition).map_or(0.0,|d|d.movement.radius)} else {0.0};
                    u.position.distance(target.position)<=d.strategic.build_distance+margin
                }) && !w.events.iter().any(|e|matches!(e,minibar::WorldEvent::Reclaimed{entity,side} if entity.to_raw()==target.0 && *side==self.side)) {return false;}
                match choice.work {
                    BuilderWorkKind::Assist{target}=>construction_eligible && progressed_frames.contains(&target),
                    BuilderWorkKind::Repair{target}=>w.entities.get(minibar::EntityId::from_raw(target.0)).is_some_and(|u|u.health>self.previous_health.get(&target).copied().unwrap_or(u.health)+1e-8),
                    BuilderWorkKind::Reclaim{target}=>w.entities.get(minibar::EntityId::from_raw(target.0)).and_then(|u|u.reclaim).is_some_and(|r|r.progress>self.previous_reclaim.get(&target).copied().unwrap_or(0.0)+1e-8)
                        || w.events.iter().any(|e|matches!(e,minibar::WorldEvent::Reclaimed{entity,side} if entity.to_raw()==target.0 && *side==self.side)),
                }
            });
            if (construction_eligible && progressed.contains(&unit)) || utility_productive {
                self.utilization.productive_builder_seconds += 1.0 / 30.0;
                self.utilization.productive_build_power_seconds += power / 30.0;
            } else if travelled {
                self.utilization.travel_builder_seconds += 1.0 / 30.0;
            } else if self.bridge.builder_busy(unit) || self.utility.contains_key(&unit) {
                self.utilization.assigned_nonproductive_builder_seconds += 1.0 / 30.0;
            } else {
                self.utilization.unassigned_builder_seconds += 1.0 / 30.0;
            }
            self.previous_positions.insert(unit, position);
        }
        self.previous_health = w
            .entities
            .iter()
            .filter(|(_, u)| u.owner == self.side)
            .map(|(id, u)| (UnitId(id.to_raw()), u.health))
            .collect();
        self.previous_reclaim = w
            .entities
            .iter()
            .filter_map(|(id, u)| u.reclaim.map(|r| (UnitId(id.to_raw()), r.progress)))
            .collect();
        let metrics = &w.teams[self.side as usize].metrics;
        self.utilization.health_repaired = metrics.health_repaired;
        self.utilization.metal_reclaimed = metrics.metal_reclaimed;
        self.utilization.energy_reclaimed = metrics.energy_reclaimed;
        self.feedback.commands.extend(feedback);
        for job in self.bridge.jobs() {
            let reservation = self.reservations[&job.job()];
            self.ledger.record_spend(reservation, job.spent())?;
            if matches!(job.state(), S::Canceled | S::Rejected | S::Lost) {
                self.ledger.cancel(reservation)?;
            }
            if let Some(project) = job.project() {
                self.team
                    .register_opening_project(project, job.job(), self.epochs[&job.job()])?;
                self.pending.bind_owned_project(
                    project,
                    job.job(),
                    job.builder(),
                    self.epochs[&job.job()],
                )?;
                if matches!(job.state(), S::Completed | S::Canceled | S::Lost) {
                    self.team.forget_opening_project(project);
                }
            }
        }
        if let Some(runtime) = &mut self.macro_planner {
            runtime.capture_funding_economy(
                self.side,
                Tick(w.tick),
                ResourceAmount::new(economy.metal.capacity, economy.energy.capacity),
            );
        }
        Ok(())
    }
}
impl Strategy for OpeningHost {
    fn update(&mut self, _observation: &StrategyObservation, emitter: &mut ActionEmitter) {
        if self.error.is_none()
            && let Err(e) = self.update_inner(emitter) {
                self.error = Some(e);
            }
    }
}

/// One integrated physical pass. It never starts training or stops at mission completion.
pub fn run_opening(c: &OpeningConfig) -> Result<OpeningResult, AdapterError> {
    run_opening_with_failure_diagnostics(c, None)
}

/// Retain owned host evidence if a controller stops with an error.
/// Diagnostics are never read into a controller or training outcome.
pub fn run_opening_with_failure_diagnostics(
    c: &OpeningConfig,
    failure_path: Option<&Path>,
) -> Result<OpeningResult, AdapterError> {
    let prepared = super::prepare_opening(c)?;
    run_prepared_opening_with_failure_diagnostics(&prepared, failure_path)
}

/// Execute exactly the input/catalog/job object described by its public preview.
pub fn run_prepared_opening_with_failure_diagnostics(
    prepared: &super::PreparedOpening,
    failure_path: Option<&Path>,
) -> Result<OpeningResult, AdapterError> {
    let c = &prepared.effective;
    let map = prepared.map.clone();
    let catalog = prepared.catalog.clone();
    let expected_wind = prepared.expected_wind;
    let siting = Arc::new(super::DefenseSiting::new(map.clone(), catalog.clone()));
    let config = WorldConfig {
        wind_output: expected_wind.map_or(0.0, |(_, v)| v as f64),
        repair_cost_factor: if c.builder_work {
            minibar::economy::Resources::ZERO
        } else {
            minibar::economy::Resources::new(1.0, 1.0)
        },
        starting_resources: minibar::economy::Resources::new(1000.0, 1000.0),
        base_storage: minibar::economy::Resources::new(1000.0, 1000.0),
        base_income: minibar::economy::Resources::ZERO,
        observation_policy: ObservationPolicy::Filtered {
            line_of_sight_range: 0.0,
            radar_range: 0.0,
            radar_position_resolution: 32.0,
            remember_last_seen: true,
        },
        ..Default::default()
    };
    let mut w = World::new_with_static_features(map, catalog, config).map_err(err)?;
    w.set_generation_evidence_enabled(true);
    for side in 0..2 {
        let start = &c.starts[side];
        let definition = w
            .catalog
            .id(&start.definition)
            .ok_or_else(|| err("missing opening commander"))?;
        let d = w.catalog.get(definition).expect("catalog ID");
        if !d.strategic.is_builder || !d.strategic.is_mobile || d.strategic.is_factory {
            return Err(err("opening start must be a mobile builder"));
        }
        let storage = ResourceAmount::new(
            d.strategic.metal_storage as f64,
            d.strategic.energy_storage as f64,
        );
        if !c.total_starting_storage.covers(storage) {
            return Err(err("commander storage exceeds qualified opening total"));
        }
        w.teams[side].base_storage = minibar::economy::Resources::new(
            c.total_starting_storage.metal - storage.metal,
            c.total_starting_storage.energy - storage.energy,
        );
        w.spawn_active(
            side as u8,
            definition,
            Vec2::new(start.position.x, start.position.z),
            if side == 0 {
                minibar::BuildFacing::East
            } else {
                minibar::BuildFacing::West
            },
        )
        .map_err(err)?;
        w.set_team_starting_resources(
            side as u8,
            minibar::economy::Resources::new(
                c.starting_resources.metal,
                c.starting_resources.energy,
            ),
        )
        .map_err(err)?;
    }
    if c.combat_simulation {
        let movement = w
            .catalog
            .definitions()
            .iter()
            .find_map(|d| d.strategic.movement_class.clone())
            .ok_or_else(|| err("opening has no native movement class"))?;
        w.enable_combat(c.seed, &movement, 16.0).map_err(err)?;
    }
    #[cfg(ach_minibar_weapon_launch_capture)]
    if c.observed_capability_delivery {
        w.capture_weapon_launches(256);
    }
    w.set_witnessed_destruction_enabled(c.operations);
    let energy_decisions =
        std::array::from_fn::<_, 2, _>(|side| prepared.preview().sides[side].energy.clone());
    let known_terrain = crate::terrain_knowledge::from_compiled_map(&w.map)?;
    let cadence = StrategyCadence::new(c.decision_interval_ticks, 0).map_err(err)?;
    let capabilities = Arc::new(
        w.catalog
            .definitions()
            .iter()
            .map(|d| {
                (
                    d.name.clone(),
                    ach_core::opening::ConstructionCapability {
                        build_distance: d.strategic.build_distance,
                        footprint: [
                            d.strategic.footprint[0] as u32,
                            d.strategic.footprint[1] as u32,
                        ],
                        extracts_metal: d.strategic.extracts_metal,
                        extract_range: d.strategic.extract_range,
                        upkeep: ResourceAmount::new(
                            d.strategic.metal_upkeep.max(0.0) as f64,
                            d.strategic.energy_upkeep.max(0.0) as f64,
                        ),
                    },
                )
            })
            .collect::<BTreeMap<_, _>>(),
    );
    let mut controllers = [
        StrategyController::new(
            0,
            cadence,
            OpeningHost::from_prepared(
                0,
                c,
                capabilities.clone(),
                siting.clone(),
                &prepared.preview().sides[0],
                prepared.host_wind(),
            )?,
        ),
        StrategyController::new(
            1,
            cadence,
            OpeningHost::from_prepared(
                1,
                c,
                capabilities,
                siting,
                &prepared.preview().sides[1],
                prepared.host_wind(),
            )?,
        ),
    ];
    let mut issued_actions = 0;
    let mut rejected_actions = 0;
    let mut events = vec![];
    let stride = if c.full_rate_replay {
        1
    } else {
        c.max_ticks.div_ceil(1500).max(1)
    };
    let mut construction_trace = c
        .capture_construction_trace
        .then(OpeningConstructionTrace::default);
    let mut replay = if c.capture_replay {
        Some(OpeningReplay {
            sample_stride: stride,
            frames: vec![crate::replay::capture_live_frame(&w)?],
            battlefield: crate::replay::ReplayBattlefield::from_world(&w)?,
        })
    } else {
        None
    };
    let sample =
        |world: &World, controllers: &[StrategyController<OpeningHost>; 2]| OpeningSample {
            tick: world.tick,
            sides: controllers
                .iter()
                .enumerate()
                .map(|(side, controller)| {
                    let e = &world.teams[side].economy;
                    OpeningSideSample {
                        side: side as u8,
                        economy: EconomyOutcome::from(&world.teams[side]),
                        income: ResourceAmount::new(
                            e.metal.income_per_second,
                            e.energy.income_per_second,
                        ),
                        capacity: ResourceAmount::new(e.metal.capacity, e.energy.capacity),
                        jobs: controller.strategy().job_results(),
                    }
                })
                .collect(),
        };
    let mut samples = vec![sample(&w, &controllers)];
    let mut referee = OpeningReferee {
        native_combat_enabled: c.combat_simulation,
        ..Default::default()
    };
    let mut identities: BTreeMap<UnitId, u8> = BTreeMap::new();
    let mut casualty_identity = BTreeMap::new();
    let mut protected_at_deadline = BTreeMap::new();
    let mut temporal = [
        ach_core::opening_temporal::TemporalOpening::new(30)?,
        ach_core::opening_temporal::TemporalOpening::new(30)?,
    ];
    for t in &mut temporal {
        t.observe(
            Tick(0),
            ResourceAmount::default(),
            ResourceAmount::default(),
            Default::default(),
        )?;
    }
    let mut commander_travel = [0.0_f64; 2];
    let audit_tick = c.multiwave.as_ref().and_then(|config| config.strategy_audit_tick);
    let mut strategy_diagnostic = None;
    let mut audit_rejections = Vec::new();
    let mut audit_rejections_overflow = false;
    for _ in 0..c.max_ticks {
        if audit_tick == Some(Tick(w.tick)) {
            let host_state: Vec<_> = controllers.iter().map(|controller| {
                let host = controller.strategy();
                let jobs = host.job_results();
                let charges: Vec<_> = host.reservations.iter().map(|(job, reservation)|
                    (job, reservation, host.ledger.reservation_charge(*reservation))).collect();
                serde_json::json!({"side": host.side, "submitted":host.submitted,
                    "jobs": jobs, "canceled": host.canceled, "epochs":host.epochs,
                    "funding":host.ledger.funding_snapshot(AuthorizationId(1)),
                    "reservations":charges, "missions":host.team.missions(),
                    "intent":host.macro_planner.as_ref().and_then(|p| p.controller.intent())})
            }).collect();
            strategy_diagnostic = Some(serde_json::json!({"tick":w.tick,
                "world_state_hash":format!("{:016x}", w.state_hash()),"host_state":host_state}));
        }
        let commanders: Vec<_> = w
            .entities
            .iter()
            .filter(|(_, u)| {
                u.owner < 2
                    && w.catalog
                        .get(u.definition)
                        .is_some_and(|d| d.name == c.starts[u.owner as usize].definition)
            })
            .map(|(id, u)| (id, u.owner, u.position))
            .collect();
        for (id, unit) in w.entities.iter().filter(|(_, u)| u.owner < 2) {
            identities.insert(UnitId(id.to_raw()), unit.owner);
        }
        let mut legal_contacts = vec![];
        let mut legal_own_rosters = vec![];
        for (side, controller) in controllers.iter_mut().enumerate() {
            let observation = w.observation(side as u8).map_err(err)?;
            let snapshot =
                crate::from_observation_with_terrain(&w, &observation, known_terrain.clone())?;
            if side == 0 && audit_tick == Some(Tick(w.tick)) && let Some(audit) = &mut strategy_diagnostic {
                let mut contacts = snapshot.current_contacts().take(129).cloned().collect::<Vec<_>>();
                let overflow = contacts.len() > 128;
                contacts.truncate(128);
                audit["actor_contacts"] = serde_json::to_value(contacts).map_err(err)?;
                audit["contact_overflow"] = overflow.into();
            }
            #[cfg(ach_minibar_weapon_launch_capture)]
            if c.observed_capability_delivery {
                use super::capability_delivery_facts::{DeliveryEffectKind, DeliveryNativeEffect};
                let (launches, truncated) = w.weapon_launches();
                let host = controller.strategy_mut();
                host.delivery_native_effects.clear();
                host.delivery_native_truncated |= truncated;
                host.delivery_native_effects.extend(launches.iter().enumerate().filter_map(
                    |(sequence, launch)| {
                        snapshot.own(UnitId(launch.shooter))?;
                        Some(DeliveryNativeEffect {
                            event_sequence: sequence as u64,
                            tick: snapshot.tick,
                            source: UnitId(launch.shooter), target: UnitId(launch.target),
                            kind: DeliveryEffectKind::Launch,
                        })
                    }
                ));
            }
            legal_contacts.push(crate::evidence::LegalContactFrame::from_snapshot(&snapshot));
            legal_own_rosters.push(
                snapshot
                    .validate()
                    .is_ok()
                    .then(|| crate::own_lifecycle::OwnRosterFrame::from_snapshot(&snapshot)),
            );
            controller.strategy_mut().snapshot = Some(snapshot);
            if c.builder_work {
                let capabilities = controller
                    .strategy()
                    .snapshot
                    .as_ref()
                    .expect("snapshot set")
                    .units
                    .iter()
                    .filter_map(|u| {
                        minibar::strategy::ActionWorld::entity(
                            &w,
                            minibar::EntityId::from_raw(u.id.0),
                        )
                        .map(|e| (u.id, e.capabilities))
                    })
                    .collect();
                let host = controller.strategy_mut();
                host.pending.set_builder_work_capabilities(capabilities);
                host.reclaim = observation
                    .entities
                    .iter()
                    .filter(|e| e.kind == minibar::StrategyEntityKind::Feature)
                    .filter_map(|e| {
                        e.reclaim_resources.map(|r| super::ReclaimOpportunity {
                            unit: UnitId(e.id.to_raw()),
                            position: Point2::new(e.position.x, e.position.z),
                            metal: r.metal,
                            energy: r.energy,
                        })
                    })
                    .collect();
                host.pending
                    .set_legal_reclaim_targets(host.reclaim.iter().map(|r| r.unit).collect());
                host.capacity =
                    ResourceAmount::new(observation.metal.capacity, observation.energy.capacity);
            }
            let actions = controller.poll(&observation);
            if let Some(error) = controller.strategy_mut().error.take() {
                if let Some(path) = failure_path {
                    let host = controller.strategy();
                    let evidence = serde_json::json!({"tick":w.tick,"side":host.side,"error":error.to_string(),
                        "not_training_evidence":true,"owned_snapshot":host.snapshot,"jobs":host.job_results(),
                        "economic_decisions":host.economic_decisions,"priority_events":host.priority_events,"construction_risk":host.risk.events,
                        "security_requests":host.security_requests.values().map(|r|serde_json::json!({"job":r.job,"builder":r.builder,"definition":r.definition,"position":r.position,"frame":r.frame,"finished":r.finished})).collect::<Vec<_>>(),
                        "recent_decisions":host.decisions.iter().rev().take(10).collect::<Vec<_>>()});
                    std::fs::write(path, serde_json::to_vec_pretty(&evidence).map_err(err)?)
                        .map_err(err)?;
                }
                return Err(err(format!(
                    "opening side {} tick {}: {error}",
                    controller.strategy().side,
                    w.tick
                )));
            }
            let host = controller.strategy();
            if let Some(snapshot) = &host.snapshot {
                for u in &snapshot.units {
                    casualty_identity.insert(
                        u.id,
                        OpeningCasualty {
                            tick: Tick(w.tick + 1),
                            unit: u.id,
                            side: side as u8,
                            definition: u.definition.clone(),
                            role: u.role,
                            source_cost: snapshot
                                .profiles
                                .get(&u.definition)
                                .map_or(ResourceAmount::default(), |p| p.cost),
                            was_active: u.active,
                            pre_step_platoon: host.team.assignments().assignment(u.id).flatten(),
                        },
                    );
                }
            }
            issued_actions += actions.len();
            for action in actions {
                w.enqueue_action(action);
            }
        }
        // Referee-only provenance, refreshed immediately before the physical
        // step. Use native owner+kind and full generational IDs; never infer
        // neutrality from missing actor observations or a reused arena slot.
        let pre_step_neutral = destruction_accounting::proven_neutral_entities(
            w.entities
                .iter()
                .map(|(id, u)| (UnitId(id.to_raw()), u.owner, u.role)),
        );
        let factory_starts = (matches!(c.schema_version, 2 | 3) && c.combat_simulation)
            .then(|| destruction_accounting::starting_factories(&w));
        w.step();
        if let Some(starts) = factory_starts.filter(|starts| !starts.is_empty())
            && w.events.iter().any(|event| matches!(event, minibar::WorldEvent::ProjectLost { .. }))
        {
            destruction_accounting::recover_factory_frame_losses(
                &starts,
                &w.events,
                [&w.realized_build_work(0), &w.realized_build_work(1)],
                &mut casualty_identity,
            );
        }
        for (id, side, position) in commanders {
            if let Some(u) = w.entities.get(id) {
                commander_travel[side as usize] += position.distance(u.position) as f64;
            }
        }
        for (side, side_temporal) in temporal.iter_mut().enumerate() {
            let economy = EconomyOutcome::from(&w.teams[side]);
            let mut combat = ach_core::opening_temporal::CombatAvailability::default();
            for (_, u) in w
                .entities
                .iter()
                .filter(|(_, u)| u.owner == side as u8 && u.is_active())
            {
                let Some(d) = w.catalog.get(u.definition) else {
                    continue;
                };
                if crate::observation::role(d) == UnitRole::Combat {
                    combat.nominal_dps += d
                        .weapons
                        .iter()
                        .filter(|weapon| !weapon.manual_fire)
                        .map(|weapon| weapon.paper_dps() as f64)
                        .sum::<f64>();
                    combat.remaining_hp += u.health.max(0.0);
                }
            }
            side_temporal.observe(
                Tick(w.tick),
                ResourceAmount::new(economy.metal_generated, economy.energy_generated),
                ResourceAmount::new(economy.metal_overflow, economy.energy_overflow),
                combat,
            )?;
        }
        rejected_actions += w
            .action_decisions
            .iter()
            .filter(|d| d.result.is_err())
            .count();
        if audit_tick.is_some() {
            for rejection in w.action_decisions.iter().filter(|entry| entry.result.is_err()) {
                if audit_rejections.len() < 32 {
                    audit_rejections.push(serde_json::json!({"tick":w.tick,
                        "decision":format!("{rejection:?}")}));
                } else {
                    audit_rejections_overflow = true;
                }
            }
        }
        for event in &w.events {
            match event {
                minibar::WorldEvent::CombatDamage {
                    entity,
                    amount,
                    remaining_health,
                } => {
                    if let Some(trace) = &mut construction_trace {
                        trace.damage(
                            Tick(w.tick),
                            UnitId(entity.to_raw()),
                            *amount,
                            *remaining_health,
                        );
                    }
                    referee.damage_events += 1;
                    if let Some(&side) = identities.get(&UnitId(entity.to_raw())) {
                        referee.damage_received[side as usize] += amount;
                    }
                }
                minibar::WorldEvent::EntityDestroyed { entity } => {
                    let unit = UnitId(entity.to_raw());
                    let activated_this_step = w.events.iter().any(|e|matches!(e,minibar::WorldEvent::EntityActivated {entity} if entity.to_raw()==unit.0)||matches!(e,minibar::WorldEvent::FactoryReleased {entity,..} if entity.to_raw()==unit.0));
                    destruction_accounting::record_destruction(
                        &mut referee,
                        &mut casualty_identity,
                        &pre_step_neutral,
                        unit,
                        Tick(w.tick),
                        activated_this_step,
                    );
                }
                _ => {}
            }
        }
        if w.tick == 1 {
            for team in &w.teams {
                if ResourceAmount::new(team.economy.metal.capacity, team.economy.energy.capacity)
                    != c.total_starting_storage
                {
                    return Err(err(
                        "native initial storage differs from qualified commander start",
                    ));
                }
            }
        }
        for (side, controller) in controllers.iter_mut().enumerate() {
            let host = controller.strategy_mut();
            host.capture(&w)?;
            for (platoon, mission, _, _) in host
                .team
                .missions()
                .into_iter()
                .chain(host.team.retired_opening_missions().iter().cloned())
            {
                if let SuccessCondition::ProtectUntil { target, tick } = mission.success
                    && w.tick == tick.0 {
                        let success = tick >= mission.issued
                            && tick <= mission.deadline.min(mission.expires)
                            && w.entities
                                .get(minibar::EntityId::from_raw(target.0))
                                .is_some_and(|u| u.owner == side as u8 && u.is_active());
                        protected_at_deadline
                            .insert((side, platoon, mission.id, mission.revision), success);
                    }
            }
            host.feedback
                .destructions
                .extend(crate::evidence::destruction_feedback(
                    &mut w,
                    side as u8,
                    DestructionEvidence::Witnessed,
                    legal_contacts.get(side),
                ));
            host.feedback
                .own_lifecycle
                .extend(crate::own_lifecycle::own_lifecycle_feedback(
                    legal_own_rosters.get(side).and_then(Option::as_ref),
                    &w,
                    side as u8,
                ));
            let mut release_events: Vec<ach_core::opening::ConstructionEvent> = Vec::new();
            for event in host.bridge.drain_events() {
                if matches!(c.schema_version, 2 | 3)
                    && matches!(event.kind, E::Progress { spent, .. } if spent != ResourceAmount::default())
                    && let Some(operations) = &mut host.operations
                {
                    operations.record_multiwave_native_spend(event.tick, event.job);
                }
                if let Some(trace) = &mut construction_trace {
                    trace.event(OpeningEvidence {
                        side: side as u8,
                        event: event.clone(),
                    });
                }
                if host.release_trace.is_some() {
                    release_events.push(event.clone());
                }
                if !matches!(event.kind, E::Progress { .. } | E::Income { .. }) {
                    events.push(OpeningEvidence {
                        side: side as u8,
                        event,
                    });
                }
            }
            host.feed_release_trace(&w, side as u8, &release_events)?;
        }
        if (w.tick.is_multiple_of(stride) || w.tick == c.max_ticks)
            && let Some(replay) = replay.as_mut() {
            replay.frames
                .push(crate::replay::capture_live_frame(&w)?);
            samples.push(sample(&w, &controllers));
        } else if w.tick.is_multiple_of(1800) || w.tick == c.max_ticks {
            samples.push(sample(&w, &controllers));
        }
    }
    for (side, controller) in controllers.iter_mut().enumerate() {
        let observation = w.observation(side as u8).map_err(err)?;
        let s = crate::from_observation_with_terrain(&w, &observation, known_terrain.clone())?;
        let host = controller.strategy_mut();
        let feedback = std::mem::take(&mut host.feedback);
        let decision = host.team.observe_final(&s, &feedback)?;
        if host.retain_decisions {
            host.decisions.push(
                crate::team_host::MiniBarTeamStrategy::record_with_ownership(
                    decision,
                    vec![],
                    feedback,
                    host.team.roster().records(),
                ),
            );
        }
    }
    let mut sides = vec![];
    for (side, controller) in controllers.iter().enumerate() {
        let host = controller.strategy();
        let generation = host.bridge.generation();
        let jobs = host.job_results();
        let total = generation
            .values()
            .fold(ResourceAmount::default(), |a, b| a.plus(*b));
        let economy = EconomyOutcome::from(&w.teams[side]);
        // Native pool.generated includes completed reclaim deposits. These are
        // actual acquisitions, but must not be attributed to producer income.
        let reclaimed = ResourceAmount::new(
            w.teams[side].metrics.metal_reclaimed,
            w.teams[side].metrics.energy_reclaimed,
        );
        let acquired = total.plus(reclaimed);
        if (acquired.metal - economy.metal_generated).abs() > 1e-5
            || (acquired.energy - economy.energy_generated).abs() > 1e-5
        {
            return Err(err(format!(
                "side {side}: producer generation {total:?} plus reclaimed {reclaimed:?} does not reconcile with native acquired resources {:.6}M/{:.6}E",
                economy.metal_generated, economy.energy_generated
            )));
        }
        let snapshot = crate::actor_snapshot(&w, side as u8)?;
        let units = snapshot
            .units
            .iter()
            .map(|u| {
                let token = host.team.roster().token(u.id);
                OpeningUnitResult {
                    unit: u.id,
                    definition: u.definition.clone(),
                    role: u.role,
                    position: u.position,
                    health: u.health,
                    max_health: u.max_health,
                    active: u.active,
                    source_cost: snapshot
                        .profiles
                        .get(&u.definition)
                        .map_or(ResourceAmount::default(), |p| p.cost),
                    owner: token.map(|t| t.owner),
                    epoch: token.map(|t| t.epoch),
                    platoon: host.team.assignments().assignment(u.id).flatten(),
                    shots_fired: w
                        .weapon_shot_sequences(minibar::EntityId::from_raw(u.id.0))
                        .map(|v| v.into_iter().sum()),
                }
            })
            .collect();
        let objectives = host
            .team
            .missions()
            .into_iter()
            .chain(host.team.retired_opening_missions().iter().cloned())
            .map(|(platoon, mission, actor_status, actor_reason)| {
                let physical_success = match mission.success {
                    SuccessCondition::ProtectUntil { .. } => protected_at_deadline
                        .get(&(side, platoon, mission.id, mission.revision))
                        .copied(),
                    SuccessCondition::Destroy { target } => Some(super::destroyed_within(
                        target,
                        mission.issued,
                        mission.deadline,
                        mission.expires,
                        &referee.destructions,
                    )),
                    _ => None,
                };
                OpeningObjective {
                    platoon,
                    mission,
                    actor_status,
                    actor_reason,
                    physical_success,
                }
            })
            .collect();
        sides.push(OpeningSideResult {
            side: side as u8,
            initial_resources: ResourceAmount::new(
                w.teams[side].starting_resources.metal,
                w.teams[side].starting_resources.energy,
            ),
            initial_storage: c.total_starting_storage,
            economy,
            generation: generation
                .iter()
                .map(|(&unit, &generated)| OpeningGeneration {
                    unit,
                    definition: host
                        .definitions
                        .get(&unit)
                        .cloned()
                        .or_else(|| {
                            host.bridge
                                .jobs()
                                .find(|j| j.frame() == Some(unit))
                                .map(|j| j.definition().to_string())
                        })
                        .unwrap_or_else(|| "not observed before horizon".into()),
                    generated,
                })
                .collect(),
            rejected: jobs.iter().filter(|j| j.state == S::Rejected).count(),
            unresolved: jobs.iter().filter(|j| j.state == S::Unresolved).count(),
            plan_completed: jobs
                .iter()
                .filter(|j| {
                    j.job.0 - u64::from(side as u8) * 1_000_000 <= host.initial_plan_len as u64
                })
                .count()
                == host.initial_plan_len
                && jobs
                    .iter()
                    .filter(|j| {
                        j.job.0 - u64::from(side as u8) * 1_000_000 <= host.initial_plan_len as u64
                    })
                    .all(|j| j.completed_tick.is_some() && j.activated),
            jobs,
            units,
            objectives,
            mission_closures: host.team.opening_mission_closures().to_vec(),
            completed_history_capture: None,
            temporal: temporal[side].result(),
            temporal_score: c
                .temporal_scoring
                .as_ref()
                .map(|scoring| temporal[side].result().score(scoring))
                .transpose()?,
            energy_opening: energy_decisions[side].clone(),
            commander_travel: commander_travel[side],
            builder_utilization: BuilderUtilization {
                realized_build_power_seconds: host
                    .scheduling
                    .record_diagnostics
                    .then_some(host.realized_work),
                ..host.utilization.clone()
            },
            builder_assignments: host.assignments.clone(),
            economic_decisions: host.economic_decisions.clone(),
            construction_duration_estimates: host.construction_duration_estimates.clone(),
            construction_duration_estimates_omitted: host.construction_duration_estimates_omitted,
            resource_coupled_power_forecasts: host.resource_coupled_power_forecasts.clone(),
            resource_coupled_power_forecasts_omitted: host.resource_coupled_power_forecasts_omitted,
            build_priority_events: host.priority_events.clone(),
            factory_egress: Some(host.siting.factory_egress_layout(&snapshot, &[])?),
            construction_risk: host.risk.events.clone(),
            investment_decisions: host.investment.decisions.clone(),
            investment_refill_budget: host.refill_budget.counters(),
            investment_offer_census: host.investment.census.clone(),
            investment_site_witnesses: host.investment.site_witnesses.clone(),
            construction_safety: host.construction_safety.clone(),
            safe_power_siting: host.safe_power_siting.as_ref().map(|r|r.report.clone()),
            macro_strategy: host.macro_planner.as_ref().map(|planner| {
                let mut report = planner.report();
                if let Some(operations) = &host.operations {
                    report.multiwave_operations_polls = operations.multiwave_polls().to_vec();
                    report.multiwave_operations_hold_end = operations.multiwave_hold_end();
                }
                report
            }),
            capability_supply: host
                .capability_supply
                .as_ref()
                .map(|supply| supply.report()),
            selective_commitment: host
                .operations
                .as_ref()
                .and_then(OpeningOperations::commitment_report),
            combat_policy_report: host.combat_policy_report.clone(),
        });
    }
    let decisions = controllers
        .iter_mut()
        .flat_map(|controller| std::mem::take(&mut controller.strategy_mut().decisions))
        .collect();
    let mut release_reports = Vec::new();
    for (side, controller) in controllers.iter_mut().enumerate() {
        if let Some(report) = controller
            .strategy_mut()
            .finish_release_trace(&w, side as u8)?
        {
            release_reports.push(report);
        }
    }
    let release_trace =
        (!release_reports.is_empty()).then(|| ReleaseTraceReport::merge(release_reports));
    if let Some(audit) = &mut strategy_diagnostic {
        audit["rejections"] = audit_rejections.into();
        audit["rejection_overflow"] = audit_rejections_overflow.into();
    }
    let mut result = OpeningResult {
        schema_version: c.schema_version,
        name: c.name.clone(),
        seed: c.seed,
        ticks: w.tick,
        sides,
        events,
        issued_actions,
        rejected_actions,
        replay,
        samples,
        decisions,
        referee,
        construction_trace,
        release_trace,
        strategy_diagnostic,
    };
    completed_history_capture::apply(c.completed_history_capture, &mut result);
    Ok(result)
}

#[cfg(test)]
#[path = "completed_history_capture_tests.rs"]
mod completed_history_capture_tests;
