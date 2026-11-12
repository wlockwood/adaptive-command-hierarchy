//! Exact native CombatStepper parity, no strategic World or episode.
use ach_core::Point2;
#[path = "../../ach-core/src/ground_forecast.rs"]
#[expect(dead_code, reason = "This arrival certificate exercises only the required subset of shared motion primitives.")]
mod forecast;
use minibar::{
    CombatCommand, CombatDefinitionId, CombatSpawn, CombatStepper, CombatantUpdate, MovementDef,
    Terrain, UnitDef, Vec2,
};
use std::{collections::BTreeMap, sync::Arc};
fn profiles() -> BTreeMap<String, MovementDef> {
    serde_json::from_str(include_str!("fixtures/reserve-motion-profiles.json")).unwrap()
}
fn kernel(m: MovementDef) -> CombatStepper {
    let mut n = CombatStepper::new(
        Terrain::flat(4096., 4096., 16.),
        vec![Arc::new(UnitDef {
            name: "own control kernel".into(),
            health: 100.,
            movement: m,
            ..Default::default()
        })],
        9,
    );
    n.insert(CombatSpawn {
        key: 1,
        side: 0,
        definition: CombatDefinitionId(0),
        position: Vec2::new(1432.2292, 825.13934),
        heading: 0.,
        hp: None,
    })
    .unwrap();
    n
}
fn motion(m: &MovementDef, h: f32) -> forecast::GroundMotion {
    forecast::GroundMotion {
        heading: h,
        velocity: Point2::new(0., 0.),
        acceleration: m.acceleration,
        braking: m.braking,
        turn_rate_degrees: m.turn_rate,
        reverse_speed: m.reverse_speed,
        turn_in_place: m.turn_in_place,
        turn_in_place_angle_limit: m.turn_in_place_angle_limit,
    }
}
fn reset(
    n: &mut CombatStepper,
    p: Point2,
    h: f32,
    v: f32,
    hp: f32,
    paralyze: f32,
    goal: Option<Point2>,
) {
    n.update(
        1,
        CombatantUpdate {
            position: Some(Vec2::new(p.x, p.z)),
            heading: Some(h),
            speed: Some(v),
            hp: Some(hp),
            paralyze_damage: Some(paralyze),
            ..Default::default()
        },
    )
    .unwrap();
    if let Some(g) = goal {
        n.set_command(
            1,
            CombatCommand {
                target: None,
                destination: Some(Vec2::new(g.x, g.z)),
                throttle: 1.,
            },
        )
        .unwrap();
    } else {
        n.clear_command(1).unwrap();
    }
}
#[test]
fn exact_goal_brake_and_stun_drive_controls_fit_certified_native_interval() {
    let mut table = profiles();
    let mut reverse = table.values().next().unwrap().clone();
    reverse.reverse_speed = 20.;
    table.insert("explicit reverse branch".into(), reverse);
    let mut tiny = table.values().next().unwrap().clone();
    tiny.max_speed = 5e-7;
    tiny.acceleration = 1e-8;
    tiny.braking = 1.;
    tiny.reverse_speed = 1.;
    table.insert("epsilon direction branch".into(), tiny);
    let from = Point2::new(1432.2292, 825.13934);
    let mut count = 0;
    for (name, m) in table {
        let mut n = kernel(m.clone());
        for heading in [0., -70_f32.to_radians(), 1.57, 3.13] {
            for delta in [(7.77063, 0.), (0.49, 0.), (0.5, 0.), (-60., 20.), (3., 5.)] {
                let goal = Point2::new(from.x + delta.0, from.z + delta.1);
                let facts = motion(&m, heading);
                let low = -m.reverse_speed;
                let high = m.max_speed;
                let enclosed = forecast::next_control_interval(
                    from,
                    m.max_speed,
                    Some(goal),
                    facts,
                    low,
                    high,
                    true,
                )
                .unwrap();
                for i in 0..=32 {
                    let speed = (low + (high - low) * i as f32 / 32.).clamp(low, high);
                    for control in [Some(goal), None] {
                        reset(&mut n, from, heading, speed, 100., 0., control);
                        n.step();
                        let actual = n.combatant(1).unwrap();
                        assert!(
                            actual.speed >= enclosed.0 && actual.speed <= enclosed.1,
                            "{name} h{heading} v{speed}: {} outside {enclosed:?}",
                            actual.speed
                        );
                        let (position, h, v) =
                            forecast::native_drive_step(from, m.max_speed, control, facts, speed)
                                .unwrap();
                        assert_eq!(
                            actual.speed.to_bits(),
                            v.to_bits(),
                            "exact native drive scalar {name}, h{heading}, initial{speed}, goal{control:?}"
                        );
                        assert_eq!(
                            actual.heading.to_bits(),
                            h.to_bits(),
                            "exact native heading {name}"
                        );
                        assert_eq!(
                            actual.position.x.to_bits(),
                            position.x.to_bits(),
                            "exact native x {name}"
                        );
                        assert_eq!(
                            actual.position.z.to_bits(),
                            position.z.to_bits(),
                            "exact native z {name}"
                        );
                        count += 1;
                    }
                    reset(&mut n, from, heading, speed, 100., 200., Some(goal));
                    n.step();
                    let stopped = n.combatant(1).unwrap();
                    assert!(stopped.stunned);
                    assert_eq!(stopped.speed, 0.);
                    assert!(enclosed.0 <= stopped.speed && enclosed.1 >= stopped.speed);
                    assert_eq!(stopped.position, Vec2::new(from.x, from.z));
                    count += 1;
                }
            }
        }
    }
    eprintln!("actual native control branches checked: {count}; strategic Worlds constructed:0");
}
#[test]
fn skipped_dead_update_retains_old_drive_and_requires_unknown_execution_enclosure() {
    let m = profiles().into_values().next().unwrap();
    let mut n = kernel(m.clone());
    assert_eq!(
        n.combatant(1).unwrap().speed,
        0.,
        "fresh spawn is actually initialized zero"
    );
    let from = Point2::new(1432.2292, 825.13934);
    let goal = Point2::new(1439.9999, 825.13934);
    // HP synchronization explicitly zeros drive on death; preserve that real
    // API behavior instead of asserting retained speed from the wrong setup.
    reset(&mut n, from, 0., 40., 0., 0., Some(goal));
    assert_eq!(n.combatant(1).unwrap().speed, 0.);
    reset(&mut n, from, 0., 40., 100., 0., Some(goal));
    // Actual lethal combat damage flips alive after movement without resetting
    // drive. The NEXT native movement pass skips that dead record.
    let killer = n.register_definition(Arc::new(UnitDef {
        name: "lethal kernel witness".into(),
        health: 100.,
        movement: MovementDef {
            max_speed: 0.,
            radius: 1.,
            ..Default::default()
        },
        weapons: vec![minibar::WeaponDef {
            range: 1000.,
            damage: 1000.,
            reload: 1.,
            hitscan: true,
            turret: true,
            ..Default::default()
        }],
        ..Default::default()
    }));
    n.insert(CombatSpawn {
        key: 2,
        side: 1,
        definition: killer,
        position: Vec2::new(1000., 825.13934),
        heading: 0.,
        hp: None,
    })
    .unwrap();
    n.set_command(
        2,
        CombatCommand {
            target: Some(1),
            destination: None,
            throttle: 0.,
        },
    )
    .unwrap();
    for _ in 0..3 {
        n.step();
        if !n.combatant(1).unwrap().alive {
            break;
        }
    }
    let killed = n.combatant(1).unwrap();
    assert!(!killed.alive, "actual hitscan must kill the moving witness");
    let speed = killed.speed;
    let stopped_position = killed.position;
    assert!(
        speed > 0.,
        "damage death retains the actually running motor"
    );
    n.step();
    let dead = n.combatant(1).unwrap();
    assert_eq!(dead.speed, speed);
    assert_eq!(dead.position, stopped_position);
    let unknown = forecast::next_control_interval(
        from,
        m.max_speed,
        None,
        motion(&m, 0.),
        speed,
        speed,
        false,
    )
    .unwrap();
    assert!(
        unknown.0 <= speed && unknown.1 >= speed,
        "unknown updater must retain entire old interval"
    );
    let alive = forecast::next_control_interval(
        from,
        m.max_speed,
        None,
        motion(&m, 0.),
        speed,
        speed,
        true,
    )
    .unwrap();
    assert!(
        alive.1 < speed,
        "contraction is available only under actual alive updater contract"
    );
}
