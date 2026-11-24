use ach_core::{terrain::*, terrain_navigation::*, *};
use std::{collections::BTreeSet, sync::Arc};

fn setup() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(10), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(160., 384.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 80.,
        speed: 60.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 60.,
            range: 80.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    let mut order = MissionOrder::new(
        MissionId(10),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(512., 384.),
            radius: 800.,
        },
    );
    order.deadline = Tick(2900);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let command = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(2999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(864., 384.)),
            target: None,
            pursuit: false,
        },
    };
    (s, order, roster, command)
}
fn destination(p: &CommandProposal) -> Option<Point2> {
    if let CoreCommand::CombatIntent { destination, .. } = p.command {
        destination
    } else {
        None
    }
}
fn structure(s: &mut ActorSnapshot) {
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "tower".into(),
        position: Point2::new(512., 384.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Structure,
        range: 500.,
        speed: 0.,
    });
    let mut profile = s.profiles["mover"].clone();
    profile.name = "tower".into();
    profile.role = UnitRole::Structure;
    profile.speed = 0.;
    profile.combat.radius = 80.;
    s.profiles.insert("tower".into(), profile);
}

#[test]
fn navigation_is_explicit_default_omitted_and_requires_compatible_executor() {
    let default = BotConfig::default();
    assert!(default.terrain_navigation.is_off());
    assert!(
        serde_json::to_value(&default)
            .unwrap()
            .get("terrain_navigation")
            .is_none()
    );
    assert!(
        serde_json::to_value(&default)
            .unwrap()
            .get("terrain_route_model")
            .is_none()
    );
    let configured: BotConfig =
        serde_json::from_str(r#"{"terrain_navigation":"safer","platoon_policy":"direct"}"#)
            .unwrap();
    assert_eq!(configured.terrain_navigation, TerrainNavigation::Safer);
    assert!(HierarchyBot::new(configured).is_ok());
    assert!(
        HierarchyBot::new(BotConfig {
            terrain_navigation: TerrainNavigation::Safer,
            ..Default::default()
        })
        .is_err()
    );
    assert!(
        HierarchyBot::new(BotConfig {
            terrain_navigation: TerrainNavigation::Learned,
            platoon_policy: PlatoonPolicy::Direct,
            ..Default::default()
        })
        .is_err()
    );
}

#[test]
fn known_own_structure_gets_a_body_clear_waypoint_without_changing_final_mission_or_authority() {
    let (mut s, order, roster, proposal) = setup();
    structure(&mut s);
    s.validate().unwrap();
    let original = order.clone();
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![proposal.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(order, original);
    assert_ne!(out[0].command, proposal.command);
    assert_eq!(
        (
            out[0].id,
            out[0].owner,
            out[0].epoch,
            out[0].mission,
            out[0].valid_until
        ),
        (
            proposal.id,
            proposal.owner,
            proposal.epoch,
            proposal.mission,
            proposal.valid_until
        )
    );
    let waypoint = destination(&out[0]).unwrap();
    assert_eq!(report.entries[0].goal, destination(&proposal).unwrap());
    assert_eq!(report.entries[0].waypoint, Some(waypoint));
    assert!(
        s.known_terrain
            .as_ref()
            .unwrap()
            .service()
            .unwrap()
            .segment_with_obstacles_passable(
                "BOT",
                s.units[0].position,
                waypoint,
                12.,
                &[TerrainObstacle {
                    center: Point2::new(512., 384.),
                    radius: 80.
                }]
            )
            .unwrap()
            .unwrap()
    );
}

#[test]
fn missing_terrain_class_permission_and_stale_ownership_never_invent_a_route() {
    for case in 0..6 {
        let (mut s, mut order, roster, mut p) = setup();
        match case {
            0 => s.known_terrain = None,
            1 => {
                s.own_movement_classes.clear();
            }
            2 => order.deviations.clear(),
            3 => p.epoch += 1,
            4 => p.mission = None,
            _ => p.valid_until = Tick(1),
        }
        let (out, _) = TerrainNavigator::default().process(
            TerrainNavigation::Safer,
            None,
            &order,
            &s,
            &roster,
            vec![p.clone()],
            &BTreeSet::new(),
        );
        assert_eq!(out, vec![p], "case {case}");
    }
}

#[test]
fn current_firing_and_explicit_holds_take_precedence_over_route_preference() {
    let (mut s, order, roster, mut p) = setup();
    structure(&mut s);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(210., 384.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    if let CoreCommand::CombatIntent { target, .. } = &mut p.command {
        *target = Some(Target::Entity { unit: UnitId(99) });
    }
    let (out, _) = TerrainNavigator::default().process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(out, vec![p.clone()]);
    s.contacts.clear();
    let (out, _) = TerrainNavigator::default().process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::from([UnitId(1)]),
    );
    assert_eq!(out, vec![p]);
}

#[test]
fn unidentified_radar_stays_unknown_and_ghosts_supply_no_route_penalty() {
    let (mut s, order, roster, p) = setup();
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(512., 384.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 32.,
    });
    let (_, report) = TerrainNavigator::default().process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(report.known_threats, 0);
    assert_eq!(report.unknown_threats, 1);
    s.contacts[0].visibility = Visibility::Ghost;
    let (_, report) = TerrainNavigator::default().process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(report.known_threats, 0);
    assert_eq!(report.unknown_threats, 0);
}

#[test]
fn unit_sight_known_threat_makes_safer_candidate_reduce_disclosed_exposure() {
    let (mut s, order, roster, p) = setup();
    let mut threat = s.profiles["mover"].clone();
    threat.name = "defense".into();
    threat.range = 144.;
    s.profiles.insert("defense".into(), threat);
    s.contacts.push(Contact {
        id: UnitId(20),
        position: Point2::new(512., 384.),
        identity: Some("defense".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let (_, report) = TerrainNavigator::default().process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    let entry = &report.entries[0];
    assert_eq!(entry.choice, Some(1));
    assert!(
        entry.candidates[1].as_ref().unwrap().threat_cost
            < entry.candidates[0].as_ref().unwrap().threat_cost
    );
}

#[test]
fn cached_route_reuses_geometry_but_owner_mission_and_new_goal_revoke_old_waypoints() {
    let (mut s, mut order, roster, mut p) = setup();
    structure(&mut s);
    let mut nav = TerrainNavigator::default();
    let (_, first) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert!(first.searches > 0);
    s.tick = Tick(11);
    let (_, cached) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(cached.searches, 0);
    assert_eq!(cached.cache_hits, 1);
    order.revision += 1;
    p.mission = Some(order.key());
    if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
        *destination = Some(Point2::new(160., 650.));
    }
    let (out, report) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(report.cache_hits, 0);
    assert_eq!(destination(&out[0]), Some(Point2::new(160., 650.)));
}

#[test]
fn intermediate_route_stations_do_not_merge_an_existing_spaced_line() {
    spaced_gate(0.);
}

#[test]
fn splash_exposure_retains_the_positioners_wider_waypoint_spacing() {
    spaced_gate(78.);
}

fn spaced_gate(splash: f32) {
    let (mut s, order, mut roster, p) = setup();
    structure(&mut s);
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    for row in 0..12 {
        if row != 5 && row != 6 {
            map.passability[0].passable[row * 16 + 7] = false;
        }
    }
    s.units.retain(|u| u.id != UnitId(2));
    s.units[0].position.z = 256.;
    let mut threat = s.profiles["mover"].clone();
    threat.name = "splash".into();
    threat.combat.splash_radius = splash;
    s.profiles.insert("splash".into(), threat);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1000., 700.),
        identity: Some("splash".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let spacing = (splash * 2. + 36.).clamp(96., 192.);
    let mut commands = vec![];
    for index in 0..3 {
        let id = UnitId(10 + index);
        let mut unit = s.units[0].clone();
        unit.id = id;
        unit.position.z = 160. + index as f32 * spacing;
        s.units.push(unit);
        s.own_movement_classes.insert(id, "BOT".into());
        roster
            .insert(id, ControllerId(10), UnitRole::Combat)
            .unwrap();
        let mut command = p.clone();
        command.id = ProposalId(index);
        command.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(Point2::new(864., 256. + index as f32 * 128.)),
            target: None,
            pursuit: false,
        };
        commands.push(command);
    }
    s.units.retain(|u| u.id != UnitId(1));
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        commands,
        &BTreeSet::new(),
    );
    assert_eq!(report.entries.len(), 3);
    for (index, a) in out.iter().enumerate() {
        for b in &out[index + 1..] {
            assert!(
                destination(a).unwrap().distance(destination(b).unwrap()) >= spacing - 0.01,
                "route stations {:?} and {:?} merge",
                destination(a),
                destination(b)
            );
        }
    }
}

#[test]
fn large_route_borrowing_preserves_guards_and_passive_capture_is_observe_only() {
    let (mut s, order, mut roster, p) = setup();
    structure(&mut s);
    let mut commands = vec![];
    for index in 0..48 {
        let id = UnitId(100 + index);
        let mut unit = s.units[0].clone();
        unit.id = id;
        s.units.push(unit);
        s.own_movement_classes.insert(id, "BOT".into());
        roster
            .insert(id, ControllerId(10), UnitRole::Combat)
            .unwrap();
        let mut command = p.clone();
        command.id = ProposalId(index);
        command.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(Point2::new(864., 384.)),
            target: None,
            pursuit: false,
        };
        commands.push(command);
    }
    s.units.retain(|u| u.id != UnitId(1));
    let (ordinary_commands, shared) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest, None, &order, &s, &roster,
        commands.clone(), &BTreeSet::new(),
    );
    assert!(shared.searches <= 32);
    assert!(!shared.entries.iter().any(|e| e.status == "search_deferred"));

    // A same-cell unit still has its own hard movement guard and cannot use
    // a donor route just because the query keys coincide.
    let guarded_unit = UnitId(147);
    let guards = std::collections::BTreeMap::from([(
        guarded_unit,
        ach_core::terrain_route_guards::RouteMovementGuard {
            movement_limit: Some((Point2::new(160., 384.), 64.)),
            ..Default::default()
        },
    )]);
    let (_, guarded) = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Shortest, None, &order, &s, &roster,
        commands.clone(), &BTreeSet::new(), &guards,
    );
    assert!(guarded.entries.iter().any(|e| e.unit == guarded_unit && e.status == "search_deferred"));
    assert_eq!(guarded.shared_queries, 15);

    // Tracing doesn't change execution or count borrowed routes as searches.
    let mut nav = TerrainNavigator::default();
    nav.configure_headroom_capture(true);
    nav.configure_route_capture(TerrainRoutePin::Off, true);
    let (captured_commands, captured) = nav.process(
        TerrainNavigation::Shortest, None, &order, &s, &roster,
        commands.clone(), &BTreeSet::new(),
    );
    assert_eq!(ordinary_commands, captured_commands);
    assert_eq!(captured.searches, shared.searches);
    assert_eq!(captured.borrowed_route_units, shared.borrowed_route_units);
    let producer = captured.producer_evidence.unwrap();
    assert!(producer.overflow);
    assert!(producer.updates.is_empty());
}

#[test]
fn distinct_large_route_queries_get_a_turn_without_borrowing() {
    let (mut s, order, mut roster, base) = setup();
    let layer = &mut Arc::make_mut(s.known_terrain.as_mut().unwrap()).passability[0];
    for row in 1..11 {
        layer.passable[row * 16 + 7] = false;
    }
    let template = s.units.pop().unwrap();
    let mut commands = Vec::new();
    for i in 0..96 {
        let id = UnitId(100 + i);
        let mut unit = template.clone();
        unit.id = id;
        unit.position = Point2::new(96. + (i % 5) as f32 * 64., 96. + ((i / 5) % 10) as f32 * 64.);
        s.units.push(unit);
        s.own_movement_classes.insert(id, "BOT".into());
        roster.insert(id, ControllerId(10), UnitRole::Combat).unwrap();
        let mut proposal = base.clone();
        proposal.id = ProposalId(i);
        proposal.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(Point2::new(864., 352. + (i / 50) as f32 * 64.)),
            target: None, pursuit: false,
        };
        commands.push(proposal);
    }
    let mut nav = TerrainNavigator::default();
    let mut served = BTreeSet::new();
    let mut saw_defer = false;
    for tick in 10..=12 {
        s.tick = Tick(tick);
        let (_, report) = nav.process(TerrainNavigation::Shortest, None, &order, &s, &roster,
                                      commands.clone(), &BTreeSet::new());
        assert!(report.searches <= 32);
        assert_eq!(report.shared_queries, 0);
        saw_defer |= report.entries.iter().any(|e| e.status == "search_deferred");
        served.extend(report.entries.iter().filter(|e| e.choice.is_some()).map(|e| e.unit));
    }
    assert!(saw_defer);
    assert_eq!(served.len(), 96);
}

#[test]
fn cached_selection_rechecks_remaining_deadline_and_current_speed() {
    let (mut s, mut order, roster, p) = setup();
    order.deadline = Tick(370);
    let mut nav = TerrainNavigator::default();
    let (_, initial) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(initial.entries[0].choice, Some(0));
    s.tick = Tick(35);
    let (_, late) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(late.cache_hits, 0);
    assert!(late.entries[0].choice.is_none());
    order.deadline = Tick(2900);
    s.units[0].speed = 60.;
    nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    s.units[0].speed = 0.;
    let (_, stopped) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(stopped.cache_hits, 0);
    assert!(stopped.entries[0].choice.is_none());
}

#[test]
fn positive_health_inactive_nanoframe_still_blocks_a_route() {
    let (mut s, order, roster, p) = setup();
    structure(&mut s);
    s.units[1].active = false;
    let (out, _) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    assert_ne!(out[0].command, p.command);
    assert!(
        s.known_terrain
            .as_ref()
            .unwrap()
            .service()
            .unwrap()
            .segment_with_obstacles_passable(
                "BOT",
                s.units[0].position,
                destination(&out[0]).unwrap(),
                12.,
                &[TerrainObstacle {
                    center: Point2::new(512., 384.),
                    radius: 80.
                }]
            )
            .unwrap()
            .unwrap()
    );
}

#[test]
fn current_disclosed_range_and_subcell_contact_motion_revoke_old_candidate_prices() {
    let (mut s, order, roster, p) = setup();
    let mut threat = s.profiles["mover"].clone();
    threat.name = "defense".into();
    threat.range = 144.;
    s.profiles.insert("defense".into(), threat);
    s.contacts.push(Contact {
        id: UnitId(20),
        position: Point2::new(512., 384.),
        identity: Some("defense".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut nav = TerrainNavigator::default();
    nav.process(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    for change in 0..2 {
        if change == 0 {
            s.profiles.get_mut("defense").unwrap().range = 400.;
        } else {
            s.contacts[0].position.x += 8.;
        }
        let (_, cached) = nav.process(
            TerrainNavigation::Safer,
            None,
            &order,
            &s,
            &roster,
            vec![p.clone()],
            &BTreeSet::new(),
        );
        let (_, fresh) = TerrainNavigator::default().process(
            TerrainNavigation::Safer,
            None,
            &order,
            &s,
            &roster,
            vec![p.clone()],
            &BTreeSet::new(),
        );
        assert_eq!(cached.cache_hits, 0);
        assert_eq!(
            serde_json::to_value(&cached.entries).unwrap(),
            serde_json::to_value(&fresh.entries).unwrap()
        );
    }
}

#[test]
fn in_place_public_mask_changes_revoke_cached_routes() {
    let (mut s, order, roster, p) = setup();
    let mut nav = TerrainNavigator::default();
    nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    let map = Arc::get_mut(s.known_terrain.as_mut().unwrap()).unwrap();
    for row in 0..12 {
        map.passability[0].passable[row * 16 + 7] = false;
    }
    let (_, report) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(report.cache_hits, 0);
    assert!(report.entries[0].choice.is_none());
}

#[test]
fn route_errors_distinguish_unknown_class_from_proved_grid_failure() {
    let (mut s, order, roster, p) = setup();
    s.own_movement_classes.insert(UnitId(1), "MISSING".into());
    let (_, unknown) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    for row in 0..12 {
        map.passability[0].passable[row * 16 + 7] = false;
    }
    let (_, blocked) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(
        unknown.entries[0].candidate_failures[0].as_deref(),
        Some("UnknownMovementClass")
    );
    assert_eq!(
        blocked.entries[0].candidate_failures[0].as_deref(),
        Some("NoRoute")
    );
}

#[test]
fn every_issued_route_segment_retains_the_positioners_exclusion_rings() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (s, order, roster, p) = setup();
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(Point2::new(512., 384.), 200.)],
        ..Default::default()
    };
    let guards = std::collections::BTreeMap::from([(UnitId(1), guard.clone())]);
    let (out, report) = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &guards,
    );
    assert!(guard.allows_path(s.units[0].position, &[destination(&out[0]).unwrap()]));
    assert!(report.entries[0].choice.is_some());
}

#[test]
fn height_dependent_station_is_retained_without_a_scalar_route_override() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (s, order, roster, p) = setup();
    let expected = destination(&p);
    let guards = std::collections::BTreeMap::from([(
        UnitId(1),
        RouteMovementGuard {
            height_dependent_station: true,
            ..Default::default()
        },
    )]);
    let (out, report) = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &guards,
    );
    assert_eq!(destination(&out[0]), expected);
    assert_eq!(report.searches, 0);
    assert_eq!(
        report.entries[0].status,
        "height_dependent_station_retained"
    );
}

#[test]
fn small_goal_change_cannot_bypass_a_cached_corridor_guard() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (s, order, roster, mut p) = setup();
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(Point2::new(512., 384.), 5.)],
        ..Default::default()
    };
    let guards = std::collections::BTreeMap::from([(UnitId(1), guard.clone())]);
    let mut nav = TerrainNavigator::default();
    if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
        *destination = Some(Point2::new(520., 394.));
    }
    nav.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
        &guards,
    );
    if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
        *destination = Some(Point2::new(520., 384.));
    }
    let (out, _) = nav.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &guards,
    );
    assert!(guard.allows_path(s.units[0].position, &[destination(&out[0]).unwrap()]));
}

#[test]
fn legal_firing_ring_detours_are_searched_instead_of_permanently_holding() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (s, order, roster, p) = setup();
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(Point2::new(512., 384.), 200.)],
        ..Default::default()
    };
    let guards = std::collections::BTreeMap::from([(UnitId(1), guard.clone())]);
    let (out, report) = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &guards,
    );
    assert!(
        report.entries[0].choice.is_some(),
        "a legal arc exists around the ring"
    );
    assert!(s.units[0].position.distance(destination(&out[0]).unwrap()) > 30.);
    assert!(guard.allows_path(s.units[0].position, &[destination(&out[0]).unwrap()]));
}

#[test]
fn hundreds_keep_geometry_cache_when_an_unidentified_radar_blip_moves() {
    let (mut s, mut order, mut roster, p) = setup();
    s.map_size = Point2::new(1024., 17024.);
    order.region = Region {
        center: Point2::new(512., 8512.),
        radius: 20000.,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    map.map_size = s.map_size;
    map.heights.step_z = 17024.;
    map.passability[0].rows = 266;
    map.passability[0].passable = vec![true; 16 * 266];
    for row in 0..266 {
        if row % 16 != 7 && row % 16 != 8 {
            map.passability[0].passable[row * 16 + 7] = false;
        }
    }
    let base = s.units[0].clone();
    s.units.clear();
    let mut commands = vec![];
    for i in 0..128 {
        let id = UnitId(100 + i);
        let mut u = base.clone();
        u.id = id;
        u.position.z = 96. + i as f32 * 128.;
        s.units.push(u);
        s.own_movement_classes.insert(id, "BOT".into());
        roster
            .insert(id, ControllerId(10), UnitRole::Combat)
            .unwrap();
        let mut c = p.clone();
        c.id = ProposalId(i);
        c.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(Point2::new(864., 96. + i as f32 * 128.)),
            target: None,
            pursuit: false,
        };
        commands.push(c);
    }
    s.contacts.push(Contact {
        id: UnitId(9999),
        position: Point2::new(700., 100.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 8.,
    });
    let mut nav = TerrainNavigator::default();
    let mut seen = BTreeSet::new();
    let mut hits = 0;
    for tick in 0..9 {
        s.tick = Tick(10 + tick);
        s.contacts[0].position.z += 1.;
        let (_, report) = nav.process(
            TerrainNavigation::Shortest,
            None,
            &order,
            &s,
            &roster,
            commands.clone(),
            &BTreeSet::new(),
        );
        assert!(report.searches <= 32);
        hits += report.cache_hits;
        seen.extend(
            report
                .entries
                .iter()
                .filter(|e| e.choice.is_some())
                .map(|e| e.unit),
        );
    }
    assert_eq!(
        seen.len(),
        128,
        "all deferred units get a route within nine passes"
    );
    assert!(
        hits >= 128,
        "moving an unknown blip must not discard proved terrain geometry: {hits} hits"
    );
}

#[test]
fn current_platoon_fire_opportunity_preserves_the_tactical_positioners_command() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (mut s, order, roster, mut p) = setup();
    s.contacts.push(Contact {
        id: UnitId(20),
        position: Point2::new(210., 384.),
        identity: Some("mover".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
        *destination = Some(Point2::new(260., 420.));
    }
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(Point2::new(210., 384.), 58.)],
        maximum_distance: Some((Point2::new(210., 384.), 78.)),
        ..Default::default()
    };
    let guards = std::collections::BTreeMap::from([(UnitId(1), guard)]);
    let mut nav = TerrainNavigator::default();
    nav.set_engagement_focus(Some(UnitId(20)));
    let (out, report) = nav.process_with_guards(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
        &guards,
    );
    assert_eq!(
        out,
        vec![p.clone()],
        "routing must not replace an in-range platoon firing opportunity with a guard hold"
    );
    assert!(report.entries.is_empty());
    s.contacts[0].visibility = Visibility::Ghost;
    let (_, report) = nav.process_with_guards(
        TerrainNavigation::Safer,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
        &guards,
    );
    assert!(
        !report.entries.is_empty(),
        "ghosts cannot establish a current firing opportunity"
    );
}

/// Keep the force dispersed so this regression isolates route refresh work
/// rather than testing whether hundreds of bodies fit one local gate.
fn scale_refresh_setup(
    count: usize,
) -> (ActorSnapshot, MissionOrder, Roster, Vec<CommandProposal>) {
    let (mut s, mut order, mut roster, p) = setup();
    let height = ((count * 2 + 4) * 64) as f32;
    s.map_size = Point2::new(1024., height);
    order.region = Region {
        center: Point2::new(512., height / 2.),
        radius: height + 1024.,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    map.map_size = s.map_size;
    map.heights.step_z = height;
    map.passability[0].rows = count as u32 * 2 + 4;
    map.passability[0].passable = vec![true; 16 * (count * 2 + 4)];
    for row in 0..(count * 2 + 4) {
        if row % 2 == 1 {
            map.passability[0].passable[row * 16 + 7] = false;
        }
    }
    let base = s.units[0].clone();
    s.units.clear();
    s.own_movement_classes.clear();
    let mut commands = Vec::new();
    for index in 0..count {
        let id = UnitId(100 + index as u64);
        let mut unit = base.clone();
        unit.id = id;
        unit.position.z = 96. + index as f32 * 128.;
        s.units.push(unit);
        s.own_movement_classes.insert(id, "BOT".into());
        roster
            .insert(id, ControllerId(10), UnitRole::Combat)
            .unwrap();
        let mut command = p.clone();
        command.id = ProposalId(index as u64);
        command.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(Point2::new(864., 96. + index as f32 * 128.)),
            target: None,
            pursuit: false,
        };
        commands.push(command);
    }
    s.validate().unwrap();
    order.validate(s.tick).unwrap();
    (s, order, roster, commands)
}

fn check_scale_refresh_liveness(known_threat_moves: bool) {
    const COUNT: usize = 512;
    let (mut s, order, roster, commands) = scale_refresh_setup(COUNT);
    if known_threat_moves {
        s.contacts.push(Contact {
            id: UnitId(9999),
            position: Point2::new(900., 100.),
            identity: Some("mover".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
    }
    let mode = if known_threat_moves {
        TerrainNavigation::Safer
    } else {
        TerrainNavigation::Shortest
    };
    let mut nav = TerrainNavigator::default();
    let mut admitted = BTreeSet::new();
    let mut deferred_refreshes = 0;
    // At most two queries per new admission; one complete round at cadence15.
    for pass in 0..(COUNT / 16 + 2) {
        s.tick = Tick(10 + pass as u64 * 15);
        if known_threat_moves {
            s.contacts[0].position.z += 1.;
        }
        let (out, report) = nav.process(
            mode,
            None,
            &order,
            &s,
            &roster,
            commands.clone(),
            &BTreeSet::new(),
        );
        assert!(report.searches <= 32, "pass {pass}: query cap exceeded");
        for entry in &report.entries {
            assert!(
                !(admitted.contains(&entry.unit) && entry.status == "search_deferred"),
                "pass {pass}: previously admitted {:?} stopped only because selection refresh ran out of budget",
                entry.unit
            );
            if entry.selection_refresh_deferred {
                deferred_refreshes += 1;
                assert!(
                    entry.features.is_none(),
                    "deferred refresh must not expose stale inference features"
                );
                assert!(
                    entry.candidates.iter().all(Option::is_none),
                    "deferred refresh must not expose stale candidate prices"
                );
                let value = serde_json::to_value(entry).unwrap();
                let exposure = value
                    .get("selected_path_known_threat_exposure")
                    .and_then(serde_json::Value::as_f64);
                assert!(
                    exposure.is_some_and(|v| v.is_finite() && v >= 0.),
                    "deferred refresh requires current selected-path exposure"
                );
                let command = out.iter().find(|p| p.command.unit() == entry.unit).unwrap();
                let position = s.own(entry.unit).unwrap().position;
                assert!(
                    position.distance(destination(command).unwrap()) > 4.,
                    "a dispersed admitted unit must retain movement while refresh waits"
                );
            }
            if entry.choice.is_some() {
                admitted.insert(entry.unit);
            }
        }
        let service = s.known_terrain.as_ref().unwrap().service().unwrap();
        for command in &out {
            let unit = s.own(command.command.unit()).unwrap();
            assert!(
                service
                    .segment_with_obstacles_passable(
                        "BOT",
                        unit.position,
                        destination(command).unwrap(),
                        12.,
                        &[]
                    )
                    .unwrap()
                    .unwrap()
            );
        }
    }
    assert_eq!(
        admitted.len(),
        COUNT,
        "every unit must be admitted within a complete bounded-budget rotation"
    );
    assert!(
        deferred_refreshes > 0,
        "this fixture must exercise delayed refresh without delayed geometry execution"
    );
}

#[test]
fn hundreds_at_execution_cadence_keep_valid_routes_while_age_refresh_waits() {
    check_scale_refresh_liveness(false);
}

#[test]
fn hundreds_keep_valid_routes_while_moving_known_threat_prices_wait() {
    check_scale_refresh_liveness(true);
}

#[test]
fn exhausted_search_budget_does_not_defer_a_free_direct_shortest_route() {
    let (mut s, order, roster, commands) = scale_refresh_setup(64);
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    for row in 64..map.passability[0].rows as usize {
        map.passability[0].passable[row * 16 + 7] = true;
    }
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        commands.clone(),
        &BTreeSet::new(),
    );
    assert!(report.searches <= 32);
    for (original, issued) in commands.iter().zip(&out).skip(32) {
        assert_eq!(
            destination(issued),
            destination(original),
            "body-clear shortest commands need no route query even after the search budget was spent"
        );
        let entry = report
            .entries
            .iter()
            .find(|e| e.unit == original.command.unit())
            .unwrap();
        assert!(entry.choice.is_some());
        assert_ne!(entry.status, "search_deferred");
    }
}

#[test]
fn proved_blocked_geometry_never_falls_back_to_an_unsafe_final_chord() {
    let (mut s, order, roster, p) = setup();
    let map = Arc::make_mut(s.known_terrain.as_mut().unwrap());
    for row in 0..12 {
        map.passability[0].passable[row * 16 + 7] = false;
    }
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert!(report.entries[0].choice.is_none());
    assert_eq!(destination(&out[0]), Some(s.units[0].position));
    assert_eq!(
        report.entries[0].candidate_failures[0].as_deref(),
        Some("NoRoute")
    );
}

#[test]
fn a_pose_jump_must_reprove_the_connector_to_a_cached_route() {
    let (mut s, order, roster, p) = setup();
    structure(&mut s);
    let mut nav = TerrainNavigator::default();
    let (_, first) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p.clone()],
        &BTreeSet::new(),
    );
    let waypoint = first.entries[0].waypoint.unwrap();
    let obstacle = TerrainObstacle {
        center: Point2::new(512., 384.),
        radius: 80.,
    };
    // Reflection makes the old connector cross the disclosed own body, while
    // both endpoints remain outside it. The original map itself is unchanged.
    s.units[0].position = Point2::new(
        2. * obstacle.center.x - waypoint.x,
        2. * obstacle.center.z - waypoint.z,
    );
    s.tick = Tick(25);
    s.validate().unwrap();
    let service = s.known_terrain.as_ref().unwrap().service().unwrap();
    assert_eq!(
        service
            .segment_with_obstacles_passable("BOT", s.units[0].position, waypoint, 12., &[obstacle])
            .unwrap(),
        Some(false)
    );
    let (out, report) = nav.process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(
        report.cache_hits, 0,
        "static geometry proof cannot certify a new unit-to-route connector"
    );
    assert_eq!(
        service
            .segment_with_obstacles_passable(
                "BOT",
                s.units[0].position,
                destination(&out[0]).unwrap(),
                12.,
                &[obstacle]
            )
            .unwrap(),
        Some(true)
    );
}

#[test]
fn shortest_does_not_search_an_unrequested_safer_alternative() {
    let (mut s, order, roster, p) = setup();
    s.contacts.push(Contact {
        id: UnitId(20),
        position: Point2::new(512., 384.),
        identity: Some("mover".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let (_, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        vec![p],
        &BTreeSet::new(),
    );
    assert_eq!(
        report.searches, 0,
        "a direct shortest selection needs no safer A* query"
    );
    assert_eq!(report.entries[0].choice, Some(0));
    assert!(report.entries[0].candidates[1].is_none());
    assert_eq!(
        report.entries[0].candidate_failures[1].as_deref(),
        Some("SearchNotRequested")
    );
}

fn late_queue_hold_setup() -> (ActorSnapshot, MissionOrder, Roster, Vec<CommandProposal>) {
    // Source-based regression: native-v6 case08 Shortest, tick1860 issued
    // unit4294967317 -> (3177.4199,2731.2349), then queued unit4294967321
    // at (3232.5032,2715.7646):57.21 separation against required149.
    // Their initial separation was326.07; CP travel endpoints were288.18 apart.
    // This smaller public fixture reproduces the late reservation, without
    // claiming the recorded units collided or caused a particular casualty.
    let (mut s, order, mut roster, mut a) = setup();
    s.units[0].position = Point2::new(160., 128.);
    a.command = CoreCommand::CombatIntent {
        unit: UnitId(1),
        destination: Some(Point2::new(500., 128.)),
        target: None,
        pursuit: false,
    };
    let mut b = a.clone();
    b.id = ProposalId(8);
    b.command = CoreCommand::CombatIntent {
        unit: UnitId(2),
        destination: Some(Point2::new(500., 512.)),
        target: None,
        pursuit: false,
    };
    let mut unit = s.units[0].clone();
    unit.id = UnitId(2);
    unit.position = Point2::new(500., 160.);
    s.units.push(unit);
    s.own_movement_classes.insert(UnitId(2), "BOT".into());
    roster
        .insert(UnitId(2), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut commands = vec![a, b];
    // These stationary peers block B's preferred/side/backoff candidates. All
    // initial bodies are separated; B's current location is the only queue
    // fallback and conflicts solely with A's earlier proposed destination.
    for (index, z) in [272., 368., 512.].into_iter().enumerate() {
        let id = UnitId(10 + index as u64);
        let mut unit = s.units[0].clone();
        unit.id = id;
        unit.position = Point2::new(500., z);
        s.units.push(unit);
        s.own_movement_classes.insert(id, "BOT".into());
        roster
            .insert(id, ControllerId(10), UnitRole::Combat)
            .unwrap();
        let mut command = commands[0].clone();
        command.id = ProposalId(20 + index as u64);
        command.command = CoreCommand::CancelOrders { unit: id };
        commands.push(command);
    }
    for (index, a) in s.units.iter().enumerate() {
        for b in &s.units[index + 1..] {
            assert!(a.position.distance(b.position) >= 96.);
        }
    }
    (s, order, roster, commands)
}

#[test]
fn a_late_queue_hold_cannot_invalidate_an_earlier_moving_station() {
    let (s, order, roster, commands) = late_queue_hold_setup();
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        commands,
        &BTreeSet::new(),
    );
    let a = destination(&out[0]).unwrap();
    let b = destination(&out[1]).unwrap();
    assert_eq!(
        b,
        s.own(UnitId(2)).unwrap().position,
        "B must exercise the exhausted local station capacity"
    );
    assert!(
        a.distance(b) >= 96. - 0.001,
        "late hold must revoke/reallocate earlier moving station: A{a:?}, B{b:?}"
    );
    assert_eq!(
        report
            .entries
            .iter()
            .find(|e| e.unit == UnitId(1))
            .unwrap()
            .waypoint,
        Some(a)
    );
}

#[test]
fn newly_cascaded_holds_also_revoke_previously_checked_moving_stations() {
    let (mut s, order, mut roster, mut commands) = late_queue_hold_setup();
    let mut unit = s.units[0].clone();
    unit.id = UnitId(3);
    unit.position = Point2::new(160., 448.);
    s.units.push(unit);
    s.own_movement_classes.insert(UnitId(3), "BOT".into());
    roster
        .insert(UnitId(3), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut c = commands[0].clone();
    c.id = ProposalId(9);
    c.command = CoreCommand::CombatIntent {
        unit: UnitId(3),
        destination: Some(Point2::new(160., 160.)),
        target: None,
        pursuit: false,
    };
    // C is allocated before A. B's late hold stops A, whose NEW hold must
    // subsequently revoke C's destination near A's original position.
    commands.insert(0, c);
    let (out, report) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        commands,
        &BTreeSet::new(),
    );
    for id in [UnitId(1), UnitId(2), UnitId(3)] {
        let command = out.iter().find(|p| p.command.unit() == id).unwrap();
        assert_eq!(
            destination(command),
            Some(s.own(id).unwrap().position),
            "the stop must propagate through the whole dependency chain"
        );
    }
    for id in [UnitId(1), UnitId(3)] {
        let entry = report.entries.iter().find(|e| e.unit == id).unwrap();
        assert_eq!(entry.status, "spacing_wait_cascade");
        assert_eq!(entry.waypoint, Some(s.own(id).unwrap().position));
    }
}

fn existing_close_hold_recovery(goal: Point2) -> (Point2, Point2, Point2) {
    let (mut s, order, roster, mut commands) = late_queue_hold_setup();
    s.units[0].position = Point2::new(468., 160.);
    if let CoreCommand::CombatIntent { destination, .. } = &mut commands[0].command {
        *destination = Some(goal);
    }
    // A and B already have32 clearance, below desired96 but outside their
    // physical bodies. Stationary peers still exhaust B's forward choices.
    let start = s.units[0].position;
    let held = s.own(UnitId(2)).unwrap().position;
    let (out, _) = TerrainNavigator::default().process(
        TerrainNavigation::Shortest,
        None,
        &order,
        &s,
        &roster,
        commands,
        &BTreeSet::new(),
    );
    assert_eq!(destination(&out[1]), Some(held));
    (start, held, destination(&out[0]).unwrap())
}

#[test]
fn outward_recovery_from_an_existing_close_hold_is_not_cancelled() {
    let goal = Point2::new(452., 160.);
    let (start, held, issued) = existing_close_hold_recovery(goal);
    assert!(goal.distance(held) > start.distance(held));
    assert!(goal.distance(held) < 96.);
    assert_eq!(
        issued, goal,
        "a wholly outward segment must recover existing spacing instead of pinning both units"
    );
}

#[test]
fn inward_motion_cannot_worsen_existing_close_hold_spacing() {
    let goal = Point2::new(484., 160.);
    let (start, held, issued) = existing_close_hold_recovery(goal);
    assert!(goal.distance(held) < start.distance(held));
    assert_eq!(
        issued, start,
        "inward motion cannot spend existing spacing debt"
    );
}

#[test]
fn a_crossing_recovery_segment_cannot_hide_behind_a_clear_endpoint() {
    let goal = Point2::new(612., 160.);
    let (start, held, issued) = existing_close_hold_recovery(goal);
    assert!(
        goal.distance(held) >= 96.,
        "the endpoint alone looks separated"
    );
    assert!(start.x < held.x && held.x < goal.x && start.z == held.z);
    assert_eq!(
        issued, start,
        "the entire recovery segment must retain its original clearance from the stationary hold"
    );
}
