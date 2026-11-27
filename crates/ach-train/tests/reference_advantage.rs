#[path = "support/research_config.rs"]
mod research_config;

use ach_core::{MissionKind, Point2, Tick};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use ach_train::gradient_training::{
    self, ActorAdvantageBaseline, GradientAlgorithm, GradientTrainingConfig,
};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch(label: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../runs/ach-893/tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&path).unwrap();
    path
}
fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn write(path: &Path, value: &impl serde::Serialize) {
    fs::write(path, serde_json::to_vec(value).unwrap()).unwrap();
}
fn setup(path: &Path, mode: ActorAdvantageBaseline) -> PathBuf {
    let mut episode = EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    for bot in &mut episode.bots {
        bot.deadline = Tick(12);
        bot.expires = Tick(20);
    }
    episode.bots[0].mission = MissionKind::Withdraw;
    episode.bots[0].rally = Point2::new(200.0, 220.0);
    episode.bots[0].arrival_radius = 80.0;
    write(&path.join("train.json"), &episode);
    episode.name = "independent-dev".into();
    write(&path.join("dev.json"), &episode);
    fs::write(
        path.join("initial.json"),
        ach_core::platoon_policy::new_model(2)
            .unwrap()
            .to_json()
            .unwrap(),
    )
    .unwrap();
    let config = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec!["train.json".into()],
        development: vec!["dev.json".into()],
        initial_policy: Some("initial.json".into()),
        seeds: vec![7, 19],
        development_seeds: vec![31],
        hidden: 2,
        iterations: 2,
        epochs: 1,
        batch_size: 64,
        gamma: 1.0,
        gae_lambda: 1.0,
        entropy: 0.0,
        diagnostics: true,
        actor_advantage_baseline: mode,
        ..Default::default()
    };
    let config_path = path.join("config.json");
    write(&config_path, &research_config::wire(&config));
    config_path
}

#[test]
fn advantage_mode_is_omitted_by_default_and_strictly_validated_before_output() {
    let default = serde_json::to_value(GradientTrainingConfig::default()).unwrap();
    assert!(default.get("actor_advantage_baseline").is_none());
    let explicit: GradientTrainingConfig =
        serde_json::from_str(r#"{"actor_advantage_baseline":"gae"}"#).unwrap();
    assert_eq!(serde_json::to_value(explicit).unwrap(), default);
    assert!(
        serde_json::from_str::<GradientTrainingConfig>(
            r#"{"actor_advantage_baseline":"reference"}"#
        )
        .is_err()
    );
    let root = scratch("validation");
    let config = setup(&root, ActorAdvantageBaseline::InitialReference);
    let original = read(&config);
    for (label, key, value) in [
        ("gamma", "gamma", Value::from(0.9)),
        ("lambda", "gae_lambda", Value::from(0.9)),
        ("initial", "initial_policy", Value::Null),
        ("imitation", "algorithm", Value::from("imitation")),
    ] {
        let mut invalid = original.clone();
        invalid[key] = value;
        write(&config, &invalid);
        let out = root.join(label);
        assert!(
            gradient_training::run_new(&config, &out, Some(1)).is_err(),
            "{label}"
        );
        assert!(!out.exists());
    }
}

#[test]
fn reference_rows_are_frozen_accounted_and_exact_across_resume() {
    let root = scratch("resume");
    let config = setup(&root, ActorAdvantageBaseline::InitialReference);
    let direct = root.join("direct");
    let split = root.join("split");
    gradient_training::run_new(&config, &direct, Some(2)).unwrap();
    gradient_training::run_new(&config, &split, Some(1)).unwrap();
    let first = read(&split.join("checkpoint.json"));
    gradient_training::resume_run(&split, 1).unwrap();
    let complete = read(&direct.join("checkpoint.json"));
    let resumed = read(&split.join("checkpoint.json"));
    assert_eq!(complete, resumed);
    assert_eq!(first["initial_reference"], resumed["initial_reference"]);
    let reference = &resumed["initial_reference"];
    assert_eq!(reference["episodes"], 2);
    assert_eq!(reference["rows"].as_array().unwrap().len(), 2);
    assert_eq!(reference["rows"][0]["seed"], 7);
    assert_eq!(reference["rows"][1]["seed"], 19);
    assert!(
        reference["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["score"].is_f64() && row["ticks"].as_u64().unwrap() > 0)
    );
    assert_eq!(
        read(&direct.join("report.json"))["initial_reference"],
        *reference
    );
    assert_eq!(resumed["completed_episodes"], 17); // 6 baselines + initial dev1/train2 + references2 + 2*(train2+dev1).
    let bytes = fs::read(split.join("checkpoint.json")).unwrap();
    for corruption in ["missing", "order", "score", "model", "input", "build"] {
        let mut invalid = resumed.clone();
        match corruption {
            "missing" => {
                invalid.as_object_mut().unwrap().remove("initial_reference");
            }
            "order" => invalid["initial_reference"]["rows"]
                .as_array_mut()
                .unwrap()
                .swap(0, 1),
            "score" => invalid["initial_reference"]["rows"][0]["score"] = Value::from(123.0),
            "model" => invalid["initial_reference"]["initial_policy_sha256"] = Value::from("wrong"),
            "input" => invalid["initial_reference"]["input_fingerprint"] = Value::from("wrong"),
            "build" => invalid["initial_reference"]["build_identity"] = Value::Null,
            _ => unreachable!(),
        }
        write(&split.join("checkpoint.json"), &invalid);
        assert!(
            gradient_training::resume_run(&split, 1)
                .unwrap_err()
                .contains("reference"),
            "{corruption}"
        );
        assert_eq!(
            read(&split.join("checkpoint.json")),
            invalid,
            "failed resume mutated checkpoint"
        );
    }
    fs::write(split.join("checkpoint.json"), bytes).unwrap();
}

#[test]
fn default_gae_and_reference_preserve_sampler_and_critic_on_forced_decisions() {
    let root = scratch("matched");
    let config = setup(&root, ActorAdvantageBaseline::Gae);
    let default = root.join("default");
    gradient_training::run_new(&config, &default, Some(1)).unwrap();
    let mut explicit = read(&config);
    explicit["actor_advantage_baseline"] = Value::from("gae");
    write(&config, &explicit);
    let omitted = root.join("explicit");
    gradient_training::run_new(&config, &omitted, Some(1)).unwrap();
    let base = read(&default.join("checkpoint.json"));
    assert_eq!(base, read(&omitted.join("checkpoint.json")));
    assert!(base.get("initial_reference").is_none());
    assert!(
        read(&default.join("report.json"))
            .get("initial_reference")
            .is_none()
    );
    explicit["actor_advantage_baseline"] = Value::from("initial_reference");
    write(&config, &explicit);
    let reference = root.join("reference");
    gradient_training::run_new(&config, &reference, Some(1)).unwrap();
    let r = read(&reference.join("checkpoint.json"));
    for key in [
        "rng",
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
    ] {
        assert_eq!(base[key], r[key], "{key}");
    }
    assert_eq!(
        r["completed_episodes"].as_u64().unwrap() - base["completed_episodes"].as_u64().unwrap(),
        2
    );
    assert_eq!(
        r["native_ticks"].as_u64().unwrap() - base["native_ticks"].as_u64().unwrap(),
        r["initial_reference"]["native_ticks"].as_u64().unwrap()
    );
}

#[test]
fn native_case_seed_rows_drive_sampled_deltas_before_actor_normalization() {
    let root = scratch("native-deltas");
    let config_path = setup(&root, ActorAdvantageBaseline::InitialReference);
    let mut config: GradientTrainingConfig = serde_json::from_value(read(&config_path)).unwrap();
    let mut raid: EpisodeConfig = serde_json::from_value(read(&root.join("train.json"))).unwrap();
    raid.name = "independent-raid".into();
    raid.bots[0].mission = MissionKind::Raid;
    raid.bots[0].region.radius = 2000.0;
    write(&root.join("raid.json"), &raid);
    config.train = vec!["raid.json".into(), "train.json".into()];
    write(&config_path, &research_config::wire(&config));
    let out = root.join("run");
    gradient_training::run_new(&config_path, &out, Some(1)).unwrap();
    let checkpoint = read(&out.join("checkpoint.json"));
    let reference = &checkpoint["initial_reference"];
    assert_eq!(reference["episodes"], 4);
    let history: Value = serde_json::from_str(
        fs::read_to_string(out.join("training.jsonl"))
            .unwrap()
            .lines()
            .next()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(history["initial_reference_episodes"], 4);
    let episodes = history["diagnostics"]["training_episodes"]
        .as_array()
        .unwrap();
    let rows = reference["rows"].as_array().unwrap();
    assert_eq!(episodes.len(), rows.len());
    let mut eligible = 0;
    let mut raw_sum = 0.0;
    for (episode, row) in episodes.iter().zip(rows) {
        let scenario_path = root.join(&config.train[row["case_index"].as_u64().unwrap() as usize]);
        assert_eq!(
            Path::new(episode["scenario"].as_str().unwrap()),
            scenario_path.canonicalize().unwrap()
        );
        assert_eq!(episode["seed"], row["seed"]);
        assert_eq!(episode["initial_reference_score"], row["score"]);
        let delta = episode["score"].as_f64().unwrap() - row["score"].as_f64().unwrap();
        assert_eq!(episode["reference_score_delta"], delta);
        assert_eq!(episode["reference_actor_advantage"], delta / 1000.0);
        let count = episode["unforced_count"].as_u64().unwrap();
        eligible += count;
        raw_sum += f64::from((delta / 1000.0) as f32) * count as f64;
        // Independently score the greedy frozen initial actor via native API.
        let scenario: EpisodeConfig = serde_json::from_value(read(&scenario_path)).unwrap();
        let prepared = PreparedEpisode::new(&scenario).unwrap();
        let initial = ach_core::policy::DensePolicy::from_json(
            &fs::read_to_string(root.join("initial.json")).unwrap(),
        )
        .unwrap();
        let mut greedy = scenario.clone();
        greedy.seed = row["seed"].as_u64().unwrap();
        greedy.bots[0].platoon_policy = ach_core::PlatoonPolicy::Learned;
        greedy.bots[0].platoon_model = Some(initial);
        let metrics = prepared.run_metrics(&greedy).unwrap();
        let outcome = metrics
            .summary
            .outcomes
            .iter()
            .find(|o| o.side == 0)
            .unwrap();
        assert_eq!(
            row["score"],
            ach_train::score_outcome(
                outcome,
                scenario.bots[0].mission,
                prepared.initial_combat_count(&scenario, 0).unwrap(),
                metrics.summary.issued_actions
            )
        );
    }
    assert!(
        eligible > 0,
        "exercise actual sampled multi-action actor decisions"
    );
    let observed = &history["diagnostics"]["ppo"]["raw_actor_advantage"];
    assert_eq!(observed["count"], eligible);
    assert!((observed["mean"].as_f64().unwrap() - raw_sum / eligible as f64).abs() < 1.0e-12);
}

#[test]
fn prepared_relative_bundle_can_move_before_reference_launch_and_resume() {
    let root = scratch("prepared-move");
    let original = root.join("original-bundle");
    fs::create_dir(&original).unwrap();
    setup(&original, ActorAdvantageBaseline::InitialReference);
    let moved = root.join("relocated-bundle");
    fs::rename(&original, &moved).unwrap();
    assert!(!original.exists());
    let out = moved.join("training");
    gradient_training::run_new(&moved.join("config.json"), &out, Some(1)).unwrap();
    let first = read(&out.join("checkpoint.json"));
    assert_eq!(first["initial_reference"]["rows"][0]["case_index"], 0);
    assert!(
        first["initial_reference"]["rows"][0]
            .get("scenario")
            .is_none(),
        "reference row identity uses logical index/content/seed, not absolute path"
    );
    assert_eq!(
        first["config"]["initial_policy"],
        moved
            .join("initial.json")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    gradient_training::resume_run(&out, 1).unwrap();
    assert_eq!(
        first["initial_reference"],
        read(&out.join("checkpoint.json"))["initial_reference"]
    );
}
