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
use std::io::Write;

const GRADIENT_CONFIG_VERSION: u32 = 1;
const GRADIENT_CHECKPOINT_VERSION: u32 = 1;
const MAX_GRADIENT_ITERATIONS: usize = 100_000;
const MAX_IMITATION_EXAMPLES: usize = 250_000;
const MAX_GRADIENT_BATCH: usize = 4096;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GradientAlgorithm {
    Imitation,
    Ppo,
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
        }
    }
}

impl GradientTrainingConfig {
    fn validate_shape(&self) -> Result<(), String> {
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
            + train_stats.episodes) as u64,
        native_ticks: baselines.iter().map(|b| b.stats.native_ticks).sum::<u64>()
            + baseline_stats.native_ticks
            + train_stats.native_ticks,
        imitation_examples: Vec::new(),
        baselines,
    };
    save_gradient_artifacts(output, &checkpoint)?;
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
    reconcile_gradient_history(run_dir, checkpoint.completed_iterations)?;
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
    let mut template = platoon_policy::new_model(config.hidden).map_err(display_err)?;
    if let Some(path) = &config.initial_policy {
        let model = DensePolicy::from_json(&fs::read_to_string(path).map_err(display_err)?)
            .map_err(display_err)?;
        platoon_policy::validate_model(&model).map_err(display_err)?;
        if model.hidden != config.hidden
            || model.input_names != template.input_names
            || model.action_names != template.action_names
        {
            return Err("initial policy schema or dimensions do not match configured actor".into());
        }
        return Ok(model);
    }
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

#[derive(Clone)]
struct PpoSample {
    decision: PolicyDecision,
    advantage: f32,
    return_target: f32,
    actor_eligible: bool,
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
        let rollout_behavior =
            RolloutBehavior::for_iteration(checkpoint.config.algorithm, iteration);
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
                train_ppo(checkpoint, rollout.ppo)?;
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
        let row = serde_json::json!({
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
        append_gradient_history(output, &row)?;
        save_gradient_artifacts(output, checkpoint)?;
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
    let runs: Vec<Result<(usize, PolicyEpisode, f64), String>> = pool.install(|| {
        jobs.par_iter()
            .map(|(job, sample_seed)| {
                let case = &cases[job.case_index];
                let mut episode_config = case.config.clone();
                episode_config.seed = job.seed;
                let bot = &mut episode_config.bots[checkpoint.config.side];
                bot.platoon_policy = PlatoonPolicy::Learned;
                bot.platoon_model = Some(checkpoint.actor.clone());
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
                let reward = score_outcome(
                    outcome,
                    case.config.bots[checkpoint.config.side].mission,
                    case.initial_combat,
                    episode.summary.issued_actions,
                );
                if !reward.is_finite() {
                    return Err("native rollout reward is non-finite".into());
                }
                Ok((job.case_index, episode, reward))
            })
            .collect()
    });
    for run in runs {
        let (_case_index, episode, reward) = run?;
        result.score += reward;
        result.episodes += 1;
        result.ticks += episode.summary.ticks;
        let decisions =
            controlled_policy_decisions(episode.decisions, checkpoint.config.side as u8);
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
                result.ppo.extend(episode_ppo_samples(
                    decisions,
                    reward as f32 / 1000.0,
                    &checkpoint.critic,
                    checkpoint.config.gamma,
                    checkpoint.config.gae_lambda,
                )?);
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

fn train_ppo(
    checkpoint: &mut GradientCheckpoint,
    mut samples: Vec<PpoSample>,
) -> Result<(), String> {
    if samples.is_empty() {
        return Ok(());
    }
    let actor_advantages: Vec<f64> = samples
        .iter()
        .filter(|sample| sample.actor_eligible)
        .map(|sample| f64::from(sample.advantage))
        .collect();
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
    for _ in 0..checkpoint.config.epochs {
        let mut indices: Vec<_> = (0..samples.len()).collect();
        checkpoint.rng.shuffle(&mut indices);
        for batch in indices.chunks(checkpoint.config.batch_size) {
            let mut actor_gradient = vec![0.0_f64; checkpoint.actor.parameters.len()];
            let mut critic_gradient = vec![0.0_f64; checkpoint.critic.parameters.len()];
            let mut actor_examples = 0;
            for &index in batch {
                let sample = &samples[index];
                let decision = &sample.decision;
                if sample.actor_eligible {
                    let (_, actor) = ppo_loss_and_gradient(
                        &checkpoint.actor,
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
            let actor_gradient: Vec<f32> = actor_gradient
                .into_iter()
                .map(|value| (value / actor_examples.max(1) as f64) as f32)
                .collect();
            let critic_gradient: Vec<f32> = critic_gradient
                .into_iter()
                .map(|value| (value / batch.len() as f64) as f32)
                .collect();
            if actor_examples > 0 {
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
    Ok(())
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
    let report = serde_json::json!({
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
        "reward_contract": "existing retained-goal score_outcome; training terminal reward is score / 1000",
        "imitation_examples": checkpoint.imitation_examples.len(),
        "teacher_label_origin": checkpoint.config.teacher,
    });
    atomic_write(
        &output.join("report.json"),
        &serde_json::to_vec_pretty(&report).map_err(display_err)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
        };
        train_ppo(&mut checkpoint, samples[1..].to_vec()).unwrap();
        assert_eq!(checkpoint.actor.parameters, actor.parameters);
        assert_eq!(checkpoint.actor_optimizer.step(), 0);
        assert_eq!(checkpoint.critic_optimizer.step(), 1);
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
}
