use ach_core::{terrain::*, *};

fn map(cols: u32, rows: u32) -> TerrainKnowledge {
    TerrainKnowledge {
        schema_version: 1,
        map_size: Point2::new(cols as f32 * 10.0, rows as f32 * 10.0),
        heights: ElevationGrid {
            cols: cols + 1,
            rows: rows + 1,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 10.0,
            step_z: 10.0,
            values: vec![0.0; ((cols + 1) * (rows + 1)) as usize],
        },
        passability: vec![MovementLayer {
            movement_class: "bot2".into(),
            cols,
            rows,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            passable: vec![true; (cols * rows) as usize],
        }],
        metal_nodes: vec![PublicMetalNode {
            x: 15.0,
            y: 0.0,
            z: 15.0,
            yield_value: 2.0,
        }],
    }
}

#[test]
fn actual_sample_coordinates_row_major_bilinear_and_mirror_are_preserved() {
    let mut terrain = map(8, 8);
    for row in 0..=8 {
        for col in 0..=8 {
            terrain.heights.values[row * 9 + col] = col as f32 * 10.0 + row as f32 * 20.0;
        }
    }
    let service = terrain.service().unwrap();
    assert_eq!(service.elevation(Point2::new(15.0, 25.0)), Some(65.0));
    assert_eq!(service.elevation(Point2::new(80.0, 80.0)), Some(240.0));
    assert_eq!(service.elevation(Point2::new(-1.0, 25.0)), None);
    assert_eq!(
        serde_json::from_str::<TerrainKnowledge>(&serde_json::to_string(&terrain).unwrap())
            .unwrap(),
        terrain
    );
}

#[test]
fn class_masks_are_authoritative_and_unknown_is_not_open_or_height_inference() {
    let mut terrain = map(8, 8);
    terrain.passability[0].passable[3 * 8 + 3] = false;
    let mut hover = terrain.passability[0].clone();
    hover.movement_class = "hover".into();
    hover.passable.fill(true);
    terrain.passability.push(hover);
    terrain.heights.values.fill(10000.0);
    let service = terrain.service().unwrap();
    assert_eq!(
        service
            .passable("bot2", Point2::new(35.0, 35.0), 0.0)
            .unwrap(),
        Some(false)
    );
    assert_eq!(
        service
            .passable("hover", Point2::new(35.0, 35.0), 0.0)
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        service
            .passable("invented", Point2::new(35.0, 35.0), 0.0)
            .unwrap(),
        None
    );
    assert_eq!(
        service
            .passable("bot2", Point2::new(80.0, 35.0), 0.0)
            .unwrap(),
        Some(false)
    );
    assert_eq!(
        service.passable("bot2", Point2::new(15.0, 15.0), f32::NAN),
        Err(TerrainError::InvalidQuery)
    );
}

#[test]
fn body_buffer_changes_narrow_route_to_open_bypass_without_always_avoiding_chokes() {
    let mut terrain = map(8, 8);
    for row in [0, 1, 2, 4] {
        terrain.passability[0].passable[row * 8 + 3] = false;
    }
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(65.0, 35.0);
    let small = service.route("bot2", start, goal, 4.0, &[]).unwrap();
    let large = service.route("bot2", start, goal, 6.0, &[]).unwrap();
    assert!(large.length > small.length);
    assert!(large.detour_ratio > 1.0);
    assert!(large.waypoints.iter().any(|p| p.z >= 65.0));
    assert_eq!(small, service.route("bot2", start, goal, 4.0, &[]).unwrap());
    let choke = service
        .choke_diagnostics("bot2", Point2::new(35.0, 35.0), 4.0)
        .unwrap();
    assert_eq!(choke.axial_passable_width_z, 10.0);
    assert!(choke.body_clear);
    assert_eq!(choke.exits.len(), 2);
}

#[test]
fn mirrored_body_tangency_to_blocked_cells_has_identical_clearance() {
    for blocked_col in [1, 3] {
        let mut terrain = map(5, 5);
        terrain.passability[0].passable[2 * 5 + blocked_col] = false;
        assert_eq!(
            terrain
                .service()
                .unwrap()
                .passable("bot2", Point2::new(25.0, 25.0), 5.0)
                .unwrap(),
            Some(false)
        );
    }
}

#[test]
fn disconnected_diagonal_cells_do_not_allow_corner_cutting() {
    let mut terrain = map(2, 2);
    terrain.passability[0].passable = vec![true, false, false, true];
    let service = terrain.service().unwrap();
    assert_eq!(
        service.route(
            "bot2",
            Point2::new(5.0, 5.0),
            Point2::new(15.0, 15.0),
            0.0,
            &[]
        ),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn same_cell_route_checks_entire_body_segment_not_just_endpoints() {
    let mut terrain = map(4, 4);
    terrain.passability[0].passable[5] = false; // Row 1, column 1 of the four-column mask.
    let service = terrain.service().unwrap();
    assert_eq!(
        service
            .passable("bot2", Point2::new(9.0, 21.0), 2.0)
            .unwrap(),
        Some(false)
    );
    assert_eq!(
        service
            .route(
                "bot2",
                Point2::new(5.0, 5.0),
                Point2::new(8.0, 8.0),
                1.0,
                &[]
            )
            .unwrap()
            .length,
        (18.0_f64).sqrt()
    );
    // Both disks fit, but their straight diagonal passes too near the blocked
    // neighboring cell's corner. The cell-center dogleg remains body-clear.
    let start = Point2::new(9.0, 5.0);
    let goal = Point2::new(5.0, 9.0);
    assert_eq!(service.passable("bot2", start, 4.5).unwrap(), Some(true));
    assert_eq!(service.passable("bot2", goal, 4.5).unwrap(), Some(true));
    let around = service.route("bot2", start, goal, 4.5, &[]).unwrap();
    assert!(around.length > around.straight_line_distance);
    assert!(around.waypoints.contains(&Point2::new(5.0, 5.0)));
}

#[test]
fn local_high_ground_facts_follow_mirrored_actual_height_not_a_reward() {
    for col in [2, 6] {
        let mut terrain = map(8, 8);
        terrain.heights.values[3 * 9 + col] = 100.0;
        let service = terrain.service().unwrap();
        let candidates = service
            .high_ground_candidates(
                "bot2",
                Region {
                    center: Point2::new(40.0, 40.0),
                    radius: 60.0,
                },
                1.0,
                8,
            )
            .unwrap();
        assert_eq!(candidates[0].position, Point2::new(col as f32 * 10.0, 30.0));
        assert_eq!(candidates[0].elevation, 100.0);
        assert!(candidates[0].local_relief > 0.0);
    }
    assert!(
        map(8, 8)
            .service()
            .unwrap()
            .high_ground_candidates(
                "bot2",
                Region {
                    center: Point2::new(40.0, 40.0),
                    radius: 60.0
                },
                1.0,
                8
            )
            .unwrap()
            .is_empty()
    );
}

#[test]
fn legally_disclosed_threat_cost_yields_a_measured_detour_alternative() {
    let terrain = map(9, 7);
    let service = terrain.service().unwrap();
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), terrain.map_size);
    snapshot.profiles.insert(
        "identified".into(),
        UnitProfile {
            name: "identified".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 10.0,
            range: 12.0,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    snapshot.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(45.0, 35.0),
        identity: Some("identified".into()),
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let threat = DisclosedThreat::from_contact(&snapshot, UnitId(50), 20.0).unwrap();
    let candidates = service
        .route_candidates(
            "bot2",
            Point2::new(15.0, 35.0),
            Point2::new(75.0, 35.0),
            1.0,
            &[threat],
        )
        .unwrap();
    assert_eq!(candidates.len(), 2);
    assert!(candidates[1].length > candidates[0].length);
    assert!(candidates[1].threat_cost < candidates[0].threat_cost);
    snapshot.contacts[0].identity = None;
    assert_eq!(
        DisclosedThreat::from_contact(&snapshot, UnitId(50), 20.0),
        Err(TerrainError::UnknownThreat)
    );
    snapshot.contacts[0].visibility = Visibility::Remembered;
    assert_eq!(
        DisclosedThreat::from_contact(&snapshot, UnitId(50), 20.0),
        Err(TerrainError::UnknownThreat)
    );
}

#[test]
fn invalid_sizes_extents_nonfinite_duplicate_class_and_nodes_are_rejected() {
    let valid = map(8, 8);
    assert_eq!(valid.validate(), Ok(()));
    let mut cases = vec![];
    let mut bad = valid.clone();
    bad.heights.values.pop();
    cases.push(bad);
    let mut bad = valid.clone();
    bad.heights.step_x = f32::NAN;
    cases.push(bad);
    let mut bad = valid.clone();
    bad.heights.origin_x = -10.0;
    cases.push(bad);
    let mut bad = valid.clone();
    bad.passability.push(bad.passability[0].clone());
    cases.push(bad);
    let mut bad = valid.clone();
    bad.passability[0].cell_size_z = 11.0;
    cases.push(bad);
    let mut bad = valid.clone();
    bad.heights.cols = u32::MAX;
    cases.push(bad);
    let mut bad = valid.clone();
    bad.metal_nodes[0].yield_value = f32::INFINITY;
    cases.push(bad);
    let mut bad = valid;
    bad.map_size.x = 0.0;
    cases.push(bad);
    for bad in cases {
        assert_eq!(bad.validate(), Err(TerrainError::InvalidMap));
    }
}
