use ach_core::*;
fn proposal(id: u64) -> CommandProposal {
    CommandProposal {
        id: ProposalId(id),
        owner: ControllerId(10),
        epoch: 1,
        mission: None,
        valid_until: Tick(90),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(20.0, 20.0)),
            target: None,
            pursuit: false,
        },
    }
}
#[test]
fn rejected_command_retries_but_acknowledged_equivalent_is_suppressed() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut s = Scheduler::default();
    s.submit(proposal(1));
    assert_eq!(s.drain(Tick(0), &r).len(), 1);
    s.acknowledge(CommandResult {
        proposal: ProposalId(1),
        accepted: false,
        reason: None,
    })
    .unwrap();
    s.submit(proposal(2));
    assert_eq!(s.drain(Tick(1), &r).len(), 1);
    s.acknowledge(CommandResult {
        proposal: ProposalId(2),
        accepted: true,
        reason: None,
    })
    .unwrap();
    s.submit(proposal(3));
    assert!(s.drain(Tick(2), &r).is_empty());
}
#[test]
fn stale_owner_and_expired_proposals_do_not_issue() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let old = r.token(UnitId(1)).unwrap();
    r.transfer(UnitId(1), old, ControllerId(11), Tick(1))
        .unwrap();
    let mut s = Scheduler::default();
    s.submit(proposal(1));
    assert!(s.drain(Tick(2), &r).is_empty());
    let mut p = proposal(2);
    p.owner = ControllerId(11);
    p.epoch = 2;
    s.submit(p);
    assert!(s.drain(Tick(90), &r).is_empty());
}

#[test]
fn hard_region_is_enforced_at_the_command_boundary() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut s = Scheduler::default();
    let key = MissionKey {
        id: MissionId(1),
        revision: 1,
    };
    s.set_mission(Some(key));
    s.set_region(Some(Region {
        center: Point2::new(100.0, 100.0),
        radius: 10.0,
    }));
    let mut p = proposal(1);
    p.mission = Some(key);
    s.submit(p);
    assert!(s.drain(Tick(0), &r).is_empty());
}

#[test]
fn unqualified_pursuit_never_leaves_the_scheduler() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut s = Scheduler::default();
    let mut p = proposal(1);
    if let CoreCommand::CombatIntent { pursuit, .. } = &mut p.command {
        *pursuit = true;
    }
    s.submit(p);
    assert!(s.drain(Tick(0), &r).is_empty());
}
