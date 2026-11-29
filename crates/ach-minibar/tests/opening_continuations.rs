use ach_minibar::opening::{MultiwaveConfig, OpeningBuildStep, OpeningConfig, prepare_opening};
use std::path::Path;

fn config() -> OpeningConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config.schema_version = 2;
    config.max_ticks = 18_000;
    config
}

fn constructor(config: &OpeningConfig) -> OpeningBuildStep {
    let mut job = config.plans[0]
        .iter()
        .find(|job| job.definition == "armck")
        .unwrap()
        .clone();
    job.not_before_tick = Some(6000);
    job.after = Some(vec![]);
    job
}

#[test]
fn continuation_is_appended_after_augmentation_and_keeps_bootstrap_byte_identical() {
    let mut config = config();
    let original = prepare_opening(&config).unwrap();
    let job = constructor(&config);
    config.multiwave = Some(MultiwaveConfig {
        continuations: [vec![job.clone()], vec![]],
        ..Default::default()
    });
    let prepared = prepare_opening(&config).unwrap();
    let baseline = &original.preview().sides[0];
    let with_continuation = &prepared.preview().sides[0];
    for (expected, actual) in [
        (&baseline.declared_jobs, &with_continuation.declared_jobs),
        (&baseline.bootstrap_jobs, &with_continuation.bootstrap_jobs),
    ] {
        assert_eq!(
            serde_json::to_vec(expected).unwrap(),
            serde_json::to_vec(actual).unwrap()
        );
    }
    assert_eq!(
        baseline.required_initial_jobs,
        with_continuation.required_initial_jobs
    );
    let (unaffected, continuation) = with_continuation
        .host_jobs
        .split_at(baseline.host_jobs.len());
    assert_eq!(
        serde_json::to_vec(unaffected).unwrap(),
        serde_json::to_vec(&baseline.host_jobs).unwrap()
    );
    assert_eq!(continuation.len(), 1);
    assert_eq!(
        serde_json::to_vec(&continuation[0]).unwrap(),
        serde_json::to_vec(&job).unwrap()
    );
    assert!(!continuation[0].released_at(ach_core::Tick(5999)));
    assert!(continuation[0].released_at(ach_core::Tick(6000)));
}

#[test]
fn continuations_require_wave_two_release_explicit_independence_and_a_valid_host_queue() {
    let mut config = config();
    let base = constructor(&config);
    for (gate, after) in [
        (None, Some(vec![])),
        (Some(5999), Some(vec![])),
        (Some(12000), Some(vec![])),
        (Some(6000), None),
        (Some(6000), Some(vec![0])),
    ] {
        let mut job = base.clone();
        job.not_before_tick = gate;
        job.after = after;
        config.multiwave = Some(MultiwaveConfig {
            continuations: [vec![job], vec![]],
            ..Default::default()
        });
        assert!(config.validate().is_err());
    }
    config.multiwave = Some(MultiwaveConfig {
        continuations: [vec![base.clone(); 64], vec![]],
        ..Default::default()
    });
    assert!(prepare_opening(&config).is_err());

    let mut missing = base;
    missing.producer_definition = Some("unknown-factory".into());
    config.multiwave.as_mut().unwrap().continuations[0] = vec![missing];
    assert!(prepare_opening(&config).is_err());
}

#[test]
fn a_continuation_cannot_make_a_bootstrap_producer_reachable() {
    let mut config = config();
    config.adaptive_economy = None;
    config.adaptive_energy = None;
    config.continued_production = false;
    let job = constructor(&config);
    let mut factory = config.plans[0]
        .iter()
        .find(|job| job.definition == "armlab")
        .unwrap()
        .clone();
    factory.after = Some(vec![]);
    let mut extractor = config.plans[0]
        .iter()
        .find(|job| job.definition == "armmex")
        .unwrap()
        .clone();
    extractor.producer_definition = Some("armck".into());
    extractor.after = Some(vec![]);
    config.plans[0] = vec![factory, extractor];
    config.multiwave = Some(MultiwaveConfig {
        continuations: [vec![job], vec![]],
        ..Default::default()
    });
    assert!(
        prepare_opening(&config)
            .err()
            .unwrap()
            .to_string()
            .contains("no reachable producer or dependency")
    );
}
