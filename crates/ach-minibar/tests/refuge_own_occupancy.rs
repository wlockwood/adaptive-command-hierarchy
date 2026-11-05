//! Actor-legal own occupancy projection. No native World is constructed.
use ach_core::*;
use ach_minibar::{fixtures, observation::own_static_occupancy::project};
use minibar::{CellLayers, OccupancyGrid, OccupantId, WorldCatalog};
fn fixture() -> (ActorSnapshot, WorldCatalog, OccupancyGrid) {
    let mut d = fixtures::synthetic_unit("tower", 600.);
    d.movement.max_speed = 0.;
    d.movement.radius = 18.;
    d.strategic.is_mobile = false;
    d.strategic.is_building = true;
    d.strategic.footprint = [2, 2];
    let catalog = WorldCatalog::new(vec![d.clone()]).unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(900), Point2::new(3072., 1536.));
    let mut profile = ach_minibar::profile(&d);
    profile.combat.static_footprint = static_footprint::StaticFootprint::from_catalog_cells(2, 2);
    s.profiles.insert(d.name.clone(), profile);
    s.units.push(OwnUnit {
        id: UnitId(17),
        definition: d.name,
        position: Point2::new(1400., 816.),
        health: 200.,
        max_health: 200.,
        active: true,
        role: UnitRole::Structure,
        range: 600.,
        speed: 0.,
    });
    let mut grid = OccupancyGrid::new(3072., 1536., 16.).unwrap();
    assert!(grid.add_occupant(
        OccupantId(17),
        Some(0),
        [(87, 50), (88, 50), (87, 51), (88, 51)].map(|cell| (cell, CellLayers::MOVEMENT_ONLY))
    ));
    (s, catalog, grid)
}
#[test]
fn actual_snapped_bounds_are_independent_of_nominal_circle_center() {
    let (s, c, g) = fixture();
    let map = project(&c, &g, &s).unwrap();
    let f = &map[&UnitId(17)];
    assert_eq!(f.reported_center, Point2::new(1400., 816.));
    assert_eq!(f.min, Point2::new(1392., 800.));
    assert_eq!(f.max, Point2::new(1424., 832.));
    assert!(f.valid_for(&s, UnitId(17)));
}
#[test]
fn hidden_foreign_cells_cannot_change_any_owned_output() {
    let (s, c, mut g) = fixture();
    let before = project(&c, &g, &s).unwrap();
    assert!(g.add_occupant(
        OccupantId(99),
        Some(1),
        [(87, 50), (88, 51), (1, 1), (140, 60)].map(|cell| (cell, CellLayers::MOVEMENT_ONLY))
    ));
    assert_eq!(before, project(&c, &g, &s).unwrap());
    let mut empty = s.clone();
    empty.units.clear();
    empty.profiles.clear();
    assert!(project(&c, &g, &empty).unwrap().is_empty());
}
#[test]
fn wrong_owner_missing_and_boundary_touching_anchors_are_unknown() {
    let (s, c, mut g) = fixture();
    g.remove_occupant(OccupantId(17));
    assert!(project(&c, &g, &s).unwrap().is_empty());
    g.add_occupant(
        OccupantId(17),
        Some(1),
        [((87, 50), CellLayers::MOVEMENT_ONLY)],
    );
    assert!(project(&c, &g, &s).unwrap().is_empty());
    g.remove_occupant(OccupantId(17));
    g.add_occupant(
        OccupantId(17),
        Some(0),
        [((85, 50), CellLayers::MOVEMENT_ONLY)],
    );
    assert!(project(&c, &g, &s).unwrap().is_empty());
}
#[test]
fn default_wire_remains_without_occupancy_and_invalid_fact_is_rejected() {
    let (mut s, c, g) = fixture();
    assert!(
        serde_json::to_value(&s)
            .unwrap()
            .get("own_static_occupancy")
            .is_none()
    );
    s.own_static_occupancy = project(&c, &g, &s).unwrap();
    assert!(s.validate().is_ok());
    s.own_static_occupancy
        .get_mut(&UnitId(17))
        .unwrap()
        .reported_center
        .x += 8.;
    assert!(s.validate().is_err());
}

#[test]
fn actual_native_same_cell_route_is_only_goal_despite_arbitrary_occupancy() {
    let (s, _, mut grid) = fixture();
    let fact = ach_minibar::observation::own_static_occupancy::route_grid(&grid, &s).unwrap();
    assert!(fact.valid_for(s.map_size));
    let mut cells = vec![];
    for row in 0..grid.rows() {
        for col in 0..grid.cols() {
            cells.push(((col, row), CellLayers::MOVEMENT_ONLY));
        }
    }
    assert!(grid.add_occupant(OccupantId(99), Some(1), cells));
    let map = fixtures::flat_map(3072., 1536.);
    let mut router = minibar::GridRouter::new();
    for x in [1424., 1432.2292, 1439.9999] {
        for z in [816., 825.13934, 831.99994] {
            let from = Point2::new(x, z);
            let goal = Point2::new(1439.9999, 825.13934);
            assert_eq!(fact.cell(from), fact.cell(goal));
            assert_eq!(fact.cell(from), grid.coord_to_cell(x, z));
            let route = router.find_route(
                &map,
                &grid,
                &minibar::RouteRequest::new(
                    minibar::Vec2::new(x, z),
                    minibar::Vec2::new(goal.x, goal.z),
                    "BOT",
                )
                .with_radius(15.5)
                .with_allow_partial(true),
            );
            assert_eq!(route.status, minibar::RouteStatus::AlreadyAtGoal);
            assert_eq!(route.waypoints, vec![minibar::Vec2::new(goal.x, goal.z)]);
            assert_eq!(route.nodes_expanded, 0);
        }
    }
    assert_ne!(
        fact.cell(Point2::new(1440., 825.13934)),
        fact.cell(Point2::new(1439.9999, 825.13934))
    );
}
#[test]
fn native_grid_default_unknown_and_extent_mismatch_refuse() {
    let (mut s, _, g) = fixture();
    assert!(s.own_route_grid.is_none());
    assert!(
        serde_json::to_value(&s)
            .unwrap()
            .get("own_route_grid")
            .is_none()
    );
    let fact = ach_minibar::observation::own_static_occupancy::route_grid(&g, &s).unwrap();
    s.own_route_grid = Some(fact);
    assert!(s.validate().is_ok());
    s.own_route_grid.as_mut().unwrap().cols += 1;
    assert!(s.validate().is_err());
}
