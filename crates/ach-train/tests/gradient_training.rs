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
    fs::write(path.clone(), serde_json::to_vec_pretty(&research_config::wire(&config)).unwrap()).unwrap();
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
fn gradient_seed_overrides_omit_empty_and_reject_malformed_maps() {
    let legacy: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
    let encoded = serde_json::to_value(&legacy).unwrap();
    assert!(encoded.get("scenario_seed_overrides").is_none());
    let empty: GradientTrainingConfig =
        serde_json::from_str(r#"{"scenario_seed_overrides":{}}"#).unwrap();
    assert_eq!(
        serde_json::to_vec(&legacy).unwrap(),
        serde_json::to_vec(&empty).unwrap()
    );
    for raw in [
        r#"{"scenario_seed_overrides":{"train.json":[7],"train.json":[9]}}"#,
        r#"{"scenario_seed_overrides":{"train.json":"7"}}"#,
        r#"{"scenario_seed_overrides":null}"#,
    ] {
        assert!(serde_json::from_str::<GradientTrainingConfig>(raw).is_err());
    }
}

#[cfg(windows)]
#[test]
fn gradient_seed_overrides_reject_canonical_case_aliases_before_output() {
    let root = fixture_root("override-canonical-alias");
    let path = fixture(&root, 1, GradientAlgorithm::Ppo);
    let mut config: GradientTrainingConfig =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    // Lexically distinct entries address the same existing file on Windows.
    config.train.push("TRAIN.json".into());
    config.scenario_seed_overrides = [
        ("train.json".into(), vec![17]),
        ("TRAIN.json".into(), vec![19]),
    ]
    .into();
    fs::write(&path, serde_json::to_vec(&research_config::wire(&config)).unwrap()).unwrap();
    let output = root.join("run");
    let error = run_new(&path, &output, None).unwrap_err();
    assert!(error.contains("duplicate canonical"), "{error}");
    assert!(!output.exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn gradient_seed_overrides_reject_invalid_or_aliased_cases_before_output() {
    let root = fixture_root("override-validation");
    let path = fixture(&root, 1, GradientAlgorithm::Ppo);
    let original: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for (index, overrides) in [
        serde_json::json!({"train.json": []}),
        serde_json::json!({"train.json": [7, 7]}),
        serde_json::json!({"unknown.json": [7]}),
        serde_json::json!({"train.json": [7], "./train.json": [9]}),
        serde_json::json!({"train.json": [7], "folder/../train.json": [9]}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut config = original.clone();
        config["scenario_seed_overrides"] = overrides;
        fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        let output = root.join(format!("invalid-{index}"));
        assert!(run_new(&path, &output, None).is_err());
        assert!(!output.exists());
    }
    let _ = fs::remove_dir_all(root);
}

fn exact_seed_fixture(root: &Path, algorithm: GradientAlgorithm) -> PathBuf {
    let path = fixture(root, 2, algorithm);
    fs::copy(root.join("train.json"), root.join("train-second.json")).unwrap();
    fs::copy(
        root.join("development.json"),
        root.join("development-second.json"),
    )
    .unwrap();
    let mut config: GradientTrainingConfig =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    config.train.push("train-second.json".into());
    config.development.push("development-second.json".into());
    config.seeds = vec![701, 702];
    config.development_seeds = vec![801, 802];
    config.scenario_seed_overrides = [
        ("train.json".into(), vec![23, 17, 29]),
        ("train-second.json".into(), vec![31]),
        ("development.json".into(), vec![41, 43, 47]),
    ]
    .into();
    config.diagnostics = true;
    if algorithm == GradientAlgorithm::Ppo {
        let model = ach_core::platoon_policy::new_model(config.hidden).unwrap();
        fs::write(root.join("initial-policy.json"), model.to_json().unwrap()).unwrap();
        config.initial_policy = Some("initial-policy.json".into());
        config.gamma = 1.0;
        config.gae_lambda = 1.0;
        config.actor_advantage_baseline =
            ach_train::gradient_training::ActorAdvantageBaseline::InitialReference;
    }
    fs::write(&path, serde_json::to_vec(&research_config::wire(&config)).unwrap()).unwrap();
    path
}

fn read_checkpoint(output: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(output.join("checkpoint.json")).unwrap()).unwrap()
}

fn read_exact_history(output: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(output.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut row = serde_json::from_str(line).unwrap();
            without_timing(&mut row);
            row
        })
        .collect()
}

#[test]
fn exact_seed_lists_align_rollouts_reference_counts_and_split_resume() {
    for algorithm in [GradientAlgorithm::Ppo, GradientAlgorithm::Imitation] {
        let root = fixture_root(&format!("exact-{algorithm:?}"));
        let path = exact_seed_fixture(&root, algorithm);
        let split = root.join("split");
        let direct = root.join("direct");
        run_new(&path, &split, Some(1)).unwrap();
        resume_run(&split, 1).unwrap();
        run_new(&path, &direct, Some(2)).unwrap();
        let actual = read_checkpoint(&split);
        assert_eq!(actual, read_checkpoint(&direct));
        assert_eq!(read_exact_history(&split), read_exact_history(&direct));
        // Six fixed development baselines (5 each), initial dev (5), initial
        // train (4), two updates (4 train + 5 dev), and PPO's frozen rows (4).
        let reference_count = if algorithm == GradientAlgorithm::Ppo {
            4
        } else {
            0
        };
        assert_eq!(actual["completed_episodes"], 57 + reference_count);
        for baseline in actual["baselines"].as_array().unwrap() {
            assert_eq!(baseline["stats"]["episodes"], 5);
        }
        let expected_seeds = vec![23, 17, 29, 31];
        for row in read_exact_history(&direct) {
            assert_eq!(row["train_episodes"], 4);
            assert_eq!(row["development_episodes"], 5);
            let episodes = row["diagnostics"]["training_episodes"].as_array().unwrap();
            assert_eq!(
                episodes
                    .iter()
                    .map(|e| e["seed"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
                expected_seeds
            );
            if algorithm == GradientAlgorithm::Ppo {
                for (episode, reference) in episodes
                    .iter()
                    .zip(actual["initial_reference"]["rows"].as_array().unwrap())
                {
                    assert_eq!(episode["initial_reference_score"], reference["score"]);
                }
            }
        }
        if algorithm == GradientAlgorithm::Ppo {
            let rows = actual["initial_reference"]["rows"].as_array().unwrap();
            assert_eq!(
                rows.iter()
                    .map(|r| r["seed"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
                expected_seeds
            );
            assert_eq!(
                rows.iter()
                    .map(|r| r["case_index"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
                vec![0, 0, 0, 1]
            );
            assert_eq!(actual["initial_reference"]["episodes"], 4);
        }
        assert!(
            actual["config"]["scenario_seed_overrides"]
                .as_object()
                .unwrap()
                .keys()
                .all(|key| Path::new(key).is_absolute())
        );
        // Seed order is part of the exact input contract, even at equal counts.
        let mut changed = actual.clone();
        let key = changed["config"]["scenario_seed_overrides"]
            .as_object()
            .unwrap()
            .keys()
            .find(|key| key.ends_with("train.json"))
            .unwrap()
            .clone();
        changed["config"]["scenario_seed_overrides"][&key] = serde_json::json!([17, 23, 29]);
        fs::write(
            split.join("checkpoint.json"),
            serde_json::to_vec(&changed).unwrap(),
        )
        .unwrap();
        assert!(
            resume_run(&split, 1)
                .unwrap_err()
                .contains("inputs or optimizer config changed")
        );
        assert_eq!(read_exact_history(&split).len(), 2);
        // Scenario bytes also remain guarded for an exact-seed run.
        fs::write(
            split.join("checkpoint.json"),
            serde_json::to_vec(&actual).unwrap(),
        )
        .unwrap();
        let scenario = root.join("train.json");
        let mut bytes = fs::read(&scenario).unwrap();
        bytes.push(b' ');
        fs::write(scenario, bytes).unwrap();
        assert!(resume_run(&split, 1).is_err());
        let _ = fs::remove_dir_all(root);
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
        &fs::read_to_string(output.join("research-best-policy.json")).unwrap(),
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
    fs::write(&invalid, serde_json::to_vec(&research_config::wire(&config)).unwrap()).unwrap();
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

#[test]
fn ppo_diagnostics_observe_sampled_training_without_changing_two_updates() {
    let root = fixture_root("ppo-observer");
    let config = fixture(&root, 2, GradientAlgorithm::Ppo);
    let off = root.join("off");
    run_new(&config, &off, Some(1)).unwrap();
    let first: serde_json::Value =
        serde_json::from_slice(&fs::read(off.join("checkpoint.json")).unwrap()).unwrap();
    resume_run(&off, 1).unwrap();
    let off_checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(off.join("checkpoint.json")).unwrap()).unwrap();
    let mut enabled: serde_json::Value =
        serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    enabled["diagnostics"] = true.into();
    let enabled_config = root.join("enabled.json");
    fs::write(&enabled_config, serde_json::to_vec(&enabled).unwrap()).unwrap();
    let on = root.join("on");
    run_new(&enabled_config, &on, None).unwrap();
    let on_checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(on.join("checkpoint.json")).unwrap()).unwrap();
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "best_actor",
        "best_iteration",
        "best_development_score",
        "completed_iterations",
        "completed_episodes",
        "native_ticks",
    ] {
        assert_eq!(
            off_checkpoint[key], on_checkpoint[key],
            "observer changed {key}"
        );
    }
    assert_ne!(
        first["actor"]["parameters"],
        off_checkpoint["actor"]["parameters"]
    );
    assert_ne!(
        first["critic"]["parameters"],
        off_checkpoint["critic"]["parameters"]
    );
    assert!(
        off_checkpoint["actor_optimizer"]["step"].as_u64().unwrap()
            > first["actor_optimizer"]["step"].as_u64().unwrap()
    );
    let rows = |dir: &Path| -> Vec<serde_json::Value> {
        fs::read_to_string(dir.join("training.jsonl"))
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    };
    let off_rows = rows(&off);
    let on_rows = rows(&on);
    assert_eq!(off_rows.len(), 2);
    assert_eq!(on_rows.len(), 2);
    for (off_row, on_row) in off_rows.iter().zip(&on_rows) {
        assert!(off_row.get("diagnostics").is_none());
        let observer = &on_row["diagnostics"];
        let episodes = observer["training_episodes"].as_array().unwrap();
        assert_eq!(episodes.len(), 1);
        let episode = &episodes[0];
        assert_eq!(episode["seed"], 7);
        assert!(
            episode["scenario"]
                .as_str()
                .unwrap()
                .ends_with("train.json")
        );
        assert!(episode["raw_success"].is_boolean());
        assert!(episode["qualified_success"].is_boolean());
        assert!(episode["trace_count"].as_u64().unwrap() > 0);
        assert_eq!(
            episode["trace_count"].as_u64().unwrap(),
            episode["forced_count"].as_u64().unwrap() + episode["unforced_count"].as_u64().unwrap()
        );
        assert_eq!(
            episode["unforced_count"].as_u64().unwrap(),
            episode["unforced_action_counts"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap())
                .sum::<u64>()
        );
        assert!(
            observer["ppo"]["raw_actor_advantage"]["count"]
                .as_u64()
                .unwrap()
                > 0
        );
        assert!(
            observer["ppo"]["critic_mse_before_update"]
                .as_f64()
                .unwrap()
                .is_finite()
        );
        assert!(
            observer["ppo"]["post_update"]["approx_kl"]
                .as_f64()
                .unwrap()
                .is_finite()
        );
        let mut a = off_row.clone();
        let mut b = on_row.clone();
        b.as_object_mut().unwrap().remove("diagnostics");
        without_timing(&mut a);
        without_timing(&mut b);
        assert_eq!(a, b);
    }
    let _ = fs::remove_dir_all(root);
}
