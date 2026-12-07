//! Bounded actor-legal capability alternatives (ACH-1227). Advisory only.
//! No commands, job IDs, reservations, spending, delivery credit or factory scheduler.
use crate::opening_policy::{CashFlow, bounded_demand};
use crate::{
    ActorSnapshot, Authorization, AuthorizationId, BudgetLedger, ControllerId, MissionKey,
    OwnershipToken, RequestId, ResourceAmount, Roster, Tick, UnitId, UnitRole,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const SUPPLY_SCHEMA: &str = "ach-capability-supply-v1";
pub const MAX_REQUESTS: usize = 16;
pub const MAX_PRODUCERS: usize = 32;
pub const MAX_PRODUCTS: usize = 128;
pub const MAX_OFFERS: usize = 256;
pub const MAX_COMPOSITION: u8 = 4;
const WINDOW_SECONDS: f64 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    Artillery,
    AntiAir,
    Recon,
    GroundCombat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandBinding {
    pub request: RequestId,
    pub revision: u32,
    pub mission: MissionKey,
    pub requester: ControllerId,
    pub epoch: u64,
    pub issued: Tick,
    pub expires: Tick,
    pub authorization: AuthorizationId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupplyDemand {
    pub binding: DemandBinding,
    pub canceled: bool,
    pub priority: u8,
    pub unmet_source_value: f64,
    pub role: UnitRole,
    pub min_design_health: f32,
    pub min_firing_range: f32,
    pub min_speed: f32,
    pub capabilities: Vec<Capability>,
    pub max_units: u8,
}

/// Supplied only from legal catalog facts. Missing fields are NOT empty facts.
#[derive(Clone, Debug)]
pub struct ProductRequirements {
    pub definition: String,
    pub capabilities: Option<Vec<Capability>>,
    /// Effect-specific weapon range; a unit's largest gun cannot certify AA range.
    pub capability_ranges: Vec<(Capability, f32)>,
    pub required_active_definitions: Option<Vec<String>>,
}

/// Busy status comes from the existing host's jobs/queue, never from unit activity.
#[derive(Clone, Copy, Debug)]
pub struct ProducerFacts {
    pub unit: UnitId,
    pub token: OwnershipToken,
    pub idle: Option<bool>,
}

pub struct SupplyContext<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub roster: &'a Roster,
    pub producers: &'a [ProducerFacts],
    pub products: &'a [ProductRequirements],
    pub current_bindings: &'a [DemandBinding],
    /// Original host authorization, not a fresh planner grant.
    pub authorization: &'a Authorization,
    pub ledger: &'a BudgetLedger,
    /// Same-tick MILITARY remainder; this slice offers Combat products only.
    pub category_remaining: Option<ResourceAmount>,
    pub cash: &'a CashFlow,
    pub observed_at: Tick,
    pub catalog_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferKey {
    pub binding: DemandBinding,
    pub producer: UnitId,
    pub producer_owner: ControllerId,
    pub producer_epoch: u64,
    pub definition: String,
    pub count: u8,
    pub catalog_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupplyOffer {
    pub key: OfferKey,
    pub expires: Tick,
    pub cost: ResourceAmount,
    pub build_work: f64,
    pub nominal_source_value: f64,
    pub remaining_shortfall: f64,
    /// Continuous-power factory completion forecast, NOT release or delivery ETA.
    pub nominal_completion: Tick,
    pub release_at: Option<Tick>,
    pub assembled_at: Option<Tick>,
    pub ready_at: Option<Tick>,
    pub delivered_at: Option<Tick>,
    pub streamed_per_second: ResourceAmount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SupplyReason {
    Canceled,
    Expired,
    StaleRequest,
    StaleAuthority,
    InvalidInput,
    BoundsExceeded,
    UnknownFunding,
    UnknownProducer,
    UnknownPrerequisites,
    UnknownCapability,
    ProducerLost,
    ProducerBusy,
    MenuUnavailable,
    MissingPrerequisite,
    WrongCapability,
    LifetimeMetal,
    LifetimeEnergy,
    CategoryMetal,
    CategoryAllocation,
    CategoryEnergy,
    StreamMetal,
    StreamEnergy,
    CompletionTooLate,
    NoMatch,
    CompetingRequest,
}
impl SupplyReason {
    pub fn unknown(self) -> bool {
        matches!(
            self,
            Self::UnknownFunding
                | Self::UnknownProducer
                | Self::UnknownPrerequisites
                | Self::UnknownCapability
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupplyOutcome {
    Alternatives,
    Defer,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupplyDecision {
    pub request: RequestId,
    pub revision: u32,
    pub outcome: SupplyOutcome,
    pub offers: Vec<SupplyOffer>,
    /// Joint shadow recommendation; no commitment. Defer always remains available.
    pub recommended: Option<OfferKey>,
    pub defer_available: bool,
    pub reasons: Vec<SupplyReason>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SupplyReport {
    pub schema: String,
    pub decisions: Vec<SupplyDecision>,
    pub error: Option<SupplyReason>,
}

fn demand_problem(c: &SupplyContext<'_>, d: &SupplyDemand) -> Option<SupplyReason> {
    let b = &d.binding;
    if d.canceled {
        return Some(SupplyReason::Canceled);
    }
    if c.snapshot.tick >= b.expires || c.snapshot.tick >= c.authorization.expires {
        return Some(SupplyReason::Expired);
    }
    if b.request.0 == 0
        || b.revision == 0
        || b.mission.id.0 == 0
        || b.mission.revision == 0
        || b.requester.0 == 0
        || b.epoch == 0
        || b.issued > c.snapshot.tick
        || b.issued >= b.expires
        || d.max_units == 0
        || d.max_units > MAX_COMPOSITION
        || d.capabilities.len() > 4
        || !d.unmet_source_value.is_finite()
        || d.unmet_source_value <= 0.
        || [d.min_design_health, d.min_firing_range, d.min_speed]
            .iter()
            .any(|x| !x.is_finite() || *x < 0.)
    {
        return Some(SupplyReason::InvalidInput);
    }
    if b.authorization != c.authorization.id {
        return Some(SupplyReason::StaleAuthority);
    }
    if !c.current_bindings.iter().any(|current| current == b) {
        return Some(SupplyReason::StaleRequest);
    }
    None
}

fn gate(
    cost: ResourceAmount,
    rate: ResourceAmount,
    free: ResourceAmount,
    category: ResourceAmount,
    cash: &CashFlow,
) -> Vec<SupplyReason> {
    let mut reasons = vec![];
    for (available, needed, reason) in [
        (free.metal, cost.metal, SupplyReason::LifetimeMetal),
        (free.energy, cost.energy, SupplyReason::LifetimeEnergy),
        (category.metal, cost.metal, SupplyReason::CategoryMetal),
        (category.energy, cost.energy, SupplyReason::CategoryEnergy),
    ] {
        if available + 1e-7 < needed {
            reasons.push(reason);
        }
    }
    match cash.can_start(rate, WINDOW_SECONDS) {
        Err(_) => reasons.push(SupplyReason::UnknownFunding),
        Ok(false) => {
            // Same predicate, component names only; CashFlow owns admission.
            let remaining = |stock, income, upkeep, committed, additional| {
                stock + (income - upkeep - committed - additional) * WINDOW_SECONDS
            };
            if remaining(
                cash.stocks.metal,
                cash.income_per_second.metal,
                cash.upkeep_per_second.metal,
                cash.committed_per_second.metal,
                rate.metal,
            ) < -1e-7
            {
                reasons.push(SupplyReason::StreamMetal);
            }
            if remaining(
                cash.stocks.energy,
                cash.income_per_second.energy,
                cash.upkeep_per_second.energy,
                cash.committed_per_second.energy,
                rate.energy,
            ) < -1e-7
            {
                reasons.push(SupplyReason::StreamEnergy);
            }
        }
        Ok(true) => (),
    }
    reasons
}

fn candidates(
    c: &SupplyContext<'_>,
    d: &SupplyDemand,
    free: ResourceAmount,
    category: ResourceAmount,
    qualified_only: bool,
) -> SupplyDecision {
    let mut result = SupplyDecision {
        request: d.binding.request,
        revision: d.binding.revision,
        outcome: SupplyOutcome::Defer,
        offers: vec![],
        recommended: None,
        defer_available: true,
        reasons: vec![],
    };
    if let Some(reason) = demand_problem(c, d) {
        result.reasons.push(reason);
        return result;
    }
    for producer in c.producers {
        let Some(unit) = c
            .snapshot
            .own(producer.unit)
            .filter(|u| u.active && u.health.is_finite() && u.health > 0.)
        else {
            result.reasons.push(SupplyReason::ProducerLost);
            continue;
        };
        if c.roster.token(unit.id) != Some(producer.token) {
            result.reasons.push(SupplyReason::StaleAuthority);
            continue;
        }
        match producer.idle {
            None => {
                result.reasons.push(SupplyReason::UnknownProducer);
                continue;
            }
            Some(false) => {
                result.reasons.push(SupplyReason::ProducerBusy);
                continue;
            }
            Some(true) => (),
        }
        let Some(factory) = c.snapshot.profiles.get(&unit.definition) else {
            result.reasons.push(SupplyReason::UnknownProducer);
            continue;
        };
        if unit.role != UnitRole::Factory || factory.role != UnitRole::Factory {
            result.reasons.push(SupplyReason::MenuUnavailable);
            continue;
        }
        if !factory.build_power.is_finite() || factory.build_power <= 0. {
            result.reasons.push(SupplyReason::UnknownProducer);
            continue;
        }
        if factory.build_options.is_empty() {
            result.reasons.push(SupplyReason::MenuUnavailable);
        }
        if factory.build_options.len() > MAX_PRODUCTS {
            result.reasons.push(SupplyReason::BoundsExceeded);
            continue;
        }
        let menu: BTreeSet<_> = factory.build_options.iter().collect();
        for definition in menu {
            let Some(product) = c.snapshot.profiles.get(definition) else {
                result.reasons.push(SupplyReason::UnknownPrerequisites);
                continue;
            };
            if product.role != UnitRole::Combat
                || product.role != d.role
                || product.health < d.min_design_health
                || product.range < d.min_firing_range
                || product.speed < d.min_speed
            {
                result.reasons.push(SupplyReason::WrongCapability);
                continue;
            }
            if !product.cost.valid()
                || !product.build_time.is_finite()
                || product.build_time <= 0.
                || [product.health, product.range, product.speed]
                    .iter()
                    .any(|x| !x.is_finite() || *x < 0.)
            {
                result.reasons.push(SupplyReason::InvalidInput);
                continue;
            }
            let Some(facts) = c.products.iter().find(|p| p.definition == *definition) else {
                result.reasons.push(SupplyReason::UnknownPrerequisites);
                continue;
            };
            let Some(prerequisites) = &facts.required_active_definitions else {
                result.reasons.push(SupplyReason::UnknownPrerequisites);
                continue;
            };
            if prerequisites.len() > MAX_PRODUCTS {
                result.reasons.push(SupplyReason::BoundsExceeded);
                continue;
            }
            if prerequisites.iter().any(|p| {
                !c.snapshot.units.iter().any(|u| {
                    u.definition == *p && u.active && u.health.is_finite() && u.health > 0.
                })
            }) {
                result.reasons.push(SupplyReason::MissingPrerequisite);
                continue;
            }
            if !d.capabilities.is_empty() {
                let Some(capabilities) = &facts.capabilities else {
                    result.reasons.push(SupplyReason::UnknownCapability);
                    continue;
                };
                if !d.capabilities.iter().all(|cap| capabilities.contains(cap)) {
                    result.reasons.push(SupplyReason::WrongCapability);
                    continue;
                }
                if d.min_firing_range > 0. {
                    let ranges: Option<Vec<_>> = d
                        .capabilities
                        .iter()
                        .map(|cap| {
                            facts
                                .capability_ranges
                                .iter()
                                .find(|(kind, _)| kind == cap)
                                .map(|(_, range)| *range)
                        })
                        .collect();
                    match ranges {
                        None => {
                            result.reasons.push(SupplyReason::UnknownCapability);
                            continue;
                        }
                        Some(ranges)
                            if ranges
                                .iter()
                                .any(|r| !r.is_finite() || *r < d.min_firing_range) =>
                        {
                            result.reasons.push(SupplyReason::WrongCapability);
                            continue;
                        }
                        _ => (),
                    }
                }
            }
            // Existing allocator's source-value convention, not damage/usefulness.
            let value = product.cost.metal + product.cost.energy / 60.;
            if !value.is_finite() || value <= 0. {
                result.reasons.push(SupplyReason::InvalidInput);
                continue;
            }
            let needed = (d.unmet_source_value / value)
                .ceil()
                .min(f64::from(d.max_units)) as u8;
            for count in 1..=needed {
                let cost = product.cost.scale(f64::from(count));
                let work = product.build_time * f64::from(count);
                let seconds = work / factory.build_power;
                let duration = (seconds * 30.).ceil();
                if !cost.valid()
                    || !duration.is_finite()
                    || duration < 0.
                    || duration >= u64::MAX as f64
                {
                    result.reasons.push(SupplyReason::InvalidInput);
                    continue;
                }
                let Some(completion) = c.snapshot.tick.0.checked_add(duration as u64) else {
                    result.reasons.push(SupplyReason::InvalidInput);
                    continue;
                };
                if completion >= d.binding.expires.0.min(c.authorization.expires.0) {
                    result.reasons.push(SupplyReason::CompletionTooLate);
                    continue;
                }
                let Ok(rate) = bounded_demand(cost, seconds, WINDOW_SECONDS) else {
                    result.reasons.push(SupplyReason::InvalidInput);
                    continue;
                };
                let problems = if qualified_only {
                    vec![]
                } else {
                    gate(cost, rate, free, category, c.cash)
                };
                if !problems.is_empty() {
                    result.reasons.extend(problems);
                    continue;
                }
                let nominal = value * f64::from(count);
                if result.offers.len() >= MAX_OFFERS {
                    result.offers.clear();
                    result.reasons = vec![SupplyReason::BoundsExceeded];
                    return result;
                }
                result.offers.push(SupplyOffer {
                    key: OfferKey {
                        binding: d.binding.clone(),
                        producer: unit.id,
                        producer_owner: producer.token.owner,
                        producer_epoch: producer.token.epoch,
                        definition: definition.clone(),
                        count,
                        catalog_revision: c.catalog_revision,
                    },
                    expires: Tick(d.binding.expires.0.min(c.authorization.expires.0)),
                    cost,
                    build_work: work,
                    nominal_source_value: nominal,
                    remaining_shortfall: (d.unmet_source_value - nominal).max(0.),
                    nominal_completion: Tick(completion),
                    release_at: None,
                    assembled_at: None,
                    ready_at: None,
                    delivered_at: None,
                    streamed_per_second: rate,
                });
            }
        }
    }
    result.offers.sort_by(|a, b| {
        a.remaining_shortfall
            .total_cmp(&b.remaining_shortfall)
            .then(a.cost.metal.total_cmp(&b.cost.metal))
            .then(a.cost.energy.total_cmp(&b.cost.energy))
            .then(a.key.producer.cmp(&b.key.producer))
            .then(a.key.definition.cmp(&b.key.definition))
            .then(a.key.count.cmp(&b.key.count))
    });
    result.reasons.sort();
    result.reasons.dedup();
    result.outcome = if !result.offers.is_empty() {
        SupplyOutcome::Alternatives
    } else if result.reasons.iter().any(|r| r.unknown()) {
        SupplyOutcome::Unknown
    } else {
        SupplyOutcome::Defer
    };
    if result.offers.is_empty() && result.reasons.is_empty() {
        result.reasons.push(SupplyReason::NoMatch);
    }
    result
}

/// Alternatives are individually feasible; only recommendations share a shadow
/// pool. Neither alternatives nor recommendations reserve or deliver anything.
pub fn enumerate_supply(c: &SupplyContext<'_>, demands: &[SupplyDemand]) -> SupplyReport {
    enumerate_supply_inner(c, demands, false, &[])
}
/// Apply preference only to already feasible alternatives before shadow allocation.
pub fn enumerate_supply_preferred(c: &SupplyContext<'_>, demands: &[SupplyDemand], preference: &[&str]) -> SupplyReport {
    enumerate_supply_inner(c, demands, false, preference)
}
/// Actual original non-money pass, with complete vectors and original ordering.
/// It does not create legal offers or recommend spending. Finish money once over
/// these cached candidates; never call enumeration again for the same frame.
pub fn prepare_supply(c: &SupplyContext<'_>, demands: &[SupplyDemand]) -> SupplyReport {
    enumerate_supply_inner(c, demands, true, &[])
}
/// Reorder a prepared non-money report before its ordinary money and shadow checks.
pub fn prefer_supply_report(report: &mut SupplyReport, preference: &[&str]) {
    for decision in &mut report.decisions {
        decision.offers.sort_by_key(|offer| preference.iter().position(|name| *name == offer.key.definition)
            .unwrap_or(preference.len()));
    }
}
fn enumerate_supply_inner(
    c: &SupplyContext<'_>,
    demands: &[SupplyDemand],
    qualified_only: bool,
    preference: &[&str],
) -> SupplyReport {
    let mut report = SupplyReport {
        schema: SUPPLY_SCHEMA.into(),
        decisions: vec![],
        error: None,
    };
    let duplicate =
        |values: Vec<u64>| values.iter().copied().collect::<BTreeSet<_>>().len() != values.len();
    if demands.len() > MAX_REQUESTS
        || c.producers.len() > MAX_PRODUCERS
        || c.products.len() > MAX_PRODUCTS
        || c.current_bindings.len() > MAX_REQUESTS
        || c.snapshot.units.len() > 4096
    {
        report.error = Some(SupplyReason::BoundsExceeded);
        return report;
    }
    if duplicate(demands.iter().map(|d| d.binding.request.0).collect())
        || duplicate(c.producers.iter().map(|p| p.unit.0).collect())
        || duplicate(c.current_bindings.iter().map(|b| b.request.0).collect())
        || c.products
            .iter()
            .map(|p| &p.definition)
            .collect::<BTreeSet<_>>()
            .len()
            != c.products.len()
    {
        report.error = Some(SupplyReason::InvalidInput);
        return report;
    }
    if c.snapshot.validate().is_err() {
        report.error = Some(SupplyReason::InvalidInput);
        return report;
    }
    let used = c.ledger.used(c.authorization.id);
    if c.ledger
        .authorization(c.authorization.id)
        .is_none_or(|original| {
            original.limit != c.authorization.limit || original.expires != c.authorization.expires
        })
    {
        report.error = Some(SupplyReason::StaleAuthority);
        return report;
    }
    let Some(category) = c.category_remaining.filter(|r| r.valid()) else {
        report.error = Some(SupplyReason::UnknownFunding);
        return report;
    };
    if c.observed_at != c.snapshot.tick
        || !c.authorization.limit.valid()
        || !used.valid()
        || !c.authorization.limit.covers(used)
        || c.cash
            .can_start(ResourceAmount::default(), WINDOW_SECONDS)
            .is_err()
    {
        report.error = Some(SupplyReason::UnknownFunding);
        return report;
    }
    let free = c.authorization.limit.minus(used);
    let mut ordered: Vec<_> = demands.iter().collect();
    ordered.sort_by_key(|d| (std::cmp::Reverse(d.priority), d.binding.request));
    let (mut shadow_free, mut shadow_category, mut shadow_cash) = (free, category, c.cash.clone());
    let mut claimed = BTreeSet::new();
    for d in ordered {
        let mut decision = candidates(c, d, free, category, qualified_only);
        if !preference.is_empty() {
            decision.offers.sort_by_key(|offer| preference.iter().position(|name| *name == offer.key.definition)
                .unwrap_or(preference.len()));
        }
        if qualified_only {
            report.decisions.push(decision);
            continue;
        }
        for offer in &decision.offers {
            if claimed.contains(&offer.key.producer)
                || !gate(
                    offer.cost,
                    offer.streamed_per_second,
                    shadow_free,
                    shadow_category,
                    &shadow_cash,
                )
                .is_empty()
            {
                continue;
            }
            decision.recommended = Some(offer.key.clone());
            claimed.insert(offer.key.producer);
            shadow_free = shadow_free.minus(offer.cost);
            shadow_category = shadow_category.minus(offer.cost);
            shadow_cash = shadow_cash
                .with_reserved(offer.streamed_per_second)
                .expect("validated finite bounded rates");
            break;
        }
        if !decision.offers.is_empty() && decision.recommended.is_none() {
            decision.reasons.push(SupplyReason::CompetingRequest);
        }
        report.decisions.push(decision);
    }
    report
}

/// Recheck the entire CURRENT legal input before existing host admission. No
/// expiry renewal, job identity minting, resource reservation or queue mutation.
pub fn refresh_selection(
    c: &SupplyContext<'_>,
    demand: &SupplyDemand,
    original: &SupplyDemand,
    key: &OfferKey,
) -> Result<SupplyOffer, SupplyReason> {
    if demand.canceled {
        return Err(SupplyReason::Canceled);
    }
    if demand != original || demand.binding != key.binding {
        return Err(SupplyReason::StaleRequest);
    }
    let report = enumerate_supply(c, std::slice::from_ref(demand));
    if let Some(error) = report.error {
        return Err(error);
    }
    let decision = report
        .decisions
        .into_iter()
        .next()
        .ok_or(SupplyReason::NoMatch)?;
    decision
        .offers
        .into_iter()
        .find(|o| o.key == *key)
        .ok_or_else(|| {
            decision
                .reasons
                .first()
                .copied()
                .unwrap_or(SupplyReason::NoMatch)
        })
}

/// Final money checks over the owned original-pass candidates. The allowance is
/// one exact candidate's alternate cap view, never simultaneous grants. Host
/// invalidates the frame after any actual admission.
pub fn finish_supply_money(
    prepared: &SupplyReport,
    free: ResourceAmount,
    cash: &CashFlow,
    mut allowance: impl FnMut(&SupplyOffer) -> Option<ResourceAmount>,
) -> SupplyReport {
    let mut result = prepared.clone();
    let mut claimed = BTreeSet::new();
    let mut spent = ResourceAmount::default();
    let mut shadow_cash = cash.clone();
    for d in &mut result.decisions {
        d.recommended = None;
        d.offers.retain(|offer| {
            let Some(category) = allowance(offer) else {
                d.reasons.push(SupplyReason::CategoryAllocation);
                return false;
            };
            let problems = gate(offer.cost, offer.streamed_per_second, free, category, cash);
            d.reasons.extend(problems.iter().copied());
            problems.is_empty()
        });
        for offer in &d.offers {
            let Some(category) = allowance(offer) else {
                continue;
            };
            if !category.covers(spent)
                || claimed.contains(&offer.key.producer)
                || !gate(
                    offer.cost,
                    offer.streamed_per_second,
                    free.minus(spent),
                    category.minus(spent),
                    &shadow_cash,
                )
                .is_empty()
            {
                continue;
            }
            d.recommended = Some(offer.key.clone());
            claimed.insert(offer.key.producer);
            spent = spent.plus(offer.cost);
            shadow_cash = shadow_cash
                .with_reserved(offer.streamed_per_second)
                .expect("validated finite bounded rates");
            break;
        }
        d.reasons.sort();
        d.reasons.dedup();
        d.outcome = if !d.offers.is_empty() {
            SupplyOutcome::Alternatives
        } else if d.reasons.iter().any(|r| r.unknown()) {
            SupplyOutcome::Unknown
        } else {
            SupplyOutcome::Defer
        };
    }
    result
}
