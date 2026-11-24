use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Ticks to wait for the result of a dispatched production proposal before
/// treating the outcome as unknown.
const PROPOSAL_TIMEOUT: u64 = 40;
/// Dispatches of one kind of production command before the Quartermaster
/// stops sending it.
const MAX_ATTEMPTS: u32 = 3;
/// Distance from the rally point at which a transit unit counts as delivered.
const HANDOFF_RADIUS: f32 = 20.0;

pub struct SupplyInput<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub request: Option<&'a CapabilityRequest>,
    pub feedback: &'a AdapterFeedback,
    pub due: bool,
}
#[derive(Default)]
pub struct SupplyOutput {
    pub commands: Vec<CoreCommand>,
    pub delivered: Vec<UnitId>,
    pub blocker: Option<Blocker>,
    pub events: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStage {
    Reserved,
    Building,
    Transit,
    Delivered,
    Canceled,
    Refused,
    /// Production or the produced unit was lost; nothing will be delivered.
    Failed,
}
impl JobStage {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Delivered | Self::Canceled | Self::Refused | Self::Failed
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelReason {
    DeadlinePassed,
    Withdrawn,
    Superseded,
}
/// Which production command a proposal carried.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Dispatch {
    #[default]
    Nothing,
    Queue,
    Cancel,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SupplyJob {
    pub id: JobId,
    pub request: CapabilityRequest,
    pub factory: UnitId,
    pub reservation: ReservationId,
    pub cost: ResourceAmount,
    pub stage: JobStage,
    pub proposal: Option<ProposalId>,
    pub unit: Option<UnitId>,
    pub canceling: bool,
    #[serde(default)]
    pub cancel_reason: Option<CancelReason>,
    /// Cumulative spend recorded against the reservation. It stays charged
    /// when the job is canceled or fails.
    #[serde(default)]
    pub spent: ResourceAmount,
    /// Unspent authorization returned to the ledger when the job ended.
    #[serde(default)]
    pub released: ResourceAmount,
    /// Latest production blocker the Quartermaster knows about.
    #[serde(default)]
    pub blocker: Option<Blocker>,
    /// The unit was still in transit when the request's deadline passed.
    #[serde(default)]
    pub late: bool,
    /// A finished unit the factory released after the job had ended. The
    /// Quartermaster never hands it off.
    #[serde(default)]
    pub orphan: Option<UnitId>,
    /// The cancel was accepted but the unit was already complete, so the
    /// factory may still release it.
    #[serde(default)]
    pub release_pending: bool,
    /// A production command got no answer, so whether the factory is holding
    /// the item is unknown. The reservation stays held and nothing is sent
    /// again until the factory shows what it did.
    #[serde(default)]
    pub unconfirmed: bool,
    /// Ledger or protocol problems seen while running the job. Each is also
    /// emitted as an event when it happens.
    #[serde(default)]
    pub accounting_errors: Vec<String>,
    #[serde(skip)]
    proposal_kind: Dispatch,
    #[serde(skip)]
    dispatched: Dispatch,
    #[serde(skip)]
    queue_marked: bool,
    #[serde(skip)]
    proposal_tick: Tick,
    #[serde(skip)]
    queue_attempts: u32,
    #[serde(skip)]
    cancel_attempts: u32,
}
/// A request the Quartermaster declined before reserving anything.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Refusal {
    pub request: RequestId,
    pub revision: u32,
    pub tick: Tick,
    /// What stood in the way, when it was a production problem.
    pub blocker: Option<Blocker>,
    /// A protocol problem with the request itself, such as a stale revision.
    #[serde(default)]
    pub error: Option<CoreError>,
    pub detail: String,
}
#[derive(Default)]
pub struct QuartermasterController {
    /// The current job, or the most recent one once it has ended.
    pub job: Option<SupplyJob>,
    /// Earlier jobs, oldest first, kept as evidence.
    pub history: Vec<SupplyJob>,
    pub refusals: Vec<Refusal>,
    /// Highest revision of each request that has been decided (accepted or
    /// refused). A lower revision arriving later is stale and never reserves.
    high_water: BTreeMap<RequestId, u32>,
    request_content: BTreeMap<(RequestId, u32), CapabilityRequest>,
    content_conflicts: BTreeSet<(RequestId, u32)>,
    /// Stale or invalid revisions already reported, so each is noted once.
    noted: BTreeSet<(RequestId, u32)>,
    /// Last job, offer and reservation identity handed out. Identities come
    /// from this counter, never from the request, so no request ID or
    /// revision can alias or wrap into another job's identity.
    last_id: u64,
    /// A factory still holding a finished unit after a cancel.
    quarantined: Option<UnitId>,
    tick: Tick,
}

fn note(j: &mut SupplyJob, out: &mut SupplyOutput, op: &str, result: Result<(), CoreError>) {
    if let Err(e) = result {
        let message = format!("ledger_error:{op}:{e}");
        j.accounting_errors.push(message.clone());
        out.events.push(message);
    }
}

/// End a job and return its unspent authorization exactly once.
fn close(
    j: &mut SupplyJob,
    stage: JobStage,
    ledger: &mut BudgetLedger,
    out: &mut SupplyOutput,
    event: &str,
) {
    if !j.stage.terminal() {
        match ledger.cancel(j.reservation) {
            Ok(unspent) => j.released = unspent,
            Err(e) => {
                let message = format!("ledger_error:cancel:{e}");
                j.accounting_errors.push(message.clone());
                out.events.push(message);
            }
        }
    }
    j.stage = stage;
    j.proposal = None;
    j.unconfirmed = false;
    out.events.push(event.into());
}

/// Record cumulative spend against the (already committed) reservation.
fn spend(
    j: &mut SupplyJob,
    ledger: &mut BudgetLedger,
    out: &mut SupplyOutput,
    cumulative: ResourceAmount,
) {
    if !cumulative.valid() {
        return;
    }
    let c = ResourceAmount::new(
        cumulative.metal.min(j.cost.metal),
        cumulative.energy.min(j.cost.energy),
    );
    if !c.covers(j.spent) || c == j.spent {
        return;
    }
    let result = ledger.record_spend(j.reservation, c);
    if result.is_ok() {
        j.spent = c;
    }
    note(j, out, "record_spend", result);
}

fn begin_cancel(j: &mut SupplyJob, reason: CancelReason, out: &mut SupplyOutput) {
    if j.canceling {
        return;
    }
    j.canceling = true;
    j.cancel_reason = Some(reason);
    out.events.push(format!("cancel_requested:{reason:?}"));
}

fn set_blocker(j: &mut SupplyJob, out: &mut SupplyOutput, blocker: Blocker) {
    if j.blocker != Some(blocker) {
        j.blocker = Some(blocker);
        out.blocker = Some(blocker);
    }
}

/// Production events prove the factory took the item even if its queue
/// acknowledgment never arrived.
fn execution_observed(j: &mut SupplyJob, out: &mut SupplyOutput) {
    if j.stage == JobStage::Reserved {
        j.stage = JobStage::Building;
        j.unconfirmed = false;
        out.events.push("execution_observed".into());
    }
}

impl QuartermasterController {
    /// The host calls this after it has handed a production command for the
    /// current job to the scheduler, so its result can be matched. A command
    /// that was never marked was never submitted.
    pub fn mark_proposal(&mut self, id: ProposalId) {
        let tick = self.tick;
        if let Some(j) = self.job.as_mut() {
            j.proposal = Some(id);
            j.proposal_tick = tick;
            j.proposal_kind = j.dispatched;
            if j.dispatched == Dispatch::Queue {
                j.queue_marked = true;
            }
            j.dispatched = Dispatch::Nothing;
        }
    }
    pub fn update(&mut self, i: &SupplyInput<'_>, ledger: &mut BudgetLedger) -> SupplyOutput {
        let mut out = SupplyOutput::default();
        self.tick = i.snapshot.tick;
        // Content is immutable under an identity/revision. Ignore a conflicting
        // packet without making it withdraw or replace the accepted job.
        let mut effective_request = i.request.cloned();
        if let Some(r) = i.request {
            let key = (r.id, r.revision);
            if self.request_content.get(&key).is_some_and(|old| old != r) {
                if self.content_conflicts.insert(key) {
                    self.reject_request(r, self.tick, CoreError::ConflictingRevision, &mut out);
                }
                effective_request = self
                    .job
                    .as_ref()
                    .filter(|j| !j.stage.terminal())
                    .map(|j| j.request.clone());
            } else {
                self.request_content.entry(key).or_insert_with(|| r.clone());
            }
        }
        let effective = SupplyInput {
            snapshot: i.snapshot,
            request: effective_request.as_ref(),
            feedback: i.feedback,
            due: i.due,
        };
        let i = &effective;
        if let Some(mut j) = self.job.take() {
            if !j.stage.terminal() {
                self.advance(&mut j, i, ledger, &mut out);
            }
            // Also covers a job that ended during this very feedback: its
            // factory may have released the unit in the same native tick as
            // an accepted cancel, and that release must not be dropped.
            if j.stage.terminal() {
                self.watch_ended(&mut j, i.feedback, &mut out);
            }
            self.job = Some(j);
        }
        if self.job.as_ref().is_none_or(|j| j.stage.terminal()) {
            self.intake(i, ledger, &mut out);
        }
        out
    }

    /// An ended job can still see its factory release the unit.
    fn watch_ended(
        &mut self,
        j: &mut SupplyJob,
        feedback: &AdapterFeedback,
        out: &mut SupplyOutput,
    ) {
        if !matches!(j.stage, JobStage::Canceled | JobStage::Failed) {
            return;
        }
        for e in &feedback.production {
            if let ProductionEvent::Released { job, unit } = e
                && *job == j.id
                && j.orphan.is_none()
            {
                j.orphan = Some(*unit);
                j.release_pending = false;
                if self.quarantined == Some(j.factory) {
                    self.quarantined = None;
                }
                out.events.push("orphan_released".into());
            }
        }
    }

    fn advance(
        &mut self,
        j: &mut SupplyJob,
        i: &SupplyInput<'_>,
        ledger: &mut BudgetLedger,
        out: &mut SupplyOutput,
    ) {
        let s = i.snapshot;
        let now = s.tick;
        // A command the host never marked was never submitted, so it cannot
        // have executed and may be sent again.
        if j.dispatched != Dispatch::Nothing {
            j.dispatched = Dispatch::Nothing;
            out.events.push("dispatch_dropped".into());
        }
        // Spending first, whatever order the adapter listed things in: a job
        // that ends this tick (factory lost, cancel answered) must still be
        // charged for everything the factory reported spending.
        for e in &i.feedback.production {
            if let ProductionEvent::Progress {
                job, spent: total, ..
            } = e
                && *job == j.id
            {
                execution_observed(j, out);
                spend(j, ledger, out, *total);
            }
        }
        // Answers to dispatched production commands.
        for result in &i.feedback.commands {
            if j.proposal != Some(result.proposal) {
                continue;
            }
            let kind = j.proposal_kind;
            j.proposal = None;
            j.proposal_kind = Dispatch::Nothing;
            let why = result.reason.as_deref().unwrap_or("unspecified");
            match (kind, result.accepted) {
                (Dispatch::Queue, true) => {
                    execution_observed(j, out);
                    j.unconfirmed = false;
                    out.events.push("queue_accepted".into());
                }
                (Dispatch::Queue, false) => {
                    // A definite refusal: the factory never took the item.
                    close(
                        j,
                        JobStage::Refused,
                        ledger,
                        out,
                        &format!("queue_rejected:{why}"),
                    );
                    set_blocker(j, out, Blocker::MissingPrerequisite);
                }
                (Dispatch::Cancel, true) => self.cancel_done(j, ledger, out),
                (Dispatch::Cancel, false) => out.events.push(format!("cancel_rejected:{why}")),
                _ => {}
            }
        }
        // What the factory actually did.
        for e in &i.feedback.production {
            if j.stage.terminal() {
                break;
            }
            match e {
                ProductionEvent::Released { job, unit } if *job == j.id => {
                    execution_observed(j, out);
                    let full = j.cost;
                    spend(j, ledger, out, full);
                    if let Some(cleared) = j.blocker.take() {
                        // The unit got out, so whatever held it back has passed.
                        out.events.push(format!("blocker_cleared:{cleared:?}"));
                    }
                    if j.canceling {
                        j.orphan = Some(*unit);
                        close(j, JobStage::Canceled, ledger, out, "released_after_cancel");
                    } else {
                        j.unit = Some(*unit);
                        j.stage = JobStage::Transit;
                        out.events.push("factory_released".into());
                    }
                }
                ProductionEvent::Blocked { job, blocker } if *job == j.id => {
                    if *blocker == Blocker::MissingPrerequisite {
                        close(j, JobStage::Failed, ledger, out, "factory_lost");
                        set_blocker(j, out, *blocker);
                    } else if j.blocker != Some(*blocker) {
                        set_blocker(j, out, *blocker);
                        out.events.push("production_blocked".into());
                    }
                }
                ProductionEvent::Canceled { job } if *job == j.id => {
                    if j.canceling {
                        self.cancel_done(j, ledger, out);
                    } else {
                        close(j, JobStage::Failed, ledger, out, "canceled_externally");
                    }
                }
                _ => {}
            }
        }
        if j.stage.terminal() {
            return;
        }
        // The factory is gone: nothing is left to cancel or wait for.
        if matches!(j.stage, JobStage::Reserved | JobStage::Building) && s.own(j.factory).is_none()
        {
            close(j, JobStage::Failed, ledger, out, "factory_lost");
            set_blocker(j, out, Blocker::MissingPrerequisite);
            return;
        }
        // The request moved on.
        let reason = match i.request {
            None => Some(CancelReason::Withdrawn),
            Some(r) if r.id != j.request.id || r.revision > j.request.revision => {
                Some(CancelReason::Superseded)
            }
            _ => None,
        };
        if let Some(reason) = reason {
            begin_cancel(j, reason, out);
        }
        if now >= j.request.deadline && matches!(j.stage, JobStage::Reserved | JobStage::Building) {
            begin_cancel(j, CancelReason::DeadlinePassed, out);
            let blocker = if j.blocker == Some(Blocker::ExitBlocked) {
                Blocker::ExitBlocked
            } else {
                Blocker::DeliveryTooLate
            };
            set_blocker(j, out, blocker);
        }
        // No answer is not "did not happen". Remember that the outcome is
        // unknown instead of retrying or giving the reservation back.
        if j.proposal.is_some() && now.0 >= j.proposal_tick.0.saturating_add(PROPOSAL_TIMEOUT) {
            match j.proposal_kind {
                Dispatch::Queue => {
                    j.unconfirmed = true;
                    out.events.push("queue_unconfirmed".into());
                }
                _ => out.events.push("cancel_unanswered".into()),
            }
            j.proposal = None;
            j.proposal_kind = Dispatch::Nothing;
        }
        match j.stage {
            JobStage::Reserved | JobStage::Building if j.proposal.is_none() => {
                Self::dispatch(j, ledger, out)
            }
            JobStage::Transit => self.transit(j, s, ledger, out),
            _ => {}
        }
    }

    /// Send the next production command the job needs, if any.
    fn dispatch(j: &mut SupplyJob, ledger: &mut BudgetLedger, out: &mut SupplyOutput) {
        if !j.canceling {
            if j.stage != JobStage::Reserved || j.unconfirmed {
                return;
            }
            if j.queue_attempts >= MAX_ATTEMPTS {
                // None of the attempts reached the scheduler, so none ran.
                close(j, JobStage::Failed, ledger, out, "queue_not_dispatched");
                return;
            }
            j.queue_attempts += 1;
            j.dispatched = Dispatch::Queue;
            out.commands.push(CoreCommand::QueueProduction {
                factory: j.factory,
                definition: j.request.product.clone(),
                job: j.id,
            });
            return;
        }
        let may_hold_item = j.stage == JobStage::Building || j.unconfirmed || j.queue_marked;
        if !may_hold_item {
            // The queue request never left the Quartermaster.
            close(j, JobStage::Canceled, ledger, out, "job_canceled");
            return;
        }
        if j.cancel_attempts >= MAX_ATTEMPTS {
            if !j.unconfirmed {
                j.unconfirmed = true;
                out.events.push("cancel_unconfirmed".into());
            }
            return;
        }
        j.cancel_attempts += 1;
        j.dispatched = Dispatch::Cancel;
        out.commands.push(CoreCommand::CancelProduction {
            factory: j.factory,
            job: j.id,
        });
    }

    /// The world accepted the cancel. A unit that was already complete may
    /// still come out of the factory, so the factory is held back from new
    /// jobs until it does.
    fn cancel_done(
        &mut self,
        j: &mut SupplyJob,
        ledger: &mut BudgetLedger,
        out: &mut SupplyOutput,
    ) {
        let complete = j.spent.covers(j.cost) || j.blocker == Some(Blocker::ExitBlocked);
        close(j, JobStage::Canceled, ledger, out, "job_canceled");
        if complete {
            j.release_pending = true;
            self.quarantined = Some(j.factory);
            out.events.push("cancel_may_be_ineffective".into());
        }
    }

    fn transit(
        &mut self,
        j: &mut SupplyJob,
        s: &ActorSnapshot,
        ledger: &mut BudgetLedger,
        out: &mut SupplyOutput,
    ) {
        let now = s.tick;
        let Some(unit) = j.unit else {
            close(j, JobStage::Failed, ledger, out, "unit_unknown");
            return;
        };
        if j.canceling {
            // Withdrawn or superseded after the unit was built: no handoff,
            // and stop steering it.
            j.orphan = Some(unit);
            out.commands.push(CoreCommand::CancelOrders { unit });
            close(j, JobStage::Canceled, ledger, out, "job_canceled");
            return;
        }
        let Some(own) = s.own(unit) else {
            close(j, JobStage::Failed, ledger, out, "unit_lost");
            set_blocker(j, out, Blocker::NoCapability);
            return;
        };
        if now >= j.request.deadline && !j.late {
            j.late = true;
            set_blocker(j, out, Blocker::DeliveryTooLate);
            out.events.push("delivery_late".into());
        }
        if own.active && own.position.distance(j.request.rally) <= HANDOFF_RADIUS {
            out.delivered.push(unit);
            close(j, JobStage::Delivered, ledger, out, "delivery_acknowledged");
        } else {
            out.commands.push(CoreCommand::CombatIntent {
                unit,
                destination: Some(j.request.rally),
                target: None,
                pursuit: false,
            });
        }
    }

    fn refuse(
        &mut self,
        r: &CapabilityRequest,
        tick: Tick,
        blocker: Blocker,
        detail: &str,
        out: &mut SupplyOutput,
    ) {
        out.blocker = Some(blocker);
        out.events.push(format!("request_refused:{detail}"));
        self.refusals.push(Refusal {
            request: r.id,
            revision: r.revision,
            tick,
            blocker: Some(blocker),
            error: None,
            detail: detail.into(),
        });
    }

    /// Decline a request that breaks the protocol rather than production.
    fn reject_request(
        &mut self,
        r: &CapabilityRequest,
        tick: Tick,
        error: CoreError,
        out: &mut SupplyOutput,
    ) {
        let detail = format!("{error:?}");
        out.events.push(format!("request_refused:{detail}"));
        self.refusals.push(Refusal {
            request: r.id,
            revision: r.revision,
            tick,
            blocker: None,
            error: Some(error),
            detail,
        });
    }

    fn intake(&mut self, i: &SupplyInput<'_>, ledger: &mut BudgetLedger, out: &mut SupplyOutput) {
        let s = i.snapshot;
        let Some(r) = i.request.filter(|_| i.due) else {
            return;
        };
        // Revisions only move forward per request. Whatever has been decided
        // for a revision, a lower one that shows up later is stale.
        let high_water = self.high_water.get(&r.id).copied();
        if r.revision == 0 || high_water.is_some_and(|hw| r.revision < hw) {
            if self.noted.insert((r.id, r.revision)) {
                let error = if r.revision == 0 {
                    CoreError::InvalidInput
                } else {
                    CoreError::StaleRevision
                };
                self.reject_request(r, s.tick, error, out);
            }
            return;
        }
        if high_water == Some(r.revision) {
            return;
        }
        self.high_water.insert(r.id, r.revision);
        out.events.push("capability_requested".into());
        let Some(product) = s
            .profiles
            .get(&r.product)
            .filter(|p| p.role == UnitRole::Combat)
        else {
            self.refuse(
                r,
                s.tick,
                Blocker::MissingPrerequisite,
                "product_not_producible",
                out,
            );
            return;
        };
        let mut quarantined = false;
        let factory = s.units.iter().find(|u| {
            let capable = u.active
                && u.role == UnitRole::Factory
                && s.profiles
                    .get(&u.definition)
                    .is_some_and(|p| p.build_options.contains(&r.product));
            if capable && self.quarantined == Some(u.id) {
                quarantined = true;
                return false;
            }
            capable
        });
        let Some(factory) = factory else {
            if quarantined {
                self.refuse(
                    r,
                    s.tick,
                    Blocker::ExitBlocked,
                    "factory_holds_finished_unit",
                    out,
                );
            } else {
                self.refuse(
                    r,
                    s.tick,
                    Blocker::MissingPrerequisite,
                    "no_capable_factory",
                    out,
                );
            }
            return;
        };
        let power = s.profiles.get(&factory.definition).map_or(0.0, |p| p.build_power);
        let eta = if power > 0.0 && product.speed > 0.0 {
            (product.build_time / power
                + factory.position.distance(r.rally) as f64 / product.speed as f64)
                * 30.0
        } else {
            f64::INFINITY
        };
        if !eta.is_finite() || s.tick.0.saturating_add(eta.ceil() as u64) > r.deadline.0 {
            self.refuse(
                r,
                s.tick,
                Blocker::DeliveryTooLate,
                "eta_after_deadline",
                out,
            );
            return;
        }
        let Some(id) = self.last_id.checked_add(1) else {
            self.reject_request(r, s.tick, CoreError::InvalidInput, out);
            return;
        };
        self.last_id = id;
        let offer = CapabilityOffer {
            id: OfferId(id),
            request: r.id,
            revision: r.revision,
            expires: r.deadline,
        };
        if offer.validate(r, s.tick).is_err() {
            self.refuse(r, s.tick, Blocker::DeliveryTooLate, "offer_expired", out);
            return;
        }
        out.events.push("capability_offered".into());
        let reservation = ReservationId(id);
        if let Err(e) = ledger.reserve(
            ReservationRequest {
                id: reservation,
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: product.cost,
            },
            s.tick,
        ) {
            self.refuse(
                r,
                s.tick,
                Blocker::BudgetUnavailable,
                &format!("reserve:{e}"),
                out,
            );
            return;
        }
        // Commit now, while the authorization is known to be valid. A queue
        // answer that arrives after it lapses must not leave real spending
        // that the ledger cannot record.
        if let Err(e) = ledger.commit(reservation, s.tick) {
            let detail = match ledger.cancel(reservation) {
                Ok(_) => format!("commit:{e}"),
                Err(c) => format!("commit:{e};cancel:{c}"),
            };
            self.refuse(r, s.tick, Blocker::BudgetUnavailable, &detail, out);
            return;
        }
        if let Some(old) = self.job.take() {
            self.history.push(old);
        }
        let job = SupplyJob {
            id: JobId(id),
            request: r.clone(),
            factory: factory.id,
            reservation,
            cost: product.cost,
            stage: JobStage::Reserved,
            proposal: None,
            unit: None,
            canceling: false,
            cancel_reason: None,
            spent: ResourceAmount::default(),
            released: ResourceAmount::default(),
            blocker: None,
            late: false,
            orphan: None,
            release_pending: false,
            unconfirmed: false,
            accounting_errors: vec![],
            proposal_kind: Dispatch::Nothing,
            dispatched: Dispatch::Queue,
            queue_marked: false,
            proposal_tick: s.tick,
            queue_attempts: 1,
            cancel_attempts: 0,
        };
        out.commands.push(CoreCommand::QueueProduction {
            factory: job.factory,
            definition: r.product.clone(),
            job: job.id,
        });
        out.events.push("budget_reserved".into());
        self.job = Some(job);
    }
}
