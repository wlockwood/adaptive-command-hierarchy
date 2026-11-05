//! Pure sensor geometry: no native World or hidden entity store.
use ach_core::*;
use ach_minibar::{
    fixtures,
    opening::{footprint_ground_los_witness, footprint_in_ground_los},
};
use minibar::{CompiledMap, MapSource, WorldCatalog};

fn fixture(ridge: bool) -> (ActorSnapshot, CompiledMap, WorldCatalog) {
    let mut heights = vec![vec![10.; 17]; 17];
    // Native hello height arrays are X-major.
    if ridge {
        heights[4].fill(200.);
    }
    let json = serde_json::json!({"map_name":"vacancy LOS","map_size":[1024,1024],"water_level":0,
        "terrain":{"heights":heights,"movement_classes":{"BOT":vec![vec![true;16];16]}},"metal_spots":[],"geothermal_spots":[]});
    let map = CompiledMap::compile(
        MapSource::from_hello_json(&json.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let mut def = fixtures::synthetic_unit("observer", 100.);
    def.strategic.sight_distance = Some(300.);
    def.strategic.sight_emit_height = 20.;
    let health = def.health;
    let catalog = WorldCatalog::new(vec![def]).unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 1024.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "observer".into(),
        position: Point2::new(100., 512.),
        health,
        max_health: health,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 30.,
    });
    s.own_sight_ranges.insert(UnitId(1), 300.);
    (s, map, catalog)
}

#[test]
fn current_own_ground_sight_covers_the_full_candidate_footprint() {
    let (s, m, c) = fixture(false);
    assert!(footprint_in_ground_los(&s, &m, &c, Point2::new(350., 512.), 16.).unwrap());
    assert_eq!(
        footprint_ground_los_witness(&s, &m, &c, Point2::new(350., 512.), 16.).unwrap(),
        Some(UnitId(1))
    );
    assert!(!footprint_in_ground_los(&s, &m, &c, Point2::new(390., 512.), 16.).unwrap());
}
#[test]
fn unknown_or_inactive_sight_is_not_vacancy_evidence() {
    let (mut s, m, c) = fixture(false);
    s.own_sight_ranges.clear();
    assert!(!footprint_in_ground_los(&s, &m, &c, Point2::new(200., 512.), 16.).unwrap());
    s.own_sight_ranges.insert(UnitId(1), 300.);
    s.units[0].active = false;
    assert!(!footprint_in_ground_los(&s, &m, &c, Point2::new(200., 512.), 16.).unwrap());
}
#[test]
fn high_ridge_blocks_sight_to_a_nearby_low_node() {
    let (s, m, c) = fixture(true);
    assert!(m.ground_height(270., 512.) > 100.);
    assert!(!footprint_in_ground_los(&s, &m, &c, Point2::new(350., 512.), 16.).unwrap());
}
#[test]
fn invalid_or_out_of_map_footprint_is_rejected() {
    let (s, m, c) = fixture(false);
    assert!(footprint_in_ground_los(&s, &m, &c, Point2::new(5., 5.), 16.).is_err());
    assert!(footprint_in_ground_los(&s, &m, &c, Point2::new(100., 512.), f32::NAN).is_err());
}
