use ach_core::{
    ActorSnapshot, Contact, Point2, ResourceAmount, Tick, UnitId, UnitProfile, UnitRole,
    Visibility, terrain::*,
};

fn flat(cols: u32, rows: u32) -> TerrainKnowledge {
    TerrainKnowledge {
        schema_version: 1,
        map_size: Point2::new(cols as f32 * 10.0, rows as f32 * 10.0),
        heights: ElevationGrid {
            cols: 1,
            rows: 1,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 10.0,
            step_z: 10.0,
            values: vec![0.0],
        },
        passability: vec![MovementLayer {
            movement_class: "bot2".into(),
            cols,
            rows,
            cell_size_x: 10.0,
            cell_size_z: 10.0,
            passable: vec![true; (cols * rows) as usize],
        }],
        metal_nodes: vec![],
    }
}

fn circle(x: f32, z: f32, radius: f32) -> TerrainObstacle {
    TerrainObstacle {
        center: Point2::new(x, z),
        radius,
    }
}

#[test]
fn own_structure_forces_flat_map_bypass_with_every_body_segment_clear() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(75.0, 35.0);
    let obstacles = [circle(45.0, 35.0, 9.0)];
    let direct = service.route("bot2", start, goal, 2.0, &[]).unwrap();
    let bypass = service
        .route_with_obstacles("bot2", start, goal, 2.0, &[], &obstacles)
        .unwrap();
    assert!(bypass.length > direct.length);
    assert_eq!(bypass.waypoints.first(), Some(&start));
    assert_eq!(bypass.waypoints.last(), Some(&goal));
    for pair in bypass.waypoints.windows(2) {
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", pair[0], pair[1], 2.0, &obstacles),
            Ok(Some(true))
        );
    }
    assert_eq!(
        bypass,
        service
            .route_with_obstacles("bot2", start, goal, 2.0, &[], &obstacles)
            .unwrap()
    );
}

#[test]
fn circle_body_corridor_tangency_is_blocked_in_both_directions() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(75.0, 35.0);
    for z in [25.0, 45.0] {
        for (a, b) in [(start, goal), (goal, start)] {
            assert_eq!(
                service.segment_with_obstacles_passable("bot2", a, b, 2.0, &[circle(45.0, z, 8.0)]),
                Ok(Some(false))
            );
            assert_eq!(
                service.segment_with_obstacles_passable("bot2", a, b, 1.9, &[circle(45.0, z, 8.0)]),
                Ok(Some(true))
            );
        }
    }
}

#[test]
fn stationary_and_endpoint_body_overlaps_reject_routes() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(75.0, 35.0);
    for blocked in [start, goal] {
        let obstacles = [TerrainObstacle {
            center: blocked,
            radius: 1.0,
        }];
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", blocked, blocked, 2.0, &obstacles),
            Ok(Some(false))
        );
        assert_eq!(
            service.route_with_obstacles("bot2", start, goal, 2.0, &[], &obstacles),
            Err(TerrainError::NoRoute)
        );
    }
}

#[test]
fn obstacle_add_remove_changes_only_the_current_query() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(75.0, 35.0);
    let before = service
        .route_with_obstacles("bot2", start, goal, 2.0, &[], &[])
        .unwrap();
    let during = service
        .route_with_obstacles("bot2", start, goal, 2.0, &[], &[circle(45.0, 35.0, 9.0)])
        .unwrap();
    let after = service
        .route_with_obstacles("bot2", start, goal, 2.0, &[], &[])
        .unwrap();
    assert!(during.length > before.length);
    assert_eq!(before, after);
    assert_eq!(after, service.route("bot2", start, goal, 2.0, &[]).unwrap());
}

#[test]
fn empty_obstacles_preserve_routes_and_public_mask_clearance() {
    let mut terrain = flat(8, 8);
    terrain.passability[0].passable[3 * 8 + 3] = false;
    let service = terrain.service().unwrap();
    for (start, goal, radius) in [
        (Point2::new(15.0, 35.0), Point2::new(65.0, 35.0), 2.0),
        (Point2::new(5.0, 5.0), Point2::new(8.0, 8.0), 1.0),
        (Point2::new(35.0, 35.0), Point2::new(65.0, 35.0), 0.0),
    ] {
        assert_eq!(
            service.route_with_obstacles("bot2", start, goal, radius, &[], &[]),
            service.route("bot2", start, goal, radius, &[])
        );
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", start, start, radius, &[]),
            service.passable("bot2", start, radius)
        );
    }
    assert_eq!(
        service.segment_with_obstacles_passable(
            "bot2",
            Point2::new(15.0, 35.0),
            Point2::new(65.0, 35.0),
            2.0,
            &[]
        ),
        Ok(Some(false))
    );
}

#[test]
fn unknown_class_stays_unknown_even_with_occupancy() {
    let terrain = flat(8, 8);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(65.0, 35.0);
    let obstacles = [circle(15.0, 35.0, 5.0)];
    assert_eq!(
        service.segment_with_obstacles_passable("unknown", start, goal, 1.0, &obstacles),
        Ok(None)
    );
    assert_eq!(
        service.route_with_obstacles("unknown", start, goal, 1.0, &[], &obstacles),
        Err(TerrainError::UnknownMovementClass)
    );
}

#[test]
fn malformed_and_excess_obstacles_are_invalid_queries() {
    let terrain = flat(8, 8);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(65.0, 35.0);
    for obstacles in [
        vec![circle(f32::NAN, 0.0, 1.0)],
        vec![circle(0.0, f32::INFINITY, 1.0)],
        vec![circle(0.0, 0.0, f32::NAN)],
        vec![circle(0.0, 0.0, f32::INFINITY)],
        vec![circle(0.0, 0.0, -1.0)],
        vec![circle(-100.0, -100.0, 0.0); 1025],
    ] {
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", start, goal, 1.0, &obstacles),
            Err(TerrainError::InvalidQuery)
        );
        assert_eq!(
            service.route_with_obstacles("bot2", start, goal, 1.0, &[], &obstacles),
            Err(TerrainError::InvalidQuery)
        );
    }
    let maximum = vec![circle(-100.0, -100.0, 0.0); 1024];
    assert_eq!(
        service.segment_with_obstacles_passable("bot2", start, goal, 1.0, &maximum),
        Ok(Some(true))
    );
}

#[test]
fn huge_finite_geometry_uses_wide_arithmetic_and_query_validation() {
    let terrain = flat(8, 8);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(65.0, 35.0);
    assert_eq!(
        service.segment_with_obstacles_passable(
            "bot2",
            start,
            goal,
            1.0,
            &[circle(f32::MAX, f32::MAX, f32::MAX)]
        ),
        Ok(Some(true))
    );
    assert_eq!(
        service.route_with_obstacles("bot2", start, goal, 1.0, &[], &[circle(0.0, 0.0, f32::MAX)]),
        Err(TerrainError::NoRoute)
    );
    for (point, radius) in [
        (Point2::new(f32::NAN, 0.0), 1.0),
        (start, -1.0),
        (start, f32::INFINITY),
    ] {
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", point, goal, radius, &[]),
            Err(TerrainError::InvalidQuery)
        );
        assert_eq!(
            service.route_with_obstacles("bot2", point, goal, radius, &[], &[]),
            Err(TerrainError::InvalidQuery)
        );
    }
}

#[test]
fn circle_barrier_proves_no_route_without_claiming_search_limit() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let obstacles: Vec<_> = (0..7)
        .map(|row| circle(45.0, row as f32 * 10.0 + 5.0, 6.0))
        .collect();
    assert_eq!(
        service.route_with_obstacles(
            "bot2",
            Point2::new(15.0, 35.0),
            Point2::new(75.0, 35.0),
            1.0,
            &[],
            &obstacles
        ),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn clear_start_trapped_inside_closed_circle_ring_has_no_route() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(35.0, 35.0);
    let obstacles: Vec<_> = [
        (-10.0, 0.0),
        (10.0, 0.0),
        (0.0, -10.0),
        (0.0, 10.0),
        (-7.0, -7.0),
        (-7.0, 7.0),
        (7.0, -7.0),
        (7.0, 7.0),
    ]
    .into_iter()
    .map(|(x, z)| circle(start.x + x, start.z + z, 4.5))
    .collect();
    assert_eq!(
        service.segment_with_obstacles_passable("bot2", start, start, 1.0, &obstacles),
        Ok(Some(true))
    );
    assert_eq!(
        service.route_with_obstacles("bot2", start, Point2::new(75.0, 35.0), 1.0, &[], &obstacles),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn circle_inside_single_cell_blocks_direct_chord_even_when_endpoints_fit() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(31.0, 35.0);
    let goal = Point2::new(39.0, 35.0);
    let obstacles = [circle(35.0, 35.0, 1.0)];
    for point in [start, goal] {
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", point, point, 1.0, &obstacles),
            Ok(Some(true))
        );
    }
    assert_eq!(
        service.segment_with_obstacles_passable("bot2", start, goal, 1.0, &obstacles),
        Ok(Some(false))
    );
    assert_eq!(
        service.route_with_obstacles("bot2", start, goal, 1.0, &[], &obstacles),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn obstacle_queries_keep_static_corner_and_boundary_guards() {
    let mut terrain = flat(2, 2);
    terrain.passability[0].passable = vec![true, false, false, true];
    let service = terrain.service().unwrap();
    let irrelevant = [circle(-100.0, -100.0, 1.0)];
    assert_eq!(
        service.route_with_obstacles(
            "bot2",
            Point2::new(5.0, 5.0),
            Point2::new(15.0, 15.0),
            0.0,
            &[],
            &irrelevant
        ),
        Err(TerrainError::NoRoute)
    );
    assert_eq!(
        service.segment_with_obstacles_passable(
            "bot2",
            Point2::new(1.0, 5.0),
            Point2::new(5.0, 5.0),
            2.0,
            &irrelevant
        ),
        Ok(Some(false))
    );
}

#[test]
fn reachable_large_search_retains_explicit_search_limit() {
    let terrain = flat(400, 400);
    let service = terrain.service().unwrap();
    assert_eq!(
        service.route_with_obstacles(
            "bot2",
            Point2::new(5.0, 5.0),
            Point2::new(3995.0, 3995.0),
            1.0,
            &[],
            &[circle(-100.0, -100.0, 0.0)]
        ),
        Err(TerrainError::SearchLimit)
    );
}

fn disclosed_circle_threat() -> DisclosedThreat {
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(90.0, 70.0));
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
    DisclosedThreat::from_contact(&snapshot, UnitId(50), 2.0).unwrap()
}

#[test]
fn existing_path_threat_cost_integrates_known_chord_without_rerouting() {
    let threat = disclosed_circle_threat();
    let chord = [Point2::new(15.0, 35.0), Point2::new(75.0, 35.0)];
    // Diameter 24, disclosed penalty 2 per world unit: mathematical cost 48.
    assert!(
        (path_threat_cost(&chord, std::slice::from_ref(&threat)).unwrap() - 48.0).abs() < 1e-10
    );
    let split = [chord[0], Point2::new(45.0, 35.0), chord[1]];
    assert!((path_threat_cost(&split, &[threat]).unwrap() - 48.0).abs() < 1e-10);
}

#[test]
fn existing_path_threat_cost_handles_empty_singleton_and_outside_paths() {
    let threats = [disclosed_circle_threat()];
    let outside = [Point2::new(15.0, 60.0), Point2::new(75.0, 60.0)];
    assert_eq!(path_threat_cost(&[], &threats), Ok(0.0));
    assert_eq!(
        path_threat_cost(&[Point2::new(45.0, 35.0)], &threats),
        Ok(0.0)
    );
    assert_eq!(path_threat_cost(&outside, &threats), Ok(0.0));
    assert_eq!(path_threat_cost(&outside, &[]), Ok(0.0));
    let huge = [Point2::new(-f32::MAX, 0.0), Point2::new(f32::MAX, 0.0)];
    assert!(path_threat_cost(&huge, &threats).unwrap().is_finite());
}

#[test]
fn existing_path_threat_cost_validates_all_points_and_work_caps() {
    for point in [Point2::new(f32::NAN, 0.0), Point2::new(0.0, f32::INFINITY)] {
        assert_eq!(
            path_threat_cost(&[point], &[]),
            Err(TerrainError::InvalidQuery)
        );
    }
    let at_limit = vec![Point2::new(15.0, 35.0); 65_538];
    assert_eq!(path_threat_cost(&at_limit, &[]), Ok(0.0));
    let too_many = vec![Point2::new(15.0, 35.0); 65_539];
    assert_eq!(
        path_threat_cost(&too_many, &[]),
        Err(TerrainError::InvalidQuery)
    );
    let threats = vec![disclosed_circle_threat(); 256];
    assert_eq!(path_threat_cost(&[], &threats), Ok(0.0));
    let threats = vec![disclosed_circle_threat(); 257];
    assert_eq!(
        path_threat_cost(&[], &threats),
        Err(TerrainError::InvalidQuery)
    );
}

#[test]
fn existing_path_threat_cost_matches_returned_weighted_route_facts() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let threats = [disclosed_circle_threat()];
    let route = service
        .route_with_obstacles(
            "bot2",
            Point2::new(15.0, 35.0),
            Point2::new(75.0, 35.0),
            1.0,
            &threats,
            &[circle(45.0, 35.0, 2.0)],
        )
        .unwrap();
    assert_eq!(
        path_threat_cost(&route.waypoints, &threats),
        Ok(route.threat_cost)
    );
}

#[test]
fn constrained_search_finds_legal_arc_when_shortest_crosses_minimum_ring() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(15.0, 35.0);
    let goal = Point2::new(75.0, 35.0);
    let allows_segment = |a: Point2, b: Point2| {
        let ax = f64::from(a.x) - 45.0;
        let az = f64::from(a.z) - 35.0;
        let dx = f64::from(b.x) - f64::from(a.x);
        let dz = f64::from(b.z) - f64::from(a.z);
        let length2 = dx * dx + dz * dz;
        let t = if length2 > 0.0 {
            (-(ax * dx + az * dz) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest2 = (ax + t * dx).powi(2) + (az + t * dz).powi(2);
        let inside_outer = |p: Point2| {
            (f64::from(p.x) - 45.0).powi(2) + (f64::from(p.z) - 35.0).powi(2) <= 35.0_f64.powi(2)
        };
        closest2 >= 20.0_f64.powi(2) && inside_outer(a) && inside_outer(b)
    };
    let shortest = service.route("bot2", start, goal, 1.0, &[]).unwrap();
    assert!(
        shortest
            .waypoints
            .windows(2)
            .any(|pair| !allows_segment(pair[0], pair[1]))
    );
    let arc = service
        .route_with_constraints("bot2", start, goal, 1.0, &[], &[], allows_segment)
        .unwrap();
    assert!(arc.length > shortest.length);
    assert_eq!(arc.waypoints.first(), Some(&start));
    assert_eq!(arc.waypoints.last(), Some(&goal));
    assert!(
        arc.waypoints
            .windows(2)
            .all(|pair| allows_segment(pair[0], pair[1]))
    );
}

#[test]
fn constrained_search_preserves_exact_unconstrained_route_facts() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let threats = [disclosed_circle_threat()];
    let obstacles = [circle(45.0, 35.0, 2.0)];
    for (start, goal) in [
        (Point2::new(15.0, 35.0), Point2::new(75.0, 35.0)),
        (Point2::new(31.0, 32.0), Point2::new(38.0, 39.0)),
    ] {
        for occupied in [&[][..], &obstacles[..]] {
            assert_eq!(
                service.route_with_constraints(
                    "bot2",
                    start,
                    goal,
                    1.0,
                    &threats,
                    occupied,
                    |_, _| true
                ),
                service.route_with_obstacles("bot2", start, goal, 1.0, &threats, occupied)
            );
        }
    }
}

#[test]
fn constrained_search_checks_same_cell_shortcut_and_both_connectors() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(31.0, 32.0);
    let goal = Point2::new(38.0, 39.0);
    let center = Point2::new(35.0, 35.0);
    let route = service
        .route_with_constraints("bot2", start, goal, 1.0, &[], &[], |a, b| {
            !(a == start && b == goal)
        })
        .unwrap();
    assert_eq!(route.waypoints, vec![start, center, goal]);
    let far_goal = Point2::new(78.0, 39.0);
    for block_start in [true, false] {
        assert_eq!(
            service.route_with_constraints("bot2", start, far_goal, 1.0, &[], &[], |a, b| {
                if block_start {
                    a != start
                } else {
                    b != far_goal
                }
            }),
            Err(TerrainError::NoRoute)
        );
    }
}

#[test]
fn constrained_endpoint_fallback_reaches_legal_point_with_blocked_cell_center() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let obstacles = [circle(45.0, 35.0, 20.0)];
    let outside_ring = |a: Point2, b: Point2| {
        service.segment_with_obstacles_passable("bot2", a, b, 1.0, &obstacles) == Ok(Some(true))
    };
    let left = Point2::new(15.0, 35.0);
    let near_ring = Point2::new(68.0, 35.0);
    for (start, goal) in [(left, near_ring), (near_ring, left)] {
        // The strict APIs keep their historical required-center rejection.
        assert_eq!(
            service.route_with_obstacles("bot2", start, goal, 1.0, &[], &obstacles),
            Err(TerrainError::NoRoute)
        );
        for occupied in [&[][..], &obstacles[..]] {
            let route = service
                .route_with_constraints("bot2", start, goal, 1.0, &[], occupied, outside_ring)
                .unwrap();
            assert_eq!(route.waypoints.first(), Some(&start));
            assert_eq!(route.waypoints.last(), Some(&goal));
            assert!(
                route
                    .waypoints
                    .windows(2)
                    .all(|pair| outside_ring(pair[0], pair[1]))
            );
        }
    }
}

#[test]
fn constrained_endpoint_fallback_prices_both_end_connectors_in_shortest_path() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    let start = Point2::new(31.0, 31.0);
    let goal = Point2::new(25.0, 15.0);
    let near = Point2::new(25.0, 35.0);
    let far = Point2::new(45.0, 15.0);
    let edges = [
        (start, near),
        (start, far),
        (near, Point2::new(25.0, 25.0)),
        (Point2::new(25.0, 25.0), goal),
        (far, Point2::new(35.0, 15.0)),
        (Point2::new(35.0, 15.0), goal),
    ];
    for reverse in [false, true] {
        let (from, to) = if reverse {
            (goal, start)
        } else {
            (start, goal)
        };
        let route = service
            .route_with_constraints("bot2", from, to, 1.0, &[], &[], |a, b| {
                a == b || edges.contains(&if reverse { (b, a) } else { (a, b) })
            })
            .unwrap();
        // The two grid legs cost20 each. The nearby endpoint connector wins,
        // even though the far source/goal cell has an earlier grid tie index.
        assert!(route.waypoints.contains(&near));
        assert!(!route.waypoints.contains(&far));
        assert!((route.length - (20.0 + 52.0_f64.sqrt())).abs() < 1e-10);
    }
}

#[test]
fn constrained_search_with_no_legal_edges_returns_no_route() {
    let terrain = flat(9, 7);
    let service = terrain.service().unwrap();
    assert_eq!(
        service.route_with_constraints(
            "bot2",
            Point2::new(15.0, 35.0),
            Point2::new(75.0, 35.0),
            1.0,
            &[],
            &[],
            |a, b| a == b
        ),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn constrained_search_crosses_native_annulus_with_body_clear_diagonal() {
    let mut terrain = flat(40, 32);
    terrain.map_size = Point2::new(5120.0, 4096.0);
    terrain.passability[0].cell_size_x = 128.0;
    terrain.passability[0].cell_size_z = 128.0;
    let service = terrain.service().unwrap();
    // Coordinates from the native-v4 failure, rounded to their f32 values.
    let start = Point2::new(2980.44, 2048.7405);
    let goal = Point2::new(3900.3472, 1720.3513);
    let allows_segment = |a: Point2, b: Point2| {
        let center = Point2::new(3485.204, 2054.6345);
        let ax = f64::from(a.x) - f64::from(center.x);
        let az = f64::from(a.z) - f64::from(center.z);
        let dx = f64::from(b.x) - f64::from(a.x);
        let dz = f64::from(b.z) - f64::from(a.z);
        let length2 = dx * dx + dz * dz;
        let t = if length2 > 0.0 {
            (-(ax * dx + az * dz) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest2 = (ax + t * dx).powi(2) + (az + t * dz).powi(2);
        let inside_outer = |p: Point2| {
            (f64::from(p.x) - f64::from(center.x)).powi(2)
                + (f64::from(p.z) - f64::from(center.z)).powi(2)
                <= 637.0_f64.powi(2)
        };
        closest2 >= 487.5_f64.powi(2) && inside_outer(a) && inside_outer(b)
    };
    let route = service
        .route_with_constraints("bot2", start, goal, 19.0, &[], &[], allows_segment)
        .unwrap();
    assert_eq!(route.waypoints.first(), Some(&start));
    assert_eq!(route.waypoints.last(), Some(&goal));
    assert!(
        route
            .cells
            .windows(2)
            .any(|pair| pair[0].col != pair[1].col && pair[0].row != pair[1].row)
    );
    for pair in route.waypoints.windows(2) {
        assert!(allows_segment(pair[0], pair[1]));
        assert_eq!(
            service.segment_with_obstacles_passable("bot2", pair[0], pair[1], 19.0, &[]),
            Ok(Some(true))
        );
    }
}

#[test]
fn constrained_diagonal_retry_never_cuts_blocked_terrain_corners_or_bodies() {
    let mut terrain = flat(2, 2);
    terrain.passability[0].passable = vec![true, false, false, true];
    let start = Point2::new(5.0, 5.0);
    let goal = Point2::new(15.0, 15.0);
    assert_eq!(
        terrain.service().unwrap().route_with_constraints(
            "bot2",
            start,
            goal,
            0.0,
            &[],
            &[],
            |_, _| true
        ),
        Err(TerrainError::NoRoute)
    );
    let terrain = flat(2, 2);
    let service = terrain.service().unwrap();
    let diagonal_only = |a: Point2, b: Point2| a == b || (a.x != b.x && a.z != b.z);
    // Without the own body, the guarded diagonal is executable.
    assert!(
        service
            .route_with_constraints("bot2", start, goal, 1.0, &[], &[], diagonal_only)
            .is_ok()
    );
    assert_eq!(
        service.route_with_constraints(
            "bot2",
            start,
            goal,
            1.0,
            &[],
            &[circle(10.0, 10.0, 0.1)],
            diagonal_only
        ),
        Err(TerrainError::NoRoute)
    );
}
