use ach_core::brains::assault::AssaultNavigator;
use ach_core::*;
use std::collections::BTreeMap;

fn order(
    target: Option<UnitId>,
    kind: MissionKind,
    deviations: Vec<PermittedDeviation>,
) -> MissionOrder {
    let region = Region {
        center: Point2::new(100.0, 100.0),
        radius: 120.0,
    };
    let mut order = MissionOrder::new(MissionId(4), 2, kind, Tick(1), Tick(100), region);
    order.deadline = Tick(99);
    order.target = target;
    order.success = target.map_or(
        SuccessCondition::OccupyUntil {
            region,
            tick: Tick(99),
        },
        |target| SuccessCondition::Destroy { target },
    );
    order.deviations = deviations;
    order
}

fn snapshot(contacts: Vec<Contact>, cap: f32) -> ActorSnapshot {
    let mut profiles = BTreeMap::new();
    profiles.insert(
        "gun".to_owned(),
        UnitProfile {
            name: "gun".to_owned(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 0.0,
            range: cap,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: Vec::new(),
            combat: Default::default(),
        },
    );
    ActorSnapshot {
        schema_version: 1,
        own_kinematics: Default::default(),
            own_ground_motion: Default::default(),
            own_static_occupancy: Default::default(),
            own_route_grid:None,
            own_ground_updates:Default::default(),
        own_sight_ranges: Default::default(),
        known_terrain: None,
        own_movement_classes: Default::default(),
        known_movement_classes: Default::default(),
        known_static_blockers: None,
        tick: Tick(8),
        side: 0,
        map_size: Point2::new(512.0, 512.0),
        resources: ResourceAmount::default(),
        units: vec![OwnUnit {
            id: UnitId(1),
            definition: "own".into(),
            position: Point2::new(40.0, 100.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 120.0,
            speed: 10.0,
        }],
        contacts,
        profiles,
    }
}

fn contact(id: u64, position: Point2, visibility: Visibility, identity: Option<&str>) -> Contact {
    Contact {
        id: UnitId(id),
        position,
        identity: identity.map(str::to_owned),
        health_fraction: Some(1.0),
        visibility,
        age_seconds: 0.0,
        position_error: 0.0,
    }
}

fn proposal(command: CoreCommand) -> CommandProposal {
    CommandProposal {
        id: ProposalId(91),
        owner: ControllerId(17),
        epoch: 33,
        mission: Some(MissionKey {
            id: MissionId(4),
            revision: 2,
        }),
        valid_until: Tick(40),
        command,
    }
}

fn combat(destination: Point2, target: Option<Target>, pursuit: bool) -> CommandProposal {
    proposal(CoreCommand::CombatIntent {
        unit: UnitId(1),
        destination: Some(destination),
        target,
        pursuit,
    })
}

fn redirect_one(
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    command: CommandProposal,
) -> CommandProposal {
    AssaultNavigator::redirect(order, snapshot, vec![command])
        .pop()
        .unwrap()
}

fn route_order(target: UnitId) -> MissionOrder {
    let mut order = order(
        Some(target),
        MissionKind::Raid,
        vec![PermittedDeviation::Reposition],
    );
    order.region = Region {
        center: Point2::new(190.0, 100.0),
        radius: 250.0,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    order
}

#[test]
fn redirects_around_short_cover_and_preserves_proposal_and_targeting() {
    let order = route_order(UnitId(9));
    let snapshot = snapshot(
        vec![contact(
            8,
            Point2::new(125.0, 100.0),
            Visibility::LineOfSight,
            Some("gun"),
        )],
        120.0,
    );
    let original = combat(
        Point2::new(190.0, 100.0),
        Some(Target::Entity { unit: UnitId(9) }),
        true,
    );
    let redirected = redirect_one(&order, &snapshot, original.clone());
    assert_ne!(redirected.command, original.command);
    assert_eq!(redirected.id, original.id);
    assert_eq!(redirected.owner, original.owner);
    assert_eq!(redirected.epoch, original.epoch);
    assert_eq!(redirected.mission, original.mission);
    assert_eq!(redirected.valid_until, original.valid_until);
    assert!(matches!(
        redirected.command,
        CoreCommand::CombatIntent {
            target: Some(Target::Entity { unit: UnitId(9) }),
            pursuit: true,
            ..
        }
    ));
    let CoreCommand::CombatIntent {
        destination: Some(point),
        ..
    } = redirected.command
    else {
        panic!("missing redirect")
    };
    assert!(point.x >= 32.0 && point.z >= 32.0 && point.x <= 480.0 && point.z <= 480.0);
    assert!(order.region.center.distance(point) <= order.region.radius - 32.0 + 0.01);
    assert!(Point2::new(125.0, 100.0).distance(point) >= 154.0);
}

#[test]
fn ignores_out_of_cap_contact_exact_target_unknown_identity_and_non_los_contacts() {
    let order = route_order(UnitId(9));
    let goal = Point2::new(190.0, 100.0);
    for c in [
        contact(
            8,
            Point2::new(125.0, 100.0),
            Visibility::LineOfSight,
            Some("gun"),
        ),
        contact(
            9,
            Point2::new(125.0, 100.0),
            Visibility::LineOfSight,
            Some("gun"),
        ),
        contact(8, Point2::new(125.0, 100.0), Visibility::LineOfSight, None),
        contact(8, Point2::new(125.0, 100.0), Visibility::Ghost, Some("gun")),
        contact(
            8,
            Point2::new(125.0, 100.0),
            Visibility::Remembered,
            Some("gun"),
        ),
    ] {
        let cap = if c.identity.is_some()
            && c.id == UnitId(8)
            && matches!(c.visibility, Visibility::LineOfSight)
        {
            121.0
        } else {
            120.0
        };
        let actual = redirect_one(&order, &snapshot(vec![c], cap), combat(goal, None, false));
        assert_eq!(actual.command, combat(goal, None, false).command);
    }
}

#[test]
fn leaves_clear_routes_and_non_authorized_orders_unchanged() {
    let goal = Point2::new(190.0, 100.0);
    let snapshot = snapshot(
        vec![contact(
            8,
            Point2::new(125.0, 250.0),
            Visibility::LineOfSight,
            Some("gun"),
        )],
        120.0,
    );
    let command = combat(goal, None, false);
    assert_eq!(
        redirect_one(&route_order(UnitId(9)), &snapshot, command.clone()).command,
        command.command
    );

    for order in [
        order(
            Some(UnitId(9)),
            MissionKind::Defend,
            vec![PermittedDeviation::Reposition],
        ),
        order(Some(UnitId(9)), MissionKind::Raid, vec![]),
        order(
            None,
            MissionKind::Raid,
            vec![PermittedDeviation::Reposition],
        ),
        {
            let mut invalid = route_order(UnitId(9));
            invalid.expires = Tick(8);
            invalid
        },
    ] {
        assert_eq!(
            redirect_one(&order, &snapshot, command.clone()).command,
            command.command
        );
    }
}

#[test]
fn leaves_waypoint_unchanged_when_authority_region_has_no_legal_redirect_point() {
    let mut order = route_order(UnitId(9));
    order.region = Region {
        center: Point2::new(190.0, 100.0),
        radius: 2.0,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    let snapshot = snapshot(
        vec![contact(
            8,
            Point2::new(125.0, 100.0),
            Visibility::LineOfSight,
            Some("gun"),
        )],
        120.0,
    );
    let command = combat(Point2::new(190.0, 100.0), None, false);
    assert_eq!(
        redirect_one(&order, &snapshot, command.clone()).command,
        command.command
    );
}

#[test]
fn does_not_touch_cancel_or_non_combat_proposals() {
    let order = route_order(UnitId(9));
    let snapshot = snapshot(
        vec![contact(
            8,
            Point2::new(125.0, 100.0),
            Visibility::LineOfSight,
            Some("gun"),
        )],
        120.0,
    );
    let cancel = proposal(CoreCommand::CancelOrders { unit: UnitId(1) });
    assert_eq!(redirect_one(&order, &snapshot, cancel.clone()), cancel);
}
