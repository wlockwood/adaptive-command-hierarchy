use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use ach_core::policy::DensePolicy;
use ach_core::{MissionKind, PlatoonPolicy, platoon_policy};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use ach_train::reward::{self, RewardProfile, SuccessClock};
use rayon::prelude::*;
use serde::Serialize;

const CONSTANT_PLANS: [(&str, PlatoonPolicy); 4] = [
    ("direct", PlatoonPolicy::Direct),
    ("screen", PlatoonPolicy::Screen),
    ("pincer", PlatoonPolicy::Pincer),
    ("regroup", PlatoonPolicy::Regroup),
];

#[derive(Debug)]
struct CliArgs {
    scenarios_dir: PathBuf,
    prefix: String,
    seed: Option<u64>,
    workers: Option<usize>,
    side: usize,
    reward_profile: RewardProfile,
    model_path: Option<PathBuf>,
    policy_decision_interval: Option<u64>,
    out_path: PathBuf,
}

#[derive(Clone, Debug, Serialize)]
struct PolicyOutcomeSummary {
    score: f64,
    goal_win: bool,
    referee_success: bool,
    ticks: u64,
    surviving_units: usize,
    losses: usize,
    issued_actions: usize,
    issued_actions_total: usize,
}

#[derive(Clone, Debug, Serialize)]
struct ScenarioReport {
    file: String,
    name: String,
    seed: u64,
    mission: String,
    terrain: String,
    terrain_map_name: Option<String>,
    initial_combat: usize,
    policies: BTreeMap<String, PolicyOutcomeSummary>,
    oracle_best_by_score_plan: String,
    oracle_best_by_score_value: f64,
    oracle_best_by_score_win: bool,
    oracle_best_by_win_plan: String,
    oracle_best_by_win_score: f64,
    oracle_best_by_win_win: bool,
}

#[derive(Clone, Debug, Serialize)]
struct PolicyAggregate {
    mean_score: f64,
    win_rate: f64,
    referee_success_rate: f64,
}

#[derive(Clone, Debug, Serialize)]
struct ConstantStrategySummary {
    plan: String,
    mean_score: f64,
    win_rate: f64,
}

#[derive(Clone, Debug, Serialize)]
struct PerMissionConstantSummary {
    per_mission_plan: BTreeMap<String, String>,
    mean_score: f64,
    win_rate: f64,
}

#[derive(Clone, Debug, Serialize)]
struct OracleSummary {
    mean_score: f64,
    win_rate: f64,
    score_gain_over_best_global: f64,
    win_rate_gain_over_best_global: f64,
    score_gain_over_best_per_mission: f64,
    win_rate_gain_over_best_per_mission: f64,
    plan_counts: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Serialize)]
struct BucketSummary {
    count: usize,
    policies: BTreeMap<String, PolicyAggregate>,
    best_global_constant: ConstantStrategySummary,
    best_per_mission_constant: PerMissionConstantSummary,
    oracle_by_win_then_score: OracleSummary,
    oracle_by_score: OracleSummary,
}

#[derive(Clone, Debug, Serialize)]
struct HeadroomReport {
    schema_version: u32,
    scenarios_dir: String,
    prefix: String,
    seed_override: Option<u64>,
    side: usize,
    reward_profile: RewardProfile,
    model_path: Option<String>,
    policy_decision_interval: Option<u64>,
    scenario_count: usize,
    overall: BucketSummary,
    by_mission: BTreeMap<String, BucketSummary>,
    by_terrain: BTreeMap<String, BucketSummary>,
    by_mission_terrain: BTreeMap<String, BucketSummary>,
    scenarios: Vec<ScenarioReport>,
}

fn usage() -> &'static str {
    "Usage: ach-platoon-headroom --scenarios-dir DIR [--prefix development-] [--seed N] [--workers N] [--side 0|1] --reward-profile legacy|success_time_v1|resource_value_v1|resource_value_v2|resource_value_v3 [--model FILE] [--policy-decision-interval N] --out FILE.json"
}

fn parse_reward_profile(raw: &str) -> Result<RewardProfile, String> {
    match raw {
        "legacy" => Ok(RewardProfile::Legacy),
        "success_time_v1" => Ok(RewardProfile::SuccessTimeV1),
        "resource_value_v1" => Ok(RewardProfile::ResourceValueV1),
        "resource_value_v2" => Ok(RewardProfile::ResourceValueV2),
        "resource_value_v3" => Ok(RewardProfile::ResourceValueV3),
        other => Err(format!("unsupported --reward-profile {other:?}")),
    }
}

fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut scenarios_dir = None;
    let mut prefix = String::from("development-");
    let mut seed = None;
    let mut workers = None;
    let mut side = 0usize;
    let mut reward_profile = None;
    let mut model_path = None;
    let mut policy_decision_interval = None;
    let mut out_path = None;

    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--help" | "-h" => return Err(usage().into()),
            "--scenarios-dir" => {
                scenarios_dir = Some(PathBuf::from(
                    args.next().ok_or("--scenarios-dir requires a path")?,
                ));
            }
            "--prefix" => {
                prefix = args.next().ok_or("--prefix requires a string")?;
            }
            "--seed" => {
                let raw = args.next().ok_or("--seed requires u64")?;
                seed = Some(raw.parse::<u64>().map_err(|_| "invalid --seed")?);
            }
            "--workers" => {
                let raw = args.next().ok_or("--workers requires usize")?;
                let value = raw.parse::<usize>().map_err(|_| "invalid --workers")?;
                if value == 0 {
                    return Err("--workers must be at least 1".into());
                }
                workers = Some(value);
            }
            "--side" => {
                let raw = args.next().ok_or("--side requires 0 or 1")?;
                side = raw.parse::<usize>().map_err(|_| "invalid --side")?;
                if side > 1 {
                    return Err("--side must be 0 or 1".into());
                }
            }
            "--reward-profile" => {
                let raw = args.next().ok_or("--reward-profile requires a value")?;
                reward_profile = Some(parse_reward_profile(&raw)?);
            }
            "--model" => {
                model_path = Some(PathBuf::from(args.next().ok_or("--model requires a path")?));
            }
            "--policy-decision-interval" => {
                let raw = args
                    .next()
                    .ok_or("--policy-decision-interval requires u64")?;
                let value = raw
                    .parse::<u64>()
                    .map_err(|_| "invalid --policy-decision-interval")?;
                if value == 0 {
                    return Err("--policy-decision-interval must be >= 1".into());
                }
                policy_decision_interval = Some(value);
            }
            "--out" => {
                out_path = Some(PathBuf::from(args.next().ok_or("--out requires a path")?));
            }
            unknown => return Err(format!("unknown argument: {unknown}\n{}", usage())),
        }
    }

    Ok(CliArgs {
        scenarios_dir: scenarios_dir
            .ok_or_else(|| format!("missing --scenarios-dir\n{}", usage()))?,
        prefix,
        seed,
        workers,
        side,
        reward_profile: reward_profile.ok_or("--reward-profile is required; select the frozen campaign profile or resource_value_v3 for new collection")?,
        model_path,
        policy_decision_interval,
        out_path: out_path.ok_or_else(|| format!("missing --out\n{}", usage()))?,
    })
}

fn mission_label(mission: MissionKind) -> &'static str {
    match mission {
        MissionKind::Hold => "hold",
        MissionKind::Withdraw => "withdraw",
        MissionKind::Delay => "delay",
        MissionKind::Defend => "defend",
        MissionKind::Raid => "raid",
    }
}

fn resolve_rel(path: &mut PathBuf, base: &Path) {
    if path.is_relative() {
        *path = base.join(&*path);
    }
}

fn load_episode_config(path: &Path) -> Result<EpisodeConfig, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut cfg: EpisodeConfig =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    if let Some(parent) = path.parent() {
        if let Some(p) = cfg.map_path.as_mut() {
            resolve_rel(p, parent);
        }
        if let Some(p) = cfg.catalog_path.as_mut() {
            resolve_rel(p, parent);
        }
        for refuge in cfg.armed_refuge.iter_mut().flatten() {
            resolve_rel(&mut refuge.definition_table_path, parent);
        }
    }
    Ok(cfg)
}

fn classify_terrain(cfg: &EpisodeConfig) -> (String, Option<String>) {
    let Some(map_path) = cfg.map_path.as_ref() else {
        return ("flat".into(), Some("default-flat".into()));
    };
    let Ok(raw) = fs::read_to_string(map_path) else {
        return ("unknown".into(), None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return ("unknown".into(), None);
    };
    let map_name = value
        .get("map_name")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(name) = map_name.as_deref() {
        let lower = name.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("ach authored terrain library:") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return (trimmed.to_string(), map_name);
            }
        }
        if lower.contains("ridge") {
            return ("ridge".into(), map_name);
        }
        if lower.contains("flat") {
            return ("flat".into(), map_name);
        }
    }
    if let Some(values) = value
        .get("heights")
        .and_then(|h| h.get("values"))
        .and_then(|v| v.as_array())
    {
        let mut min_h = f64::INFINITY;
        let mut max_h = f64::NEG_INFINITY;
        for h in values.iter().filter_map(|v| v.as_f64()) {
            min_h = min_h.min(h);
            max_h = max_h.max(h);
        }
        if min_h.is_finite() && max_h.is_finite() {
            let label = if (max_h - min_h).abs() > 1e-3 {
                "ridge"
            } else {
                "flat"
            };
            return (label.into(), map_name);
        }
    }
    ("unknown".into(), map_name)
}

fn collect_scenario_files(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry {}: {e}", dir.display()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with(prefix)
            && name.ends_with(".json")
            && !name.ends_with("-map.json")
            && !name.ends_with("-catalog.json")
            && !name.ends_with("-definition-table.json")
        {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "no scenario files matching '{prefix}*.json' in {}",
            dir.display()
        ));
    }
    Ok(files)
}

fn evaluate_single_policy(
    prepared: &PreparedEpisode,
    base_config: &EpisodeConfig,
    args: &CliArgs,
    initial_combat: usize,
    policy: PlatoonPolicy,
    model: Option<&DensePolicy>,
) -> Result<PolicyOutcomeSummary, String> {
    let mut cfg = base_config.clone();
    let bot = &mut cfg.bots[args.side];
    bot.platoon_policy = policy;
    bot.platoon_model = model.cloned();
    if policy == PlatoonPolicy::Learned {
        bot.policy_decision_interval = args.policy_decision_interval;
    }
    let deadline = bot.deadline.0;
    let expires = bot.expires.0;
    let mission = bot.mission;

    let metrics = prepared
        .run_metrics(&cfg)
        .map_err(|e| format!("run_metrics {} ({:?}): {e}", cfg.name, policy))?;
    let outcome = metrics
        .summary
        .outcomes
        .iter()
        .find(|o| o.side == args.side as u8)
        .ok_or_else(|| format!("missing side {} outcome in {}", args.side, cfg.name))?;
    if matches!(args.reward_profile, RewardProfile::ResourceValueV1 | RewardProfile::ResourceValueV2 | RewardProfile::ResourceValueV3)
        && !reward::resource_accounting_valid_for(args.reward_profile, outcome)
    {
        return Err(format!("invalid resource accounting in {}", cfg.name));
    }
    let clock = SuccessClock {
        success_tick: metrics.objective_success_ticks[args.side],
        issue_tick: reward::ISSUE_TICK,
        deadline,
        expires,
        episode_ticks: metrics.summary.ticks,
    };
    let score = reward::score_components(
        args.reward_profile,
        outcome,
        mission,
        initial_combat,
        metrics.summary.actions_for_reward(args.side, args.reward_profile.uses_side_action_count()).expect("live episode has action counts"),
        Some(&clock),
    )
    .total;
    let goal_win =
        reward::goal_qualified_for(args.reward_profile, outcome, mission, initial_combat);

    Ok(PolicyOutcomeSummary {
        score,
        goal_win,
        referee_success: outcome.success,
        ticks: metrics.summary.ticks,
        surviving_units: outcome.surviving_units,
        losses: outcome.losses,
        issued_actions: metrics.summary.actions_for_reward(args.side, args.reward_profile.uses_side_action_count()).expect("live episode has action counts"),
        issued_actions_total: metrics.summary.issued_actions,
    })
}

fn evaluate_scenario(
    path: &Path,
    args: &CliArgs,
    learned_model: Option<&DensePolicy>,
) -> Result<ScenarioReport, String> {
    let mut cfg = load_episode_config(path)?;
    if let Some(seed_override) = args.seed {
        cfg.seed = seed_override;
    }
    let (terrain, terrain_map_name) = classify_terrain(&cfg);
    let prepared =
        PreparedEpisode::new(&cfg).map_err(|e| format!("prepare {}: {e}", path.display()))?;
    let initial_combat = prepared
        .initial_combat_count(&cfg, args.side as u8)
        .map_err(|e| format!("initial_combat {}: {e}", path.display()))?;
    let mission = mission_label(cfg.bots[args.side].mission).to_string();

    let mut policies = BTreeMap::new();
    for (name, policy) in CONSTANT_PLANS {
        let summary = evaluate_single_policy(&prepared, &cfg, args, initial_combat, policy, None)?;
        policies.insert(name.to_string(), summary);
    }

    let coord_summary = evaluate_single_policy(
        &prepared,
        &cfg,
        args,
        initial_combat,
        PlatoonPolicy::Coordinated,
        None,
    )?;
    policies.insert("coordinated".to_string(), coord_summary);

    if let Some(model) = learned_model {
        let learned_summary = evaluate_single_policy(
            &prepared,
            &cfg,
            args,
            initial_combat,
            PlatoonPolicy::Learned,
            Some(model),
        )?;
        policies.insert("learned".to_string(), learned_summary);
    }

    let (oracle_best_by_score_plan, oracle_best_by_score_value, oracle_best_by_score_win) =
        CONSTANT_PLANS
            .iter()
            .map(|(name, _)| (*name, &policies[*name]))
            .max_by(|(na, a), (nb, b)| {
                a.score
                    .total_cmp(&b.score)
                    .then_with(|| a.goal_win.cmp(&b.goal_win))
                    .then_with(|| nb.cmp(na))
            })
            .map(|(plan, out)| (plan.to_string(), out.score, out.goal_win))
            .expect("4 constant plans");

    let (oracle_best_by_win_plan, oracle_best_by_win_score, oracle_best_by_win_win) =
        CONSTANT_PLANS
            .iter()
            .map(|(name, _)| (*name, &policies[*name]))
            .max_by(|(na, a), (nb, b)| {
                a.goal_win
                    .cmp(&b.goal_win)
                    .then_with(|| a.score.total_cmp(&b.score))
                    .then_with(|| nb.cmp(na))
            })
            .map(|(plan, out)| (plan.to_string(), out.score, out.goal_win))
            .expect("4 constant plans");

    Ok(ScenarioReport {
        file: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string(),
        name: cfg.name,
        seed: cfg.seed,
        mission,
        terrain,
        terrain_map_name,
        initial_combat,
        policies,
        oracle_best_by_score_plan,
        oracle_best_by_score_value,
        oracle_best_by_score_win,
        oracle_best_by_win_plan,
        oracle_best_by_win_score,
        oracle_best_by_win_win,
    })
}

fn summarize_bucket(rows: &[&ScenarioReport], has_learned: bool) -> BucketSummary {
    let n = rows.len() as f64;
    let mut policy_names: Vec<&str> = CONSTANT_PLANS
        .iter()
        .map(|(name, _)| *name)
        .chain(["coordinated"])
        .collect();
    if has_learned {
        policy_names.push("learned");
    }

    let mut policies = BTreeMap::new();
    for pname in policy_names {
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut ref_wins = 0usize;
        for row in rows {
            let out = &row.policies[pname];
            score_sum += out.score;
            if out.goal_win {
                wins += 1;
            }
            if out.referee_success {
                ref_wins += 1;
            }
        }
        policies.insert(
            pname.to_string(),
            PolicyAggregate {
                mean_score: score_sum / n,
                win_rate: wins as f64 / n,
                referee_success_rate: ref_wins as f64 / n,
            },
        );
    }

    let best_global = CONSTANT_PLANS
        .iter()
        .map(|(name, _)| (*name, &policies[*name]))
        .max_by(|(na, a), (nb, b)| {
            a.win_rate
                .total_cmp(&b.win_rate)
                .then_with(|| a.mean_score.total_cmp(&b.mean_score))
                .then_with(|| nb.cmp(na))
        })
        .map(|(name, agg)| ConstantStrategySummary {
            plan: name.to_string(),
            mean_score: agg.mean_score,
            win_rate: agg.win_rate,
        })
        .expect("4 constant plans");

    let mut by_mission_rows: BTreeMap<&str, Vec<&ScenarioReport>> = BTreeMap::new();
    for row in rows {
        by_mission_rows
            .entry(row.mission.as_str())
            .or_default()
            .push(*row);
    }
    let mut per_mission_plan = BTreeMap::new();
    let mut pm_score_sum = 0.0;
    let mut pm_wins = 0usize;
    for (mission, mrows) in by_mission_rows {
        let (best_plan, _, _) = CONSTANT_PLANS
            .iter()
            .map(|(pname, _)| {
                let mut ms = 0.0;
                let mut mw = 0usize;
                for r in &mrows {
                    let o = &r.policies[*pname];
                    ms += o.score;
                    if o.goal_win {
                        mw += 1;
                    }
                }
                (*pname, mw, ms)
            })
            .max_by(|a, b| {
                a.1.cmp(&b.1)
                    .then_with(|| a.2.total_cmp(&b.2))
                    .then_with(|| b.0.cmp(a.0))
            })
            .expect("4 constant plans");
        per_mission_plan.insert(mission.to_string(), best_plan.to_string());
        for r in &mrows {
            let o = &r.policies[best_plan];
            pm_score_sum += o.score;
            if o.goal_win {
                pm_wins += 1;
            }
        }
    }
    let best_per_mission = PerMissionConstantSummary {
        per_mission_plan,
        mean_score: pm_score_sum / n,
        win_rate: pm_wins as f64 / n,
    };

    let build_oracle = |by_win: bool| -> OracleSummary {
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut counts = BTreeMap::new();
        for (pname, _) in CONSTANT_PLANS {
            counts.insert(pname.to_string(), 0usize);
        }
        for r in rows {
            let (plan, score, win) = if by_win {
                (
                    &r.oracle_best_by_win_plan,
                    r.oracle_best_by_win_score,
                    r.oracle_best_by_win_win,
                )
            } else {
                (
                    &r.oracle_best_by_score_plan,
                    r.oracle_best_by_score_value,
                    r.oracle_best_by_score_win,
                )
            };
            score_sum += score;
            if win {
                wins += 1;
            }
            *counts.entry(plan.clone()).or_insert(0) += 1;
        }
        let mean_score = score_sum / n;
        let win_rate = wins as f64 / n;
        OracleSummary {
            mean_score,
            win_rate,
            score_gain_over_best_global: mean_score - best_global.mean_score,
            win_rate_gain_over_best_global: win_rate - best_global.win_rate,
            score_gain_over_best_per_mission: mean_score - best_per_mission.mean_score,
            win_rate_gain_over_best_per_mission: win_rate - best_per_mission.win_rate,
            plan_counts: counts,
        }
    };

    let oracle_by_win_then_score = build_oracle(true);
    let oracle_by_score = build_oracle(false);

    BucketSummary {
        count: rows.len(),
        policies,
        best_global_constant: best_global,
        best_per_mission_constant: best_per_mission,
        oracle_by_win_then_score,
        oracle_by_score,
    }
}

fn main() -> Result<(), String> {
    let args = parse_args()?;
    if let Some(workers) = args.workers {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build_global()
            .map_err(|e| format!("failed to build rayon pool: {e}"))?;
    }

    let learned_model = if let Some(path) = args.model_path.as_ref() {
        let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        let model: DensePolicy =
            serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
        platoon_policy::validate_model(&model)
            .map_err(|e| format!("invalid model {}: {e}", path.display()))?;
        Some(model)
    } else {
        None
    };

    let files = collect_scenario_files(&args.scenarios_dir, &args.prefix)?;
    let scenarios: Vec<ScenarioReport> = files
        .par_iter()
        .map(|path| evaluate_scenario(path, &args, learned_model.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;

    let has_learned = learned_model.is_some();
    let all_refs: Vec<&ScenarioReport> = scenarios.iter().collect();
    let overall = summarize_bucket(&all_refs, has_learned);

    let mut mission_groups: BTreeMap<String, Vec<&ScenarioReport>> = BTreeMap::new();
    let mut terrain_groups: BTreeMap<String, Vec<&ScenarioReport>> = BTreeMap::new();
    let mut mt_groups: BTreeMap<String, Vec<&ScenarioReport>> = BTreeMap::new();
    for s in &scenarios {
        mission_groups.entry(s.mission.clone()).or_default().push(s);
        terrain_groups.entry(s.terrain.clone()).or_default().push(s);
        mt_groups
            .entry(format!("{}/{}", s.mission, s.terrain))
            .or_default()
            .push(s);
    }

    let by_mission = mission_groups
        .into_iter()
        .map(|(k, v)| (k, summarize_bucket(&v, has_learned)))
        .collect();
    let by_terrain = terrain_groups
        .into_iter()
        .map(|(k, v)| (k, summarize_bucket(&v, has_learned)))
        .collect();
    let by_mission_terrain = mt_groups
        .into_iter()
        .map(|(k, v)| (k, summarize_bucket(&v, has_learned)))
        .collect();

    let report = HeadroomReport {
        schema_version: 1,
        scenarios_dir: args.scenarios_dir.display().to_string(),
        prefix: args.prefix.clone(),
        seed_override: args.seed,
        side: args.side,
        reward_profile: args.reward_profile,
        model_path: args.model_path.as_ref().map(|p| p.display().to_string()),
        policy_decision_interval: args.policy_decision_interval,
        scenario_count: scenarios.len(),
        overall: overall.clone(),
        by_mission,
        by_terrain,
        by_mission_terrain,
        scenarios,
    };

    if let Some(parent) = args.out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let json =
        serde_json::to_string_pretty(&report).map_err(|e| format!("serialize report: {e}"))?;
    fs::write(&args.out_path, format!("{json}\n"))
        .map_err(|e| format!("write {}: {e}", args.out_path.display()))?;

    println!(
        "scenarios={} best_global=({}, win={:.2}%, score={:.3}) best_per_mission=(win={:.2}%, score={:.3}) oracle_win=(win={:.2}%, score={:.3}, +win={:.2}%, +score={:.3}) oracle_score=(win={:.2}%, score={:.3}, +win={:.2}%, +score={:.3}) coord=(win={:.2}%, score={:.3}){}",
        report.scenario_count,
        overall.best_global_constant.plan,
        overall.best_global_constant.win_rate * 100.0,
        overall.best_global_constant.mean_score,
        overall.best_per_mission_constant.win_rate * 100.0,
        overall.best_per_mission_constant.mean_score,
        overall.oracle_by_win_then_score.win_rate * 100.0,
        overall.oracle_by_win_then_score.mean_score,
        overall
            .oracle_by_win_then_score
            .win_rate_gain_over_best_per_mission
            * 100.0,
        overall
            .oracle_by_win_then_score
            .score_gain_over_best_per_mission,
        overall.oracle_by_score.win_rate * 100.0,
        overall.oracle_by_score.mean_score,
        overall.oracle_by_score.win_rate_gain_over_best_per_mission * 100.0,
        overall.oracle_by_score.score_gain_over_best_per_mission,
        overall.policies["coordinated"].win_rate * 100.0,
        overall.policies["coordinated"].mean_score,
        overall
            .policies
            .get("learned")
            .map(|l| format!(
                " learned=(win={:.2}%, score={:.3})",
                l.win_rate * 100.0,
                l.mean_score
            ))
            .unwrap_or_default()
    );
    Ok(())
}
