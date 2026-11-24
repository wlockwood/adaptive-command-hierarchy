//! Actual HierarchyBot decision integration; synthetic actor snapshots, no World.
use crate::{terrain::*, *};
use std::sync::Arc;
fn scene() -> (BotConfig, ActorSnapshot) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(0), size);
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
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        size,
        vec![],
    )));
    let profile = UnitProfile {
        name: "fighter".into(),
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
            acceleration: 60.,
            braking: 90.,
            turn_rate_degrees: 180.,
            nominal_dps: 10.,
            ..Default::default()
        },
    };
    s.profiles.insert(profile.name.clone(), profile);
    for id in 1..=3 {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fighter".into(),
            position: Point2::new(160., 280. + id as f32 * 56.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 80.,
            speed: 60.,
        });
        s.own_movement_classes.insert(UnitId(id), "BOT".into());
    }
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(900., 384.),
        identity: Some("fighter".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut config = BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(90)),
        platoon_policy: PlatoonPolicy::Direct,
        region: Region {
            center: Point2::new(512., 384.),
            radius: 700.,
        },
        rally: Point2::new(160., 384.),
        terrain_navigation: TerrainNavigation::Safer,
        deadline: Tick(2800),
        expires: Tick(3000),
        ..Default::default()
    };
    config.cadences.execution = 1;
    // Separate source-fixture gate: real MissionBook and ordinary movement must
    // be active BEFORE any new candidate/event assertion.
    fixture_precondition(&config, &s);
    (config, s)
}
fn fixture_precondition(config: &BotConfig, s: &ActorSnapshot) {
    let mut ordinary = config.clone();
    ordinary.coherent_terrain_execution = None;
    let step = HierarchyBot::new(ordinary)
        .unwrap()
        .step(s, &Default::default())
        .unwrap();
    assert!(
        step.decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted),
        "fixture must pass real MissionBook gate"
    );
    assert_eq!(
        step.decision.mission.as_ref().map(|m| (m.kind, m.target)),
        Some((MissionKind::Raid, Some(UnitId(90))))
    );
    let movers = step
        .commands
        .iter()
        .filter_map(|p| {
            if let CoreCommand::CombatIntent {
                unit,
                destination: Some(_),
                ..
            } = p.command
            {
                Some(unit)
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        movers,
        std::collections::BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]),
        "ordinary Default must emit full named movement group"
    );
}

use super::*;
fn transaction(
    held: BTreeSet<UnitId>,
    fixed: bool,
) -> (HierarchyBot, ActorSnapshot, MissionOrder, CoherentPrepared) {
    let (config, mut s) = scene();
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    let order = first.decision.mission.clone().unwrap();
    let mut commands = first.commands;
    if fixed {
        commands
            .iter_mut()
            .find(|p| p.command.unit() == UnitId(2))
            .unwrap()
            .command = CoreCommand::CancelOrders { unit: UnitId(2) };
    }
    s.tick = Tick(1);
    let request = CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Default,
    };
    bot.config.coherent_terrain_execution = Some(request.clone());
    let prepared = bot
        .prepare_coherent_terrain(
            &request,
            &order,
            &s,
            commands,
            &BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]),
            &held,
            BTreeMap::new(),
        )
        .unwrap();
    (bot, s, order, prepared)
}
#[test]
fn commit_refuses_stale_actor_tick_before_installing_selected_state() {
    let (mut bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    s.tick = Tick(2);
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn commit_refuses_partial_named_group() {
    let (mut bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    s.units.retain(|u| u.id != UnitId(3));
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn commit_refuses_changed_ownership_epoch() {
    let (mut bot, s, order, prepared) = transaction(BTreeSet::new(), false);
    let old = bot.roster.token(UnitId(1)).unwrap();
    bot.roster
        .transfer(UnitId(1), old, ControllerId(77), s.tick)
        .unwrap();
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn commit_refuses_changed_original_obligation_even_with_same_key() {
    let (mut bot, s, mut order, prepared) = transaction(BTreeSet::new(), false);
    order.deadline = Tick(order.deadline.0 - 1);
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn commit_refuses_replaced_same_tick_actor_facts() {
    let (mut bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    s.contacts[0].position.z += 1.;
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn held_and_fixed_members_remain_named_and_cannot_authorize_partial_choice() {
    for (held, fixed) in [
        (BTreeSet::from([UnitId(2)]), false),
        (BTreeSet::new(), true),
    ] {
        let (mut bot, s, order, prepared) = transaction(held.clone(), fixed);
        assert_eq!(
            prepared.record.members,
            vec![UnitId(1), UnitId(2), UnitId(3)]
        );
        assert_eq!(&prepared.record.mask[1..], &[false; 4]);
        let member = prepared
            .record
            .bindings
            .iter()
            .find(|m| m.unit == UnitId(2))
            .unwrap();
        assert_eq!(member.held, !held.is_empty());
        if fixed {
            assert!(member.fixed);
            assert!(
                prepared
                    .commands
                    .iter()
                    .any(|p| p.command == CoreCommand::CancelOrders { unit: UnitId(2) })
            );
        }
        assert!(prepared.commit(&mut bot, &order, &s).is_ok());
    }
}

#[test]
fn commit_refuses_replaced_live_parent_order_even_if_caller_keeps_old_order() {
    let (mut bot, s, order, prepared) = transaction(BTreeSet::new(), false);
    let mut amendment = order.clone();
    amendment.revision += 1;
    amendment.issued = s.tick;
    amendment.deadline = Tick(amendment.deadline.0 - 1);
    assert_eq!(
        bot.book.apply(amendment, s.tick).result,
        AckResult::Accepted
    );
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn commit_refuses_configuration_changed_after_preparation() {
    let (mut bot, s, order, prepared) = transaction(BTreeSet::new(), false);
    bot.config.travel_formation = TravelFormation::Line;
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
}
#[test]
fn rejected_commit_leaves_actual_executor_caches_focus_and_witnesses_unchanged() {
    let (mut bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    let (config, _) = scene();
    let mut initial = s.clone();
    initial.tick = Tick(0);
    let mut control = HierarchyBot::new(config.clone()).unwrap();
    control.step(&initial, &Default::default()).unwrap();
    s.tick = Tick(2);
    assert!(prepared.commit(&mut bot, &order, &s).is_err());
    bot.config = config;
    s.tick = Tick(3);
    assert_eq!(
        bot.step(&s, &Default::default()).unwrap(),
        control.step(&s, &Default::default()).unwrap()
    );
}
#[test]
fn actual_spacing_hold_keeps_zero_initial_chord_before_remaining_route() {
    let (mut bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    let mut commands = prepared.positioned;
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position = Point2::new(250., 384.);
    let mut reserve = s.units[0].clone();
    reserve.id = UnitId(4);
    reserve.position = Point2::new(320., 384.);
    reserve.definition = "reserve".into();
    let mut p = s.profiles["fighter"].clone();
    p.name = "reserve".into();
    p.combat.radius = 40.;
    s.profiles.insert("reserve".into(), p);
    s.units.push(reserve);
    s.own_movement_classes.insert(UnitId(4), "BOT".into());
    for p in &mut commands {
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(Point2::new(500., 384.));
        }
    }
    bot.terrain_navigator.set_team_body_reservations(true);
    let pair = bot.terrain_navigator.prepare_group_routes(
        &order,
        &s,
        &bot.roster,
        commands,
        &BTreeSet::new(),
        &BTreeMap::new(),
    );
    let a = &pair.alternatives[0];
    let p = a
        .commands
        .iter()
        .find(|p| p.command.unit() == UnitId(1))
        .unwrap();
    let CoreCommand::CombatIntent {
        destination: Some(actual),
        ..
    } = p.command
    else {
        panic!("real navigator output must retain its movement channel")
    };
    assert_eq!(
        actual,
        s.own(UnitId(1)).unwrap().position,
        "real spacing must choose hold under inward spacing debt"
    );
    let path = a.state.prepared_path(&s, p).unwrap();
    assert_eq!(path[0], actual);
    assert_eq!(
        path[1], actual,
        "raw route must not erase the actually issued zero chord"
    );
    assert_eq!(path.last(), Some(&Point2::new(500., 384.)));
}
fn station_transaction() -> (HierarchyBot, ActorSnapshot, MissionOrder, CoherentPrepared) {
    let (_, mut s, mut commands) = crate::combat_positioning::tests::terrain_setup(2);
    s.tick = Tick(0);
    s.known_static_blockers = Some(Arc::new(
        crate::static_blockers::StaticBlockerInventory::known(s.map_size, vec![]),
    ));
    let config = BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(99)),
        region: Region {
            center: Point2::new(256., 256.),
            radius: 350.,
        },
        rally: Point2::new(128., 256.),
        initial_squad_size: 32,
        platoon_policy: PlatoonPolicy::Direct,
        deadline: Tick(300),
        expires: Tick(600),
        ..Default::default()
    };
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    let mut order = first.decision.mission.unwrap();
    s.tick = Tick(1);
    order.revision += 1;
    order.issued = s.tick;
    order.constraints.push(HardConstraint::NoPursuit);
    assert_eq!(
        bot.book.apply(order.clone(), s.tick).result,
        AckResult::Accepted
    );
    for p in &mut commands {
        p.mission = Some(order.key());
    }
    let request = CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Station,
    };
    bot.config.coherent_terrain_execution = Some(request.clone());
    // Separate fixture proof: the REAL complete allocator accepts a Station while
    // another member can retain its ordinary station. This is not a synthetic
    // per-unit record assembled after selection.
    let mut trial = configured_positioner(
        &bot.combat_positioner,
        &bot.config,
        BTreeMap::new(),
        bot.plan_context.plan,
        BTreeSet::new(),
        true,
        true,
    );
    let (_, producer) = trial.process(
        &order,
        &s,
        commands.clone(),
        false,
        &BTreeSet::from([UnitId(1), UnitId(2)]),
        &BTreeSet::new(),
    );
    let producer = producer.unwrap();
    assert_eq!(producer.stations.len(), 2);
    assert!(
        producer
            .terrain_choices
            .iter()
            .any(|r| r.allocation_accepted),
        "real station fixture producer must accept an allocation: {producer:?}"
    );
    let prepared = bot
        .prepare_coherent_terrain(
            &request,
            &order,
            &s,
            commands,
            &BTreeSet::from([UnitId(1), UnitId(2)]),
            &BTreeSet::new(),
            BTreeMap::new(),
        )
        .unwrap();
    (bot, s, order, prepared)
}
#[test]
fn station_commits_complete_real_two_member_allocation_and_retains_selected_lease() {
    let (mut bot, mut s, order, prepared) = station_transaction();
    assert!(
        prepared.record.mask[3],
        "complete group may include an unchanged ordinary peer: {}",
        serde_json::to_string(&prepared.record).unwrap()
    );
    assert_eq!(prepared.record.selected, Requested::Station);
    let selected = prepared.commit(&mut bot, &order, &s).unwrap();
    let report = selected.positioning.unwrap();
    assert_eq!(report.stations.len(), 2);
    assert!(report.terrain_choices.iter().any(|r| r.allocation_accepted));
    s.tick = Tick(2);
    let request = CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Station,
    };
    let next = bot
        .prepare_coherent_terrain(
            &request,
            &order,
            &s,
            selected.positioned,
            &BTreeSet::from([UnitId(1), UnitId(2)]),
            &BTreeSet::new(),
            BTreeMap::new(),
        )
        .unwrap();
    assert!(
        next.positioning
            .as_ref()
            .unwrap()
            .terrain_choices
            .iter()
            .any(|r| r.retained_lease),
        "nonselected Default preparation must not clear selected Station leases"
    );
}

#[test]
fn crossing_moving_members_cannot_earn_simultaneous_group_capacity_proof() {
    let (bot, mut s, order, prepared) = transaction(BTreeSet::new(), false);
    let mut commands = prepared.positioned;
    for u in &mut s.units {
        u.position = match u.id.0 {
            1 => Point2::new(200., 250.),
            2 => Point2::new(400., 250.),
            _ => Point2::new(600., 250.),
        };
    }
    for p in &mut commands {
        let id = p.command.unit();
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(match id.0 {
                1 => Point2::new(400., 450.),
                2 => Point2::new(200., 450.),
                _ => Point2::new(600., 450.),
            });
        }
    }
    let request = CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Default,
    };
    let next = bot
        .prepare_coherent_terrain(
            &request,
            &order,
            &s,
            commands,
            &BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]),
            &BTreeSet::new(),
            BTreeMap::new(),
        )
        .unwrap();
    let endpoint = |id| match next
        .commands
        .iter()
        .find(|p| p.command.unit() == UnitId(id))
        .unwrap()
        .command
    {
        CoreCommand::CombatIntent {
            destination: Some(p),
            ..
        } => p,
        _ => panic!("fixture needs actual crossing Move output"),
    };
    let (a, b, c, d) = (
        s.own(UnitId(1)).unwrap().position,
        endpoint(1),
        s.own(UnitId(2)).unwrap().position,
        endpoint(2),
    );
    let side =
        |a: Point2, b: Point2, c: Point2| (b.x - a.x) * (c.z - a.z) - (b.z - a.z) * (c.x - a.x);
    assert!(
        side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.,
        "real positioner/navigator fixture must retain crossing member paths: {a:?} {b:?} {c:?} {d:?}"
    );
    assert!(!next.record.formation_capacity_known);
    assert!(
        next.record
            .traffic_clearance
            .starts_with("unknown_simultaneous_passage")
    );
    for slot in 0..4 {
        assert_eq!(
            next.record.inputs[12 + slot * 16 + 10],
            0.,
            "individual swept tubes must never become group corridor capacity"
        );
    }
}

#[path = "coherent_terrain_cost_tests.rs"]
mod cost_tests;

#[test]
fn certified_factory_ghost_retains_nominal_circle_as_well_as_rectangle() {
    let (_, mut s, _, prepared) = transaction(BTreeSet::new(), false);
    let mut factory = s.profiles["fighter"].clone();
    factory.name = "large-circle-factory".into();
    factory.role = UnitRole::Factory;
    factory.speed = 0.;
    factory.range = 0.;
    factory.damage = 0.;
    factory.combat.nominal_dps = 0.;
    factory.combat.radius = 80.;
    factory.combat.ground_movement = false;
    factory.combat.static_footprint = Some(crate::static_footprint::StaticFootprint {
        cells_x: 1,
        cells_z: 1,
    });
    factory.combat.immutable_unarmed_static = true;
    factory.build_options = vec!["fighter".into()];
    s.profiles.insert(factory.name.clone(), factory);
    let center = Point2::new(312., 312.);
    s.contacts.push(Contact {
        id: UnitId(98),
        position: center,
        identity: Some("large-circle-factory".into()),
        health_fraction: None,
        visibility: Visibility::Ghost,
        age_seconds: 1.,
        position_error: 0.,
    });
    let path = [Point2::new(200., 250.), Point2::new(400., 250.)];
    let rect = crate::static_footprint::body_rect(
        center,
        crate::static_footprint::StaticFootprint {
            cells_x: 1,
            cells_z: 1,
        },
        crate::static_footprint::Orientation::UnionOfCardinals,
        0.,
    )
    .unwrap();
    assert!(crate::static_footprint::segment_rect_distance(path[0], path[1], &rect) > 12.);
    assert!(crate::formation_slots::segment_distance(path[0], path[1], center) <= 92.);
    s.validate().unwrap();
    assert!(
        !body_certified(&s, UnitId(1), 12., &path, &prepared.binding),
        "a certified Ghost cannot lose its source nominal-circle body"
    );
}
#[test]
fn exact_own_occupancy_does_not_invent_a_reported_center_rectangle() {
    let (bot, mut s, _, prepared) = transaction(BTreeSet::new(), false);
    s.units[0].position = Point2::new(289., 260.);
    let mut profile = s.profiles["fighter"].clone();
    profile.name = "offset-static".into();
    profile.role = UnitRole::Structure;
    profile.speed = 0.;
    profile.range = 0.;
    profile.damage = 0.;
    profile.combat.nominal_dps = 0.;
    profile.combat.radius = 2.;
    profile.combat.ground_movement = false;
    profile.combat.static_footprint = Some(crate::static_footprint::StaticFootprint {
        cells_x: 1,
        cells_z: 1,
    });
    s.profiles.insert(profile.name.clone(), profile);
    s.units.push(OwnUnit {
        id: UnitId(50),
        definition: "offset-static".into(),
        position: Point2::new(304., 300.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Structure,
        range: 0.,
        speed: 0.,
    });
    s.own_static_occupancy.insert(
        UnitId(50),
        OwnStaticOccupancy {
            definition: "offset-static".into(),
            reported_center: Point2::new(304., 300.),
            min: Point2::new(304., 288.),
            max: Point2::new(320., 304.),
        },
    );
    s.validate().unwrap();
    let mut commands = prepared.positioned;
    for p in &mut commands {
        let id = p.command.unit();
        p.command = CoreCommand::CombatIntent {
            unit: id,
            destination: Some(if id == UnitId(1) {
                Point2::new(289., 340.)
            } else {
                let u = s.own(id).unwrap();
                Point2::new(u.position.x + 20., u.position.z)
            }),
            target: None,
            pursuit: false,
        };
    }
    let exact = s.own_static_occupancy[&UnitId(50)].rectangle();
    assert!(
        crate::static_footprint::segment_rect_distance(
            s.units[0].position,
            Point2::new(289., 340.),
            &exact
        ) > 12.
    );
    assert!(
        crate::formation_slots::segment_distance(
            s.units[0].position,
            Point2::new(289., 340.),
            Point2::new(304., 300.)
        ) > 14.
    );
    let measured = facts(
        &prepared.binding,
        &s,
        &bot.roster,
        &TerrainNavigator::default(),
        false,
        &commands,
        &BTreeMap::new(),
    );
    assert_eq!(
        measured.reach,
        Reach::Reachable,
        "exact rectangle plus independent circle are clear; no extra reported-center rectangle exists"
    );
}

// Pure mechanics tests reuse the existing generic scene; this is NOT a new
// exported-unit simulator fixture or a retuned V1/V2 native case.
fn maneuver_scene() -> (BotConfig, ActorSnapshot) {
    let (mut c, mut s) = scene();
    s.units.retain(|u| u.id.0 <= 2);
    s.own_movement_classes.retain(|id, _| id.0 <= 2);
    s.profiles.get_mut("fighter").unwrap().range = 180.;
    for u in &mut s.units {
        u.range = 180.;
    }
    s.contacts[0].position = Point2::new(280., 384.);
    let mut other = s.contacts[0].clone();
    other.id = UnitId(91);
    other.position = Point2::new(260., 384.);
    s.contacts.push(other);
    c.station_recovery = StationRecovery::Supported;
    c.cadences.execution = 15;
    c.coherent_terrain_execution = Some(CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Default,
    });
    (c, s)
}
#[test]
fn maneuver_anchor_compatible_complete_group_is_really_issued_under_both_envelopes() {
    let (mut config, s) = maneuver_scene();
    let ordinary = HierarchyBot::new(config.clone())
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    assert!(
        ordinary
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    assert_eq!(
        ordinary
            .commands
            .iter()
            .filter(|p| matches!(
                p.command,
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                }
            ))
            .count(),
        2
    );
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let step = HierarchyBot::new(config)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let report: serde_json::Value = serde_json::from_str(
        &step
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert_eq!(report["focus"], 91);
    assert_eq!(report["maneuver_anchor"]["objective"], 90);
    assert_eq!(
        report["maneuver_anchor"]["applied"], true,
        "source primary maneuver must be a real complete compatible transaction: {report}"
    );
    let positions = step
        .commands
        .iter()
        .filter_map(|p| match p.command {
            CoreCommand::CombatIntent {
                unit,
                destination: Some(point),
                ..
            } => Some((unit, point)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(positions.len(), 2);
    for (_, point) in positions {
        for center in [Point2::new(280., 384.), Point2::new(260., 384.)] {
            assert!(point.distance(center) >= 135. && point.distance(center) <= 176.4);
        }
    }
    assert_eq!(
        step.decision.mission.as_ref().unwrap().success,
        SuccessCondition::Destroy { target: UnitId(90) }
    );
}
#[test]
fn maneuver_anchor_config_change_invalidates_prepared_transaction() {
    let (mut bot, s, order, prepared) = transaction(BTreeSet::new(), false);
    bot.config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    assert!(matches!(
        prepared.commit(&mut bot, &order, &s),
        Err(CoreError::StaleRevision)
    ));
}

#[test]
fn maneuver_anchor_second_frame_and_opportunistic_loss_keep_primary_binding() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    s.tick = Tick(15);
    s.contacts.retain(|c| c.id != UnitId(91));
    let second = bot.step(&s, &Default::default()).unwrap();
    let report: serde_json::Value = serde_json::from_str(
        &second
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert_eq!(report["focus"], 90);
    assert_eq!(report["maneuver_anchor"]["objective"], 90);
    assert_eq!(report["maneuver_anchor"]["applied"], true);
    assert_eq!(
        bot.combat_positioner.maneuver_binding_for_test(),
        Some((second.decision.mission.as_ref().unwrap().key(), UnitId(90)))
    );
}

#[test]
fn maneuver_anchor_unknown_changed_class_falls_back_and_discards_old_binding() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_some());
    s.tick = Tick(15);
    s.own_movement_classes.insert(UnitId(1), "UNKNOWN".into());
    let next = bot.step(&s, &Default::default()).unwrap();
    let r: serde_json::Value = serde_json::from_str(
        &next
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert_eq!(r["maneuver_anchor"]["applied"], false);
    assert_eq!(r["maneuver_anchor"]["reason"], "incompatible_full_group");
    assert_eq!(
        bot.combat_positioner.maneuver_binding_for_test(),
        None,
        "failed current class proof cannot retain the previous maneuver binding"
    );
}

#[test]
fn maneuver_anchor_mode_change_clears_selected_optional_state() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_some());
    s.tick = Tick(15);
    bot.config.raid_maneuver_anchor = RaidManeuverAnchor::CombatFocus;
    let next = bot.step(&s, &Default::default()).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
    let r: serde_json::Value = serde_json::from_str(
        &next
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert!(r.get("maneuver_anchor").is_none());
}
#[test]
fn maneuver_anchor_unsupported_public_mode_is_rejected_at_frame_boundary() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    s.tick = Tick(15);
    bot.config.terrain_positioning = TerrainPositioning::TacticalHighGround;
    assert!(matches!(
        bot.step(&s, &Default::default()),
        Err(CoreError::InvalidInput)
    ));
}
#[test]
fn maneuver_anchor_nonselected_preparation_does_not_mutate_selected_binding() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    let binding = bot.combat_positioner.maneuver_binding_for_test();
    assert!(binding.is_some());
    let order = first.decision.mission.unwrap();
    s.tick = Tick(15);
    s.own_movement_classes.insert(UnitId(1), "UNKNOWN".into());
    bot.config.coherent_terrain_execution = Some(CoherentTerrainExecution {
        station_target_role: None,
        choice: Requested::Station,
    });
    let prepared = bot
        .prepare_coherent_terrain(
            &CoherentTerrainExecution {
                station_target_role: None,
                choice: Requested::Station,
            },
            &order,
            &s,
            first.commands,
            &BTreeSet::from([UnitId(1), UnitId(2)]),
            &BTreeSet::new(),
            BTreeMap::new(),
        )
        .unwrap();
    assert_eq!(
        bot.combat_positioner.maneuver_binding_for_test(),
        binding,
        "uncommitted alternative cannot clear selected state"
    );
    assert!(
        prepared.positioner.maneuver_binding_for_test().is_none(),
        "the prepared current-class fallback must clear its own stale binding"
    );
    prepared.commit(&mut bot, &order, &s).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
}

#[test]
fn maneuver_anchor_surround_transit_keeps_complete_real_ordinary_fire_pipeline() {
    let (mut config, s) = maneuver_scene();
    config.surround_transit = SurroundTransit::Separated;
    let ordinary = HierarchyBot::new(config.clone())
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let mut actual = bot.step(&s, &Default::default()).unwrap();
    let event = actual
        .decision
        .events
        .iter_mut()
        .find(|e| e.event == "combat_positioning")
        .unwrap();
    let mut r: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
    assert_eq!(
        r["maneuver_anchor"]["reason"],
        "unsupported_travel_steering"
    );
    assert_eq!(r["maneuver_anchor"]["applied"], false);
    r.as_object_mut().unwrap().remove("maneuver_anchor");
    event.detail = serde_json::to_string(&r).unwrap();
    let mut expected = ordinary.clone();
    let e = expected
        .decision
        .events
        .iter_mut()
        .find(|e| e.event == "combat_positioning")
        .unwrap();
    let r: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
    e.detail = serde_json::to_string(&r).unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        serde_json::to_value(expected).unwrap(),
        "fallback must preserve commands, witnesses, quality, events and coherent geometry"
    );
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
}
#[test]
fn maneuver_anchor_enabling_surround_transit_clears_previous_optional_state() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    bot.step(&s, &Default::default()).unwrap();
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_some());
    s.tick = Tick(15);
    bot.config.surround_transit = SurroundTransit::Separated;
    let next = bot.step(&s, &Default::default()).unwrap();
    let r: serde_json::Value = serde_json::from_str(
        &next
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap();
    assert_eq!(
        r["maneuver_anchor"]["reason"],
        "unsupported_travel_steering"
    );
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
}

#[test]
fn maneuver_anchor_authority_loss_and_new_nonraid_mission_discard_optional_binding() {
    for new_mission in [false, true] {
        let (mut config, mut s) = maneuver_scene();
        config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
        let mut bot = HierarchyBot::new(config).unwrap();
        let first = bot.step(&s, &Default::default()).unwrap();
        assert!(bot.combat_positioner.maneuver_binding_for_test().is_some());
        let mut order = first.decision.mission.unwrap();
        s.tick = Tick(15);
        if new_mission {
            order.id = MissionId(999);
            order.kind = MissionKind::Hold;
            order.target = None;
            order.success = SuccessCondition::OccupyUntil {
                region: order.region,
                tick: Tick(100),
            };
        } else {
            order
                .deviations
                .retain(|d| *d != PermittedDeviation::Reposition);
        }
        bot.combat_positioner.process(
            &order,
            &s,
            first.commands,
            false,
            &BTreeSet::from([UnitId(1), UnitId(2)]),
            &BTreeSet::new(),
        );
        assert!(
            bot.combat_positioner.maneuver_binding_for_test().is_none(),
            "old optional binding survived changed authority/mission: new_mission={new_mission}"
        );
    }
}

#[test]
fn maneuver_anchor_fixed_original_member_prevents_partial_primary_group() {
    let (mut config, mut s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    let order = first.decision.mission.unwrap();
    s.tick = Tick(15);
    let mut proposals = first.commands;
    proposals
        .iter_mut()
        .find(|p| p.command.unit() == UnitId(1))
        .unwrap()
        .command = CoreCommand::CancelOrders { unit: UnitId(1) };
    let (_, r) = bot.combat_positioner.process(
        &order,
        &s,
        proposals,
        false,
        &BTreeSet::from([UnitId(1), UnitId(2)]),
        &BTreeSet::new(),
    );
    let r = serde_json::to_value(r.unwrap()).unwrap();
    assert_eq!(r["maneuver_anchor"]["reason"], "incomplete_moving_group");
    assert_eq!(r["maneuver_anchor"]["applied"], false);
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
}

#[test]
fn maneuver_anchor_unarmed_original_mover_requires_whole_real_fallback() {
    let (mut config, mut s) = maneuver_scene();
    let mut unarmed = s.profiles["fighter"].clone();
    unarmed.name = "unarmed-source-test".into();
    unarmed.range = 0.;
    unarmed.damage = 0.;
    unarmed.combat.nominal_dps = 0.;
    s.profiles.insert(unarmed.name.clone(), unarmed);
    s.units[0].definition = "unarmed-source-test".into();
    s.units[0].range = 0.;
    // Synthetic mechanics only: current weaker contacts avoid the separate
    // superior-line gate while testing the missing per-member envelope.
    for c in &mut s.contacts {
        c.health_fraction = Some(0.4);
    }
    let ordinary = HierarchyBot::new(config.clone())
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    assert!(
        ordinary
            .decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted)
    );
    assert_eq!(
        ordinary
            .commands
            .iter()
            .filter(|p| matches!(
                p.command,
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    ..
                }
            ))
            .count(),
        2,
        "ordinary fixture must include the nonfixed unarmed original member"
    );
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let mut anchored = bot.step(&s, &Default::default()).unwrap();
    let e = anchored
        .decision
        .events
        .iter_mut()
        .find(|e| e.event == "combat_positioning")
        .unwrap();
    let mut r: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
    assert_eq!(
        r["maneuver_anchor"]["reason"],
        "unsupported_request_envelope"
    );
    assert_eq!(r["maneuver_anchor"]["applied"], false);
    r.as_object_mut().unwrap().remove("maneuver_anchor");
    e.detail = serde_json::to_string(&r).unwrap();
    let mut expected = ordinary;
    let e = expected
        .decision
        .events
        .iter_mut()
        .find(|e| e.event == "combat_positioning")
        .unwrap();
    let r: serde_json::Value = serde_json::from_str(&e.detail).unwrap();
    e.detail = serde_json::to_string(&r).unwrap();
    assert_eq!(
        serde_json::to_value(anchored).unwrap(),
        serde_json::to_value(expected).unwrap(),
        "one missing P/F envelope must restore the complete actual ordinary executor/state output"
    );
    assert!(bot.combat_positioner.maneuver_binding_for_test().is_none());
}
#[test]
fn maneuver_anchor_visible_primary_does_not_mislabel_unsupported_scope_as_missing_los() {
    let (mut config, s) = maneuver_scene();
    config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
    let mut bot = HierarchyBot::new(config).unwrap();
    let first = bot.step(&s, &Default::default()).unwrap();
    let mut order = first.decision.mission.unwrap();
    assert!(
        s.current_contacts()
            .any(|c| Some(c.id) == order.target && c.visibility == Visibility::LineOfSight)
    );
    order
        .deviations
        .retain(|d| *d != PermittedDeviation::ChangeFormation);
    let (_, r) = bot.combat_positioner.process(
        &order,
        &s,
        first.commands,
        false,
        &BTreeSet::from([UnitId(1), UnitId(2)]),
        &BTreeSet::new(),
    );
    let r = serde_json::to_value(r.unwrap()).unwrap();
    assert_eq!(r["maneuver_anchor"]["reason"], "unsupported_scope");
    assert_eq!(r["maneuver_anchor"]["applied"], false);
}

#[test]
fn maneuver_anchor_successful_primary_group_preserves_actual_shared_fire_on_and_off() {
    for fire in [
        SharedFireTarget::Off,
        SharedFireTarget::CurrentCombatFocus,
        SharedFireTarget::MissionTargetFirst,
    ] {
        let (mut config, s) = maneuver_scene();
        config.shared_fire_target = fire;
        let ordinary = HierarchyBot::new(config.clone())
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        config.raid_maneuver_anchor = RaidManeuverAnchor::ObservedObjective;
        let anchored = HierarchyBot::new(config)
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        let r: serde_json::Value = serde_json::from_str(
            &anchored
                .decision
                .events
                .iter()
                .find(|e| e.event == "combat_positioning")
                .unwrap()
                .detail,
        )
        .unwrap();
        assert_eq!(
            r["maneuver_anchor"]["applied"], true,
            "fire test requires actual complete P group"
        );
        assert_eq!(r["focus"], 91);
        let channel = |step: &BotStep| {
            step.commands
                .iter()
                .filter_map(|p| match p.command {
                    CoreCommand::SetFireTarget { unit, target } => Some((unit, target)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(channel(&anchored), channel(&ordinary));
        if fire == SharedFireTarget::Off {
            assert!(channel(&anchored).is_empty());
        } else {
            assert_eq!(channel(&anchored).len(), 2);
            assert!(channel(&anchored).iter().all(|(_, t)| *t
                == Some(UnitId(if fire == SharedFireTarget::CurrentCombatFocus {
                    91
                } else {
                    90
                }))));
        }
    }
}
