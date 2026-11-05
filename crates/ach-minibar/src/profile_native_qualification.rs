//! Explicitly gated native qualification of observe-only stage profiling.
//! Ordinary test runs never construct a World from this module.
use super::*;

#[test]
#[ignore = "requires a new finite ACH_PROFILE_QUALIFICATION contract and receipt path"]
fn profiling_preserves_every_native_state_action_and_decision() {
    let manifest = std::path::PathBuf::from(
        std::env::var_os("ACH_PROFILE_QUALIFICATION").expect("explicit native contract required"),
    );
    let receipt = std::path::PathBuf::from(
        std::env::var_os("ACH_PROFILE_QUALIFICATION_RECEIPT").expect("new receipt path required"),
    );
    assert!(
        !receipt.exists(),
        "qualification receipts are never overwritten"
    );
    let legacy = EpisodeConfig::default();
    let mut coordinated = legacy.clone();
    coordinated.name = "profile-coordinated-qualification".into();
    for bot in &mut coordinated.bots {
        bot.platoon_policy = ach_core::PlatoonPolicy::Coordinated;
        bot.combat_execution = ach_core::CombatExecution::Coordinated;
    }
    let mut rows = Vec::new();
    for (name, config) in [("legacy", legacy), ("coordinated", coordinated)] {
        let identity = serde_json::to_value(&config).unwrap();
        let prepared = PreparedEpisode::new(&config).unwrap();
        crate::opening::register_manifest_call(
            &manifest,
            "D",
            &format!("profile-{name}-off"),
            config.max_ticks,
            false,
        )
        .unwrap();
        let plain = run_prepared(&config, &prepared, true, false, false).unwrap();
        crate::opening::register_manifest_call(
            &manifest,
            "D",
            &format!("profile-{name}-on"),
            config.max_ticks,
            false,
        )
        .unwrap();
        let profiled = run_prepared(&config, &prepared, true, false, true).unwrap();
        let a = plain.full.as_ref().unwrap();
        let b = profiled.full.as_ref().unwrap();
        let states_equal = a.state_hashes == b.state_hashes;
        let actions_equal =
            serde_json::to_value(&a.actions).unwrap() == serde_json::to_value(&b.actions).unwrap();
        let decisions_equal = serde_json::to_value(&a.decisions).unwrap()
            == serde_json::to_value(&b.decisions).unwrap();
        let summary_equal = a.summary == b.summary;
        let config_equal = identity == serde_json::to_value(&config).unwrap();
        rows.push(serde_json::json!({
            "case": name, "states_equal": states_equal, "actions_equal": actions_equal,
            "decisions_equal": decisions_equal, "summary_equal": summary_equal,
            "config_equal": config_equal, "ticks": a.summary.ticks,
            "state_samples": a.state_hashes.len(), "action_count": a.actions.len(),
            "decision_count": a.decisions.len(), "final_state_hash": plain.final_state_hash,
            "profiled_final_state_hash": profiled.final_state_hash,
            "plain_controller_stages": plain.profile.controller_stages,
            "profiled_controller_stages": profiled.profile.controller_stages,
        }));
        std::fs::write(&receipt, serde_json::to_vec_pretty(&serde_json::json!({
            "format": "ach-native-profile-equivalence", "schema_version": 1,
            "qualification_manifest": manifest, "native_calls": rows.len() * 2,
            "scope": "Two finite synthetic native cases; semantic equivalence, not dense-map performance or tactical benefit",
            "cases": rows,
        })).unwrap()).unwrap();
        assert!(
            states_equal && actions_equal && decisions_equal && summary_equal && config_equal,
            "profile changed native semantics for {name}"
        );
        assert_eq!(plain.final_state_hash, profiled.final_state_hash);
        assert!(plain.profile.controller_stages.is_none());
        assert!(profiled.profile.controller_stages.is_some());
    }
}
