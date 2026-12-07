//! Opt-in OpeningHost delivery evidence. State is scoped to bounded factory work.
use super::*;
use crate::opening::capability_delivery_facts::*;
use crate::opening::operations_feedback::{DeferReason, FeedbackDecision, FeedbackResponse};
use ach_core::team::TeamDecision;

const CAPTURE_LIMIT: usize = 256;
const SOURCE_CAPTURE_LIMIT: usize = 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObservedDeliveryReport {
    pub deliveries: Vec<CapabilityDeliveryFact>,
    pub feedback: Vec<ObservedDeliveryFeedback>,
    pub truncated: bool,
    pub native_launch_capture_available: bool,
    pub native_launches_truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_trace: Option<OperationsDeliverySourceTrace>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub surplus_reserve: Vec<SurplusReserveRelease>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SurplusReserveRelease {
    pub job: JobId,
    pub unit: UnitId,
    pub mission: MissionKey,
    pub tick: Tick,
}

/// Source-grounding wire. Capture is passive and uses the actor's observation
/// tick, with source timestamps retained inside each lifecycle record.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OperationsDeliverySourceTrace {
    pub schema: String,
    pub evidence_class: String,
    pub last_tick: Tick,
    pub overflow: bool,
    pub events: Vec<OperationsDeliverySourceEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OperationsDeliverySourceEvent {
    pub tick: Tick,
    pub kind: String,
    pub fact: serde_json::Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObservedDeliveryFeedback {
    pub tick: Tick,
    pub platoon: PlatoonId,
    pub decision: FeedbackDecision,
    pub defers_new_admission: bool,
}

#[derive(Clone)]
struct TrackedTransfer {
    scope: DeliveryScope,
    tick: Tick,
    cancel: Option<(Tick, CommandProposal)>,
    clear: Option<(Tick, CommandProposal)>,
    cancel_ack: Option<DeliveryResetAck>,
    clear_ack: Option<DeliveryResetAck>,
}

#[derive(Clone, Default)]
pub(super) struct ObservedDeliveryRuntime {
    multiwave: bool,
    reuse_surplus_reserve: bool,
    poll_operations_on_surplus: bool,
    transfers: BTreeMap<UnitId, TrackedTransfer>,
    arrivals: BTreeMap<UnitId, DeliveryAssembly>,
    ready: BTreeMap<UnitId, Option<MissionKey>>,
    pub(super) latest: BTreeMap<JobId, CapabilityDeliveryFact>,
    deliveries: Vec<CapabilityDeliveryFact>,
    feedback: Vec<ObservedDeliveryFeedback>,
    deferred: BTreeSet<MissionKey>,
    truncated: bool,
    native_launches_truncated: bool,
    source_events: Vec<OperationsDeliverySourceEvent>,
    source_keys: BTreeSet<String>,
    post_effect_reported: BTreeSet<JobId>,
    surplus_reserve: BTreeMap<JobId, SurplusReserveRelease>,
    source_tick: Tick,
    source_truncated: bool,
}

impl ObservedDeliveryRuntime {
    pub(super) fn report(&self) -> ObservedDeliveryReport {
        ObservedDeliveryReport {
            deliveries: self.deliveries.clone(),
            feedback: self.feedback.clone(),
            truncated: self.truncated,
            native_launch_capture_available: cfg!(ach_minibar_weapon_launch_capture),
            native_launches_truncated: self.native_launches_truncated,
            source_trace: Some(OperationsDeliverySourceTrace {
                schema: if self.multiwave { "operations-delivery-v2" } else { "operations-delivery-v1" }.into(),
                evidence_class: "opening_host_source".into(),
                last_tick: self.source_tick,
                overflow: self.source_truncated || self.native_launches_truncated,
                events: self.source_events.clone(),
            }),
            surplus_reserve: self.surplus_reserve.values().cloned().collect(),
        }
    }

    pub(super) fn source_event(
        &mut self,
        tick: Tick,
        kind: &str,
        key: String,
        fact: serde_json::Value,
    ) {
        self.source_tick = self.source_tick.max(tick);
        if self.source_keys.contains(&key) {
            return;
        }
        let source_limit = if self.multiwave { 4096 } else { SOURCE_CAPTURE_LIMIT };
        if self.source_events.len() == source_limit {
            self.source_truncated = true;
            return;
        }
        self.source_keys.insert(key);
        self.source_events.push(OperationsDeliverySourceEvent {
            tick,
            kind: kind.into(),
            fact,
        });
    }

    pub(super) fn ready_for(&self, unit: UnitId, mission: MissionKey) -> bool {
        self.ready.get(&unit) == Some(&Some(mission))
    }

    pub(super) fn released_as_surplus(&self, job: JobId) -> bool {
        self.surplus_reserve.contains_key(&job)
    }

    pub(super) fn fulfilled(&self, binding: &supply::DemandBinding) -> bool {
        self.latest
            .values()
            .any(|fact| (if self.multiwave {
                committed_request(&fact.binding, binding)
            } else {
                fact.binding == *binding
            }) && fact.ready_for_request)
    }

    pub(super) fn committed_live(&self, binding: &supply::DemandBinding, request: Option<&RequestState>) -> bool {
        if !self.multiwave {
            return true;
        }
        request.is_some_and(|request| {
            !request.demand.canceled
                && (request.demand.unmet_source_value > 0. || self.fulfilled(binding))
                && committed_request(binding, &request.demand.binding)
                && self.source_tick < binding.expires.min(request.demand.binding.expires)
        })
    }

    pub(super) fn continuity_enabled(&self) -> bool {
        self.multiwave
    }

    fn track_commands(
        &mut self,
        now: Tick,
        feedback: &AdapterFeedback,
        commands: &[CommandProposal],
    ) {
        for transfer in self.transfers.values_mut() {
            for (proposal, stored) in [
                (&transfer.cancel, &mut transfer.cancel_ack),
                (&transfer.clear, &mut transfer.clear_ack),
            ] {
                if let Some((issued_at, proposal)) = proposal
                    && let Some(result) =
                        feedback.commands.iter().find(|r| r.proposal == proposal.id)
                    && stored.is_none()
                {
                    *stored = Some(DeliveryResetAck {
                        proposal: proposal.clone(),
                        result: result.clone(),
                        issued_at: *issued_at,
                        observed_at: now,
                    });
                }
            }
        }
        for command in commands {
            let Some(transfer) = self.transfers.get_mut(&command.command.unit()) else {
                continue;
            };
            if command.mission.is_some()
                || command.owner != transfer.scope.owner
                || command.epoch != transfer.scope.epoch
            {
                continue;
            }
            let slot = match command.command {
                CoreCommand::CancelOrders { .. } => &mut transfer.cancel,
                CoreCommand::SetFireTarget { target: None, .. } => &mut transfer.clear,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Some((now, command.clone()));
            }
        }
    }

    fn observe(
        &mut self,
        runtime: &CapabilitySupplyRuntime,
        host: &OpeningHost,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        decision: &TeamDecision,
        commands: &[CommandProposal],
    ) {
        self.source_tick = s.tick;
        for work in runtime.work.values() {
            let row = &work.row;
            let Some(job) = host.bridge.job(row.job) else {
                continue;
            };
            let spent = job.spent();
            if job.progress() >= 1.0
                && spent == row.offer.cost
                && spent != ResourceAmount::default()
            {
                let key = row.job.0;
                self.source_event(
                    s.tick,
                    "payment",
                    format!("payment:{key}"),
                    serde_json::json!({
                        "job": row.job, "producer": row.offer.key.producer, "spent": spent,
                    }),
                );
                if let Some(product) = job.frame() {
                    self.source_event(
                        s.tick,
                        "production",
                        format!("production:{key}"),
                        serde_json::json!({
                            "job": row.job, "producer": row.offer.key.producer, "product": product,
                            "definition": row.offer.key.definition,
                        }),
                    );
                }
            }
        }
        let missions = host.team.missions();
        let released: BTreeMap<_, _> = runtime
            .work
            .values()
            .filter_map(|work| {
                let job = host.bridge.job(work.row.job)?;
                let release =
                    DeliveryRelease::from_factory_job(host.side, work.row.sequence?, job)?;
                (!self.released_as_surplus(work.row.job))
                    .then_some((release.product, (work, release)))
            })
            .collect();
        self.transfers.retain(|unit, _| released.contains_key(unit));
        for transfer in &decision.transfers {
            let (Some(platoon), Some(_)) = (transfer.to, released.get(&transfer.unit)) else {
                continue;
            };
            if let Some((_, order, _, _)) = missions.iter().find(|row| row.0 == platoon) {
                self.arrivals.remove(&transfer.unit);
                self.ready.remove(&transfer.unit);
                self.transfers.insert(
                    transfer.unit,
                    TrackedTransfer {
                        scope: DeliveryScope {
                            unit: transfer.unit,
                            platoon,
                            mission: order.key(),
                            owner: transfer.new_owner,
                            epoch: transfer.new_epoch,
                        },
                        tick: transfer.tick,
                        cancel: None,
                        clear: None,
                        cancel_ack: None,
                        clear_ack: None,
                    },
                );
            }
        }
        self.track_commands(s.tick, feedback, commands);
        self.ready.retain(|unit, _| released.contains_key(unit));
        for (unit, (work, release)) in released {
            let assignment = host.team.assignments().assignment(unit);
            let transfer = self.transfers.get(&unit).cloned();
            let (membership, mission, acks) = match (assignment, transfer.as_ref()) {
                (Some(Some(platoon)), Some(transfer))
                    if platoon == transfer.scope.platoon
                        && host
                            .team
                            .assignments()
                            .controller_platoon(transfer.scope.owner)
                            == Some(Some(platoon)) =>
                {
                    let reset_proposals = [
                        transfer.cancel.as_ref().map_or(ProposalId(0), |p| p.1.id),
                        transfer.clear.as_ref().map_or(ProposalId(0), |p| p.1.id),
                    ];
                    let mission = missions
                        .iter()
                        .find(|row| row.0 == platoon && !row.2.terminal())
                        .map(|(_, order, _, _)| DeliveryMission {
                            platoon,
                            mission: order.key(),
                            owner: transfer.scope.owner,
                            issued_at: order.issued,
                            expires: order.expires.min(order.deadline),
                            assembly: host.team.opening_assembly_region(platoon),
                            objective: Some(order.region),
                        });
                    let acks = transfer
                        .cancel_ack
                        .clone()
                        .zip(transfer.clear_ack.clone())
                        .map(|(cancel, clear)| [cancel, clear]);
                    (
                        DeliveryMembership::Assigned {
                            scope: transfer.scope,
                            assigned_at: transfer.tick,
                            reset_complete: host.team.opening_member_ready(unit),
                            reset_proposals,
                        },
                        mission,
                        acks,
                    )
                }
                (Some(None), _) => (DeliveryMembership::Reserve, None, None),
                (None, _) => (DeliveryMembership::Unenrolled, None, None),
                _ => (DeliveryMembership::Unknown, None, None),
            };
            let binding = &work.row.binding;
            let request = runtime.requests.get(&(work.row.platoon, binding.mission));
            let current_binding = if self.multiwave {
                request.filter(|_| self.committed_live(binding, request) && missions.iter().any(|(platoon, order, status, _)| {
                    *platoon == work.row.platoon && !status.terminal() && order.key() == binding.mission
                        && order.issued <= s.tick && s.tick < order.expires.min(order.deadline)
                }))
                    .map(|request| &request.demand.binding)
            } else if self.ready_for(unit, binding.mission) {
                Some(binding)
            } else {
                request
                    .filter(|request| !request.demand.canceled || self.fulfilled(binding))
                    .map(|request| &request.demand.binding)
            };
            let native_effect = host
                .delivery_native_effects
                .iter()
                .find(|effect| {
                    effect.source == unit
                        && effect.tick == s.tick
                        && s.contacts.iter().any(|entry| {
                            entry.id == effect.target
                                && entry.current()
                                && entry.identity.is_some()
                                && entry.age_seconds == 0.
                                && mission
                                    .and_then(|m| m.objective)
                                    .is_some_and(|region| region.contains(entry.position))
                        })
                })
                .copied();
            let fact = observe_capability_delivery(CapabilityDeliveryInput {
                committed_work_continuity: self.multiwave,
                snapshot: s,
                roster: host.team.roster(),
                binding,
                current_binding,
                platoon: work.row.platoon,
                job: work.row.job,
                producer: release.producer,
                native_sequence: work.row.sequence,
                expected_product: Some(unit),
                definition: &work.row.offer.key.definition,
                release: Some(release),
                membership,
                mission,
                reset_acknowledgements: acks.as_ref(),
                prior_arrival: self.arrivals.get(&unit).copied(),
                native_effect,
                own_losses: &runtime.losses,
                products: &runtime.products,
            });
            self.source_event(
                s.tick,
                "release",
                format!("release:{}", release.job.0),
                serde_json::json!(release),
            );
            if let (Some(acks), Some(handoff)) = (&fact.reset_acknowledgements, fact.handoff_at) {
                let owner_platoon = match fact.membership {
                    DeliveryMembership::Assigned { scope, .. } => host
                        .team
                        .assignments()
                        .controller_platoon(scope.owner)
                        .flatten(),
                    _ => None,
                };
                self.source_event(
                    s.tick,
                    "join",
                    format!("join:{}:{}", unit.0, handoff.0),
                    serde_json::json!({
                        "job": fact.job, "binding": fact.binding, "membership": fact.membership,
                        "handoff": handoff, "acks": acks, "owner_platoon": owner_platoon,
                    }),
                );
            }
            if let Some(assembly) = &fact.assembly {
                let mut arrival = serde_json::json!({
                    "job": fact.job, "assembly": assembly, "timing": fact.arrival,
                    "ready_for_request": fact.ready_for_request, "binding": fact.binding, "deadline": fact.deadline,
                });
                if self.multiwave && let Some(request) = request {
                    arrival["live_request"] = serde_json::json!({
                        "binding": request.demand.binding,
                        "canceled": request.demand.canceled,
                        "shortfall": request.demand.unmet_source_value,
                        "fulfilled": self.fulfilled(binding),
                    });
                }
                self.source_event(s.tick, "arrival", format!("arrival:{}:{}", unit.0, assembly.scope.epoch), arrival);
            }
            if let Some(contribution) = &fact.contribution {
                self.source_event(
                    s.tick,
                    "effect",
                    format!("effect:{}", fact.job.0),
                    serde_json::json!({
                        "job": fact.job, "contribution": contribution,
                    }),
                );
            }
            if let Some(arrival) = fact.assembly {
                self.arrivals.insert(unit, arrival);
            }
            // An observed on-time contribution remains credited after the
            // achieved request closes, while its mission and unit scope live.
            let prior = self.ready.get(&unit).copied().flatten();
            let still_assigned = mission.is_some_and(|m| Some(m.mission) == prior)
                && transfer.as_ref().is_some_and(|event| {
                    host.team.roster().token(unit).is_some_and(|token| {
                        token.owner == event.scope.owner && token.epoch == event.scope.epoch
                    })
                })
                && fact.loss == DeliveryLoss::Present
                && host.team.opening_member_ready(unit);
            self.ready.insert(
                unit,
                if fact.ready_for_request {
                    Some(binding.mission)
                } else if !self.multiwave {
                    prior.filter(|_| still_assigned)
                } else {
                    None
                },
            );
            let changed = self.latest.get(&fact.job).is_none_or(|previous| {
                previous.disposition != fact.disposition
                    || previous.arrival != fact.arrival
                    || previous.handoff_at != fact.handoff_at
                    || previous.ready_for_request != fact.ready_for_request
            });
            // Surrendering unassigned work permanently ends its original delivery
            // chain. New assignments go through the ordinary roster and reset path.
            if self.reuse_surplus_reserve && !self.multiwave
                && transfer.is_none()
                && fact.membership == DeliveryMembership::Reserve
                && fact.disposition == CapabilityDeliveryDisposition::HistoricalBinding
                && fact.release_timely == Some(true)
                && !fact.deadline_elapsed
                && host.team.opening_member_ready(unit)
                && request.is_some_and(|r| {
                    r.demand.binding.request == binding.request
                        && r.demand.canceled
                        && r.raw == Some(0.)
                })
                && s.own(unit)
                    .is_some_and(|u| u.active && u.health.is_finite() && u.health > 0.)
                && host.operations.as_ref().is_some_and(|op| {
                    op.defense_confirmed_satisfied(&host.team, s, work.row.platoon, binding.mission)
                })
            {
                self.ready.remove(&unit);
                self.surplus_reserve.insert(
                    fact.job,
                    SurplusReserveRelease {
                        job: fact.job,
                        unit,
                        mission: binding.mission,
                        tick: s.tick,
                    },
                );
            }
            let first_contribution = fact.contribution.is_some()
                && !self
                    .deliveries
                    .iter()
                    .any(|entry| entry.job == fact.job && entry.contribution.is_some());
            if changed || first_contribution {
                if self.deliveries.len() < self.record_limit() {
                    self.deliveries.push(fact.clone());
                } else {
                    self.truncated = true;
                }
            }
            self.latest.insert(fact.job, fact);
        }
        self.native_launches_truncated |= host.delivery_native_truncated;
    }

    fn record_limit(&self) -> usize {
        if self.multiwave { 1024 } else { CAPTURE_LIMIT }
    }
}

impl CapabilitySupplyRuntime {
    pub(super) fn recent_operations_feedback(&self, now: Tick) -> (bool, bool) {
        let Some(delivery) = &self.observed_delivery else {
            return (false, false);
        };
        let arrived = delivery.arrivals.values().any(|arrival| {
            delivery.ready_for(arrival.scope.unit, arrival.scope.mission)
                && now.0.saturating_sub(arrival.tick.0) < 30
        });
        let at_risk = !delivery.deferred.is_empty();
        (arrived, at_risk)
    }

    pub(in crate::opening::runner) fn with_observed_delivery(mut self, enabled: bool) -> Self {
        self.observed_delivery = enabled.then(ObservedDeliveryRuntime::default);
        self
    }

    pub(in crate::opening::runner) fn with_multiwave_delivery(mut self, enabled: bool) -> Self {
        if let Some(delivery) = &mut self.observed_delivery {
            delivery.multiwave = enabled;
        }
        self
    }

    pub(in crate::opening::runner) fn with_surplus_reuse(mut self, enabled: bool) -> Self {
        if let Some(delivery) = &mut self.observed_delivery {
            delivery.reuse_surplus_reserve = enabled;
        }
        self
    }

    pub(in crate::opening::runner) fn with_surplus_operations_poll(
        mut self,
        enabled: bool,
    ) -> Self {
        if let Some(delivery) = &mut self.observed_delivery {
            delivery.poll_operations_on_surplus = enabled;
        }
        self
    }
    pub(super) fn request_allowed(&self, mission: MissionKey) -> bool {
        self.observed_delivery
            .as_ref()
            .is_none_or(|delivery| !delivery.deferred.contains(&mission))
    }
}

impl OpeningHost {
    pub(in crate::opening::runner) fn capture_operations_source(
        &mut self,
        s: &ActorSnapshot,
        decisions: &[DecisionEvent],
    ) {
        use crate::opening::operations_candidates::EvidenceClass;
        use ach_core::operations_ranking::ObjectiveKind;
        let (Some(operations), Some(trace)) = (
            &self.operations,
            self.capability_supply
                .as_mut()
                .and_then(|runtime| runtime.observed_delivery.as_mut()),
        ) else {
            return;
        };
        if trace.source_truncated {
            return;
        }
        let missions: Vec<_> = self
            .team
            .missions()
            .into_iter()
            .filter(|(id, order, status, _)| {
                !operations.is_construction_guard(*id)
                    && !status.terminal()
                    && matches!(order.kind, MissionKind::Defend | MissionKind::Raid)
            })
            .collect();
        if !s.tick.0.is_multiple_of(30)
            && !trace.source_events.is_empty()
            && !decisions.iter().any(|d| {
                matches!(
                    d.event.as_str(),
                    "opening_mission_created"
                        | "opening_learned_operations"
                        | "opening_scout_assigned"
                )
            })
            && missions.iter().all(|(_, order, ..)| {
                trace
                    .source_keys
                    .contains(&format!("mission:{}:{}", order.id.0, order.revision))
            })
        {
            return;
        }
        let Ok(report) = operations.project_candidates(&self.team, s) else {
            return;
        };
        let mut objectives = BTreeMap::new();
        for candidate in report.candidates {
            let source = candidate.source;
            let (front, evidence) = match (source.kind, source.evidence) {
                (ObjectiveKind::DefendAsset, EvidenceClass::OwnObserved) => {
                    ("defend", "identified")
                }
                (ObjectiveKind::Raid, EvidenceClass::CurrentIdentified) => ("raid", "identified"),
                (ObjectiveKind::Recon, EvidenceClass::CurrentAnonymous) => ("recon", "anonymous"),
                (ObjectiveKind::Recon, EvidenceClass::PublicPrior) => ("recon", "survey"),
                (ObjectiveKind::Recon, _) => ("recon", "uncertain"),
                _ => continue,
            };
            let objective = source.objective.0.to_string();
            let target = source.source.entity().filter(|_| front != "recon");
            if let Some(unit) = target {
                objectives.insert((front, unit), objective.clone());
            }
            trace.source_event(
                s.tick,
                "candidate",
                format!("candidate:{objective}"),
                serde_json::json!({
                    "objective": objective, "front": front,
                    "target": target, "evidence": evidence,
                }),
            );
        }
        for (platoon, order, _, _) in missions {
            let front = match order.kind {
                MissionKind::Defend => "defend",
                MissionKind::Raid => "raid",
                _ => continue,
            };
            if let Some(objective) = order
                .target
                .and_then(|target| objectives.get(&(front, target)))
            {
                trace.source_event(
                    s.tick,
                    "mission",
                    format!("mission:{}:{}", order.id.0, order.revision),
                    serde_json::json!({
                        "objective": objective, "order": order, "platoon": platoon,
                    }),
                );
            }
        }
        for row in decisions
            .iter()
            .filter(|row| row.event == "opening_learned_operations")
        {
            if let Ok(decision) = serde_json::from_str::<
                ach_core::operations_policy::OperationsPolicyDecision,
            >(&row.detail)
            {
                let mut fact = serde_json::json!(decision);
                fact["applies_override"] = (decision.action != decision.teacher_action).into();
                trace.source_event(
                    s.tick,
                    "policy",
                    format!("policy:{}", s.tick.0),
                    fact,
                );
            }
        }
    }

    pub(in crate::opening::runner) fn observe_purchased_delivery(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
        decision: &TeamDecision,
        commands: &[CommandProposal],
    ) -> Result<(), AdapterError> {
        let Some(mut runtime) = self.capability_supply.take() else {
            return Ok(());
        };
        let Some(mut delivery) = runtime.observed_delivery.take() else {
            self.capability_supply = Some(runtime);
            return Ok(());
        };
        let previous_surplus = delivery.surplus_reserve.len();
        delivery.observe(&runtime, self, s, feedback, decision, commands);
        let result = (|| {
            if let Some(operations) = &mut self.operations {
                if delivery.poll_operations_on_surplus
                    && delivery.surplus_reserve.len() > previous_surplus
                {
                    operations.request_surplus_poll(s.tick);
                }
                operations.set_observed_supply_readiness(delivery.ready.clone());
                let bound_missions = runtime
                    .work
                    .values()
                    .filter(|work| !delivery.released_as_surplus(work.row.job))
                    .filter(|work| {
                        !matches!(
                            work.row.state,
                            CapabilityWorkState::Unsubmitted
                                | CapabilityWorkState::RetiredUnsubmitted
                                | CapabilityWorkState::Lost
                        )
                    })
                    .filter_map(|work| {
                        let unit = work
                            .row
                            .product
                            .or_else(|| self.bridge.job(work.row.job).and_then(|j| j.frame()))?;
                        let historical = delivery.latest.get(&work.row.job).is_some_and(|fact| {
                            fact.disposition == CapabilityDeliveryDisposition::HistoricalBinding
                        });
                        Some((
                            unit,
                            crate::opening::ObservedSupplyBinding {
                                mission: work.row.binding.mission,
                                historical,
                            },
                        ))
                    })
                    .collect();
                operations.set_bound_supply_missions(bound_missions);
                let effected_jobs: BTreeSet<JobId> = delivery
                    .source_events
                    .iter()
                    .filter(|event| event.kind == "effect")
                    .filter_map(|event| event.fact["job"].as_u64().map(JobId))
                    .collect();
                let bindings: BTreeMap<PlatoonId, supply::DemandBinding> = self
                    .team
                    .missions()
                    .into_iter()
                    .filter(|(_, _, status, _)| !status.terminal())
                    .filter_map(|(platoon, order, _, _)| {
                        if self.delivery_feedback.schema3_committed_continuity() {
                            return runtime.requests.get(&(platoon, order.key()))
                                .filter(|request| !request.demand.canceled
                                    && (request.demand.unmet_source_value > 0.
                                        || delivery.fulfilled(&request.demand.binding))
                                    && s.tick < request.demand.binding.expires)
                                .map(|request| (platoon, request.demand.binding.clone()));
                        }
                        let prior = self.delivery_feedback.current_binding(platoon, order.key());
                        let binding_compatible = |b: &supply::DemandBinding| {
                            prior.is_none_or(|p| {
                                b.request == p.request
                                    && b.requester == p.requester
                                    && b.epoch == p.epoch
                                    && b.authorization == p.authorization
                                    && b.issued == p.issued
                                    && b.revision >= p.revision
                                    && b.expires <= p.expires
                            })
                        };
                        let arrived_binding = delivery
                            .latest
                            .values()
                            .filter(|fact| {
                                fact.platoon == platoon
                                    && fact.binding.mission == order.key()
                                    && fact.ready_for_request
                                    && fact.binding_current
                                    && fact.observed_at < fact.binding.expires
                                    && binding_compatible(&fact.binding)
                            })
                            .max_by_key(|fact| {
                                (
                                    fact.binding.revision,
                                    !delivery.post_effect_reported.contains(&fact.job),
                                    effected_jobs.contains(&fact.job),
                                    fact.contribution.is_some(),
                                    fact.job.0,
                                )
                            })
                            .map(|fact| fact.binding.clone());
                        let active_binding = arrived_binding.or_else(|| {
                            delivery
                                .latest
                                .values()
                                .filter(|fact| {
                                    fact.platoon == platoon
                                        && fact.binding.mission == order.key()
                                        && fact.binding_current
                                        && binding_compatible(&fact.binding)
                                })
                                .max_by_key(|fact| (fact.binding.revision, fact.job.0))
                                .map(|fact| fact.binding.clone())
                        });
                        active_binding
                            .or_else(|| {
                                runtime
                                    .requests
                                    .get(&(platoon, order.key()))
                                    .filter(|request| {
                                        (!request.demand.canceled
                                            || delivery.fulfilled(&request.demand.binding))
                                            && binding_compatible(&request.demand.binding)
                                    })
                                    .map(|request| request.demand.binding.clone())
                            })
                            .map(|binding| (platoon, binding))
                    })
                    .collect();
                let facts: Vec<_> = delivery.latest.values().cloned().collect();
                let candidates = operations.plan_candidates_for_feedback(&self.team, s);
                let decisions = self.delivery_feedback.observe(
                    s,
                    decision,
                    operations,
                    &bindings,
                    &facts,
                    &candidates,
                    delivery.multiwave,
                )?;
                delivery.deferred = decisions
                    .values()
                    .filter_map(|decision| {
                        matches!(decision.response, FeedbackResponse::ReconOrDefer(reason)
                            if reason != DeferReason::ReportUnknown)
                        .then_some(decision.current.mission)
                    })
                    .collect();
                for (platoon, decision) in decisions {
                    let previous = delivery.feedback.iter().rev().find(|entry| {
                        entry.platoon == platoon
                            && entry.decision.current.mission == decision.current.mission
                    });
                    let new_report_state =
                        decision.sequenced_report.as_ref().is_some_and(|report| {
                            previous
                                .and_then(|entry| entry.decision.sequenced_report.as_ref())
                                .is_none_or(|old| {
                                    old.report.status != report.report.status
                                        || old.report.feasibility != report.report.feasibility
                                        || old.report.blocker != report.report.blocker
                                        || old.report.terminal_reason
                                            != report.report.terminal_reason
                                })
                        });
                    let significant = new_report_state
                        || previous
                            .is_none_or(|entry| entry.decision.response != decision.response)
                        || (decision.sequenced_report.is_some()
                            && facts
                                .iter()
                                .any(|fact| fact.platoon == platoon && fact.contribution.is_some()))
                        || decision.delivery.as_ref().is_some_and(|fact| {
                            matches!(
                                fact.outcome,
                                crate::opening::operations_feedback::DeliveryOutcome::Arrived
                            ) && fact
                                .product
                                .is_some_and(|product| product.arrived_at == Some(s.tick))
                        });
                    let first_post_effect = decision
                        .sequenced_report
                        .as_ref()
                        .zip(decision.delivery.as_ref().and_then(|value| value.product))
                        .is_some_and(|(report, product)| {
                            delivery.source_events.iter().any(|event| {
                                event.kind == "effect"
                                    && event.tick < report.observed_at
                                    && event.fact["job"].as_u64() == Some(product.job.0)
                            }) && delivery.post_effect_reported.insert(product.job)
                        });
                    if significant || first_post_effect {
                        // Construction guards remain in runtime feedback. They
                        // have no registered mission in the paid-delivery trace.
                        if !operations.is_construction_guard(platoon) {
                            if let Some(report) = &decision.sequenced_report {
                                delivery.source_event(
                                    s.tick,
                                    "report",
                                    format!(
                                        "report:{}:{}:{}",
                                        platoon.0, decision.current.mission.revision, report.sequence
                                    ),
                                    serde_json::json!({
                                        "platoon": platoon, "scope": decision.current, "report": report,
                                        "source": decision.report_source,
                                    }),
                                );
                            }
                            if decision.sequenced_report.is_some() || decision.report_source.is_none() {
                                delivery.source_event(
                                    s.tick,
                                    "decision",
                                    format!("decision:{}:{}", platoon.0, s.tick.0),
                                    serde_json::json!({
                                        "platoon": platoon, "decision": decision,
                                    }),
                                );
                            }
                        }
                        if delivery.feedback.len() < delivery.record_limit() {
                            delivery.feedback.push(ObservedDeliveryFeedback {
                                tick: s.tick,
                                platoon,
                                defers_new_admission: delivery
                                    .deferred
                                    .contains(&decision.current.mission),
                                decision,
                            });
                        } else {
                            delivery.truncated = true;
                        }
                    }
                }
            }
            Ok(())
        })();
        runtime.observed_delivery = Some(delivery);
        self.capability_supply = Some(runtime);
        result
    }
}
