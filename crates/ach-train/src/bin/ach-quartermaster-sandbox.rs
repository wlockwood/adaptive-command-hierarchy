//! Finite, source-only training and matched sandbox evaluation.

use ach_core::{opening_investment, platoon_policy::PolicyBehavior, policy::DensePolicy};
use ach_train::{
    native_retention::NativeRetention,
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
    [--decision-seconds N] [--native-retention FILE] [--initial-actor FILE]
    [--offer-calibration native-llt|native-economy] [--power-buffer-seconds N]
    [--constructor-start-seconds N] [--pressure-onsets FILE]

ach-quartermaster-sandbox --out NEW_TRACE.json --trace-observations ACTOR.json
    [--fixtures DIR] [--seed ORIGINAL_TRAINING_SEED] [--holdout N] [--assembly-seconds N]
    [--decision-seconds N] [--offer-calibration native-llt|native-economy]
    [--power-buffer-seconds N] [--constructor-start-seconds N] [--pressure-onsets FILE]

Defaults: examples/quartermaster-stress, seed 17, 160 updates, 32 pairs/update,
100 held-out pairs and 2000 benchmark pairs. Creates a fresh directory with
an OpeningHost actor, PPO checkpoint and report. Uses the one-second tabletop.
With --assembly-seconds, force becomes available after release and assembly.
With --decision-seconds, set the investment poll interval (default 5 seconds).
With --native-retention, select a sandbox checkpoint that retains the historical choices in FILE.
With --initial-actor, start from a frozen actor that matches every required native-retention witness.
With --offer-calibration native-llt, model turret offers under observed asset pressure and the
remaining work horizon. Use native-economy to also price extractor and power offers over that horizon.
Omit the option to reproduce historical tabletop observations.
With --power-buffer-seconds, offer power when current commitments would drain storage within N seconds.
With --constructor-start-seconds, reserve a scripted factory order when it can be afforded.
The completed ARM constructor supplies a second builder on release.
With --pressure-onsets, draw ordinary pressure onset from a pinned archive without retiming stress incidents.
The trace mode runs the fixed actor on the greedy holdout and exports decision evidence without fitting.
";

const HOLDOUT_SEED_XOR: u64 = 0x2755_F241_98C7_D99B;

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

#[derive(Serialize)]
struct Observation {
    fixture: String,
    index: u64,
    #[serde(flatten)]
    decision: opening_investment::InvestmentDecision,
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

const SELECTION_PAIRS: u64 = 24;

fn selection_score(
    scenarios: &SandboxScenarios,
    actor: &DensePolicy,
    seed: u64,
) -> Result<f64, String> {
    let mut score = 0.0;
    for index in 0..SELECTION_PAIRS {
        let case = scenarios.sample(index, seed)?;
        let (_, outcome) = case.episode(actor, PolicyBehavior::Greedy, 0)?;
        score += outcome.score;
    }
    Ok(score / SELECTION_PAIRS as f64)
}

fn trace_observations(
    scenarios: &SandboxScenarios,
    output: &Path,
    actor_path: &Path,
    training_seed: u64,
    holdout: u64,
) -> Result<(), String> {
    let source = fs::read_to_string(actor_path)
        .map_err(|error| format!("read {}: {error}", actor_path.display()))?;
    let actor = DensePolicy::from_json(&source).map_err(|error| error.to_string())?;
    opening_investment::validate_model(&actor).map_err(|error| error.to_string())?;
    let holdout_seed = training_seed ^ HOLDOUT_SEED_XOR;
    let mut observations = Vec::new();
    let mut outcomes = Vec::with_capacity(holdout as usize);
    for index in 0..holdout {
        let case = scenarios.sample(index, holdout_seed)?;
        let (trace, outcome) = case.trace_observations(&actor)?;
        observations.extend(trace.into_iter().map(|decision| Observation {
            fixture: case.fixture_id().into(),
            index,
            decision,
        }));
        outcomes.push(outcome);
    }
    let report = json!({
        "schema": "ach-quartermaster-sandbox-observations-v1",
        "scope": "greedy_sandbox_holdout",
        "native_calls": 0,
        "actor_sha256": sha256(source.as_bytes()),
        "feature_schema": opening_investment::INVESTMENT_SCHEMA,
        "input_names": &opening_investment::INPUT_NAMES[..],
        "action_names": opening_investment::ACTION_NAMES,
        "reward_contract": scenarios.reward_contract(),
        "power_buffer_seconds": scenarios.power_buffer_seconds(),
        "constructor_start_seconds": scenarios.constructor_start_seconds(),
        "pressure_onsets_sha256": scenarios.pressure_onsets_sha256(),
        "pressure_onsets_source_sha256": scenarios.pressure_onsets_source_sha256(),
        "fixture_manifest_sha256": scenarios.manifest_sha256(),
        "armada_catalog_sha256": scenarios.catalog_sha256(),
        "training_seed": training_seed,
        "holdout_seed": holdout_seed,
        "cases": holdout,
        "candidate": Metrics::from_outcomes(&outcomes),
        "observations": observations,
    });
    write_new(
        output,
        &serde_json::to_vec(&report).map_err(|error| error.to_string())?,
    )
}

fn starting_actor(
    warm_start: Option<&[u8]>,
    retention: Option<&NativeRetention>,
) -> Result<DensePolicy, String> {
    let actor = if let Some(bytes) = warm_start {
        if retention.is_none() {
            return Err("--initial-actor requires --native-retention".into());
        }
        let actor = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        opening_investment::validate_model(&actor).map_err(|error| error.to_string())?;
        actor
    } else {
        opening_investment::identity_model_with_margin(0.7).map_err(|error| error.to_string())?
    };
    if let Some(retention) = retention
        && !retention.accepts(&actor, opening_investment::model_logits_f64)?
    {
        return Err(
            "Quartermaster initial actor does not reproduce the native retention observations"
                .into(),
        );
    }
    Ok(actor)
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
    let trace_actor = flags.remove("--trace-observations").map(PathBuf::from);
    let offer_calibration = flags.remove("--offer-calibration");
    let power_buffer_seconds = flags
        .remove("--power-buffer-seconds")
        .map(|value| value.parse::<f64>())
        .transpose()
        .map_err(|error| format!("invalid power buffer: {error}"))?;
    let constructor_start_seconds = flags
        .remove("--constructor-start-seconds")
        .map(|value| value.parse::<u64>())
        .transpose()
        .map_err(|error| format!("invalid constructor start: {error}"))?;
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
    let retention_bytes = flags
        .remove("--native-retention")
        .map(fs::read)
        .transpose()
        .map_err(|error| error.to_string())?;
    let warm_start_bytes = flags
        .remove("--initial-actor")
        .map(fs::read)
        .transpose()
        .map_err(|error| error.to_string())?;
    let pressure_onsets_bytes = flags
        .remove("--pressure-onsets")
        .map(fs::read)
        .transpose()
        .map_err(|error| error.to_string())?;
    if let Some(flag) = flags.keys().next() {
        return Err(format!("unknown flag {flag}"));
    }
    let mut scenarios =
        SandboxScenarios::load(&fixtures)?.with_decision_seconds(decision_seconds)?;
    if assembly_seconds > 0 {
        scenarios = scenarios.with_assembly_seconds(assembly_seconds)?;
    }
    scenarios = match offer_calibration.as_deref() {
        None => scenarios,
        Some("native-llt") => scenarios.with_native_llt_offers(),
        Some("native-economy") => scenarios.with_native_economy_offers(),
        Some(name) => return Err(format!("unknown offer calibration {name}")),
    };
    if let Some(seconds) = power_buffer_seconds {
        scenarios = scenarios.with_power_buffer_seconds(seconds)?;
    }
    if let Some(seconds) = constructor_start_seconds {
        scenarios = scenarios.with_constructor_start_seconds(seconds)?;
    }
    if let Some(bytes) = &pressure_onsets_bytes {
        scenarios = scenarios.with_pressure_onsets(bytes)?;
    }
    if let Some(actor) = trace_actor {
        if warm_start_bytes.is_some() {
            return Err("--initial-actor is a training option".into());
        }
        return trace_observations(&scenarios, &output, &actor, seed, holdout);
    }
    let retention = retention_bytes
        .as_deref()
        .map(|bytes| {
            NativeRetention::parse(
                bytes,
                opening_investment::INVESTMENT_SCHEMA,
                opening_investment::FEATURE_COUNT,
                opening_investment::ACTION_COUNT,
            )
        })
        .transpose()?;
    let initial = starting_actor(warm_start_bytes.as_deref(), retention.as_ref())?;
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
    if let Some(bytes) = &retention_bytes {
        write_new(&output.join("native-retention.json"), bytes)?;
    }
    if let Some(bytes) = &warm_start_bytes {
        write_new(&output.join("initial-actor.json"), bytes)?;
    }
    if let Some(bytes) = &pressure_onsets_bytes {
        write_new(&output.join("pressure-onsets.json"), bytes)?;
    }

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
    let selection_seed = seed ^ 0x4F6A_816D_70FE_44AC;
    let mut selected = if retention.is_some() {
        Some((
            state.clone(),
            selection_score(&scenarios, state.actor(), selection_seed)?,
        ))
    } else {
        None
    };
    let mut rejected_by_retention = 0;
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
        if let (Some(profile), Some((best, best_score))) = (&retention, &mut selected) {
            if profile.accepts(state.actor(), opening_investment::model_logits_f64)? {
                let score = selection_score(&scenarios, state.actor(), selection_seed)?;
                if score > *best_score {
                    *best = state.clone();
                    *best_score = score;
                }
            } else {
                rejected_by_retention += 1;
            }
        }
    }
    let train_seconds = started.elapsed().as_secs_f64();
    let trained_episodes = state.budget().completed();
    let selection_validation = selected.as_ref().map(|(_, score)| *score);
    let state = selected.map(|(candidate, _)| candidate).unwrap_or(state);

    let holdout_seed = seed ^ HOLDOUT_SEED_XOR;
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
        "power_buffer_seconds": scenarios.power_buffer_seconds(),
        "constructor_start_seconds": scenarios.constructor_start_seconds(),
        "pressure_onsets_sha256": scenarios.pressure_onsets_sha256(),
        "pressure_onsets_source_sha256": scenarios.pressure_onsets_source_sha256(),
        "assembly_seconds": assembly_seconds,
        "decision_seconds": decision_seconds,
        "native_retention": retention.as_ref().map(|profile| json!({
            "sha256": retention_bytes.as_deref().map(sha256),
            "witnesses": profile.count(), "rejected_updates": rejected_by_retention,
            "selected_matches_witnesses": true, "selected_update": state.updates(),
            "selection_seed": selection_seed, "selection_pairs": SELECTION_PAIRS,
            "selection_score": selection_validation,
        })),
        "build_identity": {
            "algorithm": "fnv1a64-path-and-content-v1",
            "ach": env!("ACH_BUILD_ACH_FINGERPRINT"),
            "minibar": env!("ACH_BUILD_MINIBAR_FINGERPRINT"),
        },
        "fixture_manifest_sha256": scenarios.manifest_sha256(),
        "armada_catalog_sha256": scenarios.catalog_sha256(),
        "actor_sha256": sha256(actor.as_bytes()),
        "initial_actor_sha256": sha256(initial.to_json().map_err(|e| e.to_string())?.as_bytes()),
        "warm_start_sha256": warm_start_bytes.as_deref().map(sha256),
        "selected_actor_changed": state.updates() > 0 && state.actor() != &initial,
        "checkpoint_sha256": sha256(checkpoint.as_bytes()),
        "ppo": config,
        "training": {
            "seed": seed, "updates": updates, "batch": batch,
            "actor_episodes": trained_episodes,
            "teacher_references": trained_episodes,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_start_must_match_every_frozen_retention_choice() {
        let ordinary = starting_actor(None, None).unwrap();
        assert_eq!(
            ordinary,
            opening_investment::identity_model_with_margin(0.7).unwrap()
        );
        let actor = opening_investment::zeroed_model(0).unwrap();
        let bytes = actor.to_json().unwrap();
        assert!(
            starting_actor(Some(bytes.as_bytes()), None)
                .unwrap_err()
                .contains("requires")
        );
        let mut inputs = vec![0.0; opening_investment::FEATURE_COUNT];
        inputs[26] = 1.0;
        let profile = |action| {
            NativeRetention::parse(
                &serde_json::to_vec(&json!({
                    "schema": "ach-native-policy-retention-v1",
                    "feature_schema": opening_investment::INVESTMENT_SCHEMA,
                    "witnesses": [{"inputs": inputs, "mask": [true, false, false, true], "teacher_action": action}],
                })).unwrap(),
                opening_investment::INVESTMENT_SCHEMA,
                opening_investment::FEATURE_COUNT,
                opening_investment::ACTION_COUNT,
            ).unwrap()
        };
        let retain_defer = profile(opening_investment::ACTION_DEFER);
        assert_eq!(
            starting_actor(Some(bytes.as_bytes()), Some(&retain_defer)).unwrap(),
            actor
        );
        assert!(
            starting_actor(None, Some(&retain_defer))
                .unwrap_err()
                .contains("does not reproduce")
        );
        let retain_llt = profile(opening_investment::ACTION_LLT);
        assert!(
            starting_actor(Some(bytes.as_bytes()), Some(&retain_llt))
                .unwrap_err()
                .contains("does not reproduce")
        );
        assert!(starting_actor(Some(b"{}"), Some(&retain_defer)).is_err());
    }
}
