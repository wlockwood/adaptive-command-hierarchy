//! Scheduling changes must preserve the learning trajectory and exact resume.
use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{GradientTrainingConfig, fork_run, resume_run, run_new};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SCHEDULE: &str = "longest_estimated_work_first_v1";

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn write(path: impl AsRef<Path>, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

fn fixture(label: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "ach-schedule-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("initial.json"),
        platoon_policy::new_model_v3(2).unwrap().to_json().unwrap(),
    )
    .unwrap();
    for (name, ticks) in [
        ("train-short", 20),
        ("train-long", 40),
        ("dev-short", 20),
        ("dev-long", 40),
    ] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            max_ticks: ticks,
            ..Default::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(12);
            bot.expires = Tick(ticks);
        }
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let path = root.join("config.json");
    write(
        &path,
        &json!({
            "algorithm":"ppo", "train":["train-short.json","train-long.json"],
            "development":["dev-short.json","dev-long.json"],
            "seeds":[17,19], "development_seeds":[23,29],
            "scenario_seed_overrides":{"train-short.json":[31,37,41],"train-long.json":[43],"dev-long.json":[47]},
            "workers":2, "seed":53, "hidden":2, "iterations":2, "epochs":2,
            "batch_size":2, "initial_policy":"initial.json", "scripted_baselines":false,
            "parallel_evaluation":true, "diagnostics":true,
            "reward_profile":"resource_value_v1", "allow_unsafe_reward":true, "research_only":true,
            "gamma":1.0, "gae_lambda":1.0,
            "actor_advantage_baseline":"initial_reference"
        }),
    );
    (root, path)
}

fn learning_equal(a: &Value, b: &Value) {
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "best_actor",
        "best_iteration",
        "best_development_score",
        "best_train_rollout_score_before_update",
        "completed_iterations",
        "completed_episodes",
        "native_ticks",
    ] {
        assert_eq!(a[key], b[key], "learning state differs: {key}");
    }
    // Fingerprints intentionally include the schedule; reference arithmetic/order does not.
    for key in ["rows", "rows_sha256", "episodes", "native_ticks"] {
        assert_eq!(
            a["initial_reference"][key], b["initial_reference"][key],
            "reference differs: {key}"
        );
    }
}

fn history(output: &Path) -> Vec<Value> {
    fs::read_to_string(output.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut row: Value = serde_json::from_str(line).unwrap();
            for key in [
                "elapsed_seconds",
                "episodes_per_second",
                "ticks_per_second",
                "eta_seconds",
                "phase_timings",
            ] {
                row.as_object_mut().unwrap().remove(key);
            }
            row
        })
        .collect()
}

#[test]
fn versioned_schedule_accepts_opt_in_and_omits_legacy_default() {
    let legacy: GradientTrainingConfig = serde_json::from_value(json!({})).unwrap();
    let explicit: GradientTrainingConfig =
        serde_json::from_value(json!({"episode_schedule":"input_order"})).unwrap();
    assert_eq!(
        serde_json::to_vec(&legacy).unwrap(),
        serde_json::to_vec(&explicit).unwrap()
    );
    assert!(
        serde_json::to_value(&legacy)
            .unwrap()
            .get("episode_schedule")
            .is_none()
    );
    let scheduled: GradientTrainingConfig =
        serde_json::from_value(json!({"episode_schedule":SCHEDULE})).unwrap();
    assert_eq!(
        serde_json::to_value(scheduled).unwrap()["episode_schedule"],
        SCHEDULE
    );
    for invalid in [
        json!("longest_estimated_work_first_v2"),
        json!(null),
        json!(true),
    ] {
        assert!(
            serde_json::from_value::<GradientTrainingConfig>(json!({"episode_schedule":invalid}))
                .is_err()
        );
    }
}

#[test]
fn reordered_episodes_preserve_weighted_ppo_reference_optimizer_and_sampler() {
    let (root, path) = fixture("parity");
    let canonical = root.join("canonical");
    run_new(&path, &canonical, Some(2)).unwrap();
    let mut config = read(&path);
    config["episode_schedule"] = SCHEDULE.into();
    write(&path, &config);
    let scheduled = root.join("scheduled");
    run_new(&path, &scheduled, Some(2)).unwrap();
    let a = read(canonical.join("checkpoint.json"));
    let b = read(scheduled.join("checkpoint.json"));
    learning_equal(&a, &b);
    assert_ne!(a["input_fingerprint"], b["input_fingerprint"]);
    assert_eq!(a["completed_episodes"], 25); // Initial 3+4, reference4, then twice(4+3).
    assert_eq!(history(&canonical), history(&scheduled));
    assert_eq!(
        b["initial_reference"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["seed"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [31, 37, 41, 43]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn scheduled_resume_is_exact_and_zero_iteration_fork_preserves_learning_state() {
    let (root, path) = fixture("resume-fork");
    let mut config = read(&path);
    config["episode_schedule"] = SCHEDULE.into();
    write(&path, &config);
    let direct = root.join("direct");
    let split = root.join("split");
    run_new(&path, &direct, Some(2)).unwrap();
    run_new(&path, &split, Some(1)).unwrap();
    resume_run(&split, 1).unwrap();
    let checkpoint = read(direct.join("checkpoint.json"));
    assert_eq!(checkpoint, read(split.join("checkpoint.json")));
    assert_eq!(history(&direct), history(&split));
    write(root.join("fork-initial.json"), &checkpoint["actor"]);
    config["initial_policy"] = "fork-initial.json".into();
    write(&path, &config);
    let fork = root.join("fork");
    fork_run(&direct, &path, &fork, Some(0)).unwrap();
    let fresh = read(fork.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
    ] {
        assert_eq!(fresh[key], checkpoint[key], "fork changed {key}");
    }
    assert_eq!(fresh["completed_iterations"], 0);
    assert_eq!(fresh["completed_episodes"], 11);
    assert_eq!(fresh["config"]["episode_schedule"], SCHEDULE);
    config.as_object_mut().unwrap().remove("episode_schedule");
    write(&path, &config);
    let rejected = root.join("changed-schedule");
    assert!(fork_run(&direct, &path, &rejected, Some(0)).is_err());
    assert!(!rejected.exists());
    fs::remove_dir_all(root).unwrap();
}
