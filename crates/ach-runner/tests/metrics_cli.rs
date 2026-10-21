use ach_core::{MissionKind, PlatoonPolicy, Point2, Tick};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

fn scratch() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/metrics-cli-tests")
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

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args(args)
        .output()
        .unwrap()
}

fn success(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn fixture() -> EpisodeConfig {
    let mut c = EpisodeConfig {
        max_ticks: 24,
        ..Default::default()
    };
    c.bots[1].mission = MissionKind::Withdraw;
    c.bots[1].rally = Point2::new(650.0, 220.0);
    c.bots[1].arrival_radius = 80.0;
    for bot in &mut c.bots {
        bot.deadline = Tick(24);
        bot.expires = Tick(36);
    }
    c
}

#[test]
fn compact_cli_matches_full_and_direct_metrics_with_a_selected_side_model() {
    let root = scratch();
    let scenario = root.join("scenario.json");
    let c = fixture();
    fs::write(&scenario, serde_json::to_vec(&c).unwrap()).unwrap();
    let model = ach_core::platoon_policy::new_model(9).unwrap();
    let model_path = root.join("policy.json");
    fs::write(&model_path, model.to_json().unwrap()).unwrap();
    let full = root.join("full");
    let explicit_full = root.join("explicit-full");
    let compact = root.join("compact");
    for (out, evidence) in [
        (&full, None),
        (&explicit_full, Some("full")),
        (&compact, Some("metrics")),
    ] {
        let mut args = vec![
            "--scenario",
            scenario.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
            "--platoon-model",
            model_path.to_str().unwrap(),
            "--learner-side",
            "1",
            "--seed",
            "19",
            "--max-ticks",
            "18",
        ];
        if let Some(mode) = evidence {
            args.extend(["--evidence", mode]);
        }
        success(run(&args));
    }
    let metrics = json(&compact.join("metrics.json"));
    let manifest = json(&full.join("manifest.json"));
    let summary = json(&full.join("summary.json"));
    let referee = json(&full.join("referee.json"));
    assert_eq!(metrics["schema_version"], 1);
    assert_eq!(metrics["evidence"], "metrics");
    assert_eq!(metrics["summary"], summary);
    assert_eq!(json(&explicit_full.join("summary.json")), summary);
    assert_eq!(
        metrics["final_state_hash"],
        referee["state_hashes"].as_array().unwrap().last().unwrap()[1]
    );
    assert_eq!(metrics["configuration"], manifest["configuration"]);
    assert_eq!(
        metrics["configuration"]["bots"][0]["surround_transit"],
        "off"
    );
    assert_eq!(
        metrics["configuration"]["bots"][1]["surround_transit"],
        "off"
    );
    assert_eq!(
        metrics["configuration_fingerprint"],
        manifest["configuration_fingerprint"]
    );
    assert_eq!(metrics["executor_version"], manifest["executor_version"]);
    assert_eq!(metrics["build"], manifest["build"]);
    assert_eq!(metrics["configuration_identity_version"], 2);
    assert_eq!(metrics["fingerprint_algorithm"], "fnv1a64");
    assert!(metrics["model_fingerprints"][0].is_null());
    assert!(
        metrics["model_fingerprints"][1]
            .as_str()
            .is_some_and(|s| s.len() == 16)
    );
    assert!(metrics["profiling"]["world_ns"].is_number());
    let mut resolved = c;
    resolved.seed = 19;
    resolved.max_ticks = 18;
    resolved.bots[1].platoon_policy = PlatoonPolicy::Learned;
    resolved.bots[1].platoon_model = Some(model);
    let direct = PreparedEpisode::new(&resolved)
        .unwrap()
        .run_metrics(&resolved)
        .unwrap();
    assert_eq!(
        metrics["summary"],
        serde_json::to_value(direct.summary).unwrap()
    );
    assert_eq!(
        metrics["objective_success_ticks"],
        serde_json::to_value(direct.objective_success_ticks).unwrap()
    );
    assert_eq!(direct.objective_success_ticks, [None, Some(1)]);
    assert_eq!(metrics["final_state_hash"], direct.final_state_hash);
    let entries: Vec<_> = fs::read_dir(&compact)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, ["metrics.json"]);
    assert!(full.join("replay.html").is_file());
    let before = fs::read(compact.join("metrics.json")).unwrap();
    let overwrite = run(&[
        "--scenario",
        scenario.to_str().unwrap(),
        "--evidence",
        "metrics",
        "--out",
        compact.to_str().unwrap(),
    ]);
    assert!(!overwrite.status.success());
    assert!(String::from_utf8_lossy(&overwrite.stderr).contains("output already exists"));
    assert_eq!(fs::read(compact.join("metrics.json")).unwrap(), before);
}

#[test]
fn invalid_metrics_requests_create_no_output_directory() {
    let root = scratch();
    let scenario = root.join("scenario.json");
    fs::write(&scenario, serde_json::to_vec(&fixture()).unwrap()).unwrap();
    let invalid_model = root.join("invalid-model.json");
    fs::write(&invalid_model, "{}").unwrap();
    for (label, mut args, diagnostic) in [
        (
            "unknown",
            vec![
                "--scenario",
                scenario.to_str().unwrap(),
                "--evidence",
                "compact",
            ],
            "invalid evidence",
        ),
        (
            "inspect",
            vec!["--inspect", root.to_str().unwrap(), "--evidence", "metrics"],
            "cannot combine",
        ),
        (
            "formations",
            vec![
                "--compare-formations",
                root.to_str().unwrap(),
                "--evidence",
                "metrics",
            ],
            "cannot combine",
        ),
        (
            "platoons",
            vec![
                "--compare-platoons",
                root.to_str().unwrap(),
                "--evidence",
                "metrics",
            ],
            "cannot combine",
        ),
        (
            "missing-scenario",
            vec![
                "--scenario",
                "missing-881-scenario.json",
                "--evidence",
                "metrics",
            ],
            "",
        ),
        (
            "invalid-model",
            vec![
                "--scenario",
                scenario.to_str().unwrap(),
                "--evidence",
                "metrics",
                "--platoon-model",
                invalid_model.to_str().unwrap(),
            ],
            "invalid platoon model",
        ),
    ] {
        let out = root.join(label);
        args.extend(["--out", out.to_str().unwrap()]);
        let result = run(&args);
        assert!(!result.status.success(), "{label}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(diagnostic),
            "{label}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!out.exists(), "{label} created output");
    }
}
