mod artifacts;
mod baselines;
mod inspector;
mod platoon_eval;
use std::{collections::BTreeSet, path::PathBuf};
const HELP: &str = "Adaptive Command Hierarchy: deterministic MiniBAR POC\nUsage: ach-runner --scenario FILE [--seed N] [--max-ticks N] [--doctrine preserve|raid|sacrifice] [--selector heuristic|tactical|charge|hold|orbit|encircle|kite] [--learner-side 0|1] [--out DIRECTORY]\n       ach-runner --inspect RUN_DIRECTORY [--out NEW_HTML_FILE]\n       ach-runner --compare-formations SCENARIO_DIRECTORY [--seed N] [--learner-side 0|1] [--out NEW_DIRECTORY]\nComparison defaults: seeds 7 and 19, learner side 0, unchanged opponent. Scenario-relative catalog/map paths are supported. Existing output paths are never overwritten.\n";
fn main() {
    if let Err(e) = run() {
        eprintln!("ACH: {e}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        print!(
            "{HELP}\nPlatoon policies: --platoon-policy legacy|coordinated|direct|screen|pincer|regroup\nLoad a learned platoon: --platoon-model FILE [--learner-side 0|1]\nCombat execution: --combat-execution historical|coordinated|synchronized [--learner-side 0|1] (synchronized is an experimental nonlegacy raid approach)\nWithdrawal approach control: --withdrawal-approach threat_aware|direct [--learner-side 0|1] (requires a nonlegacy platoon)\nCompare complete plans: --compare-platoons SCENARIO_DIRECTORY [--platoon-model FILE] [--seed N] [--out NEW_DIRECTORY]\nPlatoon comparison defaults to assessment seeds 53,67,79,97 and side 0. Train with the separate ach-train binary.\n"
        );
        return Ok(());
    }
    if args.iter().any(|a| a == "--inspect")
        && args.iter().any(|a| {
            [
                "--scenario",
                "--seed",
                "--max-ticks",
                "--doctrine",
                "--selector",
                "--learner-side",
                "--compare-formations",
                "--platoon-policy",
                "--platoon-model",
                "--withdrawal-approach",
                "--combat-execution",
            ]
            .contains(&a.as_str())
        })
    {
        return Err(
            "cannot combine --inspect with --scenario, --seed, --max-ticks or --doctrine".into(),
        );
    }
    let mut seen = BTreeSet::new();
    let mut scenario = None;
    let mut inspect = None;
    let mut output = None;
    let mut seed = None;
    let mut max_ticks = None;
    let mut doctrine = None;
    let mut comparison = None;
    let mut platoon_comparison = None;
    let mut selector = None;
    let mut platoon_policy = None;
    let mut platoon_model = None;
    let mut withdrawal_approach = None;
    let mut combat_execution = None;
    let mut learner_side = 0usize;
    let mut n = 0;
    while n < args.len() {
        let key = &args[n];
        if ![
            "--scenario",
            "--inspect",
            "--out",
            "--seed",
            "--max-ticks",
            "--doctrine",
            "--compare-formations",
            "--selector",
            "--learner-side",
            "--platoon-policy",
            "--platoon-model",
            "--compare-platoons",
            "--withdrawal-approach",
            "--combat-execution",
        ]
        .contains(&key.as_str())
        {
            return Err(format!("unknown option {key}; use --help"));
        }
        if !seen.insert(key) {
            return Err(format!("duplicate option {key}"));
        }
        let value = args
            .get(n + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        if value.starts_with("--") {
            return Err(format!("missing value for {key}"));
        }
        match key.as_str() {
            "--scenario" => scenario = Some(PathBuf::from(value)),
            "--inspect" => inspect = Some(PathBuf::from(value)),
            "--compare-formations" => comparison = Some(PathBuf::from(value)),
            "--compare-platoons" => platoon_comparison = Some(PathBuf::from(value)),
            "--platoon-policy" => {
                let policy: ach_core::PlatoonPolicy = serde_json::from_value(serde_json::json!(value))
                    .map_err(|_| "invalid platoon policy; use legacy|coordinated|direct|screen|pincer|regroup|learned")?;
                if policy == ach_core::PlatoonPolicy::Learned {
                    return Err("use --platoon-model FILE for learned platoon selection".into());
                }
                platoon_policy = Some(policy);
            }
            "--platoon-model" => platoon_model = Some(PathBuf::from(value)),
            "--combat-execution" => {
                combat_execution = Some(
                    serde_json::from_value::<ach_core::CombatExecution>(serde_json::json!(value))
                        .map_err(
                        |_| "invalid combat execution; use historical|coordinated|synchronized",
                    )?,
                );
            }
            "--withdrawal-approach" => {
                withdrawal_approach = Some(
                    serde_json::from_value::<ach_core::brains::withdrawal::WithdrawalApproach>(
                        serde_json::json!(value),
                    )
                    .map_err(|_| "invalid withdrawal approach; use threat_aware or direct")?,
                );
            }
            "--selector" => {
                if !baselines::SELECTORS.contains(&value.as_str()) {
                    return Err(
                        "invalid selector; use heuristic|tactical|charge|hold|orbit|encircle|kite"
                            .into(),
                    );
                }
                selector = Some(value.clone());
            }
            "--learner-side" => {
                learner_side = value
                    .parse::<usize>()
                    .map_err(|_| "invalid learner side; use 0 or 1")?;
                if learner_side > 1 {
                    return Err("invalid learner side; use 0 or 1".into());
                }
            }
            "--out" => output = Some(PathBuf::from(value)),
            "--seed" => seed = Some(value.parse::<u64>().map_err(|_| "invalid seed")?),
            "--max-ticks" => {
                max_ticks = Some(value.parse::<u64>().map_err(|_| "invalid tick limit")?)
            }
            "--doctrine" => {
                doctrine = Some(match value.as_str() {
                    "preserve" => ach_core::Doctrine::Preserve,
                    "raid" => ach_core::Doctrine::Raid,
                    "sacrifice" => ach_core::Doctrine::Sacrifice,
                    _ => return Err("invalid doctrine; use preserve, raid or sacrifice".into()),
                })
            }
            _ => unreachable!(),
        }
        n += 2;
    }
    if let Some(directory) = platoon_comparison {
        if comparison.is_some()
            || inspect.is_some()
            || scenario.is_some()
            || max_ticks.is_some()
            || doctrine.is_some()
            || selector.is_some()
            || platoon_policy.is_some()
            || withdrawal_approach.is_some()
            || combat_execution.is_some()
        {
            return Err(
                "--compare-platoons accepts only --seed, --learner-side, --platoon-model and --out"
                    .into(),
            );
        }
        let seeds = seed.map_or_else(|| vec![53, 67, 79, 97], |seed| vec![seed]);
        let out = output.unwrap_or_else(|| {
            PathBuf::from("runs").join(format!(
                "platoon-comparison-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("clock")
                    .as_nanos()
            ))
        });
        platoon_eval::compare(
            &directory,
            platoon_model.as_deref(),
            &seeds,
            learner_side,
            &out,
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    }
    if let Some(run) = inspect {
        if scenario.is_some() || seed.is_some() || max_ticks.is_some() || doctrine.is_some() {
            return Err(
                "cannot combine --inspect with --scenario, --seed, --max-ticks or --doctrine"
                    .into(),
            );
        }
        let out = output.unwrap_or_else(|| run.join("replay.html"));
        inspector::inspect(&run, &out).map_err(|e| e.to_string())?;
        println!("Verified recording; offline inspector: {}", out.display());
        return Ok(());
    }
    if let Some(directory) = comparison {
        if scenario.is_some()
            || max_ticks.is_some()
            || doctrine.is_some()
            || selector.is_some()
            || platoon_policy.is_some()
            || platoon_model.is_some()
            || withdrawal_approach.is_some()
            || combat_execution.is_some()
        {
            return Err("cannot combine --compare-formations with --scenario, --max-ticks, --doctrine or --selector".into());
        }
        let seeds = seed.map_or_else(|| vec![7, 19], |seed| vec![seed]);
        let out = output.unwrap_or_else(|| {
            PathBuf::from("runs").join(format!(
                "formation-baselines-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .expect("system clock")
                    .as_nanos()
            ))
        });
        baselines::compare(&directory, &seeds, learner_side, &out).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if selector.is_none()
        && platoon_policy.is_none()
        && platoon_model.is_none()
        && withdrawal_approach.is_none()
        && combat_execution.is_none()
        && seen
            .iter()
            .any(|option| option.as_str() == "--learner-side")
    {
        return Err(
            "--learner-side requires a policy, selector, execution override, withdrawal approach or comparison".into(),
        );
    }
    let path = scenario.ok_or("--scenario is required; use --help")?;
    if platoon_policy.is_some() && platoon_model.is_some() {
        return Err("choose either --platoon-policy or --platoon-model".into());
    }
    let mut config = baselines::load_scenario(&path).map_err(|e| e.to_string())?;
    if let Some(n) = seed {
        config.seed = n;
    }
    if let Some(n) = max_ticks {
        config.max_ticks = n;
    }
    if let Some(d) = doctrine {
        config.bots[0].doctrine = d;
    }
    if let Some(selector) = selector {
        baselines::set_selector(&mut config, learner_side, &selector).map_err(|e| e.to_string())?;
    }
    if let Some(policy) = platoon_policy {
        config.bots[learner_side].platoon_policy = policy;
        config.bots[learner_side].platoon_model = None;
    }
    if let Some(path) = platoon_model {
        let model = ach_core::policy::DensePolicy::from_json(
            &std::fs::read_to_string(&path)
                .map_err(|e| format!("platoon model {}: {e}", path.display()))?,
        )
        .map_err(|e| format!("invalid platoon model: {e}"))?;
        ach_core::platoon_policy::validate_model(&model)
            .map_err(|e| format!("incompatible platoon model: {e}"))?;
        config.bots[learner_side].platoon_policy = ach_core::PlatoonPolicy::Learned;
        config.bots[learner_side].platoon_model = Some(model);
    }
    if let Some(approach) = withdrawal_approach {
        if config.bots[learner_side].platoon_policy == ach_core::PlatoonPolicy::Legacy {
            return Err("--withdrawal-approach requires a nonlegacy platoon policy".into());
        }
        config.bots[learner_side].withdrawal_approach = approach;
    }
    if let Some(execution) = combat_execution {
        config.bots[learner_side].combat_execution = execution;
    }
    config.validate().map_err(|e| e.to_string())?;
    let output = output
        .unwrap_or_else(|| PathBuf::from("runs").join(format!("{}-{}", config.name, config.seed)));
    if output.exists() {
        return Err(format!(
            "output already exists: {}; choose a new --out",
            output.display()
        ));
    }
    let result = ach_minibar::run_episode(&config).map_err(|e| e.to_string())?;
    artifacts::write_artifacts(&output, &config, &result).map_err(|e| e.to_string())?;
    println!(
        "{}: {} ticks, {} engine actions, {} rejected; evidence: {}",
        config.name,
        result.summary.ticks,
        result.summary.issued_actions,
        result.summary.rejected,
        output.display()
    );
    for side in &result.summary.outcomes {
        println!(
            "side {} {:?}: success={}, losses={}, reinforcement={}",
            side.side, side.mission, side.success, side.losses, side.delivered
        );
    }
    Ok(())
}
