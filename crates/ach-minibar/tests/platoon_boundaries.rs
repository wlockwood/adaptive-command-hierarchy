use ach_core::{
    ActorSnapshot, Blocker, CoreCommand, FormationExecutor, FormationMode, MissionId, MissionKey,
    MissionKind, OwnUnit, PlatoonPolicy, Point2, Region, SquadAssignment, SquadId, StationRecovery,
    Tick, UnitId, UnitRole,
};
use ach_minibar::{EpisodeConfig, run_episode};
use minibar::Vec2;
use minibar::placement::BuildFacing;
use minibar::strategy::{OrderMode, QueuedAction, StrategyAction};
use minibar::world::{World, WorldCatalog, WorldConfig};
use std::path::Path;
use std::sync::Arc;

#[test]
fn pincer_formation_does_not_emit_map_edge_destinations() {
    let scenario = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/platoon-curriculum/transfer/raid-northwest-insertion.json");
    let mut config: EpisodeConfig =
        serde_json::from_slice(&std::fs::read(&scenario).unwrap()).unwrap();
    for external in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        *external = scenario.parent().unwrap().join(&*external);
    }
    config.seed = 53;
    config.bots[0].platoon_policy = PlatoonPolicy::Pincer;

    for mode in [StationRecovery::Disabled, StationRecovery::Supported] {
        config.bots[0].station_recovery = mode;
        let run = run_episode(&config).unwrap();
        let invalid_positions: Vec<_> = run
            .decisions
            .iter()
            .filter(|decision| decision.side == 0)
            .flat_map(|decision| &decision.feedback.commands)
            .filter(|result| {
                !result.accepted && result.reason.as_deref() == Some("InvalidPosition")
            })
            .collect();

        assert_eq!(
            run.summary.rejected, 0,
            "native actions rejected: {invalid_positions:?}"
        );
        assert!(invalid_positions.is_empty());
        let destinations: Vec<_> = run
            .decisions
            .iter()
            .filter(|decision| decision.side == 0)
            .flat_map(|decision| &decision.issued)
            .filter_map(|proposal| match proposal.command {
                CoreCommand::CombatIntent {
                    destination: Some(destination),
                    ..
                } => Some(destination),
                _ => None,
            })
            .collect();
        assert!(!destinations.is_empty());
        assert!(
            destinations.iter().all(|point| point.z <= 480.0),
            "formation destinations must retain the mover margin: {destinations:?}"
        );
    }
}

fn route_to(goal: Vec2) -> (Vec<Vec2>, Vec2, bool) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let catalog_path = root.join("../../examples/platoon-curriculum/inputs/catalog.json");
    let definitions = minibar::catalog::load_catalog(&catalog_path)
        .unwrap()
        .units
        .into_values()
        .collect();
    let catalog = Arc::new(WorldCatalog::new(definitions).unwrap());
    let map = ach_minibar::fixtures::flat_map(1024.0, 512.0);
    let mut world = World::new(map, catalog.clone(), WorldConfig::default()).unwrap();
    world.enable_combat(53, "BOT", 16.0).unwrap();
    let raider = world
        .spawn_active(
            0,
            catalog.id("raider").unwrap(),
            Vec2::new(536.9, 462.9),
            BuildFacing::North,
        )
        .unwrap();
    world.enqueue_action(QueuedAction {
        side: 0,
        sequence: 1,
        apply_at_tick: 0,
        action: StrategyAction::Move {
            entities: vec![raider],
            destination: goal,
            mode: OrderMode::Replace,
        },
    });
    world.step();
    let accepted = world.action_decisions[0].result.is_ok();
    let route = world.planned_route(raider);
    for _ in 0..180 {
        world.step();
    }
    let position = world
        .observation(0)
        .unwrap()
        .entity(raider)
        .unwrap()
        .position;
    (route, position, accepted)
}

#[test]
fn edge_waypoint_stops_short_while_the_inset_waypoint_reaches_its_goal() {
    let edge_goal = Vec2::new(389.1115, 511.99997);
    let interior_goal = Vec2::new(389.1115, 480.0);
    let (edge_route, edge_end, edge_accepted) = route_to(edge_goal);
    let (interior_route, interior_end, interior_accepted) = route_to(interior_goal);

    assert!(
        edge_accepted,
        "the half-open native map check accepts z < depth"
    );
    assert!(interior_accepted);
    assert!(
        edge_end.distance(Vec2::new(536.9, 462.9)) > 100.0,
        "the native mover should leave its start: {edge_end:?}"
    );
    assert!(
        edge_route
            .last()
            .is_some_and(|point| point.distance(edge_goal) < 0.01),
        "World should retain the accepted edge waypoint: {edge_route:?}"
    );
    assert!(
        edge_end.distance(edge_goal) > 15.0,
        "edge mover unexpectedly reached its waypoint: {edge_end:?}"
    );
    assert!(
        interior_route
            .last()
            .is_some_and(|point| point.distance(interior_goal) < 0.01),
        "World should retain the interior waypoint: {interior_route:?}"
    );
    assert!(
        interior_end.distance(interior_goal) < 12.0,
        "interior goal should reach the movement tolerance: {interior_end:?}"
    );
}

#[test]
fn disjoint_map_inset_falls_back_inside_authority_with_no_route_blocker() {
    let map_size = Point2::new(1024.0, 512.0);
    let current = Point2::new(10.0, 10.0);
    let region = Region {
        center: current,
        radius: 10.0,
    };
    let unit = UnitId(1);
    let assignment = SquadAssignment {
        units: vec![unit],
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind: MissionKind::Hold,
        anchor: current,
        region,
        rally: current,
        target: None,
        deadline: Tick(100),
        expires: Tick(100),
        may_retreat: false,
        preset_revision: 1,
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), map_size);
    snapshot.units.push(OwnUnit {
        id: unit,
        definition: "fixture".into(),
        position: current,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 80.0,
        speed: 50.0,
    });
    let mut executor = FormationExecutor::default();
    executor.select(FormationMode::Hold, &assignment, &[unit], Tick(0));
    let output = executor.execute(&snapshot);

    assert_eq!(output.blocker, Some(Blocker::NoRoute));
    assert_eq!(output.intents.len(), 1);
    assert_eq!(output.intents[0].destination, current);
    assert!(region.contains(output.intents[0].destination));
}
