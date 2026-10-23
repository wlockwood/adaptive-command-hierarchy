//! Native imitation/DAgger and PPO training over compact policy episodes.

use super::*;
use crate::gradient::{
    Adam, ppo_loss_and_gradient, supervised_loss_and_gradient, value_loss_and_gradient,
};
use ach_core::{
    platoon_policy::{PolicyBehavior, PolicyDecision, PolicySamplingConfig, PolicyTeacher},
    policy::DensePolicy,
};
use ach_minibar::PolicyEpisode;
use std::{borrow::Cow, io::Write};

const GRADIENT_CONFIG_VERSION: u32 = 1;
const GRADIENT_CHECKPOINT_VERSION: u32 = 1;
const MAX_GRADIENT_ITERATIONS: usize = 100_000;
const MAX_IMITATION_EXAMPLES: usize = 250_000;
const MAX_GRADIENT_BATCH: usize = 4096;

fn actor_archive_disabled(interval: &usize) -> bool {
    *interval == 0
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GradientAlgorithm {
    Imitation,
    Ppo,
}

/// Actor-only baseline; critic targets always retain the existing GAE path.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActorAdvantageBaseline {
    #[default]
    Gae,
    InitialReference,
}

impl ActorAdvantageBaseline {
    pub fn is_gae(&self) -> bool {
        *self == Self::Gae
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum RolloutBehavior {
    Teacher,
    Greedy,
    Sampled,
}

impl RolloutBehavior {
    fn for_iteration(algorithm: GradientAlgorithm, iteration: usize) -> Self {
        match (algorithm, iteration) {
            (GradientAlgorithm::Imitation, 0) => Self::Teacher,
            (GradientAlgorithm::Imitation, _) => Self::Greedy,
            (GradientAlgorithm::Ppo, _) => Self::Sampled,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GradientTrainingConfig {
    pub schema_version: u32,
    pub algorithm: GradientAlgorithm,
    pub train: Vec<PathBuf>,
    pub development: Vec<PathBuf>,
    pub seeds: Vec<u64>,
    pub development_seeds: Vec<u64>,
    pub side: usize,
    pub workers: usize,
    pub seed: u64,
    pub hidden: usize,
    pub iterations: usize,
    pub epochs: usize,
    pub batch_size: usize,
    pub learning_rate: f32,
    pub critic_learning_rate: f32,
    pub clip: f32,
    pub entropy: f32,
    pub gamma: f32,
    pub gae_lambda: f32,
    pub initial_policy: Option<PathBuf>,
    pub teacher: PolicyTeacher,
    /// Observe sampled training episodes and PPO updates without changing them.
    #[serde(skip_serializing_if = "diagnostics_disabled")]
    pub diagnostics: bool,
    /// Reward contract for sampled PPO rewards, greedy train/development
    /// evaluation and baselines. `legacy` is omitted from serialized configs.
    #[serde(skip_serializing_if = "RewardProfile::is_legacy")]
    pub reward_profile: RewardProfile,
    #[serde(skip_serializing_if = "ActorAdvantageBaseline::is_gae")]
    pub actor_advantage_baseline: ActorAdvantageBaseline,
    /// Preserve the current raw actor at this update interval; zero disables archiving.
    #[serde(skip_serializing_if = "actor_archive_disabled")]
    pub actor_archive_interval: usize,
    /// Sampled-PPO exploration temperature `T`: rollout sampling, the stored
    /// log-probabilities, PPO ratios/losses/entropy and post-update diagnostics
    /// all use a copy of the base actor whose final-layer weights and biases
    /// are divided by `T`, i.e. softmax(logits / T). Gradients are pulled back
    /// to the base actor by dividing final-layer entries by `T`. Critic/GAE,
    /// the frozen greedy reference, greedy development evaluation, archives,
    /// checkpoints and inference always use the untempered base actor. Exactly
    /// `1.0` (the default) is omitted from serialization and takes the
    /// unchanged arithmetic path.
    #[serde(skip_serializing_if = "sampling_temperature_default")]
    pub sampling_temperature: f32,
}

fn sampling_temperature_default(temperature: &f32) -> bool {
    *temperature == 1.0
}

fn diagnostics_disabled(enabled: &bool) -> bool {
    !*enabled
}

impl Default for GradientTrainingConfig {
    fn default() -> Self {
        Self {
            schema_version: GRADIENT_CONFIG_VERSION,
            algorithm: GradientAlgorithm::Imitation,
            train: Vec::new(),
            development: Vec::new(),
            seeds: vec![7],
            development_seeds: vec![11],
            side: 0,
            workers: 1,
            seed: 1,
            hidden: 16,
            iterations: 8,
            epochs: 4,
            batch_size: 64,
            learning_rate: 0.003,
            critic_learning_rate: 0.003,
            clip: 0.2,
            entropy: 0.01,
            gamma: 0.99,
            gae_lambda: 0.95,
            initial_policy: None,
            teacher: PolicyTeacher::Coordinated,
            diagnostics: false,
            reward_profile: RewardProfile::Legacy,
            actor_advantage_baseline: ActorAdvantageBaseline::Gae,
            actor_archive_interval: 0,
            sampling_temperature: 1.0,
        }
    }
}

impl GradientTrainingConfig {
    /// True when sampled training uses a non-default exploration temperature.
    fn tempered(&self) -> bool {
        self.sampling_temperature != 1.0
    }

    fn validate_shape(&self) -> Result<(), String> {
        if self.actor_advantage_baseline == ActorAdvantageBaseline::InitialReference
            && (self.algorithm != GradientAlgorithm::Ppo
                || self.gamma != 1.0
                || self.gae_lambda != 1.0
                || self.initial_policy.is_none())
        {
            return Err("initial_reference actor advantage requires PPO, gamma=1, gae_lambda=1 and explicit initial_policy".into());
        }
        if self.schema_version != GRADIENT_CONFIG_VERSION {
            return Err(format!(
                "unsupported gradient training config schema {}",
                self.schema_version
            ));
        }
        if self.train.is_empty() || self.development.is_empty() {
            return Err("train and development each need at least one scenario".into());
        }
        if self.seeds.is_empty() || self.development_seeds.is_empty() {
            return Err("train and development seed lists must be nonempty".into());
        }
        if self.side > 1 || self.workers == 0 || self.workers > MAX_WORKERS {
            return Err("side must be 0 or 1 and workers must be 1..=64".into());
        }
        if self.iterations == 0 || self.iterations > MAX_GRADIENT_ITERATIONS {
            return Err(format!("iterations must be 1..={MAX_GRADIENT_ITERATIONS}"));
        }
        if self.hidden > 32 || self.epochs == 0 || self.epochs > 100 {
            return Err("hidden must be 0..=32 and epochs must be 1..=100".into());
        }
        if self.actor_archive_interval > MAX_GRADIENT_ITERATIONS {
            return Err(format!(
                "actor_archive_interval must be <= {MAX_GRADIENT_ITERATIONS}"
            ));
        }
        if self.batch_size == 0 || self.batch_size > MAX_GRADIENT_BATCH {
            return Err(format!("batch_size must be 1..={MAX_GRADIENT_BATCH}"));
        }
        if !self.learning_rate.is_finite()
            || self.learning_rate <= 0.0
            || self.learning_rate > 1.0
            || !self.critic_learning_rate.is_finite()
            || self.critic_learning_rate <= 0.0
            || self.critic_learning_rate > 1.0
            || !self.clip.is_finite()
            || self.clip <= 0.0
            || self.clip > 1.0
            || !self.entropy.is_finite()
            || self.entropy < 0.0
            || self.entropy > 1.0
            || !self.gamma.is_finite()
            || !(0.0..=1.0).contains(&self.gamma)
            || !self.gae_lambda.is_finite()
            || !(0.0..=1.0).contains(&self.gae_lambda)
        {
            return Err(
                "learning rates, PPO controls, and discount factors are outside finite bounds"
                    .into(),
            );
        }
        if !self.sampling_temperature.is_finite() || self.sampling_temperature <= 0.0 {
            return Err("sampling_temperature must be finite and positive".into());
        }
        if self.tempered() && self.algorithm != GradientAlgorithm::Ppo {
            return Err("sampling_temperature other than 1.0 requires PPO sampled rollouts".into());
        }
        if has_duplicates(&self.seeds) || has_duplicates(&self.development_seeds) {
            return Err("seed lists must not contain duplicates".into());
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
        Ok(())
    }

    fn as_parent_config(&self) -> TrainingConfig {
        TrainingConfig {
            schema_version: CONFIG_VERSION,
            train: self.train.clone(),
            development: self.development.clone(),
            seeds: self.seeds.clone(),
            development_seeds: self.development_seeds.clone(),
            side: self.side,
            generations: 1,
            population: 2,
            workers: self.workers,
            seed: self.seed,
            sigma: 0.1,
            learning_rate: self.learning_rate,
            hidden: self.hidden,
            initial_policy: None,
            reward_profile: self.reward_profile,
            allow_infeasible_reference: false,
            aggregate_loss_cap: None,
            safe_search: None,
            scenario_seed_overrides: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct ImitationExample {
    inputs: Vec<f32>,
    mask: Vec<bool>,
    action: usize,
    label_teacher: PolicyTeacher,
    behavior: PolicyBehavior,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct GradientCheckpoint {
    schema_version: u32,
    build_identity: serde_json::Value,
    config: GradientTrainingConfig,
    input_fingerprint: String,
    bundle_inputs: Vec<BundleInput>,
    actor: DensePolicy,
    critic: DensePolicy,
    actor_optimizer: Adam,
    critic_optimizer: Adam,
    rng: DeterministicRng,
    completed_iterations: usize,
    best_development_score: f64,
    #[serde(alias = "best_train_score")]
    best_train_rollout_score_before_update: f64,
    #[serde(default = "initial_best_rollout_behavior")]
    best_train_rollout_behavior: RolloutBehavior,
    best_iteration: usize,
    best_actor: DensePolicy,
    completed_episodes: u64,
    native_ticks: u64,
    imitation_examples: Vec<ImitationExample>,
    baselines: Vec<BaselineResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_reference: Option<InitialReference>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InitialReferenceRow {
    case_index: usize,
    scenario_sha256: String,
    seed: u64,
    score: f64,
    ticks: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InitialReference {
    schema_version: u32,
    initial_policy_sha256: String,
    input_fingerprint: String,
    build_identity: serde_json::Value,
    side: usize,
    reward_profile: RewardProfile,
    rows: Vec<InitialReferenceRow>,
    rows_sha256: String,
    episodes: u64,
    native_ticks: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct ActorArchiveMetadata {
    schema_version: u32,
    iteration: usize,
    reason: String,
    policy_sha256: String,
    input_fingerprint: String,
    bundle_inputs: Vec<BundleInput>,
    build_identity: serde_json::Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActorArchiveReport {
    count: usize,
    latest_iteration: Option<usize>,
}

fn collect_initial_reference(
    config: &GradientTrainingConfig,
    cases: &[ScenarioCase],
    actor: &DensePolicy,
    input_fingerprint: &str,
) -> Result<Option<InitialReference>, String> {
    if config.actor_advantage_baseline.is_gae() {
        return Ok(None);
    }
    let mut rows = Vec::new();
    for (case_index, case) in cases.iter().enumerate() {
        let scenario_sha256 = sha256(&fs::read(&case.source).map_err(display_err)?);
        for &seed in &config.seeds {
            let mut episode = case.config.clone();
            episode.seed = seed;
            let bot = &mut episode.bots[config.side];
            bot.platoon_policy = PlatoonPolicy::Learned;
            bot.platoon_model = Some(actor.clone());
            let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
            if metrics.summary.rejected != 0 {
                return Err("initial reference episode rejected engine orders".into());
            }
            let outcome = metrics
                .summary
                .outcomes
                .iter()
                .find(|outcome| outcome.side as usize == config.side)
                .ok_or("initial reference omitted controlled outcome")?;
            let score = case
                .reward(
                    config.reward_profile,
                    config.side,
                    outcome,
                    metrics.summary.issued_actions,
                    &metrics.objective_success_ticks,
                    metrics.summary.ticks,
                )
                .total;
            if !score.is_finite() {
                return Err("initial reference score is non-finite".into());
            }
            rows.push(InitialReferenceRow {
                case_index,
                scenario_sha256: scenario_sha256.clone(),
                seed,
                score,
                ticks: metrics.summary.ticks,
            });
        }
    }
    Ok(Some(InitialReference {
        schema_version: 1,
        initial_policy_sha256: sha256(
            &fs::read(
                config
                    .initial_policy
                    .as_ref()
                    .ok_or("initial reference requires initial_policy")?,
            )
            .map_err(display_err)?,
        ),
        input_fingerprint: input_fingerprint.into(),
        build_identity: build_identity(),
        side: config.side,
        reward_profile: config.reward_profile,
        rows_sha256: sha256(&serde_json::to_vec(&rows).map_err(display_err)?),
        episodes: rows.len() as u64,
        native_ticks: rows.iter().map(|row| row.ticks).sum(),
        rows,
    }))
}

fn validate_initial_reference(checkpoint: &GradientCheckpoint) -> Result<(), String> {
    let config = &checkpoint.config;
    if config.actor_advantage_baseline.is_gae() {
        return if checkpoint.initial_reference.is_none() {
            Ok(())
        } else {
            Err("GAE checkpoint must not contain initial reference rows".into())
        };
    }
    let table = checkpoint
        .initial_reference
        .as_ref()
        .ok_or("initial reference rows missing from checkpoint")?;
    let policy = config
        .initial_policy
        .as_ref()
        .ok_or("initial reference policy missing")?;
    if table.schema_version != 1
        || table.initial_policy_sha256 != sha256(&fs::read(policy).map_err(display_err)?)
        || table.input_fingerprint != checkpoint.input_fingerprint
        || table.build_identity != checkpoint.build_identity
        || table.side != config.side
        || table.reward_profile != config.reward_profile
        || table.rows.len() != config.train.len() * config.seeds.len()
        || table.episodes != table.rows.len() as u64
        || table.rows_sha256 != sha256(&serde_json::to_vec(&table.rows).map_err(display_err)?)
    {
        return Err("initial reference identity, rows or integrity hash mismatch".into());
    }
    let mut total_ticks = 0u64;
    for (index, row) in table.rows.iter().enumerate() {
        let case_index = index / config.seeds.len();
        let scenario = config.train[case_index]
            .canonicalize()
            .map_err(display_err)?;
        let scenario_config: ach_minibar::EpisodeConfig =
            serde_json::from_slice(&fs::read(&scenario).map_err(display_err)?)
                .map_err(display_err)?;
        if row.case_index != case_index
            || row.scenario_sha256 != sha256(&fs::read(&scenario).map_err(display_err)?)
            || row.seed != config.seeds[index % config.seeds.len()]
            || !row.score.is_finite()
            || row.ticks == 0
            || row.ticks > scenario_config.max_ticks
        {
            return Err("initial reference scenario/seed order or score/tick mismatch".into());
        }
        total_ticks = total_ticks
            .checked_add(row.ticks)
            .ok_or("initial reference tick overflow")?;
    }
    if total_ticks != table.native_ticks
        || checkpoint.completed_episodes < table.episodes
        || checkpoint.native_ticks < table.native_ticks
    {
        return Err("initial reference work accounting mismatch".into());
    }
    Ok(())
}

fn initial_best_rollout_behavior() -> RolloutBehavior {
    RolloutBehavior::Greedy
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct DeterministicRng {
    state: u64,
}

impl DeterministicRng {
    fn new(seed: u64) -> Self {
        Self { state: seed.max(1) }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn unit(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1_u32 << 24) as f32)
    }

    fn shuffle<T>(&mut self, values: &mut [T]) {
        for i in (1..values.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            values.swap(i, j);
        }
    }
}

fn generalized_advantages(
    rewards: &[f32],
    values: &[f32],
    gamma: f32,
    lambda: f32,
) -> (Vec<f32>, Vec<f32>) {
    assert_eq!(rewards.len(), values.len());
    let mut advantages = vec![0.0; rewards.len()];
    let mut next_advantage = 0.0;
    for index in (0..rewards.len()).rev() {
        let next_value = values.get(index + 1).copied().unwrap_or(0.0);
        let delta = rewards[index] + gamma * next_value - values[index];
        next_advantage = delta + gamma * lambda * next_advantage;
        advantages[index] = next_advantage;
    }
    let returns = advantages.iter().zip(values).map(|(a, v)| a + v).collect();
    (advantages, returns)
}

pub fn run_new(
    config_path: &Path,
    output: &Path,
    iterations_override: Option<usize>,
) -> Result<(), String> {
    if output.exists() {
        return Err(format!(
            "refusing to overwrite existing output directory {}",
            output.display()
        ));
    }
    let raw = fs::read(config_path).map_err(display_err)?;
    let mut config: GradientTrainingConfig = serde_json::from_slice(&raw).map_err(display_err)?;
    if let Some(iterations) = iterations_override {
        config.iterations = iterations;
    }
    config.validate_shape()?;
    let config_dir = config_path
        .canonicalize()
        .map_err(display_err)?
        .parent()
        .ok_or("config has no parent directory")?
        .to_owned();
    resolve_gradient_paths(&mut config, &config_dir);
    let parent_config = config.as_parent_config();
    let fingerprint = gradient_fingerprint(&config, &parent_config)?;
    let inputs = gradient_bundle_inputs(&config, &parent_config)?;
    let train = prepare_cases(&config.train, config.side)?;
    let development = prepare_cases(&config.development, config.side)?;
    validate_resolved_partitions(&train, &development)?;
    let pool = worker_pool(config.workers)?;
    let mut rng = DeterministicRng::new(config.seed);
    let actor = initial_actor(&config, &mut rng)?;
    let critic = new_critic(&actor, &mut rng)?;
    let critic_parameter_count = critic.parameters.len();
    let baselines = pool.install(|| evaluate_baselines(&development, &parent_config))?;
    let baseline_stats = evaluate_cases(
        &development,
        &parent_config,
        &actor,
        &config.development_seeds,
    )?;
    let train_stats = evaluate_cases(&train, &parent_config, &actor, &config.seeds)?;
    // Explicit one-time work; this never touches the sampler/optimizer RNG.
    let initial_reference = collect_initial_reference(&config, &train, &actor, &fingerprint)?;
    let reference_episodes = initial_reference.as_ref().map_or(0, |table| table.episodes);
    let reference_ticks = initial_reference
        .as_ref()
        .map_or(0, |table| table.native_ticks);
    fs::create_dir(output).map_err(display_err)?;
    let mut checkpoint = GradientCheckpoint {
        schema_version: GRADIENT_CHECKPOINT_VERSION,
        build_identity: build_identity(),
        config,
        input_fingerprint: fingerprint,
        bundle_inputs: inputs,
        actor: actor.clone(),
        critic,
        actor_optimizer: Adam::new(actor.parameters.len()),
        critic_optimizer: Adam::new(critic_parameter_count),
        rng,
        completed_iterations: 0,
        best_development_score: baseline_stats.score,
        best_train_rollout_score_before_update: train_stats.score,
        best_train_rollout_behavior: RolloutBehavior::Greedy,
        best_iteration: 0,
        best_actor: actor,
        completed_episodes: (baselines.iter().map(|b| b.stats.episodes).sum::<usize>()
            + baseline_stats.episodes
            + train_stats.episodes) as u64
            + reference_episodes,
        native_ticks: baselines.iter().map(|b| b.stats.native_ticks).sum::<u64>()
            + baseline_stats.native_ticks
            + train_stats.native_ticks
            + reference_ticks,
        imitation_examples: Vec::new(),
        baselines,
        initial_reference,
    };
    save_gradient_artifacts(output, &checkpoint)?;
    if checkpoint.config.actor_archive_interval > 0 {
        write_actor_archive(output, &checkpoint, 0)?;
        save_gradient_report(output, &checkpoint, Some(0))?;
    }
    let target = checkpoint.config.iterations;
    gradient_train_loop(output, &mut checkpoint, train, development, pool, target)
}

pub fn resume_run(run_dir: &Path, additional_iterations: usize) -> Result<(), String> {
    if additional_iterations == 0 || additional_iterations > MAX_GRADIENT_ITERATIONS {
        return Err(format!(
            "additional iterations must be 1..={MAX_GRADIENT_ITERATIONS}"
        ));
    }
    let bytes = fs::read(run_dir.join("checkpoint.json")).map_err(display_err)?;
    let mut checkpoint: GradientCheckpoint = serde_json::from_slice(&bytes).map_err(display_err)?;
    if checkpoint.schema_version != GRADIENT_CHECKPOINT_VERSION {
        return Err(format!(
            "unsupported gradient checkpoint schema {}",
            checkpoint.schema_version
        ));
    }
    if checkpoint.build_identity != build_identity() {
        return Err(
            "runtime or MiniBAR source bundle changed; start a new gradient experiment".into(),
        );
    }
    checkpoint.config.validate_shape()?;
    let parent_config = checkpoint.config.as_parent_config();
    if gradient_fingerprint(&checkpoint.config, &parent_config)? != checkpoint.input_fingerprint {
        return Err("gradient inputs or optimizer config changed since checkpoint".into());
    }
    if gradient_bundle_inputs(&checkpoint.config, &parent_config)? != checkpoint.bundle_inputs {
        return Err("gradient checkpoint input manifest does not match current files".into());
    }
    checkpoint.actor.validate().map_err(display_err)?;
    platoon_policy::validate_model(&checkpoint.actor).map_err(display_err)?;
    checkpoint.best_actor.validate().map_err(display_err)?;
    platoon_policy::validate_model(&checkpoint.best_actor).map_err(display_err)?;
    checkpoint.critic.validate().map_err(display_err)?;
    validate_adam_state(
        &checkpoint.actor_optimizer,
        checkpoint.actor.parameters.len(),
    )?;
    validate_adam_state(
        &checkpoint.critic_optimizer,
        checkpoint.critic.parameters.len(),
    )?;
    if checkpoint.critic.hidden != checkpoint.actor.hidden
        || checkpoint.actor.hidden != checkpoint.config.hidden
        || checkpoint.best_actor.hidden != checkpoint.config.hidden
        || checkpoint.critic.action_names.len() != 1
        || checkpoint.critic.input_names != checkpoint.actor.input_names
        || checkpoint.critic.feature_schema != checkpoint.actor.feature_schema
    {
        return Err("gradient checkpoint critic schema does not match actor".into());
    }
    if checkpoint.rng.state == 0
        || checkpoint.completed_iterations > checkpoint.config.iterations
        || checkpoint.imitation_examples.len() > MAX_IMITATION_EXAMPLES
        || !checkpoint.best_development_score.is_finite()
        || !checkpoint
            .best_train_rollout_score_before_update
            .is_finite()
        || checkpoint.imitation_examples.iter().any(|example| {
            example.inputs.len() != checkpoint.actor.input_names.len()
                || example.inputs.iter().any(|value| !value.is_finite())
                || example.mask.len() != checkpoint.actor.action_names.len()
                || example.action >= example.mask.len()
                || !example.mask[example.action]
                || !example.mask.iter().any(|enabled| *enabled)
                || example.label_teacher != checkpoint.config.teacher
                || example.behavior == PolicyBehavior::Sampled
        })
    {
        return Err(
            "gradient checkpoint contains invalid counters, scores, RNG, or examples".into(),
        );
    }
    validate_initial_reference(&checkpoint)?;
    reconcile_gradient_history(run_dir, checkpoint.completed_iterations)?;
    reconcile_actor_archives(run_dir, &checkpoint)?;
    if checkpoint.config.actor_archive_interval > 0 {
        let prior_report =
            reported_actor_archive_summary(run_dir, checkpoint.config.actor_archive_interval)?;
        let (current_archive, _) = actor_archive_paths(run_dir, checkpoint.completed_iterations);
        if current_archive.is_file()
            && prior_report.latest_iteration != Some(checkpoint.completed_iterations)
        {
            save_gradient_report(run_dir, &checkpoint, Some(checkpoint.completed_iterations))?;
        }
    }
    let train = prepare_cases(&checkpoint.config.train, checkpoint.config.side)?;
    let development = prepare_cases(&checkpoint.config.development, checkpoint.config.side)?;
    validate_resolved_partitions(&train, &development)?;
    let pool = worker_pool(checkpoint.config.workers)?;
    let target = checkpoint
        .completed_iterations
        .checked_add(additional_iterations)
        .ok_or("gradient iteration overflow")?;
    if target > MAX_GRADIENT_ITERATIONS {
        return Err("total gradient iterations exceed configured safety limit".into());
    }
    checkpoint.config.iterations = target;
    gradient_train_loop(run_dir, &mut checkpoint, train, development, pool, target)
}

fn resolve_gradient_paths(config: &mut GradientTrainingConfig, base: &Path) {
    for path in config.train.iter_mut().chain(&mut config.development) {
        resolve_path(path, base);
    }
    if let Some(path) = config.initial_policy.as_mut() {
        resolve_path(path, base);
    }
}

fn gradient_bundle_inputs(
    config: &GradientTrainingConfig,
    parent: &TrainingConfig,
) -> Result<Vec<BundleInput>, String> {
    let mut inputs = bundle_inputs(parent)?;
    if let Some(path) = &config.initial_policy {
        let canonical = path.canonicalize().map_err(display_err)?;
        let bytes = fs::read(&canonical).map_err(display_err)?;
        inputs.push(BundleInput {
            role: "initial_policy".into(),
            path: canonical,
            sha256: sha256(&bytes),
        });
    }
    Ok(inputs)
}

fn gradient_fingerprint(
    config: &GradientTrainingConfig,
    parent: &TrainingConfig,
) -> Result<String, String> {
    let mut semantic = config.clone();
    semantic.iterations = 0;
    let inputs = gradient_bundle_inputs(config, parent)?;
    let encoded = serde_json::to_vec(&(build_identity(), semantic, inputs)).map_err(display_err)?;
    Ok(sha256(&encoded))
}

fn actor_archive_paths(output: &Path, iteration: usize) -> (PathBuf, PathBuf) {
    let stem = format!("iteration-{iteration:06}");
    let directory = output.join("actor-archive");
    (
        directory.join(format!("{stem}.json")),
        directory.join(format!("{stem}.metadata.json")),
    )
}

fn parse_actor_archive_name(name: &str) -> Result<(usize, bool), String> {
    let (stem, metadata) = if let Some(stem) = name.strip_suffix(".metadata.json") {
        (stem, true)
    } else if let Some(stem) = name.strip_suffix(".json") {
        (stem, false)
    } else {
        return Err(format!("actor archive contains unexpected file {name:?}"));
    };
    let Some(digits) = stem.strip_prefix("iteration-") else {
        return Err(format!("actor archive contains unexpected file {name:?}"));
    };
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "actor archive contains invalid iteration name {name:?}"
        ));
    }
    let iteration = digits
        .parse::<usize>()
        .map_err(|error| format!("invalid actor archive iteration in {name:?}: {error}"))?;
    if iteration > MAX_GRADIENT_ITERATIONS {
        return Err(format!(
            "actor archive iteration {iteration} exceeds the configured bound"
        ));
    }
    Ok((iteration, metadata))
}

fn scan_actor_archive_files(output: &Path) -> Result<(BTreeSet<usize>, BTreeSet<usize>), String> {
    let directory = output.join("actor-archive");
    if !directory.exists() {
        return Ok((BTreeSet::new(), BTreeSet::new()));
    }
    let mut models = BTreeSet::new();
    let mut metadata = BTreeSet::new();
    for entry in fs::read_dir(&directory).map_err(display_err)? {
        let entry = entry.map_err(display_err)?;
        if !entry.file_type().map_err(display_err)?.is_file() {
            return Err("actor archive contains a non-file entry".into());
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "actor archive filename is not valid UTF-8")?;
        let (iteration, is_metadata) = parse_actor_archive_name(&name)?;
        let inserted = if is_metadata {
            metadata.insert(iteration)
        } else {
            models.insert(iteration)
        };
        if !inserted {
            return Err(format!("actor archive repeats iteration {iteration}"));
        }
        if models.len().max(metadata.len()) > MAX_GRADIENT_ITERATIONS + 1 {
            return Err("actor archive exceeds the maximum snapshot count".into());
        }
    }
    Ok((models, metadata))
}

fn expected_actor_archive_iterations(checkpoint: &GradientCheckpoint) -> BTreeSet<usize> {
    let interval = checkpoint.config.actor_archive_interval;
    let completed = checkpoint.completed_iterations;
    let mut expected = BTreeSet::from([0]);
    if interval > 0 {
        let mut iteration = interval;
        while iteration <= completed {
            expected.insert(iteration);
            let Some(next) = iteration.checked_add(interval) else {
                break;
            };
            iteration = next;
        }
        if interval > 0
            && completed == checkpoint.config.iterations
            && !completed.is_multiple_of(interval)
        {
            expected.insert(completed);
        }
    }
    expected
}

fn write_actor_archive(
    output: &Path,
    checkpoint: &GradientCheckpoint,
    iteration: usize,
) -> Result<(), String> {
    if checkpoint.config.actor_archive_interval == 0
        || iteration != checkpoint.completed_iterations
        || iteration > MAX_GRADIENT_ITERATIONS
    {
        return Err("invalid actor archive iteration or disabled archive option".into());
    }
    fs::create_dir_all(output.join("actor-archive")).map_err(display_err)?;
    let (model_path, metadata_path) = actor_archive_paths(output, iteration);
    let model_json = checkpoint.actor.to_json().map_err(display_err)?;
    let interval = checkpoint.config.actor_archive_interval;
    let reason = if iteration == 0 {
        "initial"
    } else if iteration.is_multiple_of(interval) {
        "interval"
    } else if iteration == checkpoint.config.iterations {
        "final"
    } else {
        return Err(format!(
            "iteration {iteration} is not an actor archive boundary"
        ));
    };
    let metadata = ActorArchiveMetadata {
        schema_version: 1,
        iteration,
        reason: reason.into(),
        policy_sha256: sha256(model_json.as_bytes()),
        input_fingerprint: checkpoint.input_fingerprint.clone(),
        bundle_inputs: checkpoint.bundle_inputs.clone(),
        build_identity: checkpoint.build_identity.clone(),
    };
    let metadata_json = serde_json::to_vec_pretty(&metadata).map_err(display_err)?;

    for (path, expected) in [
        (&model_path, model_json.as_bytes()),
        (&metadata_path, metadata_json.as_slice()),
    ] {
        if path.exists() && fs::read(path).map_err(display_err)? != expected {
            return Err(format!(
                "actor archive collision or corrupt existing file {}",
                path.display()
            ));
        }
    }
    if !model_path.exists() {
        atomic_write(&model_path, model_json.as_bytes())?;
    }
    if !metadata_path.exists() {
        atomic_write(&metadata_path, &metadata_json)?;
    }
    Ok(())
}

fn validate_actor_archive(
    output: &Path,
    checkpoint: &GradientCheckpoint,
    iteration: usize,
) -> Result<(), String> {
    let (model_path, metadata_path) = actor_archive_paths(output, iteration);
    let model_bytes = fs::read(&model_path).map_err(display_err)?;
    let metadata_bytes = fs::read(&metadata_path).map_err(display_err)?;
    let model = DensePolicy::from_json(std::str::from_utf8(&model_bytes).map_err(|error| {
        format!("actor archive model is not UTF-8 at iteration {iteration}: {error}")
    })?)
    .map_err(|error| format!("actor archive model is invalid at iteration {iteration}: {error}"))?;
    platoon_policy::validate_model(&model).map_err(|error| {
        format!("actor archive model validation failed at iteration {iteration}: {error}")
    })?;
    if iteration == checkpoint.completed_iterations
        && checkpoint.actor.to_json().map_err(display_err)?.as_bytes() != model_bytes
    {
        return Err(format!(
            "actor archive model differs from the committed checkpoint at iteration {iteration}"
        ));
    }
    let metadata: ActorArchiveMetadata =
        serde_json::from_slice(&metadata_bytes).map_err(|error| {
            format!("actor archive metadata is invalid at iteration {iteration}: {error}")
        })?;
    let interval = checkpoint.config.actor_archive_interval;
    let reason_matches = if iteration == 0 {
        metadata.reason == "initial"
    } else if iteration.is_multiple_of(interval) {
        metadata.reason == "interval"
    } else {
        metadata.reason == "final"
    };
    if metadata.schema_version != 1
        || metadata.iteration != iteration
        || !reason_matches
        || metadata.policy_sha256 != sha256(&model_bytes)
        || metadata.input_fingerprint != checkpoint.input_fingerprint
        || metadata.bundle_inputs != checkpoint.bundle_inputs
        || metadata.build_identity != checkpoint.build_identity
    {
        return Err(format!(
            "actor archive metadata mismatch at iteration {iteration}"
        ));
    }
    Ok(())
}

fn reported_actor_archive_summary(
    output: &Path,
    expected_interval: usize,
) -> Result<ActorArchiveReport, String> {
    let path = output.join("report.json");
    if !path.exists() {
        return Ok(ActorArchiveReport::default());
    }
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(path).map_err(display_err)?).map_err(display_err)?;
    let Some(archive) = report.get("actor_archive") else {
        if report
            .get("completed_iterations")
            .and_then(serde_json::Value::as_u64)
            == Some(0)
        {
            return Ok(ActorArchiveReport::default());
        }
        return Err("actor archive report is missing its archive summary".into());
    };
    if archive.get("interval").and_then(serde_json::Value::as_u64)
        != u64::try_from(expected_interval).ok()
        || archive
            .get("maximum_count")
            .and_then(serde_json::Value::as_u64)
            != Some((MAX_GRADIENT_ITERATIONS + 1) as u64)
        || archive
            .get("metadata_schema_version")
            .and_then(serde_json::Value::as_u64)
            != Some(1)
    {
        return Err("actor archive report contract does not match the checkpoint".into());
    }
    let count = archive
        .get("count")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
        .ok_or("actor archive report has no valid count")?;
    let latest_iteration = match archive.get("latest_iteration") {
        Some(serde_json::Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .and_then(|value| usize::try_from(value).ok())
                .ok_or("actor archive report has an invalid latest iteration")?,
        ),
        None => return Err("actor archive report has no latest iteration field".into()),
    };
    if count > MAX_GRADIENT_ITERATIONS + 1
        || (count == 0) != latest_iteration.is_none()
        || latest_iteration.is_some_and(|iteration| iteration > MAX_GRADIENT_ITERATIONS)
    {
        return Err("actor archive report count or latest iteration is inconsistent".into());
    }
    Ok(ActorArchiveReport {
        count,
        latest_iteration,
    })
}

fn reconcile_actor_archives(output: &Path, checkpoint: &GradientCheckpoint) -> Result<(), String> {
    if checkpoint.config.actor_archive_interval == 0 {
        return Ok(());
    }
    let (models, metadata) = scan_actor_archive_files(output)?;
    let expected = expected_actor_archive_iterations(checkpoint);
    let mut present = models.union(&metadata).copied().collect::<BTreeSet<_>>();
    let reported =
        reported_actor_archive_summary(output, checkpoint.config.actor_archive_interval)?;
    if reported
        .latest_iteration
        .is_some_and(|iteration| iteration > checkpoint.completed_iterations)
    {
        return Err("actor archive report includes an uncommitted future iteration".into());
    }
    for iteration in present.clone() {
        if iteration > checkpoint.completed_iterations {
            return Err(format!(
                "actor archive iteration {iteration} is newer than the committed checkpoint"
            ));
        }
        if models.contains(&iteration) && metadata.contains(&iteration) {
            validate_actor_archive(output, checkpoint, iteration)?;
        } else if iteration != checkpoint.completed_iterations {
            return Err(format!(
                "actor archive pair is incomplete at iteration {iteration}"
            ));
        }
    }
    for iteration in expected {
        if iteration > checkpoint.completed_iterations {
            continue;
        }
        if !present.contains(&iteration) {
            if iteration != checkpoint.completed_iterations {
                return Err(format!(
                    "actor archive is missing committed iteration {iteration}"
                ));
            }
            write_actor_archive(output, checkpoint, iteration)?;
            present.insert(iteration);
        } else if !(models.contains(&iteration) && metadata.contains(&iteration)) {
            write_actor_archive(output, checkpoint, iteration)?;
            validate_actor_archive(output, checkpoint, iteration)?;
        }
    }
    let (models, metadata) = scan_actor_archive_files(output)?;
    if models != metadata {
        return Err("actor archive model/metadata pair is incomplete after reconciliation".into());
    }
    let actual_count = models.len();
    let actual_latest = models.last().copied();
    let one_unreported_current = actual_count == reported.count.saturating_add(1)
        && actual_latest == Some(checkpoint.completed_iterations)
        && reported
            .latest_iteration
            .is_none_or(|iteration| iteration < checkpoint.completed_iterations);
    if reported.count > actual_count
        || (reported.count != actual_count && !one_unreported_current)
        || (reported.count == actual_count && reported.latest_iteration != actual_latest)
    {
        return Err("actor archive files do not match the checkpoint report".into());
    }
    Ok(())
}

fn should_archive_iteration(checkpoint: &GradientCheckpoint, target: usize) -> bool {
    let interval = checkpoint.config.actor_archive_interval;
    interval > 0
        && (checkpoint.completed_iterations.is_multiple_of(interval)
            || checkpoint.completed_iterations == target)
}

fn validate_adam_state(optimizer: &Adam, expected_parameters: usize) -> Result<(), String> {
    let state = serde_json::to_value(optimizer).map_err(display_err)?;
    let first = state["first_moment"]
        .as_array()
        .ok_or("Adam checkpoint is missing first moments")?;
    let second = state["second_moment"]
        .as_array()
        .ok_or("Adam checkpoint is missing second moments")?;
    if first.len() != expected_parameters || second.len() != expected_parameters {
        return Err("Adam checkpoint parameter dimensions do not match model".into());
    }
    let valid_moments = first.iter().chain(second).all(|value| {
        value
            .as_f64()
            .is_some_and(|number| number.is_finite() && number.abs() <= f64::from(f32::MAX))
    });
    if !valid_moments
        || second
            .iter()
            .any(|value| value.as_f64().is_some_and(|number| number < 0.0))
        || state["step"].as_u64().is_none()
    {
        return Err("Adam checkpoint contains invalid step or moment values".into());
    }
    Ok(())
}

fn initial_actor(
    config: &GradientTrainingConfig,
    rng: &mut DeterministicRng,
) -> Result<DensePolicy, String> {
    if let Some(path) = &config.initial_policy {
        let model = DensePolicy::from_json(&fs::read_to_string(path).map_err(display_err)?)
            .map_err(display_err)?;
        platoon_policy::validate_model(&model).map_err(display_err)?;
        if model.hidden != config.hidden {
            return Err("initial policy schema or dimensions do not match configured actor".into());
        }
        return Ok(model);
    }
    let mut template = platoon_policy::new_model(config.hidden).map_err(display_err)?;
    xavier_initialize(&mut template, rng);
    platoon_policy::validate_model(&template).map_err(display_err)?;
    Ok(template)
}

fn new_critic(actor: &DensePolicy, rng: &mut DeterministicRng) -> Result<DensePolicy, String> {
    let mut critic = DensePolicy::zeroed(
        &actor.feature_schema,
        actor.input_names.clone(),
        vec!["value".into()],
        actor.hidden,
    )
    .map_err(display_err)?;
    xavier_initialize(&mut critic, rng);
    critic.validate().map_err(display_err)?;
    Ok(critic)
}

fn xavier_initialize(model: &mut DensePolicy, rng: &mut DeterministicRng) {
    let inputs = model.input_names.len();
    let hidden = model.hidden;
    let mut offset = 0;
    if hidden > 0 {
        let limit = (6.0_f32 / (inputs + hidden) as f32).sqrt();
        for _ in 0..hidden {
            model.parameters[offset] = 0.0;
            offset += 1;
            for _ in 0..inputs {
                model.parameters[offset] = (2.0 * rng.unit() - 1.0) * limit;
                offset += 1;
            }
        }
    }
    let sources = if hidden == 0 { inputs } else { hidden };
    let limit = (6.0_f32 / (sources + model.action_names.len()) as f32).sqrt();
    for _ in &model.action_names {
        model.parameters[offset] = 0.0;
        offset += 1;
        for _ in 0..sources {
            model.parameters[offset] = (2.0 * rng.unit() - 1.0) * limit;
            offset += 1;
        }
    }
}

/// First parameter of the final (output) layer in the flat `DensePolicy`
/// layout: hidden rows come first, and a linear model is all final layer.
fn final_layer_start(model: &DensePolicy) -> usize {
    model.hidden * (model.input_names.len() + 1)
}

fn checked_temperature(temperature: f32) -> Result<f64, String> {
    if !temperature.is_finite() || temperature <= 0.0 {
        return Err("sampling_temperature must be finite and positive".into());
    }
    Ok(f64::from(temperature))
}

/// Clone of the base actor with final-layer weights and biases divided by `T`,
/// so its masked softmax is softmax(base logits / T). Hidden layers are
/// unchanged; every scaled value must stay finite in f32.
fn tempered_actor(actor: &DensePolicy, temperature: f32) -> Result<DensePolicy, String> {
    let divisor = checked_temperature(temperature)?;
    actor.validate().map_err(display_err)?;
    let mut tempered = actor.clone();
    let start = final_layer_start(actor);
    for parameter in &mut tempered.parameters[start..] {
        let scaled = f64::from(*parameter) / divisor;
        if !scaled.is_finite() || scaled.abs() > f64::from(f32::MAX) {
            return Err("tempered actor parameter is non-finite or outside f32 range".into());
        }
        *parameter = scaled as f32;
    }
    tempered.validate().map_err(display_err)?;
    Ok(tempered)
}

/// The actor used for sampled training: the base actor itself at exactly 1.0.
fn actor_view(actor: &DensePolicy, temperature: f32) -> Result<Cow<'_, DensePolicy>, String> {
    if temperature == 1.0 {
        Ok(Cow::Borrowed(actor))
    } else {
        tempered_actor(actor, temperature).map(Cow::Owned)
    }
}

/// Chain rule from the tempered actor back to the base actor: final-layer
/// parameter gradients are divided by `T`; hidden-layer gradients already carry
/// the scaled output weights through backprop and are left untouched.
fn pull_back_final_layer(
    gradient: &mut [f64],
    model: &DensePolicy,
    temperature: f32,
) -> Result<(), String> {
    let divisor = checked_temperature(temperature)?;
    if gradient.len() != model.parameters.len() {
        return Err("gradient length does not match the actor".into());
    }
    for value in &mut gradient[final_layer_start(model)..] {
        *value /= divisor;
        if !value.is_finite() || value.abs() > f64::from(f32::MAX) {
            return Err(
                "pulled-back final-layer gradient is non-finite or outside f32 range".into(),
            );
        }
    }
    Ok(())
}

/// A plan switch is a change of chosen action between consecutive controlled
/// decisions, not the initial plan selection.
fn count_plan_switches(decisions: &[PolicyDecision]) -> usize {
    decisions
        .windows(2)
        .filter(|pair| pair[0].action != pair[1].action)
        .count()
}

/// Per-episode mechanism counts derived only from the existing trace.
#[derive(Clone, Debug, PartialEq)]
struct TemperatureEpisode {
    plan_switches: usize,
    unforced: usize,
    /// Unforced decisions whose sampled action is not the greedy (first
    /// highest-logit enabled) action of the traced logits.
    greedy_deviations: usize,
    /// (sampled score - frozen initial reference score) / 1000 for the
    /// episode in `initial_reference` mode; `None` otherwise.
    reference_delta: Option<f64>,
}

fn greedy_action(decision: &PolicyDecision) -> usize {
    let mut best: Option<usize> = None;
    for (index, (&logit, &enabled)) in decision.logits.iter().zip(&decision.mask).enumerate() {
        if enabled && best.is_none_or(|current| logit > decision.logits[current]) {
            best = Some(index);
        }
    }
    best.unwrap_or(decision.action)
}

fn temperature_episode(
    decisions: &[PolicyDecision],
    reference_delta: Option<f64>,
) -> TemperatureEpisode {
    let unforced: Vec<_> = decisions
        .iter()
        .filter(|decision| decision.mask.iter().filter(|enabled| **enabled).count() > 1)
        .collect();
    TemperatureEpisode {
        plan_switches: count_plan_switches(decisions),
        unforced: unforced.len(),
        greedy_deviations: unforced
            .iter()
            .filter(|decision| decision.action != greedy_action(decision))
            .count(),
        reference_delta,
    }
}

/// Counts of actor advantages before and after batch standardization; the
/// zero-delta rows expose mean-centering turning exact ties into signal.
fn actor_advantage_counts(raw: &[f32], standardized: &[f32]) -> serde_json::Value {
    debug_assert_eq!(raw.len(), standardized.len());
    let pairs = || raw.iter().zip(standardized);
    serde_json::json!({
        "eligible": raw.len(),
        "raw_zero": raw.iter().filter(|v| **v == 0.0).count(),
        "raw_nonzero": raw.iter().filter(|v| **v != 0.0).count(),
        "raw_positive": raw.iter().filter(|v| **v > 0.0).count(),
        "raw_negative": raw.iter().filter(|v| **v < 0.0).count(),
        "standardized_positive": standardized.iter().filter(|v| **v > 0.0).count(),
        "standardized_zero": standardized.iter().filter(|v| **v == 0.0).count(),
        "standardized_negative": standardized.iter().filter(|v| **v < 0.0).count(),
        "zero_raw_made_positive": pairs().filter(|(r, s)| **r == 0.0 && **s > 0.0).count(),
        "zero_raw_made_negative": pairs().filter(|(r, s)| **r == 0.0 && **s < 0.0).count(),
    })
}

/// Enabled-only history summary (`sampling_temperature != 1.0`).
fn temperature_summary(
    temperature: f32,
    episodes: &[TemperatureEpisode],
    actor_advantage: serde_json::Value,
) -> serde_json::Value {
    let mut sorted: Vec<usize> = episodes.iter().map(|e| e.plan_switches).collect();
    sorted.sort_unstable();
    let median = match sorted.len() {
        0 => None,
        n if n % 2 == 1 => Some(sorted[n / 2] as f64),
        n => Some((sorted[n / 2 - 1] + sorted[n / 2]) as f64 / 2.0),
    };
    let mean =
        (!sorted.is_empty()).then(|| sorted.iter().sum::<usize>() as f64 / sorted.len() as f64);
    let deltas: Option<Vec<f64>> = episodes.iter().map(|e| e.reference_delta).collect();
    let reference_delta = deltas.filter(|d| !d.is_empty()).map(|deltas| {
        serde_json::json!({
            "nonzero_episodes": deltas.iter().filter(|d| **d != 0.0).count(),
            "zero_episodes": deltas.iter().filter(|d| **d == 0.0).count(),
            "positive_episodes": deltas.iter().filter(|d| **d > 0.0).count(),
            "negative_episodes": deltas.iter().filter(|d| **d < 0.0).count(),
        })
    });
    serde_json::json!({
        "schema_version": 1,
        "temperature": temperature,
        "episodes": episodes.len(),
        "plan_switches": {
            "per_episode": episodes.iter().map(|e| e.plan_switches).collect::<Vec<_>>(),
            "median": median,
            "mean": mean,
            "max": sorted.last().copied(),
        },
        "unforced_decisions": episodes.iter().map(|e| e.unforced).collect::<Vec<_>>(),
        "greedy_deviations": episodes.iter().map(|e| e.greedy_deviations).collect::<Vec<_>>(),
        "reference_delta": reference_delta,
        "actor_advantage": actor_advantage,
    })
}

/// Outcome of one PPO update: the existing opt-in diagnostics plus the
/// enabled-only advantage counts (`sampling_temperature != 1.0`).
#[derive(Default)]
struct PpoUpdate {
    diagnostics: Option<serde_json::Value>,
    actor_advantage: Option<serde_json::Value>,
}

#[derive(Clone)]
struct PpoSample {
    decision: PolicyDecision,
    advantage: f32,
    return_target: f32,
    actor_eligible: bool,
}

fn apply_initial_reference_advantage(
    samples: &mut [PpoSample],
    sampled_score: f64,
    reference_score: f64,
) -> Result<(), String> {
    // Subtract before narrowing: an f32 terminal reward can erase small gains.
    let delta = (sampled_score - reference_score) / 1000.0;
    if !delta.is_finite() || delta.abs() > f64::from(f32::MAX) {
        return Err("initial reference actor advantage is non-finite".into());
    }
    for sample in samples.iter_mut().filter(|sample| sample.actor_eligible) {
        sample.advantage = delta as f32;
    }
    Ok(())
}

struct RolloutJob {
    case_index: usize,
    seed: u64,
}

struct RolloutBatch {
    imitation: Vec<ImitationExample>,
    ppo: Vec<PpoSample>,
    score: f64,
    episodes: u64,
    ticks: u64,
    diagnostics: Vec<serde_json::Value>,
    reward_components: Option<RewardTotals>,
    /// Filled only when `sampling_temperature != 1.0`.
    temperature_episodes: Vec<TemperatureEpisode>,
}

fn gradient_train_loop(
    output: &Path,
    checkpoint: &mut GradientCheckpoint,
    train: Vec<ScenarioCase>,
    development: Vec<ScenarioCase>,
    pool: rayon::ThreadPool,
    target_iteration: usize,
) -> Result<(), String> {
    while checkpoint.completed_iterations < target_iteration {
        let iteration_start = Instant::now();
        let iteration = checkpoint.completed_iterations;
        let rollout = collect_training_rollouts(checkpoint, &train, iteration, &pool)?;
        checkpoint.completed_episodes += rollout.episodes;
        checkpoint.native_ticks += rollout.ticks;
        let train_rollout_score_before_update = rollout.score;
        let rollout_reward_means = rollout
            .reward_components
            .as_ref()
            .map_or(serde_json::Value::Null, RewardTotals::means);
        let rollout_behavior =
            RolloutBehavior::for_iteration(checkpoint.config.algorithm, iteration);
        let mut ppo_diagnostics = None;
        let mut ppo_actor_advantage = None;
        let imitation_losses = match checkpoint.config.algorithm {
            GradientAlgorithm::Imitation => {
                for example in rollout.imitation {
                    if checkpoint.imitation_examples.len() >= MAX_IMITATION_EXAMPLES {
                        return Err(format!(
                            "imitation dataset exceeded {MAX_IMITATION_EXAMPLES} examples"
                        ));
                    }
                    checkpoint.imitation_examples.push(example);
                }
                let before =
                    mean_imitation_loss(&checkpoint.actor, &checkpoint.imitation_examples)?;
                train_imitation(checkpoint)?;
                let after = mean_imitation_loss(&checkpoint.actor, &checkpoint.imitation_examples)?;
                Some((before, after))
            }
            GradientAlgorithm::Ppo => {
                let update = train_ppo(checkpoint, rollout.ppo)?;
                ppo_diagnostics = update.diagnostics;
                ppo_actor_advantage = update.actor_advantage;
                None
            }
        };
        let dev = pool.install(|| {
            evaluate_cases(
                &development,
                &checkpoint.config.as_parent_config(),
                &checkpoint.actor,
                &checkpoint.config.development_seeds,
            )
        })?;
        checkpoint.completed_episodes += dev.episodes as u64;
        checkpoint.native_ticks += dev.native_ticks;
        let changed = dev.score > checkpoint.best_development_score;
        if changed {
            checkpoint.best_development_score = dev.score;
            checkpoint.best_train_rollout_score_before_update = train_rollout_score_before_update;
            checkpoint.best_train_rollout_behavior = rollout_behavior;
            checkpoint.best_iteration = iteration + 1;
            checkpoint.best_actor = checkpoint.actor.clone();
        }
        checkpoint.completed_iterations += 1;
        let elapsed_seconds = iteration_start.elapsed().as_secs_f64().max(0.001);
        let iteration_episodes = rollout.episodes + dev.episodes as u64;
        let iteration_ticks = rollout.ticks + dev.native_ticks;
        let episodes_per_second = iteration_episodes as f64 / elapsed_seconds;
        let ticks_per_second = iteration_ticks as f64 / elapsed_seconds;
        let eta_seconds = target_iteration.saturating_sub(checkpoint.completed_iterations) as f64
            * elapsed_seconds;
        let mut row = serde_json::json!({
            "iteration": checkpoint.completed_iterations,
            "algorithm": checkpoint.config.algorithm,
            "train_episodes": rollout.episodes,
            "train_ticks": rollout.ticks,
            "development_episodes": dev.episodes,
            "development_ticks": dev.native_ticks,
            "total_episodes": checkpoint.completed_episodes,
            "native_ticks": checkpoint.native_ticks,
            "elapsed_seconds": elapsed_seconds,
            "episodes_per_second": episodes_per_second,
            "ticks_per_second": ticks_per_second,
            "eta_seconds": eta_seconds,
            "train_rollout_score_before_update": train_rollout_score_before_update,
            "rollout_behavior": rollout_behavior,
            "development_score": dev.score,
            "development_success_rate": dev.successes as f64 / dev.episodes.max(1) as f64,
            "best_development_score": checkpoint.best_development_score,
            "best_iteration": checkpoint.best_iteration,
            "incumbent_changed": changed,
            "imitation_examples": checkpoint.imitation_examples.len(),
            "teacher_label_origin": checkpoint.config.teacher,
            "imitation_loss_before": imitation_losses.map(|x| x.0),
            "imitation_loss_after": imitation_losses.map(|x| x.1),
        });
        if !checkpoint.config.reward_profile.is_legacy() {
            row["reward_profile"] = serde_json::json!(checkpoint.config.reward_profile.name());
            row["train_reward_components"] = rollout_reward_means;
            row["development_reward_components"] = dev
                .reward_components
                .as_ref()
                .map_or(serde_json::Value::Null, RewardTotals::means);
        }
        if let Some(reference) = &checkpoint.initial_reference {
            row["actor_advantage_baseline"] =
                serde_json::to_value(checkpoint.config.actor_advantage_baseline)
                    .map_err(display_err)?;
            row["initial_reference_episodes"] = reference.episodes.into();
            row["initial_reference_ticks"] = reference.native_ticks.into();
        }
        if checkpoint.config.tempered() {
            row["sampling_temperature"] = temperature_summary(
                checkpoint.config.sampling_temperature,
                &rollout.temperature_episodes,
                ppo_actor_advantage.unwrap_or(serde_json::Value::Null),
            );
        }
        if checkpoint.config.diagnostics {
            row["diagnostics"] = serde_json::json!({
                "schema_version": 1,
                "action_names": ach_core::platoon_policy::ACTION_NAMES,
                "training_episodes": rollout.diagnostics,
                "ppo": ppo_diagnostics,
            });
        }
        append_gradient_history(output, &row)?;
        save_gradient_artifacts(output, checkpoint)?;
        if should_archive_iteration(checkpoint, target_iteration) {
            write_actor_archive(output, checkpoint, checkpoint.completed_iterations)?;
            save_gradient_report(output, checkpoint, Some(checkpoint.completed_iterations))?;
        }
        println!(
            "gradient {}/{} {:?} train {:.2} dev {:.2} best {:.2}; {} episodes, {} ticks, {:.1} episodes/s, {:.1} ticks/s, ETA {:.0}s{}",
            checkpoint.completed_iterations,
            target_iteration,
            checkpoint.config.algorithm,
            train_rollout_score_before_update,
            dev.score,
            checkpoint.best_development_score,
            iteration_episodes,
            iteration_ticks,
            episodes_per_second,
            ticks_per_second,
            eta_seconds,
            if changed { " | incumbent updated" } else { "" },
        );
    }
    Ok(())
}

fn collect_training_rollouts(
    checkpoint: &mut GradientCheckpoint,
    cases: &[ScenarioCase],
    iteration: usize,
    pool: &rayon::ThreadPool,
) -> Result<RolloutBatch, String> {
    let mut result = RolloutBatch {
        imitation: Vec::new(),
        ppo: Vec::new(),
        score: 0.0,
        episodes: 0,
        ticks: 0,
        diagnostics: Vec::new(),
        reward_components: None,
        temperature_episodes: Vec::new(),
    };
    let teacher_rollout =
        checkpoint.config.algorithm == GradientAlgorithm::Imitation && iteration == 0;
    let seeds = checkpoint.config.seeds.clone();
    let jobs: Vec<_> = cases
        .iter()
        .enumerate()
        .flat_map(|(case_index, _)| {
            seeds.iter().map(move |seed| RolloutJob {
                case_index,
                seed: *seed,
            })
        })
        .map(|job| (job, checkpoint.rng.next_u64()))
        .collect();
    let profile = checkpoint.config.reward_profile;
    // Sampled PPO rollouts run the tempered actor, so the traced logits and
    // old log-probabilities are tempered at the source. Everything else (and
    // exactly 1.0) hands the rollout the base actor, as before.
    let rollout_actor = actor_view(
        &checkpoint.actor,
        if checkpoint.config.algorithm == GradientAlgorithm::Ppo {
            checkpoint.config.sampling_temperature
        } else {
            1.0
        },
    )?;
    let runs: Vec<Result<(usize, PolicyEpisode, RewardComponents), String>> = pool.install(|| {
        jobs.par_iter()
            .map(|(job, sample_seed)| {
                let case = &cases[job.case_index];
                let mut episode_config = case.config.clone();
                episode_config.seed = job.seed;
                let bot = &mut episode_config.bots[checkpoint.config.side];
                bot.platoon_policy = PlatoonPolicy::Learned;
                bot.platoon_model = Some(rollout_actor.as_ref().clone());
                bot.policy_sampling = if checkpoint.config.algorithm == GradientAlgorithm::Ppo {
                    Some(PolicySamplingConfig { seed: *sample_seed })
                } else {
                    None
                };
                bot.policy_teacher = checkpoint.config.teacher;
                bot.policy_teacher_rollout = teacher_rollout;
                bot.policy_trace = true;
                let episode = case
                    .prepared
                    .run_policy_episode(&episode_config)
                    .map_err(display_err)?;
                if episode.summary.rejected > 0 {
                    return Err(format!(
                        "native training rollout {} seed {} rejected {} engine orders",
                        case.source.display(),
                        job.seed,
                        episode.summary.rejected
                    ));
                }
                let outcome = episode
                    .summary
                    .outcomes
                    .iter()
                    .find(|outcome| outcome.side as usize == checkpoint.config.side)
                    .ok_or("native training rollout omitted the controlled side outcome")?;
                let components = case.reward(
                    profile,
                    checkpoint.config.side,
                    outcome,
                    episode.summary.issued_actions,
                    &episode.objective_success_ticks,
                    episode.summary.ticks,
                );
                if !components.total.is_finite() {
                    return Err("native rollout reward is non-finite".into());
                }
                Ok((job.case_index, episode, components))
            })
            .collect()
    });
    for (run_index, run) in runs.into_iter().enumerate() {
        let (case_index, episode, components) = run?;
        let reward = components.total;
        let reference_score = checkpoint
            .initial_reference
            .as_ref()
            .map(|table| table.rows[run_index].score);
        result.score += reward;
        if !profile.is_legacy() {
            result
                .reward_components
                .get_or_insert_with(RewardTotals::default)
                .add(&components);
        }
        result.episodes += 1;
        result.ticks += episode.summary.ticks;
        let decisions =
            controlled_policy_decisions(episode.decisions, checkpoint.config.side as u8);
        if checkpoint.config.diagnostics {
            let mut diagnostic = training_episode_diagnostics(
                &cases[case_index],
                &episode.summary,
                &decisions,
                checkpoint.config.side,
                &components,
            )?;
            if let Some(reference) = reference_score {
                diagnostic["actor_advantage_baseline"] = "initial_reference".into();
                diagnostic["initial_reference_score"] = reference.into();
                diagnostic["reference_score_delta"] = (reward - reference).into();
                diagnostic["reference_actor_advantage"] = ((reward - reference) / 1000.0).into();
            }
            result.diagnostics.push(diagnostic);
        }
        if checkpoint.config.tempered() {
            result.temperature_episodes.push(temperature_episode(
                &decisions,
                reference_score.map(|reference| reward - reference),
            ));
        }
        match checkpoint.config.algorithm {
            GradientAlgorithm::Imitation => {
                for decision in decisions {
                    if decision.mask.iter().filter(|enabled| **enabled).count() <= 1 {
                        continue;
                    }
                    if decision.teacher_action >= decision.mask.len()
                        || !decision.mask[decision.teacher_action]
                        || decision.inputs.iter().any(|x| !x.is_finite())
                    {
                        return Err(
                            "native imitation trace contains an invalid teacher label or input"
                                .into(),
                        );
                    }
                    result.imitation.push(ImitationExample {
                        inputs: decision.inputs,
                        mask: decision.mask.to_vec(),
                        action: decision.teacher_action,
                        label_teacher: checkpoint.config.teacher,
                        behavior: decision.behavior,
                    });
                }
            }
            GradientAlgorithm::Ppo => {
                let mut samples = episode_ppo_samples(
                    decisions,
                    reward as f32 / 1000.0,
                    &checkpoint.critic,
                    checkpoint.config.gamma,
                    checkpoint.config.gae_lambda,
                )?;
                if let Some(reference) = reference_score {
                    apply_initial_reference_advantage(&mut samples, reward, reference)?;
                }
                result.ppo.extend(samples);
            }
        }
    }
    if result.episodes == 0 {
        return Err("gradient training produced no episodes".into());
    }
    result.score /= result.episodes as f64;
    match checkpoint.config.algorithm {
        GradientAlgorithm::Imitation if result.imitation.is_empty() => {
            return Err("native imitation rollouts produced no unforced decisions".into());
        }
        _ => {}
    }
    Ok(result)
}

fn controlled_policy_decisions(decisions: Vec<PolicyDecision>, side: u8) -> Vec<PolicyDecision> {
    decisions
        .into_iter()
        .filter(|decision| decision.side == side)
        .collect()
}

fn actor_eligible(decision: &PolicyDecision) -> bool {
    decision.behavior == PolicyBehavior::Sampled
        && decision.mask.iter().filter(|enabled| **enabled).count() > 1
}

fn episode_ppo_samples(
    decisions: Vec<PolicyDecision>,
    terminal_reward: f32,
    critic: &DensePolicy,
    gamma: f32,
    lambda: f32,
) -> Result<Vec<PpoSample>, String> {
    if decisions.is_empty() {
        return Ok(Vec::new());
    }
    let mut values = Vec::with_capacity(decisions.len());
    for decision in &decisions {
        let value = critic.logits(&decision.inputs).map_err(display_err)?[0];
        if !value.is_finite() {
            return Err("critic produced a non-finite value".into());
        }
        values.push(value);
    }
    let mut rewards = vec![0.0; decisions.len()];
    *rewards.last_mut().expect("nonempty decisions") = terminal_reward;
    let (advantages, returns) = generalized_advantages(&rewards, &values, gamma, lambda);
    Ok(decisions
        .into_iter()
        .zip(advantages.into_iter().zip(returns))
        .map(|(decision, (advantage, return_target))| PpoSample {
            actor_eligible: actor_eligible(&decision),
            decision,
            advantage,
            return_target,
        })
        .collect())
}

fn mean_imitation_loss(model: &DensePolicy, examples: &[ImitationExample]) -> Result<f64, String> {
    if examples.is_empty() {
        return Err("cannot compute imitation loss for an empty dataset".into());
    }
    let total = examples
        .iter()
        .map(|example| {
            supervised_loss_and_gradient(model, &example.inputs, &example.mask, example.action)
                .map(|(loss, _)| loss)
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .sum::<f64>();
    Ok(total / examples.len() as f64)
}

fn train_imitation(checkpoint: &mut GradientCheckpoint) -> Result<(), String> {
    if checkpoint.imitation_examples.is_empty() {
        return Err("imitation dataset is empty".into());
    }
    for _ in 0..checkpoint.config.epochs {
        let mut indices: Vec<_> = (0..checkpoint.imitation_examples.len()).collect();
        checkpoint.rng.shuffle(&mut indices);
        for batch in indices.chunks(checkpoint.config.batch_size) {
            let mut gradient = vec![0.0_f64; checkpoint.actor.parameters.len()];
            for &index in batch {
                let example = &checkpoint.imitation_examples[index];
                let (_, current) = supervised_loss_and_gradient(
                    &checkpoint.actor,
                    &example.inputs,
                    &example.mask,
                    example.action,
                )?;
                for (total, value) in gradient.iter_mut().zip(current) {
                    *total += f64::from(value);
                }
            }
            let gradient: Vec<f32> = gradient
                .into_iter()
                .map(|value| (value / batch.len() as f64) as f32)
                .collect();
            checkpoint.actor_optimizer.update(
                &mut checkpoint.actor.parameters,
                &gradient,
                checkpoint.config.learning_rate,
                1.0,
            )?;
        }
    }
    Ok(())
}

fn training_episode_diagnostics(
    case: &ScenarioCase,
    summary: &ach_minibar::EpisodeSummary,
    decisions: &[PolicyDecision],
    side: usize,
    components: &RewardComponents,
) -> Result<serde_json::Value, String> {
    let outcome = summary
        .outcomes
        .iter()
        .find(|outcome| outcome.side as usize == side)
        .ok_or("diagnostic rollout omitted the controlled side outcome")?;
    let requested = case.config.bots[side].mission;
    let mut action_counts = [0_usize; 4];
    let mut entropy_sum = 0.0;
    let mut unforced = 0;
    for decision in decisions {
        if decision.mask.iter().filter(|enabled| **enabled).count() > 1 {
            unforced += 1;
            action_counts[decision.action] += 1;
            let probabilities =
                ach_core::platoon_policy::probabilities(&decision.logits, &decision.mask)
                    .map_err(display_err)?;
            entropy_sum -= probabilities
                .iter()
                .filter(|p| **p > 0.0)
                .map(|p| f64::from(*p) * f64::from(*p).ln())
                .sum::<f64>();
        }
    }
    // A switch is a change of chosen action, not the initial plan selection.
    let switches = count_plan_switches(decisions);
    let profile = components.profile;
    let score = components.total;
    let mut row = serde_json::json!({
        "scenario": case.source,
        "seed": summary.seed,
        "requested_mission": requested,
        "final_mission": outcome.mission,
        "raw_success": outcome.success,
        "qualified_success": reward::goal_qualified_for(
            profile,
            outcome,
            requested,
            case.initial_combat,
        ),
        "actor_completed": outcome.actor_completed,
        "score": score,
        "losses": outcome.losses,
        "raid_target_damage_fraction": outcome.raid_target_damage_fraction,
        "ticks": summary.ticks,
        "trace_count": decisions.len(),
        "forced_count": decisions.len() - unforced,
        "unforced_count": unforced,
        "unforced_action_counts": action_counts,
        "mean_unforced_entropy": (unforced > 0).then(|| entropy_sum / unforced as f64),
        "plan_switch_count": switches,
    });
    if !profile.is_legacy() {
        row["reward_profile"] = serde_json::json!(profile.name());
        row["reward_components"] = serde_json::to_value(components).map_err(display_err)?;
    }
    Ok(row)
}

fn diagnostic_statistics(values: impl IntoIterator<Item = f64>) -> serde_json::Value {
    let values: Vec<_> = values.into_iter().collect();
    let count = values.len();
    let mean = (count > 0).then(|| values.iter().sum::<f64>() / count as f64);
    let stddev = mean.map(|mean| {
        (values
            .iter()
            .map(|value| (value - mean).powi(2))
            .sum::<f64>()
            / count as f64)
            .sqrt()
    });
    serde_json::json!({
        "count": count,
        "mean": mean,
        "stddev": stddev,
        "min": values.iter().copied().reduce(f64::min),
        "max": values.iter().copied().reduce(f64::max),
        "negative_count": values.iter().filter(|value| **value < 0.0).count(),
        "zero_count": values.iter().filter(|value| **value == 0.0).count(),
        "positive_count": values.iter().filter(|value| **value > 0.0).count(),
    })
}

fn ppo_diagnostics_before_update(
    samples: &[PpoSample],
    critic: &DensePolicy,
) -> Result<serde_json::Value, String> {
    let values: Vec<f64> = samples
        .iter()
        .map(|sample| {
            critic
                .logits(&sample.decision.inputs)
                .map(|v| f64::from(v[0]))
                .map_err(display_err)
        })
        .collect::<Result<_, _>>()?;
    let mse = values
        .iter()
        .zip(samples)
        .map(|(value, sample)| (value - f64::from(sample.return_target)).powi(2))
        .sum::<f64>()
        / samples.len() as f64;
    Ok(serde_json::json!({
        "raw_actor_advantage": diagnostic_statistics(samples.iter()
            .filter(|sample| sample.actor_eligible).map(|sample| f64::from(sample.advantage))),
        "critic_value_before_update": diagnostic_statistics(values),
        "critic_return_target": diagnostic_statistics(samples.iter().map(|sample| f64::from(sample.return_target))),
        "critic_mse_before_update": mse,
    }))
}

fn ppo_diagnostics_after_update(
    samples: &[PpoSample],
    actor: &DensePolicy,
    clip: f32,
) -> Result<serde_json::Value, String> {
    let mut count = 0;
    let mut clipped = 0;
    let mut kl_sum = 0.0;
    let mut ratio_sum = 0.0;
    let mut nonfinite_ratios = 0;
    for sample in samples.iter().filter(|sample| sample.actor_eligible) {
        let decision = &sample.decision;
        let new_log_probability = crate::gradient::action_log_probability(
            actor,
            &decision.inputs,
            &decision.mask,
            decision.action,
        )?;
        let log_ratio = new_log_probability - f64::from(decision.log_probability);
        let ratio = log_ratio.exp();
        count += 1;
        if ratio < 1.0 - f64::from(clip) || ratio > 1.0 + f64::from(clip) {
            clipped += 1;
        }
        if !ratio.is_finite() {
            nonfinite_ratios += 1;
        }
        ratio_sum += ratio;
        // Nonnegative sampled k3 KL estimate; not an exact distribution KL.
        kl_sum += ratio - 1.0 - log_ratio;
    }
    Ok(serde_json::json!({
        "actor_sample_count": count,
        "approx_kl": (count > 0 && nonfinite_ratios == 0).then(|| kl_sum / count as f64),
        "mean_probability_ratio": (count > 0 && nonfinite_ratios == 0).then(|| ratio_sum / count as f64),
        "clip_fraction": (count > 0).then(|| clipped as f64 / count as f64),
        "nonfinite_ratio_count": nonfinite_ratios,
    }))
}

fn train_ppo(
    checkpoint: &mut GradientCheckpoint,
    mut samples: Vec<PpoSample>,
) -> Result<PpoUpdate, String> {
    let tempered = checkpoint.config.tempered();
    let temperature = checkpoint.config.sampling_temperature;
    if samples.is_empty() {
        return Ok(PpoUpdate {
            diagnostics: None,
            actor_advantage: tempered.then(|| actor_advantage_counts(&[], &[])),
        });
    }
    let mut diagnostics = if checkpoint.config.diagnostics {
        Some(ppo_diagnostics_before_update(&samples, &checkpoint.critic)?)
    } else {
        None
    };
    let actor_advantages: Vec<f64> = samples
        .iter()
        .filter(|sample| sample.actor_eligible)
        .map(|sample| f64::from(sample.advantage))
        .collect();
    let raw_actor_advantages: Option<Vec<f32>> = tempered.then(|| {
        samples
            .iter()
            .filter(|sample| sample.actor_eligible)
            .map(|sample| sample.advantage)
            .collect()
    });
    if !actor_advantages.is_empty() {
        let mean = actor_advantages.iter().sum::<f64>() / actor_advantages.len() as f64;
        let variance = actor_advantages
            .iter()
            .map(|value| (value - mean).powi(2))
            .sum::<f64>()
            / actor_advantages.len() as f64;
        let stddev = variance.sqrt().max(1.0e-6);
        for sample in samples.iter_mut().filter(|sample| sample.actor_eligible) {
            sample.advantage = ((f64::from(sample.advantage) - mean) / stddev) as f32;
        }
    }
    let actor_advantage = raw_actor_advantages.map(|raw| {
        let standardized: Vec<f32> = samples
            .iter()
            .filter(|sample| sample.actor_eligible)
            .map(|sample| sample.advantage)
            .collect();
        actor_advantage_counts(&raw, &standardized)
    });
    for _ in 0..checkpoint.config.epochs {
        let mut indices: Vec<_> = (0..samples.len()).collect();
        checkpoint.rng.shuffle(&mut indices);
        for batch in indices.chunks(checkpoint.config.batch_size) {
            // Re-derived per minibatch: the base actor changes after each step.
            let sampled_actor = actor_view(&checkpoint.actor, temperature)?;
            let mut actor_gradient = vec![0.0_f64; checkpoint.actor.parameters.len()];
            let mut critic_gradient = vec![0.0_f64; checkpoint.critic.parameters.len()];
            let mut actor_examples = 0;
            for &index in batch {
                let sample = &samples[index];
                let decision = &sample.decision;
                if sample.actor_eligible {
                    let (_, actor) = ppo_loss_and_gradient(
                        &sampled_actor,
                        &decision.inputs,
                        &decision.mask,
                        decision.action,
                        decision.log_probability,
                        sample.advantage,
                        checkpoint.config.clip,
                        checkpoint.config.entropy,
                    )?;
                    actor_examples += 1;
                    for (total, value) in actor_gradient.iter_mut().zip(actor) {
                        *total += f64::from(value);
                    }
                }
                let (_, critic) = value_loss_and_gradient(
                    &checkpoint.critic,
                    &decision.inputs,
                    sample.return_target,
                )?;
                for (total, value) in critic_gradient.iter_mut().zip(critic) {
                    *total += f64::from(value);
                }
            }
            let mut actor_gradient: Vec<f64> = actor_gradient
                .into_iter()
                .map(|value| value / actor_examples.max(1) as f64)
                .collect();
            if tempered {
                pull_back_final_layer(&mut actor_gradient, &checkpoint.actor, temperature)?;
            }
            let actor_gradient: Vec<f32> = actor_gradient
                .into_iter()
                .map(|value| value as f32)
                .collect();
            let critic_gradient: Vec<f32> = critic_gradient
                .into_iter()
                .map(|value| (value / batch.len() as f64) as f32)
                .collect();
            let reference_zero_gradient = checkpoint.config.actor_advantage_baseline
                == ActorAdvantageBaseline::InitialReference
                && checkpoint.config.entropy == 0.0
                && actor_gradient.iter().all(|value| *value == 0.0);
            if actor_examples > 0 && !reference_zero_gradient {
                checkpoint.actor_optimizer.update(
                    &mut checkpoint.actor.parameters,
                    &actor_gradient,
                    checkpoint.config.learning_rate,
                    1.0,
                )?;
            }
            checkpoint.critic_optimizer.update(
                &mut checkpoint.critic.parameters,
                &critic_gradient,
                checkpoint.config.critic_learning_rate,
                1.0,
            )?;
        }
    }
    if let Some(observer) = &mut diagnostics {
        let sampled_actor = actor_view(&checkpoint.actor, temperature)?;
        observer["post_update"] =
            ppo_diagnostics_after_update(&samples, &sampled_actor, checkpoint.config.clip)?;
    }
    Ok(PpoUpdate {
        diagnostics,
        actor_advantage,
    })
}

fn append_gradient_history(output: &Path, row: &serde_json::Value) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(output.join("training.jsonl"))
        .map_err(display_err)?;
    serde_json::to_writer(&mut file, row).map_err(display_err)?;
    file.write_all(b"\n").map_err(display_err)
}

fn reconcile_gradient_history(run_dir: &Path, completed_iterations: usize) -> Result<(), String> {
    let path = run_dir.join("training.jsonl");
    if !path.exists() {
        return if completed_iterations == 0 {
            Ok(())
        } else {
            Err("gradient checkpoint has committed iterations but no training history".into())
        };
    }
    let contents = fs::read_to_string(&path).map_err(display_err)?;
    let reconciled = reconcile_gradient_history_contents(&contents, completed_iterations)?;
    if reconciled != contents {
        atomic_write(&path, reconciled.as_bytes())?;
    }
    Ok(())
}

fn reconcile_gradient_history_contents(
    contents: &str,
    completed_iterations: usize,
) -> Result<String, String> {
    let mut expected_iteration = 1_usize;
    let mut committed = String::new();
    let mut lines = contents.split_inclusive('\n').peekable();
    while let Some(raw_line) = lines.next() {
        let is_last = lines.peek().is_none();
        let has_newline = raw_line.ends_with('\n');
        let line = raw_line.trim_end_matches('\n').trim_end_matches('\r');
        let parsed = serde_json::from_str::<serde_json::Value>(line);
        let row = match parsed {
            Ok(row) => row,
            Err(_) if is_last && !has_newline && expected_iteration > completed_iterations => {
                break;
            }
            Err(error) => {
                return Err(format!(
                    "invalid committed gradient history row {}: {error}",
                    expected_iteration
                ));
            }
        };
        let Some(iteration) = row
            .get("iteration")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| usize::try_from(value).ok())
        else {
            return Err(format!(
                "gradient history row {} has no valid iteration",
                expected_iteration
            ));
        };
        if iteration > completed_iterations {
            if expected_iteration <= completed_iterations {
                return Err(format!(
                    "gradient history gap before uncommitted iteration {iteration}: expected {expected_iteration}"
                ));
            }
            break;
        }
        if iteration != expected_iteration {
            return Err(format!(
                "gradient history iteration mismatch: expected {expected_iteration}, found {iteration}"
            ));
        }
        let valid_score = row
            .get("train_rollout_score_before_update")
            .and_then(serde_json::Value::as_f64)
            .is_some_and(f64::is_finite);
        let algorithm = match row.get("algorithm").and_then(serde_json::Value::as_str) {
            Some("imitation") => Some(GradientAlgorithm::Imitation),
            Some("ppo") => Some(GradientAlgorithm::Ppo),
            _ => None,
        };
        let valid_behavior = algorithm.is_some_and(|algorithm| {
            serde_json::to_value(RolloutBehavior::for_iteration(algorithm, iteration - 1))
                .ok()
                .as_ref()
                == row.get("rollout_behavior")
        });
        if !row.is_object() || !valid_score || !valid_behavior {
            return Err(format!(
                "gradient history iteration {iteration} is missing valid algorithm, rollout score, or behavior"
            ));
        }
        committed.push_str(line);
        committed.push('\n');
        expected_iteration = expected_iteration
            .checked_add(1)
            .ok_or("gradient history iteration overflow")?;
    }
    if expected_iteration <= completed_iterations {
        return Err(format!(
            "gradient history ends before committed iteration {completed_iterations}"
        ));
    }
    Ok(committed)
}

fn save_gradient_artifacts(output: &Path, checkpoint: &GradientCheckpoint) -> Result<(), String> {
    atomic_write(
        &output.join("best-policy.json"),
        checkpoint
            .best_actor
            .to_json()
            .map_err(display_err)?
            .as_bytes(),
    )?;
    atomic_write(
        &output.join("checkpoint.json"),
        &serde_json::to_vec_pretty(checkpoint).map_err(display_err)?,
    )?;
    save_gradient_report(output, checkpoint, None)
}

fn save_gradient_report(
    output: &Path,
    checkpoint: &GradientCheckpoint,
    archived_iteration: Option<usize>,
) -> Result<(), String> {
    let mut report = serde_json::json!({
        "schema_version": checkpoint.schema_version,
        "build_identity": checkpoint.build_identity,
        "config": checkpoint.config,
        "input_fingerprint": checkpoint.input_fingerprint,
        "bundle_inputs": checkpoint.bundle_inputs,
        "completed_iterations": checkpoint.completed_iterations,
        "best_iteration": checkpoint.best_iteration,
        "best_development_score": checkpoint.best_development_score,
        "best_train_rollout_score_before_update": checkpoint.best_train_rollout_score_before_update,
        "best_train_rollout_behavior": checkpoint.best_train_rollout_behavior,
        "completed_episodes": checkpoint.completed_episodes,
        "native_ticks": checkpoint.native_ticks,
        "best_model": checkpoint.best_actor,
        "baselines": checkpoint.baselines,
        "promotion_status": "unpromoted",
        "reward_contract": reward::gradient_contract(checkpoint.config.reward_profile),
        "imitation_examples": checkpoint.imitation_examples.len(),
        "teacher_label_origin": checkpoint.config.teacher,
    });
    if let Some(reference) = &checkpoint.initial_reference {
        report["initial_reference"] = serde_json::to_value(reference).map_err(display_err)?;
        report["actor_advantage_baseline"] = "initial_reference".into();
        report["actor_advantage_contract"] = "actor-only (sampled terminal score - frozen initial greedy case/seed score)/1000, f64 subtraction then f32; GAE critic targets unchanged; eligible-sample standardization can erase uniform deltas; fixed-baseline expectation applies to unclipped on-policy gradients, not arbitrary multi-epoch clipped PPO".into();
    }
    if checkpoint.config.actor_archive_interval > 0 {
        let mut archive =
            reported_actor_archive_summary(output, checkpoint.config.actor_archive_interval)?;
        if let Some(iteration) = archived_iteration {
            validate_actor_archive(output, checkpoint, iteration)?;
            match archive.latest_iteration {
                Some(latest) if latest == iteration => {}
                Some(latest) if latest < iteration => {
                    archive.count = archive
                        .count
                        .checked_add(1)
                        .ok_or("actor archive count overflow")?;
                    archive.latest_iteration = Some(iteration);
                }
                None => {
                    archive.count = 1;
                    archive.latest_iteration = Some(iteration);
                }
                Some(_) => return Err("actor archives cannot be reported out of order".into()),
            }
        }
        report["actor_archive"] = serde_json::json!({
            "interval": checkpoint.config.actor_archive_interval,
            "count": archive.count,
            "latest_iteration": archive.latest_iteration,
            "maximum_count": MAX_GRADIENT_ITERATIONS + 1,
            "metadata_schema_version": 1,
        });
    }
    atomic_write(
        &output.join("report.json"),
        &serde_json::to_vec_pretty(&report).map_err(display_err)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_actor_accepts_exact_v2_schema_and_critic_inherits_it() {
        let path = std::env::temp_dir().join(format!(
            "ach-gradient-v2-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let model = platoon_policy::new_model_v2(8).unwrap();
        fs::write(&path, model.to_json().unwrap()).unwrap();
        let config = GradientTrainingConfig {
            hidden: 8,
            initial_policy: Some(path.clone()),
            ..Default::default()
        };
        let loaded = initial_actor(&config, &mut DeterministicRng::new(5)).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(loaded, model);
        let critic = new_critic(&loaded, &mut DeterministicRng::new(7)).unwrap();
        assert_eq!(critic.feature_schema, loaded.feature_schema);
        assert_eq!(critic.input_names, loaded.input_names);
    }

    fn history_row(iteration: u64, behavior: &str) -> String {
        serde_json::json!({
            "iteration": iteration,
            "algorithm": "imitation",
            "train_rollout_score_before_update": 12.5,
            "rollout_behavior": behavior,
        })
        .to_string()
    }

    #[test]
    fn resume_trims_uncommitted_future_rows_and_partial_tail() {
        let row1 = history_row(1, "teacher");
        let row2 = history_row(2, "greedy");
        let future = history_row(3, "greedy");
        let contents = format!("{row1}\n{row2}\n{future}\n{{\"iteration\":");

        let dir = std::env::temp_dir().join(format!(
            "ach-gradient-history-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("training.jsonl"), &contents).unwrap();
        reconcile_gradient_history(&dir, 2).unwrap();
        let reconciled = fs::read_to_string(dir.join("training.jsonl")).unwrap();
        assert_eq!(reconciled, format!("{row1}\n{row2}\n"));
        fs::remove_dir_all(dir).unwrap();

        let partial = format!("{row1}\n{row2}\n{{\"iteration\":");
        assert_eq!(
            reconcile_gradient_history_contents(&partial, 2).unwrap(),
            format!("{row1}\n{row2}\n")
        );
    }

    #[test]
    fn resume_keeps_clean_history_and_rejects_invalid_committed_rows() {
        let row1 = history_row(1, "teacher");
        let row2 = history_row(2, "greedy");
        let clean = format!("{row1}\n{row2}\n");
        assert_eq!(
            reconcile_gradient_history_contents(&clean, 2).unwrap(),
            clean
        );

        for invalid in [
            format!("{row1}\n{}\n", history_row(1, "teacher")),
            format!("{row1}\n{}\n", history_row(3, "greedy")),
            format!("{row1}\nnot-json\n{row2}\n"),
            format!(
                "{row1}\n{}\n",
                serde_json::json!({
                    "iteration": 2,
                    "algorithm": "imitation",
                    "train_rollout_score_before_update": "not-a-score",
                    "rollout_behavior": "greedy"
                })
            ),
        ] {
            assert!(
                reconcile_gradient_history_contents(&invalid, 2).is_err(),
                "expected invalid committed history to fail: {invalid}"
            );
        }
        assert!(reconcile_gradient_history_contents(&clean, 3).is_err());
    }

    #[test]
    fn gae_propagates_terminal_reward_with_discount_and_lambda() {
        let (advantages, returns) = generalized_advantages(&[0.0, 1.0], &[0.5, 0.25], 0.9, 0.8);
        assert!((advantages[1] - 0.75).abs() < 1.0e-6);
        assert!((returns[1] - 1.0).abs() < 1.0e-6);
        assert!((advantages[0] - 0.265).abs() < 1.0e-6);
        assert!((returns[0] - 0.765).abs() < 1.0e-6);
    }

    #[test]
    fn undiscounted_terminal_credit_is_return_minus_arbitrary_critic() {
        let critic = DensePolicy {
            schema_version: 1,
            feature_schema: "test".into(),
            input_names: vec!["x".into()],
            action_names: vec!["value".into()],
            hidden: 0,
            parameters: vec![0.3, -0.7],
        };
        let mut decisions = vec![
            policy_decision(0, 0, [true; 4], PolicyBehavior::Sampled),
            policy_decision(0, 1, [true, false, false, false], PolicyBehavior::Sampled),
            policy_decision(0, 60, [true; 4], PolicyBehavior::Sampled),
        ];
        for (decision, x) in decisions.iter_mut().zip([-0.8, 0.25, 0.9]) {
            decision.inputs[0] = x;
        }
        let samples = episode_ppo_samples(decisions, 1.2, &critic, 1.0, 1.0).unwrap();
        for sample in &samples {
            let value = critic.logits(&sample.decision.inputs).unwrap()[0];
            assert!((sample.advantage - (1.2 - value)).abs() < 1.0e-6);
            assert!((sample.return_target - 1.2).abs() < 1.0e-6);
        }
        assert!(samples[0].actor_eligible && samples[2].actor_eligible);
        assert!(!samples[1].actor_eligible);
    }

    #[test]
    fn diagnostic_statistics_keep_forced_critic_rows_and_measure_known_policy_ratio() {
        let actor = DensePolicy::zeroed(
            "test",
            vec!["x".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            0,
        )
        .unwrap();
        let mut critic =
            DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
        critic.parameters = vec![0.0, 1.0];
        let mut sampled = policy_decision(0, 0, [true; 4], PolicyBehavior::Sampled);
        sampled.log_probability = (0.125_f32).ln();
        let samples = vec![
            PpoSample {
                decision: sampled,
                advantage: 1.0,
                return_target: 1.5,
                actor_eligible: true,
            },
            PpoSample {
                decision: policy_decision(
                    0,
                    6,
                    [true, false, false, false],
                    PolicyBehavior::Sampled,
                ),
                advantage: -0.5,
                return_target: 0.0,
                actor_eligible: false,
            },
        ];
        let before = ppo_diagnostics_before_update(&samples, &critic).unwrap();
        assert_eq!(before["raw_actor_advantage"]["count"], 1);
        assert_eq!(before["raw_actor_advantage"]["mean"], 1.0);
        assert_eq!(before["raw_actor_advantage"]["positive_count"], 1);
        assert_eq!(before["critic_return_target"]["count"], 2);
        assert_eq!(before["critic_mse_before_update"], 0.625);
        let after = ppo_diagnostics_after_update(&samples, &actor, 0.2).unwrap();
        assert_eq!(after["actor_sample_count"], 1);
        assert_eq!(after["clip_fraction"], 1.0);
        assert!((after["mean_probability_ratio"].as_f64().unwrap() - 2.0).abs() < 1.0e-6);
        assert!((after["approx_kl"].as_f64().unwrap() - (1.0 - 2.0_f64.ln())).abs() < 1.0e-6);
        assert_eq!(diagnostic_statistics([])["mean"], serde_json::Value::Null);
    }

    #[test]
    fn diagnostics_config_is_opt_in_and_omitted_when_disabled() {
        let default: GradientTrainingConfig = serde_json::from_str("{}").unwrap();
        assert!(!default.diagnostics);
        assert!(
            serde_json::to_value(default)
                .unwrap()
                .get("diagnostics")
                .is_none()
        );
    }

    #[test]
    fn deterministic_rng_restores_sampling_and_shuffle_stream() {
        let mut first = DeterministicRng::new(23);
        let prefix = first.next_u64();
        let saved = serde_json::to_vec(&first).unwrap();
        let mut resumed: DeterministicRng = serde_json::from_slice(&saved).unwrap();
        let mut lhs = vec![0, 1, 2, 3, 4, 5, 6];
        let mut rhs = lhs.clone();
        first.shuffle(&mut lhs);
        resumed.shuffle(&mut rhs);
        assert_ne!(prefix, 0);
        assert_eq!(lhs, rhs);
        assert_eq!(first.next_u64(), resumed.next_u64());
    }

    fn policy_decision(
        side: u8,
        tick: u64,
        mask: [bool; 4],
        behavior: PolicyBehavior,
    ) -> PolicyDecision {
        PolicyDecision {
            side,
            tick: ach_core::Tick(tick),
            mission: ach_core::MissionKey {
                id: ach_core::MissionId(1),
                revision: 0,
            },
            inputs: vec![0.5],
            logits: vec![0.0; 4],
            mask,
            action: mask.iter().position(|enabled| *enabled).unwrap(),
            log_probability: -0.5,
            teacher_action: mask.iter().position(|enabled| *enabled).unwrap(),
            behavior,
        }
    }

    #[test]
    fn only_controlled_side_decisions_enter_training_batches() {
        let decisions = vec![
            policy_decision(0, 1, [true, true, false, false], PolicyBehavior::Sampled),
            policy_decision(1, 1, [true, true, false, false], PolicyBehavior::Sampled),
            policy_decision(0, 2, [true, false, false, false], PolicyBehavior::Greedy),
        ];
        let controlled = controlled_policy_decisions(decisions, 0);
        assert_eq!(controlled.len(), 2);
        assert!(controlled.iter().all(|decision| decision.side == 0));
    }

    #[test]
    fn forced_steps_stay_in_gae_but_are_excluded_from_actor_updates() {
        let actor = DensePolicy::zeroed(
            "test",
            vec!["x".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            0,
        )
        .unwrap();
        let critic =
            DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
        let controlled = controlled_policy_decisions(
            vec![
                policy_decision(0, 1, [true, true, false, false], PolicyBehavior::Sampled),
                policy_decision(0, 2, [true, false, false, false], PolicyBehavior::Sampled),
                policy_decision(0, 3, [true, false, false, false], PolicyBehavior::Greedy),
            ],
            0,
        );
        let samples = episode_ppo_samples(controlled, 1.0, &critic, 0.9, 0.8).unwrap();
        assert_eq!(samples.len(), 3);
        assert_eq!(
            samples
                .iter()
                .map(|sample| sample.actor_eligible)
                .collect::<Vec<_>>(),
            vec![true, false, false]
        );
        assert!((samples[0].return_target - 0.72_f32.powi(2)).abs() < 1.0e-6);
        assert_eq!(samples[2].return_target, 1.0);

        let mut config = GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            epochs: 1,
            batch_size: 3,
            ..GradientTrainingConfig::default()
        };
        config.learning_rate = 0.01;
        let mut checkpoint = GradientCheckpoint {
            schema_version: GRADIENT_CHECKPOINT_VERSION,
            build_identity: serde_json::Value::Null,
            config,
            input_fingerprint: String::new(),
            bundle_inputs: Vec::new(),
            actor: actor.clone(),
            critic,
            actor_optimizer: Adam::new(actor.parameters.len()),
            critic_optimizer: Adam::new(2),
            rng: DeterministicRng::new(2),
            completed_iterations: 0,
            best_development_score: 0.0,
            best_train_rollout_score_before_update: 0.0,
            best_train_rollout_behavior: RolloutBehavior::Greedy,
            best_iteration: 0,
            best_actor: actor.clone(),
            completed_episodes: 0,
            native_ticks: 0,
            imitation_examples: Vec::new(),
            baselines: Vec::new(),
            initial_reference: None,
        };
        train_ppo(&mut checkpoint, samples[1..].to_vec()).unwrap();
        assert_eq!(checkpoint.actor.parameters, actor.parameters);
        assert_eq!(checkpoint.actor_optimizer.step(), 0);
        assert_eq!(checkpoint.critic_optimizer.step(), 1);
    }

    #[test]
    fn initial_reference_delta_uses_f64_and_changes_only_eligible_actor_advantages() {
        let critic =
            DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
        let decisions = vec![
            policy_decision(0, 1, [true, true, false, false], PolicyBehavior::Sampled),
            policy_decision(0, 2, [true, false, false, false], PolicyBehavior::Sampled),
            policy_decision(0, 3, [true, true, false, false], PolicyBehavior::Greedy),
        ];
        let before = episode_ppo_samples(decisions, 1.0, &critic, 0.9, 0.8).unwrap();
        let mut samples = before.clone();
        let sampled = 1020.00001;
        let reference = 1020.0;
        assert_eq!(
            sampled as f32 - reference as f32,
            0.0,
            "narrowing first would erase the change"
        );
        apply_initial_reference_advantage(&mut samples, sampled, reference).unwrap();
        assert_eq!(samples.len(), 3);
        assert!(samples[0].advantage > 0.0);
        assert_eq!(
            samples[0].advantage,
            ((sampled - reference) / 1000.0) as f32
        );
        assert!((samples[0].return_target - 0.72_f32.powi(2)).abs() < 1.0e-6);
        assert_eq!(samples[2].return_target, 1.0);
        for (old, new) in before.iter().zip(&samples) {
            assert_eq!(old.decision, new.decision);
            assert_eq!(old.return_target, new.return_target);
            assert_eq!(old.actor_eligible, new.actor_eligible);
            if !old.actor_eligible {
                assert_eq!(old.advantage, new.advantage);
            }
        }
        assert!(apply_initial_reference_advantage(&mut samples, f64::INFINITY, reference).is_err());
    }

    #[test]
    fn fixed_bernoulli_baseline_preserves_unclipped_expected_score_gradient() {
        let p = 0.6_f64;
        for baseline in [0.0, 0.3, 0.8, 1.2] {
            let expected = p * (1.0 - baseline) * (1.0 - p) + (1.0 - p) * -baseline * -p;
            assert!((expected - p * (1.0 - p)).abs() < 1.0e-14);
        }
    }

    #[test]
    fn initial_reference_zero_delta_skips_actor_adam_with_stale_momentum() {
        let actor = DensePolicy::zeroed(
            "test",
            vec!["x".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            0,
        )
        .unwrap();
        let critic =
            DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
        let mut checkpoint = GradientCheckpoint {
            schema_version: GRADIENT_CHECKPOINT_VERSION,
            build_identity: serde_json::Value::Null,
            config: GradientTrainingConfig {
                algorithm: GradientAlgorithm::Ppo,
                epochs: 2,
                batch_size: 4,
                entropy: 0.0,
                actor_advantage_baseline: ActorAdvantageBaseline::InitialReference,
                ..Default::default()
            },
            input_fingerprint: String::new(),
            bundle_inputs: vec![],
            actor: actor.clone(),
            critic,
            actor_optimizer: Adam::new(actor.parameters.len()),
            critic_optimizer: Adam::new(2),
            rng: DeterministicRng::new(2),
            completed_iterations: 0,
            best_development_score: 0.0,
            best_train_rollout_score_before_update: 0.0,
            best_train_rollout_behavior: RolloutBehavior::Greedy,
            best_iteration: 0,
            best_actor: actor,
            completed_episodes: 0,
            native_ticks: 0,
            imitation_examples: vec![],
            baselines: vec![],
            initial_reference: None,
        };
        // Seed real Adam moments before the zero-gradient batch.
        checkpoint
            .actor_optimizer
            .update(&mut checkpoint.actor.parameters, &[0.5; 8], 0.01, 1.0)
            .unwrap();
        let actor_before = checkpoint.actor.clone();
        let optimizer_before = checkpoint.actor_optimizer.clone();
        let mut default = checkpoint.clone();
        default.config.actor_advantage_baseline = ActorAdvantageBaseline::Gae;
        let samples = vec![PpoSample {
            decision: policy_decision(0, 0, [true, true, true, true], PolicyBehavior::Sampled),
            advantage: 0.0,
            return_target: 1.0,
            actor_eligible: true,
        }];
        train_ppo(&mut checkpoint, samples.clone()).unwrap();
        assert_eq!(checkpoint.actor, actor_before);
        assert_eq!(checkpoint.actor_optimizer, optimizer_before);
        assert_eq!(checkpoint.critic_optimizer.step(), 2, "critic still trains");
        let mut uniform = checkpoint.clone();
        let mut common_improvement = vec![samples[0].clone(); 3];
        for sample in &mut common_improvement {
            sample.advantage = 2.0;
        }
        train_ppo(&mut uniform, common_improvement).unwrap();
        assert_eq!(
            uniform.actor, actor_before,
            "standardization erases a uniform positive delta"
        );
        assert_eq!(uniform.actor_optimizer, optimizer_before);
        train_ppo(&mut default, samples).unwrap();
        assert_ne!(
            default.actor.parameters, actor_before.parameters,
            "GAE retains old zero-gradient momentum behavior"
        );
        assert_eq!(default.actor_optimizer.step(), optimizer_before.step() + 2);
    }

    #[test]
    fn xavier_hidden_policy_learns_opposite_actions_for_distinct_inputs() {
        let mut rng = DeterministicRng::new(731);
        let mut model = DensePolicy::zeroed(
            "conditional-test-v1",
            vec!["x".into(), "y".into()],
            vec!["left".into(), "up".into(), "right".into(), "down".into()],
            4,
        )
        .unwrap();
        xavier_initialize(&mut model, &mut rng);
        let initial_parameters = model.parameters.clone();
        let examples = [(vec![1.0, 0.0], 0_usize), (vec![0.0, 1.0], 1_usize)];
        let mask = [true; 4];
        let loss_on_examples = |candidate: &DensePolicy| {
            examples
                .iter()
                .map(|(input, target)| {
                    supervised_loss_and_gradient(candidate, input, &mask, *target)
                        .unwrap()
                        .0
                })
                .sum::<f64>()
                / examples.len() as f64
        };
        let initial_loss = loss_on_examples(&model);
        let mut optimizer = Adam::new(model.parameters.len());
        for _ in 0..200 {
            for (input, target) in &examples {
                let (_, gradient) =
                    supervised_loss_and_gradient(&model, input, &mask, *target).unwrap();
                optimizer
                    .update(&mut model.parameters, &gradient, 0.03, 1.0)
                    .unwrap();
            }
        }
        assert!(loss_on_examples(&model) < initial_loss * 0.2);
        for (input, target) in &examples {
            let probabilities = crate::gradient::action_distribution(&model, input, &mask).unwrap();
            assert!(probabilities[*target] > 0.8);
        }
        let inputs_per_hidden_row = model.input_names.len() + 1;
        let output_start = model.hidden * inputs_per_hidden_row;
        let has_changed_nonbias = (0..model.parameters.len()).any(|index| {
            let is_bias = if index < output_start {
                index % inputs_per_hidden_row == 0
            } else {
                (index - output_start).is_multiple_of(model.hidden + 1)
            };
            !is_bias && model.parameters[index] != initial_parameters[index]
        });
        assert!(
            has_changed_nonbias,
            "conditional learning must change a non-bias weight"
        );
    }

    // ---- ACH-976: consistent sparse-deviation sampling temperature ----

    fn temperature_policy(hidden: usize) -> DensePolicy {
        let mut model = DensePolicy::zeroed(
            "temperature-test",
            vec!["x".into(), "y".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            hidden,
        )
        .unwrap();
        for (index, parameter) in model.parameters.iter_mut().enumerate() {
            *parameter = ((index as f32) * 0.37).sin() * 0.6;
        }
        model
    }

    #[test]
    fn tempered_actor_divides_only_the_final_layer_and_scales_logits() {
        let inputs = [0.4_f32, -0.2];
        let mask = [true, false, true, true];
        for hidden in [0, 2] {
            let base = temperature_policy(hidden);
            let tempered = tempered_actor(&base, 0.25).unwrap();
            let start = hidden * (inputs.len() + 1);
            assert_eq!(tempered.parameters[..start], base.parameters[..start]);
            for (scaled, original) in tempered.parameters[start..]
                .iter()
                .zip(&base.parameters[start..])
            {
                assert_eq!(*scaled, original * 4.0, "final biases and weights / T");
            }
            assert_eq!(tempered.hidden, base.hidden);
            assert_eq!(tempered.input_names, base.input_names);
            let logits = base.logits(&inputs).unwrap();
            let scaled = tempered.logits(&inputs).unwrap();
            for (hot, original) in scaled.iter().zip(&logits) {
                assert!(
                    (hot - original * 4.0).abs() <= 1.0e-5 * (1.0 + original.abs() * 4.0),
                    "hidden={hidden}: {hot} vs {original}/T"
                );
            }
            // Masked probabilities are softmax(logits / T); argmax is invariant.
            let probabilities = ach_core::platoon_policy::probabilities(&scaled, &mask).unwrap();
            let enabled: Vec<usize> = (0..4).filter(|i| mask[*i]).collect();
            let peak = enabled
                .iter()
                .map(|i| f64::from(logits[*i]) / 0.25)
                .fold(f64::NEG_INFINITY, f64::max);
            let total: f64 = enabled
                .iter()
                .map(|i| (f64::from(logits[*i]) / 0.25 - peak).exp())
                .sum();
            for i in enabled {
                let expected = (f64::from(logits[i]) / 0.25 - peak).exp() / total;
                assert!((f64::from(probabilities[i]) - expected).abs() < 1.0e-5);
            }
            assert_eq!(probabilities[1], 0.0);
            assert_eq!(
                base.choose(&inputs, &mask).unwrap(),
                tempered.choose(&inputs, &mask).unwrap()
            );
        }
        let base = temperature_policy(2);
        assert!(matches!(
            actor_view(&base, 1.0).unwrap(),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(matches!(
            actor_view(&base, 0.25).unwrap(),
            std::borrow::Cow::Owned(_)
        ));
        assert_eq!(*actor_view(&base, 1.0).unwrap(), base);
    }

    #[test]
    fn invalid_temperature_nonfinite_scaling_and_config_shape_are_refused() {
        let base = temperature_policy(2);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(tempered_actor(&base, bad).is_err(), "{bad}");
            assert!(actor_view(&base, bad).is_err(), "{bad}");
            let mut gradient = vec![0.0; base.parameters.len()];
            assert!(pull_back_final_layer(&mut gradient, &base, bad).is_err());
        }
        let mut overflow = base.clone();
        *overflow.parameters.last_mut().unwrap() = 3.0e38;
        assert!(tempered_actor(&overflow, 0.25).is_err(), "f32 overflow");
        let mut hidden_large = base.clone();
        hidden_large.parameters[0] = 3.0e38;
        assert!(
            tempered_actor(&hidden_large, 0.25).is_ok(),
            "hidden layers are never scaled"
        );
        let mut gradient = vec![0.0; base.parameters.len()];
        *gradient.last_mut().unwrap() = 1.0e38;
        assert!(pull_back_final_layer(&mut gradient, &base, 1.0e-3).is_err());
        assert!(pull_back_final_layer(&mut [0.0; 3], &base, 0.5).is_err());

        let ppo = |temperature| GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            train: vec!["train.json".into()],
            development: vec!["dev.json".into()],
            sampling_temperature: temperature,
            ..GradientTrainingConfig::default()
        };
        for good in [0.25, 1.0, 4.0] {
            ppo(good).validate_shape().unwrap();
        }
        for bad in [0.0, -0.5, f32::NAN, f32::INFINITY] {
            assert!(ppo(bad).validate_shape().is_err(), "{bad}");
        }
        let mut imitation = ppo(0.5);
        imitation.algorithm = GradientAlgorithm::Imitation;
        assert!(imitation.validate_shape().is_err());
        imitation.sampling_temperature = 1.0;
        imitation.validate_shape().unwrap();
    }

    #[test]
    fn pull_back_divides_only_final_layer_gradients() {
        for hidden in [0, 2] {
            let model = temperature_policy(hidden);
            let start = hidden * 3;
            let mut gradient = vec![1.0; model.parameters.len()];
            pull_back_final_layer(&mut gradient, &model, 0.25).unwrap();
            assert!(gradient[..start].iter().all(|g| *g == 1.0));
            assert!(gradient[start..].iter().all(|g| *g == 4.0));
        }
    }

    /// Loss and base-parameter gradient of the tempered PPO objective.
    #[allow(clippy::too_many_arguments)]
    fn tempered_ppo(
        base: &DensePolicy,
        temperature: f32,
        inputs: &[f32],
        mask: &[bool],
        action: usize,
        old_log_probability: f32,
        advantage: f32,
        entropy: f32,
        pull_back: bool,
    ) -> (f64, Vec<f64>) {
        let tempered = tempered_actor(base, temperature).unwrap();
        let (loss, gradient) = ppo_loss_and_gradient(
            &tempered,
            inputs,
            mask,
            action,
            old_log_probability,
            advantage,
            0.2,
            entropy,
        )
        .unwrap();
        let mut gradient: Vec<f64> = gradient.iter().map(|g| f64::from(*g)).collect();
        if pull_back {
            pull_back_final_layer(&mut gradient, base, temperature).unwrap();
        }
        (loss, gradient)
    }

    #[test]
    fn tempered_ppo_gradient_matches_finite_differences_through_hidden_and_output_parameters() {
        let inputs = [0.4_f32, -0.2];
        let mask = [true, false, true, true];
        let action = 2;
        let temperature = 0.25;
        for hidden in [0, 2] {
            let base = temperature_policy(hidden);
            let tempered = tempered_actor(&base, temperature).unwrap();
            let probability =
                crate::gradient::action_distribution(&tempered, &inputs, &mask).unwrap()[action];
            // (label, old-log-prob offset, advantage, policy branch is active)
            let cases = [
                ("unclipped positive", -0.05_f32, 0.7_f32, true),
                ("unclipped negative", 0.05, -0.7, true),
                ("clipped positive", -0.5, 0.7, false),
                ("clipped negative", 0.5, -0.7, false),
            ];
            for (label, offset, advantage, active) in cases {
                let old = probability.ln() + offset;
                let entropy = 0.13;
                let (_, analytic) = tempered_ppo(
                    &base,
                    temperature,
                    &inputs,
                    &mask,
                    action,
                    old,
                    advantage,
                    entropy,
                    true,
                );
                let (_, policy_only) = tempered_ppo(
                    &base,
                    temperature,
                    &inputs,
                    &mask,
                    action,
                    old,
                    advantage,
                    0.0,
                    true,
                );
                assert_eq!(
                    policy_only.iter().any(|g| g.abs() > 1.0e-4),
                    active,
                    "{label}: policy branch activity"
                );
                let objective = |candidate: &DensePolicy| {
                    tempered_ppo(
                        candidate,
                        temperature,
                        &inputs,
                        &mask,
                        action,
                        old,
                        advantage,
                        entropy,
                        true,
                    )
                    .0
                };
                let mut worst_naive = 0.0_f64;
                let (_, naive) = tempered_ppo(
                    &base,
                    temperature,
                    &inputs,
                    &mask,
                    action,
                    old,
                    advantage,
                    entropy,
                    false,
                );
                let start = hidden * (inputs.len() + 1);
                for index in 0..base.parameters.len() {
                    let epsilon = 1.0e-3;
                    let mut plus = base.clone();
                    plus.parameters[index] += epsilon;
                    let mut minus = base.clone();
                    minus.parameters[index] -= epsilon;
                    let numeric = (objective(&plus) - objective(&minus)) / f64::from(2.0 * epsilon);
                    let tolerance = 5.0e-3_f64.max(numeric.abs() * 5.0e-3);
                    assert!(
                        (numeric - analytic[index]).abs() < tolerance,
                        "{label} hidden={hidden} parameter {index} ({}): numeric {numeric} analytic {}",
                        if index < start {
                            "hidden layer"
                        } else {
                            "output layer"
                        },
                        analytic[index]
                    );
                    worst_naive = worst_naive.max((numeric - naive[index]).abs());
                }
                // Active policy branches differ by O(1); a clipped branch keeps
                // only the small entropy term, which still must be detectable.
                let floor = if active { 0.05 } else { 1.0e-3 };
                assert!(
                    worst_naive > floor,
                    "{label} hidden={hidden}: omitting the 1/T pull-back must be detectable ({worst_naive})"
                );
            }
        }
    }

    fn ppo_checkpoint(
        actor: &DensePolicy,
        critic: DensePolicy,
        config: GradientTrainingConfig,
    ) -> GradientCheckpoint {
        let critic_parameters = critic.parameters.len();
        GradientCheckpoint {
            schema_version: GRADIENT_CHECKPOINT_VERSION,
            build_identity: serde_json::Value::Null,
            config,
            input_fingerprint: String::new(),
            bundle_inputs: Vec::new(),
            actor: actor.clone(),
            critic,
            actor_optimizer: Adam::new(actor.parameters.len()),
            critic_optimizer: Adam::new(critic_parameters),
            rng: DeterministicRng::new(2),
            completed_iterations: 0,
            best_development_score: 0.0,
            best_train_rollout_score_before_update: 0.0,
            best_train_rollout_behavior: RolloutBehavior::Greedy,
            best_iteration: 0,
            best_actor: actor.clone(),
            completed_episodes: 0,
            native_ticks: 0,
            imitation_examples: Vec::new(),
            baselines: Vec::new(),
            initial_reference: None,
        }
    }

    fn single_input_actor(hidden: usize) -> DensePolicy {
        let mut actor = DensePolicy::zeroed(
            "test",
            vec!["x".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            hidden,
        )
        .unwrap();
        for (index, parameter) in actor.parameters.iter_mut().enumerate() {
            *parameter = ((index as f32) * 0.53).sin() * 0.7;
        }
        actor
    }

    /// Two eligible samples whose old log-probabilities are (almost) the
    /// tempered actor's, as a tempered rollout would have recorded them.
    fn tempered_samples(base: &DensePolicy, temperature: f32, offset: f32) -> Vec<PpoSample> {
        let tempered = tempered_actor(base, temperature).unwrap();
        let mask = [true, true, false, true];
        [(0_usize, 1.0_f32, 0.5_f32), (3, -0.5, -0.8)]
            .into_iter()
            .map(|(action, advantage, x)| {
                let mut decision = policy_decision(0, 0, mask, PolicyBehavior::Sampled);
                decision.inputs = vec![x];
                decision.action = action;
                decision.log_probability =
                    crate::gradient::action_distribution(&tempered, &decision.inputs, &mask)
                        .unwrap()[action]
                        .ln()
                        + offset;
                PpoSample {
                    decision,
                    advantage,
                    return_target: 0.4,
                    actor_eligible: true,
                }
            })
            .collect()
    }

    #[test]
    fn tempered_update_steps_the_base_actor_with_the_pulled_back_tempered_gradient() {
        let temperature = 0.25_f32;
        for hidden in [0, 2] {
            let base = single_input_actor(hidden);
            let critic =
                DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
            let config = |temperature| GradientTrainingConfig {
                algorithm: GradientAlgorithm::Ppo,
                epochs: 1,
                batch_size: 8,
                learning_rate: 0.05,
                entropy: 0.01,
                sampling_temperature: temperature,
                ..GradientTrainingConfig::default()
            };
            let samples = tempered_samples(&base, temperature, 0.03);

            let mut checkpoint = ppo_checkpoint(&base, critic.clone(), config(temperature));
            train_ppo(&mut checkpoint, samples.clone()).unwrap();

            // Independent re-derivation: standardize, differentiate the
            // tempered actor, divide final-layer entries by T, step the base.
            let raw: Vec<f64> = samples.iter().map(|s| f64::from(s.advantage)).collect();
            let mean = raw.iter().sum::<f64>() / raw.len() as f64;
            let deviation = (raw.iter().map(|v| (v - mean).powi(2)).sum::<f64>()
                / raw.len() as f64)
                .sqrt()
                .max(1.0e-6);
            let tempered = tempered_actor(&base, temperature).unwrap();
            let mut total = vec![0.0_f64; base.parameters.len()];
            for sample in &samples {
                let advantage = ((f64::from(sample.advantage) - mean) / deviation) as f32;
                let decision = &sample.decision;
                let (_, gradient) = ppo_loss_and_gradient(
                    &tempered,
                    &decision.inputs,
                    &decision.mask,
                    decision.action,
                    decision.log_probability,
                    advantage,
                    0.2,
                    0.01,
                )
                .unwrap();
                for (sum, value) in total.iter_mut().zip(gradient) {
                    *sum += f64::from(value);
                }
            }
            for value in &mut total {
                *value /= samples.len() as f64;
            }
            pull_back_final_layer(&mut total, &base, temperature).unwrap();
            let gradient: Vec<f32> = total.into_iter().map(|v| v as f32).collect();
            let mut expected = base.parameters.clone();
            Adam::new(expected.len())
                .update(&mut expected, &gradient, 0.05, 1.0)
                .unwrap();
            assert_eq!(checkpoint.actor.parameters, expected, "hidden={hidden}");
            assert_ne!(checkpoint.actor.parameters, base.parameters);
            assert_eq!(checkpoint.actor.hidden, base.hidden);
            assert_eq!(checkpoint.best_actor, base, "train_ppo never edits best");

            // The same samples at T=1 (default path) give a different update.
            let mut default = ppo_checkpoint(&base, critic, config(1.0));
            train_ppo(&mut default, samples).unwrap();
            assert_ne!(default.actor.parameters, checkpoint.actor.parameters);
        }
    }

    #[test]
    fn post_update_diagnostics_use_the_tempered_probabilities() {
        let temperature = 0.25_f32;
        let base = single_input_actor(2);
        let critic =
            DensePolicy::zeroed("test", vec!["x".into()], vec!["value".into()], 0).unwrap();
        let mut samples = tempered_samples(&base, temperature, 0.0);
        for sample in &mut samples {
            sample.advantage = 0.0; // zero gradient: the actor stays at the base
        }
        let config = GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            epochs: 1,
            batch_size: 8,
            entropy: 0.0,
            diagnostics: true,
            sampling_temperature: temperature,
            ..GradientTrainingConfig::default()
        };
        let mut checkpoint = ppo_checkpoint(&base, critic, config);
        let update = train_ppo(&mut checkpoint, samples.clone()).unwrap();
        assert_eq!(checkpoint.actor.parameters, base.parameters);
        let diagnostics = update.diagnostics.unwrap();
        let post = &diagnostics["post_update"];
        assert_eq!(post["actor_sample_count"], 2);
        let ratio = post["mean_probability_ratio"].as_f64().unwrap();
        assert!((ratio - 1.0).abs() < 1.0e-5, "tempered ratio {ratio}");
        assert!(post["approx_kl"].as_f64().unwrap().abs() < 1.0e-8);
        // The untempered actor sees these old probabilities as a large shift,
        // so a passing check above cannot come from default-temperature math.
        let wrong = ppo_diagnostics_after_update(&samples, &base, 0.2).unwrap();
        let wrong_ratio = wrong["mean_probability_ratio"].as_f64().unwrap();
        assert!(
            (wrong_ratio - 1.0).abs() > 0.02,
            "control ratio {wrong_ratio}"
        );
    }

    #[test]
    fn advantage_counts_expose_zero_delta_samples_made_positive_by_centering() {
        let counts = actor_advantage_counts(&[0.0, 0.0, 0.0, -1.0], &[0.577, 0.577, 0.577, -1.73]);
        assert_eq!(counts["eligible"], 4);
        assert_eq!(counts["raw_zero"], 3);
        assert_eq!(counts["raw_nonzero"], 1);
        assert_eq!(counts["raw_negative"], 1);
        assert_eq!(counts["raw_positive"], 0);
        assert_eq!(counts["standardized_positive"], 3);
        assert_eq!(counts["standardized_negative"], 1);
        assert_eq!(counts["standardized_zero"], 0);
        assert_eq!(counts["zero_raw_made_positive"], 3);
        assert_eq!(counts["zero_raw_made_negative"], 0);
        let empty = actor_advantage_counts(&[], &[]);
        assert_eq!(empty["eligible"], 0);
    }

    #[test]
    fn episode_mechanism_counts_use_trace_data_and_the_existing_switch_definition() {
        let all = [true; 4];
        let mut decisions = Vec::new();
        for (tick, mask, logits, action) in [
            (0, all, [0.1, 0.9, 0.0, 0.0], 1),             // greedy
            (1, all, [0.1, 0.9, 0.0, 0.0], 2),             // deviation, switch
            (2, [false, true, false, false], [0.0; 4], 1), // forced, switch
            (3, all, [0.5, 0.4, 0.0, 0.0], 0),             // greedy, switch
            (4, all, [0.5, 0.4, 0.0, 0.0], 0),             // greedy
            (5, all, [0.2, 0.2, 0.0, 0.0], 1),             // tie: first max is 0, deviation
        ] {
            let mut decision = policy_decision(0, tick, mask, PolicyBehavior::Sampled);
            decision.logits = logits.to_vec();
            decision.action = action;
            decisions.push(decision);
        }
        assert_eq!(count_plan_switches(&decisions), 4);
        let episode = temperature_episode(&decisions, Some(0.0));
        assert_eq!(episode.plan_switches, 4);
        assert_eq!(episode.unforced, 5);
        assert_eq!(episode.greedy_deviations, 2);
        assert_eq!(episode.reference_delta, Some(0.0));

        let make = |switches: usize| TemperatureEpisode {
            plan_switches: switches,
            unforced: 10,
            greedy_deviations: switches / 2,
            reference_delta: Some(if switches == 7 { -0.5 } else { 0.0 }),
        };
        let summary = temperature_summary(
            0.25,
            &[make(3), make(1), make(7), make(5)],
            serde_json::Value::Null,
        );
        assert_eq!(summary["schema_version"], 1);
        assert_eq!(summary["temperature"], 0.25);
        assert_eq!(summary["episodes"], 4);
        assert_eq!(summary["plan_switches"]["median"], 4.0);
        assert_eq!(summary["plan_switches"]["max"], 7);
        assert_eq!(summary["plan_switches"]["mean"], 4.0);
        assert_eq!(
            summary["plan_switches"]["per_episode"],
            serde_json::json!([3, 1, 7, 5])
        );
        assert_eq!(summary["reference_delta"]["nonzero_episodes"], 1);
        assert_eq!(summary["reference_delta"]["negative_episodes"], 1);
        let odd = temperature_summary(0.25, &[make(3), make(1), make(7)], serde_json::Value::Null);
        assert_eq!(odd["plan_switches"]["median"], 3.0);
        let no_reference = temperature_summary(
            0.5,
            &[TemperatureEpisode {
                reference_delta: None,
                ..make(2)
            }],
            serde_json::Value::Null,
        );
        assert!(no_reference["reference_delta"].is_null());
    }

    #[test]
    fn rollout_trace_logits_and_old_log_probabilities_come_from_the_tempered_actor() {
        let dir = std::env::temp_dir().join(format!(
            "ach-976-rollout-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        // Hold keeps the full action mask, and the 60-tick plan dwell leaves
        // several unforced decisions inside the horizon.
        let mut episode = ach_minibar::EpisodeConfig {
            max_ticks: 240,
            ..Default::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = ach_core::Tick(240);
            bot.expires = ach_core::Tick(300);
        }
        episode.bots[0].mission = ach_core::MissionKind::Hold;
        let scenario = dir.join("train.json");
        fs::write(&scenario, serde_json::to_vec(&episode).unwrap()).unwrap();
        let cases = prepare_cases(&[scenario], 0).unwrap();
        let mut base = platoon_policy::new_model(2).unwrap();
        let output_start = base.hidden * (base.input_names.len() + 1);
        for (index, parameter) in base.parameters.iter_mut().enumerate() {
            *parameter = if index < output_start {
                ((index as f32) * 0.37).sin() * 0.2
            } else {
                ((index as f32) * 0.91).cos() * 0.8
            };
        }
        let critic = new_critic(&base, &mut DeterministicRng::new(5)).unwrap();
        let pool = worker_pool(1).unwrap();
        let mut rng_after = Vec::new();
        for temperature in [1.0_f32, 0.25] {
            let config = GradientTrainingConfig {
                algorithm: GradientAlgorithm::Ppo,
                seeds: vec![7, 19],
                hidden: 2,
                sampling_temperature: temperature,
                ..GradientTrainingConfig::default()
            };
            let mut checkpoint = ppo_checkpoint(&base, critic.clone(), config);
            let batch = collect_training_rollouts(&mut checkpoint, &cases, 0, &pool).unwrap();
            rng_after.push(checkpoint.rng.clone());
            assert_eq!(batch.episodes, 2);
            let expected = tempered_actor(&base, temperature).unwrap();
            let mut eligible = 0;
            for sample in &batch.ppo {
                let decision = &sample.decision;
                assert_eq!(decision.behavior, PolicyBehavior::Sampled);
                // Exactly the logits of the tempered model, not the base one.
                assert_eq!(decision.logits, expected.logits(&decision.inputs).unwrap());
                let base_logits = base.logits(&decision.inputs).unwrap();
                for (stored, original) in decision.logits.iter().zip(&base_logits) {
                    let target = original / temperature;
                    assert!((stored - target).abs() <= 1.0e-4 * (1.0 + target.abs()));
                }
                let probabilities =
                    ach_core::platoon_policy::probabilities(&decision.logits, &decision.mask)
                        .unwrap();
                assert_eq!(
                    decision.log_probability,
                    probabilities[decision.action].ln()
                );
                let analytic = crate::gradient::action_log_probability(
                    &expected,
                    &decision.inputs,
                    &decision.mask,
                    decision.action,
                )
                .unwrap();
                assert!((f64::from(decision.log_probability) - analytic).abs() < 1.0e-5);
                if sample.actor_eligible {
                    eligible += 1;
                }
            }
            assert!(
                eligible > 0,
                "scenario must contain unforced sampled decisions"
            );
            // On-policy start: ratio 1 for the tempered actor.
            let diagnostics = ppo_diagnostics_after_update(&batch.ppo, &expected, 0.2).unwrap();
            let ratio = diagnostics["mean_probability_ratio"].as_f64().unwrap();
            assert!(
                (ratio - 1.0).abs() < 1.0e-5,
                "T={temperature} ratio {ratio}"
            );
            if temperature != 1.0 {
                let control = ppo_diagnostics_after_update(&batch.ppo, &base, 0.2).unwrap();
                let wrong = control["mean_probability_ratio"].as_f64().unwrap();
                assert!(
                    (wrong - 1.0).abs() > 0.01,
                    "untempered control ratio {wrong}"
                );
                assert_eq!(batch.temperature_episodes.len(), 2);
            } else {
                assert!(batch.temperature_episodes.is_empty());
            }
        }
        assert_eq!(
            rng_after[0], rng_after[1],
            "temperature must not change how the trainer RNG is consumed"
        );
        let _ = fs::remove_dir_all(dir);
    }
}
