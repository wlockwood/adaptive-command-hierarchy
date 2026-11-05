//! Typed rescue parent input and receipts (ACH-1221, phase P2 only).
//!
//! This module is the intake and effect driver that sits between a PARENT RESPONSE (the typed message a parent
//! controller submits after an assessment) and the hardened, pure [`RescueLedger`]. It supports exactly the effects
//! that need no new creation API: `Continue` (a parent-confirmed new mission revision) and `ReviseSameCohort` (the
//! same whole cohort, the same goal, a narrower region and rally). Every ledger receipt it emits is backed by a real
//! step: an acknowledged `MissionBook` revision and exact native `CancelOrders` acknowledgments under the captured
//! per-unit tokens. A `DecisionEvent`, a log line or a queued response certifies none of them.
//!
//! What it deliberately does NOT do:
//! - `Release` of named survivors is refused at intake, before any mutation, until a prepared atomic
//!   child/roster/lease transaction exists (ACH-1044 P3/P4, ACH-1212). No child, transfer or roster change is made
//!   here and the original whole-cohort Reach goal is never narrowed.
//! - The host posts a bounded full legal-evidence capture. Currency compares complete content, never a digest.
//!   Escape and loss estimates remain unknown unless a separately qualified source supplies them.
//! - It enforces no loss budget. The ledger refuses a directive whose priced cohort or declared budget touches a
//!   dimension in `EnforceableBudgets` that is not enforced, so with the default configuration every real priced
//!   cohort refuses (`UnsupportedConstraint`). That is the honest capability gap, not a defect of this slice.
//!
//! Nothing here allocates controller ids, creates platoons, moves units or touches an RNG.
use super::rescue::UnknownFact;
use super::rescue_evidence::{CapturedRescueEvidence, EvidenceRefusal, ExpectedRescueRevision};
use super::rescue_authority::{CurrentRescueAuthority, RescueAuthority, RescueUnitBinding};
use super::rescue_ledger::{
    CohortPricing, CommitOutcome, EffectPhase, EffectTicket, EnforceableBudgets, FailureReason,
    LedgerLimits, LedgerRefusal, MAX_RESCUE_COHORT, MissionAck, Offer, OriginalOutcome,
    RescueLedger, TickOutcome,
};
use crate::{
    AckResult, AuthorizationId, CommandResult, ControllerId, HardConstraint, MissionKey,
    MissionKind, MissionOrder, OrderAck, OwnershipToken, Point2, ProposalId, Region,
    ResourceAmount, SuccessCondition, Tick, UnitId,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Responses waiting for the next Operations cadence.
pub const MAX_PENDING_RESPONSES: usize = 4;
/// Authorization ids ever seen by the intake (never evicted: eviction would reopen replay).
pub const MAX_SEEN_RESPONSES: usize = 256;
/// Diagnostic ring of receipts; the protocol itself needs none of it.
pub const MAX_PARENT_EVENTS: usize = 128;

/// What the parent decides. `Release` exists so a response can be typed and refused truthfully; it is never executed.
#[derive(Clone, Debug, PartialEq)]
pub enum ParentDecision {
    /// Keep the whole cohort and the whole goal. Only the mission revision advances (a parent-confirmed review).
    Continue,
    /// Same cohort, same goal. The travel region and rally change; the region must stay inside the active order's.
    ReviseSameCohort { region: Region, rally: Point2 },
    /// Named release. Unsupported in this slice.
    Release {
        released: Vec<UnitId>,
        abandoned_protected: Vec<UnitId>,
        consent: Option<UnknownRiskConsent>,
    },
}

/// Explicit consent to proceed while the named facts stay unknown. Never inferred, never defaulted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownRiskConsent {
    pub accepted_unknown: Vec<UnknownFact>,
}

/// The parent's statement of what the whole original promise is. It must equal the active order's goal, and the
/// full cohort must be retained: a response cannot narrow the original objective.
#[derive(Clone, Debug, PartialEq)]
pub struct OriginalObjective {
    pub success: SuccessCondition,
    pub cohort_retained: bool,
}

/// One typed parent response. Everything the ledger needs is carried explicitly; nothing is rebuilt from the
/// current roster (that would erase staleness).
#[derive(Clone, Debug, PartialEq)]
pub struct ParentResponse {
    pub authorization_id: AuthorizationId,
    pub directive_revision: u32,
    pub assessment_digest: u64,
    pub parent: ControllerId,
    pub mission: MissionKey,
    pub roster_revision: u64,
    /// Complete cohort with each unit's captured token, sorted by unit id.
    pub cohort: Vec<RescueUnitBinding>,
    pub mission_expires: Tick,
    pub mission_deadline: Tick,
    pub evidence_observed_at: Tick,
    pub evidence_expires: Tick,
    pub authorization_expires: Tick,
    pub review_tick: Tick,
    pub decision: ParentDecision,
    pub objective: OriginalObjective,
    /// Replacement price of EVERY cohort member, metal and energy separate.
    pub prices: Vec<(UnitId, ResourceAmount)>,
    pub loss_budget: ResourceAmount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentRefusal {
    Disabled,
    IntakeFull,
    SeenFull,
    /// Same authorization id, different content.
    ConflictingDuplicate,
    /// The id was already consumed or refused.
    ReplayedAuthorization,
    NotAwaiting,
    /// Named release is not implemented: no prepared atomic child/roster/lease transaction exists.
    ReleaseUnsupported,
    /// A release also lacked explicit unknown-risk consent (reported in preference to `ReleaseUnsupported`).
    ReleaseNeedsConsent,
    /// The response's goal differs from the active order, or it does not retain the whole cohort.
    ObjectiveNarrowed,
    /// The goal is not a mission Reach/Occupy promise this slice may revise.
    WrongMission,
    /// The new region would leave the active order's region, miss the goal or the revision overflowed.
    RevisionInvalid,
    /// An effect is already in flight.
    Busy,
    /// Legacy digest-only posting cannot bind an actual observation.
    UnboundAssessment,
    Evidence(EvidenceRefusal),
    /// Complete current source prices are missing or differ from the response.
    SourcePriceMismatch,
    Ledger(LedgerRefusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    Queued,
    /// Exactly the same response was already submitted: nothing changes.
    DuplicateIgnored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParentStage {
    AssessmentPosted,
    Submitted,
    Duplicate,
    Consumed,
    Accepted,
    Refused(ParentRefusal),
    Prepared,
    Committed,
    BarrierIssued,
    ResetReady,
    Executed,
    Failed(FailureReason),
    PendingTimedOut,
    ReviewDue,
    AuthorityLost,
}

/// One truthful receipt. A stage is recorded only by the code path that actually performed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParentEvent {
    pub tick: Tick,
    pub authorization: Option<AuthorizationId>,
    pub stage: ParentStage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RescueParentConfig {
    pub limits: LedgerLimits,
    pub enforceable: EnforceableBudgets,
    /// Ticks the native cancel barrier has to be acknowledged.
    pub barrier_ticks: u64,
}
impl Default for RescueParentConfig {
    fn default() -> Self {
        Self {
            limits: LedgerLimits::default(),
            enforceable: EnforceableBudgets::default(),
            barrier_ticks: 30,
        }
    }
}

/// A native cancel the host must issue under exactly this token, then report with [`RescueParentRuntime::barrier_issued`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarrierRequest {
    pub unit: UnitId,
    pub token: OwnershipToken,
}

/// The revision the host must apply with `MissionBook::apply` in this same step, then report through
/// [`RescueParentRuntime::mission_ack`] with the SAME pre-application context.
#[derive(Clone, Debug, PartialEq)]
pub struct ApplyRevision {
    pub ticket: EffectTicket,
    pub order: MissionOrder,
}

#[derive(Debug, Default)]
pub struct CadenceOutput {
    pub apply: Option<ApplyRevision>,
}

pub struct CadenceInput<'a> {
    pub now: Tick,
    /// Fresh, built by the host from the current snapshot, roster tokens and mission book. Its
    /// `evidence_unchanged` is ignored and recomputed from full captured content.
    pub current: CurrentRescueAuthority,
    pub evidence: Option<&'a CapturedRescueEvidence>,
    /// Host may maintain currency/deadlines every tick while only consuming responses on Operations cadence.
    pub consume_response: bool,
    pub active: &'a MissionOrder,
}

#[derive(Clone, Debug)]
struct Awaiting {
    evidence: CapturedRescueEvidence,
}

#[derive(Clone, Debug)]
struct Barrier {
    ticket: EffectTicket,
    units: Vec<BarrierRequest>,
    deadline: Tick,
    proposals: BTreeMap<ProposalId, UnitId>,
    acked: BTreeSet<UnitId>,
    rejected: BTreeSet<UnitId>,
    pending_requests: Vec<BarrierRequest>,
}

#[derive(Debug)]
enum Flow {
    Idle,
    Applying {
        ticket: EffectTicket,
        at: Tick,
        cohort: Vec<BarrierRequest>,
        /// The fresh context the effect was prepared under (before application).
        before: Box<CurrentRescueAuthority>,
        expected: ExpectedRescueRevision,
    },
    Barrier(Box<Barrier>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SeenFate {
    Queued,
    Consumed,
    Refused(ParentRefusal),
}

pub struct RescueParentRuntime {
    config: RescueParentConfig,
    ledger: RescueLedger,
    awaiting: Option<Awaiting>,
    /// Retained through execution until actual ledger review/retirement, not refreshed by timestamps.
    accepted_evidence: Option<CapturedRescueEvidence>,
    queue: VecDeque<ParentResponse>,
    // Retain bounded full content: a hash collision must never certify an identical response.
    seen: BTreeMap<AuthorizationId, (ParentResponse, SeenFate)>,
    flow: Flow,
    events: VecDeque<ParentEvent>,
    events_dropped: u64,
    /// Units whose barrier failed or timed out. The host must not treat them as reset or joined.
    quarantined: BTreeSet<UnitId>,
    executed: Vec<AuthorizationId>,
}

/// Build the next revision of the ACTIVE order for a supported decision. Pure; mutates nothing. The goal, kind,
/// target, expiry, deadline, parent, recipient and roster revision never change; only region/rally may narrow.
pub fn revised_order(
    active: &MissionOrder,
    decision: &ParentDecision,
    now: Tick,
) -> Result<MissionOrder, ParentRefusal> {
    if active.kind != MissionKind::Withdraw
        || !matches!(
            active.success,
            SuccessCondition::Reach { .. } | SuccessCondition::OccupyUntil { .. }
        )
    {
        return Err(ParentRefusal::WrongMission);
    }
    let mut order = active.clone();
    order.revision = active
        .revision
        .checked_add(1)
        .ok_or(ParentRefusal::RevisionInvalid)?;
    match decision {
        ParentDecision::Continue => {}
        ParentDecision::ReviseSameCohort { region, rally } => {
            let inside = region.valid()
                && region.center.distance(active.region.center) + region.radius
                    <= active.region.radius + 0.01;
            if !inside || !region.contains(*rally) {
                return Err(ParentRefusal::RevisionInvalid);
            }
            order.region = *region;
            order.rally = *rally;
            for constraint in &mut order.constraints {
                if let HardConstraint::StayWithin { region: old } = constraint {
                    if *old == active.region {
                        *old = *region;
                    }
                }
            }
        }
        ParentDecision::Release { .. } => return Err(ParentRefusal::ReleaseUnsupported),
    }
    order
        .validate(now)
        .map_err(|_| ParentRefusal::RevisionInvalid)?;
    if order.success != active.success
        || order.kind != active.kind
        || order.target != active.target
        || order.expires != active.expires
        || order.deadline != active.deadline
        || order.parent != active.parent
        || order.recipient != active.recipient
        || order.roster_revision != active.roster_revision
    {
        return Err(ParentRefusal::ObjectiveNarrowed);
    }
    Ok(order)
}

/// Map the mission book's acknowledgment to the ledger's. `Duplicate` and `Rejected` are never an acceptance.
pub fn mission_ack_from(ack: &OrderAck) -> MissionAck {
    match ack.result {
        AckResult::Accepted if ack.active_revision == Some(ack.proposed.revision) => {
            MissionAck::Accepted(ack.proposed)
        }
        _ => MissionAck::Rejected,
    }
}

impl RescueParentRuntime {
    pub fn new(config: RescueParentConfig) -> Result<Self, ParentRefusal> {
        if config.barrier_ticks == 0 || config.barrier_ticks > 10_000 {
            return Err(ParentRefusal::Disabled);
        }
        let ledger =
            RescueLedger::new(config.limits, config.enforceable).map_err(ParentRefusal::Ledger)?;
        Ok(Self {
            config,
            ledger,
            awaiting: None,
            accepted_evidence: None,
            queue: VecDeque::new(),
            seen: BTreeMap::new(),
            flow: Flow::Idle,
            events: VecDeque::new(),
            events_dropped: 0,
            quarantined: BTreeSet::new(),
            executed: Vec::new(),
        })
    }

    pub fn ledger(&self) -> &RescueLedger {
        &self.ledger
    }
    pub fn events(&self) -> impl Iterator<Item = &ParentEvent> {
        self.events.iter()
    }
    pub fn events_dropped(&self) -> u64 {
        self.events_dropped
    }
    pub fn pending_responses(&self) -> usize {
        self.queue.len()
    }
    pub fn quarantined(&self) -> &BTreeSet<UnitId> {
        &self.quarantined
    }
    /// The host must suppress tactical generation for this unit BEFORE planning and preserve only
    /// correlated barrier/cleanup controls at dispatch. A recorded quarantine alone is not a gate.
    pub fn tactics_gated(&self, unit: UnitId) -> bool {
        self.quarantined.contains(&unit)
            || match &self.flow {
                Flow::Applying { cohort, .. } => cohort.iter().any(|r| r.unit == unit),
                Flow::Barrier(barrier) => barrier.units.iter().any(|r| r.unit == unit),
                Flow::Idle => false,
            }
    }

    /// Authorizations whose effect reached `Executed` with every ledger and barrier gate satisfied.
    pub fn executed(&self) -> &[AuthorizationId] {
        &self.executed
    }
    pub fn original_outcome(&self) -> OriginalOutcome {
        self.ledger.original_outcome()
    }
    pub fn is_effect_in_flight(&self) -> bool {
        !matches!(self.flow, Flow::Idle)
    }

    fn log(&mut self, tick: Tick, authorization: Option<AuthorizationId>, stage: ParentStage) {
        self.events.push_back(ParentEvent {
            tick,
            authorization,
            stage,
        });
        while self.events.len() > MAX_PARENT_EVENTS {
            self.events.pop_front();
            self.events_dropped = self.events_dropped.saturating_add(1);
        }
    }

    /// Legacy digest-only API fails closed. Upgrade to `post_assessment_bound`.
    pub fn post_assessment(&mut self, _now: Tick, _digest: u64, _evidence_expires: Tick,
        _fingerprint: u64) -> Result<(), ParentRefusal> {
        Err(ParentRefusal::UnboundAssessment)
    }
    /// Open one finite round pinned to complete legal facts. Digest is correlation only.
    pub fn post_assessment_bound(&mut self, now: Tick, digest: u64,
        evidence: CapturedRescueEvidence) -> Result<(), ParentRefusal> {
        if self.is_effect_in_flight() || self.awaiting.is_some() {
            return Err(ParentRefusal::Busy);
        }
        if evidence.observed_at()!=now || evidence.expires()<=now {
            return Err(ParentRefusal::Evidence(EvidenceRefusal::Stale));
        }
        self.ledger.submit_assessment(now, digest, evidence.expires())
            .map_err(ParentRefusal::Ledger)?;
        self.awaiting=Some(Awaiting { evidence });
        self.log(now, None, ParentStage::AssessmentPosted);
        Ok(())
    }

    /// Queue a parent response. Cheap structural refusals happen here, before anything is stored or consumed.
    pub fn submit(
        &mut self,
        now: Tick,
        response: ParentResponse,
    ) -> Result<SubmitOutcome, ParentRefusal> {
        let id = response.authorization_id;
        // Bound payloads before comparison, formatting, cloning or retaining them.
        if response.cohort.len() > MAX_RESCUE_COHORT || response.prices.len() > MAX_RESCUE_COHORT {
            return Err(ParentRefusal::Ledger(LedgerRefusal::CohortTooLarge));
        }
        // Release is unsupported; its arbitrary vectors must never enter the bounded seen table.
        if let ParentDecision::Release {
            released,
            abandoned_protected,
            consent,
        } = &response.decision
        {
            if released.len() > MAX_RESCUE_COHORT
                || abandoned_protected.len() > MAX_RESCUE_COHORT
                || consent
                    .as_ref()
                    .is_some_and(|c| c.accepted_unknown.len() > MAX_RESCUE_COHORT)
            {
                return Err(ParentRefusal::Ledger(LedgerRefusal::CohortTooLarge));
            }
        }
        if let Some((seen_response, fate)) = self.seen.get(&id) {
            let fate = *fate;
            if seen_response != &response {
                self.log(
                    now,
                    Some(id),
                    ParentStage::Refused(ParentRefusal::ConflictingDuplicate),
                );
                return Err(ParentRefusal::ConflictingDuplicate);
            }
            // Identical content: idempotent while queued, a replay once spent.
            return match fate {
                SeenFate::Queued => {
                    self.log(now, Some(id), ParentStage::Duplicate);
                    Ok(SubmitOutcome::DuplicateIgnored)
                }
                SeenFate::Consumed => {
                    self.log(now, Some(id), ParentStage::Duplicate);
                    Ok(SubmitOutcome::DuplicateIgnored)
                }
                SeenFate::Refused(_) => {
                    self.log(
                        now,
                        Some(id),
                        ParentStage::Refused(ParentRefusal::ReplayedAuthorization),
                    );
                    Err(ParentRefusal::ReplayedAuthorization)
                }
            };
        }
        if self.seen.len() >= MAX_SEEN_RESPONSES {
            return Err(ParentRefusal::SeenFull);
        }
        if let Some(refusal) = Self::structural_refusal(&response) {
            // Recorded as refused so a replay is reported, but nothing else is mutated.
            self.seen.insert(id, (response, SeenFate::Refused(refusal)));
            self.log(now, Some(id), ParentStage::Submitted);
            self.log(now, Some(id), ParentStage::Refused(refusal));
            return Err(refusal);
        }
        if self.queue.len() >= MAX_PENDING_RESPONSES {
            return Err(ParentRefusal::IntakeFull);
        }
        self.seen.insert(id, (response.clone(), SeenFate::Queued));
        self.queue.push_back(response);
        self.log(now, Some(id), ParentStage::Submitted);
        Ok(SubmitOutcome::Queued)
    }

    fn structural_refusal(response: &ParentResponse) -> Option<ParentRefusal> {
        if let ParentDecision::Release { consent, .. } = &response.decision {
            return Some(if consent.is_none() {
                ParentRefusal::ReleaseNeedsConsent
            } else {
                ParentRefusal::ReleaseUnsupported
            });
        }
        if !response.objective.cohort_retained {
            return Some(ParentRefusal::ObjectiveNarrowed);
        }
        None
    }

    /// Report native acknowledgments. Only the barrier's own proposal ids are considered; the first answer to a
    /// proposal wins, so a late conflicting duplicate cannot flip a rejected reset into a ready one.
    pub fn acknowledge(&mut self, results: &[CommandResult]) {
        let Flow::Barrier(barrier) = &mut self.flow else {
            return;
        };
        for result in results {
            let Some(unit) = barrier.proposals.get(&result.proposal).copied() else {
                continue;
            };
            if barrier.acked.contains(&unit) || barrier.rejected.contains(&unit) {
                continue;
            }
            if result.accepted {
                barrier.acked.insert(unit);
            } else {
                barrier.rejected.insert(unit);
            }
        }
    }

    /// Requests the host must issue this step (once). Empty afterwards.
    pub fn take_barrier_requests(&mut self) -> Vec<BarrierRequest> {
        match &mut self.flow {
            Flow::Barrier(barrier) => std::mem::take(&mut barrier.pending_requests),
            _ => Vec::new(),
        }
    }

    /// The host issued these cancels as these proposals. Units not reported here stay unacknowledged.
    pub fn barrier_issued(&mut self, now: Tick, issued: &[(UnitId, ProposalId)]) {
        let Flow::Barrier(barrier) = &mut self.flow else {
            return;
        };
        let id = barrier.ticket.authorization_id;
        let mut any = false;
        for (unit, proposal) in issued {
            if barrier.units.iter().any(|r| r.unit == *unit)
                && !barrier.proposals.values().any(|u| u == unit)
            {
                barrier.proposals.insert(*proposal, *unit);
                any = true;
            }
        }
        if any {
            self.log(now, Some(id), ParentStage::BarrierIssued);
        }
    }

    /// Report the mission book's answer for the revision in [`ApplyRevision`]. Must be in the step that prepared it:
    /// the ledger re-checks the context captured at preparation (before application).
    /// Legacy reduced ACK cannot certify the exact MissionBook receipt; use `mission_ack_order`.
    pub fn mission_ack(&mut self, _now:Tick, _ack:MissionAck) -> Result<CommitOutcome,ParentRefusal> {
        Err(ParentRefusal::Ledger(LedgerRefusal::BadTransition))
    }
    pub fn mission_ack_order(
        &mut self,
        now: Tick,
        ack: &OrderAck,
    ) -> Result<CommitOutcome, ParentRefusal> {
        let (ticket, cohort, before, expected) = match std::mem::replace(&mut self.flow, Flow::Idle) {
            Flow::Applying {
                ticket,
                at,
                cohort,
                before,
                expected,
            } if at == now => (ticket, cohort, before, expected),
            other => {
                self.flow = other;
                return Err(ParentRefusal::Ledger(LedgerRefusal::BadTransition));
            }
        };
        let id = ticket.authorization_id;
        match self
            .ledger
            .commit_effect_checked(now, &ticket, mission_ack_from(ack), &before)
        {
            Ok(CommitOutcome::Committed) => {
                let advanced=self.accepted_evidence.as_mut()
                    .ok_or(EvidenceRefusal::Invalid)
                    .and_then(|e|e.advance_acknowledged(expected, ack));
                if let Err(reason)=advanced {
                    let _=self.ledger.fail_effect(now, &ticket, FailureReason::Abandoned);
                    self.quarantined.extend(cohort.iter().map(|r|r.unit));
                    self.accepted_evidence=None;
                    self.log(now, Some(id), ParentStage::AuthorityLost);
                    return Err(ParentRefusal::Evidence(reason));
                }
                self.log(now, Some(id), ParentStage::Committed);
                self.flow = Flow::Barrier(Box::new(Barrier {
                    ticket,
                    units: cohort.clone(),
                    deadline: Tick(now.0.saturating_add(self.config.barrier_ticks)),
                    proposals: BTreeMap::new(),
                    acked: BTreeSet::new(),
                    rejected: BTreeSet::new(),
                    pending_requests: cohort,
                }));
                Ok(CommitOutcome::Committed)
            }
            Ok(CommitOutcome::Tombstoned) => {
                self.log(
                    now,
                    Some(id),
                    ParentStage::Failed(FailureReason::MissionNotAcknowledged),
                );
                self.accepted_evidence = None;
                Ok(CommitOutcome::Tombstoned)
            }
            Err(refusal) => {
                self.log(now, Some(id), ParentStage::AuthorityLost);
                self.accepted_evidence = None;
                Err(ParentRefusal::Ledger(refusal))
            }
        }
    }

    /// Drive the protocol once. Call on the Operations cadence and, while an effect is in flight, every step.
    pub fn cadence(&mut self, input: CadenceInput<'_>) -> CadenceOutput {
        let now = input.now;
        let mut current = input.current;
        let pinned=self.accepted_evidence.as_ref()
            .or_else(||self.awaiting.as_ref().map(|a|&a.evidence));
        current.evidence_unchanged=match (pinned,input.evidence) {
            (Some(old),Some(fresh)) => fresh.active()==input.active
                && fresh.cohort()==current.current_cohort.as_slice()
                && old.revalidate(fresh,now).is_ok(),
            (None,_) => !self.ledger.is_accepted(),
            _ => false,
        };
        let mut out = CadenceOutput::default();

        // An Applying effect must have been acknowledged in the step that prepared it.
        if let Flow::Applying { ticket, at, .. } = &self.flow {
            if *at < now {
                let ticket = ticket.clone();
                let _ =
                    self.ledger
                        .fail_effect(now, &ticket, FailureReason::MissionNotAcknowledged);
                self.log(
                    now,
                    Some(ticket.authorization_id),
                    ParentStage::Failed(FailureReason::MissionNotAcknowledged),
                );
                self.flow = Flow::Idle;
                self.accepted_evidence = None;
            }
        }

        match self.ledger.tick(now, Some(&current)) {
            TickOutcome::Quiet => {}
            TickOutcome::PendingTimedOut => {
                self.awaiting = None;
                self.log(now, None, ParentStage::PendingTimedOut);
            }
            TickOutcome::ReviewDue => {
                self.accepted_evidence = None;
                self.log(now, None, ParentStage::ReviewDue);
            }
            TickOutcome::AuthorityLost(_) | TickOutcome::EffectExpired => {
                self.on_authority_lost(now);
            }
        }

        if let Flow::Barrier(_) = self.flow {
            self.drive_barrier(now, &current);
            return out;
        }
        if input.consume_response && matches!(self.flow, Flow::Idle) {
            self.consume_queue(now, &current, input.active, &mut out);
        }
        out
    }

    fn on_authority_lost(&mut self, now: Tick) {
        let id = match &self.flow {
            Flow::Applying { ticket, .. } => Some(ticket.authorization_id),
            Flow::Barrier(b) => Some(b.ticket.authorization_id),
            Flow::Idle => None,
        };
        if let Flow::Barrier(barrier) = &self.flow {
            for request in &barrier.units {
                if !barrier.acked.contains(&request.unit) {
                    self.quarantined.insert(request.unit);
                }
            }
        }
        self.flow = Flow::Idle;
        self.accepted_evidence = None;
        self.awaiting = None;
        self.log(now, id, ParentStage::AuthorityLost);
    }

    fn drive_barrier(&mut self, now: Tick, current: &CurrentRescueAuthority) {
        let Flow::Barrier(barrier) = &self.flow else {
            return;
        };
        let ticket = barrier.ticket.clone();
        let id = ticket.authorization_id;
        let rejected = !barrier.rejected.is_empty();
        let complete = barrier
            .units
            .iter()
            .all(|r| barrier.acked.contains(&r.unit));
        let late = now >= barrier.deadline;
        if rejected || late {
            let reason = if rejected {
                FailureReason::ResetFailed
            } else {
                FailureReason::EffectDeadline
            };
            for request in &barrier.units {
                if (late && complete) || !barrier.acked.contains(&request.unit) {
                    self.quarantined.insert(request.unit);
                }
            }
            let _ = self.ledger.fail_effect(now, &ticket, reason);
            self.log(now, Some(id), ParentStage::Failed(reason));
            self.flow = Flow::Idle;
            self.accepted_evidence = None;
            self.awaiting = None;
            return;
        }
        if !complete {
            return;
        }
        // Every cancel was acknowledged. The ledger re-checks the captured full-cohort tokens and evidence.
        match self.ledger.mark_reset_ready_checked(now, &ticket, current) {
            Ok(()) => self.log(now, Some(id), ParentStage::ResetReady),
            Err(_) => {
                self.on_authority_lost(now);
                return;
            }
        }
        match self.ledger.mark_executed_checked(now, &ticket, current) {
            Ok(()) => {
                self.log(now, Some(id), ParentStage::Executed);
                self.executed.push(id);
                self.flow = Flow::Idle;
                // Ledger remains Accepted until review; retain full evidence for subsequent checks.
                self.awaiting = None;
            }
            Err(_) => self.on_authority_lost(now),
        }
    }

    fn consume_queue(
        &mut self,
        now: Tick,
        current: &CurrentRescueAuthority,
        active: &MissionOrder,
        out: &mut CadenceOutput,
    ) {
        while let Some(response) = self.queue.pop_front() {
            let id = response.authorization_id;
            self.log(now, Some(id), ParentStage::Consumed);
            let result = self.try_consume(now, current, active, &response);
            match result {
                Ok(apply) => {
                    self.set_fate(id, SeenFate::Consumed);
                    out.apply = Some(apply);
                    // Any later response answers an assessment that is now satisfied.
                    while let Some(rest) = self.queue.pop_front() {
                        let rid = rest.authorization_id;
                        self.log(now, Some(rid), ParentStage::Consumed);
                        self.set_fate(rid, SeenFate::Refused(ParentRefusal::NotAwaiting));
                        self.log(
                            now,
                            Some(rid),
                            ParentStage::Refused(ParentRefusal::NotAwaiting),
                        );
                    }
                    return;
                }
                Err(refusal) => {
                    self.set_fate(id, SeenFate::Refused(refusal));
                    self.log(now, Some(id), ParentStage::Refused(refusal));
                }
            }
        }
    }

    fn set_fate(&mut self, id: AuthorizationId, fate: SeenFate) {
        if let Some(entry) = self.seen.get_mut(&id) {
            entry.1 = fate;
        }
    }

    fn try_consume(
        &mut self,
        now: Tick,
        current: &CurrentRescueAuthority,
        active: &MissionOrder,
        response: &ParentResponse,
    ) -> Result<ApplyRevision, ParentRefusal> {
        let Some(awaiting) = self.awaiting.clone() else {
            return Err(ParentRefusal::NotAwaiting);
        };
        if let Some(refusal) = Self::structural_refusal(response) {
            return Err(refusal);
        }
        // The goal must be the active order's, and the response must name the active mission.
        if response.objective.success != active.success {
            return Err(ParentRefusal::ObjectiveNarrowed);
        }
        if response.mission != active.key() {
            return Err(ParentRefusal::Ledger(LedgerRefusal::Authority(
                super::rescue_authority::RescueAuthorityRefusal::StaleMission,
            )));
        }
        let evidence=&awaiting.evidence;
        let assessment=evidence.assessment();
        if response.mission!=assessment.mission || response.roster_revision!=assessment.roster_revision
            || response.cohort.as_slice()!=evidence.cohort()
            || response.objective.success!=evidence.original().success
            || response.evidence_observed_at!=evidence.observed_at()
            || response.evidence_expires!=evidence.expires()
        { return Err(ParentRefusal::Evidence(EvidenceRefusal::Changed)); }
        if assessment.source_prices.as_ref()!=Some(&response.prices) {
            return Err(ParentRefusal::SourcePriceMismatch);
        }
        // Everything that can fail on the order side fails BEFORE the ledger consumes the id.
        let order = revised_order(active, &response.decision, now)?;
        let phase = match response.decision {
            ParentDecision::Continue => EffectPhase::Continue,
            _ => EffectPhase::Replan,
        };
        let authority = RescueAuthority {
            mission: response.mission,
            roster_revision: response.roster_revision,
            parent: response.parent,
            mission_expires: response.mission_expires,
            mission_deadline: response.mission_deadline,
            evidence_observed_at: response.evidence_observed_at,
            evidence_expires: response.evidence_expires,
            authorization_expires: response.authorization_expires,
            original_cohort: response.cohort.clone(),
        };
        let pricing =
            CohortPricing::new(&authority, &response.prices).map_err(ParentRefusal::Ledger)?;
        let offer = Offer {
            authorization_id: response.authorization_id,
            directive_revision: response.directive_revision,
            assessment_digest: response.assessment_digest,
            authority,
            pricing,
            loss_budget: response.loss_budget,
            review_tick: response.review_tick,
            phases: vec![phase],
        };
        // Full content comparison in cadence supplies evidence currency; digest never does.
        let fresh = current;
        self.ledger
            .offer(now, offer, fresh)
            .map_err(ParentRefusal::Ledger)?;
        self.awaiting = None;
        self.accepted_evidence = Some(awaiting.evidence);
        self.log(now, Some(response.authorization_id), ParentStage::Accepted);
        let ticket = match self.ledger.prepare_effect(now, phase, fresh) {
            Ok(ticket) => ticket,
            Err(refusal) => {
                self.accepted_evidence = None;
                return Err(ParentRefusal::Ledger(refusal));
            }
        };
        if ticket.mission_revision_after != order.revision
            || ticket.roster_revision_after != ticket.roster_revision_before
        {
            let _ = self
                .ledger
                .fail_effect(now, &ticket, FailureReason::Abandoned);
            self.accepted_evidence = None;
            return Err(ParentRefusal::RevisionInvalid);
        }
        let expected=match self.accepted_evidence.as_ref().unwrap().expect_revision(&ticket,&order) {
            Ok(expected)=>expected,
            Err(reason)=> {
                let _=self.ledger.fail_effect(now,&ticket,FailureReason::Abandoned);
                self.accepted_evidence=None;
                return Err(ParentRefusal::Evidence(reason));
            }
        };
        self.log(now, Some(response.authorization_id), ParentStage::Prepared);
        let cohort = current
            .current_cohort
            .iter()
            .map(|b| BarrierRequest {
                unit: b.unit,
                token: b.token,
            })
            .collect();
        self.flow = Flow::Applying {
            ticket: ticket.clone(),
            at: now,
            cohort,
            before: Box::new(current.clone()),
            expected,
        };
        Ok(ApplyRevision { ticket, order })
    }
}
