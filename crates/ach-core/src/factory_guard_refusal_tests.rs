//! Diagnose the actual first guard failure; never run a second route/predicate.
use super::*;
use crate::*;

fn frame(identity: Option<&str>) -> (ActorSnapshot, FactoryReleaseLanes) {
    let (mut s, lanes) = super::tests::captured_release_fixture();
    let mut p = s.profiles["armpw"].clone();
    p.name = "far-contact".into();
    p.damage = 10.;
    p.range = 50.;
    s.profiles.insert(p.name.clone(), p);
    s.contacts.push(Contact {
        id: UnitId(999), position: Point2::new(4000., 4000.),
        identity: identity.map(str::to_string), health_fraction: None,
        visibility: Visibility::Radar, age_seconds: 0., position_error: 16.,
    });
    (s, lanes)
}
fn check(s: &ActorSnapshot, lanes: &FactoryReleaseLanes) -> (bool, Option<QuietGuardRefusal>) {
    QuietStationGuard::new(s, lanes).inspect_segment(
        UnitId(1), s.own(UnitId(1)).unwrap().position, Point2::new(2901., 3400.))
}
#[test]
fn unknown_contact_refusal_is_actual_and_distinct_from_proved_no_route() {
    let (s, lanes) = frame(None);
    assert_eq!(check(&s, &lanes), (false, Some(QuietGuardRefusal::UnknownContact(UnitId(999)))));
    let (s, lanes) = frame(Some("far-contact"));
    assert_eq!(check(&s, &lanes), (true, None));
}
#[test]
fn unsupported_height_threat_is_reported_without_inventing_a_flat_range() {
    let (mut s, lanes) = frame(Some("far-contact"));
    s.profiles.get_mut("far-contact").unwrap().combat.range_envelope = Some(
        crate::range_envelope::PrimaryRangeEnvelope {
            version: 1, ballistic: false, nominal_range: 50., mount_height: 0.,
            height_mod: 1., cylinder_targeting: 0., projectile_speed: 0.,
            projectile_gravity: 0., height_boost_factor: -1.,
        });
    assert_eq!(check(&s, &lanes), (false, Some(QuietGuardRefusal::HeightDependentContact(UnitId(999)))));
}
#[test]
fn an_earlier_physical_blocker_is_not_relabelled_as_unknown_contact() {
    let (s, mut lanes) = frame(None);
    lanes.public_map_rectangles.as_mut().unwrap().push(FactoryStaticBodyBounds {
        min: Point2::new(2897., 3380.), max: Point2::new(2905., 3388.),
    });
    assert_eq!(check(&s, &lanes), (false, None));
}
