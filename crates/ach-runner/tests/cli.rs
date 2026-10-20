use std::{fs, path::PathBuf, process::Command};
fn scratch() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/cli-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&p).unwrap();
    p
}
#[test]
fn valid_cli_writes_complete_artifacts_and_refuses_overwrite() {
    let root = scratch();
    let input = root.join("scenario.json");
    let out = root.join("result");
    let c = ach_minibar::EpisodeConfig {
        max_ticks: 6,
        ..Default::default()
    };
    fs::write(&input, serde_json::to_vec(&c).unwrap()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    for f in [
        "manifest.json",
        "summary.json",
        "decisions.jsonl",
        "referee.json",
        "actions.jsonl",
    ] {
        assert!(out.join(f).is_file(), "missing {f}");
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["build"]["source_identity_stage"], "cargo-build");
    for project in ["ach", "minibar"] {
        assert!(manifest["build"][project]["content_fingerprint"].is_string());
        assert!(manifest["current_worktree"][project]["content_fingerprint"].is_string());
    }
    assert_eq!(
        manifest["current_worktree"]["identity_stage"],
        "artifact-write"
    );
    let executable = fs::read(env!("CARGO_BIN_EXE_ach-runner")).unwrap();
    let expected = executable.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(
        manifest["executable"]["content_fingerprint"],
        format!("{expected:016x}")
    );
    assert_eq!(manifest["executable"]["size_bytes"], executable.len());
    let first = fs::read(out.join("summary.json")).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            input.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert_eq!(first, fs::read(out.join("summary.json")).unwrap());
}
#[test]
fn invalid_config_and_options_fail_before_output_creation() {
    let root = scratch();
    let input = root.join("bad.json");
    let out = root.join("result");
    for bad in [
        serde_json::json!({"schema_version":99}),
        serde_json::json!({"max_ticks":0}),
        serde_json::json!({"bots":[{"cadences":{"operations":0}},{}]}),
        serde_json::json!({"catalog_path":"missing.json"}),
    ] {
        fs::write(&input, bad.to_string()).unwrap();
        let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args([
                "--scenario",
                input.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(!r.status.success());
        assert!(!out.exists());
        assert!(!r.stderr.is_empty());
    }
    let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .arg("--unknown")
        .output()
        .unwrap();
    assert!(!r.status.success());
}
#[test]
fn help_is_successful_and_actionable() {
    let r = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(r.status.success());
    assert!(String::from_utf8_lossy(&r.stdout).contains("--scenario"));
}
