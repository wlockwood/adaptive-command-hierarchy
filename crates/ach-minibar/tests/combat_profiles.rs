use ach_core::Point2;
use ach_minibar::{
    EpisodeConfig, SpawnConfig, actor_snapshot, build_world, fixtures::synthetic_unit, profile,
};
use std::path::Path;

#[test]
fn nominal_weapon_facts_include_bursts_projectiles_and_restricted_primary_mount() {
    let mut unit = synthetic_unit("arbitrary-name", 400.0);
    unit.movement.radius = 17.0;
    unit.movement.turn_rate = 83.0;
    unit.movement.reverse_speed = 12.0;
    unit.weapons[0].damage = 10.0;
    unit.weapons[0].burst = 3;
    unit.weapons[0].projectiles = 2;
    unit.weapons[0].reload = 2.0;
    unit.weapons[0].area_of_effect = 37.5;
    let facts = profile(&unit).combat;
    assert_eq!(
        (facts.radius, facts.turn_rate_degrees, facts.reverse_speed),
        (17.0, 83.0, 12.0)
    );
    assert_eq!(facts.nominal_dps, 30.0);
    assert_eq!(facts.splash_radius, 37.5);
    assert!(!facts.front_limited);
    unit.weapons[0].turret = false;
    assert!(profile(&unit).combat.front_limited);
    unit.weapons[0].turret = true;
    unit.weapons[0].max_angle_difference = Some(120.0);
    assert!(profile(&unit).combat.front_limited);
    unit.weapons[0].max_angle_difference = Some(360.0);
    assert!(!profile(&unit).combat.front_limited);
    unit.weapons[0].turret_yaw_limit_degrees = Some(90.0);
    assert!(profile(&unit).combat.front_limited);
    unit.weapons[0].turret_yaw_limit_degrees = None;
    unit.weapons[0].reload = 0.0;
    assert_eq!(profile(&unit).combat.nominal_dps, 0.0);
}

#[test]
fn five_bar_profiles_retain_actual_physical_and_weapon_facts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-platoon-curriculum");
    let scenario = root.join("training/raid-open-road.json");
    let mut config: EpisodeConfig =
        serde_json::from_slice(&std::fs::read(&scenario).unwrap()).unwrap();
    config.catalog_path = config
        .catalog_path
        .map(|p| scenario.parent().unwrap().join(p));
    config.map_path = config.map_path.map(|p| scenario.parent().unwrap().join(p));
    config.mission_targets = [None, None];
    config.spawns = ["armpw", "armflash", "armrock", "armwar", "armart"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| SpawnConfig {
            name: None,
            side: 0,
            definition: name.into(),
            position: Point2::new(150.0 + i as f32 * 180.0, 300.0),
            health_fraction: 1.0,
        })
        .collect();
    config.spawns.push(SpawnConfig {
        name: None,
        side: 1,
        definition: "armpw".into(),
        position: Point2::new(2500.0, 1000.0),
        health_fraction: 1.0,
    });
    let world = build_world(&config).unwrap();
    let snapshot = actor_snapshot(&world, 0).unwrap();
    for name in ["armpw", "armflash", "armrock", "armwar", "armart"] {
        let def = world.catalog.get(world.catalog.id(name).unwrap()).unwrap();
        let observed = &snapshot.profiles[name];
        assert_eq!(observed.combat.radius, def.movement.radius, "{name}");
        assert_eq!(
            observed.combat.turn_rate_degrees, def.movement.turn_rate,
            "{name}"
        );
        assert_eq!(
            observed.combat.reverse_speed, def.movement.reverse_speed,
            "{name}"
        );
        assert_eq!(
            observed.combat.nominal_dps,
            def.weapons.iter().map(|w| w.paper_dps()).sum::<f32>(),
            "{name}"
        );
        assert!(
            observed.combat.radius > 0.0 && observed.combat.nominal_dps > 0.0,
            "{name}"
        );
    }
    let artillery = &snapshot.profiles["armart"];
    let pawn = &snapshot.profiles["armpw"];
    assert_eq!(artillery.combat.splash_radius, 37.5);
    assert!((artillery.combat.nominal_dps - 182.0 / 4.3).abs() < 1e-4);
    assert!(artillery.range > pawn.range);
    assert_ne!(artillery.combat.nominal_dps, pawn.combat.nominal_dps);
}
