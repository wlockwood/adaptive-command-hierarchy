use ach_core::team::reserve_delivery::*;
use ach_core::team::reserve_delivery_types::*;
use ach_core::terrain_route_guards::RouteMovementGuard;
use ach_core::*;
fn binding(tick: u64) -> MissionBinding {
    MissionBinding {
        side: 0,
        recipient: PlatoonId(1),
        mission: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        roster_revision: 1,
        observed_at: Tick(tick),
        assignment_generation: 1,
        active: true,
        deadline: Tick(2000),
        expires: Tick(2000),
        desired_value: 100.0,
        assigned: vec![UnitId(1)],
        kind: RecipientKind::Defend,
        priority: 1,
    }
}
fn key() -> EpisodeKey {
    EpisodeKey {
        unit: UnitId(1),
        receiver_token: OwnershipToken {
            owner: ControllerId(9),
            epoch: 3,
        },
        mission: binding(0).mission,
    }
}
fn point() -> Point2 {
    Point2 { x: 32.0, z: 32.0 }
}
fn authority(tick: u64) -> DeliveryAuthority {
    let region = Region {
        center: Point2 { x: 512.0, z: 512.0 },
        radius: 2048.0,
    };
    DeliveryAuthority {
        binding: binding(tick),
        unit: key().unit,
        token: key().receiver_token,
        guard_origin: point(),
        guard: RouteMovementGuard::default(),
        mission_region: region,
        config_region: region,
        observed_at: Tick(tick),
        constraints_validated: ConstraintEvidence {
            validated: Fact::Known(true),
            provenance: vec!["explicit synthetic hard-constraint check".into()],
        },
    }
}
fn frame(tick: u64) -> LedgerFrame {
    LedgerFrame {
        tick: Tick(tick),
        missions: vec![],
        observations: vec![EpisodeObservation {
            key: key(),
            current_token: Some(key().receiver_token),
            binding: Some(binding(tick)),
            own: OwnDeliveryFact::Alive {
                position: point(),
                active: true,
                observed_value: Some(40.0),
            },
            heading: None,
            anchor: Some(point()),
            spatial_anchor: None,
            authority: Fact::Known(authority(tick)),
            step: None,
            requalification: None,
            step_blocker: None,
        }],
        admissions: vec![],
        issued: vec![],
        feedback: vec![],
        final_observation: false,
    }
}
fn admit() -> LedgerFrame {
    let mut f = frame(1);
    f.admissions.push(AdmittedEpisode {
        key: key(),
        batch: BatchId(1),
        binding: binding(1),
        transferred_at: Tick(1),
        admitted_value: 50.0,
        rendezvous: point(),
        captured_anchor: point(),
        spatial_anchor: None,
        waypoints: vec![point()],
        guard_origin: point(),
        initial_position: point(),
    });
    f
}
fn ack(f: &mut LedgerFrame, effects: &[DeliveryEffect], accepted: bool) {
    for (i, effect) in effects.iter().enumerate() {
        let (key, token) = match effect {
            DeliveryEffect::Cancel { key, token, .. }
            | DeliveryEffect::ClearFire { key, token, .. } => (*key, *token),
            _ => continue,
        };
        let issued = IssuedControl {
            key,
            token,
            proposal: ProposalId(100 + f.tick.0 * 10 + i as u64),
        };
        f.issued.push(issued);
        f.feedback.push(ControlFeedback { issued, accepted });
    }
}
#[test]
fn requires_two_resets_distinct_stop_and_two_real_snapshots_before_join() {
    let mut ledger = Ledger::default();
    let delta = ledger.prepare(&admit()).unwrap();
    let reset = delta.effects.clone();
    assert_eq!(reset.len(), 2);
    ledger.commit(delta).unwrap();
    let mut f = frame(2);
    ack(&mut f, &reset, true);
    let delta = ledger.prepare(&f).unwrap();
    let stop = delta.effects.clone();
    assert_eq!(stop.len(), 2);
    assert!(matches!(
        stop[0],
        DeliveryEffect::Cancel {
            key: ControlKey {
                purpose: ControlPurpose::Stop,
                ..
            },
            ..
        }
    ));
    ledger.commit(delta).unwrap();
    let mut f = frame(3);
    ack(&mut f, &stop, true);
    ledger.commit(ledger.prepare(&f).unwrap()).unwrap();
    assert_eq!(
        ledger.pending_value(PlatoonId(1), key().mission).unwrap(),
        50.0
    );
    ledger.commit(ledger.prepare(&frame(17)).unwrap()).unwrap();
    assert_eq!(ledger.records()[0].outcome, DeliveryOutcome::Open);
    ledger.commit(ledger.prepare(&frame(18)).unwrap()).unwrap();
    assert_eq!(ledger.summary().unwrap().counts, [0, 1, 0, 0, 0]);
    assert_eq!(
        ledger.pending_value(PlatoonId(1), key().mission).unwrap(),
        0.0
    );
    assert!(!ledger.records()[0].tactical_eligible_at(Tick(18)));
    assert!(ledger.records()[0].tactical_eligible_at(Tick(19)));
    let repeated = ledger.prepare(&frame(18)).unwrap();
    assert!(repeated.effects.is_empty());
    ledger.commit(repeated).unwrap();
}
#[test]
fn failed_reset_cleans_once_but_never_grants_join_or_tactics() {
    let mut ledger = Ledger::default();
    let delta = ledger.prepare(&admit()).unwrap();
    let reset = delta.effects.clone();
    ledger.commit(delta).unwrap();
    let mut f = frame(2);
    ack(&mut f, &reset, false);
    let delta = ledger.prepare(&f).unwrap();
    let cleanup = delta.effects.clone();
    assert_eq!(delta.summary.counts, [0, 0, 0, 1, 0]);
    assert_eq!(cleanup.len(), 2);
    ledger.commit(delta).unwrap();
    let mut f = frame(3);
    ack(&mut f, &cleanup, true);
    ledger.commit(ledger.prepare(&f).unwrap()).unwrap();
    assert_eq!(
        ledger.records()[0].cleanup,
        CleanupState::CompleteAwaitingParent
    );
    assert!(!ledger.records()[0].tactical_eligible_at(Tick(100)));
    assert!(ledger.mission_paused(PlatoonId(1), key().mission));
    assert!(ledger.prepare(&frame(4)).unwrap().effects.is_empty());
}
#[test]
fn unissued_ack_cannot_ready_reset_and_timeout_is_sticky() {
    let mut ledger = Ledger::default();
    let delta = ledger.prepare(&admit()).unwrap();
    let effects = delta.effects.clone();
    ledger.commit(delta).unwrap();
    let mut f = frame(2);
    ack(&mut f, &effects, true);
    f.issued.clear();
    let delta = ledger.prepare(&f).unwrap();
    assert_eq!(delta.ignored_feedback, 2);
    ledger.commit(delta).unwrap();
    assert!(!ledger.records()[0].reset_ready);
    let delta = ledger.prepare(&frame(31)).unwrap();
    assert_eq!(delta.summary.counts, [0, 0, 0, 1, 0]);
    ledger.commit(delta).unwrap();
    assert!(ledger.mission_paused(PlatoonId(1), key().mission));
}
#[test]
fn loss_precedes_mission_terminal_and_external_transfer_suppresses_cleanup() {
    let mut ledger = Ledger::default();
    ledger.commit(ledger.prepare(&admit()).unwrap()).unwrap();
    let mut f = frame(2);
    f.observations[0].own = OwnDeliveryFact::Destroyed;
    f.observations[0].binding.as_mut().unwrap().active = false;
    let delta = ledger.prepare(&f).unwrap();
    assert_eq!(delta.summary.counts, [0, 0, 1, 0, 0]);
    assert!(delta.effects.is_empty());
    let mut ledger = Ledger::default();
    ledger.commit(ledger.prepare(&admit()).unwrap()).unwrap();
    let mut f = frame(2);
    f.observations[0].current_token.as_mut().unwrap().epoch += 1;
    let delta = ledger.prepare(&f).unwrap();
    assert!(delta.effects.is_empty());
    ledger.commit(delta).unwrap();
    assert_eq!(ledger.records()[0].cleanup, CleanupState::AuthorityLost);
}
#[test]
fn missing_observation_is_not_death_and_return_keeps_closed_outcome() {
    let mut ledger = Ledger::default();
    ledger.commit(ledger.prepare(&admit()).unwrap()).unwrap();
    let mut f = frame(2);
    f.observations.clear();
    ledger.commit(ledger.prepare(&f).unwrap()).unwrap();
    assert_eq!(
        ledger.records()[0].outcome,
        DeliveryOutcome::FailedBeforeJoin
    );
    let delta = ledger.prepare(&frame(3)).unwrap();
    assert_eq!(delta.effects.len(), 2);
    ledger.commit(delta).unwrap();
    assert_eq!(
        ledger.records()[0].outcome,
        DeliveryOutcome::FailedBeforeJoin
    );
}
#[test]
fn final_observation_emits_no_cleanup_and_stale_delta_refuses_without_mutation() {
    let mut ledger = Ledger::default();
    ledger.commit(ledger.prepare(&admit()).unwrap()).unwrap();
    let first = ledger.prepare(&frame(2)).unwrap();
    let stale = ledger.prepare(&frame(3)).unwrap();
    ledger.commit(first).unwrap();
    let before = ledger.clone();
    assert_eq!(
        ledger.commit(stale),
        Err(DeliveryError(DeliveryReason::StalePlan))
    );
    assert_eq!(ledger, before);
    let mut f = frame(4);
    f.final_observation = true;
    f.observations[0].binding.as_mut().unwrap().active = false;
    let delta = ledger.prepare(&f).unwrap();
    assert!(delta.effects.is_empty());
    assert_eq!(delta.summary.cleanup_required, 1);
}
fn qualified(tick: u64, anchor: Point2, rendezvous: Point2) -> QualifiedCandidate {
    let a = authority(tick);
    QualifiedCandidate {
        unit: key().unit,
        source_token: key().receiver_token,
        recipient: binding(tick),
        value: 50.0,
        eta_ticks: 10,
        movement_class: "ground".into(),
        speed: 30.0,
        body_radius: 4.0,
        anchor,
        anchor_member: None,
        rendezvous,
        waypoints: vec![rendezvous],
        authority: a,
        facts: QualificationFacts {
            observed_at: Tick(tick),
            contacts: vec![],
            terrain_revision: Fact::Known(1),
            exposure: Fact::Known(false),
        },
    }
}
fn far_frame(tick: u64, anchor_x: f32) -> LedgerFrame {
    let mut f = frame(tick);
    f.observations[0].anchor = Some(Point2 {
        x: anchor_x,
        z: 32.0,
    });
    f.observations[0].own = OwnDeliveryFact::Alive {
        position: Point2 {
            x: 32.0 + tick as f32,
            z: 32.0,
        },
        active: true,
        observed_value: Some(40.0),
    };
    f
}
fn add_step(f: &mut LedgerFrame, to: Point2) {
    let OwnDeliveryFact::Alive { position, .. } = f.observations[0].own else {
        unreachable!()
    };
    f.observations[0].step = Some(
        ach_core::team::reserve_delivery_geometry::StepQualification {
            authority: authority(f.tick.0),
            from: position,
            destination: to,
            exposure: Fact::Known(false),
        },
    );
}
fn moving_ledger() -> Ledger {
    let mut f = admit();
    let goal = Point2 { x: 500.0, z: 32.0 };
    f.admissions[0].captured_anchor = goal;
    f.admissions[0].rendezvous = goal;
    f.admissions[0].waypoints = vec![goal];
    f.observations[0].anchor = Some(goal);
    let mut l = Ledger::default();
    let d = l.prepare(&f).unwrap();
    let reset = d.effects.clone();
    l.commit(d).unwrap();
    let mut f = far_frame(2, 500.0);
    ack(&mut f, &reset, true);
    add_step(&mut f, goal);
    let d = l.prepare(&f).unwrap();
    assert!(matches!(d.effects[0], DeliveryEffect::Move { .. }));
    l.commit(d).unwrap();
    l
}
fn stationary_far_frame(tick:u64)->LedgerFrame {
    let mut f=far_frame(tick,500.);
    f.observations[0].own=OwnDeliveryFact::Alive {position:point(),active:true,observed_value:Some(40.)};
    f
}
#[test]
fn actual_new_best_turn_error_counts_without_extending_the_ninety_tick_interval() {
    let mut l = moving_ledger();
    for tick in 3..=120 {
        let mut f = stationary_far_frame(tick);
        f.observations[0].heading = Some(3. - (tick - 3) as f32 * 0.01);
        add_step(&mut f, Point2::new(500., 32.));
        let d = l.prepare(&f).unwrap();
        l.commit(d).unwrap();
        assert_eq!(l.records()[0].outcome, DeliveryOutcome::Open);
    }
    assert_eq!(l.records()[0].turn_progress_at(), Some(Tick(120)));
    for tick in 121..=210 {
        let mut f = stationary_far_frame(tick);
        add_step(&mut f, Point2::new(500., 32.));
        let d = l.prepare(&f).unwrap();
        l.commit(d).unwrap();
    }
    assert_eq!(l.records()[0].reason, Some(DeliveryReason::ProgressBlocked));
    assert_eq!(l.records()[0].ended_at, Some(Tick(210)));
}
#[test]
fn oscillation_missing_heading_and_repeated_best_cannot_refresh_turn_progress() {
    let mut l = moving_ledger();
    for tick in 3..=94 {
        let mut f = stationary_far_frame(tick);
        f.observations[0].heading = match tick {
            3 => Some(1.),
            4 => Some(0.5),
            5 => None,
            _ => Some(if tick % 2 == 0 { 0.5 } else { 1. }),
        };
        add_step(&mut f, Point2::new(500., 32.));
        let d = l.prepare(&f).unwrap();
        l.commit(d).unwrap();
    }
    assert_eq!(l.records()[0].turn_progress_at(), Some(Tick(4)));
    assert_eq!(l.records()[0].reason, Some(DeliveryReason::ProgressBlocked));
    assert_eq!(l.records()[0].ended_at, Some(Tick(94)));
}
#[test]
fn genuine_turn_progress_cannot_extend_absolute_delivery_lifetime() {
    let mut l = moving_ledger();
    for tick in 3..=901 {
        let mut f = stationary_far_frame(tick);
        f.observations[0].heading = Some(3. - (tick - 3) as f32 * 0.001);
        add_step(&mut f, Point2::new(500., 32.));
        let d = l.prepare(&f).unwrap();
        l.commit(d).unwrap();
    }
    assert_eq!(l.records()[0].reason, Some(DeliveryReason::Deadline));
    assert_eq!(l.records()[0].ended_at, Some(Tick(901)));
}
fn replan(l: &mut Ledger, stop_tick: u64, anchor_x: f32, endpoint_x: f32) -> Vec<DeliveryEffect> {
    let f = far_frame(stop_tick, anchor_x);
    let d = l.prepare(&f).unwrap();
    let stop = d.effects.clone();
    assert_eq!(stop.len(), 2);
    l.commit(d).unwrap();
    let mut f = far_frame(stop_tick + 1, anchor_x);
    ack(&mut f, &stop, true);
    let q = qualified(
        f.tick.0,
        Point2 {
            x: anchor_x,
            z: 32.0,
        },
        Point2 {
            x: endpoint_x,
            z: 32.0,
        },
    );
    add_step(&mut f, q.rendezvous);
    f.observations[0].requalification = Some(q);
    let d = l.prepare(&f).unwrap();
    let result = d.effects.clone();
    l.commit(d).unwrap();
    result
}
#[test]
fn destination_changes_are_bound_to_review_stop_and_two_replans() {
    let mut l = moving_ledger();
    let mut f = far_frame(3, 500.0);
    add_step(&mut f, Point2 { x: 700.0, z: 32.0 });
    assert_eq!(
        l.prepare(&f).unwrap_err(),
        DeliveryError(DeliveryReason::AuthorityInvalid)
    );
    let effects = replan(&mut l, 61, 700.0, 700.0);
    assert!(matches!(
        effects[0],
        DeliveryEffect::Move {
            key: ControlKey {
                destination_revision: 1,
                ..
            },
            ..
        }
    ));
    let effects = replan(&mut l, 122, 900.0, 900.0);
    assert!(matches!(
        effects[0],
        DeliveryEffect::Move {
            key: ControlKey {
                destination_revision: 2,
                ..
            },
            ..
        }
    ));
    let effects = replan(&mut l, 183, 1100.0, 1100.0);
    assert!(
        effects
            .iter()
            .all(|e| !matches!(e, DeliveryEffect::Move { .. }))
    );
    assert_eq!(l.records()[0].reason, Some(DeliveryReason::ReplanLimit));
}
#[test]
fn unchanged_destination_rebuild_does_not_spend_or_fail_replan_limit() {
    let mut l = moving_ledger();
    replan(&mut l, 61, 700.0, 700.0);
    replan(&mut l, 122, 900.0, 900.0);
    let effects = replan(&mut l, 183, 1028.0, 900.0);
    assert!(matches!(
        effects[0],
        DeliveryEffect::Move {
            key: ControlKey {
                destination_revision: 2,
                ..
            },
            ..
        }
    ));
    assert_eq!(l.records()[0].outcome, DeliveryOutcome::Open);
}
#[test]
fn stale_observation_and_two_controls_sharing_one_proposal_refuse() {
    let mut l = Ledger::default();
    let d = l.prepare(&admit()).unwrap();
    let reset = d.effects.clone();
    l.commit(d).unwrap();
    let before = l.clone();
    let mut f = frame(2);
    f.observations[0].binding.as_mut().unwrap().observed_at = Tick(1);
    assert_eq!(
        l.prepare(&f).unwrap_err(),
        DeliveryError(DeliveryReason::StalePlan)
    );
    assert_eq!(l, before);
    let mut f = frame(2);
    ack(&mut f, &reset, true);
    f.issued[1].proposal = f.issued[0].proposal;
    assert_eq!(
        l.prepare(&f).unwrap_err(),
        DeliveryError(DeliveryReason::StalePlan)
    );
    assert_eq!(l, before);
}
#[test]
fn ledger_rejects_second_open_batch_without_trusting_d1() {
    let mut l = Ledger::default();
    l.commit(l.prepare(&admit()).unwrap()).unwrap();
    let mut f = frame(2);
    let mut next = admit().admissions.remove(0);
    next.key.unit = UnitId(2);
    next.batch = BatchId(2);
    next.transferred_at = Tick(2);
    next.binding = binding(2);
    next.binding.assigned.push(UnitId(2));
    f.admissions.push(next);
    assert_eq!(
        l.prepare(&f).unwrap_err(),
        DeliveryError(DeliveryReason::OpenBatch)
    );
}
#[test]
fn cleanup_completion_cannot_authorize_readmission_under_new_mission() {
    let mut l = Ledger::default();
    let d = l.prepare(&admit()).unwrap();
    let reset = d.effects.clone();
    l.commit(d).unwrap();
    let mut f = frame(2);
    ack(&mut f, &reset, false);
    let d = l.prepare(&f).unwrap();
    let cleanup = d.effects.clone();
    l.commit(d).unwrap();
    let mut f = frame(3);
    ack(&mut f, &cleanup, true);
    l.commit(l.prepare(&f).unwrap()).unwrap();
    let mut f = frame(4);
    let mut next = admit().admissions.remove(0);
    next.key.receiver_token.epoch += 1;
    next.key.mission.id = MissionId(2);
    next.binding = binding(4);
    next.binding.mission = next.key.mission;
    next.batch = BatchId(2);
    next.transferred_at = Tick(4);
    f.admissions.push(next);
    assert_eq!(
        l.prepare(&f).unwrap_err(),
        DeliveryError(DeliveryReason::AuthorityInvalid)
    );
}
#[test]
fn demand_age_and_defer_episode_survive_intervals_then_close_and_reopen() {
    let mut l = Ledger::default();
    for (tick, value) in [(1, 0.0), (2, 0.0), (3, 100.0), (4, 0.0)] {
        let mut f = frame(tick);
        f.observations.clear();
        f.missions = vec![MissionValueObservation {
            binding: binding(tick),
            member_values: vec![(UnitId(1), Fact::Known(value))],
        }];
        let mut d = l.prepare(&f).unwrap();
        assert_eq!(
            d.demands[0].first_unmet,
            Tick(if tick <= 2 { 1 } else { tick })
        );
        let defer = if tick == 3 {
            vec![]
        } else {
            vec![DeferredDemand {
                binding: binding(tick),
                reasons: vec![DeliveryReason::MinimumGap],
            }]
        };
        d.record_deferrals(&defer).unwrap();
        l.commit(d).unwrap();
    }
    assert_eq!(l.defer_records().len(), 2);
    assert_eq!(l.defer_records()[0].observations, 2);
    assert_eq!(l.defer_records()[0].closed_at, Some(Tick(3)));
    assert_eq!(l.defer_records()[1].first_tick, Tick(4));
}

#[test]
fn terminal_snapshot_keeps_lower_priority_context_without_changing_primary() {
    let mut ledger = Ledger::default();
    let delta = ledger.prepare(&admit()).unwrap();
    let reset = delta.effects.clone();
    ledger.commit(delta).unwrap();
    let mut f = frame(2);
    ack(&mut f, &reset, false);
    f.observations[0].own = OwnDeliveryFact::Destroyed;
    let mut current = binding(2);
    current.active = false;
    current.deadline = Tick(2);
    current.expires = Tick(2);
    f.observations[0].binding = Some(current.clone());
    let mut proof = authority(2);
    proof.binding = current;
    f.observations[0].authority = Fact::Known(proof);
    ledger.commit(ledger.prepare(&f).unwrap()).unwrap();
    let record = &ledger.records()[0];
    assert_eq!(record.outcome, DeliveryOutcome::LostBeforeJoin);
    assert_eq!(record.reason, Some(DeliveryReason::LostBeforeJoin));
    assert_eq!(
        record.terminal_context,
        vec![
            DeliveryReason::ResetFailed,
            DeliveryReason::Deadline,
            DeliveryReason::Expiry,
            DeliveryReason::MissionTerminal
        ]
    );
    let history = record.terminal_context.clone();
    ledger.commit(ledger.prepare(&frame(3)).unwrap()).unwrap();
    assert_eq!(ledger.records()[0].terminal_context, history);
    assert_eq!(ledger.records()[0].outcome, DeliveryOutcome::LostBeforeJoin);
}

#[test]
fn whole_ledger_finite_check_spans_distinct_outcome_bins_before_commit() {
    let mut ledger = Ledger::default();
    let value = f64::MAX * 0.6;
    let mut first = admit();
    first.admissions[0].admitted_value = value;
    ledger.commit(ledger.prepare(&first).unwrap()).unwrap();
    let mut lost = frame(2);
    lost.observations[0].own = OwnDeliveryFact::Destroyed;
    ledger.commit(ledger.prepare(&lost).unwrap()).unwrap();
    assert_eq!(ledger.summary().unwrap().admitted_values[2], value);
    let before = ledger.clone();
    let mut next = frame(3);
    next.observations[0].own = OwnDeliveryFact::Destroyed;
    let mut admission = admit().admissions.remove(0);
    admission.key.unit = UnitId(2);
    admission.key.mission.id = MissionId(2);
    admission.batch = BatchId(2);
    admission.transferred_at = Tick(3);
    admission.binding = binding(3);
    admission.binding.recipient = PlatoonId(2);
    admission.binding.mission = admission.key.mission;
    admission.binding.assigned = vec![UnitId(2)];
    admission.admitted_value = value;
    let mut proof = authority(3);
    proof.unit = UnitId(2);
    proof.binding = admission.binding.clone();
    next.observations.push(EpisodeObservation {
        key: admission.key,
        current_token: Some(admission.key.receiver_token),
        binding: Some(admission.binding.clone()),
        own: OwnDeliveryFact::Alive {
            position: point(),
            active: true,
            observed_value: Some(40.0),
        },
        heading: None,
        anchor: Some(point()),
        spatial_anchor: None,
        authority: Fact::Known(proof),
        step: None,
        requalification: None,
        step_blocker: None,
    });
    next.admissions.push(admission);
    assert_eq!(
        ledger.prepare(&next).unwrap_err(),
        DeliveryError(DeliveryReason::CounterOverflow)
    );
    assert_eq!(ledger, before);
}
