//! Actual CombatStepper drive kernel, no strategic World or bot episode.
use ach_core::{ActorSnapshot, Point2, UnitId};
#[path = "../../ach-core/src/ground_forecast.rs"]
#[expect(dead_code, reason = "This kernel certificate includes the shared source but exercises only its required motion primitives.")]
mod shared_forecast;
use shared_forecast as ground_forecast;
pub mod team {
    pub mod reserve_delivery_types {
        pub use ach_core::team::reserve_delivery_types::*;
    }
}
#[path = "../../ach-core/src/team/reserve_delivery_motion.rs"]
#[expect(dead_code, reason = "This kernel certificate includes the shared source but exercises only its required motion primitives.")]
mod candidate_motion;
#[path = "../src/reserve_motion.rs"]
mod source_tracker;
use minibar::{
    CombatCommand, CombatDefinitionId, CombatSpawn, CombatStepper, CombatantUpdate, MovementDef,
    Terrain, UnitDef, Vec2,
};
use std::{collections::BTreeMap, sync::Arc};

fn profiles() -> BTreeMap<String, MovementDef> {
    serde_json::from_str(include_str!("fixtures/reserve-motion-profiles.json")).unwrap()
}
fn kernel(
    movement: MovementDef,
    start: Point2,
    heading: f32,
    speed: f32,
    goal: Point2,
) -> CombatStepper {
    let mut native = CombatStepper::new(
        Terrain::flat(4096., 4096., 16.),
        vec![Arc::new(UnitDef {
            name: "source motion only".into(),
            health: 100.,
            movement,
            ..Default::default()
        })],
        7,
    );
    native
        .insert(CombatSpawn {
            key: 1,
            side: 0,
            definition: CombatDefinitionId(0),
            position: Vec2::new(start.x, start.z),
            heading,
            hp: None,
        })
        .unwrap();
    native
        .update(
            1,
            CombatantUpdate {
                speed: Some(speed),
                ..Default::default()
            },
        )
        .unwrap();
    native
        .set_command(
            1,
            CombatCommand {
                target: None,
                destination: Some(Vec2::new(goal.x, goal.z)),
                throttle: 1.,
            },
        )
        .unwrap();
    native
}
fn motion(m: &MovementDef, heading: f32, speed: f32) -> shared_forecast::GroundMotion {
    shared_forecast::GroundMotion {
        heading,
        velocity: Point2::new(heading.cos() * speed, heading.sin() * speed),
        acceleration: m.acceleration,
        braking: m.braking,
        turn_rate_degrees: m.turn_rate,
        reverse_speed: m.reverse_speed,
        turn_in_place: m.turn_in_place,
        turn_in_place_angle_limit: m.turn_in_place_angle_limit,
    }
}
#[test]
fn native_insert_initializes_drive_to_zero_before_any_update() {
    let movement = profiles().remove("armpw").unwrap();
    let mut native = CombatStepper::new(
        Terrain::flat(4096., 4096., 16.),
        vec![Arc::new(UnitDef {
            name: "source initial protocol".into(),
            health: 100.,
            movement,
            ..Default::default()
        })],
        7,
    );
    native
        .insert(CombatSpawn {
            key: 1,
            side: 0,
            definition: CombatDefinitionId(0),
            position: Vec2::new(2320., 1984.),
            heading: 0.,
            hp: None,
        })
        .unwrap();
    assert_eq!(native.combatant(1).unwrap().speed, 0.);
}
fn actor(
    m: &MovementDef,
    tick: u64,
    position: Point2,
    heading: f32,
    braking: bool,
) -> ach_core::ActorSnapshot {
    use ach_core::*;
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(4096., 4096.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "source".into(),
        position,
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: m.max_speed,
    });
    s.profiles.insert(
        "source".into(),
        UnitProfile {
            name: "source".into(),
            health: 100.,
            cost: ResourceAmount::new(1., 0.),
            build_time: 1.,
            build_power: 0.,
            speed: m.max_speed,
            range: 100.,
            damage: 1.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                ground_movement: true,
                radius: m.radius,
                acceleration: m.acceleration,
                braking: m.braking,
                reverse_speed: m.reverse_speed,
                turn_rate_degrees: m.turn_rate,
                turn_in_place: m.turn_in_place,
                turn_in_place_angle_limit: m.turn_in_place_angle_limit,
                ..Default::default()
            },
        },
    );
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading,
            realized_velocity: Some(Point2::new(0., 0.)),
        },
    );
    s.own_ground_motion.insert(
        UnitId(1),
        OwnGroundMotion {
            route_destination: None,
            drive_speed: (tick == 0).then_some(DriveSpeedInterval {
                lower: 0.,
                upper: 0.,
            }),
            braking_only: braking,
        },
    );
    s
}
#[test]
fn conservative_native_turn_brake_recovery_never_leaves_original_cap() {
    use ach_core::*;
    let start = Point2::new(2320., 1984.);
    let center = Point2::new(2048., 2048.);
    let mut slowest = 0;
    for (name, m) in profiles() {
        for h in 0..16 {
            let heading = h as f32 * std::f32::consts::TAU / 16.;
            let distance = start.distance(center);
            let step = (m.radius * 4.).clamp(32., 64.);
            let goal = Point2::new(
                start.x + (center.x - start.x) * step / distance,
                start.z + (center.z - start.z) * step / distance,
            );
            let guard = ach_core::terrain_route_guards::RouteMovementGuard {
                maximum_distance: Some((center, 256.)),
                ..Default::default()
            };
            let mut native = kernel(m.clone(), start, heading, 0., goal);
            let mut tracker = source_tracker::DriveTracker::default();
            let mut s = actor(&m, 0, start, heading, true);
            tracker.observe(&mut s);
            let mut first_eight = None;
            for tick in 0..300 {
                let motion = candidate_motion::Motion::from_snapshot(&s, UnitId(1)).unwrap();
                let (a, b) = motion.next_bounds(goal).unwrap();
                let move_safe=[a,Point2::new(a.x,b.z),b,Point2::new(b.x,a.z)].iter()
                    .all(|p|guard.allows_segment(start,s.units[0].position,*p));
                let command = if move_safe {
                    CoreCommand::CombatIntent {
                        unit: UnitId(1),
                        destination: Some(goal),
                        target: None,
                        pursuit: false,
                    }
                } else {
                    CoreCommand::CancelOrders { unit: UnitId(1) }
                };
                tracker.emitted(
                    &CommandProposal {
                        id: ProposalId(tick + 1),
                        owner: ControllerId(1),
                        epoch: 1,
                        mission: None,
                        valid_until: Tick(tick + 15),
                        command,
                    },
                    Tick(tick),
                );
                native
                    .set_command(
                        1,
                        CombatCommand {
                            target: None,
                            destination: move_safe.then_some(Vec2::new(goal.x, goal.z)),
                            throttle: if move_safe { 1. } else { 0. },
                        },
                    )
                    .unwrap();
                native.step();
                tracker.feedback(&[CommandResult {
                    proposal: ProposalId(tick + 1),
                    accepted: true,
                    reason: None,
                }]);
                let state = native.combatant(1).unwrap();
                let point = Point2::new(state.position.x, state.position.z);
                if move_safe {
                    assert!(point.x>=a.x&&point.x<=b.x&&point.z>=a.z&&point.z<=b.z,
                        "{name}: actual rounded next pose {point:?} outside {a:?}..{b:?}");
                }
                assert!(
                    guard.allows_segment(start, point, point),
                    "{name} initial heading {heading} escaped cap at {tick}: {point:?}"
                );
                s = actor(&m, tick + 1, point, state.heading, !move_safe);
                tracker.observe(&mut s);
                let bounds = s.own_ground_motion[&UnitId(1)].drive_speed.unwrap();
                assert!(
                    state.speed >= bounds.lower && state.speed <= bounds.upper,
                    "{name} actual drive {} outside {bounds:?}",
                    state.speed
                );
                if point.distance(start) >= 8. && first_eight.is_none() {
                    first_eight = Some(tick + 1);
                }
                if point.distance(goal) < 0.5 {
                    break;
                }
            }
            let elapsed = first_eight
                .unwrap_or_else(|| panic!("{name} heading {heading} never translated eight units"));
            slowest = slowest.max(elapsed);
            eprintln!("{name} heading_index={h} first_eight_tick={elapsed}");
        }
    }
    eprintln!(
        "slowest first-eight translation={slowest}; ledger's separate 90-tick progress gate needs this factual comparison"
    );
}
#[test]
#[expect(clippy::excessive_precision, reason = "Preserve the exact recorded native evidence values.")]
fn captured_arm_outward_arc_is_reproduced_and_radial_start_remains_inside_original_guard() {
    let movement = profiles().remove("armpw").unwrap();
    let start = Point2::new(2320., 1984.);
    let center = Point2::new(2048., 2048.);
    let radius = start.distance(center);
    let old = Point2::new(2208., 1952.);
    let radial = Point2::new(
        start.x + (center.x - start.x) * 44. / radius,
        start.z + (center.z - start.z) * 44. / radius,
    );
    let mut old_native = kernel(movement.clone(), start, 0., 0., old);
    let mut recovered = kernel(movement, start, 0., 0., radial);
    for tick in 1..=150 {
        old_native.step();
        recovered.step();
        let old_pose = old_native.combatant(1).unwrap();
        // Captured native tick 14 includes the preceding reset step; this is
        // drive step 13 of the actual first Move.
        if tick == 13 {
            assert!(
                (old_pose.position.x - 2320.023681640625).abs() < 0.0003,
                "{old_pose:?}"
            );
            assert!((old_pose.position.z - 1983.586669921875).abs() < 0.0003);
            assert!(
                Point2::new(old_pose.position.x, old_pose.position.z).distance(center)
                    > radius + 0.1
            );
        }
        let p = recovered.combatant(1).unwrap().position;
        assert!(
            Point2::new(p.x, p.z).distance(center) <= radius,
            "radial left original cap at {tick}: {p:?}"
        );
    }
    assert!(
        recovered
            .combatant(1)
            .unwrap()
            .position
            .distance(Vec2::new(radial.x, radial.z))
            < 0.5
    );
}
#[test]
fn shared_forecast_matches_native_kernel_across_source_classes_headings_and_initial_drive() {
    let start = Point2::new(2320., 1984.);
    for (name, m) in profiles() {
        for h in 0..16 {
            let heading = h as f32 * std::f32::consts::TAU / 16.;
            for speed in [0., m.max_speed * 0.5, m.max_speed] {
                for goal in [Point2::new(2208., 1952.), Point2::new(2257.7, 1998.6)] {
                    let predicted = shared_forecast::forecast(
                        start,
                        m.max_speed,
                        Some(goal),
                        motion(&m, heading, speed),
                    )
                    .unwrap();
                    let drive = shared_forecast::forecast_drive(
                        start,
                        m.max_speed,
                        Some(goal),
                        motion(&m, heading, speed),
                        speed,
                    )
                    .unwrap();
                    let mut native = kernel(m.clone(), start, heading, speed, goal);
                    // Final 1.25s forecast sample is a partial native interval;
                    // compare each complete native 1/30s step exactly.
                    for (tick, point) in predicted.iter().enumerate().take(38).skip(1) {
                        native.step();
                        let p = native.combatant(1).unwrap().position;
                        assert!(
                            point.distance(Point2::new(p.x, p.z)) < 0.002,
                            "{name} heading {heading} speed {speed} tick {tick}: predicted {point:?}, actual {p:?}"
                        );
                        assert!(
                            drive[tick].distance(Point2::new(p.x, p.z)) < 0.002,
                            "direct signed drive forecast mismatch: {name} heading {heading} speed {speed} tick {tick}"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn native_first_step_speed_interval_interior_does_not_escape_endpoint_segment() {
    let start = Point2::new(2320., 1984.);
    for (name, mut m) in profiles() {
        // Additional reverse-capable variant checks the changing-direction
        // branch separately from the unchanged source classes above.
        for reverse in [0., m.max_speed * 0.4] {
            m.reverse_speed = reverse;
            for h in 0..16 {
                let heading = h as f32 * std::f32::consts::TAU / 16.;
                for goal in [
                    Point2::new(2208., 1952.),
                    Point2::new(2320.2, 1984.),
                    Point2::new(2400., 2100.),
                ] {
                    let mut low = kernel(m.clone(), start, heading, -reverse, goal);
                    low.step();
                    let mut high = kernel(m.clone(), start, heading, m.max_speed, goal);
                    high.step();
                    let (lo, hi) = (
                        low.combatant(1).unwrap().speed,
                        high.combatant(1).unwrap().speed,
                    );
                    assert!(lo <= hi);
                    for i in 0..=32 {
                        let speed = (-reverse + (m.max_speed + reverse) * i as f32 / 32.)
                            .clamp(-reverse, m.max_speed);
                        let mut native = kernel(m.clone(), start, heading, speed, goal);
                        native.step();
                        let actual = native.combatant(1).unwrap().speed;
                        assert!(
                            actual >= lo && actual <= hi,
                            "{name} {heading} {speed}: {actual} not [{lo},{hi}]"
                        );
                    }
                }
            }
        }
    }
}
