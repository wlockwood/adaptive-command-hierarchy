//! Finite, source-only training and matched sandbox evaluation.

use ach_core::{opening_investment, platoon_policy::PolicyBehavior, policy::DensePolicy};
use ach_train::{
    opening_ppo::{OpeningPpoConfig, OpeningPpoState, ReferenceCache},
    quartermaster_sandbox::{DEFAULT_DECISION_SECONDS, SandboxOutcome, SandboxScenarios},
};
use minibar::learn::content_hash::sha256;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const HELP: &str = "ach-quartermaster-sandbox --out NEW_DIR [--fixtures DIR] [--seed N]
    [--updates N] [--batch N] [--holdout N] [--benchmark-pairs N] [--assembly-seconds N]
    [--decision-seconds N]

Defaults: examples/quartermaster-stress, seed 17, 160 updates, 32 pairs/update,
100 held-out pairs and 2000 benchmark pairs. Creates a fresh directory with
an OpeningHost actor, PPO checkpoint and report. Uses the one-second tabletop.
With --assembly-seconds, force becomes available after release and assembly.
With --decision-seconds, set the investment poll interval (default 5 seconds).
";

#[derive(Serialize)]
struct Metrics {
    episodes: u64,
    mean_score: f64,
    mean_usable_metal_seconds: f64,
    mean_usable_energy_seconds: f64,
    mean_combat_dps_seconds: f64,
    energy_stall_seconds: u64,
    requests: usize,
    on_time_deliveries: usize,
    actions: [u32; opening_investment::ACTION_COUNT],
}

impl Metrics {
    fn from_outcomes(outcomes: &[SandboxOutcome]) -> Self {
        let total = outcomes.len() as f64;
        let mean =
            |field: fn(&SandboxOutcome) -> f64| outcomes.iter().map(field).sum::<f64>() / total;
        Self {
            episodes: outcomes.len() as u64,
            mean_score: mean(|row| row.score),
            mean_usable_metal_seconds: mean(|row| row.temporal.metal_usable_time),
            mean_usable_energy_seconds: mean(|row| row.temporal.energy_usable_time),
            mean_combat_dps_seconds: mean(|row| row.temporal.combat_dps_seconds),
            energy_stall_seconds: outcomes.iter().map(|row| row.energy_stall_seconds).sum(),
            requests: outcomes.iter().map(|row| row.requests).sum(),
            on_time_deliveries: outcomes.iter().map(|row| row.deliveries).sum(),
            actions: std::array::from_fn(|i| outcomes.iter().map(|row| row.actions[i]).sum()),
        }
    }
}

#[derive(Serialize)]
struct PairResult {
    fixture: String,
    index: u64,
    candidate: SandboxOutcome,
    teacher: SandboxOutcome,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("ach-quartermaster-sandbox: {error}");
        std::process::exit(1);
    }
}

fn take_number(
    flags: &mut BTreeMap<String, String>,
    flag: &str,
    default: u64,
    limit: u64,
) -> Result<u64, String> {
    let Some(value) = flags.remove(flag) else {
        return Ok(default);
    };
    value
        .parse()
        .ok()
        .filter(|value| (1..=limit).contains(value))
        .ok_or_else(|| format!("{flag} needs an integer in 1..={limit}"))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|error| format!("write {}: {error}", path.display()))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        print!("{HELP}");
        return Ok(());
    }
    let mut flags = BTreeMap::new();
    let chunks = args.chunks_exact(2);
    if !chunks.remainder().is_empty() {
        return Err("flags require values; see --help".into());
    }
    for chunk in chunks {
        if flags.insert(chunk[0].clone(), chunk[1].clone()).is_some() {
            return Err(format!("duplicate flag {}", chunk[0]));
        }
    }
    let output = PathBuf::from(flags.remove("--out").ok_or("--out NEW_DIR is required")?);
    let fixtures = PathBuf::from(
        flags
            .remove("--fixtures")
            .unwrap_or_else(|| "examples/quartermaster-stress".into()),
    );
    let seed = take_number(&mut flags, "--seed", 17, u64::MAX)?;
    let updates = take_number(&mut flags, "--updates", 160, 512)?;
    let batch = take_number(&mut flags, "--batch", 32, 64)?;
    let holdout = take_number(&mut flags, "--holdout", 100, 1000)?;
    let benchmark_pairs = take_number(&mut flags, "--benchmark-pairs", 2000, 25_000)?;
    let assembly_seconds = take_number(&mut flags, "--assembly-seconds", 0, 120)?;
    let decision_seconds = take_number(
        &mut flags,
        "--decision-seconds",
        DEFAULT_DECISION_SECONDS,
        30,
    )?;
    if let Some(flag) = flags.keys().next() {
        return Err(format!("unknown flag {flag}"));
    }
    let mut scenarios =
        SandboxScenarios::load(&fixtures)?.with_decision_seconds(decision_seconds)?;
    if assembly_seconds > 0 {
        scenarios = scenarios.with_assembly_seconds(assembly_seconds)?;
    }
    let initial = opening_investment::identity_model_with_margin(0.7).map_err(|e| e.to_string())?;
    let critic = DensePolicy::zeroed(
        opening_investment::INVESTMENT_SCHEMA,
        initial.input_names.clone(),
        vec!["value".into()],
        0,
    )
    .map_err(|e| e.to_string())?;
    let mut config = OpeningPpoConfig::new(scenarios.reward_contract());
    config.actor_learning_rate = 0.004;
    config.critic_learning_rate = 0.006;
    config.epochs = 2;
    config.minibatch_size = 128;
    config.max_episodes_per_update = batch as usize;
    let mut state = OpeningPpoState::new(
        config.clone(),
        initial.clone(),
        critic,
        updates * batch,
        seed,
    )?;
    fs::create_dir(&output)
        .map_err(|error| format!("create fresh {}: {error}", output.display()))?;

    let benchmark_seed = seed ^ 0xF14A_448B_D6DF_68AC;
    let started = Instant::now();
    for index in 0..benchmark_pairs {
        let case = scenarios.sample(index, benchmark_seed)?;
        std::hint::black_box(case.episode(state.actor(), PolicyBehavior::Sampled, 0)?);
        std::hint::black_box(case.reference()?);
    }
    let benchmark_seconds = started.elapsed().as_secs_f64();
    let started = Instant::now();
    let mut history = Vec::with_capacity(updates as usize);
    for update in 0..updates {
        state.budget_mut().reserve(batch)?;
        let mut episodes = Vec::with_capacity(batch as usize);
        let mut references = ReferenceCache::default();
        for index in update * batch..(update + 1) * batch {
            let case = scenarios.sample(index, seed)?;
            let (episode, _) =
                case.episode(state.actor(), PolicyBehavior::Sampled, state.updates())?;
            references.insert(case.reference()?.0)?;
            episodes.push(episode);
        }
        history.push(state.update(&episodes, &references)?);
    }
    let train_seconds = started.elapsed().as_secs_f64();

    let holdout_seed = seed ^ 0x2755_F241_98C7_D99B;
    let mut pairs = Vec::with_capacity(holdout as usize);
    for index in 0..holdout {
        let case = scenarios.sample(index, holdout_seed)?;
        let (_, candidate) =
            case.episode(state.actor(), PolicyBehavior::Greedy, state.updates())?;
        let (_, teacher) = case.reference()?;
        pairs.push(PairResult {
            fixture: case.fixture_id().into(),
            index,
            candidate,
            teacher,
        });
    }
    let candidate = Metrics::from_outcomes(
        &pairs
            .iter()
            .map(|pair| pair.candidate.clone())
            .collect::<Vec<_>>(),
    );
    let teacher = Metrics::from_outcomes(
        &pairs
            .iter()
            .map(|pair| pair.teacher.clone())
            .collect::<Vec<_>>(),
    );
    let wins = pairs
        .iter()
        .filter(|row| row.candidate.score > row.teacher.score + 1e-9)
        .count();
    let losses = pairs
        .iter()
        .filter(|row| row.candidate.score < row.teacher.score - 1e-9)
        .count();

    let actor = state.actor().to_json().map_err(|e| e.to_string())?;
    let checkpoint = state.to_json()?;
    let report = json!({
        "schema": "ach-quartermaster-sandbox-report-v1",
        "scope": "sandbox",
        "native_calls": 0,
        "reward_contract": scenarios.reward_contract(),
        "assembly_seconds": assembly_seconds,
        "decision_seconds": decision_seconds,
        "build_identity": {
            "algorithm": "fnv1a64-path-and-content-v1",
            "ach": env!("ACH_BUILD_ACH_FINGERPRINT"),
            "minibar": env!("ACH_BUILD_MINIBAR_FINGERPRINT"),
        },
        "fixture_manifest_sha256": scenarios.manifest_sha256(),
        "armada_catalog_sha256": scenarios.catalog_sha256(),
        "actor_sha256": sha256(actor.as_bytes()),
        "initial_actor_sha256": sha256(initial.to_json().map_err(|e| e.to_string())?.as_bytes()),
        "checkpoint_sha256": sha256(checkpoint.as_bytes()),
        "ppo": config,
        "training": {
            "seed": seed, "updates": updates, "batch": batch,
            "actor_episodes": state.budget().completed(),
            "teacher_references": state.budget().completed(),
            "seconds": train_seconds,
            "validated_pairs_per_second_including_updates": (updates * batch) as f64 / train_seconds,
            "history": history,
        },
        "benchmark": {
            "seed": benchmark_seed, "pairs": benchmark_pairs, "seconds": benchmark_seconds,
            "pairs_per_second": benchmark_pairs as f64 / benchmark_seconds,
            "episodes_per_second": (benchmark_pairs * 2) as f64 / benchmark_seconds,
            "threads": 1,
        },
        "holdout": {
            "seed": holdout_seed, "candidate": candidate, "teacher": teacher,
            "wins": wins, "losses": losses, "ties": pairs.len() - wins - losses, "pairs": pairs,
        }
    });
    write_new(&output.join("actor.json"), actor.as_bytes())?;
    write_new(&output.join("checkpoint.json"), checkpoint.as_bytes())?;
    write_new(
        &output.join("report.json"),
        &serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
    )?;
    println!(
        "{} pairs in {:.3}s ({:.1} pairs/s, {:.1} episodes/s); held-out mean {:.4} vs {:.4} teacher",
        benchmark_pairs,
        benchmark_seconds,
        benchmark_pairs as f64 / benchmark_seconds,
        (benchmark_pairs * 2) as f64 / benchmark_seconds,
        candidate.mean_score,
        teacher.mean_score,
    );
    Ok(())
}
