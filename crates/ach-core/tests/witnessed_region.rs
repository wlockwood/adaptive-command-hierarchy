use ach_core::*;

fn regional_report(current_x: f32, before_x: Option<f32>) -> MissionReport {
    let s = ActorSnapshot::empty(0, Tick(5), Point2::new(100.0, 100.0));
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(10),
        Region {
            center: Point2::new(50.0, 50.0),
            radius: 10.0,
        },
    );
    order.deadline = Tick(5);
    order.success = SuccessCondition::Attrition {
        region: order.region,
        min_enemy_losses: 1,
    };
    let event: WitnessedDestruction = serde_json::from_value(serde_json::json!({
        "victim":9,"tick":5,"position":{"x":current_x,"z":50.0},"role":"combat",
        "pre_step_position":before_x.map(|x|serde_json::json!({"x":x,"z":50.0}))
    }))
    .unwrap();
    let mut platoon = brains::platoon::PlatoonController::default();
    platoon.consume_destructions(&[event], &s);
    platoon.report(&order, &s, &[])
}

#[test]
fn regional_kill_preserves_pre_step_membership_in_both_crossing_directions() {
    assert_ne!(
        regional_report(59.0, Some(61.0)).status,
        MissionStatus::Completed
    );
    assert_eq!(
        regional_report(61.0, Some(59.0)).status,
        MissionStatus::Completed
    );
}

#[test]
fn first_seen_at_death_does_not_prove_pre_step_region_membership() {
    assert_ne!(regional_report(50.0, None).status, MissionStatus::Completed);
}
