use ach_train::strategy_ppo::{
    StrategyNativeCalibration, StrategyPpoCheckpoint, StrategyTrainingConfig, train_checkpoint,
    train_native_checkpoint,
};
use minibar::learn::content_hash::sha256;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "Usage: ach-strategy-ppo NEW_OUTPUT_DIRECTORY [TRAINING_CONFIG.json [--native-calibration CALIBRATION.json]]";

fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().ok_or(USAGE)?;
    if first == "--help" || first == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let output = PathBuf::from(first);
    let config = args.next().map(PathBuf::from);
    let calibration = match (args.next(), args.next(), args.next()) {
        (None, None, None) => None,
        (Some(flag), Some(path), None) if flag == "--native-calibration" => {
            let bytes = fs::read(path).map_err(error)?;
            let input =
                serde_json::from_slice::<StrategyNativeCalibration>(&bytes).map_err(error)?;
            input.validate()?;
            Some((input, sha256(&bytes)))
        }
        _ => return Err(USAGE.into()),
    };
    let config = if let Some(path) = config {
        serde_json::from_slice::<StrategyTrainingConfig>(&fs::read(path).map_err(error)?)
            .map_err(error)?
    } else {
        StrategyTrainingConfig::default()
    };
    config.validate()?;
    fs::create_dir(&output).map_err(|err| format!("{}: {err}", output.display()))?;
    if let Some((input, digest)) = calibration {
        let (checkpoint, report) = train_native_checkpoint(config, &input)?;
        export_fit(&output, &checkpoint, &report, Some(digest))?;
        println!(
            "Selected update {}. Native calibration development return: {:+.4}.",
            report.selected_update, report.development_mean_return
        );
    } else {
        let (checkpoint, report) = train_checkpoint(config)?;
        export_fit(&output, &checkpoint, &report, None)?;
        println!(
            "Selected update {}. Matched assessment across {} episodes: {:.4} versus {:.4} baseline.",
            report.selected_update,
            report.assessment_candidate.episodes,
            report.assessment_candidate.mean_score,
            report.assessment_baseline.mean_score,
        );
    }
    Ok(())
}

fn export_fit(
    output: &Path,
    checkpoint: &StrategyPpoCheckpoint,
    report: &impl serde::Serialize,
    calibration_sha256: Option<String>,
) -> Result<(), String> {
    let actor = serde_json::to_vec_pretty(&checkpoint.actor).map_err(error)?;
    let checkpoint_bytes = serde_json::to_vec_pretty(checkpoint).map_err(error)?;
    write(&output.join("actor.json"), &actor)?;
    write(&output.join("checkpoint.json"), &checkpoint_bytes)?;
    save(&output.join("strategy-checkpoint.json"), &checkpoint.actor)?;
    save(&output.join("strategy-report.json"), report)?;
    let mut provenance = serde_json::to_value(report).map_err(error)?;
    if let Some(digest) = calibration_sha256 {
        provenance["native_calibration_sha256"] = digest.into();
    }
    provenance["actor_sha256"] = sha256(&actor).into();
    provenance["checkpoint_sha256"] = sha256(&checkpoint_bytes).into();
    save(&output.join("report.json"), &provenance)?;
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
