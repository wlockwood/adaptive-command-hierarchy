use ach_core::*;
use ach_minibar::opening::{OpeningTraceState, retain_opening_decision};
fn record() -> DecisionRecord {
    DecisionRecord {
        schema_version: 1,
        tick: Tick(7),
        side: 0,
        mission: None,
        reports: vec![],
        squads: vec![],
        events: vec![],
        proposed: 0,
        suppressed: 0,
        issued: vec![],
        deferred: vec![],
        feedback: Default::default(),
        order_acks: vec![],
        closures: vec![],
        ownership: vec![OwnershipRecord {
            unit: UnitId(1),
            owner: ControllerId(3),
            epoch: 1,
        }],
        team: None,
    }
}
#[test]
fn quiet_records_thin_but_commands_feedback_events_and_ownership_do_not() {
    let mut r = record();
    let ownership = r.ownership.clone();
    assert!(retain_opening_decision(&r, &[]));
    assert!(!retain_opening_decision(&r, &ownership));
    r.tick = Tick(30);
    assert!(retain_opening_decision(&r, &ownership));
    r.tick = Tick(7);
    r.events.push(DecisionEvent {
        tier: Tier::Platoon,
        event: "mission_report".into(),
        mission: None,
        unit: None,
        detail: "unchanged heartbeat".into(),
    });
    assert!(!retain_opening_decision(&r, &ownership));
    r.events[0].event = "scout_action".into();
    assert!(retain_opening_decision(&r, &ownership));
    r.events.clear();
    r.feedback.commands.push(CommandResult {
        proposal: ProposalId(3),
        accepted: true,
        reason: None,
    });
    assert!(retain_opening_decision(&r, &ownership));
    r.feedback.commands.clear();
    r.ownership[0].epoch = 2;
    assert!(retain_opening_decision(&r, &ownership));
    r.ownership = ownership.clone();
    r.issued.push(CommandProposal {
        id: ProposalId(4),
        owner: ControllerId(3),
        epoch: 1,
        mission: None,
        valid_until: Tick(50),
        command: CoreCommand::CancelOrders { unit: UnitId(1) },
    });
    assert!(retain_opening_decision(&r, &ownership));
}
#[test]
fn report_state_changes_are_kept_without_retaining_every_progress_heartbeat() {
    let mut trace = OpeningTraceState::default();
    let mut r = record();
    r.reports.push(MissionReport::status(
        MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        MissionStatus::Blocked,
    ));
    assert!(trace.retain(&r));
    r.tick = Tick(8);
    assert!(!trace.retain(&r));
    r.reports[0].progress = 0.5;
    r.tick = Tick(9);
    assert!(!trace.retain(&r));
    r.reports[0].status = MissionStatus::AtRisk;
    r.tick = Tick(10);
    assert!(trace.retain(&r));
    r.tick = Tick(11);
    assert!(!trace.retain(&r));
}

#[test]
fn observer_witness_does_not_force_extra_quiet_decisions() {
    let mut r = record();
    let ownership = r.ownership.clone();
    r.events.push(DecisionEvent {
        tier: Tier::Unit,
        event: "ingress_witness".into(),
        mission: None,
        unit: None,
        detail: "typed passive capture".into(),
    });
    assert!(
        !retain_opening_decision(&r, &ownership),
        "passive ingress capture must preserve quiet record selection"
    );
    r.events.push(DecisionEvent {
        tier: Tier::Operations,
        event: "actual_transfer".into(),
        mission: None,
        unit: None,
        detail: "real authority change".into(),
    });
    assert!(retain_opening_decision(&r, &ownership));
}

#[test]
fn explicit_own_loss_is_always_retained_between_heartbeats() {
    let mut r = record();
    let ownership = r.ownership.clone();
    r.feedback.own_lifecycle.push(OwnLifecycleEvent {
        unit: UnitId(99),
        side: 0,
        tick: r.tick,
        kind: OwnLifecycleKind::Destroyed,
    });
    assert!(retain_opening_decision(&r, &ownership));
}
