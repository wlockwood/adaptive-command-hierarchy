//! Bounded, pure rescue decision ledger (ACH-1213, phase P1 only).
//!
//! This module supplements the frozen schema-1 `rescue` contract and `rescue_authority`; it does not make schema 1 a
//! "v2" and it wires nothing into the runtime. It owns the protocol state a runtime would need and nothing else:
//! one outstanding assessment, one accepted directive at a time, exactly-once receipts per (authorization, effect
//! phase), sticky failure tombstones, finite bounds on every collection, and a prepared-transaction interface
//! (`ReleaseDelta`, `EffectTicket`) that carries identities and counters as data. It never allocates controllers,
//! creates platoons or transfers units; those belong to the reserve/runtime transaction (ACH-1212).
//!
//! Source facts it respects: a mission recipient is not a unit owner (every named unit carries its own captured token,
//! see `RescueUnitBinding`); roster identity is `u64` while mission revisions are `u32` (checked, never truncated);
//! `MissionBook` cannot express "protected unit abandoned" for a Withdraw mission, so the ledger keeps the ORIGINAL
//! roster obligation and the released-child outcome as separate records and offers no way to mark the original
//! promise fulfilled.
use super::rescue_authority::{
    CurrentRescueAuthority, RescueAuthority, RescueAuthorityRefusal, RescueUnitBinding,
};
use crate::{AuthorizationId, MissionKey, ResourceAmount, Tick, UnitId};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Bounds every stored cohort, per-phase release payload and child outcome set.
pub const MAX_RESCUE_COHORT: usize = 128;

/// The three effects one directive may authorize, in the only order they can occur.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EffectPhase {
    Continue,
    Replan,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resource {
    Metal,
    Energy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureReason {
    AuthorityLost(RescueAuthorityRefusal),
    MissionNotAcknowledged,
    ResetFailed,
    EffectDeadline,
    Abandoned,
}

/// Progress of one (authorization, phase) receipt. `Failed` is sticky and is never retried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiptState {
    Prepared,
    /// The mission revision was acknowledged by the mission book.
    Committed,
    /// The native reset/stop/cleanup barrier was acknowledged for the current tokens.
    ResetReady,
    /// The controlled effect ran.
    Executed,
    Failed(FailureReason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetireReason {
    RoundsExhausted,
    RejectionLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerRefusal {
    InvalidLimits,
    WrongState,
    Retired,
    DigestMismatch,
    PendingExpired,
    ReplayedAuthorization,
    StaleDirectiveRevision,
    RoundsExhausted,
    Authority(RescueAuthorityRefusal),
    UnsupportedConstraint(Resource),
    InvalidPricing,
    IncompletePricing,
    BudgetAboveCohort,
    InvalidPhases,
    ReviewTickInvalid,
    PhaseNotAllowed,
    PhaseOutOfOrder,
    PhaseAlreadyUsed,
    TicketMismatch,
    BadTransition,
    InvalidRelease,
    NotReleased,
    CounterOverflow,
    CohortTooLarge,
    LedgerScopeChanged,
}

/// Hard bounds. Every collection in the ledger is limited by one of these or by them combined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LedgerLimits {
    /// Ticks the parent has to answer one assessment (also capped by the evidence expiry).
    pub pending_ticks: u64,
    /// Assessments accepted into `Awaiting` over the ledger's whole life; also bounds consumed ids.
    pub max_rounds: u32,
    /// Refused offers tolerated before the ledger retires.
    pub max_rejections: u32,
    /// Diagnostic ring size; independent of anything the protocol needs.
    pub max_events: usize,
}
impl Default for LedgerLimits {
    fn default() -> Self {
        Self {
            pending_ticks: 90,
            max_rounds: 8,
            max_rejections: 16,
            max_events: 64,
        }
    }
}
impl LedgerLimits {
    pub fn validate(&self) -> Result<(), LedgerRefusal> {
        let ok = (1..=100_000).contains(&self.pending_ticks)
            && (1..=1024).contains(&self.max_rounds)
            && (1..=4096).contains(&self.max_rejections)
            && (1..=4096).contains(&self.max_events);
        if ok {
            Ok(())
        } else {
            Err(LedgerRefusal::InvalidLimits)
        }
    }
}

/// Which loss dimensions a downstream executor can actually enforce. Both default to false: a declared bound that
/// nothing enforces is refused, never logged and discarded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnforceableBudgets {
    pub metal: bool,
    pub energy: bool,
}

/// Replacement prices for EXACTLY the original cohort (protected units, escorts and candidate survivors alike).
/// Both options of an assessment are bounded over this one union, so equal full-price caps cannot be mistaken for
/// tactical dominance and omitted protected assets cannot make a release look cheap.
#[derive(Clone, Debug, PartialEq)]
pub struct CohortPricing {
    total: ResourceAmount,
    units: BTreeSet<UnitId>,
}
impl CohortPricing {
    pub fn new(
        authority: &RescueAuthority,
        prices: &[(UnitId, ResourceAmount)],
    ) -> Result<Self, LedgerRefusal> {
        if authority.original_cohort.len() > MAX_RESCUE_COHORT || prices.len() > MAX_RESCUE_COHORT {
            return Err(LedgerRefusal::CohortTooLarge);
        }
        let mut units = BTreeSet::new();
        let mut total = ResourceAmount::default();
        for (unit, price) in prices {
            if !price.valid() || !units.insert(*unit) {
                return Err(LedgerRefusal::InvalidPricing);
            }
            total = total.plus(*price);
        }
        let cohort: BTreeSet<UnitId> = authority.original_cohort.iter().map(|b| b.unit).collect();
        if units != cohort || !total.valid() {
            return Err(LedgerRefusal::IncompletePricing);
        }
        Ok(Self { total, units })
    }
    pub fn total(&self) -> ResourceAmount {
        self.total
    }
}

/// One accepted-for-validation directive. The authority carries the per-unit tokens captured when the parent
/// authorized it; they are never rebuilt from the current roster (that would erase staleness).
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub authorization_id: AuthorizationId,
    pub directive_revision: u32,
    pub assessment_digest: u64,
    pub authority: RescueAuthority,
    pub pricing: CohortPricing,
    pub loss_budget: ResourceAmount,
    pub review_tick: Tick,
    /// Strictly increasing, nonempty.
    pub phases: Vec<EffectPhase>,
}

/// How the released survivors leave the original roster. Pure data for the runtime's prepared transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseDelta {
    pub released: Vec<RescueUnitBinding>,
    pub retained: Vec<RescueUnitBinding>,
    /// Protected units given up; must be among the retained ones.
    pub abandoned_protected: Vec<UnitId>,
}
impl ReleaseDelta {
    fn validate(&self, original: &[RescueUnitBinding]) -> Result<(), LedgerRefusal> {
        if self.released.is_empty() {
            return Err(LedgerRefusal::InvalidRelease);
        }
        let mut all: Vec<RescueUnitBinding> = self
            .released
            .iter()
            .chain(self.retained.iter())
            .copied()
            .collect();
        all.sort_by_key(|b| b.unit);
        if all != original {
            return Err(LedgerRefusal::InvalidRelease);
        }
        let retained: BTreeSet<UnitId> = self.retained.iter().map(|b| b.unit).collect();
        let abandoned: BTreeSet<UnitId> = self.abandoned_protected.iter().copied().collect();
        if abandoned.len() != self.abandoned_protected.len() || !abandoned.is_subset(&retained) {
            return Err(LedgerRefusal::InvalidRelease);
        }
        Ok(())
    }
}

/// The identities and counters of one prepared effect. A runtime applies the effect only with this ticket and
/// reports each step back; the ledger refuses a ticket that does not match its stored receipt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectTicket {
    pub authorization_id: AuthorizationId,
    pub phase: EffectPhase,
    pub mission_before: MissionKey,
    pub mission_revision_after: u32,
    pub roster_revision_before: u64,
    pub roster_revision_after: u64,
    pub release: Option<ReleaseDelta>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionAck {
    /// The mission book accepted this key as the active order.
    Accepted(MissionKey),
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitOutcome {
    Committed,
    /// Rejected or mismatching acknowledgement: the receipt and the authorization are tombstoned; no retry.
    Tombstoned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickOutcome {
    Quiet,
    PendingTimedOut,
    AuthorityLost(RescueAuthorityRefusal),
    ReviewDue,
    EffectExpired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerEventKind {
    Submitted,
    PendingTimedOut,
    Accepted,
    Rejected(LedgerRefusal),
    AuthorityLost(RescueAuthorityRefusal),
    ReviewDue,
    Prepared(EffectPhase),
    Committed(EffectPhase),
    CommitTombstoned(EffectPhase),
    ResetReady(EffectPhase),
    Executed(EffectPhase),
    Failed(EffectPhase),
    EffectExpired,
    Retired(RetireReason),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LedgerEvent {
    pub tick: Tick,
    pub kind: LedgerEventKind,
    pub authorization: Option<AuthorizationId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IdFate {
    Accepted,
    Spent,
    Tombstoned(FailureReason),
}

#[derive(Clone, Debug)]
struct AcceptedState {
    offer: Offer,
    receipts: BTreeMap<EffectPhase, ReceiptState>,
    /// The COMPLETE ticket, including exact checked after-counters and release
    /// payload. Captured tickets never change when committed authority advances.
    issued: BTreeMap<EffectPhase, EffectTicket>,
    last_phase: Option<EffectPhase>,
    release: Option<ReleaseDelta>,
}

#[derive(Clone, Debug)]
enum State {
    Idle,
    Awaiting { digest: u64, until: Tick },
    Accepted(Box<AcceptedState>),
    Retired(RetireReason),
}

/// The ORIGINAL roster promise. It records who left; it has no way to record success.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct OriginalObligation {
    mission: crate::MissionId,
    parent: crate::ControllerId,
    cohort: Vec<UnitId>,
    released: BTreeSet<UnitId>,
    abandoned: BTreeSet<UnitId>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ChildOutcome {
    arrived: BTreeSet<UnitId>,
    lost: BTreeSet<UnitId>,
}

/// There is deliberately no success variant: the original mission's outcome is whatever its own success condition
/// yields, and a reduced roster arriving never fulfils the whole-roster promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OriginalOutcome {
    NoRelease,
    ReleasedPartial { released: usize, abandoned: usize },
}

#[derive(Debug)]
pub struct RescueLedger {
    limits: LedgerLimits,
    enforceable: EnforceableBudgets,
    state: State,
    rounds: u32,
    rejections: u32,
    last_directive_revision: u32,
    /// Never evicted (eviction would re-open replay). Its size is bounded by `max_rounds`.
    ids: BTreeMap<AuthorizationId, IdFate>,
    events: VecDeque<LedgerEvent>,
    events_dropped: u64,
    obligation: Option<OriginalObligation>,
    child: ChildOutcome,
}

fn add(tick: Tick, delta: u64) -> Result<Tick, LedgerRefusal> {
    tick.0
        .checked_add(delta)
        .map(Tick)
        .ok_or(LedgerRefusal::CounterOverflow)
}

impl RescueLedger {
    pub fn new(
        limits: LedgerLimits,
        enforceable: EnforceableBudgets,
    ) -> Result<Self, LedgerRefusal> {
        limits.validate()?;
        Ok(Self {
            limits,
            enforceable,
            state: State::Idle,
            rounds: 0,
            rejections: 0,
            last_directive_revision: 0,
            ids: BTreeMap::new(),
            events: VecDeque::new(),
            events_dropped: 0,
            obligation: None,
            child: ChildOutcome::default(),
        })
    }

    pub fn rounds(&self) -> u32 {
        self.rounds
    }
    pub fn rejections(&self) -> u32 {
        self.rejections
    }
    pub fn consumed_ids(&self) -> usize {
        self.ids.len()
    }
    pub fn events(&self) -> impl Iterator<Item = &LedgerEvent> {
        self.events.iter()
    }
    pub fn events_dropped(&self) -> u64 {
        self.events_dropped
    }
    pub fn is_idle(&self) -> bool {
        matches!(self.state, State::Idle)
    }
    pub fn is_retired(&self) -> bool {
        matches!(self.state, State::Retired(_))
    }
    pub fn is_accepted(&self) -> bool {
        matches!(self.state, State::Accepted(_))
    }
    pub fn receipt(&self, phase: EffectPhase) -> Option<ReceiptState> {
        match &self.state {
            State::Accepted(a) => a.receipts.get(&phase).copied(),
            _ => None,
        }
    }
    pub fn tombstoned(&self, id: AuthorizationId) -> Option<FailureReason> {
        match self.ids.get(&id) {
            Some(IdFate::Tombstoned(reason)) => Some(*reason),
            _ => None,
        }
    }
    /// The authority as advanced by committed effects (mission key and, after a release, roster identity).
    pub fn current_authority(&self) -> Option<&RescueAuthority> {
        match &self.state {
            State::Accepted(a) => Some(&a.offer.authority),
            _ => None,
        }
    }

    fn log(&mut self, tick: Tick, kind: LedgerEventKind, authorization: Option<AuthorizationId>) {
        self.events.push_back(LedgerEvent {
            tick,
            kind,
            authorization,
        });
        while self.events.len() > self.limits.max_events {
            self.events.pop_front();
            self.events_dropped = self.events_dropped.saturating_add(1);
        }
    }

    // ------------------------------------------------------------------------------------------ assessment

    /// Start waiting for the parent. Every submission counts against `max_rounds`, whatever happens afterwards.
    pub fn submit_assessment(
        &mut self,
        now: Tick,
        digest: u64,
        evidence_expires: Tick,
    ) -> Result<(), LedgerRefusal> {
        match &self.state {
            State::Idle => {}
            State::Retired(_) => return Err(LedgerRefusal::Retired),
            _ => return Err(LedgerRefusal::WrongState),
        }
        if self.rounds >= self.limits.max_rounds {
            self.state = State::Retired(RetireReason::RoundsExhausted);
            self.log(
                now,
                LedgerEventKind::Retired(RetireReason::RoundsExhausted),
                None,
            );
            return Err(LedgerRefusal::RoundsExhausted);
        }
        if now >= evidence_expires {
            return Err(LedgerRefusal::PendingExpired);
        }
        let until = add(now, self.limits.pending_ticks)?.min(evidence_expires);
        let rounds = self
            .rounds
            .checked_add(1)
            .ok_or(LedgerRefusal::CounterOverflow)?;
        self.rounds = rounds;
        self.state = State::Awaiting { digest, until };
        self.log(now, LedgerEventKind::Submitted, None);
        Ok(())
    }

    // ----------------------------------------------------------------------------------------------- offer

    /// Validate and accept a directive. Every check runs before any mutation; a refusal consumes nothing.
    pub fn offer(
        &mut self,
        now: Tick,
        offer: Offer,
        current: &CurrentRescueAuthority,
    ) -> Result<(), LedgerRefusal> {
        let id = offer.authorization_id;
        match self.try_offer(now, offer, current) {
            Ok(()) => Ok(()),
            Err(refusal) => {
                self.rejections = self.rejections.saturating_add(1);
                if self.rejections > self.limits.max_rejections {
                    self.state = State::Retired(RetireReason::RejectionLimit);
                    self.log(
                        now,
                        LedgerEventKind::Retired(RetireReason::RejectionLimit),
                        Some(id),
                    );
                } else {
                    self.log(now, LedgerEventKind::Rejected(refusal), Some(id));
                }
                Err(refusal)
            }
        }
    }

    fn try_offer(
        &mut self,
        now: Tick,
        offer: Offer,
        current: &CurrentRescueAuthority,
    ) -> Result<(), LedgerRefusal> {
        let until = match &self.state {
            State::Awaiting { digest, until } => {
                if *digest != offer.assessment_digest {
                    return Err(LedgerRefusal::DigestMismatch);
                }
                *until
            }
            State::Retired(_) => return Err(LedgerRefusal::Retired),
            _ => return Err(LedgerRefusal::WrongState),
        };
        if now >= until {
            return Err(LedgerRefusal::PendingExpired);
        }
        if self.ids.contains_key(&offer.authorization_id) {
            return Err(LedgerRefusal::ReplayedAuthorization);
        }
        if offer.directive_revision == 0 || offer.directive_revision <= self.last_directive_revision
        {
            return Err(LedgerRefusal::StaleDirectiveRevision);
        }
        if offer.phases.is_empty()
            || offer.phases.len() > 3
            || !offer.phases.windows(2).all(|w| w[0] < w[1])
        {
            return Err(LedgerRefusal::InvalidPhases);
        }
        if offer.review_tick <= now || offer.review_tick > offer.authority.authorization_expires {
            return Err(LedgerRefusal::ReviewTickInvalid);
        }
        if current.now != now {
            return Err(LedgerRefusal::Authority(RescueAuthorityRefusal::Expired));
        }
        if offer.authority.original_cohort.len() > MAX_RESCUE_COHORT {
            return Err(LedgerRefusal::CohortTooLarge);
        }
        // Fresh authority: per-unit tokens, roster identity, parent, mission, evidence window and currency.
        offer
            .authority
            .revalidate(current)
            .map_err(LedgerRefusal::Authority)?;
        let cohort: Vec<UnitId> = offer
            .authority
            .original_cohort
            .iter()
            .map(|b| b.unit)
            .collect();
        if self.obligation.as_ref().is_some_and(|original| {
            original.mission != offer.authority.mission.id
                || original.parent != offer.authority.parent
                || original.cohort != cohort
        }) {
            return Err(LedgerRefusal::LedgerScopeChanged);
        }
        let priced: Vec<UnitId> = offer.pricing.units.iter().copied().collect();
        if cohort != priced {
            return Err(LedgerRefusal::IncompletePricing);
        }
        if !offer.loss_budget.valid() {
            return Err(LedgerRefusal::InvalidPricing);
        }
        if !offer.pricing.total.covers(offer.loss_budget) {
            return Err(LedgerRefusal::BudgetAboveCohort);
        }
        // A bound on a dimension nothing downstream enforces is refused, not discarded.
        let energy_at_stake = offer.pricing.total.energy > 0.0 || offer.loss_budget.energy > 0.0;
        let metal_at_stake = offer.pricing.total.metal > 0.0 || offer.loss_budget.metal > 0.0;
        if energy_at_stake && !self.enforceable.energy {
            return Err(LedgerRefusal::UnsupportedConstraint(Resource::Energy));
        }
        if metal_at_stake && !self.enforceable.metal {
            return Err(LedgerRefusal::UnsupportedConstraint(Resource::Metal));
        }
        // Commit point: from here nothing can fail.
        self.ids.insert(offer.authorization_id, IdFate::Accepted);
        self.last_directive_revision = offer.directive_revision;
        if self.obligation.is_none() {
            self.obligation = Some(OriginalObligation {
                mission: offer.authority.mission.id,
                parent: offer.authority.parent,
                cohort,
                ..OriginalObligation::default()
            });
        }
        let id = offer.authorization_id;
        self.state = State::Accepted(Box::new(AcceptedState {
            offer,
            receipts: BTreeMap::new(),
            issued: BTreeMap::new(),
            last_phase: None,
            release: None,
        }));
        self.log(now, LedgerEventKind::Accepted, Some(id));
        Ok(())
    }

    // ------------------------------------------------------------------------------------------------ tick

    /// Called once per cadence. Authority and evidence are re-checked while a directive is accepted: updating a
    /// snapshot never renews old consent, and a lost authority is a sticky tombstone that frees the ledger for a
    /// genuinely new assessment and a new authorization id.
    pub fn tick(&mut self, now: Tick, current: Option<&CurrentRescueAuthority>) -> TickOutcome {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Awaiting { digest, until } => {
                if now >= until {
                    self.log(now, LedgerEventKind::PendingTimedOut, None);
                    TickOutcome::PendingTimedOut
                } else {
                    self.state = State::Awaiting { digest, until };
                    TickOutcome::Quiet
                }
            }
            State::Accepted(accepted) => self.tick_accepted(now, current, accepted),
            other => {
                self.state = other;
                TickOutcome::Quiet
            }
        }
    }

    fn tick_accepted(
        &mut self,
        now: Tick,
        current: Option<&CurrentRescueAuthority>,
        mut a: Box<AcceptedState>,
    ) -> TickOutcome {
        let id = a.offer.authorization_id;
        let release_started = matches!(
            a.receipts.get(&EffectPhase::Release),
            Some(ReceiptState::Committed | ReceiptState::ResetReady)
        );
        if release_started {
            // The deadline applies even if a caller omits its current context.
            if now >= a.offer.authority.authorization_expires {
                a.receipts.insert(
                    EffectPhase::Release,
                    ReceiptState::Failed(FailureReason::EffectDeadline),
                );
                self.ids
                    .insert(id, IdFate::Tombstoned(FailureReason::EffectDeadline));
                self.log(now, LedgerEventKind::EffectExpired, Some(id));
                return TickOutcome::EffectExpired;
            }
            // Committing a release changes mission/roster identity, but never
            // waives currency checks for the captured full-cohort bindings.
            // A future real transfer needs a prepared post-transfer authority
            // contract; rebuilding expected tokens from current state is unsafe.
        }
        let verdict = match current {
            Some(c) if c.now == now => a.offer.authority.revalidate(c),
            _ => Err(RescueAuthorityRefusal::EvidenceChanged),
        };
        if let Err(refusal) = verdict {
            let reason = FailureReason::AuthorityLost(refusal);
            for state in a.receipts.values_mut() {
                if matches!(
                    state,
                    ReceiptState::Prepared | ReceiptState::Committed | ReceiptState::ResetReady
                ) {
                    *state = ReceiptState::Failed(reason);
                }
            }
            self.ids.insert(id, IdFate::Tombstoned(reason));
            self.log(now, LedgerEventKind::AuthorityLost(refusal), Some(id));
            return TickOutcome::AuthorityLost(refusal);
        }
        let in_flight = a.receipts.values().any(|s| {
            matches!(
                s,
                ReceiptState::Prepared | ReceiptState::Committed | ReceiptState::ResetReady
            )
        });
        if now >= a.offer.review_tick && !in_flight {
            self.ids.insert(id, IdFate::Spent);
            self.log(now, LedgerEventKind::ReviewDue, Some(id));
            return TickOutcome::ReviewDue;
        }
        self.state = State::Accepted(a);
        TickOutcome::Quiet
    }

    // ----------------------------------------------------------------------------------------- effects

    /// Prepare a Continue or Replan effect.
    pub fn prepare_effect(
        &mut self,
        now: Tick,
        phase: EffectPhase,
        current: &CurrentRescueAuthority,
    ) -> Result<EffectTicket, LedgerRefusal> {
        if phase == EffectPhase::Release {
            return Err(LedgerRefusal::PhaseNotAllowed);
        }
        self.prepare(now, phase, current, None)
    }

    /// Prepare the release. The delta is validated against the ORIGINAL cohort before anything is stored.
    pub fn prepare_release(
        &mut self,
        now: Tick,
        current: &CurrentRescueAuthority,
        delta: ReleaseDelta,
    ) -> Result<EffectTicket, LedgerRefusal> {
        self.prepare(now, EffectPhase::Release, current, Some(delta))
    }

    fn prepare(
        &mut self,
        now: Tick,
        phase: EffectPhase,
        current: &CurrentRescueAuthority,
        delta: Option<ReleaseDelta>,
    ) -> Result<EffectTicket, LedgerRefusal> {
        let a = match &mut self.state {
            State::Accepted(a) => a,
            State::Retired(_) => return Err(LedgerRefusal::Retired),
            _ => return Err(LedgerRefusal::WrongState),
        };
        if !a.offer.phases.contains(&phase) {
            return Err(LedgerRefusal::PhaseNotAllowed);
        }
        if a.receipts.contains_key(&phase) {
            return Err(LedgerRefusal::PhaseAlreadyUsed);
        }
        if let Some(last) = a.last_phase {
            if phase <= last || a.receipts.get(&last) != Some(&ReceiptState::Executed) {
                return Err(LedgerRefusal::PhaseOutOfOrder);
            }
        }
        if current.now != now {
            return Err(LedgerRefusal::Authority(RescueAuthorityRefusal::Expired));
        }
        a.offer
            .authority
            .revalidate(current)
            .map_err(LedgerRefusal::Authority)?;
        let mission_revision_after = a
            .offer
            .authority
            .mission
            .revision
            .checked_add(1)
            .ok_or(LedgerRefusal::CounterOverflow)?;
        let roster_before = a.offer.authority.roster_revision;
        let roster_after = if phase == EffectPhase::Release {
            roster_before
                .checked_add(1)
                .ok_or(LedgerRefusal::CounterOverflow)?
        } else {
            roster_before
        };
        if phase == EffectPhase::Release {
            match &delta {
                Some(d) => d.validate(&a.offer.authority.original_cohort)?,
                None => return Err(LedgerRefusal::InvalidRelease),
            }
        }
        // Commit point.
        a.receipts.insert(phase, ReceiptState::Prepared);
        a.last_phase = Some(phase);
        a.release = delta.clone();
        let ticket = EffectTicket {
            authorization_id: a.offer.authorization_id,
            phase,
            mission_before: a.offer.authority.mission,
            mission_revision_after,
            roster_revision_before: roster_before,
            roster_revision_after: roster_after,
            release: delta,
        };
        a.issued.insert(phase, ticket.clone());
        self.log(
            now,
            LedgerEventKind::Prepared(phase),
            Some(ticket.authorization_id),
        );
        Ok(ticket)
    }

    fn accepted_for(&mut self, ticket: &EffectTicket) -> Result<&mut AcceptedState, LedgerRefusal> {
        match &mut self.state {
            State::Accepted(a)
                if a.offer.authorization_id == ticket.authorization_id
                    && a.issued.get(&ticket.phase) == Some(ticket) =>
            {
                Ok(a)
            }
            _ => Err(LedgerRefusal::TicketMismatch),
        }
    }

    fn tombstone(&mut self, now: Tick, ticket: &EffectTicket, reason: FailureReason) {
        self.ids
            .insert(ticket.authorization_id, IdFate::Tombstoned(reason));
        self.state = State::Idle;
        self.log(
            now,
            LedgerEventKind::Failed(ticket.phase),
            Some(ticket.authorization_id),
        );
    }

    /// Pure protocol primitive. The public checked entry point below enforces
    /// live evidence/token currency; runtime adapters cannot bypass it.
    fn commit_effect(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        ack: MissionAck,
    ) -> Result<CommitOutcome, LedgerRefusal> {
        let a = self.accepted_for(ticket)?;
        if a.receipts.get(&ticket.phase) != Some(&ReceiptState::Prepared) {
            return Err(LedgerRefusal::BadTransition);
        }
        let expected = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        match ack {
            MissionAck::Accepted(key) if key == expected => {
                a.receipts.insert(ticket.phase, ReceiptState::Committed);
                a.offer.authority.mission = key;
                a.offer.authority.roster_revision = ticket.roster_revision_after;
                let release = a.release.clone();
                if ticket.phase == EffectPhase::Release {
                    if let (Some(delta), Some(obligation)) = (release, self.obligation.as_mut()) {
                        obligation
                            .released
                            .extend(delta.released.iter().map(|b| b.unit));
                        obligation
                            .abandoned
                            .extend(delta.abandoned_protected.iter().copied());
                    }
                }
                self.log(
                    now,
                    LedgerEventKind::Committed(ticket.phase),
                    Some(ticket.authorization_id),
                );
                Ok(CommitOutcome::Committed)
            }
            _ => {
                a.receipts.insert(
                    ticket.phase,
                    ReceiptState::Failed(FailureReason::MissionNotAcknowledged),
                );
                self.tombstone(now, ticket, FailureReason::MissionNotAcknowledged);
                self.log(
                    now,
                    LedgerEventKind::CommitTombstoned(ticket.phase),
                    Some(ticket.authorization_id),
                );
                Ok(CommitOutcome::Tombstoned)
            }
        }
    }

    fn mark_reset_ready(&mut self, now: Tick, ticket: &EffectTicket) -> Result<(), LedgerRefusal> {
        let a = self.accepted_for(ticket)?;
        if a.receipts.get(&ticket.phase) != Some(&ReceiptState::Committed) {
            return Err(LedgerRefusal::BadTransition);
        }
        a.receipts.insert(ticket.phase, ReceiptState::ResetReady);
        self.log(
            now,
            LedgerEventKind::ResetReady(ticket.phase),
            Some(ticket.authorization_id),
        );
        Ok(())
    }

    fn mark_executed(&mut self, now: Tick, ticket: &EffectTicket) -> Result<(), LedgerRefusal> {
        let a = self.accepted_for(ticket)?;
        if a.receipts.get(&ticket.phase) != Some(&ReceiptState::ResetReady) {
            return Err(LedgerRefusal::BadTransition);
        }
        a.receipts.insert(ticket.phase, ReceiptState::Executed);
        self.log(
            now,
            LedgerEventKind::Executed(ticket.phase),
            Some(ticket.authorization_id),
        );
        if ticket.phase == EffectPhase::Release {
            self.ids.insert(ticket.authorization_id, IdFate::Spent);
            self.state = State::Idle;
        }
        Ok(())
    }

    fn check_effect_currency(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        expected: ReceiptState,
        current: &CurrentRescueAuthority,
    ) -> Result<(), LedgerRefusal> {
        let verdict = {
            let a = self.accepted_for(ticket)?;
            if a.receipts.get(&ticket.phase) != Some(&expected) {
                return Err(LedgerRefusal::BadTransition);
            }
            if current.now != now {
                Err(RescueAuthorityRefusal::Expired)
            } else {
                a.offer.authority.revalidate(current)
            }
        };
        if let Err(reason) = verdict {
            let failure = if reason == RescueAuthorityRefusal::Expired {
                FailureReason::EffectDeadline
            } else {
                FailureReason::AuthorityLost(reason)
            };
            self.tombstone(now, ticket, failure);
            return Err(LedgerRefusal::Authority(reason));
        }
        Ok(())
    }

    /// Report an exact mission ACK after a same-step atomic application whose
    /// PRE-application authority was freshly validated. This pure ledger neither
    /// performs nor proves that external transaction; no runtime adapter exists.
    pub fn commit_effect_checked(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        ack: MissionAck,
        current_before_application: &CurrentRescueAuthority,
    ) -> Result<CommitOutcome, LedgerRefusal> {
        self.check_effect_currency(
            now,
            ticket,
            ReceiptState::Prepared,
            current_before_application,
        )?;
        self.commit_effect(now, ticket, ack)
    }

    /// The adapter reports exact native reset/stop/cleanup ACKs and supplies a
    /// fresh context for the advanced mission/roster and captured unit tokens.
    /// Real post-transfer tokens are NOT inferred or silently recaptured here.
    pub fn mark_reset_ready_checked(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        current: &CurrentRescueAuthority,
    ) -> Result<(), LedgerRefusal> {
        self.check_effect_currency(now, ticket, ReceiptState::Committed, current)?;
        self.mark_reset_ready(now, ticket)
    }

    /// Execute only with current accepted evidence and unchanged captured
    /// authority. Expiry or a changed epoch tombstones the effect even if the
    /// caller did not first call tick. This does not prove native physical state.
    pub fn mark_executed_checked(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        current: &CurrentRescueAuthority,
    ) -> Result<(), LedgerRefusal> {
        self.check_effect_currency(now, ticket, ReceiptState::ResetReady, current)?;
        self.mark_executed(now, ticket)
    }

    /// Record a failed effect (for example a failed native reset). Sticky; the id stays consumed.
    pub fn fail_effect(
        &mut self,
        now: Tick,
        ticket: &EffectTicket,
        reason: FailureReason,
    ) -> Result<(), LedgerRefusal> {
        let a = self.accepted_for(ticket)?;
        match a.receipts.get(&ticket.phase) {
            Some(ReceiptState::Prepared | ReceiptState::Committed | ReceiptState::ResetReady) => {}
            _ => return Err(LedgerRefusal::BadTransition),
        }
        a.receipts
            .insert(ticket.phase, ReceiptState::Failed(reason));
        self.tombstone(now, ticket, reason);
        Ok(())
    }

    // ------------------------------------------------------------------------- original versus child

    pub fn original_outcome(&self) -> OriginalOutcome {
        match &self.obligation {
            Some(o) if !o.released.is_empty() => OriginalOutcome::ReleasedPartial {
                released: o.released.len(),
                abandoned: o.abandoned.len(),
            },
            _ => OriginalOutcome::NoRelease,
        }
    }
    pub fn record_child_arrival(&mut self, unit: UnitId) -> Result<(), LedgerRefusal> {
        let released = self
            .obligation
            .as_ref()
            .is_some_and(|o| o.released.contains(&unit));
        if !released || self.child.lost.contains(&unit) {
            return Err(LedgerRefusal::NotReleased);
        }
        self.child.arrived.insert(unit);
        Ok(())
    }
    pub fn record_child_loss(&mut self, unit: UnitId) -> Result<(), LedgerRefusal> {
        let released = self
            .obligation
            .as_ref()
            .is_some_and(|o| o.released.contains(&unit));
        if !released || self.child.arrived.contains(&unit) {
            return Err(LedgerRefusal::NotReleased);
        }
        self.child.lost.insert(unit);
        Ok(())
    }
    pub fn child_arrived(&self) -> usize {
        self.child.arrived.len()
    }
    pub fn child_lost(&self) -> usize {
        self.child.lost.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ControllerId, MissionId, OwnershipToken, PlatoonId};

    fn binding(unit: u64, owner: u64, epoch: u64) -> RescueUnitBinding {
        RescueUnitBinding {
            unit: UnitId(unit),
            token: OwnershipToken {
                owner: ControllerId(owner),
                epoch,
            },
            platoon: Some(PlatoonId(7)),
            mission_recipient: ControllerId(10),
        }
    }
    fn cohort() -> Vec<RescueUnitBinding> {
        vec![binding(1, 80, 4), binding(2, 81, 9), binding(3, 82, 2)]
    }
    fn authority() -> RescueAuthority {
        RescueAuthority {
            mission: MissionKey {
                id: MissionId(3),
                revision: 1,
            },
            roster_revision: u64::from(u32::MAX) + 2,
            parent: ControllerId(5),
            mission_expires: Tick(1000),
            mission_deadline: Tick(900),
            evidence_observed_at: Tick(10),
            evidence_expires: Tick(300),
            authorization_expires: Tick(250),
            original_cohort: cohort(),
        }
    }
    fn current_at(a: &RescueAuthority, now: u64) -> CurrentRescueAuthority {
        CurrentRescueAuthority {
            now: Tick(now),
            mission: a.mission,
            roster_revision: a.roster_revision,
            parent: a.parent,
            mission_active: true,
            mission_expires: a.mission_expires,
            mission_deadline: a.mission_deadline,
            evidence_unchanged: true,
            current_cohort: a.original_cohort.clone(),
        }
    }
    fn prices(a: &RescueAuthority) -> CohortPricing {
        let list: Vec<(UnitId, ResourceAmount)> = a
            .original_cohort
            .iter()
            .map(|b| (b.unit, ResourceAmount::new(100.0, 1000.0)))
            .collect();
        CohortPricing::new(a, &list).unwrap()
    }
    fn offer(id: u64, revision: u32) -> Offer {
        let a = authority();
        Offer {
            authorization_id: AuthorizationId(id),
            directive_revision: revision,
            assessment_digest: 7,
            pricing: prices(&a),
            authority: a,
            loss_budget: ResourceAmount::new(150.0, 1500.0),
            review_tick: Tick(200),
            phases: vec![
                EffectPhase::Continue,
                EffectPhase::Replan,
                EffectPhase::Release,
            ],
        }
    }
    fn full() -> EnforceableBudgets {
        EnforceableBudgets {
            metal: true,
            energy: true,
        }
    }
    fn ledger() -> RescueLedger {
        RescueLedger::new(LedgerLimits::default(), full()).unwrap()
    }
    fn awaiting_at(l: &mut RescueLedger, now: u64) {
        l.submit_assessment(Tick(now), 7, Tick(300)).unwrap();
    }
    fn accepted(l: &mut RescueLedger, id: u64, revision: u32) {
        awaiting_at(l, 20);
        let o = offer(id, revision);
        let c = current_at(&o.authority, 21);
        l.offer(Tick(21), o, &c).unwrap();
    }
    fn delta() -> ReleaseDelta {
        let c = cohort();
        ReleaseDelta {
            released: vec![c[0]],
            retained: vec![c[1], c[2]],
            abandoned_protected: vec![UnitId(3)],
        }
    }
    fn run_phase(l: &mut RescueLedger, now: u64, phase: EffectPhase) -> EffectTicket {
        let advanced = l.current_authority().unwrap().clone();
        let current = current_at(&advanced, now);
        let ticket = match phase {
            EffectPhase::Release => l.prepare_release(Tick(now), &current, delta()).unwrap(),
            _ => l.prepare_effect(Tick(now), phase, &current).unwrap(),
        };
        let key = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        assert_eq!(
            l.commit_effect_checked(Tick(now), &ticket, MissionAck::Accepted(key), &current),
            Ok(CommitOutcome::Committed)
        );
        let fresh = current_at(l.current_authority().unwrap(), now);
        l.mark_reset_ready_checked(Tick(now), &ticket, &fresh)
            .unwrap();
        l.mark_executed_checked(Tick(now), &ticket, &fresh).unwrap();
        ticket
    }

    #[test]
    fn limits_are_validated_and_defaults_are_valid() {
        assert!(LedgerLimits::default().validate().is_ok());
        for bad in [
            LedgerLimits {
                pending_ticks: 0,
                ..LedgerLimits::default()
            },
            LedgerLimits {
                max_rounds: 0,
                ..LedgerLimits::default()
            },
            LedgerLimits {
                max_events: 0,
                ..LedgerLimits::default()
            },
            LedgerLimits {
                max_rejections: 5000,
                ..LedgerLimits::default()
            },
        ] {
            assert_eq!(
                RescueLedger::new(bad, full()).err(),
                Some(LedgerRefusal::InvalidLimits)
            );
        }
    }

    #[test]
    fn acceptance_consumes_the_id_atomically_and_replays_and_stale_revisions_are_refused() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        assert!(l.is_accepted());
        assert_eq!(l.consumed_ids(), 1);
        let c = current_at(&authority(), 200);
        assert_eq!(l.tick(Tick(200), Some(&c)), TickOutcome::ReviewDue);
        awaiting_at(&mut l, 201);
        let o = offer(1, 2);
        let c = current_at(&o.authority, 201);
        assert_eq!(
            l.offer(Tick(201), o, &c),
            Err(LedgerRefusal::ReplayedAuthorization)
        );
        let o = offer(2, 1);
        assert_eq!(
            l.offer(Tick(201), o, &c),
            Err(LedgerRefusal::StaleDirectiveRevision)
        );
        assert_eq!(l.consumed_ids(), 1, "a refused offer consumes nothing");
        let mut o = offer(2, 2);
        o.review_tick = Tick(240);
        assert_eq!(l.offer(Tick(201), o, &c), Ok(()));
        assert_eq!(l.consumed_ids(), 2);
    }

    #[test]
    fn unsupported_energy_or_metal_bounds_fail_explicitly() {
        let mut l =
            RescueLedger::new(LedgerLimits::default(), EnforceableBudgets::default()).unwrap();
        awaiting_at(&mut l, 20);
        let o = offer(1, 1);
        let c = current_at(&o.authority, 21);
        assert_eq!(
            l.offer(Tick(21), o.clone(), &c),
            Err(LedgerRefusal::UnsupportedConstraint(Resource::Energy))
        );
        assert_eq!(l.consumed_ids(), 0);
        let only_energy = EnforceableBudgets {
            metal: false,
            energy: true,
        };
        let mut l = RescueLedger::new(LedgerLimits::default(), only_energy).unwrap();
        awaiting_at(&mut l, 20);
        assert_eq!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::UnsupportedConstraint(Resource::Metal))
        );
    }

    #[test]
    fn pricing_must_cover_exactly_the_whole_original_cohort() {
        let a = authority();
        let all: Vec<(UnitId, ResourceAmount)> = a
            .original_cohort
            .iter()
            .map(|b| (b.unit, ResourceAmount::new(1.0, 1.0)))
            .collect();
        assert!(CohortPricing::new(&a, &all).is_ok());
        assert_eq!(
            CohortPricing::new(&a, &all[..2]).err(),
            Some(LedgerRefusal::IncompletePricing)
        );
        let mut extra = all.clone();
        extra.push((UnitId(99), ResourceAmount::new(1.0, 1.0)));
        assert_eq!(
            CohortPricing::new(&a, &extra).err(),
            Some(LedgerRefusal::IncompletePricing)
        );
        let mut dup = all.clone();
        dup.push(all[0]);
        assert_eq!(
            CohortPricing::new(&a, &dup).err(),
            Some(LedgerRefusal::InvalidPricing)
        );
        let mut bad = all.clone();
        bad[0].1 = ResourceAmount::new(f64::NAN, 1.0);
        assert_eq!(
            CohortPricing::new(&a, &bad).err(),
            Some(LedgerRefusal::InvalidPricing)
        );
        let mut l = ledger();
        awaiting_at(&mut l, 20);
        let mut o = offer(1, 1);
        o.loss_budget = ResourceAmount::new(10_000.0, 0.0);
        let c = current_at(&o.authority, 21);
        assert_eq!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::BudgetAboveCohort)
        );
        // Pricing built for the full 3-unit cohort, offered with an authority naming only 2 of them.
        let mut other = offer(1, 1);
        other.authority.original_cohort.truncate(2);
        let c = current_at(&other.authority, 21);
        assert_eq!(
            l.offer(Tick(21), other, &c),
            Err(LedgerRefusal::IncompletePricing)
        );
    }

    #[test]
    fn fresh_authority_is_required_at_offer_per_unit_token_and_wide_roster_identity() {
        let mut l = ledger();
        awaiting_at(&mut l, 20);
        let o = offer(1, 1);
        let mut c = current_at(&o.authority, 21);
        c.current_cohort[1].token.epoch += 1;
        assert_eq!(
            l.offer(Tick(21), o.clone(), &c),
            Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::AssignmentChanged
            ))
        );
        let mut c = current_at(&o.authority, 21);
        c.roster_revision = 1; // would alias 2^32 + 1 only if the identity were truncated
        assert_eq!(
            l.offer(Tick(21), o.clone(), &c),
            Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::StaleRoster
            ))
        );
        let mut c = current_at(&o.authority, 21);
        c.evidence_unchanged = false;
        assert_eq!(
            l.offer(Tick(21), o.clone(), &c),
            Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::EvidenceChanged
            ))
        );
        let mut c = current_at(&o.authority, 21);
        c.now = Tick(22);
        assert!(matches!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::Authority(_))
        ));
        assert_eq!(l.consumed_ids(), 0);
    }

    #[test]
    fn digest_pending_review_and_phase_shape_are_checked() {
        let mut l = ledger();
        awaiting_at(&mut l, 20);
        let base = offer(1, 1);
        let c = current_at(&base.authority, 21);
        let mut o = base.clone();
        o.assessment_digest = 8;
        assert_eq!(l.offer(Tick(21), o, &c), Err(LedgerRefusal::DigestMismatch));
        let mut o = base.clone();
        o.review_tick = Tick(21);
        assert_eq!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::ReviewTickInvalid)
        );
        let mut o = base.clone();
        o.review_tick = Tick(251);
        assert_eq!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::ReviewTickInvalid)
        );
        let mut o = base.clone();
        o.phases = vec![EffectPhase::Replan, EffectPhase::Continue];
        assert_eq!(l.offer(Tick(21), o, &c), Err(LedgerRefusal::InvalidPhases));
        let mut o = base.clone();
        o.phases = vec![];
        assert_eq!(l.offer(Tick(21), o, &c), Err(LedgerRefusal::InvalidPhases));
        let late = current_at(&base.authority, 111);
        assert_eq!(
            l.offer(Tick(111), base, &late),
            Err(LedgerRefusal::PendingExpired)
        );
    }

    #[test]
    fn pending_times_out_once_and_the_round_stays_charged() {
        let mut l = ledger();
        awaiting_at(&mut l, 20);
        assert_eq!(l.tick(Tick(50), None), TickOutcome::Quiet);
        assert_eq!(l.tick(Tick(110), None), TickOutcome::PendingTimedOut);
        assert!(l.is_idle());
        assert_eq!(l.rounds(), 1);
        assert_eq!(l.tick(Tick(111), None), TickOutcome::Quiet);
    }

    #[test]
    fn rounds_and_rejections_are_finite_and_retire_the_ledger() {
        let limits = LedgerLimits {
            max_rounds: 2,
            max_rejections: 2,
            ..LedgerLimits::default()
        };
        let mut l = RescueLedger::new(limits, full()).unwrap();
        for round in 0..2 {
            l.submit_assessment(Tick(20 + round), 7, Tick(300)).unwrap();
            l.tick(Tick(300), None);
        }
        assert_eq!(
            l.submit_assessment(Tick(30), 7, Tick(300)),
            Err(LedgerRefusal::RoundsExhausted)
        );
        assert!(l.is_retired());
        assert_eq!(
            l.submit_assessment(Tick(31), 7, Tick(300)),
            Err(LedgerRefusal::Retired)
        );
        let mut l = RescueLedger::new(limits, full()).unwrap();
        awaiting_at(&mut l, 20);
        let mut o = offer(1, 1);
        o.assessment_digest = 9;
        let c = current_at(&o.authority, 21);
        for _ in 0..2 {
            assert_eq!(
                l.offer(Tick(21), o.clone(), &c),
                Err(LedgerRefusal::DigestMismatch)
            );
        }
        assert!(!l.is_retired());
        assert_eq!(l.offer(Tick(21), o, &c), Err(LedgerRefusal::DigestMismatch));
        assert!(l.is_retired(), "the third refusal exceeds max_rejections");
        assert_eq!(l.rejections(), 3);
    }

    #[test]
    fn lost_authority_while_accepted_is_a_sticky_tombstone_and_a_new_offer_needs_a_new_id() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let mut stale = current_at(&authority(), 60);
        stale.current_cohort[2].token.epoch += 1;
        assert_eq!(
            l.tick(Tick(60), Some(&stale)),
            TickOutcome::AuthorityLost(RescueAuthorityRefusal::AssignmentChanged)
        );
        assert!(l.is_idle());
        assert_eq!(
            l.tombstoned(AuthorizationId(1)),
            Some(FailureReason::AuthorityLost(
                RescueAuthorityRefusal::AssignmentChanged
            ))
        );
        awaiting_at(&mut l, 61);
        let o = offer(1, 2);
        let c = current_at(&o.authority, 62);
        assert_eq!(
            l.offer(Tick(62), o, &c),
            Err(LedgerRefusal::ReplayedAuthorization)
        );
        assert_eq!(l.offer(Tick(62), offer(2, 2), &c), Ok(()));
    }

    #[test]
    fn evidence_is_rechecked_every_tick_while_accepted_and_missing_context_is_not_trusted() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let c = current_at(&authority(), 40);
        assert_eq!(l.tick(Tick(40), Some(&c)), TickOutcome::Quiet);
        let mut c = current_at(&authority(), 41);
        c.evidence_unchanged = false;
        assert_eq!(
            l.tick(Tick(41), Some(&c)),
            TickOutcome::AuthorityLost(RescueAuthorityRefusal::EvidenceChanged)
        );
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        assert_eq!(
            l.tick(Tick(40), None),
            TickOutcome::AuthorityLost(RescueAuthorityRefusal::EvidenceChanged)
        );
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let expired = current_at(&authority(), 250);
        assert_eq!(
            l.tick(Tick(250), Some(&expired)),
            TickOutcome::AuthorityLost(RescueAuthorityRefusal::Expired)
        );
    }

    #[test]
    fn phases_are_exactly_once_ordered_and_advance_the_captured_authority() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let first = run_phase(&mut l, 30, EffectPhase::Continue);
        assert_eq!(first.mission_revision_after, 2);
        assert_eq!(l.current_authority().unwrap().mission.revision, 2);
        let current = current_at(l.current_authority().unwrap(), 31);
        assert_eq!(
            l.prepare_effect(Tick(31), EffectPhase::Continue, &current),
            Err(LedgerRefusal::PhaseAlreadyUsed)
        );
        let second = run_phase(&mut l, 32, EffectPhase::Replan);
        assert_eq!(second.mission_before.revision, 2);
        let current = current_at(l.current_authority().unwrap(), 33);
        assert_eq!(
            l.prepare_effect(Tick(33), EffectPhase::Continue, &current),
            Err(LedgerRefusal::PhaseAlreadyUsed)
        );
        assert_eq!(
            l.prepare_effect(Tick(33), EffectPhase::Release, &current),
            Err(LedgerRefusal::PhaseNotAllowed)
        );
        assert_eq!(
            l.receipt(EffectPhase::Continue),
            Some(ReceiptState::Executed)
        );
    }

    #[test]
    fn a_later_phase_cannot_start_before_the_earlier_one_is_executed() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 30);
        let ticket = l
            .prepare_effect(Tick(30), EffectPhase::Continue, &current)
            .unwrap();
        assert_eq!(
            l.prepare_effect(Tick(30), EffectPhase::Replan, &current),
            Err(LedgerRefusal::PhaseOutOfOrder)
        );
        assert_eq!(
            l.mark_reset_ready(Tick(30), &ticket),
            Err(LedgerRefusal::BadTransition)
        );
        assert_eq!(
            l.mark_executed(Tick(30), &ticket),
            Err(LedgerRefusal::BadTransition)
        );
    }

    #[test]
    fn a_rejected_or_mismatching_acknowledgement_is_a_sticky_failure_with_no_retry() {
        let wrong = MissionKey {
            id: MissionId(3),
            revision: 9,
        };
        for ack in [MissionAck::Rejected, MissionAck::Accepted(wrong)] {
            let mut l = ledger();
            accepted(&mut l, 1, 1);
            let current = current_at(&authority(), 30);
            let ticket = l
                .prepare_effect(Tick(30), EffectPhase::Continue, &current)
                .unwrap();
            assert_eq!(
                l.commit_effect(Tick(30), &ticket, ack),
                Ok(CommitOutcome::Tombstoned)
            );
            assert!(l.is_idle());
            assert_eq!(
                l.tombstoned(AuthorizationId(1)),
                Some(FailureReason::MissionNotAcknowledged)
            );
            assert_eq!(
                l.commit_effect(Tick(30), &ticket, ack),
                Err(LedgerRefusal::TicketMismatch)
            );
            awaiting_at(&mut l, 31);
            let o = offer(1, 2);
            let c = current_at(&o.authority, 32);
            assert_eq!(
                l.offer(Tick(32), o, &c),
                Err(LedgerRefusal::ReplayedAuthorization)
            );
        }
    }

    #[test]
    fn a_failed_reset_tombstones_and_a_ticket_from_another_directive_is_refused() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 30);
        let ticket = l
            .prepare_effect(Tick(30), EffectPhase::Continue, &current)
            .unwrap();
        let key = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        l.commit_effect(Tick(30), &ticket, MissionAck::Accepted(key))
            .unwrap();
        let mut forged = ticket.clone();
        forged.authorization_id = AuthorizationId(2);
        assert_eq!(
            l.mark_reset_ready(Tick(31), &forged),
            Err(LedgerRefusal::TicketMismatch)
        );
        let mut shifted = ticket.clone();
        shifted.roster_revision_before += 1;
        assert_eq!(
            l.mark_reset_ready(Tick(31), &shifted),
            Err(LedgerRefusal::TicketMismatch)
        );
        l.fail_effect(Tick(31), &ticket, FailureReason::ResetFailed)
            .unwrap();
        assert_eq!(
            l.tombstoned(AuthorizationId(1)),
            Some(FailureReason::ResetFailed)
        );
        assert_eq!(
            l.fail_effect(Tick(32), &ticket, FailureReason::ResetFailed),
            Err(LedgerRefusal::TicketMismatch)
        );
    }

    #[test]
    fn release_requires_a_delta_that_partitions_the_original_cohort() {
        let c = cohort();
        let bad = [
            ReleaseDelta {
                released: vec![],
                retained: c.clone(),
                abandoned_protected: vec![],
            },
            ReleaseDelta {
                released: vec![c[0]],
                retained: vec![c[1]],
                abandoned_protected: vec![],
            },
            ReleaseDelta {
                released: vec![c[0], c[1]],
                retained: vec![c[1], c[2]],
                abandoned_protected: vec![],
            },
            ReleaseDelta {
                released: vec![c[0]],
                retained: vec![c[1], c[2]],
                abandoned_protected: vec![UnitId(1)],
            },
            ReleaseDelta {
                released: vec![c[0]],
                retained: vec![c[1], c[2]],
                abandoned_protected: vec![UnitId(3), UnitId(3)],
            },
            ReleaseDelta {
                released: vec![binding(1, 80, 5)],
                retained: vec![c[1], c[2]],
                abandoned_protected: vec![],
            },
        ];
        for d in bad {
            let mut l = ledger();
            accepted(&mut l, 1, 1);
            run_phase(&mut l, 30, EffectPhase::Continue);
            run_phase(&mut l, 31, EffectPhase::Replan);
            let current = current_at(l.current_authority().unwrap(), 32);
            assert_eq!(
                l.prepare_release(Tick(32), &current, d),
                Err(LedgerRefusal::InvalidRelease)
            );
            assert_eq!(
                l.receipt(EffectPhase::Release),
                None,
                "a refused delta stores nothing"
            );
        }
    }

    #[test]
    fn a_release_commits_wide_roster_arithmetic_and_keeps_original_and_child_records_apart() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let ticket = run_phase(&mut l, 30, EffectPhase::Release);
        assert_eq!(ticket.roster_revision_before, u64::from(u32::MAX) + 2);
        assert_eq!(ticket.roster_revision_after, u64::from(u32::MAX) + 3);
        assert!(l.is_idle(), "an executed release spends the authorization");
        assert_eq!(
            l.original_outcome(),
            OriginalOutcome::ReleasedPartial {
                released: 1,
                abandoned: 1
            }
        );
        assert_eq!(l.record_child_arrival(UnitId(1)), Ok(()));
        assert_eq!(
            l.record_child_loss(UnitId(1)),
            Err(LedgerRefusal::NotReleased)
        );
        assert_eq!(
            l.record_child_arrival(UnitId(2)),
            Err(LedgerRefusal::NotReleased)
        );
        assert_eq!(l.child_arrived(), 1);
        assert_eq!(
            l.original_outcome(),
            OriginalOutcome::ReleasedPartial {
                released: 1,
                abandoned: 1
            }
        );
    }

    #[test]
    fn counter_overflow_is_refused_at_offer_before_any_state_changes() {
        let mut l = ledger();
        awaiting_at(&mut l, 20);
        let mut o = offer(1, 1);
        o.authority.roster_revision = u64::MAX;
        let c = current_at(&o.authority, 21);
        assert_eq!(
            l.offer(Tick(21), o.clone(), &c),
            Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::CounterOverflow
            ))
        );
        o.authority.roster_revision = 5;
        o.authority.mission = MissionKey {
            id: MissionId(3),
            revision: u32::MAX,
        };
        let c = current_at(&o.authority, 21);
        assert_eq!(
            l.offer(Tick(21), o, &c),
            Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::CounterOverflow
            ))
        );
        assert_eq!(l.consumed_ids(), 0);
        assert!(!l.is_accepted());
    }

    #[test]
    fn a_committed_release_that_never_executes_expires_with_a_tombstone() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 30);
        let ticket = l.prepare_release(Tick(30), &current, delta()).unwrap();
        let key = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        l.commit_effect(Tick(30), &ticket, MissionAck::Accepted(key))
            .unwrap();
        let fresh = current_at(l.current_authority().unwrap(), 100);
        assert_eq!(
            l.tick(Tick(100), Some(&fresh)),
            TickOutcome::Quiet,
            "current captured authority is re-checked after commit"
        );
        assert_eq!(l.tick(Tick(250), None), TickOutcome::EffectExpired);
        assert_eq!(
            l.tombstoned(AuthorizationId(1)),
            Some(FailureReason::EffectDeadline)
        );
        assert!(l.is_idle());
    }

    #[test]
    fn review_spends_the_id_but_never_while_an_effect_is_in_flight() {
        let c = current_at(&authority(), 200);
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 150);
        l.prepare_effect(Tick(150), EffectPhase::Continue, &current)
            .unwrap();
        assert_eq!(
            l.tick(Tick(200), Some(&c)),
            TickOutcome::Quiet,
            "an effect is in flight"
        );
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        assert_eq!(l.tick(Tick(200), Some(&c)), TickOutcome::ReviewDue);
        awaiting_at(&mut l, 201);
        let o = offer(1, 2);
        let c = current_at(&o.authority, 202);
        assert_eq!(
            l.offer(Tick(202), o, &c),
            Err(LedgerRefusal::ReplayedAuthorization)
        );
    }

    #[test]
    fn diagnostics_are_a_bounded_ring_that_never_evicts_consumed_ids() {
        let limits = LedgerLimits {
            max_events: 4,
            max_rejections: 4096,
            ..LedgerLimits::default()
        };
        let mut l = RescueLedger::new(limits, full()).unwrap();
        accepted(&mut l, 1, 1);
        let o = offer(5, 5);
        let c = current_at(&o.authority, 22);
        for _ in 0..50 {
            assert_eq!(
                l.offer(Tick(22), o.clone(), &c),
                Err(LedgerRefusal::WrongState)
            );
        }
        assert!(l.events().count() <= 4);
        assert!(
            l.events_dropped() > 40,
            "overflow is counted, not silently lost"
        );
        assert_eq!(l.consumed_ids(), 1);
        let review = current_at(&authority(), 200);
        assert_eq!(l.tick(Tick(200), Some(&review)), TickOutcome::ReviewDue);
        awaiting_at(&mut l, 201);
        let again = offer(1, 2);
        let c = current_at(&again.authority, 202);
        assert_eq!(
            l.offer(Tick(202), again, &c),
            Err(LedgerRefusal::ReplayedAuthorization)
        );
    }

    #[test]
    fn the_original_outcome_type_has_no_success_state() {
        // Exhaustive match: adding a success variant breaks this test at compile time and forces a review.
        for outcome in [
            OriginalOutcome::NoRelease,
            OriginalOutcome::ReleasedPartial {
                released: 1,
                abandoned: 0,
            },
        ] {
            match outcome {
                OriginalOutcome::NoRelease | OriginalOutcome::ReleasedPartial { .. } => {}
            }
        }
        assert_eq!(ledger().original_outcome(), OriginalOutcome::NoRelease);
    }

    #[test]
    fn prepared_ticket_after_counters_and_release_payload_are_exact() {
        for field in 0..6 {
            let mut l = ledger();
            accepted(&mut l, 1, 1);
            let current = current_at(&authority(), 30);
            let ticket = l.prepare_release(Tick(30), &current, delta()).unwrap();
            let mut forged = ticket.clone();
            match field {
                0 => forged.mission_revision_after += 10,
                1 => forged.roster_revision_after += 10,
                2 => forged.release.as_mut().unwrap().released.clear(),
                3 => forged.release.as_mut().unwrap().retained.clear(),
                4 => forged.release.as_mut().unwrap().abandoned_protected.clear(),
                _ => forged.release = None,
            }
            let key = MissionKey {
                id: forged.mission_before.id,
                revision: forged.mission_revision_after,
            };
            assert_eq!(
                l.commit_effect(Tick(30), &forged, MissionAck::Accepted(key)),
                Err(LedgerRefusal::TicketMismatch),
                "forged field {field}"
            );
            assert_eq!(
                l.receipt(EffectPhase::Release),
                Some(ReceiptState::Prepared)
            );
        }
    }

    #[test]
    fn checked_receipts_refuse_expired_authority_without_a_separate_tick() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 30);
        let ticket = l
            .prepare_effect(Tick(30), EffectPhase::Continue, &current)
            .unwrap();
        let key = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        let expired = current_at(&authority(), 250);
        assert!(
            l.commit_effect_checked(Tick(250), &ticket, MissionAck::Accepted(key), &expired)
                .is_err()
        );
        assert!(l.tombstoned(AuthorizationId(1)).is_some());
    }

    #[test]
    fn every_checked_receipt_rejects_stale_tokens_without_a_separate_tick() {
        for step in 0..3 {
            let mut l = ledger();
            accepted(&mut l, 1, 1);
            let current = current_at(&authority(), 30);
            let ticket = l
                .prepare_effect(Tick(30), EffectPhase::Continue, &current)
                .unwrap();
            let key = MissionKey {
                id: ticket.mission_before.id,
                revision: ticket.mission_revision_after,
            };
            if step > 0 {
                l.commit_effect_checked(Tick(30), &ticket, MissionAck::Accepted(key), &current)
                    .unwrap();
            }
            let mut fresh = current_at(l.current_authority().unwrap(), 30);
            if step > 1 {
                l.mark_reset_ready_checked(Tick(30), &ticket, &fresh)
                    .unwrap();
            }
            fresh.current_cohort[0].token.epoch += 1;
            let expected = Err(LedgerRefusal::Authority(
                RescueAuthorityRefusal::AssignmentChanged,
            ));
            match step {
                0 => assert_eq!(
                    l.commit_effect_checked(Tick(30), &ticket, MissionAck::Accepted(key), &fresh)
                        .map(|_| ()),
                    expected
                ),
                1 => assert_eq!(
                    l.mark_reset_ready_checked(Tick(30), &ticket, &fresh),
                    expected
                ),
                _ => assert_eq!(l.mark_executed_checked(Tick(30), &ticket, &fresh), expected),
            }
            assert_eq!(
                l.tombstoned(AuthorizationId(1)),
                Some(FailureReason::AuthorityLost(
                    RescueAuthorityRefusal::AssignmentChanged
                ))
            );
            assert!(l.is_idle());
        }
    }

    #[test]
    fn committed_release_never_bypasses_current_full_cohort_authority() {
        let mut l = ledger();
        accepted(&mut l, 1, 1);
        let current = current_at(&authority(), 30);
        let ticket = l.prepare_release(Tick(30), &current, delta()).unwrap();
        let key = MissionKey {
            id: ticket.mission_before.id,
            revision: ticket.mission_revision_after,
        };
        l.commit_effect_checked(Tick(30), &ticket, MissionAck::Accepted(key), &current)
            .unwrap();
        assert_eq!(
            l.tick(Tick(31), None),
            TickOutcome::AuthorityLost(RescueAuthorityRefusal::EvidenceChanged)
        );
        assert!(l.tombstoned(AuthorizationId(1)).is_some());
    }

    #[test]
    fn an_existing_ledger_never_rebinds_original_mission_or_cohort_accounting() {
        for changed in 0..4 {
            let mut l = ledger();
            accepted(&mut l, 1, 1);
            let current = current_at(&authority(), 200);
            assert_eq!(l.tick(Tick(200), Some(&current)), TickOutcome::ReviewDue);
            awaiting_at(&mut l, 201);
            let mut o = offer(2, 2);
            o.review_tick = Tick(230);
            match changed {
                0 => o.authority.mission.id = MissionId(99),
                1 => {
                    o.authority.original_cohort.pop().unwrap();
                }
                2 => {
                    o.authority.parent = ControllerId(99);
                }
                _ => {
                    o.authority.mission.revision += 1;
                }
            };
            o.pricing = prices(&o.authority);
            let fresh = current_at(&o.authority, 202);
            assert_eq!(
                l.offer(Tick(202), o, &fresh).is_ok(),
                changed == 3,
                "scope case {changed}"
            );
            assert_eq!(l.consumed_ids(), if changed == 3 { 2 } else { 1 });
            assert_eq!(l.original_outcome(), OriginalOutcome::NoRelease);
        }
    }

    #[test]
    fn cohort_pricing_and_offers_accept_128_members_but_refuse_129() {
        for count in [128, 129] {
            let mut a = authority();
            a.original_cohort = (1..=count).map(|id| binding(id, id + 100, 1)).collect();
            let entries: Vec<_> = a
                .original_cohort
                .iter()
                .map(|u| (u.unit, ResourceAmount::new(100., 1000.)))
                .collect();
            assert_eq!(CohortPricing::new(&a, &entries).is_ok(), count == 128);
            let pricing = CohortPricing {
                total: ResourceAmount::new(100. * count as f64, 1000. * count as f64),
                units: entries.iter().map(|(id, _)| *id).collect(),
            };
            let mut o = offer(1, 1);
            o.authority = a;
            o.pricing = pricing;
            let fresh = current_at(&o.authority, 21);
            let mut l = ledger();
            awaiting_at(&mut l, 20);
            assert_eq!(l.offer(Tick(21), o, &fresh).is_ok(), count == 128);
        }
    }
}
