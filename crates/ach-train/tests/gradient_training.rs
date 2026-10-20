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
        "ach-gradient-{label}-{}-{nonce}",
        std::process::id()
    ))
}

fn fixture(root: &Path, iterations: usize, algorithm: GradientAlgorithm) -> PathBuf {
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
        algorithm,
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 1,
        seed: 19,
        hidden: 2,
        iterations,
        epochs: 3,
        batch_size: 16,
        learning_rate: 0.01,
        critic_learning_rate: 0.01,
        teacher: PolicyTeacher::Coordinated,
        ..GradientTrainingConfig::default()
    };
    let path = root.join("gradient.json");
    fs::write(path.clone(), serde_json::to_vec_pretty(&config).unwrap()).unwrap();
    path
}

fn without_timing(value: &mut serde_json::Value) {
    if let Some(object) = value.as_object_mut() {
        object.remove("elapsed_seconds");
        object.remove("episodes_per_second");
        object.remove("ticks_per_second");
        object.remove("eta_seconds");
    }
}

#[test]
fn imitation_native_training_reduces_cross_entropy_on_hidden_network() {
    let root = fixture_root("imitation");
    let config = fixture(&root, 2, GradientAlgorithm::Imitation);
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let rows: Vec<serde_json::Value> = fs::read_to_string(output.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows.len(), 2);
    assert!(
        rows[0]["imitation_loss_after"].as_f64().unwrap()
            < rows[0]["imitation_loss_before"].as_f64().unwrap()
    );
    let model = ach_core::policy::DensePolicy::from_json(
        &fs::read_to_string(output.join("best-policy.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(model.hidden, 2);
    assert!(model.parameters.iter().all(|value| value.is_finite()));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn ppo_native_updates_keep_actor_and_critic_finite() {
    let root = fixture_root("ppo");
    let config = fixture(&root, 2, GradientAlgorithm::Ppo);
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("checkpoint.json")).unwrap()).unwrap();
    for model in [&checkpoint["actor"], &checkpoint["critic"]] {
        assert!(
            model["parameters"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p.as_f64().unwrap().is_finite())
        );
    }
    assert_eq!(checkpoint["completed_iterations"], 2);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn fixed_seed_resume_matches_uninterrupted_actor_optimizer_and_history() {
    let root = fixture_root("resume");
    let config = fixture(&root, 2, GradientAlgorithm::Ppo);
    let resumed = root.join("resumed");
    let direct = root.join("direct");
    run_new(&config, &resumed, Some(1)).unwrap();
    resume_run(&resumed, 1).unwrap();
    run_new(&config, &direct, Some(2)).unwrap();
    let resumed_checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(resumed.join("checkpoint.json")).unwrap()).unwrap();
    let direct_checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(direct.join("checkpoint.json")).unwrap()).unwrap();
    assert_eq!(resumed_checkpoint["actor"], direct_checkpoint["actor"]);
    assert_eq!(resumed_checkpoint["critic"], direct_checkpoint["critic"]);
    assert_eq!(
        resumed_checkpoint["actor_optimizer"],
        direct_checkpoint["actor_optimizer"]
    );
    assert_eq!(
        resumed_checkpoint["critic_optimizer"],
        direct_checkpoint["critic_optimizer"]
    );
    assert_eq!(resumed_checkpoint["rng"], direct_checkpoint["rng"]);
    let read_history = |dir: &Path| -> Vec<serde_json::Value> {
        fs::read_to_string(dir.join("training.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let mut resumed_history = read_history(&resumed);
    let mut direct_history = read_history(&direct);
    for row in resumed_history.iter_mut().chain(direct_history.iter_mut()) {
        without_timing(row);
    }
    assert_eq!(resumed_history, direct_history);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn changed_scenario_input_blocks_resume() {
    let root = fixture_root("input-guard");
    let config = fixture(&root, 1, GradientAlgorithm::Imitation);
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let path = root.join("train.json");
    let mut bytes = fs::read(&path).unwrap();
    bytes.extend_from_slice(b"\n ");
    fs::write(path, bytes).unwrap();
    assert!(resume_run(&output, 1).is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn config_rejects_unknown_fields_and_out_of_range_optimizer_controls() {
    let root = fixture_root("config");
    fs::create_dir_all(&root).unwrap();
    let unknown = root.join("unknown.json");
    fs::write(&unknown, r#"{"schema_version":1,"unexpected":true}"#).unwrap();
    let output = root.join("unknown-run");
    assert!(run_new(&unknown, &output, None).is_err());
    assert!(!output.exists());

    let mut config = GradientTrainingConfig {
        train: vec!["missing-train.json".into()],
        development: vec!["missing-dev.json".into()],
        ..GradientTrainingConfig::default()
    };
    config.clip = 2.0;
    let invalid = root.join("invalid.json");
    fs::write(&invalid, serde_json::to_vec(&config).unwrap()).unwrap();
    assert!(run_new(&invalid, &root.join("invalid-run"), None).is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn scenario_training_flags_cannot_contaminate_development_selection() {
    let root = fixture_root("scenario-flags");
    let config = fixture(&root, 1, GradientAlgorithm::Imitation);
    let path = root.join("development.json");
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (flag, value) in [
        ("policy_trace", serde_json::json!(true)),
        ("policy_teacher_rollout", serde_json::json!(true)),
        ("policy_sampling", serde_json::json!({"seed":19})),
    ] {
        for side in [0, 1] {
            let mut scenario = original.clone();
            scenario["bots"][side][flag] = value.clone();
            fs::write(&path, serde_json::to_vec(&scenario).unwrap()).unwrap();
            let out = root.join(format!("run-{flag}-{side}"));
            let error = run_new(&config, &out, None)
                .expect_err("training-only scenario flags must be rejected");
            assert!(error.contains("training-only bot fields"), "{error}");
            assert!(!out.exists());
        }
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn resume_rejects_optimizer_state_with_wrong_parameter_dimensions() {
    let root = fixture_root("optimizer-guard");
    let config = fixture(&root, 1, GradientAlgorithm::Ppo);
    let output = root.join("run");
    run_new(&config, &output, None).unwrap();
    let checkpoint_path = output.join("checkpoint.json");
    let mut checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(&checkpoint_path).unwrap()).unwrap();
    checkpoint["actor_optimizer"]["first_moment"]
        .as_array_mut()
        .unwrap()
        .pop();
    fs::write(&checkpoint_path, serde_json::to_vec(&checkpoint).unwrap()).unwrap();
    assert!(resume_run(&output, 1).is_err());
    let _ = fs::remove_dir_all(root);
}
