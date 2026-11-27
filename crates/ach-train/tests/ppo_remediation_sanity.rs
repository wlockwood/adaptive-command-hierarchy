#[path = "support/research_config.rs"]
mod research_config;

use ach_core::{
    CombatExecution, Doctrine, MissionKind, Point2, Region, Tick,
    platoon_policy::{ACTION_NAMES, FEATURE_SCHEMA_V4},
    policy::DensePolicy,
};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SpawnConfig};
use ach_train::gradient::{
    Adam, GradientAccumulator, action_distribution, ppo_accumulate_gradient_trusted_weighted,
    ppo_loss_and_gradient_trusted, value_accumulate_gradient_trusted_weighted,
    value_loss_and_gradient_trusted,
};
use ach_train::gradient_training::{
    self, ActorAdvantageBaseline, GradientAlgorithm, GradientTrainingConfig, StepRewardMode,
    pipeline,
};
use ach_train::reward::RewardProfile;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "ach-ppo-remediation-{label}-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn combat_raid_episode(name: &str, seed: u64, max_ticks: u64) -> EpisodeConfig {
    let mut cfg = EpisodeConfig {
        name: name.into(),
        seed,
        max_ticks,
        map_size: Point2::new(1280.0, 512.0),
        ..EpisodeConfig::default()
    };
    cfg.spawns = vec![
        SpawnConfig {
            name: Some("r0".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(220.0, 230.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("r1".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(220.0, 270.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("r2".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(260.0, 230.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("r3".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(260.0, 270.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("target".into()),
            side: 1,
            definition: "fixture-factory".into(),
            position: Point2::new(720.0, 250.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("guard".into()),
            side: 1,
            definition: "fixture-foe".into(),
            position: Point2::new(660.0, 250.0),
            health_fraction: 1.0,
        },
    ];
    cfg.mission_targets = [Some("target".into()), None];
    cfg.bots[0].mission = MissionKind::Raid;
    cfg.bots[0].doctrine = Doctrine::Raid;
    cfg.bots[0].combat_execution = CombatExecution::Coordinated;
    cfg.bots[0].rally = Point2::new(240.0, 250.0);
    cfg.bots[0].region = Region {
        center: Point2::new(500.0, 250.0),
        radius: 650.0,
    };
    cfg.bots[0].deadline = Tick(max_ticks);
    cfg.bots[0].expires = Tick(max_ticks + 30);

    cfg.bots[1].mission = MissionKind::Hold;
    cfg.bots[1].doctrine = Doctrine::Preserve;
    cfg.bots[1].rally = Point2::new(700.0, 250.0);
    cfg.bots[1].region = Region {
        center: Point2::new(700.0, 250.0),
        radius: 250.0,
    };
    cfg.bots[1].deadline = Tick(max_ticks);
    cfg.bots[1].expires = Tick(max_ticks + 30);
    cfg.sensors[0].radar = 1000.0;
    cfg
}

#[test]
fn default_config_omits_new_fields_and_preserves_legacy_serialization() {
    let default = GradientTrainingConfig::default();
    let encoded = serde_json::to_value(&default).unwrap();
    let obj = encoded.as_object().unwrap();
    for key in [
        "policy_decision_interval",
        "step_reward_mode",
        "episode_weighted_loss",
        "rollouts_per_case",
        "selection_window",
        "feature_schema",
    ] {
        assert!(
            !obj.contains_key(key),
            "default config unexpectedly serialized {key}"
        );
    }

    let wire = serde_json::to_string(&default).unwrap();
    let roundtrip: GradientTrainingConfig = serde_json::from_str(&wire).unwrap();
    assert_eq!(roundtrip.policy_decision_interval, None);
    assert_eq!(roundtrip.step_reward_mode, StepRewardMode::TerminalOnly);
    assert!(!roundtrip.episode_weighted_loss);
    assert_eq!(roundtrip.rollouts_per_case, 1);
    assert_eq!(roundtrip.selection_window, 1);
    assert_eq!(roundtrip.feature_schema, None);

    let empty_cfg: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(empty_cfg.rollouts_per_case, 1);
    assert_eq!(empty_cfg.selection_window, 1);
}

#[test]
fn step_snapshots_preserve_episode_hash_and_weighted_accumulator_equalizes_episodes() {
    let mut cfg = combat_raid_episode("snapshot-parity", 7, 240);
    let model = ach_core::platoon_policy::new_model_v4(16).unwrap();
    cfg.bots[0].platoon_policy = ach_core::PlatoonPolicy::Learned;
    cfg.bots[0].platoon_model = Some(model.clone());
    cfg.bots[0].policy_decision_interval = Some(90);

    let prepared = PreparedEpisode::new(&cfg).unwrap();
    let metrics = prepared.run_metrics(&cfg).unwrap();
    let policy_ep = prepared.run_policy_episode(&cfg).unwrap();
    assert_eq!(policy_ep.final_state_hash, metrics.final_state_hash);
    assert_eq!(policy_ep.summary, metrics.summary);
    assert!(!policy_ep.decisions.is_empty());
    assert_eq!(policy_ep.step_snapshots.len(), policy_ep.decisions.len());
    assert!(policy_ep.final_step_snapshots[0].is_some());
    assert!(
        policy_ep
            .step_snapshots
            .windows(2)
            .all(|w| w[0].tick <= w[1].tick)
    );

    // Weighted accumulator: 1 step with weight=1.0 vs 10 copies with weight=0.1 must match.
    let inputs = [0.25_f32, -0.5, 0.75, -0.1];
    let mask = [true, true, false, true];
    let mut test_model = DensePolicy::zeroed(
        "test",
        vec!["x0".into(), "x1".into(), "x2".into(), "x3".into()],
        vec!["a".into(), "b".into(), "c".into(), "d".into()],
        4,
    )
    .unwrap();
    for (i, p) in test_model.parameters.iter_mut().enumerate() {
        *p = ((i % 7) as f32 - 3.0) * 0.05;
    }
    let prob = action_distribution(&test_model, &inputs, &mask).unwrap()[1];
    let old_lp = prob.ln() - 0.05;

    let mut acc_single = GradientAccumulator::new(test_model.parameters.len());
    ppo_accumulate_gradient_trusted_weighted(
        &test_model,
        &inputs,
        &mask,
        1,
        old_lp,
        0.6,
        0.2,
        0.01,
        1.0,
        &mut acc_single,
    )
    .unwrap();

    let mut acc_ten = GradientAccumulator::new(test_model.parameters.len());
    for _ in 0..10 {
        ppo_accumulate_gradient_trusted_weighted(
            &test_model,
            &inputs,
            &mask,
            1,
            old_lp,
            0.6,
            0.2,
            0.01,
            0.1,
            &mut acc_ten,
        )
        .unwrap();
    }
    let (_, direct) =
        ppo_loss_and_gradient_trusted(&test_model, &inputs, &mask, 1, old_lp, 0.6, 0.2, 0.01)
            .unwrap();
    for ((&a, &b), &c) in acc_single.sum().iter().zip(acc_ten.sum()).zip(&direct) {
        assert!((a - b).abs() < 1e-12, "episode-weighted diff {a} vs {b}");
        assert!((a - f64::from(c)).abs() < 1e-6);
    }

    let mut value_model = DensePolicy::zeroed(
        "test",
        vec!["x0".into(), "x1".into(), "x2".into(), "x3".into()],
        vec!["value".into()],
        4,
    )
    .unwrap();
    for (i, p) in value_model.parameters.iter_mut().enumerate() {
        *p = ((i % 5) as f32 - 2.0) * 0.05;
    }
    let mut vacc1 = GradientAccumulator::new(value_model.parameters.len());
    let mut vacc10 = GradientAccumulator::new(value_model.parameters.len());
    value_accumulate_gradient_trusted_weighted(&value_model, &inputs, 0.75, 1.0, &mut vacc1)
        .unwrap();
    for _ in 0..10 {
        value_accumulate_gradient_trusted_weighted(&value_model, &inputs, 0.75, 0.1, &mut vacc10)
            .unwrap();
    }
    let (_, vdirect) = value_loss_and_gradient_trusted(&value_model, &inputs, 0.75).unwrap();
    for ((&a, &b), &c) in vacc1.sum().iter().zip(vacc10.sum()).zip(&vdirect) {
        assert!((a - b).abs() < 1e-12);
        assert!((a - f64::from(c)).abs() < 1e-6);
    }
}

#[test]
fn synthetic_two_regime_ppo_converges_with_hidden_64() {
    let input_names: Vec<String> = (0..8).map(|i| format!("x{i}")).collect();
    let action_names: Vec<String> = ACTION_NAMES.iter().map(|s| (*s).into()).collect();
    let mut actor = DensePolicy::zeroed("synthetic-v1", input_names, action_names, 64).unwrap();
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next_f32 = || -> f32 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((state >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    };
    let limit = (6.0_f32 / (8 + 64) as f32).sqrt();
    let hidden_params = 64 * (8 + 1);
    for (i, p) in actor.parameters.iter_mut().enumerate() {
        *p = if i < hidden_params {
            if i % 9 == 0 { 0.0 } else { next_f32() * limit }
        } else {
            next_f32() * 0.05
        };
    }

    let regimes = [
        ([1.0_f32, -1.0, 0.8, -0.5, 0.4, 0.0, 0.2, -0.2], 1_usize),
        ([-1.0_f32, 1.0, -0.8, 0.5, -0.4, 0.0, -0.2, 0.2], 2_usize),
    ];
    let mask = [true; 4];
    let mut adam = Adam::new(actor.parameters.len());
    let mut acc = GradientAccumulator::new(actor.parameters.len());

    let mut converged_at = None;
    for step in 1..=30 {
        // Exact expected policy gradient over all 4 actions per regime with zero baseline.
        let mut samples = Vec::new();
        for &(obs, best) in &regimes {
            let probs = action_distribution(&actor, &obs, &mask).unwrap();
            for (action, &p) in probs.iter().enumerate() {
                let adv = if action == best { 1.0_f32 } else { -1.0_f32 };
                samples.push((obs, action, p, p.ln(), adv));
            }
        }
        for _epoch in 0..2 {
            acc.clear();
            let mut weight_sum = 0.0_f64;
            for &(obs, action, p, old_lp, adv) in &samples {
                let w = f64::from(p);
                ppo_accumulate_gradient_trusted_weighted(
                    &actor, &obs, &mask, action, old_lp, adv, 0.2, 0.01, w, &mut acc,
                )
                .unwrap();
                weight_sum += w;
            }
            let grad: Vec<f32> = acc
                .sum()
                .iter()
                .map(|g| (*g / weight_sum.max(1e-9)) as f32)
                .collect();
            adam.update(&mut actor.parameters, &grad, 0.05, 1.0)
                .unwrap();
        }
        let p_a = action_distribution(&actor, &regimes[0].0, &mask).unwrap()[regimes[0].1];
        let p_b = action_distribution(&actor, &regimes[1].0, &mask).unwrap()[regimes[1].1];
        if p_a >= 0.95 && p_b >= 0.95 {
            converged_at = Some(step);
            break;
        }
    }
    assert!(
        converged_at.is_some(),
        "hidden=64 PPO did not converge to >=0.95 in <=30 updates (pa={}, pb={})",
        action_distribution(&actor, &regimes[0].0, &mask).unwrap()[1],
        action_distribution(&actor, &regimes[1].0, &mask).unwrap()[2],
    );
}

#[test]
fn minibar_end_to_end_remediated_ppo_learns_and_resumes_deterministically() {
    let dir = temp_dir("e2e");
    let train_path = dir.join("train.json");
    let dev_path = dir.join("dev.json");
    // Horizon ~450 ticks gives Direct/Pincer time to assault and destroy target while Screen/Regroup idle.
    let train_ep = combat_raid_episode("train-raid", 7, 450);
    let dev_ep = combat_raid_episode("dev-raid", 11, 450);
    fs::write(&train_path, serde_json::to_vec(&train_ep).unwrap()).unwrap();
    fs::write(&dev_path, serde_json::to_vec(&dev_ep).unwrap()).unwrap();

    // Verify Direct strongly beats passive Screen/Regroup on this scenario so PPO has real signal.
    let prepared = PreparedEpisode::new(&train_ep).unwrap();
    let mut cfg_direct = train_ep.clone();
    cfg_direct.bots[0].platoon_policy = ach_core::PlatoonPolicy::Direct;
    let mut cfg_screen = train_ep.clone();
    cfg_screen.bots[0].platoon_policy = ach_core::PlatoonPolicy::Screen;
    let direct_metrics = prepared.run_metrics(&cfg_direct).unwrap();
    let screen_metrics = prepared.run_metrics(&cfg_screen).unwrap();
    assert!(
        direct_metrics.summary.outcomes[0]
            .raid_target_damage_fraction
            .unwrap_or(0.0)
            > screen_metrics.summary.outcomes[0]
                .raid_target_damage_fraction
                .unwrap_or(0.0),
        "scenario should favor assault plans over passive plans"
    );

    let full_cfg = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec![train_path.clone()],
        development: vec![dev_path.clone()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 2,
        seed: 5,
        hidden: 32,
        iterations: 6,
        epochs: 3,
        batch_size: 32,
        learning_rate: 0.004,
        critic_learning_rate: 0.005,
        clip: 0.2,
        entropy: 0.02,
        gamma: 0.99,
        gae_lambda: 0.95,
        diagnostics: true,
        reward_profile: RewardProfile::ResourceValueV2,
        actor_advantage_baseline: ActorAdvantageBaseline::GroupRelative,
        scripted_baselines: false,
        parallel_evaluation: true,
        policy_decision_interval: Some(90),
        step_reward_mode: StepRewardMode::CombatShapedV1,
        episode_weighted_loss: true,
        rollouts_per_case: 4,
        selection_window: 2,
        feature_schema: Some("v4".into()),
        ..GradientTrainingConfig::default()
    };

    let full_cfg_path = dir.join("full-cfg.json");
    fs::write(&full_cfg_path, serde_json::to_vec(&research_config::wire(&full_cfg)).unwrap()).unwrap();
    let full_out = dir.join("full-run");
    gradient_training::run_new(&full_cfg_path, &full_out, None).unwrap();

    let rows: Vec<serde_json::Value> = fs::read_to_string(full_out.join("training.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 6);
    for row in &rows {
        assert!(
            row["diagnostics"]["mean_unforced_decisions"]
                .as_f64()
                .unwrap()
                <= 10.0
        );
        assert!(row["development_selection_score"].as_f64().is_some());
        assert!(
            row["diagnostics"]["ppo"]
                .get("critic_explained_variance")
                .is_some()
        );
    }

    let best_actor_bytes = fs::read(full_out.join("research-best-policy.json")).unwrap();
    let ckpt_val: serde_json::Value =
        serde_json::from_slice(&fs::read(full_out.join("checkpoint.json")).unwrap()).unwrap();
    let actor_bytes = serde_json::to_vec(&ckpt_val["actor"]).unwrap();
    let final_actor =
        DensePolicy::from_json(&String::from_utf8(actor_bytes.clone()).unwrap()).unwrap();
    assert_eq!(final_actor.feature_schema, FEATURE_SCHEMA_V4);
    assert_eq!(final_actor.hidden, 32);
    let best_actor =
        DensePolicy::from_json(&String::from_utf8(best_actor_bytes.clone()).unwrap()).unwrap();
    assert_eq!(best_actor.feature_schema, FEATURE_SCHEMA_V4);
    assert_eq!(best_actor.hidden, 32);

    // Best or final train/dev score must exceed initial baseline or reach high win score.
    let first_train = rows[0]["train_rollout_score_before_update"]
        .as_f64()
        .unwrap();
    let max_dev = rows
        .iter()
        .map(|r| r["development_score"].as_f64().unwrap())
        .fold(f64::NEG_INFINITY, f64::max);
    let max_train = rows
        .iter()
        .map(|r| r["train_rollout_score_before_update"].as_f64().unwrap())
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        max_dev >= first_train || max_train > first_train,
        "expected remediated PPO to learn or maintain high score: first_train={first_train}, max_train={max_train}, max_dev={max_dev}"
    );

    // Split run (3 + resume 3) must match full 6-iteration run byte-for-byte.
    let mut split_cfg = full_cfg;
    split_cfg.iterations = 3;
    let split_cfg_path = dir.join("split-cfg.json");
    fs::write(&split_cfg_path, serde_json::to_vec(&research_config::wire(&split_cfg)).unwrap()).unwrap();
    let split_out = dir.join("split-run");
    gradient_training::run_new(&split_cfg_path, &split_out, None).unwrap();
    gradient_training::resume_run(&split_out, 3).unwrap();

    let split_ckpt_val: serde_json::Value =
        serde_json::from_slice(&fs::read(split_out.join("checkpoint.json")).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_vec(&split_ckpt_val["actor"]).unwrap(),
        actor_bytes
    );
    assert_eq!(
        fs::read(split_out.join("research-best-policy.json")).unwrap(),
        best_actor_bytes
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn pipeline_rejects_all_new_remediation_flags() {
    let dir = temp_dir("pipeline-reject");
    let train_path = dir.join("train.json");
    let dev_path = dir.join("dev.json");
    let train_ep = combat_raid_episode("p-train", 7, 120);
    let dev_ep = combat_raid_episode("p-dev", 11, 120);
    fs::write(&train_path, serde_json::to_vec(&train_ep).unwrap()).unwrap();
    fs::write(&dev_path, serde_json::to_vec(&dev_ep).unwrap()).unwrap();

    let base = || GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec![train_path.clone()],
        development: vec![dev_path.clone()],
        ..GradientTrainingConfig::default()
    };

    type ConfigMutator = fn(&mut GradientTrainingConfig);
    let cases: [(&str, ConfigMutator); 8] = [
        ("interval", |c| c.policy_decision_interval = Some(90)),
        ("step_reward", |c| {
            c.step_reward_mode = StepRewardMode::CombatShapedV1
        }),
        ("ep_weight", |c| c.episode_weighted_loss = true),
        ("rollouts_per_case", |c| c.rollouts_per_case = 2),
        ("selection_window", |c| c.selection_window = 2),
        ("feature_schema", |c| c.feature_schema = Some("v4".into())),
        ("group_relative", |c| {
            c.rollouts_per_case = 2;
            c.actor_advantage_baseline = ActorAdvantageBaseline::GroupRelative;
        }),
        ("lr_decay", |c| {
            c.learning_rate_final = Some(0.001);
            c.learning_rate_decay_iterations = Some(4);
        }),
    ];

    for (idx, (label, mutate)) in cases.into_iter().enumerate() {
        let mut cfg = base();
        mutate(&mut cfg);
        let cfg_path = dir.join(format!("cfg-{idx}-{label}.json"));
        let job_path = dir.join(format!("job-{idx}-{label}.json"));
        let out_dir = dir.join(format!("out-{idx}-{label}"));
        fs::write(&cfg_path, serde_json::to_vec(&cfg).unwrap()).unwrap();
        fs::write(
            &job_path,
            serde_json::to_vec(&serde_json::json!({
                "operation": "initialize",
                "schema_version": 1,
                "config": cfg_path,
            }))
            .unwrap(),
        )
        .unwrap();
        let res = pipeline::run_job(&job_path, &out_dir);
        assert!(res.is_err(), "pipeline unexpectedly accepted {label}");
        assert!(
            !out_dir.exists(),
            "pipeline created output dir for rejected {label}"
        );
    }

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn learning_rate_decay_resumes_deterministically_and_pipeline_evaluates_interval() {
    let default = GradientTrainingConfig::default();
    let encoded = serde_json::to_value(&default).unwrap();
    let obj = encoded.as_object().unwrap();
    assert!(!obj.contains_key("learning_rate_final"));
    assert!(!obj.contains_key("learning_rate_decay_iterations"));

    let dir = temp_dir("lr-decay-and-eval");
    let train_path = dir.join("train.json");
    let dev_path = dir.join("dev.json");
    let train_ep = combat_raid_episode("lr-train", 7, 300);
    let dev_ep = combat_raid_episode("lr-dev", 11, 300);
    fs::write(&train_path, serde_json::to_vec(&train_ep).unwrap()).unwrap();
    fs::write(&dev_path, serde_json::to_vec(&dev_ep).unwrap()).unwrap();

    // Unpaired LR decay settings must be rejected before writing artifacts.
    let invalid_cfg_path = dir.join("invalid-lr.json");
    let mut invalid_cfg = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec![train_path.clone()],
        development: vec![dev_path.clone()],
        learning_rate_final: Some(0.001),
        ..GradientTrainingConfig::default()
    };
    fs::write(&invalid_cfg_path, serde_json::to_vec(&research_config::wire(&invalid_cfg)).unwrap()).unwrap();
    assert!(gradient_training::run_new(&invalid_cfg_path, &dir.join("bad-out-1"), None).is_err());

    invalid_cfg.learning_rate_decay_iterations = Some(1);
    fs::write(&invalid_cfg_path, serde_json::to_vec(&research_config::wire(&invalid_cfg)).unwrap()).unwrap();
    assert!(gradient_training::run_new(&invalid_cfg_path, &dir.join("bad-out-2"), None).is_err());

    let full_cfg = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec![train_path.clone()],
        development: vec![dev_path.clone()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 2,
        seed: 5,
        hidden: 16,
        iterations: 4,
        epochs: 2,
        batch_size: 32,
        learning_rate: 0.004,
        learning_rate_final: Some(0.0005),
        learning_rate_decay_iterations: Some(4),
        critic_learning_rate: 0.004,
        diagnostics: true,
        reward_profile: RewardProfile::ResourceValueV2,
        actor_advantage_baseline: ActorAdvantageBaseline::GroupRelative,
        scripted_baselines: false,
        parallel_evaluation: true,
        policy_decision_interval: Some(120),
        step_reward_mode: StepRewardMode::CombatShapedV1,
        episode_weighted_loss: true,
        rollouts_per_case: 2,
        selection_window: 2,
        feature_schema: Some("v4".into()),
        ..GradientTrainingConfig::default()
    };

    let full_cfg_path = dir.join("full.json");
    fs::write(&full_cfg_path, serde_json::to_vec(&research_config::wire(&full_cfg)).unwrap()).unwrap();
    let full_out = dir.join("full-run");
    gradient_training::run_new(&full_cfg_path, &full_out, None).unwrap();

    let mut split_cfg = full_cfg;
    split_cfg.iterations = 2;
    let split_cfg_path = dir.join("split.json");
    fs::write(&split_cfg_path, serde_json::to_vec(&research_config::wire(&split_cfg)).unwrap()).unwrap();
    let split_out = dir.join("split-run");
    gradient_training::run_new(&split_cfg_path, &split_out, None).unwrap();
    gradient_training::resume_run(&split_out, 2).unwrap();

    let full_ckpt: serde_json::Value =
        serde_json::from_slice(&fs::read(full_out.join("checkpoint.json")).unwrap()).unwrap();
    let split_ckpt: serde_json::Value =
        serde_json::from_slice(&fs::read(split_out.join("checkpoint.json")).unwrap()).unwrap();
    assert_eq!(full_ckpt["actor"], split_ckpt["actor"]);
    assert_eq!(full_ckpt["best_actor"], split_ckpt["best_actor"]);

    // Job::Evaluate: None omits policy_decision_interval, Some(0) is rejected, Some(120) records 120.
    let policy_path = full_out.join("research-best-policy.json");
    let eval_none_job = dir.join("eval-none.json");
    let eval_none_out = dir.join("eval-none-out");
    fs::write(
        &eval_none_job,
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "operation": "evaluate",
            "policy": policy_path,
            "scenario": dev_path,
            "seed": 11,
            "reward_profile": "resource_value_v2",
        }))
        .unwrap(),
    )
    .unwrap();
    pipeline::run_job(&eval_none_job, &eval_none_out).unwrap();
    let res_none: serde_json::Value =
        serde_json::from_slice(&fs::read(eval_none_out.join("result.json")).unwrap()).unwrap();
    assert!(res_none.get("policy_decision_interval").is_none());

    let eval_zero_job = dir.join("eval-zero.json");
    let eval_zero_out = dir.join("eval-zero-out");
    fs::write(
        &eval_zero_job,
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "operation": "evaluate",
            "policy": policy_path,
            "scenario": dev_path,
            "seed": 11,
            "reward_profile": "resource_value_v2",
            "policy_decision_interval": 0,
        }))
        .unwrap(),
    )
    .unwrap();
    assert!(pipeline::run_job(&eval_zero_job, &eval_zero_out).is_err());

    let eval_120_job = dir.join("eval-120.json");
    let eval_120_out = dir.join("eval-120-out");
    fs::write(
        &eval_120_job,
        serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "operation": "evaluate",
            "policy": policy_path,
            "scenario": dev_path,
            "seed": 11,
            "reward_profile": "resource_value_v2",
            "policy_decision_interval": 120,
        }))
        .unwrap(),
    )
    .unwrap();
    pipeline::run_job(&eval_120_job, &eval_120_out).unwrap();
    let res_120: serde_json::Value =
        serde_json::from_slice(&fs::read(eval_120_out.join("result.json")).unwrap()).unwrap();
    assert_eq!(res_120["policy_decision_interval"], 120);

    let _ = fs::remove_dir_all(dir);
}
