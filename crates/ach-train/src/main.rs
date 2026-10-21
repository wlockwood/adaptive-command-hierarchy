use ach_train::{resume_run, run_new};
use std::path::PathBuf;

const HELP: &str = "ach-train - native platoon policy training

USAGE:
  ach-train --config FILE --out NEW_DIR [--generations N]
  ach-train --resume RUN_DIR --generations ADDITIONAL
  ach-train --gradient-config FILE --out NEW_DIR [--iterations N]
  ach-train --gradient-resume RUN_DIR --iterations ADDITIONAL
  ach-train --safe-tempo-config FILE --out NEW_DIR [--generations N]
  ach-train --safe-tempo-resume RUN_DIR --generations ADDITIONAL
  ach-train --help

Config JSON requires schema_version, train, development, seeds, development_seeds.
Optional controls: side, generations, population (even), workers, seed, sigma,
learning_rate, hidden (0..=32). Scenario paths are relative to the config file;
scenario map/catalog paths are relative to each scenario file.
Safe tempo requires initial_policy. Its train and development cases are both
optimization/regression data. Use safe-policy.json as the feasible incumbent;
raw-development-best-policy.json is diagnostic and may violate constraints.
";

fn main() {
    if let Err(error) = execute(std::env::args().skip(1).collect()) {
        eprintln!("ach-train: {error}");
        std::process::exit(2);
    }
}

fn execute(args: Vec<String>) -> Result<(), String> {
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if args
        .iter()
        .any(|arg| arg == "--safe-tempo-config" || arg == "--safe-tempo-resume")
    {
        return execute_safe_tempo(args);
    }
    if args
        .iter()
        .any(|arg| arg == "--gradient-config" || arg == "--gradient-resume")
    {
        return execute_gradient(args);
    }
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut generations = None;
    let mut i = 0;
    while i < args.len() {
        let flag = &args[i];
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag.as_str() {
            "--config" if config.is_none() => config = Some(PathBuf::from(value)),
            "--out" if output.is_none() => output = Some(PathBuf::from(value)),
            "--resume" if resume.is_none() => resume = Some(PathBuf::from(value)),
            "--generations" if generations.is_none() => {
                generations = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--generations must be a positive integer")?,
                );
            }
            "--config" | "--out" | "--resume" | "--generations" => {
                return Err(format!("duplicate option {flag}"));
            }
            _ => return Err(format!("unknown option {flag}\n\n{HELP}")),
        }
        i += 2;
    }
    match (config, output, resume) {
        (Some(config), Some(output), None) => run_new(&config, &output, generations),
        (None, None, Some(run_dir)) => {
            let n = generations.ok_or("--resume requires --generations ADDITIONAL")?;
            resume_run(&run_dir, n)
        }
        _ => Err("use either --config FILE --out NEW_DIR or --resume RUN_DIR".into()),
    }
}

fn execute_safe_tempo(args: Vec<String>) -> Result<(), String> {
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut generations = None;
    for pair in args.chunks(2) {
        let flag = &pair[0];
        let value = pair
            .get(1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag.as_str() {
            "--safe-tempo-config" if config.is_none() => config = Some(PathBuf::from(value)),
            "--safe-tempo-resume" if resume.is_none() => resume = Some(PathBuf::from(value)),
            "--out" if output.is_none() => output = Some(PathBuf::from(value)),
            "--generations" if generations.is_none() => {
                generations = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--generations must be a positive integer")?,
                )
            }
            _ => {
                return Err(format!(
                    "unknown, duplicate or incompatible safe tempo option {flag}"
                ));
            }
        }
    }
    match (config, output, resume) {
        (Some(config), Some(output), None) => ach_train::safe_tempo::run_new(&config, &output, generations),
        (None, None, Some(output)) => ach_train::safe_tempo::resume_run(&output, generations.ok_or("--safe-tempo-resume requires --generations ADDITIONAL")?),
        _ => Err("use --safe-tempo-config FILE --out NEW_DIR or --safe-tempo-resume RUN_DIR --generations ADDITIONAL".into()),
    }
}

fn execute_gradient(args: Vec<String>) -> Result<(), String> {
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut iterations = None;
    for pair in args.chunks(2) {
        let flag = &pair[0];
        let value = pair
            .get(1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag.as_str() {
            "--gradient-config" if config.is_none() => config = Some(PathBuf::from(value)),
            "--out" if output.is_none() => output = Some(PathBuf::from(value)),
            "--gradient-resume" if resume.is_none() => resume = Some(PathBuf::from(value)),
            "--iterations" if iterations.is_none() => {
                iterations = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--iterations must be a positive integer")?,
                )
            }
            "--gradient-config" | "--out" | "--gradient-resume" | "--iterations" => {
                return Err(format!("duplicate option {flag}"));
            }
            _ => return Err(format!("unknown or incompatible gradient option {flag}")),
        }
    }
    match (config, output, resume) {
        (Some(config), Some(output), None) => ach_train::gradient_training::run_new(&config, &output, iterations),
        (None, None, Some(output)) => ach_train::gradient_training::resume_run(&output, iterations.ok_or("--gradient-resume requires --iterations ADDITIONAL")?),
        _ => Err("use --gradient-config FILE --out NEW_DIR or --gradient-resume RUN_DIR --iterations ADDITIONAL".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_is_success_and_unknown_flags_are_rejected() {
        assert!(execute(vec!["--help".into()]).is_ok());
        assert!(execute(vec!["--wat".into(), "x".into()]).is_err());
        assert!(execute(vec!["--resume".into(), "r".into()]).is_err());
        assert!(execute(vec!["--gradient-resume".into(), "r".into()]).is_err());
        assert!(
            execute(vec![
                "--gradient-config".into(),
                "c".into(),
                "--out".into(),
                "r".into(),
                "--generations".into(),
                "1".into()
            ])
            .is_err()
        );
    }
}
