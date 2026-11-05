//! Read-only opening evidence validation; emits JSON to stdout, never runs a simulator.
use ach_train::opening_evidence::*;
use std::{collections::BTreeMap, fs};

const HELP: &str = "ach-opening-evidence: read-only validation, no simulator or training
convert --binding FILE --reward FILE --result FILE --manifest FILE --actor FILE --catalog FILE
reward-id --reward FILE

Convert emits ValidatedOpeningEvidence JSON to stdout. Binding contains separately
registered SHA256 receipts and source identities; hashes alone do not authenticate
who produced the files. Reward-id prints the canonical full reward contract identity.
Only Teacher conversions emit a scripted reference; sampled output is never its own
baseline. Exact finite horizon and recorded work-in-progress policy are required.
";
fn main() {
    if let Err(e) = run() {
        eprintln!("ach-opening-evidence: {e}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return Ok(());
    }
    let command = args.first().ok_or("use --help")?;
    if command != "convert" && command != "reward-id" {
        return Err("unknown command; use --help".into());
    }
    let mut flags = BTreeMap::new();
    for pair in args[1..].chunks(2) {
        if pair.len() != 2
            || !pair[0].starts_with("--")
            || flags.insert(pair[0].clone(), pair[1].clone()).is_some()
        {
            return Err("expected unique --flag FILE pairs".into());
        }
    }
    let mut read = |key: &str| -> Result<Vec<u8>, String> {
        let name = flags.remove(key).ok_or_else(|| format!("missing {key}"))?;
        fs::read(&name).map_err(|e| format!("{name}: {e}"))
    };
    let reward: OpeningRewardContract =
        serde_json::from_slice(&read("--reward")?).map_err(|e| e.to_string())?;
    if command == "reward-id" {
        if !flags.is_empty() {
            return Err("unknown flags".into());
        }
        println!("{}", reward.identity()?);
        return Ok(());
    }
    let binding: OpeningEvidenceBinding =
        serde_json::from_slice(&read("--binding")?).map_err(|e| e.to_string())?;
    let result = read("--result")?;
    let manifest = read("--manifest")?;
    let actor = read("--actor")?;
    let catalog = read("--catalog")?;
    if !flags.is_empty() {
        return Err("unknown flags".into());
    }
    let checked = convert_opening_evidence(
        OpeningEvidenceFiles {
            result_json: &result,
            manifest_json: &manifest,
            actor_json: &actor,
            catalog_json: &catalog,
        },
        &binding,
        &reward,
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&checked).map_err(|e| e.to_string())?
    );
    Ok(())
}
