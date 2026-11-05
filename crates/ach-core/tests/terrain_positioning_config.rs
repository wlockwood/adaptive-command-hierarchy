use ach_core::{BotConfig, CombatExecution, HierarchyBot, PlatoonPolicy, TerrainPositioning};

#[test]
fn terrain_preference_is_explicit_and_preserves_default_serialization() {
    let default = BotConfig::default();
    assert!(default.terrain_positioning.is_off());
    assert!(
        serde_json::to_value(default)
            .unwrap()
            .get("terrain_positioning")
            .is_none()
    );
    let configured: BotConfig = serde_json::from_str(
        r#"{"terrain_positioning":"mobility_refuge","platoon_policy":"direct"}"#,
    )
    .unwrap();
    assert_eq!(
        configured.terrain_positioning,
        TerrainPositioning::MobilityRefuge
    );
    assert!(HierarchyBot::new(configured).is_ok());
    assert!(
        HierarchyBot::new(BotConfig {
            terrain_positioning: TerrainPositioning::MobilityRefuge,
            ..Default::default()
        })
        .is_err()
    );
    assert!(
        HierarchyBot::new(BotConfig {
            terrain_positioning: TerrainPositioning::MobilityRefuge,
            platoon_policy: PlatoonPolicy::Direct,
            combat_execution: CombatExecution::Historical,
            ..Default::default()
        })
        .is_err()
    );
}
