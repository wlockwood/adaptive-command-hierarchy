//! Cross-layer reserve delivery regressions. Synthetic snapshots and explicit
//! adapter ACKs exercise the real runtime without native simulation.
use ach_core::{team::*, terrain::*, *};
use std::sync::Arc;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn fixture() -> (TeamConfig, ActorSnapshot) {
    let authority = region(600., 600., 590.);
    let assembly = region(600., 600., 20.);
    let config = TeamConfig {
        schema_version: 1,
        platoons: vec![
            PlatoonSpec {
                id: PlatoonId(1),
                settings: BotConfig {
                    mission: MissionKind::Raid,
                    target: Some(UnitId(90)),
                    region: authority,
                    rally: assembly.center,
                    deadline: Tick(2000),
                    expires: Tick(2100),
                    budget: ResourceAmount::default(),
                    ..Default::default()
                },
                members: vec![UnitId(1)],
                priority: 1,
                objective_region: region(1000., 600., 20.),
                assembly_region: assembly,
                desired_combat_value: 200.,
            },
            PlatoonSpec {
                id: PlatoonId(2),
                settings: BotConfig {
                    mission: MissionKind::Raid,
                    target: Some(UnitId(91)),
                    region: authority,
                    rally: Point2::new(600., 800.),
                    deadline: Tick(2000),
                    expires: Tick(2100),
                    budget: ResourceAmount::default(),
                    ..Default::default()
                },
                members: vec![UnitId(3)],
                priority: 2,
                objective_region: region(1000., 800., 20.),
                assembly_region: region(600., 800., 20.),
                desired_combat_value: 100.,
            },
        ],
        reserve: vec![UnitId(2)],
        reserve_region: region(100., 600., 20.),
        allocation: AllocationPolicy::ReserveByDeliveryV1,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1200., 1200.));
    s.profiles.insert(
        "combat".into(),
        UnitProfile {
            name: "combat".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 0.),
            build_time: 1.,
            build_power: 0.,
            speed: 300.,
            range: 20.,
            damage: 5.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 2.,
                ground_movement:true,acceleration:300.,braking:600.,turn_rate_degrees:10800.,
                turn_in_place:true,turn_in_place_angle_limit:90.,
                nominal_dps: 5.,
                ..Default::default()
            },
        },
    );
    let mut dummy = s.profiles["combat"].clone();
    dummy.name = "dummy".into();
    dummy.damage = 0.;
    dummy.combat.nominal_dps = 0.;
    dummy.range = 0.;
    s.profiles.insert("dummy".into(), dummy);
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(1000., 600.),
        identity: Some("dummy".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut second_target = s.contacts[0].clone();
    second_target.id = UnitId(91);
    second_target.position.z = 800.;
    s.contacts.push(second_target);
    for (id, x, z) in [(1, 600., 600.), (2, 100., 600.), (3, 600., 800.)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "combat".into(),
            position: Point2::new(x, z),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 20.,
            speed: 300.,
        });
        s.own_movement_classes.insert(UnitId(id), "ground".into());
        s.own_kinematics.insert(UnitId(id),OwnKinematics {heading:0.,realized_velocity:None});
        s.own_ground_motion.insert(UnitId(id),OwnGroundMotion { route_destination:None,drive_speed:Some(DriveSpeedInterval {lower:0.,upper:0.}),braking_only:true});
    }
    s.known_static_blockers = Some(Arc::new(
        ach_core::static_blockers::StaticBlockerInventory::known(s.map_size, vec![]),
    ));
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1200.,
            step_z: 1200.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "ground".into(),
            cols: 30,
            rows: 30,
            cell_size_x: 40.,
            cell_size_z: 40.,
            passable: vec![true; 900],
        }],
        metal_nodes: vec![],
    }));
    (config, s)
}

fn accept(step: &TeamStep) -> AdapterFeedback {
    AdapterFeedback {
        commands: step
            .commands
            .iter()
            .map(|c| CommandResult {
                proposal: c.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    }
}

fn move_for(step: &TeamStep, unit: UnitId) -> Option<Point2> {
    step.commands.iter().find_map(|p| match p.command {
        CoreCommand::CombatIntent {
            unit: id,
            destination: Some(to),
            ..
        } if id == unit => Some(to),
        _ => None,
    })
}

#[test]
fn moved_anchor_rebuilds_only_after_correlated_stop_and_moves_to_new_route() {
    let (config, mut s) = fixture();
    let mut runtime = TeamRuntime::new(config).unwrap();
    let admission = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        admission
            .decision
            .reserve_delivery
            .as_ref()
            .unwrap()
            .transfers,
        1
    );
    s.tick = Tick(1);
    let moving = runtime.step(&s, &accept(&admission)).unwrap();
    assert!(move_for(&moving, UnitId(2)).is_some());
    // Real movement avoids the independent ninety-tick no-progress deadline.
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position
        .x = 200.;
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position
        .x = 850.;
    s.tick = Tick(60);
    let stopped = runtime.step(&s, &accept(&moving)).unwrap();
    assert!(move_for(&stopped, UnitId(2)).is_none());
    assert!(
        stopped
            .commands
            .iter()
            .any(|p| matches!(p.command, CoreCommand::CancelOrders { unit: UnitId(2) }))
    );
    s.tick = Tick(61);
    let acknowledged = runtime.step(&s, &accept(&stopped)).unwrap();
    assert!(move_for(&acknowledged, UnitId(2)).is_none());
    s.tick = Tick(62);
    let mut rebuilt = runtime.step(&s, &accept(&acknowledged)).unwrap();
    let mut destination =
        move_for(&rebuilt, UnitId(2)).expect("qualified moved anchor must resume after stop ACK");
    // Terrain routes may begin with a lateral cell-center chord. Follow the
    // actual emitted path, proving it progresses beyond the old 600 anchor.
    for tick in 63..100 {
        if destination.x > 700. {
            break;
        }
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position = destination;
        s.tick = Tick(tick);
        let feedback = accept(&rebuilt);
        rebuilt = runtime.step(&s, &feedback).unwrap();
        destination = move_for(&rebuilt, UnitId(2)).expect("rebuilt route must keep advancing");
    }
    assert!(
        destination.x > 700.,
        "must use the rebuilt route, not the stale anchor: {destination:?}"
    );
    let report = rebuilt.decision.reserve_delivery.unwrap();
    assert_eq!(report.counts, [1, 0, 0, 0, 0]);
    assert_eq!(report.transfers, 1);
    assert_eq!(report.episodes[0].reset_ready_at, Some(Tick(1)));
    assert_eq!(report.episodes[0].destination_review_at, Tick(62));
    assert_eq!(report.episodes[0].destination_revision, 1);
    assert_eq!(report.episodes[0].replans, 1);
    assert!(report.gated_units.contains(&UnitId(2)));
}

#[test]
fn authored_assembly_arrival_is_once_only_and_cannot_join_a_distant_live_anchor() {
    let (config, mut s) = fixture();
    let mut runtime = TeamRuntime::new(config).unwrap();
    let admission = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        admission
            .decision
            .reserve_delivery
            .as_ref()
            .unwrap()
            .assembly_arrived,
        0
    );
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position
        .x = 600.;
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(1))
        .unwrap()
        .position
        .x = 850.;
    s.tick = Tick(1);
    let arrival = runtime.step(&s, &accept(&admission)).unwrap();
    let report = arrival.decision.reserve_delivery.as_ref().unwrap();
    assert_eq!(report.assembly_arrived, 1);
    assert_eq!(report.episodes[0].assembly_arrived_at, Some(Tick(1)));
    assert_eq!(report.counts, [1, 0, 0, 0, 0]);
    assert_eq!(report.pending_value, 100.);
    s.tick = Tick(2);
    let repeated = runtime.step(&s, &accept(&arrival)).unwrap();
    let report = repeated.decision.reserve_delivery.as_ref().unwrap();
    assert_eq!(report.assembly_arrived, 1);
    assert_eq!(report.episodes[0].assembly_arrived_at, Some(Tick(1)));
    assert_eq!(report.counts, [1, 0, 0, 0, 0]);
    assert_eq!(runtime.reserve_delivery_report(), Some(report));
}

#[test]
fn child_tactics_begin_only_after_acknowledged_join_and_next_tick_barrier() {
    let (config, mut s) = fixture();
    // Already within the live anchor's disk; no authored assembly or route
    // estimate is needed to establish this synthetic own-pose observation.
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position
        .x = 610.;
    let mut runtime = TeamRuntime::new(config).unwrap();
    let mut feedback = AdapterFeedback::default();
    let mut joined = None;
    let mut first_child_command = None;
    let mut delivered_token = None;
    let mut original_tokens = None;
    for tick in 0..=120 {
        s.tick = Tick(tick);
        let step = runtime.step(&s, &feedback).unwrap();
        let report = step.decision.reserve_delivery.as_ref().unwrap();
        assert_eq!(
            report.transfers, 1,
            "one admission, no pending-demand duplicate"
        );
        let token = runtime.roster().token(UnitId(2)).unwrap();
        assert_eq!(*delivered_token.get_or_insert(token), token);
        let originals = [
            runtime.roster().token(UnitId(1)),
            runtime.roster().token(UnitId(3)),
        ];
        assert_eq!(*original_tokens.get_or_insert(originals), originals);
        let episode = &report.episodes[0];
        if let Some(at) = episode.joined_at {
            assert!(episode.reset_ready);
            assert!(episode.reset_ready_at.unwrap() < at);
            assert_eq!(*joined.get_or_insert(at), at);
        }
        let barrier_passed = joined.is_some_and(|at: Tick| s.tick > at);
        assert_eq!(report.gated_units.contains(&UnitId(2)), !barrier_passed);
        if move_for(&step, UnitId(2)).is_some() {
            assert!(
                barrier_passed,
                "ordinary tactics cannot run on the Joined tick"
            );
            first_child_command = Some(s.tick);
            break;
        }
        feedback = accept(&step);
    }
    assert!(
        joined.is_some(),
        "actual correlated ACKs and own poses must reach Joined"
    );
    assert!(
        first_child_command.is_some_and(|at| at > joined.unwrap()),
        "the real child runtime must eventually emit a tactical command"
    );
}

#[test]
fn unknown_contact_cannot_be_replaced_by_unbounded_default_guard() {
    let (config, mut s) = fixture();
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1100., 1100.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 1.,
    });
    let mut runtime = TeamRuntime::new(config).unwrap();
    let step = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    let report = step.decision.reserve_delivery.unwrap();
    assert_eq!(
        report.transfers, 0,
        "without a derivable guard, distant unknown facts must not become Default authority"
    );
    assert!(
        report.defers.iter().any(|d| d.reason == "guard_unknown"),
        "a guard refusal must survive into compact typed defer accounting"
    );
}

#[test]
fn defend_delivery_retains_the_asset_leash_before_join() {
    let (mut config, mut s) = fixture();
    config.platoons[0].settings.mission = MissionKind::Defend;
    config.platoons[0].settings.target = Some(UnitId(4));
    // Existing member is outside the asset leash. A reserve already inside it
    // cannot be sent out to that distant member merely to manufacture a join.
    s.units[0].position.x = 850.;
    s.units[1].position.x = 200.;
    let mut asset_profile = s.profiles["dummy"].clone();
    asset_profile.role = UnitRole::Factory;
    s.profiles.insert("factory".into(), asset_profile);
    s.units.push(OwnUnit {
        id: UnitId(4),
        definition: "factory".into(),
        position: Point2::new(100., 600.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Factory,
        range: 0.,
        speed: 0.,
    });
    config.platoons[0].objective_region = region(100., 600., 20.);
    let mut runtime = TeamRuntime::new(config).unwrap();
    let step = runtime.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        step.decision.reserve_delivery.unwrap().transfers,
        0,
        "the existing positioner's Defend asset256 cap must survive pre-join delivery"
    );
}

#[test]
fn new_public_obstruction_stops_an_existing_delivery_before_review_cadence() {
    let (config, mut s) = fixture();
    let mut runtime = TeamRuntime::new(config).unwrap();
    let initial = runtime.step(&s, &Default::default()).unwrap();
    assert_eq!(
        initial
            .decision
            .reserve_delivery
            .as_ref()
            .unwrap()
            .transfers,
        1
    );
    s.tick = Tick(1);
    let moving = runtime.step(&s, &accept(&initial)).unwrap();
    assert!(moving.commands.iter().any(|p| p.command.unit() == UnitId(2)
        && matches!(
            p.command,
            CoreCommand::CombatIntent {
                destination: Some(_),
                ..
            }
        )));
    let from = s.own(UnitId(2)).unwrap().position;
    let destination = move_for(&moving, UnitId(2)).unwrap();
    let midpoint = Point2::new(
        (from.x + destination.x) * 0.5,
        (from.z + destination.z) * 0.5,
    );
    assert!(from.distance(midpoint) > 4.);
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        s.map_size,
        vec![static_blockers::PublicBlocker {
            min: Point2::new(midpoint.x - 1., midpoint.z - 1.),
            max: Point2::new(midpoint.x + 1., midpoint.z + 1.),
            blocks_movement: true,
            crushable: false,
        }],
    )));
    s.tick = Tick(2);
    let blocked = runtime.step(&s, &accept(&moving)).unwrap();
    assert!(
        !blocked
            .commands
            .iter()
            .any(|p| p.command.unit() == UnitId(2)
                && matches!(p.command, CoreCommand::CombatIntent { .. }))
    );
    assert!(
        blocked
            .commands
            .iter()
            .any(|p| p.command.unit() == UnitId(2)
                && matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
    let report = blocked.decision.reserve_delivery.unwrap();
    assert_eq!(report.transfers, 1);
    assert_eq!(report.counts, [1, 0, 0, 0, 0]);
    assert!(report.gated_units.contains(&UnitId(2)));
    assert_eq!(report.episodes[0].outcome, "open");
}
