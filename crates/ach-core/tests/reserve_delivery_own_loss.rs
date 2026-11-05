//! D4 runtime transaction for `reserve_by_delivery_v1`, exercised through the real `TeamRuntime::step`.
//! Synthetic actor snapshots and fake feedback only: no World, no native process.
use ach_core::{team::*, terrain::*, *};
use std::sync::Arc;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn profile(name: &str, damage: f32, dps: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.,
        cost: ResourceAmount::new(100., 1200.),
        build_time: 1.,
        build_power: 0.,
        speed: 10.,
        range: if damage > 0. { 20. } else { 0. },
        damage,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius: 1.,
            ground_movement:true,acceleration:300.,braking:600.,turn_rate_degrees:10800.,
            turn_in_place:true,turn_in_place_angle_limit:90.,
            nominal_dps: dps,
            ..Default::default()
        },
    }
}

/// Two Raid platoons, reserve units 3.., all inside the authority disk, unarmed contacts (no threat disks).
fn fixture(policy: AllocationPolicy, reserve: &[u64]) -> (TeamConfig, ActorSnapshot) {
    let authority = region(50., 50., 70.);
    let mut config = TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: reserve.iter().map(|id| UnitId(*id)).collect(),
        reserve_region: region(15., 50., 10.),
        allocation: policy,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(100., 100.));
    snapshot
        .profiles
        .insert("combat".into(), profile("combat", 5., 5.));
    snapshot
        .profiles
        .insert("dummy".into(), profile("dummy", 0., 0.));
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
            identity: Some("dummy".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
    }
    let mut positions = vec![(1, Point2::new(75., 50.)), (2, Point2::new(25., 75.))];
    for (index, id) in reserve.iter().enumerate() {
        positions.push((*id, Point2::new(15., 40. + 4. * index as f32)));
    }
    for (id, position) in positions {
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
    snapshot.known_static_blockers = Some(Arc::new(
        ach_core::static_blockers::StaticBlockerInventory::known(snapshot.map_size, vec![]),
    ));
    for unit in &snapshot.units {
        snapshot.own_kinematics.insert(unit.id,OwnKinematics {heading:0.,realized_velocity:None});
        snapshot.own_ground_motion.insert(unit.id,OwnGroundMotion { route_destination:None,drive_speed:Some(DriveSpeedInterval {lower:0.,upper:0.}),braking_only:true});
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

fn accept(commands: &[CommandProposal]) -> AdapterFeedback {
    AdapterFeedback {
        commands: commands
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
fn at(snapshot: &ActorSnapshot, tick: u64) -> ActorSnapshot {
    let mut s = snapshot.clone();
    s.tick = Tick(tick);
    s
}
fn report(step: &TeamStep) -> &ReserveDeliveryReport {
    step.decision
        .reserve_delivery
        .as_ref()
        .expect("delivery report")
}
fn counts_partition(r: &ReserveDeliveryReport) {
    assert_eq!(
        r.transfers,
        r.counts.iter().sum::<u64>(),
        "transfers = open + joined + lost + failed + aborted"
    );
    assert_eq!(r.episodes.len() as u64, r.transfers);
    let value: f64 = r.admitted_values.iter().sum();
    let episodes: f64 = r.episodes.iter().map(|e| e.admitted_value).sum();
    assert!(
        (value - episodes).abs() < 1e-6,
        "admitted value bins reconcile with episodes"
    );
}

#[test]
fn only_certified_destruction_of_an_absent_original_member_reopens_known_demand() {
    for kind in [
        None,
        Some(OwnLifecycleKind::Reclaimed),
        Some(OwnLifecycleKind::Destroyed),
    ] {
        let (mut config, mut base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3, 4]);
        config.reserve.retain(|id| *id != UnitId(4));
        config.platoons[0].members.push(UnitId(4));
        config.platoons[0].desired_combat_value = 200.;
        config.platoons[1].desired_combat_value = 120.;
        base.units
            .iter_mut()
            .find(|u| u.id == UnitId(1))
            .unwrap()
            .health = 100.;
        // Both original members begin near their own target; reserve3 remains separate.
        base.units
            .iter_mut()
            .find(|u| u.id == UnitId(4))
            .unwrap()
            .position = Point2::new(70., 55.);
        let mut team = TeamRuntime::new(config).unwrap();
        let first = team.step(&base, &Default::default()).unwrap();
        assert_eq!(
            report(&first).transfers,
            0,
            "initial live value240 covers desired200"
        );
        let mut missing = at(&base, 1);
        missing.units.retain(|u| u.id != UnitId(1));
        missing.own_kinematics.remove(&UnitId(1));
        missing.own_ground_motion.remove(&UnitId(1));
        missing.own_movement_classes.remove(&UnitId(1));
        let mut feedback = accept(&first.commands);
        feedback.own_lifecycle = kind
            .into_iter()
            .map(|kind| OwnLifecycleEvent {
                unit: UnitId(1),
                side: 0,
                tick: Tick(1),
                kind,
            })
            .collect();
        let after = team.step(&missing, &feedback).unwrap();
        let mission = report(&after)
            .missions
            .iter()
            .find(|m| m.platoon == PlatoonId(1))
            .unwrap();
        if kind == Some(OwnLifecycleKind::Destroyed) {
            assert_eq!(
                mission.joined_value,
                Some(120.),
                "certified absent original contributes known0"
            );
            assert_eq!(mission.effective_demand, Some(80.));
        } else {
            assert_eq!(
                mission.joined_value, None,
                "absence/reclaim must preserve existing unknown semantics"
            );
        }
        missing.tick = Tick(30);
        let planned = team.step(&missing, &accept(&after.commands)).unwrap();
        assert_eq!(
            report(&planned).transfers,
            u64::from(kind == Some(OwnLifecycleKind::Destroyed))
        );
        counts_partition(report(&planned));
        assert_eq!(
            team.assignments().assignment(UnitId(1)),
            Some(Some(PlatoonId(1))),
            "loss does not rewrite original membership"
        );
    }
}
