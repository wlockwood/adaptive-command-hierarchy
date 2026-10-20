//! Illustrative synthetic fixtures; these are not BAR unit statistics.
use minibar::map::HelloMapOptions;
use minibar::{
    CompiledMap, MapSource, MovementDef, StrategicDef, UnitDef, WeaponDef, World, WorldCatalog,
    WorldConfig,
};
use std::sync::Arc;
pub fn synthetic_unit(name: &str, range: f32) -> UnitDef {
    UnitDef {
        name: name.into(),
        icon_type: None,
        health: 200.0,
        metal_cost: 40.0,
        energy_cost: 20.0,
        flight: None,
        strategic: StrategicDef {
            is_mobile: true,
            movement_class: Some("BOT".into()),
            build_time: 30.0,
            sight_distance: Some(700.0),
            radar_radius: Some(0.0),
            ..Default::default()
        },
        movement: MovementDef {
            max_speed: 50.0,
            acceleration: 200.0,
            braking: 200.0,
            turn_rate: 360.0,
            radius: 5.0,
            ..Default::default()
        },
        weapons: vec![WeaponDef {
            name: "fixture-gun".into(),
            range,
            damage: 40.0,
            reload: 0.5,
            hitscan: true,
            turret: true,
            ..Default::default()
        }],
    }
}
pub fn synthetic_factory() -> UnitDef {
    let mut d = synthetic_unit("fixture-factory", 0.0);
    d.health = 1000.0;
    d.weapons.clear();
    d.movement.max_speed = 0.0;
    d.strategic = StrategicDef {
        is_factory: true,
        is_building: true,
        is_builder: true,
        build_speed: 30.0,
        build_distance: 200.0,
        build_options: vec!["fixture-ranger".into()],
        footprint: [2, 2],
        sight_distance: Some(700.0),
        ..Default::default()
    };
    d
}
pub fn flat_map(width: f32, depth: f32) -> Arc<CompiledMap> {
    let value = serde_json::json!({"map_name":"ACH synthetic flat fixture","map_size":[width,depth],"water_level":0,"terrain":{"heights":[[0,0],[0,0]],"movement_classes":{"BOT":[[true,true],[true,true]]}},"metal_spots":[],"geothermal_spots":[]});
    Arc::new(
        CompiledMap::compile(
            MapSource::from_hello_json(&value.to_string(), HelloMapOptions::default())
                .expect("synthetic map"),
        )
        .expect("flat map compiles"),
    )
}
pub fn test_world() -> World {
    let catalog = Arc::new(
        WorldCatalog::new(vec![
            synthetic_unit("fixture-ranger", 100.0),
            synthetic_factory(),
        ])
        .unwrap(),
    );
    let config = WorldConfig {
        observation_policy: minibar::ObservationPolicy::Filtered {
            line_of_sight_range: 700.0,
            radar_range: 0.0,
            radar_position_resolution: 0.0,
            remember_last_seen: true,
        },
        ..Default::default()
    };
    let mut w = World::new(flat_map(1024.0, 512.0), catalog, config).unwrap();
    w.enable_combat(7, "BOT", 16.0).unwrap();
    w
}
