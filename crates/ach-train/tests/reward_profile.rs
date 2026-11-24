//! ACH-849 reward profile contracts: config/identity, checkpoint/resume and
//! report visibility for both the ES and the PPO trainers.

use ach_core::{MissionKind, MissionStatus, Point2, Tick, platoon_policy::PolicyTeacher};
use ach_minibar::{EpisodeConfig, SideOutcome};
use ach_train::{
    RewardProfile, SuccessClock, TrainingConfig,
    gradient_training::{self, GradientAlgorithm, GradientTrainingConfig},
    reward::{score_components, score_outcome_for},
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn root(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("ach-reward-{label}-{}-{nonce}", std::process::id()))
}

/// Side 0 already stands inside its own Withdraw rally, so the referee latches
/// success on the first evaluated tick under any learned policy.
fn write_scenarios(root: &Path, mission: MissionKind) {
    fs::create_dir_all(root).unwrap();
    for (name, seed) in [("train", 7), ("development", 11)] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            seed,
            max_ticks: 24,
            ..EpisodeConfig::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(24);
            bot.expires = Tick(36);
        }
        episode.bots[0].mission = mission;
        if mission == MissionKind::Withdraw {
            episode.bots[0].rally = Point2::new(200.0, 220.0);
        }
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
}

fn gradient_config(root: &Path, profile: RewardProfile, iterations: usize) -> PathBuf {
    let config = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 1,
        seed: 19,
        hidden: 2,
        iterations,
        epochs: 2,
        batch_size: 16,
        learning_rate: 0.01,
        critic_learning_rate: 0.01,
        teacher: PolicyTeacher::Coordinated,
        diagnostics: true,
        reward_profile: profile,
        research_only: true,
        allow_unsafe_reward: true,
        ..GradientTrainingConfig::default()
    };
    let path = root.join(format!("gradient-{}.json", profile.name()));
    let mut value = serde_json::to_value(&config).unwrap();
    value["reward_profile"] = profile.name().into();
    fs::write(&path, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
    path
}

fn es_config(root: &Path, profile: RewardProfile) -> PathBuf {
    let config = TrainingConfig {
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        population: 2,
        workers: 2,
        generations: 1,
        reward_profile: profile,
        ..TrainingConfig::default()
    };
    let path = root.join(format!("es-{}.json", profile.name()));
    fs::write(&path, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
    path
}

fn read_json(path: PathBuf) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn rows(dir: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(dir.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|line| {
            let mut row: serde_json::Value = serde_json::from_str(line).unwrap();
            let object = row.as_object_mut().unwrap();
            for key in [
                "elapsed_seconds",
                "episodes_per_second",
                "ticks_per_second",
                "eta_seconds",
            ] {
                object.remove(key);
            }
            row
        })
        .collect()
}

#[test]
fn legacy_is_the_omitted_default_and_roundtrips_without_a_profile_key() {
    for json in [
        serde_json::to_value(TrainingConfig::default()).unwrap(),
        serde_json::to_value(GradientTrainingConfig::default()).unwrap(),
    ] {
        assert!(json.get("reward_profile").is_none(), "{json}");
    }
    let explicit: TrainingConfig = serde_json::from_str(r#"{"reward_profile":"legacy"}"#).unwrap();
    assert_eq!(explicit.reward_profile, RewardProfile::Legacy);
    assert_eq!(
        serde_json::to_string(&explicit).unwrap(),
        serde_json::to_string(&TrainingConfig::default()).unwrap()
    );
    let omitted: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(omitted.reward_profile, RewardProfile::Legacy);

    let v1 = TrainingConfig {
        reward_profile: RewardProfile::SuccessTimeV1,
        ..TrainingConfig::default()
    };
    let encoded = serde_json::to_value(&v1).unwrap();
    assert_eq!(encoded["reward_profile"], "success_time_v1");
    let decoded: TrainingConfig = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.reward_profile, RewardProfile::SuccessTimeV1);
    let gradient_v1 = GradientTrainingConfig {
        reward_profile: RewardProfile::SuccessTimeV1,
        ..GradientTrainingConfig::default()
    };
    let encoded = serde_json::to_value(&gradient_v1).unwrap();
    assert_eq!(encoded["reward_profile"], "success_time_v1");
    let decoded: GradientTrainingConfig = serde_json::from_value(encoded).unwrap();
    assert_eq!(decoded.reward_profile, RewardProfile::SuccessTimeV1);
    assert!(serde_json::from_str::<TrainingConfig>(r#"{"reward_profile":"time"}"#).is_err());
    assert!(
        serde_json::from_str::<GradientTrainingConfig>(r#"{"reward_profile":"time"}"#).is_err()
    );
}

#[test]
fn explicit_legacy_profile_is_required_and_has_stable_optimizer_identity() {
    let dir = root("legacy-identical");
    write_scenarios(&dir, MissionKind::Withdraw);
    let explicit_config = gradient_config(&dir, RewardProfile::Legacy, 2);
    let mut omitted_json = read_json(explicit_config.clone());
    omitted_json.as_object_mut().unwrap().remove("reward_profile");
    let omitted = dir.join("omitted.json");
    fs::write(&omitted, serde_json::to_vec(&omitted_json).unwrap()).unwrap();
    let mut explicit_json = read_json(explicit_config.clone());
    explicit_json["reward_profile"] = "legacy".into();
    let explicit = dir.join("explicit.json");
    fs::write(&explicit, serde_json::to_vec(&explicit_json).unwrap()).unwrap();
    let (a, b) = (dir.join("a"), dir.join("b"));
    assert!(gradient_training::run_new(&omitted, &a, None).unwrap_err().contains("explicit reward_profile"));
    gradient_training::run_new(&explicit_config, &a, None).unwrap();
    gradient_training::run_new(&explicit, &b, None).unwrap();
    let (ca, cb) = (
        read_json(a.join("checkpoint.json")),
        read_json(b.join("checkpoint.json")),
    );
    assert!(ca["config"].get("reward_profile").is_none());
    assert_eq!(ca, cb, "an explicit legacy profile must change nothing");
    assert_eq!(rows(&a), rows(&b));
    assert!(rows(&a)[0].get("reward_profile").is_none());
    assert!(rows(&a)[0].get("development_reward_components").is_none());
    let report = read_json(a.join("report.json"));
    assert_eq!(
        report["reward_contract"],
        "existing retained-goal score_outcome; training terminal reward is score / 1000"
    );
    assert!(
        report["baselines"][0]["stats"]
            .get("reward_components")
            .is_none()
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn success_time_ppo_resume_is_exact_and_a_changed_profile_blocks_resume() {
    let dir = root("ppo-v1");
    write_scenarios(&dir, MissionKind::Withdraw);
    let config = gradient_config(&dir, RewardProfile::SuccessTimeV1, 2);
    let (resumed, direct) = (dir.join("resumed"), dir.join("direct"));
    gradient_training::run_new(&config, &resumed, Some(1)).unwrap();
    gradient_training::resume_run(&resumed, 1).unwrap();
    gradient_training::run_new(&config, &direct, Some(2)).unwrap();
    let (r, d) = (
        read_json(resumed.join("checkpoint.json")),
        read_json(direct.join("checkpoint.json")),
    );
    for key in [
        "actor",
        "critic",
        "actor_optimizer",
        "critic_optimizer",
        "rng",
        "best_actor",
        "best_development_score",
        "input_fingerprint",
        "config",
    ] {
        assert_eq!(r[key], d[key], "resume diverged on {key}");
    }
    assert_eq!(r["config"]["reward_profile"], "success_time_v1");
    assert_eq!(rows(&resumed), rows(&direct));

    // Components are visible in history rows, diagnostics, baselines and report.
    let history = rows(&direct);
    let first = &history[0];
    assert_eq!(first["reward_profile"], "success_time_v1");
    for key in ["train_reward_components", "development_reward_components"] {
        let means = &first[key];
        assert_eq!(means["episodes"], 1, "{key}");
        for field in [
            "primary",
            "survival",
            "time_bonus",
            "action_penalty",
            "total",
        ] {
            assert!(means[field].is_number(), "{key}.{field}");
        }
    }
    let episode = &first["diagnostics"]["training_episodes"][0];
    assert_eq!(episode["reward_profile"], "success_time_v1");
    assert!(episode["reward_components"]["time_status"].is_string());
    // ACH-853: the excess-loss debt is visible and already inside survival.
    assert_eq!(episode["reward_components"]["excess_loss_debt"], 0.0);
    assert!(episode["reward_components"]["survival"].is_number());
    assert!(first["train_reward_components"]["excess_loss_debt"].is_number());
    assert_eq!(episode["score"], episode["reward_components"]["total"]);
    // The withdraw starts on its rally: the referee clock must pay a bonus.
    assert_eq!(episode["reward_components"]["time_status"], "awarded");
    assert!(episode["reward_components"]["time_bonus"].as_f64().unwrap() > 0.0);
    let report = read_json(direct.join("report.json"));
    assert!(
        report["reward_contract"]
            .as_str()
            .unwrap()
            .starts_with("success_time_v1")
    );
    assert!(report["baselines"][0]["stats"]["reward_components"]["episodes"].is_number());

    // Flip the stored profile: the identity fingerprint must refuse it.
    let path = resumed.join("checkpoint.json");
    let original = fs::read(&path).unwrap();
    let mut tampered = read_json(path.clone());
    tampered["config"]
        .as_object_mut()
        .unwrap()
        .remove("reward_profile");
    fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let error = gradient_training::resume_run(&resumed, 1).unwrap_err();
    assert!(error.contains("config changed"), "{error}");
    fs::write(&path, &original).unwrap();
    gradient_training::resume_run(&resumed, 1).unwrap();

    // And the other direction: a Legacy checkpoint cannot adopt the new profile.
    let legacy = dir.join("legacy");
    gradient_training::run_new(
        &gradient_config(&dir, RewardProfile::Legacy, 1),
        &legacy,
        None,
    )
    .unwrap();
    let path = legacy.join("checkpoint.json");
    let mut tampered = read_json(path.clone());
    tampered["config"]["reward_profile"] = "success_time_v1".into();
    fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let error = gradient_training::resume_run(&legacy, 1).unwrap_err();
    assert!(error.contains("config changed"), "{error}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn success_time_changes_scores_but_not_goal_ordering_inputs_for_the_same_policy() {
    let dir = root("score-diff");
    write_scenarios(&dir, MissionKind::Withdraw);
    let legacy = dir.join("legacy");
    let v1 = dir.join("v1");
    gradient_training::run_new(
        &gradient_config(&dir, RewardProfile::Legacy, 1),
        &legacy,
        None,
    )
    .unwrap();
    gradient_training::run_new(
        &gradient_config(&dir, RewardProfile::SuccessTimeV1, 1),
        &v1,
        None,
    )
    .unwrap();
    let (a, b) = (rows(&legacy), rows(&v1));
    // Same seed, same fixture, same initial actor: identical mechanics.
    assert_eq!(a[0]["train_ticks"], b[0]["train_ticks"]);
    assert_eq!(
        a[0]["development_success_rate"],
        b[0]["development_success_rate"]
    );
    // Only the reward differs: the early successful withdraw earns the bonus
    // and the cheaper action penalty.
    let delta =
        b[0]["development_score"].as_f64().unwrap() - a[0]["development_score"].as_f64().unwrap();
    assert!(delta.abs() > 0.0 && delta.abs() < 3.0, "{delta}");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn success_time_es_resume_is_exact_reported_and_blocks_a_changed_profile() {
    use minibar::learn::es::EsState;
    let dir = root("es-v1");
    write_scenarios(&dir, MissionKind::Withdraw);
    let config = es_config(&dir, RewardProfile::SuccessTimeV1);
    let (resumed, direct) = (dir.join("resumed"), dir.join("direct"));
    ach_train::run_new_research(&config, &resumed, Some(1)).unwrap();
    ach_train::resume_run(&resumed, 1).unwrap();
    ach_train::run_new_research(&config, &direct, Some(2)).unwrap();
    let (r, d) = (
        read_json(resumed.join("checkpoint.json")),
        read_json(direct.join("checkpoint.json")),
    );
    let state = |value: &serde_json::Value| -> EsState {
        serde_json::from_value(value["es"].clone()).unwrap()
    };
    assert_eq!(state(&r), state(&d));
    assert_eq!(r["config"]["reward_profile"], "success_time_v1");
    assert_eq!(r["best_development_score"], d["best_development_score"]);
    let report = read_json(direct.join("report.json"));
    assert_eq!(report["reward_contract"]["profile"], "success_time_v1");
    assert!(report["baselines"][0]["stats"]["reward_components"]["episodes"].is_number());
    let history = fs::read_to_string(direct.join("training.jsonl")).unwrap();
    let last: serde_json::Value = serde_json::from_str(history.lines().last().unwrap()).unwrap();
    assert!(
        last["center_development_reward_components"]["time_bonus"]
            .as_f64()
            .unwrap()
            > 0.0
    );

    let path = resumed.join("checkpoint.json");
    let mut tampered = read_json(path.clone());
    tampered["config"]
        .as_object_mut()
        .unwrap()
        .remove("reward_profile");
    fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    let error = ach_train::resume_run(&resumed, 1).unwrap_err();
    assert!(error.contains("changed since checkpoint"), "{error}");

    // Legacy ES runs keep the frozen contract and cannot adopt the profile.
    let legacy = dir.join("legacy");
    ach_train::run_new_research(&es_config(&dir, RewardProfile::Legacy), &legacy, None).unwrap();
    let report = read_json(legacy.join("report.json"));
    assert_eq!(report["reward_contract"]["schema"], "ach-mission-effect-v2");
    assert!(
        read_json(legacy.join("checkpoint.json"))["config"]
            .get("reward_profile")
            .is_none()
    );
    let path = legacy.join("checkpoint.json");
    let mut tampered = read_json(path.clone());
    tampered["config"]["reward_profile"] = "success_time_v1".into();
    fs::write(&path, serde_json::to_vec(&tampered).unwrap()).unwrap();
    assert!(ach_train::resume_run(&legacy, 1).is_err());
    let _ = fs::remove_dir_all(dir);
}

fn reinforced_win(mission: MissionKind, alive: usize, losses: usize) -> SideOutcome {
    SideOutcome {
        side: 0,
        mission,
        success: true,
        actor_completed: true,
        actor_status: MissionStatus::Completed,
        actor_reason: None,
        surviving_units: alive,
        losses,
        delivered: false,
        delivered_on_time: false,
        protected_target: None,
        protected_target_health_fraction: None,
        protected_target_health_deficit: None,
        raid_target_damage_fraction: (mission == MissionKind::Raid).then_some(1.0),
        economy: None,
        combat_readiness: None,
        combat_value: None,
    }
}

/// ACH-853 through the public API: with reinforcements alive and losses at or
/// beyond the initial roster, the fastest and cheapest extra-loss result never
/// beats the slowest and most expensive fewer-loss result.
#[test]
fn excess_losses_keep_strict_ordering_with_reinforcements_through_the_public_api() {
    let clock = |tick| SuccessClock {
        success_tick: Some(tick),
        issue_tick: 0,
        deadline: 100,
        expires: 140,
        episode_ticks: 120,
    };
    let v1 = RewardProfile::SuccessTimeV1;
    for mission in [MissionKind::Raid, MissionKind::Withdraw] {
        for n in [1_usize, 2, 4, 12] {
            for fewer in n - 1..=n + 3 {
                let slowest = score_outcome_for(
                    v1,
                    &reinforced_win(mission, 2, fewer),
                    mission,
                    n,
                    1_000_000,
                    Some(&clock(100)),
                );
                let fastest = score_outcome_for(
                    v1,
                    &reinforced_win(mission, 2, fewer + 1),
                    mission,
                    n,
                    0,
                    Some(&clock(0)),
                );
                assert!(
                    slowest > fastest,
                    "{mission:?} N={n} {fewer}->{}: {slowest} vs {fastest}",
                    fewer + 1
                );
            }
        }
    }
    // Legacy is the frozen contract: it still cannot tell these apart and
    // reports no debt.
    let legacy = score_components(
        RewardProfile::Legacy,
        &reinforced_win(MissionKind::Raid, 4, 5),
        MissionKind::Raid,
        4,
        0,
        None,
    );
    assert_eq!(legacy.excess_loss_debt, 0.0);
}
