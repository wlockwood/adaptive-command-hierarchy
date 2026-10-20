use ach_core::*;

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
