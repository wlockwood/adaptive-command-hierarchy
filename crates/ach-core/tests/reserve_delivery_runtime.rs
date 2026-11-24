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
            ground_movement: true,
            acceleration: 300.,
            braking: 600.,
            turn_rate_degrees: 10800.,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.,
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
        snapshot.own_kinematics.insert(
            unit.id,
            OwnKinematics {
                heading: 0.,
                realized_velocity: None,
            },
        );
        snapshot.own_ground_motion.insert(
            unit.id,
            OwnGroundMotion {
                route_destination: None,
                drive_speed: Some(DriveSpeedInterval {
                    lower: 0.,
                    upper: 0.,
                }),
                braking_only: true,
            },
        );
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
fn unit_commands(commands: &[CommandProposal], unit: u64) -> Vec<&CommandProposal> {
    commands
        .iter()
        .filter(|c| c.command.unit() == UnitId(unit))
        .collect()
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

fn spatial_fixture() -> (TeamConfig, ActorSnapshot) {
    let policy: AllocationPolicy=serde_json::from_str("\"reserve_by_delivery_spatial_v2\"").unwrap();
    let (mut config,mut snapshot)=fixture(policy,&[3]);
    snapshot.map_size=Point2::new(1000.,1000.);
    let authority=region(512.,512.,720.);
    for p in &mut config.platoons {p.settings.region=authority;}
    config.platoons[0].members.push(UnitId(4));
    config.platoons[1].desired_combat_value=120.;
    config.reserve_region=region(120.,348.,40.);
    for u in &mut snapshot.units {
        u.position=match u.id.0 {1=>Point2::new(100.,300.),2=>Point2::new(500.,700.),3=>Point2::new(120.,348.),_=>unreachable!()};
    }
    let mut other=snapshot.units[0].clone();other.id=UnitId(4);other.health=100.;other.position=Point2::new(700.,300.);
    snapshot.units.push(other);
    snapshot.own_movement_classes.insert(UnitId(4),"bot".into());
    snapshot.own_kinematics.insert(UnitId(4),snapshot.own_kinematics[&UnitId(1)]);
    snapshot.own_ground_motion.insert(UnitId(4),snapshot.own_ground_motion[&UnitId(1)]);
    snapshot.known_static_blockers=Some(Arc::new(static_blockers::StaticBlockerInventory::known(snapshot.map_size,vec![])));
    let terrain=Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
    terrain.map_size=snapshot.map_size;terrain.heights.step_x=100.;terrain.heights.step_z=100.;
    terrain.passability[0].cell_size_x=100.;terrain.passability[0].cell_size_z=100.;
    (config,snapshot)
}

#[test]
fn spatial_join_reaches_existing_flank_without_centroid_move_and_v1_stays_outside() {
    let (config,base)=spatial_fixture();
    let mut legacy=config.clone();legacy.allocation=AllocationPolicy::ReserveByDeliveryV1;
    for (configuration,expected) in [(config,true),(legacy,false)] {
        let mut team=TeamRuntime::new(configuration).unwrap();let mut feedback=AdapterFeedback::default();let mut joined=false;
        for tick in 0..=40 {
            let step=team.step(&at(&base,tick),&feedback).unwrap();
            let rep=report(&step);joined|=rep.counts[1]>0;
            if !expected {
                for episode in &rep.episodes {
                    assert!(serde_json::to_value(episode).unwrap().get("spatial_anchor").is_none());
                }
            }
            if expected && tick==0 {assert_eq!(rep.admitted_this_tick,1,"{rep:#?}");}
            if expected && !joined {
                assert!(unit_commands(&step.commands,3).iter().all(|c|matches!(c.command,
                    CoreCommand::CancelOrders{..}|CoreCommand::SetFireTarget{target:None,..})),"flank arrival must not issue a centroid Move: {:?}",step.commands);
            }
            if let Some(e)=rep.episodes.first()&& let Some(joined_at)=e.joined_at {assert!(joined_at.0>=16,"original confirmation retained");}
            feedback=accept(&step.commands);
        }
        assert_eq!(joined,expected,"wide formation result; current stationary force never moves in this source-only test");
    }
}

#[test]
fn spatial_join_requires_real_reset_stop_acknowledgments() {
    let (config,base)=spatial_fixture();let mut team=TeamRuntime::new(config).unwrap();
    for tick in 0..=40 {
        let step=team.step(&at(&base,tick),&AdapterFeedback::default()).unwrap();
        assert_eq!(report(&step).counts[1],0);
        let evidence = serde_json::to_value(&report(&step).episodes[0]).unwrap();
        assert!(evidence["spatial_anchor"]["confirmation"].is_null());
        assert!(unit_commands(&step.commands,3).iter().all(|c|!matches!(c.command,CoreCommand::CombatIntent{..})));
    }
}

#[test]
fn spatial_join_uses_current_member_geometry_when_the_original_anchor_moves() {
    let (config, mut base) = spatial_fixture();
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team.step(&base, &AdapterFeedback::default()).unwrap();
    assert_eq!(report(&first).admitted_this_tick, 1);
    let qualification = &serde_json::to_value(&report(&first).episodes[0]).unwrap()
        ["spatial_anchor"]["qualification"];
    assert_eq!(qualification["member"]["unit"], 1);
    assert_eq!(qualification["tick"], 0);
    assert_eq!(qualification["member_position"], serde_json::json!({"x": 100.0, "z": 300.0}));
    // The selected flank member leaves and a second eligible member replaces it.
    // The delivered unit and both members remain known to their own side.
    base.units.iter_mut().find(|u| u.id == UnitId(1)).unwrap().position =
        Point2::new(700., 500.);
    base.units.iter_mut().find(|u| u.id == UnitId(4)).unwrap().position =
        Point2::new(96., 304.);
    let mut feedback = accept(&first.commands);
    let mut joined_at = None;
    for tick in 1..=40 {
        if tick == 10 {
            base.units.iter_mut().find(|u| u.id == UnitId(1)).unwrap().position =
                Point2::new(100., 300.);
            base.units.iter_mut().find(|u| u.id == UnitId(4)).unwrap().position =
                Point2::new(700., 500.);
        }
        let step = team.step(&at(&base, tick), &feedback).unwrap();
        let delivery = &report(&step).episodes[0];
        joined_at = delivery.joined_at;
        if let Some(joined) = joined_at {
            let evidence = serde_json::to_value(delivery).unwrap();
            let proof = &evidence["spatial_anchor"];
            assert_eq!(&proof["qualification"], qualification);
            let start = &proof["confirmation"][0];
            let end = &proof["confirmation"][1];
            assert_eq!(start["member"]["unit"], 4);
            assert_eq!(end["member"]["unit"], 1);
            assert_eq!(end["member_position"], serde_json::json!({"x": 100.0, "z": 300.0}));
            assert_eq!(start["member_position"], serde_json::json!({"x": 96.0, "z": 304.0}));
            assert_eq!(end["tick"], joined.0);
            assert_eq!(end["tick"].as_u64().unwrap() - start["tick"].as_u64().unwrap(), 15);
            for observation in [qualification, start, end] {
                let member = UnitId(observation["member"]["unit"].as_u64().unwrap());
                let token = team.roster().token(member).unwrap();
                assert_eq!(observation["member"]["owner"], token.owner.0);
                assert_eq!(observation["member"]["epoch"], token.epoch);
                assert_eq!(observation["source_position"], serde_json::json!({"x": 120.0, "z": 348.0}));
            }
            break;
        }
        assert!(unit_commands(&step.commands, 3).iter().all(|command|
            matches!(command.command, CoreCommand::CancelOrders { .. }
                | CoreCommand::SetFireTarget { target: None, .. })));
        feedback = accept(&step.commands);
    }
    assert!(joined_at.is_some_and(|tick| tick.0 >= 16));
}

#[test]
fn spatial_join_cannot_use_itself_or_a_structure_when_existing_members_are_inactive() {
    let (config,mut base)=spatial_fixture();
    let mut team=TeamRuntime::new(config).unwrap();
    let first=team.step(&base,&AdapterFeedback::default()).unwrap();
    assert_eq!(report(&first).admitted_this_tick,1);
    for u in &mut base.units {if u.id==UnitId(1)||u.id==UnitId(4) {u.active=false;}}
    base.tick=Tick(1);
    let step=team.step(&base,&accept(&first.commands)).unwrap();
    assert_eq!(report(&step).counts[1],0);
    assert!(report(&step).episodes[0].joined_at.is_none());
}

#[test]
fn a_reserve_unit_is_admitted_once_acknowledged_stopped_confirmed_and_joined() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let r = report(&first);
    assert_eq!(r.admitted_this_tick, 1, "{r:?}");
    assert_eq!(r.counts[0], 1);
    assert_eq!(first.decision.transfers.len(), 1);
    let transfer = &first.decision.transfers[0];
    assert_eq!(transfer.unit, UnitId(3));
    assert_eq!(transfer.new_epoch, transfer.old_epoch + 1);
    // Admission tick: exactly the receiver-token reset pair for the new unit, no Move, no tactics.
    let commands = unit_commands(&first.commands, 3);
    assert_eq!(commands.len(), 2, "{commands:?}");
    assert!(commands.iter().all(|c| c.owner == transfer.new_owner
        && c.epoch == transfer.new_epoch
        && c.mission.is_none()));
    assert!(
        commands
            .iter()
            .any(|c| matches!(c.command, CoreCommand::CancelOrders { .. }))
    );
    assert!(
        commands
            .iter()
            .any(|c| matches!(c.command, CoreCommand::SetFireTarget { target: None, .. }))
    );
    assert!(r.gated_units.contains(&UnitId(3)));
    let state = first
        .decision
        .assignments
        .iter()
        .find(|a| a.unit == UnitId(3))
        .unwrap();
    assert_eq!(state.state, TeamAssignmentState::Transferring);
    counts_partition(r);

    let mut previous = first.commands.clone();
    let mut last = None;
    for tick in 1..=80 {
        let step = team.step(&at(&base, tick), &accept(&previous)).unwrap();
        // Ordinary tactics never touch the gated unit before the join tick has passed.
        let rep = report(&step).clone();
        counts_partition(&rep);
        if rep.counts[1] == 0 {
            // The unit starts inside the join disk, so the ledger never needs a Move: before the join tick only
            // the reset/stop Cancel+ClearFire pairs may name it. Any CombatIntent would be ordinary tactics.
            for c in unit_commands(&step.commands, 3) {
                assert!(
                    matches!(
                        c.command,
                        CoreCommand::CancelOrders { .. }
                            | CoreCommand::SetFireTarget { target: None, .. }
                    ),
                    "{c:?}"
                );
            }
        }
        previous = step.commands.clone();
        last = Some(step);
        if rep.counts[1] == 1 {
            break;
        }
    }
    let last = last.unwrap();
    let r = report(&last);
    assert_eq!(r.counts, [0, 1, 0, 0, 0], "{r:?}");
    let episode = &r.episodes[0];
    assert_eq!(episode.outcome, "joined");
    assert!(episode.reset_ready && episode.joined_at.is_some());
    assert!(
        r.gated_units.contains(&UnitId(3)),
        "joined units become eligible only on the NEXT tick"
    );
    let joined_at = episode.joined_at.unwrap().0;
    let next = team
        .step(&at(&base, joined_at + 1), &accept(&previous))
        .unwrap();
    assert!(!report(&next).gated_units.contains(&UnitId(3)));
    assert_eq!(
        report(&next).counts,
        [0, 1, 0, 0, 0],
        "sticky outcome, no second admission"
    );
}

#[test]
fn legacy_modes_serialize_without_any_delivery_field() {
    for policy in [
        AllocationPolicy::Fixed,
        AllocationPolicy::ReserveByShortfall,
    ] {
        let (config, base) = fixture(policy, &[3]);
        let mut team = TeamRuntime::new(config).unwrap();
        let step = team
            .step(&at(&base, 0), &AdapterFeedback::default())
            .unwrap();
        assert!(step.decision.reserve_delivery.is_none());
        let text = serde_json::to_string(&step.decision).unwrap();
        assert!(!text.contains("reserve_delivery"), "{policy:?}");
    }
    assert_eq!(
        serde_json::to_string(&AllocationPolicy::Fixed).unwrap(),
        "\"fixed\""
    );
    assert_eq!(
        serde_json::to_string(&AllocationPolicy::ReserveByDeliveryV1).unwrap(),
        "\"reserve_by_delivery_v1\""
    );
}

#[test]
fn the_direct_manual_transfer_has_no_untracked_path_in_the_new_mode() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3, 4, 5, 6]);
    let mut team = TeamRuntime::new(config).unwrap();
    let step = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let reserve_left: Vec<_> = team.assignments().members(None).into_iter().collect();
    let before = team.assignments().history().len();
    let unit = reserve_left.first().copied();
    if let Some(unit) = unit {
        assert_eq!(
            team.transfer_reserve(unit, PlatoonId(1), Tick(0))
                .unwrap_err(),
            CoreError::UnsupportedConstraint
        );
    }
    assert_eq!(team.assignments().history().len(), before);
    counts_partition(report(&step));
}

#[test]
fn a_rejected_reset_closes_the_episode_pauses_the_recipient_and_keeps_the_unit_out_of_tactics() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let rejected = AdapterFeedback {
        commands: first
            .commands
            .iter()
            .map(|c| CommandResult {
                proposal: c.id,
                accepted: false,
                reason: Some("rejected".into()),
            })
            .collect(),
        ..Default::default()
    };
    let second = team.step(&at(&base, 1), &rejected).unwrap();
    let r = report(&second);
    assert_eq!(r.counts, [0, 0, 0, 1, 0], "{r:?}");
    let episode = &r.episodes[0];
    assert_eq!(
        (episode.outcome.as_str(), episode.reason.as_deref()),
        ("failed_before_join", Some("reset_failed"))
    );
    assert!(episode.paused);
    assert!(r.gated_units.contains(&UnitId(3)));
    // Later intervals admit nothing more for that recipient and the failed unit stays gated and unmoved.
    let third = team
        .step(&at(&base, 30), &AdapterFeedback::default())
        .unwrap();
    let r = report(&third);
    assert_eq!(r.transfers, 1);
    assert!(r.gated_units.contains(&UnitId(3)));
    assert!(
        unit_commands(&third.commands, 3)
            .iter()
            .all(|c| !matches!(c.command, CoreCommand::CombatIntent { .. }))
    );
    counts_partition(r);
}

#[test]
fn duplicate_late_or_unknown_acknowledgments_are_ignored() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let mut feedback = accept(&first.commands);
    // Same acknowledgments twice plus an identity that was never issued.
    feedback.commands.extend(feedback.commands.clone());
    feedback.commands.push(CommandResult {
        proposal: ProposalId(9_999),
        accepted: false,
        reason: None,
    });
    let second = team.step(&at(&base, 1), &feedback).unwrap();
    let r = report(&second);
    assert_eq!(
        r.counts[3], 0,
        "an unknown rejection cannot fail an episode: {r:?}"
    );
    assert!(r.episodes[0].reset_ready);
    // A repeat of the old acknowledgments on a later tick changes nothing.
    assert_eq!(
        r.ignored_feedback, 0,
        "duplicates are consumed at routing and never reach the ledger"
    );
    let before = report(&second).clone();
    let third = team.step(&at(&base, 2), &accept(&first.commands)).unwrap();
    let after = report(&third);
    assert_eq!(after.counts, before.counts);
    assert_eq!(after.episodes.len(), 1);
}

#[test]
fn a_pending_delivery_is_not_requested_again_and_the_unit_is_never_enrolled_twice() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3, 4]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let admitted: Vec<_> = report(&first).episodes.iter().map(|e| e.unit).collect();
    assert!(!admitted.is_empty());
    let mut previous = first.commands.clone();
    let mut tick = 1;
    while tick <= 30 {
        let step = team.step(&at(&base, tick), &accept(&previous)).unwrap();
        previous = step.commands.clone();
        tick += 1;
    }
    let r = report(
        team.step(&at(&base, 31), &accept(&previous))
            .as_ref()
            .unwrap(),
    )
    .clone();
    let mut units: Vec<_> = r.episodes.iter().map(|e| (e.unit, e.epoch)).collect();
    units.sort();
    units.dedup();
    assert_eq!(
        units.len(),
        r.episodes.len(),
        "one episode per (unit, epoch)"
    );
    for unit in &admitted {
        assert!(
            !team.assignments().members(None).contains(unit),
            "an admitted unit never returns to reserve"
        );
    }
    counts_partition(&r);
}

#[test]
fn a_mission_past_its_deadline_aborts_the_open_episode_without_a_further_move() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let late = team
        .step(&at(&base, 700), &accept(&first.commands))
        .unwrap();
    let r = report(&late);
    assert_eq!(r.counts[0], 0, "{r:?}");
    assert_eq!(r.counts[1], 0);
    assert_eq!(r.counts[2] + r.counts[3] + r.counts[4], 1);
    assert!(
        late.commands
            .iter()
            .all(|c| !matches!(c.command, CoreCommand::CombatIntent { .. }))
    );
    counts_partition(r);
}

#[test]
fn a_whole_cohort_is_conserved_across_batches_and_value_bins() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3, 4, 5, 6, 7, 8]);
    let mut team = TeamRuntime::new(config).unwrap();
    let mut previous = vec![];
    let mut reports = vec![];
    for tick in 0..=140 {
        let step = team.step(&at(&base, tick), &accept(&previous)).unwrap();
        previous = step.commands.clone();
        let r = report(&step).clone();
        counts_partition(&r);
        reports.push(r);
    }
    let last = reports.last().unwrap();
    assert!(last.transfers >= 1, "{last:?}");
    assert!(last.transfers <= 6, "no unit is admitted twice");
    let reserve = team.assignments().members(None).len() as u64;
    let assigned_new = team
        .assignments()
        .history()
        .iter()
        .map(|t| t.unit)
        .collect::<std::collections::BTreeSet<_>>()
        .len() as u64;
    assert_eq!(
        assigned_new, last.transfers,
        "every transfer has exactly one episode"
    );
    assert_eq!(
        reserve + assigned_new,
        6,
        "reserve + delivered = the original cohort"
    );
}

#[test]
fn a_unit_that_vanishes_before_join_is_closed_unavailable_without_fabricated_loss_or_emission() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    assert_eq!(report(&first).counts[0], 1);
    let mut gone = at(&base, 1);
    gone.units.retain(|u| u.id != UnitId(3));
    gone.own_kinematics.remove(&UnitId(3));
    gone.own_ground_motion.remove(&UnitId(3));
    gone.own_movement_classes.remove(&UnitId(3));
    let second = team.step(&gone, &accept(&first.commands)).unwrap();
    let r = report(&second);
    assert_eq!(
        r.counts,
        [0, 0, 0, 1, 0],
        "absence without definite destruction is not a loss: {r:?}"
    );
    assert_eq!(
        r.episodes[0].reason.as_deref(),
        Some("own_observation_unavailable")
    );
    assert_eq!(
        r.episodes[0].cleanup, "required",
        "cleanup stays required; nothing is fabricated"
    );
    assert!(
        unit_commands(&second.commands, 3).is_empty(),
        "no command for an unobserved unit"
    );
    assert!(
        r.gated_units.contains(&UnitId(3)),
        "the closed unit stays out of ordinary tactics"
    );
}

#[test]
fn a_destroyed_unit_before_join_is_lost_and_never_re_enrolled_on_reappearance() {
    let (config, base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team
        .step(&at(&base, 0), &AdapterFeedback::default())
        .unwrap();
    let mut dead = at(&base, 1);
    for unit in &mut dead.units {
        if unit.id == UnitId(3) {
            unit.health = 0.;
        }
    }
    let second = team.step(&dead, &accept(&first.commands)).unwrap();
    assert_eq!(
        report(&second).counts,
        [0, 0, 1, 0, 0],
        "{:?}",
        report(&second)
    );
    // The unit reappears alive: the closed outcome is retained and no fresh delivery is created.
    let third = team
        .step(&at(&base, 2), &AdapterFeedback::default())
        .unwrap();
    let r = report(&third);
    assert_eq!((r.transfers, r.counts[2]), (1, 1), "{r:?}");
    counts_partition(r);
}

/// A real Joined transition is previewed while another reserve first gains
/// motion qualification. Admission must use the authoritative pre-commit
/// batch exclusion, then wake on the next tick after that closure commits.
#[test]
fn batch_closure_commits_before_replacement_admission_is_prepared() {
    let (mut config, mut base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3, 4]);
    config.operations_interval = 1000; // The follow-up must not wait for cadence.
    config.platoons[0].priority = 9;
    config.platoons[0].desired_combat_value = 500.;
    config.platoons[1].desired_combat_value = 1.;
    base.own_ground_motion
        .get_mut(&UnitId(4))
        .unwrap()
        .drive_speed = None;
    let mut team = TeamRuntime::new(config).unwrap();
    let mut feedback = AdapterFeedback::default();
    let mut defers_after_replacement = None;
    for tick in 0..=19 {
        let mut s = at(&base, tick);
        if tick >= 17 {
            s.own_ground_motion.get_mut(&UnitId(4)).unwrap().drive_speed =
                Some(DriveSpeedInterval {
                    lower: 0.,
                    upper: 0.,
                });
        }
        let step = team
            .step(&s, &feedback)
            .unwrap_or_else(|e| panic!("tick {tick}: {e:?}"));
        let r = report(&step);
        if tick == 0 {
            assert_eq!(r.transfers, 1);
            assert_eq!(r.episodes[0].unit, UnitId(3));
        }
        if tick == 17 {
            assert_eq!(
                r.episodes.len(),
                1,
                "replacement must wait for the old closure commit"
            );
            assert_eq!(r.episodes[0].outcome, "joined");
            assert_eq!(r.episodes[0].joined_at, Some(Tick(17)));
            assert_eq!(r.admitted_this_tick, 0);
            assert!(
                r.gated_units.contains(&UnitId(3)),
                "no child tactics on Joined tick"
            );
        }
        if tick >= 18 {
            assert_eq!(r.episodes.len(), 2);
            let replacement = r.episodes.iter().find(|e| e.unit == UnitId(4)).unwrap();
            assert_eq!(replacement.transferred_at, Tick(18));
            assert_eq!(replacement.epoch, 2);
            assert_eq!(r.episodes[0].joined_at, Some(Tick(17)));
            assert!(
                !r.gated_units.contains(&UnitId(3)),
                "child becomes eligible only next tick"
            );
            assert!(
                r.gated_units.contains(&UnitId(4)),
                "replacement requires its own reset/arrival proof"
            );
        }
        if tick == 18 {
            defers_after_replacement = Some(serde_json::to_value(&r.defers).unwrap());
        }
        if tick == 19 {
            assert_eq!(
                serde_json::to_value(&r.defers).unwrap(),
                defers_after_replacement.clone().unwrap(),
                "one-shot wake must clear: no extra off-cadence planning/deferral observation"
            );
        }
        feedback = accept(&step.commands);
    }
}

#[test]
fn current_unarmed_factory_becoming_certified_static_ghost_does_not_abort_delivery() {
    let (config, mut base) = fixture(AllocationPolicy::ReserveByDeliveryV1, &[3]);
    let mut p = profile("remembered-factory", 0., 0.);
    p.role = UnitRole::Factory;
    p.speed = 0.;
    p.combat.immutable_unarmed_static = true;
    p.combat.static_footprint = static_footprint::StaticFootprint::from_catalog_cells(1, 1);
    base.profiles.insert(p.name.clone(), p);
    base.contacts.push(Contact {
        id: UnitId(88),
        identity: Some("remembered-factory".into()),
        position: Point2::new(90., 90.),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut team = TeamRuntime::new(config).unwrap();
    let first = team.step(&base, &Default::default()).unwrap();
    assert_eq!(report(&first).counts[0], 1);
    let mut ghost = at(&base, 1);
    let c = ghost
        .contacts
        .iter_mut()
        .find(|c| c.id == UnitId(88))
        .unwrap();
    c.visibility = Visibility::Ghost;
    c.health_fraction = None;
    let next = team.step(&ghost, &accept(&first.commands)).unwrap();
    assert_eq!(
        report(&next).counts[0],
        1,
        "the CORE137 stale-factory classification must not abort a legal pending delivery"
    );
    assert!(report(&next).episodes[0].reason.is_none());
}
