use ach_core::{platoon_policy::*, *};

const SCREEN: usize = 1;

fn region() -> Region {
    Region {
        center: Point2::new(600.0, 250.0),
        radius: 700.0,
    }
}

fn order(kind: MissionKind) -> MissionOrder {
    MissionOrder::new(MissionId(1), 1, kind, Tick(0), Tick(600), region())
}

fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1000.0, 500.0));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(100.0, 200.0),
        health: 75.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 200.0,
        speed: 50.0,
    });
    s
}

fn with_asset(mut s: ActorSnapshot) -> ActorSnapshot {
    let mut asset = s.units[0].clone();
    asset.id = UnitId(99);
    s.units.push(asset);
    s
}

fn protected_raid() -> MissionOrder {
    let mut raid = order(MissionKind::Raid);
    raid.success = SuccessCondition::ProtectUntil {
        target: UnitId(99),
        tick: Tick(500),
    };
    raid
}

fn mask(order: &MissionOrder, s: &ActorSnapshot, ctx: PlatoonPolicyContext) -> [bool; 4] {
    action_mask_with_raid_plan_mask(order, s, ctx, RaidPlanMask::NoScreen)
}

#[test]
fn all_is_bit_identical_to_the_public_action_mask_for_every_state() {
    let mut states = Vec::new();
    for kind in [
        MissionKind::Hold,
        MissionKind::Withdraw,
        MissionKind::Delay,
        MissionKind::Defend,
        MissionKind::Raid,
    ] {
        for protected in [false, true] {
            for tick in [0, 10, 59, 60, 61, 599, 600, 601] {
                for plan in [None, Some(0), Some(1), Some(2), Some(3), Some(9)] {
                    for started in [0, 30] {
                        let mut o = if protected {
                            protected_raid()
                        } else {
                            order(kind)
                        };
                        o.kind = kind;
                        o.target = Some(UnitId(99));
                        states.push((
                            o,
                            tick,
                            PlatoonPolicyContext {
                                plan,
                                plan_started: Tick(started),
                                ..Default::default()
                            },
                        ));
                    }
                }
            }
        }
    }
    for (o, tick, ctx) in states {
        for s in [snapshot(tick), with_asset(snapshot(tick))] {
            let public = action_mask(&o, &s, ctx);
            assert_eq!(
                action_mask_with_raid_plan_mask(&o, &s, ctx, RaidPlanMask::All),
                public
            );
            // No option can create an empty mask or enable a new action.
            let restricted = mask(&o, &s, ctx);
            assert!(restricted.iter().any(|m| *m));
            assert!(
                restricted
                    .iter()
                    .zip(public)
                    .all(|(restricted, public)| !restricted || public)
            );
        }
    }
}

#[test]
fn fresh_free_raid_keeps_direct_pincer_and_regroup_but_not_screen() {
    let s = snapshot(0);
    assert_eq!(
        action_mask(&order(MissionKind::Raid), &s, Default::default()),
        [true; 4]
    );
    assert_eq!(
        mask(&order(MissionKind::Raid), &s, Default::default()),
        [true, false, true, true]
    );
    // After a previous plan's dwell has ended the same free mask applies.
    for plan in [0, 1, 2, 3] {
        let ctx = PlatoonPolicyContext {
            plan: Some(plan),
            plan_started: Tick(0),
            ..Default::default()
        };
        assert_eq!(
            mask(&order(MissionKind::Raid), &snapshot(60), ctx),
            [true, false, true, true],
            "plan {plan}"
        );
    }
}

#[test]
fn dwell_lifecycle_and_withdraw_masks_are_never_narrowed_or_emptied() {
    let raid = order(MissionKind::Raid);
    // A Screen plan inside its dwell stays legal until the dwell ends.
    let screen = PlatoonPolicyContext {
        plan: Some(1),
        plan_started: Tick(10),
        ..Default::default()
    };
    let during = mask(&raid, &snapshot(69), screen);
    assert_eq!(during, [false, true, false, false]);
    assert_eq!(during, action_mask(&raid, &snapshot(69), screen));
    assert_eq!(
        mask(&raid, &snapshot(70), screen),
        [true, false, true, true]
    );
    // Other plans' dwell is unchanged.
    for plan in [0, 2, 3] {
        let ctx = PlatoonPolicyContext {
            plan: Some(plan),
            plan_started: Tick(10),
            ..Default::default()
        };
        assert_eq!(
            mask(&raid, &snapshot(30), ctx),
            action_mask(&raid, &snapshot(30), ctx)
        );
    }
    // Deadline / expiry and Withdraw force Regroup.
    assert_eq!(
        mask(&raid, &snapshot(600), screen),
        [false, false, false, true]
    );
    let mut early = raid.clone();
    early.expires = Tick(50);
    assert_eq!(
        mask(&early, &snapshot(50), Default::default()),
        [false, false, false, true]
    );
    let withdraw = order(MissionKind::Withdraw);
    assert_eq!(
        mask(&withdraw, &snapshot(0), Default::default()),
        [false, false, false, true]
    );
}

#[test]
fn other_missions_and_protected_asset_raids_keep_screen() {
    let s = with_asset(snapshot(0));
    for kind in [MissionKind::Hold, MissionKind::Delay] {
        assert_eq!(mask(&order(kind), &s, Default::default()), [true; 4]);
    }
    let mut defend = order(MissionKind::Defend);
    defend.target = Some(UnitId(99));
    assert_eq!(
        mask(&defend, &s, Default::default()),
        action_mask(&defend, &s, Default::default())
    );
    assert_eq!(mask(&defend, &s, Default::default()), [true; 4]);
    // Raid with a protected-asset success condition is out of scope.
    assert_eq!(mask(&protected_raid(), &s, Default::default()), [true; 4]);
    // A lost protected asset still forces Regroup.
    assert_eq!(
        mask(&protected_raid(), &snapshot(0), Default::default()),
        [false, false, false, true]
    );
}

#[test]
fn flag_serialization_defaults_omission_and_rejection() {
    let omitted: BotConfig = serde_json::from_str("{}").unwrap();
    let explicit: BotConfig = serde_json::from_str(r#"{"raid_plan_mask":"all"}"#).unwrap();
    let old_bytes = serde_json::to_vec(&omitted).unwrap();
    assert_eq!(old_bytes, serde_json::to_vec(&explicit).unwrap());
    assert!(!String::from_utf8(old_bytes).unwrap().contains("raid_plan"));
    assert!(
        serde_json::to_value(&explicit)
            .unwrap()
            .get("raid_plan_mask")
            .is_none()
    );
    let restricted: BotConfig = serde_json::from_str(r#"{"raid_plan_mask":"no_screen"}"#).unwrap();
    assert_eq!(restricted.raid_plan_mask, RaidPlanMask::NoScreen);
    let encoded = serde_json::to_value(&restricted).unwrap();
    assert_eq!(encoded["raid_plan_mask"], "no_screen");
    let round: BotConfig = serde_json::from_value(encoded).unwrap();
    assert_eq!(round.raid_plan_mask, RaidPlanMask::NoScreen);
    for bad in ["screen", "No_Screen", "none", ""] {
        assert!(
            serde_json::from_value::<BotConfig>(serde_json::json!({"raid_plan_mask": bad}))
                .is_err(),
            "{bad}"
        );
    }
    assert!(serde_json::from_str::<BotConfig>(r#"{"raid_plan_mask":null}"#).is_err());
}

fn screen_loving_model() -> policy::DensePolicy {
    let mut model = new_model(0).unwrap();
    // Output rows are [bias, weights...]; bias Screen far above the rest.
    model.parameters[INPUT_NAMES.len() + 1] = 10.0;
    model
}

fn raid_config(mask: RaidPlanMask) -> BotConfig {
    BotConfig {
        mission: MissionKind::Raid,
        doctrine: Doctrine::Raid,
        region: region(),
        deadline: Tick(600),
        expires: Tick(700),
        platoon_policy: PlatoonPolicy::Learned,
        platoon_model: Some(screen_loving_model()),
        raid_plan_mask: mask,
        policy_trace: true,
        ..Default::default()
    }
}

fn trace(config: BotConfig) -> Vec<PolicyDecision> {
    let mut bot = HierarchyBot::new(config).unwrap();
    let mut decisions = Vec::new();
    for tick in 0..=400 {
        let mut s = snapshot(tick);
        s.contacts.push(Contact {
            id: UnitId(20),
            position: Point2::new(450.0, 250.0),
            identity: None,
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.0,
            position_error: 32.0,
        });
        let step = bot.step(&s, &Default::default()).unwrap();
        decisions.extend(step.policy_decision);
    }
    decisions
}

#[test]
fn runtime_greedy_sampling_and_teacher_traces_exclude_screen_once_free() {
    let control = trace(raid_config(RaidPlanMask::All));
    assert!(control.len() >= 2);
    assert_eq!(
        control[0].action, SCREEN,
        "control model must prefer Screen"
    );
    assert_eq!(control[0].mask, [true; 4]);

    let greedy = trace(raid_config(RaidPlanMask::NoScreen));
    assert!(greedy.len() >= 2);
    let mut sampled_config = raid_config(RaidPlanMask::NoScreen);
    sampled_config.policy_sampling = Some(PolicySamplingConfig { seed: 7 });
    let sampled = trace(sampled_config);
    let mut teacher_config = raid_config(RaidPlanMask::NoScreen);
    teacher_config.policy_teacher_rollout = true;
    let teacher = trace(teacher_config);
    for (label, decisions) in [
        ("greedy", &greedy),
        ("sampled", &sampled),
        ("teacher", &teacher),
    ] {
        assert!(!decisions.is_empty(), "{label}");
        for d in decisions {
            // The free mask is the traced mask; no path bypasses it.
            if d.mask.iter().filter(|m| **m).count() > 1 {
                assert_eq!(d.mask, [true, false, true, true], "{label} {:?}", d.tick);
            }
            assert!(d.mask[d.action], "{label} action is legal");
            assert!(d.mask[d.teacher_action], "{label} teacher is legal");
            assert_ne!(d.action, SCREEN, "{label} {:?}", d.tick);
            assert_ne!(d.teacher_action, SCREEN, "{label} {:?}", d.tick);
        }
    }
    // Sampling probabilities place no mass on the removed action.
    for d in &sampled {
        let p = probabilities(&d.logits, &d.mask).unwrap();
        assert_eq!(p[SCREEN], 0.0);
        assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }
    // Old behavior is otherwise unchanged: the default trace is the old mask.
    let omitted = trace(BotConfig {
        raid_plan_mask: Default::default(),
        ..raid_config(RaidPlanMask::All)
    });
    assert_eq!(omitted, control);
}

/// Fixed policies never consult the learned action mask, so the setting is
/// accepted (preparation and baselines clone templates that carry it) and must
/// not change a single action or decision record. Only the config fingerprint
/// (the serialized bytes) differs, so the option stays visible in identity.
fn fixed_run(policy: PlatoonPolicy, mask: RaidPlanMask) -> Vec<String> {
    let config = BotConfig {
        mission: MissionKind::Raid,
        doctrine: Doctrine::Raid,
        region: region(),
        deadline: Tick(600),
        expires: Tick(700),
        platoon_policy: policy,
        raid_plan_mask: mask,
        ..Default::default()
    };
    let mut bot = HierarchyBot::new(config).expect("fixed policy accepts the option");
    let mut out = Vec::new();
    for tick in 0..=400 {
        let mut s = snapshot(tick);
        s.contacts.push(Contact {
            id: UnitId(20),
            position: Point2::new(450.0, 250.0),
            identity: None,
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.0,
            position_error: 32.0,
        });
        let step = bot.step(&s, &Default::default()).unwrap();
        out.push(serde_json::to_string(&step).unwrap());
    }
    out
}

#[test]
fn fixed_policies_accept_the_option_and_ignore_it() {
    for policy in [
        PlatoonPolicy::Legacy,
        PlatoonPolicy::Coordinated,
        PlatoonPolicy::Direct,
        PlatoonPolicy::Screen,
        PlatoonPolicy::Pincer,
        PlatoonPolicy::Regroup,
    ] {
        let base = fixed_run(policy, RaidPlanMask::All);
        let restricted = fixed_run(policy, RaidPlanMask::NoScreen);
        assert!(base.len() > 100);
        assert!(base.iter().any(|step| step.contains("\"commands\":[{")));
        assert_eq!(
            base, restricted,
            "{policy:?} commands/decision records changed"
        );
        let config = |mask| BotConfig {
            platoon_policy: policy,
            raid_plan_mask: mask,
            ..Default::default()
        };
        // The option stays configured and identity-visible.
        let (a, b) = (
            serde_json::to_vec(&config(RaidPlanMask::All)).unwrap(),
            serde_json::to_vec(&config(RaidPlanMask::NoScreen)).unwrap(),
        );
        assert_ne!(a, b, "{policy:?} fingerprint bytes must differ");
        assert_eq!(
            serde_json::from_slice::<BotConfig>(&b)
                .unwrap()
                .raid_plan_mask,
            RaidPlanMask::NoScreen
        );
    }
    assert!(HierarchyBot::new(raid_config(RaidPlanMask::NoScreen)).is_ok());
    let side0 = serde_json::to_vec(&raid_config(RaidPlanMask::NoScreen)).unwrap();
    let base = serde_json::to_vec(&raid_config(RaidPlanMask::All)).unwrap();
    assert_ne!(side0, base);
}

#[test]
fn assault_only_masks_screen_unpermitted_regroup_and_single_squad_pincer() {
    use std::collections::BTreeMap;

    let mut two_squad_snapshot = snapshot(0);
    let mut u2 = two_squad_snapshot.units[0].clone();
    u2.id = UnitId(2);
    two_squad_snapshot.units.push(u2);

    let one_squad: BTreeMap<SquadId, Vec<UnitId>> =
        BTreeMap::from([(SquadId(1), vec![UnitId(1)])]);
    let two_squads: BTreeMap<SquadId, Vec<UnitId>> =
        BTreeMap::from([(SquadId(1), vec![UnitId(1)]), (SquadId(2), vec![UnitId(2)])]);

    let raid_no_retreat = order(MissionKind::Raid);
    assert_eq!(
        action_mask_for_platoon(
            &raid_no_retreat,
            &two_squad_snapshot,
            &two_squads,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [true, false, true, false]
    );

    let mut raid_with_retreat = raid_no_retreat.clone();
    raid_with_retreat
        .deviations
        .push(PermittedDeviation::EmergencyRetreat);
    assert_eq!(
        action_mask_for_platoon(
            &raid_with_retreat,
            &two_squad_snapshot,
            &two_squads,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [true, false, true, true]
    );

    assert_eq!(
        action_mask_for_platoon(
            &raid_no_retreat,
            &two_squad_snapshot,
            &one_squad,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [true, false, false, false]
    );

    // Lifecycle (Withdraw, expiry, asset_lost) and 60-tick dwell masks are never narrowed.
    assert_eq!(
        action_mask_for_platoon(
            &order(MissionKind::Withdraw),
            &two_squad_snapshot,
            &one_squad,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [false, false, false, true]
    );
    assert_eq!(
        action_mask_for_platoon(
            &raid_no_retreat,
            &snapshot(600),
            &one_squad,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [false, false, false, true]
    );
    assert_eq!(
        action_mask_for_platoon(
            &protected_raid(),
            &snapshot(0),
            &one_squad,
            Default::default(),
            RaidPlanMask::AssaultOnly,
        ),
        [false, false, false, true]
    );
    let pincer_dwell = PlatoonPolicyContext {
        plan: Some(2),
        plan_started: Tick(10),
        ..Default::default()
    };
    assert_eq!(
        action_mask_for_platoon(
            &raid_no_retreat,
            &snapshot(30),
            &one_squad,
            pincer_dwell,
            RaidPlanMask::AssaultOnly,
        ),
        [false, false, true, false]
    );

    // All and NoScreen stay bit-identical to action_mask_with_raid_plan_mask.
    for variant in [RaidPlanMask::All, RaidPlanMask::NoScreen] {
        for members in [&one_squad, &two_squads] {
            for ctx in [Default::default(), pincer_dwell] {
                assert_eq!(
                    action_mask_for_platoon(&raid_no_retreat, &two_squad_snapshot, members, ctx, variant),
                    action_mask_with_raid_plan_mask(&raid_no_retreat, &two_squad_snapshot, ctx, variant)
                );
            }
        }
    }
}
