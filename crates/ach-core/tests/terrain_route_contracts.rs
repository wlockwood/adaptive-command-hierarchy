use ach_core::terrain::{
    DisclosedThreat, ElevationGrid, MovementLayer, TERRAIN_SCHEMA_VERSION, TerrainError,
    TerrainKnowledge, TerrainObstacle,
};
use ach_core::terrain_route_policy::{RouteCandidateFacts, RoutePolicyInput, route_features};
use ach_core::{
    ActorSnapshot, Contact, MissionKind, OwnUnit, Point2, Region, ResourceAmount, Tick, UnitId,
    UnitProfile, UnitRole, Visibility,
};

fn make_knowledge(
    cols: u32,
    rows: u32,
    cell_x: f32,
    cell_z: f32,
    heights: Vec<f32>,
    layers: Vec<MovementLayer>,
) -> TerrainKnowledge {
    let h_cols = cols + 1;
    let h_rows = rows + 1;
    let height_values = if heights.len() == (h_cols * h_rows) as usize {
        heights
    } else if heights.len() == (cols * rows) as usize {
        let mut expanded = Vec::with_capacity((h_cols * h_rows) as usize);
        for hz in 0..h_rows {
            let cz = hz.min(rows - 1);
            for hx in 0..h_cols {
                let cx = hx.min(cols - 1);
                expanded.push(heights[(cz * cols + cx) as usize]);
            }
        }
        expanded
    } else {
        panic!("unexpected height array length");
    };

    TerrainKnowledge {
        schema_version: TERRAIN_SCHEMA_VERSION,
        map_size: Point2::new(cols as f32 * cell_x, rows as f32 * cell_z),
        heights: ElevationGrid {
            cols: h_cols,
            rows: h_rows,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: cell_x,
            step_z: cell_z,
            values: height_values,
        },
        passability: layers,
        metal_nodes: Vec::new(),
    }
}

fn flat_layer(name: &str, cols: u32, rows: u32, cell_x: f32, cell_z: f32) -> MovementLayer {
    MovementLayer {
        movement_class: name.into(),
        cols,
        rows,
        cell_size_x: cell_x,
        cell_size_z: cell_z,
        passable: vec![true; (cols * rows) as usize],
    }
}

#[test]
fn slope_vs_absolute_height_and_post_legality_high_ground_ordering() {
    // High plateau (500.0) that is passable stays routable; isolated 800.0 spire behind
    // an impassable moat appears in high_ground_candidates but refuses route (NoRoute).
    let cols = 10u32;
    let rows = 10u32;
    let cell = 32.0;
    let mut heights = vec![20.0; (cols * rows) as usize];
    for r in 1..9 {
        for c in 1..4 {
            heights[(r * cols + c) as usize] = 500.0;
        }
    }
    // High spire at grid cell (8, 8) -> height sample near (256, 256)
    heights[(8 * cols + 8) as usize] = 800.0;

    let mut tank = flat_layer("TANK", cols, rows, cell, cell);
    // Enclose a 2x2 passable island. The peak sample at (256,256)
    // must have local body clearance before global routing rejects it.
    for r in 6..=9 {
        for c in 6..=9 {
            if r == 6 || r == 9 || c == 6 || c == 9 {
                tank.passable[(r * cols + c) as usize] = false;
            }
        }
    }

    let knowledge = make_knowledge(cols, rows, cell, cell, heights, vec![tank]);
    let service = knowledge.service().expect("valid terrain");

    // 1. High absolute elevation (500.0) on passable plateau routes cleanly.
    let start = Point2::new(48.0, 48.0);
    let plateau_goal = Point2::new(80.0, 208.0);
    let route = service
        .route("TANK", start, plateau_goal, 10.0, &[])
        .expect("passable high plateau must remain routable");
    assert!(route.length >= start.distance(plateau_goal) as f64 - 1e-3);

    // 2. High-ground enumerator finds the spire sample, yet legality still rejects routing to it.
    let spire = Point2::new(272.0, 272.0);
    assert_eq!(
        service.route("TANK", start, spire, 10.0, &[]),
        Err(TerrainError::NoRoute)
    );
    let region = Region {
        center: Point2::new(160.0, 160.0),
        radius: 160.0,
    };
    let hg = service
        .high_ground_candidates("TANK", region, 8.0, 16)
        .expect("high ground query");
    assert!(
        hg.iter().any(|candidate| candidate.elevation == 800.0),
        "the isolated peak must be enumerated before route filtering"
    );
    // Only candidates that actually pass route checks can be selected afterwards.
    let reachable_hg: Vec<_> = hg
        .into_iter()
        .filter(|c| service.route("TANK", start, c.position, 8.0, &[]).is_ok())
        .collect();
    assert!(!reachable_hg.is_empty(), "reachable lower ground must remain");
    assert!(
        reachable_hg.iter().all(|c| c.elevation < 800.0),
        "impassably ringed spire must be filtered out by route legality"
    );
}

#[test]
fn all_terrain_bot_and_tank_layers_differ_over_identical_elevation() {
    let cols = 7u32;
    let rows = 3u32;
    let cell = 32.0;
    // Barrier column c=3 has moderate-to-steep heights; only ALLTERRAIN traverses cliff row,
    // KBOT traverses mid slope cell, TANK must stay on flat cells or detour.
    let mut tank = flat_layer("TANK", cols, rows, cell, cell);
    let mut kbot = flat_layer("KBOT", cols, rows, cell, cell);
    let all = flat_layer("ALLTERRAIN", cols, rows, cell, cell);

    // Block all rows at c=3 for TANK, only r=0..=1 for KBOT (leaving r=2 open).
    for r in 0..rows {
        tank.passable[(r * cols + 3) as usize] = false;
        if r < 2 {
            kbot.passable[(r * cols + 3) as usize] = false;
        }
    }

    let heights = vec![40.0; (cols * rows) as usize];
    let knowledge = make_knowledge(cols, rows, cell, cell, heights, vec![tank, kbot, all]);
    let service = knowledge.service().expect("valid terrain");

    let start = Point2::new(16.0, 16.0);
    let goal = Point2::new(6.0 * cell + 16.0, 16.0);

    assert_eq!(
        service.route("TANK", start, goal, 8.0, &[]),
        Err(TerrainError::NoRoute)
    );
    let kbot_route = service
        .route("KBOT", start, goal, 8.0, &[])
        .expect("KBOT detours through row 2");
    let all_route = service
        .route("ALLTERRAIN", start, goal, 8.0, &[])
        .expect("ALLTERRAIN crosses directly on row 0");
    assert!(all_route.length < kbot_route.length);
}

#[test]
fn same_cell_chord_and_goal_cell_vs_goal_point_counterexamples() {
    // Coarse 128x128 cells: an obstacle centered on the cell's midpoint (192, 64) blocks
    // both the direct same-cell chord (start -> goal) and `cell_center(1, 0)`.
    let cols = 4u32;
    let rows = 3u32;
    let cell = 128.0;
    let layer = flat_layer("KBOT", cols, rows, cell, cell);
    let knowledge = make_knowledge(
        cols,
        rows,
        cell,
        cell,
        vec![0.0; (cols * rows) as usize],
        vec![layer],
    );
    let service = knowledge.service().expect("valid");

    // 1. Same-cell chord inside cell (1, 0): both points clear individually, center (192, 64) blocked.
    let same_start = Point2::new(148.0, 64.0);
    let same_goal = Point2::new(236.0, 64.0);
    let center_blocker = [TerrainObstacle {
        center: Point2::new(192.0, 64.0),
        radius: 16.0,
    }];
    assert_eq!(
        service.passable("KBOT", same_start, 8.0),
        Ok(Some(true))
    );
    assert_eq!(
        service.segment_with_obstacles_passable("KBOT", same_start, same_goal, 8.0, &center_blocker),
        Ok(Some(false))
    );
    // Strict `route_with_obstacles` does not fall back to neighbor cell centers -> NoRoute.
    assert_eq!(
        service.route_with_obstacles("KBOT", same_start, same_goal, 8.0, &[], &center_blocker),
        Err(TerrainError::NoRoute)
    );
    // `route_with_constraints` enables ±2 cell connector fallback -> finds clear detour!
    let detour = service
        .route_with_constraints(
            "KBOT",
            same_start,
            same_goal,
            8.0,
            &[],
            &center_blocker,
            |_, _| true,
        )
        .expect("connector fallback detours around central obstacle");
    assert!(detour.length > f64::from(same_start.distance(same_goal)));

    // 2. Goal point in adjacent clear part of cell (2, 0), whose center (320, 64) is obstructed.
    let cross_goal = Point2::new(360.0, 64.0);
    let goal_center_blocker = [TerrainObstacle {
        center: Point2::new(320.0, 64.0),
        radius: 20.0,
    }];
    assert_eq!(
        service.route_with_obstacles(
            "KBOT",
            Point2::new(64.0, 64.0),
            cross_goal,
            8.0,
            &[],
            &goal_center_blocker
        ),
        Err(TerrainError::NoRoute),
        "strict route rejects clear goal point when goal cell center is occluded"
    );
    assert!(
        service
            .route_with_constraints(
                "KBOT",
                Point2::new(64.0, 64.0),
                cross_goal,
                8.0,
                &[],
                &goal_center_blocker,
                |_, _| true,
            )
            .is_ok()
    );
}

#[test]
fn asymmetric_cells_narrow_exits_and_obstructed_final_segment() {
    // Non-square cells (64 x 32): narrow horizontal slit passes r=10 in X while blocking Z exits.
    let cols = 5u32;
    let rows = 5u32;
    let cx = 64.0;
    let cz = 32.0;
    let mut layer = flat_layer("BOT", cols, rows, cx, cz);
    // Close rows 0,1 and 3,4 across col 2..3 leaving a single row-2 horizontal tunnel.
    for r in [0u32, 1, 3, 4] {
        for c in 1..4 {
            layer.passable[(r * cols + c) as usize] = false;
        }
    }
    let knowledge = make_knowledge(
        cols,
        rows,
        cx,
        cz,
        vec![0.0; (cols * rows) as usize],
        vec![layer],
    );
    let service = knowledge.service().expect("valid");

    let tunnel_mid = Point2::new(2.5 * cx, 2.5 * cz);
    let diag_fit = service
        .choke_diagnostics("BOT", tunnel_mid, 10.0)
        .expect("choke diag");
    assert!(diag_fit.body_clear);
    assert!(diag_fit.axial_passable_width_x > diag_fit.axial_passable_width_z);
    assert_eq!(diag_fit.exits.len(), 2);

    // Tangency boundary: z half-cell is 16.0 -> radius 16.0 tangentially grazes blocked row 1/3 -> blocked!
    let diag_tangent = service
        .choke_diagnostics("BOT", tunnel_mid, 16.0)
        .expect("tangent diag");
    assert!(!diag_tangent.body_clear);
    assert!(diag_tangent.exits.is_empty());

    // Narrow diagonal gap: cardinal blocked, diagonal open ONLY when `allows_segment` permits.
    let mut diag_layer = flat_layer("BOT", 4, 4, 64.0, 64.0);
    diag_layer.passable[(0 * 4 + 1) as usize] = false;
    diag_layer.passable[(1 * 4 + 0) as usize] = false;
    let diag_k = make_knowledge(4, 4, 64.0, 64.0, vec![0.0; 16], vec![diag_layer]);
    let diag_s = diag_k.service().expect("valid");
    let corner_start = Point2::new(32.0, 32.0);
    let corner_goal = Point2::new(96.0, 96.0);
    // Radius 10.0 fails diagonal corner tangency against (0,1)/(1,0)? Distance from diagonal to corner (64,64) is 0 -> blocked!
    assert_eq!(
        diag_s.route_with_constraints("BOT", corner_start, corner_goal, 10.0, &[], &[], |_, _| true),
        Err(TerrainError::NoRoute)
    );

    // Obstructed final segment only: goal point is clear, final cell center -> goal collides with obstacle.
    let open = make_knowledge(
        4,
        4,
        64.0,
        64.0,
        vec![0.0; 16],
        vec![flat_layer("BOT", 4, 4, 64.0, 64.0)],
    );
    let open_s = open.service().expect("valid");
    let s = Point2::new(32.0, 96.0);
    let g = Point2::new(236.0, 96.0);
    let exact_final_blocker = [TerrainObstacle {
        center: Point2::new(229.0, 96.0),
        radius: 2.0,
    }];
    assert_eq!(
        open_s.passable("BOT", g, 4.0),
        Ok(Some(true))
    );
    assert_eq!(
        open_s.segment_with_obstacles_passable("BOT", g, g, 4.0, &exact_final_blocker),
        Ok(Some(true)),
        "the goal body itself must be clear of the obstacle"
    );
    assert_eq!(
        open_s.segment_with_obstacles_passable(
            "BOT", Point2::new(224.0, 96.0), g, 4.0, &exact_final_blocker
        ),
        Ok(Some(false)),
        "only the final cell-center connector is obstructed"
    );
    assert_eq!(
        open_s.route_with_obstacles("BOT", s, g, 4.0, &[], &exact_final_blocker),
        Err(TerrainError::NoRoute)
    );
}

#[test]
fn unknown_classes_missing_inventories_and_deterministic_disclosed_threats() {
    let cols = 6u32;
    let rows = 6u32;
    let cell = 64.0;
    let knowledge = make_knowledge(
        cols,
        rows,
        cell,
        cell,
        vec![10.0; (cols * rows) as usize],
        vec![flat_layer("KBOT", cols, rows, cell, cell)],
    );
    let service = knowledge.service().expect("valid");

    // 1. Unknown movement class returns Ok(None) on passable, UnknownMovementClass on route.
    assert_eq!(
        service.passable("HOVER_UNKNOWN", Point2::new(96.0, 96.0), 8.0),
        Ok(None)
    );
    assert_eq!(
        service.route(
            "HOVER_UNKNOWN",
            Point2::new(96.0, 96.0),
            Point2::new(288.0, 96.0),
            8.0,
            &[]
        ),
        Err(TerrainError::UnknownMovementClass)
    );

    // 2. Anonymous / unprofiled contact refuses threat construction cleanly.
    let mut snapshot = ActorSnapshot::empty(0, Tick(12), Point2::new(384.0, 384.0));
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armpw".into(),
        position: Point2::new(32.0, 96.0),
        health: 300.0,
        max_health: 300.0,
        active: true,
        role: UnitRole::Combat,
        range: 180.0,
        speed: 45.0,
    });
    snapshot.contacts.push(Contact {
        id: UnitId(10),
        position: Point2::new(192.0, 96.0),
        identity: Some("armllt".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    snapshot.contacts.push(Contact {
        id: UnitId(11),
        position: Point2::new(256.0, 256.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 24.0,
    });
    snapshot.own_movement_classes.insert(UnitId(1), "KBOT".into());
    snapshot.profiles.insert(
        "armllt".into(),
        UnitProfile {
            name: "armllt".into(),
            health: 585.0,
            cost: ResourceAmount::default(),
            build_time: 2660.0,
            build_power: 0.0,
            speed: 0.0,
            range: 72.0,
            damage: 75.0,
            role: UnitRole::Structure,
            build_options: Vec::new(),
            combat: Default::default(),
        },
    );

    assert_eq!(
        DisclosedThreat::from_contact(&snapshot, UnitId(11), 4.0),
        Err(TerrainError::UnknownThreat)
    );
    let known = DisclosedThreat::from_contact(&snapshot, UnitId(10), 8.0).expect("known turret");

    // 3. Disclosed threat adds deterministic distinct safer route candidate alongside shortest.
    let start = Point2::new(32.0, 96.0);
    let goal = Point2::new(352.0, 96.0);
    let cands_a = service
        .route_candidates("KBOT", start, goal, 8.0, &[known.clone()])
        .expect("route candidates");
    let cands_b = service
        .route_candidates("KBOT", start, goal, 8.0, &[known])
        .expect("deterministic repeat");
    assert_eq!(cands_a, cands_b);
    assert_eq!(cands_a.len(), 2);
    assert!(cands_a[0].length <= cands_a[1].length);
    assert!(cands_a[0].threat_cost > cands_a[1].threat_cost);

    // 4. Policy input preserves explicit missing elevation/width flags instead of fabricating defaults.
    let f = route_features(&RoutePolicyInput {
        mission: MissionKind::Hold,
        speed: 45.0,
        radius: 8.0,
        remaining_ticks: 600,
        map_size: Point2::new(384.0, 384.0),
        start_elevation: None,
        known_threats: 1,
        unknown_threats: 1,
        shortest: Some(&RouteCandidateFacts {
            length: cands_a[0].length,
            threat_cost: cands_a[0].threat_cost,
            maximum_elevation: None,
            minimum_width: None,
            waypoints: cands_a[0].waypoints.len(),
        }),
        safer: Some(&RouteCandidateFacts {
            length: cands_a[1].length,
            threat_cost: cands_a[1].threat_cost,
            maximum_elevation: None,
            minimum_width: None,
            waypoints: cands_a[1].waypoints.len(),
        }),
    })
    .expect("features");
    assert_eq!(f.action_mask, [true, true]);
    assert_eq!(f.inputs[17], 0.0, "shortest_elevation_known stays 0 when absent");
    assert_eq!(f.inputs[19], 0.0, "shortest_width_known stays 0 when absent");
    assert_eq!(f.inputs[27], 0.0, "safer_elevation_known stays 0 when absent");
    assert_eq!(f.inputs[29], 0.0, "safer_width_known stays 0 when absent");
}
