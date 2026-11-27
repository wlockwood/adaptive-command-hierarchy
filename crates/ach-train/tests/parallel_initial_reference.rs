//! ACH-1259: the opt-in parallel `initial_reference` collector must preserve the exact reference table and the
//! whole learning trajectory, and is a distinct experiment identity only through its declared control.
//!
//! Native fixtures are tiny (20-40 tick) scenarios under the OS temp directory; nothing here touches a live
//! run, ledger, contract or optimizer state.
use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{GradientTrainingConfig, fork_run, resume_run, run_new};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const KEY: &str = "parallel_initial_reference";

fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn write(path: impl AsRef<Path>, value: &Value) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}

/// `decisive` makes the initial actor's logits strictly descending by a wide margin, so the sampled and the
/// greedy rollout choose the same legal action (up to ~e^-32 per decision) and every reference delta is zero.
fn fixture(label: &str, decisive: bool) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "ach-1259-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let mut model = platoon_policy::new_model_v3(2).unwrap();
    if decisive {
        let output_start = model.hidden * (model.input_names.len() + 1);
        let actions = model.action_names.len();
        for action in 0..actions {
            model.parameters[output_start + action * (1 + model.hidden)] =
                40.0 * (actions - 1 - action) as f32;
        }
    }
    fs::write(root.join("initial.json"), model.to_json().unwrap()).unwrap();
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
    let mut config = json!({
        "algorithm":"ppo", "train":["train-short.json","train-long.json"],
        "development":["dev-short.json","dev-long.json"],
        "seeds":[17,19], "development_seeds":[23,29],
        "scenario_seed_overrides":{"train-short.json":[31,37,41],"train-long.json":[43],"dev-long.json":[47]},
        "workers":2, "seed":53, "hidden":2, "iterations":2, "epochs":2,
        "batch_size":2, "initial_policy":"initial.json", "scripted_baselines":false,
        "parallel_evaluation":true, "diagnostics":true,
        "reward_profile":"resource_value_v1", "allow_unsafe_reward":true, "research_only":true,
            "gamma":1.0, "gae_lambda":1.0,
        "actor_advantage_baseline":"initial_reference", "sampling_temperature":1.25,
        "actor_archive_interval":1
    });
    if decisive {
        config["entropy"] = 0.0.into();
        config["actor_advantage_normalization"] = "rms_scale".into();
    }
    write(&path, &config);
    (root, path)
}

/// Run `iterations` updates of `config` into `root/name`.
fn run(root: &Path, path: &Path, name: &str, config: &Value, iterations: usize) -> PathBuf {
    write(path, config);
    let output = root.join(name);
    run_new(path, &output, Some(iterations)).unwrap();
    output
}

fn with_flag(config: &Value, enabled: bool) -> Value {
    let mut config = config.clone();
    if enabled {
        config[KEY] = true.into();
    } else {
        config.as_object_mut().unwrap().remove(KEY);
    }
    config
}

/// The checkpoint with only the declared control identity removed: the flag itself, the fingerprint it feeds,
/// and the fingerprint copy stored in the reference table. `drop_config` also removes the whole config for
/// comparisons across worker counts and schedules.
fn projection(output: &Path, drop_config: bool) -> Value {
    let mut checkpoint = read(output.join("checkpoint.json"));
    let object = checkpoint.as_object_mut().unwrap();
    object.remove("input_fingerprint");
    if drop_config {
        object.remove("config");
    } else {
        object["config"].as_object_mut().unwrap().remove(KEY);
    }
    object["initial_reference"]
        .as_object_mut()
        .unwrap()
        .remove("input_fingerprint");
    checkpoint
}

fn reference(output: &Path) -> Value {
    read(output.join("checkpoint.json"))["initial_reference"].clone()
}

/// Training history without wall-time derived fields (the only fields excluded from exact parity).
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
                "throughput_scope",
                "timed_episodes",
                "timed_native_ticks",
                "eta_scope",
            ] {
                row.as_object_mut().unwrap().remove(key);
            }
            row
        })
        .collect()
}

fn assert_same_trajectory(off: &Path, on: &Path, label: &str) {
    assert_eq!(
        projection(off, false),
        projection(on, false),
        "{label}: checkpoint"
    );
    assert_eq!(history(off), history(on), "{label}: history");
    let (a, b) = (reference(off), reference(on));
    for key in ["rows", "rows_sha256", "episodes", "native_ticks"] {
        assert_eq!(a[key], b[key], "{label}: reference {key}");
    }
    let report = |output: &Path| {
        let mut value = read(output.join("report.json"))["initial_reference"].clone();
        value.as_object_mut().unwrap().remove("input_fingerprint");
        value
    };
    assert_eq!(report(off), report(on), "{label}: report");
    // Model archives are byte-identical; their metadata embeds the (intentionally different) fingerprint.
    for iteration in 0..=2 {
        let name = format!("actor-archive/iteration-{iteration:06}.json");
        assert_eq!(
            off.join(&name).exists(),
            on.join(&name).exists(),
            "{label}: {name}"
        );
        if off.join(&name).exists() {
            assert_eq!(
                fs::read(off.join(&name)).unwrap(),
                fs::read(on.join(&name)).unwrap(),
                "{label}: {name}"
            );
        }
    }
    let (a, b) = (
        read(off.join("checkpoint.json")),
        read(on.join("checkpoint.json")),
    );
    assert_ne!(a["input_fingerprint"], b["input_fingerprint"], "{label}");
    assert_ne!(
        a["initial_reference"]["input_fingerprint"], b["initial_reference"]["input_fingerprint"],
        "{label}"
    );
    assert!(
        a["config"].get(KEY).is_none(),
        "{label}: omitted when false"
    );
    assert_eq!(b["config"][KEY], true, "{label}");
}

const LEARNING_KEYS: [&str; 12] = [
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
];

#[test]
fn control_is_omitted_when_false_serialized_when_true_and_strictly_parsed() {
    let legacy: GradientTrainingConfig = serde_json::from_value(json!({})).unwrap();
    let explicit: GradientTrainingConfig = serde_json::from_value(json!({KEY:false})).unwrap();
    assert!(!legacy.parallel_initial_reference);
    assert_eq!(
        serde_json::to_vec(&legacy).unwrap(),
        serde_json::to_vec(&explicit).unwrap()
    );
    assert!(serde_json::to_value(&legacy).unwrap().get(KEY).is_none());
    assert!(
        !serde_json::to_string(&GradientTrainingConfig::default())
            .unwrap()
            .contains(KEY)
    );
    let enabled: GradientTrainingConfig = serde_json::from_value(json!({KEY:true})).unwrap();
    assert!(enabled.parallel_initial_reference);
    let mut value = serde_json::to_value(&enabled).unwrap();
    assert_eq!(value[KEY], true);
    // The flag is the only serialized difference from the legacy default.
    value.as_object_mut().unwrap().remove(KEY);
    assert_eq!(value, serde_json::to_value(&legacy).unwrap());
    for invalid in [json!(null), json!("true"), json!(1), json!([true])] {
        assert!(serde_json::from_value::<GradientTrainingConfig>(json!({KEY:invalid})).is_err());
    }
    assert!(
        serde_json::from_value::<GradientTrainingConfig>(json!({"parallel_reference":true}))
            .is_err()
    );
}

#[test]
fn control_requires_initial_reference_credit_and_is_rejected_before_output() {
    let (root, path) = fixture("invalid", false);
    let mut config = with_flag(&read(&path), true);
    config
        .as_object_mut()
        .unwrap()
        .remove("actor_advantage_baseline");
    write(&path, &config);
    let output = root.join("rejected");
    let error = run_new(&path, &output, Some(1)).unwrap_err();
    assert!(error.contains(KEY), "{error}");
    assert!(!output.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reference_and_two_update_trajectory_match_across_workers_schedules_and_normalizations() {
    let (root, path) = fixture("matrix", false);
    let base = read(&path);
    let mut learning: Vec<Value> = Vec::new();
    for (workers, schedule, parallel_evaluation, normalization) in [
        (1, "input_order", true, "standardize"),
        (2, "input_order", true, "standardize"),
        (4, "longest_estimated_work_first_v1", true, "standardize"),
        (3, "longest_estimated_work_first_v1", false, "standardize"),
        (2, "input_order", true, "rms_scale"),
    ] {
        let mut config = base.clone();
        config["workers"] = workers.into();
        config["episode_schedule"] = schedule.into();
        config["parallel_evaluation"] = parallel_evaluation.into();
        config["actor_advantage_normalization"] = normalization.into();
        let label = format!("w{workers}-{schedule}-pe{parallel_evaluation}-{normalization}");
        let off = run(
            &root,
            &path,
            &format!("off-{label}"),
            &with_flag(&config, false),
            2,
        );
        let on = run(
            &root,
            &path,
            &format!("on-{label}"),
            &with_flag(&config, true),
            2,
        );
        assert_same_trajectory(&off, &on, &label);
        let checkpoint = read(on.join("checkpoint.json"));
        assert_eq!(checkpoint["completed_iterations"], 2);
        // Initial dev 3 + train 4 + reference 4, then twice (4 rollout + 3 development).
        assert_eq!(checkpoint["completed_episodes"], 25, "{label}");
        let rows = checkpoint["initial_reference"]["rows"].as_array().unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| (
                    row["case_index"].as_u64().unwrap(),
                    row["seed"].as_u64().unwrap()
                ))
                .collect::<Vec<_>>(),
            [(0, 31), (0, 37), (0, 41), (1, 43)],
            "{label}"
        );
        assert_eq!(
            rows.len() as u64,
            checkpoint["initial_reference"]["episodes"]
                .as_u64()
                .unwrap()
        );
        if normalization == "standardize" && parallel_evaluation {
            let state = projection(&on, true);
            learning.push(json!(LEARNING_KEYS.map(|key| state[key].clone())));
        }
    }
    // Learning state is independent of worker count and schedule once the reference is parallel.
    assert!(learning.len() >= 3);
    assert!(learning.windows(2).all(|pair| pair[0] == pair[1]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn zero_credit_trajectory_keeps_the_actor_and_both_modes_identical() {
    let (root, path) = fixture("zero-credit", true);
    let base = read(&path);
    let off = run(&root, &path, "off", &with_flag(&base, false), 2);
    let on = run(&root, &path, "on", &with_flag(&base, true), 2);
    assert_same_trajectory(&off, &on, "zero-credit");
    let checkpoint = read(on.join("checkpoint.json"));
    // Fixture assumption (decisive actor => sampled episode == greedy reference episode): zero reference delta
    // for every sampled episode, hence exact-zero actor credit under rms_scale and no actor Adam update.
    for row in history(&on) {
        for episode in row["diagnostics"]["training_episodes"].as_array().unwrap() {
            assert_eq!(
                episode["reference_score_delta"].as_f64(),
                Some(0.0),
                "fixture must produce zero reference credit: {episode}"
            );
        }
    }
    let initial = read(root.join("initial.json"));
    assert_eq!(checkpoint["actor"]["parameters"], initial["parameters"]);
    assert_eq!(
        checkpoint["best_actor"]["parameters"],
        initial["parameters"]
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resume_and_fork_preserve_parity_and_the_control_cannot_be_toggled() {
    let (root, path) = fixture("resume-fork", false);
    let base = read(&path);
    let (off_config, on_config) = (with_flag(&base, false), with_flag(&base, true));
    let direct = run(&root, &path, "direct-on", &on_config, 2);
    let direct_off = run(&root, &path, "direct-off", &off_config, 2);
    // Resume: uninterrupted equals split, and the resumed run equals the serial-reference trajectory.
    let split = run(&root, &path, "split-on", &on_config, 1);
    resume_run(&split, 1).unwrap();
    assert_eq!(
        read(direct.join("checkpoint.json")),
        read(split.join("checkpoint.json"))
    );
    assert_eq!(history(&direct), history(&split));
    assert_same_trajectory(&direct_off, &split, "resumed");
    // Fork from each matching source (same raw actor), with fresh references collected from that actor.
    let source = read(direct.join("checkpoint.json"));
    assert_eq!(
        source["actor"],
        read(direct_off.join("checkpoint.json"))["actor"]
    );
    write(root.join("fork-initial.json"), &source["actor"]);
    let fork_config = |enabled| {
        let mut config = with_flag(&base, enabled);
        config["initial_policy"] = "fork-initial.json".into();
        config
    };
    write(&path, &fork_config(true));
    let fork_zero = root.join("fork-zero-on");
    fork_run(&direct, &path, &fork_zero, Some(0)).unwrap();
    let fresh = read(fork_zero.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
    ] {
        assert_eq!(fresh[key], source[key], "fork changed {key}");
    }
    assert_eq!(fresh["completed_iterations"], 0);
    assert_eq!(fresh["config"][KEY], true);
    let fork_direct = root.join("fork-direct-on");
    fork_run(&direct, &path, &fork_direct, Some(2)).unwrap();
    resume_run(&fork_zero, 2).unwrap();
    assert_eq!(
        read(fork_zero.join("checkpoint.json")),
        read(fork_direct.join("checkpoint.json"))
    );
    assert_eq!(history(&fork_zero), history(&fork_direct));
    write(&path, &fork_config(false));
    let fork_off = root.join("fork-direct-off");
    fork_run(&direct_off, &path, &fork_off, Some(2)).unwrap();
    assert_same_trajectory(&fork_off, &fork_direct, "fork");
    // The control is part of the fork's semantic comparison: neither direction may toggle it.
    for (source, enabled) in [(&direct, false), (&direct_off, true)] {
        write(&path, &fork_config(enabled));
        let rejected = root.join(format!("rejected-{enabled}"));
        assert!(fork_run(source, &path, &rejected, Some(0)).is_err());
        assert!(!rejected.exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn enabled_identity_is_bound_to_the_checkpoint_and_resume_rejects_a_changed_control() {
    let (root, path) = fixture("identity", false);
    let base = read(&path);
    let on = run(&root, &path, "on", &with_flag(&base, true), 1);
    let checkpoint = read(on.join("checkpoint.json"));
    assert_eq!(checkpoint["config"][KEY], true);
    let original = fs::read(on.join("checkpoint.json")).unwrap();
    let mut tampered = checkpoint.clone();
    tampered["config"].as_object_mut().unwrap().remove(KEY);
    write(on.join("checkpoint.json"), &tampered);
    assert!(
        resume_run(&on, 1).is_err(),
        "a changed control is a different experiment"
    );
    assert_eq!(read(on.join("checkpoint.json")), tampered);
    fs::write(on.join("checkpoint.json"), original).unwrap();
    resume_run(&on, 1).unwrap();
    fs::remove_dir_all(root).unwrap();
}
