//! ACH-807: observed legacy asset defense. `assignment_observed` anchors an
//! active Defend/ProtectUntil squad on the exact live own protected asset and
//! reacts to identified, current combat contacts that threaten it, without
//! leaving the mission region, the map, or a bounded leash around the asset.
//! Every other mission keeps the historical `assignment` bytes.
use ach_core::brains::platoon::PlatoonController;
use ach_core::*;
use std::collections::BTreeMap;

const ASSET: u64 = 90;
const OTHER_FACTORY: u64 = 91;
const MAP: Point2 = Point2::new(4096.0, 2048.0);
const ASSET_AT: Point2 = Point2::new(2560.0, 768.0);
const LEASH: f32 = PlatoonController::ASSET_LEASH;

fn region() -> Region {
    Region {
        center: Point2::new(1536.0, 768.0),
        radius: 1200.0,
    }
}

fn defend(region: Region, asset: u64) -> MissionOrder {
    let mut o = MissionOrder::new(
        MissionId(7),
        3,
        MissionKind::Defend,
        Tick(0),
        Tick(3000),
        region,
    );
    o.target = Some(UnitId(asset));
    o.success = SuccessCondition::ProtectUntil {
        target: UnitId(asset),
        tick: o.deadline,
    };
    o.deviations.push(PermittedDeviation::EmergencyRetreat);
    assert_eq!(o.validate(Tick(100)), Ok(()));
    o
}

fn own(id: u64, role: UnitRole, position: Point2, range: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "fixture".into(),
        position,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role,
        range,
        speed: 50.0,
    }
}

fn profile(role: UnitRole, range: f32) -> UnitProfile {
    UnitProfile {
        name: "fixture".into(),
        health: 100.0,
        cost: ResourceAmount::new(10.0, 10.0),
        build_time: 1.0,
        build_power: 0.0,
        speed: 50.0,
        range,
        damage: 10.0,
        role,
        build_options: vec![],
        combat: Default::default(),
    }
}

/// Own squad {1: range 300, 2: range 200} near the region center, the factory
/// at `ASSET_AT`, and a profile catalog for identified enemies.
fn view() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(100), MAP);
    s.units
        .push(own(1, UnitRole::Combat, Point2::new(1500.0, 760.0), 300.0));
    s.units
        .push(own(2, UnitRole::Combat, Point2::new(1540.0, 780.0), 200.0));
    s.units.push(own(ASSET, UnitRole::Factory, ASSET_AT, 0.0));
    s.profiles = BTreeMap::from([
        ("short".to_string(), profile(UnitRole::Combat, 180.0)),
        ("long".to_string(), profile(UnitRole::Combat, 560.0)),
        ("huge".to_string(), profile(UnitRole::Combat, 3000.0)),
        ("worker".to_string(), profile(UnitRole::Builder, 560.0)),
    ]);
    s
}

fn contact(
    id: u64,
    identity: Option<&str>,
    position: Point2,
    visibility: Visibility,
    age: f32,
) -> Contact {
    Contact {
        id: UnitId(id),
        position,
        identity: identity.map(str::to_string),
        health_fraction: None,
        visibility,
        age_seconds: age,
        position_error: 0.0,
    }
}

fn enemy(id: u64, identity: &str, position: Point2) -> Contact {
    contact(id, Some(identity), position, Visibility::LineOfSight, 0.0)
}

fn east_of_asset(d: f32) -> Point2 {
    Point2::new(ASSET_AT.x + d, ASSET_AT.z)
}

fn units() -> Vec<UnitId> {
    vec![UnitId(1), UnitId(2)]
}

fn observed(o: &MissionOrder, squad: u64, s: &ActorSnapshot) -> SquadAssignment {
    PlatoonController::default().assignment_observed(o, SquadId(squad), units(), s)
}

fn legacy(o: &MissionOrder, squad: u64) -> SquadAssignment {
    PlatoonController::default().assignment(o, SquadId(squad), units())
}

fn inside_map(p: Point2) -> bool {
    p.finite() && p.x >= 0.0 && p.z >= 0.0 && p.x <= MAP.x && p.z <= MAP.z
}

#[test]
fn historical_assignment_is_unchanged() {
    let a = legacy(&defend(region(), ASSET), 3);
    assert_eq!(a.anchor, Point2::new(1536.0, 768.0 + 80.0));
    assert_eq!(a.target, Some(UnitId(ASSET)));
    assert_eq!(a.region, region());
    assert_eq!(a.units, units());
    assert!(a.may_retreat);
    assert_eq!(
        (a.revision, a.preset_revision, a.deadline, a.expires),
        (3, 1, Tick(3000), Tick(3000))
    );
}

#[test]
fn asset_far_from_region_center_stays_the_anchor() {
    let o = defend(region(), ASSET);
    let s = view();
    assert!(region().center.distance(ASSET_AT) > 1000.0);
    let a = observed(&o, 1, &s);
    assert_eq!(a.anchor, ASSET_AT);
    // Everything but the anchor is the historical contract.
    let mut expected = legacy(&o, 1);
    expected.anchor = ASSET_AT;
    assert_eq!(a, expected);
}

#[test]
fn squad_spacing_is_bounded_around_the_asset() {
    let o = defend(region(), ASSET);
    let s = view();
    let max = PlatoonController::MAX_SPACING_STEPS as f32 * PlatoonController::SQUAD_SPACING;
    let first = observed(&o, 1, &s).anchor;
    let second = observed(&o, 2, &s).anchor;
    assert_eq!(
        second,
        Point2::new(first.x, first.z + PlatoonController::SQUAD_SPACING)
    );
    for squad in 1..=40 {
        let anchor = observed(&o, squad, &s).anchor;
        assert!(
            anchor.distance(ASSET_AT) <= max + 0.01,
            "squad {squad}: {anchor:?}"
        );
        assert!(region().contains(anchor) && inside_map(anchor));
    }
    // Spacing wraps instead of walking away from the asset without bound.
    assert_eq!(
        observed(&o, 1 + PlatoonController::MAX_SPACING_STEPS + 1, &s).anchor,
        first
    );
}

#[test]
fn immediate_attacker_on_the_asset_can_be_engaged() {
    let o = defend(region(), ASSET);
    let mut s = view();
    let attacker = east_of_asset(100.0);
    s.contacts.push(enemy(500, "short", attacker));
    let a = observed(&o, 1, &s);
    // Holding on the asset already puts the attacker in every member's reach
    // (shortest member range 200), so no excursion is needed.
    assert_eq!(a.anchor, ASSET_AT);
    assert!(a.anchor.distance(attacker) <= 200.0);
}

#[test]
fn attacker_shelling_the_asset_from_range_gets_a_bounded_forward_firing_position() {
    let o = defend(region(), ASSET);
    let mut s = view();
    let attacker = east_of_asset(-400.0);
    s.contacts.push(enemy(500, "long", attacker));
    let a = observed(&o, 1, &s);
    let to_asset = a.anchor.distance(ASSET_AT);
    assert!(
        to_asset > 0.0,
        "should step toward the threat: {:?}",
        a.anchor
    );
    assert!(to_asset <= LEASH + 0.01, "leash exceeded: {to_asset}");
    // On the asset-to-attacker side, and the shortest member (range 200) can
    // now fire at the attacker.
    assert!(a.anchor.x < ASSET_AT.x && (a.anchor.z - ASSET_AT.z).abs() < 0.01);
    assert!(a.anchor.distance(attacker) <= 200.0, "{:?}", a.anchor);
    assert!(region().contains(a.anchor) && inside_map(a.anchor));
    let mut expected = legacy(&o, 1);
    expected.anchor = a.anchor;
    assert_eq!(a, expected);
}

#[test]
fn threat_selection_ignores_contact_order_and_picks_the_nearest_to_the_asset() {
    let o = defend(region(), ASSET);
    let near = enemy(500, "long", east_of_asset(300.0));
    let far = enemy(501, "long", Point2::new(ASSET_AT.x, ASSET_AT.z + 500.0));
    let mut s = view();
    s.contacts = vec![far.clone(), near.clone()];
    let first = observed(&o, 1, &s);
    s.contacts = vec![near, far];
    assert_eq!(observed(&o, 1, &s), first);
    assert!(first.anchor.x > ASSET_AT.x, "{:?}", first.anchor);
}

#[test]
fn remote_contact_cannot_drag_the_defense_away() {
    let o = defend(region(), ASSET);
    // Identified and current, but nowhere near the asset: it is the region
    // center, 1,024 from the factory, and cannot reach the factory.
    let mut s = view();
    s.contacts.push(enemy(500, "short", region().center));
    s.contacts.push(enemy(
        501,
        "long",
        Point2::new(ASSET_AT.x - 1000.0, ASSET_AT.z + 500.0),
    ));
    assert_eq!(observed(&o, 1, &s).anchor, ASSET_AT);
    // Even a threat that can reach the asset from far away only moves the
    // squad as far as the leash.
    let mut s = view();
    s.contacts.push(enemy(
        502,
        "huge",
        Point2::new(ASSET_AT.x - 1400.0, ASSET_AT.z),
    ));
    let a = observed(&o, 1, &s);
    assert!(a.anchor.distance(ASSET_AT) <= LEASH + 0.01);
    assert!(
        a.anchor.x < ASSET_AT.x,
        "stands on the threatened side: {:?}",
        a.anchor
    );
}

#[test]
fn missing_dead_or_incorrect_asset_does_not_protect_another_unit() {
    let o = defend(region(), ASSET);
    let expected = legacy(&o, 1);

    // Asset absent while another own factory is alive elsewhere.
    let mut s = view();
    s.units.retain(|u| u.id != UnitId(ASSET));
    s.units.push(own(
        OTHER_FACTORY,
        UnitRole::Factory,
        Point2::new(900.0, 300.0),
        0.0,
    ));
    s.contacts.push(enemy(500, "long", east_of_asset(400.0)));
    assert_eq!(observed(&o, 1, &s), expected);

    // Asset dead, then inactive.
    for kill in [
        (|u: &mut OwnUnit| u.health = 0.0) as fn(&mut OwnUnit),
        |u: &mut OwnUnit| u.active = false,
    ] {
        let mut s = view();
        kill(s.units.iter_mut().find(|u| u.id == UnitId(ASSET)).unwrap());
        s.contacts.push(enemy(500, "long", east_of_asset(400.0)));
        assert_eq!(observed(&o, 1, &s), expected);
    }

    // The asset id belongs to an enemy contact, not an own unit.
    let mut s = view();
    s.units.retain(|u| u.id != UnitId(ASSET));
    s.contacts.push(enemy(ASSET, "short", east_of_asset(0.0)));
    assert_eq!(observed(&o, 1, &s), expected);

    // Order names one asset in `target` and another in `ProtectUntil`: an
    // invalid pair never protects either, and does not advertise a target.
    let mut o2 = defend(region(), ASSET);
    o2.target = Some(UnitId(OTHER_FACTORY));
    let mut s = view();
    s.units.push(own(
        OTHER_FACTORY,
        UnitRole::Factory,
        Point2::new(900.0, 300.0),
        0.0,
    ));
    let a = observed(&o2, 1, &s);
    let mut expected2 = legacy(&o2, 1);
    expected2.target = None;
    assert_eq!(a, expected2);
}

#[test]
fn stale_unknown_and_non_combat_contacts_do_not_move_the_defense() {
    let o = defend(region(), ASSET);
    let at = east_of_asset(400.0);
    let cases = [
        contact(500, Some("long"), at, Visibility::Remembered, 0.0),
        contact(501, Some("long"), at, Visibility::Ghost, 0.0),
        contact(502, Some("long"), at, Visibility::Radar, 30.0),
        contact(503, None, at, Visibility::LineOfSight, 0.0),
        contact(504, None, at, Visibility::Radar, 0.0),
        contact(
            505,
            Some("not_in_catalog"),
            at,
            Visibility::LineOfSight,
            0.0,
        ),
        contact(506, Some("worker"), at, Visibility::LineOfSight, 0.0),
        // An own unit's id is never a target, even in an inconsistent view.
        contact(ASSET, Some("long"), at, Visibility::LineOfSight, 0.0),
        contact(1, Some("long"), at, Visibility::LineOfSight, 0.0),
    ];
    for c in &cases {
        let mut s = view();
        s.contacts.push(c.clone());
        assert_eq!(observed(&o, 1, &s).anchor, ASSET_AT, "{c:?}");
    }
    // A stale or unknown contact does not hide a real, current threat.
    let mut s = view();
    s.contacts.push(cases[0].clone());
    s.contacts.push(cases[3].clone());
    s.contacts.push(enemy(507, "long", at));
    assert!(observed(&o, 1, &s).anchor.x > ASSET_AT.x);
}

#[test]
fn region_and_map_bounds_stay_binding() {
    // Asset on the region rim: an eastern threat cannot pull the anchor out.
    let rim = Region {
        center: Point2::new(1536.0, 768.0),
        radius: 1164.0,
    };
    let o = defend(rim, ASSET);
    let mut s = view();
    s.contacts.push(enemy(500, "long", east_of_asset(450.0)));
    let a = observed(&o, 1, &s);
    assert!(
        rim.contains(a.anchor) && inside_map(a.anchor),
        "{:?}",
        a.anchor
    );
    assert_eq!(a.region, rim);

    // Asset outside the authorized region: the anchor is the nearest legal
    // point, not the asset.
    let small = Region {
        center: Point2::new(1536.0, 768.0),
        radius: 600.0,
    };
    let o = defend(small, ASSET);
    let a = observed(&o, 1, &view());
    assert!(small.contains(a.anchor));
    assert!(a.anchor.distance(small.center) > 599.0);

    // Asset in the map corner, attacker and spacing beyond the map edge.
    let corner = Point2::new(4080.0, 2040.0);
    let corner_region = Region {
        center: Point2::new(3800.0, 1900.0),
        radius: 500.0,
    };
    let o = defend(corner_region, ASSET);
    let mut s = view();
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(ASSET))
        .unwrap()
        .position = corner;
    s.contacts
        .push(enemy(500, "long", Point2::new(4300.0, 2300.0)));
    for squad in [1, 4, 5, 9] {
        let a = observed(&o, squad, &s);
        assert!(
            corner_region.contains(a.anchor) && inside_map(a.anchor),
            "squad {squad}: {:?}",
            a.anchor
        );
    }
}

#[test]
fn unrelated_and_inactive_missions_keep_the_historical_assignment() {
    let mut s = view();
    s.contacts.push(enemy(500, "long", east_of_asset(400.0)));
    for kind in [
        MissionKind::Hold,
        MissionKind::Raid,
        MissionKind::Withdraw,
        MissionKind::Delay,
    ] {
        let mut o = MissionOrder::new(MissionId(8), 1, kind, Tick(0), Tick(3000), region());
        o.target = Some(UnitId(ASSET));
        for squad in [1, 2, 7] {
            assert_eq!(
                observed(&o, squad, &s),
                legacy(&o, squad),
                "{kind:?} squad {squad}"
            );
        }
    }
    // A Defend that is not a live ProtectUntil window is not asset defense.
    let mut no_protect = defend(region(), ASSET);
    no_protect.success = SuccessCondition::OccupyUntil {
        region: region(),
        tick: Tick(3000),
    };
    assert_eq!(observed(&no_protect, 1, &s), legacy(&no_protect, 1));
    let o = defend(region(), ASSET);
    for tick in [3000, 3500] {
        let mut late = s.clone();
        late.tick = Tick(tick);
        assert_eq!(observed(&o, 1, &late), legacy(&o, 1), "tick {tick}");
    }
    let mut later = defend(region(), ASSET);
    later.issued = Tick(500);
    let mut early = s.clone();
    early.tick = Tick(100);
    assert_eq!(observed(&later, 1, &early), legacy(&later, 1));
    // Control: the same snapshot inside the window does change the anchor.
    assert_ne!(observed(&o, 1, &s).anchor, legacy(&o, 1).anchor);
}

#[test]
fn observed_assignment_is_deterministic_and_leaves_inputs_untouched() {
    let o = defend(region(), ASSET);
    let mut s = view();
    s.contacts.push(enemy(500, "long", east_of_asset(400.0)));
    let before = s.clone();
    let controller = PlatoonController::default();
    let a = controller.assignment_observed(&o, SquadId(2), units(), &s);
    assert_eq!(
        a,
        controller.assignment_observed(&o, SquadId(2), units(), &s)
    );
    assert_eq!(s, before);
}
