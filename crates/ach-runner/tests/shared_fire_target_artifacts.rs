use ach_core::{MissionKind, PlatoonPolicy, SharedFireTarget, Tick};
use ach_minibar::EpisodeConfig;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/shared-fire-artifact-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&root).unwrap();
    root
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn run(scenario: &Path, output: &Path, evidence: Option<&str>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ach-runner"));
    command
        .arg("--scenario")
        .arg(scenario)
        .arg("--out")
        .arg(output);
    if let Some(evidence) = evidence {
        command.args(["--evidence", evidence]);
    }
    command.output().unwrap()
}

fn write_scenario(path: &Path, config: &EpisodeConfig) {
    fs::write(path, serde_json::to_vec(config).unwrap()).unwrap();
}

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn full_and_compact_outputs_disclose_only_the_opted_in_side() {
    let root = scratch();
    let mut off = EpisodeConfig {
        max_ticks: 2,
        ..Default::default()
    };
    off.bots[0].mission = MissionKind::Hold;
    off.bots[0].deadline = Tick(2);
    off.bots[0].expires = Tick(4);
    let off_scenario = root.join("off.json");
    write_scenario(&off_scenario, &off);
    let off_full = root.join("off-full");
    success(run(&off_scenario, &off_full, None));
    let off_manifest = json(&off_full.join("manifest.json"));
    assert!(off_manifest.get("fire_target_overrides").is_none());
    assert_eq!(
        off_manifest["known_limits"],
        serde_json::json!([
            "Loaded weights do not establish learned superiority; compare matched baselines",
            "No BAR/Recoil validation",
            "No explicit focus-fire in bounded formations; uses engine auto acquisition",
            "Fixture ground combat only; no allied-platoon strategy or special abilities",
            "Actor completion and referee outcome can disagree"
        ])
    );
    assert!(
        off_manifest["configuration"]["bots"][0]
            .get("shared_fire_target")
            .is_none()
    );

    let mut enabled = off;
    let side = 0;
    enabled.bots[side].platoon_policy = PlatoonPolicy::Direct;
    enabled.bots[side].combat_execution = ach_core::CombatExecution::Coordinated;
    enabled.bots[side].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
    let scenario = root.join("enabled.json");
    write_scenario(&scenario, &enabled);
    let full = root.join("enabled-full");
    let compact = root.join("enabled-metrics");
    success(run(&scenario, &full, None));
    success(run(&scenario, &compact, Some("metrics")));

    let manifest = json(&full.join("manifest.json"));
    let metrics = json(&compact.join("metrics.json"));
    assert_eq!(
        manifest["fire_target_overrides"].as_array().unwrap().len(),
        1
    );
    assert_eq!(manifest["fire_target_overrides"][0]["side"], side);
    assert_eq!(
        manifest["fire_target_overrides"][0]["contract"],
        "shared-combat-focus-v1"
    );
    assert_eq!(
        metrics["fire_target_overrides"],
        manifest["fire_target_overrides"]
    );
    assert_eq!(
        manifest["configuration"]["bots"][side]["shared_fire_target"],
        "current_combat_focus"
    );
    assert!(
        manifest["configuration"]["bots"][1 - side]
            .get("shared_fire_target")
            .is_none()
    );
    assert_eq!(metrics["configuration"], manifest["configuration"]);
    assert_eq!(
        metrics["configuration_fingerprint"],
        manifest["configuration_fingerprint"]
    );
    assert_eq!(metrics["bundle"], manifest["bundle"]);
    assert_eq!(metrics["executor_version"], manifest["executor_version"]);
    assert_eq!(
        manifest["known_limits"][2],
        "The opt-in shared-combat-focus-v1 requests a soft current-focus preference; native mount, arc, reload, obstruction, and other launch gates still apply, so focus fire is not guaranteed"
    );
}
