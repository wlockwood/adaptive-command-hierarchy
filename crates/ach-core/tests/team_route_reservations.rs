use ach_core::{terrain::*, terrain_navigation::*, *};
use std::{collections::BTreeSet, sync::Arc};

fn fixture() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let size = Point2::new(1024., 768.);
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), size);
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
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
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(160., 160.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 80.,
        speed: 60.,
    });
    snapshot.profiles.insert(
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
    snapshot
        .own_movement_classes
        .insert(UnitId(1), "BOT".into());
    let order = MissionOrder::new(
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
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let proposal = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(2999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(600., 160.)),
            target: None,
            pursuit: false,
        },
    };
    (snapshot, order, roster, proposal)
}

fn add_body(snapshot: &mut ActorSnapshot, position: Point2, radius: f32) {
    let mut unit = snapshot.units[0].clone();
    unit.id = UnitId(2);
    unit.definition = "other".into();
    unit.position = position;
    snapshot.units.push(unit);
    let mut profile = snapshot.profiles["mover"].clone();
    profile.name = "other".into();
    profile.combat.radius = radius;
    snapshot.profiles.insert("other".into(), profile);
    snapshot
        .own_movement_classes
        .insert(UnitId(2), "BOT".into());
}

fn destination(proposal: &CommandProposal) -> Point2 {
    match proposal.command {
        CoreCommand::CombatIntent {
            destination: Some(point),
            ..
        } => point,
        _ => panic!("expected a combat destination"),
    }
}

fn run(
    navigator: &mut TerrainNavigator,
    mode: TerrainNavigation,
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    roster: &Roster,
    proposal: &CommandProposal,
) -> (CommandProposal, TerrainNavigationReport) {
    let (mut commands, report) = navigator.process(
        mode,
        None,
        order,
        snapshot,
        roster,
        vec![proposal.clone()],
        &BTreeSet::new(),
    );
    assert_eq!(commands.len(), 1, "the sibling must receive no command");
    (commands.remove(0), report)
}

// Independent geometry assertion over the actual emitted movement chord.
fn chord_clearance(start: Point2, end: Point2, body: Point2) -> f32 {
    let dx = end.x - start.x;
    let dz = end.z - start.z;
    let length_squared = dx * dx + dz * dz;
    let t = if length_squared == 0. {
        0.
    } else {
        (((body.x - start.x) * dx + (body.z - start.z) * dz) / length_squared).clamp(0., 1.)
    };
    body.distance(Point2::new(start.x + dx * t, start.z + dz * t))
}

#[test]
fn team_waypoints_reserve_sibling_reserve_and_scout_bodies_absent_from_the_command_batch() {
    for (label, owner) in [
        ("sibling platoon", Some(ControllerId(20))),
        ("reserve", None),
        ("scout", Some(ControllerId(30))),
    ] {
        let (mut snapshot, order, mut roster, proposal) = fixture();
        let body = destination(&proposal);
        add_body(&mut snapshot, body, 100.);
        if let Some(owner) = owner {
            roster.insert(UnitId(2), owner, UnitRole::Combat).unwrap();
        }
        let mut navigator = TerrainNavigator::default();
        navigator.set_team_body_reservations(true);
        let (issued, report) = run(
            &mut navigator,
            TerrainNavigation::Shortest,
            &snapshot,
            &order,
            &roster,
            &proposal,
        );
        let waypoint = destination(&issued);
        // 12 mover radius + 100 peer radius + 8 margin exceeds ordinary 96 spacing.
        assert!(
            waypoint.distance(body) >= 120. - 0.001,
            "{label}: {waypoint:?}"
        );
        assert!(
            chord_clearance(snapshot.units[0].position, waypoint, body) >= 120. - 0.001,
            "{label}: movement must also clear the observed body"
        );
        assert_eq!(report.entries[0].goal, body);
        assert_eq!(report.entries[0].waypoint, Some(waypoint));
        assert_eq!(issued.owner, proposal.owner);
        assert_eq!(issued.epoch, proposal.epoch);
        assert_eq!(issued.mission, proposal.mission);
    }
}

#[test]
fn team_route_chords_cannot_cross_an_uncommanded_scout_behind_a_clear_waypoint() {
    let (mut snapshot, order, mut roster, proposal) = fixture();
    let body = Point2::new(360., 160.);
    add_body(&mut snapshot, body, 12.);
    roster
        .insert(UnitId(2), ControllerId(30), UnitRole::Combat)
        .unwrap();
    assert!(destination(&proposal).distance(body) > 96.);
    let mut navigator = TerrainNavigator::default();
    navigator.set_team_body_reservations(true);
    let (issued, report) = run(
        &mut navigator,
        TerrainNavigation::Shortest,
        &snapshot,
        &order,
        &roster,
        &proposal,
    );
    let waypoint = destination(&issued);
    assert!(waypoint.distance(body) >= 96. - 0.001);
    assert!(
        chord_clearance(snapshot.units[0].position, waypoint, body) >= 96. - 0.001,
        "a clear endpoint cannot authorize crossing the scout: {waypoint:?}"
    );
    assert_eq!(report.entries[0].waypoint, Some(waypoint));
}

#[test]
fn default_and_explicitly_disabled_reservations_preserve_legacy_routes() {
    let (mut snapshot, order, roster, proposal) = fixture();
    add_body(&mut snapshot, Point2::new(360., 160.), 12.);
    let mut default = TerrainNavigator::default();
    let mut disabled = TerrainNavigator::default();
    disabled.set_team_body_reservations(false);
    for navigator in [&mut default, &mut disabled] {
        let (issued, report) = run(
            navigator,
            TerrainNavigation::Shortest,
            &snapshot,
            &order,
            &roster,
            &proposal,
        );
        assert_eq!(issued, proposal);
        assert_eq!(report.entries[0].waypoint, Some(destination(&proposal)));
    }
}

#[test]
fn navigation_off_preserves_commands_even_when_team_reservations_are_enabled() {
    let (mut snapshot, order, roster, proposal) = fixture();
    add_body(&mut snapshot, destination(&proposal), 100.);
    let mut navigator = TerrainNavigator::default();
    navigator.set_team_body_reservations(true);
    let (issued, report) = run(
        &mut navigator,
        TerrainNavigation::Off,
        &snapshot,
        &order,
        &roster,
        &proposal,
    );
    assert_eq!(issued, proposal);
    assert!(report.entries.is_empty());
}

#[test]
fn dead_uncommanded_bodies_do_not_reserve_team_route_stations() {
    let (mut snapshot, order, roster, proposal) = fixture();
    add_body(&mut snapshot, destination(&proposal), 100.);
    snapshot.units[1].health = 0.;
    let mut navigator = TerrainNavigator::default();
    navigator.set_team_body_reservations(true);
    let (issued, _) = run(
        &mut navigator,
        TerrainNavigation::Shortest,
        &snapshot,
        &order,
        &roster,
        &proposal,
    );
    assert_eq!(issued, proposal);
}

#[test]
fn team_reservation_spacing_debt_allows_outward_escape_but_no_inward_or_crossing_shortcut() {
    for (goal, expected) in [
        (Point2::new(452., 160.), Point2::new(452., 160.)),
        (Point2::new(484., 160.), Point2::new(468., 160.)),
        (Point2::new(612., 160.), Point2::new(468., 160.)),
    ] {
        let (mut snapshot, order, roster, mut proposal) = fixture();
        snapshot.units[0].position = Point2::new(468., 160.);
        add_body(&mut snapshot, Point2::new(500., 160.), 12.);
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposal.command {
            *destination = Some(goal);
        }
        let mut navigator = TerrainNavigator::default();
        navigator.set_team_body_reservations(true);
        let (issued, _) = run(
            &mut navigator,
            TerrainNavigation::Shortest,
            &snapshot,
            &order,
            &roster,
            &proposal,
        );
        assert_eq!(destination(&issued), expected, "requested goal: {goal:?}");
    }
}
