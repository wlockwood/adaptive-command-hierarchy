use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn approach_override_is_recorded_for_only_the_selected_side() {
    let root = std::env::temp_dir().join(format!(
        "ach-withdrawal-cli-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let mut scenario = ach_minibar::EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    for bot in &mut scenario.bots {
        bot.deadline = ach_core::Tick(12);
        bot.expires = ach_core::Tick(18);
        bot.platoon_policy = ach_core::PlatoonPolicy::Coordinated;
        bot.mission = ach_core::MissionKind::Withdraw;
    }
    let source = root.join("scenario.json");
    fs::write(&source, serde_json::to_vec(&scenario).unwrap()).unwrap();
    let out = root.join("run");
    let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--scenario",
            source.to_str().unwrap(),
            "--withdrawal-approach",
            "direct",
            "--learner-side",
            "1",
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
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["configuration"]["bots"][1]["withdrawal_approach"],
        "direct"
    );
    assert!(
        manifest["configuration"]["bots"][0]
            .get("withdrawal_approach")
            .is_none()
    );
    let invalid = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--inspect",
            out.to_str().unwrap(),
            "--withdrawal-approach",
            "direct",
        ])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    let invalid = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args([
            "--compare-platoons",
            "examples/bar-platoon-curriculum/development",
            "--withdrawal-approach",
            "direct",
        ])
        .output()
        .unwrap();
    assert!(!invalid.status.success());
    let _ = fs::remove_dir_all(root);
}
