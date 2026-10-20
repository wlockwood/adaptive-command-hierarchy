use ach_train::{resume_run, run_new};
use std::path::PathBuf;

const HELP: &str = "ach-train - native platoon policy training

USAGE:
  ach-train --config FILE --out NEW_DIR [--generations N]
  ach-train --resume RUN_DIR --generations ADDITIONAL
  ach-train --help

Config JSON requires schema_version, train, development, seeds, development_seeds.
Optional controls: side, generations, population (even), workers, seed, sigma,
learning_rate, hidden (0..=32). Scenario paths are relative to the config file;
scenario map/catalog paths are relative to each scenario file.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_is_success_and_unknown_flags_are_rejected() {
        assert!(execute(vec!["--help".into()]).is_ok());
        assert!(execute(vec!["--wat".into(), "x".into()]).is_err());
        assert!(execute(vec!["--resume".into(), "r".into()]).is_err());
    }
}
