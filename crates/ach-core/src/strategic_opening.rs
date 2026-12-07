//! Strategy arbitration over one existing lifetime authorization.
use crate::policy::DensePolicy;
use crate::strategy_policy::{self, StrategyPolicyContext, StrategyPolicyDecision, StrategySelection};
use crate::{AuthorizationId, CoreError, JobId, ResourceAmount, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod multiwave;
use multiwave::{DemandOnly, demand_multipliers};
pub use multiwave::{MULTIWAVE_TICKS, MultiwaveDemand, multiwave_window_end};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategicAssignment {
    EconomyFirst,
    MilitaryFirst,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StrategicOpeningConfig {
    pub assignment: StrategicAssignment,
    pub decision_interval_ticks: u64,
    pub minimum_posture_hold_ticks: u64,
    pub max_records: usize,
    /// Opt-in ordinary-ground factory offers through the existing job executor.
    #[serde(skip_serializing_if = "supply_disabled")]
    pub feasible_supply: bool,
    /// Explicit parent permission to defer quiet-asset reinforcements for one legal Raid.
    #[serde(skip_serializing_if = "supply_disabled")]
    pub selective_commitment: bool,
    /// Permit economic work after prepared buildings are ready, while preserving
    /// unsubmitted mandatory production in lifetime authorization accounting.
    #[serde(skip_serializing_if = "supply_disabled")]
    pub bootstrap_economy: bool,
    #[serde(skip_serializing_if = "supply_disabled")]
    pub whole_job_allocation: bool,
    /// Opt-in versioned doctrine actuation; the MiniBAR host restricts this to schema 2.
    #[serde(skip_serializing_if = "supply_disabled")]
    pub doctrine_actuation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cash_backed_authorization: Option<crate::budget_funding::CashBackedAuthorizationConfig>,
    /// Optional greedy posture selector, scoped to this Strategy controller.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posture_policy: Option<DensePolicy>,
}
impl Default for StrategicOpeningConfig {
    fn default() -> Self {
        Self {
            assignment: StrategicAssignment::EconomyFirst,
            decision_interval_ticks: 150,
            minimum_posture_hold_ticks: 300,
            max_records: 256,
            feasible_supply: false,
            selective_commitment: false,
            bootstrap_economy: false,
            whole_job_allocation: false,
            doctrine_actuation: false,
            cash_backed_authorization: None,
            posture_policy: None,
        }
    }
}
fn supply_disabled(value: &bool) -> bool {
    !*value
}
impl StrategicOpeningConfig {
    pub fn validate(&self) -> Result<(), CoreError> {
        if let Some(funding) = &self.cash_backed_authorization {
            funding.validate()?;
        }
        if let Some(model) = &self.posture_policy {
            if model.feature_schema == crate::strategy_policy_v3::SCHEMA {
                if !self.doctrine_actuation { return Err(CoreError::InvalidInput); }
                crate::strategy_policy_v3::validate_model(model)?;
            } else {
                if self.doctrine_actuation { return Err(CoreError::InvalidInput); }
                strategy_policy::validate_model(model)?;
            }
        } else if self.doctrine_actuation {
            return Err(CoreError::InvalidInput);
        }
        if !(1..=9000).contains(&self.decision_interval_ticks)
            || self.minimum_posture_hold_ticks > 90000
            || !(1..=4096).contains(&self.max_records)
            || (self.selective_commitment && !self.feasible_supply)
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategicPosture {
    ExpandEconomy,
    ReinforceDefense,
    ApplyPressure,
    RecoverEnergy,
    SiegePush,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroCategory {
    Economy,
    Military,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CategoryAmounts {
    pub economy: ResourceAmount,
    pub military: ResourceAmount,
}
impl CategoryAmounts {
    pub fn total(self) -> ResourceAmount {
        self.economy.plus(self.military)
    }
    pub fn get(self, category: MacroCategory) -> ResourceAmount {
        match category {
            MacroCategory::Economy => self.economy,
            MacroCategory::Military => self.military,
        }
    }
    fn get_mut(&mut self, category: MacroCategory) -> &mut ResourceAmount {
        match category {
            MacroCategory::Economy => &mut self.economy,
            MacroCategory::Military => &mut self.military,
        }
    }
}

/// Only current legal actor observations and actual subordinate/ledger feedback.
/// A missing quantity is deliberately not a fabricated zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BootstrapEconomyInput {
    pub construction_ready: bool,
    /// Source cost of mandatory jobs not yet submitted. Authorization capacity,
    /// not cash, spend, native completion or a new ledger reservation.
    pub unreserved_cost: ResourceAmount,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategicInput {
    pub tick: Tick,
    pub horizon: Tick,
    pub stocks: ResourceAmount,
    pub net_energy_flow: f64,
    pub lifetime_limit: ResourceAmount,
    pub lifetime_used: ResourceAmount,
    pub baseline_charge: Option<ResourceAmount>,
    pub category_charges: Option<CategoryAmounts>,
    pub bootstrap_ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bootstrap_economy: Option<BootstrapEconomyInput>,
    pub defense_shortfall: Option<f64>,
    pub raid_shortfall: Option<f64>,
    pub visible_opportunity: bool,
    pub urgent_defense: bool,
    pub anonymous_contacts: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategicReason {
    Assignment,
    DefenseShortfall,
    VisibleOpportunity,
    EnergyStress,
    LearnedPolicy,
    MinimumHold,
    NotDue,
    BootstrapIncomplete,
    BootstrapEconomy,
    UnknownFeedback,
    UnknownAccounting,
    Expired,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategicIntent {
    pub epoch: u64,
    pub revision: u64,
    pub posture: StrategicPosture,
    pub reason: StrategicReason,
    pub valid_until: Tick,
    pub defense_priority: u8,
    pub raid_priority: u8,
    pub defense_demand_multiplier: f64,
    pub raid_demand_multiplier: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doctrine_action: Option<usize>,
    pub caps: CategoryAmounts,
}
impl StrategicIntent {
    pub fn validate(&self, tick: Tick) -> Result<(), CoreError> {
        if self.epoch == 0
            || self.revision == 0
            || self.defense_priority >= 220
            || self.raid_priority >= 220
            || !self.defense_demand_multiplier.is_finite()
            || self.defense_demand_multiplier <= 0.
            || !self.raid_demand_multiplier.is_finite()
            || self.raid_demand_multiplier <= 0.
            || self.doctrine_action.is_some_and(|action| doctrine_posture(action) != Some(self.posture))
            || !self.caps.economy.valid()
            || !self.caps.military.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        if tick >= self.valid_until {
            return Err(CoreError::Expired);
        }
        Ok(())
    }
}

fn doctrine_posture(action: usize) -> Option<StrategicPosture> {
    [StrategicPosture::ExpandEconomy, StrategicPosture::ReinforceDefense,
     StrategicPosture::ApplyPressure, StrategicPosture::SiegePush,
     StrategicPosture::RecoverEnergy].get(action).copied()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionOutcome {
    Decided,
    Maintained,
    Deferred,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategicDecision {
    pub tick: Tick,
    pub outcome: DecisionOutcome,
    pub reason: StrategicReason,
    pub intent: Option<StrategicIntent>,
    pub input: StrategicInput,
    pub charges: CategoryAmounts,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<StrategyPolicyDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub multiwave_demand: Option<MultiwaveDemand>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionReason {
    NoIntent,
    BootstrapIncomplete,
    UnknownFeedback,
    UnknownAccounting,
    CategoryCap,
    LifetimeLimit,
    Expired,
    StaleDecision,
    InvalidInput,
    ConflictingJob,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionOutcome {
    Admitted { epoch: u64 },
    AlreadyAdmitted { epoch: u64 },
    Deferred { reason: AdmissionReason },
}
impl AdmissionOutcome {
    pub fn allowed(&self) -> bool {
        !matches!(self, Self::Deferred { .. })
    }
}
#[derive(Clone, Debug)]
struct Charge {
    category: MacroCategory,
    full_cost: ResourceAmount,
    charged: ResourceAmount,
    known: bool,
    epoch: u64,
}

#[derive(Clone)]
pub struct StrategicController {
    config: StrategicOpeningConfig,
    multiwave_demand_only: Option<DemandOnly>,
    intent: Option<StrategicIntent>,
    records: Vec<StrategicDecision>,
    truncated: bool,
    jobs: BTreeMap<JobId, Charge>,
    last_tick: Option<Tick>,
    decision_tick: Option<Tick>,
    posture_since: Option<Tick>,
    lifetime_limit: Option<ResourceAmount>,
    horizon: Option<Tick>,
    baseline_charge: ResourceAmount,
    bootstrap_economy_active: bool,
    full_bootstrap_seen: bool,
    funding_revision: u64,
    funding_authorization: Option<AuthorizationId>,
    funding_expiry: Option<Tick>,
    blocked: Option<AdmissionReason>,
    accounting_revision: u64,
    pending_mandatory: ResourceAmount,
    actor_observations_v2: Option<(Tick, strategy_policy::StrategyActorObservationsV2)>,
    actor_observations_v3: Option<(Tick, crate::strategy_policy_v3::StrategyActorObservationsV3)>,
    active_doctrine: Option<usize>,
    reactive_selection: Option<(Tick, usize)>,
    exact_posture_probe: Option<(Tick, usize, bool)>,
    raid_probe_demand: Option<(Tick, f64)>,
}
impl StrategicController {
    pub fn new(config: StrategicOpeningConfig) -> Result<Self, CoreError> {
        config.validate()?;
        Ok(Self {
            config,
            multiwave_demand_only: None,
            intent: None,
            records: vec![],
            truncated: false,
            jobs: BTreeMap::new(),
            last_tick: None,
            decision_tick: None,
            posture_since: None,
            lifetime_limit: None,
            horizon: None,
            baseline_charge: ResourceAmount::default(),
            bootstrap_economy_active: false,
            full_bootstrap_seen: false,
            funding_revision: 0,
            funding_authorization: None,
            funding_expiry: None,
            blocked: Some(AdmissionReason::NoIntent),
            accounting_revision: 1,
            pending_mandatory: ResourceAmount::default(),
            actor_observations_v2: None,
            actor_observations_v3: None,
            active_doctrine: None,
            reactive_selection: None,
            exact_posture_probe: None,
            raid_probe_demand: None,
        })
    }
    pub fn intent(&self) -> Option<&StrategicIntent> {
        self.intent.as_ref()
    }
    pub fn active_doctrine(&self) -> Option<usize> { self.intent.as_ref()?.doctrine_action }
    /// Supply a single actor-derived preference for this decision tick. Existing
    /// masks, emergency handling and admission checks remain authoritative.
    pub fn set_reactive_selection(&mut self, tick: Tick, action: usize) -> Result<(), CoreError> {
        if action >= 5 || self.last_tick.is_some_and(|last| tick < last)
            || !self.config.doctrine_actuation
            || !self.config.posture_policy.as_ref().is_some_and(|model|
                model.feature_schema == crate::strategy_policy_v3::SCHEMA)
        {
            return Err(CoreError::InvalidInput);
        }
        self.reactive_selection = Some((tick, action));
        Ok(())
    }
    /// Bind actor-visible v2 observations to this exact decision tick.
    pub fn set_actor_observations_v2(&mut self, tick: Tick, observations: strategy_policy::StrategyActorObservationsV2) -> Result<(), CoreError> {
        observations.validate(tick)?;
        self.actor_observations_v2 = Some((tick, observations));
        Ok(())
    }
    pub fn set_actor_observations_v3(&mut self, tick: Tick, observations: crate::strategy_policy_v3::StrategyActorObservationsV3) -> Result<(), CoreError> {
        observations.v2.validate(tick)?;
        self.actor_observations_v3 = Some((tick, observations));
        Ok(())
    }
    /// Keep budget caps, priorities, and posture scripted. Only Operations
    /// may consume the bounded demand projection returned by this controller.
    pub fn enable_multiwave_demand_only(&mut self, probe: Option<(Tick, usize)>) -> Result<(), CoreError> {
        if self.config.doctrine_actuation || self.last_tick.is_some()
            || self.multiwave_demand_only.is_some()
            || self.exact_posture_probe.is_some()
            || probe.is_some_and(|(tick, action)| {
                action >= strategy_policy::ACTION_COUNT || multiwave_window_end(tick).is_none()
            })
        {
            return Err(CoreError::InvalidInput);
        }
        if self.config.posture_policy.is_none() {
            self.config.posture_policy = Some(strategy_policy::identity_model()?);
        }
        let mut mode = DemandOnly::default();
        mode.probe = probe;
        self.multiwave_demand_only = Some(mode);
        Ok(())
    }
    /// Instrument one exact-tick choice without changing readiness or legality.
    pub fn enable_full_posture_probe(&mut self, tick: Tick, action: usize) -> Result<(), CoreError> {
        self.set_exact_posture_probe(tick, action, false)
    }
    /// Compare one narrow raid demand choice against the full-posture probe.
    pub fn enable_raid_demand_probe(&mut self, tick: Tick, action: usize) -> Result<(), CoreError> {
        self.set_exact_posture_probe(tick, action, true)
    }
    fn set_exact_posture_probe(&mut self, tick: Tick, action: usize, raid_only: bool) -> Result<(), CoreError> {
        if self.config.doctrine_actuation || self.last_tick.is_some()
            || self.multiwave_demand_only.is_some()
            || self.exact_posture_probe.is_some()
            || self.config.posture_policy.is_none()
            || action >= strategy_policy::ACTION_COUNT
            || multiwave_window_end(tick).is_none()
        {
            return Err(CoreError::InvalidInput);
        }
        self.exact_posture_probe = Some((tick, action, raid_only));
        Ok(())
    }
    pub fn multiwave_demand(&self, tick: Tick) -> Option<MultiwaveDemand> {
        if let Some((expires, raid_multiplier)) = self.raid_probe_demand
            && tick < expires
        {
            return Some(MultiwaveDemand {
                expires,
                defense_multiplier: self.intent.as_ref()?.defense_demand_multiplier,
                raid_multiplier,
            });
        }
        self.multiwave_demand_only.as_ref()?.active(tick)
    }
    pub fn records(&self) -> &[StrategicDecision] {
        &self.records
    }
    pub fn records_truncated(&self) -> bool {
        self.truncated
    }
    pub fn current_charges(&self) -> CategoryAmounts {
        let mut charges = CategoryAmounts::default();
        for job in self.jobs.values() {
            let slot = charges.get_mut(job.category);
            *slot = slot.plus(job.charged);
        }
        charges
    }

    pub fn current_lifetime_limit(&self) -> Option<ResourceAmount> {
        self.lifetime_limit
    }
    pub fn funding_revision(&self) -> u64 {
        self.funding_revision
    }

    /// Bind permission growth to the original exclusive root grant. This is
    /// explicit adapter setup, not an action offered to a learned policy.
    pub fn bind_funding_authorization(
        &mut self,
        ledger: &crate::BudgetLedger,
        authorization: AuthorizationId,
    ) -> Result<(), CoreError> {
        if self.config.cash_backed_authorization.is_none() {
            return Err(CoreError::InvalidInput);
        }
        let snapshot = ledger
            .funding_snapshot(authorization)
            .ok_or(CoreError::Missing)?;
        let horizon = self.horizon.ok_or(CoreError::Missing)?;
        if self.lifetime_limit != Some(snapshot.limit)
            || snapshot.expires < horizon
            || self
                .funding_expiry
                .is_some_and(|expires| expires != snapshot.expires)
            || snapshot.revision != self.funding_revision
            || self
                .funding_authorization
                .is_some_and(|id| id != authorization)
            || (self.funding_authorization.is_none() && snapshot.revision != 0)
        {
            return Err(CoreError::ConflictingRevision);
        }
        self.funding_authorization = Some(authorization);
        self.funding_expiry = Some(snapshot.expires);
        Ok(())
    }

    /// Amend this episode's exclusive root grant without replacing its spend
    /// history. Both objects validate before either changes; commits have no
    /// callbacks or fallible work beyond allocation failure of ordinary storage.
    pub fn apply_funded_authorization(
        &mut self,
        ledger: &mut crate::BudgetLedger,
        request: &crate::budget_funding::FundingIncrease,
        now: Tick,
    ) -> Result<bool, CoreError> {
        let config = self
            .config
            .cash_backed_authorization
            .as_ref()
            .ok_or(CoreError::InvalidInput)?;
        if self.funding_authorization != Some(request.authorization) {
            return Err(CoreError::ConflictingRevision);
        }
        let horizon = self.horizon.ok_or(CoreError::Missing)?;
        if now >= horizon {
            return Err(CoreError::Expired);
        }
        if request.observed_tick != now || self.last_tick.is_some_and(|last| now < last) {
            return Err(CoreError::StaleRevision);
        }
        let snapshot = ledger
            .funding_snapshot(request.authorization)
            .ok_or(CoreError::Missing)?;
        if self.funding_expiry != Some(snapshot.expires) {
            return Err(CoreError::ConflictingRevision);
        }
        if request.revision == self.funding_revision
            && snapshot.latest == Some(*request)
            && self.lifetime_limit == Some(request.limit)
        {
            return Ok(false);
        }
        if Some(request.revision) != self.funding_revision.checked_add(1)
            || snapshot.revision != self.funding_revision
            || self.lifetime_limit != Some(request.previous_limit)
            || self.jobs.values().any(|job| !job.known)
        {
            return Err(CoreError::ConflictingRevision);
        }
        if snapshot
            .latest
            .is_some_and(|last| now.0.saturating_sub(last.observed_tick.0) < config.interval_ticks)
        {
            return Err(CoreError::StaleRevision);
        }
        if !request.limit.valid()
            || request.limit.metal > config.max_limit.metal
            || request.limit.energy > config.max_limit.energy
            || (request.limit.metal > request.previous_limit.metal
                && request.limit.metal - request.previous_limit.metal
                    < config.minimum_increment.metal)
            || (request.limit.energy > request.previous_limit.energy
                && request.limit.energy - request.previous_limit.energy
                    < config.minimum_increment.energy)
        {
            return Err(CoreError::InvalidInput);
        }
        ledger.validate_funding_increase(request, now)?;
        ledger.commit_funding_increase(*request);
        self.lifetime_limit = Some(request.limit);
        self.funding_revision = request.revision;
        self.last_tick = Some(now);
        self.blocked = Some(AdmissionReason::StaleDecision);
        self.decision_tick = None;
        Ok(true)
    }
    pub fn decide(&mut self, input: StrategicInput) -> Result<StrategicDecision, CoreError> {
        self.decide_inner(input, None)
    }

    /// Isolated rollout entry point. Production decisions use `decide`.
    pub fn decide_sampled(
        &mut self,
        input: StrategicInput,
        uniform_draw: f64,
    ) -> Result<StrategicDecision, CoreError> {
        if !(0.0..1.0).contains(&uniform_draw) || self.config.posture_policy.is_none() {
            return Err(CoreError::InvalidInput);
        }
        self.decide_inner(input, Some(uniform_draw))
    }

    fn decide_inner(
        &mut self,
        input: StrategicInput,
        sample: Option<f64>,
    ) -> Result<StrategicDecision, CoreError> {
        self.bump_accounting_revision()?;
        if self.last_tick.is_some_and(|last| input.tick < last) {
            self.blocked = Some(AdmissionReason::InvalidInput);
            return Err(CoreError::StaleRevision);
        }
        if !valid_input(&input)
            || ((self.multiwave_demand_only.is_some() || self.exact_posture_probe.is_some())
                && input.horizon != Tick(MULTIWAVE_TICKS))
            || (!self.config.bootstrap_economy && input.bootstrap_economy.is_some())
            || self
                .config
                .cash_backed_authorization
                .as_ref()
                .is_some_and(|funding| {
                    input.lifetime_limit.metal > funding.max_limit.metal
                        || input.lifetime_limit.energy > funding.max_limit.energy
                })
            || self
                .lifetime_limit
                .is_some_and(|limit| limit != input.lifetime_limit)
            || self.horizon.is_some_and(|horizon| horizon != input.horizon)
        {
            self.blocked = Some(AdmissionReason::InvalidInput);
            return Err(CoreError::InvalidInput);
        }
        self.last_tick = Some(input.tick);
        let probe = self.exact_posture_probe
            .take_if(|(tick, _, _)| *tick <= input.tick)
            .filter(|(tick, _, _)| *tick == input.tick);
        let reactive = self.reactive_selection
            .take_if(|(tick, _)| *tick <= input.tick)
            .filter(|(tick, _)| *tick == input.tick)
            .map(|(_, action)| action);
        self.lifetime_limit = Some(input.lifetime_limit);
        self.horizon = Some(input.horizon);
        let charges = self.current_charges();
        let pending = input
            .bootstrap_economy
            .as_ref()
            .map_or(ResourceAmount::default(), |proof| proof.unreserved_cost);
        self.pending_mandatory = pending;
        let protected_baseline = input.baseline_charge.map(|base| base.plus(pending));
        let protected_used = input.lifetime_used.plus(pending);
        let early_economy = self.config.bootstrap_economy
            && !input.bootstrap_ready
            && !self.full_bootstrap_seen
            && !input.urgent_defense
            && input
                .bootstrap_economy
                .as_ref()
                .is_some_and(|proof| proof.construction_ready);
        let deferred = if input.tick >= input.horizon {
            Some((StrategicReason::Expired, AdmissionReason::Expired))
        } else if input.baseline_charge.is_none()
            || input.category_charges.is_none()
            // Protect actual baseline charges PLUS explicitly unsubmitted
            // mandatory jobs. Their later dispatch transfers capacity rather
            // than consuming authority already distributed to macro caps.
            || (self.intent.is_some()
                && protected_baseline.is_some_and(|base| !self.baseline_charge.covers(base)))
            || protected_baseline.is_none_or(|base| !base.valid())
            || !protected_used.valid()
            || self.jobs.values().any(|job| !job.known)
            || !input.category_charges.is_some_and(|reported| {
                same_amount(reported.economy, charges.economy)
                    && same_amount(reported.military, charges.military)
            })
            || !input
                .baseline_charge
                .is_some_and(|base| same_amount(base.plus(charges.total()), input.lifetime_used))
            || !input.lifetime_limit.covers(protected_used)
        {
            Some((
                StrategicReason::UnknownAccounting,
                AdmissionReason::UnknownAccounting,
            ))
        } else if input.defense_shortfall.is_none() || input.raid_shortfall.is_none() {
            Some((
                StrategicReason::UnknownFeedback,
                AdmissionReason::UnknownFeedback,
            ))
        } else if !input.bootstrap_ready && !early_economy {
            Some((
                StrategicReason::BootstrapIncomplete,
                AdmissionReason::BootstrapIncomplete,
            ))
        } else {
            None
        };
        if let Some((reason, admission_reason)) = deferred {
            self.raid_probe_demand = None;
            if let Some(mode) = &mut self.multiwave_demand_only {
                mode.revoke();
            }
            self.blocked = Some(admission_reason);
            return Ok(self.record(input, DecisionOutcome::Deferred, reason));
        }
        self.baseline_charge = protected_baseline.ok_or(CoreError::Missing)?;
        self.blocked = None;
        let phase_transition = self.bootstrap_economy_active != early_economy;
        self.bootstrap_economy_active = early_economy;
        self.full_bootstrap_seen |= input.bootstrap_ready;
        let (candidate, mut reason) = if early_economy {
            if input.net_energy_flow < 0. && input.stocks.energy + 8. * input.net_energy_flow < 0. {
                (
                    StrategicPosture::RecoverEnergy,
                    StrategicReason::EnergyStress,
                )
            } else {
                (
                    StrategicPosture::ExpandEconomy,
                    StrategicReason::BootstrapEconomy,
                )
            }
        } else {
            select_posture(&self.config, &input)
        };
        let emergency = input.urgent_defense
            || (candidate == StrategicPosture::RecoverEnergy
                && input.stocks.energy <= (-input.net_energy_flow * 2.).max(1.));
        if emergency {
            self.raid_probe_demand = None;
        }
        if emergency && let Some(mode) = &mut self.multiwave_demand_only {
            mode.revoke();
        }
        let interrupted = emergency
            && self
                .intent
                .as_ref()
                .is_some_and(|intent| intent.posture != candidate);
        let due = phase_transition
            || self.decision_tick.is_none_or(|last| {
                input.tick.0.saturating_sub(last.0) >= self.config.decision_interval_ticks
            });
        if !due && !interrupted {
            return Ok(self.record(input, DecisionOutcome::Maintained, StrategicReason::NotDue));
        }
        let current = self.intent.as_ref().map(|intent| intent.posture);
        let dwell_ticks = self
            .posture_since
            .map_or(0, |since| input.tick.0.saturating_sub(since.0));
        let locked = !emergency
            && !phase_transition
            && current.is_some()
            && dwell_ticks < self.config.minimum_posture_hold_ticks;
        let mut posture = if locked {
            current.unwrap_or(candidate)
        } else {
            candidate
        };
        if posture != candidate {
            reason = StrategicReason::MinimumHold;
        }
        let policy = self
            .config
            .posture_policy
            .as_ref()
            .map(|model| {
                strategy_policy::decide_strategy_action(
                    model,
                    &input,
                    StrategyPolicyContext {
                        current,
                        dwell_ticks,
                        minimum_hold_ticks: self.config.minimum_posture_hold_ticks,
                        baseline: posture,
                        forced: emergency || locked || early_economy
                            || self.multiwave_demand_only.as_ref().is_some_and(|mode| !mode.can_select(input.tick)),
                        selection: if let Some(action) = reactive {
                            StrategySelection::Prefer(action)
                        } else if let Some((_, action, _)) = probe {
                            StrategySelection::Prefer(action)
                        } else {
                            self.multiwave_demand_only.as_ref().map_or(
                                StrategySelection::Model, |mode| mode.selection(input.tick))
                        },
                        observations_v2: self.actor_observations_v2.as_ref()
                            .filter(|(tick, _)| *tick == input.tick).map(|(_, value)| value.clone()),
                        observations_v3: self.actor_observations_v3.as_ref()
                            .filter(|(tick, _)| *tick == input.tick).map(|(_, value)| value.clone()),
                    },
                    sample,
                )
            })
            .transpose();
        let mut policy = match policy {
            Ok(decision) => decision,
            Err(error) => {
                self.blocked = Some(AdmissionReason::InvalidInput);
                return Err(error);
            }
        };
        let previous_doctrine = self.active_doctrine;
        let apply_v3 = self.config.doctrine_actuation && !locked && !early_economy
            && ((reactive.is_some() && !emergency) || self.config.posture_policy.as_ref().is_some_and(|model|
                crate::strategy_policy_v3::anchored_model(model.hidden).is_ok_and(|identity| *model != identity)));
        if let Some(decision) = &mut policy
            && (decision.action != decision.baseline || apply_v3)
            && self.multiwave_demand_only.is_none()
        {
            let selected = if self.config.doctrine_actuation {
                decision.applies_doctrine = true;
                self.active_doctrine = Some(decision.action);
                doctrine_posture(decision.action).ok_or(CoreError::InvalidInput)?
            } else { strategy_policy::POSTURES[decision.action] };
            if probe.is_some_and(|(_, _, raid_only)| raid_only) {
                let wave_end = multiwave_window_end(input.tick).ok_or(CoreError::InvalidInput)?;
                let expires = Tick(input.tick.0 + 300).min(wave_end);
                self.raid_probe_demand = Some((expires, demand_multipliers(selected).1));
            } else {
                posture = selected;
                reason = StrategicReason::LearnedPolicy;
            }
        }
        if self.config.doctrine_actuation && !locked
            && policy.as_ref().is_some_and(|decision| !decision.applies_doctrine) {
            self.active_doctrine = None;
        }
        let changed = self
            .intent
            .as_ref()
            .is_none_or(|old| old.posture != posture || previous_doctrine != self.active_doctrine);
        let epoch = self.intent.as_ref().map_or(Ok(1), |old| {
            old.epoch.checked_add(1).ok_or(CoreError::InvalidInput)
        })?;
        let revision = self.intent.as_ref().map_or(Ok(1), |old| {
            old.revision
                .checked_add(u64::from(changed))
                .ok_or(CoreError::InvalidInput)
        })?;
        let free = input.lifetime_limit.minus(protected_used);
        let (economy_share, defense_priority, raid_priority) = match posture {
            StrategicPosture::ExpandEconomy => (0.75, 120, 80),
            StrategicPosture::ReinforceDefense => (0.25, 200, 100),
            StrategicPosture::ApplyPressure => (0.25, 140, 180),
            StrategicPosture::RecoverEnergy => (1., 180, 60),
            StrategicPosture::SiegePush => (0.25, 140, 180),
        };
        let (mut economy_share, mut defense_priority, mut raid_priority) = (economy_share, defense_priority, raid_priority);
        let (mut defense_demand_multiplier, mut raid_demand_multiplier) = demand_multipliers(posture);
        if let Some(action) = self.active_doctrine {
            let doctrine = crate::strategy_policy_v3::doctrine(action)?;
            economy_share = doctrine.economy_share;
            defense_priority = doctrine.defense_priority;
            raid_priority = doctrine.raid_priority;
            defense_demand_multiplier = doctrine.defense_multiplier;
            raid_demand_multiplier = doctrine.raid_multiplier;
        }
        let caps = CategoryAmounts {
            economy: charges.economy.plus(free.scale(if early_economy {
                1.
            } else {
                economy_share
            })),
            military: charges.military.plus(free.scale(if early_economy {
                0.
            } else {
                1. - economy_share
            })),
        };
        if !input
            .lifetime_limit
            .covers(self.baseline_charge.plus(caps.total()))
        {
            self.blocked = Some(AdmissionReason::UnknownAccounting);
            return Err(CoreError::InvalidInput);
        }
        self.intent = Some(StrategicIntent {
            epoch,
            revision,
            posture,
            reason,
            valid_until: input.horizon,
            defense_priority,
            raid_priority,
            defense_demand_multiplier,
            raid_demand_multiplier,
            doctrine_action: self.active_doctrine,
            caps,
        });
        if let (Some(mode), Some(decision)) = (&mut self.multiwave_demand_only, &policy) {
            mode.accept(decision);
        }
        self.decision_tick = Some(input.tick);
        if changed {
            self.posture_since = Some(input.tick);
        }
        Ok(self.record_with_policy(input, DecisionOutcome::Decided, reason, policy))
    }
    fn new_work_authority(&self, tick: Tick) -> Result<&StrategicIntent, AdmissionReason> {
        if let Some(reason) = self.blocked {
            return Err(reason);
        }
        let intent = self.intent.as_ref().ok_or(AdmissionReason::NoIntent)?;
        if tick >= intent.valid_until {
            return Err(AdmissionReason::Expired);
        }
        if self.last_tick.is_none_or(|last| tick < last)
            || self.decision_tick.is_none_or(|last| {
                tick.0.saturating_sub(last.0) >= self.config.decision_interval_ticks
            })
        {
            return Err(AdmissionReason::StaleDecision);
        }
        Ok(intent)
    }
    /// Read current permission for NEW work without issuing a decision, grant,
    /// reservation or epoch. Existing job identities retain their own fate.
    pub fn available_new_allowance(
        &self,
        category: MacroCategory,
        tick: Tick,
    ) -> Option<ResourceAmount> {
        if self.bootstrap_economy_active && category == MacroCategory::Military {
            return None;
        }
        let intent = self.new_work_authority(tick).ok()?;
        let charges = self.current_charges();
        let used = self.baseline_charge.plus(charges.total());
        let limit = self.lifetime_limit?;
        let cap = intent.caps.get(category);
        if !used.valid() || !limit.covers(used) || !cap.covers(charges.get(category)) {
            return None;
        }
        let category_free = cap.minus(charges.get(category));
        let lifetime_free = limit.minus(used);
        let available = ResourceAmount::new(
            category_free.metal.min(lifetime_free.metal),
            category_free.energy.min(lifetime_free.energy),
        );
        available.valid().then_some(available)
    }
    /// Preflight immediately before the existing ledger reserve. Call `admit`
    /// only after successful reserve/commit/native emission. A later bridge
    /// registration failure cannot erase already emitted work or its charge.
    pub fn check_admission(
        &self,
        job: JobId,
        category: MacroCategory,
        cost: ResourceAmount,
        tick: Tick,
    ) -> AdmissionOutcome {
        let defer = |reason| AdmissionOutcome::Deferred { reason };
        if job.0 == 0 || !cost.valid() || cost == ResourceAmount::default() {
            return defer(AdmissionReason::InvalidInput);
        }
        if let Some(old) = self.jobs.get(&job) {
            return if old.category == category && old.full_cost == cost {
                AdmissionOutcome::AlreadyAdmitted { epoch: old.epoch }
            } else {
                defer(AdmissionReason::ConflictingJob)
            };
        }
        let intent = match self.new_work_authority(tick) {
            Ok(intent) => intent,
            Err(reason) => return defer(reason),
        };
        if self.bootstrap_economy_active && category == MacroCategory::Military {
            return defer(AdmissionReason::BootstrapIncomplete);
        }
        let charges = self.current_charges();
        if !intent
            .caps
            .get(category)
            .covers(charges.get(category).plus(cost))
        {
            return defer(AdmissionReason::CategoryCap);
        }
        if !self.lifetime_limit.is_some_and(|limit| {
            limit.covers(self.baseline_charge.plus(charges.total()).plus(cost))
        }) {
            return defer(AdmissionReason::LifetimeLimit);
        }
        AdmissionOutcome::Admitted {
            epoch: intent.epoch,
        }
    }
    pub fn admit(
        &mut self,
        job: JobId,
        category: MacroCategory,
        cost: ResourceAmount,
        tick: Tick,
    ) -> AdmissionOutcome {
        let outcome = self.check_admission(job, category, cost, tick);
        if let AdmissionOutcome::Admitted { epoch } = outcome {
            if self.bump_accounting_revision().is_err() {
                return AdmissionOutcome::Deferred {
                    reason: AdmissionReason::InvalidInput,
                };
            }
            self.jobs.insert(
                job,
                Charge {
                    category,
                    full_cost: cost,
                    charged: cost,
                    known: true,
                    epoch,
                },
            );
        }
        outcome
    }
    /// `Some` is the exact charge AFTER the original ledger reconciles the job:
    /// full held cost for live/completed/unresolved work, actual retained spend
    /// for canceled/rejected/lost work. `None` conservatively restores the full
    /// original hold and blocks all new work until a fresh coherent decision.
    pub fn reconcile_charge(
        &mut self,
        job: JobId,
        ledger_charge: Option<ResourceAmount>,
    ) -> Result<(), CoreError> {
        self.bump_accounting_revision()?;
        let Some(record) = self.jobs.get_mut(&job) else {
            self.blocked = Some(AdmissionReason::UnknownAccounting);
            return Err(CoreError::Missing);
        };
        if let Some(charge) = ledger_charge {
            if !charge.valid() || !record.full_cost.covers(charge) {
                record.charged = record.full_cost;
                record.known = false;
                self.blocked = Some(AdmissionReason::UnknownAccounting);
                return Err(CoreError::InvalidInput);
            }
            record.charged = charge;
            record.known = true;
        } else {
            record.charged = record.full_cost;
            record.known = false;
            self.blocked = Some(AdmissionReason::UnknownAccounting);
        }
        Ok(())
    }
    fn record(
        &mut self,
        input: StrategicInput,
        outcome: DecisionOutcome,
        reason: StrategicReason,
    ) -> StrategicDecision {
        self.record_with_policy(input, outcome, reason, None)
    }

    fn record_with_policy(
        &mut self,
        input: StrategicInput,
        outcome: DecisionOutcome,
        reason: StrategicReason,
        policy: Option<StrategyPolicyDecision>,
    ) -> StrategicDecision {
        let decision = StrategicDecision {
            tick: input.tick,
            outcome,
            reason,
            intent: self.intent.clone(),
            multiwave_demand: self.multiwave_demand(input.tick),
            input,
            charges: self.current_charges(),
            policy,
        };
        if self.records.len() < self.config.max_records {
            self.records.push(decision.clone());
        } else {
            self.truncated = true;
        }
        decision
    }
}

fn same_amount(a: ResourceAmount, b: ResourceAmount) -> bool {
    a.covers(b) && b.covers(a)
}
fn valid_input(input: &StrategicInput) -> bool {
    input.horizon.0 > 0
        && input.stocks.valid()
        && input.net_energy_flow.is_finite()
        && input.lifetime_limit.valid()
        && input.lifetime_used.valid()
        && input.baseline_charge.is_none_or(ResourceAmount::valid)
        && input
            .bootstrap_economy
            .as_ref()
            .is_none_or(|proof| proof.unreserved_cost.valid())
        && input
            .category_charges
            .is_none_or(|c| c.economy.valid() && c.military.valid())
        && [input.defense_shortfall, input.raid_shortfall]
            .into_iter()
            .all(|v| v.is_none_or(|n| n.is_finite() && n >= 0.))
}
fn select_posture(
    config: &StrategicOpeningConfig,
    input: &StrategicInput,
) -> (StrategicPosture, StrategicReason) {
    if input.urgent_defense {
        return (
            StrategicPosture::ReinforceDefense,
            StrategicReason::DefenseShortfall,
        );
    }
    // Match the opening host's eight-second streaming-cash forecast. Stored
    // energy can fund temporary outflow without forcing an economic posture.
    if input.net_energy_flow < 0. && input.stocks.energy + 8. * input.net_energy_flow < 0. {
        return (
            StrategicPosture::RecoverEnergy,
            StrategicReason::EnergyStress,
        );
    }
    if input
        .defense_shortfall
        .is_some_and(|shortfall| shortfall > 0.)
    {
        return (
            StrategicPosture::ReinforceDefense,
            StrategicReason::DefenseShortfall,
        );
    }
    if input.visible_opportunity
        && (config.assignment == StrategicAssignment::MilitaryFirst
            || input.raid_shortfall.is_some_and(|shortfall| shortfall > 0.))
    {
        return (
            StrategicPosture::ApplyPressure,
            StrategicReason::VisibleOpportunity,
        );
    }
    match config.assignment {
        StrategicAssignment::EconomyFirst => {
            (StrategicPosture::ExpandEconomy, StrategicReason::Assignment)
        }
        StrategicAssignment::MilitaryFirst => (
            StrategicPosture::ReinforceDefense,
            StrategicReason::Assignment,
        ),
    }
}

impl StrategicController {
    fn bump_accounting_revision(&mut self) -> Result<(), CoreError> {
        self.accounting_revision = self
            .accounting_revision
            .checked_add(1)
            .ok_or(CoreError::InvalidInput)?;
        Ok(())
    }
    pub fn whole_job_enabled(&self) -> bool {
        self.config.whole_job_allocation
    }
    /// Reconcile only the paid/held versus unsubmitted mandatory partition.
    /// The protected total and every source of new-work authority stay fixed.
    /// Host supplies fresh known accounting only on its skipped-refresh path.
    pub fn reconcile_mandatory_partition(
        &mut self,
        paid_baseline: Option<ResourceAmount>,
        pending: Option<ResourceAmount>,
    ) -> Result<bool, CoreError> {
        if !self.config.whole_job_allocation || self.intent.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        let (Some(paid_baseline), Some(pending)) = (paid_baseline, pending) else {
            return Err(CoreError::MissingPrerequisite);
        };
        let protected = paid_baseline.plus(pending);
        if !paid_baseline.valid()
            || !pending.valid()
            || !protected.valid()
            || protected != self.baseline_charge
        {
            return Err(CoreError::InvalidInput);
        }
        // Original mandatory jobs move pending -> held once. A reversed or
        // repriced partition needs an ordinary parent decision, never this seam.
        if pending.metal > self.pending_mandatory.metal
            || pending.energy > self.pending_mandatory.energy
        {
            return Err(CoreError::StaleRevision);
        }
        if pending == self.pending_mandatory {
            return Ok(false);
        }
        self.bump_accounting_revision()?;
        self.pending_mandatory = pending;
        Ok(true)
    }

    pub fn whole_job_frame(
        &self,
        tick: Tick,
        snapshot_revision: u64,
        catalog_revision: u64,
        catalog_hash: [u8; 32],
        grant: &crate::Authorization,
    ) -> Result<crate::whole_job_allocation::QuoteFrame, CoreError> {
        if !self.config.whole_job_allocation
            || snapshot_revision == 0
            || catalog_revision == 0
            || catalog_hash == [0; 32]
            || grant.id.0 == 0
            || Some(grant.limit) != self.lifetime_limit
            || self.horizon.is_none_or(|horizon| grant.expires < horizon)
            || self
                .funding_expiry
                .is_some_and(|expires| expires != grant.expires)
            || self.funding_authorization.is_some_and(|id| id != grant.id)
        {
            return Err(CoreError::InvalidInput);
        }
        let intent = self
            .new_work_authority(tick)
            .map_err(|_| CoreError::InvalidInput)?;
        Ok(crate::whole_job_allocation::QuoteFrame {
            tick,
            snapshot_revision,
            charge_version: self.accounting_revision,
            intent_epoch: intent.epoch,
            intent_revision: intent.revision,
            catalog_revision,
            catalog_hash,
            authorization: grant.id,
            expires: grant.expires,
        })
    }
    pub fn whole_job_input(
        &self,
        frame: crate::whole_job_allocation::QuoteFrame,
        pending: ResourceAmount,
        products: Vec<crate::whole_job_allocation::SourceProduct>,
        demands: Vec<crate::whole_job_allocation::Demand>,
        feedback: [crate::whole_job_allocation::QuoteFeedback; 2],
    ) -> Result<crate::whole_job_allocation::AllocationInput, CoreError> {
        use crate::whole_job_allocation::*;
        let grant = crate::Authorization {
            id: frame.authorization,
            limit: self.lifetime_limit.ok_or(CoreError::Missing)?,
            expires: frame.expires,
        };
        if self.whole_job_frame(
            frame.tick,
            frame.snapshot_revision,
            frame.catalog_revision,
            frame.catalog_hash,
            &grant,
        )? != frame
            || pending != self.pending_mandatory
            || !self.baseline_charge.covers(pending)
        {
            return Err(CoreError::StaleRevision);
        }
        let intent = self
            .new_work_authority(frame.tick)
            .map_err(|_| CoreError::InvalidInput)?;
        if self.bootstrap_economy_active
            && (demands
                .iter()
                .any(|d| d.category == MacroCategory::Military)
                || !feedback[1].quotes.is_empty())
        {
            return Err(CoreError::InvalidInput);
        }
        let priorities = match intent.posture {
            StrategicPosture::ExpandEconomy | StrategicPosture::RecoverEnergy => [2, 1],
            StrategicPosture::ReinforceDefense | StrategicPosture::ApplyPressure | StrategicPosture::SiegePush => [1, 2],
        };
        Ok(AllocationInput {
            enabled: true,
            frame,
            limit: grant.limit,
            baseline: self.baseline_charge.minus(pending),
            pending_mandatory: pending,
            charges: self.current_charges(),
            caps: intent.caps,
            priorities,
            catalog_revision: frame.catalog_revision,
            catalog_hash: frame.catalog_hash,
            products,
            demands,
            feedback,
        })
    }
    /// Validate against authoritative current controller state, then prepare the
    /// exact cached policy plan. Call on a staged controller in the Host batch.
    /// All failure paths leave caps/jobs/clock unchanged.
    pub fn admit_whole_job(
        &mut self,
        input: &crate::whole_job_allocation::AllocationInput,
        key: &crate::whole_job_allocation::QuoteKey,
        job: JobId,
    ) -> Result<crate::whole_job_allocation::AllocationDecision, CoreError> {
        use crate::whole_job_allocation::*;
        let authoritative = self.whole_job_input(
            input.frame,
            input.pending_mandatory,
            input.products.clone(),
            input.demands.clone(),
            input.feedback.clone(),
        )?;
        if &authoritative != input {
            return Err(CoreError::StaleRevision);
        }
        let mut snapshot = AdmissionSnapshot::from_input(input);
        snapshot.jobs = self.jobs.keys().copied().collect();
        let book = prepare_quote_book(input)?;
        let plan = book.executable_exact(key)?;
        let receipt = plan.receipt().clone();
        let transfer = receipt.transfer.as_ref().ok_or(CoreError::InvalidInput)?;
        let category = transfer.receiver;
        let cost = transfer.quote.cost;
        let epoch = self.intent.as_ref().ok_or(CoreError::Missing)?.epoch;
        let delta = plan.prepare_admission(&snapshot, job)?;
        let mut after_jobs = self.jobs.clone();
        after_jobs.insert(
            job,
            Charge {
                category,
                full_cost: cost,
                charged: cost,
                known: true,
                epoch,
            },
        );
        let after = delta.after();
        let caps = after.caps;
        let version = after.frame.charge_version;
        // No fallible operation follows: job charge and cap transfer together.
        self.jobs = after_jobs;
        self.intent.as_mut().expect("validated above").caps = caps;
        self.accounting_revision = version;
        Ok(receipt)
    }
}

#[cfg(test)]
mod mandatory_partition_accounting_tests {
    use super::*;
    fn native_partition_controller() -> (StrategicController, crate::Authorization) {
        let mut controller = StrategicController::new(StrategicOpeningConfig {
            assignment: StrategicAssignment::MilitaryFirst,
            bootstrap_economy: true,
            whole_job_allocation: true,
            feasible_supply: true,
            cash_backed_authorization: Some(crate::budget_funding::CashBackedAuthorizationConfig {
                max_limit: ResourceAmount::new(6000., 100000.),
                interval_ticks: 150,
                minimum_increment: ResourceAmount::new(25., 250.),
                max_records: 128,
            }),
            ..Default::default()
        })
        .unwrap();
        controller
            .decide(StrategicInput {
                tick: Tick(4254),
                horizon: Tick(9000),
                stocks: ResourceAmount::new(0.13337518617, 1206.50674638),
                net_energy_flow: 115.80000114,
                lifetime_limit: ResourceAmount::new(2200., 100000.),
                lifetime_used: ResourceAmount::new(1555., 5050.),
                baseline_charge: Some(ResourceAmount::new(1555., 5050.)),
                category_charges: Some(Default::default()),
                bootstrap_ready: false,
                bootstrap_economy: Some(BootstrapEconomyInput {
                    construction_ready: true,
                    unreserved_cost: ResourceAmount::new(108., 1800.),
                }),
                defense_shortfall: Some(210.),
                raid_shortfall: Some(0.),
                visible_opportunity: false,
                urgent_defense: false,
                anonymous_contacts: 0,
            })
            .unwrap();
        let grant = crate::Authorization {
            id: AuthorizationId(1),
            limit: ResourceAmount::new(2200., 100000.),
            expires: Tick(9001),
        };
        let mut ledger = crate::BudgetLedger::default();
        ledger.grant(grant.clone()).unwrap();
        controller
            .bind_funding_authorization(&ledger, grant.id)
            .unwrap();
        assert!(
            controller
                .admit(
                    JobId(99),
                    MacroCategory::Economy,
                    ResourceAmount::new(50., 500.),
                    Tick(4254)
                )
                .allowed()
        );
        (controller, grant)
    }
    fn immutable_authority(c: &StrategicController) -> serde_json::Value {
        serde_json::json!({"config":c.config,"intent":c.intent,"records":c.records,"truncated":c.truncated,"last_tick":c.last_tick,"decision_tick":c.decision_tick,"posture_since":c.posture_since,"limit":c.lifetime_limit,"horizon":c.horizon,"protected_baseline":c.baseline_charge,"bootstrap_active":c.bootstrap_economy_active,"full_bootstrap_seen":c.full_bootstrap_seen,"funding_revision":c.funding_revision,"funding_authorization":c.funding_authorization,"funding_expiry":c.funding_expiry,"blocked":c.blocked,"jobs":c.jobs.iter().map(|(id,j)|(id,j.category,j.full_cost,j.charged,j.known,j.epoch)).collect::<Vec<_>>(),"charges":c.current_charges()})
    }
    #[test]
    fn conserves_native_partition_and_every_authority_clock_with_stale_quote_invalidation() {
        let (mut c, grant) = native_partition_controller();
        let frozen = immutable_authority(&c);
        let version = c.accounting_revision;
        let old = c
            .whole_job_frame(Tick(4308), 1, 1, [1; 32], &grant)
            .unwrap();
        assert_eq!(
            c.reconcile_mandatory_partition(
                Some(ResourceAmount::new(1609., 5950.)),
                Some(ResourceAmount::new(54., 900.))
            ),
            Ok(true)
        );
        assert_eq!(immutable_authority(&c), frozen);
        assert_eq!(c.accounting_revision, version + 1);
        assert_eq!(c.pending_mandatory, ResourceAmount::new(54., 900.));
        assert_eq!(
            c.whole_job_input(
                old,
                ResourceAmount::new(108., 1800.),
                vec![],
                vec![],
                [
                    crate::whole_job_allocation::QuoteFeedback::unknown(),
                    crate::whole_job_allocation::QuoteFeedback::unknown()
                ]
            ),
            Err(CoreError::StaleRevision)
        );
        let fresh = c
            .whole_job_frame(Tick(4320), 2, 1, [1; 32], &grant)
            .unwrap();
        let view = c
            .whole_job_input(
                fresh,
                ResourceAmount::new(54., 900.),
                vec![],
                vec![],
                [
                    crate::whole_job_allocation::QuoteFeedback::unknown(),
                    crate::whole_job_allocation::QuoteFeedback::unknown(),
                ],
            )
            .unwrap();
        assert_eq!(view.baseline, ResourceAmount::new(1609., 5950.));
        assert_eq!(
            view.baseline.plus(view.pending_mandatory),
            ResourceAmount::new(1663., 6850.)
        );
        for _ in 0..100 {
            assert_eq!(
                c.reconcile_mandatory_partition(
                    Some(ResourceAmount::new(1609., 5950.)),
                    Some(ResourceAmount::new(54., 900.))
                ),
                Ok(false)
            );
        }
        assert_eq!(c.accounting_revision, version + 1);
        assert_eq!(immutable_authority(&c), frozen);
        assert!(
            c.available_new_allowance(MacroCategory::Economy, Tick(4403))
                .is_some()
        );
        assert!(
            c.available_new_allowance(MacroCategory::Economy, Tick(4404))
                .is_none(),
            "reconciliation cannot renew decision freshness"
        );
    }
    #[test]
    fn unknown_changed_protection_partial_cancel_and_reversed_facts_fail_without_mutation() {
        let (mut c, _) = native_partition_controller();
        let tests = [
            (None, Some(ResourceAmount::new(54., 900.))),
            (Some(ResourceAmount::new(1609., 5950.)), None),
            (
                Some(ResourceAmount::new(f64::NAN, 5950.)),
                Some(ResourceAmount::new(54., 900.)),
            ),
            (
                Some(ResourceAmount::new(1610., 5950.)),
                Some(ResourceAmount::new(54., 900.)),
            ),
            (
                Some(ResourceAmount::new(1608., 5950.)),
                Some(ResourceAmount::new(54., 900.)),
            ),
            (
                Some(ResourceAmount::new(1609., 5951.)),
                Some(ResourceAmount::new(54., 900.)),
            ),
            (
                Some(ResourceAmount::new(1501., 4150.)),
                Some(ResourceAmount::new(162., 2700.)),
            ),
        ];
        for (paid, pending) in tests {
            let frozen = immutable_authority(&c);
            let before = (c.pending_mandatory, c.accounting_revision);
            assert!(c.reconcile_mandatory_partition(paid, pending).is_err());
            assert_eq!(immutable_authority(&c), frozen);
            assert_eq!((c.pending_mandatory, c.accounting_revision), before);
        }
        c.reconcile_mandatory_partition(
            Some(ResourceAmount::new(1609., 5950.)),
            Some(ResourceAmount::new(54., 900.)),
        )
        .unwrap();
        let frozen = immutable_authority(&c);
        let before = (c.pending_mandatory, c.accounting_revision);
        assert_eq!(
            c.reconcile_mandatory_partition(
                Some(ResourceAmount::new(1555., 5050.)),
                Some(ResourceAmount::new(108., 1800.))
            ),
            Err(CoreError::StaleRevision)
        );
        assert_eq!(immutable_authority(&c), frozen);
        assert_eq!((c.pending_mandatory, c.accounting_revision), before);
    }
    #[test]
    fn original_grant_expiry_and_componentwise_funding_limits_survive_transfer() {
        let (mut c, grant) = native_partition_controller();
        let before = immutable_authority(&c);
        c.reconcile_mandatory_partition(
            Some(ResourceAmount::new(1663., 6850.)),
            Some(ResourceAmount::default()),
        )
        .unwrap();
        assert_eq!(immutable_authority(&c), before);
        assert_eq!(
            c.whole_job_frame(Tick(4320), 2, 1, [2; 32], &grant)
                .unwrap()
                .expires,
            Tick(9001)
        );
        let short = crate::Authorization {
            expires: Tick(8999),
            ..grant
        };
        assert!(
            c.whole_job_frame(Tick(4320), 2, 1, [2; 32], &short)
                .is_err()
        );
        assert!(
            c.whole_job_frame(Tick(9000), 2, 1, [2; 32], &grant)
                .is_err()
        );
    }
    #[test]
    fn one_ulp_reversed_pending_with_exact_protected_sum_is_refused() {
        for energy in [false, true] {
            let (mut c, _) = native_partition_controller();
            let old = c.pending_mandatory;
            let mut pending = old;
            if energy {
                pending.energy = pending.energy.next_up();
            } else {
                pending.metal = pending.metal.next_up();
            }
            let paid = c.baseline_charge.minus(pending);
            assert_eq!(
                paid.plus(pending),
                c.baseline_charge,
                "floating protected sum is EXACT, so this isolates the reverse-partition guard"
            );
            assert!(
                old.covers(pending),
                "existing general budget EPS deliberately accepts this; the new seam must be stricter"
            );
            let frozen = immutable_authority(&c);
            let version = c.accounting_revision;
            assert_eq!(
                c.reconcile_mandatory_partition(Some(paid), Some(pending)),
                Err(CoreError::StaleRevision)
            );
            assert_eq!(c.pending_mandatory, old);
            assert_eq!(c.accounting_revision, version);
            assert_eq!(immutable_authority(&c), frozen);
        }
    }
    #[test]
    fn revision_overflow_and_off_or_uninitialized_authority_cannot_partially_change_state() {
        let (mut c, _) = native_partition_controller();
        c.accounting_revision = u64::MAX;
        let before = immutable_authority(&c);
        let pending = c.pending_mandatory;
        assert_eq!(
            c.reconcile_mandatory_partition(
                Some(ResourceAmount::new(1609., 5950.)),
                Some(ResourceAmount::new(54., 900.))
            ),
            Err(CoreError::InvalidInput)
        );
        assert_eq!(c.pending_mandatory, pending);
        assert_eq!(c.accounting_revision, u64::MAX);
        assert_eq!(immutable_authority(&c), before);
        c.config.whole_job_allocation = false;
        let before = immutable_authority(&c);
        assert_eq!(
            c.reconcile_mandatory_partition(
                Some(ResourceAmount::new(1555., 5050.)),
                Some(ResourceAmount::new(108., 1800.))
            ),
            Err(CoreError::AuthorityViolation)
        );
        assert_eq!(immutable_authority(&c), before);
        let mut fresh = StrategicController::new(StrategicOpeningConfig {
            whole_job_allocation: true,
            feasible_supply: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(
            fresh.reconcile_mandatory_partition(
                Some(ResourceAmount::default()),
                Some(ResourceAmount::default())
            ),
            Err(CoreError::AuthorityViolation)
        );
    }
}
