use ach_core::{BotConfig, CombatExecution, HierarchyBot, StationOrdering, TravelPrediction};
use serde_json::json;

#[test]
fn legacy_config_omits_motion_options_and_explicit_defaults_round_trip_unchanged() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    assert_eq!(
        BotConfig::default().travel_prediction,
        TravelPrediction::Nominal
    );
    assert_eq!(
        BotConfig::default().station_ordering,
        StationOrdering::Stable
    );
    assert!(legacy.get("travel_prediction").is_none());
    assert!(legacy.get("station_ordering").is_none());
    let restored: BotConfig = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), legacy);
    let mut explicit = legacy.clone();
    explicit["travel_prediction"] = json!("nominal");
    explicit["station_ordering"] = json!("stable");
    let restored: BotConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), legacy);
}

#[test]
fn independent_motion_options_round_trip_and_change_configuration_bytes() {
    let mut encodings = std::collections::BTreeSet::new();
    for travel in ["nominal", "turn_aware"] {
        for ordering in ["stable", "approach"] {
            let mut value = serde_json::to_value(BotConfig::default()).unwrap();
            value["travel_prediction"] = json!(travel);
            value["station_ordering"] = json!(ordering);
            let config: BotConfig = serde_json::from_value(value).unwrap();
            assert!(HierarchyBot::new(config.clone()).is_ok());
            let mut synchronized = config.clone();
            synchronized.combat_execution = CombatExecution::Synchronized;
            assert!(HierarchyBot::new(synchronized).is_ok());
            let encoded = serde_json::to_vec(&config).unwrap();
            let restored: BotConfig = serde_json::from_slice(&encoded).unwrap();
            assert_eq!(serde_json::to_vec(&restored).unwrap(), encoded);
            assert!(encodings.insert(encoded));
        }
    }
    assert_eq!(encodings.len(), 4);
}

#[test]
fn historical_execution_rejects_each_nondefault_motion_option() {
    for (travel, ordering, valid) in [
        ("nominal", "stable", true),
        ("turn_aware", "stable", false),
        ("nominal", "approach", false),
        ("turn_aware", "approach", false),
    ] {
        let mut value = serde_json::to_value(BotConfig::default()).unwrap();
        value["combat_execution"] = serde_json::to_value(CombatExecution::Historical).unwrap();
        value["travel_prediction"] = json!(travel);
        value["station_ordering"] = json!(ordering);
        let config: BotConfig = serde_json::from_value(value).unwrap();
        assert_eq!(HierarchyBot::new(config).is_ok(), valid);
    }
}

#[test]
fn unknown_motion_option_names_are_rejected() {
    for (key, value) in [
        ("travel_prediction", "ground"),
        ("station_ordering", "nearest"),
    ] {
        let mut config = serde_json::to_value(BotConfig::default()).unwrap();
        config[key] = json!(value);
        let error = serde_json::from_value::<BotConfig>(config).unwrap_err();
        assert!(error.to_string().contains("unknown variant"));
    }
}

#[test]
fn line_is_explicit_legacy_bytes_omit_it_and_historical_rejects_it() {
    let legacy = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(legacy.get("travel_formation").is_none());
    let mut value = legacy.clone();
    value["travel_formation"] = json!("assigned");
    assert_eq!(
        serde_json::to_value(serde_json::from_value::<BotConfig>(value).unwrap()).unwrap(),
        legacy
    );
    let mut value = legacy;
    value["travel_formation"] = json!("line");
    let mut line = serde_json::from_value::<BotConfig>(value).unwrap();
    assert!(HierarchyBot::new(line.clone()).is_ok());
    line.combat_execution = CombatExecution::Historical;
    assert!(HierarchyBot::new(line).is_err());
}
