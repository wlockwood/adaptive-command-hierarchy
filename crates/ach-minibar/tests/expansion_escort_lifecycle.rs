//! ACH-1142: lifecycle of construction escorts at several simultaneous
//! forward sites. These exercise `OpeningOperations::update_construction_security`
//! against real TeamRuntime ownership; they deliberately make no nominal
//! fire/safety assertions (actual admission remains `security.rs`).
use ach_core::{opening::ConstructionCapability, team::*, terrain::*, *};
use ach_minibar::opening::{
    ConstructionSecurityConfig, OpeningOperations, OpeningOperationsConfig, ProtectedSiteRequest,
};
use std::{collections::BTreeMap, sync::Arc};

fn config_with(authority: Region, survey: Region) -> OpeningOperationsConfig {
    OpeningOperationsConfig {
        authority,
        enemy_survey: survey,
        deadline: Tick(900),
        scout_definitions: vec!["armflea".into()],
        defend_value: 70.,
        raid_value: 400.,
        seed: 17,
    }
}
fn config() -> OpeningOperationsConfig {
    config_with(
        Region {
            center: Point2::new(500., 500.),
            radius: 710.,
        },
        Region {
            center: Point2::new(800., 800.),
            radius: 100.,
        },
    )
}
fn capabilities() -> Arc<BTreeMap<String, ConstructionCapability>> {
    Arc::new(
        [(
            "armlab".to_string(),
            ConstructionCapability {
                build_distance: 0.,
                footprint: [6, 6],
                extracts_metal: 0.,
                extract_range: 0.,
                upkeep: ResourceAmount::default(),
            },
        )]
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
fn own(id: u64, name: &str, role: UnitRole, x: f32, z: f32) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position: Point2::new(x, z),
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
fn terrain_snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1000., 1000.));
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
fn add_combat(s: &mut ActorSnapshot, id: u64, name: &str, x: f32, z: f32) {
    s.units.push(own(id, name, UnitRole::Combat, x, z));
    s.own_movement_classes.insert(UnitId(id), "bot".into());
}
/// Builders 1..=3 at home; armed reserve 6 (near site A), 7 (near site B), 8
/// (central spare); dedicated scout 5 deliberately nearest to site A.
fn world() -> ActorSnapshot {
    let mut s = terrain_snapshot(0);
    s.units
        .push(own(1, "armcom", UnitRole::Builder, 180., 200.));
    s.units
        .push(own(2, "armcom", UnitRole::Builder, 180., 230.));
    s.units
        .push(own(3, "armcom", UnitRole::Builder, 180., 260.));
    add_combat(&mut s, 5, "armflea", 690., 210.);
    add_combat(&mut s, 6, "armpw", 650., 200.);
    add_combat(&mut s, 7, "armpw", 200., 650.);
    add_combat(&mut s, 8, "armpw", 300., 300.);
    s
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
fn site_a() -> ProtectedSiteRequest {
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
fn site_b() -> ProtectedSiteRequest {
    ProtectedSiteRequest {
        job: JobId(71),
        builder: UnitId(2),
        definition: "armmex".into(),
        position: Point2::new(200., 700.),
        frame: None,
        finished: false,
        completed: false,
    }
}
fn step(team: &mut TeamRuntime, s: &ActorSnapshot) {
    team.step(s, &AdapterFeedback::default()).unwrap();
}
fn has(events: &[DecisionEvent], name: &str, detail: &str) -> bool {
    events
        .iter()
        .any(|e| e.event == name && e.detail.contains(detail))
}
fn count(events: &[DecisionEvent], name: &str) -> usize {
    events.iter().filter(|e| e.event == name).count()
}
/// The platoon whose Hold mission occupies exactly `at`.
fn guard_at(team: &TeamRuntime, at: Point2) -> PlatoonId {
    team.missions()
        .into_iter()
        .find(|(_, o, ..)| {
            matches!(o.success, SuccessCondition::OccupyUntil { region, .. } if region.center == at)
        })
        .unwrap_or_else(|| panic!("no Hold guard at {at:?}"))
        .0
}
fn members(team: &TeamRuntime, id: PlatoonId) -> Vec<UnitId> {
    team.assignments()
        .members(Some(id))
        .into_iter()
        .collect::<Vec<_>>()
}
fn mission_of(team: &TeamRuntime, id: PlatoonId) -> Option<MissionOrder> {
    team.missions()
        .into_iter()
        .find(|(p, ..)| *p == id)
        .map(|(_, o, ..)| o)
}
fn stage_two_sites() -> (
    OpeningOperations,
    TeamRuntime,
    ActorSnapshot,
    PlatoonId,
    PlatoonId,
) {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let s = world();
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    let a = guard_at(&team, site_a().position);
    let b = guard_at(&team, site_b().position);
    (ops, team, s, a, b)
}

#[test]
fn completed_forward_asset_keeps_its_in_transit_escort_instead_of_empty_home_defense() {
    let mut s = terrain_snapshot(0);
    s.units
        .push(own(1, "armcom", UnitRole::Builder, 700., 200.));
    s.units
        .push(own(20, "armlab", UnitRole::Factory, 180., 200.));
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    let home = team.missions()[0].0;
    // Existing home protection is empty when the forward guard gets its unit.
    s.tick = Tick(1);
    add_combat(&mut s, 6, "armpw", 300., 200.);
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    let mut request = site_a();
    request.definition = "armlab".into();
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
        .unwrap();
    let guard = guard_at(&team, request.position);
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    let token = team.roster().token(UnitId(6)).unwrap();
    let deadline = mission_of(&team, guard).unwrap().deadline;

    // Completion precedes active-frame observation by one tick in native runs.
    s.tick = Tick(2);
    let mut frame = own(21, "armlab", UnitRole::Factory, 700., 200.);
    frame.active = false;
    s.units.push(frame);
    request.frame = Some(UnitId(21));
    request.finished = true;
    request.completed = true;
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
        .unwrap();
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(Some(guard)));
    assert_eq!(team.roster().token(UnitId(6)).unwrap(), token);

    s.tick = Tick(3);
    s.units.last_mut().unwrap().active = true;
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
        .unwrap();
    let completed = mission_of(&team, guard).unwrap();
    assert_eq!(completed.kind, MissionKind::Defend);
    assert_eq!(completed.target, Some(UnitId(21)));
    assert_eq!(completed.priority, 100);
    assert_eq!(completed.deadline, deadline);
    assert_eq!(team.roster().token(UnitId(6)).unwrap(), token);
    assert!(members(&team, home).is_empty());
    assert_eq!(
        team.missions()
            .iter()
            .filter(|(_, order, ..)| order.kind == MissionKind::Defend
                && order.target == Some(UnitId(21)))
            .count(),
        1
    );
    // Finished history and builder loss no longer own the completed defense.
    s.tick = Tick(4);
    s.units.retain(|unit| unit.id != UnitId(1));
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
        .unwrap();
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    // The ordinary asset lifecycle owns cleanup after successful conversion.
    s.tick = Tick(5);
    s.units.retain(|unit| unit.id != UnitId(21));
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert!(mission_of(&team, guard).is_none());
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
}

fn completed_factory_fixture() -> (
    OpeningOperations,
    TeamRuntime,
    ActorSnapshot,
    ProtectedSiteRequest,
    PlatoonId,
) {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let s = world();
    let mut request = site_a();
    request.definition = "armlab".into();
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
        .unwrap();
    let guard = guard_at(&team, request.position);
    (ops, team, s, request, guard)
}

#[test]
fn completed_frame_activation_wait_is_two_ticks_and_never_renews_original_deadline() {
    for (near_deadline, activate_late) in
        [(false, false), (false, true), (true, false), (true, true)]
    {
        let (mut ops, mut team, mut s, mut request, guard) = completed_factory_fixture();
        let mut frame = own(21, "armlab", UnitRole::Factory, 700., 200.);
        frame.active = false;
        s.units.push(frame);
        request.frame = Some(UnitId(21));
        request.finished = true;
        request.completed = true;
        let first = if near_deadline { 299 } else { 1 };
        s.tick = Tick(first);
        step(&mut team, &s);
        ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
            .unwrap();
        assert_eq!(members(&team, guard), vec![UnitId(6)]);
        assert_eq!(mission_of(&team, guard).unwrap().deadline, Tick(300));
        if !near_deadline {
            s.tick = Tick(first + 2);
            step(&mut team, &s);
            ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
                .unwrap();
            assert_eq!(members(&team, guard), vec![UnitId(6)]);
        }
        s.tick = Tick(if near_deadline { 300 } else { first + 3 });
        s.units.last_mut().unwrap().active = activate_late;
        step(&mut team, &s);
        ops.update_construction_security(&mut team, &s, &[request], &security())
            .unwrap();
        assert!(mission_of(&team, guard).is_none());
        assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    }
}

#[test]
fn failed_completed_asset_revision_retains_job_membership_and_can_retry() {
    let (mut ops, mut team, mut s, mut request, guard) = completed_factory_fixture();
    let token = team.roster().token(UnitId(6)).unwrap();
    s.units
        .push(own(21, "armlab", UnitRole::Factory, 700., 200.));
    request.frame = Some(UnitId(21));
    request.finished = true;
    request.completed = true;
    s.tick = Tick(1); // no team observation: parent revision must fail
    assert!(
        ops.update_construction_security(&mut team, &s, &[request.clone()], &security())
            .is_err()
    );
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    assert_eq!(team.roster().token(UnitId(6)), Some(token));
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert_eq!(mission_of(&team, guard).unwrap().target, Some(UnitId(21)));
    assert_eq!(team.roster().token(UnitId(6)), Some(token));
}

#[test]
fn terminal_unsuccessful_job_does_not_handoff_even_with_a_matching_active_frame() {
    let (mut ops, mut team, mut s, mut request, guard) = completed_factory_fixture();
    s.units
        .push(own(21, "armlab", UnitRole::Factory, 700., 200.));
    request.frame = Some(UnitId(21));
    request.finished = true;
    request.completed = false; // canceled/lost/rejected are deliberately distinct
    s.tick = Tick(1);
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert!(mission_of(&team, guard).is_none());
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
}

#[test]
fn completed_handoff_does_not_duplicate_an_independent_asset_defense() {
    let (mut ops, mut team, mut s, mut request, guard) = completed_factory_fixture();
    s.units
        .push(own(21, "armlab", UnitRole::Factory, 700., 200.));
    request.frame = Some(UnitId(21));
    request.finished = true;
    request.completed = true;
    s.tick = Tick(1);
    step(&mut team, &s);
    // The frame was first observed already active, so Operations established
    // independent protection before this guard learned the exact frame id.
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[request], &security())
        .unwrap();
    assert!(mission_of(&team, guard).is_none());
    assert_eq!(
        team.missions()
            .iter()
            .filter(|(_, order, ..)| order.kind == MissionKind::Defend
                && order.target == Some(UnitId(21)))
            .count(),
        1
    );
}

#[test]
fn two_concurrent_sites_get_disjoint_local_armed_guards_and_scouts_stay_free() {
    let (mut ops, mut team, mut s, a, b) = stage_two_sites();
    assert_ne!(a, b);
    assert_eq!(team.missions().len(), 2);
    // Greedy by public route ETA: each site gets the armed unit actually near
    // it, never a unit that is merely closer to the other, and one armed
    // unit already meets the 40-value requirement so no unit is over-drafted.
    assert_eq!(members(&team, a), vec![UnitId(6)]);
    assert_eq!(members(&team, b), vec![UnitId(7)]);
    assert_eq!(team.assignments().assignment(UnitId(8)), Some(None));
    // The dedicated scout is closest to site A and unarmed-by-policy: it is
    // never spent as an expendable guard, neither now nor on later passes.
    assert_eq!(team.assignments().assignment(UnitId(5)), Some(None));
    for spec in ops.specs() {
        assert!(
            spec.settings.scouting.jobs.is_empty(),
            "guards must not be handed recon jobs"
        );
    }
    s.tick = Tick(1);
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    assert_eq!(team.assignments().assignment(UnitId(5)), Some(None));
    assert_eq!(members(&team, a), vec![UnitId(6)]);
    assert_eq!(members(&team, b), vec![UnitId(7)]);
}

#[test]
fn builder_frame_converts_only_its_own_site_to_protecting_that_builder() {
    let (mut ops, mut team, mut s, a, b) = stage_two_sites();
    let token = team.roster().token(UnitId(6)).unwrap();
    s.tick = Tick(1);
    s.units[0].position = site_a().position;
    let mut frame = own(20, "armmex", UnitRole::Structure, 700., 200.);
    frame.active = false;
    s.units.push(frame);
    let mut request = site_a();
    request.frame = Some(UnitId(20));
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[request.clone(), site_b()], &security())
        .unwrap();
    assert_eq!(
        count(&events, "construction_security_protecting_builder"),
        1
    );
    let order_a = mission_of(&team, a).unwrap();
    assert_eq!(order_a.kind, MissionKind::Defend);
    assert_eq!(order_a.target, Some(UnitId(1)));
    let order_b = mission_of(&team, b).unwrap();
    assert_eq!(order_b.kind, MissionKind::Hold);
    assert_eq!(order_b.target, None);
    // The revision keeps the same tactical context and the same members.
    assert_eq!(team.roster().token(UnitId(6)), Some(token));
    assert_eq!(members(&team, a), vec![UnitId(6)]);
    // Idempotent for the same snapshot: no new events, commands or churn.
    let again = ops
        .update_construction_security(&mut team, &s, &[request, site_b()], &security())
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
}

#[test]
fn force_loss_requests_replacement_without_renewing_the_absolute_deadline() {
    let (mut ops, mut team, mut s, a, b) = stage_two_sites();
    assert_eq!(mission_of(&team, a).unwrap().deadline, Tick(300));
    // Site A's only guard dies.
    s.tick = Tick(100);
    s.units.retain(|u| u.id != UnitId(6));
    s.own_movement_classes.remove(&UnitId(6));
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    assert!(team.missions().iter().any(|(id, ..)| *id == a));
    assert!(
        !mission_of(&team, a).is_none()
            && !team
                .missions()
                .iter()
                .any(|(id, _, st, _)| *id == a && st.terminal()),
        "lost force blocks for replacements, it does not terminate the escort"
    );
    assert_eq!(
        mission_of(&team, a).unwrap().deadline,
        Tick(300),
        "force loss must not restart the clock"
    );
    // The central spare is the replacement; site B's guard is untouched.
    let live: Vec<_> = members(&team, a)
        .into_iter()
        .filter(|u| s.own(*u).is_some())
        .collect();
    assert_eq!(
        live,
        vec![UnitId(8)],
        "dead member is replaced, not counted"
    );
    assert_eq!(members(&team, b), vec![UnitId(7)]);
    assert!(has(
        &events,
        "construction_operations_combat_allocated",
        "platoon"
    ));
    // At the original horizon both escorts retire and release their forces.
    s.tick = Tick(300);
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    assert_eq!(count(&events, "construction_security_unavailable"), 2);
    assert!(team.missions().is_empty());
    assert_eq!(ops.specs().count(), 0);
    for unit in [7, 8] {
        assert_eq!(team.assignments().assignment(UnitId(unit)), Some(None));
    }
    // Fresh armed reserve and many later ticks never restage an expired job.
    add_combat(&mut s, 9, "armpw", 690., 200.);
    for tick in [400, 450, 600] {
        s.tick = Tick(tick);
        step(&mut team, &s);
        let events = ops
            .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
            .unwrap();
        assert!(events.is_empty(), "{events:?}");
        assert!(team.missions().is_empty());
    }
}

#[test]
fn builder_loss_cancels_only_that_site_and_cancelled_project_releases_the_other() {
    let (mut ops, mut team, mut s, a, b) = stage_two_sites();
    let token = team.roster().token(UnitId(6)).unwrap();
    // Builder 1 dies mid-trip: site A retires, site B is unaffected.
    s.tick = Tick(1);
    s.units.retain(|u| u.id != UnitId(1));
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    assert!(has(
        &events,
        "construction_security_retired",
        "builder_lost"
    ));
    assert!(mission_of(&team, a).is_none());
    assert!(mission_of(&team, b).is_some());
    assert_eq!(members(&team, b), vec![UnitId(7)]);
    assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
    assert!(team.roster().token(UnitId(6)).unwrap().epoch > token.epoch);
    // The dead job stays dead for as long as the caller keeps reporting it.
    for tick in [2, 3] {
        s.tick = Tick(tick);
        step(&mut team, &s);
        let events = ops
            .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
            .unwrap();
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(team.missions().len(), 1);
    }
    // The project at site B is cancelled (finished without a frame).
    s.tick = Tick(4);
    step(&mut team, &s);
    let mut cancelled = site_b();
    cancelled.finished = true;
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a(), cancelled.clone()], &security())
        .unwrap();
    assert!(has(&events, "construction_security_retired", "completed"));
    assert!(team.missions().is_empty());
    assert_eq!(ops.specs().count(), 0);
    assert_eq!(team.assignments().assignment(UnitId(7)), Some(None));
    // Retained finished history neither restages nor holds anything.
    s.tick = Tick(5);
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a(), cancelled], &security())
        .unwrap();
    assert!(events.is_empty(), "{events:?}");
    assert!(team.missions().is_empty());
}

#[test]
fn reassigned_job_retires_old_builders_guard_and_one_builder_never_holds_two_live_jobs() {
    let (mut ops, mut team, mut s, a, b) = stage_two_sites();
    let before = team.missions();
    // A second live job for builder 1 is refused as a whole, atomically.
    let mut thief = site_b();
    thief.builder = UnitId(1);
    assert_eq!(
        ops.update_construction_security(&mut team, &s, &[site_a(), thief], &security()),
        Err(CoreError::Duplicate)
    );
    assert_eq!(team.missions(), before);
    // Handing job A to builder 3 is an assignment change, never a transfer of
    // the old guard to a different builder.
    s.tick = Tick(1);
    step(&mut team, &s);
    let mut moved = site_a();
    moved.builder = UnitId(3);
    let events = ops
        .update_construction_security(&mut team, &s, &[moved.clone(), site_b()], &security())
        .unwrap();
    assert!(has(
        &events,
        "construction_security_retired",
        "assignment_changed"
    ));
    assert!(mission_of(&team, a).is_none());
    assert!(mission_of(&team, b).is_some());
    assert!(
        team.missions()
            .iter()
            .all(|(_, o, ..)| o.target != Some(UnitId(1)) && o.target != Some(UnitId(3)))
    );
    s.tick = Tick(2);
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[moved, site_b()], &security())
        .unwrap();
    assert_eq!(
        team.missions().len(),
        1,
        "no re-staging for the changed job"
    );
}

#[test]
fn stale_snapshot_is_rejected_without_mutation_and_same_tick_is_idempotent() {
    let (mut ops, mut team, s, a, _) = stage_two_sites();
    let missions = team.missions();
    let token = team.roster().token(UnitId(6)).unwrap();
    // The same observation again changes nothing.
    let again = ops
        .update_construction_security(&mut team, &s, &[site_a(), site_b()], &security())
        .unwrap();
    assert!(again.is_empty(), "{again:?}");
    assert_eq!(team.missions(), missions);
    // Move forward, then present an older observation (even with a retire-worthy
    // request set): rejected before any state changes.
    let mut later = s.clone();
    later.tick = Tick(10);
    step(&mut team, &later);
    ops.update_construction_security(&mut team, &later, &[site_a(), site_b()], &security())
        .unwrap();
    let mut stale = s.clone();
    stale.tick = Tick(9);
    let mut finished = site_a();
    finished.finished = true;
    assert_eq!(
        ops.update_construction_security(&mut team, &stale, &[finished, site_b()], &security()),
        Err(CoreError::StaleRevision)
    );
    assert!(mission_of(&team, a).is_some());
    assert_eq!(team.roster().token(UnitId(6)), Some(token));
}

#[test]
fn failed_retirement_is_retryable_and_never_orphans_a_live_guard() {
    for removed in [false, true] {
        let (mut ops, mut team, mut s, a, b) = stage_two_sites();
        let mut finished = site_a();
        finished.finished = true;
        let requests = if removed {
            vec![site_b()]
        } else {
            vec![finished, site_b()]
        };
        // The team has not observed this tick yet, so retirement is refused.
        s.tick = Tick(1);
        assert!(
            ops.update_construction_security(&mut team, &s, &requests, &security())
                .is_err()
        );
        assert!(mission_of(&team, a).is_some(), "mission is still live");
        step(&mut team, &s);
        let events = ops
            .update_construction_security(&mut team, &s, &requests, &security())
            .unwrap();
        assert!(
            has(&events, "construction_security_retired", "platoon Some"),
            "the retry must still know which mission to release: {events:?}"
        );
        assert!(mission_of(&team, a).is_none(), "removed={removed}");
        assert!(mission_of(&team, b).is_some());
        // Exactly one guard spec remains and it still belongs to a tracked job.
        assert_eq!(ops.specs().count(), 1);
        assert_eq!(team.assignments().assignment(UnitId(6)), Some(None));
        // Site B's absolute deadline survived the failed pass.
        assert_eq!(mission_of(&team, b).unwrap().deadline, Tick(300));
    }
}

#[test]
fn site_on_the_authority_edge_is_suppressed_without_aborting_other_sites() {
    let authority = Region {
        center: Point2::new(500., 500.),
        radius: 500.,
    };
    let survey = Region {
        center: Point2::new(600., 500.),
        radius: 50.,
    };
    let mut ops = OpeningOperations::new(config_with(authority, survey), capabilities()).unwrap();
    let mut team = team();
    let mut s = terrain_snapshot(0);
    s.units
        .push(own(1, "armcom", UnitRole::Builder, 180., 200.));
    s.units
        .push(own(2, "armcom", UnitRole::Builder, 180., 230.));
    add_combat(&mut s, 6, "armpw", 700., 300.);
    step(&mut team, &s);
    let mut edge = site_a();
    edge.position = Point2::new(1000., 500.);
    let mut ordinary = site_b();
    ordinary.position = Point2::new(800., 300.);
    let events = ops
        .update_construction_security(
            &mut team,
            &s,
            &[edge.clone(), ordinary.clone()],
            &security(),
        )
        .expect("one unguardable site must not fail the whole pass");
    assert!(has(
        &events,
        "construction_security_unavailable",
        "site_outside_escort_authority"
    ));
    assert_eq!(team.missions().len(), 1);
    let guard = guard_at(&team, ordinary.position);
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    // Stable on later passes: no repeated events, no second platoon id burned.
    s.tick = Tick(1);
    step(&mut team, &s);
    let events = ops
        .update_construction_security(&mut team, &s, &[edge, ordinary], &security())
        .unwrap();
    assert!(events.is_empty(), "{events:?}");
    assert_eq!(team.missions().len(), 1);
}

#[test]
fn guards_only_draw_reserve_and_never_take_scouts_or_assigned_home_defenders() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = terrain_snapshot(0);
    s.units
        .push(own(1, "armcom", UnitRole::Builder, 180., 200.));
    s.units
        .push(own(10, "armlab", UnitRole::Factory, 200., 200.));
    add_combat(&mut s, 9, "armpw", 230., 200.); // becomes the home defender
    add_combat(&mut s, 6, "armpw", 650., 200.); // only reserve candidate
    s.own_sight_ranges.insert(UnitId(5), 300.);
    add_combat(&mut s, 5, "armflea", 690., 210.);
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    let home = team
        .missions()
        .into_iter()
        .find(|(_, o, ..)| o.kind == MissionKind::Defend && o.target == Some(UnitId(10)))
        .expect("home factory defense")
        .0;
    team.transfer_reserve(UnitId(9), home, s.tick).unwrap();
    let defender = team.roster().token(UnitId(9)).unwrap();
    let events = ops
        .update_construction_security(&mut team, &s, &[site_a()], &security())
        .unwrap();
    let guard = guard_at(&team, site_a().position);
    // Priority: a staged far-site escort outranks an unfilled home Defend for
    // fresh reserve (priority 220 vs 100)... but the escort never reaches
    // into the home platoon's existing members.
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    assert_eq!(team.assignments().assignment(UnitId(9)), Some(Some(home)));
    assert_eq!(team.roster().token(UnitId(9)), Some(defender));
    // Scouts are reserve-only recon assets, never escorts.
    assert!(!members(&team, guard).contains(&UnitId(5)));
    assert_eq!(count(&events, "construction_security_raid_retasked"), 0);
    // Reserve arriving later feeds the still-unfilled home Defend after the
    // escort is satisfied, rather than over-drafting the escort.
    s.tick = Tick(1);
    add_combat(&mut s, 8, "armpw", 300., 300.);
    step(&mut team, &s);
    ops.update_construction_security(&mut team, &s, &[site_a()], &security())
        .unwrap();
    assert_eq!(members(&team, guard), vec![UnitId(6)]);
    assert_eq!(team.assignments().assignment(UnitId(8)), Some(Some(home)));
    assert_ne!(team.assignments().assignment(UnitId(5)), Some(Some(guard)));
}

#[test]
fn finished_history_never_holds_platoons_or_blocks_a_raid_but_a_live_request_does() {
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = world();
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(800., 800.),
        identity: Some("armlab".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    step(&mut team, &s);
    let history: Vec<_> = (60..64)
        .map(|job| ProtectedSiteRequest {
            job: JobId(job),
            builder: UnitId(1), // retained constructor identity is legitimate
            definition: "armmex".into(),
            position: Point2::new(700., 200.),
            frame: None,
            finished: true,
            completed: false,
        })
        .collect();
    ops.update_construction_security(&mut team, &s, &history, &security())
        .unwrap();
    assert!(team.missions().is_empty());
    assert_eq!(ops.specs().count(), 0);
    // Completed jobs do not suppress opening Operations.
    ops.update(&mut team, &s).unwrap();
    assert!(
        team.missions()
            .iter()
            .any(|(_, o, ..)| o.kind == MissionKind::Raid)
    );
    // A live escort request does: construction protection comes first.
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = self::team();
    step(&mut team, &s);
    let mut with_live = history.clone();
    with_live.push(site_b());
    ops.update_construction_security(&mut team, &s, &with_live, &security())
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(
        team.missions()
            .iter()
            .all(|(_, o, ..)| o.kind != MissionKind::Raid)
    );
    assert_eq!(team.missions().len(), 1);
}
