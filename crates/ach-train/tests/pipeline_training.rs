#[path = "support/research_config.rs"]
mod research_config;

use ach_core::Tick;
use ach_minibar::EpisodeConfig;
use ach_train::{
    RewardProfile,
    gradient_training::{GradientAlgorithm, GradientTrainingConfig, run_new},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture() -> PathBuf {
    static NEXT_FIXTURE: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "ach-pipeline-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
    ));
    fs::create_dir(&root).unwrap();
    for name in ["train", "development"] {
        let mut episode = EpisodeConfig {
            name: name.into(),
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
        hidden: 2,
        epochs: 2,
        batch_size: 16,
        scripted_baselines: false,
        record_initial_state: true,
        reward_profile: RewardProfile::ResourceValueV1,
        ..GradientTrainingConfig::default()
    };
    fs::write(
        root.join("config.json"),
        serde_json::to_vec(&research_config::wire(&config)).unwrap(),
    )
    .unwrap();
    root
}
fn read(path: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
// Start the rollout/update compatibility tests with a version-zero snapshot.
// The production job interface deliberately rejects new snapshot initialization.
fn initial_snapshot(root: &Path) -> Value {
    let batch = root.join("fixture-batch");
    run_new(&root.join("config.json"), &batch, Some(1)).unwrap();
    let mut state = read(batch.join("initial-state.json"))["checkpoint"].clone();
    assert_eq!(state["completed_iterations"], 0);
    assert_eq!(state["baselines"], json!([]));
    state["completed_episodes"] = json!(0);
    state["native_ticks"] = json!(0);
    let actor = ach_core::policy::DensePolicy::from_json(&state["actor"].to_string())
        .unwrap()
        .to_json()
        .unwrap();
    let snapshot = json!({"schema_version":1, "model_version":0, "parent_snapshot_sha256":null,
        "used_job_ids":[], "state":state});
    let checkpoint = serde_json::to_vec_pretty(&snapshot).unwrap();
    let dir = root.join("initial");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("checkpoint.json"), &checkpoint).unwrap();
    fs::write(dir.join("actor.json"), &actor).unwrap();
    json!({
        "model_version": 0,
        "checkpoint_sha256": minibar::learn::content_hash::sha256(&checkpoint),
        "actor_sha256": minibar::learn::content_hash::sha256(actor.as_bytes()),
    })
}
fn job(root: &Path, name: &str, value: Value) -> Output {
    let path = root.join(format!("{name}.job.json"));
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    Command::new(env!("CARGO_BIN_EXE_ach-train"))
        .args(["--pipeline-job"])
        .arg(path)
        .arg("--out")
        .arg(root.join(name))
        .output()
        .unwrap()
}
fn success(root: &Path, name: &str, value: Value) -> Value {
    let output = job(root, name, value);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    read(root.join(name).join("result.json"))
}
fn rejected(root: &Path, name: &str, value: Value, reason: &str) {
    let prior_result = fs::read(root.join(name).join("result.json")).ok();
    let output = job(root, name, value);
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(reason),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(root.join(name).join("result.json")).ok(),
        prior_result
    );
}

// Catches fresh optimizer state on every job, accepting stale/duplicate episodes,
// incorrect policy binding, and publishing a success receipt before validation.
#[test]
fn real_pipeline_preserves_state_and_rejects_unbound_experience() {
    let root = fixture();
    let initial = initial_snapshot(&root);
    assert_eq!(initial["model_version"], 0);
    for (key, file) in [
        ("checkpoint_sha256", "checkpoint.json"),
        ("actor_sha256", "actor.json"),
    ] {
        assert_eq!(
            initial[key],
            minibar::learn::content_hash::sha256(
                &fs::read(root.join("initial").join(file)).unwrap()
            )
        );
    }
    let initial_state = read(root.join("initial/checkpoint.json"));
    assert_eq!(initial_state["state"]["actor_optimizer"]["step"], 0);
    assert_eq!(initial_state["state"]["critic_optimizer"]["step"], 0);
    let rollout = json!({"schema_version":1,"operation":"rollout","snapshot":"initial/checkpoint.json","scenario":"train.json","seed":7,"sampler_seed":19,"job_id":"episode-0"});
    let result = success(&root, "rollout", rollout.clone());
    assert_eq!(result["snapshot_sha256"], initial["checkpoint_sha256"]);
    assert!(
        result["native_ticks"]
            .as_u64()
            .is_some_and(|ticks| ticks > 0 && ticks <= 20)
    );
    assert!(result["decision_count"].as_u64().unwrap() > 0);
    let update = json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":["rollout/experience.json"]});
    let first = success(&root, "update", update.clone());
    assert_eq!(first["model_version"], 1);
    assert_eq!(first["accepted_episodes"], 1);
    assert!(first.get("ppo_diagnostics").is_none());
    assert!(first["critic_optimizer_steps"].as_u64().unwrap() > 0);
    rejected(
        &root,
        "duplicate",
        json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":["rollout/experience.json","rollout/experience.json"]}),
        "duplicate",
    );
    rejected(
        &root,
        "stale",
        json!({"schema_version":1,"operation":"update","snapshot":"update/checkpoint.json","experiences":["rollout/experience.json"]}),
        "snapshot",
    );
    let mut malformed = read(root.join("rollout/experience.json"));
    malformed["decisions"][0]["inputs"][0] = Value::Null;
    fs::write(
        root.join("malformed.json"),
        serde_json::to_vec(&malformed).unwrap(),
    )
    .unwrap();
    rejected(
        &root,
        "malformed",
        json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":["malformed.json"]}),
        "invalid",
    );
    let mut second_rollout = rollout;
    second_rollout["snapshot"] = "update/checkpoint.json".into();
    second_rollout["job_id"] = "episode-1".into();
    success(&root, "rollout2", second_rollout);
    let second = success(
        &root,
        "update2",
        json!({"schema_version":1,"operation":"update","snapshot":"update/checkpoint.json","experiences":["rollout2/experience.json"]}),
    );
    assert_eq!(second["model_version"], 2);
    assert!(
        second["critic_optimizer_steps"].as_u64().unwrap()
            > first["critic_optimizer_steps"].as_u64().unwrap()
    );
    let evaluation = success(
        &root,
        "evaluate",
        json!({"schema_version":1,"operation":"evaluate","policy":"update2/actor.json","scenario":"development.json","seed":11,"reward_profile":"resource_value_v1"}),
    );
    assert_eq!(evaluation["policy_sha256"], second["actor_sha256"]);
    assert!(evaluation["score"].as_f64().unwrap().is_finite());
    assert_eq!(evaluation["resource_valid"], true);
    // Batch and pipeline actors share the standalone actor JSON interface.
    fs::copy(
        root.join("update2/actor.json"),
        root.join("batch-actor.json"),
    )
    .unwrap();
    let standalone = success(
        &root,
        "standalone",
        json!({"schema_version":1,"operation":"evaluate","policy":"batch-actor.json","scenario":"development.json","seed":11,"reward_profile":"resource_value_v1"}),
    );
    assert_eq!(standalone["score"], evaluation["score"]);
    rejected(&root, "update", update, "existing");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn pipeline_rejects_corrupted_policy_evidence_and_changed_scenarios() {
    let root = fixture();
    initial_snapshot(&root);
    success(
        &root,
        "rollout",
        json!({"schema_version":1,"operation":"rollout","snapshot":"initial/checkpoint.json","scenario":"train.json","seed":7,"sampler_seed":19,"job_id":"episode-0"}),
    );
    let original = read(root.join("rollout/experience.json"));
    for (name, pointer, value, reason) in [
        ("version", "/model_version", json!(1), "snapshot"),
        (
            "distribution",
            "/decisions/0/log_probability",
            json!(123.0),
            "distribution",
        ),
        ("side", "/side", json!(1), "binding"),
        ("schema", "/schema_version", json!(2), "schema"),
        ("reward", "/reward", Value::Null, "invalid"),
    ] {
        let mut corrupt = original.clone();
        *corrupt.pointer_mut(pointer).unwrap() = value;
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&corrupt).unwrap(),
        )
        .unwrap();
        rejected(
            &root,
            name,
            json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":[format!("{name}.json")]}),
            reason,
        );
    }
    rejected(
        &root,
        "empty",
        json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":[]}),
        "experiences",
    );
    // The snapshot's original training data is frozen, and each fresh rollout
    // scenario additionally binds its complete scenario/map/catalog manifest.
    let mut scenario = read(root.join("train.json"));
    scenario["name"] = "mutated".into();
    fs::write(
        root.join("train.json"),
        serde_json::to_vec(&scenario).unwrap(),
    )
    .unwrap();
    rejected(
        &root,
        "changed",
        json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":["rollout/experience.json"]}),
        "binding",
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn pipeline_capability_is_additive_and_schema_is_strict() {
    let output = Command::new(env!("CARGO_BIN_EXE_ach-train"))
        .arg("--training-capabilities")
        .output()
        .unwrap();
    let capabilities: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        capabilities["episode_schedule"]
            .as_array()
            .unwrap()
            .contains(&json!("input_order"))
    );
    assert_eq!(capabilities["pipeline_job_schema_version"], 1);
    let root = fixture();
    rejected(
        &root,
        "schema",
        json!({"schema_version":2,"operation":"initialize","config":"config.json"}),
        "schema",
    );
    rejected(
        &root,
        "unknown",
        json!({"schema_version":1,"operation":"initialize","config":"config.json","typo":true}),
        "unknown",
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn pipeline_retains_diagnostics_from_a_real_update_when_requested() {
    let root = fixture();
    let path = root.join("config.json");
    let mut config = read(&path);
    config["diagnostics"] = true.into();
    fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    initial_snapshot(&root);
    success(&root, "rollout", json!({"schema_version":1,"operation":"rollout","snapshot":"initial/checkpoint.json","scenario":"train.json","seed":7,"sampler_seed":19,"job_id":"diagnostic-episode"}));
    let update = success(&root, "update", json!({"schema_version":1,"operation":"update","snapshot":"initial/checkpoint.json","experiences":["rollout/experience.json"]}));
    assert_eq!(update["ppo_diagnostics"]["schema_version"], 1);
    assert_eq!(update["ppo_diagnostics"]["source"], "train_ppo");
    assert!(update["ppo_diagnostics"]["statistics"].is_object());
    assert!(update["actor_advantage"]["eligible"].as_u64().unwrap() > 0);
    assert_eq!(update["actor_advantage_unclassified_eligible"], update["actor_advantage"]["eligible"]);
    assert!(update.get("actor_advantage_by_stratum").is_none(), "the bundled map is unclassified");
    assert_eq!(update["accepted_episodes"], 1);
    assert_eq!(read(root.join("update/checkpoint.json"))["state"]["completed_episodes"], 1);
    let _ = fs::remove_dir_all(root);
}
