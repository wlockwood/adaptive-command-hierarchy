//! ACH-1034: opt-in commitment readiness for Direct Raids. The fixture is the
//! reviewed seed-307 Raid: a durable, slower, longer-ranged front squad
//! (Warrior + Rocketeer) and a faster short-range squad (Pawn + Flash) that
//! otherwise reaches the defended factory first.
use ach_core::brains::platoon_plan::{
    GATED_HOLD_CAP_TICKS, PlanStage, PlatoonPlanKind, PlatoonPlanner,
};
use ach_core::*;
use std::collections::BTreeMap;

const FACTORY: UnitId = UnitId(90);
const GUARD: UnitId = UnitId(91);
const OBJECTIVE: Point2 = Point2 {
    x: 2384.0,
    z: 848.0,
};

const FRONT: SquadId = SquadId(1);
const LIGHT: SquadId = SquadId(2);

struct Scene {
    order: MissionOrder,
    snapshot: ActorSnapshot,
    members: BTreeMap<SquadId, Vec<UnitId>>,
}

fn profile(name: &str, role: UnitRole, range: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: if range > 0.0 { 1500.0 } else { 100.0 },
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed: if role == UnitRole::Factory { 0.0 } else { 30.0 },
        range,
        damage: if range > 0.0 { 10.0 } else { 0.0 },
        role,
        build_options: vec![],
        combat: Default::default(),
    }
}

fn unit(id: u64, def: &str, at: (f32, f32), health: f32, range: f32, speed: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: def.into(),
        position: Point2::new(at.0, at.1),
        health,
        max_health: health,
        active: true,
        role: UnitRole::Combat,
        range,
        speed,
    }
}

/// Front: Warrior (1590 hp, range 325, speed 44) + Rocketeer (720, 475, 44).
/// Light: Pawn (370, 180, 81) + Flash (730, 180, 81). `front_x`/`light_x` place
/// each squad on the approach line toward the factory.
fn scene(front_x: f32, light_x: f32) -> Scene {
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(1800),
        Region {
            center: Point2::new(1700.0, 800.0),
            radius: 1500.0,
        },
    );
    order.target = Some(FACTORY);
    order.success = SuccessCondition::Destroy { target: FACTORY };
    order.rally = Point2::new(850.0, 790.0);
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(3072.0, 1536.0));
    snapshot.units = vec![
        unit(1, "warrior", (front_x, 712.0), 1590.0, 325.0, 44.0),
        unit(2, "rocketeer", (front_x + 20.0, 884.0), 720.0, 475.0, 44.0),
        unit(3, "pawn", (light_x, 800.0), 370.0, 180.0, 81.0),
        unit(4, "flash", (light_x - 40.0, 860.0), 730.0, 180.0, 81.0),
    ];
    snapshot
        .profiles
        .insert("factory".into(), profile("factory", UnitRole::Factory, 0.0));
    snapshot
        .profiles
        .insert("guard".into(), profile("guard", UnitRole::Combat, 180.0));
    snapshot.contacts.push(Contact {
        id: FACTORY,
        position: OBJECTIVE,
        identity: Some("factory".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    Scene {
        order,
        snapshot,
        members: BTreeMap::from([
            (FRONT, vec![UnitId(1), UnitId(2)]),
            (LIGHT, vec![UnitId(3), UnitId(4)]),
        ]),
    }
}

fn guard_contact(at: (f32, f32), visibility: Visibility) -> Contact {
    Contact {
        id: GUARD,
        position: Point2::new(at.0, at.1),
        identity: Some("guard".into()),
        health_fraction: Some(1.0),
        visibility,
        age_seconds: 0.0,
        position_error: 0.0,
    }
}

/// A strong defender observed far from every squad: it outweighs the light
/// squad (1100 hp) without engaging anyone.
fn observe_defenders(scene: &mut Scene) {
    scene
        .snapshot
        .contacts
        .push(guard_contact((2500.0, 1000.0), Visibility::LineOfSight));
}

fn step(
    planner: &mut PlatoonPlanner,
    scene: &mut Scene,
    tick: u64,
    readiness: EngagementReadiness,
) -> ach_core::brains::platoon_plan::PlatoonPlanOutput {
    scene.snapshot.tick = Tick(tick);
    planner.update_with_options(
        &scene.order,
        &scene.snapshot,
        &scene.members,
        Some(PlatoonPlanKind::Direct),
        CombatExecution::Coordinated,
        readiness,
    )
}

fn anchor(out: &ach_core::brains::platoon_plan::PlatoonPlanOutput, squad: SquadId) -> Point2 {
    out.directives
        .iter()
        .find(|d| d.assignment.squad == squad)
        .expect("squad directive")
        .assignment
        .anchor
}

/// Expected parity standoff for the fixture: light range + light speed times the
/// front's remaining travel (commit distance 1.5 * 475 - front range 325) over
/// the front speed.
fn expected_standoff() -> f32 {
    180.0 + 81.0 * (1.5 * 475.0 - 325.0) / 44.0
}

#[test]
fn default_config_omits_the_option_and_roundtrips_gated() {
    let config = BotConfig::default();
    assert_eq!(config.engagement_readiness, EngagementReadiness::Off);
    assert!(
        serde_json::to_value(&config)
            .unwrap()
            .get("engagement_readiness")
            .is_none(),
        "default serialization must not change"
    );
    let gated: BotConfig = serde_json::from_str(r#"{"engagement_readiness":"gated"}"#).unwrap();
    assert_eq!(gated.engagement_readiness, EngagementReadiness::Gated);
    assert_eq!(
        serde_json::to_value(&gated).unwrap()["engagement_readiness"],
        "gated"
    );
}

#[test]
fn off_is_byte_identical_to_the_original_planner() {
    // Same scene, three moments including an engagement that ends.
    let mut a = scene(1400.0, 2220.0);
    let mut b = scene(1400.0, 2220.0);
    let (mut old, mut new) = (PlatoonPlanner::default(), PlatoonPlanner::default());
    for (tick, guard) in [(0, None), (30, Some(Visibility::LineOfSight)), (60, None)] {
        for s in [&mut a, &mut b] {
            s.snapshot.contacts.retain(|c| c.id != GUARD);
            if let Some(v) = guard {
                s.snapshot.contacts.push(guard_contact((2330.0, 795.0), v));
            }
        }
        a.snapshot.tick = Tick(tick);
        let x = old.update_with_execution(
            &a.order,
            &a.snapshot,
            &a.members,
            Some(PlatoonPlanKind::Direct),
            CombatExecution::Coordinated,
        );
        let y = step(&mut new, &mut b, tick, EngagementReadiness::Off);
        assert_eq!(x, y, "tick {tick}");
    }
}

#[test]
fn ungated_end_of_engagement_commits_while_the_front_is_far_away() {
    // The reviewed failure: only the fast light squad touches the guard; when
    // the contact is lost the whole platoon commits, front still ~900 away.
    let mut s = scene(1400.0, 2223.0);
    let mut p = PlatoonPlanner::default();
    s.snapshot
        .contacts
        .push(guard_contact((2330.0, 795.0), Visibility::LineOfSight));
    let engaged = step(&mut p, &mut s, 120, EngagementReadiness::Off);
    assert_eq!(engaged.report.stage, PlanStage::Engaged);
    s.snapshot.contacts.retain(|c| c.id != GUARD);
    let out = step(&mut p, &mut s, 137, EngagementReadiness::Off);
    assert_eq!(out.report.stage, PlanStage::Commit);
    assert!(
        out.directives
            .iter()
            .all(|d| d.mode == FormationMode::Charge)
    );
}

#[test]
fn gated_end_of_engagement_returns_to_approach_until_the_front_is_in_place() {
    let mut s = scene(1400.0, 2223.0);
    let mut p = PlatoonPlanner::default();
    s.snapshot
        .contacts
        .push(guard_contact((2330.0, 795.0), Visibility::LineOfSight));
    let engaged = step(&mut p, &mut s, 120, EngagementReadiness::Gated);
    assert_eq!(engaged.report.stage, PlanStage::Engaged);
    s.snapshot.contacts.retain(|c| c.id != GUARD);
    let out = step(&mut p, &mut s, 137, EngagementReadiness::Gated);
    assert_eq!(out.report.stage, PlanStage::Approach);
    assert!(
        out.report
            .rationale
            .contains("before the front was in place")
    );
    let light = out
        .directives
        .iter()
        .find(|d| d.assignment.squad == LIGHT)
        .unwrap();
    assert_ne!(light.mode, FormationMode::Charge);
}

#[test]
fn gated_stages_the_fast_squad_at_a_parity_standoff() {
    let mut s = scene(1100.0, 1300.0);
    observe_defenders(&mut s);
    let mut p = PlatoonPlanner::default();
    let off = step(&mut p, &mut s, 0, EngagementReadiness::Off);
    let off_distance = anchor(&off, LIGHT).distance(OBJECTIVE);
    assert!(off_distance <= 170.0, "ungated trail anchor {off_distance}");

    let mut p = PlatoonPlanner::default();
    let gated = step(&mut p, &mut s, 0, EngagementReadiness::Gated);
    assert_eq!(gated.report.stage, PlanStage::Approach);
    let light = anchor(&gated, LIGHT).distance(OBJECTIVE);
    assert!(
        (light - expected_standoff()).abs() < 12.0,
        "standoff {light} vs expected {}",
        expected_standoff()
    );
    // The front still goes to the objective; only the other squad waits.
    assert!(anchor(&gated, FRONT).distance(OBJECTIVE) < 5.0);
    // Standoff sits outside the commit distance so the pair arrive together.
    assert!(light > 1.5 * 475.0);
}

#[test]
fn gated_releases_when_the_front_reaches_the_commit_distance() {
    let mut s = scene(1100.0, 1300.0);
    observe_defenders(&mut s);
    let mut p = PlatoonPlanner::default();
    assert_eq!(
        step(&mut p, &mut s, 0, EngagementReadiness::Gated)
            .report
            .stage,
        PlanStage::Approach
    );
    // Front squad centroid within 1.5 * reach (712.5) of the factory.
    for u in &mut s.snapshot.units {
        if u.id == UnitId(1) || u.id == UnitId(2) {
            u.position = Point2::new(1800.0, u.position.z);
        }
    }
    let out = step(&mut p, &mut s, 30, EngagementReadiness::Gated);
    assert_eq!(out.report.stage, PlanStage::Commit);
    assert!(anchor(&out, LIGHT).distance(OBJECTIVE) < 120.0);
    // The release is latched: the front dropping back does not re-stage.
    for u in &mut s.snapshot.units {
        if u.id == UnitId(1) || u.id == UnitId(2) {
            u.position = Point2::new(1100.0, u.position.z);
        }
    }
    let later = step(&mut p, &mut s, 60, EngagementReadiness::Gated);
    assert!(anchor(&later, LIGHT).distance(OBJECTIVE) < 120.0);
}

#[test]
fn gated_never_holds_a_squad_that_is_already_exposed() {
    let mut s = scene(1100.0, 2250.0);
    s.snapshot
        .contacts
        .push(guard_contact((2330.0, 795.0), Visibility::LineOfSight));
    let mut p = PlatoonPlanner::default();
    // Light squad is inside the guard's 180 range: it is released, not staged
    // back out of the fight at a standoff.
    let out = step(&mut p, &mut s, 0, EngagementReadiness::Gated);
    assert_eq!(out.report.stage, PlanStage::Engaged);
    s.snapshot.contacts.retain(|c| c.id != GUARD);
    s.snapshot
        .contacts
        .push(guard_contact((2330.0, 795.0), Visibility::Remembered));
    let after = step(&mut p, &mut s, 30, EngagementReadiness::Gated);
    assert!(
        anchor(&after, LIGHT).distance(OBJECTIVE) < 200.0,
        "exposed squad must keep its engaged anchor, got {}",
        anchor(&after, LIGHT).distance(OBJECTIVE)
    );
}

#[test]
fn gated_hold_is_finite_and_urgency_releases() {
    let mut s = scene(900.0, 1300.0);
    observe_defenders(&mut s);
    let mut p = PlatoonPlanner::default();
    let first = step(&mut p, &mut s, 0, EngagementReadiness::Gated);
    assert!(anchor(&first, LIGHT).distance(OBJECTIVE) > 800.0);
    let capped = step(
        &mut p,
        &mut s,
        GATED_HOLD_CAP_TICKS,
        EngagementReadiness::Gated,
    );
    assert_eq!(capped.report.stage, PlanStage::Commit);
    assert!(anchor(&capped, LIGHT).distance(OBJECTIVE) < 120.0);

    let mut u = scene(900.0, 1300.0);
    observe_defenders(&mut u);
    u.order.deadline = Tick(1000);
    let mut q = PlatoonPlanner::default();
    step(&mut q, &mut u, 0, EngagementReadiness::Gated);
    let urgent = step(&mut q, &mut u, 900, EngagementReadiness::Gated);
    assert_eq!(urgent.report.stage, PlanStage::Commit);
}

#[test]
fn gated_waits_for_observed_defenders_and_remembers_them() {
    // Nothing armed has been observed: there is nothing to stage against, so
    // the original anchors apply.
    let mut s = scene(1100.0, 1300.0);
    let mut p = PlatoonPlanner::default();
    let blind = step(&mut p, &mut s, 0, EngagementReadiness::Gated);
    assert!(anchor(&blind, LIGHT).distance(OBJECTIVE) <= 170.0);
    // Defenders outweighing the light squad are seen: stage at standoff.
    observe_defenders(&mut s);
    let seen = step(&mut p, &mut s, 30, EngagementReadiness::Gated);
    assert!((anchor(&seen, LIGHT).distance(OBJECTIVE) - expected_standoff()).abs() < 12.0);
    // They drop out of sight (the observer died): the observed defense is kept.
    s.snapshot.contacts.retain(|c| c.id != GUARD);
    s.snapshot
        .contacts
        .push(guard_contact((2500.0, 1000.0), Visibility::Remembered));
    let hidden = step(&mut p, &mut s, 60, EngagementReadiness::Gated);
    assert!((anchor(&hidden, LIGHT).distance(OBJECTIVE) - expected_standoff()).abs() < 12.0);
    // A weak defender never triggers staging.
    let mut w = scene(1100.0, 1300.0);
    w.snapshot.profiles.get_mut("guard").unwrap().health = 300.0;
    observe_defenders(&mut w);
    let weak = step(
        &mut PlatoonPlanner::default(),
        &mut w,
        0,
        EngagementReadiness::Gated,
    );
    assert!(anchor(&weak, LIGHT).distance(OBJECTIVE) <= 170.0);
}

#[test]
fn gated_without_speed_facts_keeps_the_original_anchors() {
    let mut s = scene(1100.0, 1300.0);
    observe_defenders(&mut s);
    for u in &mut s.snapshot.units {
        u.speed = 0.0;
    }
    let off = step(
        &mut PlatoonPlanner::default(),
        &mut s,
        0,
        EngagementReadiness::Off,
    );
    let gated = step(
        &mut PlatoonPlanner::default(),
        &mut s,
        0,
        EngagementReadiness::Gated,
    );
    assert_eq!(anchor(&off, LIGHT), anchor(&gated, LIGHT));
}

#[test]
fn gated_leaves_non_raid_and_non_direct_plans_unchanged() {
    let mut s = scene(1100.0, 1300.0);
    s.order.kind = MissionKind::Hold;
    s.order.success = SuccessCondition::Reach {
        region: s.order.region,
    };
    let a = step(
        &mut PlatoonPlanner::default(),
        &mut s,
        0,
        EngagementReadiness::Off,
    );
    let b = step(
        &mut PlatoonPlanner::default(),
        &mut s,
        0,
        EngagementReadiness::Gated,
    );
    assert_eq!(a, b);

    let mut s = scene(1100.0, 1300.0);
    for plan in [PlatoonPlanKind::Screen, PlatoonPlanKind::Regroup] {
        let mut run = |readiness| {
            s.snapshot.tick = Tick(0);
            PlatoonPlanner::default().update_with_options(
                &s.order,
                &s.snapshot,
                &s.members,
                Some(plan),
                CombatExecution::Coordinated,
                readiness,
            )
        };
        assert_eq!(
            run(EngagementReadiness::Off),
            run(EngagementReadiness::Gated)
        );
    }
}
