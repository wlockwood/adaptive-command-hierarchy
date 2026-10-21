use ach_core::{brains::withdrawal::*, *};

const MAP: Point2 = Point2 {
    x: 1024.0,
    z: 512.0,
};
const RALLY: Point2 = Point2 { x: 900.0, z: 256.0 };
const UNIT: UnitId = UnitId(1);
const ENEMY: UnitId = UnitId(20);

fn order(revision: u32) -> MissionOrder {
    let region = Region {
        center: Point2::new(512.0, 256.0),
        radius: 700.0,
    };
    let mut order = MissionOrder::new(
        MissionId(5),
        revision,
        MissionKind::Withdraw,
        Tick(0),
        Tick(500),
        region,
    );
    order.rally = RALLY;
    order.deadline = Tick(450);
    order.success = SuccessCondition::Reach {
        region: Region {
            center: RALLY,
            radius: 18.0,
        },
    };
    order
}

fn own(at: Point2) -> OwnUnit {
    OwnUnit {
        id: UNIT,
        definition: "withdrawer".into(),
        position: at,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
        speed: 50.0,
    }
}

fn profile(range: f32) -> UnitProfile {
    UnitProfile {
        name: "identified threat".into(),
        health: 100.0,
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed: 0.0,
        range,
        damage: 10.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: Default::default(),
    }
}

fn snapshot(unit: Point2, threats: Vec<Contact>) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(100), MAP);
    snapshot.units.push(own(unit));
    snapshot
        .profiles
        .insert("known-threat".into(), profile(120.0));
    snapshot.contacts = threats;
    snapshot
}

fn threat(at: Point2, visibility: Visibility, identity: Option<&str>) -> Contact {
    Contact {
        id: ENEMY,
        position: at,
        identity: identity.map(Into::into),
        health_fraction: None,
        visibility,
        age_seconds: 0.0,
        position_error: 8.0,
    }
}

fn proposal(command: CoreCommand) -> CommandProposal {
    CommandProposal {
        id: ProposalId(9),
        owner: ControllerId(11),
        epoch: 4,
        mission: Some(order(1).key()),
        valid_until: Tick(480),
        command,
    }
}

fn movement(destination: Point2) -> CoreCommand {
    CoreCommand::CombatIntent {
        unit: UNIT,
        destination: Some(destination),
        target: None,
        pursuit: false,
    }
}

#[test]
fn diverts_around_identified_los_blocker_inside_order_bounds_without_attacking() {
    let order = order(1);
    let initial_snapshot = snapshot(
        Point2::new(100.0, 256.0),
        vec![threat(
            Point2::new(500.0, 256.0),
            Visibility::LineOfSight,
            Some("known-threat"),
        )],
    );
    let mut nav = WithdrawalNavigator::default();
    let mut input = proposal(CoreCommand::CombatIntent {
        unit: UNIT,
        destination: Some(RALLY),
        target: Some(Target::Entity { unit: ENEMY }),
        pursuit: true,
    });

    let mut output = nav.redirect(&order, &initial_snapshot, false, vec![input.clone()]);
    let redirected = output.pop().unwrap();
    let CoreCommand::CombatIntent {
        destination: Some(waypoint),
        target,
        pursuit,
        ..
    } = &redirected.command
    else {
        panic!("expected redirected combat movement");
    };
    assert!(waypoint.distance(RALLY) > 100.0);
    assert!(order.region.contains(*waypoint));
    assert!(waypoint.x >= 32.0 && waypoint.x <= MAP.x - 32.0);
    assert!(waypoint.z >= 32.0 && waypoint.z <= MAP.z - 32.0);
    assert_eq!(*target, None);
    assert!(!pursuit);
    input.command = movement(RALLY);
    assert_eq!(redirected.id, input.id);
    assert_eq!(redirected.owner, input.owner);
    assert_eq!(redirected.epoch, input.epoch);
    assert_eq!(redirected.mission, input.mission);
    assert_eq!(redirected.valid_until, input.valid_until);
    assert_eq!(nav.last_waypoint(UNIT), Some(*waypoint));
}

#[test]
fn detour_centered_on_ahead_blocker_avoids_projection_backtrack() {
    let mut order = order(1);
    order.rally = Point2::new(800.0, 300.0);
    order.success = SuccessCondition::Reach {
        region: Region {
            center: order.rally,
            radius: 18.0,
        },
    };
    let blocker = Point2::new(250.0, 250.0);
    let mut nav = WithdrawalNavigator::default();
    let output = nav.redirect(
        &order,
        &snapshot(
            Point2::new(200.0, 300.0),
            vec![threat(
                blocker,
                Visibility::LineOfSight,
                Some("known-threat"),
            )],
        ),
        false,
        vec![proposal(movement(order.rally))],
    );
    let CoreCommand::CombatIntent {
        destination: Some(waypoint),
        target: None,
        pursuit: false,
        ..
    } = output[0].command
    else {
        panic!("expected detour around blocker");
    };
    let projected_candidates = [Point2::new(250.0, 496.0), Point2::new(250.0, 104.0)];
    let chosen_route =
        Point2::new(200.0, 300.0).distance(waypoint) + waypoint.distance(order.rally);
    let shortest_projected_route = projected_candidates
        .into_iter()
        .map(|candidate| {
            Point2::new(200.0, 300.0).distance(candidate) + candidate.distance(order.rally)
        })
        .fold(f32::INFINITY, f32::min);
    assert!(chosen_route < shortest_projected_route);
    assert!((waypoint.distance(blocker) - 196.0).abs() < 0.1);
    assert!(order.region.contains(waypoint));
}

#[test]
fn unknown_or_remembered_contacts_do_not_invent_threat_ranges() {
    for contact in [
        threat(Point2::new(500.0, 256.0), Visibility::LineOfSight, None),
        threat(
            Point2::new(500.0, 256.0),
            Visibility::Remembered,
            Some("known-threat"),
        ),
    ] {
        let input = proposal(movement(RALLY));
        let mut nav = WithdrawalNavigator::default();
        let output = nav.redirect(
            &order(1),
            &snapshot(Point2::new(100.0, 256.0), vec![contact]),
            false,
            vec![input.clone()],
        );
        assert_eq!(output, vec![input]);
        assert_eq!(nav.last_waypoint(UNIT), None);
    }
}

#[test]
fn completed_reach_converts_safe_cancel_into_bounded_escape_from_pursuer() {
    let order = order(1);
    let initial_snapshot = snapshot(
        RALLY,
        vec![threat(
            Point2::new(850.0, 256.0),
            Visibility::LineOfSight,
            Some("known-threat"),
        )],
    );
    let input = proposal(CoreCommand::CancelOrders { unit: UNIT });
    let mut nav = WithdrawalNavigator::default();
    let output = nav.redirect(&order, &initial_snapshot, true, vec![input.clone()]);
    let redirected = &output[0];
    assert_eq!(redirected.id, input.id);
    assert_eq!(redirected.owner, input.owner);
    assert_eq!(redirected.epoch, input.epoch);
    assert_eq!(redirected.mission, input.mission);
    assert_eq!(redirected.valid_until, input.valid_until);
    let CoreCommand::CombatIntent {
        destination: Some(escape),
        target,
        pursuit,
        ..
    } = &redirected.command
    else {
        panic!("expected escape movement after withdrawal completion");
    };
    assert!(escape.distance(RALLY) > 18.0);
    assert!(order.region.contains(*escape));
    assert!(escape.x >= 32.0 && escape.x <= MAP.x - 32.0);
    assert!(escape.z >= 32.0 && escape.z <= MAP.z - 32.0);
    assert_eq!(*target, None);
    assert!(!pursuit);
    assert_eq!(nav.last_waypoint(UNIT), Some(*escape));

    let contact = threat(
        Point2::new(850.0, 256.0),
        Visibility::LineOfSight,
        Some("known-threat"),
    );
    let safe_snapshot = snapshot(*escape, vec![contact]);
    for _ in 0..2 {
        let resumed_rally = proposal(movement(RALLY));
        let output = nav.redirect(&order, &safe_snapshot, true, vec![resumed_rally]);
        assert!(matches!(
            output[0].command,
            CoreCommand::CancelOrders { unit: UNIT }
        ));
    }
}

#[test]
fn mission_revision_resets_waypoint_and_other_missions_pass_through() {
    let mut nav = WithdrawalNavigator::default();
    let threat = threat(
        Point2::new(500.0, 256.0),
        Visibility::LineOfSight,
        Some("known-threat"),
    );
    let input = proposal(movement(RALLY));
    let redirected = nav.redirect(
        &order(1),
        &snapshot(Point2::new(100.0, 256.0), vec![threat]),
        false,
        vec![input.clone()],
    );
    assert_ne!(redirected, vec![input.clone()]);
    assert!(nav.last_waypoint(UNIT).is_some());

    let input = proposal(movement(RALLY));
    let no_threats = snapshot(Point2::new(100.0, 256.0), vec![]);
    let next_order = order(2);
    let output = nav.redirect(&next_order, &no_threats, false, vec![input.clone()]);
    assert_eq!(output, vec![input]);
    assert_eq!(nav.last_waypoint(UNIT), None);

    let mut non_withdraw = next_order;
    non_withdraw.kind = MissionKind::Raid;
    let input = proposal(CoreCommand::CancelOrders { unit: UNIT });
    assert_eq!(
        nav.redirect(&non_withdraw, &no_threats, true, vec![input.clone()]),
        vec![input]
    );
}

#[test]
fn no_reposition_authority_disables_navigation() {
    let mut order = order(1);
    order.deviations.clear();
    let input = proposal(movement(RALLY));
    let output = WithdrawalNavigator::default().redirect(
        &order,
        &snapshot(
            Point2::new(100.0, 256.0),
            vec![threat(
                Point2::new(500.0, 256.0),
                Visibility::LineOfSight,
                Some("known-threat"),
            )],
        ),
        false,
        vec![input.clone()],
    );
    assert_eq!(output, vec![input]);
}

#[test]
fn unsafe_cancel_redirects_to_rally_clamped_inside_map_margin() {
    let mut order = order(1);
    order.rally = Point2::new(-100.0, 256.0);
    order.success = SuccessCondition::Reach {
        region: Region {
            center: order.rally,
            radius: 18.0,
        },
    };
    let input = proposal(CoreCommand::CancelOrders { unit: UNIT });
    let output = WithdrawalNavigator::default().redirect(
        &order,
        &snapshot(
            Point2::new(100.0, 256.0),
            vec![threat(
                Point2::new(100.0, 256.0),
                Visibility::LineOfSight,
                Some("known-threat"),
            )],
        ),
        false,
        vec![input],
    );
    let CoreCommand::CombatIntent {
        destination: Some(destination),
        target: None,
        pursuit: false,
        ..
    } = output[0].command
    else {
        panic!("expected bounded rally movement");
    };
    assert_eq!(destination, Point2::new(32.0, 256.0));
    assert!(order.region.contains(destination));
}
