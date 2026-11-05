//! Captured friendly contact geometry; no World or future-position oracle.
use super::*;
use crate::*;

fn fixture(stress: bool) -> (ActorSnapshot, FactoryReleaseLanes) {
    let (mut s, mut lanes) = super::tests::captured_release_fixture();
    s.units[0].position = if stress {
        Point2::new(938.99994, 735.97504)
    } else {
        Point2::new(947.99994, 736.)
    };
    s.profiles.get_mut("armpw").unwrap().combat.radius = if stress { 11. } else { 12. };
    let mut product = s.profiles["armpw"].clone();
    product.name = "released-product-frame".into();
    product.combat.radius = if stress { 11. } else { 15. };
    s.profiles.insert(product.name.clone(), product);
    s.units[2].definition = "released-product-frame".into();
    s.units[2].position = if stress {
        Point2::new(917., 736.0097)
    } else {
        Point2::new(921., 736.)
    };
    s.units[1].position = Point2::new(864., 736.);
    lanes.static_bodies.as_mut().unwrap().insert(
        UnitId(10),
        FactoryStaticBodyBounds {
            min: Point2::new(816., 688.),
            max: Point2::new(912., 784.),
        },
    );
    lanes.lanes[0].start = Point2::new(864., 736.);
    lanes.lanes[0].end = Point2::new(936., 736.);
    (s, lanes)
}
#[test]
fn release_lane_numeric_first_separating_edge_accepts_both_captured_contacts() {
    for stress in [false, true] {
        let (s, lanes) = fixture(stress);
        let origin = s.units[0].position;
        let goal = Point2::new(origin.x + 16., 800.);
        assert!(
            QuietStationGuard::new(&s, &lanes).allows_segment(UnitId(1), origin, goal),
            "native f32 tangency must permit an edge that never moves deeper and ends clear: stress={stress}"
        );
    }
}
#[test]
fn release_lane_numeric_does_not_allow_deeper_or_unfinished_escape() {
    let (s, lanes) = fixture(false);
    let origin = s.units[0].position;
    let guard = QuietStationGuard::new(&s, &lanes);
    assert!(!guard.allows_segment(UnitId(1), origin, Point2::new(947., 736.)));
    assert!(!guard.allows_segment(UnitId(1), origin, origin));
}
#[test]
fn release_lane_numeric_meaningful_overlap_and_reentry_remain_forbidden() {
    let (mut s, lanes) = fixture(false);
    s.units[0].position.x = 947.98;
    assert!(!QuietStationGuard::new(&s, &lanes).allows(UnitId(1), Point2::new(947.98, 800.)));
    let (s, lanes) = fixture(false);
    let origin = s.units[0].position;
    assert!(!QuietStationGuard::new(&s, &lanes).allows_segment(
        UnitId(1),
        Point2::new(origin.x, 800.),
        origin
    ));
    let (mut s, lanes) = fixture(false);
    s.units[0].position.x = 948.1;
    assert!(!QuietStationGuard::new(&s, &lanes).allows(UnitId(1), Point2::new(947.99994, 736.)));
}
#[test]
fn release_lane_numeric_static_body_and_enemy_contact_are_not_relaxed() {
    let (mut s, mut lanes) = fixture(false);
    s.units[2].role = UnitRole::Structure;
    s.profiles.get_mut("released-product-frame").unwrap().role = UnitRole::Structure;
    lanes.static_bodies.as_mut().unwrap().insert(
        UnitId(11),
        FactoryStaticBodyBounds {
            min: Point2::new(915., 730.),
            max: Point2::new(927., 742.),
        },
    );
    let goal = Point2::new(s.units[0].position.x, 800.);
    assert!(!QuietStationGuard::new(&s, &lanes).allows(UnitId(1), goal));
    let (mut s, lanes) = fixture(false);
    let product = s.units.pop().unwrap();
    s.contacts.push(Contact {
        id: product.id,
        identity: Some(product.definition),
        position: product.position,
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    assert!(!QuietStationGuard::new(&s, &lanes).allows(UnitId(1), goal));
}
