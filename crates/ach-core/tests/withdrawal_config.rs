use ach_core::*;

#[test]
fn withdrawal_approach_is_explicit_and_default_configuration_stays_compatible() {
    let config: BotConfig = serde_json::from_str(
        r#"{"withdrawal_approach":"direct","mission":"withdraw","platoon_policy":"coordinated"}"#,
    )
    .unwrap();
    assert!(HierarchyBot::new(config.clone()).is_ok());
    assert_eq!(
        serde_json::to_value(config).unwrap()["withdrawal_approach"],
        "direct"
    );
    let default: BotConfig = serde_json::from_str("{}").unwrap();
    assert!(
        serde_json::to_value(default)
            .unwrap()
            .get("withdrawal_approach")
            .is_none()
    );
    assert!(serde_json::from_str::<BotConfig>(r#"{"withdrawal_approach":"unknown"}"#).is_err());
}
