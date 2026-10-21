use ach_core::*;

fn legacy_profile() -> serde_json::Value {
    serde_json::json!({"name":"unknown", "health":100.0, "cost":{"metal":1.0,"energy":0.0},
        "build_time":0.0,"build_power":0.0,"speed":1.0,"range":10.0,"damage":1.0,
        "role":"combat","build_options":[]})
}

#[test]
fn old_profiles_round_trip_without_inventing_combat_facts() {
    let old = legacy_profile();
    let profile: UnitProfile = serde_json::from_value(old.clone()).unwrap();
    assert_eq!(profile.combat, CombatProfile::default());
    assert_eq!(serde_json::to_value(profile).unwrap(), old);
}

#[test]
fn each_numeric_combat_fact_must_be_finite_and_nonnegative() {
    for field in [
        "radius",
        "nominal_dps",
        "splash_radius",
        "turn_rate_degrees",
        "reverse_speed",
    ] {
        for bad in [-1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut profile: UnitProfile = serde_json::from_value(legacy_profile()).unwrap();
            match field {
                "radius" => profile.combat.radius = bad,
                "nominal_dps" => profile.combat.nominal_dps = bad,
                "splash_radius" => profile.combat.splash_radius = bad,
                "turn_rate_degrees" => profile.combat.turn_rate_degrees = bad,
                "reverse_speed" => profile.combat.reverse_speed = bad,
                _ => unreachable!(),
            }
            let mut view = ActorSnapshot::empty(0, Tick(0), Point2::new(100.0, 100.0));
            view.profiles.insert(profile.name.clone(), profile);
            assert_eq!(
                view.validate(),
                Err(CoreError::InvalidInput),
                "{field}: {bad}"
            );
        }
    }
}

#[test]
fn partial_combat_facts_default_and_nondefault_facts_round_trip() {
    let mut value = legacy_profile();
    value["combat"] = serde_json::json!({"radius":12.0,"front_limited":true});
    let profile: UnitProfile = serde_json::from_value(value).unwrap();
    assert_eq!(profile.combat.radius, 12.0);
    assert_eq!(profile.combat.nominal_dps, 0.0);
    assert!(profile.combat.front_limited);
    let round_trip: UnitProfile =
        serde_json::from_value(serde_json::to_value(&profile).unwrap()).unwrap();
    assert_eq!(round_trip, profile);
}
