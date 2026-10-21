use ach_core::brains::withdrawal::*;
use ach_core::*;

const MAP: Point2 = Point2 {
    x: 1024.0,
    z: 512.0,
};
const RALLY: Point2 = Point2 { x: 900.0, z: 256.0 };
const UNIT: UnitId = UnitId(1);
const OTHER: UnitId = UnitId(2);
const ENEMY: UnitId = UnitId(20);

fn order() -> MissionOrder {
    let region = Region {
        center: Point2::new(512.0, 256.0),
        radius: 700.0,
    };
    let mut order = MissionOrder::new(
        MissionId(5),
        1,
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

fn snapshot(at: Point2, contact: Contact) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(100), MAP);
    snapshot.units.push(OwnUnit {
        id: UNIT,
        definition: "withdrawer".into(),
        position: at,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
        speed: 50.0,
    });
    snapshot.contacts.push(contact);
    snapshot.profiles.insert(
        "known-threat".into(),
        UnitProfile {
            name: "identified threat".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 0.0,
            range: 120.0,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    snapshot
}

fn threat(at: Point2) -> Contact {
    Contact {
        id: ENEMY,
        position: at,
        identity: Some("known-threat".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    }
}

fn proposal(key: MissionKey, destination: Point2) -> CommandProposal {
    CommandProposal {
        id: ProposalId(9),
        owner: ControllerId(11),
        epoch: 4,
        mission: Some(key),
        valid_until: Tick(480),
        command: CoreCommand::CombatIntent {
            unit: UNIT,
            destination: Some(destination),
            target: Some(Target::Entity { unit: ENEMY }),
            pursuit: true,
        },
    }
}

fn destination(command: &CoreCommand) -> Option<Point2> {
    match command {
        CoreCommand::CombatIntent { destination, .. } => *destination,
        _ => None,
    }
}

#[test]
fn direct_skips_only_prearrival_threat_detours_and_default_remains_threat_aware() {
    let order = order();
    let snapshot = snapshot(Point2::new(100.0, 256.0), threat(Point2::new(500.0, 256.0)));
    let input = proposal(order.key(), RALLY);
    let mut direct = WithdrawalNavigator::default();
    let direct_out = direct.redirect_with_approach(
        &order,
        &snapshot,
        false,
        WithdrawalApproach::Direct,
        vec![input.clone()],
    );
    assert_eq!(direct_out, vec![input.clone()]);
    assert_eq!(direct.last_waypoint(UNIT), None);

    let mut aware = WithdrawalNavigator::default();
    let aware_out = aware.redirect(&order, &snapshot, false, vec![input]);
    assert_ne!(destination(&aware_out[0].command), Some(RALLY));
    assert!(aware.last_waypoint(UNIT).is_some());
}

#[test]
fn changing_one_unit_to_direct_clears_only_its_stale_detour_waypoint() {
    let order = order();
    let mut snapshot = snapshot(Point2::new(100.0, 256.0), threat(Point2::new(500.0, 256.0)));
    let mut second = snapshot.units[0].clone();
    second.id = OTHER;
    snapshot.units.push(second);
    let first = proposal(order.key(), RALLY);
    let mut second_proposal = first.clone();
    second_proposal.id = ProposalId(10);
    second_proposal.command = CoreCommand::CombatIntent {
        unit: OTHER,
        destination: Some(RALLY),
        target: None,
        pursuit: false,
    };

    let mut nav = WithdrawalNavigator::default();
    nav.redirect(
        &order,
        &snapshot,
        false,
        vec![first.clone(), second_proposal],
    );
    assert!(nav.last_waypoint(UNIT).is_some());
    let other_waypoint = nav.last_waypoint(OTHER).expect("other unit detour");

    let output = nav.redirect_with_approach(
        &order,
        &snapshot,
        false,
        WithdrawalApproach::Direct,
        vec![first.clone()],
    );
    assert_eq!(output, vec![first]);
    assert_eq!(nav.last_waypoint(UNIT), None);
    assert_eq!(nav.last_waypoint(OTHER), Some(other_waypoint));
}

#[test]
fn both_approaches_keep_postcompletion_escape_latched_and_never_return_to_rally() {
    let order = order();
    for approach in [WithdrawalApproach::ThreatAware, WithdrawalApproach::Direct] {
        let snapshot = snapshot(Point2::new(500.0, 256.0), threat(Point2::new(520.0, 256.0)));
        let input = proposal(order.key(), RALLY);
        let mut nav = WithdrawalNavigator::default();
        let escaped =
            nav.redirect_with_approach(&order, &snapshot, true, approach, vec![input.clone()]);
        let escape_point = destination(&escaped[0].command).expect("escape move expected");
        assert_ne!(escape_point, RALLY);
        assert_eq!(escaped[0].id, input.id);
        assert_eq!(escaped[0].owner, input.owner);
        assert_eq!(escaped[0].epoch, input.epoch);
        assert_eq!(escaped[0].mission, input.mission);
        assert_eq!(escaped[0].valid_until, input.valid_until);

        let mut arrived = snapshot;
        arrived.tick = Tick(101);
        arrived.units[0].position = escape_point;
        let output = nav.redirect_with_approach(&order, &arrived, true, approach, vec![input]);
        assert_eq!(output[0].command, CoreCommand::CancelOrders { unit: UNIT });
    }
}

#[test]
fn approach_modes_preserve_order_validation_for_invalid_and_expired_orders() {
    let mut invalid = order();
    invalid.deviations.clear();
    let snapshot = snapshot(Point2::new(100.0, 256.0), threat(Point2::new(500.0, 256.0)));
    let input = proposal(invalid.key(), RALLY);
    for approach in [WithdrawalApproach::ThreatAware, WithdrawalApproach::Direct] {
        let mut nav = WithdrawalNavigator::default();
        assert_eq!(
            nav.redirect_with_approach(&invalid, &snapshot, false, approach, vec![input.clone()]),
            vec![input.clone()]
        );
        let mut expired = order();
        expired.expires = Tick(99);
        expired.deadline = Tick(99);
        let expired_input = proposal(expired.key(), RALLY);
        assert_eq!(
            nav.redirect_with_approach(
                &expired,
                &snapshot,
                false,
                approach,
                vec![expired_input.clone()]
            ),
            vec![expired_input]
        );
    }
}

#[test]
fn approach_enum_defaults_and_uses_snake_case_serde_names() {
    assert_eq!(
        WithdrawalApproach::default(),
        WithdrawalApproach::ThreatAware
    );
    assert!(WithdrawalApproach::ThreatAware.is_threat_aware());
    assert!(!WithdrawalApproach::Direct.is_threat_aware());
    assert_eq!(
        serde_json::to_string(&WithdrawalApproach::ThreatAware).unwrap(),
        "\"threat_aware\""
    );
    assert_eq!(
        serde_json::to_string(&WithdrawalApproach::Direct).unwrap(),
        "\"direct\""
    );
}
