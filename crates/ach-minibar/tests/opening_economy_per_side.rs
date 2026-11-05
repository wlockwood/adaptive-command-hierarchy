//! Pure config/preparation isolation; no World, native episode or training.
use ach_minibar::opening::{OpeningConfig, prepare_opening};
use serde_json::{Value, json};

fn legacy() -> OpeningConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config.continued_production = false;
    config
}

fn scoped(risk: bool) -> OpeningConfig {
    let config = legacy();
    let mut wire = serde_json::to_value(&config).unwrap();
    let mut economy = wire["adaptive_economy"].take();
    economy["risk_priced_continuation"] = risk.into();
    wire["adaptive_economy_per_side"] = json!([economy, null]);
    serde_json::from_value(wire).expect("per-side economy is an explicit optional wire contract")
}

#[test]
fn absent_per_side_config_preserves_legacy_wire_and_preview_exactly() {
    let config = legacy();
    let wire = serde_json::to_value(&config).unwrap();
    assert!(wire.get("adaptive_economy_per_side").is_none());
    let mut explicit = wire.clone();
    explicit["adaptive_economy_per_side"] = Value::Null;
    let decoded: OpeningConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(serde_json::to_value(&decoded).unwrap(), wire);
    assert_eq!(
        serde_json::to_value(prepare_opening(&config).unwrap().preview()).unwrap(),
        serde_json::to_value(prepare_opening(&decoded).unwrap().preview()).unwrap()
    );
}

#[test]
fn mixed_sides_prepare_candidate_rolling_but_keep_the_scripted_opponent_program() {
    let adaptive = legacy();
    let mut fixed = adaptive.clone();
    fixed.adaptive_economy = None;
    let selected = scoped(true);
    let a = prepare_opening(&adaptive).unwrap();
    let f = prepare_opening(&fixed).unwrap();
    let p = prepare_opening(&selected).unwrap();
    assert_eq!(
        serde_json::to_value(&p.preview().sides[0].host_jobs).unwrap(),
        serde_json::to_value(&a.preview().sides[0].host_jobs).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&p.preview().sides[1].host_jobs).unwrap(),
        serde_json::to_value(&f.preview().sides[1].host_jobs).unwrap()
    );
    for stage in ["factory_egress", "rolling_bootstrap"] {
        let own = p.preview().sides[0]
            .stages
            .iter()
            .find(|s| s.stage == stage)
            .unwrap();
        let foe = p.preview().sides[1]
            .stages
            .iter()
            .find(|s| s.stage == stage)
            .unwrap();
        assert_eq!(
            foe.before_sha256, foe.after_sha256,
            "fixed opponent must not receive {stage}"
        );
        if stage == "rolling_bootstrap" {
            assert_ne!(own.before_sha256, own.after_sha256);
        }
    }
}

#[test]
fn candidate_risk_off_on_changes_no_fixed_opponent_config_or_prepared_jobs() {
    let off = scoped(false);
    let on = scoped(true);
    let mut off_wire = serde_json::to_value(&off).unwrap();
    let mut on_wire = serde_json::to_value(&on).unwrap();
    assert_eq!(off_wire["adaptive_economy_per_side"][1], Value::Null);
    assert_eq!(on_wire["adaptive_economy_per_side"][1], Value::Null);
    off_wire["adaptive_economy_per_side"][0]
        .as_object_mut()
        .unwrap()
        .remove("risk_priced_continuation");
    on_wire["adaptive_economy_per_side"][0]
        .as_object_mut()
        .unwrap()
        .remove("risk_priced_continuation");
    assert_eq!(off_wire, on_wire, "only side0 risk flag may differ");
    let a = prepare_opening(&off).unwrap();
    let b = prepare_opening(&on).unwrap();
    assert_eq!(
        serde_json::to_value(&a.preview().sides[1]).unwrap(),
        serde_json::to_value(&b.preview().sides[1]).unwrap()
    );
}

#[test]
fn competing_global_scope_and_unscoped_investment_are_explicitly_rejected() {
    let mut wire = serde_json::to_value(&scoped(true)).unwrap();
    wire["adaptive_economy"] = serde_json::to_value(legacy().adaptive_economy).unwrap();
    let config: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(
        config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("mutually exclusive")
    );
    let mut wire = serde_json::to_value(&scoped(true)).unwrap();
    wire["investment_policy"] = json!({"behavior":"greedy","seed":3});
    let config: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(
        config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("per-side")
    );
}

#[test]
fn every_enabled_side_is_validated_and_requires_builder_work_and_operations() {
    for side in 0..2 {
        let mut wire = serde_json::to_value(&scoped(true)).unwrap();
        if side == 1 {
            wire["adaptive_economy_per_side"][1] = wire["adaptive_economy_per_side"][0].take();
        }
        wire["adaptive_economy_per_side"][side]["interval_ticks"] = 0.into();
        let config: OpeningConfig = serde_json::from_value(wire).unwrap();
        assert!(config.validate().is_err());
    }
    for required in ["builder_work", "operations"] {
        let mut wire = serde_json::to_value(&scoped(true)).unwrap();
        wire[required] = false.into();
        let config: OpeningConfig = serde_json::from_value(wire).unwrap();
        assert!(config.validate().is_err());
    }
}

#[test]
fn scoped_mode_cannot_keep_a_global_incremental_extractor_planner() {
    let mut wire = serde_json::to_value(&scoped(true)).unwrap();
    wire["builder_scheduling"]["incremental_extractors"] =
        json!({"max_additional":1,"max_one_way_seconds":15.0,"min_seconds_after_completion":30.0});
    let config: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(
        config
            .validate()
            .unwrap_err()
            .to_string()
            .contains("incremental")
    );
}

#[test]
fn helper_resolves_each_explicit_side_without_global_fallback_or_invalid_side() {
    let global = legacy();
    assert!(global.economy_for(0).is_some() && global.economy_for(1).is_some());
    assert!(global.economy_for(2).is_none());
    let selected = scoped(true);
    assert!(selected.economy_for(0).unwrap().risk_priced_continuation);
    assert!(selected.economy_for(1).is_none());
    let mut reversed = selected.clone();
    reversed
        .adaptive_economy_per_side
        .as_mut()
        .unwrap()
        .swap(0, 1);
    assert!(reversed.economy_for(0).is_none());
    assert!(reversed.economy_for(1).unwrap().risk_priced_continuation);
    reversed.adaptive_economy_per_side = Some([None, None]);
    assert!(reversed.economy_for(0).is_none() && reversed.economy_for(1).is_none());
    reversed.validate().unwrap();
}

#[test]
fn per_side_wire_has_exact_two_optional_entries_and_keeps_strict_unknown_field_rejection() {
    let wire = serde_json::to_value(scoped(true)).unwrap();
    for malformed in [
        json!([null]),
        json!([null, null, null]),
        json!(true),
        json!({"0":null,"1":null}),
    ] {
        let mut bad = wire.clone();
        bad["adaptive_economy_per_side"] = malformed;
        assert!(serde_json::from_value::<OpeningConfig>(bad).is_err());
    }
    let mut bad = wire.clone();
    bad["adaptive_economy_per_side"][0]["unknown_side_policy"] = true.into();
    assert!(serde_json::from_value::<OpeningConfig>(bad).is_err());
    let mut bad = wire;
    bad["unknown_opening_policy"] = true.into();
    assert!(serde_json::from_value::<OpeningConfig>(bad).is_err());
}
