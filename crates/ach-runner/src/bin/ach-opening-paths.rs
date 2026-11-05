//! Explicitly registered static native path diagnostic; no default queries.
use ach_minibar::opening::{
    OpeningConfig, prepare_opening, query_prepared_opening_paths, register_opening_path_call,
};
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
struct Args {
    scenario: PathBuf,
    qualification: PathBuf,
    output: PathBuf,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    if args.len() != 6 {
        return Err(
            "require exactly --scenario FILE --qualification NEW_CONTRACT --out NEW_DIR".into(),
        );
    }
    let mut values = std::collections::BTreeMap::new();
    for pair in args.chunks_exact(2) {
        if !["--scenario", "--qualification", "--out"].contains(&pair[0].as_str())
            || pair[1].trim().is_empty()
            || pair[1].starts_with("--")
            || values.insert(pair[0].as_str(), pair[1].as_str()).is_some()
        {
            return Err("unknown, duplicate or missing path argument".into());
        }
    }
    let required = |name| {
        values
            .get(name)
            .map(|value| PathBuf::from(*value))
            .ok_or_else(|| format!("missing {name}"))
    };
    Ok(Args {
        scenario: required("--scenario")?,
        qualification: required("--qualification")?,
        output: required("--out")?,
    })
}

fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let args = parse_args(args)?;
    let source = std::fs::read(&args.scenario)?;
    let mut config: OpeningConfig = serde_json::from_slice(&source)?;
    config.resolve_paths(
        args.scenario
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(std::path::Path::new(".")),
    );
    config.validate()?;
    let call = register_opening_path_call(
        &args.qualification,
        &args.scenario,
        &config,
        &std::env::current_exe()?,
        &args.output,
    )?;
    let ordinal = call.call_number();
    std::fs::create_dir(&args.output)?;
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let inputs = args.output.join("inputs");
        std::fs::create_dir(&inputs)?;
        std::fs::write(inputs.join("scenario.json"), source)?;
        std::fs::copy(&config.map_path, inputs.join("map.json"))?;
        std::fs::copy(&config.catalog_path, inputs.join("catalog.json"))?;
        std::fs::copy(&args.qualification, inputs.join("path-contract.json"))?;
        if let Some(energy) = &config.adaptive_energy {
            std::fs::copy(
                &energy.wind_contract_path,
                inputs.join("wind-contract.json"),
            )?;
        }
        call.verify_input_copies(&inputs)?;
        call.ensure_preparation_admission()?;
        let prepared = prepare_opening(&config)?;
        prepared.preview().inputs.verify_copies(&inputs)?;
        let report = query_prepared_opening_paths(&prepared, call)?;
        std::fs::write(
            args.output.join(".result.pending.json"),
            serde_json::to_vec_pretty(&report)?,
        )?;
        std::fs::rename(
            args.output.join(".result.pending.json"),
            args.output.join("result.json"),
        )?;
        println!(
            "{} raw node routes, {} explicit native router queries; no World or layout qualification",
            report.routes.len(),
            report.native_router_queries
        );
        Ok(())
    })();
    if let Err(error) = &result {
        let _ = std::fs::write(
            args.output.join("failure.json"),
            serde_json::to_vec_pretty(
                &serde_json::json!({"kind":"opening-layout-path-error","qualification_call":ordinal,"call_consumed":true,"error":error.to_string()}),
            )?,
        );
    }
    result
}
fn cli_entry(
    args: &[String],
    execute: impl FnOnce(&[String]) -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    if args.is_empty() || args == ["--help"] {
        println!(
            "ach-opening-paths --scenario FILE --qualification NEW_CONTRACT --out NEW_DIR\nRaw bounded static native routing evidence; does not create a World or qualify AR-05."
        );
        return Ok(());
    }
    execute(args)
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Err(error) = cli_entry(&args, run) {
        eprintln!("ach-opening-paths: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod pure_tests {
    use super::*;
    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| (*s).to_owned()).collect()
    }
    #[test]
    fn exact_explicit_contract_shape_is_accepted_without_query() {
        assert_eq!(
            parse_args(&args(&[
                "--scenario",
                "s.json",
                "--qualification",
                "q.json",
                "--out",
                "new"
            ]))
            .unwrap(),
            Args {
                scenario: "s.json".into(),
                qualification: "q.json".into(),
                output: "new".into(),
            }
        );
    }
    #[test]
    fn absent_or_ambiguous_contract_never_reaches_query() {
        for values in [
            vec![],
            vec!["--scenario", "s.json", "--out", "new"],
            vec![
                "--scenario",
                "a",
                "--scenario",
                "b",
                "--qualification",
                "q",
                "--out",
                "x",
            ],
            vec![
                "--scenario",
                "a",
                "--qualification",
                "q",
                "--out",
                "x",
                "--preview",
                "a",
            ],
        ] {
            assert!(parse_args(&args(&values)).is_err());
        }
    }
    #[test]
    fn help_and_no_arguments_never_dispatch_loading_preparation_or_query() {
        for values in [vec![], vec!["--help"]] {
            let dispatched = std::cell::Cell::new(false);
            cli_entry(&args(&values), |_| {
                dispatched.set(true);
                Ok(())
            })
            .unwrap();
            assert!(!dispatched.get());
        }
    }
}
