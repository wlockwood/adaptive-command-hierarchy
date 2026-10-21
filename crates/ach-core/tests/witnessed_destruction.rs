use ach_core::*;

const MAP: Point2 = Point2 { x: 100.0, z: 100.0 };

fn snapshot(tick: u64, with_force: bool) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(tick), MAP);
    if with_force {
        snapshot.units.push(OwnUnit {
            id: UnitId(1),
            definition: "fighter".into(),
            position: Point2::new(10.0, 10.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 20.0,
            speed: 10.0,
        });
    }
    snapshot
}

fn order(success: SuccessCondition) -> MissionOrder {
    let region = Region {
        center: Point2::new(50.0, 50.0),
        radius: 30.0,
    };
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(5),
        Tick(20),
        region,
    );
    order.deadline = Tick(10);
    order.success = success;
    order
}

fn event(victim: u64, tick: u64, position: Point2, role: UnitRole) -> WitnessedDestruction {
    WitnessedDestruction {
        victim: UnitId(victim),
        tick: Tick(tick),
        position,
        pre_step_position: Some(position),
        role,
    }
}

#[test]
fn destroy_requires_the_exact_target_and_inclusive_order_window() {
    let target = UnitId(7);
    let order = order(SuccessCondition::Destroy { target });
    let at_deadline = snapshot(10, true);
    let mut decoy = brains::platoon::PlatoonController::default();

    decoy.consume_destructions(
        &[event(8, 10, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &at_deadline,
    );
    assert_ne!(
        decoy.report(&order, &at_deadline, &[UnitId(1)]).status,
        MissionStatus::Completed
    );

    let mut before_issue = brains::platoon::PlatoonController::default();
    before_issue.consume_destructions(
        &[event(7, 4, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &at_deadline,
    );
    assert_ne!(
        before_issue
            .report(&order, &at_deadline, &[UnitId(1)])
            .status,
        MissionStatus::Completed
    );

    let after_deadline = snapshot(12, true);
    let mut late_event = brains::platoon::PlatoonController::default();
    late_event.consume_destructions(
        &[event(7, 11, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &after_deadline,
    );
    assert_ne!(
        late_event
            .report(&order, &after_deadline, &[UnitId(1)])
            .status,
        MissionStatus::Completed
    );

    let mut on_deadline = brains::platoon::PlatoonController::default();
    on_deadline.consume_destructions(
        &[event(7, 10, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &at_deadline,
    );
    let report = on_deadline.report(&order, &at_deadline, &[UnitId(1)]);
    assert_eq!(report.status, MissionStatus::Completed);
    assert_eq!(report.terminal_reason, Some(TerminalReason::ObjectiveMet));
}

#[test]
fn future_events_are_rejected_and_do_not_become_valid_later() {
    let mut platoon = brains::platoon::PlatoonController::default();
    let order = order(SuccessCondition::Destroy { target: UnitId(7) });
    let early = snapshot(9, true);
    platoon.consume_destructions(
        &[event(7, 10, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &early,
    );
    let later = snapshot(10, true);
    assert_ne!(
        platoon.report(&order, &later, &[UnitId(1)]).status,
        MissionStatus::Completed
    );
}

#[test]
fn timely_event_delivered_after_deadline_completes_even_after_force_loss() {
    let mut platoon = brains::platoon::PlatoonController::default();
    let order = order(SuccessCondition::Destroy { target: UnitId(7) });
    let late_snapshot = snapshot(12, false);
    platoon.consume_destructions(
        &[event(7, 10, Point2::new(50.0, 50.0), UnitRole::Combat)],
        &late_snapshot,
    );
    let report = platoon.report(&order, &late_snapshot, &[]);
    assert_eq!(report.status, MissionStatus::Completed);
    assert_eq!(report.terminal_reason, Some(TerminalReason::ObjectiveMet));
}

#[test]
fn attrition_counts_distinct_combat_victims_only_inside_region_and_window() {
    let region = Region {
        center: Point2::new(50.0, 50.0),
        radius: 10.0,
    };
    let order = order(SuccessCondition::Attrition {
        region,
        min_enemy_losses: 2,
    });
    let snapshot = snapshot(10, true);
    let mut platoon = brains::platoon::PlatoonController::default();
    platoon.consume_destructions(
        &[
            event(7, 5, Point2::new(50.0, 50.0), UnitRole::Combat),
            event(8, 10, Point2::new(60.0, 50.0), UnitRole::Combat),
            event(9, 10, Point2::new(50.0, 50.0), UnitRole::Factory),
            event(10, 10, Point2::new(61.0, 50.0), UnitRole::Combat),
            event(11, 11, Point2::new(50.0, 50.0), UnitRole::Combat),
        ],
        &snapshot,
    );
    let report = platoon.report(&order, &snapshot, &[UnitId(1)]);
    assert_eq!(report.progress, 1.0);
    assert_eq!(report.status, MissionStatus::Completed);
}

#[test]
fn evidence_book_keeps_earliest_duplicate_and_is_bounded() {
    let mut book = EvidenceBook::default();
    let snapshot = snapshot(500, true);
    book.ingest(
        &[event(1, 10, Point2::new(1.0, 1.0), UnitRole::Combat)],
        &snapshot,
    );
    book.ingest(
        &[event(1, 9, Point2::new(2.0, 2.0), UnitRole::Factory)],
        &snapshot,
    );
    for id in 2..=256 {
        book.ingest(
            &[event(id, id, Point2::new(2.0, 2.0), UnitRole::Combat)],
            &snapshot,
        );
    }
    assert_eq!(book.len(), 256);
    assert!(book.get(UnitId(1)).is_some());
    assert_eq!(book.get(UnitId(1)).unwrap().tick, Tick(9));
    book.ingest(
        &[
            event(257, 500, Point2::new(2.0, 2.0), UnitRole::Combat),
            event(258, 500, Point2::new(f32::NAN, 2.0), UnitRole::Combat),
            event(259, 500, Point2::new(101.0, 2.0), UnitRole::Combat),
        ],
        &snapshot,
    );
    assert_eq!(book.len(), 256);
    assert!(book.get(UnitId(1)).is_none());
}

#[test]
fn vanish_alone_does_not_complete_and_legacy_feedback_json_is_unchanged() {
    let feedback = AdapterFeedback::default();
    assert_eq!(
        serde_json::to_string(&feedback).unwrap(),
        r#"{"commands":[],"production":[]}"#
    );
    let legacy: AdapterFeedback =
        serde_json::from_str(r#"{"commands":[],"production":[]}"#).unwrap();
    assert!(legacy.destructions.is_empty());

    let mut platoon = brains::platoon::PlatoonController::default();
    let order = order(SuccessCondition::Destroy { target: UnitId(7) });
    let snapshot = snapshot(10, true);
    let report = platoon.report(&order, &snapshot, &[UnitId(1)]);
    assert_eq!(report.progress, 0.0);
    assert_eq!(report.feasibility, Feasibility::Unknown);
}
