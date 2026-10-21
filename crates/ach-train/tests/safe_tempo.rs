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
