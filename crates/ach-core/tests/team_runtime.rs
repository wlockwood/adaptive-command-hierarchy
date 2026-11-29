use ach_core::{team::*, *};
use std::collections::BTreeSet;

fn region(center: Point2, radius: f32) -> Region {
    Region { center, radius }
}
fn unit(id: u64, position: Point2, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: if role == UnitRole::Combat {
            "combat"
        } else {
            "asset"
        }
        .into(),
        position,
        health: 100.,
        max_health: 100.,
        active: true,
        role,
        range: if role == UnitRole::Combat { 150. } else { 0. },
        speed: if role == UnitRole::Combat { 60. } else { 0. },
    }
}
fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024., 1024.));
    s.units = vec![
        unit(1, Point2::new(300., 200.), UnitRole::Combat),
        unit(2, Point2::new(200., 750.), UnitRole::Combat),
        unit(3, Point2::new(200., 500.), UnitRole::Combat),
        unit(10, Point2::new(150., 800.), UnitRole::Structure),
    ];
    for name in ["combat", "asset"] {
        s.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                health: 100.,
                cost: ResourceAmount::new(100., 0.),
                build_time: 10.,
                build_power: 0.,
                speed: if name == "combat" { 60. } else { 0. },
                range: if name == "combat" { 150. } else { 0. },
                damage: if name == "combat" { 10. } else { 0. },
                role: if name == "combat" {
                    UnitRole::Combat
                } else {
                    UnitRole::Structure
                },
                build_options: vec![],
                combat: CombatProfile {
                    radius: 8.,
                    nominal_dps: if name == "combat" { 10. } else { 0. },
                    ..Default::default()
                },
            },
        );
    }
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(850., 200.),
        identity: Some("asset".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s.own_sight_ranges.insert(UnitId(3), 1000.);
    s
}
fn config() -> TeamConfig {
    let authority = region(Point2::new(512., 512.), 800.);
    let settings = |kind, target| BotConfig {
        mission: kind,
        target: Some(UnitId(target)),
        region: authority,
        rally: Point2::new(200., 500.),
        deadline: Tick(240),
        expires: Tick(270),
        budget: ResourceAmount::default(),
        platoon_policy: PlatoonPolicy::Coordinated,
        destruction_evidence: DestructionEvidence::Witnessed,
        ..Default::default()
    };
    TeamConfig {
        schema_version: 1,
        platoons: vec![
            PlatoonSpec {
                id: PlatoonId(1),
                settings: settings(MissionKind::Raid, 99),
                members: vec![UnitId(1)],
                priority: 1,
                objective_region: region(Point2::new(850., 200.), 120.),
                assembly_region: region(Point2::new(550., 200.), 100.),
                desired_combat_value: 100.,
            },
            PlatoonSpec {
                id: PlatoonId(2),
                settings: settings(MissionKind::Defend, 10),
                members: vec![UnitId(2)],
                priority: 2,
                objective_region: region(Point2::new(150., 800.), 120.),
                assembly_region: region(Point2::new(180., 780.), 100.),
                desired_combat_value: 100.,
            },
        ],
        reserve: vec![UnitId(3)],
        reserve_region: region(Point2::new(200., 500.), 150.),
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    }
}

#[test]
fn squad_post_contact_identity_matches_tactical_team_through_contact_and_expiry() {
    use ach_core::squad_policy::{identity_model_with_post_contact_role, identity_model_with_role};

    let mut baseline = config();
    let mut scoped = baseline.clone();
    for p in &mut baseline.platoons {
        p.settings.squad_model = Some(identity_model_with_role().unwrap());
    }
    for p in &mut scoped.platoons {
        p.settings.squad_model = Some(identity_model_with_post_contact_role().unwrap());
    }
    let mut baseline = TeamRuntime::new(baseline).unwrap();
    let mut scoped = TeamRuntime::new(scoped).unwrap();
    for tick in (0..=285).step_by(5) {
        let mut view = snapshot(tick);
        if (30..150).contains(&tick) {
            view.units[0].position = Point2::new(710., 200.);
        }
        view.contacts[0].identity = Some("combat".into());
        let control = baseline.step(&view, &AdapterFeedback::default()).unwrap();
        let learned = scoped.step(&view, &AdapterFeedback::default()).unwrap();
        assert_eq!(control, learned, "tick {tick}");
    }
}

#[test]
fn opening_squad_choice_is_shared_by_team_platoons() {
    use ach_core::squad_policy::{
        OPENING_ROLE_FEATURE_SCHEMA, ROLE_FEATURE_SCHEMA, SquadExecutionTrace,
        identity_model_with_deferred_role, identity_model_with_role,
    };

    let mut config = config();
    let mut actor = identity_model_with_role().unwrap();
    actor.feature_schema = OPENING_ROLE_FEATURE_SCHEMA.into();
    // Charge beats the tactical mode of the defending squads at close range.
    actor.parameters[0] = 10.0;
    for (index, platoon) in config.platoons.iter_mut().enumerate() {
        let center = if index == 0 {
            Point2::new(300., 200.)
        } else {
            Point2::new(200., 750.)
        };
        platoon.settings.mission = MissionKind::Defend;
        platoon.settings.target = Some(UnitId(10 + index as u64));
        platoon.settings.region = region(center, 200.);
        platoon.settings.squad_trace = true;
        platoon.settings.squad_model = Some(actor.clone());
        platoon.objective_region = region(center, 100.);
        platoon.assembly_region = region(center, 80.);
    }
    let mut view = snapshot(0);
    view.units.retain(|unit| unit.id != UnitId(10));
    for (id, position) in [
        (10, Point2::new(300., 200.)),
        (11, Point2::new(200., 750.)),
    ] {
        view.units.push(unit(id, position, UnitRole::Structure));
    }
    view.contacts = [
        (98, Point2::new(360., 200.)),
        (99, Point2::new(260., 750.)),
    ]
    .into_iter()
    .map(|(id, position)| Contact {
        id: UnitId(id),
        position,
        identity: Some("combat".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    })
    .collect();
    for mixed in [false, true] {
        let mut config = config.clone();
        if mixed {
            let other = config.platoons[0].settings.squad_model.as_mut().unwrap();
            other.feature_schema = ROLE_FEATURE_SCHEMA.into();
        }
        let mut team = TeamRuntime::new(config).unwrap();
        let step = team.step(&view, &AdapterFeedback::default()).unwrap();
        let choices: Vec<_> = step
            .decision
            .platoons
            .iter()
            .flat_map(|platoon| {
                platoon
                    .decision
                    .events
                    .iter()
                    .filter(|event| event.event == "squad_policy")
                    .map(|event| serde_json::from_str::<SquadExecutionTrace>(&event.detail).unwrap())
                    .filter_map(|trace| trace.decision)
                    .filter(|decision| decision.mask.iter().filter(|&&legal| legal).count() > 1)
                    .map(|decision| (platoon.platoon, decision))
            })
            .collect();
        assert_eq!(choices.len(), 2);
        assert_ne!(choices[0].0, choices[1].0);
        assert_eq!(choices[0].1.mode(), FormationMode::Charge);
        let second = &choices[1].1;
        assert_eq!(second.mode() == FormationMode::Charge, mixed);
        if !mixed {
            assert_eq!(second.inputs[24 + second.action], 1.0);
        }
    }

    let mut deferred = identity_model_with_deferred_role().unwrap();
    let opening = deferred.input_names.iter().position(|name| name == "opening_window").unwrap();
    deferred.parameters[opening + 1] = 10.;
    for platoon in &mut config.platoons {
        platoon.settings.squad_model = Some(deferred.clone());
    }
    let mut mixed = config.clone();
    mixed.platoons[0].settings.squad_model = Some(actor);
    assert!(matches!(TeamRuntime::new(mixed), Err(CoreError::UnsupportedConstraint)));

    let mut team = TeamRuntime::new(config).unwrap();
    let result = team.step(&view, &AdapterFeedback::default()).unwrap();
    let choices: Vec<_> = result.decision.platoons.iter()
        .flat_map(|entry| entry.decision.events.iter())
        .filter(|event| event.event == "squad_policy")
        .map(|event| serde_json::from_str::<SquadExecutionTrace>(&event.detail).unwrap())
        .filter_map(|trace| trace.decision)
        .filter(|decision| decision.mask.iter().filter(|&&legal| legal).count() > 1)
        .collect();
    assert_eq!(choices.len(), 2);
    assert_eq!(choices[0].mode(), FormationMode::Charge);
    assert_eq!(choices[0].inputs[opening], 1.);
    assert_eq!(choices[1].inputs[opening], 0.);
    assert_eq!(choices[1].inputs[24 + choices[1].action], 1.);

}

#[test]
fn simultaneous_orders_have_distinct_missions_and_disjoint_command_authority() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    let step = runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    assert_eq!(step.decision.platoons.len(), 2);
    let keys: BTreeSet<_> = step
        .decision
        .platoons
        .iter()
        .map(|p| p.decision.mission.as_ref().unwrap().key())
        .collect();
    let recipients: BTreeSet<_> = step
        .decision
        .platoons
        .iter()
        .map(|p| p.decision.mission.as_ref().unwrap().recipient)
        .collect();
    assert_eq!(keys.len(), 2);
    assert_eq!(recipients.len(), 2);
    for p in &step.decision.platoons {
        let expected = UnitId(p.platoon.0);
        assert!(!p.decision.issued.is_empty());
        assert!(
            p.decision
                .issued
                .iter()
                .all(|c| c.command.unit() == expected)
        );
        assert!(
            p.decision
                .squads
                .iter()
                .all(|q| q.assignment == p.decision.mission.as_ref().unwrap().key())
        );
    }
    let ids: BTreeSet<_> = step.commands.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), step.commands.len());
    assert!(
        step.commands
            .iter()
            .all(|p| runtime.roster().authorize(p).is_ok())
    );
    assert!(step.commands.iter().all(|p| p.command.unit() != UnitId(10)));
    assert_eq!(runtime.assignments().assignment(UnitId(3)), Some(None));
}

#[test]
fn full_team_observation_preserves_protected_asset_without_enrolling_siblings() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    let out = runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    let defender = out
        .decision
        .platoons
        .iter()
        .find(|p| p.platoon == PlatoonId(2))
        .unwrap();
    assert_eq!(
        defender.decision.mission.as_ref().unwrap().target,
        Some(UnitId(10))
    );
    assert!(
        defender
            .decision
            .reports
            .iter()
            .all(|r| r.terminal_reason != Some(TerminalReason::TargetLost))
    );
    assert_eq!(
        runtime.assignments().members(Some(PlatoonId(2))),
        BTreeSet::from([UnitId(2)])
    );
}

#[test]
fn omitted_combat_or_a_sibling_scout_job_cannot_silently_gain_authority() {
    let mut c = config();
    c.reserve.clear();
    let mut runtime = TeamRuntime::new(c).unwrap();
    assert!(
        runtime
            .step(&snapshot(0), &AdapterFeedback::default())
            .is_err()
    );
    let mut c = config();
    c.platoons[0].members.push(UnitId(2));
    assert!(TeamRuntime::new(c).is_err());
}

#[test]
fn unsupported_missions_and_production_are_explicitly_rejected() {
    for kind in [MissionKind::Hold, MissionKind::Withdraw, MissionKind::Delay] {
        let mut c = config();
        c.platoons[0].settings.mission = kind;
        assert!(TeamRuntime::new(c).is_err());
    }
    let mut c = config();
    c.platoons[0].settings.request_reinforcement = true;
    assert!(TeamRuntime::new(c).is_err());
    let mut c = config();
    c.platoons[0].settings.budget = ResourceAmount::new(1., 0.);
    assert!(TeamRuntime::new(c).is_err());
}

#[test]
fn configuration_order_cannot_change_controller_or_proposal_identity() {
    let mut shuffled = config();
    shuffled.platoons.reverse();
    let mut a = TeamRuntime::new(config()).unwrap();
    let mut b = TeamRuntime::new(shuffled).unwrap();
    assert_eq!(
        a.step(&snapshot(0), &AdapterFeedback::default()).unwrap(),
        b.step(&snapshot(0), &AdapterFeedback::default()).unwrap()
    );
}

#[test]
fn one_mission_expiring_does_not_close_its_sibling() {
    let mut c = config();
    c.platoons[0].settings.deadline = Tick(30);
    c.platoons[0].settings.expires = Tick(40);
    let mut runtime = TeamRuntime::new(c).unwrap();
    runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    let out = runtime
        .step(&snapshot(30), &AdapterFeedback::default())
        .unwrap();
    let raid = out
        .decision
        .platoons
        .iter()
        .find(|p| p.platoon == PlatoonId(1))
        .unwrap();
    let defend = out
        .decision
        .platoons
        .iter()
        .find(|p| p.platoon == PlatoonId(2))
        .unwrap();
    assert!(
        raid.decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Failed)
    );
    assert!(!defend.decision.reports.iter().any(|r| r.status.terminal()));
    assert!(!runtime.all_terminal());
}

#[test]
fn reserve_handoff_clears_native_orders_under_new_epoch_before_tactical_control() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    let initial = runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    let old = runtime.roster().token(UnitId(3)).unwrap();
    let transfer = runtime
        .transfer_reserve(UnitId(3), PlatoonId(2), Tick(0))
        .unwrap();
    assert_eq!(transfer.new_epoch, old.epoch + 1);
    let clearing = runtime
        .step(
            &snapshot(1),
            &AdapterFeedback {
                commands: initial
                    .commands
                    .iter()
                    .map(|p| CommandResult {
                        proposal: p.id,
                        accepted: true,
                        reason: None,
                    })
                    .collect(),
                ..Default::default()
            },
        )
        .unwrap();
    let resets: Vec<_> = clearing
        .commands
        .iter()
        .filter(|p| p.command.unit() == UnitId(3))
        .collect();
    assert_eq!(resets.len(), 2);
    assert!(
        resets
            .iter()
            .all(|p| p.epoch == transfer.new_epoch && p.owner == transfer.new_owner)
    );
    assert!(
        resets
            .iter()
            .any(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
    assert!(
        resets
            .iter()
            .any(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. }))
    );
    assert!(
        clearing
            .decision
            .platoons
            .iter()
            .flat_map(|p| &p.decision.issued)
            .all(|p| p.command.unit() != UnitId(3))
    );
    assert_eq!(
        clearing
            .decision
            .assignments
            .iter()
            .find(|a| a.unit == UnitId(3))
            .unwrap()
            .state,
        TeamAssignmentState::Transferring
    );
    let out = runtime
        .step(
            &snapshot(3),
            &AdapterFeedback {
                commands: resets
                    .iter()
                    .map(|p| CommandResult {
                        proposal: p.id,
                        accepted: true,
                        reason: None,
                    })
                    .collect(),
                ..Default::default()
            },
        )
        .unwrap();
    let defender = out
        .decision
        .platoons
        .iter()
        .find(|p| p.platoon == PlatoonId(2))
        .unwrap();
    assert!(
        defender
            .decision
            .issued
            .iter()
            .any(|p| p.command.unit() == UnitId(3) && p.epoch == transfer.new_epoch)
    );
    assert_eq!(
        out.decision
            .assignments
            .iter()
            .find(|a| a.unit == UnitId(3))
            .unwrap()
            .state,
        TeamAssignmentState::Assigned
    );
}

#[test]
fn failed_native_reset_stays_blocked_and_cannot_duplicate_transfer() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    runtime
        .transfer_reserve(UnitId(3), PlatoonId(2), Tick(0))
        .unwrap();
    assert!(
        runtime
            .transfer_reserve(UnitId(3), PlatoonId(1), Tick(0))
            .is_err()
    );
    let clearing = runtime
        .step(&snapshot(1), &AdapterFeedback::default())
        .unwrap();
    let reset = clearing
        .commands
        .iter()
        .find(|p| p.command.unit() == UnitId(3))
        .unwrap();
    let blocked = runtime
        .step(
            &snapshot(3),
            &AdapterFeedback {
                commands: vec![CommandResult {
                    proposal: reset.id,
                    accepted: false,
                    reason: Some("engine_rejected".into()),
                }],
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        blocked
            .commands
            .iter()
            .all(|p| p.command.unit() != UnitId(3))
    );
    assert_eq!(
        blocked
            .decision
            .assignments
            .iter()
            .find(|a| a.unit == UnitId(3))
            .unwrap()
            .state,
        TeamAssignmentState::Transferring
    );
    assert!(
        blocked
            .decision
            .operations
            .iter()
            .any(|e| e.event == "transfer_blocked")
    );
    assert_eq!(runtime.assignments().history().len(), 1);
}

#[test]
fn later_owned_combat_units_enter_explicit_reserve_instead_of_both_platoons() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    let mut s = snapshot(1);
    s.units
        .push(unit(4, Point2::new(220., 500.), UnitRole::Combat));
    let out = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(runtime.assignments().assignment(UnitId(4)), Some(None));
    assert!(
        out.decision
            .platoons
            .iter()
            .flat_map(|p| &p.decision.issued)
            .all(|p| p.command.unit() != UnitId(4))
    );
    assert!(
        out.decision
            .operations
            .iter()
            .any(|e| e.event == "new_unit_reserved")
    );
}

#[test]
fn living_assigned_reinforcement_is_force_even_while_emission_waits_for_reset() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    runtime
        .transfer_reserve(UnitId(3), PlatoonId(1), Tick(0))
        .unwrap();
    let mut s = snapshot(6);
    s.units.retain(|u| u.id != UnitId(1));
    let out = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    let raid = out
        .decision
        .platoons
        .iter()
        .find(|p| p.platoon == PlatoonId(1))
        .unwrap();
    assert!(
        raid.decision
            .reports
            .iter()
            .all(|r| r.terminal_reason != Some(TerminalReason::LostForce)),
        "{:?}",
        raid.decision.reports
    );
    assert!(!runtime.missions()[0].2.terminal());
    assert!(
        raid.decision
            .issued
            .iter()
            .all(|p| p.command.unit() != UnitId(3))
    );
}

#[test]
fn reserve_arrival_is_observed_separately_from_reset_ready_and_only_once() {
    let mut runtime = TeamRuntime::new(config()).unwrap();
    runtime
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    runtime
        .transfer_reserve(UnitId(3), PlatoonId(2), Tick(0))
        .unwrap();
    let out = runtime
        .step(&snapshot(1), &AdapterFeedback::default())
        .unwrap();
    let feedback = AdapterFeedback {
        commands: out
            .commands
            .iter()
            .filter(|p| p.command.unit() == UnitId(3))
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    let ready = runtime.step(&snapshot(3), &feedback).unwrap();
    assert!(
        ready
            .decision
            .operations
            .iter()
            .any(|e| e.event == "transfer_ready")
    );
    assert!(
        !ready
            .decision
            .operations
            .iter()
            .any(|e| e.event == "reserve_arrived")
    );
    let mut arrived = snapshot(6);
    arrived
        .units
        .iter_mut()
        .find(|u| u.id == UnitId(3))
        .unwrap()
        .position = config().platoons[1].assembly_region.center;
    let out = runtime.step(&arrived, &AdapterFeedback::default()).unwrap();
    assert!(
        out.decision
            .operations
            .iter()
            .any(|e| e.event == "reserve_arrived" && e.unit == Some(UnitId(3)))
    );
    arrived.tick = Tick(9);
    let repeated = runtime.step(&arrived, &AdapterFeedback::default()).unwrap();
    assert!(
        !repeated
            .decision
            .operations
            .iter()
            .any(|e| e.event == "reserve_arrived")
    );
}
