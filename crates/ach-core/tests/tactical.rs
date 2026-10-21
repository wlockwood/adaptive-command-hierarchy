//! Behavioral tests for `SelectorPolicy::Tactical` (ACH-404).
//!
//! The rule under test (thresholds, missing-information handling and the
//! geometry of each mission) is documented on `SquadController::tactical_mode`.
//! These tests drive the real squad controller and executor; none of them
//! reaches into private state.
use ach_core::brains::squad::SquadController;
use ach_core::*;

const REGION_CENTER: Point2 = Point2 { x: 200.0, z: 200.0 };
const ASSET: UnitId = UnitId(90);
const ASSET_AT: Point2 = Point2 { x: 150.0, z: 200.0 };
/// Inside the region (60 from its center) and 110 from the asset.
const IN_REGION: Point2 = Point2 { x: 260.0, z: 200.0 };
/// Inside the region (130 from its center) but 180 from the asset.
const FAR_FROM_ASSET: Point2 = Point2 { x: 330.0, z: 200.0 };
/// Next to the asset.
const NEAR_ASSET: Point2 = Point2 { x: 170.0, z: 200.0 };
/// Well outside the region (300 from its center).
const OUTSIDE: Point2 = Point2 { x: 500.0, z: 200.0 };

const KINDS: [MissionKind; 4] = [
    MissionKind::Hold,
    MissionKind::Defend,
    MissionKind::Raid,
    MissionKind::Delay,
];

fn assignment(kind: MissionKind, members: usize) -> SquadAssignment {
    SquadAssignment {
        units: (1..=members as u32).map(|i| UnitId(i.into())).collect(),
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind,
        anchor: REGION_CENTER,
        region: Region {
            center: REGION_CENTER,
            radius: 150.0,
        },
        rally: Point2::new(100.0, 200.0),
        target: match kind {
            MissionKind::Defend => Some(ASSET),
            MissionKind::Raid => Some(UnitId(7)),
            _ => None,
        },
        deadline: Tick(200),
        expires: Tick(300),
        may_retreat: true,
        preset_revision: 1,
    }
}
fn contact(id: u64, at: Point2, visibility: Visibility, identity: Option<&str>) -> Contact {
    Contact {
        id: UnitId(id),
        position: at,
        identity: identity.map(Into::into),
        health_fraction: None,
        visibility,
        age_seconds: 0.0,
        position_error: 20.0,
    }
}
fn radar(id: u64, at: Point2, identity: Option<&str>) -> Contact {
    contact(id, at, Visibility::Radar, identity)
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
/// Own squad members 1..=n with the given ranges, one protected asset (id 90),
/// the given contacts, and a catalog of identified profiles.
fn view(tick: u64, ranges: &[f32], contacts: Vec<Contact>, foes: &[(&str, f32)]) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024.0, 512.0));
    for (i, range) in ranges.iter().enumerate() {
        s.units.push(OwnUnit {
            id: UnitId(i as u64 + 1),
            definition: "fixture".into(),
            position: Point2::new(200.0, 220.0 + i as f32 * 20.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: *range,
            speed: 60.0,
        });
    }
    s.units.push(OwnUnit {
        id: ASSET,
        definition: "fixture-asset".into(),
        position: ASSET_AT,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Factory,
        range: 0.0,
        speed: 0.0,
    });
    s.contacts = contacts;
    for (name, range) in foes {
        s.profiles.insert((*name).into(), foe_profile(*range));
    }
    s
}
const FOES: [(&str, f32); 3] = [("weak", 50.0), ("mid", 100.0), ("strong", 250.0)];

fn tactical() -> SquadController {
    let mut c = SquadController::default();
    c.selector = SelectorPolicy::Tactical;
    c
}
/// The report of the first decision a fresh controller makes.
fn first(
    policy: SelectorPolicy,
    kind: MissionKind,
    ranges: &[f32],
    contacts: Vec<Contact>,
) -> SquadReport {
    let mut c = SquadController::default();
    c.selector = policy;
    c.update(
        &assignment(kind, ranges.len()),
        &view(0, ranges, contacts, &FOES),
    )
    .report
}
fn mode(kind: MissionKind, ranges: &[f32], contacts: Vec<Contact>) -> FormationMode {
    let report = first(SelectorPolicy::Tactical, kind, ranges, contacts);
    assert_eq!(
        report.requested, report.accepted,
        "a fresh controller accepts what it requests"
    );
    report.requested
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
fn tactical_is_a_named_policy_that_pins_no_mode() {
    let policy = SelectorPolicy::Tactical;
    assert_eq!(serde_json::to_value(policy).unwrap(), "tactical");
    assert_eq!(
        serde_json::from_str::<SelectorPolicy>("\"tactical\"").unwrap(),
        policy
    );
    assert_eq!(policy.fixed_mode(), None);
    assert!(!policy.is_heuristic());
    assert_ne!(policy, SelectorPolicy::default());
    assert_eq!(SelectorPolicy::default(), SelectorPolicy::Heuristic);
}

#[test]
fn tactical_round_trips_through_bot_config_and_the_default_stays_omitted() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    let mut keys: Vec<_> = legacy.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, legacy_keys(), "the default still writes no selector");

    let mut json = legacy.clone();
    json["selector"] = "tactical".into();
    let parsed: BotConfig = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(parsed.selector, SelectorPolicy::Tactical);
    assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
    let again: BotConfig = serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
    assert_eq!(again.selector, SelectorPolicy::Tactical);

    // The legacy config is still byte-identical after a round trip.
    let heuristic: BotConfig = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(heuristic.selector, SelectorPolicy::Heuristic);
    assert_eq!(serde_json::to_value(&heuristic).unwrap(), legacy);
}

#[test]
fn near_misses_of_the_tactical_name_are_rejected() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    for bad in [
        "Tactical",
        "TACTICAL",
        "tactic",
        "tactics",
        "tactical ",
        " tactical",
        "tactical_v2",
        "smart",
    ] {
        let mut json = legacy.clone();
        json["selector"] = bad.into();
        assert!(
            serde_json::from_value::<BotConfig>(json).is_err(),
            "{bad:?} should be refused"
        );
        assert!(serde_json::from_value::<SelectorPolicy>(bad.into()).is_err());
    }
}

// ---- no contact, unknown contacts, remembered and ghost contacts ----------

#[test]
fn without_a_current_contact_a_raid_approaches_and_everything_else_holds() {
    for (label, contacts) in [
        ("empty", vec![]),
        (
            "remembered",
            vec![contact(7, IN_REGION, Visibility::Remembered, Some("weak"))],
        ),
        (
            "ghost",
            vec![contact(7, IN_REGION, Visibility::Ghost, Some("weak"))],
        ),
    ] {
        for kind in KINDS {
            let expected = if kind == MissionKind::Raid {
                FormationMode::Charge
            } else {
                FormationMode::Hold
            };
            assert_eq!(
                mode(kind, &[120.0, 120.0], contacts.clone()),
                expected,
                "{label} {kind:?}"
            );
        }
    }
}

#[test]
fn a_raid_without_a_contact_closes_on_its_objective() {
    let mut a = assignment(MissionKind::Raid, 2);
    a.anchor = Point2::new(400.0, 200.0);
    a.region = Region {
        center: a.anchor,
        radius: 350.0,
    };
    a.target = None;
    let out = tactical().update(&a, &view(0, &[120.0, 120.0], vec![], &FOES));
    assert_eq!(out.report.requested, FormationMode::Charge);
    assert_eq!(out.formation.intents.len(), 2);
    for intent in &out.formation.intents {
        assert!(intent.destination.x > 300.0, "{:?}", intent.destination);
        assert_eq!(
            intent.target, None,
            "nothing is seen, so nothing is targeted"
        );
    }
}

#[test]
fn remembered_and_ghost_contacts_are_never_live_targets_or_threats() {
    let weak_remembered = contact(7, IN_REGION, Visibility::Remembered, Some("weak"));
    let weak_ghost = contact(8, IN_REGION, Visibility::Ghost, Some("weak"));
    // The same contacts, if they were live, would make a hold squad kite and a
    // raid squad stand off: so staying put / charging proves they are ignored.
    let live = vec![radar(7, IN_REGION, Some("weak"))];
    assert_eq!(
        mode(MissionKind::Hold, &[120.0, 120.0], live.clone()),
        FormationMode::Kite
    );
    assert_eq!(
        mode(MissionKind::Raid, &[120.0, 120.0], live),
        FormationMode::Kite
    );
    for contacts in [
        vec![weak_remembered.clone()],
        vec![weak_ghost.clone()],
        vec![weak_remembered.clone(), weak_ghost.clone()],
    ] {
        assert_eq!(
            mode(MissionKind::Hold, &[120.0, 120.0], contacts.clone()),
            FormationMode::Hold
        );
        assert_eq!(
            mode(MissionKind::Raid, &[120.0, 120.0], contacts.clone()),
            FormationMode::Charge
        );
        // And they never become a target for the formation intents.
        let out = tactical().update(
            &assignment(MissionKind::Raid, 2),
            &view(0, &[120.0, 120.0], contacts, &FOES),
        );
        assert!(out.formation.intents.iter().all(|i| i.target.is_none()));
    }
    // Remembered or ghost contacts neither veto nor poison a live decision:
    // a remembered strong foe does not stop a hold squad kiting a live weak
    // one, and a remembered unidentified contact is not an unknown threat.
    let strong_remembered = contact(9, IN_REGION, Visibility::Remembered, Some("strong"));
    let unknown_remembered = contact(10, IN_REGION, Visibility::Remembered, None);
    let unknown_ghost = contact(11, IN_REGION, Visibility::Ghost, None);
    assert_eq!(
        mode(
            MissionKind::Hold,
            &[120.0, 120.0],
            vec![
                strong_remembered,
                unknown_remembered,
                unknown_ghost,
                radar(7, IN_REGION, Some("weak"))
            ]
        ),
        FormationMode::Kite
    );
}

#[test]
fn unknown_radar_identities_stay_unknown_and_block_aggression() {
    // Radar shows a blip with no identity; nothing about its range is known.
    let blip = radar(7, IN_REGION, None);
    // Identity named, but the catalog holds no profile for it: still unknown.
    let uncatalogued = radar(7, IN_REGION, Some("not-in-the-catalog"));
    for unknown in [blip, uncatalogued] {
        let c = vec![unknown];
        assert_eq!(
            mode(MissionKind::Hold, &[120.0, 120.0], c.clone()),
            FormationMode::Hold,
            "hold the region, do not leave it for an unknown"
        );
        // An unknown never earns the stand-off that an identified weak foe does.
        assert_eq!(
            mode(MissionKind::Raid, &[120.0, 120.0], c.clone()),
            FormationMode::Charge,
            "the raid still approaches"
        );
        assert_eq!(
            mode(MissionKind::Defend, &[120.0, 120.0], c.clone()),
            FormationMode::Hold
        );
        assert_eq!(
            mode(MissionKind::Delay, &[120.0, 120.0], c),
            FormationMode::Kite
        );
    }
    // Contrast: the identical geometry with an identified weak foe is exploited.
    let weak = vec![radar(7, IN_REGION, Some("weak"))];
    assert_eq!(
        mode(MissionKind::Hold, &[120.0, 120.0], weak.clone()),
        FormationMode::Kite
    );
    assert_eq!(
        mode(MissionKind::Raid, &[120.0, 120.0], weak.clone()),
        FormationMode::Kite
    );
    assert_eq!(
        mode(MissionKind::Defend, &[120.0, 120.0], weak),
        FormationMode::Kite
    );
}

// ---- range advantage, disadvantage, and mixed squads ------------------------

#[test]
fn range_advantage_needs_a_fifteen_percent_margin_for_every_member() {
    // Foe "mid" has range 100, so the margin is 115.
    let mid = || vec![radar(7, IN_REGION, Some("mid"))];
    for kind in [MissionKind::Hold, MissionKind::Raid] {
        assert_eq!(
            mode(kind, &[116.0, 116.0], mid()),
            FormationMode::Kite,
            "{kind:?}"
        );
    }
    assert_eq!(
        mode(MissionKind::Hold, &[114.0, 114.0], mid()),
        FormationMode::Hold,
        "114 is inside the margin, so there is no advantage to exploit"
    );
    assert_eq!(
        mode(MissionKind::Raid, &[114.0, 114.0], mid()),
        FormationMode::Charge
    );
}

#[test]
fn an_outranged_squad_closes_the_gap_inside_its_region_instead_of_waiting_to_be_shot() {
    // Foe "strong" has range 250; 120 * 1.15 = 138 < 250.
    let strong = || vec![radar(7, IN_REGION, Some("strong"))];
    assert_eq!(
        mode(MissionKind::Hold, &[120.0, 120.0], strong()),
        FormationMode::Charge
    );
    assert_eq!(
        mode(MissionKind::Raid, &[120.0, 120.0], strong()),
        FormationMode::Charge
    );
    // Roughly matched ranges (within the 15% band either way) just hold.
    let near_even = || vec![radar(7, IN_REGION, Some("mid"))];
    assert_eq!(
        mode(MissionKind::Hold, &[100.0, 100.0], near_even()),
        FormationMode::Hold
    );
    // The disadvantage is judged against the longest-ranged member: 250 vs a
    // best member of 230 -> 230 * 1.15 = 264.5 > 250 is not a disadvantage.
    assert_eq!(
        mode(MissionKind::Hold, &[230.0, 60.0], strong()),
        FormationMode::Hold
    );
}

#[test]
fn a_mixed_squad_is_judged_member_by_member_never_by_its_average() {
    let mid = || vec![radar(7, IN_REGION, Some("mid"))];
    // Mean 130 and best 200 both clear 115, but the 60-range member does not.
    for ranges in [[200.0, 60.0], [60.0, 200.0]] {
        assert_eq!(
            mode(MissionKind::Hold, &ranges, mid()),
            FormationMode::Hold,
            "{ranges:?}"
        );
        assert_eq!(
            mode(MissionKind::Raid, &ranges, mid()),
            FormationMode::Charge,
            "{ranges:?}"
        );
    }
    assert_eq!(
        mode(MissionKind::Hold, &[300.0, 100.0, 100.0], mid()),
        FormationMode::Hold,
        "mean 166 is not the weakest member"
    );
    // When every member clears the margin it kites.
    assert_eq!(
        mode(MissionKind::Hold, &[200.0, 200.0], mid()),
        FormationMode::Kite
    );
    assert_eq!(
        mode(MissionKind::Hold, &[200.0, 120.0, 130.0], mid()),
        FormationMode::Kite
    );
    // Against a long-range foe a mixed squad is only "outranged" when even its
    // best member is: 200 * 1.15 = 230 < 250 -> close in; 200 vs mid-250 isn't.
    assert_eq!(
        mode(
            MissionKind::Hold,
            &[200.0, 60.0],
            vec![radar(7, IN_REGION, Some("strong"))]
        ),
        FormationMode::Charge
    );
    let mut p = view(
        0,
        &[220.0, 60.0],
        vec![radar(7, IN_REGION, Some("strong"))],
        &FOES,
    );
    p.profiles.get_mut("strong").unwrap().range = 260.0;
    // 220 * 1.15 = 253 < 260 -> still outranged; a stronger best member is not.
    let out = tactical().update(&assignment(MissionKind::Hold, 2), &p);
    assert_eq!(out.report.requested, FormationMode::Charge);
    let mut q = p.clone();
    q.units[0].range = 240.0; // 276 > 260
    let out = tactical().update(&assignment(MissionKind::Hold, 2), &q);
    assert_eq!(out.report.requested, FormationMode::Hold);
}

#[test]
fn dead_inactive_and_absent_members_do_not_decide_the_range_class() {
    let mid = || vec![radar(7, IN_REGION, Some("mid"))];
    let a = assignment(MissionKind::Hold, 3);
    // Unit 3 is a short-range member that is inactive, then dead, then gone.
    let base = view(0, &[200.0, 200.0, 60.0], mid(), &FOES);
    assert_eq!(
        tactical().update(&a, &base).report.requested,
        FormationMode::Hold,
        "all three alive: the 60-range member blocks the stand-off"
    );
    let mut inactive = base.clone();
    inactive.units[2].active = false;
    assert_eq!(
        tactical().update(&a, &inactive).report.requested,
        FormationMode::Kite
    );
    let mut dead = base.clone();
    dead.units[2].health = 0.0;
    assert_eq!(
        tactical().update(&a, &dead).report.requested,
        FormationMode::Kite
    );
    let mut gone = base.clone();
    gone.units.remove(2);
    assert_eq!(
        tactical().update(&a, &gone).report.requested,
        FormationMode::Kite
    );
    // Nobody left to act: Hold, never a vacuous "outranges everyone" Kite
    // (the scripted rule's `all()` over zero members would say Kite here).
    let mut empty = base;
    empty.units.truncate(0);
    empty.units.push(OwnUnit {
        id: ASSET,
        definition: "fixture-asset".into(),
        position: ASSET_AT,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Factory,
        range: 0.0,
        speed: 0.0,
    });
    assert_eq!(
        tactical().update(&a, &empty).report.requested,
        FormationMode::Hold
    );
}

// ---- several contacts at once ------------------------------------------------

#[test]
fn multiple_contacts_are_judged_by_the_most_dangerous_not_the_first() {
    let weak = |id, at| radar(id, at, Some("weak"));
    let strong = |id, at| radar(id, at, Some("strong"));
    for kind in [MissionKind::Hold, MissionKind::Raid] {
        // Two weak foes: exploit the advantage.
        assert_eq!(
            mode(
                kind,
                &[120.0, 120.0],
                vec![weak(7, IN_REGION), weak(8, FAR_FROM_ASSET)]
            ),
            FormationMode::Kite,
            "{kind:?}"
        );
        // A relevant strong foe changes the answer whichever order the list
        // is in. Only RAID treats outside contacts as engagement targets.
        for contacts in [
            vec![weak(7, IN_REGION), strong(8, FAR_FROM_ASSET)],
            vec![strong(8, FAR_FROM_ASSET), weak(7, IN_REGION)],
            vec![weak(7, IN_REGION), strong(8, OUTSIDE)],
            vec![strong(8, OUTSIDE), weak(7, IN_REGION)],
        ] {
            let m = mode(kind, &[120.0, 120.0], contacts.clone());
            if kind == MissionKind::Hold && contacts.iter().any(|c| c.position == OUTSIDE) {
                assert_eq!(m, FormationMode::Kite);
                continue;
            }
            assert_ne!(m, FormationMode::Kite, "{kind:?} {contacts:?}");
            assert_eq!(
                m,
                FormationMode::Charge,
                "outranged by the strongest identified contact: {kind:?}"
            );
        }
    }
}

#[test]
fn any_unidentified_current_contact_among_several_is_an_unknown_threat() {
    let weak = |id, at| radar(id, at, Some("weak"));
    let blip = |id, at| radar(id, at, None);
    for contacts in [
        vec![weak(7, IN_REGION), blip(8, FAR_FROM_ASSET)],
        vec![blip(8, FAR_FROM_ASSET), weak(7, IN_REGION)],
        vec![weak(7, IN_REGION), blip(8, OUTSIDE)],
    ] {
        let outside = contacts.iter().any(|c| c.position == OUTSIDE);
        assert_eq!(
            mode(MissionKind::Hold, &[120.0, 120.0], contacts.clone()),
            if outside {
                FormationMode::Kite
            } else {
                FormationMode::Hold
            },
            "{contacts:?}"
        );
        assert_eq!(
            mode(MissionKind::Raid, &[120.0, 120.0], contacts),
            FormationMode::Charge
        );
    }
}

#[test]
fn the_decision_does_not_depend_on_contact_order() {
    let contacts = vec![
        radar(7, IN_REGION, Some("weak")),
        radar(8, FAR_FROM_ASSET, Some("mid")),
        radar(9, OUTSIDE, Some("weak")),
    ];
    for kind in KINDS {
        let forward = mode(kind, &[130.0, 130.0], contacts.clone());
        let mut reversed = contacts.clone();
        reversed.reverse();
        assert_eq!(forward, mode(kind, &[130.0, 130.0], reversed), "{kind:?}");
        let mut rotated = contacts.clone();
        rotated.rotate_left(1);
        assert_eq!(forward, mode(kind, &[130.0, 130.0], rotated), "{kind:?}");
    }
}

// ---- HOLD protects its region -------------------------------------------------

#[test]
fn a_hold_squad_does_not_chase_contacts_that_stay_outside_its_region() {
    let weak_out = vec![radar(7, OUTSIDE, Some("weak"))];
    assert_eq!(
        mode(MissionKind::Hold, &[120.0, 120.0], weak_out),
        FormationMode::Hold,
        "no gratuitous pursuit of a weak foe outside the region"
    );
    // The same foe once it is inside the region is engaged.
    assert_eq!(
        mode(
            MissionKind::Hold,
            &[120.0, 120.0],
            vec![radar(7, FAR_FROM_ASSET, Some("weak"))]
        ),
        FormationMode::Kite
    );
    // The edge is the region's own boundary (radius 150 around (200, 200)).
    let edge = |x: f32| vec![radar(7, Point2::new(x, 200.0), Some("weak"))];
    assert_eq!(
        mode(MissionKind::Hold, &[120.0], edge(349.0)),
        FormationMode::Kite
    );
    assert_eq!(
        mode(MissionKind::Hold, &[120.0], edge(352.0)),
        FormationMode::Hold
    );
    // An outranged hold squad also keeps its position until the foe is inside.
    assert_eq!(
        mode(
            MissionKind::Hold,
            &[120.0, 120.0],
            vec![radar(7, OUTSIDE, Some("strong"))]
        ),
        FormationMode::Hold
    );
}

#[test]
fn engagement_stays_inside_the_authorized_region() {
    let a = assignment(MissionKind::Hold, 2);
    let s = view(
        0,
        &[120.0, 120.0],
        vec![radar(7, FAR_FROM_ASSET, Some("weak"))],
        &FOES,
    );
    let out = tactical().update(&a, &s);
    assert_eq!(out.report.requested, FormationMode::Kite);
    assert_eq!(out.formation.intents.len(), 2);
    for intent in &out.formation.intents {
        assert!(
            a.region.contains(intent.destination),
            "{:?}",
            intent.destination
        );
        assert_eq!(intent.target, Some(Target::Entity { unit: UnitId(7) }));
    }
}

// ---- DEFEND protects its asset -----------------------------------------------

#[test]
fn local_hold_threat_is_not_reclassified_by_unrelated_distant_contacts() {
    for identity in [Some("strong"), None] {
        assert_eq!(
            mode(
                MissionKind::Hold,
                &[120.0, 120.0],
                vec![
                    radar(7, IN_REGION, Some("weak")),
                    radar(8, OUTSIDE, identity)
                ]
            ),
            FormationMode::Kite
        );
    }
}

#[test]
fn defend_reacts_to_identified_enemy_firing_reach_beyond_own_weapon_range() {
    // Strong foe can strike the asset from 180 away, outside our 120 reach.
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[120.0, 120.0],
            vec![radar(7, FAR_FROM_ASSET, Some("strong"))]
        ),
        FormationMode::Charge
    );
    // Unknown does not inherit that catalog range merely from its position.
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[120.0, 120.0],
            vec![radar(7, FAR_FROM_ASSET, None)]
        ),
        FormationMode::Hold
    );
}

#[test]
fn defend_holds_until_a_contact_is_within_reach_of_the_protected_asset() {
    let weak = |at| vec![radar(7, at, Some("weak"))];
    // Inside the region but 180 away from the asset (squad reach is 120):
    // the asset is not threatened, so the squad does not go hunting.
    assert_eq!(
        mode(MissionKind::Defend, &[120.0, 120.0], weak(FAR_FROM_ASSET)),
        FormationMode::Hold
    );
    assert_eq!(
        mode(MissionKind::Defend, &[120.0, 120.0], weak(OUTSIDE)),
        FormationMode::Hold
    );
    // Within the squad's reach of the asset (110 and 20 away): engage.
    for at in [IN_REGION, NEAR_ASSET] {
        assert_eq!(
            mode(MissionKind::Defend, &[120.0, 120.0], weak(at)),
            FormationMode::Kite,
            "{at:?}"
        );
    }
    // The reach is the squad's own longest member range: a short-range squad
    // does not engage something 110 from the asset...
    assert_eq!(
        mode(MissionKind::Defend, &[100.0, 100.0], weak(IN_REGION)),
        FormationMode::Hold
    );
    // ...and a long-range member extends it (and its advantage).
    assert_eq!(
        mode(MissionKind::Defend, &[300.0, 300.0], weak(FAR_FROM_ASSET)),
        FormationMode::Kite
    );
}

#[test]
fn defend_does_not_gamble_the_asset_on_an_unknown_or_unmatched_contact() {
    // Unknown threat next to the asset: hold the position.
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[120.0, 120.0],
            vec![radar(7, NEAR_ASSET, None)]
        ),
        FormationMode::Hold
    );
    // A weak foe near the asset is not reclassified by a strong contact too
    // far away to threaten it (350 away versus a 250 firing range).
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[120.0, 120.0],
            vec![
                radar(7, NEAR_ASSET, Some("weak")),
                radar(8, OUTSIDE, Some("strong"))
            ]
        ),
        FormationMode::Kite,
        "the remote contact is outside both its firing reach and defender reach"
    );
    // Remembered contacts next to the asset are not intruders.
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[120.0, 120.0],
            vec![contact(7, NEAR_ASSET, Visibility::Remembered, Some("weak"))]
        ),
        FormationMode::Hold
    );
    // An equal match holds the line rather than advancing.
    assert_eq!(
        mode(
            MissionKind::Defend,
            &[100.0, 100.0],
            vec![radar(7, NEAR_ASSET, Some("mid"))]
        ),
        FormationMode::Hold
    );
}

#[test]
fn defend_engagement_never_leaves_the_region() {
    let a = assignment(MissionKind::Defend, 2);
    let s = view(
        0,
        &[120.0, 120.0],
        vec![radar(7, NEAR_ASSET, Some("weak"))],
        &FOES,
    );
    let out = tactical().update(&a, &s);
    assert_eq!(out.report.requested, FormationMode::Kite);
    for intent in &out.formation.intents {
        assert!(
            a.region.contains(intent.destination),
            "{:?}",
            intent.destination
        );
    }
}

#[test]
fn without_a_visible_asset_defend_falls_back_to_the_region_rule() {
    let a = assignment(MissionKind::Defend, 2);
    let mut s = view(
        0,
        &[120.0, 120.0],
        vec![radar(7, FAR_FROM_ASSET, Some("weak"))],
        &FOES,
    );
    s.units.retain(|u| u.id != ASSET);
    // Contact is inside the region: engaged as a hold region would be.
    assert_eq!(
        tactical().update(&a, &s).report.requested,
        FormationMode::Kite
    );
    s.contacts[0].position = OUTSIDE;
    assert_eq!(
        tactical().update(&a, &s).report.requested,
        FormationMode::Hold
    );
    // A destroyed asset is treated the same as a missing one.
    let mut dead = view(
        0,
        &[120.0, 120.0],
        vec![radar(7, FAR_FROM_ASSET, Some("weak"))],
        &FOES,
    );
    dead.units.last_mut().unwrap().health = 0.0;
    assert_eq!(
        tactical().update(&a, &dead).report.requested,
        FormationMode::Kite
    );
}

// ---- DELAY keeps its authorized delaying behavior ---------------------------

#[test]
fn delay_keeps_kiting_whatever_the_range_picture_and_holds_when_nothing_is_seen() {
    for (label, contacts) in [
        ("unknown", vec![radar(7, IN_REGION, None)]),
        ("weak", vec![radar(7, IN_REGION, Some("weak"))]),
        ("strong", vec![radar(7, IN_REGION, Some("strong"))]),
        ("outside", vec![radar(7, OUTSIDE, Some("strong"))]),
        (
            "mixed",
            vec![radar(7, IN_REGION, Some("weak")), radar(8, OUTSIDE, None)],
        ),
    ] {
        for ranges in [[120.0, 120.0], [30.0, 30.0], [200.0, 60.0]] {
            assert_eq!(
                mode(MissionKind::Delay, &ranges, contacts.clone()),
                FormationMode::Kite,
                "{label} {ranges:?}"
            );
        }
    }
    assert_eq!(
        mode(MissionKind::Delay, &[120.0, 120.0], vec![]),
        FormationMode::Hold
    );
}

// ---- lifecycle still wins -----------------------------------------------------

#[test]
fn withdrawal_expiry_and_terminal_fallback_override_tactical_engagement() {
    let engage = vec![radar(7, NEAR_ASSET, Some("weak"))];
    // WITHDRAW: hold, and the executor still walks to the rally point.
    let mut withdraw = assignment(MissionKind::Withdraw, 2);
    withdraw.target = None;
    let out = tactical().update(&withdraw, &view(0, &[120.0, 120.0], engage.clone(), &FOES));
    assert_eq!(out.report.requested, FormationMode::Hold);
    assert!(
        out.formation
            .intents
            .iter()
            .all(|i| i.destination.x == 100.0)
    );

    // Expired authority holds for every mission kind, even with a prey in sight.
    for kind in KINDS {
        let mut expired = assignment(kind, 2);
        expired.expires = Tick(30);
        let out = tactical().update(&expired, &view(30, &[120.0, 120.0], engage.clone(), &FOES));
        assert_eq!(out.report.requested, FormationMode::Hold, "{kind:?}");
        let live = tactical().update(&expired, &view(29, &[120.0, 120.0], engage.clone(), &FOES));
        assert_ne!(
            live.report.requested,
            FormationMode::Hold,
            "{kind:?} is still authorized one tick earlier"
        );
    }

    // Terminal fallback closes any persistent tactical mode.
    let a = assignment(MissionKind::Raid, 2);
    let mut c = tactical();
    let open = c.update(&a, &view(0, &[120.0, 120.0], engage.clone(), &FOES));
    assert_eq!(open.report.requested, FormationMode::Kite);
    let closed = c.fallback(&a, &view(3, &[120.0, 120.0], engage, &FOES));
    assert_eq!(closed.report.requested, FormationMode::Hold);
    assert_eq!(closed.report.accepted, FormationMode::Hold);
}

// ---- cadence, dwell, slots ----------------------------------------------------

#[test]
fn tactical_requests_obey_the_selection_clock_dwell_and_slots() {
    let a = assignment(MissionKind::Hold, 2);
    let engage = |tick| {
        view(
            tick,
            &[120.0, 120.0],
            vec![radar(7, IN_REGION, Some("weak"))],
            &FOES,
        )
    };
    let quiet = |tick| view(tick, &[120.0, 120.0], vec![], &FOES);
    let mut c = tactical();

    let r = c.update(&a, &engage(0)).report;
    assert_eq!(
        (r.requested, r.accepted),
        (FormationMode::Kite, FormationMode::Kite)
    );
    let slots = c.executor.state.as_ref().unwrap().slots.clone();
    let started = c.executor.state.as_ref().unwrap().mode_started;
    assert_eq!(c.selections, 1);

    // The foe disappears between selections: the retained request holds and
    // nothing is re-selected.
    let mid = c.update(&a, &quiet(3)).report;
    assert_eq!(mid.requested, FormationMode::Kite);
    assert_eq!(c.selections, 1, "selection runs on its own clock");

    // At the next selection the request changes but dwell blocks the switch.
    let blocked = c.update(&a, &quiet(15)).report;
    assert_eq!(blocked.requested, FormationMode::Hold);
    assert_eq!(
        blocked.accepted,
        FormationMode::Kite,
        "dwell blocks the switch"
    );
    assert_eq!(blocked.executing, FormationMode::Kite);
    assert_eq!(c.selections, 2);
    assert_eq!(c.executor.state.as_ref().unwrap().mode_started, started);

    let released = c.update(&a, &quiet(30)).report;
    assert_eq!(
        (released.requested, released.accepted),
        (FormationMode::Hold, FormationMode::Hold)
    );
    assert_eq!(c.selections, 3);
    assert_eq!(c.executions, 4, "execution ran on every update");
    assert_eq!(
        c.executor.state.as_ref().unwrap().slots,
        slots,
        "slots are stable across selections and mode changes"
    );
}

#[test]
fn a_late_contact_waits_out_the_dwell_of_the_mode_already_running() {
    let a = assignment(MissionKind::Hold, 2);
    let mut c = tactical();
    c.update(&a, &view(0, &[120.0, 120.0], vec![], &FOES));
    let at15 = view(
        15,
        &[120.0, 120.0],
        vec![radar(7, IN_REGION, Some("weak"))],
        &FOES,
    );
    let r = c.update(&a, &at15).report;
    assert_eq!(r.requested, FormationMode::Kite);
    assert_eq!(
        r.accepted,
        FormationMode::Hold,
        "the opening hold is still dwelling"
    );
    let at30 = view(
        30,
        &[120.0, 120.0],
        vec![radar(7, IN_REGION, Some("weak"))],
        &FOES,
    );
    let r = c.update(&a, &at30).report;
    assert_eq!(
        (r.requested, r.accepted),
        (FormationMode::Kite, FormationMode::Kite)
    );
}

#[test]
fn a_new_assignment_selects_at_once_under_tactical() {
    let mut c = tactical();
    let s = |tick| {
        view(
            tick,
            &[120.0, 120.0],
            vec![radar(7, IN_REGION, Some("weak"))],
            &FOES,
        )
    };
    c.update(&assignment(MissionKind::Hold, 2), &s(0));
    assert_eq!(c.selections, 1);
    let mut moved = assignment(MissionKind::Hold, 2);
    moved.anchor = Point2::new(220.0, 200.0);
    let r = c.update(&moved, &s(2)).report;
    assert_eq!(c.selections, 2);
    assert_eq!(r.requested, FormationMode::Kite);
}

// ---- the default heuristic is untouched ---------------------------------------

/// The pre-ACH-404 default rule, copied here so any drift in the heuristic
/// shows up as a failure rather than as a silently moved baseline.
fn reference_heuristic(a: &SquadAssignment, s: &ActorSnapshot) -> FormationMode {
    let units: Vec<_> = a.units.iter().filter_map(|id| s.own(*id)).collect();
    if a.kind == MissionKind::Withdraw || s.tick >= a.expires {
        FormationMode::Hold
    } else if a.kind == MissionKind::Raid {
        FormationMode::Charge
    } else if a.kind == MissionKind::Defend || s.current_contacts().next().is_none() {
        FormationMode::Hold
    } else if a.kind == MissionKind::Delay {
        FormationMode::Kite
    } else if let Some(enemy) = s
        .current_contacts()
        .next()
        .and_then(|c| s.profile_for_contact(c))
    {
        if units.iter().all(|u| u.range > enemy.range * 1.15) {
            FormationMode::Kite
        } else {
            FormationMode::Hold
        }
    } else {
        FormationMode::Hold
    }
}
fn scenarios() -> Vec<(String, Vec<f32>, Vec<Contact>)> {
    let mut out = vec![];
    let ranges: [&[f32]; 3] = [&[120.0, 120.0], &[200.0, 60.0], &[300.0]];
    let contact_sets: Vec<(&str, Vec<Contact>)> = vec![
        ("none", vec![]),
        ("blip", vec![radar(7, IN_REGION, None)]),
        ("weak", vec![radar(7, IN_REGION, Some("weak"))]),
        ("mid", vec![radar(7, IN_REGION, Some("mid"))]),
        ("strong", vec![radar(7, IN_REGION, Some("strong"))]),
        ("weak-outside", vec![radar(7, OUTSIDE, Some("weak"))]),
        (
            "remembered",
            vec![contact(7, IN_REGION, Visibility::Remembered, Some("weak"))],
        ),
        (
            "two",
            vec![
                radar(7, IN_REGION, Some("weak")),
                radar(8, IN_REGION, Some("strong")),
            ],
        ),
        (
            "two-reversed",
            vec![
                radar(8, IN_REGION, Some("strong")),
                radar(7, IN_REGION, Some("weak")),
            ],
        ),
    ];
    for r in ranges {
        for (name, contacts) in &contact_sets {
            out.push((format!("{r:?}/{name}"), r.to_vec(), contacts.clone()));
        }
    }
    out
}

#[test]
fn the_default_heuristic_still_matches_the_pre_tactical_rule_exactly() {
    for (label, ranges, contacts) in scenarios() {
        for kind in KINDS.into_iter().chain([MissionKind::Withdraw]) {
            for tick in [0, 299, 300] {
                let a = assignment(kind, ranges.len());
                let s = view(tick, &ranges, contacts.clone(), &FOES);
                let expected = reference_heuristic(&a, &s);
                let by_default = SquadController::default().update(&a, &s).report.requested;
                let mut named = SquadController::default();
                named.selector = SelectorPolicy::Heuristic;
                let by_name = named.update(&a, &s).report.requested;
                assert_eq!(by_default, expected, "{label} {kind:?} t{tick}");
                assert_eq!(by_name, expected, "{label} {kind:?} t{tick}");
            }
        }
    }
}

#[test]
fn tactical_differs_from_the_heuristic_where_the_mission_calls_for_it() {
    // RAID with a clear range advantage: the heuristic always charges.
    let weak = vec![radar(7, IN_REGION, Some("weak"))];
    let h = first(
        SelectorPolicy::Heuristic,
        MissionKind::Raid,
        &[120.0, 120.0],
        weak.clone(),
    );
    let t = first(
        SelectorPolicy::Tactical,
        MissionKind::Raid,
        &[120.0, 120.0],
        weak.clone(),
    );
    assert_eq!(
        (h.requested, t.requested),
        (FormationMode::Charge, FormationMode::Kite)
    );
    // DEFEND with an intruder at the asset: the heuristic only holds.
    let near = vec![radar(7, NEAR_ASSET, Some("weak"))];
    let h = first(
        SelectorPolicy::Heuristic,
        MissionKind::Defend,
        &[120.0, 120.0],
        near.clone(),
    );
    let t = first(
        SelectorPolicy::Tactical,
        MissionKind::Defend,
        &[120.0, 120.0],
        near,
    );
    assert_eq!(
        (h.requested, t.requested),
        (FormationMode::Hold, FormationMode::Kite)
    );
    // HOLD with a weak foe outside the region: the heuristic chases it.
    let out = vec![radar(7, OUTSIDE, Some("weak"))];
    let h = first(
        SelectorPolicy::Heuristic,
        MissionKind::Hold,
        &[120.0, 120.0],
        out.clone(),
    );
    let t = first(
        SelectorPolicy::Tactical,
        MissionKind::Hold,
        &[120.0, 120.0],
        out,
    );
    assert_eq!(
        (h.requested, t.requested),
        (FormationMode::Kite, FormationMode::Hold)
    );
    // HOLD with the first-listed contact weak and a stronger one second: the
    // heuristic reads only the first contact.
    let two = vec![
        radar(7, IN_REGION, Some("weak")),
        radar(8, IN_REGION, Some("strong")),
    ];
    let h = first(
        SelectorPolicy::Heuristic,
        MissionKind::Hold,
        &[120.0, 120.0],
        two.clone(),
    );
    let t = first(
        SelectorPolicy::Tactical,
        MissionKind::Hold,
        &[120.0, 120.0],
        two,
    );
    assert_eq!(
        (h.requested, t.requested),
        (FormationMode::Kite, FormationMode::Charge)
    );
}

#[test]
fn tactical_never_leaves_the_five_formation_modes_and_always_reports_what_it_ran() {
    for (label, ranges, contacts) in scenarios() {
        for kind in KINDS.into_iter().chain([MissionKind::Withdraw]) {
            let a = assignment(kind, ranges.len());
            let s = view(0, &ranges, contacts.clone(), &FOES);
            let r = tactical().update(&a, &s).report;
            assert_eq!(r.requested, r.accepted, "{label} {kind:?}");
            assert_eq!(r.executing, r.accepted, "{label} {kind:?}");
        }
    }
}

// ---- through the runtime, and isolation -------------------------------------

fn bot_snapshot(tick: u64, at: Point2, identity: Option<&str>) -> ActorSnapshot {
    let mut s = view(tick, &[120.0, 120.0], vec![radar(7, at, identity)], &FOES);
    s.units.retain(|u| u.id != ASSET);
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
fn the_runtime_reaches_the_tactical_rule_and_leaves_withdrawal_alone() {
    let step = |policy, mission, at, id| {
        bot(policy, mission)
            .step(&bot_snapshot(0, at, id), &AdapterFeedback::default())
            .unwrap()
            .decision
            .squads[0]
            .requested
    };
    // Default config region is centered at (250, 200) with radius 230.
    let inside = Point2::new(260.0, 200.0);
    let outside = Point2::new(700.0, 200.0);
    assert_eq!(
        step(
            SelectorPolicy::Tactical,
            MissionKind::Hold,
            inside,
            Some("weak")
        ),
        FormationMode::Kite
    );
    assert_eq!(
        step(
            SelectorPolicy::Tactical,
            MissionKind::Hold,
            outside,
            Some("weak")
        ),
        FormationMode::Hold
    );
    assert_eq!(
        step(
            SelectorPolicy::Heuristic,
            MissionKind::Hold,
            outside,
            Some("weak")
        ),
        FormationMode::Kite
    );
    assert_eq!(
        step(SelectorPolicy::Tactical, MissionKind::Hold, inside, None),
        FormationMode::Hold
    );
    assert_eq!(
        step(
            SelectorPolicy::Tactical,
            MissionKind::Withdraw,
            inside,
            Some("weak")
        ),
        FormationMode::Hold,
        "tactical must not turn a withdrawal into a fight"
    );
}

#[test]
fn interleaved_bots_with_different_policies_stay_isolated() {
    let cases = [
        (
            SelectorPolicy::Tactical,
            Point2::new(260.0, 200.0),
            Some("weak"),
        ),
        (
            SelectorPolicy::Tactical,
            Point2::new(700.0, 200.0),
            Some("weak"),
        ),
        (
            SelectorPolicy::Heuristic,
            Point2::new(700.0, 200.0),
            Some("weak"),
        ),
        (SelectorPolicy::Tactical, Point2::new(260.0, 200.0), None),
    ];
    let run_alone = |i: usize| {
        let (policy, at, id) = cases[i];
        let mut b = bot(policy, MissionKind::Hold);
        (0..60)
            .map(|t| {
                b.step(&bot_snapshot(t, at, id), &AdapterFeedback::default())
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    let alone: Vec<_> = (0..cases.len()).map(run_alone).collect();
    let mut bots: Vec<_> = cases
        .iter()
        .map(|(p, _, _)| bot(*p, MissionKind::Hold))
        .collect();
    for t in 0..60u64 {
        let order: Vec<usize> = if t % 2 == 0 {
            (0..bots.len()).collect()
        } else {
            (0..bots.len()).rev().collect()
        };
        for i in order {
            let (_, at, id) = cases[i];
            let out = bots[i]
                .step(&bot_snapshot(t, at, id), &AdapterFeedback::default())
                .unwrap();
            assert_eq!(out, alone[i][t as usize], "bot {i} tick {t}");
        }
    }
    let first: Vec<_> = alone
        .iter()
        .map(|run| run[0].decision.squads[0].requested)
        .collect();
    assert_eq!(
        first,
        vec![
            FormationMode::Kite,
            FormationMode::Hold,
            FormationMode::Kite,
            FormationMode::Hold
        ]
    );
}
