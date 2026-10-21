use ach_core::brains::assault::{AssaultNavigator, PersistentAssaultNavigator};
use ach_core::*;

fn fixture(z: f32) -> (MissionOrder, ActorSnapshot, CommandProposal) {
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(600),
        Region {
            center: Point2::new(512.0, 256.0),
            radius: 600.0,
        },
    );
    order.target = Some(UnitId(9));
    order.success = SuccessCondition::Destroy { target: UnitId(9) };
    order.deviations = vec![PermittedDeviation::Reposition];
    let mut s = ActorSnapshot::empty(0, Tick(1), Point2::new(1024.0, 512.0));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(40.0, z),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 120.0,
        speed: 20.0,
    });
    s.contacts.push(Contact {
        id: UnitId(8),
        position: Point2::new(240.0, 256.0),
        identity: Some("gun".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    s.profiles.insert(
        "gun".into(),
        UnitProfile {
            name: "gun".into(),
            health: 100.0,
            cost: Default::default(),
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
    let p = CommandProposal {
        id: ProposalId(1),
        owner: ControllerId(11),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(600),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(450.0, 256.0)),
            target: None,
            pursuit: false,
        },
    };
    (order, s, p)
}
fn destination(p: &CommandProposal) -> Point2 {
    match p.command {
        CoreCommand::CombatIntent {
            destination: Some(d),
            ..
        } => d,
        _ => panic!("movement expected"),
    }
}
fn fresh(order: &MissionOrder, s: &ActorSnapshot, p: CommandProposal) -> Point2 {
    destination(&AssaultNavigator::redirect(order, s, vec![p])[0])
}

#[test]
fn small_bearing_changes_keep_the_detour_side_instead_of_crossing_the_same_threat() {
    let (order, s, p) = fixture(255.0);
    let mut nav = PersistentAssaultNavigator::default();
    let (a, _) = nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
    let (_, mut s2, _) = fixture(257.0);
    s2.tick = Tick(16);
    let naive = fresh(&order, &s2, p.clone());
    assert!(
        (destination(&a[0]).z - 256.0) * (naive.z - 256.0) < 0.0,
        "stateless reproducer must flip sides"
    );
    let (b, reports) =
        nav.redirect_reported(&order, &s2, ExecutionIntent::Assault, vec![p.clone()]);
    assert!((destination(&a[0]).z - 256.0) * (destination(&b[0]).z - 256.0) > 0.0);
    assert_eq!(reports[0].actual_destination, destination(&b[0]));
    assert_eq!(b[0].owner, p.owner);
    assert_eq!(b[0].epoch, p.epoch);
    assert_eq!(b[0].mission, p.mission);
    assert_eq!(b[0].id, p.id);
    assert!(order.region.contains(destination(&b[0])));
}

#[test]
fn new_threat_revision_owner_and_goal_changes_do_not_inherit_a_stale_side() {
    for change in ["threat", "revision", "owner", "epoch", "goal", "intent"] {
        let (mut order, s, p) = fixture(255.0);
        let mut nav = PersistentAssaultNavigator::default();
        nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
        let (_, mut next, mut p2) = fixture(257.0);
        next.tick = Tick(16);
        match change {
            "threat" => next.contacts[0].id = UnitId(80),
            "revision" => {
                order.revision += 1;
                p2.mission = Some(order.key());
            }
            "owner" => p2.owner = ControllerId(12),
            "epoch" => p2.epoch += 1,
            "goal" => {
                if let CoreCommand::CombatIntent {
                    destination: ref mut d,
                    ..
                } = p2.command
                {
                    *d = Some(Point2::new(650.0, 256.0));
                }
            }
            "intent" => {
                let (out, reports) = nav.redirect_reported(
                    &order,
                    &next,
                    ExecutionIntent::Regroup,
                    vec![p2.clone()],
                );
                assert_eq!(out, vec![p2.clone()]);
                assert!(reports.is_empty());
            }
            _ => unreachable!(),
        }
        let expected = fresh(&order, &next, p2.clone());
        let (out, _) = nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p2]);
        assert_eq!(
            destination(&out[0]),
            expected,
            "stale preference after {change}"
        );
    }
}

#[test]
fn a_meaningfully_shorter_route_can_change_sides_and_lost_contacts_clear_preference() {
    let (order, s, p) = fixture(255.0);
    let mut nav = PersistentAssaultNavigator::default();
    let (first, _) = nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
    let (_, mut next, _) = fixture(450.0);
    next.tick = Tick(16);
    let (shorter, _) =
        nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p.clone()]);
    assert_eq!(destination(&shorter[0]), fresh(&order, &next, p.clone()));
    assert!((destination(&first[0]).z - 256.0) * (destination(&shorter[0]).z - 256.0) < 0.0);
    next.contacts.clear();
    nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p.clone()]);
    let (_, last, _) = fixture(255.0);
    let (out, _) = nav.redirect_reported(&order, &last, ExecutionIntent::Assault, vec![p.clone()]);
    assert_eq!(destination(&out[0]), fresh(&order, &last, p));
}

#[test]
fn interleaved_support_squad_does_not_erase_another_units_detour_preference() {
    let (order, s, p) = fixture(255.0);
    let mut nav = PersistentAssaultNavigator::default();
    let (first, _) = nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
    let (_, mut next, _) = fixture(257.0);
    next.tick = Tick(16);
    let mut support = next.units[0].clone();
    support.id = UnitId(2);
    next.units.push(support);
    let mut other = p.clone();
    if let CoreCommand::CombatIntent { ref mut unit, .. } = other.command {
        *unit = UnitId(2);
    }
    let (out, report) =
        nav.redirect_reported(&order, &next, ExecutionIntent::Support, vec![other.clone()]);
    assert_eq!(out, vec![other]);
    assert!(report.is_empty());
    let (last, _) = nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p]);
    assert!(
        (destination(&first[0]).z - 256.0) * (destination(&last[0]).z - 256.0) > 0.0,
        "another squad erased the detour latch"
    );
}

#[test]
fn nonassault_cancellation_also_clears_that_units_old_side() {
    let (order, s, p) = fixture(255.0);
    let mut nav = PersistentAssaultNavigator::default();
    nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
    let (_, next, _) = fixture(257.0);
    let mut cancel = p.clone();
    cancel.command = CoreCommand::CancelOrders { unit: UnitId(1) };
    nav.redirect_reported(&order, &next, ExecutionIntent::Hold, vec![cancel]);
    let (out, _) = nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p.clone()]);
    assert_eq!(destination(&out[0]), fresh(&order, &next, p));
}

#[test]
fn an_intent_update_clears_preference_even_when_no_execution_proposal_is_due() {
    let (order, s, p) = fixture(255.0);
    let mut nav = PersistentAssaultNavigator::default();
    nav.redirect_reported(&order, &s, ExecutionIntent::Assault, vec![p.clone()]);
    nav.set_intent(&[UnitId(1)], ExecutionIntent::Support);
    let (_, next, _) = fixture(257.0);
    nav.redirect_reported(&order, &next, ExecutionIntent::Support, vec![]);
    let (out, _) = nav.redirect_reported(&order, &next, ExecutionIntent::Assault, vec![p.clone()]);
    assert_eq!(destination(&out[0]), fresh(&order, &next, p));
}
