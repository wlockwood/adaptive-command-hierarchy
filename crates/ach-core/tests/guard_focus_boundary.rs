//! ACH-1164: a Hold guard that occupies a narrow site inside a broad mission
//! authority region must not take tactical focus, anchors or movement from a
//! legally observed enemy that is far from that site. The pressure case was a
//! construction-security Hold (OccupyUntil radius 320 at the map center, order
//! region radius 5792) that was given a Screen/Engaged/Charge plan anchored at a
//! far enemy base. Local engagement, Raid pursuit and the protected-asset leash
//! must stay as they were. Driven only through the public planner and formation
//! executor, so the plan, combat target and navigation destination are all
//! observed.
use ach_core::brains::platoon_plan::*;
use ach_core::*;
use std::collections::BTreeMap;

const SITE: Point2 = Point2 {
    x: 2048.0,
    z: 2048.0,
};
const OCCUPY_RADIUS: f32 = 320.0;
const MAP: Point2 = Point2 {
    x: 4096.0,
    z: 4096.0,
};
const FAR_ENEMY: Point2 = Point2 { x: 861.0, z: 951.0 };
const LONG_RANGE: f32 = 200.0;
const SHORT_RANGE: f32 = 60.0;

fn broad() -> Region {
    Region {
        center: SITE,
        radius: 5792.0,
    }
}
fn order(kind: MissionKind) -> MissionOrder {
    let mut o = MissionOrder::new(MissionId(4), 1, kind, Tick(0), Tick(8000), broad());
    o.rally = SITE;
    o.success = SuccessCondition::OccupyUntil {
        region: Region {
            center: SITE,
            radius: OCCUPY_RADIUS,
        },
        tick: Tick(8000),
    };
    o
}
fn hold() -> MissionOrder {
    order(MissionKind::Hold)
}
fn unit(id: u64, at: Point2, range: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "guard".into(),
        position: at,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range,
        speed: 50.0,
    }
}
fn profile(range: f32) -> UnitProfile {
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
fn seen(id: u64, at: Point2, identity: &str) -> Contact {
    Contact {
        id: UnitId(id),
        position: at,
        identity: Some(identity.into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 10.0,
    }
}
/// A mixed-range squad (units 1 and 2) in transit short of the site.
fn world(tick: u64, contacts: Vec<Contact>) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(1, Tick(tick), MAP);
    s.units
        .push(unit(1, Point2::new(1640.0, 1820.0), SHORT_RANGE));
    s.units
        .push(unit(2, Point2::new(1650.0, 1830.0), LONG_RANGE));
    s.contacts = contacts;
    s.profiles.insert("foe".into(), profile(120.0));
    s.profiles.insert("siege".into(), profile(600.0));
    s
}
fn members() -> BTreeMap<SquadId, Vec<UnitId>> {
    BTreeMap::from([(SquadId(1), vec![UnitId(1), UnitId(2)])])
}
fn short_only() -> BTreeMap<SquadId, Vec<UnitId>> {
    BTreeMap::from([(SquadId(1), vec![UnitId(1)])])
}
fn at_distance(from_site: f32) -> Point2 {
    Point2::new(SITE.x + from_site, SITE.z)
}
/// Planner reach is the squad's longest weapon; the asset leash floor is 90.
fn scope_radius(longest: f32) -> f32 {
    OCCUPY_RADIUS + longest.max(90.0)
}
/// First directive plus the executor's first navigation destination for it.
fn plan_and_navigate(
    planner: &mut PlatoonPlanner,
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
) -> (PlatoonPlanOutput, Vec<FormationIntent>) {
    let out = planner.update(order, snapshot, members, None);
    let d = &out.directives[0];
    let mut exec = FormationExecutor::default();
    exec.select(d.mode, &d.assignment, &d.assignment.units, snapshot.tick);
    let nav = exec.execute(snapshot);
    (out, nav.intents)
}
fn within_scope(p: Point2, longest: f32) -> bool {
    p.distance(SITE) <= scope_radius(longest) + 1.0
}

#[test]
fn an_engaged_defensive_screen_delegates_formation_to_the_front_squad() {
    for kind in [MissionKind::Defend, MissionKind::Hold, MissionKind::Delay] {
        let mut order = order(kind);
        let mut snapshot = world(100, vec![seen(8, at_distance(100.0), "foe")]);
        if kind == MissionKind::Defend {
            let mut asset = unit(3, SITE, 0.0);
            asset.role = UnitRole::Factory;
            snapshot.units.push(asset);
            order.target = Some(UnitId(3));
            order.success = SuccessCondition::ProtectUntil {
                target: UnitId(3),
                tick: order.deadline,
            };
        } else if kind == MissionKind::Delay {
            order.intent = Doctrine::Sacrifice;
            order.max_expected_loss_metal = 100.0;
        }
        let squads = BTreeMap::from([
            (SquadId(1), vec![UnitId(1)]),
            (SquadId(2), vec![UnitId(2)]),
        ]);
        let plan = |order: &MissionOrder, snapshot: &ActorSnapshot| {
            PlatoonPlanner::new().update(order, snapshot, &squads, Some(PlatoonPlanKind::Screen))
        };
        let engaged = plan(&order, &snapshot);
        assert_eq!(engaged.report.stage, PlanStage::Engaged, "{kind:?}");
        for (directive, report) in engaged.directives.iter().zip(&engaged.report.squads) {
            assert_eq!(directive.selector_allowed, report.role == SquadRole::Screen, "{kind:?}");
        }
        let mut restricted = order.clone();
        restricted.deviations.retain(|&permission| permission != PermittedDeviation::Reposition);
        assert!(plan(&restricted, &snapshot).directives.iter().all(|d| !d.selector_allowed));
        snapshot.contacts[0].visibility = Visibility::Remembered;
        assert!(plan(&order, &snapshot).directives.iter().all(|d| !d.selector_allowed));
    }
}

#[test]
fn a_distant_observed_enemy_does_not_pull_a_hold_guard_off_its_site() {
    let s = world(2974, vec![seen(7, FAR_ENEMY, "foe")]);
    let mut p = PlatoonPlanner::new();
    let (out, intents) = plan_and_navigate(&mut p, &hold(), &s, &members());
    let sq = &out.report.squads[0];
    assert_eq!(out.report.plan, PlatoonPlanKind::Screen);
    assert_eq!(out.report.stage, PlanStage::Screen, "{:?}", out.report);
    assert_eq!(sq.target, None);
    assert_eq!(sq.mode, FormationMode::Hold);
    assert!(
        within_scope(sq.anchor, LONG_RANGE),
        "anchor {:?} left the site",
        sq.anchor
    );
    assert_eq!(out.directives[0].assignment.target, None);
    // Navigation: the guard heads for the site, never toward the far enemy.
    for i in intents {
        assert!(within_scope(i.destination, LONG_RANGE), "{:?}", i);
    }
}

#[test]
fn a_local_approaching_threat_is_engaged_and_the_distant_contact_is_ignored() {
    let local = at_distance(400.0);
    for foe in ["foe", "siege"] {
        let s = world(2974, vec![seen(7, FAR_ENEMY, "foe"), seen(8, local, foe)]);
        let mut p = PlatoonPlanner::new();
        let (out, intents) = plan_and_navigate(&mut p, &hold(), &s, &members());
        let sq = &out.report.squads[0];
        assert_eq!(out.report.stage, PlanStage::Engaged, "{foe}");
        assert_eq!(sq.target, Some(UnitId(8)), "{foe}");
        assert!(within_scope(sq.anchor, LONG_RANGE), "{foe} {:?}", sq.anchor);
        for i in &intents {
            assert!(within_scope(i.destination, LONG_RANGE), "{foe} {:?}", i);
            assert_eq!(i.target, Some(Target::Entity { unit: UnitId(8) }));
        }
    }
    // The outranging local threat is answered by closing on it, near the site.
    let s = world(2974, vec![seen(8, local, "siege")]);
    let mut p = PlatoonPlanner::new();
    let (out, _) = plan_and_navigate(&mut p, &hold(), &s, &members());
    assert_eq!(out.report.squads[0].mode, FormationMode::Charge);
}

#[test]
fn the_local_boundary_follows_the_squads_own_weapon_reach() {
    // Mixed squad: the long weapon makes a contact 500 from the site local.
    let near = world(1, vec![seen(8, at_distance(500.0), "foe")]);
    let far = world(1, vec![seen(8, at_distance(560.0), "foe")]);
    let out = PlatoonPlanner::new().update(&hold(), &near, &members(), None);
    assert_eq!(out.report.stage, PlanStage::Engaged);
    let out = PlatoonPlanner::new().update(&hold(), &far, &members(), None);
    assert_eq!(out.report.stage, PlanStage::Screen);
    // A short-range-only squad has the minimum leash: 500 is not local.
    let out = PlatoonPlanner::new().update(&hold(), &near, &short_only(), None);
    assert_eq!(out.report.stage, PlanStage::Screen);
    let local = world(1, vec![seen(8, at_distance(400.0), "foe")]);
    let out = PlatoonPlanner::new().update(&hold(), &local, &short_only(), None);
    assert_eq!(out.report.stage, PlanStage::Engaged);
}

#[test]
fn a_guard_stands_down_to_its_site_when_the_local_threat_goes() {
    let o = hold();
    let mut p = PlatoonPlanner::new();
    let both = |t| {
        world(
            t,
            vec![
                seen(7, FAR_ENEMY, "foe"),
                seen(8, at_distance(400.0), "foe"),
            ],
        )
    };
    let only_far = |t| world(t, vec![seen(7, FAR_ENEMY, "foe")]);
    assert_eq!(
        p.update(&o, &both(10), &members(), None).report.stage,
        PlanStage::Engaged
    );
    // Dwell ticks: the stage lingers but never chases the far contact.
    for t in [11, 25, 39] {
        let (out, intents) = plan_and_navigate(&mut p, &o, &only_far(t), &members());
        let sq = &out.report.squads[0];
        assert_eq!(out.report.stage, PlanStage::Engaged, "tick {t}");
        assert_eq!(sq.target, None, "tick {t}");
        assert_eq!(sq.mode, FormationMode::Hold, "tick {t}");
        assert!(within_scope(sq.anchor, LONG_RANGE), "tick {t}");
        for i in intents {
            assert!(within_scope(i.destination, LONG_RANGE), "tick {t} {:?}", i);
        }
    }
    let out = p.update(&o, &only_far(40), &members(), None);
    assert_eq!(out.report.stage, PlanStage::Screen);
}

#[test]
fn a_raid_may_still_pursue_the_same_distant_contact() {
    let mut raid = order(MissionKind::Raid);
    raid.target = Some(UnitId(7));
    raid.success = SuccessCondition::Destroy { target: UnitId(7) };
    let s = world(2974, vec![seen(7, FAR_ENEMY, "foe")]);
    let mut p = PlatoonPlanner::new();
    let (out, _) = plan_and_navigate(&mut p, &raid, &s, &members());
    let sq = &out.report.squads[0];
    assert_eq!(sq.target, Some(UnitId(7)));
    assert!(
        sq.anchor.distance(FAR_ENEMY) < 400.0 && sq.anchor.distance(SITE) > 1000.0,
        "raid anchor {:?}",
        sq.anchor
    );
    // The same Hold-style occupation text on a Raid does not narrow pursuit.
    let mut raid_no_target = order(MissionKind::Raid);
    raid_no_target.target = None;
    let mut p = PlatoonPlanner::new();
    let out = p.update(&raid_no_target, &s, &members(), None);
    assert_eq!(out.report.squads[0].target, Some(UnitId(7)));
}

#[test]
fn a_protected_forward_asset_keeps_its_own_leash() {
    // The asset sits far from the region center; its defenders still fight
    // what threatens it, and still ignore what is far from it.
    let asset_at = Point2::new(1000.0, 1000.0);
    let mut defend = order(MissionKind::Defend);
    defend.target = Some(UnitId(90));
    defend.success = SuccessCondition::ProtectUntil {
        target: UnitId(90),
        tick: Tick(8000),
    };
    let mut s = world(
        100,
        vec![
            seen(8, Point2::new(1100.0, 1000.0), "foe"),
            seen(9, at_distance(100.0), "foe"),
        ],
    );
    let mut asset = unit(90, asset_at, 0.0);
    asset.role = UnitRole::Factory;
    s.units.push(asset);
    let mut p = PlatoonPlanner::new();
    let out = p.update(&defend, &s, &members(), None);
    let sq = &out.report.squads[0];
    assert_eq!(out.report.stage, PlanStage::Engaged);
    assert!(sq.anchor.distance(asset_at) <= 250.0, "{:?}", sq.anchor);
    // Only the contact beside the site, far from the asset: not engaged.
    let mut s = world(100, vec![seen(9, at_distance(100.0), "foe")]);
    let mut asset = unit(90, asset_at, 0.0);
    asset.role = UnitRole::Factory;
    s.units.push(asset);
    let out = PlatoonPlanner::new().update(&defend, &s, &members(), None);
    assert_eq!(out.report.stage, PlanStage::Screen);
}

#[test]
fn a_hold_whose_occupation_is_its_whole_region_is_unchanged() {
    // Generic holds (occupation region equals order region) keep their
    // contact scope: no hidden new pursuit radius.
    let region = Region {
        center: SITE,
        radius: 800.0,
    };
    let mut o = MissionOrder::new(
        MissionId(5),
        1,
        MissionKind::Hold,
        Tick(0),
        Tick(8000),
        region,
    );
    o.rally = SITE;
    let s = world(1, vec![seen(8, at_distance(700.0), "foe")]);
    let out = PlatoonPlanner::new().update(&o, &s, &members(), None);
    assert_eq!(out.report.stage, PlanStage::Engaged);
    assert_eq!(out.report.squads[0].target, Some(UnitId(8)));
}

// ---- ACH-1164 root review: the executor must not carry a guard out of its scope.

fn foe_profile(snapshot: &mut ActorSnapshot, name: &str, range: f32) {
    snapshot.profiles.insert(name.into(), profile(range));
}
/// One short-range guard at `own`, one observed enemy `foe` with the given weapon range.
fn duel(tick: u64, own: Point2, enemy: Point2, foe_range: f32) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(1, Tick(tick), MAP);
    s.units.push(unit(1, own, SHORT_RANGE));
    s.contacts = vec![seen(8, enemy, "weak")];
    foe_profile(&mut s, "weak", foe_range);
    s
}

#[test]
fn a_kiting_guard_never_retreats_outward_past_its_occupation_scope() {
    // Own unit just inside the scope edge (410 for a 60-range squad), a local
    // enemy beside it that the guard outranges: Kite would step away from the
    // enemy, i.e. outward from the site.
    let s = duel(2974, at_distance(401.0), at_distance(400.0), 20.0);
    let mut p = PlatoonPlanner::new();
    let (out, intents) = plan_and_navigate(&mut p, &hold(), &s, &short_only());
    assert_eq!(out.report.squads[0].mode, FormationMode::Kite, "{:?}", out.report);
    assert_eq!(intents.len(), 1);
    assert!(
        within_scope(intents[0].destination, SHORT_RANGE),
        "kite destination {:?} is {} from the site (scope {})",
        intents[0].destination,
        intents[0].destination.distance(SITE),
        scope_radius(SHORT_RANGE)
    );
    // The mission authority handed to the executor carries the guard bound.
    let region = out.directives[0].assignment.region;
    assert_eq!(region.center, SITE);
    assert!(region.radius <= scope_radius(SHORT_RANGE) + 1.0, "{region:?}");
    // The unit may still fire at the enemy it already has in range: the target
    // is kept, only the movement authority is bounded.
    assert_eq!(intents[0].target, Some(Target::Entity { unit: UnitId(8) }));
}

#[test]
fn guard_movement_stays_in_scope_for_every_approach_direction_and_boundary_distance() {
    let directions: Vec<f32> = (0..8).map(|i| i as f32 * std::f32::consts::FRAC_PI_4).collect();
    for angle in directions {
        let dir = Point2::new(angle.cos(), angle.sin());
        for own_at in [0.0_f32, 200.0, 380.0, 401.0, 409.0, 410.0] {
            for enemy_at in [100.0_f32, 300.0, 400.0, 405.0] {
                for foe_range in [20.0_f32, 60.0, 150.0] {
                    let own = Point2::new(SITE.x + dir.x * own_at, SITE.z + dir.z * own_at);
                    let enemy = Point2::new(SITE.x + dir.x * enemy_at, SITE.z + dir.z * enemy_at);
                    let s = duel(2974, own, enemy, foe_range);
                    let mut p = PlatoonPlanner::new();
                    let (out, intents) = plan_and_navigate(&mut p, &hold(), &s, &short_only());
                    for i in intents {
                        assert!(
                            within_scope(i.destination, SHORT_RANGE),
                            "angle {angle} own {own_at} enemy {enemy_at} range {foe_range}: {:?} mode {:?}",
                            i,
                            out.report.squads[0].mode
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn repeated_approaches_keep_every_destination_in_scope_with_a_persistent_executor() {
    let o = hold();
    let mut p = PlatoonPlanner::new();
    let mut exec = FormationExecutor::default();
    let mut tick = 100;
    // The enemy circles the scope boundary, repeatedly approaching and leaving.
    for step in 0..48 {
        let angle = step as f32 * 0.37;
        let at = [380.0_f32, 400.0, 405.0, 250.0][step % 4];
        let enemy = Point2::new(SITE.x + angle.cos() * at, SITE.z + angle.sin() * at);
        let own = Point2::new(SITE.x + angle.cos() * 401.0, SITE.z + angle.sin() * 401.0);
        let s = duel(tick, own, enemy, [20.0, 150.0][step % 2]);
        tick += 15;
        let out = p.update(&o, &s, &short_only(), None);
        let d = &out.directives[0];
        exec.select(d.mode, &d.assignment, &d.assignment.units, s.tick);
        for i in exec.execute(&s).intents {
            assert!(within_scope(i.destination, SHORT_RANGE), "step {step}: {:?} ({:?})", i, d.mode);
        }
    }
}

#[test]
fn transit_and_other_missions_keep_the_broad_authority_region() {
    // A guard still travelling to its site (no local threat) is not bounded by
    // the occupation scope, and a Raid never gets a narrowed region.
    let s = world(100, vec![]);
    let out = PlatoonPlanner::new().update(&hold(), &s, &members(), None);
    let transit = out.directives[0].assignment.region;
    let screening_bound = scope_radius(LONG_RANGE) + 1.0;
    assert!(
        transit.radius > screening_bound || out.report.stage == PlanStage::Screen,
        "{transit:?} {:?}",
        out.report
    );
    let mut raid = order(MissionKind::Raid);
    raid.target = Some(UnitId(7));
    raid.success = SuccessCondition::Destroy { target: UnitId(7) };
    let s = world(2974, vec![seen(7, FAR_ENEMY, "foe")]);
    let out = PlatoonPlanner::new().update(&raid, &s, &members(), None);
    assert_eq!(out.directives[0].assignment.region, broad());
}
