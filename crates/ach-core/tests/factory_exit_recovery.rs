//! ACH-1181: a unit just outside a narrow movement limit, boxed in by its own factory, must not be commanded to
//! stand still forever. Pure snapshot only; no enemies, World or native process.
use ach_core::terrain_route_guards::RouteMovementGuard;
use ach_core::{terrain::*, terrain_navigation::*, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const CENTER: Point2 = Point2 { x: 768., z: 768. };
const STATION: Point2 = Point2 {
    x: 791.5977,
    z: 532.7376,
};

fn profile(name: &str, role: UnitRole, radius: f32, speed: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.,
        cost: ResourceAmount::new(100., 100.),
        build_time: 1.,
        build_power: 0.,
        speed,
        range: 80.,
        damage: 10.,
        role,
        build_options: vec![],
        combat: CombatProfile {
            radius,
            ground_movement: speed > 0.,
            ..Default::default()
        },
    }
}

fn unit(id: u64, definition: &str, role: UnitRole, at: Point2, speed: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: definition.into(),
        position: at,
        health: 100.,
        max_health: 100.,
        active: true,
        role,
        range: 80.,
        speed,
    }
}

struct Case {
    snapshot: ActorSnapshot,
    order: MissionOrder,
    roster: Roster,
    proposal: CommandProposal,
}

fn flat_terrain(size: Point2) -> Arc<TerrainKnowledge> {
    let cols = (size.x / 64.) as u32;
    let rows = (size.z / 64.) as u32;
    Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: size.x,
            step_z: size.z,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols,
            rows,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; (cols * rows) as usize],
        }],
        metal_nodes: vec![],
    })
}

/// Home mex site at (768,768); a lab west of the pawn blocks the straight way back.
fn case(lab_radius: f32, pawn_at: Point2, constructor: bool, frame: bool) -> Case {
    let size = Point2::new(2560., 1536.);
    let mut s = ActorSnapshot::empty(0, Tick(2445), size);
    s.known_terrain = Some(flat_terrain(size));
    s.profiles
        .insert("pawn".into(), profile("pawn", UnitRole::Combat, 11., 60.));
    s.profiles.insert(
        "lab".into(),
        profile("lab", UnitRole::Factory, lab_radius, 0.),
    );
    s.profiles.insert(
        "builder".into(),
        profile("builder", UnitRole::Builder, 13.5, 40.),
    );
    s.units.push(unit(
        1,
        "lab",
        UnitRole::Factory,
        Point2::new(1120., 736.),
        0.,
    ));
    s.units
        .push(unit(2, "pawn", UnitRole::Combat, pawn_at, 60.));
    s.own_movement_classes.insert(UnitId(2), "BOT".into());
    let mut roster = Roster::default();
    roster
        .insert(UnitId(2), ControllerId(10), UnitRole::Combat)
        .unwrap();
    if frame {
        // The second pawn: positive health, inactive (still being released), same body.
        let mut nano = unit(4, "pawn", UnitRole::Combat, Point2::new(1173., 736.), 60.);
        nano.active = false;
        s.units.push(nano);
        s.own_movement_classes.insert(UnitId(4), "BOT".into());
    }
    if constructor {
        s.units.push(unit(
            3,
            "builder",
            UnitRole::Builder,
            Point2::new(1237.4065, 736.),
            40.,
        ));
        s.own_movement_classes.insert(UnitId(3), "BOT".into());
    }
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(6000),
        Region {
            center: Point2::new(1500., 800.),
            radius: 1400.,
        },
    );
    order.deadline = Tick(5900);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let proposal = CommandProposal {
        id: ProposalId(26),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(5999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(2),
            destination: Some(STATION),
            target: None,
            pursuit: false,
        },
    };
    Case {
        snapshot: s,
        order,
        roster,
        proposal,
    }
}

fn narrow_guard() -> BTreeMap<UnitId, RouteMovementGuard> {
    BTreeMap::from([(
        UnitId(2),
        RouteMovementGuard {
            movement_limit: Some((CENTER, 256.)),
            ..Default::default()
        },
    )])
}

fn run(case: &Case, guards: &BTreeMap<UnitId, RouteMovementGuard>) -> (Option<Point2>, String) {
    run_with_navigator(case, guards, TerrainNavigator::default())
}

fn run_with_navigator(
    case: &Case,
    guards: &BTreeMap<UnitId, RouteMovementGuard>,
    mut navigator: TerrainNavigator,
) -> (Option<Point2>, String) {
    navigator.set_team_body_reservations(true);
    let (out, report) = navigator.process_with_guards(
        TerrainNavigation::Shortest,
        None,
        &case.order,
        &case.snapshot,
        &case.roster,
        vec![case.proposal.clone()],
        &BTreeSet::new(),
        guards,
    );
    let destination = match out[0].command {
        CoreCommand::CombatIntent { destination, .. } => destination,
        _ => None,
    };
    let entry = report
        .entries
        .iter()
        .find(|e| e.unit == case.proposal.command.unit())
        .expect("the navigator never processed the unit (order region, epoch or mission mismatch)");
    (
        destination,
        format!("{} wp={:?}", entry.status, entry.waypoint),
    )
}

const PAWN_START: Point2 = Point2 { x: 1195., z: 736. };
const FRAME: Point2 = Point2 { x: 1173., z: 736. };

fn guard_allows(point: Point2, from: Point2) -> bool {
    narrow_guard()[&UnitId(2)].allows_path(from, &[point])
}

/// Move the pawn to its command (it walks at most `step` units) and ask again, like consecutive ticks.
fn walk(
    case: &mut Case,
    guards: &BTreeMap<UnitId, RouteMovementGuard>,
    ticks: usize,
    step: f32,
) -> Vec<Point2> {
    let mut trail = vec![];
    for tick in 0..ticks {
        case.snapshot.tick = Tick(2445 + tick as u64 * 15);
        let goal = match case.proposal.command {
            CoreCommand::CombatIntent {
                destination: Some(goal),
                ..
            } => goal,
            _ => unreachable!(),
        };
        let pose = case
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position;
        if pose.distance(goal) < 5. {
            break; // arrived: the navigator stops routing within 4 units of the goal
        }
        let (destination, _) = run(case, guards);
        let at = case
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position;
        let target = destination.unwrap();
        let moved = if at.distance(target) <= step {
            target
        } else {
            Point2::new(
                at.x + (target.x - at.x) / at.distance(target) * step,
                at.z + (target.z - at.z) / at.distance(target) * step,
            )
        };
        case.snapshot
            .units
            .iter_mut()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position = moved;
        trail.push(moved);
    }
    trail
}

#[test]
fn boxed_in_by_an_unreleased_unit_the_pawn_steps_out_instead_of_holding_forever() {
    // Recorded ACH-1179 calibration pose: the second pawn is positive-health but inactive 22 units west,
    // the constructor 42 east, the lab behind them, and the home guard is a 256 ring the pawn starts outside.
    let c = case(42., PAWN_START, true, true);
    let guards = narrow_guard();
    let (destination, status) = run(&c, &guards);
    let destination = destination.unwrap();
    assert_ne!(destination, PAWN_START, "held at its own pose: {status}");
    assert!(
        guard_allows(destination, PAWN_START),
        "{destination:?} breaks the unit's own authority"
    );
    assert!(
        destination.distance(FRAME) + 0.001 >= PAWN_START.distance(FRAME),
        "moved closer to the unreleased unit"
    );
    assert!(
        destination.distance(Point2::new(1237.4065, 736.)) + 0.001
            >= PAWN_START.distance(Point2::new(1237.4065, 736.))
    );
    assert!(
        destination.distance(Point2::new(1120., 736.)) >= 42. + 11.,
        "inside the lab body"
    );
}

#[test]
fn repeated_ticks_clear_the_factory_and_reach_the_station_inside_the_authority() {
    let mut c = case(42., PAWN_START, true, true);
    let guards = narrow_guard();
    let trail = walk(&mut c, &guards, 60, 24.);
    let last = *trail.last().unwrap();
    assert!(
        last.distance(STATION) < 40.,
        "never recovered; stopped at {last:?}"
    );
    let mut previous = PAWN_START;
    for point in &trail {
        assert!(
            guard_allows(*point, PAWN_START),
            "{point:?} leaves the recovery allowance"
        );
        assert!(
            point.distance(Point2::new(1120., 736.)) >= 42. + 11. - 0.5,
            "{point:?} entered the lab"
        );
        previous = *point;
    }
    let _ = previous;
}

#[test]
fn the_same_pose_without_an_unreleased_neighbour_is_unchanged() {
    let c = case(42., PAWN_START, true, false);
    let (destination, status) = run(&c, &narrow_guard());
    assert_eq!(destination, Some(Point2::new(1056., 544.)), "{status}");
    assert!(status.starts_with("selected"), "{status}");
}

#[test]
fn a_neighbour_on_the_other_side_is_recovered_symmetrically() {
    let mut c = case(42., PAWN_START, false, true);
    // Unreleased unit east instead of west; station mirrored east of the pawn.
    c.snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(4))
        .unwrap()
        .position = Point2::new(1217., 736.);
    if let CoreCommand::CombatIntent { destination, .. } = &mut c.proposal.command {
        *destination = Some(Point2::new(1400., 560.));
    }
    let (destination, status) = run(&c, &BTreeMap::new());
    assert_ne!(destination, Some(PAWN_START), "{status}");
}

#[test]
fn truly_enclosed_pawn_reports_a_hold_honestly() {
    let mut c = case(42., PAWN_START, true, true);
    // Ring of unreleased bodies so close that every outward step loses clearance somewhere.
    for (n, (dx, dz)) in [
        (0., -20.),
        (0., 20.),
        (-15., 15.),
        (-15., -15.),
        (15., 15.),
        (15., -15.),
    ]
    .iter()
    .enumerate()
    {
        let mut unit = c
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(4))
            .unwrap()
            .clone();
        unit.id = UnitId(10 + n as u64);
        unit.position = Point2::new(PAWN_START.x + dx, PAWN_START.z + dz);
        c.snapshot
            .own_movement_classes
            .insert(unit.id, "BOT".into());
        c.snapshot.units.push(unit);
    }
    let (destination, status) = run(&c, &narrow_guard());
    assert_eq!(destination, Some(PAWN_START));
    assert!(
        status.starts_with("spacing_wait"),
        "a hold must not be labelled a spaced waypoint: {status}"
    );
}

#[test]
fn a_pawn_inside_its_leash_with_a_clear_path_is_untouched() {
    let c = case(42., Point2::new(1000., 640.), true, true);
    let (destination, status) = run(&c, &narrow_guard());
    assert!(destination.is_some());
    assert!(!status.contains("wait"), "{status}");
}

/// Recorded ACH-1179 pressure-v2 escort-fixed poses: a guard pawn boxed in by a STATIONARY ACTIVE builder that
/// is waiting for the escort, with no enemy and no inactive neighbour.
fn builder_case(
    pawn_at: Point2,
    station: Point2,
    blocker_at: Point2,
    blocker: (&str, f32),
    lab: bool,
) -> Case {
    let mut c = case(42., pawn_at, false, false);
    if !lab {
        c.snapshot.units.retain(|u| u.id != UnitId(1));
    }
    c.snapshot.profiles.insert(
        blocker.0.into(),
        profile(blocker.0, UnitRole::Builder, blocker.1, 40.),
    );
    c.snapshot
        .units
        .push(unit(5, blocker.0, UnitRole::Builder, blocker_at, 40.));
    c.snapshot
        .own_movement_classes
        .insert(UnitId(5), "BOT".into());
    if let CoreCommand::CombatIntent { destination, .. } = &mut c.proposal.command {
        *destination = Some(station);
    }
    c
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
fn commander_pose() -> Case {
    // About 97 from the commander: just OUTSIDE the 96 spacing.
    builder_case(
        Point2::new(951.74945, 818.96942),
        Point2::new(1931.54248, 883.42432),
        Point2::new(1031.22217, 763.85913),
        ("armcom", 14.),
        false,
    )
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
fn constructor_pose() -> Case {
    // About 58 from the constructor and 59 from the lab: INSIDE the 96 spacing.
    builder_case(
        Point2::new(1179.01001, 736.),
        Point2::new(2059.55396, 883.42432),
        Point2::new(1237.40649, 736.),
        ("armck", 13.5),
        true,
    )
}

fn site_guard() -> BTreeMap<UnitId, RouteMovementGuard> {
    // Hold occupation authority around the forward site, large enough to contain both recorded starts.
    BTreeMap::from([(
        UnitId(2),
        RouteMovementGuard {
            movement_limit: Some((Point2::new(1931.5, 883.4), 1300.)),
            ..Default::default()
        },
    )])
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
#[test]
fn a_pawn_outside_spacing_of_a_stationary_builder_still_gets_a_legal_step() {
    let c = commander_pose();
    let start = c
        .snapshot
        .units
        .iter()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position;
    for guards in [BTreeMap::new(), site_guard()] {
        let (destination, status) = run(&c, &guards);
        assert_ne!(destination, Some(start), "held at its pose: {status}");
        let step = destination.unwrap();
        // The commander is 97 away, outside its spacing band, so the step only keeps its physical clearance.
        assert!(step.distance(Point2::new(1031.22217, 763.85913)) >= 11. + 14. + 8. - 0.001);
        if let Some(g) = guards.get(&UnitId(2)) {
            assert!(
                g.allows_path(start, &[step]),
                "{step:?} breaks the unit's authority"
            );
        }
    }
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
#[test]
fn a_pawn_inside_spacing_of_a_stationary_builder_and_a_lab_gets_a_legal_step() {
    let c = constructor_pose();
    let start = c
        .snapshot
        .units
        .iter()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position;
    for guards in [BTreeMap::new(), site_guard()] {
        let (destination, status) = run(&c, &guards);
        assert_ne!(destination, Some(start), "held at its pose: {status}");
        let step = destination.unwrap();
        let builder = Point2::new(1237.40649, 736.);
        let dx = step.x - start.x;
        let dz = step.z - start.z;
        let length_squared = dx * dx + dz * dz;
        let t = (((builder.x - start.x) * dx + (builder.z - start.z) * dz)
            / length_squared.max(f32::MIN_POSITIVE))
        .clamp(0., 1.);
        let nearest = Point2::new(start.x + t * dx, start.z + t * dz);
        // Builder tactical spacing yields during release recovery; the whole emitted chord must retain
        // physical clearance, or preserve an existing physical overlap without worsening it.
        assert!(
            nearest.distance(builder) + 0.001 >= (11_f32 + 13.5 + 8.).min(start.distance(builder))
        );
        assert!(
            step.distance(Point2::new(1120., 736.)) >= 42. + 11. - 0.5,
            "{step:?} entered the lab"
        );
    }
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
#[test]
fn repeated_ticks_carry_both_recorded_poses_toward_the_forward_site() {
    for (mut c, goal) in [
        (commander_pose(), Point2::new(1931.54248, 883.42432)),
        (constructor_pose(), Point2::new(2059.55396, 883.42432)),
    ] {
        let guards = site_guard();
        let start = c
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position;
        let trail = walk(&mut c, &guards, 120, 24.);
        let last = *trail.last().unwrap();
        assert!(
            last.distance(goal) < start.distance(goal) - 300.,
            "no real progress: {start:?} -> {last:?}"
        );
        for point in &trail {
            assert!(
                guards[&UnitId(2)].allows_path(start, &[*point]),
                "{point:?} leaves the authority"
            );
        }
    }
}

#[test]
fn a_mover_without_a_blocking_builder_keeps_its_ordinary_route() {
    let mut c = commander_pose();
    c.snapshot.units.retain(|u| u.id != UnitId(5));
    let (destination, status) = run(&c, &site_guard());
    assert!(status.starts_with("selected"), "{status}");
    assert!(
        destination.unwrap()
            != c.snapshot
                .units
                .iter()
                .find(|u| u.id == UnitId(2))
                .unwrap()
                .position
    );
}

#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
#[test]
fn a_builder_that_cannot_be_cleared_in_enclosed_geometry_is_reported_as_a_wait() {
    let mut c = constructor_pose();
    for (n, (dx, dz)) in [
        (0., -20.),
        (0., 20.),
        (-15., 15.),
        (-15., -15.),
        (15., 15.),
        (15., -15.),
    ]
    .iter()
    .enumerate()
    {
        let mut unit = c
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(5))
            .unwrap()
            .clone();
        unit.id = UnitId(30 + n as u64);
        unit.position = Point2::new(1179.01001 + dx, 736. + dz);
        c.snapshot
            .own_movement_classes
            .insert(unit.id, "BOT".into());
        c.snapshot.units.push(unit);
    }
    let (destination, status) = run(&c, &BTreeMap::new());
    assert_eq!(destination, Some(Point2::new(1179.01001, 736.)));
    assert!(status.starts_with("spacing_wait"), "{status}");
}

/// ACH-1189: plateau layout A at the horizon. The armrock released at the exit (1196,736) with an unreleased armpw
/// frame 23 west, an idle constructor 96 away south-east (just outside the spacing band) and the idle commander;
/// the Defend guard is the 256 ring around the home mex that the exit already lies outside.
fn plateau_pose(station: Point2) -> Case {
    let mut c = case(42., Point2::new(1196., 736.), false, true);
    c.snapshot.profiles.insert(
        "builder".into(),
        profile("builder", UnitRole::Builder, 13.5, 40.),
    );
    for (id, at) in [(5, Point2::new(1284., 775.)), (6, Point2::new(760., 817.))] {
        c.snapshot
            .units
            .push(unit(id, "builder", UnitRole::Builder, at, 40.));
        c.snapshot
            .own_movement_classes
            .insert(UnitId(id), "BOT".into());
    }
    if let CoreCommand::CombatIntent { destination, .. } = &mut c.proposal.command {
        *destination = Some(station);
    }
    c
}

const PLATEAU_STATIONS: [Point2; 3] = [
    Point2 {
        x: 791.5977,
        z: 532.7376,
    },
    Point2 { x: 700., z: 900. },
    Point2 { x: 900., z: 640. },
];

#[test]
fn a_released_unit_boxed_by_a_frame_and_a_builder_just_outside_spacing_still_gets_a_legal_step() {
    for station in PLATEAU_STATIONS {
        let c = plateau_pose(station);
        let start = Point2::new(1196., 736.);
        let (destination, status) = run(&c, &narrow_guard());
        let step = destination.unwrap();
        assert_ne!(step, start, "held at the exit toward {station:?}: {status}");
        assert!(
            guard_allows(step, start),
            "{step:?} breaks the unit's authority"
        );
        // The unreleased frame keeps its non-decreasing clearance; every other body only its physical clearance.
        assert!(step.distance(FRAME) + 0.001 >= start.distance(FRAME));
        for (at, radius) in [
            (Point2::new(1284., 775.), 13.5),
            (Point2::new(760., 817.), 13.5),
        ] {
            assert!(
                step.distance(at) >= 12. + radius + 8. - 0.001,
                "{step:?} touches the body at {at:?}"
            );
        }
        assert!(
            step.distance(Point2::new(1120., 736.)) >= 42. + 12. - 0.5,
            "{step:?} entered the lab"
        );
    }
}

#[test]
fn repeated_ticks_carry_the_released_unit_away_from_the_exit_under_its_authority() {
    let station = PLATEAU_STATIONS[0];
    let mut c = plateau_pose(station);
    let start = Point2::new(1196., 736.);
    let trail = walk(&mut c, &narrow_guard(), 120, 24.);
    let last = *trail.last().unwrap();
    assert!(
        last.distance(station) < start.distance(station) - 150.,
        "no real progress: {last:?}"
    );
    for point in &trail {
        assert!(
            guard_allows(*point, start),
            "{point:?} leaves the authority"
        );
        assert!(
            point.distance(Point2::new(1120., 736.)) >= 42. + 12. - 0.5,
            "{point:?} entered the lab"
        );
    }
}

#[test]
fn a_unit_inside_every_neighbours_physical_clearance_is_still_reported_as_a_wait() {
    let mut c = plateau_pose(PLATEAU_STATIONS[0]);
    for (n, (dx, dz)) in [
        (0., -24.),
        (0., 24.),
        (-20., 18.),
        (-20., -18.),
        (22., 20.),
        (22., -20.),
    ]
    .iter()
    .enumerate()
    {
        let mut unit = c
            .snapshot
            .units
            .iter()
            .find(|u| u.id == UnitId(5))
            .unwrap()
            .clone();
        unit.id = UnitId(40 + n as u64);
        unit.position = Point2::new(1196. + dx, 736. + dz);
        c.snapshot
            .own_movement_classes
            .insert(unit.id, "BOT".into());
        c.snapshot.units.push(unit);
    }
    let (destination, status) = run(&c, &narrow_guard());
    assert_eq!(destination, Some(Point2::new(1196., 736.)));
    assert!(status.starts_with("spacing_wait"), "{status}");
}

const CONTESTED_BLOCKER: UnitId = UnitId(4_294_967_325);
const CONTESTED_START: Point2 = Point2::new(1012., 2432.);
const CONTESTED_FRAME: UnitId = UnitId(4_294_967_327);

fn run_with_combat_egress_recovery(case: &Case) -> (Option<Point2>, String) {
    let mut navigator = TerrainNavigator::default();
    navigator.set_combat_egress_recovery(true);
    run_with_navigator(case, &BTreeMap::new(), navigator)
}

#[expect(
    clippy::excessive_precision,
    reason = "Exact archived f32 positions from egress-analysis-receipt.json."
)]
fn contested_resource_exit() -> Case {
    // Contested Resource 01 seed 3 at tick 7440. The four combat peers surround the
    // blocker with a maximum bearing gap of 119.6205 degrees. Flat terrain isolates
    // that geometry and the captured factory and unreleased constructor positions.
    let size = Point2::new(4096., 4096.);
    let mut snapshot = ActorSnapshot::empty(0, Tick(7440), size);
    snapshot.known_terrain = Some(flat_terrain(size));
    for (name, role, radius, speed) in [
        ("armlab", UnitRole::Factory, 42., 0.),
        ("armck", UnitRole::Builder, 13.5, 36.),
        ("armwar", UnitRole::Combat, 15., 45.),
        ("armpw", UnitRole::Combat, 11., 87.),
        ("armrock", UnitRole::Combat, 12., 50.7),
    ] {
        snapshot
            .profiles
            .insert(name.into(), profile(name, role, radius, speed));
    }
    for (id, name, at) in [
        (4_294_967_300, "armlab", Point2::new(928., 2432.)),
        (
            4_294_967_315,
            "armpw",
            Point2::new(992.149658203125, 2463.538818359375),
        ),
        (
            4_294_967_318,
            "armrock",
            Point2::new(1055.5076904296875, 2464.06884765625),
        ),
        (
            4_294_967_321,
            "armpw",
            Point2::new(981.2171630859375, 2374.574462890625),
        ),
        (CONTESTED_BLOCKER.0, "armwar", CONTESTED_START),
        (CONTESTED_FRAME.0, "armck", Point2::new(983.5, 2432.)),
        (
            8_589_934_618,
            "armrock",
            Point2::new(1055.658447265625, 2400.327880859375),
        ),
    ] {
        let profile = &snapshot.profiles[name];
        let mut body = unit(id, name, profile.role, at, profile.speed);
        body.active = body.id != CONTESTED_FRAME;
        if body.speed > 0. {
            snapshot.own_movement_classes.insert(body.id, "BOT".into());
        }
        snapshot.units.push(body);
    }
    let goal = Point2::new(1064.2257080078125, 2206.981201171875);
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(18000),
        Region {
            center: goal,
            radius: 256.,
        },
    );
    let mut roster = Roster::default();
    roster
        .insert(CONTESTED_BLOCKER, ControllerId(10), UnitRole::Combat)
        .unwrap();
    let proposal = CommandProposal {
        id: ProposalId(26),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(18000),
        command: CoreCommand::CombatIntent {
            unit: CONTESTED_BLOCKER,
            destination: Some(goal),
            target: None,
            pursuit: false,
        },
    };
    Case {
        snapshot,
        order,
        roster,
        proposal,
    }
}

#[test]
fn four_combat_peers_do_not_pin_a_factory_exit_blocker_in_spacing_wait() {
    let c = contested_resource_exit();
    let (destination, status) = run_with_combat_egress_recovery(&c);
    let step = destination.unwrap();
    assert_ne!(step, CONTESTED_START, "held at the exit: {status}");
    assert!(status.starts_with("spaced_waypoint"), "{status}");
    assert!(c.order.region.contains(step));
    assert!(step.distance(CONTESTED_START) <= 48.001, "{step:?}");

    let dx = step.x - CONTESTED_START.x;
    let dz = step.z - CONTESTED_START.z;
    let length_squared = dx * dx + dz * dz;
    for body in c
        .snapshot
        .units
        .iter()
        .filter(|u| u.id != CONTESTED_BLOCKER)
    {
        let p = body.position;
        let t = (((p.x - CONTESTED_START.x) * dx + (p.z - CONTESTED_START.z) * dz)
            / length_squared)
            .clamp(0., 1.);
        let nearest = Point2::new(CONTESTED_START.x + t * dx, CONTESTED_START.z + t * dz);
        let radius = c.snapshot.profiles[&body.definition].combat.radius;
        let clearance = if body.role == UnitRole::Factory {
            15. + radius
        } else {
            (15. + radius + 8.).min(CONTESTED_START.distance(p))
        };
        assert!(
            nearest.distance(p) + 0.001 >= clearance,
            "{step:?} cuts through {:?}",
            body.id
        );
    }
}

#[test]
fn four_combat_peers_preserve_spacing_wait_with_legacy_navigation() {
    let c = contested_resource_exit();
    let (destination, status) = run(&c, &BTreeMap::new());
    assert_eq!(destination, Some(CONTESTED_START), "{status}");
    assert!(status.starts_with("spacing_wait"), "{status}");
}

#[test]
fn four_combat_peers_keep_normal_spacing_without_an_immovable_neighbor() {
    let mut c = contested_resource_exit();
    c.snapshot.units.retain(|u| u.id != CONTESTED_FRAME);
    c.snapshot.own_movement_classes.remove(&CONTESTED_FRAME);
    let (destination, status) = run_with_combat_egress_recovery(&c);
    assert_eq!(destination, Some(CONTESTED_START), "{status}");
    assert!(status.starts_with("spacing_wait"), "{status}");
}

#[test]
fn a_primary_escape_with_normal_combat_spacing_takes_precedence() {
    let mut c = contested_resource_exit();
    // Remove the two eastern combat peers to leave an escape gap to the east.
    c.snapshot.units.retain(|u| u.definition != "armrock");
    let (destination, status) = run_with_combat_egress_recovery(&c);
    let step = destination.unwrap();
    assert_ne!(step, CONTESTED_START, "{status}");
    for peer in c.snapshot.units.iter().filter(|u| u.definition == "armpw") {
        // The distance from the peer is nondecreasing along the whole issued step
        // when the displacement and the vector toward the peer have dot product <= 0.
        let toward_peer = (step.x - CONTESTED_START.x) * (peer.position.x - CONTESTED_START.x)
            + (step.z - CONTESTED_START.z) * (peer.position.z - CONTESTED_START.z);
        assert!(toward_peer <= 0., "{step:?} reduced the normal spacing");
    }
}
