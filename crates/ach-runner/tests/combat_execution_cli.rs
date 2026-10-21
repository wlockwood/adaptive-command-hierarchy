use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn execution_override_changes_only_selected_side_and_rejects_invalid_combinations() {
    let root = std::env::temp_dir().join(format!(
        "ach-execution-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let scenario = root.join("scenario.json");
    fs::write(
        &scenario,
        serde_json::to_vec(&ach_minibar::EpisodeConfig {
            max_ticks: 6,
            ..Default::default()
        })
        .unwrap(),
    )
    .unwrap();
    let run = root.join("selected-side");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            scenario.to_str().unwrap(),
            "--combat-execution",
            "synchronized",
            "--learner-side",
            "1",
            "--out",
            run.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(run.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["configuration"]["bots"][0]["combat_execution"],
        "coordinated"
    );
    assert_eq!(
        manifest["configuration"]["bots"][1]["combat_execution"],
        "synchronized"
    );
    for args in [
        vec![
            "--scenario",
            scenario.to_str().unwrap(),
            "--combat-execution",
            "bogus",
        ],
        vec![
            "--inspect",
            run.to_str().unwrap(),
            "--combat-execution",
            "synchronized",
        ],
        vec![
            "--compare-platoons",
            root.to_str().unwrap(),
            "--combat-execution",
            "synchronized",
        ],
        vec![
            "--compare-formations",
            root.to_str().unwrap(),
            "--combat-execution",
            "synchronized",
        ],
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("unknown option"));
    }
}
