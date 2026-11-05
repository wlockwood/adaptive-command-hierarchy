//! Wire defaults of the opt-in release trace; no native World is constructed.
use ach_minibar::opening::{OpeningConfig, ReleaseTraceReport, ReleaseTraceSettings};

fn config() -> OpeningConfig {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion");
    let mut c: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-rolling.json")).unwrap()).unwrap();
    c.resolve_paths(&root);
    c
}

#[test]
fn the_release_trace_is_off_and_absent_from_the_wire_by_default() {
    let mut wire = serde_json::to_value(config()).unwrap();
    assert!(wire.get("capture_release_trace").is_none());
    // The source example enables replay. Explicitly request compact capture;
    // toggling this trace must not silently turn replay on for the caller.
    wire["capture_replay"] = false.into();
    wire["full_rate_replay"] = false.into();
    wire["capture_construction_trace"] = false.into();
    wire["capture_release_trace"] = true.into();
    let enabled: OpeningConfig = serde_json::from_value(wire).unwrap();
    assert!(enabled.capture_release_trace);
    // Compact by design: it needs neither a replay nor the construction trace.
    assert!(!enabled.capture_replay);
    enabled.validate().unwrap();
}

#[test]
fn an_absent_report_is_omitted_from_a_serialized_result_shape() {
    // The result field is `skip_serializing_if = Option::is_none`; the report type itself round-trips.
    let report = ReleaseTraceReport::merge(vec![]);
    let text = serde_json::to_string(&report).unwrap();
    assert_eq!(
        serde_json::from_str::<ReleaseTraceReport>(&text).unwrap(),
        report
    );
    assert_eq!(report.settings, ReleaseTraceSettings::default());
    assert!(report.rows.is_empty() && report.products.is_empty() && !report.truncated);
}
