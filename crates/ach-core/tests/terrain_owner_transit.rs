use ach_core::{terrain::*, terrain_navigation::*, terrain_route_guards::*, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
fn setup() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(10), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(160., 384.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 80.,
        speed: 60.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 60.,
            range: 80.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    let mut order = MissionOrder::new(
        MissionId(10),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(512., 384.),
            radius: 800.,
        },
    );
    order.deadline = Tick(2900);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let command = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(2999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(864., 384.)),
            target: None,
            pursuit: false,
        },
    };
    (s, order, roster, command)
}

fn guarded(
    s: &ActorSnapshot,
    o: &MissionOrder,
    p: &CommandProposal,
) -> BTreeMap<UnitId, RouteMovementGuard> {
    let CoreCommand::CombatIntent {
        destination: Some(to),
        ..
    } = p.command
    else {
        panic!()
    };
    BTreeMap::from([(
        UnitId(1),
        RouteMovementGuard {
            movement_limit: Some((s.units[0].position, 0.)),
            prequalified_transit: PrequalifiedTransit::new(s, p, o.key(), s.units[0].position, to),
            ..Default::default()
        },
    )])
}
#[test]
fn fresh_owner_transit_retains_exact_proposal_without_navigation_or_spacing_rewrite() {
    let (s, o, r, p) = setup();
    let guards = guarded(&s, &o, &p);
    let (out, report) = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Safer,
        None,
        &o,
        &s,
        &r,
        vec![p.clone()],
        &BTreeSet::new(),
        &guards,
    );
    assert_eq!(out, vec![p]);
    assert_eq!(report.searches, 0);
    assert_eq!(
        report.entries[0].status,
        "prequalified_owner_transit_retained"
    );
}
#[test]
fn stale_owner_transit_cannot_survive_tick_owner_mission_origin_goal_or_threat_changes() {
    let (s, o, r, p) = setup();
    let guards = guarded(&s, &o, &p);
    for change in [
        "tick", "owner", "epoch", "mission", "origin", "goal", "threat", "fixed", "height",
    ] {
        let (mut ss, mut oo, mut pp) = (s.clone(), o.clone(), p.clone());
        let mut current_guards = guards.clone();
        match change {
            "fixed" => current_guards.get_mut(&UnitId(1)).unwrap().fixed = true,
            "height" => {
                current_guards
                    .get_mut(&UnitId(1))
                    .unwrap()
                    .height_dependent_station = true
            }
            "tick" => ss.tick.0 += 1,
            "owner" => pp.owner = ControllerId(999),
            "epoch" => pp.epoch += 1,
            "mission" => oo.revision += 1,
            "origin" => ss.units[0].position.z += 1.,
            "goal" => {
                if let CoreCommand::CombatIntent { destination, .. } = &mut pp.command {
                    *destination = Some(Point2::new(860., 380.));
                }
            }
            _ => ss.contacts.push(Contact {
                id: UnitId(90),
                position: Point2::new(400., 384.),
                identity: None,
                health_fraction: None,
                visibility: Visibility::Radar,
                age_seconds: 0.,
                position_error: 12.,
            }),
        }
        let (out, report) = TerrainNavigator::default().process_with_guards(
            TerrainNavigation::Safer,
            None,
            &oo,
            &ss,
            &r,
            vec![pp],
            &BTreeSet::new(),
            &current_guards,
        );
        assert!(
            matches!(out[0].command, CoreCommand::CancelOrders { .. }),
            "{change}"
        );
        assert_eq!(
            report.entries[0].status, "prequalified_owner_transit_invalidated",
            "{change}"
        );
    }
}
#[test]
fn absent_owner_transit_keeps_legacy_guard_json_and_navigation_bytes() {
    let (s, o, r, p) = setup();
    let guard = RouteMovementGuard::default();
    assert!(
        !serde_json::to_string(&guard)
            .unwrap()
            .contains("prequalified_transit")
    );
    let a = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Safer,
        None,
        &o,
        &s,
        &r,
        vec![p.clone()],
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    let b = TerrainNavigator::default().process_with_guards(
        TerrainNavigation::Safer,
        None,
        &o,
        &s,
        &r,
        vec![p],
        &BTreeSet::new(),
        &BTreeMap::from([(UnitId(1), guard)]),
    );
    assert_eq!(
        serde_json::to_vec(&a).unwrap(),
        serde_json::to_vec(&b).unwrap()
    );
}
