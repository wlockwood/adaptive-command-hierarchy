use ach_core::{CombatExecution, StationOrdering, TravelFormation, TravelPrediction};
use ach_minibar::EpisodeConfig;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/line-identity-tests")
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

fn runner(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args(args)
        .output()
        .unwrap()
}

fn assert_success(result: &Output) {
    assert!(
        result.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn record_and_inspect(root: &Path, label: &str, config: &EpisodeConfig) -> Value {
    let source = root.join(format!("{label}.json"));
    let out = root.join(label);
    fs::write(&source, serde_json::to_vec(config).unwrap()).unwrap();
    assert_success(&runner(&[
        Path::new("--scenario"),
        &source,
        Path::new("--out"),
        &out,
    ]));
    let replay: Value =
        serde_json::from_slice(&fs::read(out.join("replay.json")).unwrap()).unwrap();
    assert_eq!(replay["final_tick"], 3);
    assert_eq!(replay["verified_ticks"], 3);
    let inspected = out.join("checked.html");
    let result = runner(&[Path::new("--inspect"), &out, Path::new("--out"), &inspected]);
    assert_success(&result);
    assert!(String::from_utf8_lossy(&result.stdout).contains("Verified recording"));
    assert!(inspected.is_file());
    serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap()
}

#[test]
fn line_records_all_eight_executor_identities_and_preserves_the_opponent() {
    let root = scratch();
    let base = EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    };
    let encoded = serde_json::to_value(&base).unwrap();
    assert!(
        encoded["bots"]
            .as_array()
            .unwrap()
            .iter()
            .all(|bot| { bot.get("travel_formation").is_none() })
    );
    let assigned = record_and_inspect(&root, "assigned", &base);
    assert_eq!(
        assigned["executor_version"],
        "deterministic-five-modes-geometric-flanks-v10"
    );
    assert_eq!(
        assigned["configuration"]["bots"][0]["travel_formation"],
        "assigned"
    );
    assert_eq!(
        assigned["configuration"]["bots"][1]["travel_formation"],
        "assigned"
    );
    let mut fingerprints = BTreeSet::new();
    fingerprints.insert(
        assigned["configuration_fingerprint"]
            .as_str()
            .unwrap()
            .to_owned(),
    );
    let mut all_flags_fingerprint = String::new();

    // Published artifact compatibility contract, authored independently of the
    // runner's execution_identity helper.
    for (sync, turn, approach, version) in [
        (false, false, false, "advance-line-v20"),
        (true, false, false, "synchronized-advance-line-v21"),
        (false, true, false, "turn-aware-advance-line-v22"),
        (
            true,
            true,
            false,
            "synchronized-turn-aware-advance-line-v23",
        ),
        (false, false, true, "approach-advance-line-v24"),
        (true, false, true, "synchronized-approach-advance-line-v25"),
        (false, true, true, "turn-aware-approach-advance-line-v26"),
        (
            true,
            true,
            true,
            "synchronized-turn-aware-approach-advance-line-v27",
        ),
    ] {
        let mut c = base.clone();
        c.bots[0].travel_formation = TravelFormation::Line;
        if sync {
            c.bots[0].combat_execution = CombatExecution::Synchronized;
        }
        if turn {
            c.bots[0].travel_prediction = TravelPrediction::TurnAware;
        }
        if approach {
            c.bots[0].station_ordering = StationOrdering::Approach;
        }
        let manifest = record_and_inspect(&root, version, &c);
        assert_eq!(manifest["configuration_identity_version"], 2);
        assert_eq!(
            manifest["executor_version"],
            format!("deterministic-five-modes-{version}")
        );
        let bots = &manifest["configuration"]["bots"];
        assert_eq!(bots[0]["travel_formation"], "line");
        assert_eq!(
            bots[0]["combat_execution"],
            if sync { "synchronized" } else { "coordinated" }
        );
        assert_eq!(
            bots[0]["travel_prediction"],
            if turn { "turn_aware" } else { "nominal" }
        );
        assert_eq!(
            bots[0]["station_ordering"],
            if approach { "approach" } else { "stable" }
        );
        assert_eq!(bots[1], assigned["configuration"]["bots"][1]);
        let fingerprint = manifest["configuration_fingerprint"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            fingerprints.insert(fingerprint.clone()),
            "duplicate identity for {version}"
        );
        if sync && turn && approach {
            all_flags_fingerprint = fingerprint;
        }
    }
    assert_eq!(fingerprints.len(), 9);

    let mut swapped = base;
    swapped.bots[1].travel_formation = TravelFormation::Line;
    swapped.bots[1].combat_execution = CombatExecution::Synchronized;
    swapped.bots[1].travel_prediction = TravelPrediction::TurnAware;
    swapped.bots[1].station_ordering = StationOrdering::Approach;
    let manifest = record_and_inspect(&root, "side-one-line", &swapped);
    assert_eq!(
        manifest["executor_version"],
        "deterministic-five-modes-synchronized-turn-aware-approach-advance-line-v27"
    );
    assert_eq!(
        manifest["configuration"]["bots"][0],
        assigned["configuration"]["bots"][0]
    );
    assert_eq!(
        manifest["configuration"]["bots"][1]["travel_formation"],
        "line"
    );
    assert_ne!(manifest["configuration_fingerprint"], all_flags_fingerprint);
}

#[test]
fn historical_line_and_unknown_formation_fail_before_creating_artifacts() {
    let root = scratch();
    let mut c = EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    };
    c.bots[0].combat_execution = CombatExecution::Historical;
    c.bots[0].travel_formation = TravelFormation::Line;
    let historical = serde_json::to_value(c).unwrap();
    let mut unknown = serde_json::to_value(EpisodeConfig {
        max_ticks: 3,
        ..Default::default()
    })
    .unwrap();
    unknown["bots"][1]["travel_formation"] = "unknown-formation".into();
    for (label, scenario, diagnostic) in [
        ("historical-line", historical, "InvalidInput"),
        ("unknown-formation", unknown, "unknown variant"),
    ] {
        let source = root.join(format!("{label}.json"));
        let out = root.join(label);
        fs::write(&source, serde_json::to_vec(&scenario).unwrap()).unwrap();
        let result = runner(&[Path::new("--scenario"), &source, Path::new("--out"), &out]);
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains(diagnostic));
        assert!(!out.exists(), "invalid {label} created output artifacts");
    }
}
