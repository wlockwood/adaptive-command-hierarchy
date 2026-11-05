//! Pure configuration and preparation checks; no native World is constructed.
use ach_core::Tick;
use ach_minibar::opening::{OpeningBuildStep, OpeningConfig, prepare_opening};

fn config() -> OpeningConfig {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion");
    let mut c: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-rolling.json")).unwrap()).unwrap();
    c.resolve_paths(&root);
    c
}

#[test]
fn omitted_gate_preserves_existing_step_wire() {
    let c = config();
    for side in &c.plans {
        for step in side {
            let wire = serde_json::to_value(step).unwrap();
            assert!(wire.get("not_before_tick").is_none());
            let restored: OpeningBuildStep = serde_json::from_value(wire.clone()).unwrap();
            assert_eq!(serde_json::to_value(restored).unwrap(), wire);
        }
    }
}

#[test]
fn absolute_release_is_before_at_and_after_gate() {
    let mut step = config().plans[0][0].clone();
    assert!(step.released_at(Tick(0)));
    step.not_before_tick = Some(180);
    assert!(!step.released_at(Tick(0)));
    assert!(!step.released_at(Tick(179)));
    assert!(step.released_at(Tick(180)));
    assert!(step.released_at(Tick(181)));
    assert!(step.released_at(Tick(u64::MAX)));
}

#[test]
fn invalid_absolute_gates_refuse_before_preparation() {
    for gate in [0, 9000, 9001, u64::MAX] {
        let mut c = config();
        c.max_ticks = 9000;
        c.plans[0][0].not_before_tick = Some(gate);
        assert!(c.validate().is_err(), "gate {gate} unexpectedly accepted");
        assert!(prepare_opening(&c).is_err());
    }
}

#[test]
fn horizon_boundary_and_noninteger_wire_are_explicit() {
    let mut c = config();
    c.plans[0][0].not_before_tick = Some(c.max_ticks - 1);
    c.validate().unwrap();
    let wire = serde_json::to_value(&c.plans[0][0]).unwrap();
    for invalid in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!("180")] {
        let mut changed = wire.clone();
        changed["not_before_tick"] = invalid;
        assert!(serde_json::from_value::<OpeningBuildStep>(changed).is_err());
    }
}

#[test]
fn gate_survives_actual_energy_bootstrap_and_preview() {
    let mut c = config();
    c.plans[0][0].not_before_tick = Some(180);
    let p = prepare_opening(&c).unwrap();
    let side = &p.preview().sides[0];
    assert_eq!(side.declared_jobs[0].not_before_tick, Some(180));
    assert_eq!(side.bootstrap_jobs[0].not_before_tick, Some(180));
    assert_eq!(side.host_jobs[0].not_before_tick, Some(180));
    assert_eq!(serde_json::to_value(&side.host_jobs[0]).unwrap()["not_before_tick"], 180);
    assert!(p.preview().sides[1].host_jobs.iter().all(|s| s.not_before_tick.is_none()));
}

#[test]
fn default_program_is_stable_and_gate_changes_plan_identity() {
    let c = config();
    let original = prepare_opening(&c).unwrap();
    assert_eq!(serde_json::to_value(original.preview()).unwrap(),
               serde_json::to_value(prepare_opening(&c).unwrap().preview()).unwrap());
    let mut gated = c.clone();
    gated.plans[0][0].not_before_tick = Some(180);
    let changed = prepare_opening(&gated).unwrap();
    assert_ne!(changed.preview().plan_sha256, original.preview().plan_sha256);
    assert_eq!(serde_json::to_value(&changed.preview().sides[1]).unwrap(),
               serde_json::to_value(&original.preview().sides[1]).unwrap());
    let mut normalized = changed.preview().sides[0].host_jobs.clone();
    normalized[0].not_before_tick = None;
    assert_eq!(serde_json::to_value(normalized).unwrap(),
               serde_json::to_value(&original.preview().sides[0].host_jobs).unwrap());
}

#[test]
fn full_rate_and_project_trace_are_explicit_opt_in_capture_capabilities() {
    let original = config();
    let mut wire = serde_json::to_value(&original).unwrap();
    assert!(wire.get("full_rate_replay").is_none());
    assert!(wire.get("capture_construction_trace").is_none());
    wire["capture_replay"] = true.into();
    wire["full_rate_replay"] = true.into();
    wire["capture_construction_trace"] = true.into();
    let enabled: OpeningConfig = serde_json::from_value(wire.clone()).unwrap();
    enabled.validate().unwrap();
    wire["capture_replay"] = false.into();
    let impossible: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(impossible.validate().is_err());
}
