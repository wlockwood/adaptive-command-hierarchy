//! Experimental constraint-ranked native ES. Both configured partitions are
//! optimization/regression data here; neither is held-out validation.
use super::*;
use ach_core::{MissionKind, MissionStatus, policy::DensePolicy};
use std::io::Write;

const MODE: &str = "safe_tempo_v1";
const CHECKPOINT: &str = "safe-tempo-checkpoint.json";
const REFERENCE: &str = "safe-tempo-reference.json";
const SAFE_EVIDENCE: &str = "safe-tempo-safe-evidence.json";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct ConstraintKey {
    case_violations: u64,
    excess_loss_units: u64,
    casualty_violating_cases: u64,
    timing_ticks: u64,
}
impl ConstraintKey {
    fn feasible(&self) -> bool {
        self.case_violations == 0
            && self.excess_loss_units == 0
            && self.casualty_violating_cases == 0
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct CaseObservation {
    partition: String,
    source: PathBuf,
    seed: u64,
    side: usize,
    mission: MissionKind,
    losses: u64,
    violations: Vec<String>,
    first_success_tick: Option<u64>,
    timing_ticks: u64,
    episode_ticks: u64,
    raw_score: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Reference {
    schema_version: u32,
    mode: String,
    bundle_fingerprint: String,
    rows: Vec<CaseObservation>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct SafeEvidence {
    schema_version: u32,
    mode: String,
    reference_sha256: String,
    bundle_fingerprint: String,
    model_sha256: String,
    key: ConstraintKey,
    generation: u64,
    rows: Vec<CaseObservation>,
}
#[derive(Serialize, Deserialize)]
struct SafeCheckpoint {
    schema_version: u32,
    mode: String,
    data_usage: String,
    build_identity: serde_json::Value,
    config: TrainingConfig,
    bundle_fingerprint: String,
    bundle_inputs: Vec<BundleInput>,
    reference_sha256: String,
    reference_episodes: u64,
    base_tick_sum: u64,
    es: EsState,
    safe_model: DensePolicy,
    safe_rows: Vec<CaseObservation>,
    safe_evidence_sha256: String,
    safe_key: ConstraintKey,
    safe_generation: u64,
    raw_development_best_model: DensePolicy,
    raw_development_best_score: f64,
    raw_development_best_generation: u64,
    completed_episodes: u64,
    native_ticks: u64,
    candidate_evaluations: u64,
    center_evaluations: u64,
    last_population_keys: Vec<ConstraintKey>,
    last_center_key: ConstraintKey,
}
struct Evaluation {
    rows: Vec<CaseObservation>,
    key: ConstraintKey,
    development_score: f64,
    native_ticks: u64,
}

fn eligible(mission: MissionKind) -> bool {
    matches!(mission, MissionKind::Raid | MissionKind::Withdraw)
}

fn valid_eligible_clock(clock: SuccessClock) -> bool {
    let end = clock.deadline.min(clock.expires).min(clock.episode_ticks);
    end > clock.issue_tick
        && clock
            .success_tick
            .is_some_and(|tick| tick >= clock.issue_tick && tick <= end)
}
fn clock_timing(mission: MissionKind, clock: SuccessClock) -> u64 {
    if !eligible(mission) {
        0
    } else if valid_eligible_clock(clock) {
        clock.success_tick.unwrap_or(u64::MAX)
    } else {
        u64::MAX
    }
}
fn case_violations(
    outcome: Option<&SideOutcome>,
    requested: MissionKind,
    initial_combat: usize,
    clock: SuccessClock,
    rejected: usize,
    disagreements: usize,
) -> Vec<String> {
    let mut errors = Vec::new();
    if rejected != 0 {
        errors.push("rejected_actions".into());
    }
    if disagreements != 0 {
        errors.push("actor_referee_disagreements".into());
    }
    match outcome {
        None => errors.push("missing_outcome".into()),
        Some(outcome) => {
            if !reward::goal_qualified_for(
                RewardProfile::SuccessTimeV1,
                outcome,
                requested,
                initial_combat,
            ) {
                errors.push("requested_goal_failed".into());
            }
            if !outcome.actor_completed || outcome.actor_status != MissionStatus::Completed {
                errors.push("actor_not_completed".into());
            }
        }
    }
    if eligible(requested) {
        if !valid_eligible_clock(clock) {
            errors.push("missing_or_invalid_first_success_clock".into());
        }
    } else if clock.deadline <= clock.issue_tick
        || clock.expires < clock.deadline
        || clock.episode_ticks < clock.deadline
    {
        errors.push("duration_not_completed".into());
    }
    errors
}

fn constraint_key(
    rows: &[CaseObservation],
    reference: &[CaseObservation],
) -> Result<ConstraintKey, String> {
    if rows.len() != reference.len() {
        return Err("reference case count mismatch".into());
    }
    let mut key = ConstraintKey {
        case_violations: 0,
        excess_loss_units: 0,
        casualty_violating_cases: 0,
        timing_ticks: 0,
    };
    for (row, budget) in rows.iter().zip(reference) {
        if row.partition != budget.partition
            || row.source != budget.source
            || row.seed != budget.seed
            || row.side != budget.side
            || row.mission != budget.mission
        {
            return Err("reference case/seed/side/mission identity mismatch".into());
        }
        // One bad-case predicate counts once, regardless of how many gates fail.
        key.case_violations += u64::from(!row.violations.is_empty());
        let excess = row.losses.saturating_sub(budget.losses);
        key.excess_loss_units += excess;
        key.casualty_violating_cases += u64::from(excess > 0);
        key.timing_ticks = key.timing_ticks.saturating_add(row.timing_ticks);
    }
    Ok(key)
}
fn ordinal_fitness(keys: &[ConstraintKey]) -> Vec<f64> {
    // ES maximizes fitness: count strictly worse tuples, tying equal keys.
    keys.iter()
        .map(|key| keys.iter().filter(|other| *other > key).count() as f64)
        .collect()
}
fn improves_safe(candidate: &ConstraintKey, incumbent: &ConstraintKey) -> bool {
    candidate.feasible() && candidate.timing_ticks < incumbent.timing_ticks
}

fn prepare(config: &TrainingConfig) -> Result<(Vec<ScenarioCase>, Vec<ScenarioCase>), String> {
    let train = prepare_cases(&config.train, config.side)?;
    let development = prepare_cases(&config.development, config.side)?;
    validate_resolved_partitions(&train, &development)?;
    Ok((train, development))
}
fn evaluate(
    config: &TrainingConfig,
    model: &DensePolicy,
    train: &[ScenarioCase],
    development: &[ScenarioCase],
    reference: Option<&Reference>,
) -> Result<Evaluation, String> {
    let mut rows = Vec::new();
    let mut development_stats = EvaluationStats::default();
    let mut native_ticks = 0;
    for (partition, cases, seeds) in [
        ("train", train, &config.seeds),
        ("development", development, &config.development_seeds),
    ] {
        for case in cases {
            for &seed in seeds {
                let mut episode = case.config.clone();
                episode.seed = seed;
                episode.bots[config.side].platoon_policy = PlatoonPolicy::Learned;
                episode.bots[config.side].platoon_model = Some(model.clone());
                let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
                let bot = &episode.bots[config.side];
                let outcome = metrics
                    .summary
                    .outcomes
                    .iter()
                    .find(|outcome| outcome.side as usize == config.side);
                let clock = SuccessClock {
                    success_tick: metrics.objective_success_ticks[config.side],
                    issue_tick: reward::ISSUE_TICK,
                    deadline: bot.deadline.0,
                    expires: bot.expires.0,
                    episode_ticks: metrics.summary.ticks,
                };
                let violations = case_violations(
                    outcome,
                    bot.mission,
                    case.initial_combat,
                    clock,
                    metrics.summary.rejected,
                    metrics.summary.completion_disagreements,
                );
                let raw_score = outcome
                    .map(|outcome| {
                        case.reward(
                            config.reward_profile,
                            config.side,
                            outcome,
                            metrics.summary.issued_actions,
                            &metrics.objective_success_ticks,
                            metrics.summary.ticks,
                        )
                        .total
                    })
                    .unwrap_or(-1_000_000.0);
                if partition == "development" {
                    accumulate(
                        &mut development_stats,
                        &metrics,
                        config.side,
                        case,
                        config.reward_profile,
                    );
                }
                native_ticks += metrics.summary.ticks;
                rows.push(CaseObservation {
                    partition: partition.into(),
                    source: case.source.clone(),
                    seed,
                    side: config.side,
                    mission: bot.mission,
                    losses: outcome.map_or(0, |outcome| outcome.losses as u64),
                    violations,
                    first_success_tick: clock.success_tick,
                    timing_ticks: clock_timing(bot.mission, clock),
                    episode_ticks: metrics.summary.ticks,
                    raw_score,
                });
            }
        }
    }
    let key = constraint_key(&rows, reference.map_or(&rows, |reference| &reference.rows))?;
    finish_stats(&mut development_stats);
    Ok(Evaluation {
        rows,
        key,
        development_score: development_stats.score,
        native_ticks,
    })
}
fn fingerprint(config: &TrainingConfig) -> Result<String, String> {
    let mut bytes = Vec::new();
    push_blob(&mut bytes, MODE.as_bytes());
    push_blob(&mut bytes, bundle_fingerprint(config)?.as_bytes());
    Ok(sha256(&bytes))
}

/// Start a separate experiment. Both partitions participate in optimization.
pub fn run_new(
    config_path: &Path,
    output: &Path,
    generations_override: Option<usize>,
) -> Result<(), String> {
    if output.exists() {
        return Err(format!("refusing to overwrite {}", output.display()));
    }
    let mut config: TrainingConfig =
        serde_json::from_slice(&fs::read(config_path).map_err(display_err)?)
            .map_err(display_err)?;
    if let Some(generations) = generations_override {
        config.generations = generations;
    }
    config.validate_shape()?;
    if config.initial_policy.is_none() {
        return Err("safe tempo requires explicit initial_policy".into());
    }
    let canonical = config_path.canonicalize().map_err(display_err)?;
    resolve_config_paths(
        &mut config,
        canonical.parent().ok_or("config has no parent")?,
    );
    let model = initial_model(&config)?;
    let bundle_fingerprint = fingerprint(&config)?;
    let inputs = bundle_inputs(&config)?;
    let (train, development) = prepare(&config)?;
    let baseline = evaluate(&config, &model, &train, &development, None)?;
    if !baseline.key.feasible() {
        return Err(format!(
            "initial policy reference is infeasible: {:?}; violations: {:?}",
            baseline.key,
            baseline
                .rows
                .iter()
                .filter(|row| !row.violations.is_empty())
                .collect::<Vec<_>>()
        ));
    }
    let es = EvolutionStrategy::new(model.parameters.clone(), config.es_config())
        .map_err(display_err)?;
    let reference = Reference {
        schema_version: 1,
        mode: MODE.into(),
        bundle_fingerprint: bundle_fingerprint.clone(),
        rows: baseline.rows.clone(),
    };
    let reference_bytes = serde_json::to_vec_pretty(&reference).map_err(display_err)?;
    let mut checkpoint = SafeCheckpoint {
        schema_version: 1,
        mode: MODE.into(),
        data_usage:
            "train and development are optimization/regression data; no held-out validation".into(),
        build_identity: build_identity(),
        config,
        bundle_fingerprint,
        bundle_inputs: inputs,
        reference_sha256: sha256(&reference_bytes),
        reference_episodes: baseline.rows.len() as u64,
        base_tick_sum: baseline.key.timing_ticks,
        es: es.state(),
        safe_model: model.clone(),
        safe_rows: baseline.rows.clone(),
        safe_evidence_sha256: String::new(),
        safe_key: baseline.key.clone(),
        safe_generation: 0,
        raw_development_best_model: model,
        raw_development_best_score: baseline.development_score,
        raw_development_best_generation: 0,
        completed_episodes: baseline.rows.len() as u64,
        native_ticks: baseline.native_ticks,
        candidate_evaluations: 0,
        center_evaluations: 0,
        last_population_keys: Vec::new(),
        last_center_key: baseline.key,
    };
    bind_safe_evidence(&mut checkpoint)?;
    let pool = worker_pool(checkpoint.config.workers)?;
    fs::create_dir(output).map_err(display_err)?;
    atomic_write(&output.join(REFERENCE), &reference_bytes)?;
    persist(output, &checkpoint)?;
    let target = checkpoint.config.generations;
    train_loop(
        output,
        &mut checkpoint,
        &reference,
        &train,
        &development,
        &pool,
        target,
    )
}

/// Resume exact stored ES state after validating immutable experiment inputs.
pub fn resume_run(output: &Path, additional_generations: usize) -> Result<(), String> {
    if additional_generations == 0 || additional_generations > MAX_GENERATIONS {
        return Err("additional generations outside safety limit".into());
    }
    let mut checkpoint: SafeCheckpoint =
        serde_json::from_slice(&fs::read(output.join(CHECKPOINT)).map_err(display_err)?)
            .map_err(display_err)?;
    if checkpoint.schema_version != 1 || checkpoint.mode != MODE {
        return Err("safe tempo checkpoint mode/schema mismatch".into());
    }
    if checkpoint.build_identity != build_identity() {
        return Err("safe tempo runtime build identity changed".into());
    }
    checkpoint.config.validate_shape()?;
    if checkpoint.config.initial_policy.is_none() {
        return Err("safe tempo checkpoint lacks initial_policy".into());
    }
    if fingerprint(&checkpoint.config)? != checkpoint.bundle_fingerprint
        || bundle_inputs(&checkpoint.config)? != checkpoint.bundle_inputs
    {
        return Err("safe tempo experiment inputs changed".into());
    }
    let bytes = fs::read(output.join(REFERENCE)).map_err(display_err)?;
    if sha256(&bytes) != checkpoint.reference_sha256 {
        return Err("immutable safe tempo reference hash mismatch".into());
    }
    let reference: Reference = serde_json::from_slice(&bytes).map_err(display_err)?;
    if reference.schema_version != 1
        || reference.mode != MODE
        || reference.bundle_fingerprint != checkpoint.bundle_fingerprint
        || reference.rows.len() as u64 != checkpoint.reference_episodes
        || reference.rows.is_empty()
    {
        return Err("immutable reference identity mismatch".into());
    }
    let base = constraint_key(&reference.rows, &reference.rows)?;
    if !base.feasible()
        || base.timing_ticks != checkpoint.base_tick_sum
        || !checkpoint.safe_key.feasible()
    {
        return Err("invalid safe tempo reference/incumbent constraints".into());
    }
    let evidence_bytes = fs::read(output.join(SAFE_EVIDENCE)).map_err(display_err)?;
    if sha256(&evidence_bytes) != checkpoint.safe_evidence_sha256 {
        return Err("safe incumbent evidence hash mismatch".into());
    }
    let evidence: SafeEvidence = serde_json::from_slice(&evidence_bytes).map_err(display_err)?;
    if evidence != safe_evidence(&checkpoint)?
        || constraint_key(&evidence.rows, &reference.rows)? != checkpoint.safe_key
        || checkpoint.safe_generation > checkpoint.es.generation
    {
        return Err("safe incumbent model/key/evidence/reference mismatch".into());
    }
    if fs::read(output.join("safe-policy.json")).map_err(display_err)?
        != checkpoint
            .safe_model
            .to_json()
            .map_err(display_err)?
            .as_bytes()
    {
        return Err("safe incumbent policy artifact mismatch".into());
    }
    let es = EvolutionStrategy::from_state(checkpoint.es.clone()).map_err(display_err)?;
    if es.state().config != checkpoint.config.es_config() {
        return Err("safe tempo ES controls mismatch".into());
    }
    for model in [
        &checkpoint.safe_model,
        &checkpoint.raw_development_best_model,
    ] {
        platoon_policy::validate_model(model).map_err(display_err)?;
        if model.hidden != checkpoint.config.hidden {
            return Err("safe tempo checkpoint architecture mismatch".into());
        }
    }
    model_with_weights(checkpoint.config.hidden, &checkpoint.es.theta)?;
    let target = es
        .generation()
        .checked_add(additional_generations as u64)
        .ok_or("generation overflow")?;
    if target > MAX_GENERATIONS as u64 {
        return Err("total generations exceed safety limit".into());
    }
    let (train, development) = prepare(&checkpoint.config)?;
    let pool = worker_pool(checkpoint.config.workers)?;
    checkpoint.config.generations = target as usize;
    train_loop(
        output,
        &mut checkpoint,
        &reference,
        &train,
        &development,
        &pool,
        target as usize,
    )
}

fn consider(
    checkpoint: &mut SafeCheckpoint,
    model: &DensePolicy,
    evaluation: &Evaluation,
    generation: u64,
) -> Result<(), String> {
    checkpoint.completed_episodes += evaluation.rows.len() as u64;
    checkpoint.native_ticks += evaluation.native_ticks;
    if improves_safe(&evaluation.key, &checkpoint.safe_key) {
        checkpoint.safe_model = model.clone();
        checkpoint.safe_key = evaluation.key.clone();
        checkpoint.safe_generation = generation;
        checkpoint.safe_rows = evaluation.rows.clone();
        bind_safe_evidence(checkpoint)?;
    }
    if evaluation.development_score > checkpoint.raw_development_best_score {
        checkpoint.raw_development_best_model = model.clone();
        checkpoint.raw_development_best_score = evaluation.development_score;
        checkpoint.raw_development_best_generation = generation;
    }
    Ok(())
}
fn train_loop(
    output: &Path,
    checkpoint: &mut SafeCheckpoint,
    reference: &Reference,
    train: &[ScenarioCase],
    development: &[ScenarioCase],
    pool: &rayon::ThreadPool,
    target: usize,
) -> Result<(), String> {
    let mut es = EvolutionStrategy::from_state(checkpoint.es.clone()).map_err(display_err)?;
    while es.generation() < target as u64 {
        let candidates = es.ask();
        let evaluations: Vec<Result<Evaluation, String>> = pool.install(|| {
            candidates
                .par_iter()
                .map(|weights| {
                    evaluate(
                        &checkpoint.config,
                        &model_with_weights(checkpoint.config.hidden, weights)?,
                        train,
                        development,
                        Some(reference),
                    )
                })
                .collect()
        });
        let evaluations = evaluations.into_iter().collect::<Result<Vec<_>, _>>()?;
        let keys = evaluations
            .iter()
            .map(|evaluation| evaluation.key.clone())
            .collect::<Vec<_>>();
        es.tell(&ordinal_fitness(&keys)).map_err(display_err)?;
        for (weights, evaluation) in candidates.iter().zip(&evaluations) {
            let model = model_with_weights(checkpoint.config.hidden, weights)?;
            consider(checkpoint, &model, evaluation, es.generation())?;
            checkpoint.candidate_evaluations += 1;
        }
        let center = model_with_weights(checkpoint.config.hidden, es.theta())?;
        let evaluation = evaluate(
            &checkpoint.config,
            &center,
            train,
            development,
            Some(reference),
        )?;
        consider(checkpoint, &center, &evaluation, es.generation())?;
        checkpoint.center_evaluations += 1;
        checkpoint.last_center_key = evaluation.key;
        checkpoint.last_population_keys = keys;
        checkpoint.es = es.state();
        persist(output, checkpoint)?;
        let progress = progress(checkpoint)?;
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(output.join("safe-tempo-history.jsonl"))
            .map_err(display_err)?;
        serde_json::to_writer(&mut file, &progress).map_err(display_err)?;
        file.write_all(b"\n").map_err(display_err)?;
        println!(
            "safe tempo gen {}/{} safe {}/{} ticks; center {:?}; {} episodes, {} native ticks; safe generation {}; raw development best {:.6} (diagnostic only)",
            es.generation(),
            target,
            checkpoint.safe_key.timing_ticks,
            checkpoint.base_tick_sum,
            checkpoint.last_center_key,
            checkpoint.completed_episodes,
            checkpoint.native_ticks,
            checkpoint.safe_generation,
            checkpoint.raw_development_best_score
        );
    }
    Ok(())
}
fn progress(checkpoint: &SafeCheckpoint) -> Result<serde_json::Value, String> {
    let mut value = serde_json::to_value(checkpoint).map_err(display_err)?;
    let object = value.as_object_mut().ok_or("checkpoint is not an object")?;
    object.remove("safe_model");
    object.remove("raw_development_best_model");
    object.remove("es");
    object.insert("generation".into(), checkpoint.es.generation.into());
    object.insert(
        "raw_development_best_usage".into(),
        "diagnostic only; may violate constraints; safe-policy.json is the feasible incumbent"
            .into(),
    );
    Ok(value)
}
fn safe_evidence(checkpoint: &SafeCheckpoint) -> Result<SafeEvidence, String> {
    Ok(SafeEvidence {
        schema_version: 1,
        mode: MODE.into(),
        reference_sha256: checkpoint.reference_sha256.clone(),
        bundle_fingerprint: checkpoint.bundle_fingerprint.clone(),
        model_sha256: sha256(
            checkpoint
                .safe_model
                .to_json()
                .map_err(display_err)?
                .as_bytes(),
        ),
        key: checkpoint.safe_key.clone(),
        generation: checkpoint.safe_generation,
        rows: checkpoint.safe_rows.clone(),
    })
}
fn bind_safe_evidence(checkpoint: &mut SafeCheckpoint) -> Result<(), String> {
    checkpoint.safe_evidence_sha256 =
        sha256(&serde_json::to_vec_pretty(&safe_evidence(checkpoint)?).map_err(display_err)?);
    Ok(())
}
fn persist(output: &Path, checkpoint: &SafeCheckpoint) -> Result<(), String> {
    let evidence = serde_json::to_vec_pretty(&safe_evidence(checkpoint)?).map_err(display_err)?;
    if sha256(&evidence) != checkpoint.safe_evidence_sha256 {
        return Err("safe evidence binding is inconsistent".into());
    }
    let evidence_path = output.join(SAFE_EVIDENCE);
    if !evidence_path.exists() || fs::read(&evidence_path).map_err(display_err)? != evidence {
        atomic_write(&evidence_path, &evidence)?;
    }
    atomic_write(
        &output.join("safe-policy.json"),
        checkpoint
            .safe_model
            .to_json()
            .map_err(display_err)?
            .as_bytes(),
    )?;
    atomic_write(
        &output.join("raw-development-best-policy.json"),
        checkpoint
            .raw_development_best_model
            .to_json()
            .map_err(display_err)?
            .as_bytes(),
    )?;
    atomic_write(
        &output.join(CHECKPOINT),
        &serde_json::to_vec_pretty(checkpoint).map_err(display_err)?,
    )?;
    atomic_write(
        &output.join("safe-tempo-progress.json"),
        &serde_json::to_vec_pretty(&progress(checkpoint)?).map_err(display_err)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(losses: u64, ticks: u64) -> CaseObservation {
        CaseObservation {
            partition: "train".into(),
            source: "case.json".into(),
            seed: 7,
            side: 0,
            mission: MissionKind::Raid,
            losses,
            violations: vec![],
            first_success_tick: Some(ticks),
            timing_ticks: ticks,
            episode_ticks: 100,
            raw_score: 1000.0,
        }
    }
    fn outcome() -> SideOutcome {
        serde_json::from_value(serde_json::json!({"side":0,"mission":"hold","success":true,"actor_completed":true,"actor_status":"completed","actor_reason":null,"surviving_units":4,"losses":0,"delivered":true,"delivered_on_time":true})).unwrap()
    }
    #[test]
    fn lexicographic_ranks_reject_cross_case_loss_trades_and_tie_exact_keys() {
        let reference = vec![row(1, 100), row(2, 100)];
        let safe = constraint_key(&[row(1, 10000), row(2, 10000)], &reference).unwrap();
        let trade = constraint_key(&[row(2, 0), row(0, 0)], &reference).unwrap();
        let mut failed = row(0, 0);
        failed.violations.push("goal".into());
        let failure = constraint_key(&[failed, row(0, 0)], &reference).unwrap();
        assert!(safe < trade && trade < failure);
        let ranks = ordinal_fitness(&[trade.clone(), safe.clone(), safe, failure]);
        assert!(ranks[1] > ranks[0] && ranks[0] > ranks[3]);
        assert_eq!(ranks[1], ranks[2]);
        let mut moved = reference.clone();
        moved[0].seed = 8;
        assert!(constraint_key(&moved, &reference).is_err());
    }
    #[test]
    fn goal_actor_reject_disagreement_and_eligible_clock_gates_are_enforced() {
        let mut actor = outcome();
        actor.mission = MissionKind::Raid;
        let clock = SuccessClock {
            success_tick: Some(10),
            issue_tick: 0,
            deadline: 100,
            expires: 110,
            episode_ticks: 100,
        };
        assert!(case_violations(Some(&actor), MissionKind::Raid, 4, clock, 0, 0).is_empty());
        let mut bad = actor.clone();
        bad.success = false;
        assert!(!case_violations(Some(&bad), MissionKind::Raid, 4, clock, 0, 0).is_empty());
        bad = actor.clone();
        bad.actor_completed = false;
        assert!(!case_violations(Some(&bad), MissionKind::Raid, 4, clock, 0, 0).is_empty());
        for (rejects, disagreements) in [(1, 0), (0, 1)] {
            assert!(
                !case_violations(
                    Some(&actor),
                    MissionKind::Raid,
                    4,
                    clock,
                    rejects,
                    disagreements
                )
                .is_empty()
            );
        }
        for tick in [None, Some(101)] {
            assert!(
                !case_violations(
                    Some(&actor),
                    MissionKind::Raid,
                    4,
                    SuccessClock {
                        success_tick: tick,
                        ..clock
                    },
                    0,
                    0
                )
                .is_empty()
            );
        }
        assert!(
            !case_violations(
                Some(&actor),
                MissionKind::Raid,
                4,
                SuccessClock {
                    episode_ticks: 5,
                    ..clock
                },
                0,
                0
            )
            .is_empty()
        );
        assert!(
            !case_violations(
                Some(&actor),
                MissionKind::Raid,
                4,
                SuccessClock {
                    issue_tick: 11,
                    ..clock
                },
                0,
                0
            )
            .is_empty()
        );
        assert!(
            !case_violations(
                Some(&actor),
                MissionKind::Raid,
                4,
                SuccessClock {
                    expires: 9,
                    ..clock
                },
                0,
                0
            )
            .is_empty()
        );
        for mission in [MissionKind::Hold, MissionKind::Defend] {
            actor.mission = mission;
            assert!(
                case_violations(
                    Some(&actor),
                    mission,
                    4,
                    SuccessClock {
                        success_tick: None,
                        ..clock
                    },
                    0,
                    0
                )
                .is_empty()
            );
            assert!(
                !case_violations(
                    Some(&actor),
                    mission,
                    4,
                    SuccessClock {
                        episode_ticks: 99,
                        ..clock
                    },
                    0,
                    0
                )
                .is_empty()
            );
        }
    }
    #[test]
    fn only_feasible_strict_timing_improvement_replaces_safe_incumbent() {
        let incumbent = ConstraintKey {
            case_violations: 0,
            excess_loss_units: 0,
            casualty_violating_cases: 0,
            timing_ticks: 100,
        };
        assert!(!improves_safe(&incumbent, &incumbent));
        let faster = ConstraintKey {
            timing_ticks: 99,
            ..incumbent.clone()
        };
        assert!(improves_safe(&faster, &incumbent));
        for unsafe_key in [
            ConstraintKey {
                case_violations: 1,
                timing_ticks: 0,
                ..incumbent.clone()
            },
            ConstraintKey {
                excess_loss_units: 1,
                casualty_violating_cases: 1,
                timing_ticks: 0,
                ..incumbent.clone()
            },
        ] {
            assert!(!improves_safe(&unsafe_key, &incumbent));
        }
    }
    #[test]
    fn unsafe_raw_development_best_is_diagnostic_and_cannot_replace_safe_model() {
        let model = platoon_policy::new_model(0).unwrap();
        let config = TrainingConfig::default();
        let key = ConstraintKey {
            case_violations: 0,
            excess_loss_units: 0,
            casualty_violating_cases: 0,
            timing_ticks: 100,
        };
        let es = EvolutionStrategy::new(model.parameters.clone(), config.es_config())
            .unwrap()
            .state();
        let mut checkpoint = SafeCheckpoint {
            schema_version: 1,
            mode: MODE.into(),
            data_usage: String::new(),
            build_identity: build_identity(),
            config,
            bundle_fingerprint: String::new(),
            bundle_inputs: vec![],
            reference_sha256: String::new(),
            reference_episodes: 1,
            base_tick_sum: 100,
            es,
            safe_model: model.clone(),
            safe_rows: vec![row(0, 100)],
            safe_evidence_sha256: String::new(),
            safe_key: key.clone(),
            safe_generation: 0,
            raw_development_best_model: model.clone(),
            raw_development_best_score: 1000.0,
            raw_development_best_generation: 0,
            completed_episodes: 1,
            native_ticks: 100,
            candidate_evaluations: 0,
            center_evaluations: 0,
            last_population_keys: vec![],
            last_center_key: key.clone(),
        };
        let mut unsafe_model = model.clone();
        unsafe_model.parameters[0] = 0.25;
        let mut unsafe_row = row(1, 1);
        unsafe_row.violations.push("goal".into());
        let unsafe_evaluation = Evaluation {
            rows: vec![unsafe_row],
            key: ConstraintKey {
                case_violations: 1,
                timing_ticks: 1,
                ..key.clone()
            },
            development_score: 2000.0,
            native_ticks: 50,
        };
        consider(&mut checkpoint, &unsafe_model, &unsafe_evaluation, 1).unwrap();
        assert_eq!(checkpoint.safe_model, model);
        assert_eq!(checkpoint.safe_key, key);
        assert_eq!(checkpoint.safe_generation, 0);
        assert_eq!(checkpoint.raw_development_best_model, unsafe_model);
        assert_eq!(checkpoint.raw_development_best_score, 2000.0);
        let feasible = Evaluation {
            rows: vec![row(0, 99)],
            key: ConstraintKey {
                timing_ticks: 99,
                ..key
            },
            development_score: 999.0,
            native_ticks: 50,
        };
        consider(&mut checkpoint, &unsafe_model, &feasible, 2).unwrap();
        assert_eq!(checkpoint.safe_model, unsafe_model);
        assert_eq!(checkpoint.safe_key.timing_ticks, 99);
        assert_eq!(checkpoint.safe_generation, 2);
        assert_eq!(checkpoint.completed_episodes, 3);
        assert_eq!(checkpoint.native_ticks, 200);
        consider(&mut checkpoint, &model, &feasible, 3).unwrap();
        assert_eq!(checkpoint.safe_model, unsafe_model);
        assert_eq!(checkpoint.safe_generation, 2);
    }
    #[test]
    fn invalid_eligible_clock_has_worst_timing_and_sums_saturate() {
        let clock = SuccessClock {
            success_tick: None,
            issue_tick: 0,
            deadline: 100,
            expires: 110,
            episode_ticks: 100,
        };
        assert_eq!(clock_timing(MissionKind::Raid, clock), u64::MAX);
        for tick in [Some(101), Some(1000)] {
            assert_eq!(
                clock_timing(
                    MissionKind::Withdraw,
                    SuccessClock {
                        success_tick: tick,
                        ..clock
                    }
                ),
                u64::MAX
            );
        }
        assert_eq!(clock_timing(MissionKind::Hold, clock), 0);
        let reference = vec![row(0, 50), row(0, 50)];
        let mut no_clock = row(0, clock_timing(MissionKind::Raid, clock));
        no_clock.violations.push("missing_clock".into());
        let mut late = row(0, 90);
        late.violations.push("failed_goal".into());
        let missing = constraint_key(&[no_clock, row(0, 50)], &reference).unwrap();
        let failed_with_clock = constraint_key(&[late, row(0, 50)], &reference).unwrap();
        assert_eq!(missing.timing_ticks, u64::MAX);
        assert!(failed_with_clock < missing);
        let ranks = ordinal_fitness(&[missing, failed_with_clock]);
        assert!(ranks[1] > ranks[0]);
    }
}
