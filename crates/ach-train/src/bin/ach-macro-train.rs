//! CLI for exact 4-arm counterfactual macro-plan collection, fitting, and sweeps.
use ach_train::counterfactual::{
    BucketSummary, CONSTANT_PLANS, CollectConfig, CounterfactualDataset, DatasetEvalSummary,
    FitConfig, SweepCandidateSummary, SweepConfig, collect_dataset, ensure_compatible_datasets,
    fit_counterfactual, load_dataset, save_dataset, sweep_counterfactual,
};
use ach_train::gradient::CounterfactualLoss;
use ach_train::reward::RewardProfile;
use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

const HELP: &str = "ach-macro-train - exact 4-arm counterfactual macro-plan trainer

USAGE:
  ach-macro-train collect --scenarios-dir DIR [--prefix train-] [--seeds N,M]
      [--side 0|1] --reward-profile legacy|success_time_v1|resource_value_v1|resource_value_v2|resource_value_v3
      [--feature-schema v1|v2|v3|v4] [--include-coordinated] [--workers N] --out FILE.json

  ach-macro-train fit --train FILE.json [--train FILE2.json ...] --dev FILE.json
      [--test FILE.json] [--hidden 16] [--loss advantage_mse|expected_reward|hybrid]
      [--entropy 0.005] [--weight-decay 0.01] [--dropout 0.1] [--lr 0.01] [--lr-final F]
      [--epochs 150] [--batch-size 64] [--restarts 5] [--seed 1] [--reward-scale 1000.0]
      --research-only --out NEW_DIR

  ach-macro-train sweep --train FILE.json [--train FILE2.json ...] --dev FILE.json
      [--test FILE.json] [--hiddens 0,16,32] [--weight-decays 0.001,0.01,0.05,0.1]
      [--losses advantage_mse,expected_reward,hybrid] [--dropouts 0.0,0.15]
      [--entropy 0.005] [--lr 0.01] [--lr-final F] [--epochs 150] [--batch-size 64]
      [--restarts 3] [--seed 1] [--reward-scale 1000.0] [--workers 24] --research-only --out NEW_DIR

fit and sweep produce research-policy.json only. They cannot qualify a policy for
deployment: mission-effect evidence is not currently collected or verified.
";

fn main() {
    if let Err(err) = execute(env::args().skip(1).collect()) {
        eprintln!("ach-macro-train: {err}");
        std::process::exit(2);
    }
}

fn execute(args: Vec<String>) -> Result<(), String> {
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h") {
        print!("{HELP}");
        return Ok(());
    }
    match args[0].as_str() {
        "collect" => cmd_collect(&args[1..]),
        "fit" => cmd_fit(&args[1..]),
        "sweep" => cmd_sweep(&args[1..]),
        other => Err(format!("unknown subcommand {other:?}\n\n{HELP}")),
    }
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

fn parse_loss_name(name: &str, entropy: f64) -> Result<CounterfactualLoss, String> {
    match name.trim() {
        "advantage_mse" => Ok(CounterfactualLoss::AdvantageMse),
        "expected_reward" => Ok(CounterfactualLoss::ExpectedReward {
            entropy_coeff: entropy,
        }),
        "hybrid" => Ok(CounterfactualLoss::Hybrid {
            entropy_coeff: entropy,
        }),
        other => Err(format!(
            "unsupported loss {other:?}; expected advantage_mse, expected_reward, or hybrid"
        )),
    }
}

fn parse_csv_list<T: std::str::FromStr>(raw: &str, flag: &str) -> Result<Vec<T>, String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val = trimmed
            .parse::<T>()
            .map_err(|_| format!("invalid entry {trimmed:?} for {flag}"))?;
        out.push(val);
    }
    if out.is_empty() {
        return Err(format!("{flag} must not be empty"));
    }
    Ok(out)
}

fn next_val<'a>(args: &'a [String], i: &mut usize, flag: &str) -> Result<&'a str, String> {
    *i += 1;
    args.get(*i)
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn cmd_collect(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    let mut scenarios_dir = None;
    let mut prefix = String::from("train-");
    let mut seeds = None;
    let mut workers = 24usize;
    let mut side = 0usize;
    let mut reward_profile = None;
    let mut feature_schema = String::from("v4");
    let mut include_coordinated = false;
    let mut out = None;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--scenarios-dir" => {
                scenarios_dir = Some(PathBuf::from(next_val(args, &mut i, flag)?));
            }
            "--prefix" => {
                prefix = next_val(args, &mut i, flag)?.to_string();
            }
            "--seeds" => {
                seeds = Some(parse_csv_list::<u64>(
                    next_val(args, &mut i, flag)?,
                    "--seeds",
                )?);
            }
            "--workers" => {
                let v = next_val(args, &mut i, flag)?;
                workers = v.parse::<usize>().map_err(|_| "invalid --workers")?;
            }
            "--side" => {
                let v = next_val(args, &mut i, flag)?;
                side = v.parse::<usize>().map_err(|_| "invalid --side")?;
            }
            "--reward-profile" => {
                reward_profile = Some(parse_reward_profile(next_val(args, &mut i, flag)?)?);
            }
            "--feature-schema" => {
                feature_schema = next_val(args, &mut i, flag)?.to_string();
            }
            "--include-coordinated" => {
                include_coordinated = true;
            }
            "--out" => {
                out = Some(PathBuf::from(next_val(args, &mut i, flag)?));
            }
            unknown => return Err(format!("unknown collect option {unknown}\n\n{HELP}")),
        }
        i += 1;
    }

    let out_path = out.ok_or("collect requires --out FILE.json")?;
    if out_path.exists() {
        return Err(format!(
            "refusing to overwrite existing output {}",
            out_path.display()
        ));
    }
    let cfg = CollectConfig {
        scenarios_dir: scenarios_dir.ok_or("collect requires --scenarios-dir DIR")?,
        prefix,
        seeds,
        workers,
        side,
        reward_profile: reward_profile.ok_or("--reward-profile is required; select the frozen campaign profile or resource_value_v3 for new collection")?,
        feature_schema,
        include_coordinated,
    };

    let started = Instant::now();
    let ds = collect_dataset(&cfg)?;
    save_dataset(&out_path, &ds)?;

    let template_model = ach_train::counterfactual::new_template_model(&ds.feature_schema, 0)?;
    let active_features =
        ach_train::counterfactual::FeatureScaler::fit(&ds.rows, ds.input_names.len())?
            .active_count();
    let eval = ach_train::counterfactual::evaluate_policy_on_rows(&template_model, &ds.rows)?;
    let bg = &eval.overall.best_global_constant;
    let orc = &eval.overall.oracle_by_win_then_score;
    println!(
        "collected rows={} schema={} active_features={}/{} best_const=({}, {:.2}%, {:.2}) oracle=({:.2}%, {:.2}) elapsed={:.1}s -> {}",
        ds.rows.len(),
        ds.feature_schema,
        active_features,
        ds.input_names.len(),
        bg.plan,
        bg.win_rate * 100.0,
        bg.mean_score,
        orc.win_rate * 100.0,
        orc.mean_score,
        started.elapsed().as_secs_f64(),
        out_path.display(),
    );
    Ok(())
}

fn prepare_new_dir(out: &Path) -> Result<(), String> {
    if out.exists() {
        return Err(format!(
            "refusing to overwrite existing output directory {}",
            out.display()
        ));
    }
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("create parent dir {}: {e}", parent.display()))?;
    }
    fs::create_dir(out).map_err(|e| format!("create output dir {}: {e}", out.display()))
}

fn constant_rates(bucket: &BucketSummary) -> String {
    CONSTANT_PLANS
        .iter()
        .map(|(name, _)| {
            let key = if bucket.constant_availability[*name].fallback > 0 {
                format!("{name}_or_first_legal")
            } else {
                (*name).to_owned()
            };
            format!("{key}={:.1}%", bucket.policies[&key].win_rate * 100.0)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn print_eval_line(label: &str, eval: &DatasetEvalSummary) {
    let o = &eval.overall;
    let p = &o.policies;
    let lrn = &p["learned"];
    let coord = p
        .get("coordinated")
        .map(|c| format!(" crd={:.2}%/{:.1}", c.win_rate * 100.0, c.mean_score))
        .unwrap_or_default();
    let orc = &o.oracle_by_win_then_score;
    println!(
        "{label:5} (n={:4}): lrn={:5.2}%/{:5.1} ({:+.2}%/{:+.1} vs {}) | {}{} | orc={:5.2}%/{:5.1} | acts={:?}",
        o.count,
        lrn.win_rate * 100.0,
        lrn.mean_score,
        eval.gain_over_best_global_win_rate * 100.0,
        eval.gain_over_best_global_score,
        o.best_global_constant.plan,
        constant_rates(o),
        coord,
        orc.win_rate * 100.0,
        orc.mean_score,
        eval.action_counts,
    );
}

fn print_stratum_breakdown(label: &str, eval: &DatasetEvalSummary) {
    println!("--- {label} by mission/terrain ---");
    for (key, bucket) in &eval.by_mission_terrain {
        let p = &bucket.policies;
        let lrn = &p["learned"];
        let bg = &bucket.best_global_constant;
        let orc = &bucket.oracle_by_win_then_score;
        let acts = constant_rates(bucket);
        println!(
            "  {key:24} (n={:3}): lrn={:5.1}%/{:5.1} vs {:7}={:5.1}%/{:5.1} | {acts} | orc={:5.1}%",
            bucket.count,
            lrn.win_rate * 100.0,
            lrn.mean_score,
            bg.plan,
            bg.win_rate * 100.0,
            bg.mean_score,
            orc.win_rate * 100.0,
        );
    }
}

fn cmd_fit(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    let mut train_paths = Vec::new();
    let mut dev_path = None;
    let mut test_path = None;
    let mut cfg = FitConfig::default();
    let mut loss_name = String::from("hybrid");
    let mut entropy = 0.005_f64;
    let mut out = None;
    let mut research_only = false;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--research-only" => research_only = true,
            "--train" => train_paths.push(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--dev" => dev_path = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--test" => test_path = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--hidden" => {
                cfg.hidden = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --hidden")?;
            }
            "--loss" => loss_name = next_val(args, &mut i, flag)?.to_string(),
            "--entropy" => {
                entropy = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --entropy")?;
            }
            "--weight-decay" => {
                cfg.weight_decay = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --weight-decay")?;
            }
            "--dropout" => {
                cfg.dropout = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --dropout")?;
            }
            "--lr" => {
                cfg.learning_rate = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --lr")?;
            }
            "--lr-final" => {
                cfg.learning_rate_final = Some(
                    next_val(args, &mut i, flag)?
                        .parse()
                        .map_err(|_| "invalid --lr-final")?,
                );
            }
            "--epochs" => {
                cfg.epochs = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --epochs")?;
            }
            "--batch-size" => {
                cfg.batch_size = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --batch-size")?;
            }
            "--restarts" => {
                cfg.restarts = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --restarts")?;
            }
            "--seed" => {
                cfg.seed = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --seed")?;
            }
            "--reward-scale" => {
                cfg.reward_scale = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --reward-scale")?;
            }
            "--out" => out = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            unknown => return Err(format!("unknown fit option {unknown}\n\n{HELP}")),
        }
        i += 1;
    }

    cfg.loss = parse_loss_name(&loss_name, entropy)?;
    if train_paths.is_empty() {
        return Err("fit requires at least one --train FILE.json".into());
    }
    let dev_path = dev_path.ok_or("fit requires --dev FILE.json")?;
    let out_dir = out.ok_or("fit requires --out NEW_DIR")?;
    require_research_export(research_only)?;

    let train_ds: Vec<CounterfactualDataset> = train_paths
        .iter()
        .map(|p| load_dataset(p))
        .collect::<Result<Vec<_>, _>>()?;
    let train_refs: Vec<&CounterfactualDataset> = train_ds.iter().collect();
    let dev_ds = load_dataset(&dev_path)?;
    let test_ds = test_path.as_ref().map(|p| load_dataset(p)).transpose()?;

    prepare_new_dir(&out_dir)?;
    let started = Instant::now();
    let result = fit_counterfactual(&train_refs, &dev_ds, test_ds.as_ref(), &cfg)?;

    eprintln!(
        "research-only policy: development selection passed, but mission-effect evidence is unavailable; policy is not qualified for promotion"
    );

    let policy_json = result.policy.to_json().map_err(|e| e.to_string())?;
    fs::write(out_dir.join("research-policy.json"), policy_json)
        .map_err(|e| format!("write research-policy.json: {e}"))?;
    let summary_bytes =
        serde_json::to_vec_pretty(&result).map_err(|e| format!("serialize summary: {e}"))?;
    fs::write(out_dir.join("summary.json"), summary_bytes)
        .map_err(|e| format!("write summary.json: {e}"))?;
    let mut hist = fs::File::create(out_dir.join("history.jsonl"))
        .map_err(|e| format!("create history.jsonl: {e}"))?;
    for row in &result.best_restart_history {
        serde_json::to_writer(&mut hist, row).map_err(|e| e.to_string())?;
        hist.write_all(b"\n").map_err(|e| e.to_string())?;
    }

    println!(
        "fit completed in {:.2}s (restart={}, epoch={}, active_features={}/{})",
        started.elapsed().as_secs_f64(),
        result.best_restart,
        result.best_epoch,
        result.scaler.active_count(),
        result.scaler.mean.len(),
    );
    print_eval_line("train", &result.train);
    print_eval_line("dev", &result.dev);
    if let Some(test) = &result.test {
        print_eval_line("test", test);
        print_stratum_breakdown("test", test);
    } else {
        print_stratum_breakdown("dev", &result.dev);
    }
    Ok(())
}

fn loss_label(loss: CounterfactualLoss) -> String {
    match loss {
        CounterfactualLoss::AdvantageMse => "adv_mse".into(),
        CounterfactualLoss::ExpectedReward { entropy_coeff } => format!("exp_r({entropy_coeff})"),
        CounterfactualLoss::Hybrid { entropy_coeff } => format!("hybrid({entropy_coeff})"),
    }
}

fn require_research_export(research_only: bool) -> Result<(), String> {
    if research_only {
        Ok(())
    } else {
        Err("mission-effect evidence is unavailable; deployable export is blocked. Pass --research-only to produce explicitly unqualified research artifacts".into())
    }
}

fn cmd_sweep(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    let mut train_paths = Vec::new();
    let mut dev_path = None;
    let mut test_path = None;
    let mut hiddens = vec![0usize, 16, 32];
    let mut weight_decays = vec![0.001_f32, 0.01, 0.05, 0.1];
    let mut loss_names = vec![
        String::from("advantage_mse"),
        String::from("expected_reward"),
        String::from("hybrid"),
    ];
    let mut dropouts = vec![0.0_f32, 0.15];
    let mut entropy = 0.005_f64;
    let mut lr = 0.01_f32;
    let mut lr_final = None;
    let mut epochs = 150usize;
    let mut batch_size = 64usize;
    let mut restarts = 3usize;
    let mut seed = 1u64;
    let mut reward_scale = 1000.0_f64;
    let mut workers = 24usize;
    let mut out = None;
    let mut research_only = false;

    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--research-only" => research_only = true,
            "--train" => train_paths.push(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--dev" => dev_path = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--test" => test_path = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            "--hiddens" => {
                hiddens = parse_csv_list(next_val(args, &mut i, flag)?, flag)?;
            }
            "--weight-decays" => {
                weight_decays = parse_csv_list(next_val(args, &mut i, flag)?, flag)?;
            }
            "--losses" => {
                loss_names = parse_csv_list(next_val(args, &mut i, flag)?, flag)?;
            }
            "--dropouts" => {
                dropouts = parse_csv_list(next_val(args, &mut i, flag)?, flag)?;
            }
            "--entropy" => {
                entropy = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --entropy")?;
            }
            "--lr" => {
                lr = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --lr")?;
            }
            "--lr-final" => {
                lr_final = Some(
                    next_val(args, &mut i, flag)?
                        .parse()
                        .map_err(|_| "invalid --lr-final")?,
                );
            }
            "--epochs" => {
                epochs = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --epochs")?;
            }
            "--batch-size" => {
                batch_size = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --batch-size")?;
            }
            "--restarts" => {
                restarts = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --restarts")?;
            }
            "--seed" => {
                seed = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --seed")?;
            }
            "--reward-scale" => {
                reward_scale = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --reward-scale")?;
            }
            "--workers" => {
                workers = next_val(args, &mut i, flag)?
                    .parse()
                    .map_err(|_| "invalid --workers")?;
            }
            "--out" => out = Some(PathBuf::from(next_val(args, &mut i, flag)?)),
            unknown => return Err(format!("unknown sweep option {unknown}\n\n{HELP}")),
        }
        i += 1;
    }

    if train_paths.is_empty() {
        return Err("sweep requires at least one --train FILE.json".into());
    }
    let dev_path = dev_path.ok_or("sweep requires --dev FILE.json")?;
    let out_dir = out.ok_or("sweep requires --out NEW_DIR")?;
    require_research_export(research_only)?;
    let losses: Vec<CounterfactualLoss> = loss_names
        .iter()
        .map(|s| parse_loss_name(s, entropy))
        .collect::<Result<Vec<_>, _>>()?;

    let train_ds: Vec<CounterfactualDataset> = train_paths
        .iter()
        .map(|p| load_dataset(p))
        .collect::<Result<Vec<_>, _>>()?;
    let train_refs: Vec<&CounterfactualDataset> = train_ds.iter().collect();
    let dev_ds = load_dataset(&dev_path)?;
    let test_ds = test_path.as_ref().map(|p| load_dataset(p)).transpose()?;
    let mut check = train_refs.clone();
    check.push(&dev_ds);
    if let Some(t) = &test_ds {
        check.push(t);
    }
    ensure_compatible_datasets(&check)?;

    let sweep_cfg = SweepConfig {
        hiddens,
        weight_decays,
        losses,
        dropouts,
        learning_rate: lr,
        learning_rate_final: lr_final,
        epochs,
        batch_size,
        restarts,
        seed,
        reward_scale,
        workers,
    };

    prepare_new_dir(&out_dir)?;
    let started = Instant::now();
    let res = sweep_counterfactual(&train_refs, &dev_ds, test_ds.as_ref(), &sweep_cfg)?;

    eprintln!(
        "research-only policy: development selection passed, but mission-effect evidence is unavailable; policy is not qualified for promotion"
    );

    let policy_json = res.winner.policy.to_json().map_err(|e| e.to_string())?;
    fs::write(out_dir.join("research-policy.json"), policy_json)
        .map_err(|e| format!("write research-policy.json: {e}"))?;
    let summary_bytes =
        serde_json::to_vec_pretty(&res).map_err(|e| format!("serialize summary: {e}"))?;
    fs::write(out_dir.join("summary.json"), summary_bytes)
        .map_err(|e| format!("write summary.json: {e}"))?;
    let mut hist = fs::File::create(out_dir.join("history.jsonl"))
        .map_err(|e| format!("create history.jsonl: {e}"))?;
    for row in &res.winner.best_restart_history {
        serde_json::to_writer(&mut hist, row).map_err(|e| e.to_string())?;
        hist.write_all(b"\n").map_err(|e| e.to_string())?;
    }

    let mut ranked: Vec<&SweepCandidateSummary> = res.candidates.iter().collect();
    ranked.sort_by(|a, b| {
        b.dev_mean_score
            .total_cmp(&a.dev_mean_score)
            .then_with(|| b.dev_win_rate.total_cmp(&a.dev_win_rate))
    });
    println!(
        "sweep evaluated {} configs in {:.2}s; top candidates by dev score:",
        res.candidates.len(),
        started.elapsed().as_secs_f64()
    );
    for cand in ranked.iter().take(10) {
        let star = if cand.candidate_index == res.winner_index {
            "*"
        } else {
            " "
        };
        println!(
            " {star} h={:2} wd={:<6} drop={:<4} {:15} ep={:3} | trn={:5.2}%/{:5.1} | dev={:5.2}%/{:5.1} ({:+.2}%/{:+.1}) | acts={:?}",
            cand.config.hidden,
            cand.config.weight_decay,
            cand.config.dropout,
            loss_label(cand.config.loss),
            cand.best_epoch,
            cand.train_win_rate * 100.0,
            cand.train_mean_score,
            cand.dev_win_rate * 100.0,
            cand.dev_mean_score,
            cand.dev_gain_over_best_global_win_rate * 100.0,
            cand.dev_gain_over_best_global_score,
            cand.dev_action_counts,
        );
    }

    println!();
    print_eval_line("train", &res.winner.train);
    print_eval_line("dev", &res.winner.dev);
    if let Some(test) = &res.winner.test {
        print_eval_line("test", test);
        print_stratum_breakdown("test", test);
    } else {
        print_stratum_breakdown("dev", &res.winner.dev);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_and_sweep_fail_before_input_or_output_without_research_opt_in() {
        let args: Vec<String> = [
            "--train",
            "missing-train.json",
            "--dev",
            "missing-dev.json",
            "--out",
            "missing-out",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        for result in [cmd_fit(&args), cmd_sweep(&args)] {
            assert!(result.unwrap_err().contains("deployable export is blocked"));
        }
        assert!(require_research_export(true).is_ok());
    }
}
