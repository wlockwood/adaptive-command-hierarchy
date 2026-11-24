use ach_train::{resume_run, run_new};
use std::path::PathBuf;

const HELP: &str = "ach-train - native platoon policy training

USAGE:
  ach-train --config FILE --out NEW_DIR --research-only [--generations N]
  ach-train --resume RUN_DIR --generations ADDITIONAL
  ach-train --gradient-config FILE --out NEW_DIR [--iterations N]
  ach-train --gradient-resume RUN_DIR --iterations ADDITIONAL
  ach-train --gradient-fork RUN_DIR --gradient-config FILE --out NEW_DIR --iterations N
  ach-train --pipeline-job ABS_JOB.json --out NEW_DIR
  ach-train --safe-tempo-config FILE --out NEW_DIR --research-only [--generations N]
  ach-train --safe-tempo-resume RUN_DIR --generations ADDITIONAL
  ach-train --upgrade-platoon-policy FILE --out NEW_FILE [--feature-schema v2|v3|v4]
  ach-train --training-capabilities
  ach-train --help

Config JSON requires schema_version, train, development, seeds, development_seeds.
New ES and safe-tempo output is research only and is not qualified for deployment.
Optional controls: side, generations, population (even), workers, seed, sigma,
learning_rate, hidden (0..=256). Scenario paths are relative to the config file;
scenario map/catalog paths are relative to each scenario file.
Safe tempo requires initial_policy. Its train and development cases are both
optimization/regression data. safe-policy.json is feasible only against the
configured training constraints; it is research-only and not mission-qualified.
raw-development-best-policy.json is diagnostic and may violate constraints.
";

fn main() {
    if let Err(error) = execute(std::env::args().skip(1).collect()) {
        eprintln!("ach-train: {error}");
        std::process::exit(2);
    }
}

fn execute(args: Vec<String>) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--training-capabilities") {
        if args.len() != 1 {
            return Err("--training-capabilities accepts no other arguments".into());
        }
        println!(
            "{}",
            serde_json::json!({
                "schema_version": 1,
                "episode_schedule": ["input_order", "longest_estimated_work_first_v1"],
                "initial_phase_fusion": ["separate", "dev_train_first_rollout_v1"],
                "parallel_initial_reference": {"supported": true, "default": false, "actor_advantage_baseline": "initial_reference"},
                "activity_schema_version": 2,
                "pipeline_job_schema_version": 1
            })
        );
        return Ok(());
    }
    if args.is_empty() || args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{HELP}");
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--upgrade-platoon-policy") {
        return execute_policy_upgrade(args);
    }
    if args.iter().any(|arg| arg == "--pipeline-job") {
        let mut job = None;
        let mut output = None;
        for pair in args.chunks(2) {
            let value = pair.get(1).ok_or("pipeline options require values")?;
            match pair[0].as_str() {
                "--pipeline-job" if job.is_none() => job = Some(PathBuf::from(value)),
                "--out" if output.is_none() => output = Some(PathBuf::from(value)),
                _ => return Err("use --pipeline-job ABS_JOB.json --out NEW_DIR".into()),
            }
        }
        return ach_train::gradient_training::pipeline::run_job(
            &job.ok_or("pipeline requires --pipeline-job")?,
            &output.ok_or("pipeline requires --out NEW_DIR")?,
        );
    }
    if args
        .iter()
        .any(|arg| arg == "--safe-tempo-config" || arg == "--safe-tempo-resume")
    {
        return execute_safe_tempo(args);
    }
    if args.iter().any(|arg| {
        arg == "--gradient-config" || arg == "--gradient-resume" || arg == "--gradient-fork"
    }) {
        return execute_gradient(args);
    }
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut generations = None;
    let mut research_only = false;
    let mut i = 0;
    while i < args.len() {
        let flag = &args[i];
        if flag == "--research-only" {
            if research_only { return Err("duplicate option --research-only".into()); }
            research_only = true;
            i += 1;
            continue;
        }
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
        (Some(config), Some(output), None) if research_only => ach_train::run_new_research(&config, &output, generations),
        (Some(config), Some(output), None) => run_new(&config, &output, generations),
        (None, None, Some(run_dir)) => {
            if research_only { return Err("--research-only applies only to new ES runs".into()); }
            let n = generations.ok_or("--resume requires --generations ADDITIONAL")?;
            resume_run(&run_dir, n)
        }
        _ => Err("use either --config FILE --out NEW_DIR or --resume RUN_DIR".into()),
    }
}

fn execute_policy_upgrade(args: Vec<String>) -> Result<(), String> {
    let mut input = None;
    let mut output = None;
    let mut feature_schema = None;
    for pair in args.chunks(2) {
        let value = pair.get(1).ok_or("policy upgrade options require values")?;
        match pair[0].as_str() {
            "--upgrade-platoon-policy" if input.is_none() => input = Some(PathBuf::from(value)),
            "--out" if output.is_none() => output = Some(PathBuf::from(value)),
            "--feature-schema" if feature_schema.is_none() => feature_schema = Some(value.as_str()),
            _ => return Err("use --upgrade-platoon-policy FILE --out NEW_FILE".into()),
        }
    }
    let input = input.ok_or("policy upgrade requires an input file")?;
    let output = output.ok_or("policy upgrade requires --out NEW_FILE")?;
    let model = ach_core::policy::DensePolicy::from_json(
        &std::fs::read_to_string(&input).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let upgraded = match feature_schema.unwrap_or("v2") {
        "v2" => ach_core::platoon_policy::upgrade_model_v2(&model),
        "v3" => ach_core::platoon_policy::upgrade_model_v3(&model),
        "v4" => ach_core::platoon_policy::upgrade_model_v4(&model),
        _ => return Err("--feature-schema must be v2, v3, or v4".into()),
    }
    .map_err(|e| e.to_string())?;
    let json = upgraded.to_json().map_err(|e| e.to_string())?;
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)
        .map_err(|e| e.to_string())?;
    file.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
    println!(
        "Upgraded {} to {} ({} inputs; inherited weights preserved).",
        input.display(),
        output.display(),
        upgraded.input_names.len()
    );
    Ok(())
}

fn execute_safe_tempo(args: Vec<String>) -> Result<(), String> {
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut generations = None;
    let mut research_only = false;
    let mut index = 0;
    while index < args.len() {
        let flag = &args[index];
        if flag == "--research-only" {
            if research_only { return Err("duplicate --research-only".into()); }
            research_only = true;
            index += 1;
            continue;
        }
        let value = args
            .get(index + 1)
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
        index += 2;
    }
    match (config, output, resume) {
        (Some(config), Some(output), None) if research_only => ach_train::safe_tempo::run_new_research(&config, &output, generations),
        (Some(config), Some(output), None) => ach_train::safe_tempo::run_new(&config, &output, generations),
        (None, None, Some(output)) if !research_only => ach_train::safe_tempo::resume_run(&output, generations.ok_or("--safe-tempo-resume requires --generations ADDITIONAL")?),
        _ => Err("use --safe-tempo-config FILE --out NEW_DIR or --safe-tempo-resume RUN_DIR --generations ADDITIONAL".into()),
    }
}

fn execute_gradient(args: Vec<String>) -> Result<(), String> {
    let mut config = None;
    let mut output = None;
    let mut resume = None;
    let mut iterations = None;
    let mut fork = None;
    for pair in args.chunks(2) {
        let flag = &pair[0];
        let value = pair
            .get(1)
            .ok_or_else(|| format!("{flag} requires a value"))?;
        match flag.as_str() {
            "--gradient-config" if config.is_none() => config = Some(PathBuf::from(value)),
            "--out" if output.is_none() => output = Some(PathBuf::from(value)),
            "--gradient-resume" if resume.is_none() => resume = Some(PathBuf::from(value)),
            "--gradient-fork" if fork.is_none() => fork = Some(PathBuf::from(value)),
            "--iterations" if iterations.is_none() => {
                iterations = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "--iterations must be a positive integer")?,
                )
            }
            "--gradient-config" | "--out" | "--gradient-resume" | "--gradient-fork"
            | "--iterations" => {
                return Err(format!("duplicate option {flag}"));
            }
            _ => return Err(format!("unknown or incompatible gradient option {flag}")),
        }
    }
    match (config, output, resume, fork) {
        (Some(config), Some(output), None, None) => ach_train::gradient_training::run_new(&config, &output, iterations),
        (None, None, Some(output), None) => ach_train::gradient_training::resume_run(&output, iterations.ok_or("--gradient-resume requires --iterations ADDITIONAL")?),
        (Some(config),Some(output),None,Some(source))=>ach_train::gradient_training::fork_run(&source,&config,&output,iterations),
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

    #[test]
    fn policy_upgrade_preserves_input_and_refuses_existing_output() {
        let root = std::env::temp_dir().join(format!("ach-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let input = root.join("old.json");
        let output = root.join("new.json");
        let original = ach_core::platoon_policy::new_model(8)
            .unwrap()
            .to_json()
            .unwrap();
        std::fs::write(&input, &original).unwrap();
        let args = vec![
            "--upgrade-platoon-policy".into(),
            input.to_string_lossy().into_owned(),
            "--out".into(),
            output.to_string_lossy().into_owned(),
        ];
        assert!(execute(args.clone()).is_ok());
        let upgraded =
            ach_core::policy::DensePolicy::from_json(&std::fs::read_to_string(&output).unwrap())
                .unwrap();
        assert_eq!(upgraded.input_names.len(), 64);
        assert_eq!(std::fs::read_to_string(&input).unwrap(), original);
        assert!(execute(args).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }
}
