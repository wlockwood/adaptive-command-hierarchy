use ach_core::brains::assault::AssaultNavigator;
use ach_core::navigation::{ExecutionIntent, NavigationRedirectReason};
use ach_core::*;
use std::collections::BTreeMap;

fn raid() -> MissionOrder {
    let region = Region {
        center: Point2::new(190.0, 100.0),
        radius: 250.0,
    };
    let mut order = MissionOrder::new(
        MissionId(4),
        2,
        MissionKind::Raid,
        Tick(1),
        Tick(100),
        region,
    );
    order.deadline = Tick(99);
    order.target = Some(UnitId(9));
    order.success = SuccessCondition::Destroy { target: UnitId(9) };
    order.deviations = vec![PermittedDeviation::Reposition];
    order.constraints = vec![HardConstraint::StayWithin { region }];
    order
}

fn snapshot() -> ActorSnapshot {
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
            range: 120.0,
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
        contacts: vec![Contact {
            id: UnitId(8),
            position: Point2::new(125.0, 100.0),
            identity: Some("gun".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        }],
        profiles,
    }
}

fn proposal() -> CommandProposal {
    CommandProposal {
        id: ProposalId(91),
        owner: ControllerId(17),
        epoch: 33,
        mission: Some(MissionKey {
            id: MissionId(4),
            revision: 2,
        }),
        valid_until: Tick(40),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(190.0, 100.0)),
            target: Some(Target::Entity { unit: UnitId(9) }),
            pursuit: true,
        },
    }
}

#[test]
fn regroup_and_withdraw_intents_preserve_rally_destinations_on_raid() {
    let order = raid();
    let snapshot = snapshot();
    let input = proposal();

    for intent in [ExecutionIntent::Regroup, ExecutionIntent::Withdraw] {
        let (output, report) =
            AssaultNavigator::redirect_reported(&order, &snapshot, intent, vec![input.clone()]);
        assert_eq!(output, vec![input.clone()]);
        assert!(report.is_empty());
    }
}

#[test]
fn assault_detour_reports_the_contact_and_preserves_proposal_metadata() {
    let order = raid();
    let snapshot = snapshot();
    let input = proposal();
    let (output, report) = AssaultNavigator::redirect_reported(
        &order,
        &snapshot,
        ExecutionIntent::Assault,
        vec![input.clone()],
    );

    assert_eq!(output.len(), 1);
    let changed = &output[0];
    assert_ne!(changed.command, input.command);
    assert_eq!(changed.id, input.id);
    assert_eq!(changed.owner, input.owner);
    assert_eq!(changed.epoch, input.epoch);
    assert_eq!(changed.mission, input.mission);
    assert_eq!(changed.valid_until, input.valid_until);
    assert_eq!(report.len(), 1);
    let record = report[0];
    assert_eq!(record.proposal_id, input.id);
    assert_eq!(record.unit, UnitId(1));
    assert_eq!(record.intent, ExecutionIntent::Assault);
    assert_eq!(record.threat, UnitId(8));
    assert_eq!(record.threat_range, 120.0);
    assert_eq!(record.original_destination, Point2::new(190.0, 100.0));
    assert_eq!(
        record.reason,
        NavigationRedirectReason::AvoidEnemyWeaponRange
    );
    let CoreCommand::CombatIntent {
        destination: Some(actual),
        target: Some(Target::Entity { unit: UnitId(9) }),
        pursuit: true,
        ..
    } = &changed.command
    else {
        panic!("expected combat command with preserved target")
    };
    assert_eq!(record.actual_destination, *actual);
    assert!(actual.x >= 32.0 && actual.z >= 32.0 && actual.x <= 480.0 && actual.z <= 480.0);
    assert!(order.region.center.distance(*actual) <= order.region.radius - 32.0 + 0.01);
    assert!(Point2::new(125.0, 100.0).distance(*actual) >= 154.0);
}
