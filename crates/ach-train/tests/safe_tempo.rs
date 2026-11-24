use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::TrainingConfig;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture() -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "ach-992-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    for name in ["train", "development"] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            max_ticks: 30,
            ..Default::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(20);
            bot.expires = Tick(30);
        }
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let model = platoon_policy::new_model(0).unwrap();
    fs::write(root.join("start.json"), model.to_json().unwrap()).unwrap();
    let config = TrainingConfig {
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7, 9],
        development_seeds: vec![11],
        population: 2,
        workers: 2,
        generations: 1,
        initial_policy: Some("start.json".into()),
        ..Default::default()
    };
    let path = root.join("config.json");
    fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
    (root, path)
}
fn cli(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ach-train"))
        .args(args)
        .output()
        .unwrap()
}
fn launch(config: &Path, output: &Path, n: &str) {
    let result = cli(&[
        "--safe-tempo-config",
        config.to_str().unwrap(),
        "--research-only",
        "--out",
        output.to_str().unwrap(),
        "--generations",
        n,
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
fn resume(output: &Path) -> std::process::Output {
    cli(&[
        "--safe-tempo-resume",
        output.to_str().unwrap(),
        "--generations",
        "1",
    ])
}
fn read(path: PathBuf) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
#[test]
fn reference_safe_incumbent_counts_and_split_resume_are_exact() {
    let (root, config) = fixture();
    let split = root.join("split");
    let direct = root.join("direct");
    launch(&config, &split, "1");
    let reference = fs::read(split.join("safe-tempo-reference.json")).unwrap();
    let first = read(split.join("safe-tempo-checkpoint.json"));
    assert_eq!(first["mode"], "safe_tempo_v1");
    assert_eq!(first["research_only"], true);
    assert!(first["data_usage"].as_str().unwrap().contains("not qualified"));
    assert_eq!(read(split.join("safe-tempo-progress.json"))["promotion_status"], "research_only_unqualified");
    assert_eq!(first["completed_episodes"], 12);
    assert_eq!(first["reference_episodes"], 3);
    assert_eq!(first["candidate_evaluations"], 2);
    assert_eq!(first["center_evaluations"], 1);
    assert_eq!(first["safe_key"]["timing_ticks"], 0);
    assert_eq!(first["safe_generation"], 0);
    assert_eq!(
        fs::read(split.join("safe-policy.json")).unwrap(),
        fs::read(root.join("start.json")).unwrap()
    );
    assert!(split.join("raw-development-best-policy.json").exists());
    let result = resume(&split);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    launch(&config, &direct, "2");
    let final_state = read(split.join("safe-tempo-checkpoint.json"));
    assert_eq!(final_state, read(direct.join("safe-tempo-checkpoint.json")));
    assert_eq!(final_state["completed_episodes"], 21);
    assert_eq!(final_state["reference_episodes"], 3);
    assert_eq!(final_state["es"]["generation"], 2);
    assert_eq!(
        fs::read(split.join("safe-tempo-reference.json")).unwrap(),
        reference
    );
    assert_eq!(
        fs::read(split.join("safe-policy.json")).unwrap(),
        fs::read(direct.join("safe-policy.json")).unwrap()
    );
}
#[test]
fn infeasible_initial_policy_is_refused_unless_explicitly_allowed() {
    let (root, config) = fixture();
    // An episode that ends before its mission deadline violates the duration gate for every
    // case, so the initial policy cannot be a feasible reference.
    for name in ["train", "development"] {
        let path = root.join(format!("{name}.json"));
        let mut episode: EpisodeConfig = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        episode.max_ticks = 10;
        fs::write(&path, serde_json::to_vec(&episode).unwrap()).unwrap();
    }
    let refused = root.join("refused");
    let result = cli(&[
        "--safe-tempo-config",
        config.to_str().unwrap(),
        "--research-only",
        "--out",
        refused.to_str().unwrap(),
        "--generations",
        "1",
    ]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("infeasible"));
    assert!(!refused.exists());
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    json["allow_infeasible_reference"] = true.into();
    let allowed_config = root.join("allowed.json");
    fs::write(&allowed_config, serde_json::to_vec(&json).unwrap()).unwrap();
    let split = root.join("allowed-split");
    launch(&allowed_config, &split, "1");
    let first = read(split.join("safe-tempo-checkpoint.json"));
    assert_eq!(first["config"]["allow_infeasible_reference"], true);
    assert_ne!(first["safe_key"]["case_violations"], 0);
    assert_eq!(first["safe_generation"], 0);
    assert!(!split.join("safe-policy.json").exists());
    assert!(split.join("search-policy.json").exists());
    assert_eq!(
        read(split.join("safe-tempo-progress.json"))["has_feasible_incumbent"],
        false
    );
    let result = resume(&split);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    // Default configs never serialize the new field.
    let default_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert!(default_json.get("allow_infeasible_reference").is_none());
    assert!(default_json.get("safe_search").is_none());
}

#[test]
fn opt_in_v2_search_resume_is_exact_and_charges_only_proposals() {
    for (mode, reward_tiebreak, multiscale, preserve_reference) in [
        ("adaptive", false, false, false),
        ("fixed_center", false, false, false),
        ("adaptive", true, false, false),
        ("fixed_center", true, false, false),
        ("adaptive", true, true, false),
        ("fixed_center", true, true, false),
        ("adaptive", false, false, true),
    ] {
        let (root, config) = fixture();
        let model = platoon_policy::new_model_v2(8).unwrap();
        fs::write(root.join("start.json"), model.to_json().unwrap()).unwrap();
        let mut controls = read(config.clone());
        controls["hidden"] = 8.into();
        controls["safe_search"] = serde_json::json!({"mode":mode,"output_bias_sigma":{"pincer":1.5},"input_weight_sigma":{"mission_raid":0.1}});
        if reward_tiebreak {
            controls["safe_search"]["bootstrap_reward_tiebreak"] = true.into();
        }
        if preserve_reference {
            controls["safe_search"]["bootstrap_preserve_reference"] = true.into();
        }
        if multiscale {
            controls["safe_search"]["pair_scale_multipliers"] =
                serde_json::json!([1.0, 0.3, 0.1, 0.03]);
        }
        fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
        let split = root.join("search-split");
        let direct = root.join("search-direct");
        launch(&config, &split, "1");
        let result = resume(&split);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        launch(&config, &direct, "2");
        let state = read(split.join("safe-tempo-checkpoint.json"));
        assert_eq!(state, read(direct.join("safe-tempo-checkpoint.json")));
        assert_eq!(state["candidate_evaluations"], 4);
        assert_eq!(state["center_evaluations"], 0);
        assert_eq!(state["completed_episodes"], 15);
        assert_eq!(state["search_state"]["generation"], 2);
        assert_eq!(state["es"]["generation"], 0);
        assert_eq!(state["safe_model"]["feature_schema"], model.feature_schema);
        if preserve_reference {
            assert_eq!(
                state["search_state"]["center"],
                state["safe_model"]["parameters"]
            );
            assert!(state["search_state"]["adoptions"].as_u64().unwrap() <= 2);
            assert!(state["last_reference_guarded_proposals"].as_u64().unwrap() <= 2);
            assert_eq!(
                read(split.join("safe-tempo-progress.json"))["last_reference_guarded_proposals"],
                state["last_reference_guarded_proposals"]
            );
            let evidence = read(split.join("safe-tempo-safe-evidence.json"));
            assert_eq!(evidence["rows"], state["safe_rows"]);
            assert_eq!(
                read(split.join("safe-policy.json"))["parameters"],
                state["safe_model"]["parameters"]
            );
        } else {
            assert_eq!(
                state["search_state"]["center"],
                serde_json::to_value(&model.parameters).unwrap()
            );
            assert_eq!(state["search_state"]["adoptions"], 0);
            assert!(state.get("last_reference_guarded_proposals").is_none());
        }
        if multiscale {
            assert_eq!(
                state["config"]["safe_search"]["pair_scale_multipliers"],
                controls["safe_search"]["pair_scale_multipliers"]
            );
        } else {
            assert!(
                state["config"]["safe_search"]
                    .get("pair_scale_multipliers")
                    .is_none()
            );
        }
        assert_eq!(
            read(split.join("safe-tempo-progress.json"))["has_feasible_incumbent"],
            true
        );
        let progress = read(split.join("safe-tempo-progress.json"));
        if reward_tiebreak {
            let expected: f64 = state["safe_rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["raw_score"].as_f64().unwrap())
                .sum();
            assert_eq!(progress["bootstrap_reward_sum"].as_f64().unwrap(), expected);
            assert_eq!(
                progress["search_progress_generation"],
                state["safe_generation"]
            );
        } else {
            assert!(progress.get("bootstrap_reward_sum").is_none());
            assert!(
                state["config"]["safe_search"]
                    .get("bootstrap_reward_tiebreak")
                    .is_none()
            );
        }
        if multiscale {
            let path = split.join("safe-tempo-checkpoint.json");
            let mut changed = state.clone();
            changed["config"]["safe_search"]["pair_scale_multipliers"] = serde_json::json!([1.0]);
            fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
            let before = fs::read(&path).unwrap();
            assert!(!resume(&split).status.success());
            assert_eq!(fs::read(&path).unwrap(), before);
        }
    }
}

#[test]
fn reference_guard_resume_rejects_internally_consistent_regression_evidence() {
    use minibar::learn::content_hash::sha256;
    let (root, config) = fixture();
    let mut controls = read(config.clone());
    controls["allow_infeasible_reference"] = true.into();
    controls["safe_search"] =
        serde_json::json!({"mode":"adaptive","bootstrap_preserve_reference":true});
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    let output = root.join("guarded-resume");
    launch(&config, &output, "1");
    let path = output.join("safe-tempo-checkpoint.json");
    let mut checkpoint = read(path.clone());
    assert_eq!(checkpoint["safe_key"]["case_violations"], 0);
    checkpoint["safe_rows"][0]["violations"] = serde_json::json!(["requested_goal_failed"]);
    checkpoint["safe_key"]["case_violations"] = 1.into();
    checkpoint["last_center_key"] = checkpoint["safe_key"].clone();
    let evidence_path = output.join("safe-tempo-safe-evidence.json");
    let mut evidence = read(evidence_path.clone());
    evidence["key"] = checkpoint["safe_key"].clone();
    evidence["rows"] = checkpoint["safe_rows"].clone();
    let evidence_bytes = serde_json::to_vec(&evidence).unwrap();
    checkpoint["safe_evidence_sha256"] = sha256(&evidence_bytes).into();
    fs::write(&evidence_path, &evidence_bytes).unwrap();
    fs::copy(
        output.join("safe-policy.json"),
        output.join("search-policy.json"),
    )
    .unwrap();
    let before = serde_json::to_vec(&checkpoint).unwrap();
    fs::write(&path, &before).unwrap();
    let result = resume(&output);
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr)
            .contains("bootstrap incumbent violates reference preservation"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert_eq!(fs::read(&evidence_path).unwrap(), evidence_bytes);
}

#[test]
fn scenario_seed_overrides_keep_exact_case_counts_and_resume_identity() {
    let (root, config) = fixture();
    let mut controls = read(config.clone());
    assert!(controls.get("scenario_seed_overrides").is_none());
    controls["development_seeds"] = serde_json::json!([11, 13]);
    controls["scenario_seed_overrides"] = serde_json::json!({"./train.json":[17,19,23]});
    controls["safe_search"] = serde_json::json!({"mode":"adaptive"});
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    let split = root.join("override-split");
    let direct = root.join("override-direct");
    launch(&config, &split, "1");
    let first = read(split.join("safe-tempo-checkpoint.json"));
    assert_eq!(first["reference_episodes"], 5);
    assert_eq!(first["completed_episodes"], 15);
    let rows = read(split.join("safe-tempo-reference.json"));
    let rows = rows["rows"].as_array().unwrap();
    assert_eq!(
        rows.iter()
            .filter(|r| r["partition"] == "train")
            .map(|r| r["seed"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![17, 19, 23]
    );
    assert_eq!(
        rows.iter()
            .filter(|r| r["partition"] == "development")
            .map(|r| r["seed"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        vec![11, 13]
    );
    let resumed = resume(&split);
    assert!(
        resumed.status.success(),
        "{}",
        String::from_utf8_lossy(&resumed.stderr)
    );
    launch(&config, &direct, "2");
    let checkpoint = split.join("safe-tempo-checkpoint.json");
    assert_eq!(
        read(checkpoint.clone()),
        read(direct.join("safe-tempo-checkpoint.json"))
    );
    assert_eq!(read(checkpoint.clone())["completed_episodes"], 25);
    let mut changed = read(checkpoint.clone());
    let map = changed["config"]["scenario_seed_overrides"]
        .as_object_mut()
        .unwrap();
    *map.values_mut().next().unwrap() = serde_json::json!([29]);
    fs::write(&checkpoint, serde_json::to_vec(&changed).unwrap()).unwrap();
    let before = fs::read(&checkpoint).unwrap();
    assert!(!resume(&split).status.success());
    assert_eq!(fs::read(&checkpoint).unwrap(), before);
    // Ordinary ES must not silently ignore the safe-tempo-only case selection.
    controls.as_object_mut().unwrap().remove("safe_search");
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    let ordinary = root.join("ordinary");
    let rejected = cli(&[
        "--config",
        config.to_str().unwrap(),
        "--out",
        ordinary.to_str().unwrap(),
    ]);
    assert!(!rejected.status.success());
    assert!(!ordinary.exists());
}

#[test]
fn infeasible_reward_tiebreak_resume_keeps_bootstrap_evidence_and_progress() {
    let (root, config) = fixture();
    for name in ["train", "development"] {
        let path = root.join(format!("{name}.json"));
        let mut episode: EpisodeConfig = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        episode.max_ticks = 10;
        fs::write(&path, serde_json::to_vec(&episode).unwrap()).unwrap();
    }
    let mut controls = read(config.clone());
    controls["allow_infeasible_reference"] = true.into();
    controls["safe_search"] =
        serde_json::json!({"mode":"adaptive","bootstrap_reward_tiebreak":true});
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    let split = root.join("reward-bootstrap-split");
    let direct = root.join("reward-bootstrap-direct");
    launch(&config, &split, "1");
    let result = resume(&split);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    launch(&config, &direct, "2");
    let checkpoint = read(split.join("safe-tempo-checkpoint.json"));
    assert_eq!(checkpoint, read(direct.join("safe-tempo-checkpoint.json")));
    let progress = read(split.join("safe-tempo-progress.json"));
    let expected: f64 = checkpoint["safe_rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["raw_score"].as_f64().unwrap())
        .sum();
    assert_eq!(progress["bootstrap_reward_sum"].as_f64().unwrap(), expected);
    assert_eq!(
        progress["search_progress_generation"],
        checkpoint["safe_generation"]
    );
    assert_eq!(progress["has_feasible_incumbent"], false);
    assert!(!split.join("safe-policy.json").exists());
    assert!(split.join("search-policy.json").exists());
}

#[test]
fn pending_generation_recovers_before_resume_after_artifact_or_checkpoint_publish() {
    use minibar::learn::content_hash::sha256;
    let (root, config) = fixture();
    let next = root.join("transaction-next");
    let direct = root.join("transaction-direct");
    launch(&config, &next, "2");
    launch(&config, &direct, "3");
    for stop_after in [
        "safe-tempo-safe-evidence.json",
        "safe-tempo-checkpoint.json",
    ] {
        let interrupted = root.join(format!("transaction-{}", stop_after.replace('.', "-")));
        launch(&config, &interrupted, "1");
        let previous = fs::read(interrupted.join("safe-tempo-checkpoint.json")).unwrap();
        let mut payloads = serde_json::Map::new();
        for name in [
            "safe-tempo-safe-evidence.json",
            "safe-policy.json",
            "raw-development-best-policy.json",
            "safe-tempo-progress.json",
            "safe-tempo-checkpoint.json",
        ] {
            let bytes = fs::read(next.join(name)).unwrap();
            payloads.insert(name.into(), serde_json::json!({"sha256":sha256(&bytes),"content":String::from_utf8(bytes).unwrap()}));
        }
        let journal = serde_json::json!({"schema_version":1,"previous_checkpoint_sha256":sha256(&previous),"payloads":payloads});
        fs::write(
            interrupted.join("safe-tempo-pending.json"),
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();
        for name in [
            "safe-tempo-safe-evidence.json",
            "safe-policy.json",
            "raw-development-best-policy.json",
            "safe-tempo-progress.json",
            "safe-tempo-checkpoint.json",
        ] {
            fs::copy(next.join(name), interrupted.join(name)).unwrap();
            if name == stop_after {
                break;
            }
        }
        let before_checkpoint = fs::read(interrupted.join("safe-tempo-checkpoint.json")).unwrap();
        let before_evidence = fs::read(interrupted.join("safe-tempo-safe-evidence.json")).unwrap();
        let mut corrupt = journal.clone();
        corrupt["payloads"]["safe-policy.json"]["content"] = "{}".into();
        fs::write(
            interrupted.join("safe-tempo-pending.json"),
            serde_json::to_vec(&corrupt).unwrap(),
        )
        .unwrap();
        assert!(!resume(&interrupted).status.success());
        assert_eq!(
            fs::read(interrupted.join("safe-tempo-checkpoint.json")).unwrap(),
            before_checkpoint
        );
        assert_eq!(
            fs::read(interrupted.join("safe-tempo-safe-evidence.json")).unwrap(),
            before_evidence
        );
        fs::write(
            interrupted.join("safe-tempo-pending.json"),
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();
        let result = resume(&interrupted);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            read(interrupted.join("safe-tempo-checkpoint.json")),
            read(direct.join("safe-tempo-checkpoint.json"))
        );
        assert!(!interrupted.join("safe-tempo-pending.json").exists());
        let committed = fs::read(interrupted.join("safe-tempo-checkpoint.json")).unwrap();
        fs::write(
            interrupted.join("safe-tempo-pending.json"),
            serde_json::to_vec(&journal).unwrap(),
        )
        .unwrap();
        assert!(!resume(&interrupted).status.success());
        assert_eq!(
            fs::read(interrupted.join("safe-tempo-checkpoint.json")).unwrap(),
            committed
        );
    }
}
#[test]
fn aggregate_loss_cap_is_recorded_resumable_and_absent_by_default() {
    let (root, config) = fixture();
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    assert!(json.get("aggregate_loss_cap").is_none());
    json["aggregate_loss_cap"] = 3.into();
    let capped = root.join("capped.json");
    fs::write(&capped, serde_json::to_vec(&json).unwrap()).unwrap();
    let output = root.join("capped-run");
    launch(&capped, &output, "1");
    let state = read(output.join("safe-tempo-checkpoint.json"));
    assert_eq!(state["config"]["aggregate_loss_cap"], 3);
    assert_eq!(state["safe_key"]["excess_loss_units"], 0);
    let result = resume(&output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
fn mutated_missing_reference_and_model_refuse_without_checkpoint_mutation() {
    let (root, config) = fixture();
    let output = root.join("run");
    launch(&config, &output, "1");
    let checkpoint = fs::read(output.join("safe-tempo-checkpoint.json")).unwrap();
    for path in [
        output.join("safe-tempo-reference.json"),
        root.join("start.json"),
        root.join("train.json"),
    ] {
        let original = fs::read(&path).unwrap();
        let mut changed = original.clone();
        changed.extend_from_slice(b"\n ");
        fs::write(&path, changed).unwrap();
        assert!(!resume(&output).status.success());
        assert_eq!(
            fs::read(output.join("safe-tempo-checkpoint.json")).unwrap(),
            checkpoint
        );
        let moved = path.with_extension("moved");
        fs::rename(&path, &moved).unwrap();
        assert!(!resume(&output).status.success());
        assert_eq!(
            fs::read(output.join("safe-tempo-checkpoint.json")).unwrap(),
            checkpoint
        );
        fs::write(&path, original).unwrap();
    }
    assert!(resume(&output).status.success());
}
#[test]
fn missing_explicit_initializer_and_invalid_baseline_create_no_outputs() {
    let (root, config) = fixture();
    let mut value = read(config.clone());
    value.as_object_mut().unwrap().remove("initial_policy");
    fs::write(&config, serde_json::to_vec(&value).unwrap()).unwrap();
    let output = root.join("missing");
    let result = cli(&[
        "--safe-tempo-config",
        config.to_str().unwrap(),
        "--research-only",
        "--out",
        output.to_str().unwrap(),
    ]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("initial_policy"));
    assert!(!output.exists());
    value["initial_policy"] = "start.json".into();
    fs::write(&config, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut scenario = read(root.join("train.json"));
    scenario["max_ticks"] = 5.into();
    fs::write(
        root.join("train.json"),
        serde_json::to_vec(&scenario).unwrap(),
    )
    .unwrap();
    let output = root.join("invalid");
    let result = cli(&[
        "--safe-tempo-config",
        config.to_str().unwrap(),
        "--research-only",
        "--out",
        output.to_str().unwrap(),
    ]);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("reference"));
    assert!(!output.exists());
}

#[test]
fn native_raid_reference_records_eligible_first_success_ticks() {
    use ach_core::{DestructionEvidence, MissionKind, Point2};
    use ach_minibar::SpawnConfig;
    let (root, config) = fixture();
    let mut controls = read(config.clone());
    controls["side"] = 1.into();
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    for name in ["train", "development"] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            max_ticks: 120,
            mission_targets: [None, Some("target".into())],
            ..Default::default()
        };
        episode.bots[1].mission = MissionKind::Raid;
        episode.bots[1].destruction_evidence = DestructionEvidence::Witnessed;
        for bot in &mut episode.bots {
            bot.deadline = Tick(120);
            bot.expires = Tick(130);
            bot.region.radius = 2000.0;
        }
        for sensor in &mut episode.sensors {
            sensor.sight = 1000.0;
        }
        for (spawn, position) in episode.spawns.iter_mut().zip([
            Point2::new(800.0, 100.0),
            Point2::new(800.0, 150.0),
            Point2::new(135.0, 350.0),
            Point2::new(140.0, 370.0),
        ]) {
            spawn.position = position;
        }
        episode.spawns.push(SpawnConfig {
            name: Some("target".into()),
            side: 0,
            definition: "fixture-factory".into(),
            position: Point2::new(120.0, 350.0),
            health_fraction: 0.04,
        });
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let output = root.join("raid");
    launch(&config, &output, "1");
    let reference = read(output.join("safe-tempo-reference.json"));
    let mut sum = 0;
    for row in reference["rows"].as_array().unwrap() {
        let tick = row["first_success_tick"].as_u64().unwrap();
        assert!(tick > 0 && tick <= 120);
        assert_eq!(row["timing_ticks"], tick);
        sum += tick;
        assert!(row["violations"].as_array().unwrap().is_empty());
    }
    let checkpoint = read(output.join("safe-tempo-checkpoint.json"));
    assert_eq!(checkpoint["base_tick_sum"], sum);
    assert!(checkpoint["safe_key"]["timing_ticks"].as_u64().unwrap() <= sum);
}

#[test]
fn resume_uses_stored_nonzero_theta_and_adam_moments_without_reinitializing() {
    use minibar::learn::es::{EsState, EvolutionStrategy};
    let (root, config) = fixture();
    let output = root.join("stored-state");
    launch(&config, &output, "1");
    let path = output.join("safe-tempo-checkpoint.json");
    let mut checkpoint = read(path.clone());
    let mut state: EsState = serde_json::from_value(checkpoint["es"].clone()).unwrap();
    state.theta.fill(0.25);
    state.first_moment.fill(0.01);
    state.second_moment.fill(0.001);
    checkpoint["es"] = serde_json::to_value(&state).unwrap();
    fs::write(&path, serde_json::to_vec(&checkpoint).unwrap()).unwrap();
    let mut expected = EvolutionStrategy::from_state(state).unwrap();
    expected.ask();
    expected.tell(&[0.0, 0.0]).unwrap();
    let result = resume(&output);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let actual: EsState = serde_json::from_value(read(path)["es"].clone()).unwrap();
    assert_eq!(actual, expected.state());
}

#[test]
fn shape_valid_safe_model_key_rows_and_evidence_tampering_refuse_before_writes() {
    let (root, config) = fixture();
    let output = root.join("evidence");
    launch(&config, &output, "1");
    let path = output.join("safe-tempo-checkpoint.json");
    let original = fs::read(&path).unwrap();
    let original_value: serde_json::Value = serde_json::from_slice(&original).unwrap();
    for field in ["safe_model", "safe_key", "safe_rows"] {
        let mut forged = original_value.clone();
        match field {
            "safe_model" => forged[field]["parameters"][0] = 0.25.into(),
            "safe_key" => forged[field]["timing_ticks"] = 1.into(),
            "safe_rows" => forged[field][0]["losses"] = 1.into(),
            _ => unreachable!(),
        }
        let forged_bytes = serde_json::to_vec(&forged).unwrap();
        fs::write(&path, &forged_bytes).unwrap();
        let result = resume(&output);
        assert!(!result.status.success(), "accepted forged {field}");
        assert_eq!(fs::read(&path).unwrap(), forged_bytes);
        fs::write(&path, &original).unwrap();
    }
    let evidence = output.join("safe-tempo-safe-evidence.json");
    let original_evidence = fs::read(&evidence).unwrap();
    let mut forged: serde_json::Value = serde_json::from_slice(&original_evidence).unwrap();
    forged["rows"][0]["losses"] = 1.into();
    fs::write(&evidence, serde_json::to_vec(&forged).unwrap()).unwrap();
    assert!(!resume(&output).status.success());
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::rename(&evidence, output.join("evidence.moved")).unwrap();
    assert!(!resume(&output).status.success());
    assert_eq!(fs::read(&path).unwrap(), original);
    fs::write(&evidence, &original_evidence).unwrap();
    assert!(resume(&output).status.success());
}
