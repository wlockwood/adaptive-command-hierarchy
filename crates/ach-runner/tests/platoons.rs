use std::{fs, path::PathBuf, process::Command};

fn scratch() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/platoon-cli-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn learned_platoon_checkpoint_drives_a_recorded_native_plan_and_replays() {
    let root = scratch();
    let model = ach_core::platoon_policy::new_model(0).unwrap();
    let model_path = root.join("policy.json");
    fs::write(&model_path, model.to_json().unwrap()).unwrap();
    let mut config = ach_minibar::EpisodeConfig {
        max_ticks: 30,
        ..Default::default()
    };
    for bot in &mut config.bots {
        bot.deadline = ach_core::Tick(24);
        bot.expires = ach_core::Tick(30);
    }
    let scenario = root.join("scenario.json");
    fs::write(&scenario, serde_json::to_vec(&config).unwrap()).unwrap();
    let output = root.join("episode");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            scenario.to_str().unwrap(),
            "--platoon-model",
            model_path.to_str().unwrap(),
            "--out",
            output.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["configuration"]["bots"][0]["platoon_policy"],
        "learned"
    );
    assert_eq!(
        manifest["configuration"]["bots"][0]["platoon_model"]["parameters"]
            .as_array()
            .unwrap()
            .len(),
        model.parameters.len()
    );
    let decisions = fs::read_to_string(output.join("decisions.jsonl")).unwrap();
    assert!(
        decisions
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .any(|d| d["side"] == 0
                && d["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["event"] == "platoon_plan")),
        "model must drive the actual platoon, not just appear in configuration"
    );
    assert!(output.join("replay.html").exists());
}

#[test]
fn invalid_model_and_mixed_selector_commands_fail_without_creating_output() {
    let root = scratch();
    let output = root.join("invalid");
    let model = root.join("invalid-model.json");
    fs::write(&model, "{}").unwrap();
    for args in [
        vec![
            "--scenario",
            "examples/raid.json",
            "--platoon-model",
            model.to_str().unwrap(),
        ],
        vec![
            "--compare-formations",
            "examples",
            "--platoon-policy",
            "direct",
        ],
        vec![
            "--scenario",
            "examples/raid.json",
            "--platoon-model",
            model.to_str().unwrap(),
            "--platoon-policy",
            "direct",
        ],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .args(args)
            .args(["--out", output.to_str().unwrap()])
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!output.exists());
    }
}

#[test]
fn matched_platoon_comparison_includes_fixed_plans_and_the_loaded_candidate() {
    let root = scratch();
    let scenarios = root.join("scenarios");
    fs::create_dir(&scenarios).unwrap();
    let mut config = ach_minibar::EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    for bot in &mut config.bots {
        bot.deadline = ach_core::Tick(10);
        bot.expires = ach_core::Tick(12);
    }
    fs::write(
        scenarios.join("tiny.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let model = root.join("policy.json");
    fs::write(
        &model,
        ach_core::platoon_policy::new_model(0)
            .unwrap()
            .to_json()
            .unwrap(),
    )
    .unwrap();
    let out = root.join("assessment");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--compare-platoons",
            scenarios.to_str().unwrap(),
            "--platoon-model",
            model.to_str().unwrap(),
            "--seed",
            "7",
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
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("platoon-report.json")).unwrap()).unwrap();
    assert_eq!(report["cases"][0]["initial_combat"], 2);
    assert!(report["cases"][0].get("initial_armed_combat").is_none());
    let rows = report["results"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().all(
        |row| row["opponent_fingerprint"] == rows[0]["opponent_fingerprint"]
            && row["summary"]["rejected"] == 0
            && row["qualified_success"].is_boolean()
    ));
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
    let candidate = rows.iter().find(|row| row["policy"] == "learned").unwrap();
    assert!(candidate["model_fingerprint"].is_string());
}
