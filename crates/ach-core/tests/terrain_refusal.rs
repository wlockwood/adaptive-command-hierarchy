//! Only public core state; this test creates no World and invokes no native adapter.
use ach_core::*;
use ach_core::terrain_refusal::*;

fn scene() -> (TerrainRefusalRequest, ActorSnapshot, MissionOrder, Roster) {
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 1024.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(100., 100.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 50.,
    });
    let order = MissionOrder::new(
        MissionId(10),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(1000),
        Region {
            center: Point2::new(512., 512.),
            radius: 800.,
        },
    );
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
        .unwrap();
    let request = TerrainRefusalRequest {
        unit: UnitId(1),
        mission: order.key(),
        parent: order.parent,
        owner: ControllerId(11),
        epoch: 1,
        starts: Tick(10),
        until: Tick(40),
    };
    (request, s, order, roster)
}
fn begin() -> (
    TerrainRefusal,
    Vec<CommandProposal>,
    ActorSnapshot,
    MissionOrder,
    Roster,
    u64,
) {
    let (request, s, order, roster) = scene();
    let mut state = TerrainRefusal::default();
    state.configure(request).unwrap();
    let mut counter = 100;
    let (commands, record) = state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    assert!(record.unwrap().gated);
    (state, commands, s, order, roster, counter)
}
fn ack(state: &mut TerrainRefusal, commands: &[CommandProposal], tick: u64, accepted: bool) {
    for command in commands {
        state.acknowledge(
            Tick(tick),
            &CommandResult {
                proposal: command.id,
                accepted,
                reason: None,
            },
        );
    }
}
fn still(s: &mut ActorSnapshot, tick: u64) {
    s.tick = Tick(tick);
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: Some(Point2::new(0., 0.)),
        },
    );
}

#[test]
fn explicit_parent_request_emits_two_owned_resets_and_retains_original_mission() {
    let (request, s, order, roster) = scene();
    let mut state = TerrainRefusal::default();
    state.configure(request).unwrap();
    let mut counter = 100;
    let (commands, record) = state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    assert_eq!(commands.len(), 2);
    assert_eq!(
        commands.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![ProposalId(101), ProposalId(102)]
    );
    assert_eq!(
        commands[0].command,
        CoreCommand::CancelOrders { unit: UnitId(1) }
    );
    assert_eq!(
        commands[1].command,
        CoreCommand::SetFireTarget {
            unit: UnitId(1),
            target: None
        }
    );
    assert_eq!(counter, 102);
    assert!(commands.iter().all(|p| roster.authorize(p).is_ok()
        && p.mission == Some(order.key())
        && p.valid_until == Tick(40)));
    let row = record.unwrap();
    assert!(row.gated);
    assert_eq!(row.status, RefusalStatus::AwaitingIssue);
    assert_eq!(row.original_mission, Some(order));
}

#[test]
fn exact_scheduler_issue_and_both_independent_acknowledgments_are_required() {
    let (mut state, commands, mut s, order, roster, mut counter) = begin();
    let mut spoof = commands.clone();
    spoof[0].epoch += 1;
    state.issued(Tick(10), &spoof);
    ack(&mut state, &commands, 11, true);
    still(&mut s, 12);
    let row = state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap()
        .1
        .unwrap();
    assert_eq!(row.status, RefusalStatus::AwaitingIssue);
    assert_eq!(row.cancel_accepted_at, None);
    assert_eq!(row.clear_fire_accepted_at, Some(Tick(11)));
    // A scheduler output on an unrelated tick must not backfill issuance.
    state.issued(Tick(10), &commands);
    still(&mut s, 13);
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AwaitingIssue
    );
}

#[test]
fn rejected_ack_is_terminal_for_that_identity_and_moving_pose_cannot_be_zero_witness() {
    let (mut state, commands, mut s, order, roster, mut counter) = begin();
    state.issued(Tick(10), &commands);
    ack(&mut state, &commands, 11, false);
    ack(&mut state, &commands, 12, true);
    still(&mut s, 13);
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::Rejected
    );
    let (mut state, commands, mut s, order, roster, mut counter) = begin();
    state.issued(Tick(10), &commands);
    ack(&mut state, &commands, 11, true);
    still(&mut s, 12);
    state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    still(&mut s, 13);
    s.units[0].position.x += 1.;
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AwaitingStopObservation
    );
}

#[test]
fn pending_request_never_overrides_early_orders_and_parent_or_unversioned_goal_changes_end_it() {
    let (mut request, mut s, mut order, roster) = scene();
    request.starts = Tick(15);
    let mut state = TerrainRefusal::default();
    state.configure(request).unwrap();
    let mut counter = 100;
    let (commands, row) = state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    assert!(commands.is_empty());
    assert!(!row.unwrap().gated);
    assert_eq!(counter, 100);
    s.tick = Tick(15);
    order.parent = ControllerId(99);
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AuthorityEnded
    );
    let (mut state, _, mut s, mut order, roster, mut counter) = begin();
    s.tick = Tick(11);
    order.rally.x += 1.;
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AuthorityEnded
    );
}

#[test]
fn missing_unissued_rejected_and_same_tick_acks_never_claim_stop() {
    for kind in 0..4 {
        let (mut state, commands, mut s, order, roster, mut counter) = begin();
        if kind != 1 {
            state.issued(Tick(10), &commands);
        }
        if kind != 0 {
            ack(
                &mut state,
                &commands,
                if kind == 3 { 10 } else { 11 },
                kind != 2,
            );
        }
        still(&mut s, 12);
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap();
        still(&mut s, 13);
        let (new, row) = state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap();
        assert!(new.is_empty());
        let row = row.unwrap();
        assert!(row.gated);
        assert_ne!(row.status, RefusalStatus::ObservedStopped);
        assert!(row.stopped_observation_ticks.is_none());
        if kind == 2 {
            assert_eq!(row.status, RefusalStatus::Rejected);
        }
    }
}

#[test]
fn accepted_resets_need_two_consecutive_known_zero_velocity_observations() {
    let (mut state, commands, mut s, order, roster, mut counter) = begin();
    state.issued(Tick(10), &commands);
    ack(&mut state, &commands, 11, true);
    s.tick = Tick(12);
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AwaitingStopObservation
    );
    still(&mut s, 13);
    state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    still(&mut s, 15);
    assert_ne!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::ObservedStopped
    );
    still(&mut s, 16);
    let row = state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap()
        .1
        .unwrap();
    assert_eq!(row.status, RefusalStatus::ObservedStopped);
    assert!(row.gated);
    assert_eq!(row.stopped_observation_ticks, Some([Tick(15), Tick(16)]));
    s.tick = Tick(17);
    s.own_kinematics
        .get_mut(&UnitId(1))
        .unwrap()
        .realized_velocity = Some(Point2::new(1., 0.));
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .1
            .unwrap()
            .status,
        RefusalStatus::AwaitingStopObservation
    );
}

#[test]
fn expiry_authority_death_and_horizon_end_without_success_or_revival() {
    for kind in 0..5 {
        let (mut state, _, mut s, mut order, mut roster, mut counter) = begin();
        still(&mut s, if kind == 0 { 40 } else { 11 });
        if kind == 1 {
            order.revision += 1;
        }
        if kind == 2 {
            let token = roster.token(UnitId(1)).unwrap();
            roster
                .transfer(UnitId(1), token, ControllerId(12), s.tick)
                .unwrap();
        }
        if kind == 3 {
            s.units[0].health = 0.;
        }
        let (commands, row) = state
            .process(Some(&order), &s, &roster, &mut counter, kind == 4)
            .unwrap();
        let row = row.unwrap();
        assert!(!row.gated);
        assert!(commands.is_empty());
        assert_eq!(
            row.status,
            if kind == 0 {
                RefusalStatus::Expired
            } else if kind == 4 {
                RefusalStatus::EpisodeEnded
            } else {
                RefusalStatus::AuthorityEnded
            }
        );
        let (_, mut restored, original, original_roster) = scene();
        restored.tick = Tick(s.tick.0 + 1);
        assert!(
            !state
                .process(
                    Some(&original),
                    &restored,
                    &original_roster,
                    &mut counter,
                    false
                )
                .unwrap()
                .1
                .unwrap()
                .gated
        );
    }
}

#[test]
fn request_is_finite_strict_and_configuration_cannot_rearm() {
    let (request, s, order, roster) = scene();
    for (starts, until) in [(10, 10), (10, 9), (0, 901)] {
        let mut invalid = request.clone();
        invalid.starts = Tick(starts);
        invalid.until = Tick(until);
        assert!(invalid.validate().is_err());
    }
    let mut invalid = request.clone();
    invalid.epoch = 0;
    assert!(invalid.validate().is_err());
    let mut state = TerrainRefusal::default();
    state.configure(request.clone()).unwrap();
    let mut counter = 100;
    state
        .process(Some(&order), &s, &roster, &mut counter, false)
        .unwrap();
    assert!(state.configure(request).is_err());
}

#[test]
fn disabled_state_is_empty_and_overflow_or_nonmonotone_observation_is_atomic() {
    let (_, s, order, roster) = scene();
    let mut state = TerrainRefusal::default();
    let mut counter = 100;
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap(),
        (vec![], None)
    );
    assert_eq!(counter, 100);
    let (request, mut s, order, roster) = scene();
    state.configure(request).unwrap();
    counter = u64::MAX - 1;
    assert!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .is_err()
    );
    assert_eq!(counter, u64::MAX - 1);
    counter = 100;
    assert_eq!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .0
            .len(),
        2
    );
    assert!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .is_err()
    );
    s.tick = Tick(11);
    assert!(
        state
            .process(Some(&order), &s, &roster, &mut counter, false)
            .unwrap()
            .0
            .is_empty()
    );
}
