//! Bounded batch decomposition for large capability requests (ACH-1293).
//!
//! Decomposes large capability demands (from single units to hundreds) into
//! bounded [`SupplyDemand`] subrequests compatible with [`MAX_COMPOSITION`] and
//! [`MAX_REQUESTS`] without widening frozen limits or changing legacy schemas.
//!
//! Invariants:
//! - Planned or dispatched slices NEVER grant delivery credit; only explicit
//!   confirmed delivery events reduce `delivered` credit.
//! - Residual unmet value is preserved cleanly across partial completion,
//!   producer loss, cancellation, and multi-wave emission.
//! - Impossible demands (missing capabilities, unavailable tech, unreachable
//!   deadline, zero authority) fail closed with explicit `ImpossibleReason`.
//! - No unit, job, or authorization ID is allocated twice, and cumulative
//!   resource commitments never exceed caller-provided authority limits.

use crate::capability_supply::{
    Capability, DemandBinding, MAX_COMPOSITION, MAX_REQUESTS, SupplyDemand,
};
use crate::{
    AuthorizationId, ControllerId, CoreError, JobId, MissionKey, RequestId, ResourceAmount, Tick,
    UnitId, UnitRole,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Explicit reason a large capability request cannot make further progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpossibleReason {
    NoMatchingCapability,
    UnavailableTech,
    NoAliveProducers,
    DeadlineTooShort,
    InsufficientAuthority,
    RequestIdentityExhausted,
    CanceledByCaller,
}

/// Lifecycle status of a macro capability request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroRequestStatus {
    Pending,
    Active,
    Partial,
    Fulfilled,
    Canceled,
    Impossible(ImpossibleReason),
}

/// Lifecycle state of one bounded batch slice (`max_units <= MAX_COMPOSITION`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SliceState {
    Planned,
    Dispatched,
    PartiallyDelivered,
    Completed,
    Canceled,
    ProducerLost,
}

/// Legal faction product capability option observed at planning time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FactionProductOption {
    pub faction: String,
    pub definition: String,
    pub role: UnitRole,
    pub capabilities: Vec<Capability>,
    pub design_health: f32,
    pub firing_range: f32,
    pub speed: f32,
    pub nominal_value: f64,
    pub cost: ResourceAmount,
    pub build_work: f64,
    pub tech_available: bool,
}

/// Observed producer capacity available to build matching products.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProducerCapacity {
    pub unit: UnitId,
    pub faction: String,
    pub definition: String,
    pub build_power: f64,
    pub alive: bool,
    pub queue_slots_free: u8,
    pub supported_definitions: Vec<String>,
}

/// Caller's bounded resource and authorization grant for a batch wave.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CallerAuthority {
    pub requester: ControllerId,
    pub epoch: u64,
    pub mission: MissionKey,
    pub authorization: AuthorizationId,
    /// Hard ceiling on cumulative resources this planner may commit across
    /// active/planned slices. Never exceeded.
    pub resource_limit: ResourceAmount,
    pub expires: Tick,
}

/// Large macro demand to decompose across bounded slices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LargeCapabilityRequest {
    pub macro_id: u64,
    pub priority: u8,
    pub issued: Tick,
    pub deadline: Tick,
    pub target_source_value: f64,
    pub role: UnitRole,
    pub min_design_health: f32,
    pub min_firing_range: f32,
    pub min_speed: f32,
    pub required_capabilities: Vec<Capability>,
    /// Optional hard cap on wave request count (always clamped to MAX_REQUESTS).
    pub max_wave_requests: usize,
}

/// One planned bounded slice plus matching compatible [`SupplyDemand`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatchSlice {
    pub slice_id: u64,
    pub request_id: RequestId,
    pub producer: UnitId,
    pub faction: String,
    pub definition: String,
    pub count: u8,
    pub planned_value: f64,
    pub delivered_value: f64,
    pub committed_cost: ResourceAmount,
    pub reconciled: bool,
    pub estimated_completion: Tick,
    pub state: SliceState,
    pub bound_job: Option<JobId>,
    pub delivered_units: Vec<UnitId>,
    pub subrequest: SupplyDemand,
}

/// Explicit events reconciled by the batch planner (no implicit delivery credit).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BatchEvent {
    Dispatched {
        slice_id: u64,
        producer: UnitId,
        job: JobId,
    },
    Delivered {
        slice_id: u64,
        producer: UnitId,
        job: JobId,
        unit: UnitId,
        source_value: f64,
    },
    Canceled {
        slice_id: u64,
        producer: Option<UnitId>,
        job: Option<JobId>,
        confirmed_spend: Option<ResourceAmount>,
    },
    ReconcileSpend {
        slice_id: u64,
        producer: UnitId,
        job: JobId,
        confirmed_spend: ResourceAmount,
    },
    MacroCanceled,
    ProducerLost {
        producer: UnitId,
    },
}

/// Summary report emitted after planning/reconciliation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BatchPlanSnapshot {
    pub macro_id: u64,
    pub status: MacroRequestStatus,
    pub target_value: f64,
    pub delivered_value: f64,
    pub in_flight_planned_value: f64,
    pub residual_unmet_value: f64,
    pub committed_resources: ResourceAmount,
    pub remaining_authority: ResourceAmount,
    pub wave_subrequests: Vec<SupplyDemand>,
    pub active_slices: Vec<BatchSlice>,
}

/// Stateful, bounded batch decomposer for one macro capability request.
#[derive(Debug, Clone)]
pub struct CapabilityBatchPlanner {
    request: LargeCapabilityRequest,
    status: MacroRequestStatus,
    next_slice_id: u64,
    next_request_id: Option<u64>,
    delivered_value: f64,
    spent_or_committed: ResourceAmount,
    slices: BTreeMap<u64, BatchSlice>,
    allocated_jobs: BTreeSet<JobId>,
    allocated_units: BTreeSet<UnitId>,
    used_authorizations: BTreeMap<AuthorizationId, ResourceAmount>,
}

impl CapabilityBatchPlanner {
    pub fn new(request: LargeCapabilityRequest, first_request_id: u64) -> Result<Self, CoreError> {
        if request.macro_id == 0
            || first_request_id == 0
            || !request.target_source_value.is_finite()
            || request.target_source_value <= 0.0
            || request.issued >= request.deadline
            || request.required_capabilities.is_empty()
            || request.required_capabilities.len() > 4
            || [
                request.min_design_health,
                request.min_firing_range,
                request.min_speed,
            ]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            request,
            status: MacroRequestStatus::Pending,
            next_slice_id: 1,
            next_request_id: Some(first_request_id),
            delivered_value: 0.0,
            spent_or_committed: ResourceAmount::default(),
            slices: BTreeMap::new(),
            allocated_jobs: BTreeSet::new(),
            allocated_units: BTreeSet::new(),
            used_authorizations: BTreeMap::new(),
        })
    }

    pub fn delivered_value(&self) -> f64 {
        self.delivered_value
    }

    pub fn residual_unmet_value(&self) -> f64 {
        let in_flight: f64 = self
            .slices
            .values()
            .filter(|s| {
                matches!(
                    s.state,
                    SliceState::Planned | SliceState::Dispatched | SliceState::PartiallyDelivered
                )
            })
            .map(|s| (s.planned_value - s.delivered_value).max(0.0))
            .sum();
        (self.request.target_source_value - self.delivered_value - in_flight).max(0.0)
    }

    /// Reconcile execution events explicitly and atomically. Planned/dispatched slices
    /// never count as delivered until [`BatchEvent::Delivered`] arrives with unique `(producer, job, unit)`.
    pub fn apply_events(&mut self, events: &[BatchEvent]) -> Result<(), CoreError> {
        let mut working = self.clone();
        for event in events {
            working.apply_one_event(event)?;
        }
        *self = working;
        Ok(())
    }

    fn apply_one_event(&mut self, event: &BatchEvent) -> Result<(), CoreError> {
        match event {
            BatchEvent::Dispatched {
                slice_id,
                producer,
                job,
            } => {
                if producer.0 == 0 || job.0 == 0 {
                    return Err(CoreError::InvalidInput);
                }
                let slice = self.slices.get_mut(slice_id).ok_or(CoreError::Missing)?;
                if slice.producer != *producer
                    || slice.bound_job.is_some_and(|bound| bound != *job)
                    || !matches!(
                        slice.state,
                        SliceState::Planned
                            | SliceState::Dispatched
                            | SliceState::PartiallyDelivered
                    )
                {
                    return Err(CoreError::ConflictingRevision);
                }
                if !self.allocated_jobs.insert(*job) {
                    return Err(CoreError::Duplicate);
                }
                slice.bound_job = Some(*job);
                if slice.state == SliceState::Planned {
                    slice.state = SliceState::Dispatched;
                }
            }
            BatchEvent::Delivered {
                slice_id,
                producer,
                job,
                unit,
                source_value,
            } => {
                if producer.0 == 0
                    || job.0 == 0
                    || unit.0 == 0
                    || !source_value.is_finite()
                    || *source_value <= 0.0
                {
                    return Err(CoreError::InvalidInput);
                }
                let slice = self.slices.get_mut(slice_id).ok_or(CoreError::Missing)?;
                if slice.producer != *producer || slice.bound_job.is_some_and(|j| j != *job) {
                    return Err(CoreError::ConflictingRevision);
                }
                if self.allocated_units.contains(unit) {
                    return Err(CoreError::Duplicate);
                }
                if !matches!(
                    slice.state,
                    SliceState::Planned | SliceState::Dispatched | SliceState::PartiallyDelivered
                ) {
                    return Err(CoreError::ConflictingRevision);
                }
                let delivered_value = self.delivered_value + *source_value;
                if !delivered_value.is_finite() {
                    return Err(CoreError::InvalidInput);
                }
                if slice.bound_job.is_none() {
                    if !self.allocated_jobs.insert(*job) {
                        return Err(CoreError::Duplicate);
                    }
                    slice.bound_job = Some(*job);
                }
                self.allocated_units.insert(*unit);
                slice.delivered_units.push(*unit);
                slice.delivered_value += *source_value;
                self.delivered_value = delivered_value;
                if slice.delivered_units.len() == usize::from(slice.count) {
                    slice.state = SliceState::Completed;
                } else {
                    slice.state = SliceState::PartiallyDelivered;
                }
            }
            BatchEvent::Canceled {
                slice_id,
                producer,
                job,
                confirmed_spend,
            } => {
                if producer.is_some_and(|p| p.0 == 0) || job.is_some_and(|j| j.0 == 0) {
                    return Err(CoreError::InvalidInput);
                }
                if let Some(spend) = confirmed_spend
                    && !spend.valid()
                {
                    return Err(CoreError::InvalidInput);
                }
                let slice = self.slices.get(slice_id).ok_or(CoreError::Missing)?;
                if matches!(
                    slice.state,
                    SliceState::Completed | SliceState::Canceled | SliceState::ProducerLost
                ) {
                    return Err(CoreError::ConflictingRevision);
                }
                if producer.is_some_and(|p| p != slice.producer) {
                    return Err(CoreError::ConflictingRevision);
                }
                let spend_override = match slice.state {
                    SliceState::Planned => {
                        if job.is_some()
                            || confirmed_spend.is_some_and(|s| s.metal > 1e-6 || s.energy > 1e-6)
                        {
                            return Err(CoreError::ConflictingRevision);
                        }
                        Some(ResourceAmount::default())
                    }
                    SliceState::Dispatched | SliceState::PartiallyDelivered => {
                        if *producer != Some(slice.producer) || *job != slice.bound_job {
                            return Err(CoreError::ConflictingRevision);
                        }
                        *confirmed_spend
                    }
                    SliceState::Completed | SliceState::Canceled | SliceState::ProducerLost => {
                        return Err(CoreError::ConflictingRevision);
                    }
                };
                self.stop_slice(*slice_id, SliceState::Canceled, spend_override)?;
            }
            BatchEvent::ReconcileSpend {
                slice_id,
                producer,
                job,
                confirmed_spend,
            } => {
                if producer.0 == 0 || job.0 == 0 || !confirmed_spend.valid() {
                    return Err(CoreError::InvalidInput);
                }
                let slice = self.slices.get(slice_id).ok_or(CoreError::Missing)?;
                if slice.producer != *producer
                    || slice.bound_job != Some(*job)
                    || !matches!(
                        slice.state,
                        SliceState::Canceled | SliceState::ProducerLost | SliceState::Completed
                    )
                    || slice.reconciled
                {
                    return Err(CoreError::ConflictingRevision);
                }
                self.reconcile_slice_spend(*slice_id, *confirmed_spend)?;
            }
            BatchEvent::MacroCanceled => {
                self.status = MacroRequestStatus::Canceled;
                self.stop_matching_slices(|_| true, SliceState::Canceled);
            }
            BatchEvent::ProducerLost { producer } => {
                if producer.0 == 0 {
                    return Err(CoreError::InvalidInput);
                }
                self.stop_matching_slices(
                    |slice| slice.producer == *producer,
                    SliceState::ProducerLost,
                );
            }
        }
        Ok(())
    }

    fn stop_matching_slices(&mut self, matches: impl Fn(&BatchSlice) -> bool, state: SliceState) {
        let ids: Vec<_> = self
            .slices
            .values()
            .filter(|slice| matches(slice))
            .map(|s| s.slice_id)
            .collect();
        for id in ids {
            let _ = self.stop_slice(id, state, None);
        }
    }

    fn stop_slice(
        &mut self,
        id: u64,
        state: SliceState,
        confirmed_spend: Option<ResourceAmount>,
    ) -> Result<(), CoreError> {
        let current_state = self.slices.get(&id).expect("known slice").state;
        match current_state {
            SliceState::Planned => {
                self.reconcile_slice_spend(id, ResourceAmount::default())?;
            }
            // A dispatched job may have sunk spend beyond the value delivered.
            // Keep its commitment unless explicit confirmed spend is reconciled.
            SliceState::Dispatched | SliceState::PartiallyDelivered => {
                if let Some(spend) = confirmed_spend {
                    self.reconcile_slice_spend(id, spend)?;
                }
            }
            SliceState::Completed | SliceState::Canceled | SliceState::ProducerLost => {
                return Ok(());
            }
        }
        let slice = self.slices.get_mut(&id).expect("known slice");
        slice.state = state;
        if state == SliceState::Canceled {
            slice.subrequest.canceled = true;
        }
        Ok(())
    }

    fn reconcile_slice_spend(
        &mut self,
        id: u64,
        confirmed_spend: ResourceAmount,
    ) -> Result<(), CoreError> {
        let slice = self.slices.get_mut(&id).expect("known slice");
        if confirmed_spend.metal > slice.committed_cost.metal + 1e-6
            || confirmed_spend.energy > slice.committed_cost.energy + 1e-6
        {
            return Err(CoreError::InvalidInput);
        }
        let clamped = ResourceAmount::new(
            confirmed_spend.metal.min(slice.committed_cost.metal),
            confirmed_spend.energy.min(slice.committed_cost.energy),
        );
        let refund = slice.committed_cost.minus(clamped);
        let authorization = slice.subrequest.binding.authorization;
        let used = self.used_authorizations.entry(authorization).or_default();
        *used = used.minus(refund);
        self.spent_or_committed = self.spent_or_committed.minus(refund);
        slice.committed_cost = clamped;
        slice.reconciled = true;
        Ok(())
    }

    /// Decompose unmet residual demand into bounded [`SupplyDemand`] slices without
    /// exceeding `MAX_COMPOSITION`, `MAX_REQUESTS`, or `authority.resource_limit`.
    pub fn plan_wave(
        &mut self,
        now: Tick,
        authority: &CallerAuthority,
        producers: &[ProducerCapacity],
        products: &[FactionProductOption],
    ) -> Result<BatchPlanSnapshot, CoreError> {
        if authority.requester.0 == 0
            || authority.epoch == 0
            || authority.mission.id.0 == 0
            || authority.mission.revision == 0
            || authority.authorization.0 == 0
            || !authority.resource_limit.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        if self.status == MacroRequestStatus::Canceled {
            return Ok(self.snapshot(authority, vec![]));
        }

        if self.delivered_value + 1e-6 >= self.request.target_source_value {
            self.status = MacroRequestStatus::Fulfilled;
            return Ok(self.snapshot(authority, vec![]));
        }

        let hard_deadline = self.request.deadline.0.min(authority.expires.0);
        if now.0 >= hard_deadline {
            self.status = MacroRequestStatus::Impossible(ImpossibleReason::DeadlineTooShort);
            return Ok(self.snapshot(authority, vec![]));
        }

        // Validate distinct producers & products.
        let mut seen_producers = BTreeSet::new();
        for p in producers {
            if !p.build_power.is_finite() || p.build_power < 0.0 || !seen_producers.insert(p.unit) {
                return Err(CoreError::InvalidInput);
            }
        }
        let mut product_map: BTreeMap<(&str, &str), &FactionProductOption> = BTreeMap::new();
        for opt in products {
            if !opt.nominal_value.is_finite()
                || opt.nominal_value <= 0.0
                || !opt.cost.valid()
                || !opt.build_work.is_finite()
                || opt.build_work <= 0.0
                || [opt.design_health, opt.firing_range, opt.speed]
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0)
            {
                return Err(CoreError::InvalidInput);
            }
            if product_map
                .insert((opt.faction.as_str(), opt.definition.as_str()), opt)
                .is_some()
            {
                return Err(CoreError::ConflictingRevision);
            }
        }

        // Compute remaining unmet demand excluding already active/planned slices.
        let mut remaining_needed = self.residual_unmet_value();
        if remaining_needed <= 1e-6 {
            self.status = if self.delivered_value > 0.0 {
                MacroRequestStatus::Partial
            } else {
                MacroRequestStatus::Active
            };
            return Ok(self.snapshot(authority, vec![]));
        }

        // Track remaining authority budget on this wave & disallow reusing an exhausted auth ID across double grants.
        let mut remaining_auth = self.remaining_authority(authority);

        let max_requests = if self.request.max_wave_requests == 0 {
            MAX_REQUESTS
        } else {
            self.request.max_wave_requests.min(MAX_REQUESTS)
        };

        // Track free slots and serialized queue availability per alive producer
        // (accounting for currently queued non-terminal slices).
        let mut used_slots_by_producer: BTreeMap<UnitId, u8> = BTreeMap::new();
        let mut producer_next_free: BTreeMap<UnitId, u64> = BTreeMap::new();
        for slice in self.slices.values() {
            if matches!(
                slice.state,
                SliceState::Planned | SliceState::Dispatched | SliceState::PartiallyDelivered
            ) {
                *used_slots_by_producer.entry(slice.producer).or_insert(0) += 1;
                let next_free = producer_next_free.entry(slice.producer).or_insert(now.0);
                *next_free = (*next_free).max(slice.estimated_completion.0);
            }
        }

        // Diagnose blockers cleanly if nothing can be emitted.
        let mut saw_capability_match = false;
        let mut saw_tech_ok = false;
        let mut saw_alive_producer = false;
        let mut saw_deadline_ok = false;
        let mut saw_authority_ok = false;

        let mut new_waves = Vec::new();
        // Build sorted candidate `(producer, product)` pairs favoring highest value/time efficiency across factions.
        let mut pairs: Vec<(&ProducerCapacity, &FactionProductOption)> = Vec::new();
        for prod in producers {
            if !prod.alive || prod.build_power <= 0.0 {
                continue;
            }
            saw_alive_producer = true;
            for def in &prod.supported_definitions {
                let Some(&opt) = product_map.get(&(prod.faction.as_str(), def.as_str())) else {
                    continue;
                };
                if opt.role != self.request.role
                    || opt.design_health < self.request.min_design_health
                    || opt.firing_range < self.request.min_firing_range
                    || opt.speed < self.request.min_speed
                    || !self
                        .request
                        .required_capabilities
                        .iter()
                        .all(|req| opt.capabilities.contains(req))
                {
                    continue;
                }
                saw_capability_match = true;
                if !opt.tech_available {
                    continue;
                }
                saw_tech_ok = true;
                pairs.push((prod, opt));
            }
        }

        // Rank pairs by value per second (nominal_value / (build_work / build_power)), deterministic ties.
        pairs.sort_by(|a, b| {
            let rate_a = a.1.nominal_value * a.0.build_power / a.1.build_work;
            let rate_b = b.1.nominal_value * b.0.build_power / b.1.build_work;
            rate_b
                .total_cmp(&rate_a)
                .then(a.0.unit.cmp(&b.0.unit))
                .then(a.1.definition.cmp(&b.1.definition))
        });

        let active_existing_slices = self
            .slices
            .values()
            .filter(|s| {
                matches!(
                    s.state,
                    SliceState::Planned | SliceState::Dispatched | SliceState::PartiallyDelivered
                )
            })
            .count();
        let mut wave_slots_left = max_requests.saturating_sub(active_existing_slices);

        // Allocate bounded batches without exceeding MAX_COMPOSITION or MAX_REQUESTS.
        let mut made_progress = true;
        while wave_slots_left > 0 && remaining_needed > 1e-6 && made_progress {
            made_progress = false;
            for &(prod, opt) in &pairs {
                if wave_slots_left == 0 || remaining_needed <= 1e-6 {
                    break;
                }
                let Some(next_request_id) = self.next_request_id else {
                    break;
                };
                let used_slots = used_slots_by_producer.get(&prod.unit).copied().unwrap_or(0);
                if used_slots >= prod.queue_slots_free {
                    continue;
                }
                // Check max affordable & deadline-fitting units in `1..=MAX_COMPOSITION`.
                let units_needed = (remaining_needed / opt.nominal_value).ceil();
                let mut count = units_needed.min(f64::from(MAX_COMPOSITION)) as u8;
                count = count.max(1);

                // Clamp count down so serialized producer completion fits before deadline
                // and batch cost fits remaining authority.
                let queue_start = producer_next_free
                    .get(&prod.unit)
                    .copied()
                    .unwrap_or(now.0)
                    .max(now.0);
                while count >= 1 {
                    let secs = (opt.build_work * f64::from(count)) / prod.build_power;
                    let ticks = (secs * 30.0).ceil();
                    let fits_deadline = ticks.is_finite()
                        && ticks >= 0.0
                        && ticks < u64::MAX as f64
                        && queue_start
                            .checked_add(ticks as u64)
                            .is_some_and(|c| c <= hard_deadline);
                    let batch_cost = opt.cost.scale(f64::from(count));
                    let fits_auth = batch_cost.metal <= remaining_auth.metal + 1e-7
                        && batch_cost.energy <= remaining_auth.energy + 1e-7;
                    if fits_deadline {
                        saw_deadline_ok = true;
                    }
                    if fits_auth {
                        saw_authority_ok = true;
                    }
                    if fits_deadline && fits_auth {
                        let completion = Tick(queue_start + ticks as u64);
                        let req_id = RequestId(next_request_id);
                        self.next_request_id = next_request_id.checked_add(1);
                        let slice_id = self.next_slice_id;
                        self.next_slice_id = slice_id.saturating_add(1);

                        let planned_val = opt.nominal_value * f64::from(count);
                        let target_slice_val = remaining_needed.min(planned_val);
                        let subrequest = SupplyDemand {
                            binding: DemandBinding {
                                request: req_id,
                                revision: 1,
                                mission: authority.mission,
                                requester: authority.requester,
                                epoch: authority.epoch,
                                issued: now,
                                expires: Tick(hard_deadline),
                                authorization: authority.authorization,
                            },
                            canceled: false,
                            priority: self.request.priority,
                            unmet_source_value: target_slice_val,
                            role: self.request.role,
                            min_design_health: self.request.min_design_health,
                            min_firing_range: self.request.min_firing_range,
                            min_speed: self.request.min_speed,
                            capabilities: self.request.required_capabilities.clone(),
                            max_units: count,
                        };
                        let slice = BatchSlice {
                            slice_id,
                            request_id: req_id,
                            producer: prod.unit,
                            faction: prod.faction.clone(),
                            definition: opt.definition.clone(),
                            count,
                            planned_value: planned_val,
                            delivered_value: 0.0,
                            committed_cost: batch_cost,
                            reconciled: false,
                            estimated_completion: completion,
                            state: SliceState::Planned,
                            bound_job: None,
                            delivered_units: Vec::new(),
                            subrequest: subrequest.clone(),
                        };
                        self.slices.insert(slice_id, slice);
                        producer_next_free.insert(prod.unit, completion.0);
                        *used_slots_by_producer.entry(prod.unit).or_insert(0) += 1;
                        remaining_auth = ResourceAmount::new(
                            (remaining_auth.metal - batch_cost.metal).max(0.0),
                            (remaining_auth.energy - batch_cost.energy).max(0.0),
                        );
                        self.spent_or_committed = self.spent_or_committed.plus(batch_cost);
                        let entry = self
                            .used_authorizations
                            .entry(authority.authorization)
                            .or_default();
                        *entry = entry.plus(batch_cost);

                        remaining_needed = (remaining_needed - planned_val).max(0.0);
                        wave_slots_left -= 1;
                        new_waves.push(subrequest);
                        made_progress = true;
                        break;
                    }
                    count -= 1;
                }
            }
        }

        // Update macro status honestly based on progress & blockers.
        if self.next_request_id.is_none() && new_waves.is_empty() && active_existing_slices == 0 {
            self.status =
                MacroRequestStatus::Impossible(ImpossibleReason::RequestIdentityExhausted);
        } else if self.delivered_value > 0.0
            && remaining_needed > 1e-6
            && new_waves.is_empty()
            && active_existing_slices == 0
        {
            self.status = MacroRequestStatus::Partial;
        } else if !new_waves.is_empty() || active_existing_slices > 0 {
            self.status = if self.delivered_value > 0.0 {
                MacroRequestStatus::Partial
            } else {
                MacroRequestStatus::Active
            };
        } else {
            let reason = if !saw_alive_producer {
                ImpossibleReason::NoAliveProducers
            } else if !saw_capability_match {
                ImpossibleReason::NoMatchingCapability
            } else if !saw_tech_ok {
                ImpossibleReason::UnavailableTech
            } else if !saw_deadline_ok {
                ImpossibleReason::DeadlineTooShort
            } else if !saw_authority_ok {
                ImpossibleReason::InsufficientAuthority
            } else {
                ImpossibleReason::DeadlineTooShort
            };
            self.status = MacroRequestStatus::Impossible(reason);
        }

        Ok(self.snapshot(authority, new_waves))
    }

    fn remaining_authority(&self, authority: &CallerAuthority) -> ResourceAmount {
        let used = self
            .used_authorizations
            .get(&authority.authorization)
            .copied()
            .unwrap_or_default();
        authority.resource_limit.minus(used)
    }

    fn snapshot(
        &self,
        authority: &CallerAuthority,
        wave_subrequests: Vec<SupplyDemand>,
    ) -> BatchPlanSnapshot {
        let active_slices: Vec<BatchSlice> = self
            .slices
            .values()
            .filter(|s| {
                matches!(
                    s.state,
                    SliceState::Planned | SliceState::Dispatched | SliceState::PartiallyDelivered
                )
            })
            .cloned()
            .collect();
        let in_flight_planned_value: f64 = active_slices
            .iter()
            .map(|s| (s.planned_value - s.delivered_value).max(0.0))
            .sum();
        let residual_unmet_value = self.residual_unmet_value();
        BatchPlanSnapshot {
            macro_id: self.request.macro_id,
            status: self.status,
            target_value: self.request.target_source_value,
            delivered_value: self.delivered_value,
            in_flight_planned_value,
            residual_unmet_value,
            committed_resources: self.spent_or_committed,
            remaining_authority: self.remaining_authority(authority),
            wave_subrequests,
            active_slices,
        }
    }
}
