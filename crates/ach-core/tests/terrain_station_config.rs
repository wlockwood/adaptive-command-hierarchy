use ach_core::{
    terrain_positioning::TerrainPositioning, terrain_station_capture::TerrainStationChoice, *,
};
#[test]
fn station_choice_is_omitted_by_default_and_requires_supported_positioning() {
    let value = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(value.get("terrain_station_choice").is_none());
    for mode in [TerrainStationChoice::Default, TerrainStationChoice::Station] {
        let config = BotConfig {
            platoon_policy: PlatoonPolicy::Direct,
            terrain_station_choice: mode,
            ..Default::default()
        };
        assert!(matches!(
            HierarchyBot::new(config.clone()),
            Err(CoreError::InvalidInput)
        ));
        assert!(
            HierarchyBot::new(BotConfig {
                terrain_positioning: TerrainPositioning::MobilityRefuge,
                ..config
            })
            .is_ok()
        );
    }
}
