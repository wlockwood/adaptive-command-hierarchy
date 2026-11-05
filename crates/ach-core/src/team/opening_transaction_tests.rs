use super::*;
use serde_json::{Value, json};

fn snapshot() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(100., 100.));
    for (id, role) in [
        (1, UnitRole::Builder),
        (2, UnitRole::Combat),
        (3, UnitRole::Combat),
        (4, UnitRole::Combat),
    ] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: format!("{role:?}"),
            position: Point2::new(40., 40.),
            health: 100.,
            max_health: 100.,
            active: true,
            role,
            range: 20.,
            speed: 10.,
        });
    }
    s
}
fn spec(id: u64, members: Vec<UnitId>) -> PlatoonSpec {
    let region = Region {
        center: Point2::new(50., 50.),
        radius: 70.,
    };
    PlatoonSpec {
        id: PlatoonId(id),
        members,
        priority: 2,
        objective_region: region,
        assembly_region: Region {
            center: Point2::new(60., 60.),
            radius: 10.,
        },
        desired_combat_value: 100.,
        settings: BotConfig {
            mission: MissionKind::Hold,
            target: None,
            region,
            rally: Point2::new(40., 40.),
            deadline: Tick(90),
            expires: Tick(100),
            initial_squad_size: 1,
            budget: ResourceAmount::default(),
            ..Default::default()
        },
    }
}
fn fixture() -> (TeamRuntime, ActorSnapshot) {
    let s = snapshot();
    let mut team = TeamRuntime::new_opening(TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![],
        reserve_region: Region {
            center: Point2::new(20., 20.),
            radius: 10.,
        },
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    })
    .unwrap();
    team.step(&s, &AdapterFeedback::default()).unwrap();
    // Preserve an existing real context, unrelated reset/arrival and history.
    team.add_opening_platoon(spec(5, vec![UnitId(4)]), &s)
        .unwrap();
    team.roster
        .register_construction(ConstructionId(77), JobId(8), 1)
        .unwrap();
    team.roster
        .register_build_priority_assignment(UnitId(1), ConstructionId(77), 1)
        .unwrap();
    (team, s)
}
fn state(t: &TeamRuntime) -> Value {
    let resets: Vec<_> = t
        .pending_resets
        .iter()
        .map(|(u, r)| {
            json!([
                u,
                r.token.owner,
                r.token.epoch,
                r.deadline,
                r.sent,
                r.canceled,
                r.cleared,
                r.failed,
                r.reported
            ])
        })
        .collect();
    let arrivals: Vec<_> = t
        .arrivals
        .iter()
        .map(|(u, a)| json!([u, a.platoon, a.region, a.estimated_tick, a.late_reported]))
        .collect();
    let contexts: Vec<_> = t
        .contexts
        .iter()
        .map(|(id, c)| {
            json!([
                id,
                c.spec,
                c.worker.mission(),
                c.worker.status(),
                c.worker.status_reason(),
                c.groups,
                c.owners,
                c.scout_owner,
                c.worker.formation_profile()
            ])
        })
        .collect();
    json!({"config":t.config,"roster":format!("{:?}",t.roster),"assignments":format!("{:?}",t.assignments),
        "controller_ids":format!("{:?}",t.identities),"proposal_ids":format!("{:?}",t.proposals),"next_mission":t.next_opening_mission,
        "contexts":contexts,"resets":resets,"arrivals":arrivals,"inflight":t.inflight,"reset_inflight":t.reset_inflight,
        "retired_ids":t.retired_opening_ids,"retired_missions":t.retired_opening_missions,"closures":t.opening_closures,
        "pending_closures":t.pending_opening_closures,"priorities":t.opening_allocation_priorities,"requests":t.request_times,
        "last_tick":t.last_tick,"identity":t.identity,"history_cursor":t.history_cursor,"reserve_owner":t.reserve_owner,
        "formation_profile":t.formation_profile(),"opening":t.opening})
}

#[test]
fn expired_worker_order_leaves_all_ownership_contexts_and_counters_unchanged() {
    let (mut team, s) = fixture();
    let before = state(&team);
    let mut candidate = spec(10, vec![UnitId(3), UnitId(2)]);
    candidate.settings.deadline = Tick(9);
    candidate.settings.expires = Tick(9);
    assert_eq!(
        team.add_opening_platoon(candidate, &s),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(state(&team), before);
}
#[test]
fn allocator_exhaustion_during_context_creation_changes_nothing() {
    let (mut team, s) = fixture();
    team.identities = ControllerIds::new(u64::MAX).unwrap();
    let before = state(&team);
    assert_eq!(
        team.add_opening_platoon(spec(10, vec![UnitId(3), UnitId(2)]), &s),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(state(&team), before);
}
#[test]
fn later_member_allocator_failure_does_not_commit_first_member_or_context() {
    let (mut team, s) = fixture();
    team.identities = ControllerIds::new(u64::MAX - 2).unwrap();
    let before = state(&team);
    assert_eq!(
        team.add_opening_platoon(spec(10, vec![UnitId(3), UnitId(2)]), &s),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(state(&team), before);
}
#[test]
fn later_member_binding_failure_is_atomic_too() {
    let (mut team, s) = fixture();
    team.identities = ControllerIds::new(2000).unwrap();
    team.assignments
        .bind_controller(ControllerId(2003), Some(PlatoonId(5)))
        .unwrap();
    let before = state(&team);
    assert_eq!(
        team.add_opening_platoon(spec(10, vec![UnitId(3), UnitId(2)]), &s),
        Err(CoreError::Duplicate)
    );
    assert_eq!(state(&team), before);
}
#[test]
fn mission_allocator_exhaustion_also_changes_nothing() {
    let (mut team, s) = fixture();
    team.next_opening_mission = u64::MAX;
    let before = state(&team);
    assert_eq!(
        team.add_opening_platoon(spec(10, vec![UnitId(3), UnitId(2)]), &s),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(state(&team), before);
}
#[test]
fn success_matches_legacy_ids_order_epochs_reset_commands_and_native_acks() {
    let (mut actual, mut s) = fixture();
    let (mut legacy, _) = fixture();
    let candidate = spec(10, vec![UnitId(3), UnitId(2)]);
    actual.add_opening_platoon(candidate.clone(), &s).unwrap();
    legacy_add(&mut legacy, candidate, &s).unwrap();
    assert_eq!(state(&actual), state(&legacy));
    assert_eq!(
        actual.contexts[&PlatoonId(10)].groups[&SquadId(1)],
        vec![UnitId(3)]
    );
    assert_eq!(
        actual.contexts[&PlatoonId(10)].groups[&SquadId(2)],
        vec![UnitId(2)]
    );
    assert_eq!(actual.roster.token(UnitId(3)).unwrap().epoch, 2);
    s.tick = Tick(11);
    let a = actual.step(&s, &AdapterFeedback::default()).unwrap();
    let b = legacy.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
    let resets: Vec<_> = a
        .commands
        .iter()
        .filter(|p| {
            matches!(
                p.command,
                CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
            )
        })
        .collect();
    for unit in [UnitId(2), UnitId(3)] {
        assert!(!actual.opening_member_ready(unit));
        assert_eq!(
            resets.iter().filter(|p| p.command.unit() == unit).count(),
            2
        );
    }
    let feedback = AdapterFeedback {
        commands: resets
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(12);
    let a = actual.step(&s, &feedback).unwrap();
    let b = legacy.step(&s, &feedback).unwrap();
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
    assert!(actual.opening_member_ready(UnitId(2)));
    assert!(actual.opening_member_ready(UnitId(3)));
}

#[test]
fn dropping_a_fully_prepared_capsule_has_no_side_effects() {
    let (mut team, s) = fixture();
    let before = state(&team);
    let prepared = team
        .prepare_opening_platoon(spec(10, vec![UnitId(3), UnitId(2)]), &s)
        .unwrap();
    drop(prepared);
    assert_eq!(state(&team), before);
}
#[test]
fn explicit_prepare_commit_matches_wrapper_including_empty_context() {
    for members in [vec![], vec![UnitId(3), UnitId(2)]] {
        let (mut team, s) = fixture();
        let (mut wrapped, _) = fixture();
        let candidate = spec(10, members);
        team.prepare_opening_platoon(candidate.clone(), &s)
            .unwrap()
            .commit();
        wrapped.add_opening_platoon(candidate, &s).unwrap();
        assert_eq!(state(&team), state(&wrapped));
    }
}

fn legacy_add(
    team: &mut TeamRuntime,
    spec: PlatoonSpec,
    snapshot: &ActorSnapshot,
) -> Result<(), CoreError> {
    team.opening_snapshot(snapshot)?;
    if team.contexts.contains_key(&spec.id) || team.retired_opening_ids.contains(&spec.id) {
        return Err(CoreError::Duplicate);
    }
    if team.contexts.len() >= 32 {
        return Err(CoreError::InvalidInput);
    }
    let mut candidate = team.config.clone();
    candidate.platoons.push(spec.clone());
    candidate.validate_opening()?;
    validate_target(&spec, snapshot)?;
    for unit in &spec.members {
        if team.assignments.assignment(*unit) != Some(None)
            || team.pending_resets.contains_key(unit)
            || snapshot
                .own(*unit)
                .is_none_or(|u| !u.active || u.health <= 0. || u.role != UnitRole::Combat)
        {
            return Err(CoreError::AuthorityViolation);
        }
        let token = team.roster.token(*unit).ok_or(CoreError::Missing)?;
        if Some(token.owner) != team.reserve_owner {
            return Err(CoreError::NotOwner);
        }
        token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?;
    }
    let mission = MissionId(team.next_opening_mission);
    let next = team
        .next_opening_mission
        .checked_add(1)
        .ok_or(CoreError::InvalidInput)?;
    // Construct the context without inserting already-enrolled reserves a
    // second time. Transfer them below through the qualified epoch pipeline.
    let members = spec.members.clone();
    let mut empty = spec.clone();
    empty.members.clear();
    let mut context = PlatoonRuntime::new(
        empty,
        mission,
        &mut team.identities,
        &mut team.assignments,
        &mut team.roster,
        snapshot,
        true,
    )?;
    context.worker.enable_opening_wait_for_reserves()?;
    context.spec = spec;
    let id = context.spec.id;
    team.contexts.insert(id, context);
    team.config = candidate;
    team.config.platoons.sort_by_key(|p| p.id);
    team.next_opening_mission = next;
    for unit in members {
        team.transfer_reserve(unit, id, snapshot.tick)?;
    }
    Ok(())
}
