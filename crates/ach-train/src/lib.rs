pub mod counterfactual;
pub mod feasible_search;
pub mod gradient;
pub mod gradient_training;
pub use feasible_search::{FeasibleSearchConfig, SearchMode};
pub mod reward;
use ach_core::{MissionKind, PlatoonPolicy, platoon_policy};
use ach_minibar::{EpisodeConfig, EpisodeMetrics, PreparedEpisode, SideOutcome};
use minibar::learn::{
    content_hash::sha256,
    es::{EsConfig, EsState, EvolutionStrategy},
};
use rayon::prelude::*;
pub use reward::{RewardComponents, RewardProfile, RewardTotals, SuccessClock, TimeBonusStatus};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

const CONFIG_VERSION: u32 = 1;
const CHECKPOINT_VERSION: u32 = 1;
const MAX_POPULATION: usize = 512;
const MAX_WORKERS: usize = 64;
const MAX_GENERATIONS: usize = 100_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrainingConfig {
    pub schema_version: u32,
    pub train: Vec<PathBuf>,
    pub development: Vec<PathBuf>,
    pub seeds: Vec<u64>,
    pub development_seeds: Vec<u64>,
    pub side: usize,
    pub generations: usize,
    pub population: usize,
    pub workers: usize,
    pub seed: u64,
    pub sigma: f32,
    pub learning_rate: f32,
    pub hidden: usize,
    /// Optional actor used as the initial ES center; relative to the config file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_policy: Option<PathBuf>,
    /// Reward contract; `legacy` is the frozen default and is omitted from
    /// serialized configs so existing fingerprints and checkpoints are stable.
    #[serde(skip_serializing_if = "RewardProfile::is_legacy")]
    pub reward_profile: RewardProfile,
    /// Safe-tempo only. Start from an initial policy that fails some case gates; the
    /// lexicographic key then ranks violation reduction first and the safe incumbent
    /// stays the reference until a fully feasible candidate appears. Default false and
    /// omitted when false, so existing configs and fingerprints are unchanged.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub allow_infeasible_reference: bool,
    /// Safe-tempo only. Omitted to retain legacy config fingerprints and ES behavior.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safe_search: Option<FeasibleSearchConfig>,
    /// Safe-tempo only. `None` keeps the frozen per-case loss caps. `Some(tolerance)`
    /// replaces them with one aggregate cap: total losses may exceed the reference
    /// total by at most `tolerance` units. Goal, actor, clock and error gates stay
    /// per-case. Omitted when `None` so existing configs and fingerprints are unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregate_loss_cap: Option<u64>,
    /// Safe-tempo only. Per-scenario seeds replace the partition's seed list.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "unique_seed_overrides"
    )]
    pub scenario_seed_overrides: BTreeMap<PathBuf, Vec<u64>>,
}

impl Default for TrainingConfig {
    fn default() -> Self {
        Self {
            schema_version: CONFIG_VERSION,
            train: Vec::new(),
            development: Vec::new(),
            seeds: vec![7],
            development_seeds: vec![7],
            side: 0,
            generations: 32,
            population: 32,
            workers: 8,
            seed: 1,
            sigma: 0.1,
            learning_rate: 0.03,
            hidden: 0,
            initial_policy: None,
            reward_profile: RewardProfile::Legacy,
            allow_infeasible_reference: false,
            safe_search: None,
            aggregate_loss_cap: None,
            scenario_seed_overrides: BTreeMap::new(),
        }
    }
}

impl TrainingConfig {
    pub fn validate_shape(&self) -> Result<(), String> {
        if let Some(search) = &self.safe_search {
            search.validate()?;
        }
        if self.schema_version != CONFIG_VERSION {
            return Err(format!(
                "unsupported training config schema {}",
                self.schema_version
            ));
        }
        if self.train.is_empty() || self.development.is_empty() {
            return Err("train and development each need at least one scenario".into());
        }
        if self.seeds.is_empty() || self.development_seeds.is_empty() {
            return Err("train and development seed lists must be nonempty".into());
        }
        if self.side > 1 {
            return Err("side must be 0 or 1".into());
        }
        if self.generations == 0 || self.generations > MAX_GENERATIONS {
            return Err(format!(
                "generations must be between 1 and {MAX_GENERATIONS}"
            ));
        }
        if self.population < 2
            || self.population > MAX_POPULATION
            || !self.population.is_multiple_of(2)
        {
            return Err(format!(
                "population must be even and between 2 and {MAX_POPULATION}"
            ));
        }
        if self.workers == 0 || self.workers > MAX_WORKERS {
            return Err(format!("workers must be between 1 and {MAX_WORKERS}"));
        }
        if self.hidden > 256
            || !self.sigma.is_finite()
            || self.sigma <= 0.0
            || !self.learning_rate.is_finite()
            || self.learning_rate <= 0.0
        {
            return Err(
                "hidden must be 0..=256 and sigma/learning_rate must be finite and positive".into(),
            );
        }
        let train: BTreeSet<_> = self.train.iter().map(|p| normalize_lexical(p)).collect();
        let development: BTreeSet<_> = self
            .development
            .iter()
            .map(|p| normalize_lexical(p))
            .collect();
        if train.len() != self.train.len() || development.len() != self.development.len() {
            return Err("duplicate train or development scenario path".into());
        }
        if !train.is_disjoint(&development) {
            return Err("train and development scenarios must not overlap".into());
        }
        if has_duplicates(&self.seeds) || has_duplicates(&self.development_seeds) {
            return Err("seed lists must not contain duplicates".into());
        }
        let mut override_paths = BTreeSet::new();
        for (path, seeds) in &self.scenario_seed_overrides {
            let normalized = normalize_lexical(path);
            if !override_paths.insert(normalized.clone()) {
                return Err("duplicate normalized scenario seed override path".into());
            }
            if !train.contains(&normalized) && !development.contains(&normalized) {
                return Err(format!(
                    "scenario seed override is outside configured partitions: {}",
                    path.display()
                ));
            }
            if seeds.is_empty() || has_duplicates(seeds) {
                return Err("scenario seed override lists must be nonempty and unique".into());
            }
        }
        Ok(())
    }

    fn es_config(&self) -> EsConfig {
        EsConfig {
            population: self.population,
            sigma: self.sigma,
            learning_rate: self.learning_rate,
            seed: self.seed,
            ..EsConfig::default()
        }
    }
}

fn has_duplicates<T: Ord + Copy>(values: &[T]) -> bool {
    values.iter().copied().collect::<BTreeSet<_>>().len() != values.len()
}

fn unique_seed_overrides<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<PathBuf, Vec<u64>>, D::Error> {
    struct Overrides;
    impl<'de> serde::de::Visitor<'de> for Overrides {
        type Value = BTreeMap<PathBuf, Vec<u64>>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique scenario seed override paths")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut entries = BTreeMap::new();
            while let Some((path, seeds)) = map.next_entry::<PathBuf, Vec<u64>>()? {
                if entries.insert(path, seeds).is_some() {
                    return Err(serde::de::Error::custom(
                        "duplicate scenario seed override path",
                    ));
                }
            }
            Ok(entries)
        }
    }
    deserializer.deserialize_map(Overrides)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                result.pop();
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EvaluationStats {
    pub score: f64,
    /// Episodes satisfying the requested mission and any primary survival gate.
    pub successes: usize,
    pub raw_final_successes: usize,
    pub episodes: usize,
    pub native_ticks: u64,
    pub actions: u64,
    pub losses: u64,
    pub rejected_actions: u64,
    pub invalid_episodes: usize,
    pub protected_target_health_sum: f64,
    pub protected_target_observations: usize,
    #[serde(default)]
    pub raid_target_damage_sum: f64,
    #[serde(default)]
    pub raid_target_observations: usize,
    pub requested_missions: std::collections::BTreeMap<String, usize>,
    pub final_missions: std::collections::BTreeMap<String, usize>,
    /// Named reward component sums; present only for non-Legacy profiles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reward_components: Option<RewardTotals>,
}

pub fn score_outcome(
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
    actions: usize,
) -> f64 {
    let initial = initial_combat.max(1) as f64;
    let surviving_fraction = (outcome.surviving_units as f64 / initial).clamp(0.0, 1.0);
    let primary = if goal_qualified(outcome, requested_mission, initial_combat) {
        1000.0
    } else {
        0.0
    };
    let asset_health = outcome
        .protected_target_health_fraction
        .unwrap_or(0.0)
        .clamp(0.0, 1.0) as f64;
    let survival_reward = 12.0 * surviving_fraction;
    let asset_reward = 8.0 * asset_health;
    let raid_reward = raid_progress_reward(
        requested_mission,
        outcome.mission,
        outcome.raid_target_damage_fraction,
    );
    let action_penalty = (actions as f64 / 250.0).min(3.0);
    primary + survival_reward + asset_reward + raid_reward - action_penalty
}

fn goal_qualified(
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
) -> bool {
    outcome.success
        && outcome.mission == requested_mission
        && (requested_mission != MissionKind::Withdraw
            || outcome.surviving_units.saturating_mul(4) >= initial_combat.saturating_mul(3))
}

fn raid_progress_reward(
    requested: MissionKind,
    final_mission: MissionKind,
    damage: Option<f32>,
) -> f64 {
    if requested != MissionKind::Raid || final_mission != MissionKind::Raid {
        return 0.0;
    }
    20.0 * f64::from(
        damage
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0),
    )
}

#[derive(Clone)]
struct ScenarioCase {
    source: PathBuf,
    config: EpisodeConfig,
    prepared: Arc<PreparedEpisode>,
    initial_combat: usize,
}

impl ScenarioCase {
    /// The single reward function for every consumer: ES and PPO training
    /// episodes, greedy train/development evaluation and scripted baselines.
    fn reward(
        &self,
        profile: RewardProfile,
        side: usize,
        outcome: &SideOutcome,
        actions: usize,
        objective_success_ticks: &[Option<u64>; 2],
        episode_ticks: u64,
    ) -> RewardComponents {
        let bot = &self.config.bots[side];
        let clock = SuccessClock {
            success_tick: objective_success_ticks[side],
            issue_tick: reward::ISSUE_TICK,
            deadline: bot.deadline.0,
            expires: bot.expires.0,
            episode_ticks,
        };
        reward::score_components(
            profile,
            outcome,
            bot.mission,
            self.initial_combat,
            actions,
            Some(&clock),
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BaselineResult {
    policy: String,
    stats: EvaluationStats,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Checkpoint {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    research_only: bool,
    build_identity: serde_json::Value,
    config: TrainingConfig,
    bundle_fingerprint: String,
    bundle_inputs: Vec<BundleInput>,
    es: EsState,
    best_model: ach_core::policy::DensePolicy,
    best_development_score: f64,
    best_generation: u64,
    best_train_score: f64,
    completed_episodes: u64,
    native_ticks: u64,
    baselines: Vec<BaselineResult>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct BundleInput {
    role: String,
    path: PathBuf,
    sha256: String,
}

#[derive(Clone, Debug, Serialize)]
struct GenerationRecord {
    generation: u64,
    total_generations: usize,
    train_episodes: u64,
    development_episodes: u64,
    total_episodes: u64,
    native_ticks: u64,
    candidate_rejected_actions: u64,
    invalid_candidates: usize,
    episodes_per_second: f64,
    eta_seconds: f64,
    train_success_rate: f64,
    center_development_score: f64,
    center_development_success_rate: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    center_development_reward_components: Option<serde_json::Value>,
    best_candidate_development_score: f64,
    best_candidate_development_success_rate: f64,
    best_baseline_score: f64,
    best_baseline_policy: String,
    incumbent_changed: bool,
    best_generation: u64,
}

pub fn run_new(
    _config_path: &Path,
    _output: &Path,
    _generations_override: Option<usize>,
) -> Result<(), String> {
    Err("ES starts require explicit research-only opt-in; mission-effect qualification is unavailable".into())
}

/// Start an explicitly unqualified research experiment.
pub fn run_new_research(
    config_path: &Path,
    output: &Path,
    generations_override: Option<usize>,
) -> Result<(), String> {
    if output.exists() {
        return Err(format!(
            "refusing to overwrite existing output directory {}",
            output.display()
        ));
    }
    let raw = fs::read(config_path).map_err(display_err)?;
    let mut config: TrainingConfig = serde_json::from_slice(&raw).map_err(display_err)?;
    if let Some(n) = generations_override {
        config.generations = n;
    }
    config.validate_shape()?;
    if config.safe_search.is_some() {
        return Err("safe_search requires --safe-tempo-config".into());
    }
    if !config.scenario_seed_overrides.is_empty() {
        return Err("scenario_seed_overrides requires --safe-tempo-config".into());
    }
    let config_dir = config_path
        .canonicalize()
        .map_err(display_err)?
        .parent()
        .ok_or("config has no parent directory")?
        .to_owned();
    resolve_config_paths(&mut config, &config_dir)?;
    let fingerprint = bundle_fingerprint(&config)?;
    let bundle_inputs = bundle_inputs(&config)?;
    let train = prepare_cases(&config.train, config.side)?;
    let development = prepare_cases(&config.development, config.side)?;
    validate_resolved_partitions(&train, &development)?;
    let model = initial_model(&config)?;
    let es = EvolutionStrategy::new(model.parameters.clone(), config.es_config())
        .map_err(display_err)?;
    fs::create_dir(output).map_err(display_err)?;
    let pool = worker_pool(config.workers)?;
    let mut checkpoint = Checkpoint {
        schema_version: CHECKPOINT_VERSION,
        research_only: true,
        build_identity: build_identity(),
        config,
        bundle_fingerprint: fingerprint,
        bundle_inputs,
        es: es.state(),
        best_model: model,
        best_development_score: f64::NEG_INFINITY,
        best_generation: 0,
        best_train_score: f64::NEG_INFINITY,
        completed_episodes: 0,
        native_ticks: 0,
        baselines: Vec::new(),
    };
    checkpoint.baselines = evaluate_baselines(&development, &checkpoint.config)?;
    let center = model_with_weights(&checkpoint.best_model, &checkpoint.es.theta)?;
    let center_train = evaluate_cases(
        &train,
        &checkpoint.config,
        &center,
        &checkpoint.config.seeds,
    )?;
    let center_dev = evaluate_cases(
        &development,
        &checkpoint.config,
        &center,
        &checkpoint.config.development_seeds,
    )?;
    checkpoint.best_development_score = center_dev.score;
    checkpoint.best_train_score = center_train.score;
    checkpoint.completed_episodes = checkpoint
        .baselines
        .iter()
        .map(|b| b.stats.episodes as u64)
        .sum::<u64>()
        + center_train.episodes as u64
        + center_dev.episodes as u64;
    checkpoint.native_ticks = checkpoint
        .baselines
        .iter()
        .map(|b| b.stats.native_ticks)
        .sum::<u64>()
        + center_train.native_ticks
        + center_dev.native_ticks;
    save_policy(output, &checkpoint.best_model, checkpoint.research_only)?;
    save_checkpoint(output, &checkpoint)?;
    write_report(output, &checkpoint)?;
    let target = checkpoint.config.generations;
    train_loop(output, &mut checkpoint, train, development, pool, target)
}

pub fn resume_run(run_dir: &Path, additional_generations: usize) -> Result<(), String> {
    if additional_generations == 0 || additional_generations > MAX_GENERATIONS {
        return Err(format!(
            "additional generations must be 1..={MAX_GENERATIONS}"
        ));
    }
    let checkpoint_path = run_dir.join("checkpoint.json");
    let bytes = fs::read(&checkpoint_path).map_err(display_err)?;
    let mut checkpoint: Checkpoint = serde_json::from_slice(&bytes).map_err(display_err)?;
    if checkpoint.schema_version != CHECKPOINT_VERSION {
        return Err(format!(
            "unsupported checkpoint schema {}",
            checkpoint.schema_version
        ));
    }
    if checkpoint.build_identity != build_identity() {
        return Err("runtime or MiniBAR source bundle changed; start a new experiment rather than resume different mechanics".into());
    }
    checkpoint.config.validate_shape()?;
    if bundle_fingerprint(&checkpoint.config)? != checkpoint.bundle_fingerprint {
        return Err("scenario bundle or optimizer config changed since checkpoint".into());
    }
    if bundle_inputs(&checkpoint.config)? != checkpoint.bundle_inputs {
        return Err("checkpoint bundle input manifest does not match current files".into());
    }
    let es = EvolutionStrategy::from_state(checkpoint.es.clone()).map_err(display_err)?;
    if es.state().config != checkpoint.config.es_config() {
        return Err("ES checkpoint controls do not match training config".into());
    }
    platoon_policy::validate_model(&checkpoint.best_model).map_err(display_err)?;
    let train = prepare_cases(&checkpoint.config.train, checkpoint.config.side)?;
    let development = prepare_cases(&checkpoint.config.development, checkpoint.config.side)?;
    validate_resolved_partitions(&train, &development)?;
    let pool = worker_pool(checkpoint.config.workers)?;
    let target = es
        .generation()
        .checked_add(additional_generations as u64)
        .ok_or("generation overflow")?;
    if target > MAX_GENERATIONS as u64 {
        return Err("total generations exceed configured safety limit".into());
    }
    checkpoint.config.generations = target as usize;
    train_loop(
        run_dir,
        &mut checkpoint,
        train,
        development,
        pool,
        target as usize,
    )
}

fn initial_model(config: &TrainingConfig) -> Result<ach_core::policy::DensePolicy, String> {
    let model = if let Some(path) = &config.initial_policy {
        ach_core::policy::DensePolicy::from_json(&fs::read_to_string(path).map_err(display_err)?)
            .map_err(display_err)?
    } else {
        platoon_policy::new_model(config.hidden).map_err(display_err)?
    };
    platoon_policy::validate_model(&model).map_err(display_err)?;
    if model.hidden != config.hidden {
        return Err("initial policy architecture does not match configured hidden size".into());
    }
    Ok(model)
}

fn worker_pool(workers: usize) -> Result<rayon::ThreadPool, String> {
    rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .thread_name(|n| format!("ach-train-{n}"))
        .build()
        .map_err(display_err)
}

fn train_loop(
    output: &Path,
    checkpoint: &mut Checkpoint,
    train: Vec<ScenarioCase>,
    development: Vec<ScenarioCase>,
    pool: rayon::ThreadPool,
    target_generation: usize,
) -> Result<(), String> {
    let campaign_start = Instant::now();
    let run_start_episodes = checkpoint.completed_episodes;
    let baseline_best = checkpoint
        .baselines
        .iter()
        .map(|x| x.stats.score)
        .fold(f64::NEG_INFINITY, f64::max);
    let baseline_name = checkpoint
        .baselines
        .iter()
        .max_by(|a, b| a.stats.score.total_cmp(&b.stats.score))
        .map(|baseline| baseline.policy.clone())
        .unwrap_or_else(|| "none".into());
    let total_generations = target_generation;
    let mut es = EvolutionStrategy::from_state(checkpoint.es.clone()).map_err(display_err)?;
    while es.generation() < target_generation as u64 {
        let generation_start = Instant::now();
        let candidates = es.ask();
        let evaluations: Vec<Result<EvaluationStats, String>> = pool.install(|| {
            candidates
                .par_iter()
                .map(|weights| {
                    let model = model_with_weights(&checkpoint.best_model, weights)?;
                    evaluate_cases(&train, &checkpoint.config, &model, &checkpoint.config.seeds)
                })
                .collect()
        });
        let mut scores = Vec::with_capacity(evaluations.len());
        let mut candidate_stats = Vec::with_capacity(evaluations.len());
        for evaluation in evaluations {
            let stats = evaluation?;
            scores.push(stats.score);
            candidate_stats.push(stats);
        }
        let train_winner = (0..scores.len())
            .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))
            .ok_or("empty ES population")?;
        let generation_train = candidate_stats[train_winner].clone();
        es.tell(&scores).map_err(display_err)?;
        let center_model = model_with_weights(&checkpoint.best_model, es.theta())?;
        let center_dev = evaluate_cases(
            &development,
            &checkpoint.config,
            &center_model,
            &checkpoint.config.development_seeds,
        )?;
        let winner_model = model_with_weights(&checkpoint.best_model, &candidates[train_winner])?;
        let winner_dev = evaluate_cases(
            &development,
            &checkpoint.config,
            &winner_model,
            &checkpoint.config.development_seeds,
        )?;
        let center_train = evaluate_cases(
            &train,
            &checkpoint.config,
            &center_model,
            &checkpoint.config.seeds,
        )?;
        let choose_winner = winner_dev.score > center_dev.score
            || (winner_dev.score == center_dev.score
                && generation_train.score > center_train.score);
        let (candidate_model, candidate_dev, candidate_train) = if choose_winner {
            (winner_model, winner_dev.clone(), generation_train.score)
        } else {
            (center_model.clone(), center_dev.clone(), center_train.score)
        };
        let incumbent_changed = candidate_dev.score > checkpoint.best_development_score
            || (candidate_dev.score == checkpoint.best_development_score
                && candidate_train > checkpoint.best_train_score);
        if incumbent_changed {
            checkpoint.best_development_score = candidate_dev.score;
            checkpoint.best_train_score = candidate_train;
            checkpoint.best_generation = es.generation();
            checkpoint.best_model = candidate_model;
        }
        checkpoint.completed_episodes +=
            (candidate_stats.len() * train.len() * checkpoint.config.seeds.len()) as u64
                + (train.len() * checkpoint.config.seeds.len()) as u64
                + (development.len() * checkpoint.config.development_seeds.len() * 2) as u64;
        checkpoint.native_ticks += candidate_stats.iter().map(|s| s.native_ticks).sum::<u64>()
            + center_train.native_ticks
            + center_dev.native_ticks
            + winner_dev.native_ticks;
        checkpoint.es = es.state();
        let elapsed = campaign_start.elapsed().as_secs_f64().max(0.001);
        let per_second = checkpoint
            .completed_episodes
            .saturating_sub(run_start_episodes) as f64
            / elapsed;
        let remaining = (total_generations as u64).saturating_sub(es.generation()) as f64;
        let gen_seconds = generation_start.elapsed().as_secs_f64();
        let record = GenerationRecord {
            generation: es.generation(),
            total_generations,
            train_episodes: ((candidate_stats.len() + 1)
                * train.len()
                * checkpoint.config.seeds.len()) as u64,
            development_episodes: (development.len()
                * checkpoint.config.development_seeds.len()
                * 2) as u64,
            total_episodes: checkpoint.completed_episodes,
            native_ticks: checkpoint.native_ticks,
            candidate_rejected_actions: candidate_stats.iter().map(|s| s.rejected_actions).sum(),
            invalid_candidates: candidate_stats
                .iter()
                .filter(|s| s.invalid_episodes > 0)
                .count(),
            episodes_per_second: per_second,
            eta_seconds: remaining * gen_seconds,
            train_success_rate: candidate_stats.iter().map(|s| s.successes).sum::<usize>() as f64
                / candidate_stats
                    .iter()
                    .map(|s| s.episodes)
                    .sum::<usize>()
                    .max(1) as f64,
            center_development_score: center_dev.score,
            center_development_success_rate: center_dev.successes as f64
                / center_dev.episodes.max(1) as f64,
            center_development_reward_components: center_dev
                .reward_components
                .as_ref()
                .map(RewardTotals::means),
            best_candidate_development_score: winner_dev.score,
            best_candidate_development_success_rate: winner_dev.successes as f64
                / winner_dev.episodes.max(1) as f64,
            best_baseline_score: baseline_best,
            best_baseline_policy: baseline_name.clone(),
            incumbent_changed,
            best_generation: checkpoint.best_generation,
        };
        append_history(output, &record)?;
        save_policy(output, &checkpoint.best_model, checkpoint.research_only)?;
        save_checkpoint(output, checkpoint)?;
        write_report(output, checkpoint)?;
        println!(
            "gen {}/{} train {:.1}% dev {:.1}%/{:.2} candidate {:.1}%/{:.2} best {:.2}; baseline {} {:.2} | {} episodes, {} ticks, {:.1}/s, ETA {:.0}s, rejects {} ({} invalid){}",
            record.generation,
            record.total_generations,
            record.train_success_rate * 100.0,
            record.center_development_success_rate * 100.0,
            record.center_development_score,
            record.best_candidate_development_success_rate * 100.0,
            record.best_candidate_development_score,
            checkpoint.best_development_score,
            record.best_baseline_policy,
            record.best_baseline_score,
            record.total_episodes,
            record.native_ticks,
            record.episodes_per_second,
            record.eta_seconds,
            record.candidate_rejected_actions,
            record.invalid_candidates,
            if record.incumbent_changed {
                " | incumbent updated"
            } else {
                ""
            }
        );
    }
    Ok(())
}

fn model_with_weights(
    template: &ach_core::policy::DensePolicy,
    weights: &[f32],
) -> Result<ach_core::policy::DensePolicy, String> {
    platoon_policy::validate_model(template).map_err(display_err)?;
    let mut model = template.clone();
    if weights.len() != model.parameters.len() || weights.iter().any(|x| !x.is_finite()) {
        return Err("candidate parameter dimensions or values are invalid".into());
    }
    model.parameters.copy_from_slice(weights);
    platoon_policy::validate_model(&model).map_err(display_err)?;
    Ok(model)
}

fn evaluate_cases(
    cases: &[ScenarioCase],
    config: &TrainingConfig,
    model: &ach_core::policy::DensePolicy,
    seeds: &[u64],
) -> Result<EvaluationStats, String> {
    let mut stats = EvaluationStats::default();
    for case in cases {
        for &seed in seeds {
            let mut episode = case.config.clone();
            episode.seed = seed;
            episode.bots[config.side].platoon_policy = PlatoonPolicy::Learned;
            episode.bots[config.side].platoon_model = Some(model.clone());
            let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
            accumulate(
                &mut stats,
                &metrics,
                config.side,
                case,
                config.reward_profile,
            );
        }
    }
    finish_stats(&mut stats);
    Ok(stats)
}

fn accumulate(
    stats: &mut EvaluationStats,
    metrics: &EpisodeMetrics,
    side: usize,
    case: &ScenarioCase,
    profile: RewardProfile,
) {
    let requested_mission = case.config.bots[side].mission;
    let initial_combat = case.initial_combat;
    stats.episodes += 1;
    stats.native_ticks += metrics.summary.ticks;
    stats.actions += metrics.summary.issued_actions as u64;
    stats.rejected_actions += metrics.summary.rejected as u64;
    if metrics.summary.rejected > 0 {
        stats.invalid_episodes += 1;
    }
    if let Some(outcome) = metrics
        .summary
        .outcomes
        .iter()
        .find(|o| o.side as usize == side)
    {
        *stats
            .requested_missions
            .entry(format!("{requested_mission:?}").to_lowercase())
            .or_default() += 1;
        *stats
            .final_missions
            .entry(format!("{:?}", outcome.mission).to_lowercase())
            .or_default() += 1;
        stats.raw_final_successes += usize::from(outcome.success);
        stats.successes += usize::from(reward::goal_qualified_for(
            profile,
            outcome,
            requested_mission,
            initial_combat,
        ));
        stats.losses += outcome.losses as u64;
        if let Some(health) = outcome.protected_target_health_fraction {
            stats.protected_target_health_sum += health as f64;
            stats.protected_target_observations += 1;
        }
        if let Some(damage) = outcome.raid_target_damage_fraction {
            stats.raid_target_damage_sum += f64::from(damage);
            stats.raid_target_observations += 1;
        }
        let components = case.reward(
            profile,
            side,
            outcome,
            metrics.summary.actions_for_reward(side, profile.uses_side_action_count()).expect("live episode has action counts"),
            &metrics.objective_success_ticks,
            metrics.summary.ticks,
        );
        stats.score += components.total;
        if !profile.is_legacy() {
            stats
                .reward_components
                .get_or_insert_with(RewardTotals::default)
                .add(&components);
        }
    }
}

fn finish_stats(stats: &mut EvaluationStats) {
    if stats.invalid_episodes > 0 {
        stats.score = -1_000_000.0 - stats.invalid_episodes as f64;
    } else if stats.episodes > 0 {
        stats.score /= stats.episodes as f64;
    }
}

fn evaluate_baselines(
    cases: &[ScenarioCase],
    config: &TrainingConfig,
) -> Result<Vec<BaselineResult>, String> {
    let policies = [
        ("legacy", PlatoonPolicy::Legacy),
        ("coordinated", PlatoonPolicy::Coordinated),
        ("direct", PlatoonPolicy::Direct),
        ("screen", PlatoonPolicy::Screen),
        ("pincer", PlatoonPolicy::Pincer),
        ("regroup", PlatoonPolicy::Regroup),
    ];
    let mut results = Vec::new();
    for (name, policy) in policies {
        let mut stats = EvaluationStats::default();
        for case in cases {
            for &seed in &config.development_seeds {
                let mut episode = case.config.clone();
                episode.seed = seed;
                episode.bots[config.side].platoon_policy = policy;
                episode.bots[config.side].platoon_model = None;
                let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
                accumulate(
                    &mut stats,
                    &metrics,
                    config.side,
                    case,
                    config.reward_profile,
                );
            }
        }
        finish_stats(&mut stats);
        results.push(BaselineResult {
            policy: name.into(),
            stats,
        });
    }
    Ok(results)
}

fn prepare_cases(paths: &[PathBuf], side: usize) -> Result<Vec<ScenarioCase>, String> {
    paths
        .iter()
        .map(|path| {
            let source = path.canonicalize().map_err(display_err)?;
            let bytes = fs::read(&source).map_err(display_err)?;
            let mut config: EpisodeConfig = serde_json::from_slice(&bytes).map_err(display_err)?;
            if config.teams.iter().any(Option::is_some) {return Err(format!("scenario {} uses team mode, unsupported by current platoon training",source.display()));}
            if config.bots.iter().any(|bot| {
                bot.policy_sampling.is_some() || bot.policy_teacher_rollout || bot.policy_trace
            }) {
                return Err(format!(
                    "scenario {} contains training-only bot fields; sampling, teacher rollout and trace collection are controlled by the trainer",
                    source.display()
                ));
            }
            let parent = source.parent().ok_or("scenario has no parent directory")?;
            if let Some(path) = config.map_path.as_mut() {
                resolve_path(path, parent);
            }
            if let Some(path) = config.catalog_path.as_mut() {
                resolve_path(path, parent);
            }
            let prepared = Arc::new(PreparedEpisode::new(&config).map_err(display_err)?);
            let initial_combat = prepared
                .initial_combat_count(&config, side as u8)
                .map_err(display_err)?;
            if initial_combat == 0 {
                return Err(format!(
                    "scenario {} has no combat spawns",
                    source.display()
                ));
            }
            Ok(ScenarioCase {
                source,
                config,
                prepared,
                initial_combat,
            })
        })
        .collect()
}

fn validate_resolved_partitions(
    train: &[ScenarioCase],
    dev: &[ScenarioCase],
) -> Result<(), String> {
    let train_paths: Vec<_> = train
        .iter()
        .map(|c| c.source.to_string_lossy().to_lowercase())
        .collect();
    let dev_paths: Vec<_> = dev
        .iter()
        .map(|c| c.source.to_string_lossy().to_lowercase())
        .collect();
    let train_set: BTreeSet<_> = train_paths.iter().collect();
    let dev_set: BTreeSet<_> = dev_paths.iter().collect();
    if train_set.len() != train_paths.len() || dev_set.len() != dev_paths.len() {
        return Err("duplicate canonical scenario path in train or development".into());
    }
    if !train_set.is_disjoint(&dev_set) {
        return Err("train and development resolve to overlapping scenario files".into());
    }
    Ok(())
}

fn resolve_config_paths(config: &mut TrainingConfig, base: &Path) -> Result<(), String> {
    for path in config
        .train
        .iter_mut()
        .chain(&mut config.development)
        .chain(config.initial_policy.iter_mut())
    {
        resolve_path(path, base);
    }
    if !config.scenario_seed_overrides.is_empty() {
        // Existing runs keep their original path serialization. Override runs
        // use the exact same canonical identities as prepared ScenarioCase rows.
        for path in config.train.iter_mut().chain(&mut config.development) {
            *path = normalize_lexical(path)
                .canonicalize()
                .map_err(display_err)?;
        }
        let mut overrides = BTreeMap::new();
        let mut canonical_paths = BTreeSet::new();
        for (mut path, seeds) in std::mem::take(&mut config.scenario_seed_overrides) {
            resolve_path(&mut path, base);
            let canonical = normalize_lexical(&path)
                .canonicalize()
                .map_err(display_err)?;
            if !canonical_paths.insert(canonical.to_string_lossy().to_lowercase()) {
                return Err("duplicate canonical scenario seed override path".into());
            }
            overrides.insert(canonical, seeds);
        }
        config.scenario_seed_overrides = overrides;
        config.validate_shape()?;
    }
    Ok(())
}

fn resolve_path(path: &mut PathBuf, base: &Path) {
    if path.is_relative() {
        *path = base.join(&*path);
    }
}

fn bundle_fingerprint(config: &TrainingConfig) -> Result<String, String> {
    config.validate_shape()?;
    let mut input = Vec::new();
    push_blob(
        &mut input,
        &serde_json::to_vec(&build_identity()).map_err(display_err)?,
    );
    let mut semantic = config.clone();
    semantic.generations = 0; // Additional resume generations do not alter experiment inputs.
    input.extend_from_slice(&serde_json::to_vec(&semantic).map_err(display_err)?);
    for path in config.train.iter().chain(&config.development) {
        let canonical = path.canonicalize().map_err(display_err)?;
        let bytes = fs::read(&canonical).map_err(display_err)?;
        push_blob(&mut input, canonical.to_string_lossy().as_bytes());
        push_blob(&mut input, &bytes);
        let episode: EpisodeConfig = serde_json::from_slice(&bytes).map_err(display_err)?;
        let parent = canonical
            .parent()
            .ok_or("scenario has no parent directory")?;
        for external in episode
            .map_path
            .as_ref()
            .map(|p| resolve_external(p, parent))
            .into_iter()
            .chain(
                episode
                    .catalog_path
                    .as_ref()
                    .map(|p| resolve_external(p, parent)),
            )
        {
            let canonical_external = external.canonicalize().map_err(display_err)?;
            push_blob(&mut input, canonical_external.to_string_lossy().as_bytes());
            push_blob(
                &mut input,
                &fs::read(canonical_external).map_err(display_err)?,
            );
        }
    }
    if let Some(path) = &config.initial_policy {
        let canonical = path.canonicalize().map_err(display_err)?;
        push_blob(&mut input, canonical.to_string_lossy().as_bytes());
        push_blob(&mut input, &fs::read(&canonical).map_err(display_err)?);
    }
    Ok(sha256(&input))
}

fn bundle_inputs(config: &TrainingConfig) -> Result<Vec<BundleInput>, String> {
    let mut inputs = Vec::new();
    for path in &config.train {
        add_bundle_inputs(&mut inputs, path, "train")?;
    }
    for path in &config.development {
        add_bundle_inputs(&mut inputs, path, "development")?;
    }
    if let Some(path) = &config.initial_policy {
        let canonical = path.canonicalize().map_err(display_err)?;
        inputs.push(BundleInput {
            role: "initial_policy".into(),
            sha256: sha256(&fs::read(&canonical).map_err(display_err)?),
            path: canonical,
        });
    }
    Ok(inputs)
}

fn add_bundle_inputs(
    inputs: &mut Vec<BundleInput>,
    scenario: &Path,
    role: &str,
) -> Result<(), String> {
    let canonical = scenario.canonicalize().map_err(display_err)?;
    let bytes = fs::read(&canonical).map_err(display_err)?;
    inputs.push(BundleInput {
        role: format!("{role}_scenario"),
        path: canonical.clone(),
        sha256: sha256(&bytes),
    });
    let episode: EpisodeConfig = serde_json::from_slice(&bytes).map_err(display_err)?;
    let parent = canonical
        .parent()
        .ok_or("scenario has no parent directory")?;
    for (input_role, external) in [
        ("map", episode.map_path.as_ref()),
        ("catalog", episode.catalog_path.as_ref()),
    ] {
        if let Some(path) = external {
            let path = resolve_external(path, parent)
                .canonicalize()
                .map_err(display_err)?;
            let bytes = fs::read(&path).map_err(display_err)?;
            inputs.push(BundleInput {
                role: format!("{role}_{input_role}"),
                path,
                sha256: sha256(&bytes),
            });
        }
    }
    Ok(())
}

fn resolve_external(path: &Path, parent: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_owned()
    } else {
        parent.join(path)
    }
}

fn push_blob(target: &mut Vec<u8>, blob: &[u8]) {
    target.extend_from_slice(&(blob.len() as u64).to_le_bytes());
    target.extend_from_slice(blob);
}

fn build_identity() -> serde_json::Value {
    serde_json::json!({"ach":env!("ACH_BUILD_ACH_FINGERPRINT"),"minibar":env!("ACH_BUILD_MINIBAR_FINGERPRINT"),"algorithm":"fnv1a64-path-and-content-v1","stage":"cargo-build"})
}

fn append_history(output: &Path, row: &GenerationRecord) -> Result<(), String> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(output.join("training.jsonl"))
        .map_err(display_err)?;
    serde_json::to_writer(&mut file, row).map_err(display_err)?;
    file.write_all(b"\n").map_err(display_err)
}

fn save_policy(output: &Path, model: &ach_core::policy::DensePolicy, research_only: bool) -> Result<(), String> {
    let json = model.to_json().map_err(display_err)?;
    let filename = if research_only { "research-best-policy.json" } else { "best-policy.json" };
    atomic_write(&output.join(filename), json.as_bytes())
}

fn save_checkpoint(output: &Path, checkpoint: &Checkpoint) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(checkpoint).map_err(display_err)?;
    atomic_write(&output.join("checkpoint.json"), &json)
}

fn write_report(output: &Path, checkpoint: &Checkpoint) -> Result<(), String> {
    let mut report = serde_json::to_value(checkpoint).map_err(display_err)?;
    let object = report
        .as_object_mut()
        .ok_or("checkpoint JSON is not an object")?;
    object.remove("es");
    let best_baseline = checkpoint
        .baselines
        .iter()
        .max_by(|a, b| a.stats.score.total_cmp(&b.stats.score));
    object.insert("promotion_status".into(), serde_json::json!(if checkpoint.research_only { "research_only_unqualified" } else { "unpromoted" }));
    object.insert(
        "reward_contract".into(),
        reward::es_contract(checkpoint.config.reward_profile),
    );
    object.insert(
        "withdrawal_primary_gate".into(),
        serde_json::json!("requested withdrawal must succeed and retain at least 75 percent of initial combat-role units"),
    );
    object.insert(
        "best_scripted_baseline".into(),
        serde_json::to_value(best_baseline).map_err(display_err)?,
    );
    atomic_write(
        &output.join("report.json"),
        &serde_json::to_vec_pretty(&report).map_err(display_err)?,
    )
}

mod atomic_publication;

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_publication::write(path, bytes)
}

fn display_err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::MissionStatus;

    #[test]
    fn unqualified_es_and_safe_tempo_new_runs_fail_before_reading_inputs() {
        let input = Path::new("missing-input.json");
        let output = Path::new("missing-output-directory");
        assert!(run_new(input, output, None).unwrap_err().contains("research"));
        assert!(safe_tempo::run_new(input, output, None).unwrap_err().contains("qualification"));
    }

    #[test]
    fn research_es_policy_uses_distinct_name() {
        let dir = std::env::temp_dir().join(format!("ach-es-research-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let model = platoon_policy::new_model(0).unwrap();
        save_policy(&dir, &model, true).unwrap();
        assert!(dir.join("research-best-policy.json").exists());
        assert!(!dir.join("best-policy.json").exists());
        std::fs::remove_file(dir.join("research-best-policy.json")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn raid_progress_is_bounded_and_only_rewards_the_retained_raid() {
        let reward =
            |fraction| raid_progress_reward(MissionKind::Raid, MissionKind::Raid, fraction);
        assert_eq!(reward(None), 0.0);
        assert_eq!(reward(Some(0.0)), 0.0);
        assert!(reward(Some(0.5)) > reward(Some(0.0)));
        assert!(reward(Some(1.0)) > reward(Some(0.5)));
        assert_eq!(reward(Some(1.0)), 20.0);
        assert_eq!(reward(Some(2.0)), reward(Some(1.0)));
        assert_eq!(reward(Some(-1.0)), 0.0);
        assert_eq!(reward(Some(f32::NAN)), 0.0);
        assert_eq!(
            raid_progress_reward(MissionKind::Raid, MissionKind::Withdraw, Some(1.0)),
            0.0
        );
        assert_eq!(
            raid_progress_reward(MissionKind::Defend, MissionKind::Raid, Some(1.0)),
            0.0
        );
    }

    fn outcome(mission: MissionKind, success: bool, survivors: usize) -> SideOutcome {
        SideOutcome {
            side: 0,
            mission,
            success,
            actor_completed: success,
            actor_status: if success {
                MissionStatus::Completed
            } else {
                MissionStatus::Failed
            },
            actor_reason: None,
            surviving_units: survivors,
            losses: 4_usize.saturating_sub(survivors),
            delivered: false,
            delivered_on_time: false,
            protected_target: None,
            protected_target_health_fraction: None,
            protected_target_health_deficit: None,
            raid_target_damage_fraction: None,
            economy: None,
            combat_readiness: None,
            combat_value: None,
        }
    }

    #[test]
    fn failed_original_goal_cannot_score_as_successful_withdrawal() {
        assert!(
            score_outcome(
                &outcome(MissionKind::Raid, false, 4),
                MissionKind::Raid,
                4,
                0,
            ) < score_outcome(
                &outcome(MissionKind::Withdraw, true, 4),
                MissionKind::Withdraw,
                4,
                0,
            )
        );
        assert_eq!(
            score_outcome(
                &outcome(MissionKind::Raid, false, 4),
                MissionKind::Raid,
                4,
                0
            ),
            12.0
        );
        assert!(
            score_outcome(
                &outcome(MissionKind::Withdraw, true, 4),
                MissionKind::Raid,
                4,
                0
            ) < 1000.0
        );
    }

    #[test]
    fn withdrawal_success_requires_seventy_five_percent_survival() {
        assert!(
            score_outcome(
                &outcome(MissionKind::Withdraw, true, 2),
                MissionKind::Withdraw,
                4,
                0
            ) < 1000.0
        );
        assert!(
            score_outcome(
                &outcome(MissionKind::Withdraw, true, 3),
                MissionKind::Withdraw,
                4,
                0
            ) >= 1000.0
        );
    }

    #[test]
    fn partial_raid_progress_cannot_outrank_objective_success() {
        let mut failed = outcome(MissionKind::Raid, false, 4);
        failed.raid_target_damage_fraction = Some(1.0);
        failed.protected_target_health_fraction = Some(1.0);
        let successful = outcome(MissionKind::Raid, true, 0);
        assert!(
            score_outcome(&failed, MissionKind::Raid, 4, 0)
                < score_outcome(&successful, MissionKind::Raid, 4, 1000)
        );
        let partial_score = score_outcome(&failed, MissionKind::Raid, 4, 0);
        failed.raid_target_damage_fraction = None;
        assert_eq!(
            partial_score - score_outcome(&failed, MissionKind::Raid, 4, 0),
            20.0
        );
    }

    #[test]
    fn training_config_rejects_overlapping_partitions_and_invalid_bounds() {
        let mut config = TrainingConfig {
            train: vec![PathBuf::from("same.json")],
            development: vec![PathBuf::from("same.json")],
            ..TrainingConfig::default()
        };
        assert!(config.validate_shape().is_err());
        config.development.clear();
        config.population = 3;
        assert!(config.validate_shape().is_err());
    }

    #[test]
    fn scenario_seed_overrides_reject_invalid_seeds_and_path_aliases() {
        let mut config = TrainingConfig {
            train: vec!["train.json".into()],
            development: vec!["dev.json".into()],
            ..Default::default()
        };
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("scenario_seed_overrides")
                .is_none()
        );
        for entries in [
            vec![("train.json", vec![])],
            vec![("train.json", vec![7, 7])],
            vec![("unknown.json", vec![7])],
            vec![("train.json", vec![7]), ("./train.json", vec![9])],
        ] {
            config.scenario_seed_overrides = entries
                .into_iter()
                .map(|(path, seeds)| (path.into(), seeds))
                .collect();
            assert!(config.validate_shape().is_err());
        }
        config.scenario_seed_overrides = [("folder/../train.json".into(), vec![17, 19, 23])].into();
        assert!(config.validate_shape().is_ok());
        let duplicate = r#"{"scenario_seed_overrides":{"train.json":[7],"train.json":[9]}}"#;
        assert!(serde_json::from_str::<TrainingConfig>(duplicate).is_err());
    }

    #[test]
    fn any_rejected_episode_hard_invalidates_the_candidate_score() {
        let mut stats = EvaluationStats {
            score: 1020.0,
            episodes: 2,
            invalid_episodes: 1,
            rejected_actions: 1,
            ..Default::default()
        };
        finish_stats(&mut stats);
        assert_eq!(stats.score, -1_000_001.0);
    }

    #[test]
    fn serialized_es_checkpoint_preserves_next_population_exactly() {
        let es = EvolutionStrategy::new(
            vec![0.0, 0.25, -0.1],
            EsConfig {
                population: 4,
                seed: 17,
                ..Default::default()
            },
        )
        .unwrap();
        let next = es.ask();
        let saved = serde_json::to_vec(&es.state()).unwrap();
        let state = serde_json::from_slice(&saved).unwrap();
        assert_eq!(EvolutionStrategy::from_state(state).unwrap().ask(), next);
    }
}
pub mod safe_tempo;
pub mod opening_ppo;
pub mod native_retention;
pub mod quartermaster_sandbox;
pub mod opening_evidence;
pub mod operations_ppo;
pub mod squad_ppo;
pub mod squad_projection;
pub mod strategy_ppo;
