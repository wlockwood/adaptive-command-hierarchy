//! Offline opening optimizer: never launches simulation or native rollouts.
use ach_core::{opening_investment, policy::DensePolicy};
use ach_train::opening_ppo::{
    OpeningEpisode, OpeningPpoConfig, OpeningPpoState, PairedReference, ReferenceCache,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const HELP: &str = "ach-opening-learn: pure offline opening PPO optimizer
init --config FILE --actor identity|FILE --max-episodes N --seed N --out NEWDIR
reserve --checkpoint FILE --count N --out NEWDIR
update --checkpoint FILE --episodes FILE --references FILE --out NEWDIR
fail --checkpoint FILE --count N --out NEWDIR

Config is an explicit OpeningPpoConfig JSON object. Episodes and references are
JSON arrays of OpeningEpisode and PairedReference. Checkpoint means checkpoint.json,
not its directory. Every output is a NEW directory containing checkpoint.json,
actor.json and receipt.json; existing paths are refused. Input files are unchanged.
Reserve learning episode slots BEFORE externally metered rollouts. Update requires
already reserved slots and never resets or extends the budget. Fail consumes failed
reservations. The learning budget excludes reference/evaluation calls: an external
global native-call budget must meter those too. No simulator or rollout is launched.
Receipts distinguish critic-only evidence from sampled actor optimization; neither
is an end-to-end learner, native qualification, or promotion claim. File identities
are FNV-1a-64 byte fingerprints (non-cryptographic), not SHA hashes.
";

fn main() {
    if let Err(error) = run() {
        eprintln!("ach-opening-learn: {error}");
        std::process::exit(1);
    }
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("invalid JSON: {e}"))
}

fn fingerprint(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv1a64:{hash:016x}")
}

fn source(path: &Path, bytes: &[u8]) -> Value {
    json!({"path": path, "bytes": bytes.len(), "identity": fingerprint(bytes)})
}

fn take(flags: &mut BTreeMap<String, String>, name: &str) -> Result<String, String> {
    flags.remove(name).ok_or_else(|| format!("missing {name}"))
}

fn number(flags: &mut BTreeMap<String, String>, name: &str) -> Result<u64, String> {
    take(flags, name)?
        .parse()
        .map_err(|_| format!("{name} requires an unsigned integer"))
}

fn input<T: DeserializeOwned>(
    flags: &mut BTreeMap<String, String>,
    name: &str,
    sources: &mut BTreeMap<String, Value>,
) -> Result<T, String> {
    let path = PathBuf::from(take(flags, name)?);
    let bytes = read_bytes(&path)?;
    let value = decode(&bytes)?;
    sources.insert(name.trim_start_matches('-').into(), source(&path, &bytes));
    Ok(value)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        print!("{HELP}");
        return Ok(());
    }
    let command = args[0].as_str();
    if !["init", "reserve", "update", "fail"].contains(&command) {
        return Err(format!("unknown command {command}; use --help"));
    }
    let mut flags = BTreeMap::new();
    for pair in args[1..].chunks(2) {
        if pair.len() != 2 || !pair[0].starts_with("--") {
            return Err("arguments must be --flag VALUE pairs; use --help".into());
        }
        if flags.insert(pair[0].clone(), pair[1].clone()).is_some() {
            return Err(format!("duplicate flag {}", pair[0]));
        }
    }
    let out = PathBuf::from(take(&mut flags, "--out")?);
    if out.symlink_metadata().is_ok() {
        return Err(format!("output already exists: {}", out.display()));
    }
    let mut sources = BTreeMap::new();
    let mut report = Value::Null;
    let mut learning = "no_update";
    let state = if command == "init" {
        let config: OpeningPpoConfig = input(&mut flags, "--config", &mut sources)?;
        let actor_arg = take(&mut flags, "--actor")?;
        let actor = if actor_arg == "identity" {
            sources.insert(
                "actor".into(),
                json!({"generator": "ach_core::opening_investment::identity_model"}),
            );
            opening_investment::identity_model().map_err(|e| e.to_string())?
        } else {
            let path = PathBuf::from(actor_arg);
            let bytes = read_bytes(&path)?;
            sources.insert("actor".into(), source(&path, &bytes));
            decode::<DensePolicy>(&bytes)?
        };
        opening_investment::validate_model(&actor).map_err(|e| format!("opening actor: {e}"))?;
        let critic = DensePolicy::zeroed(
            &actor.feature_schema,
            actor.input_names.clone(),
            vec!["value".into()],
            0,
        )
        .map_err(|e| e.to_string())?;
        let max_episodes = number(&mut flags, "--max-episodes")?;
        if max_episodes == 0 {
            return Err("--max-episodes must be positive".into());
        }
        let seed = number(&mut flags, "--seed")?;
        sources.insert("initialization".into(), json!({"max_learning_episodes": max_episodes, "shuffle_seed": seed, "critic_hidden": 0}));
        OpeningPpoState::new(config, actor, critic, max_episodes, seed)?
    } else {
        let path = PathBuf::from(take(&mut flags, "--checkpoint")?);
        let bytes = read_bytes(&path)?;
        sources.insert("checkpoint".into(), source(&path, &bytes));
        let mut state =
            OpeningPpoState::from_json(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
        match command {
            "reserve" | "fail" => {
                let count = number(&mut flags, "--count")?;
                if count == 0 {
                    return Err("--count must be positive".into());
                }
                if command == "reserve" {
                    state.budget_mut().reserve(count)?;
                } else {
                    state.budget_mut().record_failed(count)?;
                }
                report = json!({"count": count});
            }
            "update" => {
                let episodes: Vec<OpeningEpisode> = input(&mut flags, "--episodes", &mut sources)?;
                let references: Vec<PairedReference> =
                    input(&mut flags, "--references", &mut sources)?;
                let mut cache = ReferenceCache::default();
                for reference in references {
                    cache.insert(reference)?;
                }
                let update = state.update(&episodes, &cache)?;
                learning = if update.actor_optimizer_steps > 0 {
                    "sampled_actor_optimization"
                } else {
                    "critic_only_no_actor_learning"
                };
                report = serde_json::to_value(update).map_err(|e| e.to_string())?;
            }
            _ => unreachable!(),
        }
        state
    };
    if !flags.is_empty() {
        return Err(format!(
            "unknown flags: {:?}",
            flags.keys().collect::<Vec<_>>()
        ));
    }
    state.validate()?;
    opening_investment::validate_model(state.actor()).map_err(|e| format!("opening actor: {e}"))?;
    let checkpoint = state.to_json()?.into_bytes();
    let actor = serde_json::to_vec_pretty(state.actor()).map_err(|e| e.to_string())?;
    let receipt = json!({
        "schema": "ach-opening-learn-receipt-v1", "command": command,
        "scope": "offline_optimizer_only", "learning": learning,
        "fingerprint_algorithm": "FNV-1a-64 (non-cryptographic, exact file bytes)",
        "sources": sources, "checkpoint_identity": fingerprint(&checkpoint),
        "actor_identity": fingerprint(&actor), "update_index": state.updates(),
        "budget": {"max_learning_episodes": state.budget().max_episodes(), "reserved": state.budget().reserved(), "completed": state.budget().completed(), "failed": state.budget().failed(), "outstanding": state.budget().outstanding()},
        "external_budget_requirement": "Global native-call metering must include learning, reference and evaluation rollouts.",
        "report": report
    });
    publish(
        &out,
        &checkpoint,
        &actor,
        &serde_json::to_vec_pretty(&receipt).map_err(|e| e.to_string())?,
    )?;
    println!("{}", out.display());
    Ok(())
}

fn publish(out: &Path, checkpoint: &[u8], actor: &[u8], receipt: &[u8]) -> Result<(), String> {
    let parent = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = out
        .file_name()
        .ok_or("output must name a new directory")?
        .to_string_lossy();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let stage = parent.join(format!(".{name}.stage-{}-{nonce}", std::process::id()));
    fs::create_dir(&stage).map_err(|e| format!("create staging directory: {e}"))?;
    let result = (|| {
        for (name, bytes) in [
            ("checkpoint.json", checkpoint),
            ("actor.json", actor),
            ("receipt.json", receipt),
        ] {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(stage.join(name))
                .map_err(|e| e.to_string())?;
            file.write_all(bytes).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
        }
        if out.symlink_metadata().is_ok() {
            return Err("output already exists".into());
        }
        fs::rename(&stage, out).map_err(|e| format!("publish new output directory: {e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}
