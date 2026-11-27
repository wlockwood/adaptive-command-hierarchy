//! Warm rollout collection predates the step clock and cannot inflate its rate/ETA.
use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() <= expected.abs().max(1.0) * 1e-12);
}

fn history(fused: bool, activity: bool) -> (std::path::PathBuf, Vec<Value>) {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root =
        std::env::temp_dir().join(format!("ach-fused-progress-{}-{nonce}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::write(
        root.join("initial.json"),
        platoon_policy::new_model_v3(2).unwrap().to_json().unwrap(),
    )
    .unwrap();
    let mut episode = EpisodeConfig {
        max_ticks: 20,
        ..Default::default()
    };
    for bot in &mut episode.bots {
        bot.deadline = Tick(10);
        bot.expires = Tick(20);
    }
    for name in ["train.json", "development.json"] {
        fs::write(root.join(name), serde_json::to_vec(&episode).unwrap()).unwrap();
    }
    let mut config = json!({"algorithm":"ppo", "reward_profile":"legacy",
        "allow_unsafe_reward":true, "research_only":true, "train":["train.json"],
        "development":["development.json"], "seeds":[7], "development_seeds":[11],
        "workers":2, "seed":19, "hidden":2, "iterations":2, "epochs":1,
        "batch_size":2, "initial_policy":"initial.json", "scripted_baselines":false,
        "parallel_evaluation":true, "diagnostics":false});
    if fused {
        config["initial_phase_fusion"] = "dev_train_first_rollout_v1".into();
    }
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ach-train"));
    command
        .args(["--gradient-config"])
        .arg(root.join("config.json"))
        .arg("--out")
        .arg(root.join("run"))
        .env_remove("ACH_TRAIN_ACTIVITY_FILE");
    if activity {
        command.env("ACH_TRAIN_ACTIVITY_FILE", root.join("activity.json"));
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let rows = fs::read_to_string(root.join("run/training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (root, rows)
}

#[test]
fn fused_first_step_excludes_untimed_warm_work_and_defers_eta_with_or_without_activity() {
    for activity in [false, true] {
        let (root, rows) = history(true, activity);
        let first = &rows[0];
        let elapsed = first["elapsed_seconds"].as_f64().unwrap();
        assert_eq!(
            first["throughput_scope"],
            "iteration_step_excluding_precollected_rollout"
        );
        assert_eq!(first["timed_episodes"], first["development_episodes"]);
        assert_eq!(first["timed_native_ticks"], first["development_ticks"]);
        close(
            first["episodes_per_second"].as_f64().unwrap(),
            first["development_episodes"].as_f64().unwrap() / elapsed,
        );
        close(
            first["ticks_per_second"].as_f64().unwrap(),
            first["development_ticks"].as_f64().unwrap() / elapsed,
        );
        assert!(first["eta_seconds"].is_null());
        assert_eq!(
            first["eta_scope"],
            "unavailable_until_full_rollout_iteration"
        );
        assert_eq!(first.get("phase_timings").is_some(), activity);
        assert_eq!(rows[1]["eta_seconds"], 0.0);
        assert!(rows[1].get("throughput_scope").is_none());
        assert_eq!(
            read(root.join("run/checkpoint.json"))["completed_episodes"],
            6
        );
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn separate_steps_keep_existing_rate_scope_and_schema() {
    let (root, rows) = history(false, false);
    for row in &rows {
        assert!(row.get("throughput_scope").is_none());
        assert!(row.get("timed_episodes").is_none());
        assert!(row.get("timed_native_ticks").is_none());
        assert!(row.get("eta_scope").is_none());
        let episodes =
            row["train_episodes"].as_u64().unwrap() + row["development_episodes"].as_u64().unwrap();
        close(
            row["episodes_per_second"].as_f64().unwrap(),
            episodes as f64 / row["elapsed_seconds"].as_f64().unwrap(),
        );
    }
    assert_eq!(rows[0]["eta_seconds"], rows[0]["elapsed_seconds"]);
    fs::remove_dir_all(root).unwrap();
}
