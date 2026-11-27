use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{fork_run, resume_run, run_new};
use serde_json::{Value, json};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture() -> PathBuf {
    static NEXT_FIXTURE: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "ach-gradient-fork-{}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
    ));
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("initial.json"),
        platoon_policy::new_model_v3(0).unwrap().to_json().unwrap(),
    )
    .unwrap();
    for batch in 0..2 {
        for split in ["train", "development"] {
            let mut episode = EpisodeConfig {
                name: format!("b{batch}-{split}"),
                seed: 71 + batch,
                max_ticks: 20,
                ..Default::default()
            };
            for bot in &mut episode.bots {
                bot.deadline = Tick(12);
                bot.expires = Tick(20);
            }
            fs::write(
                root.join(format!("b{batch}-{split}.json")),
                serde_json::to_vec(&episode).unwrap(),
            )
            .unwrap();
        }
    }
    root
}
fn read(path: PathBuf) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn config(root: &std::path::Path, batch: u64) -> PathBuf {
    let path = root.join(format!("config-{batch}.json"));
    fs::write(&path,serde_json::to_vec(&json!({"algorithm":"ppo","reward_profile":"legacy","allow_unsafe_reward":true,"research_only":true,"train":[format!("b{batch}-train.json")],"development":[format!("b{batch}-development.json")],"seeds":[7],"development_seeds":[11],"workers":1,"seed":19,"hidden":0,"iterations":1,"epochs":1,"batch_size":16,"initial_policy":"initial.json","scripted_baselines":false})).unwrap()).unwrap();
    path
}

#[test]
fn fork_preserves_full_learning_state_and_resumes_exactly_on_new_cases() {
    let root = fixture();
    let first = config(&root, 0);
    let source = root.join("source");
    run_new(&first, &source, None).unwrap();
    let prior = read(source.join("checkpoint.json"));
    fs::write(
        root.join("initial-next.json"),
        serde_json::to_vec(&prior["actor"]).unwrap(),
    )
    .unwrap();
    let next = config(&root, 1);
    let mut cfg = read(next.clone());
    cfg["initial_policy"] = "initial-next.json".into();
    fs::write(&next, serde_json::to_vec(&cfg).unwrap()).unwrap();
    let fork = root.join("fork");
    fork_run(&source, &next, &fork, Some(0)).unwrap();
    let now = read(fork.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
    ] {
        assert_eq!(now[key], prior[key], "{key}");
    }
    assert_ne!(now["input_fingerprint"], prior["input_fingerprint"]);
    assert_eq!(now["completed_iterations"], 0);
    let uninterrupted = root.join("uninterrupted");
    fork_run(&source, &next, &uninterrupted, Some(1)).unwrap();
    resume_run(&fork, 1).unwrap();
    let a = read(fork.join("checkpoint.json"));
    let b = read(uninterrupted.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "completed_iterations",
        "completed_episodes",
        "native_ticks",
    ] {
        assert_eq!(a[key], b[key], "{key}");
    }
    assert!(fork.join("fork-source.json").is_file());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn incompatible_or_tampered_fork_is_rejected_before_output() {
    let root = fixture();
    let first = config(&root, 0);
    let source = root.join("source");
    run_new(&first, &source, None).unwrap();
    let prior = read(source.join("checkpoint.json"));
    fs::write(
        root.join("initial-next.json"),
        serde_json::to_vec(&prior["actor"]).unwrap(),
    )
    .unwrap();
    let next = config(&root, 1);
    let mut cfg = read(next.clone());
    cfg["initial_policy"] = "initial-next.json".into();
    cfg["learning_rate"] = 0.02.into();
    fs::write(&next, serde_json::to_vec(&cfg).unwrap()).unwrap();
    let output = root.join("bad");
    assert!(fork_run(&source, &next, &output, Some(1)).is_err());
    assert!(!output.exists());
    cfg.as_object_mut().unwrap().remove("learning_rate");
    fs::write(&next, serde_json::to_vec(&cfg).unwrap()).unwrap();
    fs::write(root.join("b0-train.json"), b"{}").unwrap();
    assert!(fork_run(&source, &next, &output, Some(1)).is_err());
    assert!(!output.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn opt_in_parallel_evaluation_preserves_learning_arithmetic() {
    let root = fixture();
    let path = config(&root, 0);
    let serial = root.join("serial");
    run_new(&path, &serial, None).unwrap();
    let mut cfg = read(path.clone());
    cfg["parallel_evaluation"] = true.into();
    cfg["workers"] = 2.into();
    fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
    let parallel = root.join("parallel");
    run_new(&path, &parallel, None).unwrap();
    let a = read(serial.join("checkpoint.json"));
    let b = read(parallel.join("checkpoint.json"));
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "completed_episodes",
        "native_ticks",
        "best_development_score",
        "best_actor",
    ] {
        assert_eq!(a[key], b[key], "{key}");
    }
    let defaults: ach_train::gradient_training::GradientTrainingConfig =
        serde_json::from_value(json!({})).unwrap();
    let encoded = serde_json::to_value(&defaults).unwrap();
    assert!(defaults.scripted_baselines);
    assert!(!defaults.parallel_evaluation);
    assert!(encoded.get("scripted_baselines").is_none());
    assert!(encoded.get("parallel_evaluation").is_none());
    fs::remove_dir_all(root).unwrap();
}
