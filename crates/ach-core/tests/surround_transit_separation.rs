//! ACH-878: opt-in separated surround transit.
//!
//! Fixture: the ACH-874 favorable-road replay (formation-232 candidate, seed 7)
//! at ticks 735/750/765, with the exact catalog speeds, ranges and radii of
//! armpw (Pawn), armflash (Blitz), armrock (Rocketeer) and armlab. Own unit
//! positions, health and the enemy contact are the recorded observations.
use ach_core::*;
use std::collections::BTreeMap;

const BASE: u64 = 4_294_967_296;
const PAWN1: UnitId = UnitId(BASE);
const PAWN2: UnitId = UnitId(BASE + 1);
const BLITZ: UnitId = UnitId(BASE + 2);
const ROCKETEER: UnitId = UnitId(BASE + 3);
const ENEMY: UnitId = UnitId(BASE + 5);
const LAB: UnitId = UnitId(BASE + 6);
const SPACING: f32 = 96.0;
const RANGE: f32 = 180.0;
const HORIZON: f32 = 1.25;

fn profile(
    name: &str,
    role: UnitRole,
    health: f32,
    speed: f32,
    range: f32,
    damage: f32,
    combat: CombatProfile,
) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health,
        cost: ResourceAmount::default(),
        build_time: 0.0,
        build_power: 0.0,
        speed,
        range,
        damage,
        role,
        build_options: vec![],
        combat,
    }
}

fn catalog(s: &mut ActorSnapshot) {
    let ground = |radius, dps, splash, turn, acceleration, braking| CombatProfile {
        radius,
        nominal_dps: dps,
        splash_radius: splash,
        turn_rate_degrees: turn,
        reverse_speed: 0.0,
        ground_movement: true,
        acceleration,
        braking,
        turn_in_place: true,
        turn_in_place_angle_limit: 90.0,
        front_limited: false,
        ..Default::default()
    };
    s.profiles.insert(
        "armpw".into(),
        profile(
            "armpw",
            UnitRole::Combat,
            370.0,
            87.0,
            180.0,
            27.0,
            ground(11.0, 90.0, 4.0, 200.13, 372.6, 621.0),
        ),
    );
    s.profiles.insert(
        "armflash".into(),
        profile(
            "armflash",
            UnitRole::Combat,
            730.0,
            101.0,
            180.0,
            27.0,
            ground(15.5, 90.0, 4.0, 89.65, 61.092, 122.175),
        ),
    );
    s.profiles.insert(
        "armrock".into(),
        profile(
            "armrock",
            UnitRole::Combat,
            720.0,
            50.7,
            475.0,
            157.0,
            ground(12.0, 157.0 / 3.8, 24.0, 209.6, 124.2, 583.74),
        ),
    );
    s.profiles.insert(
        "armlab".into(),
        profile(
            "armlab",
            UnitRole::Factory,
            2900.0,
            0.0,
            0.0,
            0.0,
            CombatProfile {
                radius: 42.0,
                ..Default::default()
            },
        ),
    );
}

/// (tick, [pawn1, pawn2, blitz, rocketeer] positions + health, enemy flash, lab health)
type Row = (u64, [(f32, f32, f32); 4], (f32, f32, f32), f32);
const TICK_675: Row = (
    675,
    [
        (2200.219, 583.569, 266.5),
        (2202.254, 850.81, 370.0),
        (2110.459, 721.193, 571.0),
        (1627.033, 698.74, 720.0),
    ],
    (2420.611, 559.762, 0.9671),
    0.6461,
);
const TICK_735: Row = (
    735,
    [
        (2258.856, 512.686, 187.8),
        (2298.285, 756.718, 370.0),
        (2135.403, 648.052, 571.0),
        (1706.106, 635.27, 720.0),
    ],
    (2408.239, 605.689, 0.8932),
    0.5718,
);
const TICK_750: Row = (
    750,
    [
        (2272.59, 524.08, 169.8),
        (2320.93, 743.64, 370.0),
        (2177.68, 620.43, 571.0),
        (1726.66, 620.43, 720.0),
    ],
    (2428.74, 602.62, 0.8932),
    0.541,
);

fn snapshot(row: Row) -> ActorSnapshot {
    let (tick, own, enemy, lab) = row;
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(3072.0, 1536.0));
    catalog(&mut s);
    for ((id, name, range, speed, max), (x, z, health)) in [
        (PAWN1, "armpw", 180.0, 87.0, 370.0),
        (PAWN2, "armpw", 180.0, 87.0, 370.0),
        (BLITZ, "armflash", 180.0, 101.0, 730.0),
        (ROCKETEER, "armrock", 475.0, 50.7, 720.0),
    ]
    .into_iter()
    .zip(own)
    {
        s.units.push(OwnUnit {
            id,
            definition: name.into(),
            position: Point2::new(x, z),
            health,
            max_health: max,
            active: true,
            role: UnitRole::Combat,
            range,
            speed,
        });
    }
    for (id, name, x, z, fraction) in [
        (ENEMY, "armflash", enemy.0, enemy.1, enemy.2),
        (LAB, "armlab", 2368.0, 768.0, lab),
    ] {
        s.contacts.push(Contact {
            id,
            position: Point2::new(x, z),
            identity: Some(name.into()),
            health_fraction: Some(fraction),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    s
}

fn config(transit: SurroundTransit) -> BotConfig {
    BotConfig {
        mission: MissionKind::Raid,
        target: Some(LAB),
        doctrine: Doctrine::Preserve,
        region: Region {
            center: Point2::new(1536.0, 768.0),
            radius: 2100.0,
        },
        rally: Point2::new(360.0, 768.0),
        deadline: Tick(1800),
        expires: Tick(1830),
        platoon_policy: PlatoonPolicy::Direct,
        surround_transit: transit,
        ..Default::default()
    }
}

#[derive(Debug)]
struct Seen {
    phase: String,
    stations: BTreeMap<UnitId, Point2>,
    waypoints: BTreeMap<UnitId, Point2>,
    destinations: BTreeMap<UnitId, Option<Point2>>,
    ratio: Option<f64>,
}

fn observe(step: &BotStep) -> Option<Seen> {
    let event = step
        .decision
        .events
        .iter()
        .find(|e| e.event == "combat_positioning")?;
    let detail: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
    let points = |key: &str| -> BTreeMap<UnitId, Point2> {
        detail[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    UnitId(row[0].as_u64().unwrap()),
                    serde_json::from_value(row[1].clone()).unwrap(),
                )
            })
            .collect()
    };
    let mut destinations = BTreeMap::new();
    for p in &step.commands {
        match p.command {
            CoreCommand::CombatIntent {
                unit, destination, ..
            } => {
                destinations.insert(unit, destination);
            }
            CoreCommand::CancelOrders { unit } => {
                destinations.insert(unit, None);
            }
            _ => {}
        }
    }
    Some(Seen {
        phase: detail["phase"].as_str().unwrap().into(),
        stations: points("stations"),
        waypoints: points("travel_waypoints"),
        destinations,
        ratio: detail["enemy_to_own_power"].as_f64(),
    })
}

fn seeded(transit: SurroundTransit) -> HierarchyBot {
    seeded_for(transit, snapshot(TICK_675))
}

fn seeded_for(transit: SurroundTransit, first: ActorSnapshot) -> HierarchyBot {
    let mut bot = HierarchyBot::new(config(transit)).unwrap();
    // The first surround decision (focus on the armflash) assigns the persistent
    // flank slots exactly as the recorded run did.
    bot.step(&first, &AdapterFeedback::default()).unwrap();
    bot
}

/// Reflect the whole fixture about the region's centre line (z = 768).
fn mirrored(mut s: ActorSnapshot) -> ActorSnapshot {
    for u in &mut s.units {
        u.position.z = 1536.0 - u.position.z;
    }
    for c in &mut s.contacts {
        c.position.z = 1536.0 - c.position.z;
    }
    s
}

fn step_at(bot: &mut HierarchyBot, s: &ActorSnapshot) -> (BotStep, Seen) {
    let step = bot.step(s, &AdapterFeedback::default()).unwrap();
    let seen = observe(&step).expect("combat positioning report");
    (step, seen)
}

fn pos(s: &ActorSnapshot, id: UnitId) -> Point2 {
    s.own(id).unwrap().position
}

fn focus(s: &ActorSnapshot) -> Point2 {
    s.contacts.iter().find(|c| c.id == ENEMY).unwrap().position
}

fn toward(from: Point2, to: Point2, distance: f32) -> Point2 {
    let length = from.distance(to);
    if length <= distance || length <= 0.0 {
        return to;
    }
    Point2::new(
        from.x + (to.x - from.x) * distance / length,
        from.z + (to.z - from.z) * distance / length,
    )
}

/// Closest approach of a straight nominal path (`speed` for HORIZON seconds) to a
/// static point, the same quantity `steer_travel` scores.
fn nominal_closest(from: Point2, destination: Point2, speed: f32, other: Point2) -> f32 {
    let end = toward(from, destination, speed * HORIZON);
    let (dx, dz) = (end.x - from.x, end.z - from.z);
    let d = dx * dx + dz * dz;
    let t = if d > 0.0 {
        (((other.x - from.x) * dx + (other.z - from.z) * dz) / d).clamp(0.0, 1.0)
    } else {
        0.0
    };
    other.distance(Point2::new(from.x + dx * t, from.z + dz * t))
}

fn moving_closest(
    a: Point2,
    goal_a: Point2,
    speed_a: f32,
    b: Point2,
    goal_b: Point2,
    speed_b: f32,
) -> f32 {
    let mut times = [
        0.,
        HORIZON,
        (a.distance(goal_a) / speed_a).clamp(0., HORIZON),
        (b.distance(goal_b) / speed_b).clamp(0., HORIZON),
    ];
    times.sort_by(f32::total_cmp);
    let relative = |t: f32| {
        let p = toward(a, goal_a, speed_a * t);
        let q = toward(b, goal_b, speed_b * t);
        Point2::new(p.x - q.x, p.z - q.z)
    };
    times
        .windows(2)
        .map(|t| segment_distance(relative(t[0]), relative(t[1]), Point2::new(0., 0.)))
        .fold(f32::INFINITY, f32::min)
}

fn segment_distance(a: Point2, b: Point2, p: Point2) -> f32 {
    nominal_closest(a, b, f32::MAX, p)
}

fn bearing(from: Point2, to: Point2) -> f32 {
    (to.z - from.z).atan2(to.x - from.x)
}

fn angle_between(a: f32, b: f32) -> f32 {
    let mut d = (a - b).abs() % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d = std::f32::consts::TAU - d;
    }
    d.to_degrees()
}

#[test]
fn tick_750_blitz_gets_a_transit_waypoint_while_every_station_is_unchanged() {
    let s = snapshot(TICK_750);
    let (_, off) = step_at(&mut seeded(SurroundTransit::Off), &s);
    let (_, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
    assert_eq!(off.phase, "surround");
    assert_eq!(on.phase, "surround");
    assert!(
        off.waypoints.is_empty(),
        "default surround has no waypoints"
    );
    assert_eq!(
        off.stations, on.stations,
        "allocation must not depend on the transit flag"
    );
    let station = on.stations[&BLITZ];
    let blitz = pos(&s, BLITZ);
    // The recorded replay issued exactly this station. The in-envelope Pawn
    // still receives its station Move, so its reservation must move as well.
    assert_eq!(off.destinations[&BLITZ], Some(station));
    let at = on.waypoints.get(&BLITZ).copied().expect("transit waypoint");
    assert_eq!(on.destinations[&BLITZ], Some(at), "the waypoint is issued");
    assert_ne!(at, station);
    assert!(at.distance(station) < blitz.distance(station));
    assert!(angle_between(bearing(blitz, at), bearing(blitz, station)) <= 75.01);
    // The unit already inside its envelope, near its station or held is not steered.
    for fixed in [PAWN1, PAWN2] {
        assert!(!on.waypoints.contains_key(&fixed));
        assert_eq!(on.destinations[&fixed], Some(on.stations[&fixed]));
    }
    let pawn = pos(&s, PAWN1);
    let before = moving_closest(blitz, station, 101., pawn, on.stations[&PAWN1], 87.) / SPACING;
    let after = moving_closest(blitz, at, 101., pawn, on.stations[&PAWN1], 87.) / SPACING;
    assert!(before < 0.4, "recorded crossing ratio {before}");
    assert!(
        after >= 0.999,
        "detour must restore actual moving-command clearance, got {after}"
    );
    // Standoff ring: neither the waypoint nor its chord enters 0.75 x range.
    let ring = RANGE * 0.75;
    assert!(segment_distance(blitz, at, focus(&s)) >= ring - 0.01);
}

struct Run {
    min_pair: f32,
    min_all: f32,
    min_tick: u64,
    arrival: Option<u64>,
    waypoint_ticks: Vec<u64>,
    final_seen: Seen,
    final_snapshot: ActorSnapshot,
}

/// Kinematic closed loop: the bot is stepped every 15 ticks on the recorded
/// tick-750 observation (enemy held still), each unit then drives straight at
/// its last commanded destination at its catalog speed and stops there. There
/// are no collisions, so separation is exactly what the commands produce.
/// `drift` moves the enemy east at its recorded ~1.3 units/tick until tick 850.
fn closed_loop_with(
    transit: SurroundTransit,
    seed: ActorSnapshot,
    start: ActorSnapshot,
    until: u64,
    drift: bool,
) -> Run {
    let mut bot = seeded_for(transit, seed);
    let mirror = start.own(PAWN1).unwrap().position.z > 768.0;
    let mut s = start;
    let mut orders: BTreeMap<UnitId, Point2> = BTreeMap::new();
    let mut run = Run {
        min_pair: f32::MAX,
        min_all: f32::MAX,
        min_tick: 0,
        arrival: None,
        waypoint_ticks: vec![],
        final_seen: Seen {
            phase: String::new(),
            stations: BTreeMap::new(),
            waypoints: BTreeMap::new(),
            destinations: BTreeMap::new(),
            ratio: None,
        },
        final_snapshot: s.clone(),
    };
    let first = s.tick.0;
    for tick in first..=until {
        s.tick = Tick(tick);
        if drift && tick > first && tick <= 850 {
            let enemy = s.contacts.iter_mut().find(|c| c.id == ENEMY).unwrap();
            enemy.position.x += 1.33;
            enemy.position.z += if mirror { 0.2 } else { -0.2 };
        }
        if (tick - first).is_multiple_of(15) {
            let (_, seen) = step_at(&mut bot, &s);
            for (&unit, destination) in &seen.destinations {
                match destination {
                    Some(point) => orders.insert(unit, *point),
                    None => orders.remove(&unit),
                };
            }
            if seen.waypoints.contains_key(&BLITZ) {
                run.waypoint_ticks.push(tick);
            }
            run.final_seen = seen;
        }
        let a = pos(&s, PAWN1);
        let b = pos(&s, BLITZ);
        if a.distance(b) < run.min_pair {
            run.min_pair = a.distance(b);
            run.min_tick = tick;
        }
        for (i, x) in s.units.iter().enumerate() {
            for y in &s.units[i + 1..] {
                run.min_all = run.min_all.min(x.position.distance(y.position));
            }
        }
        if run.arrival.is_none()
            && run
                .final_seen
                .stations
                .get(&BLITZ)
                .is_some_and(|station| b.distance(*station) <= 8.0)
        {
            run.arrival = Some(tick);
        }
        for unit in &mut s.units {
            if let Some(&to) = orders.get(&unit.id) {
                unit.position = toward(unit.position, to, unit.speed / 30.0);
            }
        }
    }
    run.final_snapshot = s;
    run
}

fn assert_crossing_removed(mirror: bool, drift: bool) {
    // The mirrored flank assignment ties differently, so only the recorded
    // orientation is guaranteed to reproduce the straight-chord crossing.
    let reflect = |s: ActorSnapshot| if mirror { mirrored(s) } else { s };
    let (seed, start) = (reflect(snapshot(TICK_675)), reflect(snapshot(TICK_750)));
    let off = closed_loop_with(
        SurroundTransit::Off,
        seed.clone(),
        start.clone(),
        1200,
        drift,
    );
    let on = closed_loop_with(SurroundTransit::Separated, seed, start.clone(), 1200, drift);
    eprintln!(
        "mirror={mirror} drift={drift} off: pair {:.1} all {:.1} at {} arrival {:?};          separated: pair {:.1} all {:.1} at {} arrival {:?} waypoints {:?}",
        off.min_pair,
        off.min_all,
        off.min_tick,
        off.arrival,
        on.min_pair,
        on.min_all,
        on.min_tick,
        on.arrival,
        on.waypoint_ticks
    );
    if !mirror {
        assert!(
            off.min_pair < 40.0,
            "the straight chord crosses the settled Pawn: {}",
            off.min_pair
        );
    }
    assert!(on.min_pair >= 75.0, "separated pair {}", on.min_pair);
    assert!(on.min_all >= 75.0, "separated any pair {}", on.min_all);
    assert!(!on.waypoint_ticks.is_empty());
    let eta =
        (pos(&start, BLITZ).distance(on.final_seen.stations[&BLITZ]) / 101.0 * 30.0).ceil() as u64;
    let arrival = on.arrival.expect("the Blitz must reach its station") - 750;
    let direct = off.arrival.expect("baseline arrives") - 750;
    assert!(arrival + 2 >= eta);
    assert!(
        arrival <= direct + 60,
        "detour took {arrival} ticks (straight ETA {eta}, baseline {direct})"
    );
    // The conflict clears: the final commands are the unmodified stations and the
    // settled formation is exactly the default's.
    assert!(on.final_seen.waypoints.is_empty());
    assert_eq!(on.final_seen.stations, off.final_seen.stations);
    for (id, point) in &on.final_seen.stations {
        let u = pos(&on.final_snapshot, *id);
        assert!(u.distance(*point) <= 8.5, "{id:?} settled at {u:?}");
    }
}

#[test]
fn the_recorded_stations_are_reproduced_and_the_first_predicted_conflict_is_at_735() {
    let s = snapshot(TICK_735);
    let (_, off) = step_at(&mut seeded(SurroundTransit::Off), &s);
    let (_, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
    // Stations logged by the recorded run at tick 735 (replay decisions.jsonl).
    let logged = [
        (PAWN1, 2281.022, 530.845),
        (PAWN2, 2356.623, 743.970),
        (BLITZ, 2438.415, 450.192),
        (ROCKETEER, 2216.257, 266.789),
    ];
    for (id, x, z) in logged {
        assert!((on.stations[&id].x - x).abs() < 0.01 && (on.stations[&id].z - z).abs() < 0.01);
    }
    assert_eq!(off.stations, on.stations);
    assert!(off.waypoints.is_empty());
    let at = on.waypoints[&BLITZ];
    let pawn = pos(&s, PAWN1);
    let blitz = pos(&s, BLITZ);
    assert!(nominal_closest(blitz, on.stations[&BLITZ], 101.0, pawn) / SPACING < 0.75);
    assert!(nominal_closest(blitz, at, 101.0, pawn) / SPACING >= 0.95);
}

#[test]
fn closed_loop_crossing_is_removed_with_bounded_arrival_delay() {
    assert_crossing_removed(false, false);
}

#[test]
fn closed_loop_holds_with_the_moving_enemy_and_the_mirrored_flank() {
    assert_crossing_removed(false, true);
    assert_crossing_removed(true, false);
    assert_crossing_removed(true, true);
}

fn commands_json(step: &BotStep) -> String {
    serde_json::to_string(&step.commands).unwrap()
}

#[test]
fn transit_with_no_predicted_conflict_keeps_the_station_exactly() {
    let mut s = snapshot(TICK_750);
    s.units.iter_mut().find(|u| u.id == BLITZ).unwrap().position = Point2::new(1900.0, 700.0);
    let (off_step, off) = step_at(&mut seeded(SurroundTransit::Off), &s);
    let (on_step, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
    assert!(on.waypoints.is_empty(), "{:?}", on.waypoints);
    assert_eq!(on.destinations[&BLITZ], Some(on.stations[&BLITZ]));
    assert_eq!(
        commands_json(&off_step),
        commands_json(&on_step),
        "an inert guard must not change a single byte"
    );
    assert_eq!(off.stations, on.stations);
}

#[test]
fn superior_force_screen_is_unchanged_and_never_steered() {
    let mut s = snapshot(TICK_750);
    let origin = focus(&s);
    for i in 0..6u64 {
        s.contacts.push(Contact {
            id: UnitId(BASE + 20 + i),
            position: Point2::new(
                origin.x + 24.0 * i as f32,
                origin.z + 70.0 + 18.0 * i as f32,
            ),
            identity: Some("armflash".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    let (off_step, off) = step_at(&mut seeded(SurroundTransit::Off), &s);
    let (on_step, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
    assert_eq!(on.phase, "screen_superior", "ratio {:?}", on.ratio);
    assert!(on.ratio.unwrap() > 2.0);
    assert!(on.waypoints.is_empty());
    assert_eq!(off.stations, on.stations);
    assert_eq!(commands_json(&off_step), commands_json(&on_step));
    for (id, station) in &on.stations {
        assert_eq!(on.destinations[id], Some(*station));
    }
}

#[test]
fn in_envelope_units_keep_station_moves_without_unproven_stops() {
    let mut s = snapshot(TICK_750);
    let f = focus(&s);
    // The Blitz sits on the near side of the focus inside 0.98 x range, with the
    // Pawn's crossing geometry intact: its chord to the far flank would pass the Pawn.
    let blitz = s.units.iter_mut().find(|u| u.id == BLITZ).unwrap();
    blitz.position = Point2::new(f.x - 160.0, f.z + 20.0);
    assert!(blitz.position.distance(f) <= RANGE * 0.98);
    let (off_step, _) = step_at(&mut seeded(SurroundTransit::Off), &s);
    let (on_step, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
    assert!(!on.waypoints.contains_key(&BLITZ));
    assert_eq!(on.destinations[&BLITZ], Some(on.stations[&BLITZ]));
    assert_eq!(commands_json(&off_step), commands_json(&on_step));
}

/// Every override, over a sweep of start positions around the recorded state, is
/// a bounded detour: legal, forward, outside the standoff ring along its whole
/// chord, and leaving allocation alone.
#[test]
fn every_override_in_a_position_sweep_obeys_the_transit_limits() {
    let base = snapshot(TICK_750);
    let f = focus(&base);
    let region = config(SurroundTransit::Off).region;
    let mut overrides = 0;
    let mut inert = 0;
    for ring in [190.0_f32, 230.0, 290.0, 360.0, 440.0] {
        for degrees in (0..360).step_by(20) {
            let a = (degrees as f32).to_radians();
            let start = Point2::new(f.x + ring * a.cos(), f.z + ring * a.sin());
            let mut s = base.clone();
            s.units.iter_mut().find(|u| u.id == BLITZ).unwrap().position = start;
            let (off_step, off) = step_at(&mut seeded(SurroundTransit::Off), &s);
            let (on_step, on) = step_at(&mut seeded(SurroundTransit::Separated), &s);
            assert_eq!(off.stations, on.stations, "{start:?}");
            for (unit, at) in &on.waypoints {
                overrides += 1;
                let u = pos(&s, *unit);
                let station = on.stations[unit];
                let range = s.own(*unit).unwrap().range;
                assert!(u.distance(f) > range * 0.98, "{unit:?} was in its envelope");
                assert!(u.distance(station) > SPACING);
                assert!(angle_between(bearing(u, *at), bearing(u, station)) <= 75.01);
                assert!(region.contains(*at));
                assert!(at.x >= 0.0 && at.z >= 0.0 && at.x <= 3072.0 && at.z <= 1536.0);
                assert!(
                    segment_distance(u, *at, f) >= range * 0.75 - 0.01,
                    "{unit:?} chord {u:?}->{at:?} cuts the standoff ring"
                );
                assert_eq!(on.destinations[unit], Some(*at));
            }
            if on.waypoints.is_empty() {
                inert += 1;
                assert_eq!(commands_json(&off_step), commands_json(&on_step));
            }
        }
    }
    assert!(
        overrides > 0 && inert > 0,
        "{overrides} overrides, {inert} inert"
    );
}

#[test]
fn ordinary_no_focus_motion_is_byte_identical() {
    // The recorded deployment with only the (non-combat) objective visible: the
    // formation phase never enters the surround guard.
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(3072.0, 1536.0));
    catalog(&mut s);
    for (id, name, x, z, range, speed) in [
        (PAWN1, "armpw", 690.0, 570.0, 180.0, 87.0),
        (PAWN2, "armpw", 690.0, 750.0, 180.0, 87.0),
        (BLITZ, "armflash", 525.0, 660.0, 180.0, 101.0),
        (ROCKETEER, "armrock", 525.0, 840.0, 475.0, 50.7),
    ] {
        s.units.push(OwnUnit {
            id,
            definition: name.into(),
            position: Point2::new(x, z),
            health: s.profiles[name].health,
            max_health: s.profiles[name].health,
            active: true,
            role: UnitRole::Combat,
            range,
            speed,
        });
    }
    s.contacts.push(Contact {
        id: LAB,
        position: Point2::new(2368.0, 768.0),
        identity: Some("armlab".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let mut off = HierarchyBot::new(config(SurroundTransit::Off)).unwrap();
    let mut on = HierarchyBot::new(config(SurroundTransit::Separated)).unwrap();
    let mut orders: BTreeMap<UnitId, Point2> = BTreeMap::new();
    let mut positioned = 0;
    for tick in 0..900u64 {
        s.tick = Tick(tick);
        if tick % 15 == 0 {
            let a = off.step(&s, &AdapterFeedback::default()).unwrap();
            let b = on.step(&s, &AdapterFeedback::default()).unwrap();
            assert_eq!(
                serde_json::to_string(&a).unwrap(),
                serde_json::to_string(&b).unwrap(),
                "tick {tick}"
            );
            if let Some(seen) = observe(&b) {
                // Stop once the approach reaches the objective's surround.
                if seen.phase != "formation" {
                    break;
                }
                positioned += 1;
                for (&unit, destination) in &seen.destinations {
                    match destination {
                        Some(point) => orders.insert(unit, *point),
                        None => orders.remove(&unit),
                    };
                }
            }
        }
        for unit in &mut s.units {
            if let Some(&to) = orders.get(&unit.id) {
                unit.position = toward(unit.position, to, unit.speed / 30.0);
            }
        }
    }
    assert!(
        positioned > 10,
        "formation positioning ran {positioned} times"
    );
}

#[test]
fn config_flag_defaults_omitted_and_roundtrips_strictly() {
    let omitted: BotConfig = serde_json::from_str("{}").unwrap();
    let explicit: BotConfig = serde_json::from_str(r#"{"surround_transit":"off"}"#).unwrap();
    assert_eq!(omitted.surround_transit, SurroundTransit::Off);
    let bytes = serde_json::to_vec(&omitted).unwrap();
    assert_eq!(bytes, serde_json::to_vec(&explicit).unwrap());
    assert!(!String::from_utf8(bytes).unwrap().contains("surround"));
    let on: BotConfig = serde_json::from_str(r#"{"surround_transit":"separated"}"#).unwrap();
    assert_eq!(on.surround_transit, SurroundTransit::Separated);
    let encoded = serde_json::to_vec(&on).unwrap();
    assert!(String::from_utf8_lossy(&encoded).contains(r#""surround_transit":"separated""#));
    assert_ne!(encoded, serde_json::to_vec(&omitted).unwrap());
    let back: BotConfig = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(serde_json::to_vec(&back).unwrap(), encoded);
    for bad in ["nearest", "Separated", "on", "true", ""] {
        assert!(
            serde_json::from_value::<BotConfig>(serde_json::json!({"surround_transit": bad}))
                .is_err(),
            "{bad}"
        );
    }
    assert!(serde_json::from_str::<BotConfig>(r#"{"surround_transit":null}"#).is_err());
    assert!(serde_json::from_str::<BotConfig>(r#"{"surround_transit":true}"#).is_err());
}

#[test]
fn historical_execution_rejects_it_and_fixed_coordinated_policies_accept_it() {
    let make = |execution, policy, transit| {
        HierarchyBot::new(BotConfig {
            combat_execution: execution,
            platoon_policy: policy,
            surround_transit: transit,
            ..Default::default()
        })
    };
    assert!(
        make(
            CombatExecution::Historical,
            PlatoonPolicy::Legacy,
            SurroundTransit::Off
        )
        .is_ok()
    );
    assert!(
        make(
            CombatExecution::Historical,
            PlatoonPolicy::Legacy,
            SurroundTransit::Separated
        )
        .is_err()
    );
    assert!(
        make(
            CombatExecution::Historical,
            PlatoonPolicy::Direct,
            SurroundTransit::Separated
        )
        .is_err()
    );
    for execution in [CombatExecution::Coordinated, CombatExecution::Synchronized] {
        for policy in [
            PlatoonPolicy::Legacy,
            PlatoonPolicy::Coordinated,
            PlatoonPolicy::Direct,
            PlatoonPolicy::Screen,
            PlatoonPolicy::Pincer,
            PlatoonPolicy::Regroup,
        ] {
            assert!(
                make(execution, policy, SurroundTransit::Separated).is_ok(),
                "{execution:?} {policy:?}"
            );
        }
    }
}
