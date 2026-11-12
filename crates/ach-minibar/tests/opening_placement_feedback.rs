use ach_core::opening::ConstructionState;
use ach_core::{CommandResult, JobId, ProposalId, Tick, UnitId};
use ach_minibar::opening::{ConstructionSubmission, OpeningBridge};
use minibar::{EntityId, WorldEvent};

fn bridge(side: u8) -> OpeningBridge {
    let mut bridge = OpeningBridge::new(side).unwrap();
    bridge
        .register(ConstructionSubmission {
            job: JobId(7),
            builder: UnitId(3),
            definition: "armmex".into(),
            deadline: Tick(100),
            proposal: ProposalId(17),
            sequence: 27,
            tick: Tick(0),
        })
        .unwrap();
    bridge
}

fn refusal(proposal: u64, reason: Option<&str>) -> CommandResult {
    CommandResult {
        proposal: ProposalId(proposal),
        accepted: false,
        reason: reason.map(str::to_owned),
    }
}

#[test]
fn only_exact_owned_placement_refusal_produces_evidence() {
    for reason in [
        None,
        Some("target_unavailable"),
        Some("InvalidTarget"),
        Some("TargetNotObserved"),
        Some("construction_unavailable: blocker"),
        Some("construction_unavailable"),
    ] {
        let mut bridge = bridge(0);
        bridge
            .capture_command_feedback(Tick(1), &[refusal(17, reason)])
            .unwrap();
        assert_eq!(
            bridge.job(JobId(7)).unwrap().state(),
            ConstructionState::Rejected
        );
        assert!(!bridge.builder_busy(UnitId(3)));
        assert_eq!(
            bridge.placement_rejection_tick(JobId(7)),
            (reason == Some("construction_unavailable")).then_some(Tick(1)),
        );
    }
}

#[test]
fn foreign_unknown_and_accepted_feedback_cannot_create_placement_evidence() {
    let mut own = bridge(0);
    let mut foreign = OpeningBridge::new(1).unwrap();
    let feedback = refusal(17, Some("construction_unavailable"));
    // Proposal 17 belongs exclusively to the side-0 bridge.
    foreign
        .capture_command_feedback(Tick(1), &[feedback])
        .unwrap();
    own.capture_command_feedback(Tick(1), &[refusal(999, Some("construction_unavailable"))])
        .unwrap();
    own.capture_command_feedback(
        Tick(1),
        &[CommandResult {
            proposal: ProposalId(17),
            accepted: true,
            reason: Some("construction_unavailable".into()),
        }],
    )
    .unwrap();
    assert_eq!(
        own.job(JobId(7)).unwrap().state(),
        ConstructionState::Accepted
    );
    assert_eq!(own.placement_rejection_tick(JobId(7)), None);
    assert_eq!(foreign.placement_rejection_tick(JobId(7)), None);
    assert!(foreign.jobs().next().is_none());
}

#[test]
fn duplicate_feedback_is_idempotent_and_conflict_cannot_reclassify_rejection() {
    let mut bridge = bridge(0);
    let feedback = refusal(17, Some("target_unavailable"));
    bridge
        .capture_command_feedback(Tick(1), std::slice::from_ref(&feedback))
        .unwrap();
    let events = bridge.drain_events();
    bridge
        .capture_command_feedback(Tick(2), &[feedback])
        .unwrap();
    assert!(bridge.drain_events().is_empty());
    assert_eq!(events.len(), 2); // Dispatched and the single rejection.
    assert!(
        bridge
            .capture_command_feedback(Tick(2), &[refusal(17, Some("construction_unavailable"))],)
            .is_err()
    );
    assert_eq!(bridge.placement_rejection_tick(JobId(7)), None);
}

#[test]
fn missing_native_project_receipt_rejects_without_placement_evidence() {
    let mut bridge = bridge(0);
    bridge
        .ingest(
            Tick(1),
            &[WorldEvent::BuildExecuted {
                side: 0,
                sequence: 27,
                builder: EntityId::from_raw(3),
                project_id: None,
            }],
        )
        .unwrap();
    assert_eq!(
        bridge.job(JobId(7)).unwrap().state(),
        ConstructionState::Rejected
    );
    assert_eq!(bridge.placement_rejection_tick(JobId(7)), None);
}

#[test]
fn invalid_lifecycle_feedback_does_not_publish_placement_evidence() {
    let mut bridge = bridge(0);
    bridge
        .ingest(
            Tick(1),
            &[WorldEvent::BuildExecuted {
                side: 0,
                sequence: 27,
                builder: EntityId::from_raw(3),
                project_id: Some(9),
            }],
        )
        .unwrap();
    assert!(
        bridge
            .capture_command_feedback(Tick(2), &[refusal(17, Some("construction_unavailable"))],)
            .is_err()
    );
    assert_eq!(
        bridge.job(JobId(7)).unwrap().state(),
        ConstructionState::Ordered
    );
    assert_eq!(bridge.placement_rejection_tick(JobId(7)), None);
}
