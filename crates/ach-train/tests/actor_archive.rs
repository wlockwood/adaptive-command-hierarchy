#[path = "support/research_config.rs"]
mod research_config;

use ach_core::{Tick, platoon_policy::PolicyTeacher};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{
    GradientAlgorithm, GradientTrainingConfig, resume_run, run_new,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture_root(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "ach-actor-archive-{label}-{}-{nonce}",
        std::process::id()
    ))
}

fn fixture(root: &Path, iterations: usize, archive_interval: Option<usize>) -> PathBuf {
    fs::create_dir_all(root).unwrap();
    for (name, seed) in [("train", 7), ("development", 11)] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            seed,
            max_ticks: 20,
            ..EpisodeConfig::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(12);
            bot.expires = Tick(20);
        }
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let config = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 1,
        seed: 19,
        hidden: 2,
        iterations,
        epochs: 2,
        batch_size: 16,
        learning_rate: 0.01,
        critic_learning_rate: 0.01,
        teacher: PolicyTeacher::Coordinated,
        ..GradientTrainingConfig::default()
    };
    let mut value = research_config::wire(&config);
    if let Some(interval) = archive_interval {
        value["actor_archive_interval"] = interval.into();
    }
    let path = root.join("gradient.json");
    fs::write(path.clone(), serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    path
}

fn archive_paths(output: &Path, iteration: usize) -> (PathBuf, PathBuf) {
    let stem = format!("iteration-{iteration:06}");
    let root = output.join("actor-archive");
    (
        root.join(format!("{stem}.json")),
        root.join(format!("{stem}.metadata.json")),
    )
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn history_without_timing(output: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(output.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut row: serde_json::Value = serde_json::from_str(line).unwrap();
            if let Some(object) = row.as_object_mut() {
                for key in [
                    "elapsed_seconds",
                    "episodes_per_second",
                    "ticks_per_second",
                    "eta_seconds",
                ] {
                    object.remove(key);
                }
            }
            row
        })
        .collect()
}

#[test]
fn omitted_and_zero_interval_preserve_default_serialized_behavior() {
    let root = fixture_root("default");
    let omitted_config = fixture(&root, 1, None);
    let explicit_config = root.join("gradient-zero.json");
    let mut explicit_value: serde_json::Value =
        serde_json::from_slice(&fs::read(&omitted_config).unwrap()).unwrap();
    explicit_value["actor_archive_interval"] = 0.into();
    fs::write(
        &explicit_config,
        serde_json::to_vec_pretty(&explicit_value).unwrap(),
    )
    .unwrap();
    let omitted = root.join("omitted-run");
    let explicit = root.join("explicit-run");
    run_new(&omitted_config, &omitted, None).unwrap();
    run_new(&explicit_config, &explicit, None).unwrap();

    let omitted_checkpoint = read_json(&omitted.join("checkpoint.json"));
    assert!(
        omitted_checkpoint["config"]
            .get("actor_archive_interval")
            .is_none()
    );
    let explicit_checkpoint = read_json(&explicit.join("checkpoint.json"));
    assert!(
        explicit_checkpoint["config"]
            .get("actor_archive_interval")
            .is_none()
    );
    for name in ["checkpoint.json", "report.json", "research-best-policy.json"] {
        assert_eq!(
            fs::read(omitted.join(name)).unwrap(),
            fs::read(explicit.join(name)).unwrap(),
            "default artifact {name} changed for an explicit zero interval"
        );
    }
    assert_eq!(
        history_without_timing(&omitted),
        history_without_timing(&explicit)
    );
    assert!(!omitted.join("actor-archive").exists());
    assert!(!explicit.join("actor-archive").exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn native_archives_cover_initial_interval_and_final_nonmultiple_actor() {
    let root = fixture_root("final-nonmultiple");
    let config = fixture(&root, 3, Some(2));
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let control_config = root.join("gradient-control.json");
    let mut control_value: serde_json::Value =
        serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    control_value["actor_archive_interval"] = 0.into();
    fs::write(
        &control_config,
        serde_json::to_vec_pretty(&control_value).unwrap(),
    )
    .unwrap();
    let control = root.join("control");
    run_new(&control_config, &control, None).unwrap();
    let archived_checkpoint = read_json(&output.join("checkpoint.json"));
    let control_checkpoint = read_json(&control.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "completed_episodes",
        "native_ticks",
        "completed_iterations",
        "best_iteration",
        "best_development_score",
    ] {
        assert_eq!(
            archived_checkpoint[key], control_checkpoint[key],
            "archiving changed {key}"
        );
    }
    assert_eq!(
        history_without_timing(&output),
        history_without_timing(&control)
    );

    for iteration in [0, 2, 3] {
        let (model_path, metadata_path) = archive_paths(&output, iteration);
        assert!(
            model_path.is_file(),
            "missing archive for iteration {iteration}"
        );
        assert!(
            metadata_path.is_file(),
            "missing metadata for iteration {iteration}"
        );
        let model_bytes = fs::read(&model_path).unwrap();
        let model: serde_json::Value = serde_json::from_slice(&model_bytes).unwrap();
        let metadata = read_json(&metadata_path);
        assert_eq!(metadata["iteration"], iteration);
        assert_eq!(
            metadata["policy_sha256"],
            minibar::learn::content_hash::sha256(&model_bytes)
        );
        assert_eq!(
            metadata["input_fingerprint"],
            read_json(&output.join("checkpoint.json"))["input_fingerprint"]
        );
        assert_eq!(
            metadata["build_identity"],
            read_json(&output.join("checkpoint.json"))["build_identity"]
        );
        assert_eq!(
            metadata["bundle_inputs"],
            read_json(&output.join("checkpoint.json"))["bundle_inputs"]
        );
        if iteration == 3 {
            assert_eq!(model, read_json(&output.join("checkpoint.json"))["actor"]);
        }
    }
    let report = read_json(&output.join("report.json"));
    assert_eq!(report["actor_archive"]["interval"], 2);
    assert_eq!(report["actor_archive"]["count"], 3);
    assert_eq!(report["actor_archive"]["latest_iteration"], 3);
    assert!(report["actor_archive"]["maximum_count"].as_u64().unwrap() >= 3);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn interval_boundary_split_resume_preserves_exact_actor_archive_sequence() {
    let root = fixture_root("resume-sequence");
    let config = fixture(&root, 4, Some(2));
    let split = root.join("split");
    let direct = root.join("direct");
    run_new(&config, &split, Some(2)).unwrap();
    resume_run(&split, 2).unwrap();
    run_new(&config, &direct, Some(4)).unwrap();

    for iteration in [0, 2, 4] {
        let (split_model, split_metadata) = archive_paths(&split, iteration);
        let (direct_model, direct_metadata) = archive_paths(&direct, iteration);
        assert_eq!(
            fs::read(split_model).unwrap(),
            fs::read(direct_model).unwrap()
        );
        assert_eq!(
            fs::read(split_metadata).unwrap(),
            fs::read(direct_metadata).unwrap()
        );
    }
    assert_eq!(
        read_json(&split.join("checkpoint.json"))["actor"],
        read_json(&direct.join("checkpoint.json"))["actor"]
    );
    assert_eq!(
        history_without_timing(&split),
        history_without_timing(&direct)
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn resume_rejects_a_corrupt_existing_archive_without_replacing_it() {
    let root = fixture_root("corrupt");
    let config = fixture(&root, 2, Some(2));
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let (_, metadata_path) = archive_paths(&output, 2);
    let corrupt = br#"{"iteration":2,"policy_sha256":"wrong"}"#;
    fs::write(&metadata_path, corrupt).unwrap();

    let error = resume_run(&output, 1).expect_err("corrupt archive metadata must block resume");
    assert!(error.contains("actor archive"), "unexpected error: {error}");
    assert_eq!(fs::read(metadata_path).unwrap(), corrupt);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn resume_rejects_a_valid_but_wrong_latest_policy_before_checkpoint_mutation() {
    let root = fixture_root("wrong-latest");
    let config = fixture(&root, 2, Some(2));
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let (model_path, metadata_path) = archive_paths(&output, 2);
    let original_model = fs::read(&model_path).unwrap();
    let mut other =
        ach_core::policy::DensePolicy::from_json(std::str::from_utf8(&original_model).unwrap())
            .unwrap();
    other.parameters[0] += 0.125;
    let wrong_model = other.to_json().unwrap().into_bytes();
    let mut metadata = read_json(&metadata_path);
    metadata["policy_sha256"] = minibar::learn::content_hash::sha256(&wrong_model).into();
    let wrong_metadata = serde_json::to_vec_pretty(&metadata).unwrap();
    fs::write(&model_path, &wrong_model).unwrap();
    fs::write(&metadata_path, &wrong_metadata).unwrap();
    let checkpoint_before = fs::read(output.join("checkpoint.json")).unwrap();

    let error = resume_run(&output, 1).expect_err("valid wrong latest actor must block resume");
    assert!(
        error.contains("committed checkpoint"),
        "unexpected error: {error}"
    );
    assert_eq!(
        fs::read(output.join("checkpoint.json")).unwrap(),
        checkpoint_before
    );
    assert_eq!(fs::read(&model_path).unwrap(), wrong_model);
    assert_eq!(fs::read(&metadata_path).unwrap(), wrong_metadata);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn resume_repairs_a_missing_latest_committed_snapshot_without_retraining_it() {
    let root = fixture_root("repair-latest");
    let config = fixture(&root, 3, Some(2));
    let output = root.join("run");
    run_new(&config, &output, Some(2)).unwrap();
    let (model_path, metadata_path) = archive_paths(&output, 2);
    let original_model = fs::read(&model_path).unwrap();
    let original_metadata = fs::read(&metadata_path).unwrap();
    fs::remove_file(&model_path).unwrap();

    resume_run(&output, 1).unwrap();
    assert_eq!(fs::read(&model_path).unwrap(), original_model);
    assert_eq!(fs::read(&metadata_path).unwrap(), original_metadata);
    assert!(archive_paths(&output, 3).0.is_file());
    let _ = fs::remove_dir_all(root);
}
