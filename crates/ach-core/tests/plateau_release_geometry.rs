//! ACH-1189: captured plateau release geometry, with terrain relaxed to clear.
//! This isolates authority/body infeasibility; it does not create a native World.
use ach_core::{terrain::*, terrain_navigation::*, terrain_route_guards::RouteMovementGuard, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const ROCK: Point2 = Point2 { x: 1196., z: 736. };
// The subsequent real native pose from the v2 qualifier, not a full waypoint.
const PARTIAL_ROCK: Point2 = Point2 {
    x: 1200.1808,
    z: 743.6712,
};
const FRAME: Point2 = Point2 { x: 1173., z: 736. };
const PARTIAL_FRAME: Point2 = Point2 { x: 1175.9, z: 736. };
const BUILDER: Point2 = Point2 {
    x: 1284.0206,
    z: 775.0316,
};
const GOAL: Point2 = Point2 {
    x: 887.6093,
    z: 699.0345,
};

fn guard() -> RouteMovementGuard {
    RouteMovementGuard {
        movement_limit: Some((Point2::new(768., 768.), 256.)),
        ..Default::default()
    }
}

fn snapshot(builder: bool) -> ActorSnapshot {
    let size = Point2::new(4096., 4096.);
    let mut s = ActorSnapshot::empty(0, Tick(8328), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 4096.,
            step_z: 4096.,
            values: vec![10.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "bot2".into(),
            cols: 64,
            rows: 64,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 64 * 64],
        }],
        metal_nodes: vec![],
    }));
    let mut bodies = vec![
        (1, "armrock", UnitRole::Combat, ROCK, 12., 50.7, true),
        (2, "armpw", UnitRole::Combat, FRAME, 11., 87., false),
        (
            3,
            "armlab",
            UnitRole::Factory,
            Point2::new(1120., 736.),
            42.,
            0.,
            true,
        ),
    ];
    if builder {
        bodies.push((4, "armck", UnitRole::Builder, BUILDER, 13.5, 36., true));
    }
    for (id, name, role, position, radius, speed, active) in bodies {
        s.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                health: 100.,
                cost: ResourceAmount::new(100., 100.),
                build_time: 1.,
                build_power: 0.,
                speed,
                range: 0.,
                damage: 0.,
                role,
                build_options: vec![],
                combat: CombatProfile {
                    radius,
                    ground_movement: speed > 0.,
                    ..Default::default()
                },
            },
        );
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position,
            health: 100.,
            max_health: 100.,
            active,
            role,
            range: 0.,
            speed,
        });
        if speed > 0. {
            s.own_movement_classes.insert(UnitId(id), "bot2".into());
        }
    }
    s
}

fn command(builder: bool, guarded: bool) -> (Point2, String) {
    command_with_blocker_role(builder, guarded, UnitRole::Builder)
}

fn command_with_blocker_role(
    builder: bool,
    guarded: bool,
    blocker_role: UnitRole,
) -> (Point2, String) {
    let mut s = snapshot(builder);
    if let Some(blocker) = s.units.iter_mut().find(|u| u.id == UnitId(4)) {
        blocker.role = blocker_role;
        s.profiles.get_mut("armck").unwrap().role = blocker_role;
    }
    command_for_snapshot(&s, guarded)
}

fn command_for_snapshot(s: &ActorSnapshot, guarded: bool) -> (Point2, String) {
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(1040), UnitRole::Combat)
        .unwrap();
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Defend,
        Tick(181),
        Tick(9000),
        Region {
            center: Point2::new(2048., 2048.),
            radius: 5792.6187,
        },
    );
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::ProtectUntil {
        target: UnitId(99),
        tick: Tick(9000),
    };
    order
        .validate(s.tick)
        .expect("captured Defend contract must be valid");
    let proposal = CommandProposal {
        id: ProposalId(788),
        owner: ControllerId(1040),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(9000),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(GOAL),
            target: None,
            pursuit: false,
        },
    };
    let guards = if guarded {
        BTreeMap::from([(UnitId(1), guard())])
    } else {
        BTreeMap::new()
    };
    let mut navigator = TerrainNavigator::default();
    navigator.set_team_body_reservations(true);
    let (out, report) = navigator.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &order,
        s,
        &roster,
        vec![proposal],
        &BTreeSet::new(),
        &guards,
    );
    let entry = report
        .entries
        .iter()
        .find(|e| e.unit == UnitId(1))
        .expect("rock must be processed");
    let CoreCommand::CombatIntent {
        destination: Some(p),
        ..
    } = out[0].command
    else {
        panic!("missing destination")
    };
    (p, entry.status.clone())
}

fn segment_distance(a: Point2, b: Point2, c: Point2) -> f64 {
    let (dx, dz) = (f64::from(b.x - a.x), f64::from(b.z - a.z));
    let length = dx * dx + dz * dz;
    let t = if length == 0. {
        0.
    } else {
        ((f64::from(c.x - a.x) * dx + f64::from(c.z - a.z) * dz) / length).clamp(0., 1.)
    };
    (f64::from(a.x - c.x) + t * dx).hypot(f64::from(a.z - c.z) + t * dz)
}

#[test]
fn observed_plateau_pose_takes_a_guard_and_body_clear_step_with_the_builder_exception() {
    let (destination, status) = command(true, true);
    assert_ne!(
        destination, ROCK,
        "recorded plateau pose still waits: {status}"
    );
    assert!(destination.distance(ROCK) <= 48.001);
    assert!(guard().allows_path(ROCK, &[destination]));
    assert!(segment_distance(ROCK, destination, FRAME) + 0.001 >= 23.);
    assert!(segment_distance(ROCK, destination, BUILDER) + 0.001 >= 12. + 13.5 + 8.);
    assert!(
        segment_distance(ROCK, destination, BUILDER) < 96.,
        "fixture must exercise the builder soft-spacing exception"
    );
    assert_eq!(status, "spaced_waypoint");
}

#[test]
fn every_existing_escape_step_breaks_observed_authority_or_a_reserved_body() {
    let mut passing = 0;
    for step in [16., 32., 48.] {
        for direction in 0..16 {
            let angle = direction as f32 * std::f32::consts::TAU / 16.;
            let point = Point2::new(ROCK.x + angle.cos() * step, ROCK.z + angle.sin() * step);
            let allowed = guard().allows_path(ROCK, &[point])
                && segment_distance(ROCK, point, FRAME) + 0.001 >= 23.
                && segment_distance(ROCK, point, BUILDER) + 0.001 >= 96.;
            passing += usize::from(allowed);
        }
    }
    assert_eq!(
        passing, 0,
        "a bounded escape exists under the unchanged constraints"
    );
}

#[test]
fn an_active_combat_body_keeps_soft_spacing_when_another_inactive_frame_triggers_the_ring() {
    // The inactive armpw remains in the snapshot, so this checks admission of a
    // candidate against the active peer, independently of who triggers the ring.
    let (destination, status) = command_with_blocker_role(true, true, UnitRole::Combat);
    assert_eq!(
        destination, ROCK,
        "escape spent an active combat peer's soft spacing: {status}"
    );
    assert_eq!(status, "spacing_wait");
}

#[test]
fn repeated_steps_toward_the_captured_station_keep_authority_and_all_physical_bodies_clear() {
    let mut s = snapshot(true);
    let mut position = ROCK;
    for tick in 0..30 {
        if position.distance(GOAL) < 4. {
            break;
        }
        s.tick = Tick(8328 + tick * 15);
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(1))
            .unwrap()
            .position = position;
        let (destination, _) = command_for_snapshot(&s, true);
        assert!(guard().allows_path(position, &[destination]));
        for (body, minimum) in [
            (FRAME, 23.),
            (BUILDER, 25.5),
            (Point2::new(1120., 736.), 54.),
        ] {
            assert!(
                segment_distance(position, destination, body) + 0.001 >= minimum,
                "emitted chord crosses body: {position:?} -> {destination:?}, body {body:?}"
            );
        }
        let distance = position.distance(destination);
        if distance <= 24. {
            position = destination;
        } else {
            position = Point2::new(
                position.x + (destination.x - position.x) * 24. / distance,
                position.z + (destination.z - position.z) * 24. / distance,
            );
        }
    }
    assert!(
        position.distance(GOAL) < ROCK.distance(GOAL) - 150.,
        "bounded recovery made no useful progress: {position:?}"
    );
}

#[test]
fn moving_the_constructor_away_restores_a_legal_rock_step_without_widening_authority() {
    let (destination, status) = command(false, true);
    assert_ne!(
        destination, ROCK,
        "constructor-free control still waits: {status}"
    );
    assert!(guard().allows_path(ROCK, &[destination]));
    assert!(segment_distance(ROCK, destination, FRAME) + 0.001 >= 23.);
}

#[test]
fn removing_the_home_guard_restores_clearance_but_is_not_an_authorized_fix() {
    let (destination, status) = command(true, false);
    assert_ne!(destination, ROCK, "unguarded control still waits: {status}");
    assert!(segment_distance(ROCK, destination, FRAME) + 0.001 >= 23.);
    assert!(segment_distance(ROCK, destination, BUILDER) + 0.001 >= 96.);
}

#[test]
fn captured_partial_native_pose_still_gets_a_guard_and_body_clear_escape() {
    let mut s = snapshot(true);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position = PARTIAL_ROCK;
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position = PARTIAL_FRAME;
    let (destination, status) = command_for_snapshot(&s, true);
    assert_ne!(
        destination, PARTIAL_ROCK,
        "partial native pose still waits: {status}"
    );
    assert!(destination.distance(PARTIAL_ROCK) <= 48.001);
    assert!(guard().allows_path(PARTIAL_ROCK, &[destination]));
    assert!(
        segment_distance(PARTIAL_ROCK, destination, PARTIAL_FRAME) + 0.001
            >= f64::from(PARTIAL_ROCK.distance(PARTIAL_FRAME))
    );
    assert!(segment_distance(PARTIAL_ROCK, destination, BUILDER) + 0.001 >= 33.5);
    assert!(segment_distance(PARTIAL_ROCK, destination, Point2::new(1120., 736.)) > 54.);
}

#[test]
fn fractional_movement_from_both_recorded_poses_keeps_recovering() {
    for (start, frame) in [(ROCK, FRAME), (PARTIAL_ROCK, PARTIAL_FRAME)] {
        // Deterministic varying fractions keep every realized motion strictly
        // shorter than the emitted command, including the first 16-unit escape.
        let mut s = snapshot(true);
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position = frame;
        let mut position = start;
        for tick in 0..120 {
            if position.distance(GOAL) < 4. {
                break;
            }
            s.tick = Tick(8328 + tick * 3);
            s.units
                .iter_mut()
                .find(|u| u.id == UnitId(1))
                .unwrap()
                .position = position;
            let (destination, status) = command_for_snapshot(&s, true);
            assert_ne!(
                destination, position,
                "fractional recovery stalled at {position:?}: {status}"
            );
            assert!(guard().allows_path(position, &[destination]));
            assert!(
                segment_distance(position, destination, frame) + 0.001
                    >= f64::from(position.distance(frame).min(96.)),
                "fractional recovery spent inactive fighter spacing debt"
            );
            for (body, minimum) in [
                (frame, 23.),
                (BUILDER, 25.5),
                (Point2::new(1120., 736.), 54.),
            ] {
                assert!(
                    segment_distance(position, destination, body) + 0.001 >= minimum,
                    "emitted partial-recovery chord crosses {body:?}"
                );
            }
            let fraction = [0.2, 0.35, 0.5, 0.25, 0.4][tick as usize % 5];
            let distance = position.distance(destination);
            let travel = distance.min(24.) * fraction;
            position = Point2::new(
                position.x + (destination.x - position.x) * travel / distance,
                position.z + (destination.z - position.z) * travel / distance,
            );
        }
        assert!(
            position.distance(GOAL) < start.distance(GOAL) - 150.,
            "fractional recovery made no useful progress from {start:?}: {position:?}"
        );
    }
}

#[test]
fn builder_physical_overlap_debt_never_allows_an_inward_or_crossing_emitted_chord() {
    let mut s = snapshot(true);
    let builder = Point2::new(ROCK.x + 20., ROCK.z + 10.);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(4))
        .unwrap()
        .position = builder;
    let initial = segment_distance(ROCK, ROCK, builder);
    assert!(
        initial < 12. + 13.5,
        "fixture must begin with physical overlap debt"
    );
    let (destination, _) = command_for_snapshot(&s, true);
    assert!(guard().allows_path(ROCK, &[destination]));
    assert!(
        segment_distance(ROCK, destination, builder) + 0.001 >= initial,
        "recovery worsened an existing physical overlap"
    );
    assert!(segment_distance(ROCK, destination, FRAME) + 0.001 >= 23.);
}
