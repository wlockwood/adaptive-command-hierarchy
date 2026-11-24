//! Behavioral tests for the deterministic platoon plan planner (ACH-501).
//!
//! The rule under test is documented at the top of `brains/platoon_plan.rs`.
//! The planner is driven only through its public API.
use ach_core::brains::platoon_plan::*;
use ach_core::*;
use std::collections::BTreeMap;

const CENTER: Point2 = Point2 { x: 400.0, z: 250.0 };
const RALLY: Point2 = Point2 { x: 250.0, z: 250.0 };
const ASSET: UnitId = UnitId(90);
const ASSET_AT: Point2 = Point2 { x: 330.0, z: 250.0 };
const TARGET: UnitId = UnitId(7);
const TARGET_AT: Point2 = Point2 { x: 560.0, z: 250.0 };
const MAP: Point2 = Point2 {
    x: 1024.0,
    z: 512.0,
};

fn region() -> Region {
    Region {
        center: CENTER,
        radius: 250.0,
    }
}
fn raid_order(revision: u32) -> MissionOrder {
    let mut o = MissionOrder::new(
        MissionId(1),
        revision,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        region(),
    );
    o.rally = RALLY;
    o.target = Some(TARGET);
    o.success = SuccessCondition::Destroy { target: TARGET };
    o
}
fn with_retreat(mut o: MissionOrder) -> MissionOrder {
    o.deviations.push(PermittedDeviation::EmergencyRetreat);
    o
}
fn defend_order() -> MissionOrder {
    let mut o = MissionOrder::new(
        MissionId(2),
        1,
        MissionKind::Defend,
        Tick(0),
        Tick(3000),
        region(),
    );
    o.rally = RALLY;
    o.target = Some(ASSET);
    o.success = SuccessCondition::ProtectUntil {
        target: ASSET,
        tick: Tick(3000),
    };
    o
}
fn hold_order() -> MissionOrder {
    let mut o = MissionOrder::new(
        MissionId(3),
        1,
        MissionKind::Hold,
        Tick(0),
        Tick(3000),
        region(),
    );
    o.rally = RALLY;
    o
}

fn own(id: u64, at: (f32, f32)) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "fixture".into(),
        position: Point2::new(at.0, at.1),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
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
/// Squad 1 = units 1,2; squad 2 = units 3,4, all at the rally, plus the
/// protected asset (id 90, not a squad member).
fn world(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), MAP);
    for (id, at) in [
        (1, (250.0, 240.0)),
        (2, (250.0, 230.0)),
        (3, (250.0, 270.0)),
        (4, (250.0, 280.0)),
        (11, (250.0, 250.0)),
        (12, (250.0, 260.0)),
    ] {
        s.units.push(own(id, at));
    }
    let mut asset = own(90, (ASSET_AT.x, ASSET_AT.z));
    asset.role = UnitRole::Factory;
    asset.range = 0.0;
    s.units.push(asset);
    s.profiles.insert("foe".into(), profile(80.0));
    s.profiles.insert("longfoe".into(), profile(250.0));
    s
}
fn members() -> BTreeMap<SquadId, Vec<UnitId>> {
    BTreeMap::from([
        (SquadId(1), vec![UnitId(1), UnitId(2)]),
        (SquadId(2), vec![UnitId(3), UnitId(4)]),
    ])
}
/// Squads 1 and 2 plus a third squad (units 11, 12), for 3-role plans.
fn members3() -> BTreeMap<SquadId, Vec<UnitId>> {
    let mut m = members();
    m.insert(SquadId(3), vec![UnitId(11), UnitId(12)]);
    m
}
fn contact(id: u64, at: Point2, visibility: Visibility, identity: Option<&str>) -> Contact {
    Contact {
        id: UnitId(id),
        position: at,
        identity: identity.map(Into::into),
        health_fraction: None,
        visibility,
        age_seconds: 0.0,
        position_error: 10.0,
    }
}
fn seen(id: u64, at: Point2) -> Contact {
    contact(id, at, Visibility::LineOfSight, Some("foe"))
}
fn blip(id: u64, at: Point2) -> Contact {
    contact(id, at, Visibility::Radar, None)
}
fn with_contacts(tick: u64, contacts: Vec<Contact>) -> ActorSnapshot {
    let mut s = world(tick);
    s.contacts = contacts;
    s
}
fn move_units(s: &mut ActorSnapshot, ids: &[u64], to: Point2) {
    for u in &mut s.units {
        if ids.contains(&u.id.0) {
            u.position = to;
        }
    }
}
fn fresh(
    order: &MissionOrder,
    s: &ActorSnapshot,
    requested: Option<PlatoonPlanKind>,
) -> PlatoonPlanOutput {
    PlatoonPlanner::new().update(order, s, &members(), requested)
}
fn squad(out: &PlatoonPlanOutput, id: u64) -> &SquadPlanReport {
    out.report
        .squads
        .iter()
        .find(|s| s.squad == SquadId(id))
        .unwrap_or_else(|| panic!("squad {id} missing from {:?}", out.report.squads))
}
fn directive(out: &PlatoonPlanOutput, id: u64) -> &SquadDirective {
    out.directives
        .iter()
        .find(|d| d.assignment.squad == SquadId(id))
        .expect("directive")
}

#[test]
fn fixtures_are_legal_inputs() {
    for o in [raid_order(1), defend_order(), hold_order()] {
        assert_eq!(o.validate(Tick(0)), Ok(()));
    }
    assert_eq!(world(0).validate(), Ok(()));
}

#[test]
fn plan_stage_and_role_names_are_stable_and_the_report_round_trips() {
    let names: Vec<_> = PlatoonPlanKind::ALL
        .iter()
        .map(|k| serde_json::to_value(k).unwrap())
        .collect();
    assert_eq!(names, ["direct", "screen", "pincer", "regroup"]);
    let out = fresh(
        &raid_order(1),
        &with_contacts(0, vec![seen(7, TARGET_AT)]),
        None,
    );
    let json = serde_json::to_string(&out.report).unwrap();
    assert_eq!(
        serde_json::from_str::<PlatoonPlanReport>(&json).unwrap(),
        out.report
    );
    let v = serde_json::to_value(&out.report).unwrap();
    assert_eq!(v["plan"], "pincer");
    assert_eq!(v["stage"], "staging");
    assert_eq!(v["started"], 0);
    assert_eq!(v["mission"]["revision"], 1);
    assert_eq!(v["squads"][0]["role"], "flank_left");
    assert_eq!(v["squads"][0]["target_state"], "live");
    assert_eq!(v["squads"][0]["mode"], "hold");
    assert!(v["rationale"].as_str().unwrap().starts_with("heuristic: "));
    assert_eq!(v["pending"], serde_json::Value::Null);
}

#[test]
fn two_squads_get_distinct_jobs_in_every_plan() {
    for order in [raid_order(1), defend_order()] {
        let s = with_contacts(0, vec![seen(7, TARGET_AT)]);
        for kind in [
            PlatoonPlanKind::Direct,
            PlatoonPlanKind::Screen,
            PlatoonPlanKind::Pincer,
        ] {
            let out = fresh(&order, &s, Some(kind));
            assert_eq!(out.report.plan, kind);
            let (a, b) = (squad(&out, 1), squad(&out, 2));
            assert_ne!(a.role, b.role, "{kind:?} on {:?}", order.kind);
            assert!(
                a.anchor.distance(b.anchor) >= 40.0,
                "{kind:?} anchors {:?} {:?}",
                a.anchor,
                b.anchor
            );
        }
        let out = fresh(&order, &s, Some(PlatoonPlanKind::Regroup));
        assert!(squad(&out, 1).anchor.distance(squad(&out, 2).anchor) >= 40.0);
    }
}

#[test]
fn default_heuristic_chooses_a_plan_that_fits_the_goal() {
    let target_seen = with_contacts(0, vec![seen(7, TARGET_AT)]);
    let target_blip = with_contacts(0, vec![blip(7, TARGET_AT)]);
    let out = fresh(&raid_order(1), &target_seen, None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Pincer);
    // An unknown radar identity stays unknown: no flank, state says so.
    let out = fresh(&raid_order(1), &target_blip, None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Direct);
    assert_eq!(
        squad(&out, 1).target_state,
        PlanTargetState::LiveUnidentified
    );
    // Nothing sensed: approach the goal, keep the ordered target id.
    let out = fresh(&raid_order(1), &world(0), None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Direct);
    assert_eq!(squad(&out, 1).target_state, PlanTargetState::Hidden);
    assert_eq!(squad(&out, 1).target, Some(TARGET));
    // One squad cannot flank.
    let one = BTreeMap::from([(SquadId(1), vec![UnitId(1), UnitId(2)])]);
    let out = PlatoonPlanner::new().update(&raid_order(1), &target_seen, &one, None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Direct);
    assert_eq!(
        fresh(&defend_order(), &target_seen, None).report.plan,
        PlatoonPlanKind::Screen
    );
    assert_eq!(
        fresh(&hold_order(), &target_seen, None).report.plan,
        PlatoonPlanKind::Screen
    );
}

#[test]
fn a_requested_plan_is_a_fixed_choice_that_overrides_the_heuristic() {
    let s = with_contacts(0, vec![seen(7, TARGET_AT)]);
    for kind in PlatoonPlanKind::ALL {
        let out = fresh(&raid_order(1), &s, Some(kind));
        assert_eq!(out.report.plan, kind);
        assert_eq!(out.report.requested, Some(kind));
    }
    assert_eq!(fresh(&raid_order(1), &s, None).report.requested, None);
}

#[test]
fn a_chosen_plan_is_kept_for_sixty_ticks_then_the_request_applies() {
    let mut p = PlatoonPlanner::new();
    let order = raid_order(1);
    let s = |t| with_contacts(t, vec![seen(7, TARGET_AT)]);
    p.update(&order, &s(0), &members(), Some(PlatoonPlanKind::Direct));
    let held = p.update(&order, &s(59), &members(), Some(PlatoonPlanKind::Pincer));
    assert_eq!(held.report.plan, PlatoonPlanKind::Direct);
    assert_eq!(held.report.pending, Some(PlatoonPlanKind::Pincer));
    assert_eq!(held.report.started, Tick(0));
    let switched = p.update(&order, &s(60), &members(), Some(PlatoonPlanKind::Pincer));
    assert_eq!(switched.report.plan, PlatoonPlanKind::Pincer);
    assert_eq!(switched.report.started, Tick(60));
    assert_eq!(switched.report.pending, None);
    assert!(switched.changed);
    // The same window protects the default heuristic: the target becomes
    // identified at tick 10, which would pick a pincer, but not before 60.
    let mut p = PlatoonPlanner::new();
    let blind = with_contacts(0, vec![blip(7, TARGET_AT)]);
    assert_eq!(
        p.update(&order, &blind, &members(), None).report.plan,
        PlatoonPlanKind::Direct
    );
    assert_eq!(
        p.update(&order, &s(59), &members(), None).report.plan,
        PlatoonPlanKind::Direct
    );
    assert_eq!(
        p.update(&order, &s(60), &members(), None).report.plan,
        PlatoonPlanKind::Pincer
    );
}

#[test]
fn a_new_order_revision_resets_everything_and_only_that() {
    let mut p = PlatoonPlanner::new();
    let s = |t| with_contacts(t, vec![seen(7, TARGET_AT)]);
    let req = Some(PlatoonPlanKind::Pincer);
    p.update(&raid_order(1), &s(0), &members(), req);
    let committed = p.update(&raid_order(1), &s(240), &members(), req);
    assert_eq!(committed.report.stage, PlanStage::Commit);
    // Same key keeps the stage state.
    let same = p.update(&raid_order(1), &s(250), &members(), req);
    assert_eq!(same.report.stage, PlanStage::Commit);
    assert_eq!(same.report.stage_started, Tick(240));
    assert_eq!(same.report.started, Tick(0));
    assert!(!same.changed);
    // A revision leaves nothing behind: identical to a fresh planner.
    let revised = p.update(&raid_order(2), &s(250), &members(), req);
    let baseline = fresh(&raid_order(2), &s(250), req);
    assert_eq!(revised, baseline);
    assert_eq!(revised.report.started, Tick(250));
    assert_eq!(revised.report.stage, PlanStage::Staging);
    assert_eq!(revised.directives[0].assignment.revision, 2);
    // So does a different mission id.
    let mut other = raid_order(2);
    other.id = MissionId(9);
    let moved = p.update(&other, &s(260), &members(), req);
    assert_eq!(moved, fresh(&other, &s(260), req));
}

#[test]
fn withdrawal_and_expiry_win_over_a_plan_and_its_hold_time() {
    let s = |t| with_contacts(t, vec![seen(7, TARGET_AT)]);
    let mut p = PlatoonPlanner::new();
    p.update(
        &raid_order(1),
        &s(100),
        &members(),
        Some(PlatoonPlanKind::Pincer),
    );
    let mut withdraw = raid_order(2);
    withdraw.kind = MissionKind::Withdraw;
    let out = p.update(
        &withdraw,
        &s(110),
        &members(),
        Some(PlatoonPlanKind::Pincer),
    );
    assert_eq!(out.report.plan, PlatoonPlanKind::Regroup);
    assert_eq!(out.report.stage, PlanStage::Withdraw);
    for id in [1, 2] {
        let d = directive(&out, id);
        assert_eq!(d.assignment.kind, MissionKind::Withdraw);
        assert_eq!(d.mode, FormationMode::Hold);
        assert_eq!(squad(&out, id).role, SquadRole::Withdraw);
        assert!(d.assignment.anchor.distance(RALLY) <= 100.0);
    }
    // Expiry inside the 60 tick window of a freshly started plan.
    let mut p = PlatoonPlanner::new();
    p.update(
        &raid_order(1),
        &s(2950),
        &members(),
        Some(PlatoonPlanKind::Pincer),
    );
    let out = p.update(
        &raid_order(1),
        &s(3000),
        &members(),
        Some(PlatoonPlanKind::Pincer),
    );
    assert_eq!(out.report.plan, PlatoonPlanKind::Regroup);
    assert_eq!(out.report.stage, PlanStage::Expired);
    assert_eq!(out.report.started, Tick(3000));
    assert_eq!(directive(&out, 1).assignment.kind, MissionKind::Withdraw);
    assert_eq!(directive(&out, 1).mode, FormationMode::Hold);
    // Expired protection stays on the asset instead of leaving it.
    let out = fresh(&defend_order(), &world(3000), None);
    assert_eq!(out.report.stage, PlanStage::Expired);
    assert_eq!(directive(&out, 1).assignment.kind, MissionKind::Hold);
    assert!(squad(&out, 1).anchor.distance(ASSET_AT) <= 100.0);
    // A lost asset ends the protection plan: assemble at the rally.
    let mut lost = world(10);
    lost.units.retain(|u| u.id != ASSET);
    let out = fresh(&defend_order(), &lost, Some(PlatoonPlanKind::Screen));
    assert_eq!(out.report.plan, PlatoonPlanKind::Regroup);
    assert!(squad(&out, 1).anchor.distance(RALLY) <= 100.0);
}

#[test]
fn only_current_contacts_are_live_targets() {
    let none = fresh(&raid_order(1), &world(0), Some(PlatoonPlanKind::Direct));
    for visibility in [Visibility::Remembered, Visibility::Ghost] {
        let s = with_contacts(0, vec![contact(7, TARGET_AT, visibility, Some("foe"))]);
        let out = fresh(&raid_order(1), &s, Some(PlatoonPlanKind::Direct));
        assert_eq!(squad(&out, 1).target_state, PlanTargetState::Hidden);
        // The plan aims at the goal region, exactly as if nothing was seen.
        assert_eq!(squad(&out, 1).anchor, squad(&none, 1).anchor);
        assert_eq!(squad(&out, 2).anchor, squad(&none, 2).anchor);
        assert_eq!(
            fresh(&raid_order(1), &s, None).report.plan,
            PlatoonPlanKind::Direct
        );
        // A ghost intruder at the asset does not engage the screen.
        let s = with_contacts(
            0,
            vec![contact(
                8,
                Point2::new(360.0, 250.0),
                visibility,
                Some("foe"),
            )],
        );
        let out = fresh(&defend_order(), &s, None);
        assert_eq!(out.report.stage, PlanStage::Screen);
        assert_eq!(squad(&out, 1).mode, FormationMode::Hold);
    }
}

#[test]
fn an_unknown_radar_contact_is_a_position_not_a_strength() {
    let mut order = raid_order(1);
    order.target = None;
    order.success = SuccessCondition::Reach { region: region() };
    let s = with_contacts(0, vec![blip(8, Point2::new(500.0, 250.0))]);
    let out = fresh(&order, &s, None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Direct);
    assert_eq!(squad(&out, 1).target, Some(UnitId(8)));
    assert_eq!(
        squad(&out, 1).target_state,
        PlanTargetState::LiveUnidentified
    );
    // Same unknown blip on the asset: engaged, but never a range-based
    // Kite or Charge decision.
    let s = with_contacts(0, vec![blip(8, Point2::new(380.0, 250.0))]);
    let out = fresh(&defend_order(), &s, None);
    assert_eq!(out.report.stage, PlanStage::Engaged);
    assert_eq!(squad(&out, 1).mode, FormationMode::Hold);
    // No target at all and nothing sensed: still a finite plan, no target.
    order.success = SuccessCondition::Reach { region: region() };
    let out = fresh(&order, &world(0), None);
    assert_eq!(squad(&out, 1).target, None);
    assert_eq!(squad(&out, 1).target_state, PlanTargetState::None);
}

#[test]
fn dead_missing_and_duplicate_units_are_dropped() {
    let mut s = world(0);
    s.units[1].active = false; // unit 2
    s.units[3].health = 0.0; // unit 4
    for id in [5, 6] {
        let mut u = own(id, (250.0, 250.0));
        u.active = false;
        s.units.push(u);
    }
    let m = BTreeMap::from([
        (SquadId(1), vec![UnitId(1), UnitId(2), UnitId(99)]),
        (SquadId(2), vec![UnitId(3), UnitId(4), UnitId(1)]),
        (SquadId(3), vec![UnitId(5), UnitId(6)]),
    ]);
    let out = PlatoonPlanner::new().update(&raid_order(1), &s, &m, None);
    assert_eq!(out.directives.len(), 2);
    assert_eq!(directive(&out, 1).assignment.units, vec![UnitId(1)]);
    assert_eq!(directive(&out, 2).assignment.units, vec![UnitId(3)]);
    assert!(out.report.squads.iter().all(|q| q.squad != SquadId(3)));
    // Nobody alive and nobody listed: no directives, no panic.
    let empty = PlatoonPlanner::new().update(&raid_order(1), &s, &BTreeMap::new(), None);
    assert!(empty.directives.is_empty());
}

#[test]
fn surviving_squads_keep_their_roles_through_losses_and_reinforcements() {
    let order = raid_order(1);
    let req = Some(PlatoonPlanKind::Pincer);
    let mut p = PlatoonPlanner::new();
    let s0 = with_contacts(0, vec![seen(7, TARGET_AT)]);
    let first = p.update(&order, &s0, &members(), req);
    let (role1, role2) = (squad(&first, 1).role, squad(&first, 2).role);
    let anchor1 = squad(&first, 1).anchor;
    let anchor2 = squad(&first, 2).anchor;
    assert_ne!(role1, role2);
    // Squad 2 is wiped out: squad 1 keeps role and anchor.
    let mut s = s0.clone();
    s.tick = Tick(10);
    s.units[2].active = false;
    s.units[3].active = false;
    let out = p.update(&order, &s, &members(), req);
    assert_eq!(out.directives.len(), 1);
    assert_eq!(squad(&out, 1).role, role1);
    assert_eq!(squad(&out, 1).anchor, anchor1);
    // Squad 2 comes back reinforced and a third squad arrives.
    let mut s = s0.clone();
    s.tick = Tick(20);
    for id in [5, 11, 12] {
        s.units.push(own(id, (250.0, 250.0)));
    }
    let mut m = members();
    m.get_mut(&SquadId(2)).unwrap().push(UnitId(5));
    m.insert(SquadId(3), vec![UnitId(11), UnitId(12)]);
    let out = p.update(&order, &s, &m, req);
    // The returning squad is now the strongest, yet nobody swaps roles.
    assert_eq!(directive(&out, 2).assignment.units.len(), 3);
    assert_eq!(squad(&out, 1).role, role1);
    assert_eq!(squad(&out, 1).anchor, anchor1);
    assert_eq!(squad(&out, 2).role, role2);
    assert_eq!(squad(&out, 2).anchor, anchor2);
    assert_eq!(squad(&out, 3).role, SquadRole::Fix);
    assert!(!out.changed);
}

#[test]
fn screening_protects_the_asset_instead_of_excluding_a_circle() {
    let asset = ASSET_AT;
    // Threat east of the asset: front squad between asset and threat, the
    // covering squads on either side of the asset.
    let threat = Point2::new(520.0, 250.0);
    let s = with_contacts(0, vec![seen(7, threat)]);
    let screen = |s: &ActorSnapshot| {
        let kind = Some(PlatoonPlanKind::Screen);
        PlatoonPlanner::new().update(&defend_order(), s, &members3(), kind)
    };
    let out = screen(&s);
    assert_eq!(out.report.plan, PlatoonPlanKind::Screen);
    let front = out
        .report
        .squads
        .iter()
        .find(|q| q.role == SquadRole::Screen)
        .expect("front");
    assert!(front.anchor.x > asset.x + 30.0 && front.anchor.x < threat.x);
    assert!((front.anchor.z - asset.z).abs() < 5.0);
    let cover = |role| {
        out.report
            .squads
            .iter()
            .find(|q| q.role == role)
            .expect("cover")
            .anchor
    };
    assert!(cover(SquadRole::CoverLeft).z > asset.z + 20.0);
    assert!(cover(SquadRole::CoverRight).z < asset.z - 20.0);
    for q in &out.report.squads {
        assert!(q.anchor.distance(asset) <= 100.0, "{q:?}");
        assert_eq!(q.target, Some(ASSET));
        assert_eq!(q.target_state, PlanTargetState::ProtectedAsset);
    }
    // Threat west: the screen turns with it.
    let s = with_contacts(0, vec![seen(7, Point2::new(160.0, 250.0))]);
    let out = screen(&s);
    let front = out
        .report
        .squads
        .iter()
        .find(|q| q.role == SquadRole::Screen)
        .unwrap();
    assert!(front.anchor.x < asset.x - 30.0);
    // Even fixed offensive plans stay inside the asset leash, whatever the
    // contact does, and a far unrelated contact does not pull them away.
    let far = with_contacts(0, vec![seen(7, Point2::new(600.0, 250.0))]);
    for kind in PlatoonPlanKind::ALL {
        for s in [&far, &with_contacts(0, vec![])] {
            let out = fresh(&defend_order(), s, Some(kind));
            for q in &out.report.squads {
                assert!(q.anchor.distance(asset) <= 125.0, "{kind:?} {q:?}");
                assert_eq!(q.target, Some(ASSET));
            }
        }
    }
    let out = fresh(&defend_order(), &far, None);
    assert_eq!(out.report.plan, PlatoonPlanKind::Screen);
    assert_eq!(out.report.stage, PlanStage::Screen);
}

#[test]
fn the_screen_only_fights_what_is_inside_its_leash() {
    // A longer-ranged intruder on the asset: charging it is allowed.
    let on_asset = contact(
        7,
        Point2::new(400.0, 250.0),
        Visibility::LineOfSight,
        Some("longfoe"),
    );
    let scr = Some(PlatoonPlanKind::Screen);
    let out = fresh(&defend_order(), &with_contacts(0, vec![on_asset]), scr);
    assert_eq!(out.report.stage, PlanStage::Engaged);
    assert_eq!(squad(&out, 1).mode, FormationMode::Charge);
    assert_eq!(squad(&out, 2).mode, FormationMode::Hold);
    // The same enemy far from the asset is not chased.
    let distant = contact(
        7,
        Point2::new(630.0, 250.0),
        Visibility::LineOfSight,
        Some("longfoe"),
    );
    let out = fresh(&defend_order(), &with_contacts(0, vec![distant]), scr);
    assert_eq!(out.report.stage, PlanStage::Screen);
    assert!(out.directives.iter().all(|d| d.mode == FormationMode::Hold));
    // A weaker intruder on the asset is kited from range.
    let mut s = with_contacts(0, vec![seen(7, Point2::new(400.0, 250.0))]);
    s.profiles.insert("foe".into(), profile(60.0));
    let out = fresh(&defend_order(), &s, scr);
    assert_eq!(squad(&out, 1).mode, FormationMode::Kite);
}

#[test]
fn the_screen_stage_dwells_before_standing_down() {
    let order = defend_order();
    let mut p = PlatoonPlanner::new();
    let scr = Some(PlatoonPlanKind::Screen);
    let quiet = |t| world(t);
    let intruder = |t| with_contacts(t, vec![seen(7, Point2::new(400.0, 250.0))]);
    assert_eq!(
        p.update(&order, &quiet(0), &members(), scr).report.stage,
        PlanStage::Screen
    );
    assert_eq!(
        p.update(&order, &intruder(5), &members(), scr).report.stage,
        PlanStage::Engaged
    );
    for t in [6, 20, 34] {
        let out = p.update(&order, &quiet(t), &members(), scr);
        assert_eq!(out.report.stage, PlanStage::Engaged, "tick {t}");
        assert_eq!(out.report.stage_started, Tick(5));
    }
    assert_eq!(
        p.update(&order, &quiet(35), &members(), scr).report.stage,
        PlanStage::Screen
    );
}

#[test]
fn direct_attack_closes_then_commits_and_never_regresses() {
    let order = raid_order(1);
    let mut p = PlatoonPlanner::new();
    let mut s = with_contacts(0, vec![seen(7, TARGET_AT)]);
    let req = Some(PlatoonPlanKind::Direct);
    let approach = p.update(&order, &s, &members(), req);
    assert_eq!(approach.report.stage, PlanStage::Approach);
    let (lead, support) = (squad(&approach, 1), squad(&approach, 2));
    assert_eq!(lead.role, SquadRole::Spearhead);
    assert_eq!(support.role, SquadRole::Support);
    assert_eq!(lead.anchor, TARGET_AT);
    assert!(support.anchor.x < TARGET_AT.x - 60.0);
    assert_eq!(lead.mode, FormationMode::Charge);
    assert_eq!(support.mode, FormationMode::Hold);
    // The spearhead closes to within 150 of the objective: everyone commits.
    move_units(&mut s, &[1, 2], Point2::new(450.0, 250.0));
    s.tick = Tick(10);
    let commit = p.update(&order, &s, &members(), req);
    assert_eq!(commit.report.stage, PlanStage::Commit);
    assert_eq!(commit.report.stage_started, Tick(10));
    assert_eq!(squad(&commit, 2).mode, FormationMode::Charge);
    assert!(
        squad(&commit, 2).anchor.distance(TARGET_AT) < support.anchor.distance(TARGET_AT) - 40.0
    );
    // Falling back does not undo the commitment.
    move_units(&mut s, &[1, 2], Point2::new(250.0, 250.0));
    s.tick = Tick(20);
    let later = p.update(&order, &s, &members(), req);
    assert_eq!(later.report.stage, PlanStage::Commit);
    assert_eq!(later.report.stage_started, Tick(10));
}

#[test]
fn pincer_stages_on_opposite_flanks_then_commits() {
    let order = raid_order(1);
    let req = Some(PlatoonPlanKind::Pincer);
    let mut p = PlatoonPlanner::new();
    let mut s = with_contacts(0, vec![seen(7, TARGET_AT)]);
    let staging = p.update(&order, &s, &members(), req);
    assert_eq!(staging.report.stage, PlanStage::Staging);
    let (a, b) = (squad(&staging, 1), squad(&staging, 2));
    let (dz_a, dz_b) = (a.anchor.z - TARGET_AT.z, b.anchor.z - TARGET_AT.z);
    assert!(dz_a * dz_b < 0.0, "opposite flanks: {dz_a} {dz_b}");
    assert!(dz_a.abs() >= 80.0 && dz_b.abs() >= 80.0);
    assert!(a.anchor.x < TARGET_AT.x && b.anchor.x < TARGET_AT.x);
    assert_eq!(a.mode, FormationMode::Hold);
    assert_eq!(b.mode, FormationMode::Hold);
    // Not committed while a flank is still out of place...
    move_units(&mut s, &[1, 2], a.anchor);
    s.tick = Tick(10);
    assert_eq!(
        p.update(&order, &s, &members(), req).report.stage,
        PlanStage::Staging
    );
    // ...and committed, from the flanks, once both are in place.
    move_units(&mut s, &[3, 4], b.anchor);
    s.tick = Tick(20);
    let commit = p.update(&order, &s, &members(), req);
    assert_eq!(commit.report.stage, PlanStage::Commit);
    assert_eq!(squad(&commit, 1).mode, FormationMode::Charge);
    assert_eq!(squad(&commit, 2).mode, FormationMode::Charge);
    assert!((squad(&commit, 1).anchor.z - TARGET_AT.z).abs() < dz_a.abs());
    assert!(squad(&commit, 1).anchor.z * squad(&commit, 2).anchor.z != 0.0);
}

#[test]
fn staging_gives_up_waiting_by_timeout_or_deadline_pressure() {
    let req = Some(PlatoonPlanKind::Pincer);
    let s = |t| with_contacts(t, vec![seen(7, TARGET_AT)]);
    let mut p = PlatoonPlanner::new();
    p.update(&raid_order(1), &s(0), &members(), req);
    assert_eq!(
        p.update(&raid_order(1), &s(239), &members(), req)
            .report
            .stage,
        PlanStage::Staging
    );
    assert_eq!(
        p.update(&raid_order(1), &s(240), &members(), req)
            .report
            .stage,
        PlanStage::Commit
    );
    let mut rushed = raid_order(1);
    rushed.deadline = Tick(100);
    assert_eq!(fresh(&rushed, &s(0), req).report.stage, PlanStage::Commit);
}

#[test]
fn an_attack_is_never_a_permanent_hold() {
    let mut p = PlatoonPlanner::new();
    let order = raid_order(1);
    let mut commit_seen = false;
    for tick in (0..=600).step_by(10) {
        let out = p.update(&order, &world(tick), &members(), None);
        assert_eq!(out.report.plan, PlatoonPlanKind::Direct, "tick {tick}");
        assert_eq!(squad(&out, 1).mode, FormationMode::Charge, "tick {tick}");
        if out.report.stage == PlanStage::Commit {
            commit_seen = true;
            assert!(
                out.directives
                    .iter()
                    .all(|d| d.mode == FormationMode::Charge)
            );
        }
    }
    assert!(commit_seen);
}

#[test]
fn a_weak_force_regroups_only_with_authority_and_enemies_in_sight() {
    let seen_target = |t, hurt: bool| {
        let mut s = with_contacts(t, vec![seen(7, TARGET_AT)]);
        if hurt {
            s.units[0].active = false;
            s.units[1].active = false;
            s.units[3].active = false;
            s.units[2].health = 20.0;
        }
        s
    };
    // Without EmergencyRetreat the lone surviving squad just attacks.
    for (order, expect) in [
        (with_retreat(raid_order(1)), PlatoonPlanKind::Regroup),
        (raid_order(1), PlatoonPlanKind::Direct),
    ] {
        let mut p = PlatoonPlanner::new();
        let first = p.update(&order, &seen_target(0, false), &members(), None);
        assert_eq!(first.report.plan, PlatoonPlanKind::Pincer);
        let held = p.update(&order, &seen_target(30, true), &members(), None);
        assert_eq!(held.report.plan, PlatoonPlanKind::Pincer);
        let out = p.update(&order, &seen_target(60, true), &members(), None);
        assert_eq!(out.report.plan, expect);
    }
    // Weak but nothing sensed: carry on, do not hide.
    let order = with_retreat(raid_order(1));
    let mut p = PlatoonPlanner::new();
    p.update(&order, &seen_target(0, false), &members(), None);
    let mut quiet = seen_target(60, true);
    quiet.contacts.clear();
    assert_ne!(
        p.update(&order, &quiet, &members(), None).report.plan,
        PlatoonPlanKind::Regroup
    );
}

#[test]
fn held_anchors_do_not_jitter_with_every_tick() {
    // Static inputs: not one anchor change before the stage changes.
    for kind in [
        PlatoonPlanKind::Direct,
        PlatoonPlanKind::Pincer,
        PlatoonPlanKind::Screen,
    ] {
        let mut p = PlatoonPlanner::new();
        let s = with_contacts(0, vec![seen(7, TARGET_AT)]);
        let first = p.update(&raid_order(1), &s, &members(), Some(kind));
        let anchors: Vec<_> = first
            .directives
            .iter()
            .map(|d| d.assignment.anchor)
            .collect();
        for tick in 1..200 {
            let mut s = s.clone();
            s.tick = Tick(tick);
            let out = p.update(&raid_order(1), &s, &members(), Some(kind));
            let now: Vec<_> = out.directives.iter().map(|d| d.assignment.anchor).collect();
            assert_eq!(now, anchors, "{kind:?} tick {tick}");
        }
    }
    // A target creeping 0.5 per tick for 150 ticks moves the anchors in a
    // few steps, not 150.
    let mut p = PlatoonPlanner::new();
    let mut last = None;
    let mut changes = 0;
    for tick in 0..150 {
        let at = Point2::new(TARGET_AT.x, TARGET_AT.z + 0.5 * tick as f32);
        let s = with_contacts(tick, vec![seen(7, at)]);
        let out = p.update(
            &raid_order(1),
            &s,
            &members(),
            Some(PlatoonPlanKind::Direct),
        );
        let anchor = directive(&out, 1).assignment.anchor;
        if last.is_some_and(|l| l != anchor) {
            changes += 1;
        }
        last = Some(anchor);
    }
    assert!((1..=2).contains(&changes), "{changes} anchor changes");
}

#[test]
fn the_same_inputs_give_the_same_outputs_and_planners_are_isolated() {
    fn script(p: &mut PlatoonPlanner, order: &MissionOrder, tick: u64) -> PlatoonPlanOutput {
        let at = Point2::new(560.0 - tick as f32 * 0.4, 250.0 + tick as f32 * 0.2);
        let mut s = with_contacts(tick, vec![seen(7, at)]);
        if tick > 120 {
            s.units[0].health = 30.0;
        }
        p.update(order, &s, &members(), None)
    }
    let order = raid_order(1);
    let solo: Vec<_> = {
        let mut p = PlatoonPlanner::new();
        (0..300)
            .step_by(7)
            .map(|t| script(&mut p, &order, t))
            .collect()
    };
    let mut a = PlatoonPlanner::new();
    let mut b = PlatoonPlanner::new();
    let other = defend_order();
    for (i, t) in (0..300).step_by(7).enumerate() {
        assert_eq!(script(&mut a, &order, t), solo[i], "tick {t}");
        script(&mut b, &other, t); // never influences `a`
    }
}

#[test]
fn authority_and_finite_bounded_anchors_hold_for_every_plan() {
    let weird = vec![
        seen(7, Point2::new(5000.0, -300.0)),
        seen(8, Point2::new(f32::NAN, 10.0)),
    ];
    let regions = [
        (Point2::new(400.0, 250.0), 250.0),
        (Point2::new(400.0, 250.0), 20.0),
        (Point2::new(400.0, 250.0), 0.0),
        (Point2::new(30.0, 30.0), 100.0),
        (Point2::new(1000.0, 500.0), 150.0),
    ];
    for (center, radius) in regions {
        for base in [raid_order(1), defend_order(), hold_order()] {
            let mut order = base;
            order.region = Region { center, radius };
            order.rally = center;
            for kind in PlatoonPlanKind::ALL {
                for contacts in [weird.clone(), vec![seen(7, TARGET_AT)], vec![]] {
                    let mut s = with_contacts(5, contacts);
                    s.units.iter_mut().for_each(|u| {
                        if u.id.0 < 5 {
                            u.position = center;
                        }
                    });
                    let out = fresh(&order, &s, Some(kind));
                    for d in &out.directives {
                        let a = d.assignment.anchor;
                        assert!(a.finite(), "{kind:?} {a:?}");
                        assert!(
                            order.region.contains(a),
                            "{kind:?} {a:?} {center:?} {radius}"
                        );
                        assert!((0.0..=MAP.x).contains(&a.x) && (0.0..=MAP.z).contains(&a.z));
                        assert_eq!(d.assignment.region, order.region);
                        assert_eq!(d.assignment.deadline, order.deadline);
                    }
                }
            }
        }
    }
    // A broken region yields no directives rather than a panic.
    let mut bad = raid_order(1);
    bad.region.radius = f32::NAN;
    assert!(fresh(&bad, &world(0), None).directives.is_empty());
}

#[test]
fn deviations_gate_repositioning_formation_changes_and_retreat() {
    let s = with_contacts(0, vec![seen(7, TARGET_AT)]);
    let mut order = raid_order(1);
    order.deviations = vec![PermittedDeviation::ChangeFormation];
    let out = fresh(&order, &s, Some(PlatoonPlanKind::Pincer));
    // No Reposition: the order's own per-squad anchors, nothing flanking.
    assert_eq!(squad(&out, 1).anchor, CENTER);
    assert_eq!(
        squad(&out, 2).anchor,
        Point2::new(CENTER.x, CENTER.z + 40.0)
    );
    assert!(out.directives.iter().all(|d| !d.assignment.may_retreat));
    order.deviations = vec![PermittedDeviation::Reposition];
    let out = fresh(&order, &s, Some(PlatoonPlanKind::Pincer));
    // No ChangeFormation: the order's default mode, not the plan's.
    assert!(
        out.directives
            .iter()
            .all(|d| d.mode == FormationMode::Charge)
    );
    assert_ne!(squad(&out, 1).anchor, CENTER);
    let out = fresh(
        &with_retreat(raid_order(1)),
        &s,
        Some(PlatoonPlanKind::Direct),
    );
    assert!(out.directives.iter().all(|d| d.assignment.may_retreat));
    // The planner neither adds nor drops authority fields.
    let d = &out.directives[0].assignment;
    let o = with_retreat(raid_order(1));
    assert_eq!(
        (d.key, d.kind, d.rally, d.expires),
        (o.key(), o.kind, o.rally, o.expires)
    );
}

#[test]
fn losing_the_asset_assembles_once_and_stays_assembled() {
    let mut p = PlatoonPlanner::new();
    let mut lost = world(10);
    lost.units.retain(|u| u.id != ASSET);
    let out = p.update(&defend_order(), &lost, &members(), None);
    assert_eq!(out.report.stage, PlanStage::Assemble);
    assert_eq!(squad(&out, 1).target_state, PlanTargetState::None);
    let anchors: Vec<_> = out.report.squads.iter().map(|q| q.anchor).collect();
    for q in &out.report.squads {
        move_units(&mut lost, &[1, 2, 3, 4], q.anchor);
    }
    lost.tick = Tick(20);
    let there = p.update(&defend_order(), &lost, &members(), None);
    assert_eq!(there.report.stage, PlanStage::Assembled);
    lost.tick = Tick(21);
    let later = p.update(&defend_order(), &lost, &members(), None);
    assert_eq!(later.report.stage, PlanStage::Assembled);
    assert_eq!(later.report.stage_started, Tick(20));
    let after: Vec<_> = later.report.squads.iter().map(|q| q.anchor).collect();
    assert_eq!(after, anchors);
}

#[test]
fn raid_with_rally_at_target_makes_regroup_assemble_at_objective() {
    let mut order = with_retreat(raid_order(1));
    order.rally = TARGET_AT;
    let mut s = with_contacts(0, vec![seen(7, TARGET_AT)]);
    // Force weak state after an initial update so the heuristic selects Regroup.
    let mut p = PlatoonPlanner::new();
    let initial = p.update(&order, &s, &members(), None);
    assert_eq!(initial.report.plan, PlatoonPlanKind::Pincer);

    s.tick = Tick(60);
    s.units[0].active = false;
    s.units[1].active = false;
    s.units[3].active = false;
    s.units[2].health = 20.0;
    let regroup = p.update(&order, &s, &members(), None);
    assert_eq!(regroup.report.plan, PlatoonPlanKind::Regroup);
    assert_eq!(regroup.report.stage, PlanStage::Assemble);
    assert_eq!(squad(&regroup, 2).role, SquadRole::Assemble);
    assert_eq!(squad(&regroup, 2).mode, FormationMode::Hold);
    assert!(squad(&regroup, 2).anchor.distance(TARGET_AT) < 1.0);

    // Explicit Regroup request on a single squad produces the same target-bound Hold anchor.
    let single = BTreeMap::from([(SquadId(1), vec![UnitId(1)])]);
    let forced = PlatoonPlanner::new().update(
        &order,
        &with_contacts(0, vec![seen(7, TARGET_AT)]),
        &single,
        Some(PlatoonPlanKind::Regroup),
    );
    assert_eq!(forced.report.plan, PlatoonPlanKind::Regroup);
    assert_eq!(squad(&forced, 1).role, SquadRole::Assemble);
    assert_eq!(squad(&forced, 1).mode, FormationMode::Hold);
    assert!(squad(&forced, 1).anchor.distance(TARGET_AT) < 1.0);
}
