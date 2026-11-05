//! Completed-defense experiments, isolated from ACH's in-game policies.
#[path = "defense_template/attacker.rs"]
mod attacker;
#[path = "defense_template/config.rs"]
mod config;
#[path = "defense_template/evaluate.rs"]
mod evaluate;
#[path = "defense_template/itinerary.rs"]
mod itinerary;
#[path = "defense_template/navigation.rs"]
mod navigation;
#[path = "defense_template/stream.rs"]
mod stream;
use std::io::Write;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--help"] {
        println!(
            "ach-defense-template --input REQUEST.json --out RESULT.json --ledger LEDGER.jsonl\nach-defense-template --stream --ledger LEDGER.jsonl\nStream accepts one absolute-path Config per LF-terminated JSON line; input hashes include LF. Start worker before appending live registrations. Existing registrations are spent on resume.\nRequires a matching preregistration and ledger.contract.json before native execution. Use tools/train-defense-templates.py for bounded search."
        );
        return Ok(());
    }
    if args.len() == 3 && args[0] == "--stream" && args[1] == "--ledger" {
        return stream::run(Path::new(&args[2]));
    }
    let mut paths = std::collections::BTreeMap::new();
    if args.len() != 6 {
        return Err("expected --input FILE --out FILE --ledger FILE; see --help".into());
    }
    for pair in args.chunks_exact(2) {
        if !["--input", "--out", "--ledger"].contains(&pair[0].as_str())
            || paths
                .insert(pair[0].as_str(), PathBuf::from(&pair[1]))
                .is_some()
        {
            return Err("unknown or duplicate option".into());
        }
    }
    let input = &paths["--input"];
    let output = &paths["--out"];
    let ledger = &paths["--ledger"];
    if output.exists() {
        return Err("result already exists; use a fresh output".into());
    }
    let bytes = std::fs::read(input).map_err(|e| e.to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("request exceeds 32 MiB".into());
    }
    let mut c: config::Config = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    c.validate()?;
    consume_registration(ledger, &bytes, &c)?;
    let parent = input.parent().unwrap_or(Path::new("."));
    for path in [&mut c.map_path, &mut c.catalog_path] {
        if path.is_relative() {
            *path = parent.join(&*path);
        }
    }
    let result = evaluate::evaluate(&c)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut file, &result).map_err(|e| e.to_string())?;
    writeln!(file).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(())
}

fn fnv(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{hash:016x}")
}

/// Atomic single-use claim means rerunning the binary cannot reuse a call slot.
fn consume_registration(ledger: &Path, bytes: &[u8], c: &config::Config) -> Result<(), String> {
    let contract: serde_json::Value = serde_json::from_slice(
        &std::fs::read(ledger.with_extension("contract.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let max = contract["max_calls"]
        .as_u64()
        .filter(|n| (1..=100_000).contains(n))
        .ok_or("finite max_calls required")?;
    if contract["schema_version"] != 1 {
        return Err("unknown run contract schema".into());
    }
    let text = std::fs::read_to_string(ledger).map_err(|e| e.to_string())?;
    let calls: Vec<serde_json::Value> = text
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    if calls.is_empty() || calls.len() as u64 > max {
        return Err("missing or exhausted native registration".into());
    }
    for (i, call) in calls.iter().enumerate() {
        if call["call"].as_u64() != Some(i as u64 + 1) || call["recorded_before_execution"] != true
        {
            return Err("invalid native ledger sequence".into());
        }
    }
    let last = calls.last().unwrap();
    if last["input_fnv1a64"].as_str() != Some(fnv(bytes).as_str())
        || last["case_id"] != c.case_id
        || last["max_ticks"].as_u64() != Some(c.max_ticks)
    {
        return Err("request differs from preregistered input".into());
    }
    let claim = ledger.with_extension(format!("execution-{}.json", calls.len()));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(claim)
        .map_err(|e| format!("native call already consumed or claim unavailable: {e}"))?;
    file.write_all(serde_json::to_string(last).unwrap().as_bytes())
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registered_native_slots_are_bound_to_bytes_and_single_use() {
        let path = std::env::temp_dir().join(format!(
            "ach-template-ledger-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&path).unwrap();
        let ledger = path.join("ledger.jsonl");
        let request = serde_json::json!({"schema_version":1,"case_id":"ledger-test","map_path":"missing-map","catalog_path":"missing-catalog","max_ticks":30,"seed":1,"movement_class":"bot2","energy_income":0,"extractor_definition":"armmex","protected_nodes":[],"defenders":[],"attackers":[{"definition":"armpw","position":[0,0]}],"attack_goal":[32,32],"mission":{"kind":"deny_region","min":[16,16],"max":[64,64]}});
        let bytes = serde_json::to_vec(&request).unwrap();
        let config: config::Config = serde_json::from_slice(&bytes).unwrap();
        std::fs::write(
            ledger.with_extension("contract.json"),
            r#"{"schema_version":1,"max_calls":1}"#,
        )
        .unwrap();
        std::fs::write(&ledger,serde_json::to_vec(&serde_json::json!({"call":1,"case_id":"ledger-test","max_ticks":30,"input_fnv1a64":fnv(&bytes),"recorded_before_execution":true})).unwrap()).unwrap();
        assert!(consume_registration(&ledger, b"changed", &config).is_err());
        assert!(consume_registration(&ledger, &bytes, &config).is_ok());
        assert!(consume_registration(&ledger, &bytes, &config).is_err());
        assert_eq!(fnv(b"hello"), "fnv1a64:a430d84680aabd0b");
        // Remove only the files created by this pure test.
        for file in std::fs::read_dir(&path).unwrap() {
            std::fs::remove_file(file.unwrap().path()).unwrap();
        }
        std::fs::remove_dir(path).unwrap();
    }
}
