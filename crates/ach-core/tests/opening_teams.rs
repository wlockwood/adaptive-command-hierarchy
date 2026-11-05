use ach_core::{opening::ConstructionId, team::*, *};
use std::collections::BTreeSet;

fn area() -> Region {
    Region {
        center: Point2::new(50., 50.),
        radius: 70.,
    }
}
fn config() -> TeamConfig {
    TeamConfig {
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
    }
}
fn unit(id: u64, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: format!("{role:?}"),
        position: Point2::new(40., 40.),
        health: 100.,
        max_health: 100.,
        active: true,
        role,
        range: if role == UnitRole::Combat { 20. } else { 0. },
        speed: if matches!(role, UnitRole::Combat | UnitRole::Builder) {
            10.
        } else {
            0.
        },
    }
}
fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(100., 100.));
    s.units.push(unit(1, UnitRole::Builder));
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(70., 70.),
        identity: Some("enemy".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s
}
fn spec(id: u64, mission: MissionKind, target: u64) -> PlatoonSpec {
    PlatoonSpec {
        id: PlatoonId(id),
        members: vec![],
        priority: 1,
        objective_region: area(),
        assembly_region: area(),
        desired_combat_value: 100.,
        settings: BotConfig {
            mission,
            target: Some(UnitId(target)),
            region: area(),
            rally: Point2::new(40., 40.),
            deadline: Tick(90),
            expires: Tick(100),
            budget: ResourceAmount::default(),
            ..Default::default()
        },
    }
}

#[test]
fn opening_zero_contexts_persist_without_reinitializing_and_supplied_validation_stays_strict() {
    assert!(TeamRuntime::new(config()).is_err());
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    for tick in 0..3 {
        let out = r
            .step(&snapshot(tick), &AdapterFeedback::default())
            .unwrap();
        assert!(out.decision.platoons.is_empty());
        assert!(!r.all_terminal());
        assert_eq!(r.roster().token(UnitId(1)).unwrap().owner, ControllerId(3));
    }
    let mut c = config();
    c.platoons.push(spec(1, MissionKind::Raid, 99));
    assert!(TeamRuntime::new(c).is_err());
}

#[test]
fn new_own_assets_and_produced_combat_join_one_roster_once() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    r.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    let mut s = snapshot(1);
    for (id, role) in [
        (2, UnitRole::Builder),
        (3, UnitRole::Factory),
        (4, UnitRole::Structure),
        (5, UnitRole::Combat),
    ] {
        s.units.push(unit(id, role));
    }
    r.step(&s, &AdapterFeedback::default()).unwrap();
    for id in [1, 2, 3, 4] {
        assert_eq!(r.roster().token(UnitId(id)).unwrap().owner, ControllerId(3));
        assert_eq!(r.assignments().assignment(UnitId(id)), None);
    }
    let token = r.roster().token(UnitId(5)).unwrap();
    assert_ne!(token.owner, ControllerId(3));
    assert_eq!(r.assignments().assignment(UnitId(5)), Some(None));
    s.tick = Tick(2);
    r.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(r.roster().token(UnitId(5)), Some(token));
}

#[test]
fn exact_asset_mission_can_appear_after_construction_and_empty_raid_waits() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    r.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    let mut s = snapshot(1);
    s.units.push(unit(10, UnitRole::Structure));
    r.step(&s, &AdapterFeedback::default()).unwrap();
    r.add_opening_platoon(spec(1, MissionKind::Defend, 10), &s)
        .unwrap();
    r.add_opening_platoon(spec(2, MissionKind::Raid, 99), &s)
        .unwrap();
    s.tick = Tick(2);
    let out = r.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(out.decision.platoons.len(), 2);
    for (_, order, status, _) in r.missions() {
        assert!(!status.terminal());
        if order.kind == MissionKind::Defend {
            assert_eq!(
                order.success,
                SuccessCondition::ProtectUntil {
                    target: UnitId(10),
                    tick: Tick(90)
                }
            );
        }
    }
    // Loss of the exact protected asset remains a failure even with no force.
    s.units.retain(|u| u.id != UnitId(10));
    s.tick = Tick(3);
    r.step(&s, &AdapterFeedback::default()).unwrap();
    let lost = r
        .missions()
        .into_iter()
        .find(|(id, ..)| *id == PlatoonId(1))
        .unwrap();
    assert_eq!(lost.2, MissionStatus::Failed);
    assert_eq!(lost.3, Some(TerminalReason::TargetLost));
    assert!(!r.all_terminal());
}

#[test]
fn revisions_keep_members_epochs_and_stable_mission_identity_then_retirement_resets_reserve() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    let mut s = snapshot(0);
    s.units.push(unit(5, UnitRole::Combat));
    r.step(&s, &AdapterFeedback::default()).unwrap();
    r.add_opening_platoon(spec(1, MissionKind::Raid, 99), &s)
        .unwrap();
    let old_mission = r.missions()[0].1.clone();
    r.transfer_reserve(UnitId(5), PlatoonId(1), Tick(0))
        .unwrap();
    let assigned = r.roster().token(UnitId(5)).unwrap();
    let mut revised = spec(1, MissionKind::Raid, 99);
    revised.priority = 2;
    r.update_opening_platoon(revised, &s).unwrap();
    let order = r.missions()[0].1.clone();
    assert_eq!(order.id, old_mission.id);
    assert_eq!(order.revision, old_mission.revision + 1);
    assert_eq!(r.roster().token(UnitId(5)), Some(assigned));
    assert_eq!(
        r.assignments().members(Some(PlatoonId(1))),
        BTreeSet::from([UnitId(5)])
    );
    r.retire_opening_platoon(PlatoonId(1), Tick(0)).unwrap();
    let reserve = r.roster().token(UnitId(5)).unwrap();
    assert_eq!(reserve.epoch, assigned.epoch + 1);
    assert_eq!(r.assignments().assignment(UnitId(5)), Some(None));
    s.tick = Tick(1);
    let out = r.step(&s, &AdapterFeedback::default()).unwrap();
    let resets: Vec<_> = out
        .commands
        .iter()
        .filter(|p| p.command.unit() == UnitId(5))
        .collect();
    assert_eq!(resets.len(), 2);
    assert!(resets
        .iter()
        .any(|p| matches!(p.command, CoreCommand::CancelOrders { .. })));
    assert!(resets
        .iter()
        .any(|p| matches!(p.command, CoreCommand::SetFireTarget { target: None, .. })));
    assert!(resets.iter().all(|p| p.epoch == reserve.epoch));
    assert_eq!(r.retired_opening_missions()[0].2, MissionStatus::Canceled);
    assert_eq!(
        r.retired_opening_missions()[0].3,
        Some(TerminalReason::Superseded)
    );
    assert!(r
        .add_opening_platoon(spec(1, MissionKind::Raid, 99), &s)
        .is_err());
}

#[test]
fn empty_opening_raid_has_a_finite_deadline_but_legacy_empty_force_still_fails() {
    let mut legacy = HierarchyBot::new(spec(1, MissionKind::Raid, 99).settings).unwrap();
    let old = legacy
        .step(&snapshot(0), &AdapterFeedback::default())
        .unwrap();
    assert!(old
        .decision
        .reports
        .iter()
        .any(|r| r.terminal_reason == Some(TerminalReason::LostForce)));

    let mut r = TeamRuntime::new_opening(config()).unwrap();
    r.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    r.add_opening_platoon(spec(1, MissionKind::Raid, 99), &snapshot(0))
        .unwrap();
    r.step(&snapshot(1), &AdapterFeedback::default()).unwrap();
    assert!(!r.missions()[0].2.terminal());
    r.step(&snapshot(90), &AdapterFeedback::default()).unwrap();
    assert_eq!(r.missions()[0].2, MissionStatus::Failed);
    assert_eq!(r.missions()[0].3, Some(TerminalReason::EvidenceUnavailable));
    assert!(!r.all_terminal());
    assert!(r
        .update_opening_platoon(spec(1, MissionKind::Raid, 99), &snapshot(90))
        .is_err());
}

#[test]
fn active_objective_members_cannot_be_stolen_and_revision_closure_is_reported() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    let mut s = snapshot(0);
    s.units.push(unit(5, UnitRole::Combat));
    r.step(&s, &AdapterFeedback::default()).unwrap();
    let mut first = spec(1, MissionKind::Raid, 99);
    first.members.push(UnitId(5));
    r.add_opening_platoon(first, &s).unwrap();
    let token = r.roster().token(UnitId(5));
    let mut stealing = spec(2, MissionKind::Raid, 98);
    stealing.members.push(UnitId(5));
    s.contacts.push(Contact {
        id: UnitId(98),
        ..s.contacts[0].clone()
    });
    assert!(r.add_opening_platoon(stealing, &s).is_err());
    assert_eq!(r.roster().token(UnitId(5)), token);
    let old = r.missions()[0].1.key();
    r.update_opening_platoon(spec(1, MissionKind::Raid, 99), &s)
        .unwrap();
    s.tick = Tick(1);
    let out = r.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(out.decision.platoons[0]
        .decision
        .closures
        .iter()
        .any(|c| c.mission == old && c.reason == TerminalReason::Superseded));
    assert_eq!(r.roster().token(UnitId(5)), token);
}

#[test]
fn quartermaster_and_reserve_share_unique_proposals_and_orphan_project_authority() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    let s = snapshot(0);
    r.step(&s, &AdapterFeedback::default()).unwrap();
    let epoch = r.roster().token(UnitId(1)).unwrap().epoch;
    let first = r
        .quartermaster_proposal(
            CoreCommand::CancelOrders { unit: UnitId(1) },
            epoch,
            Tick(10),
        )
        .unwrap();
    r.register_opening_project(ConstructionId(7), JobId(8), epoch)
        .unwrap();
    let mut s = snapshot(1);
    s.units.clear();
    s.units.push(unit(5, UnitRole::Combat));
    let out = r.step(&s, &AdapterFeedback::default()).unwrap();
    let cancel = r
        .quartermaster_proposal(
            CoreCommand::CancelConstruction {
                builder: UnitId(1),
                project: ConstructionId(7),
                job: JobId(8),
            },
            epoch,
            Tick(10),
        )
        .unwrap();
    let mut ids = BTreeSet::from([first.id, cancel.id]);
    for p in out.commands {
        assert!(ids.insert(p.id));
    }
    r.forget_opening_project(ConstructionId(7));
    assert!(r
        .quartermaster_proposal(cancel.command, epoch, Tick(10))
        .is_err());
}

#[test]
fn opening_recon_detaches_only_after_reserve_reset_acknowledgments() {
    let mut r = TeamRuntime::new_opening(config()).unwrap();
    let mut s = snapshot(0);
    // Survey coordinates are public; no opponent contact or hidden asset ID is
    // required to bootstrap reconnaissance from an own-mex defense context.
    s.contacts.clear();
    s.units.push(unit(10, UnitRole::Structure));
    s.units.push(unit(5, UnitRole::Combat));
    // The existing scout controller searches in legs of speed * 4 with a
    // 64-unit minimum. Use meaningful map scale and scout mobility rather than
    // the tiny generic team-contract fixture (speed 10, map 100).
    s.map_size = Point2::new(1000., 1000.);
    for own in &mut s.units {
        own.position = Point2::new(200., 200.);
        if own.id == UnitId(5) {
            own.speed = 100.;
        }
    }
    s.own_sight_ranges.insert(UnitId(5), 300.);
    r.step(&s, &AdapterFeedback::default()).unwrap();
    let mut defense = spec(1, MissionKind::Defend, 10);
    defense.members.push(UnitId(5));
    defense.settings.region = Region {
        center: Point2::new(500., 500.),
        radius: 700.,
    };
    defense.objective_region = Region {
        center: Point2::new(200., 200.),
        radius: 100.,
    };
    defense.assembly_region = defense.objective_region;
    defense.settings.scouting = ScoutingConfig {
        policy: ScoutingPolicy::Evasive,
        jobs: vec![ScoutJob {
            unit: UnitId(5),
            kind: ScoutJobKind::Reconnaissance,
            from: Tick(0),
            until: Some(Tick(80)),
            area: Some(Region {
                center: Point2::new(800., 800.),
                radius: 80.,
            }),
        }],
        ..Default::default()
    };
    r.add_opening_platoon(defense, &s).unwrap();
    let receiving = r.roster().token(UnitId(5)).unwrap();
    s.tick = Tick(1);
    let reset = r.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        r.roster().token(UnitId(5)),
        Some(receiving),
        "scout detachment must wait for reserve reset acknowledgments"
    );
    assert_eq!(reset.commands.len(), 2);
    assert!(reset
        .commands
        .iter()
        .all(|p| r.roster().authorize(p).is_ok()));
    let feedback = AdapterFeedback {
        commands: reset
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(2);
    let out = r.step(&s, &feedback).unwrap();
    let scout_owner = out.decision.platoons[0].scout_owner;
    let detached = r.roster().token(UnitId(5)).unwrap();
    assert_eq!(detached.owner, scout_owner);
    assert_eq!(detached.epoch, receiving.epoch + 1);
    assert_eq!(
        r.assignments().assignment(UnitId(5)),
        Some(Some(PlatoonId(1)))
    );
    assert!(out
        .decision
        .operations
        .iter()
        .any(|e| e.event == "transfer_ready" && e.unit == Some(UnitId(5))));
    s.tick = Tick(6);
    let out = r.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(r.roster().token(UnitId(5)), Some(detached));
    assert!(out.commands.iter().all(|p| r.roster().authorize(p).is_ok()));
    assert!(out.commands.iter().any(|p| p.owner == scout_owner
        && matches!(
            p.command,
            CoreCommand::CombatIntent {
                unit: UnitId(5),
                destination: Some(_),
                ..
            }
        )));
    assert!(out
        .commands
        .iter()
        .filter(|p| p.command.unit() == UnitId(5))
        .all(|p| p.owner == scout_owner));
}
