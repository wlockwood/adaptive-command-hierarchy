//! ACH-809 prototype: observation-legal approach pacing.
use ach_core::brains::sync_approach::ApproachPacer;
use ach_core::*;
use std::collections::BTreeMap;

const MAP: Point2 = Point2::new(4096.0, 2048.0);
const TARGET: u64 = 900;
const GOAL: Point2 = Point2::new(2400.0, 768.0);

fn raid(deadline: u64) -> MissionOrder {
    let mut o = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(deadline),
        Region {
            center: Point2::new(2000.0, 768.0),
            radius: 2000.0,
        },
    );
    o.target = Some(UnitId(TARGET));
    o.success = SuccessCondition::Destroy {
        target: UnitId(TARGET),
    };
    o.deviations.push(PermittedDeviation::Reposition);
    assert_eq!(o.validate(Tick(10)), Ok(()));
    o
}

fn unit(id: u64, x: f32, speed: f32, range: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: "fixture".into(),
        position: Point2::new(x, 768.0 + id as f32),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range,
        speed,
    }
}

fn snapshot(tick: u64, units: Vec<OwnUnit>) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), MAP);
    s.units = units;
    s
}

fn goals(s: &ActorSnapshot) -> BTreeMap<UnitId, Point2> {
    s.units.iter().map(|u| (u.id, GOAL)).collect()
}

fn commands(order: &MissionOrder, s: &ActorSnapshot) -> Vec<CommandProposal> {
    s.units
        .iter()
        .enumerate()
        .map(|(i, u)| CommandProposal {
            id: ProposalId(i as u64 + 1),
            owner: ControllerId(11),
            epoch: 1,
            mission: Some(order.key()),
            valid_until: Tick(s.tick.0 + 60),
            command: CoreCommand::CombatIntent {
                unit: u.id,
                destination: Some(GOAL),
                target: None,
                pursuit: false,
            },
        })
        .collect()
}

fn dest(commands: &[CommandProposal], id: u64) -> Point2 {
    commands
        .iter()
        .find_map(|c| match c.command {
            CoreCommand::CombatIntent {
                unit,
                destination: Some(d),
                ..
            } if unit == UnitId(id) => Some(d),
            _ => None,
        })
        .unwrap()
}

/// 1: fast (speed 100) at x=300, 2: slow (speed 25) at x=300, both 2100 from GOAL.
fn pair() -> Vec<OwnUnit> {
    vec![unit(1, 300.0, 100.0, 180.0), unit(2, 300.0, 25.0, 300.0)]
}

#[test]
fn fast_member_waits_in_place_and_the_slowest_is_never_held() {
    let order = raid(6000);
    let s = snapshot(30, pair());
    let mut pacer = ApproachPacer::default();
    let (out, note) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert!(note.is_some());
    assert_eq!(
        dest(&out, 1),
        s.own(UnitId(1)).unwrap().position,
        "fast unit holds its own position"
    );
    assert_eq!(
        dest(&out, 2),
        GOAL,
        "slowest keeps its formation destination"
    );
    // Only destinations of held units change.
    for (a, b) in commands(&order, &s).iter().zip(&out) {
        assert_eq!(
            (a.id, a.owner, a.epoch, a.mission, a.valid_until),
            (b.id, b.owner, b.epoch, b.mission, b.valid_until)
        );
    }
}

#[test]
fn held_member_is_released_when_the_slowest_is_about_as_close_and_stays_released() {
    let order = raid(9000);
    let mut pacer = ApproachPacer::default();
    let s = snapshot(30, pair());
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_ne!(dest(&out, 1), GOAL);
    // The slow unit closes to within 1.5 s * 100 of the fast unit's own ETA.
    let mut units = pair();
    units[1].position = Point2::new(GOAL.x - 2100.0 / 25.0 * 0.0 - 2100.0 * 0.04, 768.0 + 2.0); // ETA ~ 84 s * 0.04 ... 3.4 s
    units[1].position = Point2::new(GOAL.x - 100.0, 770.0); // 4 s from goal; fast unit needs 21 s
    let s2 = snapshot(900, units);
    let (out, _) = pacer.pace(&order, &s2, &goals(&s2), commands(&order, &s2), true);
    assert_eq!(dest(&out, 1), GOAL, "released once not ahead of schedule");
    // Even if the slow unit later falls behind again, a released unit is never re-held.
    let mut units = pair();
    units[0].position = Point2::new(1500.0, 769.0);
    let s3 = snapshot(930, units);
    let (out, _) = pacer.pace(&order, &s3, &goals(&s3), commands(&order, &s3), true);
    assert_eq!(dest(&out, 1), GOAL);
}

#[test]
fn units_that_can_already_fire_or_are_inside_an_enemy_envelope_are_never_held() {
    let order = raid(9000);
    // An armed enemy contact 150 away from the fast unit (its range 180 covers it).
    let mut s = snapshot(30, pair());
    s.profiles.insert(
        "gun".into(),
        UnitProfile {
            name: "gun".into(),
            health: 100.0,
            cost: ResourceAmount::new(1.0, 1.0),
            build_time: 1.0,
            build_power: 0.0,
            speed: 50.0,
            range: 500.0,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    let at = s.own(UnitId(1)).unwrap().position;
    s.contacts.push(Contact {
        id: UnitId(500),
        position: Point2::new(at.x + 150.0, at.z),
        identity: Some("gun".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 8.0,
    });
    let mut pacer = ApproachPacer::default();
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(dest(&out, 1), GOAL, "can fire: continue");
    // Out of its own range but inside the enemy's weapon range: not a safe place to wait.
    s.contacts[0].position = Point2::new(at.x + 450.0, at.z);
    let mut pacer = ApproachPacer::default();
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(
        dest(&out, 1),
        GOAL,
        "exposed to a longer-range enemy: do not idle"
    );
}

#[test]
fn a_detached_unit_neither_stalls_the_cohort_nor_is_held() {
    let order = raid(9000);
    let mut units = vec![
        unit(1, 900.0, 100.0, 180.0),
        unit(2, 900.0, 50.0, 300.0),
        unit(3, 1000.0, 50.0, 300.0),
    ];
    units.push(unit(4, 100.0, 5.0, 100.0)); // very slow, 1,000+ from the median
    let s = snapshot(30, units);
    let mut pacer = ApproachPacer::default();
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(dest(&out, 4), GOAL, "detached unit keeps its own orders");
    assert_eq!(
        dest(&out, 2),
        GOAL,
        "cohort schedule ignores the detached unit"
    );
}

#[test]
fn a_stalled_slowest_member_is_dropped_from_the_schedule() {
    let order = raid(20_000);
    let mut pacer = ApproachPacer::default();
    let frozen = |tick: u64| {
        // fast 1 (held), slow 2 frozen in place (blocked), mid 3 advancing normally.
        let mut units = vec![
            unit(1, 300.0, 100.0, 180.0),
            unit(2, 300.0, 25.0, 300.0),
            unit(3, 300.0 + (tick as f32 - 30.0) * 50.0 / 30.0, 50.0, 300.0),
        ];
        units[1].position = Point2::new(300.0, 770.0);
        snapshot(tick, units)
    };
    let mut released = false;
    for tick in (30..900).step_by(15) {
        let s = frozen(tick);
        let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
        if dest(&out, 1) == GOAL {
            released = tick >= 30 + 6 * 30;
            break;
        }
    }
    assert!(
        released,
        "fast unit eventually proceeds once the frozen unit is judged stalled"
    );
}

#[test]
fn deadline_reserve_other_orders_and_unsafe_hold_points_leave_commands_untouched() {
    let s = snapshot(30, pair());
    let cmds = |o: &MissionOrder| commands(o, &s);
    // Too close to the deadline for the slowest to arrive and still fight.
    let order = raid(30 + 84 * 30 + 10 * 30);
    let (out, _) = ApproachPacer::default().pace(&order, &s, &goals(&s), cmds(&order), true);
    assert_eq!(out, cmds(&order));
    // Not a named-target raid.
    let mut hold = raid(9000);
    hold.kind = MissionKind::Hold;
    hold.success = SuccessCondition::OccupyUntil {
        region: hold.region,
        tick: Tick(9000),
    };
    hold.target = None;
    let (out, note) = ApproachPacer::default().pace(&hold, &s, &goals(&s), cmds(&hold), true);
    assert_eq!(out, cmds(&hold));
    assert!(note.is_none());
    // Hold point outside the mission region guard: the unit is released, never idled.
    let mut outside = raid(9000);
    outside.region = Region {
        center: Point2::new(3000.0, 768.0),
        radius: 800.0,
    };
    let mut units = pair();
    units[0].position = Point2::new(300.0, 768.0);
    units[1].position = Point2::new(300.0, 768.0);
    let s = snapshot(30, units);
    let (out, _) =
        ApproachPacer::default().pace(&outside, &s, &goals(&s), commands(&outside, &s), true);
    assert_eq!(out, commands(&outside, &s));
}

#[test]
fn pacing_is_deterministic_and_resets_on_a_new_mission_key() {
    let order = raid(9000);
    let s = snapshot(30, pair());
    let a = ApproachPacer::default().pace(&order, &s, &goals(&s), commands(&order, &s), true);
    let b = ApproachPacer::default().pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(a, b);
    let mut pacer = ApproachPacer::default();
    pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    let mut revised = order.clone();
    revised.revision += 1;
    let (out, _) = pacer.pace(&revised, &s, &goals(&s), commands(&revised, &s), true);
    assert_ne!(
        dest(&out, 1),
        GOAL,
        "a new revision starts a fresh schedule"
    );
}

fn gun_profile() -> UnitProfile {
    UnitProfile {
        name: "gun".into(),
        health: 100.0,
        cost: ResourceAmount::new(1.0, 1.0),
        build_time: 1.0,
        build_power: 0.0,
        speed: 50.0,
        range: 500.0,
        damage: 10.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: Default::default(),
    }
}

fn contact_at(x: f32, z: f32, identity: Option<&str>, error: f32) -> Contact {
    Contact {
        id: UnitId(500),
        position: Point2::new(x, z),
        identity: identity.map(str::to_string),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: error,
    }
}

#[test]
fn only_precise_identified_contacts_make_a_waiting_place_unsafe() {
    let order = raid(9000);
    // Fast unit 1 at x=300 (own range 180); the contact is 400 away: outside its own range but
    // inside the enemy's 500 range + margin.
    let held = |identity: Option<&str>, error: f32| {
        let mut s = snapshot(30, pair());
        s.profiles.insert("gun".into(), gun_profile());
        let at = s.own(UnitId(1)).unwrap().position;
        s.contacts
            .push(contact_at(at.x + 400.0, at.z, identity, error));
        let (out, _) =
            ApproachPacer::default().pace(&order, &s, &goals(&s), commands(&order, &s), true);
        dest(&out, 1) != GOAL
    };
    assert!(
        !held(Some("gun"), 8.0),
        "precise identified armed enemy: unsafe to wait"
    );
    assert!(
        held(Some("gun"), 120.0),
        "a blurry contact is never used to estimate enemy range"
    );
    assert!(
        held(None, 8.0),
        "an unidentified contact is never given a guessed range"
    );
}

#[test]
fn a_held_unit_that_leaves_the_cohort_resumes_immediately() {
    let order = raid(20_000);
    let mut pacer = ApproachPacer::default();
    let units = || {
        vec![
            unit(1, 900.0, 100.0, 180.0),
            unit(2, 900.0, 25.0, 300.0),
            unit(3, 1000.0, 50.0, 300.0),
        ]
    };
    let s = snapshot(30, units());
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_ne!(dest(&out, 1), GOAL);
    assert!(pacer.held_units().contains(&UnitId(1)));
    // Unit 1 drifts more than the 1,000 cohort radius from the median: it is no longer in the cohort.
    let mut moved = units();
    moved[0].position = Point2::new(900.0 + 1800.0, 769.0);
    let s = snapshot(45, moved);
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(dest(&out, 1), GOAL);
    assert!(!pacer.held_units().contains(&UnitId(1)));
    let returned = snapshot(60, units());
    let (out, _) = pacer.pace(
        &order,
        &returned,
        &goals(&returned),
        commands(&order, &returned),
        true,
    );
    assert_eq!(
        dest(&out, 1),
        GOAL,
        "a released member must not be held again when it rejoins"
    );
}

#[test]
fn disabling_pacing_releases_existing_holds_and_clears_old_schedule() {
    let order = raid(9000);
    let s = snapshot(30, pair());
    let mut pacer = ApproachPacer::default();
    pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(pacer.held_units(), vec![UnitId(1)]);
    let (out, note) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), false);
    assert_eq!(out, commands(&order, &s));
    assert!(note.is_none() && pacer.held_units().is_empty());
}

#[test]
fn a_temporarily_missing_peer_cannot_restart_a_released_members_hold() {
    let order = raid(9000);
    let s = snapshot(30, pair());
    let mut pacer = ApproachPacer::default();
    pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    let only_fast = BTreeMap::from([(UnitId(1), GOAL)]);
    let (out, _) = pacer.pace(&order, &s, &only_fast, commands(&order, &s), true);
    assert_eq!(dest(&out, 1), GOAL, "a sole mover resumes immediately");
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(
        dest(&out, 1),
        GOAL,
        "a returning peer cannot restart a released hold"
    );
}

#[test]
fn every_hold_is_finite_without_relying_on_the_deadline_or_stall_detection() {
    let order = raid(1_000_000);
    let mut pacer = ApproachPacer::default();
    // The slow unit keeps improving its ETA (so it is never judged stalled) but stays far behind.
    let mut released_at = None;
    for step in 0..400u64 {
        let tick = 30 + step * 15;
        let mut units = pair();
        units[1].position = Point2::new(300.0 + step as f32 * 3.0, 770.0); // 6 u/s * 0.5 s: ETA falls slowly
        let s = snapshot(tick, units);
        let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
        if dest(&out, 1) == GOAL {
            released_at = Some(tick);
            break;
        }
    }
    let at = released_at.expect("hold must end by itself");
    assert!(
        (30 + 45 * 30..=30 + 47 * 30).contains(&at),
        "released at tick {at}, expected ~45 s after the first hold"
    );
}

#[test]
fn hold_points_obey_the_executor_map_inset_and_unsafe_positions_pass_through() {
    let mut order = raid(9000);
    order.region = Region {
        center: Point2::new(2000.0, 768.0),
        radius: 2600.0,
    }; // contains x = 10
    let mut units = pair();
    units[0].position = Point2::new(10.0, 768.0); // inside region and map, but inside the 32-unit inset
    let s = snapshot(30, units);
    let (out, _) =
        ApproachPacer::default().pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(
        out,
        commands(&order, &s),
        "no legal hold point: original proposals"
    );
}

#[test]
fn clear_drops_holds_and_latches_and_ineligible_orders_do_not_pace() {
    let order = raid(9000);
    let s = snapshot(30, pair());
    let mut pacer = ApproachPacer::default();
    pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_eq!(pacer.held_units(), vec![UnitId(1)]);
    pacer.clear();
    assert!(pacer.held_units().is_empty());
    let (out, _) = pacer.pace(&order, &s, &goals(&s), commands(&order, &s), true);
    assert_ne!(
        dest(&out, 1),
        GOAL,
        "state was cleared, so the schedule starts afresh"
    );
    // Retreat/disabled: an order without Reposition, or one at/after its deadline or expiry, is untouched.
    let mut no_reposition = raid(9000);
    no_reposition.deviations.clear();
    let (out, note) = pacer.pace(
        &no_reposition,
        &s,
        &goals(&s),
        commands(&no_reposition, &s),
        true,
    );
    assert_eq!(out, commands(&no_reposition, &s));
    assert!(note.is_none() && pacer.held_units().is_empty());
    let late = raid(60);
    let s_late = snapshot(60, pair());
    let (out, _) = ApproachPacer::default().pace(
        &late,
        &s_late,
        &goals(&s_late),
        commands(&late, &s_late),
        true,
    );
    assert_eq!(out, commands(&late, &s_late));
}
