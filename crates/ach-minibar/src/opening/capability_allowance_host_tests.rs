//! Child of capability_host_tests; uses its real host fixture, never World.
use super::*;

fn feedback_blocked_host() -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = fixture();
    let platoon = h.capability_views(&s).unwrap()[0].platoon;
    let profile = s.profiles["armrock"].clone();
    s.units.push(OwnUnit {
        id: UnitId(99),
        definition: "armrock".into(),
        position: s.units[0].position,
        health: profile.health,
        max_health: profile.health,
        active: true,
        role: UnitRole::Combat,
        range: profile.range,
        speed: profile.speed,
    });
    s.tick = Tick(2);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.team
        .transfer_reserve(UnitId(99), platoon, s.tick)
        .unwrap();
    // Missing source facts for an actually assigned member must remain unknown.
    // The other objective and offered armpw/factory/cash facts remain known.
    s.profiles.remove("armrock");
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.refresh_strategic(&s).unwrap();
    let report = h.macro_planner.as_ref().unwrap().report();
    assert_eq!(
        report.decisions.last().unwrap().reason,
        ach_core::strategic_opening::StrategicReason::UnknownFeedback
    );
    assert!(
        report
            .current_intent
            .as_ref()
            .unwrap()
            .validate(s.tick)
            .is_ok()
    );
    (h, s)
}
#[test]
fn blocked_current_feedback_cannot_quote_from_old_valid_caps_or_burn_dynamic_indices() {
    let (mut h, s) = feedback_blocked_host();
    let len = h.plans.len();
    assert!(
        h.capability_military_remaining(s.tick).is_none(),
        "old still-valid caps are not current new-work authority"
    );
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert_eq!(h.plans.len(), len);
    assert!(h.capability_supply.as_ref().unwrap().work.is_empty());
}
#[test]
fn quote_gate_cannot_reuse_a_job_index_already_charged_to_another_definition() {
    let (mut h, s) = fixture();
    let index = h.plans.len();
    let job = JobId(1 + index as u64);
    // Simulate an already charged registry entry at the predicted identity.
    // This is a direct identity-conflict negative, not a native dispatch.
    let mut charged = h.plans[0].clone();
    charged.kind = OpeningStepKind::Produce;
    charged.definition = "armrock".into();
    h.plans.push(charged);
    h.record_strategic_dispatch(&s, index, job).unwrap();
    h.plans.pop();
    let len = h.plans.len();
    assert!(
        h.append_capability_work(&s).unwrap().is_empty(),
        "conflicting predicted id must be refused before append"
    );
    assert_eq!(h.plans.len(), len);
}
