use ach_core::{opening::ConstructionCapability, team::*, terrain::*, *};
use ach_minibar::opening::{
    ConstructionSecurityConfig, OpeningOperations, OpeningOperationsConfig, ProtectedSiteRequest,
};
use std::{collections::BTreeMap, sync::Arc};

fn config() -> OpeningOperationsConfig {
    OpeningOperationsConfig {
        authority: Region {
            center: Point2::new(500., 500.),
            radius: 710.,
        },
        enemy_survey: Region {
            center: Point2::new(800., 800.),
            radius: 100.,
        },
        deadline: Tick(900),
        scout_definitions: vec!["armflea".into()],
        defend_value: 70.,
        raid_value: 400.,
        seed: 17,
    }
}
fn capabilities() -> Arc<BTreeMap<String, ConstructionCapability>> {
    Arc::new(
        [
            (
                "armmex".into(),
                ConstructionCapability {
                    build_distance: 0.,
                    footprint: [2, 2],
                    extracts_metal: 0.001,
                    extract_range: 100.,
                    upkeep: ResourceAmount::default(),
                },
            ),
            (
                "armlab".into(),
                ConstructionCapability {
                    build_distance: 0.,
                    footprint: [6, 6],
                    extracts_metal: 0.,
                    extract_range: 0.,
                    upkeep: ResourceAmount::default(),
                },
            ),
        ]
        .into_iter()
        .collect(),
    )
}
fn team() -> TeamRuntime {
    TeamRuntime::new_opening(TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![],
        reserve_region: Region {
            center: Point2::new(200., 200.),
            radius: 100.,
        },
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    })
    .unwrap()
}
fn own(id: u64, name: &str, role: UnitRole, x: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position: Point2::new(x, 200.),
        health: 100.,
        max_health: 100.,
        active: true,
        role,
        range: if role == UnitRole::Combat { 100. } else { 0. },
        speed: if matches!(role, UnitRole::Builder | UnitRole::Combat) {
            100.
        } else {
            0.
        },
    }
}
fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1000., 1000.));
    s.units.push(own(1, "armcom", UnitRole::Builder, 180.));
    for (name, role, radius) in [
        ("armcom", UnitRole::Builder, 16.),
        ("armlab", UnitRole::Factory, 48.),
        ("armmex", UnitRole::Structure, 16.),
        ("armflea", UnitRole::Combat, 8.),
        ("armpw", UnitRole::Combat, 8.),
    ] {
        s.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                role,
                health: 100.,
                cost: ResourceAmount::new(50., 100.),
                build_time: 10.,
                build_power: 0.,
                build_options: vec![],
                speed: if role == UnitRole::Combat { 100. } else { 0. },
                range: if role == UnitRole::Combat { 100. } else { 0. },
                damage: if role == UnitRole::Combat { 10. } else { 0. },
                combat: CombatProfile {
                    radius,
                    nominal_dps: if role == UnitRole::Combat { 10. } else { 0. },
                    ..Default::default()
                },
            },
        );
    }
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 11,
            rows: 11,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 100.,
            step_z: 100.,
            values: vec![0.; 121],
        },
        passability: vec![MovementLayer {
            movement_class: "bot".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 100.,
            cell_size_z: 100.,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }));
    s
}
fn contact(id: u64, definition: Option<&str>) -> Contact {
    Contact {
        id: UnitId(id),
        position: Point2::new(800., 800.),
        identity: definition.map(str::to_owned),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    }
}

#[test]
fn only_real_active_owned_economic_assets_gain_persistent_defense() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(10, "armlab", UnitRole::Factory, 200.));
    s.units.push(own(11, "armmex", UnitRole::Structure, 300.));
    let mut unfinished = own(12, "armmex", UnitRole::Structure, 400.);
    unfinished.active = false;
    s.units.push(unfinished);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops.update(&mut team, &s).unwrap();
    assert_eq!(team.missions().len(), 2);
    assert!(
        team.missions()
            .iter()
            .all(|(_, o, _, _)| o.kind == MissionKind::Defend)
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| e.event == "opening_mission_created")
            .count(),
        2
    );
    let before = team.missions();
    assert!(ops.update(&mut team, &s).unwrap().is_empty());
    assert_eq!(team.missions(), before);
    for spec in ops.specs() {
        let asset = s.own(spec.settings.target.unwrap()).unwrap();
        assert!(!spec.assembly_region.contains(asset.position));
        assert_eq!(
            spec.settings.terrain_navigation,
            TerrainNavigation::Shortest
        );
        assert_eq!(spec.settings.platoon_policy, PlatoonPolicy::Coordinated);
        assert_eq!(spec.settings.budget, ResourceAmount::default());
    }
}

#[test]
fn hidden_or_remembered_enemy_cannot_create_a_raid_and_lost_contact_is_not_a_kill() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    let mut remembered = contact(90, Some("armlab"));
    remembered.visibility = Visibility::Remembered;
    s.contacts.push(remembered);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(team.missions().is_empty());
    s.tick = Tick(1);
    s.contacts = vec![
        contact(91, None),
        contact(92, Some("armmex")),
        contact(93, Some("armlab")),
    ];
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let first = team.missions();
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].1.kind, MissionKind::Raid);
    assert_eq!(first[0].1.target, Some(UnitId(93)));
    s.tick = Tick(2);
    s.contacts.clear();
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(team.missions()[0].1.key(), first[0].1.key());
    assert!(!team.missions()[0].2.terminal());
    assert!(team.retired_opening_missions().is_empty());
}

#[test]
fn raid_scout_revision_waits_for_the_target_to_reenter_its_objective_region() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    let scout = UnitId(5);
    s.units.push(own(scout.0, "armflea", UnitRole::Combat, 250.));
    s.contacts.push(contact(90, Some("armpw")));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let (raid, order, ..) = team.missions().remove(0);
    team.transfer_reserve(scout, raid, s.tick).unwrap();

    s.tick = Tick(1);
    let initial_target = s.contacts[0].position;
    let outside = Point2::new(420., 800.);
    s.contacts[0].position = outside;
    assert!(order.region.contains(outside));
    assert!(!ops.specs().next().unwrap().objective_region.contains(outside));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops.update(&mut team, &s).unwrap();
    assert!(events
        .iter()
        .any(|e| e.event == "opening_scout_deferred" && e.unit == Some(scout)));
    assert_eq!(team.missions()[0].1.key(), order.key());
    assert_eq!(team.assignments().assignment(scout), Some(Some(raid)));
    assert!(ops.specs().next().unwrap().settings.scouting.jobs.is_empty());

    s.tick = Tick(2);
    s.contacts[0].position = initial_target;
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops.update(&mut team, &s).unwrap();
    assert!(events
        .iter()
        .any(|e| e.event == "opening_scout_assigned" && e.unit == Some(scout)));
    assert_eq!(team.missions()[0].1.id, order.id);
    assert_eq!(team.missions()[0].1.revision, order.revision + 1);
}

#[test]
fn explicit_produced_scout_bootstraps_legal_recon_after_native_reset_ack() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(10, "armlab", UnitRole::Factory, 200.));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    s.tick = Tick(1);
    s.units.push(own(5, "armflea", UnitRole::Combat, 250.));
    s.units.push(own(6, "armpw", UnitRole::Combat, 250.));
    s.own_sight_ranges.insert(UnitId(5), 300.);
    s.own_movement_classes.insert(UnitId(5), "bot".into());
    s.own_movement_classes.insert(UnitId(6), "bot".into());
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops.update(&mut team, &s).unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event == "opening_scout_assigned" && e.unit == Some(UnitId(5)))
    );
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    let assigned = team.roster().token(UnitId(5)).unwrap();
    let jobs: Vec<_> = ops
        .specs()
        .flat_map(|p| p.settings.scouting.jobs.iter())
        .collect();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].kind, ScoutJobKind::Reconnaissance);
    assert_eq!(jobs[0].area, Some(config().enemy_survey));
    s.tick = Tick(2);
    let resets = team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(team.roster().token(UnitId(5)), Some(assigned));
    let feedback = AdapterFeedback {
        commands: resets
            .commands
            .iter()
            .filter(|p| p.command.unit() == UnitId(5))
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(3);
    team.step(&s, &feedback).unwrap();
    ops.update(&mut team, &s).unwrap();
    let owner = team.roster().token(UnitId(5)).unwrap();
    assert_eq!(owner.epoch, assigned.epoch + 1);
    // The frozen 1097 baseline executes tactics every 15 ticks.
    s.tick = Tick(15);
    let out = team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(out.commands.iter().any(|p| p.owner == owner.owner
        && p.command.unit() == UnitId(5)
        && matches!(
            p.command,
            CoreCommand::CombatIntent {
                destination: Some(_),
                ..
            }
        )));
    assert!(
        team.missions()
            .iter()
            .all(|(_, o, _, _)| o.kind != MissionKind::Raid)
    );
}

#[test]
fn lost_asset_is_retired_with_failure_evidence_and_ids_are_not_reused() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(10, "armmex", UnitRole::Structure, 200.));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let first = team.missions()[0].0;
    s.tick = Tick(1);
    s.units.retain(|u| u.id != UnitId(10));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops.update(&mut team, &s).unwrap();
    assert!(events.iter().any(|e| e.event == "opening_mission_retired"));
    assert!(team.missions().is_empty());
    assert_eq!(
        team.retired_opening_missions()[0].3,
        Some(TerminalReason::TargetLost)
    );
    assert!(!team.all_terminal());
    s.tick = Tick(2);
    s.units.push(own(11, "armmex", UnitRole::Structure, 250.));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(team.missions()[0].0 > first);
}

#[test]
fn already_assigned_scout_keeps_epoch_and_dead_jobs_are_removed_with_other_members_alive() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(10, "armlab", UnitRole::Factory, 200.));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let defender = team.missions()[0].0;
    s.tick = Tick(1);
    for (id, name) in [(5, "armflea"), (6, "armpw")] {
        s.units.push(own(id, name, UnitRole::Combat, 250.));
        s.own_movement_classes.insert(UnitId(id), "bot".into());
    }
    team.step(&s, &AdapterFeedback::default()).unwrap();
    team.transfer_reserve(UnitId(5), defender, s.tick).unwrap();
    team.transfer_reserve(UnitId(6), defender, s.tick).unwrap();
    let assigned_scout = team.roster().token(UnitId(5));
    let assigned_fighter = team.roster().token(UnitId(6));
    ops.update(&mut team, &s).unwrap();
    assert_eq!(team.roster().token(UnitId(5)), assigned_scout);
    assert_eq!(team.roster().token(UnitId(6)), assigned_fighter);
    assert_eq!(ops.specs().next().unwrap().settings.scouting.jobs.len(), 1);
    s.tick = Tick(2);
    s.units.retain(|u| u.id != UnitId(5));
    s.own_movement_classes.remove(&UnitId(5));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let spec = ops.specs().next().unwrap();
    assert!(spec.settings.scouting.jobs.is_empty());
    assert_eq!(spec.members, vec![UnitId(6)]);
    assert_eq!(team.roster().token(UnitId(6)), assigned_fighter);
    assert_eq!(
        team.assignments().assignment(UnitId(6)),
        Some(Some(defender))
    );
}

#[test]
fn active_context_bound_and_invalid_policy_values_are_explicit() {
    let mut bad = config();
    bad.defend_value = f64::NAN;
    assert!(OpeningOperations::new(bad, capabilities()).is_err());
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    for id in 100..134 {
        s.units.push(own(id, "armmex", UnitRole::Structure, 200.));
    }
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(team.missions().len(), 32);
    assert_eq!(ops.specs().count(), 32);
    assert!(ops.update(&mut team, &s).unwrap().is_empty());
}

fn security() -> ConstructionSecurityConfig {
    ConstructionSecurityConfig {
        home_center: Point2::new(180., 200.),
        home_radius: 100.,
        escort_radius: 120.,
        min_escort_value: 40.,
        deadline_ticks: 300,
    }
}
fn forward_request() -> ProtectedSiteRequest {
    ProtectedSiteRequest {
        job: JobId(70),
        builder: UnitId(1),
        definition: "armmex".into(),
        position: Point2::new(700., 200.),
        frame: None,
        finished: false,
        completed: false,
    }
}

#[test]
fn finished_forward_job_retires_before_the_same_builder_takes_a_new_live_request() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units[0].position = Point2::new(700., 200.);
    let mut old = forward_request();
    old.frame = Some(UnitId(20));
    let mut frame = own(20, "armmex", UnitRole::Structure, 700.);
    frame.active = false;
    s.units.push(frame);
    s.units.push(own(6, "armpw", UnitRole::Combat, 650.));
    s.own_movement_classes.insert(UnitId(6), "bot".into());
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update_construction_security(&mut team, &s, std::slice::from_ref(&old), &security())
        .unwrap();
    let old_guard = team.missions()[0].0;
    assert_eq!(team.missions()[0].1.target, Some(old.builder));
    let token = team.roster().token(UnitId(6)).unwrap();
    s.tick = Tick(1);
    s.units[0].position = Point2::new(820., 200.);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(20))
        .unwrap()
        .active = true;
    let mut next = old.clone();
    next.job = JobId(69);
    next.position = Point2::new(820., 200.);
    next.frame = Some(UnitId(21));
    let mut frame = own(21, "armmex", UnitRole::Structure, 820.);
    frame.active = false;
    s.units.push(frame);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let mut conflicting = next.clone();
    conflicting.job = JobId(68);
    assert_eq!(
        ops.update_construction_security(&mut team, &s, &[next.clone(), conflicting], &security()),
        Err(CoreError::Duplicate)
    );
    assert_eq!(
        team.missions()[0].0,
        old_guard,
        "invalid live duplicates must not partially retire current protection"
    );
    old.finished = true;
    // The new job sorts before the completed old job. Terminal cleanup must
    // still happen first, before revising another Defend for the same builder.
    let events = ops
        .update_construction_security(&mut team, &s, &[next.clone(), old.clone()], &security())
        .unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event == "construction_security_retired" && e.detail.contains("completed"))
    );
    assert!(
        team.retired_opening_missions()
            .iter()
            .any(|(id, ..)| *id == old_guard)
    );
    let missions = team.missions();
    assert_eq!(missions.len(), 1);
    assert_ne!(missions[0].0, old_guard);
    assert_eq!(missions[0].1.target, Some(UnitId(1)));
    assert_eq!(
        team.assignments().assignment(UnitId(6)),
        Some(None),
        "old members must await the normal reserve reset before reassignment"
    );
    assert!(team.roster().token(UnitId(6)).unwrap().epoch > token.epoch);
    assert!(
        ops.update_construction_security(&mut team, &s, &[old, next], &security())
            .unwrap()
            .is_empty(),
        "retained completion history must not recreate guards"
    );
}

#[test]
fn construction_guard_stages_real_site_and_protects_live_builder_not_inactive_frame() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(5, "armflea", UnitRole::Combat, 250.));
    s.units.push(own(6, "armpw", UnitRole::Combat, 250.));
    s.own_movement_classes.insert(UnitId(6), "bot".into());
    let mut request = forward_request();
    request.frame = Some(UnitId(20)); // Identity can precede observation.
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let reserve_token = team.roster().token(UnitId(6)).unwrap();
    ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    let (id, order, _, _) = team.missions().pop().unwrap();
    assert_eq!(order.kind, MissionKind::Hold);
    assert_eq!(order.target, None);
    assert!(
        matches!(order.success, SuccessCondition::OccupyUntil { region, .. } if region.center == request.position)
    );
    assert_eq!(team.assignments().assignment(UnitId(5)), Some(None));
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(Some(id)));
    let guard_token = team.roster().token(UnitId(6)).unwrap();
    assert!(guard_token.epoch > reserve_token.epoch);
    let assignment = ach_core::brains::platoon::PlatoonController::default().assignment(
        &order,
        SquadId(1),
        vec![UnitId(6)],
    );
    assert_eq!(assignment.anchor, request.position);
    // A nanoframe is real but inactive. Protect the actual active mobile
    // builder instead; an inactive exact target would immediately fail.
    s.tick = Tick(1);
    s.units[0].position = request.position;
    let mut frame = own(20, "armmex", UnitRole::Structure, 700.);
    frame.active = false;
    s.units.push(frame);
    request.frame = Some(UnitId(20));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    let revised = team.missions().pop().unwrap();
    assert_eq!(revised.0, id);
    assert_eq!(revised.1.id, order.id);
    assert_eq!(revised.1.kind, MissionKind::Defend);
    assert_eq!(revised.1.target, Some(UnitId(1)));
    assert_eq!(team.roster().token(UnitId(6)), Some(guard_token));
    s.tick = Tick(2);
    s.units.retain(|u| u.id != UnitId(1));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops
        .update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event == "construction_security_retired")
    );
    assert!(team.missions().is_empty());
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    assert!(team.roster().token(UnitId(6)).unwrap().epoch > guard_token.epoch);
}

#[test]
fn staged_guards_emit_real_site_transit_only_after_normal_reset_ack() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(6, "armpw", UnitRole::Combat, 250.));
    s.own_movement_classes.insert(UnitId(6), "bot".into());
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let request = forward_request();
    ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    s.tick = Tick(1);
    let reset = team.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(!reset.commands.iter().any(|p| matches!(
        p.command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            ..
        }
    )));
    let feedback = AdapterFeedback {
        commands: reset
            .commands
            .iter()
            .filter(|p| p.command.unit() == UnitId(6))
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(2);
    team.step(&s, &feedback).unwrap();
    s.tick = Tick(15);
    let out = team.step(&s, &AdapterFeedback::default()).unwrap();
    assert!(out.commands.iter().any(|p| matches!(p.command,
        CoreCommand::CombatIntent { unit: UnitId(6), destination: Some(goal), .. }
            if goal.x > 260. && goal.distance(request.position) < 450.)));
}

#[test]
fn mobile_builder_escort_does_not_broaden_normal_missionbook_authority() {
    let s = snapshot(0);
    let mut book = MissionBook::default();
    book.set_legal_targets(&s);
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Defend,
        Tick(0),
        Tick(900),
        config().authority,
    );
    order.deadline = Tick(900);
    order.target = Some(UnitId(1));
    order.success = SuccessCondition::ProtectUntil {
        target: UnitId(1),
        tick: Tick(900),
    };
    assert_eq!(
        book.apply(order, Tick(0)).result,
        AckResult::Rejected(CoreError::InvalidTarget)
    );
}

#[test]
fn construction_priority_retires_owned_raid_and_waits_for_reserve_reset() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(6, "armpw", UnitRole::Combat, 250.));
    s.own_movement_classes.insert(UnitId(6), "bot".into());
    s.contacts.push(contact(90, Some("armlab")));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let raid = team.missions()[0].0;
    team.transfer_reserve(UnitId(6), raid, s.tick).unwrap();
    let raid_token = team.roster().token(UnitId(6)).unwrap();
    let request = forward_request();
    let events = ops
        .update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event == "construction_security_raid_retasked")
    );
    let guard = team.missions()[0].0;
    assert_ne!(guard, raid);
    assert!(team.missions()[0].1.priority > 180);
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    assert!(team.roster().token(UnitId(6)).unwrap().epoch > raid_token.epoch);
    s.tick = Tick(1);
    let reset = team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(team.missions().len(), 1);
    let feedback = AdapterFeedback {
        commands: reset
            .commands
            .iter()
            .filter(|p| p.command.unit() == UnitId(6))
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(2);
    team.step(&s, &feedback).unwrap();
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(Some(guard)));
}

#[test]
fn construction_security_is_opt_in_home_unblocked_and_wait_bounded() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(team.missions().is_empty());
    let mut home = forward_request();
    home.position = s.units[0].position;
    ops.update_construction_security(&mut team, &s, &[home], &security())
        .unwrap();
    assert!(team.missions().is_empty());
    let request = forward_request();
    ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    assert_eq!(team.missions().len(), 1);
    s.tick = Tick(301);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let events = ops
        .update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
        .unwrap();
    assert!(
        events
            .iter()
            .any(|e| e.event == "construction_security_unavailable")
    );
    assert!(team.missions().is_empty());
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert!(team.missions().is_empty());
}

#[test]
fn construction_completion_and_removed_request_retire_guards() {
    for completed in [false, true] {
        let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
        let mut team = team();
        let mut s = snapshot(0);
        let mut request = forward_request();
        team.step(&s, &AdapterFeedback::default()).unwrap();
        ops.update_construction_security(&mut team, &s, std::slice::from_ref(&request), &security())
            .unwrap();
        let first = team.missions()[0].0;
        s.tick = Tick(1);
        let requests = if completed {
            s.units.push(own(20, "armmex", UnitRole::Structure, 700.));
            request.frame = Some(UnitId(20));
            request.finished = true;
            vec![request]
        } else {
            vec![]
        };
        team.step(&s, &AdapterFeedback::default()).unwrap();
        ops.update_construction_security(&mut team, &s, &requests, &security())
            .unwrap();
        assert!(!team.missions().iter().any(|(id, ..)| *id == first));
        if completed {
            ops.update(&mut team, &s).unwrap();
            assert!(
                team.missions()
                    .iter()
                    .any(|(_, order, ..)| order.kind == MissionKind::Defend
                        && order.target == Some(UnitId(20)))
            );
        }
    }
}

#[test]
fn ingress_witness_capture_is_off_unless_the_host_opts_in() {
    for enabled in [false, true] {
        let mut ops = OpeningOperations::new(config(), capabilities())
            .unwrap()
            .with_ingress_witness_capture(enabled);
        let mut team = team();
        let mut s = snapshot(0);
        s.units.push(own(100, "armmex", UnitRole::Structure, 200.));
        team.step(&s, &AdapterFeedback::default()).unwrap();
        ops.update(&mut team, &s).unwrap();
        let spec = ops.specs().next().expect("a platoon is spawned for the structure");
        assert_eq!(spec.settings.ingress_witness_capture, enabled);
    }
}

#[test]
fn codex_review_construction_guard_inherits_the_same_host_witness_opt_in() {
    for enabled in [false,true] {
        let mut ops=OpeningOperations::new(config(),capabilities()).unwrap().with_ingress_witness_capture(enabled);
        let mut team=team();let mut s=snapshot(0);
        s.units.push(own(5,"armflea",UnitRole::Combat,250.));
        s.units.push(own(6,"armpw",UnitRole::Combat,250.));
        s.own_movement_classes.insert(UnitId(6),"bot".into());
        let mut request=forward_request();request.frame=Some(UnitId(20));
        team.step(&s,&AdapterFeedback::default()).unwrap();
        ops.update_construction_security(&mut team,&s,&[request],&security()).unwrap();
        let guard=ops.specs().find(|p|p.settings.mission==MissionKind::Hold).unwrap();
        assert_eq!(guard.settings.ingress_witness_capture,enabled,"every child ownership path must use the same passive host opt-in");
    }
}
