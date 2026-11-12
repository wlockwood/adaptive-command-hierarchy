//! Advisory whole-job cap allocation. No grant, command, cash or completion credit.
//! Quote qualification is copied from the original Host non-money pass. This
//! module checks its identities/prices/capability facts; it never runs that pass.
use crate::capability_supply::Capability;
use crate::strategic_opening::{CategoryAmounts, MacroCategory};
use crate::{AuthorizationId, ControllerId, CoreError, JobId, ResourceAmount, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::BTreeSet};

pub const MAX_QUOTES_PER_CATEGORY: usize = 32;
pub const MAX_PRODUCTS: usize = 128;
pub const MAX_DEMANDS: usize = 32;
pub const MAX_ADMITTED_JOBS: usize = 256;
pub const MAX_PAIRS: usize = 2 * MAX_QUOTES_PER_CATEGORY * (MAX_QUOTES_PER_CATEGORY + 1);
pub const fn index(c: MacroCategory) -> usize {
    match c {
        MacroCategory::Economy => 0,
        MacroCategory::Military => 1,
    }
}
fn category(i: usize) -> MacroCategory {
    if i == 0 {
        MacroCategory::Economy
    } else {
        MacroCategory::Military
    }
}
fn get(a: CategoryAmounts, i: usize) -> ResourceAmount {
    a.get(category(i))
}
fn set(a: &mut CategoryAmounts, i: usize, value: ResourceAmount) {
    if i == 0 {
        a.economy = value
    } else {
        a.military = value
    }
}

/// Same tick is insufficient: submissions/ownership/charges may change within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteFrame {
    pub tick: Tick,
    pub snapshot_revision: u64,
    pub charge_version: u64,
    pub intent_epoch: u64,
    pub intent_revision: u64,
    pub catalog_revision: u64,
    pub catalog_hash: [u8; 32],
    pub authorization: AuthorizationId,
    pub expires: Tick,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct QuoteKey {
    /// Original same-pass cache ordinal; binds site/facing/producer/request.
    pub candidate: u64,
    pub demand: u64,
    pub revision: u32,
    pub producer: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub definition: String,
    pub count: u8,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WholeJobQuote {
    pub key: QuoteKey,
    pub frame: QuoteFrame,
    pub expires: Tick,
    pub cost: ResourceAmount,
    pub non_money_qualified: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceProduct {
    pub definition: String,
    pub category: MacroCategory,
    pub unit_cost: ResourceAmount,
    pub capabilities: Option<Vec<Capability>>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Demand {
    pub id: u64,
    pub revision: u32,
    pub category: MacroCategory,
    pub priority: u8,
    pub expires: Tick,
    pub capabilities: Vec<Capability>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QuoteFeedback {
    pub frame: Option<QuoteFrame>,
    pub complete: bool,
    pub quotes: Vec<WholeJobQuote>,
}
impl QuoteFeedback {
    pub fn unknown() -> Self {
        Self {
            frame: None,
            complete: false,
            quotes: vec![],
        }
    }
    pub fn known(frame: QuoteFrame, quotes: Vec<WholeJobQuote>) -> Self {
        Self {
            frame: Some(frame),
            complete: true,
            quotes,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationInput {
    pub enabled: bool,
    pub frame: QuoteFrame,
    pub limit: ResourceAmount,
    /// Paid/held baseline, excluding category charges and unreserved mandatory work.
    pub baseline: ResourceAmount,
    pub pending_mandatory: ResourceAmount,
    pub charges: CategoryAmounts,
    pub caps: CategoryAmounts,
    /// Existing Strategy priorities, never selected or learned by this helper.
    pub priorities: [u8; 2],
    pub catalog_revision: u64,
    pub catalog_hash: [u8; 32],
    pub products: Vec<SourceProduct>,
    pub demands: Vec<Demand>,
    pub feedback: [QuoteFeedback; 2],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Knowledge {
    Unknown,
    KnownNoDemand,
    KnownNoQualifiedWork,
    KnownQuotes,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeedbackReport {
    pub knowledge: Knowledge,
    pub valid_quotes: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum QuoteProblem {
    Frame,
    Expired,
    Catalog,
    Definition,
    Price,
    Capability,
    Demand,
    Ownership,
    NonMoneyQualification,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RejectedQuote {
    pub category: MacroCategory,
    pub key: QuoteKey,
    pub reason: QuoteProblem,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refusal {
    CeilingBelowQuote,
    DonorUnknown,
    DonorProtected,
    NumericalConservation,
    HigherPriorityReceiver,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReceiverRefusal {
    pub quote: QuoteKey,
    pub reason: Refusal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Disabled,
    Unchanged,
    Reallocated,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transfer {
    pub receiver: MacroCategory,
    pub donor: MacroCategory,
    pub quote: WholeJobQuote,
    pub protected_donor: Option<WholeJobQuote>,
    pub amount: ResourceAmount,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllocationDecision {
    pub candidate: Option<QuoteKey>,
    pub frame: QuoteFrame,
    pub before: CategoryAmounts,
    pub after: CategoryAmounts,
    pub charges: CategoryAmounts,
    pub baseline: ResourceAmount,
    pub pending_mandatory: ResourceAmount,
    pub limit: ResourceAmount,
    pub outcome: Outcome,
    pub transfer: Option<Transfer>,
    pub feedback: [FeedbackReport; 2],
    pub rejected: Vec<RejectedQuote>,
    pub refusals: Vec<ReceiverRefusal>,
    pub examined_pairs: usize,
}

fn valid_input(i: &AllocationInput) -> bool {
    let amounts = [
        i.limit,
        i.baseline,
        i.pending_mandatory,
        i.charges.economy,
        i.charges.military,
        i.caps.economy,
        i.caps.military,
    ];
    if !amounts.iter().all(|a| a.valid())
        || i.products.len() > MAX_PRODUCTS
        || i.demands.len() > MAX_DEMANDS
        || i.feedback
            .iter()
            .any(|f| f.quotes.len() > MAX_QUOTES_PER_CATEGORY)
        || i.frame.snapshot_revision == 0
        || i.frame.intent_epoch == 0
        || i.frame.intent_revision == 0
        || i.frame.catalog_revision == 0
        || i.frame.authorization.0 == 0
        || i.frame.catalog_hash == [0; 32]
        || i.frame.tick >= i.frame.expires
    {
        return false;
    }
    let protected = i.baseline.plus(i.pending_mandatory);
    if !protected.valid()
        || !i.caps.total().valid()
        || !i.charges.total().valid()
        || !i.caps.economy.covers(i.charges.economy)
        || !i.caps.military.covers(i.charges.military)
        || !i.limit.covers(protected.plus(i.caps.total()))
    {
        return false;
    }
    let mut names = BTreeSet::new();
    if i.products.iter().any(|p| {
        p.definition.is_empty()
            || p.definition.len() > 96
            || !names.insert(&p.definition)
            || !p.unit_cost.valid()
            || !(p.unit_cost.metal + p.unit_cost.energy / 60.).is_finite()
            || p.capabilities.as_ref().is_some_and(|c| c.len() > 4)
    }) {
        return false;
    }
    let mut demands = BTreeSet::new();
    if i.demands.iter().any(|d| {
        d.id == 0
            || d.revision == 0
            || !demands.insert(d.id)
            || d.expires <= i.frame.tick
            || d.capabilities.len() > 4
    }) {
        return false;
    }
    !i.feedback
        .iter()
        .flat_map(|f| &f.quotes)
        .any(|q| q.key.definition.is_empty() || q.key.definition.len() > 96)
}
fn quote_problem(i: &AllocationInput, c: usize, q: &WholeJobQuote) -> Option<QuoteProblem> {
    use QuoteProblem as P;
    if q.frame != i.frame {
        return Some(P::Frame);
    }
    if q.expires <= i.frame.tick || q.expires > i.frame.expires {
        return Some(P::Expired);
    }
    if i.catalog_revision != i.frame.catalog_revision || i.catalog_hash != i.frame.catalog_hash {
        return Some(P::Catalog);
    }
    if q.key.candidate == 0 || q.key.owner.0 == 0 || q.key.epoch == 0 {
        return Some(P::Ownership);
    }
    if !q.non_money_qualified {
        return Some(P::NonMoneyQualification);
    }
    let Some(d) = i
        .demands
        .iter()
        .find(|d| d.id == q.key.demand && d.revision == q.key.revision && index(d.category) == c)
    else {
        return Some(P::Demand);
    };
    if q.expires > d.expires {
        return Some(P::Expired);
    }
    let Some(p) = i
        .products
        .iter()
        .find(|p| p.definition == q.key.definition && index(p.category) == c)
    else {
        return Some(P::Definition);
    };
    if q.key.count == 0
        || q.key.count > 4
        || !q.cost.valid()
        || q.cost != p.unit_cost.scale(f64::from(q.key.count))
    {
        return Some(P::Price);
    }
    if !d.capabilities.is_empty()
        && p.capabilities
            .as_ref()
            .is_none_or(|caps| d.capabilities.iter().any(|cap| !caps.contains(cap)))
    {
        return Some(P::Capability);
    }
    None
}
fn quote_order(a: &WholeJobQuote, b: &WholeJobQuote) -> Ordering {
    (a.cost.metal + a.cost.energy / 60.)
        .total_cmp(&(b.cost.metal + b.cost.energy / 60.))
        .then(a.cost.metal.total_cmp(&b.cost.metal))
        .then(a.cost.energy.total_cmp(&b.cost.energy))
        .then(a.key.cmp(&b.key))
        .then(a.expires.cmp(&b.expires))
}
fn demand_priority(i: &AllocationInput, q: &WholeJobQuote) -> u8 {
    i.demands
        .iter()
        .find(|d| d.id == q.key.demand)
        .map_or(0, |d| d.priority)
}
fn receiver_order(
    i: &AllocationInput,
    a: &(usize, WholeJobQuote),
    b: &(usize, WholeJobQuote),
) -> Ordering {
    let priority = |q: &WholeJobQuote| {
        i.demands
            .iter()
            .find(|d| d.id == q.key.demand)
            .map_or(0, |d| d.priority)
    };
    i.priorities[b.0]
        .cmp(&i.priorities[a.0])
        .then(priority(&b.1).cmp(&priority(&a.1)))
        .then(a.0.cmp(&b.0))
        .then_with(|| quote_order(&a.1, &b.1))
}
fn next_down(value: f64) -> f64 {
    if value > 0. {
        f64::from_bits(value.to_bits() - 1)
    } else {
        0.
    }
}
fn moved_caps(
    i: &AllocationInput,
    receiver: usize,
    cost: ResourceAmount,
    protect: ResourceAmount,
) -> Option<(CategoryAmounts, ResourceAmount)> {
    let donor = 1 - receiver;
    let head = get(i.caps, receiver).minus(get(i.charges, receiver));
    let needed = cost.minus(head);
    let available = get(i.caps, donor)
        .minus(get(i.charges, donor))
        .minus(protect);
    if !available.covers(needed) {
        return None;
    }
    let mut after = i.caps;
    set(
        &mut after,
        receiver,
        get(i.charges, receiver).plus(ResourceAmount::new(
            head.metal.max(cost.metal),
            head.energy.max(cost.energy),
        )),
    );
    set(&mut after, donor, get(i.caps, donor).minus(needed));
    // Never mint a floating-point ULP of authority. A bounded downward correction
    // is withheld from the donor and is subsequently checked against its floor.
    for _ in 0..4 {
        let total = after.total();
        let with_baseline = total.plus(i.baseline).plus(i.pending_mandatory);
        let mut d = get(after, donor);
        if total.metal > i.caps.total().metal || with_baseline.metal > i.limit.metal {
            d.metal = next_down(d.metal)
        }
        if total.energy > i.caps.total().energy || with_baseline.energy > i.limit.energy {
            d.energy = next_down(d.energy)
        }
        set(&mut after, donor, d);
    }
    let total = after.total();
    let protected = total.plus(i.baseline).plus(i.pending_mandatory);
    if total.metal > i.caps.total().metal
        || total.energy > i.caps.total().energy
        || protected.metal > i.limit.metal
        || protected.energy > i.limit.energy
        || !get(after, donor).covers(get(i.charges, donor).plus(protect))
        || !get(after, receiver).covers(get(i.charges, receiver).plus(cost))
    {
        return None;
    }
    Some((after, needed))
}

pub fn prepare_quote_book(i: &AllocationInput) -> Result<QuoteBook<'_>, CoreError> {
    let mut result = AllocationDecision {
        candidate: None,
        frame: i.frame,
        before: i.caps,
        after: i.caps,
        charges: i.charges,
        baseline: i.baseline,
        pending_mandatory: i.pending_mandatory,
        limit: i.limit,
        outcome: Outcome::Disabled,
        transfer: None,
        feedback: std::array::from_fn(|_| FeedbackReport {
            knowledge: Knowledge::Unknown,
            valid_quotes: 0,
        }),
        rejected: vec![],
        refusals: vec![],
        examined_pairs: 0,
    };
    if !i.enabled {
        return Ok(QuoteBook {
            input: i,
            template: result,
            valid: std::array::from_fn(|_| vec![]),
            heads: [ResourceAmount::default(); 2],
        });
    }
    if !valid_input(i) {
        return Err(CoreError::InvalidInput);
    }
    result.outcome = Outcome::Unchanged;
    let mut valid: [Vec<WholeJobQuote>; 2] = std::array::from_fn(|_| vec![]);
    for (c, quotes) in valid.iter_mut().enumerate() {
        let f = &i.feedback[c];
        let frame_ok = f.frame == Some(i.frame)
            && i.catalog_revision == i.frame.catalog_revision
            && i.catalog_hash == i.frame.catalog_hash;
        let mut known = frame_ok && f.complete;
        for q in &f.quotes {
            let problem = if frame_ok {
                quote_problem(i, c, q)
            } else {
                Some(QuoteProblem::Frame)
            };
            if let Some(reason) = problem {
                known = false;
                result.rejected.push(RejectedQuote {
                    category: category(c),
                    key: q.key.clone(),
                    reason,
                });
            } else {
                quotes.push(q.clone())
            }
        }
        quotes.sort_by(quote_order);
        // Same cache identity can carry duplicate observations with different
        // expiry bounds; retain the canonical earliest valid expiry once.
        quotes.dedup_by(|a, b| a.key == b.key);
        result.feedback[c] = FeedbackReport {
            valid_quotes: quotes.len(),
            knowledge: if !known {
                Knowledge::Unknown
            } else if !quotes.is_empty() {
                Knowledge::KnownQuotes
            } else if i.demands.iter().any(|d| index(d.category) == c) {
                Knowledge::KnownNoQualifiedWork
            } else {
                Knowledge::KnownNoDemand
            },
        };
    }
    result.rejected.sort_by(|a, b| {
        index(a.category)
            .cmp(&index(b.category))
            .then(a.key.cmp(&b.key))
            .then(a.reason.cmp(&b.reason))
    });
    let heads = std::array::from_fn(|c| get(i.caps, c).minus(get(i.charges, c)));
    Ok(QuoteBook {
        input: i,
        template: result,
        valid,
        heads,
    })
}

/// Immutable once-validated source/request book. No Actor/route/capability
/// predicate is invoked during alternate preview arithmetic.
pub struct QuoteBook<'a> {
    input: &'a AllocationInput,
    template: AllocationDecision,
    valid: [Vec<WholeJobQuote>; 2],
    heads: [ResourceAmount; 2],
}
impl QuoteBook<'_> {
    /// Diagnostics computed by this book's original validation pass.
    pub fn feedback_reports(&self) -> &[FeedbackReport; 2] {
        &self.template.feedback
    }
    pub fn rejected_quotes(&self) -> &[RejectedQuote] {
        &self.template.rejected
    }

    pub fn recommend(&self) -> Result<AllocationDecision, CoreError> {
        self.evaluate(None)
    }
    fn exact_with_winner(
        &self,
        key: &QuoteKey,
        winner: Option<MacroCategory>,
    ) -> Result<AllocationDecision, CoreError> {
        let mut result = self.evaluate(Some(key))?;
        if let (Some(t), Some(winner)) = (&result.transfer, winner) {
            let c = index(t.receiver);
            let w = index(winner);
            if c != w
                && (self.input.priorities[w] > self.input.priorities[c]
                    || (self.input.priorities[w] == self.input.priorities[c] && w < c))
            {
                result.after = result.before;
                result.transfer = None;
                result.outcome = Outcome::Unchanged;
                result.refusals.push(ReceiverRefusal {
                    quote: key.clone(),
                    reason: Refusal::HigherPriorityReceiver,
                });
            }
        }
        Ok(result)
    }
    /// Opaque execution authority from this immutable validated book. Public
    /// serialized diagnostics alone cannot construct an executable plan.
    pub fn executable_exact(&self, key: &QuoteKey) -> Result<ExecutablePlan<'_>, CoreError> {
        Ok(ExecutablePlan {
            input: self.input,
            decision: self.preview_exact(key)?,
        })
    }
    pub fn preview_exact(&self, key: &QuoteKey) -> Result<AllocationDecision, CoreError> {
        let winner = self.recommend()?.transfer.map(|t| t.receiver);
        self.exact_with_winner(key, winner)
    }
    /// At most64 alternate plans. They are mutually exclusive proposals, never
    /// simultaneous grants. One commit invalidates every old charge-version plan.
    /// Including recommendation, <=2*MAX_PAIRS arithmetic pair checks per frame.
    pub fn previews(&self) -> Result<Vec<AllocationDecision>, CoreError> {
        let winner = self.recommend()?.transfer.map(|t| t.receiver);
        self.valid
            .iter()
            .flatten()
            .map(|q| self.exact_with_winner(&q.key, winner))
            .collect()
    }
    fn evaluate(&self, exact: Option<&QuoteKey>) -> Result<AllocationDecision, CoreError> {
        let i = self.input;
        let valid = &self.valid;
        let heads = &self.heads;
        let mut result = self.template.clone();
        if !i.enabled {
            return Ok(result);
        }
        let mut receivers = vec![];
        if let Some(key) = exact {
            result.candidate = Some(key.clone());
            let Some((c, q)) =
                (0..2).find_map(|c| valid[c].iter().find(|q| q.key == *key).map(|q| (c, q)))
            else {
                return Err(CoreError::InvalidInput);
            };
            if heads[c].covers(q.cost) {
                return Ok(result);
            }
            receivers.push((c, q.clone()));
        } else {
            for c in 0..2 {
                for q in &valid[c] {
                    // Another incomparable quote satisfies only THIS exact demand, never a
                    // different capability/request just because it is a cheaper scout.
                    if !valid[c].iter().any(|other| {
                        other.key.demand == q.key.demand && heads[c].covers(other.cost)
                    }) {
                        receivers.push((c, q.clone()))
                    }
                }
            }
        }
        receivers.sort_by(|a, b| receiver_order(i, a, b));
        for (receiver, q) in receivers {
            let donor = 1 - receiver;
            if !heads[0].plus(heads[1]).covers(q.cost) {
                result.refusals.push(ReceiverRefusal {
                    quote: q.key,
                    reason: Refusal::CeilingBelowQuote,
                });
                continue;
            }
            if result.feedback[donor].knowledge == Knowledge::Unknown {
                result.refusals.push(ReceiverRefusal {
                    quote: q.key,
                    reason: Refusal::DonorUnknown,
                });
                continue;
            }
            let fundable: Vec<_> = valid[donor]
                .iter()
                .filter(|q| heads[donor].covers(q.cost))
                .collect();
            let highest = fundable.iter().map(|q| demand_priority(i, q)).max();
            let protections: Vec<Option<&WholeJobQuote>> = if fundable.is_empty() {
                vec![None]
            } else {
                fundable
                    .into_iter()
                    .filter(|q| Some(demand_priority(i, q)) == highest)
                    .map(Some)
                    .collect()
            };
            let mut numerical = false;
            for protected in protections {
                result.examined_pairs += 1;
                if result.examined_pairs > MAX_PAIRS {
                    return Err(CoreError::InvalidInput);
                }
                let keep = protected.map_or(ResourceAmount::default(), |q| q.cost);
                if !heads[donor]
                    .minus(keep)
                    .covers(q.cost.minus(heads[receiver]))
                {
                    continue;
                }
                if let Some((after, amount)) = moved_caps(i, receiver, q.cost, keep) {
                    result.after = after;
                    result.outcome = Outcome::Reallocated;
                    result.transfer = Some(Transfer {
                        receiver: category(receiver),
                        donor: category(donor),
                        quote: q,
                        protected_donor: protected.cloned(),
                        amount,
                    });
                    return Ok(result);
                }
                numerical = true;
            }
            result.refusals.push(ReceiverRefusal {
                quote: q.key,
                reason: if numerical {
                    Refusal::NumericalConservation
                } else {
                    Refusal::DonorProtected
                },
            });
        }
        Ok(result)
    }
}

/// Backward-compatible recommendation convenience; Host should prepare a book
/// once and preview exact cached alternatives, preserving its existing order.
pub fn allocate(i: &AllocationInput) -> Result<AllocationDecision, CoreError> {
    prepare_quote_book(i)?.recommend()
}

/// Pure transaction model. Integration must construct it from the controller's
/// authoritative jobs/accounting, not maintain a second persistent ledger.
#[derive(Clone, Debug, PartialEq)]
pub struct AdmissionSnapshot {
    pub frame: QuoteFrame,
    pub limit: ResourceAmount,
    pub baseline: ResourceAmount,
    pub pending_mandatory: ResourceAmount,
    pub charges: CategoryAmounts,
    pub caps: CategoryAmounts,
    pub jobs: BTreeSet<JobId>,
}
impl AdmissionSnapshot {
    pub fn from_input(i: &AllocationInput) -> Self {
        Self {
            frame: i.frame,
            limit: i.limit,
            baseline: i.baseline,
            pending_mandatory: i.pending_mandatory,
            charges: i.charges,
            caps: i.caps,
            jobs: BTreeSet::new(),
        }
    }
}
#[derive(Clone, Debug)]
pub struct AdmissionDelta {
    before: AdmissionSnapshot,
    after: AdmissionSnapshot,
    pub job: JobId,
    pub quote: WholeJobQuote,
}
impl AdmissionDelta {
    pub fn before(&self) -> &AdmissionSnapshot {
        &self.before
    }
    pub fn after(&self) -> &AdmissionSnapshot {
        &self.after
    }
}
/// Compatibility diagnostic entry point: revalidate bounded policy arithmetic.
/// Production adapters should use QuoteBook::executable_exact, avoiding replay
/// of validation or policy arithmetic. Neither path invokes Host predicates.
pub fn prepare_admission(
    i: &AllocationInput,
    d: &AllocationDecision,
    current: &AdmissionSnapshot,
    job: JobId,
    key: &QuoteKey,
) -> Result<AdmissionDelta, CoreError> {
    let expected = prepare_quote_book(i)?.preview_exact(key)?;
    if expected.outcome != d.outcome || expected.after != d.after || expected.transfer != d.transfer
    {
        return Err(CoreError::InvalidInput);
    }
    prepare_validated_admission(i, d, current, job, key)
}

/// Cannot be deserialized or built from a diagnostic receipt. Its borrowed
/// input and exact policy result remain immutable until preparation consumes it.
pub struct ExecutablePlan<'a> {
    input: &'a AllocationInput,
    decision: AllocationDecision,
}
impl ExecutablePlan<'_> {
    pub fn receipt(&self) -> &AllocationDecision {
        &self.decision
    }
    pub fn prepare_admission(
        self,
        current: &AdmissionSnapshot,
        job: JobId,
    ) -> Result<AdmissionDelta, CoreError> {
        let key = self
            .decision
            .candidate
            .as_ref()
            .ok_or(CoreError::InvalidInput)?;
        prepare_validated_admission(self.input, &self.decision, current, job, key)
    }
}
fn prepare_validated_admission(
    i: &AllocationInput,
    d: &AllocationDecision,
    current: &AdmissionSnapshot,
    job: JobId,
    key: &QuoteKey,
) -> Result<AdmissionDelta, CoreError> {
    let t = d.transfer.as_ref().ok_or(CoreError::InvalidInput)?;
    let mut expected = AdmissionSnapshot::from_input(i);
    expected.jobs = current.jobs.clone();
    if !i.enabled
        || *current != expected
        || d.frame != i.frame
        || d.before != i.caps
        || d.charges != i.charges
        || d.baseline != i.baseline
        || d.pending_mandatory != i.pending_mandatory
        || d.limit != i.limit
        || t.quote.key != *key
        || t.quote.frame != i.frame
        || job.0 == 0
        || current.jobs.contains(&job)
        || current.jobs.len() >= MAX_ADMITTED_JOBS
        || index(t.receiver) == index(t.donor)
        || quote_problem(i, index(t.receiver), &t.quote).is_some()
        || !i.feedback[index(t.receiver)].quotes.contains(&t.quote)
    {
        return Err(CoreError::InvalidInput);
    }
    // A receipt is not an authority to edit caps. Recheck the small arithmetic
    // and copied source identities, never Host predicates, routes or choices.
    if !valid_input(i)
        || d.outcome != Outcome::Reallocated
        || i.catalog_revision != i.frame.catalog_revision
        || i.catalog_hash != i.frame.catalog_hash
        || i.feedback[index(t.receiver)].frame != Some(i.frame)
    {
        return Err(CoreError::InvalidInput);
    }
    let donor = index(t.donor);
    let f = &i.feedback[donor];
    if f.frame != Some(i.frame)
        || !f.complete
        || f.quotes
            .iter()
            .any(|q| quote_problem(i, donor, q).is_some())
    {
        return Err(CoreError::InvalidInput);
    }
    let head = get(i.caps, donor).minus(get(i.charges, donor));
    let highest_fundable = f
        .quotes
        .iter()
        .filter(|q| head.covers(q.cost))
        .map(|q| demand_priority(i, q))
        .max();
    let keep = if let Some(protected) = &t.protected_donor {
        if !f.quotes.contains(protected)
            || !head.covers(protected.cost)
            || Some(demand_priority(i, protected)) != highest_fundable
        {
            return Err(CoreError::InvalidInput);
        }
        protected.cost
    } else {
        if highest_fundable.is_some() {
            return Err(CoreError::InvalidInput);
        }
        ResourceAmount::default()
    };
    let Some((expected_caps, needed)) = moved_caps(i, index(t.receiver), t.quote.cost, keep) else {
        return Err(CoreError::InvalidInput);
    };
    if d.after != expected_caps || t.amount != needed {
        return Err(CoreError::InvalidInput);
    }
    let mut after = current.clone();
    after.caps = d.after;
    let new_charge = get(after.charges, index(t.receiver)).plus(t.quote.cost);
    set(&mut after.charges, index(t.receiver), new_charge);
    if !after.caps.economy.covers(after.charges.economy)
        || !after.caps.military.covers(after.charges.military)
        || !after.limit.covers(
            after
                .caps
                .total()
                .plus(after.baseline)
                .plus(after.pending_mandatory),
        )
        || after.caps.total().metal > current.caps.total().metal
        || after.caps.total().energy > current.caps.total().energy
    {
        return Err(CoreError::InvalidInput);
    }
    after.frame.charge_version = after
        .frame
        .charge_version
        .checked_add(1)
        .ok_or(CoreError::InvalidInput)?;
    after.jobs.insert(job);
    Ok(AdmissionDelta {
        before: current.clone(),
        after,
        job,
        quote: t.quote.clone(),
    })
}
/// All potentially failing allocation/validation occurs before the exclusive
/// prepared commit. Dropping an unused preparation changes no semantic state.
pub struct PreparedAdmission<'a> {
    state: &'a mut AdmissionSnapshot,
    delta: AdmissionDelta,
}
pub fn prepare_commit(
    state: &mut AdmissionSnapshot,
    delta: AdmissionDelta,
) -> Result<PreparedAdmission<'_>, CoreError> {
    if *state != delta.before {
        return Err(CoreError::StaleRevision);
    }
    Ok(PreparedAdmission { state, delta })
}
impl PreparedAdmission<'_> {
    /// Infallible state move: caps, charge, job identity and version together.
    /// No grant/expiry/posture clock/native command is created or renewed.
    pub fn commit(self) {
        *self.state = self.delta.after;
    }
}
