use super::*;
use ach_core::operations_continuity::ContinuityReason;
use ach_core::{
    AuthorizationId, MissionId, MissionStatus, Point2, Region, RequestId, TerminalReason,
};

fn scope() -> FeedbackScope {
    FeedbackScope {
        mission: MissionKey {
            id: MissionId(9),
            revision: 2,
        },
        owner: ControllerId(10),
        owner_epoch: 5,
    }
}

fn order() -> MissionOrder {
    let mut order = MissionOrder::new(
        scope().mission.id,
        scope().mission.revision,
        MissionKind::Raid,
        Tick(1),
        Tick(50),
        Region {
            center: Point2 { x: 0.0, z: 0.0 },
            radius: 10.0,
        },
    );
    order.recipient = scope().owner;
    order
}

fn input(order: &MissionOrder, now: u64) -> FeedbackInput<'_> {
    FeedbackInput {
        now: Tick(now),
        order,
        owner_epoch: scope().owner_epoch,
        score: 10.0,
        target: ObservedTarget {
            target: order.target,
            observed_at: Tick(now),
            status: if order.target.is_none() {
                TargetObservation::NotRequired
            } else {
                TargetObservation::Present
            },
        },
        protection_needed: false,
        useful_commitment: true,
        held_units: 3,
        held_resources: ResourceAmount {
            metal: 8.0,
            energy: 1.0,
        },
        report: None,
        terminal: None,
        binding: None,
        delivery: None,
        cancel_dispatch: None,
        cancel_ack: None,
        candidates: &[],
    }
}

fn report(sequence: u64, tick: u64, feasibility: Feasibility) -> ObservedReport {
    let mut report = MissionReport::status(scope().mission, MissionStatus::Active);
    report.feasibility = feasibility;
    ObservedReport {
        source: ReportSource {
            scope: scope(),
            observed_at: Tick(tick),
            sequence,
        },
        report,
    }
}

fn binding() -> DemandBinding {
    DemandBinding {
        request: RequestId(3),
        revision: 4,
        mission: scope().mission,
        requester: scope().owner,
        epoch: scope().owner_epoch,
        issued: Tick(2),
        expires: Tick(40),
        authorization: AuthorizationId(2),
    }
}

fn candidate(id: MissionId) -> PlanCandidate {
    PlanCandidate {
        mission_id: id,
        kind: MissionKind::Defend,
        score: 100.0,
        switch_cost: 0.0,
        emergency: true,
        protected_asset: None,
        feasibility: Feasibility::Feasible,
        expires: Tick(75),
        deadline: Tick(75),
    }
}

#[test]
fn schema3_continuity_keeps_the_original_paid_binding_under_a_live_newer_revision() {
    let order = order();
    let admitted = binding();
    let mut live = admitted.clone();
    live.revision += 2;
    live.expires = Tick(30);
    let delivery = ObservedDelivery {
        binding: admitted.clone(), observed_at: Tick(10), sequence: 2,
        outcome: DeliveryOutcome::Arrived,
        product: Some(DeliveryProduct { job: JobId(2), producer: UnitId(12), unit: UnitId(21),
            native_sequence: 17, released_at: Tick(4), arrived_at: Some(Tick(8)) }),
    };
    let mut poll = input(&order, 10);
    poll.binding = Some(&live);
    poll.delivery = Some(&delivery);

    let mut legacy = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let strict = legacy.evaluate(poll).unwrap();
    assert!(strict.delivery_rejected);
    assert!(strict.delivery.is_none());

    let mut schema3 = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap()
        .with_committed_delivery_continuity();
    let accepted = schema3.evaluate(poll).unwrap();
    assert!(!accepted.delivery_rejected);
    assert_eq!(accepted.binding, Some(live.clone()));
    assert_eq!(accepted.delivery, Some(delivery.clone()));

    // Schema 3 does not reuse a past fact without a current actor observation.
    poll.now = Tick(11);
    poll.delivery = None;
    let stale = schema3.evaluate(poll).unwrap();
    assert!(stale.delivery.is_none());

    // The host no longer supplies a current binding after cancellation.
    poll.now = Tick(12);
    poll.binding = None;
    let canceled = schema3.evaluate(poll).unwrap();
    assert!(canceled.delivery.is_none());
}

#[test]
fn schema3_continuity_rejects_unrelated_future_or_expired_bindings() {
    let order = order();
    let admitted = binding();
    let mut live = admitted.clone();
    live.revision += 1;
    live.expires = Tick(30);
    let delivery = ObservedDelivery {
        binding: admitted.clone(), observed_at: Tick(10), sequence: 2,
        outcome: DeliveryOutcome::Arrived,
        product: Some(DeliveryProduct { job: JobId(2), producer: UnitId(12), unit: UnitId(21),
            native_sequence: 17, released_at: Tick(4), arrived_at: Some(Tick(8)) }),
    };
    for (now, altered) in [
        (10, { let mut d = delivery.clone(); d.binding.request = RequestId(99); d }),
        (10, { let mut d = delivery.clone(); d.binding.revision = live.revision + 1; d }),
        (30, { let mut d = delivery.clone(); d.observed_at = live.expires; d }),
    ] {
        let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap()
            .with_committed_delivery_continuity();
        let mut poll = input(&order, now);
        poll.binding = Some(&live);
        poll.delivery = Some(&altered);
        let decision = feedback.evaluate(poll).unwrap();
        assert!(decision.delivery_rejected);
        assert!(decision.delivery.is_none());
    }
}

#[test]
fn successful_delivery_and_noisy_candidate_keep_useful_commitment() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let order = order();
    let binding = binding();
    let delivery = ObservedDelivery {
        binding: binding.clone(),
        observed_at: Tick(8),
        sequence: 2,
        outcome: DeliveryOutcome::Arrived,
        product: Some(DeliveryProduct {
            job: JobId(2),
            producer: UnitId(12),
            unit: UnitId((1 << 32) | 21),
            native_sequence: 17,
            released_at: Tick(4),
            arrived_at: Some(Tick(8)),
        }),
    };
    let success = report(7, 10, Feasibility::Feasible);
    let candidates = [candidate(MissionId(5))];
    let refusal = ObservedDelivery {
        binding: binding.clone(),
        observed_at: Tick(7),
        sequence: 1,
        outcome: DeliveryOutcome::Refused(SupplyReason::LifetimeMetal),
        product: None,
    };
    let mut blocked = input(&order, 7);
    blocked.binding = Some(&binding);
    blocked.delivery = Some(&refusal);
    assert_eq!(
        feedback.evaluate(blocked).unwrap().response,
        FeedbackResponse::ReconOrDefer(DeferReason::DeliveryRefused)
    );
    let mut poll = input(&order, 10);
    poll.useful_commitment = false;
    poll.binding = Some(&binding);
    poll.delivery = Some(&delivery);
    poll.report = Some(&success);
    poll.candidates = &candidates;
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::Continue(ContinueReason::DeliveryArrived)
    );
    assert_eq!(decision.report_source, Some(success.source));
    assert_eq!(decision.delivery, Some(delivery.clone()));

    let reordered = report(6, 11, Feasibility::Infeasible);
    poll.now = Tick(11);
    poll.delivery = None;
    poll.report = Some(&reordered);
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::Continue(ContinueReason::DeliveryArrived)
    );
    assert_eq!(decision.report_source, Some(success.source));
    assert_eq!(decision.delivery, Some(delivery));
    assert!(decision.report_rejected);
}

#[test]
fn real_blocker_proposes_revision_and_wrong_or_early_ack_keeps_barrier() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let order = order();
    let blocker = report(8, 10, Feasibility::Infeasible);
    let candidates = [candidate(scope().mission.id), candidate(MissionId(7))];
    let mut poll = input(&order, 10);
    poll.report = Some(&blocker);
    poll.candidates = &candidates;
    let proposed = feedback.evaluate(poll).unwrap();
    let FeedbackResponse::ProposedRevision { barrier_revision } = proposed.response else {
        panic!("expected revision proposal");
    };
    assert_eq!(proposed.report_source, Some(blocker.source));
    assert_eq!(
        proposed.continuity.reason,
        ContinuityReason::MissionInfeasible
    );

    let valid_ack = ObservedCancelAck {
        scope: scope(),
        barrier_revision,
        requested_at: Tick(11),
        observed_at: Tick(15),
    };
    let wrong_owner = ObservedCancelAck {
        scope: FeedbackScope {
            owner: ControllerId(11),
            ..scope()
        },
        ..valid_ack
    };
    let wrong_epoch = ObservedCancelAck {
        scope: FeedbackScope {
            owner_epoch: 4,
            ..scope()
        },
        ..valid_ack
    };
    let stale_revision = ObservedCancelAck {
        barrier_revision: barrier_revision - 1,
        ..valid_ack
    };
    let predated = ObservedCancelAck {
        requested_at: Tick(9),
        ..valid_ack
    };
    poll.report = None;
    poll.now = Tick(15);
    poll.cancel_ack = Some(valid_ack);
    let undispatched = feedback.evaluate(poll).unwrap();
    assert!(undispatched.cancel_ack_rejected);
    assert_eq!(
        undispatched.response,
        FeedbackResponse::AwaitingOwner { barrier_revision }
    );

    let dispatch = ObservedCancelDispatch {
        scope: scope(),
        barrier_revision,
        requested_at: Tick(11),
    };
    for invalid_dispatch in [
        ObservedCancelDispatch {
            scope: wrong_epoch.scope,
            ..dispatch
        },
        ObservedCancelDispatch {
            barrier_revision: stale_revision.barrier_revision,
            ..dispatch
        },
        ObservedCancelDispatch {
            requested_at: Tick(9),
            ..dispatch
        },
        ObservedCancelDispatch {
            requested_at: Tick(16),
            ..dispatch
        },
    ] {
        poll.cancel_dispatch = Some(invalid_dispatch);
        let decision = feedback.evaluate(poll).unwrap();
        assert!(decision.cancel_dispatch_rejected);
        assert!(decision.cancel_ack_rejected);
        assert_eq!(decision.cancel_dispatch, None);
    }
    poll.cancel_ack = None;
    poll.cancel_dispatch = Some(dispatch);
    let dispatched = feedback.evaluate(poll).unwrap();
    assert_eq!(dispatched.cancel_dispatch, Some(dispatch));
    assert_eq!(
        dispatched.current.cancel_state,
        CancelBarrierState::CancelRequested {
            since: dispatch.requested_at,
            revision: barrier_revision,
        }
    );

    let different_request = ObservedCancelAck {
        requested_at: Tick(12),
        ..valid_ack
    };
    poll.cancel_dispatch = Some(ObservedCancelDispatch {
        requested_at: different_request.requested_at,
        ..dispatch
    });
    poll.cancel_ack = Some(different_request);
    let rebound = feedback.evaluate(poll).unwrap();
    assert!(rebound.cancel_dispatch_rejected);
    assert!(rebound.cancel_ack_rejected);
    assert_eq!(rebound.cancel_dispatch, Some(dispatch));

    poll.cancel_dispatch = None;
    for ack in [
        wrong_owner,
        wrong_epoch,
        stale_revision,
        predated,
        different_request,
    ] {
        poll.cancel_ack = Some(ack);
        let decision = feedback.evaluate(poll).unwrap();
        assert_eq!(
            decision.response,
            FeedbackResponse::AwaitingOwner { barrier_revision }
        );
        assert!(decision.cancel_ack_rejected);
        assert_eq!(decision.report_source, Some(blocker.source));
        assert!(matches!(
            decision.continuity.action,
            ContinuityAction::RequestCancel {
                units_still_locked: 3,
                ..
            }
        ));
    }
    poll.cancel_ack = Some(valid_ack);
    let release = feedback.evaluate(poll).unwrap();
    assert_eq!(release.response, FeedbackResponse::OwnerReleaseConfirmed);
    assert_eq!(release.cancel_dispatch, Some(dispatch));
    assert_eq!(release.cancel_ack, Some(valid_ack));
    assert!(matches!(
        release.continuity.action,
        ContinuityAction::FinalizeRelease {
            next_candidate: Some(MissionId(7)),
            ..
        }
    ));
}

#[test]
fn expired_request_defers_and_same_mission_cannot_restart() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let order = order();
    let binding = binding();
    let late = ObservedDelivery {
        binding: binding.clone(),
        observed_at: Tick(40),
        sequence: 3,
        outcome: DeliveryOutcome::Arrived,
        product: Some(DeliveryProduct {
            job: JobId(2),
            producer: UnitId(12),
            unit: UnitId((1 << 32) | 21),
            native_sequence: 17,
            released_at: Tick(4),
            arrived_at: Some(Tick(8)),
        }),
    };
    let mut poll = input(&order, 40);
    poll.binding = Some(&binding);
    poll.delivery = Some(&late);
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::ReconOrDefer(DeferReason::DeliveryExpired)
    );
    assert!(decision.delivery_rejected);
    poll.now = Tick(50);
    poll.delivery = None;
    let same = [candidate(scope().mission.id)];
    poll.candidates = &same;
    let proposal = feedback.evaluate(poll).unwrap();
    let FeedbackResponse::ProposedRevision { barrier_revision } = proposal.response else {
        panic!("deadline must stop the mission");
    };
    poll.now = Tick(51);
    poll.cancel_dispatch = Some(ObservedCancelDispatch {
        scope: scope(),
        barrier_revision,
        requested_at: Tick(50),
    });
    poll.cancel_ack = Some(ObservedCancelAck {
        scope: scope(),
        barrier_revision,
        requested_at: Tick(50),
        observed_at: Tick(51),
    });
    let release = feedback.evaluate(poll).unwrap();
    assert!(matches!(
        release.continuity.action,
        ContinuityAction::FinalizeRelease {
            next_candidate: None,
            ..
        }
    ));
}

#[test]
fn refusal_defers_with_exact_evidence_and_cannot_renew_original_expiry() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let order = order();
    let original = binding();
    let refusal = ObservedDelivery {
        binding: original.clone(),
        observed_at: Tick(8),
        sequence: 4,
        outcome: DeliveryOutcome::Refused(SupplyReason::LifetimeMetal),
        product: None,
    };
    let mut poll = input(&order, 9);
    poll.binding = Some(&original);
    poll.delivery = Some(&refusal);
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::ReconOrDefer(DeferReason::DeliveryRefused)
    );
    assert_eq!(decision.delivery.as_ref(), Some(&refusal));

    let mut renewed = original.clone();
    renewed.revision += 1;
    renewed.expires = Tick(49);
    poll.now = Tick(41);
    poll.binding = Some(&renewed);
    poll.delivery = None;
    let decision = feedback.evaluate(poll).unwrap();
    assert!(decision.delivery_rejected);
    assert_eq!(decision.binding.as_ref(), Some(&original));
    assert_eq!(
        decision.response,
        FeedbackResponse::ReconOrDefer(DeferReason::DeliveryExpired)
    );
    poll.binding = Some(&original);
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::ReconOrDefer(DeferReason::DeliveryExpired)
    );
}

#[test]
fn unknown_target_defers_then_proven_loss_proposes_revision() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let mut order = order();
    order.target = Some(UnitId((2 << 32) | 42));
    let mut poll = input(&order, 10);
    poll.target.status = TargetObservation::Unknown;
    let uncertain = feedback.evaluate(poll).unwrap();
    assert_eq!(
        uncertain.response,
        FeedbackResponse::ReconOrDefer(DeferReason::TargetUnknown)
    );
    assert!(uncertain.current.target_present);

    poll.now = Tick(11);
    poll.target.observed_at = Tick(11);
    poll.target.status = TargetObservation::Destroyed;
    let confirmed = feedback.evaluate(poll).unwrap();
    assert_eq!(confirmed.continuity.reason, ContinuityReason::TargetLost);
    assert!(matches!(
        confirmed.response,
        FeedbackResponse::ProposedRevision { .. }
    ));
    assert_eq!(confirmed.target, poll.target);
}

#[test]
fn blocked_protection_holds_and_terminal_report_requires_owner_closure() {
    let mut feedback = OperationsFeedback::new(scope(), ContinuityConfig::default()).unwrap();
    let mut order = order();
    order.kind = MissionKind::Defend;
    order.target = Some(UnitId((2 << 32) | 42));
    let blocker = report(8, 10, Feasibility::Infeasible);
    let mut poll = input(&order, 10);
    poll.protection_needed = true;
    poll.useful_commitment = false;
    poll.report = Some(&blocker);
    let decision = feedback.evaluate(poll).unwrap();
    assert_eq!(
        decision.response,
        FeedbackResponse::ReconOrDefer(DeferReason::DefendExecutionBlocked)
    );
    assert_eq!(decision.current.protected_asset, order.target);
    assert_eq!(decision.current.held_units_count, 3);
    assert_eq!(decision.report_source, Some(blocker.source));

    let mut complete = report(9, 11, Feasibility::Feasible);
    complete.report.status = MissionStatus::Completed;
    complete.report.terminal_reason = Some(TerminalReason::ObjectiveMet);
    poll.now = Tick(11);
    poll.report = Some(&complete);
    let unconfirmed = feedback.evaluate(poll).unwrap();
    assert!(unconfirmed.report_rejected);

    let closure = MissionClosure {
        mission: scope().mission,
        status: MissionStatus::Completed,
        reason: TerminalReason::ObjectiveMet,
    };
    poll.terminal = Some(&closure);
    let confirmed = feedback.evaluate(poll).unwrap();
    assert_eq!(confirmed.response, FeedbackResponse::OwnerReleaseConfirmed);
    assert_eq!(confirmed.report_source, Some(complete.source));
}
