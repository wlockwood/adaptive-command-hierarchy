use ach_core::{
    BotConfig, MissionKind, PlatoonPolicy, Point2, Region, Tick,
    platoon_policy::{ACTION_NAMES, FEATURE_SCHEMA_V4, new_model_v4, validate_model},
    policy::DensePolicy,
};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SensorConfig, SpawnConfig};
use ach_train::counterfactual::{
    ArmOutcome, CollectConfig, CounterfactualDataset, CounterfactualRow, DATASET_SCHEMA_VERSION,
    FeatureScaler, FitConfig, collect_dataset, evaluate_policy_on_rows, fit_counterfactual,
    fold_scaler_into_policy,
};
use ach_train::gradient::CounterfactualLoss;
use ach_train::reward::{self, RewardProfile, SuccessClock};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn tail_gate_cannot_hide_loss_of_high_value_unit_with_other_battle() {
    use ach_train::counterfactual::assess_selection_gate;
    let mut ds = build_xor_trap_dataset(2, 764, "value-tail");
    for row in &mut ds.rows {
        row.mission = "raid".into();
        row.terrain = "flat".into();
        row.initial_combat = 4;
        for arm in row.arms.iter_mut().flatten() {
            arm.goal_win = true;
            arm.referee_success = true;
            arm.losses = 0;
            arm.health_weighted_combat_value = Some(100.0);
            arm.reinforcement_loss_value = Some(0.0);
            arm.noncombat_loss_value = Some(0.0);
            arm.protected_health_fraction = None;
            let mut json = serde_json::to_value(&*arm).unwrap();
            json["initial_combat_value"] = 100.0.into();
            *arm = serde_json::from_value(json).unwrap();
        }
    }
    ds.rows[0].arms[0].as_mut().unwrap().losses = 1;
    ds.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = Some(10.0);
    ds.rows[1].arms[2].as_mut().unwrap().losses = 1;
    ds.rows[1].arms[2]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = Some(10.0);
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    ds.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = Some(100.0);
    ds.rows[1].arms[2]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = Some(100.0);
    ds.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .reinforcement_loss_value = Some(90.0);
    ds.rows[1].arms[2]
        .as_mut()
        .unwrap()
        .reinforcement_loss_value = Some(90.0);
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    ds.rows[0].arms[0].as_mut().unwrap().initial_combat_value = None;
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
}

#[test]
fn paired_tail_gate_rejects_catastrophic_battles_even_when_slice_totals_tie() {
    use ach_train::counterfactual::assess_selection_gate;
    let mut ds = build_xor_trap_dataset(2, 4321, "tail");
    for row in &mut ds.rows {
        row.mission = "defend".into();
        row.terrain = "flat".into();
        for arm in row.arms.iter_mut().flatten() {
            arm.goal_win = true;
            arm.referee_success = true;
            arm.losses = 0;
            arm.health_weighted_combat_value = Some(100.0);
            arm.reinforcement_loss_value = Some(0.0);
            arm.noncombat_loss_value = Some(0.0);
            arm.protected_health_fraction = Some(1.0);
        }
    }
    // Aggregate losses tie: selected wipes in the first battle, while the
    // baseline wipes in the second. Such tails must not cancel each other.
    ds.rows[0].arms[0].as_mut().unwrap().losses = 4;
    ds.rows[1].arms[2].as_mut().unwrap().losses = 4;
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    ds.rows[0].arms[0].as_mut().unwrap().losses = 0;
    ds.rows[1].arms[2].as_mut().unwrap().losses = 0;
    // Aggregate asset health ties, but the selected policy loses the protected
    // asset where the baseline preserves it.
    ds.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .protected_health_fraction = Some(0.0);
    ds.rows[1].arms[2]
        .as_mut()
        .unwrap()
        .protected_health_fraction = Some(0.0);
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    ds.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .protected_health_fraction = Some(1.0);
    ds.rows[1].arms[2]
        .as_mut()
        .unwrap()
        .protected_health_fraction = Some(1.0);
    // Aggregate success ties, but selection loses one mission with half of
    // the original unit count lost while baseline succeeds without losses.
    ds.rows[0].arms[0].as_mut().unwrap().referee_success = false;
    ds.rows[0].arms[0].as_mut().unwrap().goal_win = false;
    ds.rows[0].arms[0].as_mut().unwrap().losses = 2;
    ds.rows[1].arms[2].as_mut().unwrap().referee_success = false;
    ds.rows[1].arms[2].as_mut().unwrap().goal_win = false;
    ds.rows[1].arms[2].as_mut().unwrap().losses = 2;
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    ds.rows[0].arms[0].as_mut().unwrap().referee_success = true;
    ds.rows[0].arms[0].as_mut().unwrap().goal_win = true;
    ds.rows[0].arms[0].as_mut().unwrap().losses = 0;
    ds.rows[1].arms[2].as_mut().unwrap().referee_success = true;
    ds.rows[1].arms[2].as_mut().unwrap().goal_win = true;
    ds.rows[1].arms[2].as_mut().unwrap().losses = 0;
    // Offsetting noncombat loss is still a per-battle asset regression.
    ds.rows[0].arms[0].as_mut().unwrap().noncombat_loss_value = Some(10.0);
    ds.rows[1].arms[2].as_mut().unwrap().noncombat_loss_value = Some(10.0);
    assert!(!assess_selection_gate(&ds.rows, &[0, 0]).unwrap().feasible);
    assert!(assess_selection_gate(&ds.rows, &[2, 2]).unwrap().feasible);
}

#[test]
fn selection_rejects_reward_gains_with_mission_slice_regression_and_unknown_evidence() {
    use ach_train::counterfactual::assess_selection_gate;
    let mut data = build_xor_trap_dataset(4, 321, "gate");
    for row in &mut data.rows {
        row.mission = "raid".into();
        row.terrain = "flat".into();
        for arm in row.arms.iter_mut().flatten() {
            arm.goal_win = true;
            arm.referee_success = true;
            arm.losses = 0;
            arm.health_weighted_combat_value = Some(100.0);
            arm.noncombat_loss_value = Some(0.0);
            arm.protected_health_fraction = Some(1.0);
        }
    }
    data.rows[0].terrain = "ridge".into();
    let bad = data.rows[0].arms[0].as_mut().unwrap();
    bad.score = 5000.0;
    bad.referee_success = false;
    assert!(
        !assess_selection_gate(&data.rows, &[0, 2, 2, 2])
            .unwrap()
            .feasible
    );
    data.rows[0].arms[0].as_mut().unwrap().referee_success = true;
    data.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = None;
    assert!(
        !assess_selection_gate(&data.rows, &[0, 2, 2, 2])
            .unwrap()
            .feasible
    );
    data.rows[0].arms[0]
        .as_mut()
        .unwrap()
        .health_weighted_combat_value = Some(100.0);
    data.rows[0].arms[0].as_mut().unwrap().losses = 1;
    assert!(
        !assess_selection_gate(&data.rows, &[0, 2, 2, 2])
            .unwrap()
            .feasible
    );
    data.rows[0].arms[0].as_mut().unwrap().losses = 0;
    data.rows[0].arms[0].as_mut().unwrap().noncombat_loss_value = Some(1.0);
    assert!(
        !assess_selection_gate(&data.rows, &[0, 2, 2, 2])
            .unwrap()
            .feasible
    );
    let gate = assess_selection_gate(&data.rows, &[2, 2, 2, 2]).unwrap();
    assert!(gate.feasible);
    assert!(!gate.promotion_qualified);
    // Equal casualty counts can still hide a more expensive reinforcement loss.
    let mut arm = serde_json::to_value(data.rows[1].arms[0].as_ref().unwrap()).unwrap();
    arm["noncombat_loss_value"] = 0.0.into();
    arm["reinforcement_loss_value"] = 300.0.into();
    data.rows[1].arms[0] = Some(serde_json::from_value(arm).unwrap());
    assert!(
        !assess_selection_gate(&data.rows, &[2, 0, 2, 2])
            .unwrap()
            .feasible
    );
}

#[test]
fn fit_cannot_select_high_reward_with_fewer_referee_successes() {
    let mut train = build_xor_trap_dataset(24, 333, "train-selection");
    let mut dev = build_xor_trap_dataset(12, 334, "dev-selection");
    for row in train.rows.iter_mut().chain(dev.rows.iter_mut()) {
        row.mission = "raid".into();
        row.terrain = "flat".into();
        row.inputs.fill(1.0);
        for arm in row.arms.iter_mut().flatten() {
            arm.score = 100.0;
            arm.goal_win = true;
            arm.referee_success = true;
            arm.losses = 0;
            arm.health_weighted_combat_value = Some(100.0);
            arm.noncombat_loss_value = Some(0.0);
            arm.protected_health_fraction = None;
        }
        let bad = row.arms[0].as_mut().unwrap();
        bad.score = 2000.0;
        bad.referee_success = false;
    }
    let cfg = FitConfig {
        hidden: 0,
        epochs: 10,
        batch_size: 8,
        restarts: 1,
        ..FitConfig::default()
    };
    let result = fit_counterfactual(&[&train], &dev, None, &cfg).unwrap();
    assert!(result.selection_gate.feasible);
    assert!(!result.selection_gate.promotion_qualified);
    for row in &dev.rows {
        assert_ne!(result.policy.choose(&row.inputs, &row.mask).unwrap(), 0);
    }
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ach-{tag}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn duplicate_battles_cannot_enter_training_and_development() {
    let train = build_xor_trap_dataset(2, 11, "train");
    let mut dev = build_xor_trap_dataset(2, 97, "dev");
    dev.rows[0] = train.rows[0].clone();
    let err = fit_counterfactual(&[&train], &dev, None, &FitConfig::default()).unwrap_err();
    assert!(
        err.contains("duplicate") || err.contains("overlap"),
        "{err}"
    );
    let mut renamed = train.clone();
    renamed.rows[0].file = "renamed-copy.json".into();
    renamed.rows[0].name = "renamed-copy".into();
    let err = fit_counterfactual(&[&train], &renamed, None, &FitConfig::default()).unwrap_err();
    assert!(
        err.contains("duplicate") || err.contains("overlap"),
        "{err}"
    );
    let mut legacy = dev.clone();
    legacy.rows[0].scenario_identity = None;
    let err = fit_counterfactual(&[&train], &legacy, None, &FitConfig::default()).unwrap_err();
    assert!(err.contains("identity missing"), "{err}");
    let mut obsolete = build_xor_trap_dataset(2, 97, "dev");
    obsolete.rows[0].scenario_identity_version = None;
    let err = fit_counterfactual(&[&train], &obsolete, None, &FitConfig::default()).unwrap_err();
    assert!(err.contains("version") && err.contains("obsolete"), "{err}");
}

#[test]
fn scenario_identity_ignores_filename_and_display_name_but_includes_seed() {
    let dir = temp_dir("cf-identity");
    let mut cfg = synthetic_defend_and_raid_configs()[0].clone();
    cfg.max_ticks = 2;
    fs::write(dir.join("case-a.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
    cfg.name = "different_display_name".into();
    // These fields are replaced by the counterfactual collector on side 0.
    cfg.bots[0].platoon_policy = PlatoonPolicy::Pincer;
    cfg.bots[0].policy_decision_interval = Some(37);
    cfg.bots[0].policy_trace = true;
    fs::write(dir.join("case-b.json"), serde_json::to_vec(&cfg).unwrap()).unwrap();
    let ds = collect_dataset(&CollectConfig {
        scenarios_dir: dir.clone(),
        prefix: "case-".into(),
        seeds: Some(vec![7, 11]),
        workers: 1,
        side: 0,
        reward_profile: RewardProfile::ResourceValueV2,
        feature_schema: "v4".into(),
        include_coordinated: false,
    })
    .unwrap();
    let id = |file: &str, seed| {
        ds.rows
            .iter()
            .find(|r| r.file == file && r.seed == seed)
            .unwrap()
            .scenario_identity
            .clone()
    };
    assert_eq!(id("case-a.json", 7), id("case-b.json", 7));
    assert_ne!(id("case-a.json", 7), id("case-a.json", 11));
    let mut train = ds.clone();
    train
        .rows
        .retain(|r| r.file == "case-a.json" && r.seed == 7);
    let mut dev = ds.clone();
    dev.rows.retain(|r| r.file == "case-b.json" && r.seed == 7);
    let error = fit_counterfactual(&[&train], &dev, None, &FitConfig::default()).unwrap_err();
    assert!(
        error.contains("overlap") || error.contains("duplicate"),
        "{error}"
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn masked_constant_reports_its_fallback_and_availability() {
    let mut data = build_xor_trap_dataset(2, 11, "masked");
    data.rows[0].mask[2] = false;
    data.rows[0].arms[2] = None;
    let model = DensePolicy::zeroed(
        "synthetic-xor-v1",
        data.input_names.clone(),
        data.action_names.clone(),
        0,
    )
    .unwrap();
    let summary = evaluate_policy_on_rows(&model, &data.rows).unwrap();
    assert!(!summary.overall.policies.contains_key("pincer"));
    assert!(
        summary
            .overall
            .policies
            .contains_key("pincer_or_first_legal")
    );
    let json = serde_json::to_value(&summary.overall).unwrap();
    assert_eq!(json["constant_availability"]["pincer"]["available"], 1);
    assert_eq!(json["constant_availability"]["pincer"]["fallback"], 1);
}

#[test]
fn fit_cli_prints_fallbacks_for_masked_constants() {
    let dir = temp_dir("cf-cli-masked");
    let train = build_xor_trap_dataset(12, 11, "train");
    let mut dev = build_xor_trap_dataset(12, 19, "dev");
    dev.rows[0].mask[2] = false;
    dev.rows[0].arms[2] = None;
    let train_path = dir.join("train.json");
    let dev_path = dir.join("dev.json");
    ach_train::counterfactual::save_dataset(&train_path, &train).unwrap();
    ach_train::counterfactual::save_dataset(&dev_path, &dev).unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ach-macro-train"))
        .arg("fit")
        .arg("--train")
        .arg(train_path)
        .arg("--dev")
        .arg(dev_path)
        .args([
            "--epochs",
            "2",
            "--restarts",
            "1",
            "--research-only",
            "--out",
        ])
        .arg(dir.join("fit"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("pincer_or_first_legal="), "{stdout}");
    fs::remove_dir_all(dir).unwrap();
}

fn synthetic_defend_and_raid_configs() -> [EpisodeConfig; 2] {
    let mut base = EpisodeConfig::default();
    base.name = "cf_defend_fixture".into();
    base.max_ticks = 900;
    base.map_size = Point2::new(1536.0, 768.0);
    base.sensors = [
        SensorConfig {
            sight: 450.0,
            radar: 1500.0,
            error: 8.0,
        },
        SensorConfig {
            sight: 450.0,
            radar: 1500.0,
            error: 8.0,
        },
    ];
    base.spawns = vec![
        SpawnConfig {
            name: Some("protected-asset".into()),
            side: 0,
            definition: "fixture-factory".into(),
            position: Point2::new(160.0, 384.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("d0".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(340.0, 320.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("d1".into()),
            side: 0,
            definition: "fixture-ranger".into(),
            position: Point2::new(340.0, 448.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("r0".into()),
            side: 1,
            definition: "fixture-foe".into(),
            position: Point2::new(1080.0, 320.0),
            health_fraction: 1.0,
        },
        SpawnConfig {
            name: Some("r1".into()),
            side: 1,
            definition: "fixture-foe".into(),
            position: Point2::new(1080.0, 448.0),
            health_fraction: 1.0,
        },
    ];
    base.mission_targets = [
        Some("protected-asset".into()),
        Some("protected-asset".into()),
    ];
    base.bots = [
        BotConfig {
            mission: MissionKind::Defend,
            rally: Point2::new(160.0, 384.0),
            region: Region {
                center: Point2::new(768.0, 384.0),
                radius: 900.0,
            },
            deadline: Tick(900),
            expires: Tick(930),
            initial_squad_size: 1,
            product: "fixture-ranger".into(),
            ..BotConfig::default()
        },
        BotConfig {
            mission: MissionKind::Raid,
            rally: Point2::new(1080.0, 384.0),
            region: Region {
                center: Point2::new(768.0, 384.0),
                radius: 900.0,
            },
            deadline: Tick(900),
            expires: Tick(930),
            initial_squad_size: 1,
            product: "fixture-foe".into(),
            ..BotConfig::default()
        },
    ];

    let mut raid = base.clone();
    raid.name = "cf_raid_fixture".into();
    raid.bots.reverse();
    raid.mission_targets.reverse();
    for spawn in &mut raid.spawns {
        spawn.side = 1 - spawn.side;
    }

    [base, raid]
}

#[test]
fn learned_t0_fixed_arm_matches_constant_plan_bit_for_bit() {
    let plans = [
        PlatoonPolicy::Direct,
        PlatoonPolicy::Screen,
        PlatoonPolicy::Pincer,
        PlatoonPolicy::Regroup,
    ];
    for base in synthetic_defend_and_raid_configs() {
        let prepared = PreparedEpisode::new(&base).unwrap();
        let initial_combat = prepared.initial_combat_count(&base, 0).unwrap();
        let stride = new_model_v4(0).unwrap().input_names.len() + 1;

        for (arm_idx, &plan) in plans.iter().enumerate() {
            let mut const_cfg = base.clone();
            const_cfg.bots[0].platoon_policy = plan;
            const_cfg.bots[0].platoon_model = None;
            const_cfg.bots[0].policy_decision_interval = None;
            let const_metrics = prepared.run_metrics(&const_cfg).unwrap();

            let mut model = new_model_v4(0).unwrap();
            model.parameters[arm_idx * stride] = 10.0;
            validate_model(&model).unwrap();

            let mut learned_cfg = base.clone();
            learned_cfg.bots[0].platoon_policy = PlatoonPolicy::Learned;
            learned_cfg.bots[0].platoon_model = Some(model);
            learned_cfg.bots[0].policy_decision_interval = Some(1_000_000);
            let learned_metrics = prepared.run_metrics(&learned_cfg).unwrap();

            assert_eq!(
                learned_metrics.final_state_hash, const_metrics.final_state_hash,
                "hash mismatch on {} arm {:?}",
                base.name, plan
            );
            assert_eq!(learned_metrics.summary.ticks, const_metrics.summary.ticks);
            assert_eq!(
                learned_metrics.summary.outcomes[0],
                const_metrics.summary.outcomes[0]
            );
            let clock = |m: &ach_minibar::EpisodeMetrics| SuccessClock {
                success_tick: m.objective_success_ticks[0],
                issue_tick: reward::ISSUE_TICK,
                deadline: 900,
                expires: 930,
                episode_ticks: m.summary.ticks,
            };
            let c_score = reward::score_components(
                RewardProfile::ResourceValueV2,
                &const_metrics.summary.outcomes[0],
                base.bots[0].mission,
                initial_combat,
                const_metrics.summary.issued_actions,
                Some(&clock(&const_metrics)),
            )
            .total;
            let l_score = reward::score_components(
                RewardProfile::ResourceValueV2,
                &learned_metrics.summary.outcomes[0],
                base.bots[0].mission,
                initial_combat,
                learned_metrics.summary.issued_actions,
                Some(&clock(&learned_metrics)),
            )
            .total;
            assert_eq!(l_score, c_score);
        }
    }
}

#[test]
fn feature_scaler_folding_is_exact_for_linear_and_mlp() {
    let scaler = FeatureScaler {
        mean: vec![0.4, -0.25, 0.9, 0.5],
        std: vec![0.2, 0.5, 0.1, 1.0],
        active: vec![true, true, true, false],
    };
    let raw = [0.62_f32, 0.15, 0.77, 1.0];
    let std_x = scaler.transform(&raw).unwrap();
    assert_eq!(std_x[3], 0.0);

    for hidden in [0usize, 12] {
        let mut model = DensePolicy::zeroed(
            "fold-test-v1",
            (0..4).map(|i| format!("f{i}")).collect(),
            ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
            hidden,
        )
        .unwrap();
        for (i, p) in model.parameters.iter_mut().enumerate() {
            *p = ((i as f32 * 0.37).sin()) * 0.6;
        }
        let folded = fold_scaler_into_policy(&model, &scaler).unwrap();

        let stride = 5;
        let rows = if hidden == 0 { 4 } else { hidden };
        for row in 0..rows {
            assert_eq!(
                folded.parameters[row * stride + 1 + 3],
                0.0,
                "inactive feature weight must fold to exact 0.0"
            );
        }

        let expected = model.logits(&std_x).unwrap();
        let actual = folded.logits(&raw).unwrap();
        for (a, b) in expected.iter().zip(&actual) {
            assert!(
                (a - b).abs() < 1.0e-4,
                "logit mismatch hidden={hidden}: expected={a} actual={b}"
            );
        }
    }
}

fn build_xor_trap_dataset(n: usize, seed_offset: u64, prefix: &str) -> CounterfactualDataset {
    let arm_out = |score: f64, win: bool| ArmOutcome {
        score,
        goal_win: win,
        referee_success: win,
        ticks: 600,
        surviving_units: if win { 4 } else { 0 },
        losses: if win { 0 } else { 4 },
        initial_combat_value: Some(100.0),
        health_weighted_combat_value: Some(if win { 100.0 } else { 0.0 }),
        reinforcement_loss_value: Some(0.0),
        noncombat_loss_value: Some(0.0),
        protected_health_fraction: Some(1.0),
    };
    let mut rows = Vec::with_capacity(n);
    let mut state = 0x1234_5678_9abc_def0_u64.wrapping_add(seed_offset);
    let mut next_unit = || {
        state = state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^= z >> 31;
        ((z >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    };

    for i in 0..n {
        let f0 = if next_unit() < 0.5 { -1.0_f32 } else { 1.0_f32 };
        let f1 = if next_unit() < 0.5 { -1.0_f32 } else { 1.0_f32 };
        let noise = (next_unit() as f32 - 0.5) * 0.2;
        let same_sign = (f0 * f1) > 0.0;
        let all_lose = (i % 5) < 2; // 40% all-lose trap where regroup scores +15 extra!

        let (mission, terrain, arms) = if all_lose {
            (
                if f0 > 0.0 { "defend" } else { "raid" },
                if f1 > 0.0 { "ridge" } else { "flat" },
                [
                    Some(arm_out(5.0, false)),
                    Some(arm_out(5.0, false)),
                    Some(arm_out(5.0, false)),
                    Some(arm_out(20.0, false)),
                ],
            )
        } else if same_sign {
            (
                if f0 > 0.0 { "defend" } else { "raid" },
                if f1 > 0.0 { "ridge" } else { "flat" },
                [
                    Some(arm_out(10.0, false)),
                    Some(arm_out(10.0, false)),
                    Some(arm_out(1020.0, true)),
                    Some(arm_out(10.0, false)),
                ],
            )
        } else {
            (
                if f0 > 0.0 { "defend" } else { "raid" },
                if f1 > 0.0 { "ridge" } else { "flat" },
                [
                    Some(arm_out(1020.0, true)),
                    Some(arm_out(1020.0, true)),
                    Some(arm_out(10.0, false)),
                    Some(arm_out(1020.0, true)),
                ],
            )
        };

        rows.push(CounterfactualRow {
            scenario_identity: Some(format!("{:064x}", seed_offset * 10000 + i as u64)),
            scenario_identity_version: Some(2),
            file: format!("{prefix}-{i:03}.json"),
            name: format!("{prefix}-{i:03}"),
            seed: i as u64 + 1,
            mission: mission.into(),
            terrain: terrain.into(),
            terrain_map_name: None,
            initial_combat: 4,
            decision_tick: 0,
            inputs: vec![f0, f1, noise, 1.0],
            mask: [true; 4],
            teacher_action: 0,
            arms,
            coordinated: None,
        });
    }

    CounterfactualDataset {
        schema_version: DATASET_SCHEMA_VERSION,
        scenarios_dir: "synthetic".into(),
        prefix: prefix.into(),
        side: 0,
        reward_profile: RewardProfile::ResourceValueV2,
        feature_schema: "synthetic-xor-v1".into(),
        input_names: vec![
            "mission_sign".into(),
            "terrain_sign".into(),
            "noise".into(),
            "constant".into(),
        ],
        action_names: ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        rows,
    }
}

#[test]
fn counterfactual_losses_are_bayes_optimal_and_ignore_all_lose_regroup_trap() {
    let train = build_xor_trap_dataset(200, 11, "train");
    let dev = build_xor_trap_dataset(100, 97, "dev");

    for loss in [
        CounterfactualLoss::AdvantageMse,
        CounterfactualLoss::ExpectedReward {
            entropy_coeff: 0.01,
        },
        CounterfactualLoss::Hybrid {
            entropy_coeff: 0.01,
        },
    ] {
        let res = fit_counterfactual(
            &[&train],
            &dev,
            None,
            &FitConfig {
                hidden: 16,
                loss,
                learning_rate: 0.03,
                learning_rate_final: Some(0.003),
                weight_decay: 0.001,
                dropout: 0.0,
                epochs: 120,
                batch_size: 32,
                restarts: 3,
                seed: 7,
                reward_scale: 1000.0,
            },
        )
        .unwrap();
        let dv = &res.dev.overall;
        let learned = dv.policies["learned"].win_rate;
        let oracle = dv.oracle_by_win_then_score.win_rate;
        let best_const = dv.best_global_constant.win_rate;
        assert!(
            learned >= oracle - 0.03 && learned > best_const + 0.15,
            "loss={loss:?}: learned={learned:.3} vs best_const={best_const:.3} oracle={oracle:.3} acts={:?}",
            res.dev.action_counts
        );
        assert!(
            res.dev.action_counts[2] > 15 && res.dev.action_counts[3] < 85,
            "loss={loss:?} collapsed to constant/regroup: {:?}",
            res.dev.action_counts
        );
    }
}

#[test]
fn end_to_end_collect_fit_and_run_in_simulator() {
    let dir = temp_dir("cf-e2e");
    let configs = synthetic_defend_and_raid_configs();
    for (idx, cfg) in configs.iter().enumerate() {
        let p = dir.join(format!("train-{idx:02}.json"));
        fs::write(&p, serde_json::to_vec_pretty(cfg).unwrap()).unwrap();
    }

    let ds = collect_dataset(&CollectConfig {
        scenarios_dir: dir.clone(),
        prefix: "train-".into(),
        seeds: Some(vec![7, 11]),
        workers: 2,
        side: 0,
        reward_profile: RewardProfile::ResourceValueV2,
        feature_schema: "v4".into(),
        include_coordinated: true,
    })
    .unwrap();
    assert_eq!(ds.rows.len(), 4);
    assert_eq!(ds.feature_schema, FEATURE_SCHEMA_V4);
    assert_eq!(ds.input_names.len(), 92);
    assert!(ds.rows.iter().all(|r| r.coordinated.is_some()));

    let mut train = ds.clone();
    let mut dev = ds.clone();
    train.rows = ds.rows[..2].to_vec();
    dev.rows = ds.rows[2..].to_vec();
    let res = fit_counterfactual(
        &[&train],
        &dev,
        None,
        &FitConfig {
            hidden: 4,
            loss: CounterfactualLoss::Hybrid {
                entropy_coeff: 0.01,
            },
            learning_rate: 0.02,
            learning_rate_final: Some(0.005),
            weight_decay: 0.01,
            dropout: 0.0,
            epochs: 10,
            batch_size: 4,
            restarts: 2,
            seed: 3,
            reward_scale: 1000.0,
        },
    )
    .unwrap();

    validate_model(&res.policy).unwrap();
    let policy_path = dir.join("policy.json");
    fs::write(&policy_path, res.policy.to_json().unwrap()).unwrap();
    let reloaded = DensePolicy::from_json(&fs::read_to_string(&policy_path).unwrap()).unwrap();
    validate_model(&reloaded).unwrap();

    for mut cfg in configs {
        let prepared = PreparedEpisode::new(&cfg).unwrap();
        cfg.bots[0].platoon_policy = PlatoonPolicy::Learned;
        cfg.bots[0].platoon_model = Some(reloaded.clone());
        cfg.bots[0].policy_decision_interval = Some(1_000_000);
        let metrics = prepared.run_metrics(&cfg).unwrap();
        assert!(metrics.summary.ticks > 0);
    }

    let _ = fs::remove_dir_all(&dir);
}
