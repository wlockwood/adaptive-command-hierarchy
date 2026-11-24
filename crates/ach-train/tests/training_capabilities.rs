use std::process::Command;

#[test]
fn capabilities_are_pure_json_without_output_artifacts() {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ach-training-capabilities-{}-{nonce}",
        std::process::id()
    ));
    std::fs::create_dir(&dir).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-train"))
        .current_dir(&dir)
        .arg("--training-capabilities")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"schema_version": 1,
            "episode_schedule": ["input_order", "longest_estimated_work_first_v1"],
            "initial_phase_fusion": ["separate", "dev_train_first_rollout_v1"],
            "parallel_initial_reference": {"supported": true, "default": false, "actor_advantage_baseline": "initial_reference"},
            "activity_schema_version": 2,
            "pipeline_job_schema_version": 1})
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    std::fs::remove_dir(&dir).unwrap();
}

#[test]
fn capabilities_reject_extra_arguments_including_help() {
    for extra in ["--help", "--out", "--training-capabilities"] {
        let result = Command::new(env!("CARGO_BIN_EXE_ach-train"))
            .args(["--training-capabilities", extra])
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
    }
}
