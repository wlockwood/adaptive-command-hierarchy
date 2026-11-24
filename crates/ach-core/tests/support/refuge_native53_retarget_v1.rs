use super::*;
#[path="refuge_native53_facts_v1.rs"]
mod facts;

fn replay(drop_stop_ack: bool) -> (RefugeEscapeLedger, ActorSnapshot, MissionOrder, FormationStation, OwnershipToken, Roster) {
    let (_, o, frames, roster) = facts::recovery();
    let id = UnitId(4294967343);
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else { panic!() };
    let p = stations.iter().find(|p| p.unit == id).unwrap().clone();
    let token = roster.token(id).unwrap();
    assert_eq!(token, OwnershipToken { owner: ControllerId(13), epoch: 1 });
    let mut ledger = RefugeEscapeLedger::default();
    let mut move_seen = false;
    let mut stop_seen = false;
    for (index, frame) in frames.iter().enumerate() {
        let s = &frame.snapshot;
        let mut feedback = frame.feedback.clone();
        if drop_stop_ack { feedback.commands.retain(|r| r.proposal != ProposalId(9287)); }
        if index > 0 { ledger.observe(&o, s, &roster, &feedback); }
        // Stop the counterfactual policy at its first safety divergence.
        // Afterwards only actual cancelled/braking snapshots and callbacks
        // are observed; no unexecuted new move receives an invented ACK.
        let selected = if s.tick <= Tick(255) { ledger.command(&o, s, &p, token, &Default::default()) } else { None };
        for actual in &frame.issued {
            if actual.id == ProposalId(8307) {
                assert_eq!(selected.as_ref(), Some(&actual.command));
                assert_eq!(s.tick, Tick(229)); move_seen = true;
            }
            if actual.id == ProposalId(9287) {
                assert_eq!(selected.as_ref(), Some(&CoreCommand::CancelOrders { unit: id }));
                assert_eq!(s.tick, Tick(255)); stop_seen = true;
            }
            ledger.proposal(id, actual.id, &actual.command, s.tick);
        }
        ledger.issued(s, &frame.issued);
    }
    assert!(move_seen && stop_seen);
    let s = frames.last().unwrap().snapshot.clone();
    assert_eq!(s.tick, Tick(300));
    let motion = s.own_ground_motion[&id];
    assert!(motion.braking_only && motion.route_destination.is_none());
    assert_eq!(motion.drive_speed, Some(DriveSpeedInterval { lower: 0., upper: 0. }));
    (ledger, s, o, p, token, roster)
}

#[test]
fn native53_retarget_actual_history_keeps_first_turn_only_pulse_and_original_caps() {
    let (ledger, s, o, p, token, _) = replay(false);
    let a = &ledger.attempts[&p.unit];
    assert_eq!(a.key, o.key()); assert_eq!(a.token, token);
    assert_eq!(a.initial_cancel.proposal, Some(ProposalId(6171)));
    assert!(a.initial_cancel.ack && a.move_ack);
    assert_eq!(a.started, Some(Tick(229))); assert_eq!(a.pulses, 1);
    assert_eq!(a.deadline, Tick(1740)); assert_eq!(a.expires, Tick(1800));
    assert_eq!(a.cell, (89, 49));
    assert_eq!(s.own(p.unit).unwrap().position, a.sealed_pose.unwrap());
}

#[test]
fn native53_retarget_after_actual_correlated_stop_proposes_within_same_attempt() {
    let (mut ledger, s, o, p, token, _) = replay(false);
    let original = ledger.attempts[&p.unit].clone();
    let selected = ledger.command(&o, &s, &p, token, &Default::default());
    let a = &ledger.attempts[&p.unit];
    assert!(a.stop_ack && a.stop_issued == Some(Tick(255)), "actual Cancel9287 feedback256 must be retained, not presumed");
    let Some(CoreCommand::CombatIntent { destination: Some(goal), target: None, pursuit: false, .. }) = selected else {
        panic!("actual current stop cannot retarget: {} {:?}", a.reason, a.phase)
    };
    assert_ne!(Some(goal), original.target);
    assert_eq!(a.grid.cell(goal), Some(a.cell));
    assert!(qualify(a, &o, &s, &p, &Default::default(), Some(goal)).is_some());
    assert_eq!(a.key, original.key); assert_eq!(a.token, original.token);
    assert_eq!(a.origin, original.origin); assert_eq!(a.cell, original.cell);
    assert_eq!(a.sealed_pose, original.sealed_pose);
    assert_eq!(a.started, original.started); assert_eq!(a.pulses, original.pulses);
    assert_eq!((a.deadline, a.expires), (original.deadline, original.expires));
}

#[test]
fn native53_retarget_missing_stop_ack_unknown_drive_epoch_and_pulse_cap_stay_masked() {
    for mutation in 0..5 {
        let (mut ledger, mut s, mut o, p, mut token, _) = replay(mutation == 0);
        match mutation {
            0 => {},
            1 => s.own_ground_motion.get_mut(&p.unit).unwrap().drive_speed = None,
            2 => token.epoch += 1,
            3 => ledger.attempts.get_mut(&p.unit).unwrap().pulses = MAX_PULSES,
            4 => o.deadline = Tick(o.deadline.0 + 1),
            _ => unreachable!(),
        }
        assert!(!matches!(ledger.command(&o, &s, &p, token, &Default::default()), Some(CoreCommand::CombatIntent { .. })), "mutated source prerequisite {mutation} must stay masked");
        assert_eq!(ledger.attempts[&p.unit].started, Some(Tick(229)));
    }
}

fn peer_entered_target_frames() -> (Vec<facts::RecoveryFrame>, UnitId) {
    let recorded: serde_json::Value =
        serde_json::from_str(include_str!("refuge_native53_peer_entered_target.json")).unwrap();
    let (_, order, _) = facts::storage();
    let actual_order: MissionOrder = serde_json::from_value(recorded["order"].clone()).unwrap();
    assert_eq!(order, actual_order);
    (peer_frames(&recorded), UnitId(recorded["arriving_peer"].as_u64().unwrap()))
}

fn peer_frames(recorded: &serde_json::Value) -> Vec<facts::RecoveryFrame> {
    let (template, _, _) = facts::storage();
    recorded["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let mut s = template.clone();
            s.tick = Tick(row["tick"].as_u64().unwrap());
            for unit in row["units"].as_array().unwrap() {
                let own = s.units.iter_mut().find(|own| own.id.0 == unit[0]).unwrap();
                own.position = serde_json::from_value(unit[1].clone()).unwrap();
                own.health = unit[2].as_f64().unwrap() as f32;
                own.active = unit[3].as_bool().unwrap();
            }
            s.own_kinematics = serde_json::from_value(row["actor_kinematics"].clone()).unwrap();
            s.own_ground_motion = serde_json::from_value(row["actor_ground_motion"].clone()).unwrap();
            s.own_ground_updates = serde_json::from_value(row["actor_ground_updates"].clone()).unwrap();
            s.own_static_occupancy = serde_json::from_value(
                row.get("actor_static_occupancy").unwrap_or(&recorded["actor_static_occupancy"]).clone(),
            ).unwrap();
            s.own_route_grid = serde_json::from_value(
                row.get("actor_route_grid").unwrap_or(&recorded["actor_route_grid"]).clone(),
            ).unwrap();
            s.contacts = serde_json::from_value(row["actor_contacts"].clone()).unwrap();
            s.validate().unwrap();
            facts::RecoveryFrame {
                snapshot: s,
                feedback: serde_json::from_value(row["feedback"].clone()).unwrap(),
                issued: serde_json::from_value(row["issued"].clone()).unwrap(),
            }
        })
        .collect()
}

fn moving_peer_fixture() -> (RefugeEscapeLedger, Vec<facts::RecoveryFrame>, MissionOrder,
                             FormationStation, OwnershipToken, Roster, UnitId) {
    let (mut ledger, _, order, station, token, roster) = replay(false);
    let (frames, peer) = peer_entered_target_frames();
    let before = &frames[0].snapshot;
    let after = &frames[1].snapshot;
    let mover = station.unit;
    let attempt = ledger.attempts.get_mut(&mover).unwrap();
    let stopped_pose = before.own(mover).unwrap().position;
    let old_target = before.own_ground_motion[&mover].route_destination.unwrap();
    assert_eq!(before.tick, Tick(242));
    assert_eq!(after.tick, Tick(243));
    assert_eq!(after.own(mover).unwrap().position, stopped_pose);
    assert_eq!(after.own_ground_motion[&mover].route_destination, Some(old_target));
    attempt.origin = Point2::new(1434.4363, 791.31244);
    attempt.sealed_pose = Some(stopped_pose);
    attempt.cell = attempt.grid.cell(stopped_pose).unwrap();
    attempt.previous = attempt.originals.iter()
        .map(|(_, f)| distance(stopped_pose, f.rectangle()).min(f64::from(station.radius)))
        .collect();
    attempt.circle_floors = original_circles(before, &attempt.originals).unwrap();
    attempt.initial_cancel = InitialCancel {
        proposal: Some(ProposalId(6191)), proposed: Some(Tick(171)),
        issued: Some(Tick(171)), ack: true,
    };
    attempt.phase = Phase::Moving;
    attempt.retarget_pending = false;
    attempt.last_observed = before.tick;
    attempt.started = Some(Tick(221));
    attempt.pulse_started = Some(Tick(221));
    attempt.target = Some(old_target);
    attempt.move_proposal = Some(ProposalId(7994));
    attempt.move_proposed = Some(Tick(221));
    attempt.move_issued = Some(Tick(221));
    attempt.move_ack = true;
    attempt.stop_proposal = None;
    attempt.stop_proposed = None;
    attempt.stop_issued = None;
    attempt.stop_ack = false;
    // Tick 242 retained a zero interval for 243 after the accepted prior Move.
    attempt.next_drive = Some(DriveCertificate {
        at: after.tick,
        bound: DriveSpeedInterval { lower: 0., upper: 0. },
        accepted: true,
        pending: None,
        expected_native_time: after.own_ground_updates[&mover].combat_time,
        basis: motion_basis(before, mover).unwrap(),
        headings: [before.own_kinematics[&mover].heading, after.own_kinematics[&mover].heading],
    });
    let exclude = BTreeSet::from([mover]);
    assert!(physical(&[old_target; 2], station.radius, &shapes(before, &exclude).unwrap()));
    assert!(!physical(&[old_target; 2], station.radius, &shapes(after, &exclude).unwrap()));
    assert!(physical(
        &[old_target; 2], station.radius,
        &shapes(after, &BTreeSet::from([mover, peer])).unwrap(),
    ));
    (ledger, frames, order, station, token, roster, peer)
}

#[test]
fn moving_peer_entering_sealed_target_uses_actual_stop_ack_and_original_attempt() {
    let (mut ledger, frames, o, station, token, roster, _) = moving_peer_fixture();
    let blocked = &frames[1];
    let stopped = &frames[2];
    let unit = station.unit;
    let original = ledger.attempts[&unit].clone();
    ledger.observe(&o, &blocked.snapshot, &roster, &blocked.feedback);
    assert!(qualify(&ledger.attempts[&unit], &o, &blocked.snapshot,
                    &station, &Default::default(), None).is_some());
    assert_eq!(
        ledger.command(&o, &blocked.snapshot, &station, token, &Default::default()),
        Some(CoreCommand::CancelOrders { unit }),
    );
    assert_eq!(ledger.attempts[&unit].phase, Phase::Settling);
    assert_eq!(ledger.attempts[&unit].target, original.target);
    assert!(ledger.attempts[&unit].retarget_pending);
    let stop = &blocked.issued[0];
    assert_eq!(stop.id, ProposalId(8869));
    ledger.proposal(unit, stop.id, &stop.command, blocked.snapshot.tick);
    ledger.issued(&blocked.snapshot, &blocked.issued);

    let mut missing_ack = ledger.clone();
    missing_ack.observe(&o, &stopped.snapshot, &roster, &Default::default());
    assert_eq!(missing_ack.attempts[&unit].phase, Phase::Blocked);

    ledger.observe(&o, &stopped.snapshot, &roster, &stopped.feedback);
    assert!(ledger.attempts[&unit].stop_ack);
    assert!(known_zero(&ledger.attempts[&unit], &stopped.snapshot, unit));
    let next = ledger.command(&o, &stopped.snapshot, &station, token, &Default::default());
    let attempt = &ledger.attempts[&unit];
    let Some(CoreCommand::CombatIntent { destination: Some(goal), .. }) = next else {
        panic!("the actual stopped frame must qualify a new destination: {}", attempt.reason);
    };
    assert_ne!(attempt.target, original.target, "the ACKed blocked goal must retire");
    assert_eq!(attempt.target, Some(goal));
    assert_eq!(attempt.qualified_tick, Some(stopped.snapshot.tick));
    assert_eq!(attempt.qualified_snapshot, frame_key(&stopped.snapshot));
    assert_eq!(attempt.key, original.key);
    assert_eq!(attempt.token, original.token);
    assert_eq!(attempt.origin, original.origin);
    assert_eq!(attempt.cell, original.cell);
    assert_eq!(attempt.started, original.started);
    assert_eq!(attempt.pulses, original.pulses);
    assert_eq!((attempt.deadline, attempt.expires), (original.deadline, original.expires));
    assert!(attempt.candidate_count <= 128);
}

#[test]
fn stationary_peer_and_lost_owner_do_not_allow_retarget() {
    for lost_owner in [false, true] {
        let (mut ledger, mut frames, o, station, mut token, mut roster, peer) = moving_peer_fixture();
        let blocked = &mut frames[1];
        if lost_owner {
            token.epoch += 1;
            roster.remove(station.unit);
        } else {
            blocked.snapshot.own_kinematics.get_mut(&peer).unwrap().realized_velocity =
                Some(Point2::new(0., 0.));
        }
        ledger.observe(&o, &blocked.snapshot, &roster, &blocked.feedback);
        assert_eq!(
            ledger.command(&o, &blocked.snapshot, &station, token, &Default::default()),
            Some(CoreCommand::CancelOrders { unit: station.unit }),
        );
        let attempt = &ledger.attempts[&station.unit];
        assert_eq!(attempt.phase, Phase::Blocked);
        assert!(!attempt.retarget_pending);
    }
}

fn replay_until_peer_wait() -> (RefugeEscapeLedger, Vec<facts::RecoveryFrame>, MissionOrder,
                                FormationStation, OwnershipToken, Roster) {
    let (mut ledger, _, _, station, token, roster, _) = moving_peer_fixture();
    let recorded: serde_json::Value =
        serde_json::from_str(include_str!("refuge_native53_peer_clearance.json")).unwrap();
    let order: MissionOrder = serde_json::from_value(recorded["order"].clone()).unwrap();
    let frames = peer_frames(&recorded);
    let unit = station.unit;
    let attempt = ledger.attempts.get_mut(&unit).unwrap();
    attempt.deadline = order.deadline;
    attempt.expires = order.expires;
    for f in frames.iter().filter(|f| f.snapshot.tick <= Tick(269)) {
        let s = &f.snapshot;
        ledger.observe(&order, s, &roster, &f.feedback);
        let selected = ledger.command(&order, s, &station, token, &Default::default());
        for issued in &f.issued {
            assert_eq!(selected.as_ref(), Some(&issued.command), "tick {}", s.tick.0);
            ledger.proposal(unit, issued.id, &issued.command, s.tick);
        }
        ledger.issued(s, &f.issued);
    }
    let attempt = &ledger.attempts[&unit];
    assert_eq!(attempt.phase, Phase::WaitingForBraking, "{}", attempt.reason);
    assert!(attempt.stop_ack);
    assert_eq!(attempt.stop_issued, Some(Tick(266)));
    assert_eq!(attempt.candidate_count, 70);
    assert_eq!(attempt.pulses, 3);
    (ledger, frames, order, station, token, roster)
}

#[test]
fn known_transient_peer_clearance_wakes_one_bounded_attempt() {
    let (mut ledger, frames, order, station, token, roster) = replay_until_peer_wait();
    let original = ledger.attempts[&station.unit].clone();
    let mut proposed = false;
    for f in frames.iter().filter(|f| f.snapshot.tick > Tick(269)) {
        let s = &f.snapshot;
        ledger.observe(&order, s, &roster, &f.feedback);
        let next = ledger.command(&order, s, &station, token, &Default::default());
        let attempt = &ledger.attempts[&station.unit];
        assert_eq!(attempt.origin, original.origin);
        assert_eq!(attempt.cell, original.cell);
        assert_eq!(attempt.started, original.started);
        assert_eq!(attempt.pulses, original.pulses);
        assert_eq!((attempt.deadline, attempt.expires), (original.deadline, original.expires));
        assert!(attempt.candidate_count >= original.candidate_count && attempt.candidate_count <= 128);
        if let Some(CoreCommand::CombatIntent { destination: Some(goal), .. }) = next {
            assert!(s.tick >= Tick(281));
            assert_eq!(attempt.target, Some(goal));
            assert_eq!(attempt.qualified_snapshot, frame_key(s));
            proposed = true;
            break;
        }
        assert_eq!(attempt.candidate_count, original.candidate_count);
        assert_eq!(attempt.phase, Phase::WaitingForBraking, "tick {}: {}", s.tick.0, attempt.reason);
    }
    assert!(proposed, "source must nominate checked Move after actual peer clearance");
}

#[test]
fn parked_peer_cannot_renew_the_original_startup_window() {
    let (mut ledger, frames, order, station, token, roster) = replay_until_peer_wait();
    let original = ledger.attempts[&station.unit].clone();
    let mut parked = frames.iter().find(|f| f.snapshot.tick == Tick(269)).unwrap().snapshot.clone();
    let expires = original.started.unwrap().0 + STARTUP_TICKS;
    for t in 270..=expires + 1 {
        parked.tick = Tick(t);
        for status in parked.own_ground_updates.values_mut() {
            status.observed_at = parked.tick;
            status.combat_time += ground_forecast::STEP;
        }
        ledger.observe(&order, &parked, &roster, &Default::default());
        assert_eq!(
            ledger.command(&order, &parked, &station, token, &Default::default()),
            Some(CoreCommand::CancelOrders { unit: station.unit }),
        );
        let attempt = &ledger.attempts[&station.unit];
        assert_eq!(attempt.candidate_count, original.candidate_count);
        assert_eq!(attempt.started, original.started);
        assert_eq!(attempt.pulses, original.pulses);
        if t <= expires {
            assert_eq!(attempt.phase, Phase::WaitingForBraking, "{}", attempt.reason);
        } else {
            assert_eq!(attempt.phase, Phase::Blocked);
            assert_eq!(attempt.reason, "escape_authority_or_original_cap_changed");
        }
    }
}

#[test]
fn new_enemy_or_unknown_stop_terminates_a_waiting_attempt() {
    for add_enemy in [false, true] {
        let (mut ledger, frames, order, station, token, roster) = replay_until_peer_wait();
        let mut s = frames.iter().find(|f| f.snapshot.tick == Tick(270)).unwrap().snapshot.clone();
        if add_enemy {
            s.contacts.push(Contact {
                id: UnitId(990_001),
                position: Point2::new(1850., 950.),
                identity: Some("armwar".into()),
                health_fraction: Some(1.),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.,
                position_error: 0.,
            });
        } else {
            s.own_ground_motion.get_mut(&station.unit).unwrap().braking_only = false;
        }
        s.validate().unwrap();
        ledger.observe(&order, &s, &roster, &Default::default());
        assert_eq!(
            ledger.command(&order, &s, &station, token, &Default::default()),
            Some(CoreCommand::CancelOrders { unit: station.unit }),
        );
        let attempt = &ledger.attempts[&station.unit];
        assert_eq!(attempt.phase, Phase::Blocked);
        assert_eq!(attempt.candidate_count, 70);
        assert_eq!(attempt.pulses, 3);
    }
}
