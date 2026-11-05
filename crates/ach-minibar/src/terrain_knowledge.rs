//! Immutable public static-map supplement. Enemy entities and dynamic occupancy
//! are deliberately absent; this is not a referee observation.
use crate::{AdapterError, err};
use ach_core::{
    Point2, TerrainKnowledge,
    static_blockers::{MAX_PUBLIC_BLOCKERS, PublicBlocker, StaticBlockerInventory},
    terrain::{ElevationGrid, MovementLayer, PublicMetalNode},
};
use std::sync::Arc;

/// The map's initial feature footprints (`CompiledMap::static_blockers`) as one bounded inventory (ACH-1219).
/// More than `MAX_PUBLIC_BLOCKERS` is reported `Unknown`, never truncated; an empty map is KNOWN-EMPTY. Build once per
/// prepared scenario and share the `Arc`, like the terrain.
pub fn static_blocker_inventory(map: &minibar::CompiledMap) -> Arc<StaticBlockerInventory> {
    let size = Point2::new(map.width, map.depth);
    let count = map.static_blockers.len();
    if count > MAX_PUBLIC_BLOCKERS {
        return Arc::new(StaticBlockerInventory::unknown(
            size,
            format!("{count} static blockers exceed the carried bound {MAX_PUBLIC_BLOCKERS}"),
        ));
    }
    let inventory = StaticBlockerInventory::known(
        size,
        map.static_blockers
            .iter()
            .map(|b| PublicBlocker {
                min: Point2::new(b.min_x, b.min_z),
                max: Point2::new(b.max_x, b.max_z),
                blocks_movement: b.blocks_movement,
                crushable: b.crushable,
            })
            .collect(),
    );
    match inventory.validate() {
        Ok(()) => Arc::new(inventory),
        Err(_) => Arc::new(StaticBlockerInventory::unknown(
            size,
            "a static blocker footprint failed validation",
        )),
    }
}

/// Convert the actual compiled map once per prepared scenario, then share it
/// between both actors and all native polls. Never infer passability from height.
pub fn from_compiled_map(
    map: &minibar::CompiledMap,
) -> Result<Arc<TerrainKnowledge>, AdapterError> {
    use ach_core::terrain::{
        MAX_METAL_NODES, MAX_TERRAIN_CELLS, MAX_TERRAIN_LAYERS, MAX_TERRAIN_TOTAL_CELLS,
    };
    let cells = |cols: u32, rows: u32| {
        (cols as usize)
            .checked_mul(rows as usize)
            .filter(|count| *count > 0 && *count <= MAX_TERRAIN_CELLS)
            .ok_or_else(|| err("public terrain grid exceeds validated dimensions/cell limit"))
    };
    let mut total = cells(map.heights.cols, map.heights.rows)?;
    if total != map.heights.samples.len()
        || map.passability.len() > MAX_TERRAIN_LAYERS
        || map.metal_nodes.len() > MAX_METAL_NODES
    {
        return Err(err(
            "public terrain has inconsistent samples or excessive layers/nodes",
        ));
    }
    for layer in &map.passability {
        total = total
            .checked_add(cells(layer.cols, layer.rows)?)
            .filter(|count| *count <= MAX_TERRAIN_TOTAL_CELLS)
            .ok_or_else(|| err("public terrain exceeds total cell limit"))?;
    }
    // Native mask bits are intentionally private. Use the native checked cache
    // decoder once during preparation to validate them before is_passable can
    // index them. Never serialize/validate the map inside a 30 Hz actor poll.
    let verified = minibar::CompiledMap::from_cache_bytes(&map.to_cache_bytes()).map_err(err)?;
    let map = &verified;
    let heights = &map.heights;
    let mut layers = Vec::with_capacity(map.passability.len());
    for layer in &map.passability {
        let mut passable = Vec::with_capacity(layer.cols as usize * layer.rows as usize);
        for z in 0..layer.rows {
            for x in 0..layer.cols {
                passable.push(layer.is_passable(
                    (x as f32 + 0.5) * layer.cell_size_x,
                    (z as f32 + 0.5) * layer.cell_size_z,
                ));
            }
        }
        layers.push(MovementLayer {
            movement_class: layer.movement_class.clone(),
            cols: layer.cols,
            rows: layer.rows,
            cell_size_x: layer.cell_size_x,
            cell_size_z: layer.cell_size_z,
            passable,
        });
    }
    let knowledge = TerrainKnowledge {
        schema_version: 1,
        map_size: Point2::new(map.width, map.depth),
        heights: ElevationGrid {
            cols: heights.cols,
            rows: heights.rows,
            origin_x: heights.origin_x,
            origin_z: heights.origin_z,
            step_x: heights.step_x,
            step_z: heights.step_z,
            values: heights
                .samples
                .iter()
                .map(|value| heights.offset + *value as f32 * heights.scale)
                .collect(),
        },
        passability: layers,
        metal_nodes: map
            .metal_nodes
            .iter()
            .map(|node| PublicMetalNode {
                x: node.x,
                y: node.y,
                z: node.z,
                yield_value: node.yield_value,
            })
            .collect(),
    };
    knowledge.validate().map_err(err)?;
    Ok(Arc::new(knowledge))
}

#[cfg(test)]
mod blocker_inventory_tests {
    use super::*;
    use ach_core::static_blockers::{InventoryKind, MAX_PUBLIC_BLOCKERS};

    fn feature(
        id: u32,
        min: (f32, f32),
        max: (f32, f32),
        blocks_movement: bool,
        crushable: bool,
    ) -> minibar::StaticBlocker {
        minibar::StaticBlocker {
            feature_id: id,
            definition: "rock".into(),
            x: (min.0 + max.0) / 2.0,
            y: 0.0,
            z: (min.1 + max.1) / 2.0,
            min_x: min.0,
            min_z: min.1,
            max_x: max.0,
            max_z: max.1,
            blocks_movement,
            blocks_fire: false,
            fire_height: 0.0,
            crushable,
            reclaimable: false,
            reclaim_time: 0.0,
            metal: 0.0,
            energy: 0.0,
            geothermal: false,
        }
    }
    fn map_with(blockers: Vec<minibar::StaticBlocker>) -> minibar::CompiledMap {
        let mut map = (*crate::fixtures::test_world().map).clone();
        map.static_blockers = blockers;
        map
    }

    #[test]
    fn known_empty_bounded_and_overflow_inventories_stay_distinct() {
        let empty = static_blocker_inventory(&map_with(vec![]));
        assert_eq!(empty.kind(), InventoryKind::KnownEmpty);
        assert!(empty.validate().is_ok());

        let map = map_with(vec![
            feature(1, (10.0, 10.0), (30.0, 40.0), true, false),
            feature(2, (50.0, 50.0), (60.0, 60.0), false, true),
        ]);
        let inventory = static_blocker_inventory(&map);
        assert_eq!(inventory.kind(), InventoryKind::BoundedComplete);
        let carried = inventory.blockers();
        assert_eq!(carried.len(), 2);
        assert_eq!(carried[0].min, Point2::new(10.0, 10.0));
        assert_eq!(carried[0].max, Point2::new(30.0, 40.0));
        assert!(carried[0].blocks_movement && !carried[0].crushable);
        assert!(!carried[1].blocks_movement && carried[1].crushable);
        assert_eq!(inventory.map_size, Point2::new(map.width, map.depth));

        // One past the bound is reported UNKNOWN, never truncated to the first 4096.
        let many: Vec<_> = (0..=MAX_PUBLIC_BLOCKERS as u32)
            .map(|id| feature(id + 1, (1.0, 1.0), (2.0, 2.0), true, false))
            .collect();
        let overflow = static_blocker_inventory(&map_with(many));
        assert_eq!(overflow.kind(), InventoryKind::Unknown);
        match &overflow.inventory {
            ach_core::static_blockers::BlockerInventory::Unknown { reason } => {
                assert!(reason.contains("exceed"), "{reason}")
            }
            other => panic!("expected an unknown inventory, got {other:?}"),
        }
        assert!(overflow.blockers().is_empty());
        // Exactly the bound is complete.
        let at_bound: Vec<_> = (0..MAX_PUBLIC_BLOCKERS as u32)
            .map(|id| feature(id + 1, (1.0, 1.0), (2.0, 2.0), true, false))
            .collect();
        assert_eq!(
            static_blocker_inventory(&map_with(at_bound)).kind(),
            InventoryKind::BoundedComplete
        );
    }

    #[test]
    fn a_footprint_that_fails_validation_makes_the_whole_inventory_unknown() {
        let bad = map_with(vec![
            feature(1, (10.0, 10.0), (30.0, 40.0), true, false),
            feature(2, (50.0, 50.0), (50.0, 60.0), true, false), // zero width
        ]);
        assert_eq!(
            static_blocker_inventory(&bad).kind(),
            InventoryKind::Unknown
        );
    }

    #[test]
    fn the_public_map_snapshot_attaches_the_inventory_and_refuses_a_different_map() {
        let world = crate::fixtures::test_world();
        let terrain = from_compiled_map(&world.map).unwrap();
        let blockers = static_blocker_inventory(&world.map);
        let observation = world.observation(0).unwrap();
        let snapshot = crate::observation::from_observation_with_public_map(
            &world,
            &observation,
            Arc::clone(&terrain),
            Arc::clone(&blockers),
        )
        .unwrap();
        assert_eq!(snapshot.known_static_blockers.as_deref(), Some(&*blockers));
        assert!(snapshot.validate().is_ok());
        // The terrain-only path leaves the inventory UNKNOWN (absent), exactly as before.
        let legacy = crate::observation::from_observation_with_terrain(
            &world,
            &observation,
            terrain.clone(),
        )
        .unwrap();
        assert!(legacy.known_static_blockers.is_none());
        let other = Arc::new(ach_core::static_blockers::StaticBlockerInventory::known(
            Point2::new(1.0, 1.0),
            vec![],
        ));
        assert!(
            crate::observation::from_observation_with_public_map(
                &world,
                &observation,
                terrain,
                other
            )
            .is_err()
        );
    }
}
