use ach_core::*;
fn fixture() -> (Roster, Scheduler, ActorSnapshot) {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "unit".into(),
        position: Point2::new(100., 100.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 50.,
    });
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(150., 100.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    s.validate().unwrap();
    (r, Scheduler::default(), s)
}
fn p(id: u64, command: CoreCommand) -> CommandProposal {
    CommandProposal {
        id: ProposalId(id),
        owner: ControllerId(10),
        epoch: 1,
        mission: None,
        valid_until: Tick(100),
        command,
    }
}
fn move_to(id: u64) -> CommandProposal {
    p(
        id,
        CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(200., 100.)),
            target: None,
            pursuit: false,
        },
    )
}
fn fire(id: u64, target: Option<u64>) -> CommandProposal {
    p(
        id,
        CoreCommand::SetFireTarget {
            unit: UnitId(1),
            target: target.map(UnitId),
        },
    )
}
fn ack(s: &mut Scheduler, id: u64, accepted: bool) {
    s.acknowledge(CommandResult {
        proposal: ProposalId(id),
        accepted,
        reason: None,
    })
    .unwrap();
}
#[test]
fn fire_and_primary_delivery_caches_suppress_independently_in_proposal_id_order() {
    let (r, mut s, _) = fixture();
    s.submit(fire(2, Some(90)));
    s.submit(move_to(1));
    let out = s.drain(Tick(0), &r);
    assert_eq!(
        out.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![ProposalId(1), ProposalId(2)]
    );
    ack(&mut s, 1, true);
    ack(&mut s, 2, true);
    s.submit(move_to(3));
    s.submit(fire(4, Some(90)));
    assert!(s.drain(Tick(1), &r).is_empty());
    assert_eq!(s.suppressed, 2);
}
#[test]
fn current_loss_reacquire_and_late_set_ack_cannot_restore_invalid_delivery() {
    for accepted in [true, false] {
        let (r, mut sched, mut snap) = fixture();
        sched.submit(move_to(1));
        sched.submit(fire(2, Some(90)));
        sched.drain(Tick(0), &r);
        ack(&mut sched, 1, true);
        snap.tick = Tick(1);
        snap.contacts.clear();
        sched.invalidate_fire_targets(&snap, &r);
        snap.tick = Tick(2);
        snap.contacts = fixture().2.contacts;
        sched.invalidate_fire_targets(&snap, &r);
        sched.submit(fire(3, Some(90)));
        assert_eq!(
            sched.drain(Tick(2), &r).len(),
            1,
            "invalidated inflight Set cannot suppress reacquired delivery"
        );
        ack(&mut sched, 3, true);
        ack(&mut sched, 2, accepted);
        sched.submit(move_to(4));
        sched.submit(fire(5, Some(90)));
        assert!(
            sched.drain(Tick(3), &r).is_empty(),
            "late ACK cannot remove/overwrite new delivery"
        );
    }
}
#[test]
fn actual_cancel_resends_same_set_but_suppressed_cancel_preserves_fire_deduplication() {
    for empty_intent in [false, true] {
        let (r, mut s, _) = fixture();
        s.submit(fire(1, Some(90)));
        s.drain(Tick(0), &r);
        ack(&mut s, 1, true);
        let cancel = if empty_intent {
            CoreCommand::CombatIntent {
                unit: UnitId(1),
                destination: None,
                target: None,
                pursuit: false,
            }
        } else {
            CoreCommand::CancelOrders { unit: UnitId(1) }
        };
        s.submit(p(2, cancel.clone()));
        s.submit(fire(3, Some(90)));
        let out = s.drain(Tick(1), &r);
        assert_eq!(
            out.len(),
            2,
            "actual native Cancel clears priority and requires re-set"
        );
        ack(&mut s, 2, true);
        ack(&mut s, 3, true);
        s.submit(p(4, cancel));
        s.submit(fire(5, Some(90)));
        assert!(
            s.drain(Tick(2), &r).is_empty(),
            "suppressed Cancel must not invalidate fire cache"
        );
    }
}
#[test]
fn clear_is_standalone_authorized_and_old_clear_ack_after_cancel_cannot_replace_new_set() {
    let (r, mut s, _) = fixture();
    s.submit(fire(1, None));
    assert_eq!(s.drain(Tick(0), &r).len(), 1);
    s.submit(p(2, CoreCommand::CancelOrders { unit: UnitId(1) }));
    s.submit(fire(3, Some(90)));
    assert_eq!(s.drain(Tick(1), &r).len(), 2);
    ack(&mut s, 3, true);
    ack(&mut s, 1, true);
    ack(&mut s, 2, true);
    s.submit(fire(4, Some(90)));
    assert!(s.drain(Tick(2), &r).is_empty());
}
#[test]
fn fire_authority_expiry_and_source_loss_invalidate_only_fire_delivery() {
    for case in [
        "remembered",
        "ghost",
        "expired",
        "removed",
        "inactive",
        "dead",
        "epoch",
        "mission",
    ] {
        let (mut r, mut sched, mut snap) = fixture();
        sched.submit(move_to(1));
        sched.submit(fire(2, Some(90)));
        sched.drain(Tick(0), &r);
        ack(&mut sched, 1, true);
        ack(&mut sched, 2, true);
        snap.tick = Tick(1);
        match case {
            "remembered" => snap.contacts[0].visibility = Visibility::Remembered,
            "ghost" => snap.contacts[0].visibility = Visibility::Ghost,
            "expired" => snap.tick = Tick(100),
            "removed" => snap.units.clear(),
            "inactive" => snap.units[0].active = false,
            "dead" => snap.units[0].health = 0.,
            "epoch" => {
                let token = r.token(UnitId(1)).unwrap();
                r.transfer(UnitId(1), token, ControllerId(11), Tick(1))
                    .unwrap();
            }
            "mission" => {}
            _ => unreachable!(),
        }
        sched.invalidate_fire_targets(&snap, &r);
        let mut next = fire(3, Some(90));
        next.valid_until = Tick(200);
        if case == "epoch" {
            sched.submit(next.clone());
            assert!(sched.drain(snap.tick, &r).is_empty());
            next.owner = ControllerId(11);
            next.epoch = 2;
        }
        if case == "mission" {
            next.mission = Some(MissionKey {
                id: MissionId(7),
                revision: 1,
            });
            sched.submit(next);
            assert!(sched.drain(snap.tick, &r).is_empty());
            continue;
        }
        // Reacquisition/revival uses a fresh legal snapshot and current authority.
        let now = snap.tick;
        snap = fixture().2;
        snap.tick = now;
        sched.invalidate_fire_targets(&snap, &r);
        sched.submit(next);
        assert_eq!(sched.drain(snap.tick, &r).len(), 1, "{case}");
        if case != "epoch" {
            let mut old_move = move_to(4);
            old_move.valid_until = Tick(200);
            sched.submit(old_move);
            assert!(
                sched.drain(snap.tick, &r).is_empty(),
                "fire invalidation cannot change Primary delivery"
            );
        }
    }
}
#[test]
fn mission_revision_invalidates_inflight_fire_without_dropping_its_late_receipt() {
    let (r, mut s, _) = fixture();
    let a = MissionKey {
        id: MissionId(1),
        revision: 1,
    };
    let b = MissionKey {
        id: MissionId(1),
        revision: 2,
    };
    s.set_mission(Some(a));
    let mut first = fire(1, Some(90));
    first.mission = Some(a);
    s.submit(first);
    assert_eq!(s.drain(Tick(0), &r).len(), 1);
    s.set_mission(Some(b));
    let mut next = fire(2, Some(90));
    next.mission = Some(b);
    s.submit(next);
    assert_eq!(s.drain(Tick(1), &r).len(), 1);
    ack(&mut s, 2, true);
    ack(&mut s, 1, true);
    let mut duplicate = fire(3, Some(90));
    duplicate.mission = Some(b);
    s.submit(duplicate);
    assert!(s.drain(Tick(2), &r).is_empty());
}
#[test]
fn new_typed_command_retains_proposal_schema_and_move_bytes() {
    let old = move_to(1);
    let bytes = serde_json::to_string(&old).unwrap();
    assert_eq!(
        bytes,
        "{\"id\":1,\"owner\":10,\"epoch\":1,\"mission\":null,\"valid_until\":100,\"command\":{\"kind\":\"combat_intent\",\"unit\":1,\"destination\":{\"x\":200.0,\"z\":100.0},\"target\":null,\"pursuit\":false}}"
    );
    let value = serde_json::to_value(fire(2, Some(90))).unwrap();
    assert_eq!(value.as_object().unwrap().len(), 6);
    assert_eq!(value["command"]["kind"], "set_fire_target");
    assert_eq!(value["command"].as_object().unwrap().len(), 3);
    let restored: CommandProposal = serde_json::from_value(value).unwrap();
    assert_eq!(restored, fire(2, Some(90)));
}
#[test]
fn latest_fire_transition_controls_deduplication_across_clear_and_reordered_receipts() {
    for ack_initial in [false, true] {
        for same_drain in [false, true] {
            for reject_middle in [false, true] {
                let (r, mut sched, _) = fixture();
                sched.submit(move_to(1));
                sched.drain(Tick(0), &r);
                ack(&mut sched, 1, true);
                sched.submit(fire(2, Some(90)));
                assert_eq!(sched.drain(Tick(1), &r).len(), 1);
                if ack_initial {
                    ack(&mut sched, 2, true);
                }
                sched.submit(fire(3, None));
                if !same_drain {
                    assert_eq!(sched.drain(Tick(2), &r).len(), 1);
                }
                sched.submit(fire(4, Some(90)));
                let out = sched.drain(Tick(3), &r);
                assert_eq!(
                    out.len(),
                    if same_drain { 2 } else { 1 },
                    "A/Clear/A must emit newest A ack_initial={ack_initial} same_drain={same_drain}"
                );
                ack(&mut sched, 4, true);
                ack(&mut sched, 3, !reject_middle);
                if !ack_initial {
                    ack(&mut sched, 2, true);
                }
                sched.submit(move_to(5));
                sched.submit(fire(6, Some(90)));
                assert!(
                    sched.drain(Tick(4), &r).is_empty(),
                    "late older accepted/rejected receipts cannot change newer Set or Primary delivery"
                );
            }
        }
    }
}
#[test]
fn rejected_latest_set_does_not_allow_old_ack_to_replace_a_newer_accepted_clear() {
    let (r, mut s, _) = fixture();
    s.submit(fire(1, Some(90)));
    s.submit(fire(2, None));
    s.submit(fire(3, Some(90)));
    assert_eq!(s.drain(Tick(0), &r).len(), 3);
    ack(&mut s, 3, false);
    ack(&mut s, 2, true);
    ack(&mut s, 1, true);
    s.submit(fire(4, None));
    assert!(s.drain(Tick(1), &r).is_empty());
    s.submit(fire(5, Some(90)));
    assert_eq!(s.drain(Tick(2), &r).len(), 1);
}
