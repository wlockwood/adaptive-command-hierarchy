//! ACH-1222: explicit own-unit destruction feedback for reserve delivery, through the real TeamRuntime::step.
//! Synthetic snapshots and feedback only: no World, no native process.
use ach_core::{own_lifecycle::MAX_EVENT_AGE_TICKS, team::*, terrain::*, *};
use std::sync::Arc;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn profile(name: &str, damage: f32, dps: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.,
        cost: ResourceAmount::new(100., 1200.),
        build_time: 1.,
        build_power: 0.,
        speed: 10.,
        range: if damage > 0. { 20. } else { 0. },
        damage,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius: 1.,
            ground_movement:true,acceleration:300.,braking:600.,turn_rate_degrees:10800.,
            turn_in_place:true,turn_in_place_angle_limit:90.,
            nominal_dps: dps,
            ..Default::default()
        },
    }
}

/// Two Raid platoons, reserve units 3.., all inside the authority disk, unarmed contacts (no threat disks).
fn fixture(policy: AllocationPolicy, reserve: &[u64]) -> (TeamConfig, ActorSnapshot) {
    let authority = region(50., 50., 70.);
    let mut config = TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: reserve.iter().map(|id| UnitId(*id)).collect(),
        reserve_region: region(15., 50., 10.),
        allocation: policy,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
    snapshot.known_static_blockers = Some(Arc::new(
        static_blockers::StaticBlockerInventory::known(snapshot.map_size, vec![]),
    ));
    snapshot
        .profiles
        .insert("combat".into(), profile("combat", 5., 5.));
    snapshot
        .profiles
        .insert("dummy".into(), profile("dummy", 0., 0.));
    for (id, assembly) in [(1, region(75., 50., 10.)), (2, region(25., 75., 10.))] {
        config.platoons.push(PlatoonSpec {
            id: PlatoonId(id),
            settings: BotConfig {
                mission: MissionKind::Raid,
                target: Some(UnitId(90 + id)),
                region: authority,
                rally: assembly.center,
                deadline: Tick(600),
                expires: Tick(630),
                budget: ResourceAmount::default(),
                ..Default::default()
            },
            members: vec![UnitId(id)],
            priority: id as u8,
            objective_region: assembly,
            assembly_region: assembly,
            desired_combat_value: if id == 1 { 300. } else { 180. },
        });
        snapshot.contacts.push(Contact {
            id: UnitId(90 + id),
            position: assembly.center,
            identity: Some("dummy".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
    }
    let mut positions = vec![(1, Point2::new(75., 50.)), (2, Point2::new(25., 75.))];
    for (index, id) in reserve.iter().enumerate() {
        positions.push((*id, Point2::new(15., 40. + 4. * index as f32)));
    }
    for (id, position) in positions {
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: "combat".into(),
            position,
            health: if id == 1 { 50. } else { 100. },
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 20.,
            speed: 10.,
        });
        snapshot
            .own_movement_classes
            .insert(UnitId(id), "bot".into());
    }
    for unit in &snapshot.units {
        snapshot.own_kinematics.insert(unit.id,OwnKinematics {heading:0.,realized_velocity:None});
        snapshot.own_ground_motion.insert(unit.id,OwnGroundMotion { route_destination:None,drive_speed:Some(DriveSpeedInterval {lower:0.,upper:0.}),braking_only:true});
    }
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 11,
            rows: 11,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 10.,
            step_z: 10.,
            values: vec![0.; 121],
        },
        passability: vec![MovementLayer {
            movement_class: "bot".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 10.,
            cell_size_z: 10.,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }));
    (config, snapshot)
}

fn accept(commands: &[CommandProposal]) -> AdapterFeedback {
    AdapterFeedback {
        commands: commands
            .iter()
            .map(|c| CommandResult {
                proposal: c.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    }
}
fn at(snapshot: &ActorSnapshot, tick: u64) -> ActorSnapshot {
    let mut s = snapshot.clone();
    s.tick = Tick(tick);
    s
}
fn unit_commands(commands: &[CommandProposal], unit: u64) -> Vec<&CommandProposal> {
    commands
        .iter()
        .filter(|c| c.command.unit() == UnitId(unit))
        .collect()
}
fn report(step: &TeamStep) -> &ReserveDeliveryReport {
    step.decision
        .reserve_delivery
        .as_ref()
        .expect("delivery report")
}
fn counts_partition(r: &ReserveDeliveryReport) {
    assert_eq!(
        r.transfers,
        r.counts.iter().sum::<u64>(),
        "transfers = open + joined + lost + failed + aborted"
    );
    assert_eq!(r.episodes.len() as u64, r.transfers);
    let value: f64 = r.admitted_values.iter().sum();
    let episodes: f64 = r.episodes.iter().map(|e| e.admitted_value).sum();
    assert!(
        (value - episodes).abs() < 1e-6,
        "admitted value bins reconcile with episodes"
    );
}


fn lost(unit: u64, side: u8, tick: u64) -> OwnLifecycleEvent {
    OwnLifecycleEvent {
        unit: UnitId(unit),
        side,
        tick: Tick(tick),
        kind: OwnLifecycleKind::Destroyed,
    }
}
/// Remove a unit and its movement class (a snapshot with a dangling class entry fails validation).
fn drop_unit(s: &mut ActorSnapshot, id: u64) {
    s.units.retain(|u| u.id != UnitId(id));
    s.own_kinematics.remove(&UnitId(id));
    s.own_ground_motion.remove(&UnitId(id));
    s.own_movement_classes.remove(&UnitId(id));
}
fn with_events(mut feedback: AdapterFeedback, events: Vec<OwnLifecycleEvent>) -> AdapterFeedback {
    feedback.own_lifecycle = events;
    feedback
}
/// Admit unit 3 at tick 0, then deliver a snapshot without unit 3 plus the given feedback.
fn vanished(
    events: Vec<OwnLifecycleEvent>,
    hostile: Vec<WitnessedDestruction>,
) -> (TeamRuntime, TeamStep, TeamStep) {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    assert_eq!(report(&first).counts[0], 1);
    let mut gone = at(&base, 1);
    drop_unit(&mut gone, 3);
    let mut feedback = with_events(accept(&first.commands), events);
    feedback.destructions = hostile;
    let second = team.step(&gone, &feedback).unwrap();
    (team, first, second)
}

#[test]
fn an_explicit_native_destruction_makes_a_missing_unit_a_loss_in_the_same_step() {
    let (_, _, second) = vanished(vec![lost(3, 0, 1)], vec![]);
    let r = report(&second);
    assert_eq!(r.counts, [0, 0, 1, 0, 0], "{r:?}");
    assert_eq!(r.episodes[0].reason.as_deref(), Some("lost_before_join"));
    assert!(
        unit_commands(&second.commands, 3).is_empty(),
        "no command for a destroyed unit"
    );
    counts_partition(r);
    assert!(
        second
            .decision
            .operations
            .iter()
            .any(|e| e.event == "own_lifecycle" && e.detail.contains("destroyed=1")),
        "the certification is recorded as a receipt"
    );
}

#[test]
fn absence_without_an_event_stays_unavailable_and_a_hostile_witness_cannot_certify_an_own_loss() {
    let (_, _, none) = vanished(vec![], vec![]);
    assert_eq!(report(&none).counts, [0, 0, 0, 1, 0]);
    assert_eq!(
        report(&none).episodes[0].reason.as_deref(),
        Some("own_observation_unavailable")
    );
    // A witnessed HOSTILE destruction of the very same id is the wrong channel: still unavailable.
    let hostile = WitnessedDestruction {
        victim: UnitId(3),
        tick: Tick(1),
        position: Point2::new(15., 40.),
        pre_step_position: None,
        role: UnitRole::Combat,
    };
    let (_, _, witnessed) = vanished(vec![], vec![hostile]);
    assert_eq!(report(&witnessed).counts, [0, 0, 0, 1, 0]);
}

#[test]
fn wrong_side_future_reclaimed_and_other_generation_events_do_not_certify() {
    let cases: Vec<(&str, Vec<OwnLifecycleEvent>)> = vec![
        ("wrong side", vec![lost(3, 1, 1)]),
        ("future tick", vec![lost(3, 0, 5)]),
        (
            "reclaimed is not a destruction",
            vec![OwnLifecycleEvent {
                kind: OwnLifecycleKind::Reclaimed,
                ..lost(3, 0, 1)
            }],
        ),
        (
            "another generation of the index",
            vec![lost(3 + (1 << 32), 0, 1)],
        ),
        ("another unit", vec![lost(4, 0, 1)]),
    ];
    for (name, events) in cases {
        let (_, _, second) = vanished(events, vec![]);
        let r = report(&second);
        assert_eq!(r.counts, [0, 0, 0, 1, 0], "{name}: {r:?}");
        assert_eq!(
            r.episodes[0].reason.as_deref(),
            Some("own_observation_unavailable"),
            "{name}"
        );
    }
}

#[test]
fn a_stale_event_is_refused_by_age() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    // The event is older than the bound against the snapshot that delivers it.
    let mut gone = at(&base, MAX_EVENT_AGE_TICKS + 10);
    drop_unit(&mut gone, 3);
    let step = team
        .step(
            &gone,
            &with_events(accept(&first.commands), vec![lost(3, 0, 1)]),
        )
        .unwrap();
    assert_eq!(report(&step).counts[2], 0, "{:?}", report(&step));
}

#[test]
fn a_live_unit_is_never_lost_by_an_event_including_a_live_inactive_product() {
    for active in [true, false] {
        let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
        let mut team = TeamRuntime::new(config).unwrap();
        let first = team
            .step(&at(&base, 0), &AdapterFeedback::default())
            .unwrap();
        let mut live = at(&base, 1);
        for unit in &mut live.units {
            if unit.id == UnitId(3) {
                unit.active = active;
            }
        }
        let step = team
            .step(
                &live,
                &with_events(accept(&first.commands), vec![lost(3, 0, 1)]),
            )
            .unwrap();
        let r = report(&step);
        assert_eq!(
            r.counts[2], 0,
            "active={active}: the snapshot lists the unit alive: {r:?}"
        );
        assert!(
            step.decision
                .operations
                .iter()
                .any(|e| e.event == "own_lifecycle" && e.detail.contains("refused=1")),
            "the contradiction is reported"
        );
    }
}

#[test]
fn duplicate_and_late_events_change_nothing_and_a_closed_outcome_is_retained() {
    let (mut team, _, second) = vanished(vec![lost(3, 0, 1)], vec![]);
    assert_eq!(report(&second).counts, [0, 0, 1, 0, 0]);
    let (_, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut gone = at(&base, 2);
    drop_unit(&mut gone, 3);
    let third = team
        .step(
            &gone,
            &with_events(AdapterFeedback::default(), vec![lost(3, 0, 1)]),
        )
        .unwrap();
    let r = report(&third);
    assert_eq!((r.transfers, r.counts), (1, [0, 0, 1, 0, 0]), "{r:?}");
    // A conflicting later tick for the same id is refused and the first fact is kept.
    let mut again = at(&base, 3);
    drop_unit(&mut again, 3);
    let fourth = team
        .step(
            &again,
            &with_events(AdapterFeedback::default(), vec![lost(3, 0, 2)]),
        )
        .unwrap();
    assert_eq!(report(&fourth).counts, [0, 0, 1, 0, 0]);
    counts_partition(report(&fourth));
}

#[test]
fn an_already_closed_unavailable_outcome_is_not_relabeled_by_a_later_event() {
    let (mut team, _, second) = vanished(vec![], vec![]);
    assert_eq!(report(&second).counts, [0, 0, 0, 1, 0]);
    let (_, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut gone = at(&base, 2);
    drop_unit(&mut gone, 3);
    let third = team
        .step(
            &gone,
            &with_events(AdapterFeedback::default(), vec![lost(3, 0, 1)]),
        )
        .unwrap();
    assert_eq!(
        report(&third).counts,
        [0, 0, 0, 1, 0],
        "the earlier truth stays"
    );
}

#[test]
fn loss_and_a_passed_deadline_in_the_same_step_close_as_lost_before_join() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let mut gone = at(&base, 700); // past the mission deadline (600)
    drop_unit(&mut gone, 3);
    let step = team
        .step(
            &gone,
            &with_events(accept(&first.commands), vec![lost(3, 0, 700)]),
        )
        .unwrap();
    let r = report(&step);
    assert_eq!(
        r.counts,
        [0, 0, 1, 0, 0],
        "terminal precedence: death first: {r:?}"
    );
    counts_partition(r);
}

#[test]
fn the_new_field_is_omitted_from_the_wire_when_empty_and_old_json_still_loads() {
    let empty = serde_json::to_value(AdapterFeedback::default()).unwrap();
    assert!(empty.get("own_lifecycle").is_none(), "{empty}");
    let old: AdapterFeedback = serde_json::from_str(r#"{"commands":[],"production":[]}"#).unwrap();
    assert!(old.own_lifecycle.is_empty());
    let carried = with_events(AdapterFeedback::default(), vec![lost(3, 0, 1)]);
    let round: AdapterFeedback =
        serde_json::from_value(serde_json::to_value(&carried).unwrap()).unwrap();
    assert_eq!(round, carried);
    // Unknown keys inside an event are refused.
    let bad = serde_json::json!({"commands":[],"production":[],
        "own_lifecycle":[{"unit":3,"side":0,"tick":1,"kind":"destroyed","cause":"combat"}]});
    assert!(serde_json::from_value::<AdapterFeedback>(bad).is_err());
}

#[test]
fn other_allocation_modes_ignore_the_field_without_a_delivery_report() {
    for policy in [
        AllocationPolicy::Fixed,
        AllocationPolicy::ReserveByShortfall,
    ] {
        let (config, base) = fixture(policy, &[3]);
        let mut team = TeamRuntime::new(config).unwrap();
        let first = team
            .step(&at(&base, 0), &AdapterFeedback::default())
            .unwrap();
        let second = team
            .step(
                &at(&base, 1),
                &with_events(accept(&first.commands), vec![lost(3, 0, 1)]),
            )
            .unwrap();
        assert!(second.decision.reserve_delivery.is_none());
        assert!(
            second
                .decision
                .operations
                .iter()
                .all(|e| e.event != "own_lifecycle")
        );
    }
}

// ----- the pure ledger -----

fn snapshot(side: u8, tick: u64, alive: &[u64]) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(side, Tick(tick), Point2::new(100., 100.));
    for id in alive {
        s.units.push(OwnUnit {
            id: UnitId(*id),
            definition: "combat".into(),
            position: Point2::new(10., 10.),
            health: 10.,
            max_health: 10.,
            active: true,
            role: UnitRole::Combat,
            range: 1.,
            speed: 1.,
        });
    }
    s
}

#[test]
fn the_ledger_validates_side_time_liveness_and_replay_and_never_rewrites() {
    use ach_core::own_lifecycle::*;
    let mut ledger = OwnLossLedger::default();
    let s = snapshot(0, 5000, &[7]);
    let summary = ledger.ingest(
        &s,
        &[
            lost(1, 0, 4999),                          // accepted
            lost(1, 0, 4999),                          // duplicate
            lost(1, 0, 4998),                          // conflicting tick: first fact kept
            lost(2, 1, 4999),                          // wrong side
            lost(3, 0, 5001),                          // future
            lost(4, 0, 5000 - MAX_EVENT_AGE_TICKS - 1), // stale
            lost(7, 0, 5000),                          // listed alive
        ],
    );
    assert_eq!(
        (summary.destroyed, summary.duplicate, summary.refused),
        (1, 1, 5)
    );
    assert_eq!(ledger.destroyed_at(UnitId(1)), Some(Tick(4999)));
    assert!(!ledger.is_destroyed(UnitId(2)) && !ledger.is_destroyed(UnitId(7)));
    let refusals = ledger.refusals();
    for refusal in [
        OwnLifecycleRefusal::Conflict,
        OwnLifecycleRefusal::WrongSide,
        OwnLifecycleRefusal::Future,
        OwnLifecycleRefusal::Stale,
        OwnLifecycleRefusal::LiveUnit,
    ] {
        assert_eq!(refusals.get(&refusal), Some(&1), "{refusal:?}");
    }
    // Reclaim and destroy are different facts for one id; the first wins.
    let reclaimed = OwnLifecycleEvent {
        kind: OwnLifecycleKind::Reclaimed,
        ..lost(5, 0, 4999)
    };
    ledger.ingest(&s, &[reclaimed, lost(5, 0, 4999)]);
    assert!(ledger.is_reclaimed(UnitId(5)) && !ledger.is_destroyed(UnitId(5)));
}

#[test]
fn the_ledger_is_bounded_and_full_means_unavailable_not_evicted() {
    use ach_core::own_lifecycle::*;
    let mut ledger = OwnLossLedger::default();
    let s = snapshot(0, 100, &[]);
    let events: Vec<_> = (1..=MAX_OWN_LIFECYCLE_FACTS as u64 + 5)
        .map(|unit| lost(unit, 0, 99))
        .collect();
    let summary = ledger.ingest(&s, &events);
    assert_eq!(summary.destroyed as usize, MAX_OWN_LIFECYCLE_FACTS);
    assert_eq!(summary.refused, 5);
    assert!(
        ledger.is_destroyed(UnitId(1)),
        "the oldest fact is never evicted"
    );
    assert!(!ledger.is_destroyed(UnitId(MAX_OWN_LIFECYCLE_FACTS as u64 + 1)));
    assert_eq!(ledger.refusals().get(&OwnLifecycleRefusal::Full), Some(&5));
}
