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

#[test]
fn opt_out_preserves_commands_report_bytes_and_configuration_json() {
    let (s, order, roster, command) = setup();
    let mut original = TerrainNavigator::default();
    let mut configured = TerrainNavigator::default();
    configured.configure_route_capture(TerrainRoutePin::Off, false);
    for mode in [TerrainNavigation::Off, TerrainNavigation::Shortest, TerrainNavigation::Safer] {
        let (a, ra) = original.process(mode, None, &order, &s, &roster, vec![command.clone()], &BTreeSet::new());
        let (b, rb) = configured.process(mode, None, &order, &s, &roster, vec![command.clone()], &BTreeSet::new());
        assert_eq!(serde_json::to_vec(&a).unwrap(), serde_json::to_vec(&b).unwrap());
        assert_eq!(serde_json::to_vec(&ra).unwrap(), serde_json::to_vec(&rb).unwrap());
        assert!(!serde_json::to_string(&rb).unwrap().contains("selections"));
    }
    let value = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(value.get("terrain_route_pin").is_none());
    assert!(value.get("terrain_selection_capture").is_none());
}

#[test]
fn a_forced_pin_requires_explicit_navigation_but_defaults_remain_valid() {
    assert!(HierarchyBot::new(BotConfig::default()).is_ok());
    for pin in [TerrainRoutePin::Shortest, TerrainRoutePin::Safer] {
        let config = BotConfig {
            terrain_route_pin: pin, platoon_policy: PlatoonPolicy::Direct,
            ..Default::default()
        };
        assert!(matches!(HierarchyBot::new(config.clone()), Err(CoreError::InvalidInput)));
        let enabled = BotConfig { terrain_navigation: TerrainNavigation::Safer, ..config };
        assert!(HierarchyBot::new(enabled).is_ok());
    }
}

#[test]
fn forced_arms_share_refreshes_and_capture_identical_geometry_as_no_choice() {
    let (mut s, order, roster, command) = setup();
    let mut arms = [TerrainNavigator::default(), TerrainNavigator::default()];
    arms[0].configure_route_capture(TerrainRoutePin::Shortest, false);
    arms[1].configure_route_capture(TerrainRoutePin::Safer, false);
    for tick in [10, 100, 190, 280] {
        s.tick = Tick(tick);
        let rows: Vec<_> = arms.iter_mut().map(|nav| nav.process(TerrainNavigation::Shortest, None,
            &order, &s, &roster, vec![command.clone()], &BTreeSet::new()).1).collect();
        assert_eq!(rows[0].searches, rows[1].searches);
        for report in &rows {
            let row = &report.selections[0];
            assert_eq!(row.refresh_index, 0);
            assert_eq!(row.applied_action, row.rule_choice);
            assert_eq!(row.pin_status, "unpinned");
            assert!(!row.candidates_distinct);
            assert_eq!(row.proposal_id, Some(command.id.0));
            assert_eq!(row.proposed_waypoint, Some(Point2::new(864., 384.)));
        }
    }
}

#[test]
fn pin_survives_movement_cache_eviction_and_key_termination_is_permanent() {
    let (mut s, order, roster, command) = setup();
        known_threat(&mut s);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, true);
    let run = |nav: &mut TerrainNavigator, s: &ActorSnapshot, command: CommandProposal, paused: BTreeSet<UnitId>| {
        nav.process(TerrainNavigation::Safer, None, &order, s, &roster, vec![command], &paused).1
    };
    assert_eq!(run(&mut nav, &s, command.clone(), BTreeSet::new()).selections[0].refresh_index, 0);
    s.tick = Tick(25);
    assert!(run(&mut nav, &s, command.clone(), [UnitId(1)].into()).selections.is_empty());
    s.tick = Tick(40);
    let report = run(&mut nav, &s, command.clone(), BTreeSet::new());
    assert_eq!(report.selections[0].pin_status, "applied");
    assert_eq!(report.selections[0].refresh_index, 1);
    let mut changed = command.clone();
    if let CoreCommand::CombatIntent { destination, .. } = &mut changed.command {
        *destination = Some(Point2::new(800., 384.));
    }
    s.tick = Tick(55);
    assert_eq!(run(&mut nav, &s, changed, BTreeSet::new()).selections[0].pin_status, "ended");
    s.tick = Tick(70);
    assert_eq!(run(&mut nav, &s, command, BTreeSet::new()).selections[0].pin_status, "ended");
}


fn known_threat(snapshot: &mut ActorSnapshot) {
    let mut threat = snapshot.profiles["mover"].clone();
    threat.name = "defense".into();
    threat.range = 144.;
    snapshot.profiles.insert("defense".into(), threat);
    snapshot.contacts.push(Contact { id: UnitId(20), position: Point2::new(512., 384.),
        identity: Some("defense".into()), health_fraction: Some(1.), visibility: Visibility::LineOfSight,
        age_seconds: 0., position_error: 0. });
}

#[test]
fn temporary_deadline_mask_falls_back_once_then_resumes_pinned_kind() {
    let (mut s, mut order, roster, command) = setup();
    known_threat(&mut s);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, false);
    let run = |nav: &mut TerrainNavigator, s: &ActorSnapshot, order: &MissionOrder| {
        nav.process(TerrainNavigation::Safer, None, order, s, &roster,
            vec![command.clone()], &BTreeSet::new()).1
    };
    let first = run(&mut nav, &s, &order);
    assert!(first.selections[0].candidates_distinct);
    assert_eq!(first.selections[0].pin_status, "applied");
    order.deadline = Tick(455); // unchanged key; shortest fits, detour does not
    s.tick = Tick(100);
    let second = run(&mut nav, &s, &order);
    assert_eq!(second.selections[0].mask, [true, false]);
    assert_eq!(second.selections[0].applied_action, Some(0));
    assert_eq!(second.selections[0].pin_status, "fallback_this_refresh");
    order.deadline = Tick(2900);
    s.tick = Tick(190);
    let third = run(&mut nav, &s, &order);
    assert_eq!(third.selections[0].pin_status, "applied");
    assert_eq!(third.selections[0].applied_action, Some(1));
    assert_eq!(third.selections[0].refresh_index, 2);
}

#[test]
fn no_legal_action_has_no_selection_sample() {
    let (s, mut order, roster, command) = setup();
    order.deadline = Tick(11);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Shortest, true);
    let (_, report) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command], &BTreeSet::new());
    assert!(report.selections.is_empty());
    assert_eq!(report.entries[0].choice, None);
    assert_eq!(report.entries[0].features.as_ref().unwrap().action_mask, [false, false]);
}

#[test]
fn both_forced_arms_refresh_on_the_same_subcell_contact_change() {
    let (mut s, order, roster, command) = setup();
    known_threat(&mut s);
    let mut arms = [TerrainNavigator::default(), TerrainNavigator::default()];
    arms[0].configure_route_capture(TerrainRoutePin::Shortest, false);
    arms[1].configure_route_capture(TerrainRoutePin::Safer, false);
    for tick in [10, 25, 40] {
        s.tick = Tick(tick);
        s.contacts[0].position.x += 8.;
        let reports: Vec<_> = arms.iter_mut().map(|nav| nav.process(TerrainNavigation::Shortest,
            None, &order, &s, &roster, vec![command.clone()], &BTreeSet::new()).1).collect();
        assert_eq!(reports[0].searches, reports[1].searches);
        assert_eq!(reports[0].selections.len(), 1);
        assert_eq!(reports[1].selections.len(), 1);
        assert_eq!(reports[0].selections[0].polyline_hashes, reports[1].selections[0].polyline_hashes);
    }
}

#[test]
fn engagement_cache_removal_does_not_end_the_pin() {
    let (mut s, order, roster, command) = setup();
        known_threat(&mut s);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, false);
    nav.process(TerrainNavigation::Safer, None, &order, &s, &roster, vec![command.clone()], &BTreeSet::new());
    s.tick = Tick(25);
    s.contacts.push(Contact { id: UnitId(99), position: Point2::new(210., 384.), identity: None,
        health_fraction: None, visibility: Visibility::Radar, age_seconds: 0., position_error: 0. });
    nav.set_engagement_focus(Some(UnitId(99)));
    let (_, engaged) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster, vec![command.clone()], &BTreeSet::new());
    assert!(engaged.selections.is_empty());
    nav.set_engagement_focus(None);
    s.contacts.retain(|c| c.id == UnitId(20));
    s.tick = Tick(40);
    let (_, resumed) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster, vec![command], &BTreeSet::new());
    assert_eq!(resumed.selections[0].pin_status, "applied");
    assert_eq!(resumed.selections[0].refresh_index, 1);
}


#[test]
fn identity_change_and_return_during_no_move_interval_still_ends_pin() {
    for change_class in [true, false] {
        let (mut s, order, roster, command) = setup();
        known_threat(&mut s);
        let mut nav = TerrainNavigator::default();
        nav.configure_route_capture(TerrainRoutePin::Safer, false);
        nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
            vec![command.clone()], &BTreeSet::new());
        s.tick = Tick(25);
        let mut changed_roster = Roster::default();
        changed_roster.insert(UnitId(1), ControllerId(10), UnitRole::Combat).unwrap();
        if change_class {
            s.own_movement_classes.insert(UnitId(1), "CHANGED".into());
        } else {
            changed_roster.transfer(UnitId(1), roster.token(UnitId(1)).unwrap(), ControllerId(11), s.tick).unwrap();
        }
        let (_, idle) = nav.process(TerrainNavigation::Safer, None, &order, &s, &changed_roster,
            vec![], &BTreeSet::new());
        assert!(idle.selections.is_empty());
        // Synthetic restoration makes the identity byte-equal to the first
        // selection: the ended intervention must nevertheless never restart.
        s.own_movement_classes.insert(UnitId(1), "BOT".into());
        s.tick = Tick(40);
        let (_, resumed) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
            vec![command], &BTreeSet::new());
        assert_eq!(resumed.selections[0].pin_status, "ended");
        assert_eq!(resumed.selections[0].applied_action, Some(0));
    }
}

#[test]
fn an_ended_pin_uses_fixed_shortest_even_when_the_current_rule_prefers_safer() {
    let (mut s, order, roster, mut command) = setup();
    known_threat(&mut s);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, false);
    nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command.clone()], &BTreeSet::new());
    if let CoreCommand::CombatIntent { destination, .. } = &mut command.command {
        *destination = Some(Point2::new(800., 384.));
    }
    s.tick = Tick(25);
    let (_, report) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command], &BTreeSet::new());
    let row = &report.selections[0];
    assert_eq!(row.pin_status, "ended");
    assert_eq!(row.mask, [true, true]);
    assert_eq!(row.rule_choice, Some(1));
    assert_eq!(row.applied_action, Some(0));
}

fn second_mover(s: &mut ActorSnapshot, roster: &mut Roster, first: &CommandProposal) -> CommandProposal {
    let mut unit = s.own(UnitId(1)).unwrap().clone();
    unit.id = UnitId(2);
    unit.position.z += 32.;
    s.units.push(unit);
    s.own_movement_classes.insert(UnitId(2), "BOT".into());
    roster.insert(UnitId(2), ControllerId(10), UnitRole::Combat).unwrap();
    let mut second = first.clone();
    second.id = ProposalId(8);
    if let CoreCommand::CombatIntent { unit, destination, .. } = &mut second.command {
        *unit = UnitId(2);
        destination.as_mut().unwrap().z += 32.;
    }
    second
}

#[test]
fn identical_early_goal_changes_do_not_burn_the_first_distinct_designation() {
    let (mut s, order, roster, mut command) = setup();
    let mut arms = [TerrainNavigator::default(), TerrainNavigator::default()];
    arms[0].configure_route_capture(TerrainRoutePin::Shortest, true);
    arms[1].configure_route_capture(TerrainRoutePin::Safer, true);
    for tick in [10, 25] {
        s.tick = Tick(tick);
        if tick == 25 {
            if let CoreCommand::CombatIntent { destination, .. } = &mut command.command {
                *destination = Some(Point2::new(800., 384.));
            }
        }
        for nav in &mut arms {
            let (_, report) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
                vec![command.clone()], &BTreeSet::new());
            assert!(!report.selections[0].candidates_distinct);
            assert_eq!(report.selections[0].pin_status, "unpinned");
            assert_eq!(report.selections[0].applied_action, report.selections[0].rule_choice);
        }
    }
    known_threat(&mut s);
    s.tick = Tick(40);
    let reports = arms.iter_mut().map(|nav| nav.process(TerrainNavigation::Safer, None,
        &order, &s, &roster, vec![command.clone()], &BTreeSet::new()).1).collect::<Vec<_>>();
    assert_eq!(reports[0].searches, reports[1].searches);
    assert_eq!(reports[0].selections[0].selection_id, reports[1].selections[0].selection_id);
    assert_eq!(reports[0].selections[0].inputs, reports[1].selections[0].inputs);
    for (action, report) in reports.iter().enumerate() {
        let row = &report.selections[0];
        assert!(row.candidates_distinct);
        assert_eq!(row.mask, [true, true]);
        assert_eq!(row.pin_status, "applied");
        assert_eq!(row.refresh_index, 0);
        assert_eq!(row.applied_action, Some(action));
    }
}

#[test]
fn one_designation_uses_first_distinct_in_processing_order_and_never_replaces_it() {
    let (mut s, order, mut roster, command) = setup();
    known_threat(&mut s);
    let mut second = second_mover(&mut s, &mut roster, &command);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Shortest, true);
    let (_, first) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![second.clone(), command.clone()], &BTreeSet::new());
    assert_eq!(first.selections.len(), 2);
    assert!(first.selections.iter().all(|r| r.candidates_distinct));
    assert_eq!(first.selections[0].unit, 2);
    assert_eq!(first.selections[0].pin_status, "applied");
    assert_eq!(first.selections[0].applied_action, Some(0));
    assert_eq!(first.selections[1].unit, 1);
    assert_eq!(first.selections[1].pin_status, "unpinned");
    assert_eq!(first.selections[1].applied_action, first.selections[1].rule_choice);
    s.tick = Tick(25);
    if let CoreCommand::CombatIntent { destination, .. } = &mut second.command {
        *destination = Some(Point2::new(800., 416.));
    }
    let (_, changed) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![second.clone(), command.clone()], &BTreeSet::new());
    assert_eq!(changed.selections.iter().find(|r| r.unit == 2).unwrap().pin_status, "ended");
    // Force unit1's cache to refresh: it still cannot receive a replacement pin.
    s.tick = Tick(40);
    s.contacts[0].position.x += 8.;
    let (_, later) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![second, command], &BTreeSet::new());
    assert_eq!(later.selections.iter().find(|r| r.unit == 1).unwrap().pin_status, "unpinned");
    assert_eq!(later.selections.iter().find(|r| r.unit == 2).unwrap().pin_status, "ended");
}

#[test]
fn first_masked_selection_does_not_designate_until_both_routes_are_legal() {
    let (mut s, mut order, roster, command) = setup();
    known_threat(&mut s);
    order.deadline = Tick(365);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, true);
    let (_, first) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command.clone()], &BTreeSet::new());
    assert_eq!(first.selections[0].mask, [true, false]);
    assert_eq!(first.selections[0].pin_status, "unpinned");
    assert_eq!(first.selections[0].applied_action, first.selections[0].rule_choice);
    order.deadline = Tick(2900);
    s.tick = Tick(100);
    let (_, second) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command], &BTreeSet::new());
    assert!(second.selections[0].candidates_distinct);
    assert_eq!(second.selections[0].pin_status, "applied");
    assert_eq!(second.selections[0].refresh_index, 0);
}

#[test]
fn death_without_a_move_ends_the_designation_even_after_synthetic_restoration() {
    let (mut s, order, roster, command) = setup();
    known_threat(&mut s);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Safer, true);
    let (_, first) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command.clone()], &BTreeSet::new());
    assert_eq!(first.selections[0].pin_status, "applied");
    s.tick = Tick(25);
    s.units[0].health = 0.;
    let (_, dead) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![], &BTreeSet::new());
    assert!(dead.selections.is_empty());
    s.tick = Tick(40);
    s.units[0].health = 100.;
    let (_, restored) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command], &BTreeSet::new());
    assert_eq!(restored.selections[0].pin_status, "ended");
    assert_eq!(restored.selections[0].applied_action, Some(0));
}

#[test]
fn fixed_guard_and_current_firing_do_not_create_or_replace_designations() {
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (mut s, order, mut roster, command) = setup();
    known_threat(&mut s);
    let second = second_mover(&mut s, &mut roster, &command);
    let mut nav = TerrainNavigator::default();
    nav.configure_route_capture(TerrainRoutePin::Shortest, true);
    let guards = [(UnitId(1), RouteMovementGuard { fixed: true, ..Default::default() })].into();
    let (_, guarded) = nav.process_with_guards(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command.clone(), second.clone()], &BTreeSet::new(), &guards);
    assert_eq!(guarded.selections.len(), 1);
    assert_eq!(guarded.selections[0].unit, 2);
    assert_eq!(guarded.selections[0].pin_status, "applied");
    s.tick = Tick(25);
    s.contacts.push(Contact { id: UnitId(99), position: Point2::new(210., 416.), identity: None,
        health_fraction: None, visibility: Visibility::Radar, age_seconds: 0., position_error: 0. });
    nav.set_engagement_focus(Some(UnitId(99)));
    let (_, firing) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command.clone(), second.clone()], &BTreeSet::new());
    assert!(firing.selections.is_empty());
    nav.set_engagement_focus(None);
    s.contacts.retain(|c| c.id == UnitId(20));
    s.tick = Tick(40);
    let (_, resumed) = nav.process(TerrainNavigation::Safer, None, &order, &s, &roster,
        vec![command, second], &BTreeSet::new());
    assert_eq!(resumed.selections.iter().find(|r| r.unit == 1).unwrap().pin_status, "unpinned");
    assert_eq!(resumed.selections.iter().find(|r| r.unit == 2).unwrap().pin_status, "applied");
}
