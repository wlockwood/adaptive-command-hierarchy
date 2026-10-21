use ach_minibar::{actor_snapshot, fixtures::test_world, from_observation, profile};
use minibar::{ObservationVisibility, Vec2, placement::BuildFacing};

#[test]
fn own_heading_is_supplemented_without_exporting_visible_or_hidden_enemy_motion() {
    let mut world = test_world();
    let definition = world.catalog.id("fixture-ranger").unwrap();
    let own = world
        .spawn_active(0, definition, Vec2::new(200.0, 200.0), BuildFacing::East)
        .unwrap();
    let seen = world
        .spawn_active(1, definition, Vec2::new(500.0, 200.0), BuildFacing::West)
        .unwrap();
    let hidden = world
        .spawn_active(1, definition, Vec2::new(1000.0, 100.0), BuildFacing::West)
        .unwrap();
    world.entities.get_mut(own).unwrap().heading = 2.4;
    // Enemy truth is intentionally unusable; it must never enter this sidecar.
    world.entities.get_mut(seen).unwrap().heading = f32::NAN;
    world.entities.get_mut(hidden).unwrap().heading = f32::NAN;
    let snapshot = actor_snapshot(&world, 0).unwrap();
    let encoded = serde_json::to_value(snapshot).unwrap();
    let motion = encoded["own_kinematics"]
        .as_object()
        .expect("owned heading supplement");
    assert_eq!(motion.len(), 1);
    let own_motion = &motion[&own.to_raw().to_string()];
    assert!((own_motion["heading"].as_f64().unwrap() - 2.4).abs() < 1.0e-6);
    assert!(
        own_motion
            .get("realized_velocity")
            .is_none_or(|v| v.is_null())
    );
    assert!(!motion.contains_key(&seen.to_raw().to_string()));
    assert!(!motion.contains_key(&hidden.to_raw().to_string()));

    let mut forged = world.observation(0).unwrap();
    forged
        .entities
        .iter_mut()
        .find(|e| e.id == seen)
        .unwrap()
        .visibility = ObservationVisibility::Own;
    assert!(
        from_observation(&world, &forged).is_err(),
        "visibility alone must not bypass owner gate"
    );
}

#[test]
fn movement_profile_facts_map_catalog_units_without_changing_their_values() {
    let mut definition = ach_minibar::fixtures::synthetic_unit("movement", 100.0);
    definition.movement.acceleration = 12.5;
    definition.movement.braking = 44.0;
    definition.movement.turn_in_place = false;
    definition.movement.turn_in_place_angle_limit = 53.0;
    let facts = profile(&definition).combat;
    assert_eq!(
        (
            facts.acceleration,
            facts.braking,
            facts.turn_in_place,
            facts.turn_in_place_angle_limit
        ),
        (12.5, 44.0, false, 53.0)
    );

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-formation-curriculum/inputs/catalog.json");
    let catalog = minibar::catalog::load_catalog(&path).unwrap();
    for name in ["armpw", "armflash", "armrock", "armwar", "armart"] {
        let definition = &catalog.units[name];
        let facts = profile(definition).combat;
        assert_eq!(
            (
                facts.acceleration,
                facts.braking,
                facts.turn_in_place,
                facts.turn_in_place_angle_limit
            ),
            (
                definition.movement.acceleration,
                definition.movement.braking,
                definition.movement.turn_in_place,
                definition.movement.turn_in_place_angle_limit
            ),
            "{name}"
        );
    }
    let artillery = profile(&catalog.units["armart"]).combat;
    assert!((artillery.acceleration - 24.543).abs() < 0.001);
    assert_eq!(
        (
            artillery.braking,
            artillery.turn_in_place,
            artillery.turn_in_place_angle_limit
        ),
        (90.0, true, 90.0)
    );
}

#[test]
fn aircraft_keeps_movement_facts_but_is_not_eligible_for_ground_forecasting() {
    let mut definition = ach_minibar::fixtures::synthetic_unit("flight", 100.0);
    let ground = profile(&definition).combat;
    assert_eq!(
        serde_json::to_value(ground).unwrap()["ground_movement"],
        true
    );
    for hover in [false, true] {
        definition.flight = Some(minibar::model::FlightDef {
            cruise_altitude: 80.0,
            minimum_speed: 20.0,
            attack_run: false,
            hover,
            turn_radius: None,
        });
        let air = profile(&definition).combat;
        assert!(!air.ground_movement);
        assert!(
            serde_json::to_value(air)
                .unwrap()
                .get("ground_movement")
                .is_none()
        );
        assert_eq!(
            (
                air.acceleration,
                air.braking,
                air.turn_rate_degrees,
                air.reverse_speed
            ),
            (
                ground.acceleration,
                ground.braking,
                ground.turn_rate_degrees,
                ground.reverse_speed
            )
        );
    }
}
