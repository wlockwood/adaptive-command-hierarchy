use super::*;

fn assert_index(scheduler: &Scheduler) {
    let mut indexed = BTreeSet::new();
    for ((unit, channel), ids) in &scheduler.inflight_by_key {
        assert!(!ids.is_empty(), "empty index buckets must be removed");
        for id in ids {
            assert!(
                indexed.insert(*id),
                "a proposal belongs to exactly one bucket"
            );
            let p = scheduler
                .inflight
                .get(id)
                .expect("index contains a dangling proposal");
            assert_eq!(p.command.unit(), *unit);
            assert_eq!(
                matches!(p.command, CoreCommand::SetFireTarget { .. }),
                *channel == Channel::FireTarget
            );
        }
    }
    assert_eq!(
        indexed.len(),
        scheduler.inflight.len(),
        "every inflight proposal must be indexed"
    );
}

fn roster() -> Roster {
    let mut roster = Roster::default();
    for unit in [1, 2] {
        roster
            .insert(UnitId(unit), ControllerId(11), UnitRole::Combat)
            .unwrap();
    }
    roster
}

fn proposal(id: u64, command: CoreCommand) -> CommandProposal {
    CommandProposal {
        id: ProposalId(id),
        owner: ControllerId(11),
        epoch: 1,
        mission: None,
        valid_until: Tick(100),
        command,
    }
}

fn movement(id: u64, unit: u64, x: f32) -> CommandProposal {
    proposal(
        id,
        CoreCommand::CombatIntent {
            unit: UnitId(unit),
            destination: Some(Point2::new(x, 0.)),
            target: None,
            pursuit: false,
        },
    )
}

fn fire(id: u64, unit: u64, target: Option<u64>) -> CommandProposal {
    proposal(
        id,
        CoreCommand::SetFireTarget {
            unit: UnitId(unit),
            target: target.map(UnitId),
        },
    )
}

fn cancel(id: u64) -> CommandProposal {
    proposal(id, CoreCommand::CancelOrders { unit: UnitId(1) })
}

fn ack(scheduler: &mut Scheduler, id: u64, accepted: bool) {
    scheduler
        .acknowledge(CommandResult {
            proposal: ProposalId(id),
            accepted,
            reason: None,
        })
        .unwrap();
    assert_index(scheduler);
}

#[test]
fn primary_keeps_older_equivalents_while_fire_uses_latest_transition_per_unit() {
    let roster = roster();
    let mut scheduler = Scheduler::default();
    for p in [
        fire(7, 2, None),
        fire(5, 1, None),
        movement(3, 2, 0.),
        movement(2, 1, 20.),
        fire(4, 1, Some(90)),
        movement(1, 1, 0.),
    ] {
        scheduler.submit(p);
    }
    let ids = scheduler
        .drain(Tick(0), &roster)
        .iter()
        .map(|p| p.id)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        vec![
            ProposalId(1),
            ProposalId(2),
            ProposalId(3),
            ProposalId(4),
            ProposalId(5),
            ProposalId(7)
        ]
    );
    assert_index(&scheduler);
    scheduler.submit(movement(8, 1, 4.));
    scheduler.submit(fire(9, 1, Some(90)));
    scheduler.submit(fire(10, 2, None));
    assert_eq!(
        scheduler.drain(Tick(1), &roster),
        vec![fire(9, 1, Some(90))]
    );
    assert_eq!(scheduler.suppressed, 2);
    assert_index(&scheduler);
}

#[test]
fn reused_proposal_id_moves_inflight_membership_between_units_and_channels() {
    let roster = roster();
    let mut scheduler = Scheduler::default();
    scheduler.submit(movement(1, 1, 0.));
    assert_eq!(scheduler.drain(Tick(0), &roster).len(), 1);
    assert_index(&scheduler);
    scheduler.submit(fire(1, 2, Some(90)));
    assert_eq!(scheduler.drain(Tick(1), &roster).len(), 1);
    assert_index(&scheduler);
    scheduler.submit(movement(2, 1, 0.));
    scheduler.submit(fire(3, 2, Some(90)));
    assert_eq!(scheduler.drain(Tick(2), &roster), vec![movement(2, 1, 0.)]);
    assert_index(&scheduler);
    ack(&mut scheduler, 1, false);
    scheduler.submit(fire(4, 2, Some(90)));
    assert_eq!(
        scheduler.drain(Tick(3), &roster),
        vec![fire(4, 2, Some(90))]
    );
    assert_index(&scheduler);
}

#[test]
fn invalidation_retains_receipts_and_late_rejections_cannot_clear_fresh_delivery() {
    let roster = roster();
    let first_mission = MissionKey {
        id: MissionId(1),
        revision: 1,
    };
    let next_mission = MissionKey {
        id: MissionId(1),
        revision: 2,
    };
    for accepted in [false, true] {
        let mut scheduler = Scheduler::default();
        scheduler.set_mission(Some(first_mission));
        let mut first_fire = fire(1, 1, Some(90));
        first_fire.mission = Some(first_mission);
        scheduler.submit(first_fire);
        scheduler.submit(movement(2, 1, 0.));
        assert_eq!(scheduler.drain(Tick(0), &roster).len(), 2);
        scheduler.set_mission(Some(next_mission));
        scheduler.forget_primary_cache(&BTreeSet::from([UnitId(1)]));
        assert_eq!(
            scheduler.inflight.len(),
            2,
            "invalidation must retain late ACK bookkeeping"
        );
        assert_index(&scheduler);
        let mut next_fire = fire(3, 1, Some(90));
        next_fire.mission = Some(next_mission);
        scheduler.submit(next_fire.clone());
        scheduler.submit(movement(4, 1, 0.));
        assert_eq!(scheduler.drain(Tick(1), &roster).len(), 2);
        assert_index(&scheduler);
        ack(&mut scheduler, 3, true);
        ack(&mut scheduler, 4, true);
        ack(&mut scheduler, 1, accepted);
        ack(&mut scheduler, 2, accepted);
        next_fire.id = ProposalId(5);
        scheduler.submit(next_fire);
        scheduler.submit(movement(6, 1, 0.));
        assert!(scheduler.drain(Tick(2), &roster).is_empty());
        assert!(scheduler.inflight.is_empty());
        assert_index(&scheduler);
    }
}

#[test]
fn pruning_is_strictly_after_grace_and_rejected_receipts_allow_retry() {
    let roster = roster();
    let mut scheduler = Scheduler::default();
    let mission = MissionKey {
        id: MissionId(1),
        revision: 1,
    };
    scheduler.set_mission(Some(mission));
    let mut old_fire = fire(1, 1, Some(90));
    old_fire.mission = Some(mission);
    scheduler.submit(old_fire);
    scheduler.submit(movement(2, 2, 0.));
    assert_eq!(scheduler.drain(Tick(0), &roster).len(), 2);
    scheduler.set_mission(None);
    let boundary = 100 + INFLIGHT_GRACE_TICKS;
    let mut retry = movement(3, 2, 0.);
    retry.valid_until = Tick(boundary + 100);
    scheduler.submit(retry.clone());
    assert!(scheduler.drain(Tick(boundary), &roster).is_empty());
    assert_eq!(scheduler.inflight.len(), 2);
    assert_eq!(scheduler.invalidated_fire, BTreeSet::from([ProposalId(1)]));
    assert_index(&scheduler);
    scheduler.forget_primary_cache(&BTreeSet::from([UnitId(2)]));
    assert_eq!(
        scheduler.invalidated_primary,
        BTreeSet::from([ProposalId(2)])
    );
    scheduler.submit(retry.clone());
    assert_eq!(
        scheduler.drain(Tick(boundary + 1), &roster),
        vec![retry.clone()]
    );
    assert_index(&scheduler);
    assert!(scheduler.invalidated_fire.is_empty());
    assert!(scheduler.invalidated_primary.is_empty());
    assert_eq!(
        scheduler.acknowledge(CommandResult {
            proposal: ProposalId(1),
            accepted: true,
            reason: None
        }),
        Err(CoreError::Missing)
    );
    assert_index(&scheduler);
    ack(&mut scheduler, 3, false);
    retry.id = ProposalId(4);
    scheduler.submit(retry.clone());
    assert_eq!(scheduler.drain(Tick(boundary + 2), &roster), vec![retry]);
    assert_index(&scheduler);
}

#[test]
fn paired_cancel_supersedes_only_the_latest_matching_inflight_move() {
    let roster = roster();
    for newer_move in [false, true] {
        for late_accepted in [false, true] {
            let mut scheduler = Scheduler::default();
            scheduler.submit(cancel(1));
            scheduler.drain(Tick(0), &roster);
            ack(&mut scheduler, 1, true);
            scheduler.submit(movement(2, 1, 20.));
            scheduler.submit(fire(30, 2, Some(90)));
            assert_eq!(scheduler.drain(Tick(1), &roster).len(), 2);
            if !newer_move {
                ack(&mut scheduler, 2, true);
                scheduler.submit(cancel(3));
                assert_eq!(scheduler.drain(Tick(1), &roster), vec![cancel(3)]);
                ack(&mut scheduler, 3, true);
            }
            scheduler.mark_paired_cancel_delivery(BTreeSet::from([ProposalId(4)]));
            scheduler.submit(cancel(4));
            let output = scheduler.drain(Tick(2), &roster);
            assert_index(&scheduler);
            if newer_move {
                assert_eq!(output, vec![cancel(4)]);
                ack(&mut scheduler, 4, true);
                ack(&mut scheduler, 2, late_accepted);
                scheduler.submit(cancel(5));
                assert!(
                    scheduler.drain(Tick(3), &roster).is_empty(),
                    "late move ACK must preserve the new cancel cache"
                );
            } else {
                assert!(
                    output.is_empty(),
                    "latest accepted cancel preserves ordinary Primary suppression"
                );
            }
        }
    }
}
