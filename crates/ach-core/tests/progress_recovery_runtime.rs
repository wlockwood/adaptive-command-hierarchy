use ach_core::progress_recovery_runtime::*;
use ach_core::*;
use std::collections::BTreeSet;
fn fixture() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "fighter".into(),
        position: Point2::new(100., 100.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 2.,
    });
    let region = Region {
        center: Point2::new(500., 500.),
        radius: 700.,
    };
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(1000),
        region,
    );
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
        .unwrap();
    let proposal = CommandProposal {
        id: ProposalId(1),
        owner: ControllerId(11),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(1000),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(500., 100.)),
            target: None,
            pursuit: false,
        },
    };
    (snapshot, order, roster, proposal)
}
#[test]
fn only_acknowledged_issued_moves_start_watch_and_reset_ack_precedes_replay() {
    let (mut s, order, roster, p) = fixture();
    let mut runtime = ProgressRecoveryRuntime::default();
    let mut next = 10;
    runtime.issued(std::slice::from_ref(&p));
    let (commands, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    assert!(commands.is_empty());
    runtime.acknowledge(&CommandResult {
        proposal: p.id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(1);
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    s.tick = Tick(91);
    let (commands, events) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    assert_eq!(commands.len(), 1);
    assert!(matches!(
        commands[0].command,
        CoreCommand::CancelOrders { .. }
    ));
    assert_eq!(events[0].status, "reissue_reset_requested");
    runtime.issued(&commands);
    s.tick = Tick(92);
    let (commands2, _) = runtime
        .process(
            &order,
            &s,
            &roster,
            vec![p.clone()],
            &BTreeSet::new(),
            &mut next,
        )
        .unwrap();
    assert!(commands2.is_empty());
    runtime.acknowledge(&CommandResult {
        proposal: commands[0].id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(93);
    let mut fresh = p.clone();
    fresh.id = ProposalId(20);
    next = 20;
    let (resume, _) = runtime
        .process(
            &order,
            &s,
            &roster,
            vec![fresh],
            &BTreeSet::new(),
            &mut next,
        )
        .unwrap();
    assert_eq!(resume.len(), 1);
    assert_eq!(resume[0].command, p.command);
}

#[test]
fn reset_ack_cannot_replay_a_cached_move_without_a_fresh_guarded_matching_proposal() {
    let (mut s, order, roster, p) = fixture();
    let mut runtime = ProgressRecoveryRuntime::default();
    let mut next = 10;
    runtime.issued(std::slice::from_ref(&p));
    runtime.acknowledge(&CommandResult {
        proposal: p.id,
        accepted: true,
        reason: None,
    });
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    s.tick = Tick(90);
    let (reset, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    runtime.issued(&reset);
    runtime.acknowledge(&CommandResult {
        proposal: reset[0].id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(91);
    let (commands, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    assert!(
        commands.is_empty(),
        "a replay needs current downstream guard evidence"
    );
}
#[test]
fn unresolved_reset_never_replays_and_deadline_requires_stop_ack() {
    let (mut s, order, roster, p) = fixture();
    let mut runtime = ProgressRecoveryRuntime::default();
    let mut next = 10;
    runtime.issued(std::slice::from_ref(&p));
    runtime.acknowledge(&CommandResult {
        proposal: p.id,
        accepted: true,
        reason: None,
    });
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    s.tick = Tick(90);
    let (reset, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    runtime.issued(&reset);
    s.tick = Tick(360);
    let (commands, events) = runtime
        .process(
            &order,
            &s,
            &roster,
            vec![p.clone()],
            &BTreeSet::new(),
            &mut next,
        )
        .unwrap();
    assert!(commands.is_empty());
    assert_eq!(events[0].status, "stop_ack_pending");
    runtime.acknowledge(&CommandResult {
        proposal: reset[0].id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(361);
    let (commands, events) = runtime
        .process(&order, &s, &roster, vec![p], &BTreeSet::new(), &mut next)
        .unwrap();
    assert!(commands.is_empty());
    assert_eq!(events[0].status, "stalled_unit_stop_ack_escalated");
}
#[test]
fn active_peer_holds_and_wrong_owner_do_not_receive_recovery_commands() {
    let (mut s, order, mut roster, p) = fixture();
    let mut runtime = ProgressRecoveryRuntime::default();
    let mut next = 10;
    runtime.issued(std::slice::from_ref(&p));
    runtime.acknowledge(&CommandResult {
        proposal: p.id,
        accepted: true,
        reason: None,
    });
    let held = BTreeSet::from([UnitId(1)]);
    for tick in [0, 90, 360] {
        s.tick = Tick(tick);
        assert!(
            runtime
                .process(&order, &s, &roster, vec![], &held, &mut next)
                .unwrap()
                .0
                .is_empty()
        );
    }
    roster
        .transfer(
            UnitId(1),
            roster.token(UnitId(1)).unwrap(),
            ControllerId(12),
            Tick(361),
        )
        .unwrap();
    s.tick = Tick(361);
    assert!(
        runtime
            .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
            .unwrap()
            .0
            .is_empty()
    );
}

#[test]
fn runtime_config_is_default_off_and_explicitly_opted_in() {
    let default = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(default.get("recover_progress_v1").is_none());
    let enabled: BotConfig = serde_json::from_str("{\"recover_progress_v1\":true}").unwrap();
    assert!(enabled.recover_progress_v1);
}

#[test]
fn a_new_acknowledged_goal_starts_fresh_after_a_closed_attempt() {
    let (mut s, order, roster, p) = fixture();
    let mut runtime = ProgressRecoveryRuntime::default();
    let mut next = 10;
    runtime.issued(std::slice::from_ref(&p));
    runtime.acknowledge(&CommandResult {
        proposal: p.id,
        accepted: true,
        reason: None,
    });
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    s.tick = Tick(90);
    let (reset, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    runtime.issued(&reset);
    s.tick = Tick(360);
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    runtime.acknowledge(&CommandResult {
        proposal: reset[0].id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(361);
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    let mut new = p;
    new.id = ProposalId(50);
    new.command = CoreCommand::CombatIntent {
        unit: UnitId(1),
        destination: Some(Point2::new(500., 200.)),
        target: None,
        pursuit: false,
    };
    runtime.issued(std::slice::from_ref(&new));
    runtime.acknowledge(&CommandResult {
        proposal: new.id,
        accepted: true,
        reason: None,
    });
    s.tick = Tick(362);
    runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    s.tick = Tick(452);
    let (reset2, _) = runtime
        .process(&order, &s, &roster, vec![], &BTreeSet::new(), &mut next)
        .unwrap();
    assert_eq!(reset2.len(), 1);
}

#[test]
fn hierarchy_bot_observes_real_acknowledged_stall_and_stops_without_changing_goal_or_roster() {
    let (mut snapshot, _, _, _) = fixture();
    snapshot.units[0].position = Point2::new(100., 500.);
    snapshot.profiles.insert(
        "fighter".into(),
        UnitProfile {
            name: "fighter".into(),
            health: 100.,
            cost: ResourceAmount::new(10., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 2.,
            range: 100.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 8.,
                nominal_dps: 10.,
                ..Default::default()
            },
        },
    );
    let mut bot = HierarchyBot::new(BotConfig {
        mission: MissionKind::Withdraw,
        region: Region {
            center: Point2::new(500., 500.),
            radius: 700.,
        },
        rally: Point2::new(900., 500.),
        deadline: Tick(900),
        expires: Tick(1000),
        recover_progress_v1: true,
        ..Default::default()
    })
    .unwrap();
    let mut feedback = AdapterFeedback::default();
    let mut statuses = vec![];
    let mut cancellation_count = 0;
    for tick in (0..420).step_by(3) {
        snapshot.tick = Tick(tick);
        let step = bot.step(&snapshot, &feedback).unwrap();
        for event in &step.decision.events {
            if event.event == "progress_recovery" {
                statuses.push(
                    serde_json::from_str::<serde_json::Value>(&event.detail).unwrap()["status"]
                        .as_str()
                        .unwrap()
                        .to_string(),
                );
            }
        }
        cancellation_count += step
            .commands
            .iter()
            .filter(|p| matches!(p.command, CoreCommand::CancelOrders { unit: UnitId(1) }))
            .count();
        feedback.commands = step
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect();
        assert_eq!(
            step.decision.mission.as_ref().unwrap().rally,
            Point2::new(900., 500.)
        );
        assert_eq!(step.decision.ownership.len(), 1);
    }
    assert!(
        statuses
            .iter()
            .any(|s| s == "move_reissued_after_reset_ack"),
        "{statuses:?}"
    );
    assert!(
        statuses
            .iter()
            .any(|s| s == "stalled_unit_stop_ack_escalated"),
        "{statuses:?}"
    );
    assert_eq!(cancellation_count, 2);
}
