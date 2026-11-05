//! Pure public-map placement diagnostics. Never constructs or steps a World.
use ach_core::opening::BuildFacing;
use ach_core::{ActorSnapshot, OwnUnit, Point2, Tick, UnitId, UnitRole};
use ach_minibar::{fixtures, opening::DefenseSiting};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::sync::Arc;

fn map(elevation: f32, edge: bool, passable: bool) -> Arc<CompiledMap> {
    let heights: Vec<Vec<f32>> = (0..9)
        .map(|x| {
            (0..9)
                .map(|_| {
                    if edge && x >= 4 {
                        elevation + 400.0
                    } else {
                        elevation
                    }
                })
                .collect()
        })
        .collect();
    let json = serde_json::json!({"map_name":"public siting fixture","map_size":[1024,1024],"water_level":-10,
        "terrain":{"heights":heights,"movement_classes":{"BOT":vec![vec![passable;16];16]}},"metal_spots":[],"geothermal_spots":[]});
    Arc::new(
        CompiledMap::compile(
            MapSource::from_hello_json(&json.to_string(), Default::default()).unwrap(),
        )
        .unwrap(),
    )
}
fn catalog() -> Arc<WorldCatalog> {
    let mut builder = fixtures::synthetic_unit("builder", 0.0);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.build_distance = 128.0;
    builder.strategic.build_options = vec!["tower".into()];
    let mut mex = fixtures::synthetic_unit("mex", 0.0);
    mex.weapons.clear();
    mex.strategic.is_mobile = false;
    mex.strategic.is_building = true;
    mex.strategic.extracts_metal = 0.001;
    mex.strategic.footprint = [4, 4];
    let mut tower = fixtures::synthetic_unit("tower", 360.0);
    tower.strategic.is_mobile = false;
    tower.strategic.is_building = true;
    tower.strategic.footprint = [5, 5];
    // Native placement uses rise / footprint diagonal, not degrees.
    tower.strategic.build_constraints.max_slope = Some(0.1);
    tower.movement.max_speed = 0.0;
    tower.weapons[0].weapon_type = "BeamLaser".into();
    Arc::new(WorldCatalog::new(vec![builder, mex, tower]).unwrap())
}
fn own(id: u64, definition: &str, position: Point2, role: UnitRole) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: definition.into(),
        position,
        health: 100.0,
        max_health: 200.0,
        active: true,
        role,
        range: 0.0,
        speed: if role == UnitRole::Builder { 50.0 } else { 0.0 },
    }
}
fn snapshot() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 1024.0));
    s.units = vec![
        own(1, "builder", Point2::new(256.0, 512.0), UnitRole::Builder),
        own(2, "mex", Point2::new(384.0, 512.0), UnitRole::Structure),
    ];
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    s
}

#[test]
fn candidates_are_snapped_bounded_clear_of_owned_assets_and_deterministic() {
    let siting = DefenseSiting::new(map(0.0, false, true), catalog());
    let s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    let a = siting.candidates(&s, UnitId(1), "tower", prior).unwrap();
    let b = siting.candidates(&s, UnitId(1), "tower", prior).unwrap();
    assert!(!a.is_empty());
    assert!(a.len() <= 384);
    assert_eq!(a, b);
    for candidate in a {
        assert_eq!(candidate.position.x % 16.0, 8.0);
        assert_eq!(candidate.position.z % 16.0, 8.0);
        assert!(candidate.position.x >= 40.0 && candidate.position.x <= 984.0);
        assert!(candidate.position.z >= 40.0 && candidate.position.z <= 984.0);
        assert!(
            (candidate.position.x - 384.0).abs() >= 72.0
                || (candidate.position.z - 512.0).abs() >= 72.0
        );
        assert!(candidate.travel_seconds.is_finite() && candidate.travel_seconds >= 0.0);
        assert!(candidate.avenue_coverage >= 0.0 && candidate.avenue_coverage <= 1.0);
    }
}
#[test]
fn new_own_structure_and_known_static_ghost_exclude_conflicting_sites() {
    let siting = DefenseSiting::new(map(0.0, false, true), catalog());
    let mut s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    let chosen = siting.candidates(&s, UnitId(1), "tower", prior).unwrap()[0].position;
    s.units.push(own(3, "tower", chosen, UnitRole::Structure));
    assert!(
        siting
            .candidates(&s, UnitId(1), "tower", prior)
            .unwrap()
            .iter()
            .all(|c| c.position != chosen)
    );
    s.units.pop();
    s.contacts.push(ach_core::Contact {
        id: UnitId(99),
        position: chosen,
        identity: Some("tower".into()),
        health_fraction: None,
        visibility: ach_core::Visibility::Ghost,
        age_seconds: 30.0,
        position_error: 32.0,
    });
    assert!(
        siting
            .candidates(&s, UnitId(1), "tower", prior)
            .unwrap()
            .iter()
            .all(|c| c.position != chosen)
    );
}
#[test]
fn flat_high_plateau_gets_no_laser_height_bonus_and_steep_edge_is_rejected() {
    let s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    let flat = DefenseSiting::new(map(0.0, false, true), catalog())
        .candidates(&s, UnitId(1), "tower", prior)
        .unwrap();
    let high = DefenseSiting::new(map(100.0, false, true), catalog())
        .candidates(&s, UnitId(1), "tower", prior)
        .unwrap();
    assert_eq!(flat, high, "absolute altitude alone is not a score");
    let edge_map = map(0.0, true, true);
    let edge = DefenseSiting::new(edge_map.clone(), catalog())
        .candidates(&s, UnitId(1), "tower", prior)
        .unwrap();
    assert!(!edge.is_empty());
    assert!(
        edge.iter().any(|c| c.position.x > 560.0),
        "flat elevated shelf remains buildable"
    );
    assert!(
        edge_map.ground_height(600.0, 512.0) > edge_map.ground_height(200.0, 512.0),
        "hello fixture is x-major and cliff varies in x"
    );
    for c in edge {
        let mut low = f32::INFINITY;
        let mut high = f32::NEG_INFINITY;
        for dz in [-32.0, -16.0, 0.0, 16.0, 32.0] {
            for dx in [-32.0, -16.0, 0.0, 16.0, 32.0] {
                let height = edge_map.ground_height(c.position.x + dx, c.position.z + dz);
                low = low.min(height);
                high = high.max(height);
            }
        }
        assert!(
            (high - low) / (80.0_f32 * 80.0 * 2.0).sqrt() <= 0.1001,
            "returned footprint violates source rise/diagonal constraint"
        );
    }
}
#[test]
fn blocked_or_unknown_builder_movement_class_never_becomes_direct_travel() {
    let mut s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    let blocked = DefenseSiting::new(map(0.0, false, false), catalog());
    assert!(
        blocked
            .candidates(&s, UnitId(1), "tower", prior)
            .unwrap()
            .is_empty()
    );
    s.own_movement_classes.insert(UnitId(1), "UNKNOWN".into());
    assert!(blocked.candidates(&s, UnitId(1), "tower", prior).is_err());
}
#[test]
fn face_points_toward_public_prior() {
    let siting = DefenseSiting::new(map(0.0, false, true), catalog());
    let s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    for c in siting.candidates(&s, UnitId(1), "tower", prior).unwrap() {
        let forward = match c.facing {
            BuildFacing::East => (1.0, 0.0),
            BuildFacing::West => (-1.0, 0.0),
            BuildFacing::South => (0.0, 1.0),
            BuildFacing::North => (0.0, -1.0),
        };
        assert!(forward.0 * (prior.x - c.position.x) + forward.1 * (prior.z - c.position.z) >= 0.0);
    }
}

#[test]
fn undisclosed_factory_facing_reserves_all_source_derived_release_corridors() {
    let base = catalog();
    let mut definitions: Vec<_> = ["builder", "mex", "tower"]
        .into_iter()
        .map(|name| base.get_by_name(name).unwrap().1.clone())
        .collect();
    let mut factory = fixtures::synthetic_factory();
    factory.name = "factory".into();
    factory.strategic.footprint = [8, 8];
    factory.strategic.build_options = vec!["large-product".into()];
    let mut product = fixtures::synthetic_unit("large-product", 100.0);
    product.movement.radius = 24.0;
    definitions.extend([factory, product]);
    let mut s = snapshot();
    s.units[1].definition = "factory".into();
    s.units[1].role = UnitRole::Factory;
    let siting = DefenseSiting::new(
        map(0.0, false, true),
        Arc::new(WorldCatalog::new(definitions).unwrap()),
    );
    let candidates = siting
        .candidates(&s, UnitId(1), "tower", Point2::new(960.0, 512.0))
        .unwrap();
    assert!(!candidates.is_empty());
    for face in [
        minibar::BuildFacing::East,
        minibar::BuildFacing::South,
        minibar::BuildFacing::West,
        minibar::BuildFacing::North,
    ] {
        let geometry = minibar::construction::factory_exit_geometry(
            minibar::Vec2::new(384.0, 512.0),
            [8, 8],
            face,
            None,
            24.0,
        );
        let min_x = geometry.pad.x.min(geometry.goal.x) - 24.0;
        let max_x = geometry.pad.x.max(geometry.goal.x) + 24.0;
        let min_z = geometry.pad.z.min(geometry.goal.z) - 24.0;
        let max_z = geometry.pad.z.max(geometry.goal.z) + 24.0;
        for candidate in &candidates {
            assert!(
                candidate.position.x + 40.0 <= min_x
                    || candidate.position.x - 40.0 >= max_x
                    || candidate.position.z + 40.0 <= min_z
                    || candidate.position.z - 40.0 >= max_z,
                "candidate footprint blocks a possible native release corridor"
            );
        }
    }
}

#[test]
fn public_focus_can_seed_a_distant_choke_but_cannot_bypass_terrain_or_bounds() {
    let s = snapshot();
    let prior = Point2::new(960.0, 512.0);
    let focus = Point2::new(840.0, 840.0);
    let siting = DefenseSiting::new(map(0.0, false, true), catalog());
    let local = siting.candidates(&s, UnitId(1), "tower", prior).unwrap();
    assert!(local.iter().all(|c| c.position.distance(focus) > 100.0));
    let near = siting
        .candidates_near(&s, UnitId(1), "tower", prior, focus)
        .unwrap();
    assert!(near.iter().any(|c| c.position.distance(focus) < 90.0));
    assert!(near.len() <= 192);
    assert!(
        siting
            .candidates_near(&s, UnitId(1), "tower", prior, Point2::new(2048.0, 840.0))
            .is_err()
    );
    let blocked = DefenseSiting::new(map(0.0, false, false), catalog());
    assert!(
        blocked
            .candidates_near(&s, UnitId(1), "tower", prior, focus)
            .unwrap()
            .is_empty()
    );
}
