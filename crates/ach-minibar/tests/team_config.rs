use ach_core::{team::AllocationPolicy, *};
use ach_minibar::team::{ScenarioPlatoon, TeamScenario};
use std::collections::BTreeMap;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn fixture() -> (TeamScenario, BTreeMap<String, (u8, UnitId)>, ActorSnapshot) {
    let settings = |mission| BotConfig {
        mission,
        target: None,
        region: region(512., 512., 700.),
        rally: Point2::new(200., 500.),
        deadline: Tick(240),
        expires: Tick(270),
        budget: ResourceAmount::default(),
        platoon_policy: PlatoonPolicy::Coordinated,
        ..Default::default()
    };
    let scenario = TeamScenario {
        schema_version: 1,
        platoons: vec![
            ScenarioPlatoon {
                id: PlatoonId(1),
                settings: settings(MissionKind::Raid),
                members: vec!["raider".into()],
                target_name: Some("enemy-asset".into()),
                priority: 1,
                objective_region: region(850., 200., 100.),
                assembly_region: region(550., 200., 100.),
                desired_combat_value: 100.,
            },
            ScenarioPlatoon {
                id: PlatoonId(2),
                settings: settings(MissionKind::Defend),
                members: vec!["defender".into()],
                target_name: Some("own-asset".into()),
                priority: 2,
                objective_region: region(150., 800., 100.),
                assembly_region: region(180., 780., 100.),
                desired_combat_value: 200.,
            },
        ],
        reserve: vec!["reserve".into()],
        reserve_region: region(200., 500., 100.),
        allocation: AllocationPolicy::ReserveByShortfall,
        operations_interval: 30,
        budget: ResourceAmount::new(500., 1000.),
    };
    let names = BTreeMap::from([
        ("raider".into(), (0, UnitId(1))),
        ("defender".into(), (0, UnitId(2))),
        ("reserve".into(), (0, UnitId(3))),
        ("own-asset".into(), (0, UnitId(10))),
        ("enemy-asset".into(), (1, UnitId(99))),
    ]);
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    for (id, role, position) in [
        (1, UnitRole::Combat, Point2::new(300., 200.)),
        (2, UnitRole::Combat, Point2::new(200., 750.)),
        (3, UnitRole::Combat, Point2::new(200., 500.)),
        (10, UnitRole::Structure, Point2::new(150., 800.)),
    ] {
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position,
            health: 100.,
            max_health: 100.,
            active: true,
            role,
            range: if role == UnitRole::Combat { 150. } else { 0. },
            speed: if role == UnitRole::Combat { 60. } else { 0. },
        });
    }
    snapshot.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(850., 200.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    (scenario, names, snapshot)
}

#[test]
fn named_two_objectives_and_reserve_resolve_actual_ids_without_mutating_input() {
    let (scenario, names, snapshot) = fixture();
    let config = scenario.resolve(&names, &snapshot).unwrap();
    assert_eq!(config.platoons[0].members, vec![UnitId(1)]);
    assert_eq!(config.platoons[1].members, vec![UnitId(2)]);
    assert_eq!(config.platoons[0].settings.target, Some(UnitId(99)));
    assert_eq!(config.platoons[1].settings.target, Some(UnitId(10)));
    assert_eq!(config.reserve, vec![UnitId(3)]);
    assert_eq!(
        config.platoons[0].objective_region,
        scenario.platoons[0].objective_region
    );
    assert_eq!(
        config.platoons[1].assembly_region,
        scenario.platoons[1].assembly_region
    );
    assert_eq!(config.budget, scenario.budget);
    assert_eq!(config.allocation, AllocationPolicy::ReserveByShortfall);
    assert!(
        scenario
            .platoons
            .iter()
            .all(|p| p.settings.target.is_none())
    );
    config.validate().unwrap();
}

#[test]
fn membership_rejects_unknown_foreign_noncombat_dead_and_inactive_names() {
    for bad in ["missing", "enemy-asset", "own-asset", "dead", "inactive"] {
        let (mut scenario, mut names, mut snapshot) = fixture();
        for (name, id, active, health) in [("dead", 4, true, 0.), ("inactive", 5, false, 100.)] {
            let mut unit = snapshot.units[0].clone();
            unit.id = UnitId(id);
            unit.active = active;
            unit.health = health;
            snapshot.units.push(unit);
            names.insert(name.into(), (0, UnitId(id)));
        }
        scenario.platoons[0].members[0] = bad.into();
        let error = scenario.resolve(&names, &snapshot).unwrap_err().to_string();
        assert!(error.contains(bad), "{bad}: {error}");
    }
}

#[test]
fn duplicate_members_and_aliased_ids_are_rejected_across_all_assignments() {
    for reserve_duplicate in [false, true] {
        let (mut scenario, names, snapshot) = fixture();
        if reserve_duplicate {
            scenario.reserve.push("raider".into());
        } else {
            scenario.platoons[1].members.push("raider".into());
        }
        assert!(scenario.resolve(&names, &snapshot).is_err());
    }
    let (mut scenario, mut names, snapshot) = fixture();
    names.insert("alias".into(), (0, UnitId(1)));
    scenario.platoons[1].members.push("alias".into());
    assert!(scenario.resolve(&names, &snapshot).is_err());
}

#[test]
fn reserve_is_subject_to_the_same_membership_checks() {
    for bad in ["missing", "enemy-asset", "own-asset"] {
        let (mut scenario, names, snapshot) = fixture();
        scenario.reserve[0] = bad.into();
        assert!(scenario.resolve(&names, &snapshot).is_err(), "{bad}");
    }
}

#[test]
fn every_initial_living_combat_unit_requires_exactly_one_assignment() {
    let (mut scenario, names, snapshot) = fixture();
    scenario.reserve.clear();
    assert!(scenario.resolve(&names, &snapshot).is_err());
    let (scenario, names, mut snapshot) = fixture();
    let mut unnamed = snapshot.units[0].clone();
    unnamed.id = UnitId(42);
    snapshot.units.push(unnamed);
    assert!(scenario.resolve(&names, &snapshot).is_err());
}

#[test]
fn spawn_name_does_not_disclose_an_enemy_without_a_current_legal_contact() {
    for visibility in [None, Some(Visibility::Ghost), Some(Visibility::Remembered)] {
        let (scenario, names, mut snapshot) = fixture();
        if let Some(visibility) = visibility {
            snapshot.contacts[0].visibility = visibility;
        } else {
            snapshot.contacts.clear();
        }
        assert!(scenario.resolve(&names, &snapshot).is_err());
    }
    let (scenario, names, mut snapshot) = fixture();
    snapshot.contacts[0].id = UnitId(98);
    assert!(scenario.resolve(&names, &snapshot).is_err());
}

#[test]
fn defend_requires_own_living_active_stationary_noncombat_asset() {
    for invalid in 0..6 {
        let (mut scenario, names, mut snapshot) = fixture();
        match invalid {
            0 => scenario.platoons[1].target_name = Some("enemy-asset".into()),
            1 => snapshot.units[3].role = UnitRole::Combat,
            2 => snapshot.units[3].speed = 1.,
            3 => snapshot.units[3].health = 0.,
            4 => snapshot.units[3].active = false,
            _ => {
                snapshot.units.pop();
            }
        }
        assert!(
            scenario.resolve(&names, &snapshot).is_err(),
            "case {invalid}"
        );
    }
}

#[test]
fn target_contract_rejects_own_raid_unknown_missing_raw_or_outside_target() {
    for invalid in 0..5 {
        let (mut scenario, names, mut snapshot) = fixture();
        match invalid {
            0 => scenario.platoons[0].target_name = Some("own-asset".into()),
            1 => scenario.platoons[0].target_name = Some("missing".into()),
            2 => scenario.platoons[0].target_name = None,
            3 => scenario.platoons[0].settings.target = Some(UnitId(99)),
            _ => snapshot.contacts[0].position = Point2::new(700., 700.),
        }
        assert!(
            scenario.resolve(&names, &snapshot).is_err(),
            "case {invalid}"
        );
    }
}

#[test]
fn core_constraints_reject_unsupported_missions_production_and_invalid_regions() {
    for invalid in 0..7 {
        let (mut scenario, names, snapshot) = fixture();
        match invalid {
            0 => scenario.platoons[0].settings.mission = MissionKind::Hold,
            1 => scenario.platoons[0].settings.request_reinforcement = true,
            2 => scenario.platoons[0].settings.budget = ResourceAmount::new(1., 0.),
            3 => scenario.platoons[0].id = PlatoonId(0),
            4 => scenario.platoons[0].assembly_region = region(2000., 2000., 10.),
            5 => scenario.schema_version = 2,
            _ => scenario.platoons[0].settings.policy_teacher_rollout = true,
        }
        assert!(
            scenario.resolve(&names, &snapshot).is_err(),
            "case {invalid}"
        );
    }
}

#[test]
fn scout_jobs_require_actual_resolved_platoon_members() {
    let (mut scenario, names, snapshot) = fixture();
    scenario.platoons[0].settings.scouting = ach_core::scouting::ScoutingConfig {
        policy: ach_core::scouting::ScoutingPolicy::Evasive,
        jobs: vec![ach_core::scouting::ScoutJob {
            unit: UnitId(1),
            kind: ach_core::scouting::ScoutJobKind::Reconnaissance,
            from: Tick(0),
            until: None,
            area: None,
        }],
        ..Default::default()
    };
    scenario.resolve(&names, &snapshot).unwrap();
    scenario.platoons[0].settings.scouting.jobs[0].unit = UnitId(2);
    assert!(scenario.resolve(&names, &snapshot).is_err());
}

#[test]
fn invalid_snapshot_is_rejected_before_resolution() {
    let (scenario, names, mut snapshot) = fixture();
    snapshot.units[0].health = f32::NAN;
    assert!(scenario.resolve(&names, &snapshot).is_err());
}

#[test]
fn local_region_centers_must_be_inside_map_even_when_authority_and_placeholder_rally_are_valid() {
    for invalid in ["assembly", "reserve", "objective"] {
        let (mut scenario, names, snapshot) = fixture();
        for platoon in &mut scenario.platoons {
            // Broad authority may deliberately extend outside the map. The
            // local staging and objective centers must still be usable.
            platoon.settings.region.radius = 3000.;
        }
        match invalid {
            "assembly" => scenario.platoons[0].assembly_region = region(1500., 200., 100.),
            "reserve" => scenario.reserve_region = region(1500., 200., 100.),
            // Keep the disclosed target inside this region, so rejecting it
            // cannot accidentally rely on the existing target-position test.
            _ => scenario.platoons[0].objective_region = region(1500., 200., 800.),
        }
        let error = scenario.resolve(&names, &snapshot).unwrap_err().to_string();
        assert!(
            error.contains(invalid) && error.contains("map"),
            "{invalid}: {error}"
        );
    }
}

#[test]
fn broad_authority_and_local_region_radii_may_extend_past_map_edges() {
    let (mut scenario, names, snapshot) = fixture();
    for platoon in &mut scenario.platoons {
        platoon.settings.region.radius = 3000.;
    }
    scenario.platoons[0].assembly_region = region(10., 200., 100.);
    scenario.reserve_region = region(10., 500., 100.);
    scenario.resolve(&names, &snapshot).unwrap();
}

#[test]
fn scenario_serialization_is_deterministic_and_rejects_unknown_fields() {
    let (scenario, names, snapshot) = fixture();
    let json = serde_json::to_string(&scenario).unwrap();
    let decoded: TeamScenario = serde_json::from_str(&json).unwrap();
    assert_eq!(json, serde_json::to_string(&decoded).unwrap());
    assert_eq!(
        serde_json::to_value(scenario.resolve(&names, &snapshot).unwrap()).unwrap(),
        serde_json::to_value(decoded.resolve(&names, &snapshot).unwrap()).unwrap()
    );
    let mut extra = serde_json::to_value(&scenario).unwrap();
    extra["unexpected"] = true.into();
    assert!(serde_json::from_value::<TeamScenario>(extra).is_err());
    let mut extra = serde_json::to_value(&scenario).unwrap();
    extra["platoons"][0]["unexpected"] = true.into();
    assert!(serde_json::from_value::<TeamScenario>(extra).is_err());
}
