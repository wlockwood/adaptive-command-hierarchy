use ach_core::{build_priority::*, opening::ConstructionId, *};

fn candidate(builder: u64, project: u64) -> BuildPriorityCandidate {
    BuildPriorityCandidate { builder: UnitId(builder), project: ConstructionId(project), urgency: 1, owned: true,
        live: true, safe: true, current_assignment: true, status: BuildPriorityProjectStatus::Active, progress: 0.1 }
}

#[test]
fn priority_is_limited_to_one_project_and_two_builders_without_renewal() {
    let mut policy = TemporaryBuildPriority::default();
    let facts = vec![candidate(1, 10), candidate(2, 10), candidate(3, 10), candidate(4, 20)];
    let changes = policy.reconcile(Tick(0), &facts);
    assert_eq!(changes.len(), 2);
    assert!(changes.iter().all(|c| c.high && c.project == ConstructionId(10) && c.expires == Tick(900)));
    let mut progressing = facts;
    for tick in (30..900).step_by(30) {
        for fact in &mut progressing { fact.progress += 0.001; }
        assert!(policy.reconcile(Tick(tick), &progressing).is_empty());
    }
    let cleared = policy.reconcile(Tick(900), &progressing);
    assert_eq!(cleared.len(), 2);
    assert!(cleared.iter().all(|c| !c.high && c.reason == BuildPriorityReason::Expired));
    assert!(policy.reconcile(Tick(1199), &progressing).is_empty());
    assert_eq!(policy.reconcile(Tick(1200), &progressing).len(), 2);
}

#[test]
fn stalled_work_reverts_and_team_cooldown_prevents_priority_rotation() {
    let mut policy = TemporaryBuildPriority::default();
    let facts = vec![candidate(1, 10), candidate(2, 20)];
    assert_eq!(policy.reconcile(Tick(0), &facts).len(), 1);
    assert!(policy.reconcile(Tick(89), &facts).is_empty());
    let changes = policy.reconcile(Tick(90), &facts);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].reason, BuildPriorityReason::Stalled);
    assert!(!changes[0].high);
    assert!(policy.reconcile(Tick(389), &[candidate(2, 20)]).is_empty());
    assert!(policy.reconcile(Tick(390), &[candidate(2, 20)])[0].high);
}

#[test]
fn every_terminal_or_unsafe_fact_clears_the_old_project_lease() {
    for reason in [BuildPriorityReason::Complete, BuildPriorityReason::Canceled, BuildPriorityReason::Lost,
        BuildPriorityReason::NewAssignment, BuildPriorityReason::Unsafe] {
        let mut policy = TemporaryBuildPriority::default();
        let mut fact = candidate(1, 10);
        policy.reconcile(Tick(0), &[fact.clone()]);
        match reason {
            BuildPriorityReason::Complete => fact.status = BuildPriorityProjectStatus::Complete,
            BuildPriorityReason::Canceled => fact.status = BuildPriorityProjectStatus::Canceled,
            BuildPriorityReason::Lost => fact.live = false,
            BuildPriorityReason::NewAssignment => fact.project = ConstructionId(20),
            BuildPriorityReason::Unsafe => fact.safe = false,
            _ => unreachable!(),
        }
        let changes = policy.reconcile(Tick(1), &[fact]);
        assert_eq!(changes.len(), 1, "{reason:?}");
        assert_eq!(changes[0].reason, reason);
        assert_eq!(changes[0].project, ConstructionId(10));
        assert!(!changes[0].high);
    }
}

#[test]
fn unknown_unowned_unsafe_or_nonfinite_candidates_cannot_be_promoted() {
    let mut policy = TemporaryBuildPriority::default();
    let mut facts: Vec<_> = (1..=5).map(|b| candidate(b, 10)).collect();
    facts[0].owned = false; facts[1].live = false; facts[2].safe = false;
    facts[3].current_assignment = false; facts[4].progress = f64::NAN;
    assert!(policy.reconcile(Tick(0), &facts).is_empty());
    assert_eq!(policy.reconcile(Tick(1), &[candidate(1, 10)]).len(), 1);
    assert_eq!(policy.reconcile(Tick(2), &[])[0].reason, BuildPriorityReason::Lost);
}

#[test]
fn urgency_beats_input_order_and_late_helpers_share_the_original_deadline() {
    let mut policy = TemporaryBuildPriority::default();
    let mut important = candidate(2, 20); important.urgency = 9;
    let mut ordinary = candidate(3, 30); ordinary.urgency = 0;
    let changes = policy.reconcile(Tick(10), &[ordinary, candidate(1, 10), important.clone()]);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].project, ConstructionId(20));
    important.progress = 0.2;
    let changes = policy.reconcile(Tick(20), &[candidate(4, 20), important.clone()]);
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].expires, Tick(910));
    assert!(policy.reconcile(Tick(19), &[]).is_empty());
    assert!(policy.reconcile(Tick(20), &[]).is_empty());
    assert!(policy.reconcile(Tick(21), &[candidate(4,20), important]).is_empty());
}

#[test]
fn priority_command_needs_owned_project_current_actor_epoch_and_assignment() {
    let mut roster = Roster::default();
    roster.insert(UnitId(1), ControllerId(3), UnitRole::Builder).unwrap();
    roster.insert(UnitId(2), ControllerId(3), UnitRole::Builder).unwrap();
    roster.register_construction(ConstructionId(10), JobId(7), 1).unwrap();
    let mut proposal = CommandProposal { id: ProposalId(1), owner: ControllerId(3), epoch: 1,
        mission: None, valid_until: Tick(10), command: CoreCommand::SetBuildPriority {
            builder: UnitId(1), project: ConstructionId(10), high: true, expires: Tick(900) } };
    assert!(roster.authorize(&proposal).is_err());
    roster.register_build_priority_assignment(UnitId(1), ConstructionId(10), 1).unwrap();
    assert_eq!(roster.authorize(&proposal), Ok(()));
    proposal.command = CoreCommand::SetBuildPriority { builder: UnitId(2), project: ConstructionId(10), high: true, expires: Tick(900) };
    assert!(roster.authorize(&proposal).is_err());
    proposal.command = CoreCommand::SetBuildPriority { builder: UnitId(1), project: ConstructionId(10), high: true, expires: Tick(900) };
    proposal.epoch = 2;
    assert!(roster.authorize(&proposal).is_err());
    proposal.epoch = 1;
    roster.forget_construction(ConstructionId(10));
    assert!(roster.authorize(&proposal).is_err());
}
