//! Project live OpeningHost observations into the per-mission continuity adapter.

use super::super::{
    OpeningOperations,
    capability_delivery_facts::{CapabilityDeliveryDisposition, CapabilityDeliveryFact, committed_request},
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
use ach_core::{ActorSnapshot, CoreError, JobId, MissionKey, MissionKind, PlatoonId, ResourceAmount};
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
    schema3_committed_continuity: bool,
}

impl DeliveryFeedbackHost {
    pub(super) fn with_schema3_committed_continuity(mut self, enabled: bool) -> Self {
        self.schema3_committed_continuity = enabled;
        self
    }

    pub(super) fn schema3_committed_continuity(&self) -> bool {
        self.schema3_committed_continuity
    }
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
                let adapter = OperationsFeedback::new(scope, Default::default())?;
                let adapter = if self.schema3_committed_continuity {
                    adapter.with_committed_delivery_continuity()
                } else {
                    adapter
                };
                self.live.insert(
                    platoon.platoon,
                    LiveFeedback {
                        scope,
                        adapter,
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
            let preferred_job = self.schema3_committed_continuity.then(|| live.adapter.current_delivery()
                .and_then(|fact| fact.product.map(|product| product.job))).flatten();
            let delivery = binding
                .and_then(|binding| project_delivery(snapshot, platoon.platoon, binding, delivery,
                    committed_work_continuity, self.schema3_committed_continuity, preferred_job));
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
    schema3_committed_continuity: bool,
    preferred_job: Option<JobId>,
) -> Option<ObservedDelivery> {
    facts
        .iter()
        .filter(|fact| {
            fact.side == snapshot.side
                && fact.observed_at == snapshot.tick
                && fact.platoon == platoon
                && if schema3_committed_continuity {
                    committed_request(&fact.binding, binding)
                        && fact.deadline == fact.binding.expires.min(binding.expires)
                        && snapshot.tick < fact.deadline
                } else {
                    fact.binding.request == binding.request
                        && fact.binding.revision == binding.revision
                        && fact.binding.mission == binding.mission
                        && fact.binding.requester == binding.requester
                        && fact.binding.epoch == binding.epoch
                        && fact.binding.authorization == binding.authorization
                        && fact.binding.issued == binding.issued
                }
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
                (rank, !schema3_committed_continuity && fact.contribution.is_some(),
                    schema3_committed_continuity && preferred_job == Some(fact.job), fact.job),
                ObservedDelivery {
                    binding: if schema3_committed_continuity { fact.binding.clone() } else { binding.clone() },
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

#[cfg(test)]
mod schema3_projection_tests {
    use super::*;
    use crate::opening::capability_delivery_facts::{
        CapabilityDeliveryDisposition, CapabilityDeliveryFact, DeliveryArrival, DeliveryAssembly,
        DeliveryContribution, DeliveryEffectKind, DeliveryLoss, DeliveryMembership, DeliveryNativeEffect,
        DeliveryRelease, DeliveryScope,
    };
    use ach_core::{AuthorizationId, Contact, ControllerId, JobId, MissionId, Point2, Region, RequestId, Tick, UnitId, Visibility};
    use ach_core::opening::ConstructionId;

    #[test]
    fn only_schema3_projects_the_original_paid_binding_across_a_live_revision() {
        let snapshot = ActorSnapshot::empty(1, Tick(10), Point2::new(100., 100.));
        let mission = MissionKey { id: MissionId(2), revision: 1 };
        let admitted = DemandBinding { request: RequestId(3), revision: 3, mission,
            requester: ControllerId(4), epoch: 1, issued: Tick(1), expires: Tick(40),
            authorization: AuthorizationId(5) };
        let mut live = admitted.clone();
        live.revision = 5;
        live.expires = Tick(30);
        let unit = UnitId(21);
        let job = JobId(7);
        let scope = DeliveryScope { unit, platoon: PlatoonId(1), mission, owner: ControllerId(6), epoch: 2 };
        let fact = CapabilityDeliveryFact {
            side: 1, binding: admitted.clone(), platoon: PlatoonId(1), job, producer: UnitId(12),
            sequence: Some(17), expected_product: Some(unit), definition: "armpw".into(),
            observed_at: Tick(10), request_age_ticks: 9, deadline: Tick(30), deadline_elapsed: false,
            binding_current: true,
            release: Some(DeliveryRelease { side: 1, job, project: ConstructionId(8), producer: UnitId(12),
                sequence: 17, product: unit, tick: Tick(4) }),
            release_age_ticks: Some(6), release_timely: Some(true), membership: DeliveryMembership::Unknown,
            mission: None, reset_acknowledgements: None, handoff_at: None,
            assembly: Some(DeliveryAssembly { scope, tick: Tick(8),
                region: Region { center: Point2::new(5., 5.), radius: 10. }, position: Point2::new(5., 5.) }),
            arrival: DeliveryArrival::OnTime, loss: DeliveryLoss::Present,
            disposition: CapabilityDeliveryDisposition::Arrived, ready_for_request: true,
            native_effect: None, contribution: None,
        };
        let preferred = Some(job);
        assert!(project_delivery(&snapshot, PlatoonId(1), &live, &[fact.clone()], true, false, preferred).is_none());
        let projected = project_delivery(&snapshot, PlatoonId(1), &live, &[fact.clone()], true, true, preferred).unwrap();
        assert_eq!(projected.binding, admitted);
        assert_eq!(projected.product.unwrap().job, job);
        let mut other = fact.clone();
        other.job = JobId(8);
        other.release.as_mut().unwrap().job = other.job;
        other.contribution = Some(DeliveryContribution {
            native: DeliveryNativeEffect { event_sequence: 0, tick: Tick(10), source: unit,
                target: UnitId(22), kind: DeliveryEffectKind::Launch },
            pressure: Contact { id: UnitId(22), position: Point2::new(6., 6.), identity: None,
                health_fraction: None, visibility: Visibility::Radar, age_seconds: 0., position_error: 0. },
            objective: Region { center: Point2::new(5., 5.), radius: 10. },
        });
        assert_eq!(project_delivery(&snapshot, PlatoonId(1), &live, &[fact.clone(), other], true, true, preferred)
            .unwrap().product.unwrap().job, job);
        let mut canceled = fact.clone();
        canceled.binding_current = false;
        assert!(project_delivery(&snapshot, PlatoonId(1), &live, &[canceled], true, true, preferred).is_none());
        let mut expired = fact;
        expired.deadline = Tick(10);
        assert!(project_delivery(&snapshot, PlatoonId(1), &live, &[expired], true, true, preferred).is_none());
    }
}
