use super::*;
fn cancel(id: u64, unit: u64) -> CommandProposal {
    CommandProposal {
        id: ProposalId(id),
        owner: ControllerId(11),
        epoch: 1,
        mission: None,
        valid_until: Tick(1800),
        command: CoreCommand::CancelOrders { unit: UnitId(unit) },
    }
}
#[test]
fn accepted_cancel66_cannot_permanently_suppress_the_new_real_pair_hold() {
    let mut scheduler = Scheduler::default();
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
        .unwrap();
    scheduler.submit(cancel(66, 1));
    assert_eq!(scheduler.drain(Tick(66), &roster).len(), 1);
    scheduler
        .acknowledge(CommandResult {
            proposal: ProposalId(66),
            accepted: true,
            reason: None,
        })
        .unwrap();
    scheduler.forget_primary_cache(&BTreeSet::from([UnitId(1)]));
    scheduler.submit(cancel(246, 1));
    let out = scheduler.drain(Tick(246), &roster);
    assert_eq!(
        out,
        vec![cancel(246, 1)],
        "a new actual hold barrier cannot be satisfied by the cached old Cancel66/ACK67"
    );
}

#[test]
fn old_inflight_cancel_late_ack_cannot_count_as_new_hold_or_restore_cache() {
    let mut scheduler = Scheduler::default();
    let mut roster = Roster::default();
    for id in [1, 2] {
        roster
            .insert(UnitId(id), ControllerId(11), UnitRole::Combat)
            .unwrap();
    }
    scheduler.submit(cancel(66, 1));
    scheduler.submit(cancel(67, 2));
    assert_eq!(scheduler.drain(Tick(66), &roster).len(), 2);
    scheduler.forget_primary_cache(&BTreeSet::from([UnitId(1)]));
    assert!(
        scheduler.inflight.contains_key(&ProposalId(66)),
        "old actual ACK bookkeeping is retained"
    );
    scheduler.submit(cancel(246, 1));
    scheduler.submit(cancel(247, 2));
    assert_eq!(
        scheduler.drain(Tick(246), &roster),
        vec![cancel(246, 1)],
        "only paired unit's old Primary cache is invalidated"
    );
    scheduler
        .acknowledge(CommandResult {
            proposal: ProposalId(66),
            accepted: true,
            reason: None,
        })
        .unwrap();
    assert!(!scheduler.last.contains_key(&(UnitId(1), Channel::Primary)));
    assert!(scheduler.inflight.contains_key(&ProposalId(246)));
    assert!(scheduler.invalidated_primary.is_empty());
    scheduler
        .acknowledge(CommandResult {
            proposal: ProposalId(246),
            accepted: true,
            reason: None,
        })
        .unwrap();
    assert_eq!(
        scheduler.last[&(UnitId(1), Channel::Primary)].id,
        ProposalId(246)
    );
    scheduler.submit(cancel(248, 1));
    assert!(
        scheduler.drain(Tick(248), &roster).is_empty(),
        "one reset does not disable ordinary duplicate suppression"
    );
}
