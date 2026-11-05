use super::*;
fn fixture(tick: u64) -> (ActorSnapshot, MissionOrder, Roster) {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/refuge-paired-contact-v10.json")).unwrap();
    let row = v["frames"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["tick"] == tick)
        .unwrap();
    let s: ActorSnapshot = serde_json::from_value(row["snapshot"].clone()).unwrap();
    s.validate().unwrap();
    let o: MissionOrder = serde_json::from_value(v["order"].clone()).unwrap();
    o.validate(s.tick).unwrap();
    let mut roster = Roster::default();
    for r in row["ownership"].as_array().unwrap() {
        roster
            .insert(
                UnitId(r["unit"].as_u64().unwrap()),
                ControllerId(r["owner"].as_u64().unwrap()),
                UnitRole::Combat,
            )
            .unwrap();
    }
    (s, o, roster)
}
fn commands(
    s: &ActorSnapshot,
    o: &MissionOrder,
    r: &Roster,
    e: &mut RefugeEscapeLedger,
) -> Vec<CommandProposal> {
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    let controlled = stations.iter().map(|p| p.unit).collect::<Vec<_>>();
    let g = movement_guards(s, stations);
    let mut nav = RefugeNavigationLedger::default();
    let mut next = 10000 + s.tick.0 * 1000;
    commands_with_recovery(o, s, &controlled, r, &g, &mut next, e, &mut nav)
        .unwrap()
        .0
}
fn next_frame(s: &mut ActorSnapshot) {
    s.tick = Tick(s.tick.0 + 1);
    for f in s.own_ground_updates.values_mut() {
        f.observed_at = s.tick;
        f.combat_time += ground_forecast::STEP;
    }
}
fn accepted(out: &[CommandProposal]) -> AdapterFeedback {
    AdapterFeedback {
        commands: out
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    }
}
#[test]
fn both_actual_issued_holds_and_later_acks_precede_the_first_move() {
    let (mut s, o, r) = fixture(246);
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    let m = UnitId(4294967300);
    let p = UnitId(4294967312);
    assert_eq!(e.attempts[&m].pulses, 0);
    assert!(e.attempts[&m].started.is_none());
    assert!(e.attempts[&m].sealed_pose.is_none());
    e.issued(&s, &out);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&out));
    let out = commands(&s, &o, &r, &mut e);
    eprintln!("PAIR_NEXT {}", serde_json::to_string(&e.reports()).unwrap());
    assert!(e.attempts[&m].initial_cancel.ack);
    assert!(e.attempts[&m].pair.as_ref().unwrap().hold.ack);
    assert!(
        out.iter().any(|x| x.command.unit() == m
            && matches!(
                x.command,
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                }
            )),
        "full current uncertainty/union/guardian proof must admit a real bounded first Move"
    );
    assert!(out.iter().any(|x|x.command.unit()==p&&matches!(x.command,CoreCommand::CancelOrders{..})));
    assert_eq!(
        e.attempts[&m].pulses, 0,
        "a proposal is not an actual start"
    );
    e.issued(&s, &out);
    assert_eq!(e.attempts[&m].pulses, 1);
    assert_eq!(e.attempts[&m].started, Some(s.tick));
}
#[test]
fn peer_missing_ack_or_wrong_token_cannot_start_pulse() {
    for wrong_token in [false, true] {
        let (mut s, o, mut r) = fixture(246);
        let mut e = RefugeEscapeLedger::default();
        let out = commands(&s, &o, &r, &mut e);
        e.issued(&s, &out);
        let m = UnitId(4294967300);
        let peer = UnitId(4294967312);
        let mut f = accepted(&out);
        f.commands.retain(|a| {
            out.iter()
                .find(|p| p.id == a.proposal)
                .unwrap()
                .command
                .unit()
                != peer
        });
        if wrong_token {
            let t = r.token(peer).unwrap();
            r.transfer(peer, t, ControllerId(99), s.tick).unwrap();
            f = accepted(&out);
        }
        next_frame(&mut s);
        e.observe(&o, &s, &r, &f);
        let out = commands(&s, &o, &r, &mut e);
        assert_eq!(e.attempts[&m].phase, Phase::Blocked);
        assert_eq!(e.attempts[&m].pulses, 0);
        assert!(
            out.iter()
                .filter(|p| [m, peer].contains(&p.command.unit()))
                .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
        );
    }
}
#[test]
fn zero_displacement_does_not_turn_an_unknown_peer_interval_into_zero() {
    let (mut s, o, r) = fixture(246);
    let peer = UnitId(4294967312);
    s.own_ground_motion.get_mut(&peer).unwrap().drive_speed = None;
    let mut e = RefugeEscapeLedger::default();
    let _ = commands(&s, &o, &r, &mut e);
    assert!(!e.active(peer));
    assert!(e.attempts.is_empty());
}
#[test]
fn half_share_identity_protects_both_endpoints_and_refuses_nonidentity_or_coincident() {
    let (s, _, _) = fixture(246);
    let a = s.own(UnitId(4294967300)).unwrap().position;
    let b = s.own(UnitId(4294967312)).unwrap().position;
    assert!(pair::identity_box(a, a, 11., b, 15.5));
    assert_eq!(pair::separated_pair(a, 11., b, 15.5), (a, b));
    assert!(
        pair::identity_box(b, b, 15.5, a, 11.),
        "same actual pair with opposite mover identity"
    );
    assert!(!pair::identity_box(
        Point2::new(100., 100.),
        Point2::new(100., 100.),
        11.,
        Point2::new(125., 100.),
        15.5
    ));
    assert!(!pair::identity_box(a, a, 11., a, 15.5));
    assert!(
        !pair::identity_box(
            Point2::new(a.x - 0.01, a.z - 0.01),
            Point2::new(a.x + 0.01, a.z + 0.01),
            11.,
            b,
            15.5
        ),
        "uncertain boxes that permit real separation are refused"
    );
}
#[test]
fn half_share_model_matches_2880_actual_native_two_mobile_kernel_vectors() {
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/refuge-pair-native-parity-v10.json"
    ))
    .unwrap();
    let rows = v["vectors"].as_array().unwrap();
    assert_eq!(rows.len(), 2880);
    let mut nonidentity = 0;
    let mut certified = 0;
    for row in rows {
        let a: Point2 = serde_json::from_value(row["before"].clone()).unwrap();
        let b: Point2 = serde_json::from_value(row["peer_before"].clone()).unwrap();
        let r = row["radius"].as_f64().unwrap() as f32;
        let br = row["peer_radius"].as_f64().unwrap() as f32;
        let after: Point2 = serde_json::from_value(row["after"].clone()).unwrap();
        let peer_after: Point2 = serde_json::from_value(row["peer_after"].clone()).unwrap();
        let actual = (after, peer_after);
        assert_eq!(
            pair::separated_pair(a, r, b, br),
            actual,
            "exact actual native single pass: {row}"
        );
        if actual != (a, b) {
            nonidentity += 1;
        }
        if pair::identity_box(a, a, r, b, br) {
            certified += 1;
            assert_eq!(
                actual,
                (a, b),
                "identity predicate never hides actual native separation"
            );
        }
    }
    assert!(nonidentity > 0 && certified > 0);
    eprintln!(
        "ACTUAL_NATIVE_HALF_SHARE_PARITY vectors={} certified_singletons={certified} nonidentity_refused={nonidentity}; no World",
        rows.len()
    );
}
#[test]
fn near_half_ulp_tie_cannot_hide_the_other_mobile_endpoint_correction() {
    let a = Point2::new(1536., 1024.);
    let b = Point2::new(1562.5f32.next_down(), 1024.);
    assert_ne!(pair::separated_pair(a, 11., b, 15.5), (a, b));
    assert!(!pair::identity_box(a, a, 11., b, 15.5));
    assert!(!pair::identity_box(
        a,
        Point2::new(a.x.next_up(), a.z),
        11.,
        b,
        15.5
    ));
    assert!(
        pair::identity_box(a, a, 11., Point2::new(1562.5, 1024.), 15.5),
        "actual full-clear boundary needs no radius change"
    );
}
#[test]
fn third_overlap_and_zero_nominal_mobility_cannot_arm_a_two_mobile_exception() {
    for third in [false, true] {
        let (mut s, o, r) = fixture(246);
        if third {
            let p = s.own(UnitId(4294967300)).unwrap().position;
            s.units
                .iter_mut()
                .find(|u| u.id == UnitId(4294967296))
                .unwrap()
                .position = p;
        } else {
            s.units
                .iter_mut()
                .find(|u| u.id == UnitId(4294967312))
                .unwrap()
                .speed = 0.;
        }
        let mut e = RefugeEscapeLedger::default();
        e.prepare_pairs(&o, &s, &r);
        assert!(e.attempts.is_empty());
    }
}
#[test]
fn private_free_current_interval_motor_composition_completes_and_resumes_both_original_stations() {
    let (mut s, o, r) = fixture(246);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    let mut e = RefugeEscapeLedger::default();
    let mut feedback = AdapterFeedback::default();
    let mut speed = 0.;
    let mut goal = None;
    let mut completed = false;
    let mut resumed = BTreeSet::new();
    let mut next = 900000;
    let mut nav = RefugeNavigationLedger::default();
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    let cohort = stations.iter().map(|p| p.unit).collect::<Vec<_>>();
    for _ in 0..55 {
        if !e.attempts.is_empty() {
            e.observe(&o, &s, &r, &feedback);
        }
        let guards = movement_guards(&s, stations);
        let (out, report) =
            commands_with_recovery(&o, &s, &cohort, &r, &guards, &mut next, &mut e, &mut nav)
                .unwrap();
        assert!(
            !report.settled,
            "pair completion never removes original named station obligations"
        );
        if e.attempts
            .get(&m)
            .is_some_and(|a| a.phase == Phase::Completed)
        {
            completed = true;
        }
        if e.attempts
            .get(&m)
            .is_some_and(|a| a.phase == Phase::Blocked)
        {
            eprintln!(
                "LIFECYCLE_BLOCK tick{} {} actorMotion={:?} heading={:?}",
                s.tick.0,
                serde_json::to_string(&e.reports()).unwrap(),
                s.own_ground_motion[&m],
                s.own_kinematics[&m]
            );
            break;
        }
        for p in out.iter().filter(|p| [m, peer].contains(&p.command.unit())) {
            if let CoreCommand::CombatIntent {
                destination: Some(to),
                ..
            } = p.command
            {
                if completed {
                    resumed.insert(p.command.unit());
                    assert!(point_distance(s.own(p.command.unit()).unwrap().position, to) > 0.5);
                }
                if p.command.unit() == m {
                    goal = Some(to);
                }
            } else if p.command.unit() == m {
                goal = None;
            }
        }
        e.issued(&s, &out);
        feedback = accepted(&out);
        if resumed.len() == 2 {
            break;
        }
        // Collision-free native motor helper, independently checked against the
        // real kernel in separate receipts. Only PUBLIC pose/heading are supplied
        // back to policy; full drive uncertainty is retained and contracted solely
        // by the actual issued/ACK source certificate.
        let u = s.own(m).unwrap().clone();
        let (motion, _, _) = current_motion(&s, m).unwrap();
        let (position, heading, next_speed) =
            ground_forecast::native_drive_step(u.position, u.speed, goal, motion, speed).unwrap();
        speed = next_speed;
        let pp = s.own(peer).unwrap().position;
        let (position, held) = pair::separated_pair(position, 11., pp, 15.5);
        assert_eq!(
            held, pp,
            "native pair separation must remain identity for held endpoint"
        );
        s.units.iter_mut().find(|u| u.id == m).unwrap().position = position;
        s.own_kinematics.get_mut(&m).unwrap().heading = heading;
        s.own_kinematics.get_mut(&m).unwrap().realized_velocity = Some(Point2::new(
            (position.x - u.position.x) * 30.,
            (position.z - u.position.z) * 30.,
        ));
        let bound = if e.attempts[&m].started.is_none() {
            let old = s.own_ground_motion[&m].drive_speed.unwrap();
            let (l, h) = ground_forecast::next_control_interval(
                u.position, u.speed, None, motion, old.lower, old.upper, true,
            )
            .unwrap();
            DriveSpeedInterval { lower: l, upper: h }
        } else {
            DriveSpeedInterval {
                lower: 0.,
                upper: u.speed,
            }
        };
        s.own_ground_motion.insert(
            m,
            OwnGroundMotion {
                drive_speed: Some(bound),
                route_destination: goal,
                braking_only: goal.is_none(),
            },
        );
        next_frame(&mut s);
    }
    assert!(completed);
    assert_eq!(resumed, BTreeSet::from([m, peer]));
    assert_eq!(e.attempts[&m].pulses, 1);
    assert!(e.attempts[&m].max_envelope <= 64.);
}
#[test]
fn suppressed_move_cannot_spend_a_start_or_become_an_acknowledged_attempt() {
    let (mut s, o, r) = fixture(246);
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    e.issued(&s, &out);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&out));
    let _suppressed = commands(&s, &o, &r, &mut e);
    let m = UnitId(4294967300);
    assert_eq!(e.attempts[&m].phase, Phase::ProposedMove);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &Default::default());
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    assert_eq!(e.attempts[&m].pulses, 0);
    assert!(e.attempts[&m].started.is_none());
}
#[test]
fn pair_uses_original_detection_origins_and_never_renews_shared_participation() {
    let (mut s, o, r) = fixture(65);
    let origins = [
        s.own(UnitId(4294967300)).unwrap().position,
        s.own(UnitId(4294967312)).unwrap().position,
    ];
    let mut e = RefugeEscapeLedger::default();
    e.prepare_pairs(&o, &s, &r);
    assert!(e.attempts.is_empty());
    s = fixture(246).0;
    e.prepare_pairs(&o, &s, &r);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    assert_eq!(e.attempts[&m].origin, origins[0]);
    assert_eq!(e.attempts[&m].pair.as_ref().unwrap().origin, origins[1]);
    e.attempts.get_mut(&m).unwrap().phase = Phase::Completed;
    let mut altered = s.clone();
    altered
        .units
        .iter_mut()
        .find(|u| u.id == peer)
        .unwrap()
        .position = Point2::new(1400., 800.);
    e.prepare_pairs(&o, &altered, &r);
    assert_eq!(e.attempts.len(), 1);
    assert_eq!(
        e.pair_owner(peer),
        Some(m),
        "partner/mechanism switch cannot free participant"
    );
}
#[test]
fn source_interval_or_new_other_body_cannot_be_masked_by_the_original_pair_floor() {
    let (mut s, o, r) = fixture(246);
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    e.issued(&s, &out);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&out));
    let _ = commands(&s, &o, &r, &mut e);
    let m = UnitId(4294967300);
    let a = &e.attempts[&m];
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    let p = stations.iter().find(|p| p.unit == m).unwrap();
    let guard = RouteMovementGuard::default();
    let mut uncertain = s.clone();
    uncertain.own_ground_motion.get_mut(&m).unwrap().drive_speed = Some(DriveSpeedInterval {
        lower: 0.,
        upper: 87.,
    });
    assert!(
        qualify(a, &o, &uncertain, p, &guard, a.target).is_none(),
        "full interval cannot be replaced by the zero midpoint/corners"
    );
    let other = UnitId(4294967296);
    let position = s.own(m).unwrap().position;
    s.units.iter_mut().find(|u| u.id == other).unwrap().position = position;
    assert!(
        qualify(a, &o, &s, p, &guard, a.target).is_none(),
        "unrelated equal-coordinate body never joins the overlap exception"
    );
}
#[test]
fn conflicting_external_cancel_blocks_only_the_named_pair_and_excludes_its_move() {
    let (mut s, o, r) = fixture(246);
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    e.issued(&s, &out);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&out));
    let _ = commands(&s, &o, &r, &mut e);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    e.conflicting_cancel(&BTreeMap::from([(ProposalId(99999999), peer)]), s.tick);
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    assert!(e.current_recovery_ids(s.tick).is_empty());
    assert_eq!(e.attempts[&m].pulses, 0);
    assert!(
        !e.attempts[&m]
            .pair
            .as_ref()
            .unwrap()
            .hold
            .proposal
            .is_some_and(|p| p == ProposalId(99999999))
    );
}
#[test]
fn stricter_peer_cancel_must_final_issue_a_mover_cancel_for_its_persistent_old_move() {
    let (mut s, o, r) = fixture(246);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    let mut e = RefugeEscapeLedger::default();
    let holds = commands(&s, &o, &r, &mut e);
    e.issued(&s, &holds);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&holds));
    let first = commands(&s, &o, &r, &mut e);
    e.issued(&s, &first);
    let old = first
        .iter()
        .find(|p| p.command.unit() == m)
        .unwrap()
        .clone();
    let mut scheduler = crate::scheduler::Scheduler::default();
    scheduler.set_mission(Some(o.key()));
    scheduler.set_region(Some(o.region));
    scheduler.submit(old.clone());
    assert_eq!(scheduler.drain(s.tick, &r), vec![old.clone()]);
    scheduler
        .acknowledge(CommandResult {
            proposal: old.id,
            accepted: true,
            reason: None,
        })
        .unwrap();
    let target = e.attempts[&m].target;
    let u = s.own(m).unwrap();
    let (motion, _, _) = current_motion(&s, m).unwrap();
    let heading = ground_forecast::native_first_control(u.position, u.speed, target, motion)
        .unwrap()
        .1;
    s.own_kinematics.get_mut(&m).unwrap().heading = heading;
    s.own_ground_motion.get_mut(&m).unwrap().route_destination = target;
    s.own_ground_motion.get_mut(&m).unwrap().braking_only = false;
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&first));
    let current = commands(&s, &o, &r, &mut e);
    assert_eq!(e.attempts[&m].phase, Phase::Moving);
    for p in current {
        scheduler.submit(p);
    }
    scheduler.submit(CommandProposal {
        id: ProposalId(99999999),
        owner: r.token(peer).unwrap().owner,
        epoch: 1,
        mission: Some(o.key()),
        valid_until: o.expires,
        command: CoreCommand::CancelOrders { unit: peer },
    });
    let units = e.participant_units();
    let before = e.current_recovery_ids(s.tick);
    let cancels = scheduler.pending_cancel_ids(&units);
    e.conflicting_cancel(&cancels, s.tick);
    let converted = scheduler.cancel_pending_recovery_moves(&e.conflict_units(s.tick), &before);
    e.converted_cancels(s.tick, &converted);
    let cancels = scheduler.pending_cancel_ids(&units);
    let mut allowed = e.current_recovery_ids(s.tick);
    allowed.extend(cancels.keys().copied());
    scheduler.gate_pending_units(&units, &allowed);
    let final_commands = scheduler.drain(s.tick, &r);
    assert!(
        final_commands
            .iter()
            .any(|p| p.command == CoreCommand::CancelOrders { unit: m }),
        "dropping the new proposal cannot stop the OLD accepted persistent Move; a legitimate current mover Cancel must really final-drain: {final_commands:?}"
    );
    assert!(!final_commands.iter().any(|p|p.command.unit()==m&&matches!(p.command,CoreCommand::CombatIntent{..})));
    assert_eq!(e.attempts[&m].pulses, 1);
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    e.issued(&s, &final_commands);
    let termination = &e.attempts[&m].pair.as_ref().unwrap().termination;
    assert_eq!(termination.issued, Some(s.tick));
    assert!(termination.acknowledged.is_none());
    s.own_ground_motion.get_mut(&m).unwrap().drive_speed = None;
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&final_commands));
    let termination = &e.attempts[&m].pair.as_ref().unwrap().termination;
    assert_eq!(termination.acknowledged, Some(true));
    assert_eq!(
        termination.stop_delivery,
        "actual_cancel_acknowledged_stop_not_inferred"
    );
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    assert_eq!(e.attempts[&m].pulses, 1);
}
#[test]
fn earlier_binding_removal_never_resurrects_a_move_or_claims_delivery_of_a_stop() {
    let (mut s, o, r) = fixture(246);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    let mut e = RefugeEscapeLedger::default();
    let holds = commands(&s, &o, &r, &mut e);
    e.issued(&s, &holds);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&holds));
    let first = commands(&s, &o, &r, &mut e);
    e.issued(&s, &first);
    let mut scheduler = crate::scheduler::Scheduler::default();
    scheduler.set_mission(Some(o.key()));
    let old = first
        .iter()
        .find(|p| p.command.unit() == m)
        .unwrap()
        .clone();
    scheduler.submit(old.clone());
    assert_eq!(scheduler.drain(s.tick, &r), vec![old.clone()]);
    scheduler
        .acknowledge(CommandResult {
            proposal: old.id,
            accepted: true,
            reason: None,
        })
        .unwrap();
    let u = s.own(m).unwrap();
    let target = e.attempts[&m].target;
    let (motion, _, _) = current_motion(&s, m).unwrap();
    let heading = ground_forecast::native_first_control(u.position, u.speed, target, motion)
        .unwrap()
        .1;
    s.own_kinematics.get_mut(&m).unwrap().heading = heading;
    s.own_ground_motion.get_mut(&m).unwrap().route_destination = target;
    s.own_ground_motion.get_mut(&m).unwrap().braking_only = false;
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&first));
    let current = commands(&s, &o, &r, &mut e);
    assert_eq!(e.attempts[&m].phase, Phase::Moving);
    let before = e.current_recovery_ids(s.tick);
    for p in current {
        scheduler.submit(p);
    }
    scheduler.discard_pending_units(&BTreeSet::from([m]));
    scheduler.submit(CommandProposal {
        id: ProposalId(99999999),
        owner: r.token(peer).unwrap().owner,
        epoch: 1,
        mission: Some(o.key()),
        valid_until: o.expires,
        command: CoreCommand::CancelOrders { unit: peer },
    });
    let units = e.participant_units();
    let cancels = scheduler.pending_cancel_ids(&units);
    e.conflicting_cancel(&cancels, s.tick);
    let converted = scheduler.cancel_pending_recovery_moves(&e.conflict_units(s.tick), &before);
    assert!(converted.is_empty());
    e.converted_cancels(s.tick, &converted);
    let cancels = scheduler.pending_cancel_ids(&units);
    let mut allowed = e.current_recovery_ids(s.tick);
    allowed.extend(cancels.keys().copied());
    scheduler.gate_pending_units(&units, &allowed);
    let final_commands = scheduler.drain(s.tick, &r);
    assert!(!final_commands.iter().any(|p| p.command.unit() == m));
    e.issued(&s, &final_commands);
    let termination = &e.attempts[&m].pair.as_ref().unwrap().termination;
    assert!(
        termination.current_cancel.is_none()
            && termination.issued.is_none()
            && termination.acknowledged.is_none()
    );
    assert_eq!(
        termination.stop_delivery,
        "unknown_no_current_controller_cancel"
    );
    assert_eq!(e.attempts[&m].pulses, 1);
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
}
#[test]
fn missing_ack_for_an_actually_issued_move_cannot_leave_the_old_hold_cancel_suppressing_stop() {
    let (mut s, o, r) = fixture(246);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    let mut e = RefugeEscapeLedger::default();
    let holds = commands(&s, &o, &r, &mut e);
    let mut scheduler = crate::scheduler::Scheduler::default();
    scheduler.set_mission(Some(o.key()));
    for p in holds
        .into_iter()
        .filter(|p| [m, peer].contains(&p.command.unit()))
    {
        scheduler.submit(p);
    }
    let holds = scheduler.drain(s.tick, &r);
    assert_eq!(holds.len(), 2);
    e.issued(&s, &holds);
    for f in accepted(&holds).commands {
        scheduler.acknowledge(f).unwrap();
    }
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&holds));
    let first = commands(&s, &o, &r, &mut e);
    for p in first
        .into_iter()
        .filter(|p| [m, peer].contains(&p.command.unit()))
    {
        scheduler.submit(p);
    }
    let actual_move = scheduler.drain(s.tick, &r);
    assert_eq!(actual_move.len(), 1);
    assert!(matches!(
        actual_move[0].command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            ..
        }
    ));
    e.issued(&s, &actual_move);
    assert_eq!(e.attempts[&m].pulses, 1);
    let u = s.own(m).unwrap();
    let target = e.attempts[&m].target;
    let (motion, _, _) = current_motion(&s, m).unwrap();
    let heading = ground_forecast::native_first_control(u.position, u.speed, target, motion)
        .unwrap()
        .1;
    s.own_kinematics.get_mut(&m).unwrap().heading = heading;
    s.own_ground_motion.get_mut(&m).unwrap().route_destination = target;
    s.own_ground_motion.get_mut(&m).unwrap().braking_only = false;
    next_frame(&mut s);
    e.observe(&o, &s, &r, &Default::default());
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    let stops = commands(&s, &o, &r, &mut e);
    for p in stops
        .into_iter()
        .filter(|p| [m, peer].contains(&p.command.unit()))
    {
        scheduler.submit(p);
    }
    let units = e.participant_units();
    let cancels = scheduler.pending_cancel_ids(&units);
    let mut allowed = e.current_recovery_ids(s.tick);
    allowed.extend(cancels.keys().copied());
    scheduler.gate_pending_units(&units, &allowed);
    scheduler.mark_paired_cancel_delivery(cancels.keys().copied().collect());
    let final_stop = scheduler.drain(s.tick, &r);
    assert!(
        final_stop
            .iter()
            .any(|p| p.command == CoreCommand::CancelOrders { unit: m }),
        "the newer actual Move remains inflight; missing its ACK must not let the old accepted hold suppress the current real stop: {final_stop:?}"
    );
    assert_eq!(e.attempts[&m].pulses, 1);
    assert_eq!(e.attempts[&m].phase, Phase::Blocked);
    e.issued(&s, &final_stop);
    let stop = final_stop
        .iter()
        .find(|p| p.command.unit() == m)
        .unwrap()
        .clone();
    assert_eq!(
        e.attempts[&m].pair.as_ref().unwrap().termination.issued,
        Some(s.tick)
    );
    scheduler
        .acknowledge(CommandResult {
            proposal: actual_move[0].id,
            accepted: true,
            reason: None,
        })
        .unwrap();
    let repeated = CommandProposal {
        id: ProposalId(stop.id.0 + 1000000),
        ..stop.clone()
    };
    scheduler.submit(repeated.clone());
    scheduler.mark_paired_cancel_delivery(BTreeSet::from([repeated.id]));
    assert!(
        scheduler.drain(s.tick, &r).is_empty(),
        "newer actual Cancel restores duplicate suppression despite late older Move ACK"
    );
    next_frame(&mut s);
    s.own_ground_motion.get_mut(&m).unwrap().drive_speed = None;
    let mut missing = e.clone();
    missing.observe(&o, &s, &r, &Default::default());
    let t = &missing.attempts[&m].pair.as_ref().unwrap().termination;
    assert!(t.acknowledged.is_none());
    assert_eq!(missing.attempts[&m].phase, Phase::Blocked);
    let mut rejected = e.clone();
    rejected.observe(
        &o,
        &s,
        &r,
        &AdapterFeedback {
            commands: vec![CommandResult {
                proposal: stop.id,
                accepted: false,
                reason: Some("source stop rejection".into()),
            }],
            ..Default::default()
        },
    );
    let t = &rejected.attempts[&m].pair.as_ref().unwrap().termination;
    assert_eq!(t.acknowledged, Some(false));
    assert_eq!(t.stop_delivery, "cancel_rejected_or_transport_unknown");
    assert_eq!(rejected.attempts[&m].phase, Phase::Blocked);
    assert_eq!(rejected.attempts[&m].pulses, 1);
}
#[test]
fn pair_preserves_all_absolute_caps_and_full_parent_order_before_any_new_move() {
    for change in 0..6 {
        let (mut s, mut o, r) = fixture(246);
        let mut e = RefugeEscapeLedger::default();
        let out = commands(&s, &o, &r, &mut e);
        e.issued(&s, &out);
        next_frame(&mut s);
        e.observe(&o, &s, &r, &accepted(&out));
        let m = UnitId(4294967300);
        match change {
            0 => {
                e.attempts.get_mut(&m).unwrap().pulses = 8;
            }
            1 => {
                e.attempts.get_mut(&m).unwrap().started = Some(Tick(s.tick.0 - 121));
            }
            2 => {
                o.deadline = Tick(o.deadline.0 + 1);
            }
            3 => {
                o.rally.x += 1.;
            }
            4 => {
                e.attempts.get_mut(&m).unwrap().origin.x -= 65.;
            }
            _ => {
                e.attempts
                    .get_mut(&m)
                    .unwrap()
                    .pair
                    .as_mut()
                    .unwrap()
                    .origin
                    .x -= 65.;
            }
        }
        if matches!(change, 1 | 4) {
            next_frame(&mut s);
            e.observe(&o, &s, &r, &Default::default());
        }
        let out = commands(&s, &o, &r, &mut e);
        assert_eq!(e.attempts[&m].phase, Phase::Blocked, "change{change}");
        assert!(
            !out.iter().any(|p| p.command.unit() == m
                && matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        ..
                    }
                )),
            "change{change}"
        );
    }
}
#[test]
fn a_completed_static_attempt_cannot_renew_its_participation_by_joining_a_pair() {
    let (mut s, o, p, t, mut e) = super::safety_review_tests::fixture();
    let peer = s
        .units
        .iter()
        .find(|u| u.id != p.unit && u.role == UnitRole::Combat && u.definition == "armpw")
        .unwrap()
        .id;
    e.attempts.get_mut(&p.unit).unwrap().phase = Phase::Completed;
    let mut roster = Roster::default();
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    for q in stations {
        roster.insert(q.unit, t.owner, UnitRole::Combat).unwrap();
    }
    for (id, pos) in [
        (p.unit, Point2::new(2300., 600.)),
        (peer, Point2::new(2326.4999, 600.)),
    ] {
        s.units.iter_mut().find(|u| u.id == id).unwrap().position = pos;
        s.own_ground_motion.insert(
            id,
            OwnGroundMotion {
                drive_speed: Some(DriveSpeedInterval {
                    lower: 0.,
                    upper: 0.,
                }),
                route_destination: None,
                braking_only: true,
            },
        );
        let definition = s.own(id).unwrap().definition.clone();
        s.own_ground_updates.insert(
            id,
            OwnGroundUpdate {
                observed_at: s.tick,
                combat_time: 0.,
                definition,
                alive: true,
                active: true,
                enabled: true,
                powered: true,
                building: false,
                stunned: false,
            },
        );
    }
    e.prepare_pairs(&o, &s, &roster);
    assert_eq!(e.attempts.len(), 1);
    assert!(e.attempts[&p.unit].pair.is_none());
    assert_eq!(
        e.attempts[&p.unit].pulses, 1,
        "old static start count is never replaced"
    );
}
#[test]
fn the_new_pending_gate_and_navigation_skip_exclude_an_active_static_attempt() {
    let (_, _, p, _, e) = super::safety_review_tests::fixture();
    assert!(e.active(p.unit));
    assert!(!e.paired_active(p.unit));
    assert!(e.participant_units().is_empty());
}
#[test]
fn held_peer_unknown_terrain_class_cannot_borrow_the_movers_permission() {
    let (mut s, o, r) = fixture(246);
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    e.issued(&s, &out);
    next_frame(&mut s);
    e.observe(&o, &s, &r, &accepted(&out));
    let _ = commands(&s, &o, &r, &mut e);
    let m = UnitId(4294967300);
    let peer = UnitId(4294967312);
    let a = &e.attempts[&m];
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    let p = stations.iter().find(|p| p.unit == m).unwrap();
    s.own_movement_classes.remove(&peer);
    assert!(
        qualify(a, &o, &s, p, &Default::default(), a.target).is_none(),
        "held peer needs its OWN current terrain/body/mission proof"
    );
}
fn source_context53() -> (ActorSnapshot, MissionOrder, Roster, UnitId, UnitId) {
    let v: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/refuge-settled-intake-53-source.json"
    ))
    .unwrap();
    let mut s: ActorSnapshot = serde_json::from_value(v["snapshot"].clone()).unwrap();
    s.tick = Tick(246);
    s.contacts.clear();
    let mover = s
        .units
        .iter()
        .find(|u| u.role == UnitRole::Combat && u.definition == "armpw")
        .unwrap()
        .id;
    let peer = s
        .units
        .iter()
        .find(|u| u.id > mover && u.role == UnitRole::Combat && u.definition == "armflash")
        .unwrap()
        .id;
    let (captured, mut order, _) = fixture(246);
    for (id, source) in [(mover, UnitId(4294967300)), (peer, UnitId(4294967312))] {
        s.units.iter_mut().find(|u| u.id == id).unwrap().position =
            captured.own(source).unwrap().position;
        s.own_kinematics
            .insert(id, captured.own_kinematics[&source]);
        s.own_ground_motion
            .insert(id, captured.own_ground_motion[&source]);
        let mut status = captured.own_ground_updates[&source].clone();
        status.observed_at = s.tick;
        s.own_ground_updates.insert(id, status);
    }
    for f in s.own_ground_updates.values_mut() {
        f.observed_at = s.tick;
    }
    s.own_route_grid = captured.own_route_grid;
    let cohort = s
        .units
        .iter()
        .filter(|u| u.role == UnitRole::Combat)
        .map(|u| u.id)
        .collect::<Vec<_>>();
    assert_eq!(cohort.len(), 53);
    let (region, stations) = layout(&s, &cohort, Point2::new(2300., 768.), 96.).unwrap();
    order.success = SuccessCondition::SettleFormation {
        region,
        stations,
        spacing: 96.,
        tolerance: 4.,
        max_speed: 1.,
    };
    order.rally = region.center;
    let mut roster = Roster::default();
    for (i, id) in cohort.iter().enumerate() {
        roster
            .insert(*id, ControllerId(11 + (i / 16) as u64), UnitRole::Combat)
            .unwrap();
    }
    s.validate().unwrap();
    order.validate(s.tick).unwrap();
    (s, order, roster, mover, peer)
}
#[test]
fn full_current_source_cost_and_larger_cohort_behavior_are_measured_for25_and53() {
    for count in [25, 53] {
        let mut maximum = 0;
        let start = std::time::Instant::now();
        for _ in 0..8 {
            let (mut s, o, r, m, peer) = if count == 25 {
                let (s, o, r) = fixture(246);
                (s, o, r, UnitId(4294967300), UnitId(4294967312))
            } else {
                source_context53()
            };
            let mut e = RefugeEscapeLedger::default();
            let out = commands(&s, &o, &r, &mut e);
            assert!(e.active(m) && e.active(peer));
            e.issued(&s, &out);
            next_frame(&mut s);
            e.observe(&o, &s, &r, &accepted(&out));
            let out = commands(&s, &o, &r, &mut e);
            assert!(out.iter().any(|p| p.command.unit() == m
                && matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        ..
                    }
                )));
            maximum = maximum.max(e.attempts[&m].candidate_count);
        }
        let micros = start.elapsed().as_micros();
        eprintln!(
            "PAIRED_SOURCE_FULL_CONTEXT named={count} samples8 total_us={micros} mean_us={} max_candidates={maximum}; full current commands/intake-free formation+pair hold/ACK+interval admission; fixture parse included; flat2x2 only; 53 is explicit synthetic stopped-pair/layout context, no World/episode performance",
            micros / 8
        );
    }
}
#[test]
fn actual_stopped_pair_is_claimed_once_under_both_legitimate_tokens() {
    let (s, o, r) = fixture(246);
    let mover = UnitId(4294967300);
    let peer = UnitId(4294967312);
    assert_eq!(r.token(mover).unwrap().owner, ControllerId(11));
    assert_eq!(r.token(peer).unwrap().owner, ControllerId(12));
    assert_eq!(o.recipient, ControllerId(10));
    let d = point_distance(
        s.own(mover).unwrap().position,
        s.own(peer).unwrap().position,
    );
    assert_eq!(d, 26.499976105555522);
    for id in [mover, peer] {
        assert_eq!(
            current_motion(&s, id).map(|(_, l, h)| (l, h)),
            Some((0., 0.))
        );
        assert!(s.own_ground_motion[&id].braking_only);
    }
    assert!(s.current_contacts().next().is_none());
    let mut e = RefugeEscapeLedger::default();
    let out = commands(&s, &o, &r, &mut e);
    for id in [mover, peer] {
        let p = out.iter().find(|p| p.command.unit() == id).unwrap();
        assert_eq!(p.owner, r.token(id).unwrap().owner);
        assert!(matches!(p.command, CoreCommand::CancelOrders { .. }));
    }
    assert!(
        e.active(mover) && e.active(peer),
        "both stopped members must share one claimed paired attempt; ordinary routing currently only cancels forever"
    );
}
