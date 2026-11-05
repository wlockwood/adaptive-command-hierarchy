use ach_core::{team::*, *};
use ach_minibar::{actor_snapshot, fixtures, team_host::MiniBarTeamStrategy};
use minibar::{BuildFacing, StrategyCadence, StrategyController, Vec2, World};
use std::collections::BTreeSet;

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}

fn fixture() -> (World, TeamConfig, minibar::EntityId) {
    let mut world = fixtures::test_world();
    let mut spawn = |side, name, x, z| {
        let definition = world.catalog.id(name).unwrap();
        world
            .spawn_active(side, definition, Vec2::new(x, z), BuildFacing::East)
            .unwrap()
    };
    let raider = spawn(0, "fixture-ranger", 300., 100.);
    let defender = spawn(0, "fixture-ranger", 200., 400.);
    let reserve = spawn(0, "fixture-ranger", 200., 250.);
    let own_asset = spawn(0, "fixture-factory", 150., 400.);
    let target = spawn(1, "fixture-factory", 800., 100.);
    let settings = |mission, target, evidence| BotConfig {
        mission,
        target: Some(UnitId(target)),
        destruction_evidence: evidence,
        region: region(512., 256., 700.),
        rally: Point2::new(200., 250.),
        deadline: Tick(240),
        expires: Tick(270),
        budget: ResourceAmount::default(),
        platoon_policy: PlatoonPolicy::Coordinated,
        ..Default::default()
    };
    let config = TeamConfig {
        schema_version: 1,
        platoons: vec![
            PlatoonSpec {
                id: PlatoonId(1),
                members: vec![UnitId(raider.to_raw())],
                settings: settings(
                    MissionKind::Raid,
                    target.to_raw(),
                    DestructionEvidence::Witnessed,
                ),
                priority: 1,
                objective_region: region(800., 100., 70.),
                assembly_region: region(550., 100., 60.),
                desired_combat_value: 100.,
            },
            PlatoonSpec {
                id: PlatoonId(2),
                members: vec![UnitId(defender.to_raw())],
                settings: settings(
                    MissionKind::Defend,
                    own_asset.to_raw(),
                    DestructionEvidence::Off,
                ),
                priority: 2,
                objective_region: region(150., 400., 70.),
                assembly_region: region(200., 400., 60.),
                desired_combat_value: 100.,
            },
        ],
        reserve: vec![UnitId(reserve.to_raw())],
        reserve_region: region(200., 250., 60.),
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    (world, config, target)
}

fn controller(config: TeamConfig) -> StrategyController<MiniBarTeamStrategy> {
    StrategyController::new(
        0,
        StrategyCadence::EVERY_TICK,
        MiniBarTeamStrategy::new(config).unwrap(),
    )
}

fn poll(
    world: &World,
    host: &mut StrategyController<MiniBarTeamStrategy>,
) -> Vec<minibar::QueuedAction> {
    host.strategy_mut()
        .supply_snapshot(actor_snapshot(world, 0).unwrap());
    let actions = host.poll(&world.observation(0).unwrap());
    assert!(
        host.strategy().error.is_none(),
        "{:?}",
        host.strategy().error
    );
    actions
}

#[test]
fn one_team_record_and_command_stream_cover_both_platoons_and_reserve() {
    let (world, config, _) = fixture();
    let expected: BTreeSet<_> = config
        .platoons
        .iter()
        .flat_map(|p| p.members.iter())
        .chain(config.reserve.iter())
        .copied()
        .collect();
    let mut host = controller(config);
    let actions = poll(&world, &mut host);
    assert!(!actions.is_empty());
    assert!(actions.iter().all(|action| action.side == 0));
    assert!(
        actions
            .windows(2)
            .all(|pair| pair[0].sequence + 1 == pair[1].sequence)
    );
    let record = host.strategy().last.as_ref().unwrap();
    assert_eq!((record.tick, record.side), (Tick(0), 0));
    assert!(record.mission.is_none());
    let team = record.team.as_ref().unwrap();
    assert_eq!(team.platoons.len(), 2);
    assert!(team.platoons.iter().all(|p| p.decision.team.is_none()));
    assert_eq!(
        record
            .issued
            .iter()
            .map(|p| p.id)
            .collect::<BTreeSet<_>>()
            .len(),
        record.issued.len()
    );
    assert_eq!(
        record
            .issued
            .iter()
            .map(|p| p.command.unit())
            .collect::<BTreeSet<_>>(),
        expected
    );
    for proposal in &record.issued {
        host.strategy().bot.roster().authorize(proposal).unwrap();
    }
    assert_eq!(record.ownership, host.strategy().bot.roster().records());
    assert_eq!(
        record.events.len(),
        team.operations.len()
            + team
                .platoons
                .iter()
                .map(|p| p.decision.events.len())
                .sum::<usize>()
    );
    assert_eq!(
        record.suppressed,
        team.platoons
            .iter()
            .map(|p| p.decision.suppressed)
            .sum::<usize>()
    );
}

#[test]
fn shared_pending_receipts_are_recorded_once_and_routed_to_the_issuing_child() {
    let (mut world, config, _) = fixture();
    let mut host = controller(config);
    let actions = poll(&world, &mut host);
    let first = host.strategy().last.clone().unwrap();
    world.enqueue_actions(actions);
    world.step();
    let receipts = host.strategy_mut().pending.feedback(&world, 0);
    assert_eq!(receipts.len(), first.issued.len());
    assert!(receipts.iter().all(|receipt| receipt.accepted));
    host.strategy_mut().supply_feedback(AdapterFeedback {
        commands: receipts.clone(),
        ..Default::default()
    });
    let next_actions = poll(&world, &mut host);
    let record = host.strategy().last.as_ref().unwrap();
    assert_eq!(record.feedback.commands, receipts);
    for child in &record.team.as_ref().unwrap().platoons {
        let previous = first
            .team
            .as_ref()
            .unwrap()
            .platoons
            .iter()
            .find(|p| p.platoon == child.platoon)
            .unwrap();
        let expected: Vec<_> = receipts
            .iter()
            .filter(|receipt| {
                previous
                    .decision
                    .issued
                    .iter()
                    .any(|proposal| proposal.id == receipt.proposal)
            })
            .cloned()
            .collect();
        assert_eq!(child.decision.feedback.commands, expected);
    }
    if let Some(action) = next_actions.first() {
        assert!(action.sequence > first.issued.len() as u64);
    }
}

#[test]
fn witnessed_events_accumulate_until_polled_are_bounded_and_respect_child_opt_out() {
    let (world, config, _) = fixture();
    let mut host = controller(config);
    assert_eq!(
        host.strategy().destruction_evidence(),
        DestructionEvidence::Witnessed
    );
    for victim in 1..=1040 {
        host.strategy_mut().supply_feedback(AdapterFeedback {
            destructions: vec![WitnessedDestruction {
                victim: UnitId(10000 + victim),
                tick: Tick(0),
                position: Point2::new(900., 400.),
                pre_step_position: None,
                role: UnitRole::Combat,
            }],
            ..Default::default()
        });
    }
    host.strategy_mut()
        .supply_feedback(AdapterFeedback::default());
    poll(&world, &mut host);
    let record = host.strategy().last.as_ref().unwrap();
    assert_eq!(record.feedback.destructions.len(), 1024);
    assert_eq!(record.feedback.destructions[0].victim, UnitId(10017));
    let team = record.team.as_ref().unwrap();
    assert_eq!(
        team.platoons[0].decision.feedback.destructions,
        record.feedback.destructions
    );
    assert!(team.platoons[1].decision.feedback.destructions.is_empty());
}

#[test]
fn all_children_can_opt_out_of_witnessed_collection() {
    let (_, mut config, _) = fixture();
    for platoon in &mut config.platoons {
        platoon.settings.destruction_evidence = DestructionEvidence::Off;
    }
    let host = MiniBarTeamStrategy::new(config).unwrap();
    assert_eq!(host.destruction_evidence(), DestructionEvidence::Off);
}

#[test]
fn final_observation_delivers_buffered_witness_without_emitting_or_closing_sibling() {
    let (mut world, config, target) = fixture();
    let mut host = controller(config);
    poll(&world, &mut host);
    assert!(world.destroy_entity(target));
    world.step();
    let witness = WitnessedDestruction {
        victim: UnitId(target.to_raw()),
        tick: Tick(world.tick),
        position: Point2::new(800., 100.),
        pre_step_position: None,
        role: UnitRole::Factory,
    };
    host.strategy_mut().supply_feedback(AdapterFeedback {
        destructions: vec![witness],
        ..Default::default()
    });
    let record = host.strategy_mut().finish(&world, 0).unwrap();
    assert!(record.issued.is_empty());
    assert_eq!(record.feedback.destructions, vec![witness]);
    let team = record.team.as_ref().unwrap();
    assert!(team.platoons.iter().all(|p| p.decision.issued.is_empty()));
    assert!(
        team.platoons[0]
            .decision
            .closures
            .iter()
            .any(|closure| closure.status == MissionStatus::Completed)
    );
    assert!(team.platoons[1].decision.closures.is_empty());
    assert_eq!(host.strategy().last.as_ref().unwrap(), &record);
}

#[test]
fn missing_stale_or_wrong_side_snapshot_emits_no_actions() {
    for invalid in 0..3 {
        let (world, config, _) = fixture();
        let mut host = controller(config);
        if invalid != 0 {
            let mut snapshot = actor_snapshot(&world, 0).unwrap();
            if invalid == 1 {
                snapshot.tick = Tick(1);
            } else {
                snapshot.side = 1;
            }
            host.strategy_mut().supply_snapshot(snapshot);
        }
        assert!(host.poll(&world.observation(0).unwrap()).is_empty());
        assert!(host.strategy().error.is_some());
        assert!(host.strategy().last.is_none());
    }
}
