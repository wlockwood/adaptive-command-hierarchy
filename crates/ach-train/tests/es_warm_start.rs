use ach_core::policy::DensePolicy;
use ach_core::{Tick, platoon_policy};
use ach_minibar::EpisodeConfig;
use ach_train::{TrainingConfig, resume_run, run_new_research as run_new};
use minibar::learn::content_hash::sha256;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn fixture(label: &str) -> (PathBuf, PathBuf, DensePolicy) {
    let root = std::env::temp_dir().join(format!(
        "ach-985-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    for (name, seed) in [("train", 7), ("development", 11)] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            seed,
            max_ticks: 30,
            ..EpisodeConfig::default()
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
    let config = TrainingConfig {
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        population: 2,
        workers: 1,
        generations: 1,
        ..TrainingConfig::default()
    };
    let mut json = serde_json::to_value(config).unwrap();
    json["initial_policy"] = "start.json".into();
    let path = root.join("training.json");
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let mut model = platoon_policy::new_model(0).unwrap();
    for (i, value) in model.parameters.iter_mut().enumerate() {
        *value = (i as f32 % 7.0 - 3.0) * 0.125;
    }
    fs::write(root.join("start.json"), model.to_json().unwrap()).unwrap();
    (root, path, model)
}
fn json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn omitted_and_null_initial_policy_preserve_default_serialization() {
    let default = serde_json::to_value(TrainingConfig::default()).unwrap();
    assert!(default.get("initial_policy").is_none());
    let mut explicit = default.clone();
    explicit["initial_policy"] = serde_json::Value::Null;
    let decoded: TrainingConfig = serde_json::from_value(explicit).unwrap();
    assert_eq!(serde_json::to_value(decoded).unwrap(), default);
    let omitted: TrainingConfig = serde_json::from_value(default.clone()).unwrap();
    assert_eq!(serde_json::to_value(omitted).unwrap(), default);
}

#[test]
fn relative_warm_policy_is_bound_and_split_resume_is_exact() {
    let (root, config, _) = fixture("resume");
    let split = root.join("split");
    let direct = root.join("direct");
    run_new(&config, &split, Some(1)).unwrap();
    let before = fs::read(split.join("checkpoint.json")).unwrap();
    let checkpoint = json(&split.join("checkpoint.json"));
    let model_path = root.join("start.json");
    let bytes = fs::read(&model_path).unwrap();
    let manifest = checkpoint["bundle_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["role"] == "initial_policy")
        .unwrap();
    assert_eq!(manifest["sha256"], sha256(&bytes));
    assert_eq!(
        manifest["path"],
        serde_json::to_value(model_path.canonicalize().unwrap()).unwrap()
    );
    assert_eq!(
        checkpoint["config"]["initial_policy"],
        serde_json::to_value(root.canonicalize().unwrap().join("start.json")).unwrap()
    );
    // Even semantically identical JSON with different bytes is a different input.
    let mut changed = bytes.clone();
    changed.extend_from_slice(b"\n ");
    fs::write(&model_path, &changed).unwrap();
    assert!(resume_run(&split, 1).is_err());
    assert_eq!(fs::read(split.join("checkpoint.json")).unwrap(), before);
    let changed_run = root.join("changed-bytes");
    run_new(&config, &changed_run, Some(1)).unwrap();
    assert_ne!(
        json(&changed_run.join("checkpoint.json"))["bundle_fingerprint"],
        checkpoint["bundle_fingerprint"]
    );
    fs::write(&model_path, b"invalid json").unwrap();
    assert!(resume_run(&split, 1).is_err());
    fs::rename(&model_path, root.join("temporarily-moved.json")).unwrap();
    assert!(resume_run(&split, 1).is_err());
    fs::write(&model_path, &bytes).unwrap();
    resume_run(&split, 1).unwrap();
    run_new(&config, &direct, Some(2)).unwrap();
    let resumed = json(&split.join("checkpoint.json"));
    let uninterrupted = json(&direct.join("checkpoint.json"));
    assert_eq!(resumed, uninterrupted);
    assert_eq!(
        fs::read(split.join("research-best-policy.json")).unwrap(),
        fs::read(direct.join("research-best-policy.json")).unwrap()
    );
    assert_eq!(resumed["es"]["generation"], 2);
}

#[test]
fn incompatible_or_invalid_initial_policy_refuses_without_output() {
    let (root, config, model) = fixture("refusal");
    let valid = serde_json::to_value(&model).unwrap();
    let mut cases = vec![];
    for field in [
        "schema_version",
        "feature_schema",
        "hidden",
        "input_names",
        "action_names",
        "parameters",
    ] {
        let mut changed = valid.clone();
        match field {
            "schema_version" => changed[field] = 99.into(),
            "feature_schema" => changed[field] = "wrong".into(),
            "hidden" => {
                changed = serde_json::to_value(platoon_policy::new_model(1).unwrap()).unwrap()
            }
            "input_names" | "action_names" => changed[field].as_array_mut().unwrap().swap(0, 1),
            "parameters" => {
                changed[field].as_array_mut().unwrap().pop();
            }
            _ => unreachable!(),
        }
        cases.push((field, serde_json::to_vec(&changed).unwrap()));
    }
    cases.push(("malformed", b"not JSON".to_vec()));
    // JSON cannot encode IEEE NaN/Infinity. Exercise an overflowing numeric literal.
    let overflow = model.to_json().unwrap().replacen("-0.375", "1e999", 1);
    cases.push(("nonfinite", overflow.into_bytes()));
    for (name, bytes) in cases {
        fs::write(root.join("start.json"), bytes).unwrap();
        let output = root.join(name);
        let error = run_new(&config, &output, None).unwrap_err();
        assert!(
            !error.contains("unknown field"),
            "must validate the actual model: {error}"
        );
        assert!(!output.exists(), "invalid {name} created output");
    }
    fs::rename(root.join("start.json"), root.join("removed.json")).unwrap();
    let output = root.join("missing");
    assert!(run_new(&config, &output, None).is_err());
    assert!(!output.exists());
}

#[test]
fn explicit_initial_theta_and_best_models_are_the_supplied_policy() {
    let (root, config, mut model) = fixture("initial");
    model.parameters.fill(0.375);
    fs::write(root.join("start.json"), model.to_json().unwrap()).unwrap();
    let mut controls = json(&config);
    // Perturbations/updates round away at these nonzero f32 weights. The
    // checkpoint after one generation therefore exposes the initial center.
    controls["sigma"] = serde_json::json!(1e-30);
    controls["learning_rate"] = serde_json::json!(1e-30);
    fs::write(&config, serde_json::to_vec(&controls).unwrap()).unwrap();
    let output = root.join("initial");
    run_new(&config, &output, None).unwrap();
    let checkpoint = json(&output.join("checkpoint.json"));
    assert_eq!(
        checkpoint["es"]["theta"],
        serde_json::to_value(&model.parameters).unwrap()
    );
    assert_eq!(
        checkpoint["best_model"],
        serde_json::to_value(&model).unwrap()
    );
    assert_eq!(
        fs::read_to_string(output.join("research-best-policy.json")).unwrap(),
        model.to_json().unwrap()
    );
    assert_eq!(checkpoint["best_generation"], 0);
}
