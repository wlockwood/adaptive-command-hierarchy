use super::*;

fn config(enabled: bool) -> BotConfig {
    let mut value = serde_json::to_value(BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(90)),
        platoon_policy: PlatoonPolicy::Direct,
        deadline: Tick(900),
        expires: Tick(930),
        ..Default::default()
    })
    .unwrap();
    if enabled {
        value["shared_fire_target"] = "current_combat_focus".into();
    }
    serde_json::from_value(value).expect("approved opt-in config must deserialize")
}
fn snapshot() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    for (id, range) in [(1, 180.), (2, 180.), (3, 30.)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fighter".into(),
            position: Point2::new(200., 190. + id as f32 * 10.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range,
            speed: 50.,
        });
    }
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
    s
}
fn fire(step: &BotStep) -> Vec<(UnitId, Option<UnitId>)> {
    step.commands
        .iter()
        .filter_map(|p| {
            if let CoreCommand::SetFireTarget { unit, target } = p.command {
                Some((unit, target))
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn enabled_runtime_requests_only_own_in_range_shooters_and_off_is_byte_identical() {
    let s = snapshot();
    let mut enabled = HierarchyBot::new(config(true)).unwrap();
    let on = enabled.step(&s, &Default::default()).unwrap();
    assert_eq!(
        fire(&on),
        vec![(UnitId(1), Some(UnitId(90))), (UnitId(2), Some(UnitId(90)))]
    );
    let mut omitted = HierarchyBot::new(config(false)).unwrap();
    let mut value = serde_json::to_value(config(false)).unwrap();
    value["shared_fire_target"] = "off".into();
    let explicit: BotConfig = serde_json::from_value(value).unwrap();
    assert_eq!(
        serde_json::to_vec(&explicit).unwrap(),
        serde_json::to_vec(&config(false)).unwrap()
    );
    let mut off = HierarchyBot::new(explicit).unwrap();
    let a = omitted.step(&s, &Default::default()).unwrap();
    let b = off.step(&s, &Default::default()).unwrap();
    assert_eq!(
        serde_json::to_vec(&a.decision).unwrap(),
        serde_json::to_vec(&b.decision).unwrap()
    );
    let primary = |step: &BotStep| {
        step.commands
            .iter()
            .filter(|p| !matches!(p.command, CoreCommand::SetFireTarget { .. }))
            .map(|p| &p.command)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(primary(&on), primary(&a));
}

fn feedback(proposals: &[CommandProposal], accepted: bool) -> AdapterFeedback {
    AdapterFeedback {
        commands: proposals
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted,
                reason: None,
            })
            .collect(),
        ..Default::default()
    }
}
fn fire_proposals(step: &BotStep) -> Vec<CommandProposal> {
    step.commands
        .iter()
        .filter(|p| matches!(p.command, CoreCommand::SetFireTarget { .. }))
        .cloned()
        .collect()
}
fn stop_engagement(bot: &mut HierarchyBot) {
    for intent in bot.plan_intents.values_mut() {
        *intent = ExecutionIntent::Hold;
    }
}

#[test]
fn off_cadence_scope_exit_clear_coalesces_retries_and_stale_set_ack_cannot_revive() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let sets = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    stop_engagement(&mut bot);
    s.tick = Tick(1);
    let clears = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    assert_eq!(clears.len(), 2);
    assert!(
        clears
            .iter()
            .all(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. }))
    );
    s.tick = Tick(2);
    assert!(
        fire(&bot.step(&s, &feedback(&sets, true)).unwrap()).is_empty(),
        "pending clear coalesces even after late Set ACK"
    );
    s.tick = Tick(4);
    let retry = fire_proposals(&bot.step(&s, &feedback(&clears, false)).unwrap());
    assert_eq!(retry.len(), 2);
    s.tick = Tick(5);
    assert!(fire(&bot.step(&s, &feedback(&retry, true)).unwrap()).is_empty());
    assert_eq!(bot.shared_fire.managed().count(), 0);
}

#[test]
fn direct_replacement_and_reordered_clear_receipts_keep_new_set_then_clear_scope() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let a = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    s.contacts[0].id = UnitId(91);
    s.tick = Tick(3);
    let b = fire_proposals(&bot.step(&s, &feedback(&a, true)).unwrap());
    assert_eq!(b.len(), 2);
    assert!(b.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(91)),
            ..
        }
    )));
    stop_engagement(&mut bot);
    s.tick = Tick(4);
    let clear = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    assert_eq!(clear.len(), 2);
    s.tick = Tick(5);
    assert!(fire(&bot.step(&s, &feedback(&clear, true)).unwrap()).is_empty());
    s.tick = Tick(7);
    assert!(fire(&bot.step(&s, &feedback(&b, true)).unwrap()).is_empty());
    assert_eq!(
        bot.shared_fire.managed().count(),
        0,
        "late Set cannot revive accepted newer Clear"
    );
}

#[test]
fn contact_loss_prunes_without_clear_and_reacquisition_requires_fresh_set() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let sets = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    s.contacts[0].visibility = Visibility::Remembered;
    s.tick = Tick(1);
    assert!(fire(&bot.step(&s, &feedback(&sets, true)).unwrap()).is_empty());
    assert_eq!(bot.shared_fire.managed().count(), 0);
    s.contacts[0].visibility = Visibility::Radar;
    s.tick = Tick(3);
    assert_eq!(fire(&bot.step(&s, &Default::default()).unwrap()).len(), 2);
}

#[test]
fn current_token_is_used_for_cleanup_but_lost_membership_never_gets_stale_clear() {
    for remain_member in [true, false] {
        let mut s = snapshot();
        let mut bot = HierarchyBot::new(config(true)).unwrap();
        let sets = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
        let old = bot.roster.token(UnitId(1)).unwrap();
        let owner = if remain_member {
            old.owner
        } else {
            ControllerId(99)
        };
        let token = bot
            .roster
            .transfer(UnitId(1), old, owner, Tick(1))
            .unwrap()
            .token;
        stop_engagement(&mut bot);
        s.tick = Tick(1);
        let out = bot.step(&s, &feedback(&sets, true)).unwrap();
        let clear = out.commands.iter().find(|p| {
            matches!(
                p.command,
                CoreCommand::SetFireTarget {
                    unit: UnitId(1),
                    target: None
                }
            )
        });
        if remain_member {
            assert_eq!(clear.unwrap().epoch, token.epoch);
        } else {
            assert!(clear.is_none());
        }
    }
}

#[test]
fn config_preflight_rejects_unsupported_execution_and_off_preserves_them() {
    for policy in [PlatoonPolicy::Legacy, PlatoonPolicy::Direct] {
        for execution in [
            CombatExecution::Historical,
            CombatExecution::Coordinated,
            CombatExecution::Synchronized,
        ] {
            let mut c = config(true);
            c.platoon_policy = policy;
            c.combat_execution = execution;
            assert_eq!(
                HierarchyBot::new(c.clone()).is_ok(),
                policy != PlatoonPolicy::Legacy && execution == CombatExecution::Coordinated
            );
            c.shared_fire_target = SharedFireTarget::Off;
            assert!(HierarchyBot::new(c).is_ok());
        }
    }
}

#[test]
fn stationary_fallback_and_hold_mission_can_aim_without_movement_proposals() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    let mut order = bot.book.active().unwrap().clone();
    order.revision += 1;
    order.kind = MissionKind::Hold;
    order.target = None;
    order.success = SuccessCondition::OccupyUntil {
        region: order.region,
        tick: order.deadline,
    };
    assert_eq!(bot.book.apply(order, s.tick).result, AckResult::Accepted);
    let out = bot.shared_fire_proposals(&s, false, None);
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(90)),
            ..
        }
    )));
    s.tick = Tick(1);
    let none = bot.shared_fire_proposals(&s, false, Some(None));
    assert!(none.is_empty());
}

#[test]
fn actual_cancel_reissues_same_focus_but_suppressed_cancel_leaves_set_suppressed() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    for result in feedback(&first.commands, true).commands {
        bot.scheduler.acknowledge(result.clone()).unwrap();
        bot.shared_fire.acknowledge(&result);
    }
    let token = bot.roster.token(UnitId(1)).unwrap();
    for (tick, expect) in [(3, true), (6, false)] {
        s.tick = Tick(tick);
        bot.next_proposal += 1;
        bot.scheduler.submit(CommandProposal {
            id: ProposalId(bot.next_proposal),
            owner: token.owner,
            epoch: token.epoch,
            mission: bot.book.active().map(MissionOrder::key),
            valid_until: Tick(900),
            command: CoreCommand::CancelOrders { unit: UnitId(1) },
        });
        let proposals = bot.shared_fire_proposals(&s, false, None);
        for p in proposals {
            bot.scheduler.submit(p);
        }
        let issued = bot.scheduler.drain(s.tick, &bot.roster);
        bot.shared_fire.issued(&issued);
        assert_eq!(
            issued.iter().any(|p| matches!(
                p.command,
                CoreCommand::SetFireTarget {
                    unit: UnitId(1),
                    target: Some(_)
                }
            )),
            expect
        );
        for result in feedback(&issued, true).commands {
            bot.scheduler.acknowledge(result.clone()).unwrap();
            bot.shared_fire.acknowledge(&result);
        }
    }
}

#[test]
fn pending_old_clear_does_not_coalesce_cleanup_of_newer_set_and_late_clear_preserves_it() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let a = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    stop_engagement(&mut bot);
    s.tick = Tick(1);
    let old_clear = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    for intent in bot.plan_intents.values_mut() {
        *intent = ExecutionIntent::Engage;
    }
    s.tick = Tick(3);
    let b = fire_proposals(&bot.step(&s, &feedback(&a, true)).unwrap());
    assert_eq!(b.len(), 2);
    // An older accepted Clear cannot forget the newer, still-unacknowledged Set.
    s.tick = Tick(4);
    let output = bot.step(&s, &feedback(&old_clear, true)).unwrap();
    assert!(fire(&output).is_empty());
    assert_eq!(bot.shared_fire.managed().count(), 2);
    stop_engagement(&mut bot);
    s.tick = Tick(5);
    let clear = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    assert_eq!(clear.len(), 2);
    s.tick = Tick(7);
    assert!(fire(&bot.step(&s, &feedback(&clear, true)).unwrap()).is_empty());
    s.tick = Tick(8);
    assert!(fire(&bot.step(&s, &feedback(&b, true)).unwrap()).is_empty());
}

#[test]
fn terminal_and_permission_exit_clear_promptly_with_current_mission_context() {
    for terminal in [false, true] {
        let mut s = snapshot();
        let mut bot = HierarchyBot::new(config(true)).unwrap();
        let first = bot.step(&s, &Default::default()).unwrap();
        if terminal {
            s.tick = Tick(901);
        } else {
            s.tick = Tick(1);
            let mut revised = bot.book.active().unwrap().clone();
            revised.revision += 1;
            revised.deviations.clear();
            assert_eq!(bot.book.apply(revised, s.tick).result, AckResult::Accepted);
        }
        let out = bot.step(&s, &feedback(&first.commands, true)).unwrap();
        let clears = fire_proposals(&out);
        assert_eq!(clears.len(), 2);
        assert!(
            clears
                .iter()
                .all(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. }))
        );
        assert!(clears.iter().all(|p| if terminal {
            p.mission.is_none()
        } else {
            p.mission == bot.book.active().map(MissionOrder::key)
        }));
    }
}

#[test]
fn front_limited_or_dead_shooters_never_receive_set_and_dead_target_clears() {
    let mut s = snapshot();
    s.profiles.get_mut("fighter").unwrap().combat.front_limited = true;
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    assert!(fire(&bot.step(&s, &Default::default()).unwrap()).is_empty());
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    s.tick = Tick(1);
    s.units[0].health = 0.;
    s.contacts[0].health_fraction = Some(0.);
    let out = bot.step(&s, &feedback(&first.commands, true)).unwrap();
    assert_eq!(
        fire(&out),
        vec![(UnitId(2), None)],
        "dead shooter cannot receive cleanup; surviving controlled shooter clears dead current target"
    );
}

#[test]
fn suppressed_sets_are_not_managed_and_rejected_initial_sets_need_no_clear() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    let first = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    s.tick = Tick(3);
    assert!(fire(&bot.step(&s, &Default::default()).unwrap()).is_empty());
    stop_engagement(&mut bot);
    s.tick = Tick(4);
    assert!(
        fire(&bot.step(&s, &feedback(&first, false)).unwrap()).is_empty(),
        "only actually issued Sets may cause lifecycle cleanup"
    );
    assert_eq!(bot.shared_fire.managed().count(), 0);
}

#[test]
fn actual_positioning_report_focus_wins_even_none_and_replacement_needs_no_clear() {
    let mut s = snapshot();
    let mut bot = HierarchyBot::new(config(true)).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    let mut second = s.contacts[0].clone();
    second.id = UnitId(91);
    s.contacts.push(second);
    s.tick = Tick(3);
    let replacement = bot.shared_fire_proposals(&s, false, Some(Some(UnitId(91))));
    assert_eq!(replacement.len(), 2);
    assert!(replacement.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(91)),
            ..
        }
    )));
    let absent = bot.shared_fire_proposals(&s, false, Some(None));
    assert_eq!(absent.len(), 2);
    assert!(
        absent
            .iter()
            .all(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. })),
        "an explicit no-focus report must not invoke stationary fallback"
    );
}

fn objective_fixture(mode: &str) -> (HierarchyBot, ActorSnapshot) {
    let mut s = snapshot();
    let mut factory = s.profiles["fighter"].clone();
    factory.name = "objective".into();
    factory.role = UnitRole::Factory;
    factory.range = 0.;
    factory.damage = 0.;
    factory.speed = 0.;
    s.profiles.insert("objective".into(), factory);
    s.contacts.push(Contact {
        id: UnitId(91),
        position: Point2::new(320., 200.),
        identity: Some("objective".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut value = serde_json::to_value(config(false)).unwrap();
    value["target"] = 91.into();
    value["shared_fire_target"] = mode.into();
    (
        HierarchyBot::new(serde_json::from_value(value).unwrap()).unwrap(),
        s,
    )
}

#[test]
fn raid_strike_prefers_reachable_objective_even_if_screen_is_out_of_shooter_range() {
    let run = |mode| {
        let (mut bot, mut s) = objective_fixture(mode);
        s.units[1].range = 200.;
        s.contacts[0].position = Point2::new(200., 393.);
        let first = bot.step(&s, &Default::default()).unwrap();
        let primary = |out: &BotStep| out.commands.iter()
            .filter(|p| !matches!(p.command, CoreCommand::SetFireTarget { .. }))
            .map(|p| p.command.clone()).collect::<Vec<_>>();
        (fire(&first), primary(&first))
    };
    let (baseline_fire, baseline_move) = run("mission_target_first");
    let (strike_fire, strike_move) = run("raid_strike_target_first");
    assert!(!baseline_fire.iter().any(|(id, _)| *id == UnitId(1)));
    assert!(strike_fire.contains(&(UnitId(1), Some(UnitId(91)))));
    assert_eq!(strike_move, baseline_move);
}

#[test]
fn raid_strike_clears_still_current_out_of_range_objective_off_cadence() {
    let (mut bot, mut s) = objective_fixture("raid_strike_target_first");
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(fire(&first).contains(&(UnitId(1), Some(UnitId(91)))));
    s.tick = Tick(1);
    s.contacts[1].position = Point2::new(500., 200.);
    let next = bot.step(&s, &feedback(&first.commands, true)).unwrap();
    assert!(fire(&next).contains(&(UnitId(1), None)));
}

#[test]
fn mission_target_first_overrides_per_unit_only_inside_existing_focus_eligible_cohort() {
    let (mut bot, s) = objective_fixture("mission_target_first");
    let out = bot.step(&s, &Default::default()).unwrap();
    assert_eq!(
        bot.shared_focus.map(|(_, id)| id),
        Some(UnitId(90)),
        "CP selection stays combat focus"
    );
    assert_eq!(
        fire(&out),
        vec![(UnitId(1), Some(UnitId(91))), (UnitId(2), Some(UnitId(91)))]
    );
    let (mut control, control_snapshot) = objective_fixture("current_combat_focus");
    let baseline = control
        .step(&control_snapshot, &Default::default())
        .unwrap();
    let primary = |step: &BotStep| {
        step.commands
            .iter()
            .filter(|p| !matches!(p.command, CoreCommand::SetFireTarget { .. }))
            .map(|p| p.command.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(primary(&out), primary(&baseline));
    let station_evidence = |step: &BotStep| {
        step.decision
            .events
            .iter()
            .filter(|event| event.event == "combat_positioning")
            .map(|event| event.detail.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(station_evidence(&out), station_evidence(&baseline));
    for event in out
        .decision
        .events
        .iter()
        .filter(|event| event.event == "shared_fire_target")
    {
        let detail: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
        assert_eq!(
            detail["focus"], "91",
            "request evidence must name actual objective, not CP focus90"
        );
    }
}

#[test]
fn legacy_mode_digest_fixture() {
    for mode in ["off", "current_combat_focus"] {
        let (mut bot, mut s) = objective_fixture(mode);
        let mut receipts = AdapterFeedback::default();
        let mut digest = 0xcbf29ce484222325_u64;
        for tick in [0, 1, 3, 4, 6] {
            s.tick = Tick(tick);
            if tick == 4 {
                s.contacts[1].visibility = Visibility::Remembered;
            }
            if tick == 6 {
                s.contacts[1].visibility = Visibility::Radar;
            }
            let step = bot.step(&s, &receipts).unwrap();
            for byte in serde_json::to_vec(&step.decision).unwrap() {
                digest = (digest ^ u64::from(byte)).wrapping_mul(0x100000001b3);
            }
            receipts = feedback(&step.commands, true);
        }
        assert_eq!(
            digest,
            if mode == "off" {
                0xf2b259446256b897
            } else {
                0x2e4d7f1ac462acba
            },
            "old mode decision bytes must match the frozen legal frame sequence"
        );
    }
}

#[test]
fn mission_priority_is_individual_and_has_no_old_mode_or_mission_scope_effect() {
    let (mut bot, mut s) = objective_fixture("mission_target_first");
    bot.step(&s, &Default::default()).unwrap();
    let order = bot.book.active().unwrap().clone();
    s.contacts[1].position = Point2::new(380., 200.);
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(&order),
            &s,
            UnitId(1),
            UnitId(90)
        ),
        UnitId(91),
        "exact range boundary qualifies"
    );
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(&order),
            &s,
            UnitId(2),
            UnitId(90)
        ),
        UnitId(90),
        "other shooter is outside its own conservative range"
    );
    for mode in [SharedFireTarget::Off, SharedFireTarget::CurrentCombatFocus] {
        assert_eq!(
            requested_fire_target(mode, Some(&order), &s, UnitId(1), UnitId(90)),
            UnitId(90)
        );
    }
    for kind in [
        MissionKind::Hold,
        MissionKind::Defend,
        MissionKind::Withdraw,
        MissionKind::Delay,
    ] {
        let mut other = order.clone();
        other.kind = kind;
        assert_eq!(
            requested_fire_target(
                SharedFireTarget::MissionTargetFirst,
                Some(&other),
                &s,
                UnitId(1),
                UnitId(90)
            ),
            UnitId(90)
        );
    }
    let mut mismatch = order.clone();
    mismatch.target = Some(UnitId(92));
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(&mismatch),
            &s,
            UnitId(1),
            UnitId(90)
        ),
        UnitId(90)
    );
    let mut no_destroy = order.clone();
    no_destroy.success = SuccessCondition::OccupyUntil {
        region: order.region,
        tick: order.deadline,
    };
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(&no_destroy),
            &s,
            UnitId(1),
            UnitId(90)
        ),
        UnitId(90)
    );
    no_destroy.success = SuccessCondition::Attrition {
        region: order.region,
        min_enemy_losses: 1,
    };
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(&no_destroy),
            &s,
            UnitId(1),
            UnitId(90)
        ),
        UnitId(90)
    );
}

#[test]
fn mission_priority_requires_current_alive_in_region_and_conservative_error_range() {
    let (mut bot, s) = objective_fixture("mission_target_first");
    bot.step(&s, &Default::default()).unwrap();
    let order = bot.book.active().unwrap();
    for visibility in [
        Visibility::LineOfSight,
        Visibility::Radar,
        Visibility::Sonar,
    ] {
        let mut case = s.clone();
        case.contacts[1].visibility = visibility;
        case.contacts[1].health_fraction = None;
        assert_eq!(
            requested_fire_target(
                SharedFireTarget::MissionTargetFirst,
                Some(order),
                &case,
                UnitId(1),
                UnitId(90)
            ),
            UnitId(91)
        );
    }
    for case in 0..7 {
        let mut altered = s.clone();
        match case {
            0 => altered.contacts[1].visibility = Visibility::Ghost,
            1 => altered.contacts[1].visibility = Visibility::Remembered,
            2 => altered.contacts[1].health_fraction = Some(0.),
            3 => altered.contacts[1].position = Point2::new(700., 200.),
            4 => altered.contacts[1].position_error = 64.01,
            5 => altered.contacts[1].position_error = 61., // distance120 +61 >180
            _ => altered.contacts.retain(|c| c.id != UnitId(91)),
        }
        assert_eq!(
            requested_fire_target(
                SharedFireTarget::MissionTargetFirst,
                Some(order),
                &altered,
                UnitId(1),
                UnitId(90)
            ),
            UnitId(90),
            "case {case}"
        );
    }
    let mut boundary = s.clone();
    boundary.contacts[1].position_error = 60.;
    assert_eq!(
        requested_fire_target(
            SharedFireTarget::MissionTargetFirst,
            Some(order),
            &boundary,
            UnitId(1),
            UnitId(90)
        ),
        UnitId(91)
    );
}

#[test]
fn objective_contact_loss_and_scope_exit_track_requested_target_not_cp_focus() {
    let (mut bot, mut s) = objective_fixture("mission_target_first");
    let initial = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    assert!(initial.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(91)),
            ..
        }
    )));
    s.tick = Tick(1);
    s.contacts[1].visibility = Visibility::Remembered;
    assert!(
        fire(&bot.step(&s, &feedback(&initial, true)).unwrap()).is_empty(),
        "native contact-loss pruning needs no redundant clear"
    );
    assert_eq!(
        bot.shared_fire.managed().count(),
        0,
        "tracked actual objective was pruned while CP focus90 stayed current"
    );
    assert_eq!(bot.shared_focus.map(|(_, id)| id), Some(UnitId(90)));
    s.tick = Tick(3);
    let fallback = fire_proposals(&bot.step(&s, &Default::default()).unwrap());
    assert_eq!(fallback.len(), 2);
    assert!(fallback.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(90)),
            ..
        }
    )));
    s.tick = Tick(6);
    s.contacts[1].visibility = Visibility::Radar;
    let objective = fire_proposals(&bot.step(&s, &feedback(&fallback, true)).unwrap());
    assert_eq!(objective.len(), 2);
    assert!(objective.iter().all(|p| matches!(
        p.command,
        CoreCommand::SetFireTarget {
            target: Some(UnitId(91)),
            ..
        }
    )));
    stop_engagement(&mut bot);
    s.tick = Tick(7);
    let clears = fire_proposals(&bot.step(&s, &feedback(&objective, true)).unwrap());
    assert_eq!(clears.len(), 2);
    assert!(
        clears
            .iter()
            .all(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. }))
    );
    s.tick = Tick(8);
    assert!(fire(&bot.step(&s, &feedback(&clears, true)).unwrap()).is_empty());
}

#[test]
fn objective_in_range_cannot_add_shooters_outside_cp_focus_gate_or_enable_front_limited() {
    let (mut bot, mut s) = objective_fixture("mission_target_first");
    s.contacts[1].position = Point2::new(205., 220.); // short-range unit3 can reach only objective
    s.units[1].definition = "front_limited".into();
    let mut fixed = s.profiles["fighter"].clone();
    fixed.combat.front_limited = true;
    s.profiles.insert("front_limited".into(), fixed);
    let out = bot.step(&s, &Default::default()).unwrap();
    assert_eq!(fire(&out), vec![(UnitId(1), Some(UnitId(91)))]);
}
