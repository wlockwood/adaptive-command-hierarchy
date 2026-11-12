//! Pure actor/public-map policy checks. Never creates or steps a World.
use ach_core::{terrain::*, *};
use ach_minibar::{fixtures, opening::*};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::{collections::BTreeSet, sync::Arc};

fn fixture(wall: bool) -> (ActorSnapshot, CompiledMap, WorldCatalog, BuilderWorkEconomy) {
    let passable: Vec<_> = (0..32)
        .map(|_| (0..32).map(|x| !wall || x != 16).collect::<Vec<_>>())
        .collect();
    let json = serde_json::json!({"map_name":"builder work public fixture","map_size":[1024,1024],"water_level":-10,
        "terrain":{"heights":vec![vec![0.;17];17],"movement_classes":{"BOT":passable}},"metal_spots":[],"geothermal_spots":[]});
    let map = CompiledMap::compile(
        MapSource::from_hello_json(&json.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let mut builder = fixtures::synthetic_unit("builder", 0.);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.can_assist = true;
    builder.strategic.build_speed = 100.;
    builder.strategic.build_distance = 128.;
    let mut frame = fixtures::synthetic_unit("frame", 0.);
    frame.weapons.clear();
    frame.strategic.is_mobile = false;
    frame.strategic.is_building = true;
    frame.strategic.can_be_assisted = true;
    frame.strategic.build_time = 100.;
    frame.strategic.footprint = [2, 2];
    frame.movement.radius = 16.;
    frame.movement.max_speed = 0.;
    frame.metal_cost = 100.;
    frame.energy_cost = 100.;
    let fighter = fixtures::synthetic_unit("fighter", 100.);
    let enemy = fixtures::synthetic_unit("enemy", 900.);
    let catalog = WorldCatalog::new(vec![builder, frame, fighter, enemy]).unwrap();
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(1024., 1024.));
    snapshot.resources = ResourceAmount::new(1000., 1000.);
    snapshot
        .units
        .push(own(1, "builder", 128., true, UnitRole::Builder));
    snapshot
        .own_movement_classes
        .insert(UnitId(1), "BOT".into());
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 17,
            rows: 17,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 64.,
            step_z: 64.,
            values: vec![0.; 289],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 32,
            rows: 32,
            cell_size_x: 32.,
            cell_size_z: 32.,
            passable: passable.into_iter().flatten().collect(),
        }],
        metal_nodes: vec![],
    }));
    let economy = BuilderWorkEconomy {
        capacity: ResourceAmount::new(1000., 1000.),
        income_per_second: ResourceAmount::default(),
        upkeep_per_second: ResourceAmount::default(),
        committed_per_second: ResourceAmount::default(),
        repair_cost_factor: ResourceAmount::default(),
    };
    (snapshot, map, catalog, economy)
}
fn own(id: u64, definition: &str, x: f32, active: bool, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: definition.into(),
        position: Point2::new(x, 512.),
        health: 100.,
        max_health: 200.,
        active,
        role,
        range: 0.,
        speed: if role == UnitRole::Structure { 0. } else { 50. },
    }
}
fn choose(
    s: &ActorSnapshot,
    m: &CompiledMap,
    c: &WorldCatalog,
    e: &BuilderWorkEconomy,
    reclaim: &[ReclaimOpportunity],
) -> Option<BuilderWorkChoice> {
    select_builder_work(
        s,
        m,
        c,
        UnitId(1),
        &BTreeSet::new(),
        reclaim,
        &BTreeSet::from([UnitId(2)]),
        e,
    )
    .unwrap()
}

#[test]
fn affordable_material_assist_precedes_repair_and_respects_primary_lease() {
    let (mut s, m, c, e) = fixture(false);
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    let mut damaged = own(3, "fighter", 240., true, UnitRole::Combat);
    damaged.health = 10.;
    s.units.push(damaged);
    let work = choose(&s, &m, &c, &e, &[]).unwrap();
    assert_eq!(work.work, BuilderWorkKind::Assist { target: UnitId(2) });
    assert_eq!(work.destination, None);
    assert!(!work.reason.is_empty());
    assert!(select_builder_work(
        &s,
        &m,
        &c,
        UnitId(1),
        &BTreeSet::from([UnitId(1)]),
        &[],
        &BTreeSet::from([UnitId(2)]),
        &e
    )
    .unwrap()
    .is_none());
}

#[test]
fn assist_cannot_overcommit_shared_cash_but_source_free_repair_can_help_during_a_stall() {
    let (mut s, m, c, mut e) = fixture(false);
    s.resources = ResourceAmount::default();
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    s.units
        .push(own(3, "fighter", 240., true, UnitRole::Combat));
    e.committed_per_second = ResourceAmount::new(100., 100.);
    let work = choose(&s, &m, &c, &e, &[]).unwrap();
    assert_eq!(work.work, BuilderWorkKind::Repair { target: UnitId(3) });
    e.repair_cost_factor = ResourceAmount::new(1., 1.);
    assert!(choose(&s, &m, &c, &e, &[]).is_none());
}

#[test]
fn distant_work_returns_a_public_body_route_waypoint_and_closed_terrain_has_no_fallback() {
    for wall in [false, true] {
        let (mut s, m, c, e) = fixture(wall);
        s.units
            .push(own(2, "frame", 768., false, UnitRole::Structure));
        let choice = choose(&s, &m, &c, &e, &[]);
        if wall {
            assert!(choice.is_none());
        } else {
            let choice = choice.unwrap();
            let next = choice.destination.unwrap();
            assert_ne!(next, s.units[0].position);
            assert_ne!(
                next, s.units[1].position,
                "do not move onto an occupied nanoframe"
            );
            assert_eq!(choice.work, BuilderWorkKind::Assist { target: UnitId(2) });
            assert_eq!(
                s.known_terrain
                    .as_ref()
                    .unwrap()
                    .service()
                    .unwrap()
                    .segment_with_obstacles_passable("BOT", s.units[0].position, next, 5., &[])
                    .unwrap(),
                Some(true)
            );
        }
    }
}

#[test]
fn reclaim_is_disclosed_only_and_cannot_waste_full_resource_banks() {
    let (mut s, m, c, e) = fixture(false);
    let reclaim = ReclaimOpportunity {
        unit: UnitId(77),
        position: Point2::new(224., 512.),
        metal: 50.,
        energy: 0.,
    };
    assert!(choose(&s, &m, &c, &e, std::slice::from_ref(&reclaim)).is_none());
    s.resources.metal = 500.;
    assert!(
        choose(&s, &m, &c, &e, &[]).is_none(),
        "catalog/source definitions are not opportunities"
    );
    let work = choose(&s, &m, &c, &e, std::slice::from_ref(&reclaim)).unwrap();
    assert_eq!(work.work, BuilderWorkKind::Reclaim { target: UnitId(77) });
    assert_eq!(work.destination, None);
    assert!(
        choose(
            &s,
            &m,
            &c,
            &e,
            &[ReclaimOpportunity {
                energy: 1.,
                ..reclaim
            }]
        )
        .is_none(),
        "full energy bank must not discard part of the wreck"
    );
}

#[test]
fn only_disclosed_enemy_threats_influence_policy_and_unknown_threats_fail_closed() {
    let (mut s, m, c, e) = fixture(false);
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    let original = choose(&s, &m, &c, &e, &[]).unwrap();
    assert_eq!(
        original.work,
        BuilderWorkKind::Assist { target: UnitId(2) },
        "unseen enemy catalog weapon cannot reveal its presence"
    );
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(256., 512.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 20.,
    });
    assert!(choose(&s, &m, &c, &e, &[]).is_none());
    s.contacts[0].identity = Some("enemy".into());
    s.profiles.insert(
        "enemy".into(),
        UnitProfile {
            name: "enemy".into(),
            health: 200.,
            cost: ResourceAmount::new(40., 20.),
            build_time: 30.,
            build_power: 0.,
            speed: 50.,
            range: 900.,
            damage: 40.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile::default(),
        },
    );
    assert!(choose(&s, &m, &c, &e, &[]).is_none());
    s.contacts.clear();
    assert_eq!(choose(&s, &m, &c, &e, &[]), Some(original));
}

#[test]
fn actual_source_capability_missing_route_facts_and_bad_opportunities_do_not_create_work() {
    let (mut s, m, c, e) = fixture(false);
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    let mut definitions = c.definitions().to_vec();
    definitions[0].strategic.can_assist = false;
    let incapable = WorldCatalog::new(definitions).unwrap();
    assert!(choose(&s, &m, &incapable, &e, &[]).is_none());
    s.known_terrain = None;
    assert!(choose(&s, &m, &c, &e, &[]).is_none());
    let malformed = ReclaimOpportunity {
        unit: UnitId(77),
        position: Point2::new(224., 512.),
        metal: f64::NAN,
        energy: 0.,
    };
    assert!(select_builder_work(
        &s,
        &m,
        &c,
        UnitId(1),
        &BTreeSet::new(),
        &[malformed],
        &BTreeSet::from([UnitId(2)]),
        &e
    )
    .is_err());
}

#[test]
fn inactive_completed_or_releasing_product_is_not_assistable_without_progress_proof() {
    let (mut s, m, c, e) = fixture(false);
    // Even a damaged inactive product can already have progress=1 and be
    // waiting for activation/release. Health and !active do not prove work.
    s.units
        .push(own(2, "frame", 224., false, UnitRole::Structure));
    assert!(select_builder_work(
        &s,
        &m,
        &c,
        UnitId(1),
        &BTreeSet::new(),
        &[],
        &BTreeSet::new(),
        &e
    )
    .unwrap()
    .is_none());
    assert_eq!(
        choose(&s, &m, &c, &e, &[]).unwrap().work,
        BuilderWorkKind::Assist { target: UnitId(2) }
    );
}

#[test]
fn incoming_resources_reduce_reclaim_headroom_but_safe_ongoing_remainders_stay_useful() {
    let (mut s, m, c, mut e) = fixture(false);
    s.resources = ResourceAmount::new(950., 1000.);
    let opportunity = ReclaimOpportunity {
        unit: UnitId(77),
        position: Point2::new(224., 512.),
        metal: 50.,
        energy: 0.,
    };
    e.income_per_second = ResourceAmount::new(100., 0.);
    assert!(
        choose(&s, &m, &c, &e, std::slice::from_ref(&opportunity)).is_none(),
        "positive income already fills the bank before useful reclamation"
    );
    e.committed_per_second = ResourceAmount::new(150., 0.);
    let initial = choose(&s, &m, &c, &e, std::slice::from_ref(&opportunity)).unwrap();
    assert_eq!(
        initial.work,
        BuilderWorkKind::Reclaim { target: UnitId(77) }
    );
    s.resources.metal = 975.;
    let remaining = ReclaimOpportunity {
        metal: 25.,
        ..opportunity
    };
    assert_eq!(
        choose(&s, &m, &c, &e, &[remaining]).unwrap().work,
        initial.work
    );
    s.resources.metal = 1000.;
    assert!(
        choose(
            &s,
            &m,
            &c,
            &e,
            &[ReclaimOpportunity {
                unit: UnitId(77),
                position: Point2::new(224., 512.),
                metal: 1.,
                energy: 0.
            }]
        )
        .is_none(),
        "future spending cannot invent current headroom"
    );
}

#[test]
fn moving_builder_never_chases_a_start_cell_center_backward_on_open_terrain() {
    let (mut s, m, c, e) = fixture(false);
    s.units[0].position = Point2::new(150., 512.); // past the current cell center
    s.units
        .push(own(2, "frame", 768., false, UnitRole::Structure));
    let target = s.units[1].position;
    let mut arrived = false;
    for tick in 0..40 {
        s.tick = Tick(tick);
        let choice = choose(&s, &m, &c, &e, &[]).unwrap();
        if let Some(next) = choice.destination {
            let current = s.units[0].position;
            assert!(
                next.distance(target) < current.distance(target),
                "backward waypoint {next:?} from {current:?}"
            );
            let distance = current.distance(next);
            let travel = 25.0f32.min(distance);
            s.units[0].position = Point2::new(
                current.x + (next.x - current.x) * travel / distance,
                current.z + (next.z - current.z) * travel / distance,
            );
        } else {
            assert!(s.units[0].position.distance(target) <= 128.);
            arrived = true;
            break;
        }
    }
    assert!(
        arrived,
        "finite public waypoints must reach actual assist range"
    );
}

#[test]
fn mobile_combat_repair_does_not_chase_the_frontline_without_measured_approach() {
    let (mut s, m, c, e) = fixture(false);
    s.resources = ResourceAmount::default();
    s.units
        .push(own(3, "fighter", 768., true, UnitRole::Combat));
    assert!(choose(&s, &m, &c, &e, &[]).is_none());
    s.own_kinematics.insert(
        UnitId(3),
        OwnKinematics {
            heading: 0.,
            realized_velocity: Some(Point2::new(-50., 0.)),
        },
    );
    assert_eq!(
        choose(&s, &m, &c, &e, &[]).unwrap().work,
        BuilderWorkKind::Repair { target: UnitId(3) }
    );
    s.own_kinematics.clear();
    s.units[1].position.x = 224.;
    let in_range = choose(&s, &m, &c, &e, &[]).unwrap();
    assert_eq!(in_range.work, BuilderWorkKind::Repair { target: UnitId(3) });
    assert_eq!(
        in_range.destination, None,
        "source free repair stays legal with empty banks"
    );
}
