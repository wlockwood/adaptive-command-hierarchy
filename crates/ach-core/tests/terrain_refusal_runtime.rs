//! Pure runtime/scheduler integration; no adapter, World or native code.
use ach_core::*;
use serde_json::{Value, json};

fn scene() -> (BotConfig, ActorSnapshot) {
    let config = BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(90)),
        platoon_policy: PlatoonPolicy::Direct,
        shared_fire_target: SharedFireTarget::CurrentCombatFocus,
        deadline: Tick(900),
        expires: Tick(930),
        ..Default::default()
    };
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "fighter".into(),
        position: Point2::new(200., 200.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 180.,
        speed: 50.,
    });
    s.profiles.insert(
        "fighter".into(),
        UnitProfile {
            name: "fighter".into(),
            health: 100.,
            cost: Default::default(),
            build_time: 1.,
            build_power: 0.,
            speed: 50.,
            range: 180.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(300., 200.),
        identity: Some("fighter".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    (config, s)
}
fn config_with_request(config: &BotConfig, first: &BotStep) -> BotConfig {
    let mission = first.decision.mission.as_ref().unwrap();
    let token = first
        .decision
        .ownership
        .iter()
        .find(|r| r.unit == UnitId(1))
        .unwrap();
    let mut wire = serde_json::to_value(config).unwrap();
    wire["terrain_refusal"] = json!({"unit":1,"mission":mission.key(),"parent":mission.parent,"owner":token.owner,
        "epoch":token.epoch,"starts":1,"until":20});
    serde_json::from_value(wire).expect("explicit supported refusal config must deserialize")
}
fn row(step: &BotStep) -> Value {
    serde_json::from_str(
        &step
            .decision
            .events
            .iter()
            .find(|e| e.event == "terrain_refusal")
            .unwrap()
            .detail,
    )
    .unwrap()
}
fn feedback(commands: &[CommandProposal]) -> AdapterFeedback {
    AdapterFeedback {
        commands: commands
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
fn full_runtime_dispatches_resets_gates_both_channels_and_observes_stopped_without_completing_mission()
 {
    let (config, mut s) = scene();
    let mut baseline = HierarchyBot::new(config.clone()).unwrap();
    let first = baseline.step(&s, &Default::default()).unwrap();
    let mut bot = HierarchyBot::new(config_with_request(&config, &first)).unwrap();
    let on = bot.step(&s, &Default::default()).unwrap();
    // Pending opt-in adds only diagnostic events; ordinary commands and parent mission stay exact.
    assert_eq!(on.commands, first.commands);
    assert_eq!(on.decision.mission, first.decision.mission);
    s.tick = Tick(1);
    let reset = bot.step(&s, &feedback(&first.commands)).unwrap();
    assert_eq!(reset.commands.len(), 2);
    assert!(matches!(
        reset.commands[0].command,
        CoreCommand::CancelOrders { unit: UnitId(1) }
    ));
    assert!(matches!(
        reset.commands[1].command,
        CoreCommand::SetFireTarget {
            unit: UnitId(1),
            target: None
        }
    ));
    assert!(
        reset
            .decision
            .reports
            .iter()
            .any(|r| r.kind == ReportKind::Refusal && r.status == MissionStatus::Blocked)
    );
    s.tick = Tick(2);
    let pending = bot.step(&s, &feedback(&reset.commands)).unwrap();
    assert!(pending.commands.is_empty());
    assert_eq!(row(&pending)["status"], "awaiting_stop_observation");
    for tick in [3, 4] {
        s.tick = Tick(tick);
        s.own_kinematics.insert(
            UnitId(1),
            OwnKinematics {
                heading: 0.,
                realized_velocity: Some(Point2::new(0., 0.)),
            },
        );
        let stopped = bot.step(&s, &Default::default()).unwrap();
        assert!(stopped.commands.is_empty());
        if tick == 4 {
            assert_eq!(row(&stopped)["status"], "observed_stopped");
            assert_eq!(stopped.decision.mission, first.decision.mission);
        }
        assert!(stopped.decision.closures.is_empty());
    }
}
#[test]
fn omitted_and_explicit_null_refusal_are_exact_and_final_observation_emits_no_command() {
    let (config, mut s) = scene();
    assert!(
        serde_json::to_value(&config)
            .unwrap()
            .get("terrain_refusal")
            .is_none()
    );
    let mut wire = serde_json::to_value(&config).unwrap();
    wire["terrain_refusal"] = Value::Null;
    let explicit: BotConfig = serde_json::from_value(wire).unwrap();
    assert_eq!(
        serde_json::to_string(&config).unwrap(),
        serde_json::to_string(&explicit).unwrap()
    );
    let mut omitted = HierarchyBot::new(config.clone()).unwrap();
    let mut null = HierarchyBot::new(explicit).unwrap();
    for tick in 0..6 {
        s.tick = Tick(tick);
        assert_eq!(
            omitted.step(&s, &Default::default()).unwrap(),
            null.step(&s, &Default::default()).unwrap()
        );
    }
    s.tick = Tick(0);
    let mut reference = HierarchyBot::new(config.clone()).unwrap();
    let first = reference.step(&s, &Default::default()).unwrap();
    let mut bot = HierarchyBot::new(config_with_request(&config, &first)).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    s.tick = Tick(1);
    let final_row = bot.observe_final(&s, &Default::default()).unwrap();
    assert!(final_row.issued.is_empty());
    let witness: Value = serde_json::from_str(
        &final_row
            .events
            .iter()
            .find(|e| e.event == "terrain_refusal")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert_eq!(witness["status"], "episode_ended");
    assert_eq!(witness["gated"], false);
}

#[test]
fn finite_refusal_resumes_the_original_move_after_expiry_even_with_one_missing_ack() {
    for complete in [true, false] {
        let (mut config, mut s) = scene();
        config.mission = MissionKind::Hold;
        config.target = None;
        config.region = Region {
            center: Point2::new(500., 500.),
            radius: 1000.,
        };
        config.rally = Point2::new(900., 200.);
        s.contacts.clear();
        let mut baseline = HierarchyBot::new(config.clone()).unwrap();
        let first = baseline.step(&s, &Default::default()).unwrap();
        assert!(
            first.commands.iter().any(|p| matches!(
                p.command,
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                }
            )),
            "probe needs a real persistent move"
        );
        let mut bot = HierarchyBot::new(config_with_request(&config, &first)).unwrap();
        bot.step(&s, &Default::default()).unwrap();
        s.tick = Tick(1);
        let reset = bot.step(&s, &feedback(&first.commands)).unwrap();
        let answers = AdapterFeedback {
            commands: reset
                .commands
                .iter()
                .filter(|p| complete || matches!(p.command, CoreCommand::CancelOrders { .. }))
                .map(|p| CommandResult {
                    proposal: p.id,
                    accepted: true,
                    reason: None,
                })
                .collect(),
            ..Default::default()
        };
        let empty = AdapterFeedback::default();
        for tick in 2..20 {
            s.tick = Tick(tick);
            s.own_kinematics.insert(
                UnitId(1),
                OwnKinematics {
                    heading: 0.,
                    realized_velocity: Some(Point2::new(0., 0.)),
                },
            );
            let step = bot
                .step(&s, if tick == 2 { &answers } else { &empty })
                .unwrap();
            assert!(step.commands.is_empty());
        }
        let mut resumed = false;
        for tick in 20..=30 {
            s.tick = Tick(tick);
            let step = bot.step(&s, &Default::default()).unwrap();
            assert_eq!(
                step.decision.mission.as_ref().map(MissionOrder::key),
                first.decision.mission.as_ref().map(MissionOrder::key)
            );
            resumed |= step.commands.iter().any(|p| {
                matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        unit: UnitId(1),
                        destination: Some(_),
                        ..
                    }
                )
            });
        }
        assert!(
            resumed,
            "expired refusal must not leave the old canceled native movement suppressed forever"
        );
    }
}
