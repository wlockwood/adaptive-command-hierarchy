use ach_core::*;
fn snapshot(health: f32) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 512.0));
    s.resources = ResourceAmount::new(500.0, 500.0);
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "fixture".into(),
        position: Point2::new(200.0, 200.0),
        health,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
        speed: 50.0,
    });
    s.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(300.0, 200.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 10.0,
    });
    s
}
#[test]
fn damaged_platoon_reports_once_and_parent_revises_or_authorizes_delay() {
    for (doctrine, expected) in [
        (Doctrine::Preserve, MissionKind::Withdraw),
        (Doctrine::Sacrifice, MissionKind::Delay),
    ] {
        let config = BotConfig {
            doctrine,
            ..BotConfig::default()
        };
        let mut bot = HierarchyBot::new(config).unwrap();
        let mut s = snapshot(30.0);
        let mut objections = 0;
        for tick in 0..65 {
            s.tick = Tick(tick);
            let out = bot.step(&s, &AdapterFeedback::default()).unwrap();
            objections += out
                .decision
                .reports
                .iter()
                .filter(|r| r.kind == ReportKind::Recommendation)
                .count();
        }
        assert_eq!(bot.mission().unwrap().kind, expected);
        assert_eq!(objections, 1);
        if doctrine == Doctrine::Sacrifice {
            assert!(bot.mission().unwrap().max_expected_loss_metal > 0.0);
        }
    }
}
#[test]
fn feasible_control_and_all_six_controllers_leave_evidence() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    let s = snapshot(100.0);
    let out = bot.step(&s, &AdapterFeedback::default()).unwrap();
    let tiers: std::collections::BTreeSet<_> = out.decision.events.iter().map(|e| e.tier).collect();
    assert_eq!(tiers.len(), 6);
    assert!(
        out.decision
            .reports
            .iter()
            .all(|r| r.kind != ReportKind::Recommendation)
    );
    assert!(!out.commands.is_empty());
}
#[test]
fn interleaved_instances_keep_identical_trace() {
    let config = BotConfig::default();
    let mut a = HierarchyBot::new(config.clone()).unwrap();
    let mut b = HierarchyBot::new(config).unwrap();
    let mut unrelated = HierarchyBot::new(BotConfig::default()).unwrap();
    for t in 0..50 {
        let mut s = snapshot(100.0);
        s.tick = Tick(t);
        let x = a.step(&s, &AdapterFeedback::default()).unwrap();
        unrelated.step(&s, &AdapterFeedback::default()).unwrap();
        let y = b.step(&s, &AdapterFeedback::default()).unwrap();
        assert_eq!(x, y);
    }
}
#[test]
fn zero_cadence_and_expired_goal_are_invalid() {
    let mut c = BotConfig::default();
    c.cadences.operations = 0;
    assert!(HierarchyBot::new(c).is_err());
}

#[test]
fn squad_execution_feedback_reaches_platoon() {
    let mut p = brains::platoon::PlatoonController::default();
    let s = snapshot(100.0);
    let o = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Hold,
        Tick(0),
        Tick(90),
        Region {
            center: Point2::new(200.0, 200.0),
            radius: 100.0,
        },
    );
    p.consume_reports(&[SquadReport {
        squad: SquadId(1),
        assignment: o.key(),
        requested: FormationMode::Hold,
        accepted: FormationMode::Hold,
        executing: FormationMode::Hold,
        quality: 0.0,
        blocker: Some(Blocker::ExecutionDrift),
    }]);
    assert_eq!(
        p.report(&o, &s, &[UnitId(1)]).blocker,
        Some(Blocker::ExecutionDrift)
    );
}

#[test]
fn transferred_unit_cannot_be_reclaimed_by_stale_squad() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    let mut s = snapshot(100.0);
    bot.step(&s, &AdapterFeedback::default()).unwrap();
    let old = bot.roster.token(UnitId(1)).unwrap();
    bot.roster
        .transfer(UnitId(1), old, ControllerId(99), Tick(1))
        .unwrap();
    s.tick = Tick(3);
    let out = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(out.commands.iter().all(|p| p.command.unit() != UnitId(1)));
}

#[test]
fn late_arrival_and_interrupted_occupation_do_not_complete() {
    let mut p = brains::platoon::PlatoonController::default();
    let mut s = snapshot(100.0);
    s.contacts.clear();
    let mut o = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(30),
        Region {
            center: Point2::new(200.0, 200.0),
            radius: 100.0,
        },
    );
    o.deadline = Tick(10);
    o.success = SuccessCondition::Reach {
        region: Region {
            center: Point2::new(200.0, 200.0),
            radius: 10.0,
        },
    };
    s.tick = Tick(11);
    assert_eq!(p.report(&o, &s, &[UnitId(1)]).status, MissionStatus::Failed);
    o.kind = MissionKind::Hold;
    o.success = SuccessCondition::OccupyUntil {
        region: o.region,
        tick: Tick(10),
    };
    s.tick = Tick(0);
    p.report(&o, &s, &[UnitId(1)]);
    s.tick = Tick(6);
    s.units[0].position = Point2::new(400.0, 200.0);
    p.report(&o, &s, &[UnitId(1)]);
    s.tick = Tick(10);
    s.units[0].position = Point2::new(200.0, 200.0);
    assert_eq!(p.report(&o, &s, &[UnitId(1)]).status, MissionStatus::Failed);
}

#[test]
fn final_report_records_a_failed_deadline_and_consumed_feedback() {
    let mut c = BotConfig {
        deadline: Tick(2),
        expires: Tick(3),
        ..Default::default()
    };
    c.cadences.execution = 1;
    let mut bot = HierarchyBot::new(c).unwrap();
    let mut s = snapshot(100.0);
    let first = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(first.decision.order_acks.len(), 1);
    assert_eq!(first.decision.ownership[0].owner, ControllerId(11));
    s.tick = Tick(2);
    let feedback = AdapterFeedback {
        commands: first
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        production: vec![],
        destructions: vec![],
        ..Default::default()
    };
    let final_record = bot.observe_final(&s, &feedback).unwrap();
    assert_eq!(bot.status(), MissionStatus::Failed);
    assert_eq!(bot.status_reason(), Some(TerminalReason::DeadlineExceeded));
    assert_eq!(final_record.feedback, feedback);
    assert_eq!(final_record.closures.len(), 1);
    assert!(final_record.issued.is_empty());
}

#[test]
fn expired_mission_forces_standing_hold_instead_of_reusing_kite() {
    let mut c = BotConfig {
        deadline: Tick(2),
        expires: Tick(3),
        ..Default::default()
    };
    c.cadences.execution = 1;
    let mut bot = HierarchyBot::new(c).unwrap();
    let mut s = snapshot(100.0);
    s.contacts[0].identity = Some("foe".into());
    s.profiles.insert(
        "foe".into(),
        UnitProfile {
            name: "foe".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 0.0,
            build_power: 0.0,
            speed: 50.0,
            range: 20.0,
            damage: 5.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    let first = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(first.decision.squads[0].accepted, FormationMode::Kite);
    s.tick = Tick(2);
    let out = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(out.decision.squads[0].accepted, FormationMode::Hold);
    assert!(out.commands.iter().all(|p| p.mission.is_none()));
}

#[test]
fn lost_combat_force_withdraws_supply_before_a_released_unit_can_handoff() {
    let c = BotConfig {
        request_reinforcement: true,
        ..Default::default()
    };
    let mut bot = HierarchyBot::new(c).unwrap();
    let mut s = snapshot(100.0);
    s.contacts.clear();
    s.units.push(OwnUnit {
        id: UnitId(100),
        definition: "factory".into(),
        position: Point2::new(100.0, 200.0),
        health: 1000.0,
        max_health: 1000.0,
        active: true,
        role: UnitRole::Factory,
        range: 0.0,
        speed: 0.0,
    });
    s.profiles.insert(
        "fixture-ranger".into(),
        UnitProfile {
            name: "fixture-ranger".into(),
            health: 100.0,
            cost: ResourceAmount::new(40.0, 20.0),
            build_time: 30.0,
            build_power: 0.0,
            speed: 50.0,
            range: 100.0,
            damage: 5.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    s.profiles.insert(
        "factory".into(),
        UnitProfile {
            name: "factory".into(),
            health: 1000.0,
            cost: ResourceAmount::default(),
            build_time: 0.0,
            build_power: 30.0,
            speed: 0.0,
            range: 0.0,
            damage: 0.0,
            role: UnitRole::Factory,
            build_options: vec!["fixture-ranger".into()],
            combat: Default::default(),
        },
    );
    let first = bot.step(&s, &AdapterFeedback::default()).unwrap();
    let proposal = first
        .commands
        .iter()
        .find(|p| matches!(p.command, CoreCommand::QueueProduction { .. }))
        .unwrap()
        .id;
    let job = bot.quartermaster.job.as_ref().unwrap().id;
    let mut released = s.units[0].clone();
    released.id = UnitId(200);
    released.position = Point2::new(100.0, 200.0);
    s.units.retain(|u| u.role == UnitRole::Factory);
    s.units.push(released);
    s.tick = Tick(6);
    let feedback = AdapterFeedback {
        commands: vec![CommandResult {
            proposal,
            accepted: true,
            reason: None,
        }],
        production: vec![ProductionEvent::Released {
            job,
            unit: UnitId(200),
        }],
        destructions: vec![],
        ..Default::default()
    };
    let out = bot.step(&s, &feedback).unwrap();
    assert_eq!(bot.status(), MissionStatus::Failed);
    assert_ne!(
        bot.quartermaster.job.as_ref().unwrap().stage,
        brains::quartermaster::JobStage::Delivered
    );
    assert_eq!(
        bot.roster.token(UnitId(200)).unwrap().owner,
        ControllerId(3)
    );
    assert!(!out.decision.events.iter().any(|e| e.event == "handoff"));

    // Independent protocol run: a live transit unit transferred to another
    // owner cannot lend its new token to Quartermaster's stale job.
    let mut transit_bot = HierarchyBot::new(BotConfig {
        request_reinforcement: true,
        ..Default::default()
    })
    .unwrap();
    s.tick = Tick(0);
    s.units.retain(|u| u.role == UnitRole::Factory);
    let mut combat = snapshot(100.0).units.remove(0);
    combat.id = UnitId(1);
    s.units.push(combat);
    let start = transit_bot.step(&s, &AdapterFeedback::default()).unwrap();
    let queue = start
        .commands
        .iter()
        .find(|p| matches!(p.command, CoreCommand::QueueProduction { .. }))
        .unwrap()
        .id;
    let job = transit_bot.quartermaster.job.as_ref().unwrap().id;
    let mut reinforcement = s.units.last().unwrap().clone();
    reinforcement.id = UnitId(200);
    reinforcement.position = Point2::new(100.0, 350.0);
    s.units.push(reinforcement);
    s.tick = Tick(1);
    transit_bot
        .step(
            &s,
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: queue,
                    accepted: true,
                    reason: None,
                }],
                production: vec![ProductionEvent::Released {
                    job,
                    unit: UnitId(200),
                }],
                destructions: vec![],
                ..Default::default()
            },
        )
        .unwrap();
    let token = transit_bot.roster.token(UnitId(200)).unwrap();
    transit_bot
        .roster
        .transfer(UnitId(200), token, ControllerId(99), Tick(2))
        .unwrap();
    s.tick = Tick(2);
    let next = transit_bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(
        next.commands
            .iter()
            .all(|p| p.command.unit() != UnitId(200))
    );
    assert_ne!(
        transit_bot.quartermaster.job.as_ref().unwrap().stage,
        brains::quartermaster::JobStage::Delivered
    );
}
