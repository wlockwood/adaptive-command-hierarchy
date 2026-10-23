use ach_core::*;

#[test]
fn own_sight_is_optional_and_only_accepts_finite_nonnegative_owned_facts() {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(512.0, 512.0));
    let legacy = serde_json::to_string(&s).unwrap();
    assert!(!legacy.contains("own_sight_ranges"));
    assert!(
        serde_json::from_str::<ActorSnapshot>(&legacy)
            .unwrap()
            .own_sight_ranges
            .is_empty()
    );
    s.own_sight_ranges.insert(UnitId(1), 200.0);
    assert_eq!(s.validate(), Err(CoreError::InvalidInput));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(10.0, 10.0),
        health: 10.0,
        max_health: 10.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
        speed: 1.0,
    });
    assert!(s.validate().is_ok());
    for invalid in [-1.0, f32::NAN, f32::INFINITY] {
        s.own_sight_ranges.insert(UnitId(1), invalid);
        assert_eq!(s.validate(), Err(CoreError::InvalidInput));
    }
    s.own_sight_ranges.insert(UnitId(1), 0.0);
    assert!(s.validate().is_ok());
}

#[test]
fn unknown_contact_is_not_a_unit_definition() {
    let mut view = ActorSnapshot::empty(0, Tick(0), Point2::new(512.0, 512.0));
    view.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(200.0, 100.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 96.0,
    });
    let copy: ActorSnapshot = serde_json::from_str(&serde_json::to_string(&view).unwrap()).unwrap();
    assert_eq!(copy.contacts[0].identity, None);
    assert_eq!(copy.contacts[0].health_fraction, None);
    assert!(copy.profile_for_contact(&copy.contacts[0]).is_none());
    assert!(copy.validate().is_ok());
}

#[test]
fn nonfinite_and_unknown_schema_rejected() {
    let mut view = ActorSnapshot::empty(0, Tick(0), Point2::new(512.0, 512.0));
    view.map_size.x = f32::NAN;
    assert!(view.validate().is_err());
    view.map_size.x = 512.0;
    view.schema_version = 7;
    assert_eq!(view.validate(), Err(CoreError::UnsupportedSchema));
}

#[test]
fn lost_contact_is_not_a_death() {
    let mut view = ActorSnapshot::empty(0, Tick(1), Point2::new(512.0, 512.0));
    view.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(100.0, 100.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Remembered,
        age_seconds: 1.0,
        position_error: 30.0,
    });
    assert!(!view.contacts[0].current());
    assert!(view.current_contacts().next().is_none());
}
