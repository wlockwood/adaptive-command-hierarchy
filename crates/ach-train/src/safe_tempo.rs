//! Experimental constraint-ranked native ES. Both configured partitions are
//! optimization/regression data here; neither is held-out validation.
use super::*;
use crate::feasible_search::SearchState;
use ach_core::{MissionKind, MissionStatus, policy::DensePolicy};
use std::io::Write;

const MODE: &str = "safe_tempo_v1";
const CHECKPOINT: &str = "safe-tempo-checkpoint.json";
const REFERENCE: &str = "safe-tempo-reference.json";
const SAFE_EVIDENCE: &str = "safe-tempo-safe-evidence.json";
const PENDING_COMMIT: &str = "safe-tempo-pending.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommitPayload {
    sha256: String,
    content: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PendingCommit {
    schema_version: u32,
    previous_checkpoint_sha256: Option<String>,
    payloads: BTreeMap<String, CommitPayload>,
}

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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    research_only: bool,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    search_state: Option<SearchState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_reference_guarded_proposals: Option<u64>,
}
impl SafeCheckpoint {
    fn generation(&self) -> u64 {
        self.search_state
            .as_ref()
            .map_or(self.es.generation, |state| state.generation)
    }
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

#[cfg(test)]
fn constraint_key(
    rows: &[CaseObservation],
    reference: &[CaseObservation],
) -> Result<ConstraintKey, String> {
    constraint_key_with(rows, reference, None)
}
/// `aggregate_loss_cap = Some(tolerance)` replaces the per-case loss caps with one cap on
/// total losses (reference total plus tolerance). Loss trades between cases are then allowed;
/// per-case goal, actor, clock and error violations are still counted individually.
fn constraint_key_with(
    rows: &[CaseObservation],
    reference: &[CaseObservation],
    aggregate_loss_cap: Option<u64>,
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
    if let Some(tolerance) = aggregate_loss_cap {
        let total: u64 = rows.iter().map(|row| row.losses).sum();
        let budget: u64 = reference.iter().map(|row| row.losses).sum();
        key.excess_loss_units = total.saturating_sub(budget.saturating_add(tolerance));
        key.casualty_violating_cases = u64::from(key.excess_loss_units > 0);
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
    candidate.feasible()
        && (!incumbent.feasible() || candidate.timing_ticks < incumbent.timing_ticks)
}

fn improves_search(candidate: &ConstraintKey, incumbent: &ConstraintKey) -> bool {
    improves_safe(candidate, incumbent) || (!incumbent.feasible() && candidate < incumbent)
}

fn bootstrap_reward_sum(rows: &[CaseObservation]) -> f64 {
    rows.iter().map(|row| row.raw_score).sum()
}

fn improves_search_score(
    candidate: &ConstraintKey,
    candidate_reward: f64,
    incumbent: &ConstraintKey,
    incumbent_reward: f64,
    reward_tiebreak: bool,
) -> bool {
    improves_search(candidate, incumbent)
        || (reward_tiebreak
            && !candidate.feasible()
            && candidate == incumbent
            && candidate_reward > incumbent_reward)
}

fn bootstrap_preserves_reference(rows: &[CaseObservation], reference: &[CaseObservation]) -> bool {
    rows.len() == reference.len()
        && rows.iter().zip(reference).all(|(row, baseline)| {
            row.partition == baseline.partition
                && row.source == baseline.source
                && row.seed == baseline.seed
                && row.side == baseline.side
                && row.mission == baseline.mission
                && row.losses <= baseline.losses
                && (!baseline.violations.is_empty() || row.violations.is_empty())
                && !row.violations.iter().any(|violation| {
                    matches!(
                        violation.as_str(),
                        "missing_outcome" | "rejected_actions" | "actor_referee_disagreements"
                    )
                })
        })
}

fn bootstrap_candidate_eligible(
    rows: &[CaseObservation],
    reference: &[CaseObservation],
    preserve_reference: bool,
) -> bool {
    !preserve_reference || bootstrap_preserves_reference(rows, reference)
}

fn bootstrap_guarded_count<'a>(
    proposals: impl IntoIterator<Item = &'a [CaseObservation]>,
    reference: &[CaseObservation],
    preserve_reference: bool,
) -> usize {
    proposals
        .into_iter()
        .filter(|rows| bootstrap_candidate_eligible(rows, reference, preserve_reference))
        .count()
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
            let seeds = config
                .scenario_seed_overrides
                .get(&case.source)
                .unwrap_or(seeds);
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
                if config.reward_profile.uses_resource_value()
                    && !outcome.is_some_and(|o| reward::resource_accounting_valid_for(config.reward_profile, o))
                {
                    return Err("safe-tempo evaluation has invalid resource accounting".into());
                }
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
                            metrics.summary.actions_for_reward(config.side, config.reward_profile.uses_side_action_count()).expect("live episode has action counts"),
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
    let key = constraint_key_with(
        &rows,
        reference.map_or(&rows, |reference| &reference.rows),
        config.aggregate_loss_cap,
    )?;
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
    _config_path: &Path,
    _output: &Path,
    _generations_override: Option<usize>,
) -> Result<(), String> {
    Err("new safe-tempo runs are unavailable until mission-effect qualification and a versioned research publication contract exist".into())
}

/// Explicitly unqualified research; journaled artifact names remain internal to this run.
pub fn run_new_research(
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
    )?;
    let model = initial_model(&config)?;
    if let Some(search) = &config.safe_search {
        if config.aggregate_loss_cap.is_some() {
            return Err("safe_search requires unchanged per-case loss caps".into());
        }
        search.scales(&model, config.sigma)?;
    }
    let bundle_fingerprint = fingerprint(&config)?;
    let inputs = bundle_inputs(&config)?;
    let (train, development) = prepare(&config)?;
    let baseline = evaluate(&config, &model, &train, &development, None)?;
    if !baseline.key.feasible() && !config.allow_infeasible_reference {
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
    let search_state = config
        .safe_search
        .as_ref()
        .map(|_| SearchState::new(&model));
    let reference_guard_enabled = config
        .safe_search
        .as_ref()
        .is_some_and(|search| search.bootstrap_preserve_reference);
    let mut checkpoint = SafeCheckpoint {
        schema_version: 1,
        research_only: true,
        mode: MODE.into(),
        data_usage:
            "RESEARCH ONLY; not qualified for deployment. Train and development are optimization/regression data; no held-out validation".into(),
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
        search_state,
        last_reference_guarded_proposals: reference_guard_enabled.then_some(0),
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
    recover_pending(output)?;
    let mut checkpoint: SafeCheckpoint =
        serde_json::from_slice(&fs::read(output.join(CHECKPOINT)).map_err(display_err)?)
            .map_err(display_err)?;
    let reference = validate_checkpoint(output, &checkpoint, None)?;
    let target = checkpoint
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

fn validate_checkpoint(
    output: &Path,
    checkpoint: &SafeCheckpoint,
    staged: Option<&BTreeMap<String, CommitPayload>>,
) -> Result<Reference, String> {
    let read_artifact = |name: &str| -> Result<Vec<u8>, String> {
        if let Some(payloads) = staged {
            return payloads
                .get(name)
                .map(|payload| payload.content.as_bytes().to_vec())
                .ok_or_else(|| format!("pending commit lacks {name}"));
        }
        fs::read(output.join(name)).map_err(display_err)
    };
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
    let base = constraint_key_with(
        &reference.rows,
        &reference.rows,
        checkpoint.config.aggregate_loss_cap,
    )?;
    let allow_infeasible = checkpoint.config.allow_infeasible_reference;
    if (!base.feasible() && !allow_infeasible)
        || base.timing_ticks != checkpoint.base_tick_sum
        || (!checkpoint.safe_key.feasible() && !allow_infeasible)
    {
        return Err("invalid safe tempo reference/incumbent constraints".into());
    }
    let evidence_bytes = read_artifact(SAFE_EVIDENCE)?;
    if sha256(&evidence_bytes) != checkpoint.safe_evidence_sha256 {
        return Err("safe incumbent evidence hash mismatch".into());
    }
    let evidence: SafeEvidence = serde_json::from_slice(&evidence_bytes).map_err(display_err)?;
    if evidence != safe_evidence(checkpoint)?
        || constraint_key_with(
            &evidence.rows,
            &reference.rows,
            checkpoint.config.aggregate_loss_cap,
        )? != checkpoint.safe_key
        || checkpoint.safe_generation > checkpoint.generation()
    {
        return Err("safe incumbent model/key/evidence/reference mismatch".into());
    }
    if checkpoint
        .config
        .safe_search
        .as_ref()
        .is_some_and(|search| search.bootstrap_preserve_reference)
        && !bootstrap_preserves_reference(&checkpoint.safe_rows, &reference.rows)
    {
        return Err("bootstrap incumbent violates reference preservation".into());
    }
    if staged.is_none() {
        reject_coexisting_policy_artifacts(output)?;
    }
    // Old opt-in checkpoints wrote the bootstrap under the safe filename. Read
    // that exact bound model once; the next persist corrects its artifact name.
    let policy_artifact = if checkpoint.safe_key.feasible()
        || (staged.is_none()
            && checkpoint.search_state.is_none()
            && !output.join("search-policy.json").exists())
    {
        "safe-policy.json"
    } else {
        "search-policy.json"
    };
    if read_artifact(policy_artifact)?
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
    model_with_weights(&checkpoint.safe_model, &checkpoint.es.theta)?;
    match (&checkpoint.config.safe_search, &checkpoint.search_state) {
        (None, None) if checkpoint.last_reference_guarded_proposals.is_none() => {}
        (None, None) => return Err("reference guard count requires safe_search".into()),
        (Some(search), Some(state)) => {
            if checkpoint.config.aggregate_loss_cap.is_some() {
                return Err("safe_search requires unchanged per-case loss caps".into());
            }
            let initial = initial_model(&checkpoint.config)?;
            state.propose(
                search,
                &initial,
                checkpoint.config.sigma,
                checkpoint.config.population,
                checkpoint.config.seed,
            )?;
            let expected_center = match search.mode {
                SearchMode::Adaptive => &checkpoint.safe_model.parameters,
                SearchMode::FixedCenter => &initial.parameters,
            };
            let expected_key = match search.mode {
                SearchMode::Adaptive => &checkpoint.safe_key,
                SearchMode::FixedCenter => &base,
            };
            if &state.center != expected_center
                || &checkpoint.last_center_key != expected_key
                || state.generation > MAX_GENERATIONS as u64
                || state.adoptions > state.generation
                || state.last_feasible_proposals > checkpoint.config.population as u64
                || state.feasible_proposals > checkpoint.candidate_evaluations
                || checkpoint.candidate_evaluations
                    != state.generation * checkpoint.config.population as u64
                || checkpoint.center_evaluations != 0
                || (search.bootstrap_preserve_reference
                    && checkpoint
                        .last_reference_guarded_proposals
                        .is_none_or(|count| {
                            count > checkpoint.config.population as u64
                                || state.generation == 0 && count != 0
                        }))
                || (!search.bootstrap_preserve_reference
                    && checkpoint.last_reference_guarded_proposals.is_some())
            {
                return Err("feasible search center/state/evidence mismatch".into());
            }
        }
        _ => return Err("feasible search config/state mismatch".into()),
    }
    Ok(reference)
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
    if checkpoint.config.safe_search.is_some() {
        return search_loop(
            output,
            checkpoint,
            reference,
            train,
            development,
            pool,
            target,
        );
    }
    let mut es = EvolutionStrategy::from_state(checkpoint.es.clone()).map_err(display_err)?;
    while es.generation() < target as u64 {
        let candidates = es.ask();
        let evaluations: Vec<Result<Evaluation, String>> = pool.install(|| {
            candidates
                .par_iter()
                .map(|weights| {
                    evaluate(
                        &checkpoint.config,
                        &model_with_weights(&checkpoint.safe_model, weights)?,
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
            let model = model_with_weights(&checkpoint.safe_model, weights)?;
            consider(checkpoint, &model, evaluation, es.generation())?;
            checkpoint.candidate_evaluations += 1;
        }
        let center = model_with_weights(&checkpoint.safe_model, es.theta())?;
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
fn search_loop(
    output: &Path,
    checkpoint: &mut SafeCheckpoint,
    reference: &Reference,
    train: &[ScenarioCase],
    development: &[ScenarioCase],
    pool: &rayon::ThreadPool,
    target: usize,
) -> Result<(), String> {
    let config = checkpoint
        .config
        .safe_search
        .clone()
        .ok_or("missing search config")?;
    while checkpoint.generation() < target as u64 {
        let mut state = checkpoint
            .search_state
            .clone()
            .ok_or("missing search state")?;
        let candidates = state.propose(
            &config,
            &checkpoint.safe_model,
            checkpoint.config.sigma,
            checkpoint.config.population,
            checkpoint.config.seed,
        )?;
        let evaluations: Vec<Result<Evaluation, String>> = pool.install(|| {
            candidates
                .par_iter()
                .map(|weights| {
                    evaluate(
                        &checkpoint.config,
                        &model_with_weights(&checkpoint.safe_model, weights)?,
                        train,
                        development,
                        Some(reference),
                    )
                })
                .collect()
        });
        let evaluations = evaluations.into_iter().collect::<Result<Vec<_>, _>>()?;
        let guarded = bootstrap_guarded_count(
            evaluations
                .iter()
                .map(|evaluation| evaluation.rows.as_slice()),
            &reference.rows,
            config.bootstrap_preserve_reference,
        );
        let mut winner: Option<usize> = None;
        for (index, evaluation) in evaluations.iter().enumerate() {
            if !bootstrap_candidate_eligible(
                &evaluation.rows,
                &reference.rows,
                config.bootstrap_preserve_reference,
            ) {
                continue;
            }
            let (best_key, best_reward) = winner.map_or_else(
                || {
                    (
                        &checkpoint.safe_key,
                        bootstrap_reward_sum(&checkpoint.safe_rows),
                    )
                },
                |best| {
                    (
                        &evaluations[best].key,
                        bootstrap_reward_sum(&evaluations[best].rows),
                    )
                },
            );
            if improves_search_score(
                &evaluation.key,
                bootstrap_reward_sum(&evaluation.rows),
                best_key,
                best_reward,
                config.bootstrap_reward_tiebreak,
            ) {
                winner = Some(index);
            }
        }
        state.generation += 1;
        for (weights, evaluation) in candidates.iter().zip(&evaluations) {
            let model = model_with_weights(&checkpoint.safe_model, weights)?;
            consider(checkpoint, &model, evaluation, state.generation)?;
            checkpoint.candidate_evaluations += 1;
        }
        // Bootstrap improvements are observable search evidence, never certified
        // safe output. Feasible winners have already been adopted by consider.
        if let Some(index) = winner {
            let evaluation = &evaluations[index];
            if !evaluation.key.feasible()
                && improves_search_score(
                    &evaluation.key,
                    bootstrap_reward_sum(&evaluation.rows),
                    &checkpoint.safe_key,
                    bootstrap_reward_sum(&checkpoint.safe_rows),
                    config.bootstrap_reward_tiebreak,
                )
            {
                checkpoint.safe_model =
                    model_with_weights(&checkpoint.safe_model, &candidates[index])?;
                checkpoint.safe_key = evaluation.key.clone();
                checkpoint.safe_rows = evaluation.rows.clone();
                checkpoint.safe_generation = state.generation;
                bind_safe_evidence(checkpoint)?;
            }
            if config.mode == SearchMode::Adaptive {
                state.center = checkpoint.safe_model.parameters.clone();
                state.adoptions += 1;
            }
        }
        state.last_feasible_proposals =
            evaluations.iter().filter(|e| e.key.feasible()).count() as u64;
        state.feasible_proposals += state.last_feasible_proposals;
        if config.mode == SearchMode::Adaptive {
            checkpoint.last_center_key = checkpoint.safe_key.clone();
        }
        checkpoint.last_population_keys = evaluations.iter().map(|e| e.key.clone()).collect();
        checkpoint.last_reference_guarded_proposals = config
            .bootstrap_preserve_reference
            .then_some(guarded as u64);
        checkpoint.search_state = Some(state);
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
            "safe search gen {}/{} feasible incumbent {}; key {:?}; {} proposals, {} episodes",
            checkpoint.generation(),
            target,
            checkpoint.safe_key.feasible(),
            checkpoint.safe_key,
            checkpoint.candidate_evaluations,
            checkpoint.completed_episodes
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
    if let Some(state) = object
        .get_mut("search_state")
        .and_then(serde_json::Value::as_object_mut)
    {
        state.remove("center");
    }
    object.insert("generation".into(), checkpoint.generation().into());
    if checkpoint.research_only {
        object.insert("promotion_status".into(), "research_only_unqualified".into());
    }
    object.insert(
        "has_feasible_incumbent".into(),
        checkpoint.safe_key.feasible().into(),
    );
    if checkpoint
        .config
        .safe_search
        .as_ref()
        .is_some_and(|config| config.bootstrap_reward_tiebreak)
    {
        object.insert(
            "bootstrap_reward_sum".into(),
            bootstrap_reward_sum(&checkpoint.safe_rows).into(),
        );
        object.insert(
            "search_progress_generation".into(),
            checkpoint.safe_generation.into(),
        );
    }
    object.insert(
        "raw_development_best_usage".into(),
        "diagnostic only; may violate constraints; safe-policy.json exists only when a feasible incumbent is available"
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
/// `safe-policy.json` certifies a feasible incumbent and `search-policy.json` marks a
/// bootstrap diagnostic. Publication removes the other name, so a settled run never
/// holds both; seeing both means a stale artifact or outside interference.
fn reject_coexisting_policy_artifacts(output: &Path) -> Result<(), String> {
    if output.join("safe-policy.json").exists() && output.join("search-policy.json").exists() {
        return Err(
            "safe-policy.json and search-policy.json coexist; remove the stale artifact".into(),
        );
    }
    Ok(())
}
fn bind_safe_evidence(checkpoint: &mut SafeCheckpoint) -> Result<(), String> {
    checkpoint.safe_evidence_sha256 =
        sha256(&serde_json::to_vec_pretty(&safe_evidence(checkpoint)?).map_err(display_err)?);
    Ok(())
}
fn commit_payloads(checkpoint: &SafeCheckpoint) -> Result<BTreeMap<String, CommitPayload>, String> {
    let evidence =
        serde_json::to_string_pretty(&safe_evidence(checkpoint)?).map_err(display_err)?;
    if sha256(evidence.as_bytes()) != checkpoint.safe_evidence_sha256 {
        return Err("safe evidence binding is inconsistent".into());
    }
    let artifact = if checkpoint.safe_key.feasible() {
        "safe-policy.json"
    } else {
        "search-policy.json"
    };
    let contents = [
        (SAFE_EVIDENCE, evidence),
        (
            artifact,
            checkpoint.safe_model.to_json().map_err(display_err)?,
        ),
        (
            "raw-development-best-policy.json",
            checkpoint
                .raw_development_best_model
                .to_json()
                .map_err(display_err)?,
        ),
        (
            "safe-tempo-progress.json",
            serde_json::to_string_pretty(&progress(checkpoint)?).map_err(display_err)?,
        ),
        (
            CHECKPOINT,
            serde_json::to_string_pretty(checkpoint).map_err(display_err)?,
        ),
    ];
    Ok(contents
        .into_iter()
        .map(|(name, content)| {
            (
                name.into(),
                CommitPayload {
                    sha256: sha256(content.as_bytes()),
                    content,
                },
            )
        })
        .collect())
}

/// Publish a complete journal before touching live files, checkpoint last.
fn persist(output: &Path, checkpoint: &SafeCheckpoint) -> Result<(), String> {
    if output.join(PENDING_COMMIT).exists() {
        return Err("pending safe tempo commit must be recovered before writing".into());
    }
    let previous_checkpoint_sha256 = match fs::read(output.join(CHECKPOINT)) {
        Ok(bytes) => Some(sha256(&bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(display_err(error)),
    };
    let pending = PendingCommit {
        schema_version: 1,
        previous_checkpoint_sha256,
        payloads: commit_payloads(checkpoint)?,
    };
    atomic_write(
        &output.join(PENDING_COMMIT),
        &serde_json::to_vec(&pending).map_err(display_err)?,
    )?;
    publish_commit(output, &pending, |_| Ok(()))?;
    fs::remove_file(output.join(PENDING_COMMIT)).map_err(display_err)
}

fn publish_commit(
    output: &Path,
    pending: &PendingCommit,
    mut after_publish: impl FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    let policy = if pending.payloads.contains_key("safe-policy.json") {
        "safe-policy.json"
    } else {
        "search-policy.json"
    };
    for name in [
        SAFE_EVIDENCE,
        policy,
        "raw-development-best-policy.json",
        "safe-tempo-progress.json",
        CHECKPOINT,
    ] {
        let payload = pending
            .payloads
            .get(name)
            .ok_or_else(|| format!("pending commit lacks {name}"))?;
        atomic_write(&output.join(name), payload.content.as_bytes())?;
        // Remove the superseded name after the new one is durable; replaying this
        // journaled publish repeats the removal, so a crash cannot leave both.
        let superseded = match name {
            "search-policy.json" => Some("safe-policy.json"),
            "safe-policy.json" => Some("search-policy.json"),
            _ => None,
        };
        if let Some(old) = superseded {
            match fs::remove_file(output.join(old)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(display_err(error)),
            }
        }
        after_publish(name)?;
    }
    Ok(())
}

fn recover_pending(output: &Path) -> Result<(), String> {
    let bytes = match fs::read(output.join(PENDING_COMMIT)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(display_err(error)),
    };
    let pending: PendingCommit = serde_json::from_slice(&bytes).map_err(display_err)?;
    if pending.schema_version != 1
        || pending
            .payloads
            .values()
            .any(|payload| sha256(payload.content.as_bytes()) != payload.sha256)
    {
        return Err("pending safe tempo commit schema or payload hash mismatch".into());
    }
    let next_payload = pending
        .payloads
        .get(CHECKPOINT)
        .ok_or("pending commit lacks checkpoint")?;
    let next: SafeCheckpoint = serde_json::from_str(&next_payload.content).map_err(display_err)?;
    if next.generation() > MAX_GENERATIONS as u64 || commit_payloads(&next)? != pending.payloads {
        return Err("pending safe tempo checkpoint/payload binding mismatch".into());
    }
    validate_checkpoint(output, &next, Some(&pending.payloads))?;
    match fs::read(output.join(CHECKPOINT)) {
        Ok(current) if sha256(&current) == next_payload.sha256 => {}
        Ok(current) if Some(sha256(&current)) == pending.previous_checkpoint_sha256 => {
            let previous: SafeCheckpoint = serde_json::from_slice(&current).map_err(display_err)?;
            if previous.build_identity != next.build_identity
                || previous.reference_sha256 != next.reference_sha256
                || previous.bundle_fingerprint != next.bundle_fingerprint
                || previous.bundle_inputs != next.bundle_inputs
                || previous.generation().checked_add(1) != Some(next.generation())
            {
                return Err("pending commit is not the next generation of this experiment".into());
            }
            // Earlier derived files may already belong to the new generation.
            validate_checkpoint(output, &previous, Some(&commit_payloads(&previous)?))?;
        }
        Err(error)
            if error.kind() == std::io::ErrorKind::NotFound
                && pending.previous_checkpoint_sha256.is_none()
                && next.generation() == 0 => {}
        Err(error) => return Err(display_err(error)),
        _ => return Err("pending commit does not match current or previous checkpoint".into()),
    }
    // Validate everything before the first write; never roll back a stale commit.
    publish_commit(output, &pending, |_| Ok(()))?;
    fs::remove_file(output.join(PENDING_COMMIT)).map_err(display_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bootstrap_reward_tiebreak_preserves_all_key_and_feasibility_priorities() {
        let failed = ConstraintKey {
            case_violations: 1,
            excess_loss_units: 2,
            casualty_violating_cases: 1,
            timing_ticks: u64::MAX,
        };
        assert!(improves_search_score(&failed, 11.0, &failed, 10.0, true));
        assert!(!improves_search_score(&failed, 11.0, &failed, 10.0, false));
        assert!(!improves_search_score(&failed, 10.0, &failed, 10.0, true));
        let worse = ConstraintKey {
            case_violations: 2,
            ..failed.clone()
        };
        assert!(!improves_search_score(&worse, 1e10, &failed, -1e10, true));
        assert!(improves_search_score(&failed, -1e10, &worse, 1e10, true));
        let finite_failed = ConstraintKey {
            timing_ticks: 100,
            ..failed.clone()
        };
        for worse in [
            ConstraintKey {
                excess_loss_units: 3,
                ..finite_failed.clone()
            },
            ConstraintKey {
                casualty_violating_cases: 2,
                ..finite_failed.clone()
            },
            ConstraintKey {
                timing_ticks: 101,
                ..finite_failed.clone()
            },
        ] {
            assert!(!improves_search_score(
                &worse,
                1e10,
                &finite_failed,
                -1e10,
                true
            ));
            assert!(improves_search_score(
                &finite_failed,
                -1e10,
                &worse,
                1e10,
                true
            ));
        }
        let feasible = ConstraintKey {
            case_violations: 0,
            excess_loss_units: 0,
            casualty_violating_cases: 0,
            timing_ticks: 100,
        };
        assert!(!improves_search_score(
            &feasible, 11.0, &feasible, 10.0, true
        ));
        let slower = ConstraintKey {
            timing_ticks: 101,
            ..feasible.clone()
        };
        assert!(!improves_search_score(
            &slower, 1e10, &feasible, -1e10, true
        ));
        assert!(improves_search_score(&feasible, -1e10, &slower, 1e10, true));
        assert!(improves_search_score(&feasible, -1e10, &failed, 1e10, true));
        assert!(!improves_search_score(
            &failed, 1e10, &feasible, -1e10, true
        ));
        let mut train = row(0, 100);
        train.raw_score = 12.0;
        let mut development = train.clone();
        development.partition = "development".into();
        development.raw_score = -3.0;
        assert_eq!(bootstrap_reward_sum(&[train, development]), 9.0);
    }

    #[test]
    fn interrupted_publication_replays_exact_payloads_after_evidence_or_checkpoint() {
        for stop in [SAFE_EVIDENCE, CHECKPOINT] {
            let root = std::env::temp_dir().join(format!(
                "ach-persist-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&root).unwrap();
            let names = [
                SAFE_EVIDENCE,
                "safe-policy.json",
                "raw-development-best-policy.json",
                "safe-tempo-progress.json",
                CHECKPOINT,
            ];
            let payloads = names
                .iter()
                .map(|&name| {
                    fs::write(root.join(name), "previous").unwrap();
                    let content = format!("next {name}");
                    (
                        name.into(),
                        CommitPayload {
                            sha256: sha256(content.as_bytes()),
                            content,
                        },
                    )
                })
                .collect();
            let pending = PendingCommit {
                schema_version: 1,
                previous_checkpoint_sha256: Some(sha256(b"previous")),
                payloads,
            };
            fs::write(
                root.join(PENDING_COMMIT),
                serde_json::to_vec(&pending).unwrap(),
            )
            .unwrap();
            let interrupted = publish_commit(&root, &pending, |name| {
                if name == stop {
                    Err("injected interruption".into())
                } else {
                    Ok(())
                }
            });
            assert!(interrupted.is_err());
            assert!(root.join(PENDING_COMMIT).exists());
            if stop == SAFE_EVIDENCE {
                assert_eq!(fs::read(root.join(CHECKPOINT)).unwrap(), b"previous");
            }
            publish_commit(&root, &pending, |_| Ok(())).unwrap();
            for name in names {
                assert_eq!(
                    fs::read(root.join(name)).unwrap(),
                    pending.payloads[name].content.as_bytes()
                );
            }
        }
    }

    fn temp_output(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ach-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn pending_with(policy: &str) -> PendingCommit {
        let payloads = [
            SAFE_EVIDENCE,
            policy,
            "raw-development-best-policy.json",
            "safe-tempo-progress.json",
            CHECKPOINT,
        ]
        .iter()
        .map(|&name| {
            let content = format!("next {name}");
            (
                name.to_string(),
                CommitPayload {
                    sha256: sha256(content.as_bytes()),
                    content,
                },
            )
        })
        .collect();
        PendingCommit {
            schema_version: 1,
            previous_checkpoint_sha256: None,
            payloads,
        }
    }

    #[test]
    fn infeasible_to_feasible_publication_replaces_the_bootstrap_policy_name() {
        let root = temp_output("transition");
        fs::write(root.join("search-policy.json"), "bootstrap").unwrap();
        let pending = pending_with("safe-policy.json");
        // Interrupt right after the certified policy is written; replay must finish.
        let interrupted = publish_commit(&root, &pending, |name| {
            if name == "safe-policy.json" {
                Err("injected interruption".into())
            } else {
                Ok(())
            }
        });
        assert!(interrupted.is_err());
        publish_commit(&root, &pending, |_| Ok(())).unwrap();
        assert!(root.join("safe-policy.json").exists());
        assert!(!root.join("search-policy.json").exists());
        reject_coexisting_policy_artifacts(&root).unwrap();
        // The reverse (legacy) direction keeps its single-name guarantee.
        let pending = pending_with("search-policy.json");
        publish_commit(&root, &pending, |_| Ok(())).unwrap();
        assert!(root.join("search-policy.json").exists());
        assert!(!root.join("safe-policy.json").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn coexisting_policy_artifacts_are_rejected_and_single_names_accepted() {
        let root = temp_output("coexist");
        reject_coexisting_policy_artifacts(&root).unwrap();
        fs::write(root.join("safe-policy.json"), "safe").unwrap();
        reject_coexisting_policy_artifacts(&root).unwrap();
        fs::write(root.join("search-policy.json"), "stale").unwrap();
        let error = reject_coexisting_policy_artifacts(&root).unwrap_err();
        assert!(error.contains("coexist"));
        fs::remove_file(root.join("safe-policy.json")).unwrap();
        reject_coexisting_policy_artifacts(&root).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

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
    #[test]
    fn bootstrap_reference_guard_preserves_each_case_without_certifying_partial_goals() {
        let mut reference = vec![row(1, 100), row(4, 100), row(6, 100)];
        reference[1].violations = vec!["requested_goal_failed".into()];
        reference[2].violations = vec!["requested_goal_failed".into()];

        let mut extra_casualty = reference.clone();
        extra_casualty[1].losses += 1;
        extra_casualty[1].violations.clear();
        assert!(!bootstrap_preserves_reference(&extra_casualty, &reference));
        assert!(bootstrap_candidate_eligible(
            &extra_casualty,
            &reference,
            false
        ));

        let mut regresses_qualified_goal = reference.clone();
        regresses_qualified_goal[0].violations =
            vec!["missing_or_invalid_first_success_clock".into()];
        regresses_qualified_goal[1].violations.clear();
        regresses_qualified_goal[2].violations.clear();
        assert_eq!(
            regresses_qualified_goal
                .iter()
                .filter(|row| !row.violations.is_empty())
                .count(),
            1
        );
        assert!(!bootstrap_preserves_reference(
            &regresses_qualified_goal,
            &reference
        ));

        let mut partial_improvement = reference.clone();
        partial_improvement[1].losses = 2;
        partial_improvement[1].violations = vec!["requested_goal_failed".into()];
        assert!(bootstrap_preserves_reference(
            &partial_improvement,
            &reference
        ));

        let mut unqualified_stays_failed = reference.clone();
        unqualified_stays_failed[1].violations = vec!["missing_outcome".into()];
        assert!(!bootstrap_preserves_reference(
            &unqualified_stays_failed,
            &reference
        ));

        for forbidden in ["rejected_actions", "actor_referee_disagreements"] {
            let mut candidate = reference.clone();
            candidate[1].violations.push(forbidden.into());
            assert!(!bootstrap_preserves_reference(&candidate, &reference));
        }

        assert!(bootstrap_preserves_reference(&[], &[]));
        let feasible = vec![row(0, 40), row(0, 50), row(0, 60)];
        let feasible_reference = vec![row(1, 100), row(2, 100), row(3, 100)];
        assert!(bootstrap_preserves_reference(
            &feasible,
            &feasible_reference
        ));
        let no_proposals: [&[CaseObservation]; 0] = [];
        assert_eq!(bootstrap_guarded_count(no_proposals, &reference, true), 0);
        let eligible_population = [feasible.as_slice(), feasible.as_slice()];
        assert_eq!(
            bootstrap_guarded_count(eligible_population, &reference, true),
            2
        );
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
    fn aggregate_loss_cap_allows_trades_within_tolerance_but_not_gate_failures() {
        let reference = vec![row(1, 100), row(2, 100)];
        // Per-case: moving a loss between cases violates; aggregate: allowed.
        let moved = [row(2, 90), row(1, 90)];
        let per_case = constraint_key(&moved, &reference).unwrap();
        assert!(!per_case.feasible());
        let aggregate = constraint_key_with(&moved, &reference, Some(0)).unwrap();
        assert!(aggregate.feasible() && aggregate.timing_ticks == 180);
        // One unit over the reference total needs a tolerance of one.
        let over = [row(2, 90), row(2, 90)];
        let strict = constraint_key_with(&over, &reference, Some(0)).unwrap();
        assert_eq!(
            (strict.excess_loss_units, strict.casualty_violating_cases),
            (1, 1)
        );
        assert!(
            constraint_key_with(&over, &reference, Some(1))
                .unwrap()
                .feasible()
        );
        // Gate failures are never forgiven by the tolerance.
        let mut failed = row(0, 0);
        failed.violations.push("goal".into());
        let key = constraint_key_with(&[failed, row(0, 0)], &reference, Some(100)).unwrap();
        assert_eq!(key.case_violations, 1);
        assert!(!key.feasible());
        // Rank order is preserved: a feasible aggregate beats an over-cap one.
        assert!(aggregate < strict);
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
        let failed = ConstraintKey {
            case_violations: 1,
            timing_ticks: 0,
            ..incumbent.clone()
        };
        assert!(improves_safe(&incumbent, &failed));
        let failed_equal = ConstraintKey {
            case_violations: 1,
            ..incumbent.clone()
        };
        assert!(improves_safe(&incumbent, &failed_equal));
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
            assert!(!improves_search(&unsafe_key, &incumbent));
        }
        assert!(!improves_search(&incumbent, &incumbent));
        assert!(improves_search(&incumbent, &failed));
        let bootstrap = ConstraintKey {
            case_violations: 2,
            timing_ticks: 0,
            ..incumbent.clone()
        };
        assert!(improves_search(&failed_equal, &bootstrap));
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
            research_only: false,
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
            search_state: None,
            last_reference_guarded_proposals: None,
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
        // A failed zero-clock Defend incumbent must yield to the first fully
        // feasible policy even when that policy's clock is larger.
        checkpoint.safe_key.case_violations = 1;
        checkpoint.safe_key.timing_ticks = 0;
        consider(&mut checkpoint, &model, &feasible, 4).unwrap();
        assert_eq!(checkpoint.safe_model, model);
        assert!(checkpoint.safe_key.feasible());
        assert_eq!(checkpoint.safe_generation, 4);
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
