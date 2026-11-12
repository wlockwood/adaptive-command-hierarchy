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
/// Falsification only: direct actual CombatStepper, no strategic World.
#[test]
fn native_arrival_branch_must_be_in_the_motion_certificate() {
    let start = Point2::new(16., 16.);
    let mut witness = None;
    // Locate a source-f32 arrival partition where hypot and the native squared
    // comparison choose different branches. This is not an extrema certificate.
    for k in 1..262144 {
        let dx = k as f32 * (1. / 524288.);
        let gx = start.x + dx;
        let dz = (0.25 - dx * dx).max(0.).sqrt();
        let base = (start.z + dz).to_bits();
        for bits in base.saturating_sub(3)..=base + 3 {
            let goal = Point2::new(gx, f32::from_bits(bits));
            let x = goal.x - start.x;
            let z = goal.z - start.z;
            let legacy = x.hypot(z) >= 0.5;
            let native = x * x + z * z >= 0.25;
            if legacy != native {
                witness = Some((goal, legacy, native));
                break;
            }
        }
        if witness.is_some() {
            break;
        }
    }
    let (goal, legacy_branch, native_branch) =
        witness.expect("find actual native arrival arithmetic partition");
    let movement = profiles()["armpw"].clone();
    let speed = movement.max_speed;
    let m = candidate_motion::Motion {
        from: start,
        maximum_speed: movement.max_speed,
        lower: speed,
        upper: speed,
        facts: motion(&movement, 0., speed),
    };
    let (lo, hi) = m.next_bounds(goal).unwrap();
    let mut actual = kernel(movement.clone(), start, 0., speed, goal);
    actual.step();
    let state = actual.combatant(1).unwrap();
    let point = Point2::new(state.position.x, state.position.z);
    println!(
        "arrival witness start={start:?} goal={goal:?} sourceClass=armpw speed={speed} hypot_branch={legacy_branch} squared_branch={native_branch} predicted={lo:?}..{hi:?} native={point:?}"
    );
    assert!(
        point.x >= lo.x && point.x <= hi.x && point.z >= lo.z && point.z <= hi.z,
        "actual native branch must be inside its claimed enclosure"
    );
}

#[test]
#[expect(clippy::excessive_precision, reason = "Preserve the exact recorded native evidence values.")]
fn exact_native_bounds_and_known_curves_cover_source_classes_and_arrival_branches() {
    let start = Point2::new(512., 512.);
    let mut cases = 0;
    for (name, mut movement) in profiles() {
        for reverse in [0., movement.max_speed * 0.4] {
            movement.reverse_speed = reverse;
            for h in 0..16 {
                let heading = h as f32 * std::f32::consts::TAU / 16.;
                for goal in [
                    Point2::new(512.001377, 512.499998),
                    Point2::new(512.5, 512.),
                    Point2::new(512.499998, 512.),
                    Point2::new(536., 520.),
                    Point2::new(504., 508.),
                ] {
                    let interval = candidate_motion::Motion {
                        from: start,
                        maximum_speed: movement.max_speed,
                        lower: -reverse,
                        upper: movement.max_speed,
                        facts: motion(&movement, heading, 0.),
                    };
                    let (lo, hi) = interval.next_bounds(goal).unwrap();
                    assert!(interval.known_curve(goal).unwrap().is_none());
                    for i in 0..=32 {
                        let speed = (-reverse + (movement.max_speed + reverse) * i as f32 / 32.)
                            .clamp(-reverse, movement.max_speed);
                        let mut actual = kernel(movement.clone(), start, heading, speed, goal);
                        actual.step();
                        let u = actual.combatant(1).unwrap();
                        let p = Point2::new(u.position.x, u.position.z);
                        assert!(
                            p.x >= lo.x && p.x <= hi.x && p.z >= lo.z && p.z <= hi.z,
                            "{name} h{h} speed{speed} goal{goal:?}: {p:?} outside {lo:?}..{hi:?}"
                        );
                        if i % 8 == 0 {
                            let single = candidate_motion::Motion {
                                from: start,
                                maximum_speed: movement.max_speed,
                                lower: speed,
                                upper: speed,
                                facts: motion(&movement, heading, speed),
                            };
                            let (a, b) = single.next_bounds(goal).unwrap();
                            assert_eq!(a, p);
                            assert_eq!(b, p);
                            let curve = single.known_curve(goal).unwrap().unwrap();
                            let mut native = kernel(movement.clone(), start, heading, speed, goal);
                            for (tick, predicted) in curve.into_iter().enumerate().skip(1) {
                                native.step();
                                let u = native.combatant(1).unwrap();
                                let actual_point = Point2::new(u.position.x, u.position.z);
                                // Mirror only World's source final-goal pop after the actual kernel
                                // update (world.rs:5103-5123). No World or physics override.
                                let dx = goal.x - actual_point.x;
                                let dz = goal.z - actual_point.z;
                                if dx * dx + dz * dz < 0.25 {
                                    native
                                        .set_command(
                                            1,
                                            CombatCommand {
                                                target: None,
                                                destination: None,
                                                throttle: 1.,
                                            },
                                        )
                                        .unwrap();
                                }
                                assert_eq!(
                                    predicted, actual_point,
                                    "{name} h{h} speed{speed} goal{goal:?} tick{tick}"
                                );
                            }
                        }
                        cases += 1;
                    }
                }
            }
        }
    }
    println!(
        "exact native matrix checked {cases} actual first updates plus singleton full startup curves; no World"
    );
}
