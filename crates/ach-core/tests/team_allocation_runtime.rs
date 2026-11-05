use ach_core::{team::*, terrain::*, *};
use std::sync::Arc;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn fixture(policy: AllocationPolicy) -> (TeamConfig, ActorSnapshot) {
    let authority = region(50., 50., 70.);
    let mut config = TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![UnitId(3)],
        reserve_region: region(15., 50., 10.),
        allocation: policy,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
    snapshot.profiles.insert(
        "combat".into(),
        UnitProfile {
            name: "combat".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 1200.),
            build_time: 1.,
            build_power: 0.,
            speed: 10.,
            range: 20.,
            damage: 5.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 1.,
                nominal_dps: 5.,
                ..Default::default()
            },
        },
    );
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
            desired_combat_value: if id == 1 { 300. } else { 180. },
        });
        snapshot.contacts.push(Contact {
            id: UnitId(90 + id),
            position: assembly.center,
            identity: Some("combat".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
    }
    for (id, position) in [
        (1, Point2::new(75., 50.)),
        (2, Point2::new(25., 75.)),
        (3, Point2::new(15., 50.)),
    ] {
        snapshot.units.push(OwnUnit {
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
        snapshot
            .own_movement_classes
            .insert(UnitId(id), "bot".into());
    }
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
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
    }));
    (config, snapshot)
}

#[test]
fn adaptive_operations_serves_priority_before_a_larger_sibling_shortfall() {
    let (config, snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
    let mut runtime = TeamRuntime::new(config).unwrap();
    let out = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert_eq!(
        runtime.assignments().assignment(UnitId(3)),
        Some(Some(PlatoonId(2)))
    );
    assert_eq!(out.decision.transfers.len(), 1);
    let transfer = &out.decision.transfers[0];
    assert_eq!(
        (transfer.unit, transfer.from, transfer.to),
        (UnitId(3), None, Some(PlatoonId(2)))
    );
    assert_eq!(transfer.new_epoch, transfer.old_epoch + 1);
    assert_eq!(
        runtime.assignments().assignment(UnitId(1)),
        Some(Some(PlatoonId(1)))
    );
    assert_eq!(
        runtime.assignments().assignment(UnitId(2)),
        Some(Some(PlatoonId(2)))
    );
}

#[test]
fn fixed_operations_preserves_the_identical_initial_reserve() {
    let (config, snapshot) = fixture(AllocationPolicy::Fixed);
    let mut runtime = TeamRuntime::new(config).unwrap();
    let out = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert!(out.decision.transfers.is_empty());
    assert!(runtime.assignments().history().is_empty());
    assert_eq!(runtime.assignments().assignment(UnitId(3)), Some(None));
}

#[test]
fn unavailable_route_or_deadline_keeps_reserve_and_reports_a_blocker() {
    for blocked_by in ["route", "deadline"] {
        let (mut config, mut snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
        config.platoons[1].desired_combat_value = 100.;
        if blocked_by == "route" {
            let map = Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
            for row in 0..10 {
                map.passability[0].passable[row * 10 + 5] = false;
            }
        } else {
            config.platoons[0].settings.deadline = Tick(2);
        }
        let mut runtime = TeamRuntime::new(config).unwrap();
        let out = runtime
            .step(&snapshot, &AdapterFeedback::default())
            .unwrap();
        assert_eq!(
            runtime.assignments().assignment(UnitId(3)),
            Some(None),
            "{blocked_by}"
        );
        assert!(out.decision.transfers.is_empty(), "{blocked_by}");
        assert!(
            out.decision
                .operations
                .iter()
                .any(|event| event.tier == Tier::Operations
                    && event.unit == Some(UnitId(3))
                    && event.event.contains("block")
                    && !event.detail.is_empty()),
            "{blocked_by}: {:?}",
            out.decision.operations
        );
    }
}

#[test]
fn pending_transfer_counts_at_recipient_and_an_unchanged_request_does_not_repeat() {
    let (config, mut snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
    let mut runtime = TeamRuntime::new(config.clone()).unwrap();
    runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert_eq!(runtime.assignments().history().len(), 1);
    // No acknowledgment is supplied: this unit has allocation authority at the
    // recipient, but is still excluded from receiving tactical orders.
    let qualification = qualify_reserves(
        &config,
        runtime.assignments(),
        &snapshot,
        &runtime.missions(),
    )
    .unwrap();
    assert!(
        qualification
            .requests
            .iter()
            .all(|r| r.platoon != PlatoonId(2))
    );
    snapshot.tick = Tick(1);
    let out = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert_eq!(
        out.decision
            .assignments
            .iter()
            .find(|a| a.unit == UnitId(3))
            .unwrap()
            .state,
        TeamAssignmentState::Transferring
    );
    assert!(
        out.decision
            .platoons
            .iter()
            .flat_map(|p| &p.decision.issued)
            .all(|p| p.command.unit() != UnitId(3))
    );
    snapshot.tick = Tick(30);
    let repeated = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert!(repeated.decision.transfers.is_empty());
    assert_eq!(runtime.assignments().history().len(), 1);
    assert_eq!(
        runtime.assignments().assignment(UnitId(3)),
        Some(Some(PlatoonId(2)))
    );
}

#[test]
fn an_unmet_request_never_takes_an_active_sibling_member() {
    let (mut config, snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
    config.reserve.clear();
    config.platoons[1].members.push(UnitId(3));
    let mut runtime = TeamRuntime::new(config).unwrap();
    let out = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert!(out.decision.transfers.is_empty());
    assert_eq!(
        runtime.assignments().assignment(UnitId(1)),
        Some(Some(PlatoonId(1)))
    );
    for unit in [UnitId(2), UnitId(3)] {
        assert_eq!(
            runtime.assignments().assignment(unit),
            Some(Some(PlatoonId(2)))
        );
    }
}

#[test]
fn allocation_uses_this_ticks_witnessed_mission_closure() {
    let (mut config, mut snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
    config.platoons[1].settings.destruction_evidence = DestructionEvidence::Witnessed;
    let terrain = snapshot.known_terrain.take();
    let mut runtime = TeamRuntime::new(config).unwrap();
    runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert_eq!(runtime.assignments().assignment(UnitId(3)), Some(None));
    snapshot.tick = Tick(30);
    snapshot.known_terrain = terrain;
    snapshot.contacts.retain(|c| c.id != UnitId(92));
    let feedback = AdapterFeedback {
        destructions: vec![WitnessedDestruction {
            victim: UnitId(92),
            tick: Tick(30),
            position: Point2::new(25., 75.),
            pre_step_position: None,
            role: UnitRole::Combat,
        }],
        ..Default::default()
    };
    let out = runtime.step(&snapshot, &feedback).unwrap();
    assert_eq!(runtime.missions()[1].2, MissionStatus::Completed);
    assert_ne!(
        runtime.assignments().assignment(UnitId(3)),
        Some(Some(PlatoonId(2))),
        "{:?}",
        out.decision.operations
    );
}
#[test]
fn older_unfulfilled_shortfall_precedes_a_new_lower_id_request() {
    let (mut config, mut snapshot) = fixture(AllocationPolicy::ReserveByShortfall);
    config.platoons[0].desired_combat_value = 100.;
    for p in &mut config.platoons {
        p.priority = 5;
    }
    config.reserve.clear();
    snapshot.units[0].health = 100.;
    let incoming = snapshot.units.pop().unwrap();
    snapshot.own_movement_classes.remove(&UnitId(3));
    let mut runtime = TeamRuntime::new(config).unwrap();
    runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    snapshot.tick = Tick(30);
    snapshot.units[0].health = 20.;
    snapshot.units.push(incoming);
    snapshot
        .own_movement_classes
        .insert(UnitId(3), "bot".into());
    let out = runtime
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    assert_eq!(
        runtime.assignments().assignment(UnitId(3)),
        Some(Some(PlatoonId(2))),
        "{:?}",
        out.decision.operations
    );
}
