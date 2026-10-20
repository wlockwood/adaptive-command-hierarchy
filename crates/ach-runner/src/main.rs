mod artifacts;
use std::{collections::BTreeSet, path::PathBuf};
const HELP: &str = "Adaptive Command Hierarchy: deterministic MiniBAR POC\nUsage: ach-runner --scenario FILE [--seed N] [--max-ticks N] [--doctrine preserve|raid|sacrifice] [--out DIRECTORY]\nScenario-relative catalog/map paths are supported. Existing output paths are never overwritten.\n";
fn main() {
    if let Err(e) = run() {
        eprintln!("ACH: {e}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    let mut scenario = None;
    let mut output = None;
    let mut seed = None;
    let mut max_ticks = None;
    let mut doctrine = None;
    let mut n = 0;
    while n < args.len() {
        let key = &args[n];
        if !["--scenario", "--out", "--seed", "--max-ticks", "--doctrine"].contains(&key.as_str()) {
            return Err(format!("unknown option {key}; use --help"));
        }
        if !seen.insert(key) {
            return Err(format!("duplicate option {key}"));
        }
        let value = args
            .get(n + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key.as_str() {
            "--scenario" => scenario = Some(PathBuf::from(value)),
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
    let path = scenario.ok_or("--scenario is required; use --help")?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut config: ach_minibar::EpisodeConfig =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if let Some(n) = seed {
        config.seed = n;
    }
    if let Some(n) = max_ticks {
        config.max_ticks = n;
    }
    if let Some(d) = doctrine {
        config.bots[0].doctrine = d;
    }
    let base = path.parent().unwrap_or(std::path::Path::new("."));
    for p in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        if p.is_relative() {
            *p = base.join(&*p);
        }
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
