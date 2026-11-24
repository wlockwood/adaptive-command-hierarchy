use ach_core::{
    CoreError, Feasibility, MissionId, MissionKey, MissionKind, MissionReport, MissionStatus,
    ResourceAmount, Tick, UnitId,
};

use ach_core::operations_continuity::{
    CancelBarrierState, ContinuityAction, ContinuityConfig, ContinuityInput, ContinuityReason,
    CurrentPlanFact, PlanCandidate, PlanContinuityPolicy, SequencedReport,
};

fn mkey(id: u64, rev: u32) -> MissionKey {
    MissionKey {
        id: MissionId(id),
        revision: rev,
    }
}

fn current_plan(id: u64, rev: u32, kind: MissionKind, score: f64) -> CurrentPlanFact {
    CurrentPlanFact {
        mission: mkey(id, rev),
        kind,
        issued: Tick(100),
        expires: Tick(5000),
        deadline: Tick(5000),
        score,
        protected_asset: None,
        protected_asset_live: true,
        target_present: true,
        cancel_state: CancelBarrierState::None,
        held_units_count: 6,
        held_resources: ResourceAmount::new(300.0, 1200.0),
    }
}

fn cand(id: u64, score: f64, switch_cost: f64, emergency: bool) -> PlanCandidate {
    PlanCandidate {
        mission_id: MissionId(id),
        kind: MissionKind::Raid,
        score,
        switch_cost,
        emergency,
        protected_asset: None,
        feasibility: Feasibility::Feasible,
        expires: Tick(8000),
        deadline: Tick(8000),
    }
}

fn rep(mission: MissionKey, status: MissionStatus, feasibility: Feasibility) -> MissionReport {
    let mut r = MissionReport::status(mission, status);
    r.feasibility = feasibility;
    r
}

#[test]
fn revision_watermark_capacity_does_not_forget_confirmed_mission_ids() {
    let mut policy = PlanContinuityPolicy::default();
    for id in 1..=4096 {
        policy
            .evaluate(&ContinuityInput {
                now: Tick(100),
                current: Some(current_plan(id, 4, MissionKind::Hold, 100.0)),
                reports: vec![],
                candidates: vec![],
            })
            .unwrap();
    }

    for id in [4097, 4098] {
        assert_eq!(
            policy.evaluate(&ContinuityInput {
                now: Tick(101),
                current: Some(current_plan(id, 1, MissionKind::Hold, 100.0)),
                reports: vec![],
                candidates: vec![],
            }),
            Err(CoreError::BudgetUnavailable)
        );
    }

    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(102),
            current: Some(current_plan(1, 3, MissionKind::Hold, 100.0)),
            reports: vec![],
            candidates: vec![],
        }),
        Err(CoreError::StaleRevision)
    );

    let retry = policy
        .evaluate(&ContinuityInput {
            now: Tick(102),
            current: None,
            reports: vec![],
            candidates: vec![cand(4097, 200.0, 0.0, false), cand(1, 100.0, 0.0, false)],
        })
        .unwrap();
    assert_eq!(
        retry.action,
        ContinuityAction::AdoptNew {
            mission_id: MissionId(1),
            revision: 5,
            net_score: 100.0,
        }
    );
}

#[test]
fn revision_exhaustion_never_reuses_a_confirmed_revision() {
    let mut policy = PlanContinuityPolicy::default();
    let mut active = current_plan(1, u32::MAX, MissionKind::Raid, 100.0);
    active.target_present = false;
    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(100),
            current: Some(active),
            reports: vec![],
            candidates: vec![],
        }),
        Err(CoreError::InvalidInput)
    );

    let selection = policy
        .evaluate(&ContinuityInput {
            now: Tick(101),
            current: None,
            reports: vec![],
            candidates: vec![cand(1, 200.0, 0.0, false), cand(2, 100.0, 0.0, false)],
        })
        .unwrap();
    assert_eq!(
        selection.action,
        ContinuityAction::AdoptNew {
            mission_id: MissionId(2),
            revision: 1,
            net_score: 100.0,
        }
    );
}

#[test]
fn fluctuating_priorities_and_tiny_score_deltas_do_not_churn() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let active = current_plan(1, 1, MissionKind::Hold, 100.0);

    for (step, alt_score) in [105.0, 118.0, 95.0, 122.0].into_iter().enumerate() {
        let tick = Tick(120 + step as u64 * 15);
        let d = policy
            .evaluate(&ContinuityInput {
                now: tick,
                current: Some(active.clone()),
                reports: vec![SequencedReport {
                    observed_at: tick,
                    sequence: step as u64 + 1,
                    report: rep(active.mission, MissionStatus::Active, Feasibility::Feasible),
                }],
                candidates: vec![cand(2, alt_score, 10.0, false)],
            })
            .unwrap();
        assert_eq!(
            d.action,
            ContinuityAction::Keep {
                mission: active.mission,
                next_revision_hint: Some(2),
            }
        );
        assert_eq!(d.reason, ContinuityReason::HysteresisHeld);
    }
}

#[test]
fn genuine_emergency_triggers_cancel_barrier_without_premature_resource_release() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let mut active = current_plan(1, 1, MissionKind::Raid, 100.0);

    // Tick 110 (< min_commitment_age 90): urgent emergency threat arrives!
    let d1 = policy
        .evaluate(&ContinuityInput {
            now: Tick(110),
            current: Some(active.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(110),
                sequence: 1,
                report: rep(active.mission, MissionStatus::Active, Feasibility::Feasible),
            }],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        })
        .unwrap();
    assert_eq!(d1.reason, ContinuityReason::UrgentEmergencyThreat);
    let barrier_rev = match d1.action {
        ContinuityAction::RequestCancel {
            barrier_revision,
            units_still_locked,
            resources_still_locked,
            pending_replacement,
            ..
        } => {
            assert_eq!(units_still_locked, 6);
            assert_eq!(resources_still_locked, ResourceAmount::new(300.0, 1200.0));
            assert_eq!(pending_replacement, Some(MissionId(9)));
            barrier_revision
        }
        other => panic!("expected RequestCancel barrier, got {other:?}"),
    };

    // Re-polling the unacknowledged transition must preserve the exact same barrier revision.
    let d1_repoll = policy
        .evaluate(&ContinuityInput {
            now: Tick(115),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        })
        .unwrap();
    assert_eq!(d1_repoll.reason, ContinuityReason::UrgentEmergencyThreat);
    assert!(matches!(
        d1_repoll.action,
        ContinuityAction::RequestCancel {
            barrier_revision,
            ..
        } if barrier_revision == barrier_rev
    ));

    // Tick 120: CancelRequested still awaiting owning lifecycle ACK -> must NOT release yet!
    active.cancel_state = CancelBarrierState::CancelRequested {
        since: Tick(110),
        revision: barrier_rev,
    };
    let d2 = policy
        .evaluate(&ContinuityInput {
            now: Tick(120),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        })
        .unwrap();
    assert_eq!(d2.reason, ContinuityReason::AwaitingCancelAckBarrier);
    assert!(matches!(
        d2.action,
        ContinuityAction::RequestCancel {
            barrier_revision,
            ..
        } if barrier_revision == barrier_rev
    ));

    // Stale or mismatched CancelAcked revisions must be rejected.
    active.cancel_state = CancelBarrierState::CancelAcked {
        acked_at: Tick(125),
        revision: active.mission.revision,
    };
    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(125),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        }),
        Err(CoreError::ConflictingRevision)
    );
    active.cancel_state = CancelBarrierState::CancelAcked {
        acked_at: Tick(126),
        revision: barrier_rev + 1,
    };
    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(126),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        }),
        Err(CoreError::ConflictingRevision)
    );

    // A matching revision does not validate an ACK that predates the request or is still in the future.
    for acked_at in [Tick(109), Tick(131)] {
        active.cancel_state = CancelBarrierState::CancelAcked {
            acked_at,
            revision: barrier_rev,
        };
        assert_eq!(
            policy.evaluate(&ContinuityInput {
                now: Tick(130),
                current: Some(active.clone()),
                reports: vec![],
                candidates: vec![cand(9, 140.0, 15.0, true)],
            }),
            Err(CoreError::ConflictingRevision)
        );
    }

    // Tick 130: Bound CancelAcked arrives -> owning lifecycle permits release and monotonic next revision!
    active.cancel_state = CancelBarrierState::CancelAcked {
        acked_at: Tick(130),
        revision: barrier_rev,
    };
    let d3 = policy
        .evaluate(&ContinuityInput {
            now: Tick(130),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        })
        .unwrap();
    assert_eq!(d3.reason, ContinuityReason::CancelAckClearedRelease);
    match d3.action {
        ContinuityAction::FinalizeRelease {
            units_releasable,
            resources_releasable,
            next_candidate,
            next_revision,
            ..
        } => {
            assert_eq!(units_releasable, 6);
            assert_eq!(resources_releasable, ResourceAmount::new(300.0, 1200.0));
            assert_eq!(next_candidate, Some(MissionId(9)));
            assert_eq!(next_revision, Some(1));
        }
        other => panic!("expected FinalizeRelease, got {other:?}"),
    }

    // Repeated evaluation of CancelAcked does not advance next_revision before adoption.
    let d3_repoll = policy
        .evaluate(&ContinuityInput {
            now: Tick(131),
            current: Some(active),
            reports: vec![],
            candidates: vec![cand(9, 140.0, 15.0, true)],
        })
        .unwrap();
    assert_eq!(
        d3_repoll.action,
        ContinuityAction::FinalizeRelease {
            mission: mkey(1, 1),
            units_releasable: 6,
            resources_releasable: ResourceAmount::new(300.0, 1200.0),
            next_candidate: Some(MissionId(9)),
            next_revision: Some(1),
        }
    );
}

#[test]
fn duplicate_and_out_of_order_reports_are_ignored_and_unknown_stays_unknown() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let active = current_plan(10, 2, MissionKind::Hold, 80.0);

    // Newer report at tick 150 seq 5 says Active/Feasible.
    let d1 = policy
        .evaluate(&ContinuityInput {
            now: Tick(150),
            current: Some(active.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(150),
                sequence: 5,
                report: rep(active.mission, MissionStatus::Active, Feasibility::Feasible),
            }],
            candidates: vec![],
        })
        .unwrap();
    assert!(matches!(d1.action, ContinuityAction::Keep { .. }));
    assert_eq!(d1.duplicate_or_stale_reports_ignored, 0);

    // Duplicate (150, 5) + older out-of-order Infeasible report (140, 9) must both be ignored!
    let d2 = policy
        .evaluate(&ContinuityInput {
            now: Tick(160),
            current: Some(active.clone()),
            reports: vec![
                SequencedReport {
                    observed_at: Tick(150),
                    sequence: 5,
                    report: rep(active.mission, MissionStatus::Active, Feasibility::Feasible),
                },
                SequencedReport {
                    observed_at: Tick(140),
                    sequence: 9,
                    report: rep(
                        active.mission,
                        MissionStatus::Failed,
                        Feasibility::Infeasible,
                    ),
                },
            ],
            candidates: vec![],
        })
        .unwrap();
    assert_eq!(d2.duplicate_or_stale_reports_ignored, 2);
    assert!(matches!(d2.action, ContinuityAction::Keep { .. }));

    // Fresh Unknown report keeps continuity in explicit HoldUnknown state.
    let d3 = policy
        .evaluate(&ContinuityInput {
            now: Tick(220),
            current: Some(active.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(220),
                sequence: 6,
                report: rep(active.mission, MissionStatus::Active, Feasibility::Unknown),
            }],
            candidates: vec![cand(20, 500.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(d3.reason, ContinuityReason::ReportUnknownHeld);
    assert_eq!(d3.effective_feasibility, Feasibility::Unknown);
    assert!(matches!(d3.action, ContinuityAction::HoldUnknown { .. }));
}

#[test]
fn protected_asset_is_held_even_against_high_non_emergency_offense_and_releases_when_lost() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let mut active = current_plan(30, 1, MissionKind::Defend, 90.0);
    active.protected_asset = Some(UnitId(999));
    active.protected_asset_live = true;

    // Even well after min_commitment_age with huge offense candidate, live protected asset holds!
    let d1 = policy
        .evaluate(&ContinuityInput {
            now: Tick(600),
            current: Some(active.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(600),
                sequence: 1,
                report: rep(active.mission, MissionStatus::AtRisk, Feasibility::Feasible),
            }],
            candidates: vec![cand(31, 900.0, 10.0, false)],
        })
        .unwrap();
    assert_eq!(d1.reason, ContinuityReason::ProtectedAssetHeld);
    assert!(matches!(d1.action, ContinuityAction::Keep { .. }));

    // Once protected asset dies, RequestCancel fires immediately (`TargetLost`).
    active.protected_asset_live = false;
    let d2 = policy
        .evaluate(&ContinuityInput {
            now: Tick(610),
            current: Some(active),
            reports: vec![],
            candidates: vec![cand(31, 900.0, 10.0, false)],
        })
        .unwrap();
    assert_eq!(d2.reason, ContinuityReason::TargetLost);
    assert!(matches!(d2.action, ContinuityAction::RequestCancel { .. }));

    // Invalid negative switch_cost rejects cleanly.
    let mut bad = cand(31, 100.0, -5.0, false);
    bad.switch_cost = -5.0;
    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(620),
            current: None,
            reports: vec![],
            candidates: vec![bad],
        }),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn repeated_polling_keeps_revisions_idempotent_and_rejects_unrequested_ack() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();

    // No feasible candidates -> Idle / NoFeasibleCandidate.
    let idle = policy
        .evaluate(&ContinuityInput {
            now: Tick(50),
            current: None,
            reports: vec![],
            candidates: vec![],
        })
        .unwrap();
    assert_eq!(idle.action, ContinuityAction::Idle);
    assert_eq!(idle.reason, ContinuityReason::NoFeasibleCandidate);

    // InitialSelection stays at revision 1 across repeated unconfirmed polls.
    for tick in [Tick(60), Tick(65), Tick(70)] {
        let d = policy
            .evaluate(&ContinuityInput {
                now: tick,
                current: None,
                reports: vec![],
                candidates: vec![cand(42, 120.0, 5.0, false)],
            })
            .unwrap();
        assert_eq!(d.reason, ContinuityReason::InitialSelection);
        assert_eq!(
            d.action,
            ContinuityAction::AdoptNew {
                mission_id: MissionId(42),
                revision: 1,
                net_score: 115.0,
            }
        );
    }

    // Unrequested CancelAcked without prior cancel barrier is rejected.
    let mut unrequested = current_plan(42, 1, MissionKind::Raid, 100.0);
    unrequested.cancel_state = CancelBarrierState::CancelAcked {
        acked_at: Tick(80),
        revision: 2,
    };
    assert_eq!(
        policy.evaluate(&ContinuityInput {
            now: Tick(80),
            current: Some(unrequested),
            reports: vec![],
            candidates: vec![],
        }),
        Err(CoreError::ConflictingRevision)
    );
}

#[test]
fn hysteresis_isolates_age_and_ratio_gates_and_switches_when_mature() {
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let active = current_plan(50, 1, MissionKind::Hold, 100.0);

    // High score above ratio (150 - 10 = 140 >= 125) still holds BEFORE min age (90 ticks).
    let young = policy
        .evaluate(&ContinuityInput {
            now: Tick(150),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(51, 150.0, 10.0, false)],
        })
        .unwrap();
    assert_eq!(young.reason, ContinuityReason::HysteresisHeld);
    assert!(matches!(young.action, ContinuityAction::Keep { .. }));

    // Mature (age = 100 >= 90) but net score below ratio (130 - 10 = 120 < 125) still holds.
    let below_ratio = policy
        .evaluate(&ContinuityInput {
            now: Tick(200),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(51, 130.0, 10.0, false)],
        })
        .unwrap();
    assert_eq!(below_ratio.reason, ContinuityReason::HysteresisHeld);
    assert!(matches!(below_ratio.action, ContinuityAction::Keep { .. }));

    // Mature AND net score >= 125 triggers SwitchThresholdCleared with stable barrier revision.
    let switch1 = policy
        .evaluate(&ContinuityInput {
            now: Tick(210),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(51, 140.0, 10.0, false)],
        })
        .unwrap();
    let switch2 = policy
        .evaluate(&ContinuityInput {
            now: Tick(211),
            current: Some(active),
            reports: vec![],
            candidates: vec![cand(51, 140.0, 10.0, false)],
        })
        .unwrap();
    assert_eq!(switch1.reason, ContinuityReason::SwitchThresholdCleared);
    assert_eq!(switch1.action, switch2.action);

    // Zero-score plan must NOT switch on a zero-net-score tie even when mature.
    let zero_plan = current_plan(52, 1, MissionKind::Hold, 0.0);
    let zero_tie = policy
        .evaluate(&ContinuityInput {
            now: Tick(300),
            current: Some(zero_plan),
            reports: vec![],
            candidates: vec![cand(53, 5.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(zero_tie.reason, ContinuityReason::HysteresisHeld);
    assert!(matches!(zero_tie.action, ContinuityAction::Keep { .. }));
}

#[test]
fn mandatory_termination_and_completion_reasons_are_pinned() {
    // 1. Non-protected TargetLost -> RequestCancel.
    let mut policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let mut active = current_plan(60, 1, MissionKind::Raid, 100.0);
    active.target_present = false;
    let lost = policy
        .evaluate(&ContinuityInput {
            now: Tick(120),
            current: Some(active.clone()),
            reports: vec![],
            candidates: vec![cand(61, 80.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(lost.reason, ContinuityReason::TargetLost);
    assert!(matches!(
        lost.action,
        ContinuityAction::RequestCancel { .. }
    ));

    // 2. MissionInfeasible via Active + Infeasible report -> RequestCancel.
    let mut inf_policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let inf_plan = current_plan(62, 1, MissionKind::Raid, 100.0);
    let inf = inf_policy
        .evaluate(&ContinuityInput {
            now: Tick(120),
            current: Some(inf_plan.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(120),
                sequence: 1,
                report: rep(
                    inf_plan.mission,
                    MissionStatus::Active,
                    Feasibility::Infeasible,
                ),
            }],
            candidates: vec![cand(63, 80.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(inf.reason, ContinuityReason::MissionInfeasible);
    assert!(matches!(inf.action, ContinuityAction::RequestCancel { .. }));

    // 3. CommitmentExpired -> RequestCancel.
    let mut exp_policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let mut exp_plan = current_plan(64, 1, MissionKind::Raid, 100.0);
    exp_plan.expires = Tick(120);
    let exp = exp_policy
        .evaluate(&ContinuityInput {
            now: Tick(120),
            current: Some(exp_plan),
            reports: vec![],
            candidates: vec![cand(65, 80.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(exp.reason, ContinuityReason::CommitmentExpired);
    assert!(matches!(exp.action, ContinuityAction::RequestCancel { .. }));

    // 4. ObjectiveCompleted terminal report -> FinalizeRelease (idempotent across repolls).
    let mut comp_policy = PlanContinuityPolicy::new(ContinuityConfig::default()).unwrap();
    let comp_plan = current_plan(66, 1, MissionKind::Raid, 100.0);
    let comp1 = comp_policy
        .evaluate(&ContinuityInput {
            now: Tick(130),
            current: Some(comp_plan.clone()),
            reports: vec![SequencedReport {
                observed_at: Tick(130),
                sequence: 1,
                report: rep(
                    comp_plan.mission,
                    MissionStatus::Completed,
                    Feasibility::Feasible,
                ),
            }],
            candidates: vec![cand(67, 80.0, 5.0, false)],
        })
        .unwrap();
    let comp2 = comp_policy
        .evaluate(&ContinuityInput {
            now: Tick(131),
            current: Some(comp_plan),
            reports: vec![],
            candidates: vec![cand(67, 80.0, 5.0, false)],
        })
        .unwrap();
    assert_eq!(comp1.reason, ContinuityReason::ObjectiveCompleted);
    assert_eq!(comp1.action, comp2.action);
    assert!(matches!(
        comp1.action,
        ContinuityAction::FinalizeRelease {
            next_candidate: Some(MissionId(67)),
            next_revision: Some(1),
            ..
        }
    ));
}
