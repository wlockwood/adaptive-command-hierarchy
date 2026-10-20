use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

fn scratch() -> PathBuf {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/baseline-cli-tests")
        .join(format!(
            "{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
    fs::create_dir_all(&path).unwrap();
    path
}

fn fixture() -> (PathBuf, PathBuf) {
    let root = scratch();
    let scenarios = root.join("scenarios");
    fs::create_dir(&scenarios).unwrap();
    let mut c = ach_minibar::EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    for bot in &mut c.bots {
        bot.deadline = ach_core::Tick(10);
        bot.expires = ach_core::Tick(30);
    }
    fs::write(scenarios.join("tiny.json"), serde_json::to_vec(&c).unwrap()).unwrap();
    (root, scenarios)
}

fn runner(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ach-runner"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn matched_suite_emits_seven_selectors_on_both_seeds_without_per_episode_exports() {
    let (root, scenarios) = fixture();
    let out = root.join("comparison");
    let result = runner(&[
        "--compare-formations",
        scenarios.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("baseline-report.json")).unwrap()).unwrap();
    let rows = report["results"].as_array().unwrap();
    assert_eq!(rows.len(), 14);
    assert_eq!(report["cases"].as_array().unwrap().len(), 2);
    assert_eq!(report["learner_side"], 0);
    assert_eq!(report["seed_sensitivity"]["scenario_files"], 1);
    assert_eq!(report["seed_sensitivity"]["groups_with_multiple_seeds"], 7);
    assert_eq!(
        report["seed_sensitivity"]["groups_with_identical_reported_metrics"],
        7
    );
    for seed in [7, 19] {
        let matched: Vec<_> = rows.iter().filter(|row| row["seed"] == seed).collect();
        assert_eq!(matched.len(), 7);
        for selector in [
            "heuristic",
            "tactical",
            "charge",
            "hold",
            "orbit",
            "encircle",
            "kite",
        ] {
            let row = matched
                .iter()
                .find(|row| row["selector"] == selector)
                .unwrap();
            assert_eq!(
                row["opponent_fingerprint"],
                matched[0]["opponent_fingerprint"]
            );
            assert_eq!(
                row["base_configuration_fingerprint"],
                matched[0]["base_configuration_fingerprint"]
            );
            assert_eq!(row["summary"]["rejected"], 0);
            if selector == "heuristic" || selector == "tactical" {
                assert!(row["formations"]["named_mode_request_share"].is_null());
            } else {
                assert!(
                    row["formations"]["requested"][selector]
                        .as_u64()
                        .unwrap_or(0)
                        > 0,
                    "{selector}: {row}"
                );
            }
        }
    }
    assert!(report["provenance"]["build"]["ach"]["content_fingerprint"].is_string());
    assert_eq!(report["selectors"].as_array().unwrap().len(), 7);
    assert!(
        report["paired_comparisons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|pair| pair["selector"] == "tactical")
    );
    for case in report["hindsight_diagnostic"]["cases"].as_array().unwrap() {
        for field in [
            "requested_mission_successful_fixed_modes",
            "final_mission_successful_fixed_modes",
        ] {
            assert!(case[field].as_array().unwrap().iter().all(|mode| {
                ["charge", "hold", "orbit", "encircle", "kite"].contains(&mode.as_str().unwrap())
            }));
        }
    }
    assert_eq!(
        fs::read_dir(&out).unwrap().count(),
        1,
        "comparison writes only compact report"
    );
    let original = fs::read(out.join("baseline-report.json")).unwrap();
    assert!(
        !runner(&[
            "--compare-formations",
            scenarios.to_str().unwrap(),
            "--out",
            out.to_str().unwrap()
        ])
        .status
        .success()
    );
    assert_eq!(
        fs::read(out.join("baseline-report.json")).unwrap(),
        original
    );
}

#[test]
fn paired_report_includes_regressions_after_authorized_mission_revision() {
    let (root, scenarios) = fixture();
    fs::write(
        scenarios.join("tiny.json"),
        include_str!("../../../examples/delay.json"),
    )
    .unwrap();
    let out = root.join("revised-missions");
    let result = runner(&[
        "--compare-formations",
        scenarios.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("baseline-report.json")).unwrap()).unwrap();
    let encircle = report["paired_comparisons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["selector"] == "encircle")
        .unwrap();
    let results = report["results"].as_array().unwrap();
    let regression_ids = |outcome_field: &str| {
        let mut ids = Vec::new();
        for candidate in results.iter().filter(|row| row["selector"] == "encircle") {
            let reference = results
                .iter()
                .find(|row| {
                    row["case_id"] == candidate["case_id"] && row["selector"] == "heuristic"
                })
                .unwrap();
            let candidate_success = match outcome_field {
                "requested" => candidate["requested_mission_success"].as_bool().unwrap(),
                "final" => candidate["summary"]["outcomes"][0]["success"]
                    .as_bool()
                    .unwrap(),
                _ => unreachable!(),
            };
            let reference_success = match outcome_field {
                "requested" => reference["requested_mission_success"].as_bool().unwrap(),
                "final" => reference["summary"]["outcomes"][0]["success"]
                    .as_bool()
                    .unwrap(),
                _ => unreachable!(),
            };
            if !candidate_success && reference_success {
                ids.push(candidate["case_id"].as_u64().unwrap() as usize);
            }
        }
        serde_json::json!(ids)
    };
    assert_eq!(
        encircle["requested_mission_regression_cases"],
        regression_ids("requested")
    );
    assert_eq!(
        encircle["final_mission_regression_cases"],
        regression_ids("final")
    );
    let changed_ids: Vec<_> = results
        .iter()
        .filter(|row| row["selector"] == "encircle")
        .filter(|candidate| {
            candidate["final_mission_changed"] == true
                || results.iter().any(|reference| {
                    reference["case_id"] == candidate["case_id"]
                        && reference["selector"] == "heuristic"
                        && reference["final_mission_changed"] == true
                })
        })
        .map(|row| row["case_id"].as_u64().unwrap())
        .collect();
    assert_eq!(
        encircle["mission_changed_cases"],
        serde_json::json!(changed_ids)
    );
    assert_eq!(
        report["seed_sensitivity"]["groups_with_identical_reported_metrics"],
        7
    );
    assert_eq!(report["seed_sensitivity"]["seed_variation_observed"], false);
    assert!(
        report["selectors"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|row| !["heuristic", "tactical"].contains(&row["selector"].as_str().unwrap()))
            .all(|row| row["named_mode_request_share"]
                .as_f64()
                .is_some_and(|share| (0.0..=1.0).contains(&share)))
    );
}

#[test]
fn comparison_accepts_uppercase_json_and_names_directory_errors() {
    let (root, scenarios) = fixture();
    fs::rename(scenarios.join("tiny.json"), scenarios.join("TINY.JSON")).unwrap();
    let out = root.join("uppercase");
    let result = runner(&[
        "--compare-formations",
        scenarios.to_str().unwrap(),
        "--seed",
        "7",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let missing = root.join("missing-scenarios");
    let error = runner(&[
        "--compare-formations",
        missing.to_str().unwrap(),
        "--out",
        root.join("missing-out").to_str().unwrap(),
    ]);
    assert!(!error.status.success());
    assert!(String::from_utf8_lossy(&error.stderr).contains("missing-scenarios"));
}

#[test]
fn comparison_runs_external_development_families_with_observed_seed_variation() {
    let root = scratch();
    let scenarios =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/selection-development");
    let out = root.join("development");
    let result = runner(&[
        "--compare-formations",
        scenarios.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("baseline-report.json")).unwrap()).unwrap();
    assert_eq!(report["results"].as_array().unwrap().len(), 8 * 2 * 7);
    assert_eq!(report["seed_sensitivity"]["scenario_files"], 8);
    assert_eq!(report["seed_sensitivity"]["seed_variation_observed"], true);
    assert_eq!(report["reference_selector"], "heuristic");
    assert_eq!(
        report["candidate_selectors"],
        serde_json::json!(["tactical"])
    );
    assert_eq!(report["fixed_mode_selectors"].as_array().unwrap().len(), 5);
    assert!(
        report["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["summary"]["rejected"] == 0)
    );
    assert!(report["cases"].as_array().unwrap().iter().all(|case| {
        case["configuration"]["catalog_path"]
            .as_str()
            .is_some_and(|path| PathBuf::from(path).is_absolute())
    }));
}

#[test]
fn selected_side_and_seed_change_only_the_learner_policy() {
    let (root, scenarios) = fixture();
    let out = root.join("comparison");
    let result = runner(&[
        "--compare-formations",
        scenarios.to_str().unwrap(),
        "--seed",
        "23",
        "--learner-side",
        "1",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("baseline-report.json")).unwrap()).unwrap();
    assert_eq!(report["learner_side"], 1);
    assert_eq!(report["results"].as_array().unwrap().len(), 7);
    assert!(
        report["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["seed"] == 23)
    );
    for row in report["results"].as_array().unwrap() {
        let selector = row["selector"].as_str().unwrap();
        if !["heuristic", "tactical"].contains(&selector) {
            assert!(
                row["formations"]["requested"][selector]
                    .as_u64()
                    .unwrap_or(0)
                    > 0
            );
        }
    }
}

#[test]
fn single_episode_selector_is_recorded_and_executed() {
    let (root, scenarios) = fixture();
    let out = root.join("orbit");
    let result = runner(&[
        "--scenario",
        scenarios.join("tiny.json").to_str().unwrap(),
        "--selector",
        "orbit",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["configuration"]["bots"][0]["selector"], "orbit");
    assert!(
        manifest["configuration"]["bots"][1]
            .get("selector")
            .is_none()
    );
    let records = fs::read_to_string(out.join("decisions.jsonl")).unwrap();
    assert!(
        records
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
            .any(|record| record["side"] == 0
                && record["squads"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|squad| squad["requested"] == "orbit"))
    );
    assert!(out.join("replay.html").exists());
}

#[test]
fn comparison_refuses_invalid_inputs_and_mixed_modes_before_output_creation() {
    let (root, scenarios) = fixture();
    for extras in [
        vec!["--learner-side", "2"],
        vec!["--selector", "orbit"],
        vec!["--max-ticks", "3"],
        vec!["--scenario", "missing.json"],
        vec!["--inspect", "missing"],
    ] {
        let out = root.join(format!("invalid-{}", extras[0].trim_start_matches('-')));
        let mut args = vec![
            "--compare-formations",
            scenarios.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ];
        args.extend(extras);
        assert!(!runner(&args).status.success());
        assert!(!out.exists());
    }
    let out = root.join("invalid-selector");
    assert!(
        !runner(&[
            "--scenario",
            scenarios.join("tiny.json").to_str().unwrap(),
            "--selector",
            "banana",
            "--out",
            out.to_str().unwrap()
        ])
        .status
        .success()
    );
    assert!(!out.exists());
    fs::write(scenarios.join("bad.json"), r#"{"schema_version":99}"#).unwrap();
    let out = root.join("invalid-scenario");
    assert!(
        !runner(&[
            "--compare-formations",
            scenarios.to_str().unwrap(),
            "--out",
            out.to_str().unwrap()
        ])
        .status
        .success()
    );
    assert!(!out.exists());
}

#[test]
fn comparison_resolves_relative_map_and_fingerprints_its_content() {
    let (root, scenarios) = fixture();
    let map_path = root.join("map.json");
    let mut map = serde_json::json!({"map_name":"first","map_size":[1024,512],"water_level":0,"terrain":{"heights":[[0,0],[0,0]],"movement_classes":{"BOT":[[true,true],[true,true]]}},"metal_spots":[],"geothermal_spots":[]});
    let scenario_path = scenarios.join("tiny.json");
    let mut config: ach_minibar::EpisodeConfig =
        serde_json::from_slice(&fs::read(&scenario_path).unwrap()).unwrap();
    config.map_path = Some("../map.json".into());
    for bot in &mut config.bots {
        bot.region.radius = 2000.0;
    }
    fs::write(scenario_path, serde_json::to_vec(&config).unwrap()).unwrap();
    let mut fingerprints = vec![];
    for revision in ["first", "second"] {
        map["map_name"] = revision.into();
        fs::write(&map_path, serde_json::to_vec(&map).unwrap()).unwrap();
        let out = root.join(revision);
        let result = runner(&[
            "--compare-formations",
            scenarios.to_str().unwrap(),
            "--seed",
            "7",
            "--out",
            out.to_str().unwrap(),
        ]);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let report: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("baseline-report.json")).unwrap()).unwrap();
        assert!(
            PathBuf::from(
                report["cases"][0]["configuration"]["map_path"]
                    .as_str()
                    .unwrap()
            )
            .is_absolute()
        );
        fingerprints.push(
            report["cases"][0]["external_sources"]["map_fingerprint"]
                .as_str()
                .expect("external map content fingerprint")
                .to_owned(),
        );
    }
    assert_ne!(fingerprints[0], fingerprints[1]);
}
