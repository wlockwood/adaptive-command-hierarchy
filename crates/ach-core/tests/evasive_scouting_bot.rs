//! ACH-1011 integration through `HierarchyBot`: explicit reconnaissance and
//! chaff assignment, release, and the mixed-platoon guarantees.
use ach_core::*;
use std::collections::{BTreeMap, BTreeSet};

const MAP: Point2 = Point2 {
    x: 1600.0,
    z: 1400.0,
};
const FACTORY: UnitId = UnitId(90);

#[derive(Clone)]
struct Body {
    def: &'static str,
    pos: Point2,
    speed: f32,
    range: f32,
}

struct Rig {
    bot: HierarchyBot,
    bodies: BTreeMap<u64, Body>,
    dest: BTreeMap<u64, Point2>,
    enemies: Vec<(u64, &'static str, Point2)>,
    missing_sight: BTreeSet<u64>,
    tick: u64,
    feedback: Vec<CommandResult>,
}

fn profile(name: &str, role: UnitRole, range: f32, speed: f32, _sight: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.0,
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed,
        range,
        damage: if range > 0.0 { 20.0 } else { 0.0 },
        role,
        build_options: vec![],
        combat: CombatProfile {
            radius: 12.0,
            shot_flight_seconds: 0.3,
            ..Default::default()
        },
    }
}

fn config(scouting: ScoutingConfig) -> BotConfig {
    let region = Region {
        center: Point2::new(800.0, 700.0),
        radius: 1100.0,
    };
    BotConfig {
        mission: MissionKind::Raid,
        target: Some(FACTORY),
        region,
        rally: Point2::new(150.0, 700.0),
        deadline: Tick(3000),
        expires: Tick(3100),
        platoon_policy: PlatoonPolicy::Coordinated,
        scouting,
        ..BotConfig::default()
    }
}

fn learned_config(scouting: ScoutingConfig) -> BotConfig {
    let mut config = config(scouting);
    config.platoon_policy = PlatoonPolicy::Learned;
    config.platoon_model = Some(platoon_policy::new_model_v2(0).unwrap());
    config.policy_trace = true;
    config
}

impl Rig {
    fn new(scouting: ScoutingConfig, with_scout: bool) -> Self {
        Self::with_bot_config(config(scouting), with_scout)
    }

    fn new_learned(scouting: ScoutingConfig, with_scout: bool) -> Self {
        Self::with_bot_config(learned_config(scouting), with_scout)
    }

    fn with_bot_config(bot_config: BotConfig, with_scout: bool) -> Self {
        let mut bodies = BTreeMap::new();
        for (id, x, z) in [(1u64, 300.0, 600.0), (2, 300.0, 700.0), (3, 300.0, 800.0)] {
            bodies.insert(
                id,
                Body {
                    def: "pawn",
                    pos: Point2::new(x, z),
                    speed: 87.0,
                    range: 180.0,
                },
            );
        }
        if with_scout {
            bodies.insert(
                5,
                Body {
                    def: "tick",
                    pos: Point2::new(250.0, 1250.0),
                    speed: 132.0,
                    range: 140.0,
                },
            );
        }
        Self {
            bot: HierarchyBot::new(bot_config).unwrap(),
            bodies,
            dest: BTreeMap::new(),
            enemies: vec![
                (91, "pawn", Point2::new(1000.0, 650.0)),
                (92, "pawn", Point2::new(1000.0, 760.0)),
                (90, "lab", Point2::new(1200.0, 700.0)),
            ],
            missing_sight: BTreeSet::new(),
            tick: 0,
            feedback: vec![],
        }
    }

    fn snapshot(&self) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(self.tick), MAP);
        s.profiles.insert(
            "pawn".into(),
            profile("pawn", UnitRole::Combat, 180.0, 87.0, 429.0),
        );
        s.profiles.insert(
            "tick".into(),
            profile("tick", UnitRole::Combat, 140.0, 132.0, 600.0),
        );
        s.profiles.insert(
            "lab".into(),
            profile("lab", UnitRole::Factory, 0.0, 0.0, 0.0),
        );
        for (id, b) in &self.bodies {
            if !self.missing_sight.contains(id) {
                s.own_sight_ranges.insert(
                    UnitId(*id),
                    match b.def {
                        "tick" => 600.0,
                        "pawn" => 429.0,
                        _ => 0.0,
                    },
                );
            }
            s.units.push(OwnUnit {
                id: UnitId(*id),
                definition: b.def.into(),
                position: b.pos,
                health: 100.0,
                max_health: 100.0,
                active: true,
                role: UnitRole::Combat,
                range: b.range,
                speed: b.speed,
            });
        }
        for (id, def, pos) in &self.enemies {
            s.contacts.push(Contact {
                id: UnitId(*id),
                position: *pos,
                identity: Some((*def).into()),
                health_fraction: Some(1.0),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.0,
                position_error: 0.0,
            });
        }
        s
    }

    fn step(&mut self) -> BotStep {
        let s = self.snapshot();
        let out = self
            .bot
            .step(
                &s,
                &AdapterFeedback {
                    commands: std::mem::take(&mut self.feedback),
                    ..Default::default()
                },
            )
            .unwrap();
        for p in &out.commands {
            self.feedback.push(CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            });
            match &p.command {
                CoreCommand::CombatIntent {
                    unit,
                    destination: Some(d),
                    ..
                } => {
                    self.dest.insert(unit.0, *d);
                }
                CoreCommand::CancelOrders { unit } => {
                    self.dest.remove(&unit.0);
                }
                _ => {}
            }
        }
        for (id, b) in &mut self.bodies {
            if let Some(d) = self.dest.get(id) {
                let dist = b.pos.distance(*d);
                let step = (b.speed / 30.0).min(dist);
                if dist > 0.01 {
                    b.pos = Point2::new(
                        b.pos.x + (d.x - b.pos.x) / dist * step,
                        b.pos.z + (d.z - b.pos.z) / dist * step,
                    );
                }
            }
        }
        self.tick += 1;
        out
    }

    fn owner(&self, unit: u64) -> Option<ControllerId> {
        self.bot.roster.token(UnitId(unit)).map(|t| t.owner)
    }
}

fn recon(unit: u64, from: u64, until: Option<u64>) -> ScoutJob {
    ScoutJob {
        unit: UnitId(unit),
        kind: ScoutJobKind::Reconnaissance,
        from: Tick(from),
        until: until.map(Tick),
        area: None,
    }
}
fn chaff(unit: u64, from: u64, until: Option<u64>) -> ScoutJob {
    ScoutJob {
        kind: ScoutJobKind::Chaff,
        ..recon(unit, from, until)
    }
}
fn evasive(jobs: Vec<ScoutJob>) -> ScoutingConfig {
    ScoutingConfig {
        policy: ScoutingPolicy::Evasive,
        seed: 9,
        jobs,
        ..Default::default()
    }
}

fn near_enemy(rig: &Rig, p: Point2, margin: f32) -> bool {
    rig.enemies
        .iter()
        .any(|(_, def, e)| *def == "pawn" && p.distance(*e) <= 180.0 + margin)
}

/// (unit, destination bits, target, pursuit) of the platoon members' orders.
type Order = (u64, Option<(u32, u32)>, String);
fn platoon_orders(step: &BotStep) -> Vec<Order> {
    step.commands
        .iter()
        .filter_map(|p| match &p.command {
            CoreCommand::CombatIntent {
                unit,
                destination,
                target,
                pursuit,
            } if unit.0 != 5 => Some((
                unit.0,
                destination.map(|d| (d.x.to_bits(), d.z.to_bits())),
                format!("{target:?}{pursuit}"),
            )),
            CoreCommand::CancelOrders { unit } if unit.0 != 5 => {
                Some((unit.0, None, "cancel".into()))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn mixed_platoon_scout_neither_charges_with_it_nor_blocks_its_engagement() {
    // A: scout assigned reconnaissance. B: the same scenario without the
    // scout. C: the current controller with the same unit as a platoon member.
    let mut a = Rig::new(evasive(vec![recon(5, 0, None)]), true);
    let mut b = Rig::new(ScoutingConfig::default(), false);
    let mut c = Rig::new(ScoutingConfig::default(), true);
    let mut scout_orders = 0;
    let mut charged_in_c = false;
    let mut plan_events_a = vec![];
    let mut plan_events_b = vec![];
    for _ in 0..1500 {
        let sa = a.step();
        let sb = b.step();
        let sc = c.step();
        // The platoon is driven identically with or without the detached scout.
        assert_eq!(platoon_orders(&sa), platoon_orders(&sb), "tick {}", a.tick);
        for e in sa
            .decision
            .events
            .iter()
            .filter(|e| e.event == "platoon_plan")
        {
            plan_events_a.push(e.detail.clone());
        }
        for e in sb
            .decision
            .events
            .iter()
            .filter(|e| e.event == "platoon_plan")
        {
            plan_events_b.push(e.detail.clone());
        }
        for p in &sa.commands {
            if let CoreCommand::CombatIntent {
                unit: UnitId(5),
                destination: Some(d),
                target,
                pursuit,
            } = &p.command
            {
                scout_orders += 1;
                assert_eq!(
                    p.owner,
                    ControllerId(4),
                    "scout orders belong to the scout job"
                );
                assert!(target.is_none() && !pursuit, "a scout never pursues");
                assert!(
                    !near_enemy(&a, *d, 24.0),
                    "scout sent to {d:?} inside enemy reach"
                );
            }
        }
        for p in &sc.commands {
            if let CoreCommand::CombatIntent {
                unit: UnitId(5),
                destination: Some(d),
                ..
            } = &p.command
                && near_enemy(&c, *d, 0.0)
            {
                charged_in_c = true;
            }
        }
    }
    assert!(
        scout_orders >= 10,
        "the scout never scouted: {scout_orders}"
    );
    assert!(
        charged_in_c,
        "control: the unassigned unit joins the assault, so the contrast is real"
    );
    assert_eq!(
        plan_events_a, plan_events_b,
        "plan decisions must not depend on the scout"
    );
    assert!(
        plan_events_a.iter().any(|d| d.contains("\"stage\"")),
        "platoon never planned an engagement"
    );
    // The platoon actually engaged: its members closed to firing range.
    let closest = a
        .bodies
        .iter()
        .filter(|(id, _)| **id != 5)
        .map(|(_, body)| {
            a.enemies
                .iter()
                .map(|(_, _, e)| body.pos.distance(*e))
                .fold(f32::MAX, f32::min)
        })
        .fold(f32::MAX, f32::min);
    assert!(
        closest <= 200.0,
        "platoon never reached the enemy: {closest}"
    );
    // The scout stayed alive outside the reach the whole time.
    let scout = a.bodies[&5].pos;
    assert!(!near_enemy(&a, scout, 0.0));
}

#[test]
fn sensor_loss_cancels_scout_move_through_scheduler_with_current_epoch() {
    let mut bot_config = config(evasive(vec![recon(5, 0, None)]));
    // Exercise consecutive execution opportunities without assuming that
    // production's three-tick cadence runs on intervening observations.
    bot_config.cadences.execution = 1;
    let mut rig = Rig::with_bot_config(bot_config, true);
    let first = rig.step();
    assert!(
        first.commands.iter().any(|proposal| matches!(
            proposal.command,
            CoreCommand::CombatIntent {
                unit: UnitId(5),
                destination: Some(_),
                ..
            }
        )),
        "fixture must first issue a real scout move"
    );
    assert!(rig.dest.contains_key(&5));
    let token = rig.bot.roster.token(UnitId(5)).unwrap();
    let position_before_loss = rig.bodies[&5].pos;

    rig.missing_sight.insert(5);
    let lost = rig.step();
    let cancellation = lost
        .commands
        .iter()
        .find(|proposal| {
            matches!(
                proposal.command,
                CoreCommand::CancelOrders { unit: UnitId(5) }
            )
        })
        .expect("sensor loss must submit a scheduler-authorized cancellation");
    assert_eq!(cancellation.owner, token.owner);
    assert_eq!(cancellation.epoch, token.epoch);
    assert!(
        !rig.dest.contains_key(&5),
        "the old engine order must be removed"
    );
    assert_eq!(rig.bodies[&5].pos, position_before_loss);

    let next = rig.step();
    assert!(
        !next.commands.iter().any(|proposal| matches!(
            proposal.command,
            CoreCommand::CancelOrders { unit: UnitId(5) }
        )),
        "a held scout should not emit a cancellation every tick"
    );
    assert_eq!(rig.bodies[&5].pos, position_before_loss);
}

#[test]
fn recon_after_chaff_gets_fresh_command_state_and_epoch() {
    let mut rig = Rig::new(
        evasive(vec![
            recon(5, 0, Some(10)),
            chaff(5, 10, Some(15)),
            recon(5, 15, None),
        ]),
        true,
    );
    let initial = rig.step();
    let initial_epoch = initial
        .commands
        .iter()
        .find(|proposal| {
            matches!(
                proposal.command,
                CoreCommand::CombatIntent {
                    unit: UnitId(5),
                    destination: Some(_),
                    ..
                }
            )
        })
        .expect("first reconnaissance assignment should issue a move")
        .epoch;
    for _ in 0..14 {
        rig.step();
    }
    let resumed = rig.step();
    let new_move = resumed
        .commands
        .iter()
        .find(|proposal| {
            matches!(
                proposal.command,
                CoreCommand::CombatIntent {
                    unit: UnitId(5),
                    destination: Some(_),
                    ..
                }
            )
        })
        .expect("reconnaissance after chaff must issue a fresh move immediately");
    assert!(
        new_move.epoch > initial_epoch,
        "ownership transfer must advance epoch"
    );
    assert_eq!(new_move.owner, ControllerId(4));
}

#[test]
fn recon_after_chaff_without_sight_cancels_inherited_squad_move() {
    let mut rig = Rig::new(
        evasive(vec![
            recon(5, 0, Some(10)),
            chaff(5, 10, Some(15)),
            recon(5, 15, None),
        ]),
        true,
    );
    let initial = rig.step();
    let initial_epoch = initial
        .commands
        .iter()
        .find(|proposal| {
            matches!(
                proposal.command,
                CoreCommand::CombatIntent {
                    unit: UnitId(5),
                    destination: Some(_),
                    ..
                }
            )
        })
        .expect("first reconnaissance assignment should issue a move")
        .epoch;
    for _ in 0..14 {
        rig.step();
    }
    assert_eq!(
        rig.owner(5),
        Some(ControllerId(11)),
        "chaff returns control to the squad"
    );
    assert!(
        rig.dest.contains_key(&5),
        "the squad's previous move is still active"
    );
    rig.missing_sight.insert(5);
    let position_before_recon = rig.bodies[&5].pos;

    let resumed = rig.step();
    let current_token = rig.bot.roster.token(UnitId(5)).unwrap();
    let cancellation = resumed
        .commands
        .iter()
        .find(|proposal| {
            matches!(
                proposal.command,
                CoreCommand::CancelOrders { unit: UnitId(5) }
            )
        })
        .expect("fresh Hold must cancel the squad move when recon resumes without sight");
    assert!(current_token.epoch > initial_epoch);
    assert_eq!(cancellation.owner, current_token.owner);
    assert_eq!(cancellation.epoch, current_token.epoch);
    assert!(!rig.dest.contains_key(&5));
    assert_eq!(rig.bodies[&5].pos, position_before_recon);

    let next = rig.step();
    assert!(
        !next.commands.iter().any(|proposal| matches!(
            proposal.command,
            CoreCommand::CancelOrders { unit: UnitId(5) }
        )),
        "the fresh Hold cancellation should be one-shot"
    );
}

#[test]
fn learned_v2_separates_combat_features_from_explicit_sensor_witness_inputs() {
    let mut baseline = Rig::new_learned(ScoutingConfig::default(), false);
    let mut north = Rig::new_learned(evasive(vec![recon(5, 0, None)]), true);
    let mut south = Rig::new_learned(evasive(vec![recon(5, 0, None)]), true);
    north.bodies.get_mut(&5).unwrap().pos = Point2::new(250.0, 1250.0);
    south.bodies.get_mut(&5).unwrap().pos = Point2::new(1350.0, 180.0);
    for _ in 0..450 {
        let base = baseline.step();
        let north_step = north.step();
        let south_step = south.step();
        assert_eq!(
            platoon_orders(&base),
            platoon_orders(&north_step),
            "assigned recon at north position, tick {}",
            baseline.tick
        );
        assert_eq!(
            platoon_orders(&base),
            platoon_orders(&south_step),
            "assigned recon at south position, tick {}",
            baseline.tick
        );
        let policy_trace = |step: &BotStep| {
            step.decision
                .events
                .iter()
                .filter(|event| event.event == "platoon_policy")
                .map(|event| serde_json::from_str::<serde_json::Value>(&event.detail).unwrap())
                .collect::<Vec<_>>()
        };
        let base_trace = policy_trace(&base);
        let north_trace = policy_trace(&north_step);
        let south_trace = policy_trace(&south_step);
        for (base, north, south) in base_trace
            .iter()
            .zip(&north_trace)
            .zip(&south_trace)
            .map(|((base, north), south)| (base, north, south))
        {
            let base_inputs = base["inputs"].as_array().unwrap();
            let north_inputs = north["inputs"].as_array().unwrap();
            let south_inputs = south["inputs"].as_array().unwrap();
            // The first 50 features describe the mission and the actual combat
            // cohort; the scout contributes only legal observer geometry.
            assert_eq!(&base_inputs[..50], &north_inputs[..50]);
            assert_eq!(&base_inputs[..50], &south_inputs[..50]);
            assert_eq!(base["action"], north["action"]);
            assert_eq!(base["action"], south["action"]);
        }
        if baseline.tick == 1 {
            let base_inputs = base_trace[0]["inputs"].as_array().unwrap();
            let south_inputs = south_trace[0]["inputs"].as_array().unwrap();
            assert_eq!(base_inputs[50], south_inputs[50]);
            assert_ne!(base_inputs[51], south_inputs[51]);
            assert!(south_inputs[52].as_f64().unwrap() > base_inputs[52].as_f64().unwrap());
        }
    }
}

#[test]
fn learned_v2_can_use_detached_scout_witness_when_model_weights_it() {
    let weighted = |scouting| {
        let mut config = learned_config(scouting);
        let model = config.platoon_model.as_mut().unwrap();
        let stride = model.input_names.len() + 1;
        model.parameters[stride + 52] = 100.0;
        config.raid_plan_mask = RaidPlanMask::All;
        config
    };
    let mut baseline = Rig::with_bot_config(weighted(ScoutingConfig::default()), false);
    let mut witnessed = Rig::with_bot_config(weighted(evasive(vec![recon(5, 0, None)])), true);
    witnessed.bodies.get_mut(&5).unwrap().pos = Point2::new(1350.0, 180.0);
    let base = baseline.step();
    let scout = witnessed.step();
    let action = |step: &BotStep| {
        let event = step
            .decision
            .events
            .iter()
            .find(|event| event.event == "platoon_policy")
            .unwrap();
        serde_json::from_str::<serde_json::Value>(&event.detail).unwrap()["action"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(
        action(&base),
        0,
        "without witness evidence, zero logits tie to direct"
    );
    assert_eq!(
        action(&scout),
        1,
        "the weighted own-witness input may select screen"
    );
}

#[test]
fn chaff_is_explicit_time_bounded_and_never_inferred_from_a_cheap_definition() {
    // Unit 5: chaff 0..300. Unit 6: the identical cheap definition, no job.
    // Unit 7: reconnaissance 0..300 then chaff 300..600.
    let jobs = vec![
        chaff(5, 0, Some(300)),
        recon(7, 0, Some(300)),
        chaff(7, 300, Some(600)),
    ];
    let mut rig = Rig::new(evasive(jobs), true);
    for (id, x) in [(6u64, 330.0), (7, 360.0)] {
        rig.bodies.insert(
            id,
            Body {
                def: "tick",
                pos: Point2::new(x, 1250.0),
                speed: 132.0,
                range: 140.0,
            },
        );
    }
    let mut labels: BTreeMap<u64, Vec<(u64, String)>> = BTreeMap::new();
    let mut scout_owned = BTreeMap::new();
    for _ in 0..700 {
        let step = rig.step();
        for e in step
            .decision
            .events
            .iter()
            .filter(|e| e.event == "scout_assignment")
        {
            let v: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
            assert_eq!(v["inferred_from_definition"], false);
            labels
                .entry(e.unit.unwrap().0)
                .or_default()
                .push((rig.tick - 1, v["job"].as_str().unwrap().to_string()));
        }
        for id in [5u64, 6, 7] {
            scout_owned.insert((rig.tick - 1, id), rig.owner(id) == Some(ControllerId(4)));
        }
    }
    let seq = |id: u64| {
        labels
            .get(&id)
            .map(|v| v.iter().map(|(_, l)| l.as_str()).collect::<Vec<_>>())
    };
    // Chaff is announced, then released when the assignment ends.
    assert_eq!(seq(5), Some(vec!["chaff", "none"]));
    // Unassigned cheap unit: nothing is ever logged or inferred about it.
    assert_eq!(seq(6), None);
    // Reconnaissance then chaff then released: three explicit transitions.
    assert_eq!(seq(7), Some(vec!["reconnaissance", "chaff", "none"]));
    // Ownership: chaff and unassigned units stay under their squads; the
    // reconnaissance exception ends the moment the job changes.
    for tick in 0..700u64 {
        assert!(
            !scout_owned[&(tick, 5)],
            "chaff unit was detached at {tick}"
        );
        assert!(
            !scout_owned[&(tick, 6)],
            "unassigned unit was detached at {tick}"
        );
        assert_eq!(
            scout_owned[&(tick, 7)],
            tick < 300,
            "recon exception at {tick}"
        );
    }
    let release = labels[&5].iter().find(|(_, l)| l == "none").unwrap().0;
    assert!(
        (300..=303).contains(&release),
        "chaff released at {release}"
    );
}

#[test]
fn an_evasive_policy_with_no_assignments_matches_the_current_controller_exactly() {
    let stream = |scouting| {
        let mut rig = Rig::new(scouting, true);
        let mut all = vec![];
        for _ in 0..600 {
            let step = rig.step();
            all.push(serde_json::to_string(&step.commands).unwrap());
            all.push(serde_json::to_string(&step.decision.events).unwrap());
        }
        all
    };
    assert_eq!(stream(ScoutingConfig::default()), stream(evasive(vec![])));
}

#[test]
fn reconnaissance_is_suspended_when_the_mission_withdraws_or_ends() {
    // Authority comes from the mission: a Withdraw order never keeps a scout detached.
    let mut cfg = config(evasive(vec![recon(5, 0, None)]));
    cfg.mission = MissionKind::Withdraw;
    cfg.target = None;
    let mut rig = Rig::new(evasive(vec![recon(5, 0, None)]), true);
    rig.bot = HierarchyBot::new(cfg).unwrap();
    let mut labels = vec![];
    for _ in 0..90 {
        let step = rig.step();
        for e in step
            .decision
            .events
            .iter()
            .filter(|e| e.event == "scout_assignment")
        {
            let v: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
            labels.push(v["job"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(
        labels.first().map(String::as_str),
        Some("reconnaissance_suspended")
    );
    assert_ne!(rig.owner(5), Some(ControllerId(4)));
}

#[test]
fn parent_issued_assignment_changes_take_effect_and_are_validated() {
    let mut rig = Rig::new(evasive(vec![]), true);
    for _ in 0..30 {
        rig.step();
    }
    assert_ne!(rig.owner(5), Some(ControllerId(4)));
    rig.bot.assign_scout_job(recon(5, 30, None)).unwrap();
    rig.step();
    assert_eq!(rig.owner(5), Some(ControllerId(4)));
    // Release returns the unit to squad control on the next decision.
    rig.bot
        .release_scout_job(UnitId(5), Tick(rig.tick + 1))
        .unwrap();
    rig.step();
    rig.step();
    assert_ne!(rig.owner(5), Some(ControllerId(4)));
    // Invalid jobs and an Off policy are rejected.
    assert!(rig.bot.assign_scout_job(recon(5, 100, Some(100))).is_err());
    let mut off = HierarchyBot::new(BotConfig::default()).unwrap();
    assert!(off.assign_scout_job(recon(5, 0, None)).is_err());
}
