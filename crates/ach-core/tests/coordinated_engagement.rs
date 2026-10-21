use ach_core::brains::platoon_plan::{PlanStage, PlatoonPlanKind, PlatoonPlanner};
use ach_core::*;
use std::collections::BTreeMap;

const FACTORY: UnitId = UnitId(90);
const ENEMY: UnitId = UnitId(91);

fn fixture() -> (MissionOrder, ActorSnapshot, BTreeMap<SquadId, Vec<UnitId>>) {
    let region = Region {
        center: Point2::new(600.0, 400.0),
        radius: 700.0,
    };
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(1200),
        region,
    );
    order.target = Some(FACTORY);
    order.success = SuccessCondition::Destroy { target: FACTORY };
    order.rally = Point2::new(100.0, 400.0);
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1400.0, 800.0));
    for (id, x, z, range) in [
        (1, 300.0, 350.0, 180.0),
        (2, 310.0, 450.0, 180.0),
        (3, 200.0, 400.0, 710.0),
        (4, 900.0, 400.0, 140.0),
    ] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "own".into(),
            position: Point2::new(x, z),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range,
            speed: 60.0,
        });
    }
    for (name, role, range) in [
        ("factory", UnitRole::Factory, 0.0),
        ("enemy", UnitRole::Combat, 325.0),
    ] {
        s.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                health: 100.0,
                cost: ResourceAmount::default(),
                build_time: 1.0,
                build_power: 0.0,
                speed: if role == UnitRole::Factory { 0.0 } else { 30.0 },
                range,
                damage: 10.0,
                role,
                build_options: vec![],
                combat: Default::default(),
            },
        );
    }
    for (id, x, name) in [(FACTORY, 1000.0, "factory"), (ENEMY, 650.0, "enemy")] {
        s.contacts.push(Contact {
            id,
            position: Point2::new(x, 400.0),
            identity: Some(name.into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    (
        order,
        s,
        BTreeMap::from([
            (SquadId(1), vec![UnitId(1), UnitId(2)]),
            (SquadId(2), vec![UnitId(3), UnitId(4)]),
        ]),
    )
}

#[test]
fn contact_engaging_one_member_commits_all_squads_to_shared_combat_focus() {
    let (o, s, members) = fixture();
    for plan in [PlatoonPlanKind::Direct, PlatoonPlanKind::Pincer] {
        let out = PlatoonPlanner::default().update(&o, &s, &members, Some(plan));
        assert_eq!(out.report.stage, PlanStage::Engaged);
        assert!(
            out.directives
                .iter()
                .all(|d| d.assignment.target == Some(ENEMY))
        );
        assert!(
            out.directives.iter().all(|d| d.mode != FormationMode::Kite),
            "engagement must not order every role to retreat radially"
        );
        assert!(
            out.directives
                .iter()
                .any(|d| d.mode == FormationMode::Encircle)
        );
        assert_eq!(
            o.target,
            Some(FACTORY),
            "combat focus must not revise the mission objective"
        );
    }
}

#[test]
fn engagement_releases_stale_contacts_and_obeys_lifecycle_and_authority() {
    let (o, mut s, members) = fixture();
    let mut planner = PlatoonPlanner::default();
    assert_eq!(
        planner
            .update(&o, &s, &members, Some(PlatoonPlanKind::Direct))
            .report
            .stage,
        PlanStage::Engaged
    );
    s.tick = Tick(6);
    s.contacts
        .iter_mut()
        .find(|c| c.id == ENEMY)
        .unwrap()
        .visibility = Visibility::Remembered;
    let out = planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    assert_ne!(out.report.stage, PlanStage::Engaged);
    assert!(
        out.directives
            .iter()
            .all(|d| d.assignment.target == Some(FACTORY))
    );
    s.contacts
        .iter_mut()
        .find(|c| c.id == ENEMY)
        .unwrap()
        .visibility = Visibility::LineOfSight;
    let mut restricted = o.clone();
    restricted
        .deviations
        .retain(|d| *d != PermittedDeviation::Reposition);
    assert_ne!(
        PlatoonPlanner::default()
            .update(&restricted, &s, &members, Some(PlatoonPlanKind::Direct))
            .report
            .stage,
        PlanStage::Engaged
    );
    assert_ne!(
        PlatoonPlanner::default()
            .update(&o, &s, &members, Some(PlatoonPlanKind::Regroup))
            .report
            .stage,
        PlanStage::Engaged
    );
    s.tick = o.deadline;
    assert_eq!(
        planner
            .update(&o, &s, &members, Some(PlatoonPlanKind::Direct))
            .report
            .stage,
        PlanStage::Expired
    );
}

#[test]
fn runtime_closes_to_shared_enemy_using_individual_ranges_without_assault_detours() {
    let (o, s, _) = fixture();
    let mut bot = HierarchyBot::new(BotConfig {
        mission: o.kind,
        target: o.target,
        region: o.region,
        rally: o.rally,
        deadline: o.deadline,
        expires: o.expires,
        platoon_policy: PlatoonPolicy::Direct,
        ..Default::default()
    })
    .unwrap();
    let step = bot.step(&s, &AdapterFeedback::default()).unwrap();
    let enemy = s.contacts.iter().find(|c| c.id == ENEMY).unwrap();
    assert!(
        !step
            .decision
            .events
            .iter()
            .any(|e| e.event == "assault_navigation")
    );
    for u in &s.units {
        let command = step
            .commands
            .iter()
            .find(|p| p.command.unit() == u.id)
            .expect("all members receive movement");
        let CoreCommand::CombatIntent {
            destination: Some(at),
            target: None,
            pursuit: false,
            ..
        } = command.command
        else {
            panic!("bounded automatic-fire movement")
        };
        assert!(
            at.distance(enemy.position) <= u.range,
            "{} must reach its firing range",
            u.id.0
        );
        assert!(
            at.distance(enemy.position) >= u.range * 0.75,
            "preserve artillery standoff"
        );
        assert!(o.region.contains(at));
    }
}

#[test]
fn unknown_remote_or_outside_authority_contacts_do_not_start_combat_focus() {
    let (o, s, members) = fixture();
    for variant in 0..3 {
        let mut s = s.clone();
        let enemy = s.contacts.iter_mut().find(|c| c.id == ENEMY).unwrap();
        match variant {
            0 => enemy.identity = None,
            1 => enemy.position = Point2::new(1180.0, 700.0),
            _ => enemy.position = Point2::new(0.0, 0.0),
        }
        let out = PlatoonPlanner::default().update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
        assert_ne!(out.report.stage, PlanStage::Engaged);
    }
}

#[test]
fn known_stationary_objective_retains_search_position_without_live_target_claim() {
    let (o, mut s, members) = fixture();
    let mut planner = PlatoonPlanner::default();
    planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    s.tick = Tick(6);
    for c in &mut s.contacts {
        c.visibility = Visibility::Remembered;
    }
    // Ignore arbitrary ghost position updates: search only the position that
    // this mission actually observed while the known stationary asset was live.
    s.contacts
        .iter_mut()
        .find(|c| c.id == FACTORY)
        .unwrap()
        .position
        .x = 100.0;
    let out = planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    assert!(out.directives.iter().all(|d| d.assignment.anchor.x > 850.0));
    assert!(
        out.report
            .squads
            .iter()
            .all(|sq| sq.target_state == ach_core::brains::platoon_plan::PlanTargetState::Hidden)
    );
    assert!(
        out.directives
            .iter()
            .all(|d| d.assignment.target == Some(FACTORY))
    );
    let mut revised = o.clone();
    revised.revision += 1;
    let reset = planner.update(&revised, &s, &members, Some(PlatoonPlanKind::Direct));
    assert!(
        reset
            .directives
            .iter()
            .all(|d| d.assignment.anchor.x < 850.0)
    );
}

#[test]
fn main_force_threat_can_replace_a_distant_scout_engagement_without_near_tie_flapping() {
    let (o, mut s, members) = fixture();
    s.contacts
        .iter_mut()
        .find(|c| c.id == ENEMY)
        .unwrap()
        .position
        .x = 950.0;
    let mut planner = PlatoonPlanner::default();
    let first = planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    assert_eq!(first.directives[0].assignment.target, Some(ENEMY));
    let mut near = s.contacts.iter().find(|c| c.id == ENEMY).unwrap().clone();
    near.id = UnitId(92);
    near.position.x = 500.0;
    s.contacts.push(near);
    s.tick = Tick(6);
    let out = planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    assert!(
        out.directives
            .iter()
            .all(|d| d.assignment.target == Some(UnitId(92)))
    );
    // A small improvement in group distance is insufficient to switch back.
    s.contacts
        .iter_mut()
        .find(|c| c.id == ENEMY)
        .unwrap()
        .position
        .x = 495.0;
    s.tick = Tick(12);
    let held = planner.update(&o, &s, &members, Some(PlatoonPlanKind::Direct));
    assert!(
        held.directives
            .iter()
            .all(|d| d.assignment.target == Some(UnitId(92)))
    );
}

#[test]
fn legacy_defense_cannot_chase_remote_contacts_with_aggressive_selectors() {
    let (o, mut s, _) = fixture();
    s.contacts.retain(|c| c.id != FACTORY);
    s.contacts[0].position.x = 100.0;
    s.profiles.get_mut("enemy").unwrap().range = 1000.0;
    let mut factory = s.units[0].clone();
    factory.id = FACTORY;
    factory.definition = "factory".into();
    factory.position = Point2::new(1000.0, 400.0);
    factory.role = UnitRole::Factory;
    factory.range = 0.0;
    factory.speed = 0.0;
    s.units.push(factory);
    for selector in [
        SelectorPolicy::Charge,
        SelectorPolicy::Kite,
        SelectorPolicy::Tactical,
        SelectorPolicy::Orbit,
        SelectorPolicy::Encircle,
    ] {
        for execution in [CombatExecution::Historical, CombatExecution::Coordinated] {
            let mut bot = HierarchyBot::new(BotConfig {
                mission: MissionKind::Defend,
                target: Some(FACTORY),
                region: o.region,
                rally: o.rally,
                deadline: o.deadline,
                expires: o.expires,
                selector,
                combat_execution: execution,
                ..Default::default()
            })
            .unwrap();
            let step = bot.step(&s, &AdapterFeedback::default()).unwrap();
            let destinations: Vec<_> = step
                .commands
                .iter()
                .filter_map(|p| match p.command {
                    CoreCommand::CombatIntent {
                        destination: Some(at),
                        ..
                    } => Some(at),
                    _ => None,
                })
                .collect();
            assert!(!destinations.is_empty());
            if execution == CombatExecution::Coordinated {
                assert!(
                    destinations
                        .iter()
                        .all(|at| at.distance(Point2::new(1000.0, 400.0)) <= 480.01),
                    "{selector:?} must keep asset protection authority"
                );
                assert!(destinations.iter().all(|at| o.region.contains(*at)));
            } else {
                assert!(
                    destinations
                        .iter()
                        .any(|at| at.distance(Point2::new(1000.0, 400.0)) > 480.0),
                    "preserve historical selector comparison"
                );
            }
        }
    }
}
