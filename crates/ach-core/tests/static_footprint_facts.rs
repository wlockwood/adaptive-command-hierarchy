//! Snapshot-level checks for ACH-1215 static-shape facts. Pure: no terrain service, no engine.
use ach_core::{static_footprint::StaticFootprint, terrain_choice_facts::measure_path_shapes, *};

#[test]
fn direct_shape_apis_refuse_invalid_deserialized_footprints_and_bodies() {
    use ach_core::static_footprint::*;
    let invalid: StaticFootprint = serde_json::from_str("{\"cells_x\":0,\"cells_z\":0}").unwrap();
    assert!(body_rect(Point2::default(), invalid, Orientation::UnionOfCardinals, 0.).is_none());
    let path = [Point2::new(10., 10.), Point2::new(20., 20.)];
    let inverted = Rect { min: Point2::new(100., 100.), max: Point2::new(50., 50.) };
    assert_eq!(evaluate_path(&path, 1., &[inverted], &[], None, 0, 0).clear, None);
    let bad_circle = CircleBody { center: Point2::new(100., 100.), radius: f32::NAN };
    assert_eq!(evaluate_path(&path, 1., &[], &[bad_circle], None, 0, 0).clear, None);
}

fn profile(role: UnitRole, radius: f32, footprint: Option<StaticFootprint>) -> UnitProfile {
    UnitProfile {
        name: "p".into(),
        health: 100.,
        cost: ResourceAmount::new(100., 100.),
        build_time: 1.,
        build_power: 0.,
        speed: if role == UnitRole::Combat { 60. } else { 0. },
        range: 0.,
        damage: 0.,
        role,
        build_options: vec![],
        combat: CombatProfile {
            radius,
            static_footprint: footprint,
            ..Default::default()
        },
    }
}
fn unit(id: u64, definition: &str, x: f32, z: f32, role: UnitRole, active: bool) -> OwnUnit {
    OwnUnit {
        id: UnitId(id),
        definition: definition.into(),
        position: Point2::new(x, z),
        health: 100.,
        max_health: 100.,
        active,
        role,
        range: 0.,
        speed: 0.,
    }
}
fn snapshot(lab_footprint: Option<StaticFootprint>) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 768.));
    s.units
        .push(unit(1, "mover", 160., 439., UnitRole::Combat, true));
    s.units
        .push(unit(2, "lab", 512., 384., UnitRole::Factory, true));
    s.profiles
        .insert("mover".into(), profile(UnitRole::Combat, 12., None));
    s.profiles
        .insert("lab".into(), profile(UnitRole::Factory, 42., lab_footprint));
    s
}
fn path(z: f32) -> Vec<Point2> {
    vec![Point2::new(160., z), Point2::new(864., z)]
}
fn armlab() -> Option<StaticFootprint> {
    StaticFootprint::from_catalog_cells(6, 6)
}

#[test]
fn the_armlab_corner_counterexample_is_blocked_where_the_circle_model_is_clear() {
    // Passing 55 units from the center: 42 + 12 = 54 < 55 (circle: clear), but the footprint edge is 48 away.
    let facts = measure_path_shapes(&snapshot(armlab()), UnitId(1), 12., &path(439.));
    assert_eq!(facts.rectangle_bodies, 1);
    assert_eq!(facts.clear, Some(false));
    assert_eq!(facts.circle_model_clear, Some(true));
    assert!(facts.circle_model_understates);
    let wide = measure_path_shapes(&snapshot(armlab()), UnitId(1), 12., &path(460.));
    assert_eq!(wide.clear, Some(true));
}

#[test]
fn a_structure_without_a_disclosed_footprint_is_unknown_never_clear() {
    let facts = measure_path_shapes(&snapshot(None), UnitId(1), 12., &path(600.));
    assert_eq!(facts.unknown_shape_bodies, 1);
    assert_eq!(facts.clear, None);
}

#[test]
fn an_inactive_mobile_frame_is_a_circle_and_an_active_mobile_unit_is_ignored() {
    let mut s = snapshot(armlab());
    s.units
        .push(unit(3, "mover", 500., 600., UnitRole::Combat, false));
    s.units
        .push(unit(4, "mover", 500., 600., UnitRole::Combat, true));
    let facts = measure_path_shapes(&s, UnitId(1), 12., &path(600.));
    assert_eq!(facts.circle_bodies, 1);
    assert_eq!(facts.clear, Some(false));
}

#[test]
fn a_contact_structure_is_expanded_by_its_legal_position_uncertainty() {
    let mut s = snapshot(armlab());
    s.units.retain(|u| u.id == UnitId(1));
    s.profiles.insert(
        "enemy-lab".into(),
        profile(UnitRole::Factory, 42., armlab()),
    );
    s.contacts.push(Contact {
        id: UnitId(9),
        position: Point2::new(512., 384.),
        identity: Some("enemy-lab".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let exact = measure_path_shapes(&s, UnitId(1), 12., &path(450.));
    assert_eq!(exact.clear, Some(true), "66 - 48 = 18 > 12");
    s.contacts[0].position_error = 10.;
    let uncertain = measure_path_shapes(&s, UnitId(1), 12., &path(450.));
    assert_eq!(
        uncertain.clear,
        Some(false),
        "8 < 12 once the identified contact is allowed to be 10 away"
    );
}

#[test]
fn legacy_profiles_omit_the_field_and_it_is_strict_when_present() {
    let wire = serde_json::to_string(&CombatProfile::default()).unwrap();
    assert!(!wire.contains("static_footprint"));
    let legacy: CombatProfile = serde_json::from_str("{\"radius\":42.0}").unwrap();
    assert_eq!(legacy.static_footprint, None);
    let with = CombatProfile {
        static_footprint: armlab(),
        ..Default::default()
    };
    let text = serde_json::to_string(&with).unwrap();
    assert!(text.contains("\"static_footprint\":{\"cells_x\":6,\"cells_z\":6}"));
    assert_eq!(serde_json::from_str::<CombatProfile>(&text).unwrap(), with);
    assert!(
        serde_json::from_str::<CombatProfile>(
            "{\"static_footprint\":{\"cells_x\":6,\"cells_z\":6,\"x\":1}}"
        )
        .is_err()
    );
}

#[test]
fn an_invalid_path_is_unavailable_not_clear() {
    let facts = measure_path_shapes(&snapshot(armlab()), UnitId(1), 12., &[Point2::new(0., 0.)]);
    assert_eq!(facts.clear, None);
}
