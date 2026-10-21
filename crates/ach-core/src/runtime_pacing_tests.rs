//! Authority changes after an actual runtime hold, rather than testing an
//! isolated pacer reset without its scheduler and planner.
use super::*;

fn waiting_raid() -> (HierarchyBot, ActorSnapshot) {
    let mut bot = HierarchyBot::new(BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(900)),
        region: Region {
            center: Point2::new(2000.0, 1024.0),
            radius: 2000.0,
        },
        rally: Point2::new(300.0, 1000.0),
        deadline: Tick(9000),
        expires: Tick(9030),
        platoon_policy: PlatoonPolicy::Direct,
        combat_execution: CombatExecution::Synchronized,
        ..Default::default()
    })
    .unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(4096.0, 2048.0));
    for (id, speed) in [(1, 100.0), (2, 25.0)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position: Point2::new(600.0, 1000.0 + id as f32 * 20.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 180.0,
            speed,
        });
    }
    s.profiles.insert(
        "factory".into(),
        UnitProfile {
            name: "factory".into(),
            health: 1000.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 0.0,
            range: 0.0,
            damage: 0.0,
            role: UnitRole::Factory,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    s.contacts.push(Contact {
        id: UnitId(900),
        position: Point2::new(2600.0, 1024.0),
        identity: Some("factory".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let first = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(
        first.commands.iter().any(|p| match p.command {
            CoreCommand::CancelOrders { unit } => unit == UnitId(1),
            CoreCommand::CombatIntent {
                unit,
                destination: Some(at),
                ..
            } => unit == UnitId(1) && at == s.own(unit).unwrap().position,
            _ => false,
        }),
        "establish a real runtime hold before changing authority"
    );
    assert!(
        first
            .decision
            .events
            .iter()
            .any(|e| e.event == "approach_pacing")
    );
    (bot, s)
}

fn destination(step: &BotStep, unit: UnitId) -> Point2 {
    step.commands
        .iter()
        .find_map(|p| match p.command {
            CoreCommand::CombatIntent {
                unit: id,
                destination: Some(at),
                ..
            } if id == unit => Some(at),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "replacement movement must be issued: {:?}; events: {:?}",
                step.commands, step.decision.events
            )
        })
}

#[test]
fn revised_raid_without_reposition_revokes_an_established_hold() {
    let (mut bot, mut s) = waiting_raid();
    let mut revised = bot.book.active().unwrap().clone();
    revised.revision += 1;
    revised.issued = Tick(6);
    revised
        .deviations
        .retain(|d| *d != PermittedDeviation::Reposition);
    assert_eq!(
        bot.book.apply(revised.clone(), Tick(6)).result,
        AckResult::Accepted
    );
    s.tick = Tick(6);
    let step = bot.step(&s, &AdapterFeedback::default()).unwrap();
    assert_ne!(
        destination(&step, UnitId(1)),
        s.own(UnitId(1)).unwrap().position
    );
    assert!(
        step.commands
            .iter()
            .all(|p| p.mission == Some(revised.key()))
    );
    assert!(
        !step
            .decision
            .events
            .iter()
            .any(|e| e.event == "approach_pacing")
    );
}

#[test]
fn withdraw_revision_and_terminal_expiry_release_established_holds() {
    for expired in [false, true] {
        let (mut bot, mut s) = waiting_raid();
        if expired {
            s.tick = Tick(9030);
        } else {
            s.tick = Tick(6);
            let mut revised = bot.book.active().unwrap().clone();
            revised.revision += 1;
            revised.issued = s.tick;
            revised.kind = MissionKind::Withdraw;
            revised.success = SuccessCondition::Reach {
                region: Region {
                    center: revised.rally,
                    radius: 24.0,
                },
            };
            assert_eq!(bot.book.apply(revised, s.tick).result, AckResult::Accepted);
        }
        let step = bot.step(&s, &AdapterFeedback::default()).unwrap();
        assert_ne!(
            destination(&step, UnitId(1)),
            s.own(UnitId(1)).unwrap().position,
            "standing hold must not survive a withdrawal or expiry"
        );
        assert!(
            !step
                .decision
                .events
                .iter()
                .any(|e| e.event == "approach_pacing")
        );
        if expired {
            assert!(step.commands.iter().all(|p| p.mission.is_none()));
        }
    }
}
