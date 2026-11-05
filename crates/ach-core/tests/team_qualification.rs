use ach_core::{team::*, terrain::*, *};
use std::sync::Arc;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn profile(name: &str, role: UnitRole) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.,
        cost: ResourceAmount::new(100., 1200.),
        build_time: 1.,
        build_power: 0.,
        speed: 10.,
        range: 20.,
        damage: 5.,
        role,
        build_options: vec![],
        combat: CombatProfile {
            radius: 1.,
            nominal_dps: 5.,
            ..Default::default()
        },
    }
}

fn terrain() -> TerrainKnowledge {
    TerrainKnowledge {
        schema_version: 1,
        map_size: Point2::new(100., 100.),
        heights: ElevationGrid {
            cols: 11,
            rows: 11,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 10.,
            step_z: 10.,
            values: vec![0.; 121],
        },
        passability: vec![MovementLayer {
            movement_class: "bot".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 10.,
            cell_size_z: 10.,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }
}

type MissionState = (
    PlatoonId,
    MissionOrder,
    MissionStatus,
    Option<TerminalReason>,
);
fn fixture() -> (
    TeamConfig,
    TeamAssignments,
    ActorSnapshot,
    Vec<MissionState>,
) {
    let authority = region(50., 50., 70.);
    let mut config = TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![UnitId(3)],
        reserve_region: region(15., 50., 10.),
        allocation: AllocationPolicy::ReserveByShortfall,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    let mut missions = vec![];
    for (id, assembly) in [(1, region(75., 50., 10.)), (2, region(25., 75., 10.))] {
        config.platoons.push(PlatoonSpec {
            id: PlatoonId(id),
            settings: BotConfig {
                mission: MissionKind::Raid,
                target: Some(UnitId(90 + id)),
                region: authority,
                rally: assembly.center,
                deadline: Tick(600),
                expires: Tick(630),
                budget: ResourceAmount::default(),
                ..Default::default()
            },
            members: vec![UnitId(id)],
            priority: id as u8,
            objective_region: assembly,
            assembly_region: assembly,
            desired_combat_value: 100.,
        });
        let mut order = MissionOrder::new(
            MissionId(id),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(630),
            authority,
        );
        order.deadline = Tick(600);
        order.priority = id as u8;
        order.target = Some(UnitId(90 + id));
        order.success = SuccessCondition::Destroy {
            target: UnitId(90 + id),
        };
        missions.push((PlatoonId(id), order, MissionStatus::Active, None));
    }
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
    s.profiles
        .insert("combat".into(), profile("combat", UnitRole::Combat));
    for (id, position) in [
        (1, Point2::new(75., 50.)),
        (2, Point2::new(25., 75.)),
        (3, Point2::new(15., 50.)),
    ] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "combat".into(),
            position,
            health: if id == 1 { 50. } else { 100. },
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 20.,
            speed: 10.,
        });
        s.own_movement_classes.insert(UnitId(id), "bot".into());
    }
    s.known_terrain = Some(Arc::new(terrain()));
    let mut assignments = TeamAssignments::default();
    let mut roster = Roster::default();
    for (unit, owner, platoon) in [
        (UnitId(1), ControllerId(1024), Some(PlatoonId(1))),
        (UnitId(2), ControllerId(1025), Some(PlatoonId(2))),
        (UnitId(3), ControllerId(1026), None),
    ] {
        assignments.bind_controller(owner, platoon).unwrap();
        roster.insert(unit, owner, UnitRole::Combat).unwrap();
        assignments.register(unit, platoon, &roster).unwrap();
    }
    (config, assignments, s, missions)
}

#[test]
fn shortfall_uses_health_adjusted_source_value_and_only_explicit_reserve() {
    let (config, assignments, s, missions) = fixture();
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(out.requests.len(), 1);
    assert_eq!(out.requests[0].platoon, PlatoonId(1));
    assert_eq!(out.requests[0].mission, missions[0].1.key());
    assert_eq!(out.requests[0].priority, 1);
    assert_eq!(out.requests[0].shortfall, 40.);
    assert_eq!(out.candidates.len(), 1);
    assert_eq!(out.candidates[0].unit, UnitId(3));
    assert_eq!(out.candidates[0].value, 120.);
    assert!(out.candidates[0].eta_seconds > 5.);
    assert!(out.blockers.is_empty());
    assert_eq!(assignments.assignment(UnitId(2)), Some(Some(PlatoonId(2))));
    assert_eq!(assignments.assignment(UnitId(3)), Some(None));
}

#[test]
fn terminal_expired_and_unissued_missions_do_not_request_reserves() {
    for status in [
        MissionStatus::Completed,
        MissionStatus::Failed,
        MissionStatus::Canceled,
    ] {
        let (config, assignments, s, mut missions) = fixture();
        missions[0].2 = status;
        let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
        assert!(out.requests.is_empty());
        assert!(out.candidates.is_empty());
    }
    for field in ["deadline", "expires", "issued"] {
        let (config, assignments, s, mut missions) = fixture();
        match field {
            "deadline" => missions[0].1.deadline = Tick(0),
            "expires" => missions[0].1.expires = Tick(0),
            _ => missions[0].1.issued = Tick(1),
        }
        assert!(
            qualify_reserves(&config, &assignments, &s, &missions)
                .unwrap()
                .requests
                .is_empty()
        );
    }
}

#[test]
fn unknown_or_unusable_reserve_facts_have_explicit_blockers() {
    for missing in [
        "terrain", "profile", "movement", "radius", "speed", "weapon", "class",
    ] {
        let (config, assignments, mut s, missions) = fixture();
        match missing {
            "terrain" => s.known_terrain = None,
            "profile" => {
                s.units[2].definition = "unknown".into();
            }
            "movement" => {
                s.own_movement_classes.remove(&UnitId(3));
            }
            "radius" => {
                s.profiles.get_mut("combat").unwrap().combat.radius = 0.;
            }
            "speed" => {
                s.units[2].speed = 0.;
            }
            "weapon" => {
                let p = s.profiles.get_mut("combat").unwrap();
                p.damage = 0.;
                p.combat.nominal_dps = 0.;
            }
            _ => {
                s.own_movement_classes.insert(UnitId(3), "unknown".into());
            }
        }
        let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
        assert!(out.candidates.is_empty(), "{missing}");
        assert!(
            out.blockers
                .iter()
                .any(|(p, u, why)| *p == PlatoonId(1) && *u == UnitId(3) && !why.is_empty()),
            "{missing}"
        );
    }
}

#[test]
fn dead_inactive_and_noncombat_units_are_never_candidates() {
    for excluded in ["dead", "inactive", "noncombat"] {
        let (config, assignments, mut s, missions) = fixture();
        match excluded {
            "dead" => s.units[2].health = 0.,
            "inactive" => s.units[2].active = false,
            _ => s.units[2].role = UnitRole::Builder,
        }
        assert!(
            qualify_reserves(&config, &assignments, &s, &missions)
                .unwrap()
                .candidates
                .is_empty()
        );
    }
}

#[test]
fn terrain_body_clearance_rejects_a_unit_too_wide_for_the_only_gap() {
    let (mut config, assignments, mut s, missions) = fixture();
    config.platoons[0].assembly_region = region(75., 55., 1.);
    s.units[2].position = Point2::new(15., 55.);
    let mut map = terrain();
    for row in 0..10 {
        if row != 5 {
            map.passability[0].passable[row * 10 + 5] = false;
        }
    }
    s.known_terrain = Some(Arc::new(map));
    assert_eq!(
        qualify_reserves(&config, &assignments, &s, &missions)
            .unwrap()
            .candidates
            .len(),
        1
    );
    s.profiles.get_mut("combat").unwrap().combat.radius = 6.;
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(out.candidates.is_empty());
    assert!(!out.blockers.is_empty());
}

#[test]
fn eta_prices_a_legal_detour_and_rejects_late_delivery() {
    let (mut config, assignments, mut s, mut missions) = fixture();
    // The body-clear trip around the wall is over 21 seconds at speed 10.
    // Give the positive control 30 seconds before tightening it to 10 below.
    missions[0].1.deadline = Tick(900);
    missions[0].1.expires = Tick(930);
    config.platoons[0].assembly_region = region(75., 15., 1.);
    s.units[2].position = Point2::new(15., 15.);
    let mut map = terrain();
    for row in 0..9 {
        map.passability[0].passable[row * 10 + 5] = false;
    }
    s.known_terrain = Some(Arc::new(map));
    let reachable = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(reachable.candidates.len(), 1, "{:?}", reachable.blockers);
    assert!(reachable.candidates[0].eta_seconds > 15.);
    missions[0].1.deadline = Tick(300);
    let late = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(late.candidates.is_empty());
    assert!(!late.blockers.is_empty());
}

#[test]
fn eta_reserves_one_tick_for_handoff_and_must_be_strictly_before_deadline() {
    let (mut config, assignments, mut s, mut missions) = fixture();
    config.platoons[0].assembly_region = region(17., 15., 1.);
    s.units[2].position = Point2::new(15., 15.);
    s.units[2].speed = 30.;
    s.profiles.get_mut("combat").unwrap().speed = 30.;
    missions[0].1.deadline = Tick(2);
    assert!(
        qualify_reserves(&config, &assignments, &s, &missions)
            .unwrap()
            .candidates
            .is_empty()
    );
    missions[0].1.deadline = Tick(3);
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(out.candidates.len(), 1);
    assert!((out.candidates[0].eta_seconds - 2. / 30.).abs() < 1e-9);
}

#[test]
fn own_static_bodies_cannot_be_qualified_as_open_assembly_space() {
    let (config, assignments, mut s, missions) = fixture();
    let mut p = profile("structure", UnitRole::Structure);
    p.combat.radius = 20.;
    p.speed = 0.;
    s.profiles.insert("structure".into(), p);
    s.units.push(OwnUnit {
        id: UnitId(50),
        definition: "structure".into(),
        position: Point2::new(75., 50.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Structure,
        range: 0.,
        speed: 0.,
    });
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(out.candidates.is_empty());
    assert!(!out.blockers.is_empty());
}

#[test]
fn hostile_current_static_bodies_cannot_be_qualified_as_open_assembly_space() {
    for role in [UnitRole::Structure, UnitRole::Factory] {
        for visibility in [
            Visibility::LineOfSight,
            Visibility::Radar,
            Visibility::Sonar,
        ] {
            let (config, assignments, mut s, missions) = fixture();
            let mut p = profile("hostile_static", role);
            p.combat.radius = 20.;
            p.speed = 0.;
            s.profiles.insert("hostile_static".into(), p);
            s.contacts.push(Contact {
                id: UnitId(50),
                identity: Some("hostile_static".into()),
                position: Point2::new(75., 50.),
                health_fraction: Some(1.),
                visibility,
                age_seconds: 0.,
                position_error: 0.,
            });
            let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
            assert!(out.candidates.is_empty(), "{role:?} {visibility:?}");
            assert!(
                out.blockers.iter().any(|(p, u, why)| {
                    *p == PlatoonId(1)
                        && *u == UnitId(3)
                        && why.starts_with("no_qualified_assembly_route")
                }),
                "{role:?} {visibility:?}: {:?}",
                out.blockers
            );
        }
    }
}

#[test]
fn hostile_static_position_error_expands_body_clearance() {
    let (config, assignments, mut s, missions) = fixture();
    let mut p = profile("hostile_static", UnitRole::Structure);
    p.combat.radius = 4.;
    p.speed = 0.;
    s.profiles.insert("hostile_static".into(), p);
    s.contacts.push(Contact {
        id: UnitId(50),
        identity: Some("hostile_static".into()),
        position: Point2::new(75., 60.),
        health_fraction: Some(1.),
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    });
    let exact = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(exact.candidates.len(), 1, "{:?}", exact.blockers);

    // Radius 4 alone leaves both assembly probes clear. Its disclosed error
    // expands the occupied envelope to radius 20 and covers both probes.
    s.contacts[0].position_error = 16.;
    let uncertain = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(uncertain.candidates.is_empty());
    assert!(
        uncertain
            .blockers
            .iter()
            .any(|(_, _, why)| why.starts_with("no_qualified_assembly_route"))
    );
}

#[test]
fn hostile_known_static_body_without_radius_has_an_explicit_blocker() {
    let (config, assignments, mut s, missions) = fixture();
    let mut p = profile("hostile_static", UnitRole::Structure);
    p.combat.radius = 0.;
    p.speed = 0.;
    s.profiles.insert("hostile_static".into(), p);
    s.contacts.push(Contact {
        id: UnitId(50),
        identity: Some("hostile_static".into()),
        position: Point2::new(75., 50.),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(out.candidates.is_empty());
    assert!(out.blockers.iter().any(|(p, u, why)| {
        *p == PlatoonId(1) && *u == UnitId(3) && why.starts_with("hostile_static_body_unknown")
    }));
}

#[test]
fn hostile_stale_mobile_or_unidentified_contacts_do_not_assert_static_body_truth() {
    for excluded in [
        "ghost",
        "remembered",
        "mobile_combat",
        "mobile_structure",
        "unidentified",
        "unknown_profile",
    ] {
        let (config, assignments, mut s, missions) = fixture();
        let mut p = profile("hostile_static", UnitRole::Structure);
        p.combat.radius = 20.;
        p.speed = 0.;
        if excluded == "mobile_combat" {
            p.role = UnitRole::Combat;
            p.speed = 10.;
        } else if excluded == "mobile_structure" {
            p.speed = 10.;
        }
        s.profiles.insert("hostile_static".into(), p);
        let mut contact = Contact {
            id: UnitId(50),
            identity: Some("hostile_static".into()),
            position: Point2::new(75., 50.),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        };
        match excluded {
            "ghost" => contact.visibility = Visibility::Ghost,
            "remembered" => contact.visibility = Visibility::Remembered,
            "unidentified" => contact.identity = None,
            "unknown_profile" => contact.identity = Some("undisclosed_profile".into()),
            _ => {}
        }
        s.contacts.push(contact);
        let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
        assert_eq!(out.candidates.len(), 1, "{excluded}: {:?}", out.blockers);
        assert!(out.blockers.is_empty(), "{excluded}: {:?}", out.blockers);
    }
}

#[test]
fn unknown_assigned_source_value_does_not_become_a_fabricated_shortfall() {
    let (config, assignments, mut s, missions) = fixture();
    s.units[0].definition = "unknown".into();
    let out = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(out.requests.is_empty());
    assert!(out.candidates.is_empty());
    assert!(
        out.blockers
            .iter()
            .any(|(p, u, why)| *p == PlatoonId(1) && *u == UnitId(1) && !why.is_empty())
    );
}

#[test]
fn input_permutation_does_not_change_qualification() {
    let (mut config, assignments, mut s, mut missions) = fixture();
    let a = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    config.platoons.reverse();
    missions.reverse();
    s.units.reverse();
    let b = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(a.requests, b.requests);
    assert_eq!(a.candidates, b.candidates);
    assert_eq!(a.blockers, b.blockers);
}

#[test]
fn rounded_desired_value_does_not_spend_a_whole_reserve_on_float_dust() {
    let (mut config, assignments, s, missions) = fixture();
    config.platoons[0].desired_combat_value = 60.0000003333;
    let dust = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert!(dust.requests.is_empty(), "{:?}", dust.requests);
    assert!(dust.candidates.is_empty());
    config.platoons[0].desired_combat_value = 60.1;
    let real = qualify_reserves(&config, &assignments, &s, &missions).unwrap();
    assert_eq!(real.requests.len(), 1);
    assert!((real.requests[0].shortfall - 0.1).abs() < 1e-10);
}
