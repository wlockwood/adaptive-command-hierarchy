use ach_minibar::{EconomyOutcome, fixtures};
use std::sync::Arc;

#[test]
fn starting_bank_is_not_reported_as_generated_income() {
    let world = fixtures::test_world();
    let result = EconomyOutcome::from(&world.teams[0]);
    assert!(result.metal_stored > 0.0);
    assert_eq!(result.metal_generated, 0.0);
    assert_eq!(result.energy_generated, 0.0);
}

#[test]
fn actual_extractor_generation_is_counted_even_when_storage_is_full() {
    // Synthetic mechanics fixture; not a claim about BAR balance values.
    let original = fixtures::test_world();
    let mut map = (*original.map).clone();
    map.metal_nodes.push(minibar::map::ResourceNode {
        x: 128.0,
        y: 0.0,
        z: 128.0,
        yield_value: 2.0,
    });
    let mut definition = fixtures::synthetic_unit("fixture-extractor", 0.0);
    definition.strategic.is_mobile = false;
    definition.strategic.extracts_metal = 1.0;
    definition.strategic.extract_range = 64.0;
    definition.movement.max_speed = 0.0;
    definition.weapons.clear();
    let catalog = Arc::new(minibar::WorldCatalog::new(vec![definition]).unwrap());
    let id = catalog.id("fixture-extractor").unwrap();
    let mut world =
        minibar::World::new(Arc::new(map), catalog, minibar::WorldConfig::default()).unwrap();
    world
        .spawn_active(
            0,
            id,
            minibar::Vec2::new(128.0, 128.0),
            minibar::placement::BuildFacing::East,
        )
        .unwrap();
    world.teams[0].base_storage.metal = 1.0;
    world.teams[0].economy.metal.capacity = 1.0;
    world.teams[0].economy.metal.stored = 1.0;
    for _ in 0..30 {
        world.step();
    }
    let result = EconomyOutcome::from(&world.teams[0]);
    assert!((result.metal_generated - 2.0).abs() < 0.000001);
    assert!((result.metal_stored - 1.0).abs() < 0.000001);
    assert!((result.metal_overflow - 2.0).abs() < 0.000001);
    assert_eq!(result.metal_spent, 0.0);
}
