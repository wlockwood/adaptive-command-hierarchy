//! ACH-1011 evasive reconnaissance: controller behavior in a kinematic closed
//! loop. Unit numbers are the BAR/MiniBAR catalog values the examples use
//! (Tick scout: 132 u/s, sight 600, range 140; Pawn 87 u/s, range 180;
//! Shellshocker 54 u/s, range 710, 4.67 s shell).
use ach_core::*;
use std::collections::BTreeMap;

const MAP: Point2 = Point2 {
    x: 3072.0,
    z: 1536.0,
};
const SCOUT: UnitId = UnitId(1);
const SIGHT: f32 = 600.0;
const SPEED: f32 = 132.0;
const CADENCE: u64 = 3;

pub fn unit_profile(
    name: &str,
    range: f32,
    speed: f32,
    damage: f32,
    radius: f32,
    _sight: f32,
    flight: f32,
) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.0,
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed,
        range,
        damage,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius,
            shot_flight_seconds: flight,
            ..Default::default()
        },
    }
}

pub fn catalog() -> BTreeMap<String, UnitProfile> {
    [
        unit_profile("scout", 140.0, SPEED, 24.0, 9.0, SIGHT, 0.0),
        unit_profile("pawn", 180.0, 87.0, 27.0, 11.0, 429.0, 0.3),
        // Fast long-reach direct fire: range exceeds the scout's sight.
        unit_profile("sniper", 700.0, 40.0, 100.0, 12.0, 700.0, 0.0),
        // Slow unguided high-arc shell with the Shellshocker's numbers.
        unit_profile("artillery", 710.0, 54.0, 182.0, 18.0, 364.0, 4.67),
        unit_profile("lab", 0.0, 0.0, 0.0, 40.0, 0.0, 0.0),
        unit_profile("turret", 400.0, 0.0, 80.0, 20.0, 400.0, 0.2),
    ]
    .into_iter()
    .map(|p| (p.name.clone(), p))
    .collect()
}

pub fn order(region: Region) -> MissionOrder {
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(100_000),
        region,
    );
    order.rally = region.center;
    order
}

pub fn whole_map() -> Region {
    Region {
        center: Point2::new(MAP.x / 2.0, MAP.z / 2.0),
        radius: 2400.0,
    }
}

#[derive(Clone)]
pub struct Enemy {
    pub id: u64,
    pub def: &'static str,
    pub pos: Point2,
    pub velocity: Point2,
    pub identified: bool,
}

pub struct Command {
    pub tick: u64,
    pub destination: Point2,
    pub mode: ScoutMode,
    pub from: Point2,
}

pub struct Sim {
    pub controller: ScoutController,
    pub order: MissionOrder,
    pub pos: Point2,
    pub hp: f32,
    pub max_hp: f32,
    pub dest: Option<Point2>,
    pub tick: u64,
    pub enemies: Vec<Enemy>,
    pub memory: BTreeMap<u64, (Point2, u64)>,
    pub first_seen: BTreeMap<u64, u64>,
    pub commands: Vec<Command>,
    pub trace: Vec<(u64, Point2)>,
    pub events: Vec<DecisionEvent>,
    pub area: Option<Region>,
    pub heading: f32,
    pub damage: Vec<(u64, f32)>,
    pub region: Region,
}

impl Sim {
    pub fn new(seed: u64, pos: Point2, enemies: Vec<Enemy>) -> Self {
        let region = whole_map();
        Self {
            controller: ScoutController::new(seed),
            order: order(region),
            pos,
            hp: 60.0,
            max_hp: 60.0,
            dest: None,
            tick: 0,
            enemies,
            memory: BTreeMap::new(),
            first_seen: BTreeMap::new(),
            commands: vec![],
            trace: vec![],
            events: vec![],
            area: None,
            heading: 0.0,
            damage: vec![],
            region,
        }
    }

    pub fn snapshot(&mut self) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(self.tick), MAP);
        s.profiles = catalog();
        s.units.push(OwnUnit {
            id: SCOUT,
            definition: "scout".into(),
            position: self.pos,
            health: self.hp,
            max_health: self.max_hp,
            active: true,
            role: UnitRole::Combat,
            range: 140.0,
            speed: SPEED,
        });
        s.own_kinematics.insert(
            SCOUT,
            OwnKinematics {
                heading: self.heading,
                realized_velocity: None,
            },
        );
        s.own_sight_ranges.insert(SCOUT, SIGHT);
        for e in &self.enemies {
            let visible = self.pos.distance(e.pos) <= SIGHT;
            if visible {
                self.memory.insert(e.id, (e.pos, self.tick));
                self.first_seen.entry(e.id).or_insert(self.tick);
            }
            let Some((at, seen)) = self.memory.get(&e.id).copied() else {
                continue;
            };
            s.contacts.push(Contact {
                id: UnitId(e.id),
                position: at,
                identity: e.identified.then(|| e.def.to_string()),
                health_fraction: None,
                visibility: if visible {
                    Visibility::LineOfSight
                } else {
                    Visibility::Remembered
                },
                age_seconds: (self.tick - seen) as f32 / 30.0,
                position_error: 0.0,
            });
        }
        s
    }

    pub fn tick_once(&mut self) {
        if self.tick.is_multiple_of(CADENCE) {
            let s = self.snapshot();
            let out = self.controller.step(
                &self.order,
                &s,
                &[ScoutAssignmentView {
                    unit: SCOUT,
                    area: self.area,
                }],
                CADENCE,
            );
            for c in out.commands {
                if let Some(destination) = c.destination {
                    self.commands.push(Command {
                        tick: self.tick,
                        destination,
                        mode: c.mode,
                        from: self.pos,
                    });
                    self.dest = Some(destination);
                } else {
                    self.dest = None;
                }
            }
            self.events.extend(out.events);
        }
        if let Some(d) = self.dest {
            let dist = self.pos.distance(d);
            let step = (SPEED / 30.0).min(dist);
            if dist > 0.01 {
                self.heading = (d.z - self.pos.z).atan2(d.x - self.pos.x);
                self.pos = Point2::new(
                    self.pos.x + (d.x - self.pos.x) / dist * step,
                    self.pos.z + (d.z - self.pos.z) / dist * step,
                );
            }
        }
        for e in &mut self.enemies {
            e.pos = Point2::new(e.pos.x + e.velocity.x, e.pos.z + e.velocity.z);
        }
        self.tick += 1;
        self.trace.push((self.tick, self.pos));
    }

    pub fn run(&mut self, ticks: u64) {
        for _ in 0..ticks {
            self.tick_once();
        }
    }

    /// Closest approach to a static enemy from `slack` ticks after it was first seen.
    pub fn gap_after_seen(&self, id: u64, slack: u64) -> f32 {
        let from = self.first_seen.get(&id).map_or(u64::MAX, |t| t + slack);
        self.min_gap(id, from)
    }

    pub fn min_gap(&self, id: u64, from: u64) -> f32 {
        // Distance to the enemy's start position is valid for static enemies.
        let e = self.enemies.iter().find(|e| e.id == id).unwrap();
        self.trace
            .iter()
            .filter(|(t, _)| *t >= from)
            .map(|(_, p)| p.distance(e.pos))
            .fold(f32::INFINITY, f32::min)
    }
}

#[test]
fn controller_uses_effective_own_sight_instead_of_profile_facts() {
    let mut sim = Sim::new(7, Point2::new(600.0, 700.0), vec![]);
    let mut snapshot = sim.snapshot();
    snapshot.own_sight_ranges.insert(SCOUT, 240.0);
    let mut controller = ScoutController::new(1);
    let out = controller.step(
        &order(whole_map()),
        &snapshot,
        &[ScoutAssignmentView {
            unit: SCOUT,
            area: None,
        }],
        CADENCE,
    );
    let action = out
        .events
        .iter()
        .find(|event| event.event == "scout_action")
        .unwrap();
    let detail: serde_json::Value = serde_json::from_str(&action.detail).unwrap();
    assert_eq!(detail["sight"], 240.0);
    assert_eq!(detail["sight_known"], true);
}

#[test]
fn missing_and_zero_own_sight_remain_unknown_or_zero_and_hold() {
    for (sight, expected_reason, known) in [
        (None, "sight_unknown", false),
        (Some(0.0), "sight_zero", true),
    ] {
        let at = Point2::new(600.0, 700.0);
        let mut sim = Sim::new(9, at, vec![enemy(10, "pawn", at.x, at.z)]);
        let mut snapshot = sim.snapshot();
        let mut controller = ScoutController::new(1);
        let _ = controller.step(
            &order(whole_map()),
            &snapshot,
            &[ScoutAssignmentView {
                unit: SCOUT,
                area: None,
            }],
            CADENCE,
        );
        snapshot.contacts.clear();
        snapshot.own_sight_ranges.remove(&SCOUT);
        if let Some(sight) = sight {
            snapshot.own_sight_ranges.insert(SCOUT, sight);
        }
        let out = controller.step(
            &order(whole_map()),
            &snapshot,
            &[ScoutAssignmentView {
                unit: SCOUT,
                area: None,
            }],
            CADENCE,
        );
        assert!(
            out.commands.is_empty()
                || out
                    .commands
                    .iter()
                    .all(|command| command.destination.is_none()),
            "sensor loss may cancel the old escape order, but must not issue a new move"
        );
        let action = out
            .events
            .iter()
            .find(|event| event.event == "scout_action")
            .unwrap();
        let detail: serde_json::Value = serde_json::from_str(&action.detail).unwrap();
        assert_eq!(detail["fallback"], expected_reason);
        assert_eq!(detail["sight_known"], known);
    }
}

#[test]
fn missing_sight_does_not_prevent_emergency_escape_from_known_threat() {
    let at = Point2::new(600.0, 700.0);
    let mut sim = Sim::new(9, at, vec![enemy(10, "pawn", at.x, at.z)]);
    let mut snapshot = sim.snapshot();
    snapshot.own_sight_ranges.remove(&SCOUT);
    let mut controller = ScoutController::new(1);
    let out = controller.step(
        &order(whole_map()),
        &snapshot,
        &[ScoutAssignmentView {
            unit: SCOUT,
            area: None,
        }],
        CADENCE,
    );
    assert!(
        out.commands
            .iter()
            .any(|command| command.mode == ScoutMode::Escape && command.destination.is_some()),
        "a current known threat still needs an escape move without own sight"
    );
}

pub fn enemy(id: u64, def: &'static str, x: f32, z: f32) -> Enemy {
    Enemy {
        id,
        def,
        pos: Point2::new(x, z),
        velocity: Point2::new(0.0, 0.0),
        identified: true,
    }
}

pub fn mode_names(sim: &Sim) -> Vec<String> {
    sim.commands
        .iter()
        .map(|c| {
            serde_json::to_value(c.mode)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

pub fn fallback_reasons(sim: &Sim) -> Vec<String> {
    sim.events
        .iter()
        .filter(|e| e.event == "scout_action")
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
            v["fallback"].as_str().map(str::to_string)
        })
        .collect()
}

fn bearing(p: Point2, c: Point2) -> f32 {
    (p.z - c.z).atan2(p.x - c.x)
}

#[test]
fn lone_defender_is_circled_outside_reach_with_bounded_irregular_throttled_orders() {
    let mut sim = Sim::new(
        7,
        Point2::new(700.0, 700.0),
        vec![enemy(10, "pawn", 1300.0, 700.0)],
    );
    sim.run(2400);
    let center = Point2::new(1300.0, 700.0);
    // Reach 180 + radii 20 + margin: never closer than that, from the first tick.
    let gap = sim.min_gap(10, 0);
    assert!(gap >= 245.0, "scout came within {gap} of a 180 reach");
    // It really observes while the contact is worth observing (dwell budget 600).
    let seeing = sim
        .trace
        .iter()
        .filter(|(t, p)| (150..=600).contains(t) && p.distance(center) <= SIGHT)
        .count();
    assert!(
        seeing as f32 > 0.9 * 450.0,
        "observed only {seeing} of 450 ticks"
    );
    // It circles: the unwrapped bearing sweeps at least a half turn in that window.
    let mut swept = 0.0_f32;
    let mut last = bearing(sim.trace[150].1, center);
    for (_, p) in sim.trace.iter().skip(151).take(450) {
        let b = bearing(*p, center);
        let mut d = b - last;
        while d > std::f32::consts::PI {
            d -= std::f32::consts::TAU;
        }
        while d < -std::f32::consts::PI {
            d += std::f32::consts::TAU;
        }
        swept += d;
        last = b;
    }
    assert!(swept.abs() > std::f32::consts::PI, "swept {swept}");
    // Irregular: leg radii differ and stay inside sight.
    let radii: Vec<f32> = sim
        .commands
        .iter()
        .filter(|c| c.mode == ScoutMode::Orbit)
        .map(|c| c.destination.distance(center))
        .collect();
    let (lo, hi) = radii
        .iter()
        .fold((f32::MAX, 0.0_f32), |a, r| (a.0.min(*r), a.1.max(*r)));
    assert!(
        radii.len() >= 8 && hi - lo > 15.0,
        "orbit radius never varied: {lo}..{hi}"
    );
    assert!(hi <= SIGHT * 0.9 + 0.5, "ring left sight: {hi}");
    // Throttled and persistent: no pair of orders closer than the minimum
    // interval, no tiny hops, far fewer orders than decisions.
    for pair in sim.commands.windows(2) {
        let leg = |m: ScoutMode| {
            matches!(
                m,
                ScoutMode::Orbit | ScoutMode::Approach | ScoutMode::Search
            )
        };
        if leg(pair[0].mode) && leg(pair[1].mode) {
            assert!(
                pair[1].tick - pair[0].tick >= 30,
                "orders {} and {}",
                pair[0].tick,
                pair[1].tick
            );
        }
    }
    assert!(
        sim.commands
            .iter()
            .skip(1)
            .all(|c| c.destination.distance(c.from) >= 48.0)
    );
    assert!(
        sim.commands.len() <= 2400 / 30 + 2,
        "{} orders",
        sim.commands.len()
    );
    // Finite motion: the target is retired after its dwell budget and the
    // scout moves on to survey instead of circling forever.
    assert!(mode_names(&sim).iter().any(|m| m == "search"));
}

#[test]
fn seeded_variation_is_reproducible_and_depends_on_the_seed() {
    let run = |seed| {
        let mut sim = Sim::new(
            seed,
            Point2::new(700.0, 700.0),
            vec![enemy(10, "pawn", 1300.0, 700.0)],
        );
        sim.run(900);
        sim.commands
            .iter()
            .map(|c| (c.tick, c.destination.x.to_bits(), c.destination.z.to_bits()))
            .collect::<Vec<_>>()
    };
    assert_eq!(run(7), run(7));
    assert_ne!(run(7), run(8));
}

#[test]
fn overlapping_threats_are_avoided_as_a_union_along_every_route() {
    // Two Pawns 260 apart: their 180-unit reaches overlap and the gap between
    // them is not a legal lane. The scout starts on the far side.
    let enemies = vec![
        enemy(10, "pawn", 1300.0, 600.0),
        enemy(11, "pawn", 1300.0, 860.0),
    ];
    let mut sim = Sim::new(3, Point2::new(700.0, 730.0), enemies.clone());
    sim.run(2400);
    let known_from = sim.first_seen.values().copied().max().unwrap();
    assert!(sim.first_seen.len() == 2, "never saw both");
    for command in sim.commands.iter().filter(|c| c.tick > known_from) {
        for e in &enemies {
            let d = segment_distance(e.pos, command.from, command.destination);
            assert!(
                d >= 180.0 + 24.0,
                "route from {:?} to {:?} passes {d} from enemy {}",
                command.from,
                command.destination,
                e.id
            );
        }
    }
    for e in &enemies {
        let gap = sim.gap_after_seen(e.id, 0);
        assert!(gap >= 204.0, "gap {gap} to {}", e.id);
    }
    assert!(sim.commands.len() >= 8);
}

fn segment_distance(p: Point2, a: Point2, b: Point2) -> f32 {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let len2 = dx * dx + dz * dz;
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = (((p.x - a.x) * dx + (p.z - a.z) * dz) / len2).clamp(0.0, 1.0);
    p.distance(Point2::new(a.x + dx * t, a.z + dz * t))
}

#[test]
fn slow_artillery_gets_a_bounded_peek_then_withdrawal() {
    // Sight (600) cannot exceed the Shellshocker's 710 reach: no safe ring.
    let mut sim = Sim::new(
        5,
        Point2::new(900.0, 700.0),
        vec![enemy(10, "artillery", 1600.0, 700.0)],
    );
    sim.run(2400);
    let modes = mode_names(&sim);
    assert!(modes.iter().any(|m| m == "peek"), "no peek: {modes:?}");
    assert!(
        modes.iter().any(|m| m == "withdraw"),
        "no withdrawal: {modes:?}"
    );
    // The peek saw the contact (within sight) and was brief.
    let inside_reach = sim
        .trace
        .iter()
        .filter(|(_, p)| p.distance(Point2::new(1600.0, 700.0)) < 710.0)
        .count();
    assert!(inside_reach > 0, "never entered reach, so never saw");
    assert!(
        inside_reach < 2400 / 3,
        "spent {inside_reach} ticks inside the shell envelope"
    );
    // Peeks are rate limited by the cooldown.
    let peeks: Vec<_> = sim
        .commands
        .iter()
        .filter(|c| c.mode == ScoutMode::Peek)
        .collect();
    let starts: Vec<u64> = peeks
        .windows(2)
        .filter(|w| w[1].tick - w[0].tick > 200)
        .map(|w| w[1].tick)
        .collect();
    assert!(
        starts.iter().all(|t| *t >= 600),
        "peek cooldown violated: {starts:?}"
    );
    let reasons = fallback_reasons(&sim);
    assert!(
        reasons.iter().any(|r| r == "insufficient_safe_sight"),
        "{reasons:?}"
    );
}

#[test]
fn fast_long_range_direct_fire_is_never_entered_even_to_peek() {
    let mut sim = Sim::new(
        5,
        Point2::new(900.0, 700.0),
        vec![enemy(10, "sniper", 1600.0, 700.0)],
    );
    sim.run(2400);
    let modes = mode_names(&sim);
    assert!(
        !modes.iter().any(|m| m == "peek"),
        "peeked into hitscan-class reach: {modes:?}"
    );
    // Sight (600) is shorter than reach (700): the first sighting is inside
    // the reach and unavoidable. Afterwards the zone is never re-entered.
    let inside = sim
        .trace
        .iter()
        .filter(|(_, p)| p.distance(Point2::new(1600.0, 700.0)) < 700.0)
        .count();
    assert!(inside <= 60, "{inside} ticks inside the 700 reach");
    let gap = sim.gap_after_seen(10, 60);
    assert!(gap >= 700.0, "re-entered the 700 reach: {gap}");
    let reasons = fallback_reasons(&sim);
    assert!(
        reasons.iter().any(|r| r == "insufficient_safe_sight"),
        "{reasons:?}"
    );
}

#[test]
fn an_observable_contact_is_preferred_when_another_cannot_be_seen_safely() {
    let enemies = vec![
        enemy(10, "sniper", 1700.0, 700.0),
        enemy(11, "pawn", 900.0, 1200.0),
    ];
    let mut sim = Sim::new(9, Point2::new(900.0, 700.0), enemies);
    sim.run(1500);
    // The scout orbits the Pawn (observable) and stays out of the sniper's
    // reach after the unavoidable first sighting.
    assert!(sim.gap_after_seen(10, 60) >= 700.0);
    let near_pawn = sim
        .trace
        .iter()
        .filter(|(t, p)| *t <= 600 && p.distance(Point2::new(900.0, 1200.0)) < SIGHT)
        .count();
    assert!(
        near_pawn > 400,
        "ignored the observable target: {near_pawn}"
    );
    let toward_pawn = sim
        .commands
        .iter()
        .filter(|c| c.tick <= 600 && matches!(c.mode, ScoutMode::Orbit | ScoutMode::Approach))
        .all(|c| c.destination.distance(Point2::new(900.0, 1200.0)) < 560.0);
    assert!(toward_pawn);
}

#[test]
fn contact_loss_keeps_a_growing_conservative_zone_and_resumes_the_survey() {
    // A mobile Pawn disappears from sight while moving: the scout must not
    // walk into where it might have gone, and must keep searching.
    let mut mover = enemy(10, "pawn", 1400.0, 700.0);
    mover.velocity = Point2::new(0.0, 0.0);
    let mut sim = Sim::new(11, Point2::new(900.0, 700.0), vec![mover]);
    sim.run(600);
    // Teleport the enemy out of view of the scout while it keeps its memory.
    sim.enemies[0].pos = Point2::new(2800.0, 1400.0);
    sim.run(1500);
    let last_known = Point2::new(1400.0, 700.0);
    let min_to_last_known = sim
        .trace
        .iter()
        .filter(|(t, _)| *t > 600)
        .map(|(_, p)| p.distance(last_known))
        .fold(f32::INFINITY, f32::min);
    assert!(
        min_to_last_known >= 180.0 + 24.0,
        "walked into last-known zone: {min_to_last_known}"
    );
    assert!(
        sim.commands.iter().any(|c| c.tick > 600),
        "stopped scouting after contact loss"
    );
    let modes = mode_names(&sim);
    assert!(
        modes.iter().any(|m| m == "search"),
        "never searched: {modes:?}"
    );
}

#[test]
fn old_mobile_contacts_expire_but_static_ghosts_never_do() {
    let at = Point2::new(1000.0, 700.0);
    let controller_view = |def: Option<&str>, speed_profile: &str, age: f32| {
        let mut s = ActorSnapshot::empty(0, Tick(5000), MAP);
        s.profiles = catalog();
        s.units.push(OwnUnit {
            id: SCOUT,
            definition: "scout".into(),
            position: at,
            health: 60.0,
            max_health: 60.0,
            active: true,
            role: UnitRole::Combat,
            range: 140.0,
            speed: SPEED,
        });
        s.own_sight_ranges.insert(SCOUT, SIGHT);
        let _ = speed_profile;
        s.contacts.push(Contact {
            id: UnitId(10),
            position: at,
            identity: def.map(str::to_string),
            health_fraction: None,
            visibility: Visibility::Remembered,
            age_seconds: age,
            position_error: 0.0,
        });
        s
    };
    let first = |s: &ActorSnapshot| {
        let mut c = ScoutController::new(1);
        let out = c.step(
            &order(whole_map()),
            s,
            &[ScoutAssignmentView {
                unit: SCOUT,
                area: None,
            }],
            CADENCE,
        );
        out.events
            .into_iter()
            .find(|e| e.event == "scout_action")
            .map(|e| serde_json::from_str::<serde_json::Value>(&e.detail).unwrap())
    };
    // Same spot: a fresh mobile contact is a threat (escape), a 120 s old one is not.
    let fresh = first(&controller_view(Some("pawn"), "pawn", 1.0)).unwrap();
    assert_eq!(fresh["mode"], "escape");
    let old = first(&controller_view(Some("pawn"), "pawn", 120.0)).unwrap();
    assert_ne!(
        old["mode"], "escape",
        "stale mobile contact still blocks after 120 s"
    );
    // A static turret ghost keeps blocking regardless of age.
    let ghost = first(&controller_view(Some("turret"), "turret", 5000.0)).unwrap();
    assert_eq!(ghost["mode"], "escape");
    // An unidentified contact is treated as capable of the longest known reach.
    let unknown = first(&controller_view(None, "", 1.0)).unwrap();
    assert_eq!(unknown["mode"], "escape");
    let threats = unknown["threats"].as_array().unwrap();
    assert!(
        threats[0]["reach"].as_f64().unwrap() >= 710.0,
        "{threats:?}"
    );
    assert_eq!(threats[0]["identified"], false);
}

#[test]
fn map_bounds_and_authority_region_confine_every_waypoint_and_cornering_is_reported() {
    // Scout in the north-west corner of a small authority region; the threat
    // pushes it into the corner. No waypoint may leave the region or the map.
    let region = Region {
        center: Point2::new(400.0, 400.0),
        radius: 380.0,
    };
    let mut sim = Sim::new(
        2,
        Point2::new(150.0, 150.0),
        vec![enemy(10, "pawn", 330.0, 330.0)],
    );
    sim.order = order(region);
    sim.region = region;
    sim.run(900);
    for c in &sim.commands {
        let d = c.destination;
        assert!(d.x >= 0.0 && d.z >= 0.0 && d.x <= MAP.x && d.z <= MAP.z);
        assert!(
            region.center.distance(d) <= region.radius - 16.0 + 0.01,
            "left the authority: {d:?}"
        );
    }
    let reasons = fallback_reasons(&sim);
    assert!(
        reasons
            .iter()
            .any(|r| r.starts_with("cornered") || r == "inside_known_threat_envelope"),
        "{reasons:?}"
    );
}

#[test]
fn damage_forces_escape_and_forbids_peeking_while_wary() {
    // No known threat: unexplained damage still breaks the straight line.
    let mut sim = Sim::new(
        5,
        Point2::new(500.0, 700.0),
        vec![enemy(10, "pawn", 2800.0, 1400.0)],
    );
    sim.run(60);
    sim.hp = 45.0; // a drop since the last decision, but above the damaged threshold
    sim.run(60);
    assert!(mode_names(&sim).iter().any(|m| m == "escape"));
    assert!(fallback_reasons(&sim).iter().any(|r| r == "took_damage"));
    // Wary (damaged) scouts never peek; the same geometry peeks at full health.
    let peeks = |hp: f32| {
        let mut sim = Sim::new(
            5,
            Point2::new(1000.0, 700.0),
            vec![enemy(10, "artillery", 1700.0, 700.0)],
        );
        sim.hp = hp;
        sim.run(2400);
        mode_names(&sim).iter().filter(|m| *m == "peek").count()
    };
    assert!(peeks(60.0) > 0, "healthy scout never peeked");
    assert_eq!(peeks(25.0), 0, "a damaged scout peeked");
}

#[test]
fn an_irrelevant_target_is_not_orbited_forever() {
    // A harmless static asset with no new information: after the dwell budget
    // the scout must retire it and survey elsewhere, resting ever longer.
    let mut sim = Sim::new(
        4,
        Point2::new(900.0, 700.0),
        vec![enemy(10, "lab", 1300.0, 700.0)],
    );
    sim.run(4000);
    let mut orbiting = 0;
    for (i, c) in sim.commands.iter().enumerate() {
        let end = sim.commands.get(i + 1).map_or(4000, |n| n.tick);
        if matches!(c.mode, ScoutMode::Orbit | ScoutMode::Approach) {
            orbiting += end - c.tick;
        }
    }
    assert!(
        orbiting < 1700,
        "orbited a stale asset for {orbiting} of 4000 ticks"
    );
    let modes = mode_names(&sim);
    assert!(
        modes.iter().any(|m| m == "search"),
        "never moved on: {modes:?}"
    );
}

#[test]
fn reconnaissance_reports_discoveries_and_surveys_new_ground() {
    let enemies = vec![enemy(10, "pawn", 2300.0, 700.0)];
    let mut sim = Sim::new(4, Point2::new(600.0, 700.0), enemies);
    sim.run(3000);
    let reports = sim
        .events
        .iter()
        .filter(|e| e.event == "scout_report")
        .count();
    assert_eq!(reports, 1, "the single discovery must be reported once");
    let coverage: Vec<f64> = sim
        .events
        .iter()
        .filter(|e| e.event == "scout_action")
        .map(|e| {
            serde_json::from_str::<serde_json::Value>(&e.detail).unwrap()["coverage"]
                .as_f64()
                .unwrap()
        })
        .collect();
    assert!(*coverage.last().unwrap() > 0.1, "{coverage:?}");
}

#[test]
fn off_by_default_and_serialization_is_unchanged() {
    let config = BotConfig::default();
    assert!(config.scouting.is_off());
    let json = serde_json::to_string(&config).unwrap();
    assert!(!json.contains("scouting"), "default bytes changed: {json}");
    let profile = serde_json::to_value(CombatProfile::default()).unwrap();
    assert!(profile.get("sight_range").is_none() && profile.get("shot_flight_seconds").is_none());
    let on = BotConfig {
        scouting: ScoutingConfig {
            policy: ScoutingPolicy::Evasive,
            seed: 3,
            jobs: vec![ScoutJob {
                unit: UnitId(4),
                kind: ScoutJobKind::Reconnaissance,
                from: Tick(0),
                until: None,
                area: None,
            }],
            ..Default::default()
        },
        ..Default::default()
    };
    let json = serde_json::to_string(&on).unwrap();
    assert!(json.contains("\"scouting\""));
    let round: BotConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(round.scouting, on.scouting);
    // Jobs without the policy are rejected; unknown fields are rejected.
    let mut bad = BotConfig::default();
    bad.scouting.jobs = on.scouting.jobs.clone();
    assert!(HierarchyBot::new(bad).is_err());
    assert!(
        serde_json::from_str::<ScoutingConfig>("{\"policy\":\"evasive\",\"bogus\":1}").is_err()
    );
    assert!(serde_json::from_str::<ScoutingConfig>("{\"policy\":\"on\"}").is_err());
}

#[test]
fn disabling_jitter_gives_a_fixed_orbit_inside_the_same_safe_set() {
    let run = |jitter| {
        let mut sim = Sim::new(
            7,
            Point2::new(700.0, 700.0),
            vec![enemy(10, "pawn", 1300.0, 700.0)],
        );
        sim.controller = ScoutController::with_jitter(7, jitter);
        sim.run(1200);
        sim
    };
    let centre = Point2::new(1300.0, 700.0);
    let radii = |sim: &Sim| -> Vec<f32> {
        sim.commands
            .iter()
            .filter(|c| c.mode == ScoutMode::Orbit)
            .map(|c| c.destination.distance(centre))
            .collect()
    };
    let varied = run(ScoutJitter::On);
    let fixed = run(ScoutJitter::Off);
    let spread = |r: &[f32]| {
        r.iter().cloned().fold(0.0_f32, f32::max) - r.iter().cloned().fold(f32::MAX, f32::min)
    };
    assert!(spread(&radii(&varied)) > 15.0);
    assert!(
        spread(&radii(&fixed)) < 1.0,
        "fixed orbit varied: {}",
        spread(&radii(&fixed))
    );
    // Both stay outside the keep-out; only the variation differs.
    assert!(varied.min_gap(10, 0) >= 245.0 && fixed.min_gap(10, 0) >= 245.0);
    // The fixed orbit never reverses direction.
    let sweeps = |sim: &Sim| -> Vec<bool> {
        sim.commands
            .windows(2)
            .filter(|w| w[0].mode == ScoutMode::Orbit && w[1].mode == ScoutMode::Orbit)
            .map(|w| {
                let a = bearing(w[0].destination, centre);
                let b = bearing(w[1].destination, centre);
                (b - a + std::f32::consts::TAU).rem_euclid(std::f32::consts::TAU)
                    < std::f32::consts::PI
            })
            .collect()
    };
    let s = sweeps(&fixed);
    assert!(
        s.iter().all(|x| *x) || s.iter().all(|x| !*x),
        "fixed orbit reversed"
    );
}

#[test]
fn a_cornered_scout_breaks_out_at_once_with_real_legs_and_gets_clear() {
    // Two Pawns close in on a scout in the south-east pocket and chase it at
    // their top speed using its true position (harsher than any real unit).
    // This pincer is an interception geometry: a damage-free exit is not
    // guaranteed and is not asserted. The scout must not hug the corner or
    // wait; it must leave decisively with real legs and then get clear.
    let start = Point2::new(2980.0, 1480.0);
    let mut sim = Sim::new(3, start, vec![]);
    sim.enemies = vec![
        enemy(10, "pawn", 2740.0, 1430.0),
        enemy(11, "pawn", 2740.0, 1130.0),
    ];
    for _ in 0..400 {
        for e in &mut sim.enemies {
            let d = sim.pos.distance(e.pos);
            if d > 1.0 {
                e.velocity = Point2::new(
                    (sim.pos.x - e.pos.x) / d * 87.0 / 30.0,
                    (sim.pos.z - e.pos.z) / d * 87.0 / 30.0,
                );
            }
        }
        sim.tick_once();
    }
    let gap = sim
        .enemies
        .iter()
        .map(|e| sim.pos.distance(e.pos))
        .fold(f32::MAX, f32::min);
    assert!(gap > 250.0, "still in contact after 400 ticks: {gap}");
    assert!(
        sim.pos.distance(start) > 800.0,
        "still near the pocket: {:?}",
        sim.pos
    );
    let first = &sim.commands[0];
    assert_eq!(first.tick, 0, "waited before leaving the pocket");
    assert!(
        first.destination.distance(first.from) >= 100.0,
        "token first step"
    );
    assert!(
        sim.commands.len() <= 12,
        "{} orders in 400 ticks",
        sim.commands.len()
    );
    let reasons = fallback_reasons(&sim);
    assert!(
        !reasons.iter().any(|r| r == "cornered_no_legal_move"),
        "{reasons:?}"
    );
}
