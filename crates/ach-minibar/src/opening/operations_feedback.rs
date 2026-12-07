//! Project one live mission revision into the Operations continuity service.

use ach_core::capability_supply::{DemandBinding, SupplyReason};
use ach_core::operations_continuity::{
    CancelBarrierState, ContinuityAction, ContinuityConfig, ContinuityDecision, ContinuityInput,
    CurrentPlanFact, PlanCandidate, PlanContinuityPolicy, SequencedReport,
};
use ach_core::{
    ControllerId, CoreError, Feasibility, JobId, MissionClosure, MissionKey, MissionKind,
    MissionOrder, MissionReport, ResourceAmount, Tick, UnitId,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedbackScope {
    pub mission: MissionKey,
    pub owner: ControllerId,
    pub owner_epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSource {
    pub scope: FeedbackScope,
    pub observed_at: Tick,
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ObservedReport {
    pub source: ReportSource,
    pub report: MissionReport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetObservation {
    NotRequired,
    Unknown,
    Present,
    Destroyed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedTarget {
    pub target: Option<UnitId>,
    pub observed_at: Tick,
    pub status: TargetObservation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeliveryOutcome {
    Pending,
    Arrived,
    Refused(SupplyReason),
    Lost,
    Diverted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryProduct {
    pub job: JobId,
    pub producer: UnitId,
    pub unit: UnitId,
    pub native_sequence: u64,
    pub released_at: Tick,
    pub arrived_at: Option<Tick>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedDelivery {
    pub binding: DemandBinding,
    pub observed_at: Tick,
    /// Feedback stream sequence. The factory sequence identifies the product
    /// and stays constant when its delivery disposition changes.
    pub sequence: u64,
    pub outcome: DeliveryOutcome,
    pub product: Option<DeliveryProduct>,
}

/// Cancellation sent to the owning lifecycle for the pending barrier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedCancelDispatch {
    pub scope: FeedbackScope,
    pub barrier_revision: u32,
    pub requested_at: Tick,
}

/// Receipt from the owning lifecycle after accepting and completing a
/// cancellation. A proposal or a product reset ACK cannot serve as this receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedCancelAck {
    pub scope: FeedbackScope,
    pub barrier_revision: u32,
    pub requested_at: Tick,
    pub observed_at: Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeferReason {
    TargetUnknown,
    ReportUnknown,
    DefendExecutionBlocked,
    DeliveryRefused,
    DeliveryLost,
    DeliveryDiverted,
    DeliveryExpired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContinueReason {
    DeliveryArrived,
    ProtectedObligation,
    UsefulCommitment,
    Continuity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedbackResponse {
    Continue(ContinueReason),
    ReconOrDefer(DeferReason),
    ProposedRevision { barrier_revision: u32 },
    AwaitingOwner { barrier_revision: u32 },
    OwnerReleaseConfirmed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeedbackDecision {
    pub current: CurrentPlanFact,
    /// The new report submitted to continuity this poll. The source field
    /// below identifies the effective report even after a repeated poll.
    pub sequenced_report: Option<SequencedReport>,
    pub report_source: Option<ReportSource>,
    pub binding: Option<DemandBinding>,
    pub delivery: Option<ObservedDelivery>,
    pub cancel_dispatch: Option<ObservedCancelDispatch>,
    pub cancel_ack: Option<ObservedCancelAck>,
    pub target: ObservedTarget,
    pub continuity: ContinuityDecision,
    pub response: FeedbackResponse,
    pub report_rejected: bool,
    pub delivery_rejected: bool,
    pub cancel_dispatch_rejected: bool,
    pub cancel_ack_rejected: bool,
}

#[derive(Clone, Copy)]
pub struct FeedbackInput<'a> {
    pub now: Tick,
    pub order: &'a MissionOrder,
    pub owner_epoch: u64,
    pub score: f64,
    pub target: ObservedTarget,
    pub protection_needed: bool,
    pub useful_commitment: bool,
    pub held_units: usize,
    pub held_resources: ResourceAmount,
    pub report: Option<&'a ObservedReport>,
    /// Owning lifecycle closure for a terminal report, when available.
    pub terminal: Option<&'a MissionClosure>,
    /// Full current request binding from the requester. The report owner and
    /// capability requester have separate authority.
    pub binding: Option<&'a DemandBinding>,
    pub delivery: Option<&'a ObservedDelivery>,
    pub cancel_dispatch: Option<ObservedCancelDispatch>,
    pub cancel_ack: Option<ObservedCancelAck>,
    pub candidates: &'a [PlanCandidate],
}

#[derive(Clone, Copy, Debug)]
struct PendingCancel {
    proposed_at: Tick,
    revision: u32,
}

/// One instance for one owner/epoch and active revision. Replace it only on
/// an observed owning-lifecycle transition. Retain it across ordinary polls.
#[derive(Debug)]
pub struct OperationsFeedback {
    scope: FeedbackScope,
    policy: PlanContinuityPolicy,
    report: Option<ObservedReport>,
    binding: Option<DemandBinding>,
    delivery: Option<ObservedDelivery>,
    committed_delivery_continuity: bool,
    pending: Option<PendingCancel>,
    cancel_dispatch: Option<ObservedCancelDispatch>,
    cancel_ack: Option<ObservedCancelAck>,
}

impl OperationsFeedback {
    pub fn new(scope: FeedbackScope, config: ContinuityConfig) -> Result<Self, CoreError> {
        if scope.mission.id.0 == 0 || scope.mission.revision == 0 || scope.owner.0 == 0 {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            scope,
            policy: PlanContinuityPolicy::new(config)?,
            report: None,
            binding: None,
            delivery: None,
            committed_delivery_continuity: false,
            pending: None,
            cancel_dispatch: None,
            cancel_ack: None,
        })
    }

    pub fn current_binding(&self) -> Option<&DemandBinding> {
        self.binding.as_ref()
    }

    pub(super) fn current_delivery(&self) -> Option<&ObservedDelivery> {
        self.delivery.as_ref()
    }

    /// Schema 3 may carry a physically witnessed paid product across a newer
    /// live revision of the same request, without rewriting its provenance.
    pub(super) fn with_committed_delivery_continuity(mut self) -> Self {
        self.committed_delivery_continuity = true;
        self
    }

    pub fn evaluate(&mut self, input: FeedbackInput<'_>) -> Result<FeedbackDecision, CoreError> {
        if input.order.key() != self.scope.mission
            || input.order.recipient != self.scope.owner
            || input.owner_epoch != self.scope.owner_epoch
        {
            return Err(CoreError::AuthorityViolation);
        }
        if input.order.issued > input.now
            || input.candidates.len() > 32
            || input.target.target != input.order.target
            || input.target.observed_at > input.now
            || (input.target.status == TargetObservation::NotRequired)
                != input.order.target.is_none()
            || input.protection_needed
                && (input.order.kind != MissionKind::Defend || input.order.target.is_none())
        {
            return Err(CoreError::InvalidInput);
        }

        let new_report = input
            .report
            .filter(|observed| self.valid_report(input, observed));
        let report = new_report.or(self.report.as_ref());

        let new_binding = input
            .binding
            .filter(|binding| self.valid_binding(input, binding));
        let binding = input.binding.and(new_binding.or(self.binding.as_ref()));
        let prior_delivery = (!self.committed_delivery_continuity)
            .then_some(self.delivery.as_ref())
            .flatten()
            .filter(|fact| Some(&fact.binding) == binding);
        let new_delivery = input.delivery.filter(|fact| {
            (if self.committed_delivery_continuity {
                new_binding.is_some_and(|live| {
                        super::capability_delivery_facts::committed_request(&fact.binding, live)
                            && fact.observed_at == input.now
                            && input.now < fact.binding.expires.min(live.expires)
                    })
            } else {
                Some(&fact.binding) == new_binding
            })
                && fact.observed_at >= fact.binding.issued
                && fact.observed_at <= input.now
                && (fact.outcome != DeliveryOutcome::Arrived
                    || fact.observed_at < fact.binding.expires
                        && fact.product.is_some_and(|product| {
                            product.released_at >= fact.binding.issued
                                && product.arrived_at.is_some_and(|arrived| {
                                    product.released_at <= arrived && arrived <= fact.observed_at
                                })
                        }))
                && prior_delivery.is_none_or(|prior| {
                    fact.observed_at >= prior.observed_at && fact.sequence > prior.sequence
                })
        });
        let delivery = new_delivery.or(prior_delivery);

        let new_dispatch = input.cancel_dispatch.filter(|dispatch| {
            self.pending.is_some_and(|pending| {
                dispatch.scope == self.scope
                    && dispatch.barrier_revision == pending.revision
                    && dispatch.requested_at >= pending.proposed_at
                    && dispatch.requested_at <= input.now
                    && self.cancel_dispatch.is_none_or(|prior| prior == *dispatch)
            })
        });
        let cancel_dispatch = new_dispatch.or(self.cancel_dispatch);
        let ack = input.cancel_ack.filter(|ack| {
            cancel_dispatch.is_some_and(|dispatch| {
                ack.scope == dispatch.scope
                    && ack.barrier_revision == dispatch.barrier_revision
                    && ack.requested_at == dispatch.requested_at
                    && ack.observed_at >= ack.requested_at
                    && ack.observed_at <= input.now
                    && self.cancel_ack.is_none_or(|prior| prior == *ack)
            })
        });
        let cancel_ack = ack.or(self.cancel_ack);

        let mut defer = delivery_defer(input.now, binding, delivery);
        if input.target.status == TargetObservation::Unknown {
            defer = Some(DeferReason::TargetUnknown);
        }
        let targeted_defense =
            input.order.kind == MissionKind::Defend && input.order.target.is_some();
        let protected_asset = input.order.target.filter(|_| input.protection_needed);
        if targeted_defense
            && report.is_some_and(|r| r.report.feasibility == Feasibility::Infeasible)
        {
            defer.get_or_insert(DeferReason::DefendExecutionBlocked);
        }
        let current = CurrentPlanFact {
            mission: self.scope.mission,
            kind: input.order.kind,
            issued: input.order.issued,
            expires: input.order.expires,
            deadline: input.order.deadline,
            score: input.score,
            protected_asset,
            protected_asset_live: protected_asset.is_some()
                && input.target.status != TargetObservation::Destroyed,
            target_present: input.target.status != TargetObservation::Destroyed,
            cancel_state: match (self.pending, cancel_ack) {
                (_, Some(ack)) => CancelBarrierState::CancelAcked {
                    acked_at: ack.observed_at,
                    revision: ack.barrier_revision,
                },
                (Some(pending), None) => CancelBarrierState::CancelRequested {
                    since: cancel_dispatch
                        .map_or(pending.proposed_at, |dispatch| dispatch.requested_at),
                    revision: pending.revision,
                },
                (None, None) => CancelBarrierState::None,
            },
            held_units_count: input.held_units,
            held_resources: input.held_resources,
        };
        let sequenced_report = new_report.map(|observed| {
            let mut report = observed.report.clone();
            // A blocked defensive execution can require new information or
            // supply while the protection obligation still holds.
            if targeted_defense
                && !report.status.terminal()
                && report.feasibility == Feasibility::Infeasible
            {
                report.feasibility = Feasibility::AtRisk;
            }
            SequencedReport {
                observed_at: observed.source.observed_at,
                sequence: observed.source.sequence,
                report,
            }
        });
        let terminal = report.is_some_and(|r| r.report.status.terminal());
        let failed = current.cancel_state != CancelBarrierState::None
            || terminal
            || !current.target_present
            || input.now >= current.expires
            || input.now >= current.deadline
            || !targeted_defense
                && report.is_some_and(|r| r.report.feasibility == Feasibility::Infeasible);
        let delivered = delivery.is_some_and(|fact| fact.outcome == DeliveryOutcome::Arrived);
        let keep_commitment =
            !failed && (input.useful_commitment || protected_asset.is_some() || delivered);
        let waiting_for_owner = self.pending.is_some() && cancel_ack.is_none();
        let owner_release = cancel_ack.is_some() || terminal && self.pending.is_none();
        let candidates =
            if waiting_for_owner || !owner_release && (defer.is_some() || keep_commitment) {
                Vec::new()
            } else {
                input
                    .candidates
                    .iter()
                    .filter(|candidate| candidate.mission_id != self.scope.mission.id)
                    .cloned()
                    .collect()
            };
        let continuity = self.policy.evaluate(&ContinuityInput {
            now: input.now,
            current: Some(current.clone()),
            reports: sequenced_report.iter().cloned().collect(),
            candidates,
        })?;
        let response = match continuity.action {
            ContinuityAction::RequestCancel {
                barrier_revision, ..
            } => {
                if waiting_for_owner {
                    FeedbackResponse::AwaitingOwner { barrier_revision }
                } else {
                    self.pending = Some(PendingCancel {
                        revision: barrier_revision,
                        proposed_at: input.now,
                    });
                    FeedbackResponse::ProposedRevision { barrier_revision }
                }
            }
            ContinuityAction::FinalizeRelease { .. } => FeedbackResponse::OwnerReleaseConfirmed,
            ContinuityAction::HoldUnknown { .. } if !keep_commitment => {
                FeedbackResponse::ReconOrDefer(defer.unwrap_or(DeferReason::ReportUnknown))
            }
            _ => match defer {
                Some(reason) => FeedbackResponse::ReconOrDefer(reason),
                None => FeedbackResponse::Continue(if delivered {
                    ContinueReason::DeliveryArrived
                } else if protected_asset.is_some() {
                    ContinueReason::ProtectedObligation
                } else if input.useful_commitment {
                    ContinueReason::UsefulCommitment
                } else {
                    ContinueReason::Continuity
                }),
            },
        };

        let decision = FeedbackDecision {
            current,
            sequenced_report,
            report_source: report.map(|report| report.source),
            binding: binding.cloned(),
            delivery: delivery.cloned(),
            cancel_dispatch,
            cancel_ack,
            target: input.target,
            continuity,
            response,
            report_rejected: input.report.is_some() && new_report.is_none(),
            delivery_rejected: (input.binding.is_some() && new_binding.is_none())
                || (input.delivery.is_some() && new_delivery.is_none()),
            cancel_dispatch_rejected: input.cancel_dispatch.is_some() && new_dispatch.is_none(),
            cancel_ack_rejected: input.cancel_ack.is_some() && ack.is_none(),
        };
        if let Some(report) = new_report {
            self.report = Some(report.clone());
        }
        if let Some(binding) = binding {
            self.binding = Some(binding.clone());
            self.delivery = decision.delivery.clone();
        }
        self.cancel_dispatch = cancel_dispatch;
        self.cancel_ack = cancel_ack;
        Ok(decision)
    }

    fn valid_report(&self, input: FeedbackInput<'_>, observed: &ObservedReport) -> bool {
        let source = observed.source;
        let report = &observed.report;
        source.scope == self.scope
            && report.mission == self.scope.mission
            && source.observed_at >= input.order.issued
            && source.observed_at <= input.now
            && report.progress.is_finite()
            && (0.0..=1.0).contains(&report.progress)
            && self.report.as_ref().is_none_or(|prior| {
                !prior.report.status.terminal()
                    && source.observed_at >= prior.source.observed_at
                    && source.sequence > prior.source.sequence
            })
            && (!report.status.terminal()
                || input.terminal.is_some_and(|terminal| {
                    terminal.mission == report.mission
                        && terminal.status == report.status
                        && Some(terminal.reason) == report.terminal_reason
                }))
    }

    fn valid_binding(&self, input: FeedbackInput<'_>, binding: &DemandBinding) -> bool {
        binding.mission == self.scope.mission
            && binding.request.0 != 0
            && binding.requester.0 != 0
            && binding.revision != 0
            && binding.issued >= input.order.issued
            && binding.issued <= input.now
            && binding.issued < binding.expires
            && binding.expires <= input.order.expires.min(input.order.deadline)
            && self.binding.as_ref().is_none_or(|prior| {
                binding.request == prior.request
                    && binding.requester == prior.requester
                    && binding.epoch == prior.epoch
                    && binding.authorization == prior.authorization
                    && binding.issued == prior.issued
                    && binding.revision >= prior.revision
                    && binding.expires <= prior.expires
            })
    }
}

fn delivery_defer(
    now: Tick,
    binding: Option<&DemandBinding>,
    delivery: Option<&ObservedDelivery>,
) -> Option<DeferReason> {
    match delivery.map(|delivery| delivery.outcome) {
        Some(DeliveryOutcome::Arrived) => None,
        _ if binding.is_some_and(|binding| now >= binding.expires) => {
            Some(DeferReason::DeliveryExpired)
        }
        Some(DeliveryOutcome::Refused(SupplyReason::Expired)) => Some(DeferReason::DeliveryExpired),
        Some(DeliveryOutcome::Refused(_)) => Some(DeferReason::DeliveryRefused),
        Some(DeliveryOutcome::Lost) => Some(DeferReason::DeliveryLost),
        Some(DeliveryOutcome::Diverted) => Some(DeferReason::DeliveryDiverted),
        _ => None,
    }
}

#[cfg(test)]
#[path = "operations_feedback_tests.rs"]
mod tests;
