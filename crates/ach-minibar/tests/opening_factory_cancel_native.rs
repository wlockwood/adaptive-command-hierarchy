//! One registered native episode. Root runs RED/application/GREEN; preparing
//! this test does not execute it or spend a qualification call.
use ach_minibar::fixtures;
use minibar::construction::FactoryState;
use minibar::strategy::{CancelTarget, FactoryQueueItem, FactoryQueueOperation, QueuedAction};
use minibar::{
    BuildFacing, EntityId, StrategyAction, Vec2, World, WorldCatalog, WorldConfig, WorldEvent,
};
use std::sync::Arc;

fn step(world: &mut World, count: &mut u64) {
    assert!(
        *count < 400,
        "registered factory recovery horizon exhausted: tick={}, factories={:?}, projects={:?}",
        world.tick,
        world
            .entities
            .iter()
            .filter(|(_, u)| world
                .catalog
                .get(u.definition)
                .is_some_and(|d| d.strategic.is_factory))
            .map(|(id, _)| (id.to_raw(), world.factory_state(id)))
            .collect::<Vec<_>>(),
        world
            .construction
            .projects()
            .map(|p| (p.id, p.state, p.progress))
            .collect::<Vec<_>>()
    );
    world.step();
    *count += 1;
}
fn queue(world: &mut World, factory: EntityId, sequence: u64) {
    assert!(matches!(
        world.factory_state(factory),
        Some(FactoryState::Idle)
    ));
    world.enqueue_action(QueuedAction {
        side: 0,
        sequence,
        apply_at_tick: world.tick,
        action: StrategyAction::FactoryQueue {
            factory,
            operation: FactoryQueueOperation::Append {
                item: FactoryQueueItem {
                    definition: "fixture-ranger".into(),
                    count: 1,
                },
            },
        },
    });
}
fn partial(world: &mut World, factory: EntityId, count: &mut u64) -> (u64, EntityId, f64, f64) {
    loop {
        step(world, count);
        if let Some(FactoryState::Constructing { project_id, .. }) = world.factory_state(factory) {
            let project = world
                .construction
                .get(*project_id)
                .expect("live factory project");
            if project.progress >= 0.2 && project.progress < 0.8 {
                return (
                    *project_id,
                    world.project_entity(*project_id).unwrap(),
                    project.spec.cost.metal * project.progress,
                    project.spec.cost.energy * project.progress,
                );
            }
        }
    }
}
fn released(world: &mut World, factory: EntityId, count: &mut u64) -> (u64, EntityId) {
    let mut project = None;
    loop {
        step(world, count);
        for event in &world.events {
            if let WorldEvent::ProjectPlaced { project_id, .. } = event {
                project = Some(*project_id);
            }
            if let WorldEvent::FactoryReleased {
                factory: who,
                entity,
            } = event
            {
                if *who == factory {
                    assert!(
                        world
                            .entities
                            .get(*entity)
                            .is_some_and(|u| u.owner == 0 && u.is_active())
                    );
                    return (
                        project.expect("new queue produced its own placed project"),
                        *entity,
                    );
                }
            }
        }
    }
}

#[test]
#[ignore = "consumes a fixed repository qualification ledger; run only under a registered contract (ACH-1186)"]
fn canceled_and_destroyed_factory_projects_release_only_their_current_binding() {
    ach_minibar::opening::register_native_call("A", "factory-cancel-and-frame-loss-recovery", 400,
        "partial production cancel and product-frame loss retain sunk spend, reset exact producer binding, and each allow a fresh queue item to complete; remove the first completed synthetic product to clear the exit between probes").unwrap();
    let factory_def = fixtures::synthetic_factory();
    let product_def = fixtures::synthetic_unit("fixture-ranger", 100.0);
    let cost = (
        product_def.metal_cost as f64,
        product_def.energy_cost as f64,
    );
    let catalog = Arc::new(WorldCatalog::new(vec![factory_def, product_def]).unwrap());
    let mut world = World::new(
        fixtures::flat_map(1024.0, 512.0),
        catalog,
        WorldConfig::default(),
    )
    .unwrap();
    let factory = world
        .spawn_active(
            0,
            world.catalog.id("fixture-factory").unwrap(),
            Vec2::new(256.0, 256.0),
            BuildFacing::East,
        )
        .unwrap();
    let mut count = 0;
    queue(&mut world, factory, 1);
    let (canceled, old_frame, first_metal, first_energy) = partial(&mut world, factory, &mut count);
    let metal_bank = world.teams[0].economy.metal.stored;
    let energy_bank = world.teams[0].economy.energy.stored;
    world.enqueue_action(QueuedAction {
        side: 0,
        sequence: 2,
        apply_at_tick: world.tick,
        action: StrategyAction::Cancel {
            target: CancelTarget::ProjectId {
                project_id: canceled,
            },
        },
    });
    step(&mut world, &mut count);
    assert!(world.action_decisions.iter().all(|d| d.result.is_ok()));
    assert!(
        matches!(world.factory_state(factory), Some(FactoryState::Idle)),
        "cancel left factory pointing at removed project"
    );
    assert!(world.construction.get(canceled).is_none() && world.entities.get(old_frame).is_none());
    assert!(world.events.iter().any(|e|matches!(e,WorldEvent::ProjectCanceled {project_id,side:0,spent_metal,spent_energy}
        if *project_id==canceled && (*spent_metal-first_metal).abs()<1e-6 && (*spent_energy-first_energy).abs()<1e-6)));
    assert!(
        (world.teams[0].economy.metal.stored - metal_bank).abs() < 1e-6,
        "cancellation refunded metal"
    );
    assert!(
        (world.teams[0].economy.energy.stored - energy_bank).abs() < 1e-6,
        "cancellation refunded energy"
    );
    queue(&mut world, factory, 3);
    let (next, next_frame) = released(&mut world, factory, &mut count);
    assert_ne!(next, canceled);
    assert_ne!(next_frame, old_frame);
    // This is a factory-binding regression, not an exit-traffic controller.
    // The completed synthetic unit otherwise stays at the release goal and
    // correctly blocks the later recovery product. It has no corpse, so this
    // controlled removal adds no new exit obstruction and refunds nothing.
    let after_release_metal = world.teams[0].economy.metal.stored;
    let after_release_energy = world.teams[0].economy.energy.stored;
    assert!(world.destroy_entity(next_frame));
    assert_eq!(world.teams[0].economy.metal.stored, after_release_metal);
    assert_eq!(world.teams[0].economy.energy.stored, after_release_energy);

    queue(&mut world, factory, 4);
    let (lost, lost_frame, lost_metal, lost_energy) = partial(&mut world, factory, &mut count);
    assert!(world.destroy_entity(lost_frame));
    assert!(
        matches!(world.factory_state(factory), Some(FactoryState::Idle)),
        "frame loss stranded surviving factory"
    );
    assert!(world.events.iter().any(|e|matches!(e,WorldEvent::ProjectLost {project_id,side:0,spent_metal,spent_energy,entity}
        if *project_id==lost && *entity==lost_frame && (*spent_metal-lost_metal).abs()<1e-6 && (*spent_energy-lost_energy).abs()<1e-6)));
    queue(&mut world, factory, 5);
    let (last, last_frame) = released(&mut world, factory, &mut count);
    assert_ne!(last, lost);
    assert_ne!(last_frame, lost_frame);
    assert!(
        (world.teams[0].economy.metal.stats.spent - (first_metal + lost_metal + 2.0 * cost.0))
            .abs()
            < 1e-5
    );
    assert!(
        (world.teams[0].economy.energy.stats.spent - (first_energy + lost_energy + 2.0 * cost.1))
            .abs()
            < 1e-5
    );
    assert!(
        (world.teams[0].economy.metal.stored + world.teams[0].economy.metal.stats.spent - 1000.0)
            .abs()
            < 1e-5
    );
    assert!(
        (world.teams[0].economy.energy.stored + world.teams[0].economy.energy.stats.spent - 1000.0)
            .abs()
            < 1e-5
    );
    assert_eq!(world.teams[0].metrics.projects_cancelled, 1);
}
