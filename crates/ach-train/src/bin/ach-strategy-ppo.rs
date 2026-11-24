use ach_train::strategy_ppo::{StrategyTrainingConfig, train_checkpoint};
use minibar::learn::content_hash::sha256;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "Usage: ach-strategy-ppo NEW_OUTPUT_DIRECTORY [TRAINING_CONFIG.json]";

fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().ok_or(USAGE)?;
    if first == "--help" || first == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let output = PathBuf::from(first);
    let config = args.next().map(PathBuf::from);
    if args.next().is_some() {
        return Err(USAGE.into());
    }
    let config = if let Some(path) = config {
        serde_json::from_slice::<StrategyTrainingConfig>(&fs::read(path).map_err(error)?)
            .map_err(error)?
    } else {
        StrategyTrainingConfig::default()
    };
    config.validate()?;
    fs::create_dir(&output).map_err(|err| format!("{}: {err}", output.display()))?;
    let (checkpoint, report) = train_checkpoint(config)?;
    let actor = serde_json::to_vec_pretty(&checkpoint.actor).map_err(error)?;
    let checkpoint_bytes = serde_json::to_vec_pretty(&checkpoint).map_err(error)?;
    write(&output.join("actor.json"), &actor)?;
    write(&output.join("checkpoint.json"), &checkpoint_bytes)?;
    save(&output.join("strategy-checkpoint.json"), &checkpoint.actor)?;
    save(&output.join("strategy-report.json"), &report)?;
    let mut provenance = serde_json::to_value(&report).map_err(error)?;
    provenance["actor_sha256"] = sha256(&actor).into();
    provenance["checkpoint_sha256"] = sha256(&checkpoint_bytes).into();
    save(&output.join("report.json"), &provenance)?;
    println!(
        "Selected update {}. Matched assessment across {} episodes: {:.4} versus {:.4} baseline.",
        report.selected_update,
        report.assessment_candidate.episodes,
        report.assessment_candidate.mean_score,
        report.assessment_baseline.mean_score,
    );
    Ok(())
}

fn error(err: impl std::fmt::Display) -> String {
    err.to_string()
}

fn save(path: &Path, data: &impl serde::Serialize) -> Result<(), String> {
    write(path, &serde_json::to_vec_pretty(data).map_err(error)?)
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    fs::File::create_new(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(error)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
