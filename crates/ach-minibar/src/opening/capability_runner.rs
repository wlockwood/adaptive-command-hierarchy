//! Opt-in QM admission adapter. Pending orders never become ready-force credit.
use super::*;
use ach_core::capability_supply as supply;
use ach_core::opening_policy::{CashFlow, bounded_demand};

const MAX_JOBS: usize = 24;
const MAX_PLAN: usize = 64;
const MAX_RECORDS: usize = 256;
const POLL_TICKS: u64 = 30;
const MAX_FACTORY_READY_POLLS: u32 = 128;

#[derive(Clone, Default)]
struct FactoryReadyWake {
    previous: BTreeSet<UnitId>,
    issued: u32,
    omitted: u64,
}

impl FactoryReadyWake {
    fn observe(&mut self, ready: BTreeSet<UnitId>) -> bool {
        let entered = ready.iter().any(|unit| !self.previous.contains(unit));
        self.previous = ready;
        if entered && self.issued < MAX_FACTORY_READY_POLLS {
            self.issued += 1;
            true
        } else {
            if entered {
                self.omitted = self.omitted.saturating_add(1);
            }
            false
        }
    }
}

fn multiwave_budget_available(
    lifetime: Option<ResourceAmount>,
    category: Option<ResourceAmount>,
    costs: &[ResourceAmount],
) -> bool {
    let (Some(lifetime), Some(category)) = (lifetime, category) else {
        return false;
    };
    lifetime.valid() && category.valid() && costs.iter().any(|cost| {
        cost.valid() && *cost != ResourceAmount::default()
            && lifetime.covers(*cost) && category.covers(*cost)
    })
}
#[path = "whole_job_factory_batch.rs"]
mod factory_batch;
#[path = "observed_delivery_runner.rs"]
mod observed_delivery;

#[cfg(test)]
#[path = "capability_host_tests.rs"]
mod capability_host_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityWorkState {
    Unsubmitted,
    RetiredUnsubmitted,
    EmittedUnresolved,
    NativeAccepted,
    FullWorkUnreleased,
    ReleasedUnenrolled,
    ReleasedReserve,
    SurplusReserve,
    ResetPending,
    AwaitingAssembly,
    ReadyForRequest,
    ReadyElsewhere,
    Lost,
}
impl CapabilityWorkState {
    fn suppresses_duplicate(self) -> bool {
        !matches!(
            self,
            Self::RetiredUnsubmitted
                | Self::ReadyForRequest
                | Self::ReadyElsewhere
                | Self::SurplusReserve
                | Self::Lost
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilitySupplyRecord {
    pub tick: Tick,
    pub request: RequestId,
    pub revision: u32,
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub raw_ready_shortfall: Option<f64>,
    /// A scheduling fact, never subtracted from Operations' ready shortfall.
    pub pending_nominal_value: f64,
    pub phase: String,
    pub reasons: Vec<supply::SupplyReason>,
    pub index: Option<usize>,
    pub job: Option<JobId>,
    pub producer: Option<UnitId>,
    pub sequence: Option<u64>,
    pub state: Option<CapabilityWorkState>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilityPendingWork {
    pub index: usize,
    pub job: JobId,
    pub binding: supply::DemandBinding,
    pub platoon: PlatoonId,
    pub offer: supply::SupplyOffer,
    pub state: CapabilityWorkState,
    pub sequence: Option<u64>,
    pub product: Option<UnitId>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CapabilitySupplyReport {
    pub catalog_revision: u64,
    pub records: Vec<CapabilitySupplyRecord>,
    pub work: Vec<CapabilityPendingWork>,
    pub records_truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture_record_limit: Option<usize>,
    pub omitted_objectives: u64,
    pub last_advisor_error: Option<supply::SupplyReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_ready_wakes: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_ready_wakes_omitted: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observed_delivery: Option<observed_delivery::ObservedDeliveryReport>,
}
#[derive(Clone)]
struct RequestState {
    platoon: PlatoonId,
    demand: supply::SupplyDemand,
    raw: Option<f64>,
}
#[derive(Clone)]
struct BoundWork {
    row: CapabilityPendingWork,
    original: supply::SupplyDemand,
}
#[derive(Clone)]
pub(super) struct CapabilitySupplyRuntime {
    factory_ready_wake: Option<FactoryReadyWake>,
    products: Vec<supply::ProductRequirements>,
    catalog_revision: u64,
    requests: BTreeMap<(PlatoonId, MissionKey), RequestState>,
    work: BTreeMap<usize, BoundWork>,
    observed_delivery: Option<observed_delivery::ObservedDeliveryRuntime>,
    next_request: u64,
    last_poll: Option<Tick>,
    records: Vec<CapabilitySupplyRecord>,
    record_limit: usize,
    truncated: bool,
    omitted: u64,
    losses: ach_core::own_lifecycle::OwnLossLedger,
    last_error: Option<supply::SupplyReason>,
}
#[derive(Clone)]
pub(super) struct PreparedCapabilityFrame {
    install: Option<CapabilitySupplyRuntime>,
    requests: Vec<RequestState>,
    pub(super) demands: Vec<supply::SupplyDemand>,
    pub(super) products: Vec<supply::ProductRequirements>,
    pub(super) report: supply::SupplyReport,
    pub(super) cash: CashFlow,
    pub(super) complete: bool,
    finished_money: Option<supply::SupplyReport>,
    source_stamp: Option<std::sync::Arc<factory_batch::SnapshotStamp>>,
}
impl PreparedCapabilityFrame {
    #[cfg(test)]
    pub(super) fn factory_batch_test_alias_platoon(&mut self) {
        let p=self.requests[0].platoon;let old=(self.requests[1].platoon,self.requests[1].demand.binding.mission);
        self.requests[1].platoon=p;
        if let Some(r)=&mut self.install{let mut q=r.requests.remove(&old).unwrap();q.platoon=p;r.requests.insert((p,q.demand.binding.mission),q);}
    }
    #[cfg(test)]
    pub(super) fn factory_batch_test_stale_request(&mut self,kind:u8){
        let r=&mut self.requests[1];match kind{0=>r.demand.binding.revision+=1,1=>r.demand.unmet_source_value+=1.,_=>r.demand.capabilities.clear()}
    }
    #[cfg(test)]
    pub(super) fn quote_test_has_installation(&self) -> bool {
        self.install.is_some()
    }
}
impl CapabilitySupplyRuntime {
    #[cfg(test)]
    pub(super) fn quote_test_live_state(&self) -> serde_json::Value {
        serde_json::json!({"last_poll":self.last_poll,"next_request":self.next_request,
            "requests":self.requests.iter().map(|((p,m),r)| serde_json::json!({
                "platoon":p,"mission":m,"raw":r.raw,"demand":r.demand,
            })).collect::<Vec<_>>(),"report":self.report()})
    }
    fn relevant_products(
        &self,
        s: &ActorSnapshot,
        producers: &[supply::ProducerFacts],
    ) -> Result<Vec<supply::ProductRequirements>, supply::SupplyReason> {
        let mut menu = BTreeSet::new();
        for producer in producers.iter().filter(|p| p.idle == Some(true)) {
            let Some(own) = s.own(producer.unit) else {
                continue;
            };
            if !own.active || own.health <= 0. || own.role != UnitRole::Factory {
                continue;
            }
            if let Some(profile) = s.profiles.get(&own.definition) {
                menu.extend(profile.build_options.iter().cloned());
            }
        }
        if menu.len() > supply::MAX_PRODUCTS {
            return Err(supply::SupplyReason::BoundsExceeded);
        }
        Ok(self
            .products
            .iter()
            .filter(|p| menu.contains(&p.definition))
            .cloned()
            .collect())
    }
    fn quarantined_producer(&self, unit: UnitId, except: Option<usize>) -> bool {
        self.work.iter().any(|(index, w)| {
            Some(*index) != except
                && w.row.offer.key.producer == unit
                && matches!(
                    w.row.state,
                    CapabilityWorkState::Unsubmitted
                        | CapabilityWorkState::EmittedUnresolved
                        | CapabilityWorkState::NativeAccepted
                        | CapabilityWorkState::FullWorkUnreleased
                )
        })
    }
    pub(super) fn new(products: Vec<supply::ProductRequirements>, catalog_revision: u64) -> Self {
        Self {
            factory_ready_wake: None,
            products,
            catalog_revision,
            requests: BTreeMap::new(),
            work: BTreeMap::new(),
            observed_delivery: None,
            next_request: 1,
            last_poll: None,
            records: vec![],
            record_limit: MAX_RECORDS,
            truncated: false,
            omitted: 0,
            losses: Default::default(),
            last_error: None,
        }
    }
    pub(super) fn with_capture_limit(mut self, limit: Option<usize>) -> Result<Self, AdapterError> {
        if let Some(limit) = limit {
            if !(1..=8192).contains(&limit) {
                return Err(err("invalid capability capture limit"));
            }
            self.record_limit = limit;
        }
        Ok(self)
    }
    pub(super) fn with_factory_ready_poll(mut self, enabled: bool) -> Self {
        self.factory_ready_wake = enabled.then(FactoryReadyWake::default);
        self
    }
    pub(super) fn report(&self) -> CapabilitySupplyReport {
        CapabilitySupplyReport {
            catalog_revision: self.catalog_revision,
            records: self.records.clone(),
            work: self.work.values().map(|w| w.row.clone()).collect(),
            records_truncated: self.truncated,
            capture_record_limit: (self.record_limit != MAX_RECORDS).then_some(self.record_limit),
            omitted_objectives: self.omitted,
            last_advisor_error: self.last_error,
            factory_ready_wakes: self.factory_ready_wake.as_ref().map(|wake| wake.issued),
            factory_ready_wakes_omitted: self.factory_ready_wake.as_ref().map(|wake| wake.omitted),
            observed_delivery: self.observed_delivery.as_ref().map(|runtime| runtime.report()),
        }
    }
    fn record(&mut self, row: CapabilitySupplyRecord) {
        if self.records.len() < self.record_limit {
            self.records.push(row);
        } else {
            self.truncated = true;
        }
    }
    fn work_suppresses_duplicate(&self, work: &BoundWork) -> bool {
        work.row.state.suppresses_duplicate()
            && self
                .observed_delivery
                .as_ref()
                .is_none_or(|delivery| !delivery.released_as_surplus(work.row.job))
    }

    fn pending_value(&self, platoon: PlatoonId) -> f64 {
        self.work
            .values()
            .filter(|w| w.row.platoon == platoon && self.work_suppresses_duplicate(w))
            .filter(|w| {
                self.observed_delivery
                    .as_ref()
                    .and_then(|d| d.latest.get(&w.row.job))
                    .is_none_or(|fact| fact.binding_current)
            })
            .filter(|w| self.observed_delivery.as_ref().is_none_or(|delivery|
                delivery.committed_live(&w.row.binding, self.requests.get(&(w.row.platoon, w.row.binding.mission)))))
            .map(|w| w.row.offer.nominal_source_value)
            .sum()
    }
    fn request_record(
        &mut self,
        tick: Tick,
        request: &RequestState,
        phase: &str,
        reasons: Vec<supply::SupplyReason>,
    ) {
        if let Some(delivery) = &mut self.observed_delivery
            && let Some(shortfall) = request.raw.filter(|value| *value > 0.)
        {
            let binding = &request.demand.binding;
            delivery.source_event(tick, "request", format!("request:{}:{}", binding.request.0, binding.revision), serde_json::json!({
                "binding": binding, "platoon": request.platoon, "shortfall": shortfall,
            }));
        }
        self.record(CapabilitySupplyRecord {
            tick,
            request: request.demand.binding.request,
            revision: request.demand.binding.revision,
            platoon: request.platoon,
            mission: request.demand.binding.mission,
            raw_ready_shortfall: request.raw,
            pending_nominal_value: self.pending_value(request.platoon),
            phase: phase.into(),
            reasons,
            index: None,
            job: None,
            producer: None,
            sequence: None,
            state: None,
        });
    }
    fn work_record(&mut self, tick: Tick, index: usize, phase: &str) {
        let w = &self.work[&index].row;
        if phase == "appended" && let Some(delivery) = &mut self.observed_delivery {
            delivery.source_event(tick, "admission", format!("admission:{}", w.job.0), serde_json::json!({
                "binding": w.binding, "platoon": w.platoon, "job": w.job,
                "producer": w.offer.key.producer, "definition": w.offer.key.definition, "cost": w.offer.cost,
            }));
        }
        self.record(CapabilitySupplyRecord {
            tick,
            request: w.binding.request,
            revision: w.binding.revision,
            platoon: w.platoon,
            mission: w.binding.mission,
            raw_ready_shortfall: self
                .requests
                .get(&(w.platoon, w.binding.mission))
                .and_then(|r| r.raw),
            pending_nominal_value: self.pending_value(w.platoon),
            phase: phase.into(),
            reasons: vec![],
            index: Some(index),
            job: Some(w.job),
            producer: Some(w.offer.key.producer),
            sequence: w.sequence,
            state: Some(w.state),
        });
    }
    fn existing_quote_requests_match(
        &self,
        now: Tick,
        authorization: &Authorization,
        views: &[super::super::OpeningSupplyDemandView],
    ) -> bool {
        let live: BTreeSet<_> = views.iter().map(|v| (v.platoon, v.mission)).collect();
        if self.requests.values().any(|r| {
            !r.demand.canceled
                && now < r.demand.binding.expires
                && !live.contains(&(r.platoon, r.demand.binding.mission))
        }) {
            return false;
        }
        views.iter().all(|view| {
            let Some(gap) = view.ready_shortfall.filter(|v| v.is_finite() && *v >= 0.) else {
                return false;
            };
            let Some(r) = self.requests.get(&(view.platoon, view.mission)) else {
                return false;
            };
            let d = &r.demand;
            let binding = &d.binding;
            r.raw == view.ready_shortfall
                && d.unmet_source_value == gap
                && d.priority == view.priority
                && d.canceled == (gap <= 0.)
                && binding.request.0 != 0
                && binding.revision != 0
                && binding.mission == view.mission
                && binding.requester == ControllerId(2)
                && binding.epoch == 1
                && binding.authorization == authorization.id
                && binding.issued <= now
                && now < binding.expires
                && binding.expires <= view.expires
                && binding.expires <= authorization.expires
        })
    }
    fn sync_requests(
        &mut self,
        side: u8,
        now: Tick,
        authorization: &Authorization,
        views: &[super::super::OpeningSupplyDemandView],
    ) {
        // Mark unseen requests canceled without evicting identities or renewing expiry.
        let live: BTreeSet<_> = views.iter().map(|v| (v.platoon, v.mission)).collect();
        for (key, request) in &mut self.requests {
            request.demand.canceled = !live.contains(key);
        }
        for view in views {
            let key = (view.platoon, view.mission);
            if !self.requests.contains_key(&key) {
                if self.requests.len() >= MAX_RECORDS {
                    self.omitted += 1;
                    continue;
                }
                let request = RequestId(1 + u64::from(side) * 1_000_000 + self.next_request);
                self.next_request += 1;
                self.requests.insert(
                    key,
                    RequestState {
                        platoon: view.platoon,
                        raw: view.ready_shortfall,
                        demand: supply::SupplyDemand {
                            binding: supply::DemandBinding {
                                request,
                                revision: 1,
                                mission: view.mission,
                                requester: ControllerId(2),
                                epoch: 1,
                                issued: now,
                                expires: Tick(view.expires.0.min(authorization.expires.0)),
                                authorization: authorization.id,
                            },
                            canceled: false,
                            priority: view.priority,
                            unmet_source_value: view.ready_shortfall.unwrap_or(0.),
                            role: UnitRole::Combat,
                            min_design_health: 0.,
                            min_firing_range: 0.,
                            min_speed: 0.,
                            capabilities: vec![supply::Capability::GroundCombat],
                            max_units: 1,
                        },
                    },
                );
            }
            let r = self.requests.get_mut(&key).expect("inserted above");
            let gap = view.ready_shortfall.unwrap_or(0.);
            let paid_fulfillment = view.ready_shortfall == Some(0.)
                && self.observed_delivery.as_ref().is_some_and(|delivery|
                    delivery.fulfilled(&r.demand.binding));
            if !paid_fulfillment && (r.raw != view.ready_shortfall || r.demand.priority != view.priority) {
                if let Some(revision) = r.demand.binding.revision.checked_add(1) {
                    r.demand.binding.revision = revision;
                } else {
                    r.demand.canceled = true;
                    continue;
                }
            }
            r.raw = view.ready_shortfall;
            r.demand.unmet_source_value = gap;
            r.demand.priority = view.priority;
            // Original expiry can shorten, never extend.
            r.demand.binding.expires = Tick(r.demand.binding.expires.0.min(view.expires.0));
            let continuity_fulfilled = paid_fulfillment && self.observed_delivery.as_ref().is_some_and(|delivery| delivery.continuity_enabled());
            r.demand.canceled = !gap.is_finite() || (gap <= 0. && !continuity_fulfilled) || view.ready_shortfall.is_none();
        }
    }

    fn retain_learned_views(
        &self,
        views: &mut Vec<super::super::OpeningSupplyDemandView>,
        learned_scope: Option<&BTreeSet<MissionKey>>,
    ) {
        if let Some(scope) = learned_scope {
            views.retain(|view| scope.contains(&view.mission)
                || self.requests.contains_key(&(view.platoon, view.mission)));
        }
    }
    fn observe(&mut self, host: &OpeningHost, s: &ActorSnapshot) {
        let mut changed = vec![];
        for (&index, work) in &mut self.work {
            if matches!(
                work.row.state,
                CapabilityWorkState::Unsubmitted | CapabilityWorkState::RetiredUnsubmitted
            ) {
                continue;
            }
            let before = work.row.state;
            work.row.state = match host.bridge.job(work.row.job) {
                None => CapabilityWorkState::EmittedUnresolved,
                Some(job) if job.state() == S::Lost => CapabilityWorkState::Lost,
                Some(job) if job.state() == S::Completed => {
                    work.row.product = job.frame();
                    match job.frame() {
                        Some(unit) if self.losses.is_destroyed(unit) => CapabilityWorkState::Lost,
                        Some(unit) if s.own(unit).is_some_and(|u| u.active && u.health > 0.) => {
                            let surplus = self
                                .observed_delivery
                                .as_ref()
                                .is_some_and(|delivery| delivery.released_as_surplus(work.row.job));
                            match host.team.assignments().assignment(unit) {
                                None => CapabilityWorkState::ReleasedUnenrolled,
                                Some(None) if surplus => CapabilityWorkState::SurplusReserve,
                                Some(None) => CapabilityWorkState::ReleasedReserve,
                                Some(Some(_)) if !host.team.opening_member_ready(unit) => {
                                    CapabilityWorkState::ResetPending
                                }
                                Some(Some(id)) => {
                                    let same = !surplus
                                        && id == work.row.platoon
                                        && host.team.missions().iter().any(|(p, m, status, _)| {
                                            *p == id
                                                && !status.terminal()
                                                && m.key() == work.row.binding.mission
                                        });
                                    if same && self.observed_delivery.as_ref().is_some_and(|delivery|
                                        !delivery.ready_for(unit, work.row.binding.mission))
                                    {
                                        CapabilityWorkState::AwaitingAssembly
                                    } else if same {
                                        CapabilityWorkState::ReadyForRequest
                                    } else {
                                        CapabilityWorkState::ReadyElsewhere
                                    }
                                }
                            }
                        }
                        _ => CapabilityWorkState::EmittedUnresolved,
                    }
                }
                Some(job)
                    if matches!(
                        job.state(),
                        S::Accepted | S::Ordered | S::Placed | S::Progressing
                    ) =>
                {
                    if job.progress() >= 1. {
                        CapabilityWorkState::FullWorkUnreleased
                    } else {
                        CapabilityWorkState::NativeAccepted
                    }
                }
                _ => CapabilityWorkState::EmittedUnresolved,
            };
            if work.row.state != before {
                changed.push(index);
            }
        }
        for index in changed {
            self.work_record(s.tick, index, "observed");
        }
    }
}

impl OpeningHost {
    pub(super) fn wake_operations_for_factory_ready(&mut self, s: &ActorSnapshot) {
        if !self.operations.as_ref().is_some_and(|operations| operations.captures_multiwave_polls())
            || !self.capability_supply.as_ref().is_some_and(|runtime| runtime.factory_ready_wake.is_some())
        {
            return;
        }
        let mut runtime = self.capability_supply.take().expect("checked above");
        // Refresh existing work before testing producer availability, so a
        // completed job no longer quarantines its own factory at this tick.
        runtime.observe(self, s);
        let lifetime = self.ledger.authorization(AuthorizationId(1)).and_then(|authorization| {
            let used = self.ledger.used(authorization.id);
            (s.tick < authorization.expires && authorization.limit.valid()
                && used.valid() && authorization.limit.covers(used))
                .then(|| authorization.limit.minus(used))
        });
        let category = self.capability_military_remaining(s.tick);
        let active: BTreeSet<_> = s.units.iter()
            .filter(|unit| unit.active && unit.health > 0.)
            .map(|unit| unit.definition.as_str()).collect();
        let mut ready = BTreeSet::new();
        for producer in self.capability_producers(s) {
            if producer.idle != Some(true) || runtime.quarantined_producer(producer.unit, None) {
                continue;
            }
            let Ok(products) = runtime.relevant_products(s, std::slice::from_ref(&producer)) else { continue };
            let costs: Vec<_> = products.iter().filter(|product| {
                product.capabilities.as_ref().is_some_and(|caps| caps.contains(&supply::Capability::GroundCombat))
                    && product.required_active_definitions.as_ref().is_some_and(|required|
                        required.iter().all(|name| active.contains(name.as_str())))
            }).filter_map(|product| s.profiles.get(&product.definition))
                .filter(|profile| profile.role == UnitRole::Combat)
                .map(|profile| profile.cost).collect();
            if multiwave_budget_available(lifetime, category, &costs) {
                ready.insert(producer.unit);
            }
        }
        let wake = runtime.factory_ready_wake.as_mut().expect("checked above").observe(ready);
        self.capability_supply = Some(runtime);
        if wake && let Some(operations) = &mut self.operations {
            operations.request_surplus_poll(s.tick);
        }
    }
    pub(super) fn refresh_operations_policy_supply(&mut self, s: &ActorSnapshot) {
        if self.capability_supply.is_none()
            || !self
                .operations
                .as_ref()
                .is_some_and(|op| op.learned_poll_due(s.tick))
        {
            return;
        }
        let supply_funded = self
            .capability_military_remaining(s.tick)
            .is_some_and(|remaining| remaining.metal > 0. && remaining.energy > 0.);
        let producer_free = self
            .operations
            .as_ref()
            .filter(|operations| operations.captures_multiwave_polls())
            .and(self.capability_supply.as_ref())
            .map(|runtime| {
                let producers = self
                    .capability_producers(s)
                    .into_iter()
                    .filter(|producer| !runtime.quarantined_producer(producer.unit, None))
                    .collect::<Vec<_>>();
                runtime.relevant_products(s, &producers).is_ok_and(|products| {
                    products.iter().any(|product| {
                        product.capabilities.as_ref().is_some_and(|capabilities| {
                            capabilities.contains(&supply::Capability::GroundCombat)
                        })
                    })
                })
            });
        let budget_available = self
            .operations
            .as_ref()
            .filter(|operations| operations.captures_multiwave_polls())
            .and(self.capability_supply.as_ref())
            .map(|runtime| {
                let lifetime = self.ledger.authorization(AuthorizationId(1)).and_then(|authorization| {
                    let used = self.ledger.used(authorization.id);
                    (s.tick < authorization.expires && authorization.limit.valid()
                        && used.valid() && authorization.limit.covers(used))
                        .then(|| authorization.limit.minus(used))
                });
                let active: BTreeSet<_> = s.units.iter()
                    .filter(|unit| unit.active && unit.health > 0.)
                    .map(|unit| unit.definition.as_str()).collect();
                let menus: BTreeSet<_> = s.units.iter()
                    .filter(|unit| unit.active && unit.health > 0. && unit.role == UnitRole::Factory)
                    .filter_map(|unit| s.profiles.get(&unit.definition))
                    .flat_map(|profile| profile.build_options.iter().map(String::as_str))
                    .collect();
                let costs: Vec<_> = runtime.products.iter().filter(|product| {
                    menus.contains(product.definition.as_str())
                        && product.capabilities.as_ref().is_some_and(|caps| caps.contains(&supply::Capability::GroundCombat))
                        && product.required_active_definitions.as_ref().is_some_and(|required| {
                            required.iter().all(|name| active.contains(name.as_str()))
                        })
                }).filter_map(|product| s.profiles.get(&product.definition))
                    .filter(|profile| profile.role == UnitRole::Combat)
                    .map(|profile| profile.cost).collect();
                multiwave_budget_available(lifetime, self.capability_military_remaining(s.tick), &costs)
            });
        let (Some(operations), Some(runtime)) = (&mut self.operations, &self.capability_supply) else {
            return;
        };
        if let Some(producer_free) = producer_free {
            operations.record_multiwave_producer_free(producer_free);
        }
        if let Some(budget_available) = budget_available {
            operations.record_multiwave_budget_available(budget_available);
        }
        let pending = runtime
            .work
            .values()
            .filter(|w| runtime.work_suppresses_duplicate(w) && s.tick < w.row.binding.expires)
            .count() as u32;
        let (arrived, at_risk) = runtime.recent_operations_feedback(s.tick);
        let pending_by_platoon = self
            .team
            .missions()
            .into_iter()
            .map(|(platoon, ..)| (platoon, runtime.pending_value(platoon)))
            .collect();
        operations.observe_learned_supply(
            s,
            &runtime.products,
            supply_funded,
            pending,
            arrived,
            at_risk,
            pending_by_platoon,
        );
    }

    fn learned_supply_scope(&self, s: &ActorSnapshot) -> Option<BTreeSet<MissionKey>> {
        let operations = self.operations.as_ref().filter(|op| op.learned_policy_overrides_script())?;
        Some(self.team.missions().into_iter()
            .filter(|(_, order, status, _)| !status.terminal() && operations.allows_new_supply(order, s))
            .map(|(_, order, ..)| order.key()).collect())
    }
    /// Called with the actual taken feedback, not the emptied Host field.
    pub(super) fn observe_capability_feedback(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) {
        if let Some(runtime) = &mut self.capability_supply {
            runtime.losses.ingest(s, &feedback.own_lifecycle);
            if let Some(operations) = &mut self.operations {
                operations.observe_supply_lifecycle(s, feedback);
            }
        }
    }
    fn capability_views(
        &self,
        s: &ActorSnapshot,
    ) -> Result<Vec<super::super::OpeningSupplyDemandView>, AdapterError> {
        self.operations
            .as_ref()
            .ok_or_else(|| err("supply requires Operations"))?
            .supply_demand_views(&self.team, s)
            .map_err(Into::into)
    }
    /// Conservative independent observation of existing commitments. Unknown is
    /// never omitted from the sum; parent executor remains final cash authority.
    fn capability_cash(&self, s: &ActorSnapshot) -> Option<CashFlow> {
        let mut committed = ResourceAmount::default();
        for job in self.bridge.jobs().filter(|j| {
            !matches!(
                j.state(),
                S::Completed | S::Canceled | S::Lost | S::Rejected
            )
        }) {
            let producer = s.own(job.builder())?;
            let profile = s.profiles.get(job.definition())?;
            let mut power = s.profiles.get(&producer.definition)?.build_power;
            if let Some(frame) = job.frame() {
                for (unit, (choice, _)) in &self.utility {
                    if choice.destination.is_none()
                        && choice.work == (BuilderWorkKind::Assist { target: frame })
                    {
                        power += s.profiles.get(&s.own(*unit)?.definition)?.build_power;
                    }
                }
            }
            // Charging even an out-of-reach builder is conservative for advice.
            let fraction = (1. - job.progress()).max(0.);
            committed = committed.plus(
                bounded_demand(
                    profile.cost.scale(fraction),
                    profile.build_time * fraction / power,
                    8.,
                )
                .ok()?,
            );
        }
        Some(CashFlow {
            stocks: s.resources,
            income_per_second: self.income,
            upkeep_per_second: self.upkeep,
            committed_per_second: committed,
        })
    }
    fn capability_producers(&self, s: &ActorSnapshot) -> Vec<supply::ProducerFacts> {
        s.units
            .iter()
            .filter(|u| u.role == UnitRole::Factory)
            .filter_map(|u| {
                let token = self.team.roster().token(u.id)?;
                (token.owner == ControllerId(3)).then_some(supply::ProducerFacts {
                    unit: u.id,
                    token,
                    idle: Some(
                        !self.bridge.builder_busy(u.id)
                            && !self.retreating.contains(&u.id)
                            && !self.clearing_exits.contains(&u.id),
                    ),
                })
            })
            .collect()
    }
    /// Owned, read-only preparation against current live Host state. Runtime
    /// observation/request bookkeeping is staged and installed only at the old
    /// append point; no plan, command or charge is created here.
    pub(super) fn capability_original_poll_due(&self, s: &ActorSnapshot) -> bool {
        self.capability_supply.as_ref().is_some_and(|r| {
            r.last_poll
                .is_none_or(|t| s.tick.0.saturating_sub(t.0) >= POLL_TICKS)
        })
    }
    pub(super) fn prepare_capability_frame(
        &self,
        s: &ActorSnapshot,
        category_remaining: Option<ResourceAmount>,
        work_due: bool,
    ) -> Result<Option<PreparedCapabilityFrame>, AdapterError> {
        let Some(mut runtime) = self.capability_supply.clone() else {
            return Ok(None);
        };
        let omitted_before = runtime.omitted;
        let producer_scan_complete = s
            .units
            .iter()
            .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
            .all(|u| {
                self.team.roster().token(u.id).is_some()
                    && s.profiles.get(&u.definition).is_some_and(|p| {
                        p.role == UnitRole::Factory
                            && p.build_power.is_finite()
                            && p.build_power > 0.
                    })
            });
        runtime.observe(self, s);
        // No request is minted before the real bootstrap/fixed-intent gate.
        let Some(category_remaining) = category_remaining else {
            runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
            return Ok(None);
        };
        let learned_scope = self.learned_supply_scope(s);
        let mut views = self.capability_views(s)?;
        runtime.retain_learned_views(&mut views, learned_scope.as_ref());
        let authorization = self
            .ledger
            .authorization(AuthorizationId(1))
            .ok_or_else(|| err("supply authorization missing"))?;
        if work_due {
            runtime.sync_requests(self.side, s.tick, authorization, &views);
            runtime.last_poll = Some(s.tick);
        } else if !runtime.existing_quote_requests_match(s.tick, authorization, &views) {
            // A diagnostic counterpart cannot mint/revise/renew a live request.
            // Missing or changed current source demand remains Unknown.
            return Ok(None);
        }
        if runtime.work.values().any(|w| {
            w.row.state == CapabilityWorkState::EmittedUnresolved
                && self.bridge.job(w.row.job).is_none()
        }) {
            runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
            return Ok(None);
        }
        let Some(cash) = self.capability_cash(s) else {
            runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
            return Ok(None);
        };
        if runtime.work.len() >= MAX_JOBS || self.plans.len() >= MAX_PLAN {
            runtime.last_error = Some(supply::SupplyReason::BoundsExceeded);
            return Ok(None);
        }
        let mut requests: Vec<_> = runtime
            .requests
            .values()
            .filter(|r| runtime.request_allowed(r.demand.binding.mission) && !r.demand.canceled && s.tick < r.demand.binding.expires)
            .filter(|r| learned_scope.as_ref().is_none_or(|scope| scope.contains(&r.demand.binding.mission)))
            .cloned()
            .collect();
        requests.sort_by_key(|r| {
            (
                std::cmp::Reverse(r.demand.priority),
                r.demand.binding.request,
            )
        });
        runtime.omitted += requests.len().saturating_sub(supply::MAX_REQUESTS) as u64;
        requests.truncate(supply::MAX_REQUESTS);
        let mut demands = vec![];
        for r in &requests {
            if runtime.pending_value(r.platoon) > 0. {
                runtime.request_record(s.tick, r, "pending_dedup", vec![]);
            } else {
                demands.push(r.demand.clone());
            }
        }
        let producers = self
            .capability_producers(s)
            .into_iter()
            .filter(|p| !runtime.quarantined_producer(p.unit, None))
            .collect::<Vec<_>>();
        let products = match runtime.relevant_products(s, &producers) {
            Ok(products) => products,
            Err(reason) => {
                runtime.last_error = Some(reason);
                return Ok(None);
            }
        };
        let bindings = demands
            .iter()
            .map(|d| d.binding.clone())
            .collect::<Vec<_>>();
        let context = supply::SupplyContext {
            snapshot: s,
            roster: self.team.roster(),
            producers: &producers,
            products: &products,
            current_bindings: &bindings,
            authorization,
            ledger: &self.ledger,
            category_remaining: Some(category_remaining),
            cash: &cash,
            observed_at: s.tick,
            catalog_revision: runtime.catalog_revision,
        };
        let mut report = supply::prepare_supply(&context, &demands);
        if let Some(action) = self.macro_planner.as_ref().and_then(|runtime| runtime.controller.active_doctrine()) {
            let profile = ach_core::strategy_policy_v3::doctrine(action)?;
            supply::prefer_supply_report(&mut report, profile.factory_preference);
        }
        runtime.last_error = report.error;
        let complete = producer_scan_complete && runtime.omitted == omitted_before;
        Ok(Some(PreparedCapabilityFrame {
            finished_money: None,
            source_stamp: (work_due && self.whole_job_enabled()).then(||factory_batch::snapshot_stamp(s)).flatten(),
            install: work_due.then_some(runtime),
            requests,
            demands,
            products,
            report,
            cash,
            complete,
        }))
    }
    pub(super) fn append_prepared_capability_work(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<Vec<usize>, AdapterError> {
        if !self.whole_job_current(s) {
            self.whole_job.capability = None;
            return Ok(vec![]);
        }
        if self.whole_job.input.is_some() && self.whole_job.capability.as_ref().is_none_or(|p|p.finished_money.is_none()) {
            self.refresh_whole_job_previews()?;
        }
        let Some(prepared) = self.whole_job.capability.take() else {
            return Ok(vec![]);
        };
        // Publication-only quotes cannot become work, even when arithmetic
        // would support a transfer into their category.
        let Some(mut runtime) = prepared.install else {
            return Ok(vec![]);
        };
        let free = self
            .ledger_limit
            .minus(self.ledger.used(AuthorizationId(1)));
        let report = prepared.finished_money.clone().unwrap_or_else(|| supply::finish_supply_money(&prepared.report, free, &prepared.cash, |offer| {
            self.whole_job_supply_allowance(offer)
        }));
        let requests = prepared.requests;
        runtime.last_error = report.error;
        let mut appended = vec![];
        for decision in report.decisions {
            let r = requests
                .iter()
                .find(|r| r.demand.binding.request == decision.request)
                .expect("advisor input");
            runtime.request_record(s.tick, r, "advice", decision.reasons.clone());
            let Some(key) = decision.recommended else {
                continue;
            };
            if runtime.work.len() >= MAX_JOBS || self.plans.len() >= MAX_PLAN {
                break;
            }
            let offer = decision
                .offers
                .into_iter()
                .find(|o| o.key == key)
                .expect("recommended alternative");
            if offer.key.count != 1 || runtime.pending_value(r.platoon) > 0. {
                continue;
            }
            let producer = s
                .own(key.producer)
                .ok_or_else(|| err("quoted producer absent"))?;
            let index = self.plans.len();
            let step = OpeningBuildStep {
                kind: OpeningStepKind::Produce,
                definition: key.definition.clone(),
                position: producer.position,
                facing: BuildFacing::South,
                deadline_ticks: offer.expires.0.saturating_sub(s.tick.0),
                producer_definition: Some(producer.definition.clone()),
                require_previous_productive: false,
                after: Some(vec![]),
                siting: None,
                not_before_tick: None,
            };
            // Exact predicted identity/cost passes the existing parent gate
            // before an immutable plan slot is consumed. No admission or
            // charge is created here; the original executor remains final.
            self.bind_whole_job_supply(index, &offer);
            if !self.strategic_job_allowed(s, index, &step)? {
                continue;
            }
            self.plans.push(step);
            runtime.work.insert(
                index,
                BoundWork {
                    row: CapabilityPendingWork {
                        index,
                        job: JobId(1 + index as u64 + u64::from(self.side) * 1_000_000),
                        binding: r.demand.binding.clone(),
                        platoon: r.platoon,
                        offer,
                        state: CapabilityWorkState::Unsubmitted,
                        sequence: None,
                        product: None,
                    },
                    original: r.demand.clone(),
                },
            );
            runtime.work_record(s.tick, index, "appended");
            appended.push(index);
            // One selected append per enabled frame; never install two
            // alternative cap plans as simultaneous grants.
            break;
        }
        self.capability_supply = Some(runtime);
        Ok(appended)
    }
    pub(super) fn append_capability_work(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<Vec<usize>, AdapterError> {
        if self.whole_job_enabled() {
            return self.append_prepared_capability_work(s);
        }
        let Some(mut runtime) = self.capability_supply.take() else {
            return Ok(vec![]);
        };
        let result = (|| {
            runtime.observe(self, s);
            // No request is minted before the real bootstrap/fixed-intent gate.
            let Some(category_remaining) = self.capability_military_remaining(s.tick) else {
                runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
                return Ok(vec![]);
            };
            let learned_scope = self.learned_supply_scope(s);
            let mut views = self.capability_views(s)?;
            runtime.retain_learned_views(&mut views, learned_scope.as_ref());
            let authorization = self
                .ledger
                .authorization(AuthorizationId(1))
                .ok_or_else(|| err("supply authorization missing"))?;
            runtime.sync_requests(self.side, s.tick, authorization, &views);
            if runtime
                .last_poll
                .is_some_and(|t| s.tick.0.saturating_sub(t.0) < POLL_TICKS)
            {
                return Ok(vec![]);
            }
            runtime.last_poll = Some(s.tick);
            if runtime.work.values().any(|w| {
                w.row.state == CapabilityWorkState::EmittedUnresolved
                    && self.bridge.job(w.row.job).is_none()
            }) {
                runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
                return Ok(vec![]);
            }
            let Some(cash) = self.capability_cash(s) else {
                runtime.last_error = Some(supply::SupplyReason::UnknownFunding);
                return Ok(vec![]);
            };
            if runtime.work.len() >= MAX_JOBS || self.plans.len() >= MAX_PLAN {
                runtime.last_error = Some(supply::SupplyReason::BoundsExceeded);
                return Ok(vec![]);
            }
            let mut requests: Vec<_> = runtime
                .requests
                .values()
                .filter(|r| runtime.request_allowed(r.demand.binding.mission) && !r.demand.canceled && s.tick < r.demand.binding.expires)
                .filter(|r| learned_scope.as_ref().is_none_or(|scope| scope.contains(&r.demand.binding.mission)))
                .cloned()
                .collect();
            requests.sort_by_key(|r| {
                (
                    std::cmp::Reverse(r.demand.priority),
                    r.demand.binding.request,
                )
            });
            runtime.omitted += requests.len().saturating_sub(supply::MAX_REQUESTS) as u64;
            requests.truncate(supply::MAX_REQUESTS);
            let mut demands = vec![];
            for r in &requests {
                if runtime.pending_value(r.platoon) > 0. {
                    runtime.request_record(s.tick, r, "pending_dedup", vec![]);
                } else {
                    demands.push(r.demand.clone());
                }
            }
            let producers = self
                .capability_producers(s)
                .into_iter()
                .filter(|p| !runtime.quarantined_producer(p.unit, None))
                .collect::<Vec<_>>();
            let products = match runtime.relevant_products(s, &producers) {
                Ok(products) => products,
                Err(reason) => {
                    runtime.last_error = Some(reason);
                    return Ok(vec![]);
                }
            };
            let bindings = demands
                .iter()
                .map(|d| d.binding.clone())
                .collect::<Vec<_>>();
            let context = supply::SupplyContext {
                snapshot: s,
                roster: self.team.roster(),
                producers: &producers,
                products: &products,
                current_bindings: &bindings,
                authorization,
                ledger: &self.ledger,
                category_remaining: Some(category_remaining),
                cash: &cash,
                observed_at: s.tick,
                catalog_revision: runtime.catalog_revision,
            };
            let report = if let Some(action) = self.macro_planner.as_ref()
                .and_then(|parent| parent.controller.active_doctrine()) {
                let profile = ach_core::strategy_policy_v3::doctrine(action)?;
                supply::enumerate_supply_preferred(&context, &demands, profile.factory_preference)
            } else {
                supply::enumerate_supply(&context, &demands)
            };
            runtime.last_error = report.error;
            let mut appended = vec![];
            for decision in report.decisions {
                let r = requests
                    .iter()
                    .find(|r| r.demand.binding.request == decision.request)
                    .expect("advisor input");
                runtime.request_record(s.tick, r, "advice", decision.reasons.clone());
                let Some(key) = decision.recommended else {
                    continue;
                };
                if runtime.work.len() >= MAX_JOBS || self.plans.len() >= MAX_PLAN {
                    break;
                }
                let offer = decision
                    .offers
                    .into_iter()
                    .find(|o| o.key == key)
                    .expect("recommended alternative");
                if offer.key.count != 1 || runtime.pending_value(r.platoon) > 0. {
                    continue;
                }
                let producer = s
                    .own(key.producer)
                    .ok_or_else(|| err("quoted producer absent"))?;
                let index = self.plans.len();
                let step = OpeningBuildStep {
                    kind: OpeningStepKind::Produce,
                    definition: key.definition.clone(),
                    position: producer.position,
                    facing: BuildFacing::South,
                    deadline_ticks: offer.expires.0.saturating_sub(s.tick.0),
                    producer_definition: Some(producer.definition.clone()),
                    require_previous_productive: false,
                    after: Some(vec![]),
                    siting: None,
                    not_before_tick: None,
                };
                // Exact predicted identity/cost passes the existing parent gate
                // before an immutable plan slot is consumed. No admission or
                // charge is created here; the original executor remains final.
                if !self.strategic_job_allowed(s, index, &step)? {
                    continue;
                }
                self.plans.push(step);
                runtime.work.insert(
                    index,
                    BoundWork {
                        row: CapabilityPendingWork {
                            index,
                            job: JobId(1 + index as u64 + u64::from(self.side) * 1_000_000),
                            binding: r.demand.binding.clone(),
                            platoon: r.platoon,
                            offer,
                            state: CapabilityWorkState::Unsubmitted,
                            sequence: None,
                            product: None,
                        },
                        original: r.demand.clone(),
                    },
                );
                runtime.work_record(s.tick, index, "appended");
                appended.push(index);
            }
            Ok(appended)
        })();
        self.capability_supply = Some(runtime);
        result
    }
    pub(super) fn capability_bound_producer(&self, index: usize, unit: UnitId) -> bool {
        self.capability_supply
            .as_ref()
            .and_then(|r| r.work.get(&index))
            .is_none_or(|w| {
                w.row.state == CapabilityWorkState::Unsubmitted && w.row.offer.key.producer == unit
            })
    }
    pub(super) fn capability_job_deadline(&self, index: usize) -> Option<Tick> {
        self.capability_supply
            .as_ref()?
            .work
            .get(&index)
            .map(|w| w.row.offer.expires)
    }
    fn capability_identity(&self, s: &ActorSnapshot, index: usize, producer: UnitId) -> bool {
        self.capability_identity_view(s,index,producer,self.capability_supply.as_ref(),&self.plans,&self.bridge)
    }
    fn capability_identity_view(&self, s: &ActorSnapshot, index: usize, producer: UnitId, runtime: Option<&CapabilitySupplyRuntime>, plans: &[OpeningBuildStep], bridge: &OpeningBridge) -> bool {
        let Some(runtime) = runtime else {
            return true;
        };
        let Some(w) = runtime.work.get(&index) else {
            return true;
        };
        let key = &w.row.offer.key;
        if w.row.state != CapabilityWorkState::Unsubmitted
            || !runtime.request_allowed(w.row.binding.mission)
            || producer != key.producer
            || s.tick >= w.row.offer.expires
            || runtime.quarantined_producer(producer, Some(index))
            || bridge.builder_busy(producer)
            || self.retreating.contains(&producer)
            || self.clearing_exits.contains(&producer)
            || self.team.roster().token(producer)
                != Some(OwnershipToken {
                    owner: key.producer_owner,
                    epoch: key.producer_epoch,
                })
        {
            return false;
        }
        let Some(own) = s.own(producer) else {
            return false;
        };
        let Some(profile) = s.profiles.get(&own.definition) else {
            return false;
        };
        own.active
            && own.health > 0.
            && own.role == UnitRole::Factory
            && key.producer_owner == ControllerId(3)
            && profile.build_options.contains(&key.definition)
            && plans.get(index).is_some_and(|step| {
                step.kind == OpeningStepKind::Produce
                    && step.definition == key.definition
                    && step.after == Some(vec![])
            })
    }
    pub(super) fn capability_job_allowed(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        producer: UnitId,
    ) -> Result<bool, AdapterError> {
        if self.whole_job_enabled() && self.whole_job_has_selected(index) {
            return Ok(self
                .plans
                .get(index)
                .is_some_and(|step| self.whole_job_cached_selected(s, index, producer, step)));
        }
        let Some(runtime) = &self.capability_supply else {
            return Ok(true);
        };
        let Some(work) = runtime.work.get(&index) else {
            return Ok(true);
        };
        if runtime.work.values().any(|w| {
            w.row.state == CapabilityWorkState::EmittedUnresolved
                && self.bridge.job(w.row.job).is_none()
        }) {
            return Ok(false);
        }
        if !self.capability_identity(s, index, producer) {
            return Ok(false);
        }
        let views = self.capability_views(s)?;
        let Some(view) = views
            .iter()
            .find(|v| v.platoon == work.row.platoon && v.mission == work.row.binding.mission)
        else {
            return Ok(false);
        };
        if view.ready_shortfall != Some(work.original.unmet_source_value)
            || view.priority != work.original.priority
            || view.expires < work.original.binding.expires
        {
            return Ok(false);
        }
        let Some(category) = self.capability_military_remaining(s.tick) else {
            return Ok(false);
        };
        let Some(cash) = self.capability_cash(s) else {
            return Ok(false);
        };
        let producers = self.capability_producers(s);
        let Ok(products) = runtime.relevant_products(s, &producers) else {
            return Ok(false);
        };
        let binding = [work.original.binding.clone()];
        let Some(authorization) = self.ledger.authorization(AuthorizationId(1)) else {
            return Ok(false);
        };
        let context = supply::SupplyContext {
            snapshot: s,
            roster: self.team.roster(),
            producers: &producers,
            products: &products,
            current_bindings: &binding,
            authorization,
            ledger: &self.ledger,
            category_remaining: Some(category),
            cash: &cash,
            observed_at: s.tick,
            catalog_revision: runtime.catalog_revision,
        };
        Ok(supply::refresh_selection(
            &context,
            &work.original,
            &work.original,
            &work.row.offer.key,
        )
        .is_ok_and(|current| {
            current.cost == work.row.offer.cost
                && current.build_work == work.row.offer.build_work
                && current.nominal_source_value == work.row.offer.nominal_source_value
        }))
    }
    pub(super) fn capability_before_emit(&self,s:&ActorSnapshot,index:usize,producer:UnitId,job:JobId)->Result<(),AdapterError>{
        self.capability_before_emit_view(s,index,producer,job,self.capability_supply.as_ref(),&self.plans,&self.bridge,&self.ledger)
    }
    #[expect(clippy::too_many_arguments, reason = "Admission checks an explicit staged plan, bridge, and budget view before emission.")]
    fn capability_before_emit_view(
        &self,
        s: &ActorSnapshot,
        index: usize,
        producer: UnitId,
        job: JobId,
        runtime: Option<&CapabilitySupplyRuntime>,
        plans: &[OpeningBuildStep],
        bridge: &OpeningBridge,
        ledger: &BudgetLedger,
    ) -> Result<(), AdapterError> {
        let Some(runtime) = runtime else {
            return Ok(());
        };
        let Some(w) = runtime.work.get(&index) else {
            return Ok(());
        };
        // This is AFTER reserve+commit. Do not enumerate against reduced free
        // funding a second time: prove this exact job's existing hold instead.
        let views = self.capability_views(s)?;
        if !self.capability_identity_view(s, index, producer, Some(runtime), plans, bridge)
            || w.row.job != job
            || ledger.reservation_charge(ReservationId(job.0)) != Some(w.row.offer.cost)
            || !views.iter().any(|v| {
                v.platoon == w.row.platoon
                    && v.mission == w.row.binding.mission
                    && v.ready_shortfall == Some(w.original.unmet_source_value)
                    && v.priority == w.original.priority
                    && v.expires >= w.original.binding.expires
            })
        {
            return Err(err("stale capability binding or absent own reservation"));
        }
        Ok(())
    }
    pub(super) fn record_capability_emitted(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        proposal: &CommandProposal,
    ) {
        let Some(runtime) = &mut self.capability_supply else {
            return;
        };
        let Some(w) = runtime.work.get_mut(&index) else {
            return;
        };
        // Mark irrevocable FIRST: even a missing sequence is unresolved spend.
        w.row.state = CapabilityWorkState::EmittedUnresolved;
        w.row.sequence = self.pending.sequence_for_proposal(proposal.id);
        runtime.work_record(s.tick, index, "emitted");
    }
    pub(super) fn record_capability_dispatch(
        &mut self,
        s: &ActorSnapshot,
        index: usize,
        job: JobId,
    ) {
        if let Some(runtime) = &mut self.capability_supply
            && runtime.work.contains_key(&index)
        {
            runtime.work_record(s.tick, index, "bridge_registered");
        }
        self.record_multiwave_capability_dispatch(s.tick, index, job);
    }

    fn record_multiwave_capability_dispatch(&mut self, tick: Tick, index: usize, job: JobId) {
        if let Some(operations) = &mut self.operations
            && operations.captures_multiwave_polls()
            && let Some(work) = self
                .capability_supply
                .as_ref()
                .and_then(|runtime| runtime.work.get(&index))
        {
            let cost = work.row.offer.cost;
            if work.row.job == job
                && cost != ResourceAmount::default()
                && self.ledger.reservation_charge(ReservationId(job.0)) == Some(cost)
            {
                operations.record_multiwave_capability_dispatch(
                    tick,
                    &self.team,
                    work.row.binding.mission,
                    job,
                );
            }
        }
    }
    pub(super) fn retire_capability_unsubmitted(
        &mut self,
        s: &ActorSnapshot,
    ) -> Result<(), AdapterError> {
        let Some(mut runtime) = self.capability_supply.take() else {
            return Ok(());
        };
        let result = (|| {
            for index in runtime.work.keys().copied().collect::<Vec<_>>() {
                let w = &runtime.work[&index];
                if w.row.state != CapabilityWorkState::Unsubmitted {
                    continue;
                }
                if self.submitted.contains(&index)
                    || self.bridge.job(w.row.job).is_some()
                    || w.row.sequence.is_some()
                {
                    return Err(err("cannot retire capability work with dispatch evidence"));
                }
                // No queue emission occurred. A reservation made this update can
                // safely release its full hold; no spend receipt can exist.
                if self
                    .ledger
                    .reservation_charge(ReservationId(w.row.job.0))
                    .is_some()
                {
                    self.ledger.cancel(ReservationId(w.row.job.0))?;
                }
                runtime.work.get_mut(&index).expect("retained").row.state =
                    CapabilityWorkState::RetiredUnsubmitted;
                runtime.work_record(s.tick, index, "retired_zero_emission");
            }
            Ok(())
        })();
        self.capability_supply = Some(runtime);
        result
    }
}
