//! Project live OpeningHost observations into the per-mission continuity adapter.

use super::super::{
    OpeningOperations,
    capability_delivery_facts::{CapabilityDeliveryDisposition, CapabilityDeliveryFact},
    operations_feedback::{
        DeliveryOutcome, DeliveryProduct, FeedbackDecision, FeedbackInput, FeedbackScope,
        ObservedDelivery, ObservedReport, ObservedTarget, OperationsFeedback, ReportSource,
        TargetObservation,
    },
};
use ach_core::capability_supply::DemandBinding;
use ach_core::evidence::EvidenceBook;
use ach_core::operations_continuity::PlanCandidate;
use ach_core::team::{TeamAssignmentState, TeamDecision};
use ach_core::{ActorSnapshot, CoreError, MissionKey, MissionKind, PlatoonId, ResourceAmount};
use std::collections::{BTreeMap, BTreeSet};

struct LiveFeedback {
    scope: FeedbackScope,
    adapter: OperationsFeedback,
    target_losses: EvidenceBook,
}

#[derive(Default)]
pub(super) struct DeliveryFeedbackHost {
    live: BTreeMap<PlatoonId, LiveFeedback>,
    next_context: u64,
}

impl DeliveryFeedbackHost {
    pub(super) fn current_binding(
        &self,
        platoon: PlatoonId,
        mission: MissionKey,
    ) -> Option<&DemandBinding> {
        self.live
            .get(&platoon)
            .filter(|live| live.scope.mission == mission)
            .and_then(|live| live.adapter.current_binding())
    }

    pub(super) fn observe(
        &mut self,
        snapshot: &ActorSnapshot,
        decision: &TeamDecision,
        operations: &OpeningOperations,
        bindings: &BTreeMap<PlatoonId, DemandBinding>,
        delivery: &[CapabilityDeliveryFact],
        candidates: &[PlanCandidate],
        committed_work_continuity: bool,
    ) -> Result<BTreeMap<PlatoonId, FeedbackDecision>, CoreError> {
        if snapshot.tick != decision.tick || snapshot.side != decision.side {
            return Err(CoreError::InvalidInput);
        }
        let objectives: BTreeSet<_> = operations.specs().map(|spec| spec.id).collect();
        self.live.retain(|platoon, _| objectives.contains(platoon));
        let mut output = BTreeMap::new();
        for platoon in &decision.platoons {
            if !objectives.contains(&platoon.platoon) {
                continue;
            }
            let record = &platoon.decision;
            let Some(order) = &record.mission else {
                continue;
            };
            if record.tick != snapshot.tick || record.side != snapshot.side {
                return Err(CoreError::InvalidInput);
            }
            if self.live.get(&platoon.platoon).is_none_or(|live| {
                live.scope.mission != order.key() || live.scope.owner != order.recipient
            }) {
                self.next_context = self
                    .next_context
                    .checked_add(1)
                    .ok_or(CoreError::BudgetUnavailable)?;
                // This generation follows the live mission context. Unit
                // assignment reset epochs belong to a separate lifecycle.
                let scope = FeedbackScope {
                    mission: order.key(),
                    owner: order.recipient,
                    owner_epoch: self.next_context,
                };
                self.live.insert(
                    platoon.platoon,
                    LiveFeedback {
                        scope,
                        adapter: OperationsFeedback::new(scope, Default::default())?,
                        target_losses: EvidenceBook::default(),
                    },
                );
            }
            let live = self.live.get_mut(&platoon.platoon).unwrap();
            let report = record
                .reports
                .iter()
                .filter(|report| report.mission == order.key())
                .max_by_key(|report| report.status.terminal())
                .map(|report| ObservedReport {
                    // A single selected report per mission per actor sample.
                    // Polling the same sample repeats the same sequence.
                    source: ReportSource {
                        scope: live.scope,
                        observed_at: record.tick,
                        sequence: record.tick.0,
                    },
                    report: report.clone(),
                });
            let terminal = report.as_ref().and_then(|source| {
                record.closures.iter().find(|closure| {
                    closure.mission == order.key()
                        && closure.status == source.report.status
                        && Some(closure.reason) == source.report.terminal_reason
                })
            });
            let binding = bindings
                .get(&platoon.platoon)
                .filter(|binding| binding.mission == order.key());
            let delivery = binding
                .and_then(|binding| project_delivery(snapshot, platoon.platoon, binding, delivery, committed_work_continuity));
            let protection_needed = order.kind == MissionKind::Defend && order.target.is_some();
            if let Some(target) = order.target {
                for event in record
                    .feedback
                    .destructions
                    .iter()
                    .filter(|event| event.victim == target && event.tick >= order.issued)
                {
                    live.target_losses
                        .ingest(std::slice::from_ref(event), snapshot);
                }
            }
            let target_status = match order.target {
                None => TargetObservation::NotRequired,
                Some(target) if live.target_losses.get(target).is_some() => {
                    TargetObservation::Destroyed
                }
                Some(target)
                    if snapshot.own(target).is_some_and(|unit| unit.health > 0.)
                        || snapshot.contacts.iter().any(|contact| {
                            contact.id == target
                                && contact.identity.is_some()
                                && contact.health_fraction.is_none_or(|health| health > 0.)
                        }) =>
                {
                    TargetObservation::Present
                }
                _ => TargetObservation::Unknown,
            };
            let held_units = decision
                .assignments
                .iter()
                .filter(|assignment| {
                    assignment.platoon == Some(platoon.platoon)
                        && matches!(
                            assignment.state,
                            TeamAssignmentState::Assigned | TeamAssignmentState::Transferring
                        )
                })
                .count();
            let evaluated = live.adapter.evaluate(FeedbackInput {
                now: snapshot.tick,
                order,
                owner_epoch: live.scope.owner_epoch,
                score: f64::from(order.priority),
                target: ObservedTarget {
                    target: order.target,
                    observed_at: snapshot.tick,
                    status: target_status,
                },
                protection_needed,
                useful_commitment: false,
                held_units,
                // Opening production reservations belong to the Quartermaster.
                held_resources: ResourceAmount::default(),
                report: report.as_ref(),
                terminal,
                binding,
                delivery: delivery.as_ref(),
                cancel_dispatch: None,
                cancel_ack: None,
                candidates,
            })?;
            output.insert(platoon.platoon, evaluated);
        }
        Ok(output)
    }
}

fn project_delivery(
    snapshot: &ActorSnapshot,
    platoon: PlatoonId,
    binding: &DemandBinding,
    facts: &[CapabilityDeliveryFact],
    committed_work_continuity: bool,
) -> Option<ObservedDelivery> {
    facts
        .iter()
        .filter(|fact| {
            fact.side == snapshot.side
                && fact.observed_at == snapshot.tick
                && fact.platoon == platoon
                && fact.binding.request == binding.request
                && fact.binding.revision == binding.revision
                && fact.binding.mission == binding.mission
                && fact.binding.requester == binding.requester
                && fact.binding.epoch == binding.epoch
                && fact.binding.authorization == binding.authorization
                && fact.binding.issued == binding.issued
                && (fact.deadline == binding.expires
                    || (committed_work_continuity && fact.deadline < binding.expires))
                && fact.binding_current
        })
        .filter_map(|fact| {
            let (rank, outcome) = match fact.disposition {
                CapabilityDeliveryDisposition::Arrived if fact.ready_for_request => {
                    (3, DeliveryOutcome::Arrived)
                }
                CapabilityDeliveryDisposition::Diverted => (1, DeliveryOutcome::Diverted),
                CapabilityDeliveryDisposition::Lost => (0, DeliveryOutcome::Lost),
                _ => (2, DeliveryOutcome::Pending),
            };
            let product = fact.release.map(|release| DeliveryProduct {
                job: release.job,
                producer: release.producer,
                unit: release.product,
                native_sequence: release.sequence,
                released_at: release.tick,
                arrived_at: fact.assembly.as_ref().map(|assembly| assembly.tick),
            });
            if outcome == DeliveryOutcome::Arrived
                && (fact.observed_at >= binding.expires
                    || product.is_none_or(|product| product.arrived_at.is_none()))
            {
                return None;
            }
            Some((
                (rank, fact.contribution.is_some(), fact.job),
                ObservedDelivery {
                    binding: binding.clone(),
                    observed_at: fact.observed_at,
                    sequence: fact.observed_at.0,
                    outcome,
                    product,
                },
            ))
        })
        .max_by_key(|(key, _)| *key)
        .map(|(_, delivery)| delivery)
}
