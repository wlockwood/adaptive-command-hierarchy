//! Capture-only config checks; no World or native episode is constructed.
use ach_minibar::{EpisodeConfig, PreparedEpisode};

#[test]
fn full_rate_replay_is_explicit_and_default_wire_stays_identical() {
    let baseline = serde_json::to_value(EpisodeConfig::default()).unwrap();
    assert!(baseline.get("replay_full_rate").is_none());
    let mut enabled_wire = baseline.clone();
    enabled_wire["replay_full_rate"] = true.into();
    let enabled: EpisodeConfig = serde_json::from_value(enabled_wire).unwrap();
    assert_eq!(
        serde_json::to_value(&enabled).unwrap()["replay_full_rate"],
        true
    );
    let mut explicit_false = baseline.clone();
    explicit_false["replay_full_rate"] = false.into();
    let default: EpisodeConfig = serde_json::from_value(explicit_false).unwrap();
    assert_eq!(serde_json::to_value(default).unwrap(), baseline);
}

#[test]
fn full_rate_capture_does_not_change_prepared_simulation_inputs() {
    let baseline = EpisodeConfig::default();
    let prepared = PreparedEpisode::new(&baseline).unwrap();
    let mut wire = serde_json::to_value(&baseline).unwrap();
    wire["replay_full_rate"] = true.into();
    let enabled: EpisodeConfig = serde_json::from_value(wire).unwrap();
    for side in 0..2 {
        assert_eq!(
            prepared.initial_combat_count(&baseline, side).unwrap(),
            prepared.initial_combat_count(&enabled, side).unwrap()
        );
    }
}
