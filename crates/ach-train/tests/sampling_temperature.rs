//! ACH-976: optional PPO sampling temperature. Public contract tests: the
//! config key is absent at exactly 1.0 and bit-identical to omission through
//! optimizer, RNG, checkpoint, report, archive and resume; invalid values are
//! refused before any output exists; an enabled run is deterministic and
//! resumable, keeps base (untempered) weights in every persisted actor, and
//! reports the enabled-only mechanism diagnostics. The scaled-logit,
//! finite-difference and optimizer-boundary tests live beside the private
//! helpers in `gradient_training.rs`.

#[path = "support/research_config.rs"]
mod research_config;

use ach_core::{MissionKind, Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{
    self, ActorAdvantageBaseline, GradientAlgorithm, GradientTrainingConfig,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn root(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ach-976-{label}-{}-{nonce}", std::process::id()))
}

fn read_json(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// A fixed non-trivial hidden actor: nonzero final-layer biases and weights so
/// that tempering changes the sampled distribution and a wrongly tempered
/// persisted actor would be far from the Adam-bounded base actor.
fn initial_policy() -> String {
    let mut model = platoon_policy::new_model(2).unwrap();
    let inputs = model.input_names.len();
    let output_start = model.hidden * (inputs + 1);
    for (index, parameter) in model.parameters.iter_mut().enumerate() {
        *parameter = if index < output_start {
            ((index as f32) * 0.37).sin() * 0.2
        } else {
            ((index as f32) * 0.91).cos() * 0.8
        };
    }
    model.to_json().unwrap()
}

/// Side 0 Holds under a Learned policy (full mask, 60-tick dwell); two sampled
/// seeds per update.
fn setup(dir: &Path, temperature: Option<f32>, reference: bool, iterations: usize) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let mut episode = EpisodeConfig {
        max_ticks: 240,
        ..EpisodeConfig::default()
    };
    for bot in &mut episode.bots {
        bot.deadline = Tick(240);
        bot.expires = Tick(300);
    }
    episode.bots[0].mission = MissionKind::Hold;
    fs::write(
        dir.join("train.json"),
        serde_json::to_vec(&episode).unwrap(),
    )
    .unwrap();
    episode.name = "independent-dev".into();
    fs::write(dir.join("dev.json"), serde_json::to_vec(&episode).unwrap()).unwrap();
    fs::write(dir.join("initial.json"), initial_policy()).unwrap();
    let mut config = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec!["train.json".into()],
        development: vec!["dev.json".into()],
        initial_policy: Some("initial.json".into()),
        seeds: vec![7, 19],
        development_seeds: vec![31],
        workers: 1,
        seed: 23,
        hidden: 2,
        iterations,
        epochs: 2,
        batch_size: 64,
        learning_rate: 0.01,
        critic_learning_rate: 0.01,
        diagnostics: true,
        actor_archive_interval: 1,
        ..GradientTrainingConfig::default()
    };
    if reference {
        config.gamma = 1.0;
        config.gae_lambda = 1.0;
        config.actor_advantage_baseline = ActorAdvantageBaseline::InitialReference;
    }
    if let Some(temperature) = temperature {
        config.sampling_temperature = temperature;
    }
    let path = dir.join("config.json");
    fs::write(&path, serde_json::to_vec_pretty(&research_config::wire(&config)).unwrap()).unwrap();
    path
}

/// Rewrites one key of a config file, keeping every other byte of meaning.
fn with_raw_temperature(config: &Path, literal: &str, name: &str) -> PathBuf {
    let mut text = fs::read_to_string(config).unwrap();
    let mut value: Value = serde_json::from_str(&text).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("sampling_temperature");
    text = serde_json::to_string(&value).unwrap();
    let text = text.replacen('{', &format!("{{\"sampling_temperature\":{literal},"), 1);
    let path = config.with_file_name(name);
    fs::write(&path, text).unwrap();
    path
}

fn rows(dir: &Path) -> Vec<Value> {
    fs::read_to_string(dir.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut row: Value = serde_json::from_str(line).unwrap();
            let object = row.as_object_mut().unwrap();
            for key in [
                "elapsed_seconds",
                "episodes_per_second",
                "ticks_per_second",
                "eta_seconds",
            ] {
                object.remove(key);
            }
            row
        })
        .collect()
}

fn assert_same_artifacts(a: &Path, b: &Path, iterations: usize) {
    for file in ["checkpoint.json", "report.json", "research-best-policy.json"] {
        assert_eq!(
            fs::read(a.join(file)).unwrap(),
            fs::read(b.join(file)).unwrap(),
            "{file} differs"
        );
    }
    assert_eq!(rows(a), rows(b));
    for iteration in 0..=iterations {
        for suffix in ["json", "metadata.json"] {
            let name = format!("actor-archive/iteration-{iteration:06}.{suffix}");
            assert_eq!(
                fs::read(a.join(&name)).unwrap(),
                fs::read(b.join(&name)).unwrap(),
                "{name} differs"
            );
        }
    }
}

#[test]
fn temperature_is_omitted_at_one_and_round_trips_when_enabled() {
    let default = serde_json::to_value(GradientTrainingConfig::default()).unwrap();
    assert!(default.get("sampling_temperature").is_none());
    let omitted: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(omitted.sampling_temperature, 1.0);
    let explicit: GradientTrainingConfig =
        serde_json::from_str(r#"{"sampling_temperature":1.0}"#).unwrap();
    assert_eq!(explicit.sampling_temperature, 1.0);
    assert_eq!(
        serde_json::to_string(&explicit).unwrap(),
        serde_json::to_string(&omitted).unwrap(),
        "explicit 1.0 must serialize exactly as omission"
    );
    let enabled: GradientTrainingConfig =
        serde_json::from_str(r#"{"sampling_temperature":0.25}"#).unwrap();
    let encoded = serde_json::to_value(&enabled).unwrap();
    assert_eq!(encoded["sampling_temperature"], 0.25);
    let decoded: GradientTrainingConfig = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.sampling_temperature, 0.25);
    assert!(
        serde_json::from_str::<GradientTrainingConfig>(r#"{"sampling_temperature":"hot"}"#)
            .is_err()
    );
}

#[test]
fn invalid_temperatures_are_refused_before_any_output_exists() {
    let dir = root("invalid");
    let config = setup(&dir, None, false, 1);
    for (index, literal) in ["0", "-0.25", "0.0", "1e39", "1e-46", "null"]
        .into_iter()
        .enumerate()
    {
        let path = with_raw_temperature(&config, literal, &format!("bad-{index}.json"));
        let out = dir.join(format!("out-{index}"));
        assert!(
            gradient_training::run_new(&path, &out, None).is_err(),
            "temperature {literal} must be refused"
        );
        assert!(!out.exists(), "temperature {literal} created output");
    }
    // A non-default temperature is only meaningful for sampled PPO rollouts.
    let imitation = dir.join("imitation.json");
    let mut value = read_json(&config);
    value["algorithm"] = "imitation".into();
    value["sampling_temperature"] = 0.5.into();
    fs::write(&imitation, serde_json::to_vec(&value).unwrap()).unwrap();
    let out = dir.join("out-imitation");
    assert!(gradient_training::run_new(&imitation, &out, None).is_err());
    assert!(!out.exists());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn explicit_one_matches_omission_for_optimizer_rng_artifacts_and_resume() {
    let dir = root("parity");
    let omitted = setup(&dir, None, false, 2);
    let explicit = with_raw_temperature(&omitted, "1.0", "explicit.json");
    let (a, b, c) = (dir.join("a"), dir.join("b"), dir.join("c"));
    gradient_training::run_new(&omitted, &a, None).unwrap();
    gradient_training::run_new(&explicit, &b, None).unwrap();
    assert_same_artifacts(&a, &b, 2);
    let checkpoint = read_json(a.join("checkpoint.json"));
    assert!(checkpoint["config"].get("sampling_temperature").is_none());
    assert!(
        fs::read_to_string(a.join("training.jsonl"))
            .unwrap()
            .lines()
            .all(|line| !line.contains("sampling_temperature"))
    );
    // Explicit 1.0, interrupted after one update, resumes to the same bytes.
    gradient_training::run_new(&explicit, &c, Some(1)).unwrap();
    gradient_training::resume_run(&c, 1).unwrap();
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "best_actor",
        "best_development_score",
        "input_fingerprint",
        "config",
        "completed_episodes",
    ] {
        assert_eq!(
            checkpoint[key],
            read_json(c.join("checkpoint.json"))[key],
            "resume diverged on {key}"
        );
    }
    assert_eq!(rows(&a), rows(&c));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn enabled_run_is_deterministic_resumable_and_persists_only_base_actors() {
    let dir = root("enabled");
    let enabled = setup(&dir, Some(0.25), true, 2);
    let default_dir = root("enabled-default");
    let default = setup(&default_dir, None, true, 2);
    let (direct, split, plain) = (dir.join("direct"), dir.join("split"), dir.join("plain"));
    gradient_training::run_new(&enabled, &direct, None).unwrap();
    gradient_training::run_new(&enabled, &split, Some(1)).unwrap();
    gradient_training::resume_run(&split, 1).unwrap();
    gradient_training::run_new(&default, &plain, None).unwrap();

    let (d, s) = (
        read_json(direct.join("checkpoint.json")),
        read_json(split.join("checkpoint.json")),
    );
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "best_actor",
        "best_development_score",
        "input_fingerprint",
        "config",
        "completed_episodes",
        "initial_reference",
    ] {
        assert_eq!(d[key], s[key], "tempered resume diverged on {key}");
    }
    assert_eq!(d["config"]["sampling_temperature"], 0.25);
    assert_eq!(rows(&direct), rows(&split));
    // The temperature is part of the experiment identity: a default run has a
    // different fingerprint and cannot be resumed as a tempered one.
    let p = read_json(plain.join("checkpoint.json"));
    assert_ne!(d["input_fingerprint"], p["input_fingerprint"]);
    // Sampling at 0.25 must really change training (different rollouts).
    assert_ne!(d["actor"], p["actor"], "temperature had no effect");

    // The frozen greedy reference is the untempered initial actor's result.
    for key in [
        "rows",
        "rows_sha256",
        "initial_policy_sha256",
        "episodes",
        "native_ticks",
    ] {
        assert_eq!(
            d["initial_reference"][key], p["initial_reference"][key],
            "reference {key} must not depend on the sampling temperature"
        );
    }
    let initial = fs::read_to_string(dir.join("initial.json")).unwrap();
    let archive0 = fs::read_to_string(direct.join("actor-archive/iteration-000000.json")).unwrap();
    assert_eq!(
        archive0, initial,
        "iteration-0 archive must be the base actor"
    );

    // Persisted actors are base weights: an Adam step moves a parameter by at
    // most about the learning rate, whereas a stored tempered actor would sit
    // 3x the final-layer magnitude (>= 0.2 here) away from the base one.
    let params = |value: &Value| -> Vec<f64> {
        value["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_f64().unwrap())
            .collect()
    };
    let before = params(&serde_json::from_str(&initial).unwrap());
    for (label, actor) in [
        ("checkpoint", params(&d["actor"])),
        (
            "archive-1",
            params(&read_json(
                direct.join("actor-archive/iteration-000001.json"),
            )),
        ),
        (
            "archive-2",
            params(&read_json(
                direct.join("actor-archive/iteration-000002.json"),
            )),
        ),
        ("best", params(&read_json(direct.join("research-best-policy.json")))),
    ] {
        let largest = before
            .iter()
            .zip(&actor)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0, f64::max);
        assert!(largest > 0.0 || label == "best", "{label} never trained");
        assert!(
            largest < 0.1,
            "{label} moved by {largest}: a tempered actor was persisted"
        );
    }

    // Enabled-only mechanism diagnostics (two sampled episodes per update).
    let history = rows(&direct);
    for (index, row) in history.iter().enumerate() {
        let summary = &row["sampling_temperature"];
        assert_eq!(summary["schema_version"], 1);
        assert_eq!(summary["temperature"], 0.25);
        assert_eq!(summary["episodes"], 2);
        for key in ["per_episode", "median", "mean", "max"] {
            assert!(!summary["plan_switches"][key].is_null(), "{index} {key}");
        }
        assert_eq!(
            summary["plan_switches"]["per_episode"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(summary["unforced_decisions"].as_array().unwrap().len(), 2);
        assert_eq!(summary["greedy_deviations"].as_array().unwrap().len(), 2);
        assert!(summary["reference_delta"]["nonzero_episodes"].is_u64());
        let advantage = &summary["actor_advantage"];
        let eligible = advantage["eligible"].as_u64().unwrap();
        assert_eq!(
            advantage["raw_zero"].as_u64().unwrap() + advantage["raw_nonzero"].as_u64().unwrap(),
            eligible
        );
        assert_eq!(
            advantage["standardized_positive"].as_u64().unwrap()
                + advantage["standardized_zero"].as_u64().unwrap()
                + advantage["standardized_negative"].as_u64().unwrap(),
            eligible
        );
        // The existing per-episode diagnostics use the same switch definition.
        let existing: Vec<_> = row["diagnostics"]["training_episodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|episode| episode["plan_switch_count"].clone())
            .collect();
        assert_eq!(
            &Value::Array(existing),
            &summary["plan_switches"]["per_episode"]
        );
    }
    for row in rows(&plain) {
        assert!(row.get("sampling_temperature").is_none());
    }
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(default_dir);
}
