//! ACH-1185: a construction escort whose admission minimum (70) is one unit more than any single available
//! combat unit (69) must be satisfiable from lower-priority home defense, never left one unit short forever.
//! Pure TeamRuntime + OpeningOperations tests; no World, native process or Cargo target beyond the shared one.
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
                cost: if name == "armpw" {
                    ResourceAmount::new(54., 900.)
                } else {
                    ResourceAmount::new(50., 100.)
                },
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
fn security() -> ConstructionSecurityConfig {
    ConstructionSecurityConfig {
        home_center: Point2::new(180., 200.),
        home_radius: 100.,
        escort_radius: 120.,
        min_escort_value: 70.,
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

/// Home Defend platoon already holds pawn 6 (value 69) when the forward guard (priority 220, minimum 70) asks.
fn staged(second_pawn: bool) -> (OpeningOperations, TeamRuntime, ActorSnapshot, PlatoonId) {
    let mut s = terrain_snapshot(0);
    s.units
        .push(own(1, "armcom", UnitRole::Builder, 700., 200.));
    s.units
        .push(own(20, "armlab", UnitRole::Factory, 180., 200.));
    add_combat(&mut s, 6, "armpw", 270., 200.);
    let mut ops = OpeningOperations::new(config(), capabilities()).unwrap();
    let mut team = team();
    step(&mut team, &s);
    ops.update(&mut team, &s).unwrap();
    ops.update_construction_security(&mut team, &s, &[], &security())
        .unwrap();
    let home = team
        .missions()
        .into_iter()
        .find(|(_, o, ..)| o.kind == MissionKind::Defend && o.target == Some(UnitId(20)))
        .expect("home Defend platoon")
        .0;
    // Reserve handoff needs the team's reset acknowledgement; let home take pawn 6 before the forward request.
    for tick in 1..=30 {
        if members(&team, home) == vec![UnitId(6)] {
            break;
        }
        s.tick = Tick(tick);
        step(&mut team, &s);
        ops.update(&mut team, &s).unwrap();
        ops.update_construction_security(&mut team, &s, &[], &security())
            .unwrap();
    }
    assert_eq!(
        members(&team, home),
        vec![UnitId(6)],
        "precondition: home holds pawn 6"
    );
    if second_pawn {
        add_combat(&mut s, 7, "armpw", 270., 240.);
    }
    (ops, team, s, home)
}

/// Run the per-tick order the runner uses; returns every security event.
fn run_ticks(
    ops: &mut OpeningOperations,
    team: &mut TeamRuntime,
    s: &mut ActorSnapshot,
    ticks: u64,
) -> Vec<DecisionEvent> {
    let mut events = vec![];
    // The native adapter accepts the team's reset commands; without that echo reserve handoff stays gated.
    let mut feedback = AdapterFeedback::default();
    let first = s.tick.0 + 1;
    for tick in first..first + ticks {
        s.tick = Tick(tick);
        let out = team.step(s, &feedback).unwrap();
        feedback = AdapterFeedback {
            commands: out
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
        ops.update(team, s).unwrap();
        events.extend(
            ops.update_construction_security(team, s, &[site_a()], &security())
                .unwrap(),
        );
    }
    events
}

fn guard_value(team: &TeamRuntime, s: &ActorSnapshot, guard: PlatoonId) -> f64 {
    members(team, guard)
        .iter()
        .filter_map(|id| s.own(*id))
        .map(|u| {
            let p = &s.profiles[&u.definition];
            p.cost.metal + p.cost.energy / 60.
        })
        .sum()
}

#[test]
fn a_guard_one_unit_short_is_satisfied_from_lower_priority_home_defense() {
    let (mut ops, mut team, mut s, home) = staged(true);
    run_ticks(&mut ops, &mut team, &mut s, 60);
    let guard = guard_at(&team, site_a().position);
    assert!(
        guard_value(&team, &s, guard) >= 70.,
        "guard holds {:?} worth {}; home holds {:?}",
        members(&team, guard),
        guard_value(&team, &s, guard),
        members(&team, home)
    );
}

#[test]
fn no_unit_is_counted_in_two_platoons_and_ownership_stays_single() {
    let (mut ops, mut team, mut s, _) = staged(true);
    run_ticks(&mut ops, &mut team, &mut s, 60);
    for unit in [UnitId(6), UnitId(7)] {
        let owners: Vec<_> = team
            .missions()
            .into_iter()
            .filter(|(id, ..)| members(&team, *id).contains(&unit))
            .collect();
        assert!(owners.len() <= 1, "{unit:?} in {} platoons", owners.len());
    }
}

#[test]
fn scarce_force_never_strips_home_defense_for_a_guard_that_still_cannot_be_satisfied() {
    let (mut ops, mut team, mut s, home) = staged(false);
    let events = run_ticks(&mut ops, &mut team, &mut s, 60);
    assert_eq!(
        members(&team, home),
        vec![UnitId(6)],
        "home was stripped although total value is 69"
    );
    assert!(
        has(&events, "construction_security_evidence", "insufficient"),
        "scarcity must be reported"
    );
    assert_eq!(
        count(&events, "construction_security_lower_priority_retasked"),
        0
    );
}

#[test]
fn a_known_threat_at_the_home_asset_keeps_its_defense() {
    let (mut ops, mut team, mut s, home) = staged(true);
    s.contacts.push(Contact {
        id: UnitId(900),
        position: Point2::new(260., 200.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 10.,
    });
    let events = run_ticks(&mut ops, &mut team, &mut s, 60);
    assert_eq!(
        members(&team, home),
        vec![UnitId(6)],
        "home defended under a known threat was stripped"
    );
    assert_eq!(
        count(&events, "construction_security_lower_priority_retasked"),
        0
    );
}
