use ach_core::*;
use ach_minibar::{fixtures, observation, terrain_knowledge};
use std::sync::Arc;

#[test]
fn public_map_uses_actual_native_geometry_resources_and_own_movement_classes() {
    let mut world = fixtures::test_world();
    let mut map = (*world.map).clone();
    map.heights.offset = 30.0;
    map.heights.scale = 2.0;
    map.heights.samples[1] = 17;
    map.metal_nodes.push(minibar::map::ResourceNode {
        x: 112.0,
        y: 30.0,
        z: 224.0,
        yield_value: 2.5,
    });
    world.map = Arc::new(map);
    let definition = world.catalog.id("fixture-ranger").unwrap();
    let own = world
        .spawn_active(
            0,
            definition,
            minibar::Vec2::new(200.0, 200.0),
            minibar::placement::BuildFacing::East,
        )
        .unwrap();
    let knowledge = terrain_knowledge::from_compiled_map(&world.map).unwrap();
    assert_eq!(knowledge.heights.cols, world.map.heights.cols);
    assert_eq!(knowledge.heights.values[1], 64.0);
    assert_eq!(knowledge.metal_nodes[0].yield_value, 2.5);
    let native = world.observation(0).unwrap();
    let actor = observation::from_observation_with_terrain(&world, &native, Arc::clone(&knowledge))
        .unwrap();
    assert!(Arc::ptr_eq(
        actor.known_terrain.as_ref().unwrap(),
        &knowledge
    ));
    assert_eq!(actor.own_movement_classes[&UnitId(own.to_raw())], "BOT");
    actor.validate().unwrap();
}

#[test]
fn shared_public_map_does_not_depend_on_hidden_enemy_entities() {
    let mut world = fixtures::test_world();
    let before = terrain_knowledge::from_compiled_map(&world.map).unwrap();
    let definition = world.catalog.id("fixture-ranger").unwrap();
    let enemy = world
        .spawn_active(
            1,
            definition,
            minibar::Vec2::new(800.0, 400.0),
            minibar::placement::BuildFacing::West,
        )
        .unwrap();
    let knowledge = terrain_knowledge::from_compiled_map(&world.map).unwrap();
    assert_eq!(before, knowledge);
    let native = world.observation(0).unwrap();
    let actor = observation::from_observation_with_terrain(&world, &native, knowledge).unwrap();
    assert!(
        !actor
            .own_movement_classes
            .contains_key(&UnitId(enemy.to_raw()))
    );
    assert!(actor.units.is_empty());
    assert!(actor.contacts.is_empty());
}

#[test]
fn absent_terrain_is_unknown_and_roundtrips_without_changing_legacy_payload() {
    let actor = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 512.0));
    let value = serde_json::to_value(&actor).unwrap();
    assert!(value.get("known_terrain").is_none());
    assert!(value.get("own_movement_classes").is_none());
    let restored: ActorSnapshot = serde_json::from_value(value).unwrap();
    assert!(restored.known_terrain.is_none());
    restored.validate().unwrap();
}

#[test]
fn mismatched_map_context_is_rejected() {
    let world = fixtures::test_world();
    let mut terrain = (*terrain_knowledge::from_compiled_map(&world.map).unwrap()).clone();
    terrain.map_size.x += 64.0;
    let observation = world.observation(0).unwrap();
    assert!(
        observation::from_observation_with_terrain(&world, &observation, Arc::new(terrain))
            .is_err()
    );
}

#[test]
fn inconsistent_native_mask_headers_are_rejected_before_sampling_private_bits() {
    let world = fixtures::test_world();
    let mut map = (*world.map).clone();
    map.passability[0].cols = 10_000;
    assert!(terrain_knowledge::from_compiled_map(&map).is_err());
}
