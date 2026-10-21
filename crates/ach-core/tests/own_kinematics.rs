use ach_core::*;

#[test]
fn optional_owned_kinematics_preserve_legacy_shape_and_accept_signed_motion() {
    let mut snapshot = ActorSnapshot::empty(0, Tick(3), Point2::new(100.0, 100.0));
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(20.0, 30.0),
        health: 10.0,
        max_health: 10.0,
        active: true,
        role: UnitRole::Combat,
        range: 10.0,
        speed: 5.0,
    });
    let legacy = serde_json::to_value(&snapshot).unwrap();
    assert!(legacy.get("own_kinematics").is_none());
    let roundtrip: ActorSnapshot = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(roundtrip).unwrap(), legacy);
    let mut with_motion = legacy;
    with_motion["own_kinematics"] = serde_json::json!({"1": {
        "heading": 9.5, "realized_velocity": {"x": -17.0, "z": 12.0}
    }});
    let parsed = serde_json::from_value::<ActorSnapshot>(with_motion);
    assert!(
        parsed.is_ok(),
        "new own-only sidecar must be accepted: {parsed:?}"
    );
    parsed.unwrap().validate().unwrap();
}

#[test]
fn legacy_nonzero_combat_profile_serialization_retains_its_shape() {
    let old = serde_json::json!({"radius":12.0,"nominal_dps":20.0,"splash_radius":0.0,
        "turn_rate_degrees":60.0,"reverse_speed":0.0,"front_limited":true});
    let profile: CombatProfile = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(serde_json::to_value(profile).unwrap(), old);
    let mut new = old;
    new["acceleration"] = 24.543.into();
    new["braking"] = 90.0.into();
    new["turn_in_place"] = true.into();
    new["turn_in_place_angle_limit"] = 90.0.into();
    let parsed = serde_json::from_value::<CombatProfile>(new);
    assert!(
        parsed.is_ok(),
        "new catalog movement facts must be accepted: {parsed:?}"
    );
}

#[test]
fn motion_sidecar_rejects_foreign_ids_duplicate_own_ids_and_nonfinite_facts() {
    let mut view = ActorSnapshot::empty(0, Tick(1), Point2::new(100.0, 100.0));
    view.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(20.0, 30.0),
        health: 10.0,
        max_health: 10.0,
        active: true,
        role: UnitRole::Combat,
        range: 10.0,
        speed: 5.0,
    });
    let valid = OwnKinematics {
        heading: -25.0,
        realized_velocity: Some(Point2::new(-1000.0, 9999.0)),
    };
    view.own_kinematics.insert(UnitId(1), valid);
    view.validate().unwrap();
    view.own_kinematics.insert(UnitId(99), valid);
    assert_eq!(view.validate(), Err(CoreError::InvalidInput));
    view.own_kinematics.remove(&UnitId(99));
    view.units.push(view.units[0].clone());
    assert_eq!(view.validate(), Err(CoreError::InvalidInput));
    view.units.pop();
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        view.own_kinematics.insert(
            UnitId(1),
            OwnKinematics {
                heading: bad,
                ..valid
            },
        );
        assert_eq!(view.validate(), Err(CoreError::InvalidInput));
        for velocity in [Point2::new(bad, 0.0), Point2::new(0.0, bad)] {
            view.own_kinematics.insert(
                UnitId(1),
                OwnKinematics {
                    realized_velocity: Some(velocity),
                    ..valid
                },
            );
            assert_eq!(view.validate(), Err(CoreError::InvalidInput));
        }
    }
}

#[test]
fn movement_catalog_facts_require_finite_nonnegative_rates_and_angle() {
    let base: UnitProfile = serde_json::from_value(serde_json::json!({"name":"own","health":10.0,
        "cost":{"metal":0.0,"energy":0.0},"build_time":0.0,"build_power":0.0,"speed":5.0,
        "range":10.0,"damage":1.0,"role":"combat","build_options":[]}))
    .unwrap();
    for field in ["acceleration", "braking", "turn_in_place_angle_limit"] {
        for bad in [-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut profile = base.clone();
            match field {
                "acceleration" => profile.combat.acceleration = bad,
                "braking" => profile.combat.braking = bad,
                "turn_in_place_angle_limit" => profile.combat.turn_in_place_angle_limit = bad,
                _ => unreachable!(),
            }
            let mut view = ActorSnapshot::empty(0, Tick(0), Point2::new(100.0, 100.0));
            view.profiles.insert("own".into(), profile);
            assert_eq!(
                view.validate(),
                Err(CoreError::InvalidInput),
                "{field} {bad}"
            );
        }
    }
}

#[test]
fn ground_movement_is_explicit_and_defaults_to_unknown_in_legacy_profiles() {
    let legacy: CombatProfile = serde_json::from_value(serde_json::json!({"radius":12.0})).unwrap();
    assert!(!legacy.ground_movement);
    assert!(
        serde_json::to_value(legacy)
            .unwrap()
            .get("ground_movement")
            .is_none()
    );
    let tagged =
        serde_json::from_value::<CombatProfile>(serde_json::json!({"ground_movement":true}));
    assert!(
        tagged.is_ok(),
        "known ground eligibility must be accepted: {tagged:?}"
    );
    assert_eq!(
        serde_json::to_value(tagged.unwrap()).unwrap()["ground_movement"],
        true
    );
}
