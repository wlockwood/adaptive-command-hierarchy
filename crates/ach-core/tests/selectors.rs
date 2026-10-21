use ach_core::brains::squad::SquadController;
use ach_core::*;

const FIXED: [(&str, SelectorPolicy, FormationMode); 5] = [
    ("charge", SelectorPolicy::Charge, FormationMode::Charge),
    ("hold", SelectorPolicy::Hold, FormationMode::Hold),
    ("orbit", SelectorPolicy::Orbit, FormationMode::Orbit),
    (
        "encircle",
        SelectorPolicy::Encircle,
        FormationMode::Encircle,
    ),
    ("kite", SelectorPolicy::Kite, FormationMode::Kite),
];
const KINDS: [MissionKind; 4] = [
    MissionKind::Hold,
    MissionKind::Defend,
    MissionKind::Raid,
    MissionKind::Delay,
];

fn assignment(kind: MissionKind) -> SquadAssignment {
    SquadAssignment {
        units: vec![UnitId(1), UnitId(2)],
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind,
        anchor: Point2::new(200.0, 200.0),
        region: Region {
            center: Point2::new(200.0, 200.0),
            radius: 150.0,
        },
        rally: Point2::new(100.0, 200.0),
        target: Some(UnitId(7)),
        deadline: Tick(200),
        expires: Tick(300),
        may_retreat: true,
        preset_revision: 1,
    }
}
fn contact(visibility: Visibility, identity: Option<&str>) -> Contact {
    Contact {
        id: UnitId(7),
        position: Point2::new(260.0, 200.0),
        identity: identity.map(Into::into),
        health_fraction: None,
        visibility,
        age_seconds: 0.0,
        position_error: 20.0,
    }
}
fn view(tick: u64, contacts: Vec<Contact>) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(512.0, 512.0));
    for id in 1..=2 {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position: Point2::new(200.0, 200.0 + id as f32 * 20.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 120.0,
            speed: 60.0,
        });
    }
    s.contacts = contacts;
    s
}
fn foe_profile(range: f32) -> UnitProfile {
    UnitProfile {
        name: "foe".into(),
        health: 100.0,
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed: 30.0,
        range,
        damage: 5.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: Default::default(),
    }
}
fn controller(selector: SelectorPolicy) -> SquadController {
    let mut c = SquadController::default();
    c.selector = selector;
    c
}
fn first_decision(
    selector: SelectorPolicy,
    kind: MissionKind,
    contacts: Vec<Contact>,
) -> SquadReport {
    controller(selector)
        .update(&assignment(kind), &view(0, contacts))
        .report
}
/// What the heuristic decides when nothing is known about the enemy.
fn scripted_without_contact(kind: MissionKind) -> FormationMode {
    if kind == MissionKind::Raid {
        FormationMode::Charge
    } else {
        FormationMode::Hold
    }
}
fn legacy_keys() -> Vec<&'static str> {
    let mut keys = vec![
        "budget",
        "cadences",
        "deadline",
        "delivery_deadline",
        "doctrine",
        "expires",
        "mission",
        "product",
        "rally",
        "region",
        "request_reinforcement",
    ];
    keys.sort();
    keys
}

// ---- configuration and serialization --------------------------------------

#[test]
fn default_and_heuristic_serialize_exactly_as_legacy_configs() {
    assert_eq!(SelectorPolicy::default(), SelectorPolicy::Heuristic);
    assert_eq!(BotConfig::default().selector, SelectorPolicy::Heuristic);
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    let mut keys: Vec<_> = legacy.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        legacy_keys(),
        "no selector key unless a control is set"
    );

    // A config written before selectors existed parses to the heuristic and
    // writes back unchanged, so fingerprints of existing runs stay valid.
    let parsed: BotConfig = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(parsed.selector, SelectorPolicy::Heuristic);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), legacy);
    assert_eq!(
        serde_json::to_string(&parsed).unwrap(),
        serde_json::to_string(&BotConfig::default()).unwrap()
    );

    // Saying "heuristic" out loud is the same as saying nothing.
    let mut explicit = legacy.clone();
    explicit["selector"] = "heuristic".into();
    let parsed: BotConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(parsed.selector, SelectorPolicy::Heuristic);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), legacy);
    assert!(SelectorPolicy::Heuristic.is_heuristic());
    assert!(FIXED.iter().all(|(_, p, _)| !p.is_heuristic()));
}

#[test]
fn each_control_round_trips_under_its_snake_case_name() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    for (name, policy, mode) in FIXED {
        let mut json = legacy.clone();
        json["selector"] = name.into();
        let parsed: BotConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(parsed.selector, policy, "{name}");
        assert_eq!(policy.fixed_mode(), Some(mode));
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
        assert_eq!(serde_json::to_value(policy).unwrap(), name);
        let again: BotConfig =
            serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
        assert_eq!(again.selector, policy);
    }
    assert_eq!(SelectorPolicy::Heuristic.fixed_mode(), None);
    assert_eq!(
        serde_json::to_value(SelectorPolicy::Heuristic).unwrap(),
        "heuristic"
    );
}

#[test]
fn unknown_or_malformed_selectors_are_rejected() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    for bad in [
        serde_json::json!("fast"),
        serde_json::json!("Charge"),
        serde_json::json!("KITE"),
        serde_json::json!(""),
        serde_json::json!(5),
        serde_json::json!(null),
        serde_json::json!(["charge"]),
    ] {
        let mut json = legacy.clone();
        json["selector"] = bad.clone();
        assert!(
            serde_json::from_value::<BotConfig>(json).is_err(),
            "{bad} should be refused"
        );
    }
    assert!(serde_json::from_str::<SelectorPolicy>("\"learned\"").is_err());
}

// ---- fixed controls against real squad execution ---------------------------

#[test]
fn heuristic_is_unchanged_by_the_selector_machinery() {
    let current = || vec![contact(Visibility::Radar, None)];
    assert_eq!(
        first_decision(SelectorPolicy::Heuristic, MissionKind::Hold, current()).requested,
        FormationMode::Hold
    );
    assert_eq!(
        first_decision(SelectorPolicy::Heuristic, MissionKind::Defend, current()).requested,
        FormationMode::Hold
    );
    assert_eq!(
        first_decision(SelectorPolicy::Heuristic, MissionKind::Raid, current()).requested,
        FormationMode::Charge
    );
    assert_eq!(
        first_decision(SelectorPolicy::Heuristic, MissionKind::Delay, current()).requested,
        FormationMode::Kite
    );
    // Range advantage over an identified contact still means Kite.
    let mut s = view(0, vec![contact(Visibility::Radar, Some("foe"))]);
    s.profiles.insert("foe".into(), foe_profile(50.0));
    let report = controller(SelectorPolicy::Heuristic)
        .update(&assignment(MissionKind::Hold), &s)
        .report;
    assert_eq!(report.requested, FormationMode::Kite);
    // And with nothing in sight it holds, except a Raid which approaches.
    for kind in KINDS {
        assert_eq!(
            first_decision(SelectorPolicy::Heuristic, kind, vec![]).requested,
            scripted_without_contact(kind),
            "{kind:?}"
        );
    }
}

#[test]
fn every_fixed_control_picks_its_mode_for_every_combat_mission_with_a_contact() {
    // Not masked: a Defend mission can orbit and a Raid can kite or hold.
    for (name, policy, mode) in FIXED {
        for kind in KINDS {
            let out = controller(policy).update(
                &assignment(kind),
                &view(0, vec![contact(Visibility::Radar, None)]),
            );
            assert_eq!(out.report.requested, mode, "{name} during {kind:?}");
            assert_eq!(out.report.accepted, mode, "{name} during {kind:?}");
            assert_eq!(out.report.executing, mode, "{name} during {kind:?}");
            assert_eq!(out.formation.accepted, mode);
            assert_eq!(out.formation.intents.len(), 2, "real execution happened");
            for intent in &out.formation.intents {
                assert!(intent.destination.finite());
                assert_eq!(intent.target, Some(Target::Entity { unit: UnitId(7) }));
            }
        }
    }
}

#[test]
fn fixed_modes_execute_distinct_geometry_for_the_same_situation() {
    // The control changes the actual movement, not just a label.
    let mut destinations = std::collections::BTreeSet::new();
    for (_, policy, mode) in FIXED {
        let out = controller(policy).update(
            &assignment(MissionKind::Hold),
            &view(0, vec![contact(Visibility::Radar, None)]),
        );
        let d = out.formation.intents[0].destination;
        destinations.insert(format!("{:.1},{:.1}", d.x, d.z));
        assert_eq!(out.formation.accepted, mode);
    }
    assert!(
        destinations.len() >= 4,
        "modes should not collapse to one geometry: {destinations:?}"
    );
}

#[test]
fn without_a_contact_charge_and_hold_stay_fixed_and_the_rest_fall_back_truthfully() {
    for kind in KINDS {
        let charge = first_decision(SelectorPolicy::Charge, kind, vec![]);
        assert_eq!(
            (charge.requested, charge.accepted),
            (FormationMode::Charge, FormationMode::Charge)
        );
        let hold = first_decision(SelectorPolicy::Hold, kind, vec![]);
        assert_eq!(
            (hold.requested, hold.accepted),
            (FormationMode::Hold, FormationMode::Hold)
        );
        for policy in [
            SelectorPolicy::Orbit,
            SelectorPolicy::Encircle,
            SelectorPolicy::Kite,
        ] {
            let r = first_decision(policy, kind, vec![]);
            let expected = scripted_without_contact(kind);
            assert_eq!(
                r.requested, expected,
                "{policy:?} during {kind:?} must not claim its own mode"
            );
            assert_eq!(r.accepted, expected);
        }
    }
}

#[test]
fn charge_approaches_a_known_region_with_no_contact() {
    let out =
        controller(SelectorPolicy::Charge).update(&assignment(MissionKind::Hold), &view(0, vec![]));
    assert_eq!(out.report.requested, FormationMode::Charge);
    assert!(out.formation.intents.iter().all(|i| i.target.is_none()));
    let a = assignment(MissionKind::Hold);
    for intent in &out.formation.intents {
        assert!(
            a.region.contains(intent.destination),
            "stays inside the region"
        );
    }
}

#[test]
fn stale_or_unknown_contacts_are_redacted_from_fixed_controls() {
    for visibility in [Visibility::Remembered, Visibility::Ghost] {
        for policy in [
            SelectorPolicy::Orbit,
            SelectorPolicy::Encircle,
            SelectorPolicy::Kite,
        ] {
            let out = controller(policy).update(
                &assignment(MissionKind::Hold),
                &view(0, vec![contact(visibility, Some("foe"))]),
            );
            assert_eq!(
                out.report.requested,
                FormationMode::Hold,
                "{policy:?} saw a {visibility:?} contact as if it were current"
            );
            assert!(
                out.formation.intents.iter().all(|i| i.target.is_none()),
                "no target may be taken from memory"
            );
        }
    }
    // A fixed control never reads an identity or a profile, so what the
    // enemy turns out to be cannot change its choice.
    let unknown = contact(Visibility::Radar, None);
    let mut known = view(0, vec![contact(Visibility::Radar, Some("foe"))]);
    known.profiles.insert("foe".into(), foe_profile(10.0));
    let mut far = view(0, vec![contact(Visibility::Radar, Some("foe"))]);
    far.profiles.insert("foe".into(), foe_profile(900.0));
    for (_, policy, mode) in FIXED {
        for s in [view(0, vec![unknown.clone()]), known.clone(), far.clone()] {
            let r = controller(policy)
                .update(&assignment(MissionKind::Hold), &s)
                .report;
            assert_eq!(r.requested, mode);
        }
    }
    // The heuristic does read it, which is the whole difference between them.
    let kite = controller(SelectorPolicy::Heuristic)
        .update(&assignment(MissionKind::Hold), &known)
        .report;
    let hold = controller(SelectorPolicy::Heuristic)
        .update(&assignment(MissionKind::Hold), &far)
        .report;
    assert_eq!(kite.requested, FormationMode::Kite);
    assert_eq!(hold.requested, FormationMode::Hold);
}

// ---- scripted lifecycle beats every control --------------------------------

#[test]
fn withdraw_expiry_and_terminal_fallback_override_every_control() {
    let current = || vec![contact(Visibility::Radar, None)];
    for (name, policy, _) in FIXED {
        // WITHDRAW walks to the rally point whatever the control says.
        let a = assignment(MissionKind::Withdraw);
        let out = controller(policy).update(&a, &view(0, current()));
        assert_eq!(
            out.report.requested,
            FormationMode::Hold,
            "{name} during withdraw"
        );
        assert_eq!(out.report.accepted, FormationMode::Hold);
        for intent in &out.formation.intents {
            assert_eq!(intent.destination, a.rally, "{name} must still withdraw");
        }
        // Authority that has run out leaves the squad holding.
        let mut expired = assignment(MissionKind::Raid);
        expired.expires = Tick(40);
        let out = controller(policy).update(&expired, &view(40, current()));
        assert_eq!(
            out.report.requested,
            FormationMode::Hold,
            "{name} after expiry"
        );
        // The mission closing resets any persistent mode.
        let mut c = controller(policy);
        c.update(&assignment(MissionKind::Hold), &view(0, current()));
        let closed = c.fallback(&assignment(MissionKind::Hold), &view(3, current()));
        assert_eq!(
            closed.report.requested,
            FormationMode::Hold,
            "{name} at closure"
        );
        assert_eq!(closed.report.accepted, FormationMode::Hold);
    }
}

// ---- cadence, slots and dwell persist --------------------------------------

#[test]
fn a_blocked_switch_is_requested_but_not_accepted_until_dwell_ends() {
    let a = assignment(MissionKind::Hold);
    let mut c = controller(SelectorPolicy::Orbit);
    let with = |tick| view(tick, vec![contact(Visibility::Radar, None)]);
    let without = |tick| view(tick, vec![]);
    let first = c.update(&a, &with(0)).report;
    assert_eq!(
        (first.requested, first.accepted),
        (FormationMode::Orbit, FormationMode::Orbit)
    );
    // The contact is lost; the next selection tick asks for the scripted mode,
    // but the orbit has not yet run its minimum dwell.
    let blocked = c.update(&a, &without(15)).report;
    assert_eq!(blocked.requested, FormationMode::Hold);
    assert_eq!(
        blocked.accepted,
        FormationMode::Orbit,
        "dwell blocks the switch"
    );
    assert_eq!(blocked.executing, FormationMode::Orbit);
    // Once the dwell is over the squad actually changes mode.
    let released = c.update(&a, &without(30)).report;
    assert_eq!(
        (released.requested, released.accepted),
        (FormationMode::Hold, FormationMode::Hold)
    );
}

#[test]
fn selection_clock_slots_and_mode_state_persist_between_selections() {
    let a = assignment(MissionKind::Hold);
    let mut c = controller(SelectorPolicy::Encircle);
    let with = |tick| view(tick, vec![contact(Visibility::Radar, None)]);
    c.update(&a, &with(0));
    let slots = c.executor.state.as_ref().unwrap().slots.clone();
    let started = c.executor.state.as_ref().unwrap().mode_started;
    assert_eq!(c.selections, 1);
    // Between selections the retained request holds even if the contact is
    // gone; no new selection happens.
    let mid = c.update(&a, &view(3, vec![])).report;
    assert_eq!(mid.requested, FormationMode::Encircle);
    assert_eq!(c.selections, 1, "selection runs on its own clock");
    c.update(&a, &with(9));
    assert_eq!(c.selections, 1);
    c.update(&a, &with(15));
    assert_eq!(c.selections, 2);
    c.update(&a, &with(30));
    assert_eq!(c.selections, 3);
    let state = c.executor.state.as_ref().unwrap();
    assert_eq!(state.slots, slots, "slots stable across selections");
    assert_eq!(state.mode_started, started, "same mode keeps its state");
    // Updates ran at ticks 0, 3, 9, 15 and 30: execution on every one, selection on three.
    assert_eq!(c.executions, 5, "execution runs every update");
}

#[test]
fn a_new_assignment_selects_at_once_under_a_fixed_control() {
    let mut c = controller(SelectorPolicy::Kite);
    let with = |tick| view(tick, vec![contact(Visibility::Radar, None)]);
    c.update(&assignment(MissionKind::Hold), &with(0));
    assert_eq!(c.selections, 1);
    let mut moved = assignment(MissionKind::Hold);
    moved.anchor = Point2::new(220.0, 200.0);
    let r = c.update(&moved, &with(2)).report;
    assert_eq!(
        c.selections, 2,
        "an assignment change does not wait for the clock"
    );
    assert_eq!(r.requested, FormationMode::Kite);
}

// ---- the policy reaches the squad through the runtime ----------------------

fn bot_snapshot(tick: u64) -> ActorSnapshot {
    let mut s = view(tick, vec![contact(Visibility::Radar, None)]);
    s.map_size = Point2::new(1024.0, 512.0);
    s
}
fn bot(selector: SelectorPolicy, mission: MissionKind) -> HierarchyBot {
    let mut config = BotConfig {
        mission,
        selector,
        ..BotConfig::default()
    };
    config.cadences.execution = 1;
    HierarchyBot::new(config).unwrap()
}

#[test]
fn the_configured_policy_drives_the_squad_in_a_running_bot() {
    for (name, policy, mode) in FIXED {
        let mut b = bot(policy, MissionKind::Hold);
        let out = b
            .step(&bot_snapshot(0), &AdapterFeedback::default())
            .unwrap();
        assert_eq!(out.decision.squads[0].requested, mode, "{name}");
        assert_eq!(out.decision.squads[0].accepted, mode, "{name}");
    }
    let mut baseline = bot(SelectorPolicy::Heuristic, MissionKind::Hold);
    let out = baseline
        .step(&bot_snapshot(0), &AdapterFeedback::default())
        .unwrap();
    assert_eq!(out.decision.squads[0].requested, FormationMode::Hold);
}

#[test]
fn a_running_bot_does_not_let_a_control_override_a_withdraw_order() {
    for (name, policy, _) in FIXED {
        let mut b = bot(policy, MissionKind::Withdraw);
        let out = b
            .step(&bot_snapshot(0), &AdapterFeedback::default())
            .unwrap();
        assert_eq!(
            out.decision.squads[0].requested,
            FormationMode::Hold,
            "{name} must not turn a withdrawal into a fight"
        );
    }
}

#[test]
fn interleaved_bots_with_different_controls_stay_isolated() {
    let policies = [
        SelectorPolicy::Charge,
        SelectorPolicy::Kite,
        SelectorPolicy::Heuristic,
        SelectorPolicy::Encircle,
    ];
    let run_alone = |policy: SelectorPolicy| {
        let mut b = bot(policy, MissionKind::Hold);
        (0..60)
            .map(|t| {
                b.step(&bot_snapshot(t), &AdapterFeedback::default())
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let alone: Vec<_> = policies.iter().map(|p| run_alone(*p)).collect();
    let mut bots: Vec<_> = policies
        .iter()
        .map(|p| bot(*p, MissionKind::Hold))
        .collect();
    for t in 0..60 {
        // Round-robin, with the order reversed on odd ticks.
        let order: Vec<usize> = if t % 2 == 0 {
            (0..bots.len()).collect()
        } else {
            (0..bots.len()).rev().collect()
        };
        for i in order {
            let out = bots[i]
                .step(&bot_snapshot(t), &AdapterFeedback::default())
                .unwrap();
            assert_eq!(
                out, alone[i][t as usize],
                "bot {i} ({:?}) tick {t}",
                policies[i]
            );
        }
    }
    // And the controls really did behave differently from one another.
    let first: Vec<_> = alone
        .iter()
        .map(|run| run[0].decision.squads[0].requested)
        .collect();
    assert_eq!(
        first,
        vec![
            FormationMode::Charge,
            FormationMode::Kite,
            FormationMode::Hold,
            FormationMode::Encircle
        ]
    );
}
