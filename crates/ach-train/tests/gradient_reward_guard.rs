use std::{fs, path::Path};
use ach_train::gradient_training::run_new;

fn check_config(path: &Path, config: &str) -> String {
    fs::write(path, config).unwrap();
    run_new(path, &path.with_extension("output"), None).unwrap_err()
}

#[test]
fn fresh_ppo_requires_explicit_safe_contract_or_acknowledgement() {
    let dir = std::env::temp_dir().join(format!("ach-reward-guard-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    assert!(check_config(&path, r#"{"algorithm":"ppo"}"#).contains("explicit reward_profile"));
    assert!(check_config(&path, r#"{"algorithm":"ppo","reward_profile":"resource_value_v2"}"#).contains("allow_unsafe_reward=true"));
    let err = check_config(&path, r#"{"algorithm":"ppo","reward_profile":"resource_value_v2","allow_unsafe_reward":true}"#);
    assert!(err.contains("research_only=true"));
    let err = check_config(&path, r#"{"algorithm":"ppo","reward_profile":"resource_value_v3"}"#);
    assert!(err.contains("research_only=true"));
    let err = check_config(&path, r#"{"algorithm":"ppo","reward_profile":"resource_value_v3","research_only":true}"#);
    assert!(!err.contains("research_only=true"));
    assert!(!path.with_extension("output").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pipeline_cannot_create_unqualified_actor_snapshot() {
    let dir = std::env::temp_dir().join(format!("ach-pipeline-guard-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("job.json");
    fs::write(&path, r#"{"schema_version":1,"operation":"initialize","config":"unused.json"}"#).unwrap();
    let output = dir.join("output");
    let error = ach_train::gradient_training::pipeline::run_job(&path, &output).unwrap_err();
    assert!(error.contains("mission-effect qualification"), "{error}");
    assert!(!output.exists());
    fs::remove_dir_all(dir).unwrap();
}
