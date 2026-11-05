use ach_core::{brains::active_defense::*, *};

fn setup() -> (
    MissionOrder,
    ActorSnapshot,
    Vec<UnitId>,
    Vec<CommandProposal>,
) {
    let center = Point2::new(800.0, 800.0);
    let mut order = MissionOrder::new(
        MissionId(39),
        1,
        MissionKind::Defend,
        Tick(0),
        Tick(1000),
        Region {
            center,
            radius: 600.0,
        },
    );
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::ProtectUntil {
        target: UnitId(99),
        tick: Tick(1000),
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(1600.0, 1600.0));
    for (id, range, speed, hp, role) in [
        (99, 0.0, 0.0, 3000.0, UnitRole::Factory),
        (1, 710.0, 35.0, 620.0, UnitRole::Combat),
        (2, 475.0, 45.0, 700.0, UnitRole::Combat),
        (3, 260.0, 40.0, 1800.0, UnitRole::Combat),
        (4, 180.0, 85.0, 600.0, UnitRole::Combat),
    ] {
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: format!("unit-{id}"),
            position: center,
            health: hp,
            max_health: hp,
            active: true,
            role,
            range,
            speed,
        });
    }
    let roster = vec![UnitId(1), UnitId(2), UnitId(3), UnitId(4)];
    let commands = roster
        .iter()
        .map(|id| CommandProposal {
            id: ProposalId(id.0),
            owner: ControllerId(11),
            epoch: 7,
            mission: Some(order.key()),
            valid_until: Tick(999),
            command: CoreCommand::CombatIntent {
                unit: *id,
                destination: Some(center),
                target: None,
                pursuit: false,
            },
        })
        .collect();
    (order, snapshot, roster, commands)
}
fn run(
    nav: &mut ActiveDefense,
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    roster: &[UnitId],
    commands: Vec<CommandProposal>,
) -> Vec<CommandProposal> {
    nav.redirect(
        order,
        snapshot,
        roster,
        &[],
        ActiveDefenseMode::Patrol,
        commands,
    )
}
fn destination(command: &CommandProposal) -> Option<Point2> {
    match command.command {
        CoreCommand::CombatIntent { destination, .. } => destination,
        _ => None,
    }
}
#[test]
fn default_off_is_exact_identity_and_can_be_omitted() {
    let (order, snapshot, roster, commands) = setup();
    let output = ActiveDefense::default().redirect(
        &order,
        &snapshot,
        &roster,
        &[],
        ActiveDefenseMode::default(),
        commands.clone(),
    );
    assert_eq!(output, commands);
    assert!(ActiveDefenseMode::default().is_off());
    assert_eq!(
        serde_json::to_string(&ActiveDefenseMode::Patrol).unwrap(),
        "\"patrol\""
    );
}
#[test]
fn declared_capabilities_create_jobs_and_keep_proposal_authority() {
    let (order, snapshot, roster, commands) = setup();
    let mut nav = ActiveDefense::default();
    let output = run(&mut nav, &order, &snapshot, &roster, commands.clone());
    assert_eq!(nav.job(UnitId(1)), Some(DefenseJob::Support));
    assert_eq!(nav.job(UnitId(2)), Some(DefenseJob::Support));
    assert_eq!(nav.job(UnitId(3)), Some(DefenseJob::Cover));
    assert_eq!(nav.job(UnitId(4)), Some(DefenseJob::Patrol));
    for (old, new) in commands.iter().zip(&output) {
        let mut restored = new.clone();
        restored.command = old.command.clone();
        assert_eq!(*old, restored);
        assert!(matches!(
            new.command,
            CoreCommand::CombatIntent {
                target: None,
                pursuit: false,
                ..
            }
        ));
        assert!(
            destination(new)
                .unwrap()
                .distance(snapshot.units[0].position)
                <= 256.01
        );
    }
    assert!(
        nav.last_station(UnitId(1))
            .unwrap()
            .distance(nav.last_station(UnitId(2)).unwrap())
            >= 70.0
    );
}
#[test]
fn squad_batches_share_one_plan_per_tick() {
    let (order, snapshot, roster, commands) = setup();
    let all = run(
        &mut ActiveDefense::default(),
        &order,
        &snapshot,
        &roster,
        commands.clone(),
    );
    let mut nav = ActiveDefense::default();
    let mut split = run(&mut nav, &order, &snapshot, &roster, commands[..2].to_vec());
    split.extend(run(
        &mut nav,
        &order,
        &snapshot,
        &roster,
        commands[2..].to_vec(),
    ));
    assert_eq!(all, split);
}
#[test]
fn unknown_radar_orients_but_does_not_invent_enemy_facts_or_pursuit() {
    let (order, mut snapshot, roster, commands) = setup();
    snapshot.contacts.push(Contact {
        id: UnitId(500),
        position: Point2::new(200.0, 800.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 24.0,
    });
    let mut nav = ActiveDefense::default();
    let output = run(&mut nav, &order, &snapshot, &roster, commands);
    assert!(nav.last_station(UnitId(1)).unwrap().x < 800.0);
    assert!(output.iter().all(|p| matches!(
        p.command,
        CoreCommand::CombatIntent {
            target: None,
            pursuit: false,
            ..
        }
    )));
    assert!(snapshot.contacts[0].identity.is_none());
    assert!(snapshot.profiles.is_empty());
}
#[test]
fn distant_decoy_and_stale_memory_do_not_redirect_defense() {
    let (order, mut snapshot, roster, commands) = setup();
    snapshot.map_size = Point2::new(5000.0, 5000.0);
    let mut baseline = ActiveDefense::default();
    let expected = run(&mut baseline, &order, &snapshot, &roster, commands.clone());
    for (visibility, position) in [
        (Visibility::Radar, Point2::new(4000.0, 800.0)),
        (Visibility::Remembered, Point2::new(200.0, 800.0)),
    ] {
        snapshot.contacts = vec![Contact {
            id: UnitId(500),
            position,
            identity: None,
            health_fraction: None,
            visibility,
            age_seconds: 0.0,
            position_error: 0.0,
        }];
        assert_eq!(
            expected,
            run(
                &mut ActiveDefense::default(),
                &order,
                &snapshot,
                &roster,
                commands.clone()
            )
        );
    }
}
#[test]
fn settled_support_stops_and_contact_loss_keeps_station() {
    let (order, mut snapshot, roster, commands) = setup();
    let mut nav = ActiveDefense::default();
    run(&mut nav, &order, &snapshot, &roster, commands.clone());
    let station = nav.last_station(UnitId(1)).unwrap();
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position = station;
    snapshot.tick = Tick(200);
    let output = run(&mut nav, &order, &snapshot, &roster, commands);
    assert_eq!(destination(&output[0]), None);
    assert_eq!(nav.last_station(UnitId(1)), Some(station));
}
#[test]
fn casualties_do_not_renumber_surviving_jobs() {
    let (order, mut snapshot, roster, commands) = setup();
    let mut nav = ActiveDefense::default();
    run(&mut nav, &order, &snapshot, &roster, commands.clone());
    let station = nav.last_station(UnitId(2));
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .active = false;
    snapshot.tick = Tick(2);
    run(&mut nav, &order, &snapshot, &roster, commands);
    assert_eq!(nav.last_station(UnitId(2)), station);
}
#[test]
fn expired_or_foreign_authority_and_fire_preferences_are_untouched() {
    let (order, snapshot, roster, mut commands) = setup();
    commands[0].valid_until = snapshot.tick;
    commands[1].mission = None;
    commands[2].command = CoreCommand::SetFireTarget {
        unit: UnitId(3),
        target: None,
    };
    commands[3].command = CoreCommand::QueueProduction {
        factory: UnitId(4),
        definition: "x".into(),
        job: JobId(1),
    };
    assert_eq!(
        commands,
        run(
            &mut ActiveDefense::default(),
            &order,
            &snapshot,
            &roster,
            commands.clone()
        )
    );
}
#[test]
fn missing_asset_expiry_deadline_and_reposition_authority_fail_closed() {
    let (order, snapshot, roster, commands) = setup();
    let mut cases = vec![];
    let mut expired = snapshot.clone();
    expired.tick = Tick(1000);
    cases.push((order.clone(), expired));
    let mut lost = snapshot.clone();
    lost.units[0].active = false;
    cases.push((order.clone(), lost));
    let mut forbidden = order.clone();
    forbidden.deviations.clear();
    cases.push((forbidden, snapshot));
    for (order, snapshot) in cases {
        assert_eq!(
            commands,
            run(
                &mut ActiveDefense::default(),
                &order,
                &snapshot,
                &roster,
                commands.clone()
            )
        );
    }
}

#[test]
fn multiple_avenues_split_support_and_source_loss_retains_last_legal_axis() {
    let (order, mut snapshot, roster, commands) = setup();
    for (id, x) in [(500, 200.0), (501, 1400.0)] {
        snapshot.contacts.push(Contact {
            id: UnitId(id),
            position: Point2::new(x, 800.0),
            identity: None,
            health_fraction: None,
            visibility: Visibility::Radar,
            age_seconds: 0.0,
            position_error: 24.0,
        });
    }
    let mut nav = ActiveDefense::default();
    run(&mut nav, &order, &snapshot, &roster, commands.clone());
    let first = nav.last_station(UnitId(1)).unwrap();
    let second = nav.last_station(UnitId(2)).unwrap();
    assert!(first.x < 800.0 && second.x > 800.0);
    snapshot.contacts.clear();
    snapshot.tick = Tick(200);
    run(&mut nav, &order, &snapshot, &roster, commands);
    assert_eq!(nav.last_station(UnitId(1)), Some(first));
    assert_eq!(nav.last_station(UnitId(2)), Some(second));
}
#[test]
fn missing_capabilities_and_unassigned_units_keep_existing_commands() {
    let (order, mut snapshot, mut roster, commands) = setup();
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .range = 0.0;
    roster.retain(|id| *id != UnitId(2));
    let output = run(
        &mut ActiveDefense::default(),
        &order,
        &snapshot,
        &roster,
        commands.clone(),
    );
    assert_eq!(output[0], commands[0]);
    assert_eq!(output[1], commands[1]);
}
#[test]
fn patrol_moves_only_after_arrival_and_batches_do_not_double_advance() {
    let (order, mut snapshot, roster, commands) = setup();
    let mut nav = ActiveDefense::default();
    let first = run(&mut nav, &order, &snapshot, &roster, commands.clone());
    snapshot.tick = Tick(2);
    assert_eq!(
        first,
        run(&mut nav, &order, &snapshot, &roster, commands.clone())
    );
    let station = nav.last_station(UnitId(4)).unwrap();
    snapshot
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(4))
        .unwrap()
        .position = station;
    snapshot.tick = Tick(3);
    let arrived = run(&mut nav, &order, &snapshot, &roster, commands.clone());
    assert_eq!(
        arrived,
        run(&mut nav, &order, &snapshot, &roster, commands.clone())
    );
    snapshot.tick = Tick(4);
    let next = run(&mut nav, &order, &snapshot, &roster, commands);
    assert_ne!(destination(&next[3]), destination(&arrived[3]));
}

#[test]
fn tight_leash_reserves_actual_rear_waypoints_and_reaches_clipped_alignment() {
    let (mut order, mut snapshot, roster, commands) = setup();
    order.region.radius = 80.0;
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    assert!(
        order.validate(snapshot.tick).is_ok(),
        "fixture must authorize the tight region"
    );
    assert!(snapshot.validate().is_ok());
    for unit in snapshot
        .units
        .iter_mut()
        .filter(|u| u.role == UnitRole::Combat)
    {
        unit.range = 710.0;
        unit.speed = 35.0;
    }
    let center = snapshot.units[0].position;
    let mut nav = ActiveDefense::default();
    let first = run(&mut nav, &order, &snapshot, &roster, commands.clone());
    let issued: Vec<_> = first.iter().filter_map(destination).collect();
    assert!(
        issued.len() >= 3,
        "tight geometry must exercise multiple support waypoints"
    );
    for (index, point) in issued.iter().enumerate() {
        assert!(center.distance(*point) <= 80.01);
        for other in &issued[index + 1..] {
            assert!(
                point.distance(*other) >= 69.99,
                "issued rear waypoints must keep spacing"
            );
        }
    }
    let mut clipped = vec![];
    for command in &first {
        let Some(waypoint) = destination(command) else {
            continue;
        };
        let id = command.command.unit();
        let station = nav.last_station(id).unwrap();
        let raw_rear = Point2::new(station.x - 48.0, station.z);
        if raw_rear.distance(waypoint) > 18.0 && center.distance(raw_rear) > 80.0 {
            clipped.push((id, station, waypoint));
        }
        snapshot
            .units
            .iter_mut()
            .find(|u| u.id == id)
            .unwrap()
            .position = waypoint;
    }
    assert!(
        !clipped.is_empty(),
        "fixture must include an unreachable raw rear waypoint"
    );
    snapshot.tick = Tick(2);
    let next = run(&mut nav, &order, &snapshot, &roster, commands);
    for (id, station, old_waypoint) in clipped {
        let command = next.iter().find(|p| p.command.unit() == id).unwrap();
        assert_ne!(
            destination(command),
            Some(old_waypoint),
            "arrival at the emitted endpoint must release alignment"
        );
        assert_eq!(
            destination(command),
            Some(station),
            "arrival must preserve the retained final station, including boundary rounding"
        );
    }
}
