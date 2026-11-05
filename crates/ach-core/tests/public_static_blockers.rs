//! ACH-1219: public static-map blockers in the physical path facts. Pure geometry plus synthetic snapshots; no World.
use ach_core::static_blockers::*;
use ach_core::static_footprint::*;
use ach_core::terrain::*;
use ach_core::terrain_choice_facts::measure_path_shapes;
use ach_core::*;
use std::sync::Arc;

const MAP: Point2 = Point2 { x: 1000.0, z: 1000.0 };

fn p(x: f32, z: f32) -> Point2 {
    Point2 { x, z }
}
fn blocker(min: (f32, f32), max: (f32, f32)) -> PublicBlocker {
    PublicBlocker {
        min: p(min.0, min.1),
        max: p(max.0, max.1),
        blocks_movement: true,
        crushable: false,
    }
}
fn known(blockers: Vec<PublicBlocker>) -> StaticBlockerInventory {
    StaticBlockerInventory::known(MAP, blockers)
}
fn facts(
    path: &[Point2],
    radius: f32,
    inventory: Option<&StaticBlockerInventory>,
    class_known: bool,
) -> PhysicalShapeFacts {
    evaluate_path_with_blockers(
        path,
        radius,
        &[],
        &[],
        None,
        0,
        0,
        inventory.map(|inventory| PublicBlockerInput {
            inventory,
            class_known,
        }),
    )
}
fn public(f: &PhysicalShapeFacts) -> &PublicBlockerFacts {
    f.public_blockers.as_ref().expect("public blocker facts")
}

#[test]
fn invalid_or_overflowing_inventory_cannot_produce_positive_direct_geometry_facts() {
    let mut invalid_schema = known(vec![]);
    invalid_schema.schema_version = 999;
    let invalid_bounds = known(vec![blocker((500., 500.), (400., 400.))]);
    let overflow = known(vec![blocker((10., 10.), (20., 20.)); MAX_PUBLIC_BLOCKERS + 1]);
    for inventory in [invalid_schema, invalid_bounds, overflow] {
        assert!(inventory.validate().is_err());
        let measured = facts(&[p(800., 800.), p(900., 900.)], 1., Some(&inventory), true);
        assert_eq!(public(&measured).kind, InventoryKind::Unknown);
        assert_eq!(public(&measured).blocked, None);
        assert_eq!(public(&measured).inventory_hash, None);
        assert_eq!(measured.admission_clear(), None);
    }
}

#[test]
fn a_path_over_passable_cell_centres_is_blocked_by_a_public_feature_it_runs_through() {
    // Terrain is passable everywhere (the mask omits features); a 20x20 feature sits on the straight line.
    let inventory = known(vec![blocker((490.0, 490.0), (510.0, 510.0))]);
    let path = [p(100.0, 500.0), p(900.0, 500.0)];
    let with = facts(&path, 12.0, Some(&inventory), true);
    assert_eq!(with.clear, Some(false));
    assert_eq!(public(&with).blocked, Some(true));
    assert_eq!(with.admission_clear(), Some(false));
    assert!(public(&with).min_margin.unwrap() < 0.0);
    // The legacy answer for the same bodies had no way to know.
    let legacy = facts(&path, 12.0, None, true);
    assert_eq!(legacy.clear, Some(true));
    assert!(legacy.public_blockers.is_none());
}

#[test]
fn diagonal_chord_and_corner_geometry_uses_the_exact_segment_rectangle_distance_and_closed_tangency() {
    let inventory = known(vec![blocker((100.0, 100.0), (200.0, 200.0))]);
    // Diagonal chord through the rectangle.
    let diagonal = facts(&[p(50.0, 50.0), p(250.0, 250.0)], 1.0, Some(&inventory), true);
    assert_eq!(public(&diagonal).blocked, Some(true));
    // A segment that clips only the corner region within the mover radius: closest point is the corner (100,100).
    // Segment x + z = 190 passes at distance |100+100-190|/sqrt(2) = 7.07 from the corner.
    let near = [p(0.0, 190.0), p(190.0, 0.0)];
    assert_eq!(public(&facts(&near, 7.0, Some(&inventory), true)).blocked, Some(false));
    assert_eq!(public(&facts(&near, 7.2, Some(&inventory), true)).blocked, Some(true));
    // Closed tangency: a 3-4-5 corner offset at exactly the mover radius blocks.
    let tangent = [p(97.0, 0.0), p(97.0, 96.0)]; // distance from corner (100,100) end is hypot(3,4)=5
    assert_eq!(public(&facts(&tangent, 5.0, Some(&inventory), true)).blocked, Some(true));
    assert_eq!(public(&facts(&tangent, 4.99, Some(&inventory), true)).blocked, Some(false));
    // A face tangent: a horizontal segment 10 above the top face with radius exactly 10 blocks.
    let face = [p(0.0, 90.0), p(300.0, 90.0)];
    assert_eq!(public(&facts(&face, 10.0, Some(&inventory), true)).blocked, Some(true));
    assert_eq!(public(&facts(&face, 9.99, Some(&inventory), true)).blocked, Some(false));
}

#[test]
fn the_full_mover_radius_decides_a_gap_not_the_centre_line() {
    // Two features leave a 20-wide gap at x in (200,220). The centre line passes through the middle.
    let inventory = known(vec![
        blocker((100.0, 0.0), (200.0, 400.0)),
        blocker((220.0, 0.0), (320.0, 400.0)),
    ]);
    let path = [p(210.0, 500.0), p(210.0, 100.0)];
    assert_eq!(public(&facts(&path, 9.0, Some(&inventory), true)).blocked, Some(false));
    assert_eq!(public(&facts(&path, 10.0, Some(&inventory), true)).blocked, Some(true));
    assert_eq!(public(&facts(&path, 12.0, Some(&inventory), true)).blocked, Some(true));
}

#[test]
fn a_blocker_on_any_later_segment_of_the_complete_polyline_blocks() {
    let inventory = known(vec![blocker((600.0, 600.0), (640.0, 640.0))]);
    // The first two segments are far away; only the final one crosses the feature.
    let path = [p(50.0, 50.0), p(50.0, 400.0), p(400.0, 400.0), p(620.0, 620.0)];
    let result = facts(&path, 5.0, Some(&inventory), true);
    assert_eq!(public(&result).blocked, Some(true));
    // The same polyline minus the last segment is clear.
    assert_eq!(public(&facts(&path[..3], 5.0, Some(&inventory), true)).blocked, Some(false));
    // Endpoint inside a feature blocks.
    let inside = [p(50.0, 50.0), p(620.0, 620.0)];
    assert_eq!(public(&facts(&inside, 1.0, Some(&inventory), true)).blocked, Some(true));
}

#[test]
fn unknown_known_empty_and_bounded_inventories_are_distinct_and_only_a_known_one_can_be_clear() {
    let path = [p(100.0, 100.0), p(900.0, 900.0)];
    let empty = known(vec![]);
    assert_eq!(empty.kind(), InventoryKind::KnownEmpty);
    let empty_facts = facts(&path, 10.0, Some(&empty), true);
    assert_eq!(public(&empty_facts).blocked, Some(false));
    assert_eq!(public(&empty_facts).kind, InventoryKind::KnownEmpty);
    assert_eq!(empty_facts.admission_clear(), Some(true));

    let far = known(vec![blocker((10.0, 900.0), (30.0, 950.0))]);
    assert_eq!(far.kind(), InventoryKind::BoundedComplete);
    let far_facts = facts(&path, 10.0, Some(&far), true);
    assert_eq!(public(&far_facts).blocked, Some(false));
    assert_eq!(public(&far_facts).movement_blockers_checked, 1);
    assert_eq!(public(&far_facts).inventory_hash, Some(far.content_hash()));

    // Overflow or an unsupported map: UNKNOWN. The known-body `clear` stays the legacy value, but nothing positive
    // is admitted and no hash is claimed.
    let unknown = StaticBlockerInventory::unknown(MAP, "5000 blockers exceed the carried bound 4096");
    assert_eq!(unknown.kind(), InventoryKind::Unknown);
    let unknown_facts = facts(&path, 10.0, Some(&unknown), true);
    assert_eq!(public(&unknown_facts).blocked, None);
    assert_eq!(public(&unknown_facts).inventory_hash, None);
    assert!(public(&unknown_facts).reason.as_deref().unwrap().contains("unknown"));
    assert_eq!(unknown_facts.admission_clear(), None);
}

#[test]
fn an_unknown_movement_class_or_an_invalid_polyline_can_never_be_positive_or_blocked_by_inference() {
    let inventory = known(vec![blocker((490.0, 490.0), (510.0, 510.0))]);
    let path = [p(100.0, 500.0), p(900.0, 500.0)];
    let unknown_class = facts(&path, 5.0, Some(&inventory), false);
    // The class might be air: a ground blocker is not applied, and nothing is called clear.
    assert_eq!(public(&unknown_class).blocked, None);
    assert_eq!(unknown_class.admission_clear(), None);
    for bad in [vec![p(1.0, 1.0)], vec![p(1.0, 1.0), p(f32::NAN, 2.0)]] {
        let result = facts(&bad, 5.0, Some(&inventory), true);
        assert_eq!(result.clear, None);
        assert_eq!(public(&result).blocked, None);
        assert_eq!(result.admission_clear(), None);
    }
    assert_eq!(facts(&path, 0.0, Some(&inventory), true).admission_clear(), None);
}

#[test]
fn fire_only_features_never_block_and_crushable_movement_features_are_treated_as_blocking() {
    let mut fire_only = blocker((490.0, 490.0), (510.0, 510.0));
    fire_only.blocks_movement = false;
    let mut crushable = blocker((690.0, 490.0), (710.0, 510.0));
    crushable.crushable = true;
    let path = [p(100.0, 500.0), p(600.0, 500.0)];
    let only_fire = facts(&path, 5.0, Some(&known(vec![fire_only])), true);
    assert_eq!(public(&only_fire).blocked, Some(false));
    assert_eq!(public(&only_fire).nonblocking_ignored, 1);
    assert_eq!(public(&only_fire).movement_blockers_checked, 0);
    let through = [p(100.0, 500.0), p(900.0, 500.0)];
    let result = facts(&through, 5.0, Some(&known(vec![fire_only, crushable])), true);
    assert_eq!(public(&result).blocked, Some(true));
    assert_eq!(public(&result).crushable_treated_blocking, 1);
}

#[test]
fn a_footprint_larger_than_its_radius_and_a_public_blocker_are_both_enforced_together() {
    // armlab (6x6 cells, radius 42): half extents 48. A static body rectangle blocks a path the circle model
    // calls clear, AND a public feature blocks a different part of the same path.
    let lab = body_rect(
        p(300.0, 500.0),
        StaticFootprint::from_catalog_cells(6, 6).unwrap(),
        Orientation::UnionOfCardinals,
        0.0,
    )
    .unwrap();
    let circle = CircleBody {
        center: p(300.0, 500.0),
        radius: 42.0,
    };
    let inventory = known(vec![blocker((700.0, 490.0), (720.0, 510.0))]);
    let corner_path = [p(244.0, 440.0), p(244.0, 560.0)]; // 56 from centre: clear of the 42+8 circle, 8 from the 48 box face (tangent)
    let result = evaluate_path_with_blockers(
        &corner_path,
        8.0,
        &[lab],
        &[],
        Some(&[circle]),
        0,
        1,
        Some(PublicBlockerInput {
            inventory: &inventory,
            class_known: true,
        }),
    );
    assert_eq!(result.clear, Some(false));
    assert!(result.circle_model_understates);
    assert_eq!(public(&result).blocked, Some(false), "this path misses the public feature");
    let far_path = [p(600.0, 500.0), p(800.0, 500.0)];
    let hits_feature = evaluate_path_with_blockers(
        &far_path,
        8.0,
        &[lab],
        &[],
        Some(&[circle]),
        0,
        1,
        Some(PublicBlockerInput {
            inventory: &inventory,
            class_known: true,
        }),
    );
    assert_eq!(hits_feature.clear, Some(false));
    assert_eq!(public(&hits_feature).blocked, Some(true));
}

#[test]
fn without_an_inventory_the_result_is_byte_identical_to_the_legacy_evaluator() {
    let rect = body_rect(
        p(300.0, 300.0),
        StaticFootprint::from_catalog_cells(4, 2).unwrap(),
        Orientation::UnionOfCardinals,
        0.0,
    )
    .unwrap();
    let path = [p(0.0, 0.0), p(500.0, 500.0)];
    let legacy = evaluate_path(&path, 10.0, &[rect], &[], None, 0, 1);
    let new = evaluate_path_with_blockers(&path, 10.0, &[rect], &[], None, 0, 1, None);
    assert_eq!(legacy, new);
    assert!(legacy
        .unavailable
        .iter()
        .any(|u| u.contains("public map blockers")));
    let json = serde_json::to_value(&legacy).unwrap();
    assert!(json.get("public_blockers").is_none(), "omitted when absent");
    let old: PhysicalShapeFacts = serde_json::from_value(json).unwrap();
    assert_eq!(old, legacy);
}

#[test]
fn admission_clear_truth_table() {
    let base = |clear, blocked: Option<bool>| {
        let mut f = evaluate_path(&[p(0.0, 0.0), p(1.0, 1.0)], 1.0, &[], &[], None, 0, 0);
        f.clear = clear;
        f.public_blockers = blocked.map(|blocked| PublicBlockerFacts {
            kind: InventoryKind::BoundedComplete,
            inventory_count: 0,
            inventory_hash: None,
            class_known: true,
            movement_blockers_checked: 0,
            crushable_treated_blocking: 0,
            nonblocking_ignored: 0,
            blocked: Some(blocked),
            min_margin: None,
            scope: PUBLIC_BLOCKER_SCOPE.into(),
            reason: None,
        });
        f
    };
    assert_eq!(base(Some(true), None).admission_clear(), Some(true), "legacy");
    assert_eq!(base(None, None).admission_clear(), None);
    assert_eq!(base(Some(false), None).admission_clear(), Some(false));
    assert_eq!(base(Some(true), Some(false)).admission_clear(), Some(true));
    assert_eq!(base(Some(true), Some(true)).admission_clear(), Some(false));
    assert_eq!(base(None, Some(true)).admission_clear(), Some(false));
    assert_eq!(base(None, Some(false)).admission_clear(), None);
    let mut unknown = base(Some(true), Some(false));
    unknown.public_blockers.as_mut().unwrap().blocked = None;
    assert_eq!(unknown.admission_clear(), None, "an unknown inventory is never positive");
}

#[test]
fn the_inventory_is_bounded_validated_and_hashed_independent_of_order() {
    let a = blocker((1.0, 1.0), (2.0, 2.0));
    let b = blocker((10.0, 10.0), (20.0, 20.0));
    assert_eq!(known(vec![a, b]).content_hash(), known(vec![b, a]).content_hash());
    assert_ne!(known(vec![a]).content_hash(), known(vec![a, b]).content_hash());
    assert!(known(vec![a, b]).validate().is_ok());
    let too_many = known(vec![a; MAX_PUBLIC_BLOCKERS + 1]);
    assert!(too_many.validate().is_err());
    assert!(known(vec![a; MAX_PUBLIC_BLOCKERS]).validate().is_ok());
    for bad in [
        blocker((5.0, 5.0), (5.0, 9.0)),       // zero width
        blocker((-1.0, 0.0), (4.0, 4.0)),      // outside the map
        blocker((0.0, 0.0), (1001.0, 4.0)),    // beyond the far edge
        blocker((f32::NAN, 0.0), (4.0, 4.0)),  // not finite
    ] {
        assert!(known(vec![bad]).validate().is_err());
    }
    assert!(StaticBlockerInventory::unknown(MAP, "").validate().is_err());
    // The wire is tagged: unknown and known-empty never collapse into each other.
    let json = serde_json::to_value(known(vec![])).unwrap();
    assert_eq!(json["inventory"]["state"], "known");
    let json = serde_json::to_value(StaticBlockerInventory::unknown(MAP, "why")).unwrap();
    assert_eq!(json["inventory"]["state"], "unknown");
}

fn snapshot_with(inventory: Option<StaticBlockerInventory>, class: Option<&str>) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(10), MAP);
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "walker".into(),
        position: p(100.0, 500.0),
        health: 10.0,
        max_health: 10.0,
        active: true,
        role: UnitRole::Combat,
        range: 10.0,
        speed: 10.0,
    });
    s.profiles.insert(
        "walker".into(),
        UnitProfile {
            name: "walker".into(),
            health: 10.0,
            cost: ResourceAmount::new(1.0, 1.0),
            build_time: 1.0,
            build_power: 0.0,
            speed: 10.0,
            range: 10.0,
            damage: 1.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 8.0,
                nominal_dps: 1.0,
                ..Default::default()
            },
        },
    );
    if let Some(class) = class {
        s.own_movement_classes.insert(UnitId(1), class.into());
    }
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: MAP,
        heights: ElevationGrid {
            cols: 11,
            rows: 11,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 100.0,
            step_z: 100.0,
            values: vec![0.0; 121],
        },
        passability: vec![MovementLayer {
            movement_class: "bot".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 100.0,
            cell_size_z: 100.0,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }));
    s.known_static_blockers = inventory.map(Arc::new);
    s
}

#[test]
fn measure_path_shapes_threads_the_snapshot_inventory_and_the_actual_movement_class() {
    let path = [p(100.0, 500.0), p(900.0, 500.0)];
    let feature = known(vec![blocker((490.0, 490.0), (510.0, 510.0))]);
    // Legacy snapshot: no inventory field at all.
    let legacy = measure_path_shapes(&snapshot_with(None, Some("bot")), UnitId(1), 8.0, &path);
    assert!(legacy.public_blockers.is_none());
    assert_eq!(legacy.admission_clear(), Some(true));
    // Inventory present, known ground class: the feature blocks.
    let blocked = measure_path_shapes(&snapshot_with(Some(feature.clone()), Some("bot")), UnitId(1), 8.0, &path);
    assert_eq!(public(&blocked).blocked, Some(true));
    assert_eq!(blocked.admission_clear(), Some(false));
    // A class that names no terrain layer is unknown: nothing positive, nothing blocked by inference.
    let other = measure_path_shapes(&snapshot_with(Some(feature.clone()), Some("hover")), UnitId(1), 8.0, &path);
    assert_eq!(public(&other).blocked, None);
    assert_eq!(other.admission_clear(), None);
    let absent = measure_path_shapes(&snapshot_with(Some(feature), None), UnitId(1), 8.0, &path);
    assert_eq!(public(&absent).blocked, None);
    // Known-empty with a known class: positive.
    let empty = measure_path_shapes(&snapshot_with(Some(known(vec![])), Some("bot")), UnitId(1), 8.0, &path);
    assert_eq!(empty.admission_clear(), Some(true));
}

#[test]
fn the_snapshot_wire_and_validation_treat_an_absent_inventory_as_unknown_and_refuse_a_wrong_map() {
    let plain = snapshot_with(None, Some("bot"));
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("known_static_blockers").is_none(), "omitted when absent");
    assert!(plain.validate().is_ok());
    let with = snapshot_with(Some(known(vec![blocker((1.0, 1.0), (2.0, 2.0))])), Some("bot"));
    let round: ActorSnapshot = serde_json::from_value(serde_json::to_value(&with).unwrap()).unwrap();
    assert_eq!(round.known_static_blockers, with.known_static_blockers);
    assert!(with.validate().is_ok());
    let mut wrong_map = with.clone();
    wrong_map.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(
        p(500.0, 500.0),
        vec![],
    )));
    assert!(wrong_map.validate().is_err());
    let mut invalid = with.clone();
    invalid.known_static_blockers = Some(Arc::new(known(vec![blocker((5.0, 5.0), (5.0, 9.0))])));
    assert!(invalid.validate().is_err());
}

// ----- the station admission consumer -----

fn station_scene(inventory: Option<StaticBlockerInventory>) -> (ActorSnapshot, MissionOrder) {
    let mut s = ActorSnapshot::empty(0, Tick(10), p(1024., 768.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: p(100., 500.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 50.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::default(),
            build_time: 0.,
            build_power: 0.,
            speed: 50.,
            range: 100.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 4.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 8,
            rows: 6,
            cell_size_x: 128.,
            cell_size_z: 128.,
            passable: vec![true; 48],
        }],
        metal_nodes: vec![],
    }));
    s.known_static_blockers = inventory.map(|i| {
        Arc::new(StaticBlockerInventory {
            map_size: s.map_size,
            ..i
        })
    });
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: p(512., 384.),
            radius: 1000.,
        },
    );
    (s, order)
}

fn station_mask(inventory: Option<StaticBlockerInventory>) -> bool {
    use ach_core::terrain_station_capture::*;
    let (s, order) = station_scene(inventory);
    let path = [p(100., 500.), p(900., 500.)];
    let proof = ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 4., &path, 2000);
    let row = capture(
        &s,
        &order,
        &s.units[0],
        ControllerId(1),
        1,
        TerrainStationChoice::Station,
        path[0],
        Some(path[1]),
        [Some(800.), Some(800.)],
        [Some(proof.clone()), Some(proof)],
        false,
    )
    .unwrap();
    row.mask[ach_core::terrain_choice::STATION]
}

#[test]
fn station_admission_requires_a_complete_inventory_whenever_one_was_supplied() {
    let map = p(1024., 768.);
    // Legacy snapshot (no inventory): the old known-body meaning, unchanged.
    assert!(station_mask(None));
    // Known-empty and a far feature: admitted.
    assert!(station_mask(Some(StaticBlockerInventory::known(map, vec![]))));
    assert!(station_mask(Some(StaticBlockerInventory::known(
        map,
        vec![blocker((600., 100.), (640., 140.))]
    ))));
    // A feature on the straight path: not admitted.
    assert!(!station_mask(Some(StaticBlockerInventory::known(
        map,
        vec![blocker((480., 490.), (520., 510.))]
    ))));
    // An UNKNOWN inventory (overflow) leaves the known-body `clear` at its legacy value but must never admit.
    assert!(!station_mask(Some(StaticBlockerInventory::unknown(
        map,
        "5000 blockers exceed the carried bound 4096"
    ))));
}
