//! Pure runtime checks: formation authority must survive final command adapters.
use super::*;
use crate::combat_positioning::CombatPositioner;

const SITE: Point2 = Point2 { x: 2048., z: 2048. };

fn at(distance: f32) -> Point2 {
    Point2::new(SITE.x + distance, SITE.z)
}

fn unit(id: u64, distance: f32, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: if role == UnitRole::Combat {
            "guard"
        } else {
            "factory"
        }
        .into(),
        position: at(distance),
        health: 100.,
        max_health: 100.,
        active: true,
        role,
        range: if role == UnitRole::Combat { 60. } else { 0. },
        speed: if role == UnitRole::Combat { 50. } else { 0. },
    }
}

fn collision_fixture() -> (ActorSnapshot, MissionOrder) {
    let mut snapshot = ActorSnapshot::empty(0, Tick(100), Point2::new(4096., 4096.));
    snapshot.units = vec![
        unit(1, 401., UnitRole::Combat),
        unit(90, 300., UnitRole::Factory),
    ];
    snapshot.contacts.push(Contact {
        id: UnitId(8),
        position: at(400.),
        identity: Some("weak".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 10.,
    });
    for (name, role, range, speed) in [
        ("weak", UnitRole::Combat, 20., 30.),
        ("guard", UnitRole::Combat, 60., 50.),
        ("factory", UnitRole::Factory, 0., 0.),
    ] {
        snapshot.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                health: 100.,
                cost: ResourceAmount::default(),
                build_time: 1.,
                build_power: 0.,
                speed,
                range,
                damage: if role == UnitRole::Combat { 5. } else { 0. },
                role,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 16.,
                    ..Default::default()
                },
            },
        );
    }
    let mut order = MissionOrder::new(
        MissionId(4),
        1,
        MissionKind::Hold,
        Tick(0),
        Tick(8000),
        Region {
            center: SITE,
            radius: 5792.,
        },
    );
    order.rally = SITE;
    order.success = SuccessCondition::OccupyUntil {
        region: Region {
            center: SITE,
            radius: 320.,
        },
        tick: Tick(8000),
    };
    (snapshot, order)
}

fn subordinate(
    snapshot: &ActorSnapshot,
    order: MissionOrder,
    config: BotConfig,
) -> (HierarchyBot, Roster, u64) {
    let binding = PlatoonBinding {
        assigned: BTreeSet::from([UnitId(1)]),
        blocked: BTreeSet::new(),
        members: BTreeMap::from([(SquadId(1), vec![UnitId(1)])]),
        owners: BTreeMap::from([(SquadId(1), ControllerId(11))]),
        scout_owner: ControllerId(1025),
    };
    let bot = HierarchyBot::subordinate(config, binding, order, snapshot, false).unwrap();
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
        .unwrap();
    (bot, roster, 0)
}

fn add_terrain(snapshot: &mut ActorSnapshot) {
    use crate::terrain::{ElevationGrid, MovementLayer, TerrainKnowledge};
    snapshot.known_terrain = Some(std::sync::Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 4096.,
            step_z: 4096.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 64,
            rows: 64,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 4096],
        }],
        metal_nodes: vec![],
    }));
    snapshot
        .own_movement_classes
        .insert(UnitId(1), "BOT".into());
    snapshot
        .profiles
        .get_mut("guard")
        .unwrap()
        .combat
        .ground_movement = true;
}

fn assert_scoped_commands(step: &BotStep, radius: f32) {
    for proposal in &step.commands {
        if let CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(point),
            target,
            pursuit,
        } = &proposal.command
        {
            assert!(
                point.distance(SITE) <= radius,
                "final issued destination {point:?} escaped scope{radius}"
            );
            assert_eq!(*target, None, "movement must retain automatic targeting");
            assert!(!pursuit, "movement must not authorize pursuit");
            assert_eq!(proposal.owner, ControllerId(11));
            assert_eq!(proposal.epoch, 1);
        }
    }
}

#[test]
fn guard_scope_survives_runtime_spacing() {
    let (snapshot, order) = collision_fixture();
    let (mut bot, mut roster, mut next) = subordinate(
        &snapshot,
        order,
        BotConfig {
            platoon_policy: PlatoonPolicy::Coordinated,
            ..Default::default()
        },
    );
    let step = bot
        .step_subordinate(
            &snapshot,
            &AdapterFeedback::default(),
            &mut roster,
            &mut next,
            false,
        )
        .unwrap();
    let destination = step
        .commands
        .iter()
        .find_map(|proposal| match proposal.command {
            CoreCommand::CombatIntent {
                unit: UnitId(1),
                destination,
                ..
            } => destination,
            _ => None,
        })
        .expect("a useful guard destination after spacing");
    assert!(
        destination.distance(SITE) <= 410.,
        "final issued destination {destination:?} escaped occupation scope410; commands {:?}",
        step.commands
    );
    assert_scoped_commands(&step, 410.);
}

#[test]
fn guard_scope_survives_runtime_routing_and_rejects_an_outward_detour() {
    let (mut snapshot, order) = collision_fixture();
    add_terrain(&mut snapshot);
    let (mut bot, mut roster, mut next) = subordinate(
        &snapshot,
        order,
        BotConfig {
            platoon_policy: PlatoonPolicy::Coordinated,
            terrain_navigation: TerrainNavigation::Shortest,
            ..Default::default()
        },
    );
    let step = bot
        .step_subordinate(
            &snapshot,
            &AdapterFeedback::default(),
            &mut roster,
            &mut next,
            false,
        )
        .unwrap();
    assert_scoped_commands(&step, 410.);
    let guard = &bot.combat_positioner.navigation_guards()[&UnitId(1)];
    assert_eq!(guard.movement_limit, Some((SITE, 410.)));
    // Both endpoints are legal but the proposed intermediate waypoint is not.
    assert!(!guard.allows_path(at(401.), &[at(450.), at(300.)]));
    let report = step
        .decision
        .events
        .iter()
        .find(|e| e.event == "terrain_navigation")
        .expect("runtime must actually invoke terrain route processing");
    let detail: serde_json::Value = serde_json::from_str(&report.detail).unwrap();
    assert!(
        !detail["entries"].as_array().unwrap().is_empty(),
        "{detail}"
    );
    for entry in detail["entries"].as_array().unwrap() {
        if !entry["waypoint"].is_null() {
            let point: Point2 = serde_json::from_value(entry["waypoint"].clone()).unwrap();
            assert!(point.distance(SITE) <= 410., "{detail}");
        }
    }
}

#[test]
fn guard_scope_survives_repeated_runtime_boundary_approaches_and_distant_contacts() {
    for navigation in [TerrainNavigation::Off, TerrainNavigation::Shortest] {
        let (mut snapshot, order) = collision_fixture();
        add_terrain(&mut snapshot);
        let (mut bot, mut roster, mut next) = subordinate(
            &snapshot,
            order,
            BotConfig {
                platoon_policy: PlatoonPolicy::Coordinated,
                terrain_navigation: navigation,
                ..Default::default()
            },
        );
        let mut issued = 0;
        for turn in 0..24 {
            let angle = (turn % 8) as f32 * std::f32::consts::FRAC_PI_4;
            let point = |distance: f32| {
                Point2::new(
                    SITE.x + angle.cos() * distance,
                    SITE.z + angle.sin() * distance,
                )
            };
            // Every sample is an actual platoon/execution cadence, including
            // the persistent calls after initial registration.
            snapshot.tick = Tick(102 + 6 * turn);
            snapshot.units[0].position = point(401.);
            snapshot.units[1].position = point(300.);
            snapshot.contacts[0].position = point(if turn % 3 == 2 { 405. } else { 400. });
            if snapshot.contacts.len() == 1 {
                let mut distant = snapshot.contacts[0].clone();
                distant.id = UnitId(7);
                distant.position = Point2::new(861., 951.);
                snapshot.contacts.push(distant);
            }
            let step = bot
                .step_subordinate(
                    &snapshot,
                    &AdapterFeedback::default(),
                    &mut roster,
                    &mut next,
                    false,
                )
                .unwrap();
            assert_scoped_commands(&step, 410.);
            issued += step.commands.len();
            assert_eq!(roster.token(UnitId(1)).unwrap().owner, ControllerId(11));
            assert_eq!(roster.token(UnitId(1)).unwrap().epoch, 1);
        }
        assert!(issued >= 8, "the guarded runtime must remain active");
    }
}

#[test]
fn guard_scope_is_released_when_a_new_revision_authorizes_a_raid() {
    let (mut snapshot, mut order) = collision_fixture();
    add_terrain(&mut snapshot);
    let (mut bot, mut roster, mut next) = subordinate(
        &snapshot,
        order.clone(),
        BotConfig {
            platoon_policy: PlatoonPolicy::Coordinated,
            terrain_navigation: TerrainNavigation::Shortest,
            ..Default::default()
        },
    );
    bot.step_subordinate(
        &snapshot,
        &AdapterFeedback::default(),
        &mut roster,
        &mut next,
        false,
    )
    .unwrap();
    assert_eq!(
        bot.combat_positioner.navigation_guards()[&UnitId(1)].movement_limit,
        Some((SITE, 410.))
    );
    snapshot.tick = Tick(102);
    snapshot.contacts[0].position = at(900.);
    order.revision = 2;
    order.kind = MissionKind::Raid;
    order.target = Some(UnitId(8));
    order.success = SuccessCondition::Destroy { target: UnitId(8) };
    bot.book.set_legal_targets(&snapshot);
    assert_eq!(
        bot.book.apply(order, snapshot.tick).result,
        AckResult::Accepted
    );
    let step = bot
        .step_subordinate(
            &snapshot,
            &AdapterFeedback::default(),
            &mut roster,
            &mut next,
            false,
        )
        .unwrap();
    assert_eq!(
        bot.combat_positioner.navigation_guards()[&UnitId(1)].movement_limit,
        None,
        "the previous occupation scope must not survive the new assignment"
    );
    assert!(
        step.commands.iter().any(|p| matches!(p.command,
        CoreCommand::CombatIntent { destination: Some(point), .. } if point.distance(SITE) > 410.)),
        "a newly authorized raid must be able to move beyond the former scope: {:?}",
        step.commands
    );
}

#[test]
fn narrowed_scope_is_per_unit_and_does_not_restrict_a_broad_peer() {
    let (mut snapshot, order) = collision_fixture();
    snapshot.units.push(unit(2, 800., UnitRole::Combat));
    let mut positioner = CombatPositioner::default();
    positioner.configure_navigation_guards(true);
    positioner.set_assignment_limits(BTreeMap::from([(
        UnitId(1),
        Region {
            center: SITE,
            radius: 410.,
        },
    )]));
    let proposals = [(1, 378.), (2, 900.)]
        .into_iter()
        .map(|(id, distance)| CommandProposal {
            id: ProposalId(id),
            owner: ControllerId(11),
            epoch: 1,
            mission: Some(order.key()),
            valid_until: order.expires,
            command: CoreCommand::CombatIntent {
                unit: UnitId(id),
                destination: Some(at(distance)),
                target: None,
                pursuit: false,
            },
        })
        .collect();
    let (commands, report) = positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(
        report
            .unwrap()
            .stations
            .iter()
            .any(|(id, point)| *id == UnitId(1) && point.distance(SITE) <= 410.)
    );
    assert!(commands.iter().any(|p| matches!(p.command,
        CoreCommand::CombatIntent { unit: UnitId(2), destination: Some(point), .. } if point == at(900.))),
        "broad peer must retain its own authority: {commands:?}");
    assert_eq!(
        positioner.navigation_guards()[&UnitId(2)].movement_limit,
        None
    );
}

#[test]
fn guard_regroup_transit_retains_broad_authority_and_historical_navigation_is_rejected() {
    let (mut snapshot, order) = collision_fixture();
    add_terrain(&mut snapshot);
    snapshot.contacts.clear();
    let (mut bot, mut roster, mut next) = subordinate(
        &snapshot,
        order,
        BotConfig {
            platoon_policy: PlatoonPolicy::Regroup,
            terrain_navigation: TerrainNavigation::Shortest,
            ..Default::default()
        },
    );
    bot.step_subordinate(
        &snapshot,
        &AdapterFeedback::default(),
        &mut roster,
        &mut next,
        false,
    )
    .unwrap();
    assert_eq!(
        bot.combat_positioner.navigation_guards()[&UnitId(1)].movement_limit,
        None
    );
    assert!(
        HierarchyBot::new(BotConfig {
            platoon_policy: PlatoonPolicy::Coordinated,
            combat_execution: CombatExecution::Historical,
            terrain_navigation: TerrainNavigation::Shortest,
            ..Default::default()
        })
        .is_err(),
        "terrain replacement requires the coordinated positioner"
    );
}

#[test]
fn guard_scope_recovers_an_already_outside_guard_and_historical_execution_stays_bounded() {
    for execution in [CombatExecution::Coordinated, CombatExecution::Historical] {
        let (mut snapshot, order) = collision_fixture();
        snapshot.units[0].position = at(450.);
        let (mut bot, mut roster, mut next) = subordinate(
            &snapshot,
            order,
            BotConfig {
                platoon_policy: PlatoonPolicy::Coordinated,
                combat_execution: execution,
                ..Default::default()
            },
        );
        let step = bot
            .step_subordinate(
                &snapshot,
                &AdapterFeedback::default(),
                &mut roster,
                &mut next,
                false,
            )
            .unwrap();
        assert_scoped_commands(&step, 410.);
        assert!(
            step.commands.iter().any(|p| matches!(
                p.command,
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                }
            )),
            "an outside guard must retain an inward recovery destination"
        );
    }
}

#[test]
fn ingress_witness_event_is_emitted_only_when_captured_and_changes_nothing_else() {
    let mut observed = vec![];
    for capture in [false, true] {
        let (mut snapshot, order) = collision_fixture();
        add_terrain(&mut snapshot);
        let (mut bot, mut roster, mut next) = subordinate(
            &snapshot,
            order,
            BotConfig {
                platoon_policy: PlatoonPolicy::Coordinated,
                terrain_navigation: TerrainNavigation::Shortest,
                ingress_witness_capture: capture,
                ..Default::default()
            },
        );
        let step = bot
            .step_subordinate(&snapshot, &AdapterFeedback::default(), &mut roster, &mut next, false)
            .unwrap();
        let witness: Vec<_> = step.decision.events.iter().filter(|e| e.event == "ingress_witness").collect();
        assert_eq!(witness.len(), usize::from(capture));
        if let Some(event) = witness.first() {
            let detail: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
            assert_eq!(detail["schema"], 1);
            assert_eq!(detail["entry"], "evaluated");
            let w = &detail["witnesses"][0];
            assert!(w["unit"].is_string(), "runtime stringifies unit ids: {w}");
            for key in ["owner", "epoch", "mission", "tick", "decision", "eligibility", "parent_authority"] {
                assert!(!w[key].is_null(), "{key}: {w}");
            }
        }
        let others: Vec<_> = step.decision.events.iter().filter(|e| e.event != "ingress_witness").map(|e| (e.event.clone(), e.detail.clone())).collect();
        observed.push((others, serde_json::to_string(&step.decision.issued).unwrap()));
    }
    assert_eq!(observed[0], observed[1]);
}

