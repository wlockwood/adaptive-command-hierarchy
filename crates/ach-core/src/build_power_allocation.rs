//! Pure, actor-legal advisory build-power allocation across competing work.
//!
//! Coordinates idle/non-primary builders across construction assists, repairs,
//! disclosed reclaim opportunities, and factory production queue handoffs using
//! marginal useful build power minus travel, streaming [`CashFlow`] budgets,
//! assistant saturation, anti-thrash dwell/hysteresis, and bounded temporary
//! build-priority leases via [`TemporaryBuildPriority`].
//!
//! Authorization reserves are NEVER treated as spendable native cash or upfront
//! payment: native affordability relies strictly on observed `CashFlow`.

use crate::build_priority::{
    BuildPriorityCandidate, BuildPriorityChange, BuildPriorityProjectStatus, BuildPriorityReason,
    TemporaryBuildPriority,
};
use crate::opening::ConstructionId;
use crate::opening_policy::CashFlow;
use crate::{BuilderWorkKind, CoreError, ResourceAmount, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Tunable policy parameters for advisory build-power allocation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationConfig {
    /// Horizon (seconds) over which marginal useful work is evaluated against travel.
    pub horizon_seconds: f64,
    /// Diminishing-returns decay per existing assistant: factor = 1 / (1 + k * decay).
    pub saturation_decay: f64,
    /// Default hard assistant limit per target when a candidate does not specify one.
    pub default_max_assistants: usize,
    /// Minimum dwell ticks before non-emergency preemption of a valid held assignment.
    pub min_dwell_ticks: u64,
    /// Multiplicative score ratio required to switch after dwell expires.
    pub retarget_hysteresis: f64,
    /// Upper bound on simultaneous temporary high-priority builders (clamped to Core limit).
    pub max_high_priority_builders: usize,
    /// When >= 2 eligible active builders exist, keep at least one at ordinary priority.
    pub reserve_ordinary_builder: bool,
    /// Weight added per urgency level (`1.0 + urgency * urgent_weight`).
    pub urgent_weight: f64,
    /// Base priority multiplier for active unit repairs.
    pub repair_weight: f64,
    /// Base priority multiplier for lawful reclaim, boosted further under starvation.
    pub reclaim_weight: f64,
    /// Multiplier applied to reclaim when metal or energy is starving.
    pub starvation_reclaim_boost: f64,
    /// Relative weight for factory production queue handoff compared to primary builds.
    pub queue_handoff_weight: f64,
    /// Weight per second of one-way travel penalty in score denominator.
    pub travel_penalty_per_second: f64,
}

impl Default for AllocationConfig {
    fn default() -> Self {
        Self {
            horizon_seconds: 8.0,
            saturation_decay: 0.65,
            default_max_assistants: 3,
            min_dwell_ticks: 45,
            retarget_hysteresis: 1.25,
            max_high_priority_builders: TemporaryBuildPriority::MAX_BUILDERS,
            reserve_ordinary_builder: true,
            urgent_weight: 2.5,
            repair_weight: 1.15,
            reclaim_weight: 0.85,
            starvation_reclaim_boost: 2.4,
            queue_handoff_weight: 0.75,
            travel_penalty_per_second: 0.25,
        }
    }
}

/// Economic context for one advisory allocation pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationEconomy {
    pub stocks: ResourceAmount,
    pub income_per_second: ResourceAmount,
    pub upkeep_per_second: ResourceAmount,
    pub committed_per_second: ResourceAmount,
    pub capacity: ResourceAmount,
    /// Native repair resource multiplier (BAR-derived baseline is zero; legacy may declare 1/1).
    pub repair_cost_factor: ResourceAmount,
    /// Audit-only authorization reserve currently held by the team. NEVER treated as
    /// spendable native cash or upfront payment credit in affordability checks.
    pub authorized_reserve: ResourceAmount,
}

impl AllocationEconomy {
    pub fn cash_flow(&self) -> CashFlow {
        CashFlow {
            stocks: self.stocks,
            income_per_second: self.income_per_second,
            upkeep_per_second: self.upkeep_per_second,
            committed_per_second: self.committed_per_second,
        }
    }
}

/// Builder capability and current runtime state observed by the actor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuilderAgentSpec {
    pub builder: UnitId,
    pub build_power: f64,
    pub speed: f64,
    pub alive: bool,
    pub active: bool,
    pub busy_primary: bool,
    pub safe_origin: bool,
    pub current_project: Option<ConstructionId>,
    pub currently_working: bool,
}

/// Canonical identifier of a competing work item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WorkId {
    Assist {
        target: UnitId,
        project: ConstructionId,
    },
    Repair {
        target: UnitId,
    },
    Reclaim {
        target: UnitId,
    },
    ProductionHandoff {
        producer: UnitId,
    },
}

impl WorkId {
    pub fn to_builder_work_kind(self) -> BuilderWorkKind {
        match self {
            Self::Assist { target, .. } => BuilderWorkKind::Assist { target },
            Self::Repair { target } => BuilderWorkKind::Repair { target },
            Self::Reclaim { target } => BuilderWorkKind::Reclaim { target },
            Self::ProductionHandoff { producer } => BuilderWorkKind::Assist { target: producer },
        }
    }
}

/// Candidate work specification for allocation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum WorkDetail {
    Assist {
        target: UnitId,
        project: ConstructionId,
        status: BuildPriorityProjectStatus,
        progress: f64,
        /// Remaining build-time/work units on this frame.
        remaining_work: f64,
        /// Resource rate spent per unit of build power per second.
        cost_per_power: ResourceAmount,
        existing_assistants: usize,
        max_assistants: Option<usize>,
        urgency: u8,
    },
    Repair {
        target: UnitId,
        /// Fraction in `[0.0, 1.0)`. Units >= 1.0 are already whole.
        health_fraction: f64,
        /// Nominal work/value of repairing to full health.
        remaining_work: f64,
        /// Full unit resource cost used with `repair_cost_factor`.
        full_cost: ResourceAmount,
        build_time: f64,
        existing_assistants: usize,
        max_assistants: Option<usize>,
        urgency: u8,
    },
    Reclaim {
        target: UnitId,
        recoverable: ResourceAmount,
        estimated_work: f64,
        disclosed: bool,
        urgency: u8,
    },
    ProductionHandoff {
        producer: UnitId,
        /// Queued production work awaiting assistant build power.
        queued_work: f64,
        /// Resource rate per unit of build power per second.
        cost_per_power: ResourceAmount,
        existing_assistants: usize,
        max_assistants: Option<usize>,
        urgency: u8,
    },
}

/// One candidate work item plus per-builder travel/safety facts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkOffer {
    pub detail: WorkDetail,
    pub owned: bool,
    pub live: bool,
    /// Fallback route safety if builder-specific entry is absent.
    pub default_safe: bool,
    /// Fallback one-way travel time (seconds) if builder-specific entry is absent.
    pub default_travel_seconds: f64,
    pub safe_by_builder: BTreeMap<UnitId, bool>,
    pub travel_seconds_by_builder: BTreeMap<UnitId, f64>,
}

impl WorkOffer {
    pub fn id(&self) -> WorkId {
        match &self.detail {
            WorkDetail::Assist {
                target, project, ..
            } => WorkId::Assist {
                target: *target,
                project: *project,
            },
            WorkDetail::Repair { target, .. } => WorkId::Repair { target: *target },
            WorkDetail::Reclaim { target, .. } => WorkId::Reclaim { target: *target },
            WorkDetail::ProductionHandoff { producer, .. } => WorkId::ProductionHandoff {
                producer: *producer,
            },
        }
    }

    pub fn urgency(&self) -> u8 {
        match &self.detail {
            WorkDetail::Assist { urgency, .. }
            | WorkDetail::Repair { urgency, .. }
            | WorkDetail::Reclaim { urgency, .. }
            | WorkDetail::ProductionHandoff { urgency, .. } => *urgency,
        }
    }

    fn safe_for(&self, builder: UnitId) -> bool {
        self.safe_by_builder
            .get(&builder)
            .copied()
            .unwrap_or(self.default_safe)
    }

    fn travel_for(&self, builder: UnitId) -> f64 {
        self.travel_seconds_by_builder
            .get(&builder)
            .copied()
            .unwrap_or(self.default_travel_seconds)
    }
}

/// Full input bundle to [`BuildPowerAllocator::plan`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationInput {
    pub tick: Tick,
    pub limit: Tick,
    pub economy: AllocationEconomy,
    pub builders: Vec<BuilderAgentSpec>,
    pub offers: Vec<WorkOffer>,
}

/// Explicit diagnostic reason explaining why a builder received no work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationIdleReason {
    LostOrInactive,
    BusyPrimary,
    InvalidCapability,
    OriginUnsafe,
    EnergyStarved,
    MetalStarved,
    AssistantSaturated,
    TravelTooLong,
    WorkAlreadyCovered,
    UnsafeRoute,
    HeadroomFull,
    NoCandidates,
}

/// Planned assignment for one builder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlannedWork {
    pub builder: UnitId,
    pub work: WorkId,
    pub command: BuilderWorkKind,
    pub marginal_effective_power: f64,
    pub marginal_useful_work: f64,
    pub travel_seconds: f64,
    pub estimated_drain_per_second: ResourceAmount,
    pub score: f64,
    pub high_priority: bool,
    pub kept_by_hysteresis: bool,
    pub reason: String,
}

/// Idle diagnostic record for an unassigned builder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuilderIdleDiagnostic {
    pub builder: UnitId,
    pub reason: AllocationIdleReason,
    pub detail: String,
}

/// Advisory allocation output for one tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationPlan {
    pub tick: Tick,
    pub assignments: BTreeMap<UnitId, PlannedWork>,
    pub idle_builders: BTreeMap<UnitId, BuilderIdleDiagnostic>,
    pub priority_changes: Vec<BuildPriorityChange>,
    pub projected_additional_demand: ResourceAmount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeldAssignment {
    work: WorkId,
    assigned_tick: Tick,
}

#[derive(Clone, Debug)]
struct EvaluatedCandidate {
    builder: UnitId,
    offer_idx: usize,
    work: WorkId,
    urgency: u8,
    marginal_effective_power: f64,
    marginal_useful_work: f64,
    travel_seconds: f64,
    drain_per_second: ResourceAmount,
    reclaim_expected: ResourceAmount,
    score: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RejectKind {
    EnergyStarved,
    MetalStarved,
    AssistantSaturated,
    TravelTooLong,
    WorkCovered,
    UnsafeRoute,
    HeadroomFull,
    InactiveOrInvalid,
}

/// Stateful advisory allocator preserving anti-thrash dwell memory and bounded
/// temporary high-priority leases across ticks.
#[derive(Debug, Default)]
pub struct BuildPowerAllocator {
    config: AllocationConfig,
    held: BTreeMap<UnitId, HeldAssignment>,
    leased_projects: BTreeMap<UnitId, (ConstructionId, Tick)>,
    priority: TemporaryBuildPriority,
    last_tick: Option<Tick>,
}

impl BuildPowerAllocator {
    pub fn new(config: AllocationConfig) -> Result<Self, CoreError> {
        validate_config(&config)?;
        Ok(Self {
            config,
            held: BTreeMap::new(),
            leased_projects: BTreeMap::new(),
            priority: TemporaryBuildPriority::default(),
            last_tick: None,
        })
    }

    pub fn config(&self) -> &AllocationConfig {
        &self.config
    }

    /// Compute one deterministic allocation plan. Stale/repeated/invalid ticks or
    /// conflicting inputs fail closed cleanly without mutating internal state.
    pub fn plan(&mut self, input: &AllocationInput) -> Result<AllocationPlan, CoreError> {
        validate_input(input)?;
        if self.last_tick.is_some_and(|prev| input.tick <= prev) {
            return Err(CoreError::InvalidInput);
        }

        // Index builders deterministically and detect duplicates before mutating state.
        let mut builders = BTreeMap::new();
        for b in &input.builders {
            if builders.insert(b.builder, b).is_some() {
                return Err(CoreError::ConflictingRevision);
            }
        }
        // Index offers deterministically and detect duplicates before mutating state.
        let mut offers_by_id = BTreeMap::new();
        for (idx, offer) in input.offers.iter().enumerate() {
            let id = offer.id();
            if offers_by_id.insert(id, idx).is_some() {
                return Err(CoreError::ConflictingRevision);
            }
        }

        let mut idle_builders = BTreeMap::new();
        let mut eligible = Vec::new();
        for (&id, &spec) in &builders {
            if !spec.alive || !spec.active {
                idle_builders.insert(
                    id,
                    BuilderIdleDiagnostic {
                        builder: id,
                        reason: AllocationIdleReason::LostOrInactive,
                        detail: "builder is lost, dead, or inactive".into(),
                    },
                );
            } else if spec.busy_primary {
                idle_builders.insert(
                    id,
                    BuilderIdleDiagnostic {
                        builder: id,
                        reason: AllocationIdleReason::BusyPrimary,
                        detail: "builder owns an active primary construction lease".into(),
                    },
                );
            } else if !spec.safe_origin {
                idle_builders.insert(
                    id,
                    BuilderIdleDiagnostic {
                        builder: id,
                        reason: AllocationIdleReason::OriginUnsafe,
                        detail: "builder current position is inside threat envelope".into(),
                    },
                );
            } else if !spec.build_power.is_finite() || spec.build_power <= 0.0 {
                idle_builders.insert(
                    id,
                    BuilderIdleDiagnostic {
                        builder: id,
                        reason: AllocationIdleReason::InvalidCapability,
                        detail: "builder has zero or non-finite build power".into(),
                    },
                );
            } else {
                eligible.push(id);
            }
        }

        // Per-target accumulators seeded with already-present external assistants.
        let mut assistant_counts: BTreeMap<WorkId, usize> = BTreeMap::new();
        let mut covered_work: BTreeMap<WorkId, f64> = BTreeMap::new();
        for offer in &input.offers {
            let id = offer.id();
            let base_assistants = match &offer.detail {
                WorkDetail::Assist {
                    existing_assistants,
                    ..
                }
                | WorkDetail::Repair {
                    existing_assistants,
                    ..
                }
                | WorkDetail::ProductionHandoff {
                    existing_assistants,
                    ..
                } => *existing_assistants,
                WorkDetail::Reclaim { .. } => 0,
            };
            assistant_counts.insert(id, base_assistants);
            covered_work.insert(id, 0.0);
        }

        // IMPORTANT: Authorization reserves are NEVER added to stocks or income_per_second.
        let mut running_cash = input.economy.cash_flow();
        let mut projected_additional_demand = ResourceAmount::default();
        let mut reclaimed_headroom_used = ResourceAmount::default();
        let mut assignments: BTreeMap<UnitId, PlannedWork> = BTreeMap::new();
        let mut unassigned: BTreeSet<UnitId> = eligible.iter().copied().collect();
        let mut rejection_notes: BTreeMap<UnitId, RejectKind> = BTreeMap::new();

        // Phase 1: Anti-thrash dwell/hysteresis retention check for previously assigned builders.
        for &builder_id in &eligible {
            let Some(prev) = self.held.get(&builder_id).copied() else {
                continue;
            };
            let Some(&offer_idx) = offers_by_id.get(&prev.work) else {
                continue;
            };
            let offer = &input.offers[offer_idx];
            let spec = builders[&builder_id];
            let eval = match self.evaluate_pair(
                spec,
                offer_idx,
                offer,
                &input.economy,
                &running_cash,
                &reclaimed_headroom_used,
                &assistant_counts,
                &covered_work,
            )? {
                Ok(e) => e,
                Err(_) => continue,
            };

            // Determine best competing option for this builder under current budget.
            let mut best_alt: Option<EvaluatedCandidate> = None;
            for (idx, alt_offer) in input.offers.iter().enumerate() {
                if alt_offer.id() == prev.work {
                    continue;
                }
                if let Ok(cand) = self.evaluate_pair(
                    spec,
                    idx,
                    alt_offer,
                    &input.economy,
                    &running_cash,
                    &reclaimed_headroom_used,
                    &assistant_counts,
                    &covered_work,
                )? && best_alt.as_ref().is_none_or(|b| better_candidate(&cand, b))
                {
                    best_alt = Some(cand);
                }
            }

            let elapsed = input.tick.0.saturating_sub(prev.assigned_tick.0);
            let displaced_by_emergency = best_alt
                .as_ref()
                .is_some_and(|alt| alt.urgency > eval.urgency && alt.urgency >= 2);
            let displaced_by_hysteresis = elapsed >= self.config.min_dwell_ticks
                && best_alt
                    .as_ref()
                    .is_some_and(|alt| alt.score >= eval.score * self.config.retarget_hysteresis);

            if !displaced_by_emergency && !displaced_by_hysteresis {
                commit_choice(
                    &eval,
                    true,
                    "retained prior assignment under dwell/hysteresis stability",
                    &mut running_cash,
                    &mut projected_additional_demand,
                    &mut reclaimed_headroom_used,
                    &mut assistant_counts,
                    &mut covered_work,
                    &mut assignments,
                    &mut unassigned,
                )?;
            }
        }

        // Phase 2: Iterative global best-marginal assignment over remaining builders.
        loop {
            if unassigned.is_empty() {
                break;
            }
            let mut best_global: Option<EvaluatedCandidate> = None;
            for &builder_id in &unassigned {
                let spec = builders[&builder_id];
                for (idx, offer) in input.offers.iter().enumerate() {
                    match self.evaluate_pair(
                        spec,
                        idx,
                        offer,
                        &input.economy,
                        &running_cash,
                        &reclaimed_headroom_used,
                        &assistant_counts,
                        &covered_work,
                    )? {
                        Ok(cand) => {
                            if best_global
                                .as_ref()
                                .is_none_or(|b| better_candidate(&cand, b))
                            {
                                best_global = Some(cand);
                            }
                        }
                        Err(reason) => {
                            rejection_notes
                                .entry(builder_id)
                                .and_modify(|prev| *prev = more_informative_reject(*prev, reason))
                                .or_insert(reason);
                        }
                    }
                }
            }

            let Some(winner) = best_global else {
                break;
            };
            let is_kept = self
                .held
                .get(&winner.builder)
                .is_some_and(|prev| prev.work == winner.work);
            commit_choice(
                &winner,
                is_kept,
                describe_choice(&input.offers[winner.offer_idx]),
                &mut running_cash,
                &mut projected_additional_demand,
                &mut reclaimed_headroom_used,
                &mut assistant_counts,
                &mut covered_work,
                &mut assignments,
                &mut unassigned,
            )?;
        }

        // Update anti-thrash dwell table for next tick.
        let mut next_held = BTreeMap::new();
        for (&builder_id, planned) in &assignments {
            let assigned_tick = match self.held.get(&builder_id) {
                Some(prev) if prev.work == planned.work => prev.assigned_tick,
                _ => input.tick,
            };
            next_held.insert(
                builder_id,
                HeldAssignment {
                    work: planned.work,
                    assigned_tick,
                },
            );
        }
        // Populate idle diagnostics for eligible builders that could not be matched.
        for builder_id in unassigned {
            let reason = if input.offers.is_empty() {
                AllocationIdleReason::NoCandidates
            } else {
                match rejection_notes.get(&builder_id).copied() {
                    Some(RejectKind::EnergyStarved) => AllocationIdleReason::EnergyStarved,
                    Some(RejectKind::MetalStarved) => AllocationIdleReason::MetalStarved,
                    Some(RejectKind::AssistantSaturated) => {
                        AllocationIdleReason::AssistantSaturated
                    }
                    Some(RejectKind::TravelTooLong) => AllocationIdleReason::TravelTooLong,
                    Some(RejectKind::WorkCovered) => AllocationIdleReason::WorkAlreadyCovered,
                    Some(RejectKind::UnsafeRoute) => AllocationIdleReason::UnsafeRoute,
                    Some(RejectKind::HeadroomFull) => AllocationIdleReason::HeadroomFull,
                    Some(RejectKind::InactiveOrInvalid) | None => {
                        AllocationIdleReason::NoCandidates
                    }
                }
            };
            idle_builders.insert(
                builder_id,
                BuilderIdleDiagnostic {
                    builder: builder_id,
                    reason,
                    detail: format!("unassigned: {reason:?}"),
                },
            );
        }

        // Phase 3: Reconcile bounded temporary build priority leases without promoting
        // every builder when multiple eligible builders exist.
        let priority_changes = self.reconcile_priorities(
            input,
            &builders,
            &offers_by_id,
            &eligible,
            &mut assignments,
        )?;

        self.held = next_held;
        self.last_tick = Some(input.tick);

        Ok(AllocationPlan {
            tick: input.tick,
            assignments,
            idle_builders,
            priority_changes,
            projected_additional_demand,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_pair(
        &self,
        spec: &BuilderAgentSpec,
        offer_idx: usize,
        offer: &WorkOffer,
        economy: &AllocationEconomy,
        running_cash: &CashFlow,
        reclaimed_headroom_used: &ResourceAmount,
        assistant_counts: &BTreeMap<WorkId, usize>,
        covered_work: &BTreeMap<WorkId, f64>,
    ) -> Result<Result<EvaluatedCandidate, RejectKind>, CoreError> {
        let id = offer.id();
        if !offer.live || !offer.owned {
            // Disclosed reclaim is neutral world salvage (`owned == false` is normal),
            // whereas Assist/Repair/ProductionHandoff must be owned and live.
            if !matches!(offer.detail, WorkDetail::Reclaim { .. }) {
                return Ok(Err(RejectKind::InactiveOrInvalid));
            } else if !offer.live {
                return Ok(Err(RejectKind::InactiveOrInvalid));
            }
        }
        if !offer.safe_for(spec.builder) {
            return Ok(Err(RejectKind::UnsafeRoute));
        }

        let travel = offer.travel_for(spec.builder);
        if !travel.is_finite() || travel < 0.0 {
            return Err(CoreError::InvalidInput);
        }
        let work_window = (self.config.horizon_seconds - travel).max(0.0);
        if work_window <= 0.0 {
            return Ok(Err(RejectKind::TravelTooLong));
        }

        let current_assistants = assistant_counts.get(&id).copied().unwrap_or(0);
        let already_covered = covered_work.get(&id).copied().unwrap_or(0.0);

        let (eff_power, remaining_work, drain, reclaim_expected, base_value) = match &offer.detail {
            WorkDetail::Assist {
                status,
                progress,
                remaining_work,
                cost_per_power,
                max_assistants,
                ..
            } => {
                if *status != BuildPriorityProjectStatus::Active || *progress >= 1.0 {
                    return Ok(Err(RejectKind::InactiveOrInvalid));
                }
                let max_a = max_assistants.unwrap_or(self.config.default_max_assistants);
                if current_assistants >= max_a {
                    return Ok(Err(RejectKind::AssistantSaturated));
                }
                let eta = 1.0 / (1.0 + self.config.saturation_decay * current_assistants as f64);
                let eff_p = spec.build_power * eta;
                let rem = (*remaining_work - already_covered).max(0.0);
                if rem <= 1e-6 {
                    return Ok(Err(RejectKind::WorkCovered));
                }
                let drain = cost_per_power.scale(eff_p);
                (eff_p, rem, drain, ResourceAmount::default(), 1.0)
            }
            WorkDetail::Repair {
                health_fraction,
                remaining_work,
                full_cost,
                build_time,
                max_assistants,
                ..
            } => {
                if *health_fraction >= 1.0 || *build_time <= 0.0 || self.config.repair_weight <= 0.0
                {
                    return Ok(Err(RejectKind::InactiveOrInvalid));
                }
                let max_a = max_assistants.unwrap_or(self.config.default_max_assistants);
                if current_assistants >= max_a {
                    return Ok(Err(RejectKind::AssistantSaturated));
                }
                let eta = 1.0 / (1.0 + self.config.saturation_decay * current_assistants as f64);
                let eff_p = spec.build_power * eta;
                let rem = (*remaining_work - already_covered).max(0.0);
                if rem <= 1e-6 {
                    return Ok(Err(RejectKind::WorkCovered));
                }
                let rate = eff_p / *build_time;
                let drain = ResourceAmount::new(
                    full_cost.metal * rate * economy.repair_cost_factor.metal,
                    full_cost.energy * rate * economy.repair_cost_factor.energy,
                );
                let severity_boost = 1.0 + (1.0 - *health_fraction);
                (
                    eff_p,
                    rem,
                    drain,
                    ResourceAmount::default(),
                    self.config.repair_weight * severity_boost,
                )
            }
            WorkDetail::Reclaim {
                recoverable,
                estimated_work,
                disclosed,
                ..
            } => {
                if !*disclosed
                    || (recoverable.metal <= 0.0 && recoverable.energy <= 0.0)
                    || self.config.reclaim_weight <= 0.0
                {
                    return Ok(Err(RejectKind::InactiveOrInvalid));
                }
                if current_assistants >= 1 {
                    return Ok(Err(RejectKind::AssistantSaturated));
                }
                let spare_m = (economy.capacity.metal - economy.stocks.metal).max(0.0);
                let spare_e = (economy.capacity.energy - economy.stocks.energy).max(0.0);
                let pos_net_m = (economy.income_per_second.metal
                    - economy.upkeep_per_second.metal
                    - economy.committed_per_second.metal)
                    .max(0.0);
                let pos_net_e = (economy.income_per_second.energy
                    - economy.upkeep_per_second.energy
                    - economy.committed_per_second.energy)
                    .max(0.0);
                let window = travel.max(1.0);
                let avail_m =
                    (spare_m - pos_net_m * window - reclaimed_headroom_used.metal).max(0.0);
                let avail_e =
                    (spare_e - pos_net_e * window - reclaimed_headroom_used.energy).max(0.0);
                if recoverable.metal > avail_m + 1e-7 || recoverable.energy > avail_e + 1e-7 {
                    return Ok(Err(RejectKind::HeadroomFull));
                }
                let rem = (*estimated_work - already_covered).max(0.0);
                if rem <= 1e-6 {
                    return Ok(Err(RejectKind::WorkCovered));
                }
                let starving_e = running_cash.stocks.energy < 25.0
                    || (running_cash.income_per_second.energy
                        < running_cash.upkeep_per_second.energy
                            + running_cash.committed_per_second.energy);
                let starving_m = running_cash.stocks.metal < 15.0
                    || (running_cash.income_per_second.metal
                        < running_cash.upkeep_per_second.metal
                            + running_cash.committed_per_second.metal);
                let helps_starved = (starving_e && recoverable.energy > 0.0)
                    || (starving_m && recoverable.metal > 0.0);
                let weight = if helps_starved {
                    self.config.reclaim_weight * self.config.starvation_reclaim_boost
                } else {
                    self.config.reclaim_weight
                };
                (
                    spec.build_power,
                    rem,
                    ResourceAmount::default(),
                    *recoverable,
                    weight,
                )
            }
            WorkDetail::ProductionHandoff {
                queued_work,
                cost_per_power,
                max_assistants,
                ..
            } => {
                if self.config.queue_handoff_weight <= 0.0 {
                    return Ok(Err(RejectKind::InactiveOrInvalid));
                }
                let max_a = max_assistants.unwrap_or(self.config.default_max_assistants);
                if current_assistants >= max_a {
                    return Ok(Err(RejectKind::AssistantSaturated));
                }
                let eta = 1.0 / (1.0 + self.config.saturation_decay * current_assistants as f64);
                let eff_p = spec.build_power * eta;
                let rem = (*queued_work - already_covered).max(0.0);
                if rem <= 1e-6 {
                    return Ok(Err(RejectKind::WorkCovered));
                }
                let drain = cost_per_power.scale(eff_p);
                (
                    eff_p,
                    rem,
                    drain,
                    ResourceAmount::default(),
                    self.config.queue_handoff_weight,
                )
            }
        };

        // Affordability uses strict streaming CashFlow ONLY; authorized_reserve never credits native cash.
        if drain != ResourceAmount::default() && !running_cash.can_start(drain, 1.0)? {
            let energy_ok = check_single_channel(
                running_cash.stocks.energy,
                running_cash.income_per_second.energy,
                running_cash.upkeep_per_second.energy,
                running_cash.committed_per_second.energy,
                drain.energy,
                1.0,
            );
            return Ok(Err(if !energy_ok {
                RejectKind::EnergyStarved
            } else {
                RejectKind::MetalStarved
            }));
        }

        let useful_work = remaining_work.min(eff_power * work_window);
        if useful_work <= 1e-6 {
            return Ok(Err(RejectKind::WorkCovered));
        }

        let urgency_mult = 1.0 + f64::from(offer.urgency()) * self.config.urgent_weight;
        let travel_denom = 1.0 + travel * self.config.travel_penalty_per_second;
        let score = (useful_work * base_value * urgency_mult) / travel_denom;
        if !score.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        if score <= 0.0 {
            return Ok(Err(RejectKind::InactiveOrInvalid));
        }

        Ok(Ok(EvaluatedCandidate {
            builder: spec.builder,
            offer_idx,
            work: id,
            urgency: offer.urgency(),
            marginal_effective_power: eff_power,
            marginal_useful_work: useful_work,
            travel_seconds: travel,
            drain_per_second: drain,
            reclaim_expected,
            score,
        }))
    }

    fn reconcile_priorities(
        &mut self,
        input: &AllocationInput,
        builders: &BTreeMap<UnitId, &BuilderAgentSpec>,
        offers_by_id: &BTreeMap<WorkId, usize>,
        _eligible: &[UnitId],
        assignments: &mut BTreeMap<UnitId, PlannedWork>,
    ) -> Result<Vec<BuildPriorityChange>, CoreError> {
        let live_active_count = builders.values().filter(|b| b.alive && b.active).count();
        let cap = if self.config.reserve_ordinary_builder && live_active_count >= 2 {
            self.config
                .max_high_priority_builders
                .min(TemporaryBuildPriority::MAX_BUILDERS)
                .min(live_active_count.saturating_sub(1))
        } else {
            self.config
                .max_high_priority_builders
                .min(TemporaryBuildPriority::MAX_BUILDERS)
        };

        // Rank all live active builders (both assigned assistants and busy primaries)
        // with urgent active construction projects so total high-priority promotions
        // strictly respect `cap` and `reserve_ordinary_builder`.
        let mut ranked_promotions: Vec<(u8, u8, u64, UnitId)> = Vec::new();
        for (&builder_id, spec) in builders {
            if !spec.alive || !spec.active || !spec.safe_origin {
                continue;
            }
            if let Some(planned) = assignments.get(&builder_id)
                && let WorkId::Assist { project, .. } = planned.work
                && let Some(&idx) = offers_by_id.get(&planned.work)
                && let WorkDetail::Assist {
                    status, urgency, ..
                } = &input.offers[idx].detail
                && *urgency > 0
                && *status == BuildPriorityProjectStatus::Active
            {
                let already_leased = self
                    .leased_projects
                    .get(&builder_id)
                    .is_some_and(|&(p, exp)| p == project && input.tick < exp);
                ranked_promotions.push((
                    *urgency,
                    u8::from(already_leased),
                    planned.score.to_bits(),
                    builder_id,
                ));
            } else if spec.busy_primary
                && let Some(project) = spec.current_project
            {
                for offer in &input.offers {
                    if let WorkDetail::Assist {
                        project: p_id,
                        status,
                        urgency,
                        ..
                    } = &offer.detail
                        && *p_id == project
                        && *urgency > 0
                        && *status == BuildPriorityProjectStatus::Active
                        && offer.owned
                        && offer.live
                        && offer.safe_for(builder_id)
                    {
                        let already_leased = self
                            .leased_projects
                            .get(&builder_id)
                            .is_some_and(|&(p, exp)| p == project && input.tick < exp);
                        ranked_promotions.push((*urgency, u8::from(already_leased), 0, builder_id));
                        break;
                    }
                }
            }
        }
        ranked_promotions.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then(b.1.cmp(&a.1))
                .then(b.2.cmp(&a.2))
                .then(a.3.cmp(&b.3))
        });
        let allowed_promote: BTreeSet<UnitId> = ranked_promotions
            .into_iter()
            .take(cap)
            .map(|(_, _, _, b)| b)
            .collect();

        // Enforce clamped lease expiries against `input.limit` tracked in `self.leased_projects`.
        let mut expired_by_limit = BTreeSet::new();
        for (&builder_id, &(_, expires)) in &self.leased_projects {
            if input.tick >= expires {
                expired_by_limit.insert(builder_id);
            }
        }

        // Build complete candidate table including terminal states (Complete/Canceled/Lost)
        // for any builder currently active or observed on a construction project.
        let mut prio_candidates = Vec::new();
        for (&builder_id, spec) in builders {
            let assigned_project = assignments.get(&builder_id).and_then(|p| match p.work {
                WorkId::Assist { project, .. } => Some((p.work, project)),
                _ => None,
            });
            let lookup_project = assigned_project
                .map(|(_, pr)| pr)
                .or(spec.current_project)
                .or_else(|| self.leased_projects.get(&builder_id).map(|(pr, _)| *pr));
            let Some(project) = lookup_project else {
                continue;
            };

            let matching_offer = input.offers.iter().find_map(|offer| match &offer.detail {
                WorkDetail::Assist {
                    project: p_id,
                    status,
                    progress,
                    urgency,
                    ..
                } if *p_id == project => Some((offer, *status, *progress, *urgency)),
                _ => None,
            });

            let (owned, live, safe, status, progress, raw_urgency) = match matching_offer {
                Some((offer, status, progress, urgency)) => (
                    offer.owned,
                    offer.live,
                    offer.safe_for(builder_id),
                    status,
                    progress,
                    urgency,
                ),
                None => (
                    false,
                    false,
                    false,
                    BuildPriorityProjectStatus::Lost,
                    0.0,
                    0,
                ),
            };

            let eff_urgency = if expired_by_limit.contains(&builder_id)
                || !allowed_promote.contains(&builder_id)
            {
                0
            } else {
                raw_urgency
            };

            prio_candidates.push(BuildPriorityCandidate {
                builder: builder_id,
                project,
                urgency: eff_urgency,
                owned,
                live: live && spec.alive && spec.active,
                safe: safe && spec.safe_origin,
                current_assignment: assigned_project.is_some()
                    || (spec.busy_primary && spec.current_project == Some(project)),
                status,
                progress,
            });
        }

        let mut changes = self.priority.reconcile(input.tick, &prio_candidates);
        for change in &mut changes {
            if change.high {
                change.expires = change.expires.min(input.limit);
                self.leased_projects
                    .insert(change.builder, (change.project, change.expires));
            } else {
                if expired_by_limit.contains(&change.builder)
                    && matches!(change.reason, BuildPriorityReason::Unsafe)
                {
                    change.reason = BuildPriorityReason::Expired;
                }
                self.leased_projects.remove(&change.builder);
            }
        }

        for (&builder_id, planned) in assignments.iter_mut() {
            if let WorkId::Assist { project, .. } = planned.work {
                planned.high_priority =
                    self.leased_projects
                        .get(&builder_id)
                        .is_some_and(|&(leased_proj, expires)| {
                            leased_proj == project && input.tick < expires
                        });
            }
        }

        Ok(changes)
    }
}

fn check_single_channel(
    stock: f64,
    income: f64,
    upkeep: f64,
    committed: f64,
    additional: f64,
    window: f64,
) -> bool {
    let rem = stock + (income - upkeep - committed - additional) * window;
    rem.is_finite() && rem >= -1e-7
}

fn more_informative_reject(a: RejectKind, b: RejectKind) -> RejectKind {
    fn rank(r: RejectKind) -> u8 {
        match r {
            RejectKind::EnergyStarved => 7,
            RejectKind::MetalStarved => 6,
            RejectKind::AssistantSaturated => 5,
            RejectKind::TravelTooLong => 4,
            RejectKind::WorkCovered => 3,
            RejectKind::HeadroomFull => 2,
            RejectKind::UnsafeRoute => 1,
            RejectKind::InactiveOrInvalid => 0,
        }
    }
    if rank(b) > rank(a) { b } else { a }
}

fn better_candidate(a: &EvaluatedCandidate, b: &EvaluatedCandidate) -> bool {
    match a.score.total_cmp(&b.score) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => {
            (
                std::cmp::Reverse(a.urgency),
                a.travel_seconds,
                a.work,
                a.builder,
            ) < (
                std::cmp::Reverse(b.urgency),
                b.travel_seconds,
                b.work,
                b.builder,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn commit_choice(
    eval: &EvaluatedCandidate,
    kept_by_hysteresis: bool,
    reason: &str,
    running_cash: &mut CashFlow,
    projected_additional_demand: &mut ResourceAmount,
    reclaimed_headroom_used: &mut ResourceAmount,
    assistant_counts: &mut BTreeMap<WorkId, usize>,
    covered_work: &mut BTreeMap<WorkId, f64>,
    assignments: &mut BTreeMap<UnitId, PlannedWork>,
    unassigned: &mut BTreeSet<UnitId>,
) -> Result<(), CoreError> {
    running_cash.committed_per_second = running_cash
        .committed_per_second
        .plus(eval.drain_per_second);
    *projected_additional_demand = projected_additional_demand.plus(eval.drain_per_second);
    *reclaimed_headroom_used = reclaimed_headroom_used.plus(eval.reclaim_expected);
    *assistant_counts.entry(eval.work).or_insert(0) += 1;
    *covered_work.entry(eval.work).or_insert(0.0) += eval.marginal_useful_work;
    unassigned.remove(&eval.builder);
    assignments.insert(
        eval.builder,
        PlannedWork {
            builder: eval.builder,
            work: eval.work,
            command: eval.work.to_builder_work_kind(),
            marginal_effective_power: eval.marginal_effective_power,
            marginal_useful_work: eval.marginal_useful_work,
            travel_seconds: eval.travel_seconds,
            estimated_drain_per_second: eval.drain_per_second,
            score: eval.score,
            high_priority: false,
            kept_by_hysteresis,
            reason: reason.to_string(),
        },
    );
    Ok(())
}

fn describe_choice(offer: &WorkOffer) -> &'static str {
    match offer.detail {
        WorkDetail::Assist { .. } => {
            "assist highest marginal construction value within streaming cash budget"
        }
        WorkDetail::Repair { .. } => "repair damaged owned unit within safety and resource budget",
        WorkDetail::Reclaim { .. } => {
            "reclaim disclosed opportunity fitting spare storage headroom"
        }
        WorkDetail::ProductionHandoff { .. } => {
            "hand off surplus build power to queued factory production"
        }
    }
}

fn validate_config(cfg: &AllocationConfig) -> Result<(), CoreError> {
    if !cfg.horizon_seconds.is_finite()
        || cfg.horizon_seconds <= 0.0
        || !cfg.saturation_decay.is_finite()
        || cfg.saturation_decay < 0.0
        || !cfg.retarget_hysteresis.is_finite()
        || cfg.retarget_hysteresis < 1.0
        || !cfg.urgent_weight.is_finite()
        || cfg.urgent_weight < 0.0
        || !cfg.repair_weight.is_finite()
        || cfg.repair_weight < 0.0
        || !cfg.reclaim_weight.is_finite()
        || cfg.reclaim_weight < 0.0
        || !cfg.starvation_reclaim_boost.is_finite()
        || cfg.starvation_reclaim_boost < 1.0
        || !cfg.queue_handoff_weight.is_finite()
        || cfg.queue_handoff_weight < 0.0
        || !cfg.travel_penalty_per_second.is_finite()
        || cfg.travel_penalty_per_second < 0.0
    {
        return Err(CoreError::InvalidInput);
    }
    Ok(())
}

fn validate_input(input: &AllocationInput) -> Result<(), CoreError> {
    if input.limit <= input.tick {
        return Err(CoreError::InvalidInput);
    }
    let e = &input.economy;
    if !e.stocks.valid()
        || !e.income_per_second.valid()
        || !e.upkeep_per_second.valid()
        || !e.committed_per_second.valid()
        || !e.capacity.valid()
        || !e.repair_cost_factor.valid()
        || !e.authorized_reserve.valid()
    {
        return Err(CoreError::InvalidInput);
    }
    for b in &input.builders {
        if !b.build_power.is_finite()
            || b.build_power < 0.0
            || !b.speed.is_finite()
            || b.speed < 0.0
        {
            return Err(CoreError::InvalidInput);
        }
    }
    for o in &input.offers {
        if !o.default_travel_seconds.is_finite() || o.default_travel_seconds < 0.0 {
            return Err(CoreError::InvalidInput);
        }
        for &t in o.travel_seconds_by_builder.values() {
            if !t.is_finite() || t < 0.0 {
                return Err(CoreError::InvalidInput);
            }
        }
        match &o.detail {
            WorkDetail::Assist {
                progress,
                remaining_work,
                cost_per_power,
                ..
            } => {
                if !progress.is_finite()
                    || !(0.0..=1.0).contains(progress)
                    || !remaining_work.is_finite()
                    || *remaining_work < 0.0
                    || !cost_per_power.valid()
                {
                    return Err(CoreError::InvalidInput);
                }
            }
            WorkDetail::Repair {
                health_fraction,
                remaining_work,
                full_cost,
                build_time,
                ..
            } => {
                if !health_fraction.is_finite()
                    || !(0.0..=1.0).contains(health_fraction)
                    || !remaining_work.is_finite()
                    || *remaining_work < 0.0
                    || !full_cost.valid()
                    || !build_time.is_finite()
                    || *build_time < 0.0
                {
                    return Err(CoreError::InvalidInput);
                }
            }
            WorkDetail::Reclaim {
                recoverable,
                estimated_work,
                ..
            } => {
                if !recoverable.valid() || !estimated_work.is_finite() || *estimated_work < 0.0 {
                    return Err(CoreError::InvalidInput);
                }
            }
            WorkDetail::ProductionHandoff {
                queued_work,
                cost_per_power,
                ..
            } => {
                if !queued_work.is_finite() || *queued_work < 0.0 || !cost_per_power.valid() {
                    return Err(CoreError::InvalidInput);
                }
            }
        }
    }
    Ok(())
}
