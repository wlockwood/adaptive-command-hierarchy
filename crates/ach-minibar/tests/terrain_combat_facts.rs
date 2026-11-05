use ach_core::{ActorSnapshot, CombatProfile, Point2, Tick};
use ach_minibar::{fixtures::synthetic_unit, from_observation, profile};
use minibar::{ObservationVisibility, Vec2, placement::BuildFacing};

fn cannon(damage: f32) -> minibar::WeaponDef {
    minibar::WeaponDef {
        name: "ballistic primary".into(),
        weapon_type: "Cannon".into(),
        damage,
        reload: 1.0,
        range: 500.0,
        projectile_speed: 400.0,
        projectile_gravity: 120.0,
        high_trajectory: true,
        hitscan: false,
        tracks: false,
        ..Default::default()
    }
}

fn flags(d: &minibar::UnitDef) -> (bool, bool) {
    let json = serde_json::to_value(profile(d).combat).unwrap();
    (
        json["primary_ballistic"].as_bool().unwrap_or(false),
        json["primary_high_trajectory"].as_bool().unwrap_or(false),
    )
}

#[test]
fn strongest_damaging_mount_supplies_ballistic_and_high_arc_facts() {
    let mut d = synthetic_unit("mixed mounts", 500.0);
    let mut laser = d.weapons[0].clone();
    laser.weapon_type = "BeamLaser".into();
    laser.damage = 10.0;
    laser.reload = 1.0;
    d.weapons = vec![laser.clone(), cannon(50.0)];
    assert_eq!(flags(&d), (true, true));
    d.weapons[1].weapon_type = "cAnNoN".into();
    assert_eq!(flags(&d), (true, true));
    d.weapons[1].weapon_type = "Cannon".into();

    d.weapons[1].high_trajectory = false;
    assert_eq!(flags(&d), (true, false));
    // A high-damage-per-shot shell is auxiliary when the laser has greater DPS.
    laser.damage = 6.0;
    laser.reload = 0.1;
    d.weapons = vec![cannon(50.0), laser];
    assert_eq!(flags(&d), (false, false));

    for mutate in [0, 1, 2, 3] {
        let mut w = cannon(50.0);
        match mutate {
            0 => w.tracks = true,
            1 => w.hitscan = true,
            2 => w.projectile_gravity = 0.0,
            _ => w.weapon_type = "MissileLauncher".into(),
        }
        d.weapons = vec![w];
        assert_eq!(flags(&d), (false, false));
    }
    d.weapons = vec![cannon(0.0)];
    assert_eq!(flags(&d), (false, false));
}

#[test]
fn frozen_bar_catalog_distinguishes_artillery_tank_and_laser() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-formation-curriculum/inputs/catalog.json");
    let catalog = minibar::catalog::load_catalog(&path).unwrap();
    assert_eq!(flags(&catalog.units["armart"]), (true, true));
    assert_eq!(flags(&catalog.units["armflash"]), (true, false));
    assert_eq!(flags(&catalog.units["armwar"]), (false, false));
}

#[test]
fn known_classes_follow_disclosed_definitions_without_resolving_radar_identity() {
    let mut world = ach_minibar::fixtures::test_world();
    let ranger = world.catalog.id("fixture-ranger").unwrap();
    let factory = world.catalog.id("fixture-factory").unwrap();
    let own = world
        .spawn_active(0, factory, Vec2::new(100.0, 100.0), BuildFacing::East)
        .unwrap();
    let enemy = world
        .spawn_active(1, ranger, Vec2::new(400.0, 100.0), BuildFacing::West)
        .unwrap();
    let mut observation = world.observation(0).unwrap();
    // A build option is legally known even without a live owned instance.
    let mut own_only = observation.clone();
    own_only.entities.retain(|entity| entity.id == own);
    let snapshot = from_observation(&world, &own_only).unwrap();
    let json = serde_json::to_value(snapshot).unwrap();
    assert_eq!(json["known_movement_classes"]["fixture-ranger"], "BOT");
    assert!(
        json["own_movement_classes"]
            .get(own.to_raw().to_string())
            .is_none()
    );

    // Remove the factory (and its build options) from this legal observation,
    // then make the existing enemy an anonymous radar contact.
    observation.entities.retain(|entity| entity.id != own);
    let contact = observation
        .entities
        .iter_mut()
        .find(|e| e.id == enemy)
        .unwrap();
    contact.definition = None;
    contact.health_fraction = None;
    contact.visibility = ObservationVisibility::Radar;
    let snapshot = from_observation(&world, &observation).unwrap();
    let json = serde_json::to_value(snapshot).unwrap();
    assert!(json.get("known_movement_classes").is_none());
    assert!(json["profiles"].as_object().unwrap().is_empty());

    observation.entities[0].definition = Some("fixture-ranger".into());
    observation.entities[0].visibility = ObservationVisibility::LineOfSight;
    let json = serde_json::to_value(from_observation(&world, &observation).unwrap()).unwrap();
    assert_eq!(json["known_movement_classes"]["fixture-ranger"], "BOT");
}

#[test]
fn legacy_snapshots_and_profiles_keep_absent_facts_absent() {
    let legacy =
        serde_json::to_value(ActorSnapshot::empty(0, Tick(0), Point2::new(10.0, 10.0))).unwrap();
    let decoded: ActorSnapshot = serde_json::from_value(legacy.clone()).unwrap();
    decoded.validate().unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), legacy);
    let combat: CombatProfile = serde_json::from_value(serde_json::json!({})).unwrap();
    let json = serde_json::to_value(combat).unwrap();
    assert!(json.get("primary_ballistic").is_none());
    assert!(json.get("primary_high_trajectory").is_none());
}

#[test]
fn known_movement_class_requires_a_known_profile_and_nonempty_class() {
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(10.0, 10.0));
    let ranger = profile(&synthetic_unit("ranger", 100.0));
    snapshot.profiles.insert("ranger".into(), ranger);
    let mut json = serde_json::to_value(snapshot).unwrap();
    json["known_movement_classes"] = serde_json::json!({"ranger": "BOT"});
    let valid: ActorSnapshot = serde_json::from_value(json.clone()).unwrap();
    valid.validate().unwrap();
    for invalid in [
        serde_json::json!({"ranger": " "}),
        serde_json::json!({"unknown": "BOT"}),
    ] {
        json["known_movement_classes"] = invalid;
        let snapshot: ActorSnapshot = serde_json::from_value(json.clone()).unwrap();
        assert!(snapshot.validate().is_err());
    }
}
