use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::{TrainingConfig, resume_run, run_new_research as run_new};
use minibar::learn::es::EsState;
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture_dir() -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ach-train-smoke-{}-{nonce}", std::process::id()))
}

fn make_fixture(root: &std::path::Path) -> PathBuf {
    fs::create_dir_all(root).unwrap();
    for (name, seed) in [("train", 7), ("development", 11)] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            seed,
            max_ticks: 30,
            ..EpisodeConfig::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(20);
            bot.expires = Tick(30);
        }
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let config = TrainingConfig {
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        population: 2,
        workers: 2,
        generations: 1,
        ..TrainingConfig::default()
    };
    let path = root.join("training.json");
    fs::write(path.clone(), serde_json::to_vec_pretty(&config).unwrap()).unwrap();
    path
}

#[test]
fn one_generation_train_resume_matches_uninterrupted_es_state() {
    let root = fixture_dir();
    let config = make_fixture(&root);
    let resumed = root.join("resumed");
    let direct = root.join("direct");

    run_new(&config, &resumed, Some(1)).unwrap();
    let train_path = root.join("train.json");
    let original_train = fs::read(&train_path).unwrap();
    let mut changed_train = original_train.clone();
    changed_train.extend_from_slice(b"\n ");
    fs::write(&train_path, changed_train).unwrap();
    assert!(resume_run(&resumed, 1).is_err());
    fs::write(&train_path, original_train).unwrap();
    resume_run(&resumed, 1).unwrap();
    run_new(&config, &direct, Some(2)).unwrap();

    let resumed_json: serde_json::Value =
        serde_json::from_slice(&fs::read(resumed.join("checkpoint.json")).unwrap()).unwrap();
    let direct_json: serde_json::Value =
        serde_json::from_slice(&fs::read(direct.join("checkpoint.json")).unwrap()).unwrap();
    let resumed_state: EsState = serde_json::from_value(resumed_json["es"].clone()).unwrap();
    let direct_state: EsState = serde_json::from_value(direct_json["es"].clone()).unwrap();
    assert_eq!(resumed_state, direct_state);
    assert_eq!(resumed_state.generation, 2);
    assert_eq!(
        platoon_policy::validate_model(
            &ach_core::policy::DensePolicy::from_json(
                &fs::read_to_string(resumed.join("research-best-policy.json")).unwrap()
            )
            .unwrap()
        ),
        Ok(())
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(resumed.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["promotion_status"], "research_only_unqualified");
    assert!(report["best_scripted_baseline"].is_object());
    assert!(report["bundle_inputs"].as_array().unwrap().len() >= 2);
    let checkpoint_path = resumed.join("checkpoint.json");
    let original_checkpoint = fs::read(&checkpoint_path).unwrap();
    let mut different_runtime: serde_json::Value =
        serde_json::from_slice(&original_checkpoint).unwrap();
    different_runtime["build_identity"] =
        serde_json::json!({"ach":"different-runtime","minibar":"different-physics"});
    fs::write(
        &checkpoint_path,
        serde_json::to_vec(&different_runtime).unwrap(),
    )
    .unwrap();
    assert!(
        resume_run(&resumed, 1).is_err(),
        "resuming across a changed runtime/physics bundle must be refused"
    );
    fs::write(&checkpoint_path, original_checkpoint).unwrap();
    let _ = fs::remove_dir_all(root);
}
