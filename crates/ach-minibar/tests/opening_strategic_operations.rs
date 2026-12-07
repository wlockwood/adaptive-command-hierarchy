use ach_core::strategic_opening::*;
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

fn intent(defense_first: bool) -> StrategicIntent {
    StrategicIntent {
        epoch: 1,
        revision: 1,
        posture: if defense_first {
            StrategicPosture::ReinforceDefense
        } else {
            StrategicPosture::ApplyPressure
        },
        reason: StrategicReason::Assignment,
        valid_until: Tick(800),
        defense_priority: if defense_first { 200 } else { 80 },
        raid_priority: if defense_first { 80 } else { 200 },
        defense_demand_multiplier: 1.,
        raid_demand_multiplier: 1.,
        doctrine_action: None,
        caps: CategoryAmounts::default(),
    }
}

fn competing() -> (OpeningOperations, TeamRuntime, ActorSnapshot) {
    let ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    let mut s = snapshot(0);
    s.units.push(own(10, "armlab", UnitRole::Factory, 200.));
    s.contacts.push(contact(90, Some("armmex")));
    for id in [6, 7] {
        s.units.push(own(id, "armpw", UnitRole::Combat, 300.));
        s.own_movement_classes.insert(UnitId(id), "bot".into());
    }
    team.step(&s, &AdapterFeedback::default()).unwrap();
    (ops, team, s)
}

// Removing effective-priority allocation makes the two real ownership outcomes equal.
#[test]
fn legitimate_intents_change_actual_reserve_allocation_between_simultaneous_contexts() {
    for (defense_first, expected) in [(true, MissionKind::Defend), (false, MissionKind::Raid)] {
        let (mut ops, mut team, s) = competing();
        ops.set_strategic_intent(&mut team, &s, &intent(defense_first))
            .unwrap();
        ops.update(&mut team, &s).unwrap();
        assert_eq!(team.missions().len(), 2);
        assert!(
            team.missions()
                .iter()
                .all(|(_, _, status, _)| !status.terminal())
        );
        let assigned = team.assignments().assignment(UnitId(6)).unwrap().unwrap();
        assert_eq!(
            team.missions()
                .iter()
                .find(|(id, ..)| *id == assigned)
                .unwrap()
                .1
                .kind,
            expected
        );
        assert_eq!(team.assignments().members(Some(assigned)).len(), 2);
    }
}

// Reissuing an order instead of changing allocation metadata changes the mission keys.
#[test]
fn priority_changes_preserve_mission_keys_owners_epochs_and_configured_base_demand() {
    let (mut ops, mut team, s) = competing();
    ops.set_strategic_intent(&mut team, &s, &intent(true))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    let before = team.missions();
    let owners = team.roster().records();
    let transfers = team.assignments().history().to_vec();
    let mut pressure = intent(false);
    pressure.epoch = 2;
    pressure.revision = 2;
    pressure.defense_demand_multiplier = 2.;
    ops.set_strategic_intent(&mut team, &s, &pressure).unwrap();
    assert!(
        ops.set_strategic_intent(&mut team, &s, &pressure)
            .unwrap()
            .is_empty()
    );
    assert_eq!(team.missions(), before);
    assert_eq!(team.roster().records(), owners);
    assert_eq!(team.assignments().history(), transfers);
    assert_eq!(
        ops.specs()
            .find(|p| p.settings.mission == MissionKind::Defend)
            .unwrap()
            .desired_combat_value,
        140.
    );
    ops.update(&mut team, &s).unwrap();
    assert_eq!(
        ops.specs()
            .find(|p| p.settings.mission == MissionKind::Defend)
            .unwrap()
            .desired_combat_value,
        140.
    );
}

// Unknown member values are unavailable; a complete known-empty objective set has no demand.
#[test]
fn feedback_distinguishes_known_absent_demand_from_unknown_profiles_and_pending_resets() {
    let (mut ops, mut team, s) = competing();
    assert_eq!(
        ops.strategic_shortfalls(&team, &s).unwrap(),
        (Some(0.), Some(0.))
    );
    ops.set_strategic_intent(&mut team, &s, &intent(true))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(
        ops.strategic_shortfalls(&team, &s).unwrap(),
        (Some(70.), Some(400.))
    );
    let mut unknown = s.clone();
    unknown.profiles.remove("armpw");
    assert_eq!(
        ops.strategic_shortfalls(&team, &unknown).unwrap(),
        (None, Some(400.))
    );
}

#[test]
fn missing_team_observation_cannot_be_reported_as_known_zero_feedback() {
    let ops = OpeningOperations::new(config(), capabilities()).unwrap();
    assert!(ops.strategic_shortfalls(&team(), &snapshot(0)).is_err());
}

#[test]
fn strategic_pressure_does_not_create_a_raid_from_an_anonymous_observation() {
    let (mut ops, mut team, mut s) = competing();
    s.contacts = vec![contact(90, None)];
    ops.set_strategic_intent(&mut team, &s, &intent(false))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    assert!(
        team.missions()
            .iter()
            .all(|(_, order, _, _)| order.kind != MissionKind::Raid)
    );
    assert_eq!(ops.strategic_shortfalls(&team, &s).unwrap().1, Some(0.));
}

// Bootstrap has no accepted intent yet; macro target legality must already apply.
#[test]
fn macro_bootstrap_refuses_anonymous_raids_before_first_intent_without_changing_legacy() {
    for macro_enabled in [false, true] {
        let (mut ops, mut team, mut s) = competing();
        s.contacts = vec![contact(90, None)];
        if macro_enabled {
            ops.enable_strategic_planning();
        }
        ops.update(&mut team, &s).unwrap();
        let raids: Vec<_> = team
            .missions()
            .into_iter()
            .filter(|(_, order, _, _)| order.kind == MissionKind::Raid)
            .collect();
        assert_eq!(
            raids.len(),
            usize::from(!macro_enabled),
            "bootstrap target mask must depend on configured macro mode, before any strategic decision"
        );
    }
}

#[test]
fn actual_reset_acknowledgment_changes_owned_support_feedback_even_after_raid_contact_loss() {
    let (mut ops, mut team, mut s) = competing();
    ops.set_strategic_intent(&mut team, &s, &intent(true))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    s.tick = Tick(1);
    let reset = team.step(&s, &AdapterFeedback::default()).unwrap();
    let feedback = AdapterFeedback {
        commands: reset
            .commands
            .iter()
            .map(|command| CommandResult {
                proposal: command.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(2);
    s.contacts.clear();
    team.step(&s, &feedback).unwrap();
    assert_eq!(
        ops.strategic_shortfalls(&team, &s).unwrap(),
        (Some(0.), Some(400.))
    );
}

// Accepting stale or expired authority would change live metadata without a legal intent.
#[test]
fn expired_stale_conflicting_and_guard_level_intents_are_rejected_without_mutation() {
    let (mut ops, mut team, s) = competing();
    ops.set_strategic_intent(&mut team, &s, &intent(true))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    let before = team.missions();
    let mut invalid = intent(false);
    assert!(ops.set_strategic_intent(&mut team, &s, &invalid).is_err());
    invalid.epoch = 2;
    invalid.revision = 2;
    invalid.valid_until = s.tick;
    assert!(ops.set_strategic_intent(&mut team, &s, &invalid).is_err());
    invalid.valid_until = Tick(800);
    invalid.defense_priority = 220;
    assert!(ops.set_strategic_intent(&mut team, &s, &invalid).is_err());
    assert_eq!(team.missions(), before);
}

// Ordinary priority cannot take members from a live guard or create a raid while it protects work.
#[test]
fn live_construction_guard_keeps_its_members_and_priority_under_pressure() {
    let (mut ops, mut team, s) = competing();
    let request = ProtectedSiteRequest {
        job: JobId(70),
        builder: UnitId(1),
        definition: "armmex".into(),
        position: Point2::new(700., 200.),
        frame: None,
        finished: false,
        completed: false,
    };
    let security = ConstructionSecurityConfig {
        home_center: Point2::new(180., 200.),
        home_radius: 100.,
        escort_radius: 120.,
        min_escort_value: 40.,
        deadline_ticks: 300,
    };
    ops.update_construction_security(&mut team, &s, &[request], &security)
        .unwrap();
    let guard = team
        .missions()
        .iter()
        .find(|(_, order, _, _)| order.kind == MissionKind::Hold)
        .unwrap()
        .0;
    let members = team.assignments().members(Some(guard));
    assert!(!members.is_empty());
    let tokens: Vec<_> = members
        .iter()
        .map(|unit| team.roster().token(*unit))
        .collect();
    ops.set_strategic_intent(&mut team, &s, &intent(false))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    assert_eq!(ops.specs().find(|p| p.id == guard).unwrap().priority, 220);
    assert_eq!(team.assignments().members(Some(guard)), members);
    assert_eq!(
        members
            .iter()
            .map(|unit| team.roster().token(*unit))
            .collect::<Vec<_>>(),
        tokens
    );
    assert!(
        team.missions()
            .iter()
            .all(|(_, order, _, _)| order.kind != MissionKind::Raid)
    );
}

// Updating strategic priority must not revive a failed objective before normal retirement.
#[test]
fn terminal_asset_context_stays_terminal_and_is_retired_normally() {
    let (mut ops, mut team, mut s) = competing();
    ops.set_strategic_intent(&mut team, &s, &intent(true))
        .unwrap();
    ops.update(&mut team, &s).unwrap();
    let defense = team
        .missions()
        .iter()
        .find(|(_, order, _, _)| order.kind == MissionKind::Defend)
        .unwrap()
        .0;
    s.tick = Tick(1);
    s.units.retain(|u| u.id != UnitId(10));
    team.step(&s, &AdapterFeedback::default()).unwrap();
    let mut next = intent(false);
    next.epoch = 2;
    next.revision = 2;
    ops.set_strategic_intent(&mut team, &s, &next).unwrap();
    assert!(
        team.missions()
            .iter()
            .find(|(id, ..)| *id == defense)
            .unwrap()
            .2
            .terminal()
    );
    ops.update(&mut team, &s).unwrap();
    assert!(
        team.retired_opening_missions()
            .iter()
            .any(|(id, ..)| *id == defense)
    );
}

// The guard handoff resets legacy metadata, which must be repaired before ordinary fill.
#[test]
fn completed_guard_handoff_reapplies_current_strategy_before_ordinary_allocation() {
    let (mut ops, mut team, mut s) = competing();
    let mut frame = own(20, "armmex", UnitRole::Structure, 700.);
    frame.active = false;
    s.units.push(frame);
    let mut request = ProtectedSiteRequest {
        job: JobId(70),
        builder: UnitId(1),
        definition: "armmex".into(),
        position: Point2::new(700., 200.),
        frame: Some(UnitId(20)),
        finished: false,
        completed: false,
    };
    let security = ConstructionSecurityConfig {
        home_center: Point2::new(180., 200.),
        home_radius: 100.,
        escort_radius: 120.,
        min_escort_value: 40.,
        deadline_ticks: 300,
    };
    ops.update_construction_security(&mut team, &s, &[request.clone()], &security)
        .unwrap();
    let guard = team.missions()[0].0;
    let mut strategy = intent(true);
    strategy.defense_demand_multiplier = 1.5;
    ops.set_strategic_intent(&mut team, &s, &strategy).unwrap();
    s.tick = Tick(1);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(20))
        .unwrap()
        .active = true;
    request.completed = true;
    request.finished = true;
    team.step(&s, &AdapterFeedback::default()).unwrap();
    ops.update_construction_security(&mut team, &s, &[request], &security)
        .unwrap();
    let spec = ops.specs().find(|p| p.id == guard).unwrap();
    assert_eq!(spec.settings.target, Some(UnitId(20)));
    assert_eq!(spec.priority, 200);
    assert_eq!(spec.desired_combat_value, 105.);
}
