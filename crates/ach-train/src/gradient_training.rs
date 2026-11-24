//! Native imitation/DAgger and PPO training over compact policy episodes.

mod initial_snapshot;
#[cfg(test)]
mod parallel_initial_reference_tests;
pub mod pipeline;

use super::*;
#[cfg(test)]
use crate::gradient::ppo_loss_and_gradient;
use crate::gradient::{
    Adam, GradientAccumulator, ppo_accumulate_gradient_trusted,
    ppo_accumulate_gradient_trusted_weighted, supervised_loss_and_gradient,
    value_accumulate_gradient_trusted, value_accumulate_gradient_trusted_weighted,
};
use ach_core::{
    platoon_policy::{PolicyBehavior, PolicyDecision, PolicySamplingConfig, PolicyTeacher},
    policy::DensePolicy,
};
use ach_minibar::{PolicyEpisode, PolicyStepSnapshot};
use std::{
    borrow::Cow,
    collections::VecDeque,
    io::Write,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Optional episode-boundary and wall-clock telemetry; never changes model arithmetic or RNG.
struct Activity {
    state: Option<ActivityState>,
}
struct ActivityState {
    path: PathBuf,
    phase: &'static str,
    fused_group_ends: Option<(usize, usize)>,
    total: usize,
    capacity: usize,
    started: Instant,
    counts: Mutex<ActivityCounts>,
}
#[derive(Default)]
struct ActivityCounts {
    completed: usize,
    failed: usize,
    ticks: u64,
    peak: usize,
    active: BTreeMap<usize, serde_json::Value>,
    finished: VecDeque<serde_json::Value>,
    tail_start: Option<f64>,
    tail_end: Option<f64>,
}
struct ActiveJob<'a> {
    activity: &'a Activity,
    index: usize,
    started: Option<Instant>,
    finished: bool,
}
impl Activity {
    fn new(phase: &'static str, total: usize, capacity: usize) -> Self {
        Self::with_path(
            std::env::var_os("ACH_TRAIN_ACTIVITY_FILE").map(PathBuf::from),
            phase,
            total,
            capacity,
        )
    }
    fn with_path(
        path: Option<PathBuf>,
        phase: &'static str,
        total: usize,
        capacity: usize,
    ) -> Self {
        let activity = Self {
            state: path.map(|path| ActivityState {
                path,
                phase,
                fused_group_ends: None,
                total,
                capacity,
                started: Instant::now(),
                counts: Mutex::new(ActivityCounts::default()),
            }),
        };
        if let Some(state) = &activity.state
            && let Ok(counts) = state.counts.lock()
        {
            Self::write(state, &counts, false);
        }
        activity
    }
    fn with_heartbeat<T>(&self, run: impl FnOnce() -> T) -> T {
        if self.state.is_none() {
            return run();
        }
        self.with_heartbeat_interval(std::time::Duration::from_secs(1), run)
    }
    fn with_heartbeat_interval<T>(
        &self,
        interval: std::time::Duration,
        run: impl FnOnce() -> T,
    ) -> T {
        let Some(state) = &self.state else {
            return run();
        };
        std::thread::scope(|scope| {
            let (stop, receiver) = std::sync::mpsc::channel::<()>();
            // The sender is a local guard: normal returns, errors and unwinding
            // all disconnect it before the scope waits for its heartbeat thread.
            // Failure to spawn optional telemetry must not abort training.
            let _heartbeat = std::thread::Builder::new()
                .name("ach-train-activity".into())
                .spawn_scoped(scope, move || {
                    while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                        receiver.recv_timeout(interval)
                    {
                        if let Ok(counts) = state.counts.lock() {
                            Self::write(state, &counts, false);
                        }
                    }
                });
            let result = run();
            drop(stop);
            result
        })
    }
    fn start(
        &self,
        index: usize,
        case: &Path,
        seed: u64,
        sampler_seed: Option<u64>,
        estimated_work: u64,
    ) -> ActiveJob<'_> {
        let started = self.state.as_ref().map(|state| {
            let now = Instant::now();
            if let Ok(mut counts) = state.counts.lock() {
                counts.active.insert(index, serde_json::json!({"job_index":index,"case":case,"seed":seed,"sampler_seed":sampler_seed,"estimated_work":estimated_work,"work_estimate_model":"max_ticks_times_initial_spawns_v1","work_estimate_is_heuristic":true,"start_seconds":state.started.elapsed().as_secs_f64()}));
                if let Some((dev_end, train_end)) = state.fused_group_ends {
                    let (group, local) = if index < dev_end {
                        ("development_evaluation", index)
                    } else if index < train_end {
                        ("training_evaluation", index - dev_end)
                    } else {
                        ("rollouts", index - train_end)
                    };
                    if let Some(job) = counts.active.get_mut(&index) {
                        job["group"] = group.into();
                        job["group_job_index"] = local.into();
                    }
                }
                counts.peak = counts.peak.max(counts.active.len());
                if counts.completed + counts.failed + counts.active.len() == state.total
                    && counts.active.len() == 1 && state.total > 1 {
                    counts.tail_start.get_or_insert_with(|| state.started.elapsed().as_secs_f64());
                }
                Self::write(state, &counts, false);
            }
            now
        });
        ActiveJob {
            activity: self,
            index,
            started,
            finished: false,
        }
    }
    fn write(state: &ActivityState, counts: &ActivityCounts, joined: bool) {
        let elapsed = state.started.elapsed().as_secs_f64();
        let active_jobs: Vec<_> = counts
            .active
            .values()
            .map(|job| {
                let mut job = job.clone();
                if let Some(started) = job["start_seconds"].as_f64() {
                    job["duration_seconds"] = (elapsed - started).max(0.0).into();
                }
                job
            })
            .collect();
        let value = serde_json::json!({"schema_version":2,"phase":state.phase,"completed_episodes":counts.completed,"finished_episodes":counts.completed+counts.failed,"failed_episodes":counts.failed,"native_ticks":counts.ticks,"total_episodes":state.total,"worker_capacity":state.capacity,"active_workers":counts.active.len(),"peak_active_workers":counts.peak,"active_jobs":active_jobs,"recent_jobs":counts.finished,"recent_jobs_limit":256,"elapsed_seconds":elapsed,"episodes_per_second":counts.completed as f64/elapsed.max(f64::EPSILON),"ticks_per_second":counts.ticks as f64/elapsed.max(f64::EPSILON),"joined":joined,"single_job_tail_seconds":counts.tail_start.map(|start|counts.tail_end.unwrap_or(elapsed)-start)});
        // A viewer briefly locking this optional file must not abort learning.
        if let Ok(bytes) = serde_json::to_vec(&value) {
            let _ = atomic_write(&state.path, &bytes);
        }
    }
}
impl Drop for Activity {
    fn drop(&mut self) {
        if let Some(state) = &self.state
            && let Ok(counts) = state.counts.lock()
        {
            Self::write(state, &counts, true);
        }
    }
}
impl ActiveJob<'_> {
    fn finish(mut self, ticks: u64) {
        self.record(Some(ticks));
    }
    fn record(&mut self, ticks: Option<u64>) {
        self.finished = true;
        let (Some(state), Some(started)) = (&self.activity.state, self.started) else {
            return;
        };
        if let Ok(mut counts) = state.counts.lock() {
            if let Some(mut job) = counts.active.remove(&self.index) {
                job["duration_seconds"] = started.elapsed().as_secs_f64().into();
                job["native_ticks"] = serde_json::json!(ticks);
                job["failed"] = ticks.is_none().into();
                if counts.finished.len() == 256 {
                    counts.finished.pop_front();
                }
                counts.finished.push_back(job);
            }
            counts.completed += usize::from(ticks.is_some());
            counts.failed += usize::from(ticks.is_none());
            counts.ticks += ticks.unwrap_or(0);
            if counts.completed + counts.failed + counts.active.len() == state.total
                && counts.active.len() == 1
                && state.total > 1
            {
                counts
                    .tail_start
                    .get_or_insert_with(|| state.started.elapsed().as_secs_f64());
            }
            if counts.completed + counts.failed == state.total {
                counts.tail_end = Some(state.started.elapsed().as_secs_f64());
            }
            Activity::write(state, &counts, false);
        }
    }
}
impl Drop for ActiveJob<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.record(None);
        }
    }
}

/// A deterministic static cost heuristic; never a measured episode duration.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeSchedule {
    #[default]
    InputOrder,
    LongestEstimatedWorkFirstV1,
}
impl EpisodeSchedule {
    fn is_input_order(&self) -> bool {
        *self == Self::InputOrder
    }
}

/// Optional initial-only join fusion; part of experiment identity when enabled.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InitialPhaseFusion {
    #[default]
    Separate,
    DevTrainFirstRolloutV1,
}
impl InitialPhaseFusion {
    fn is_separate(&self) -> bool {
        *self == Self::Separate
    }
}

fn estimated_episode_work(case: &ScenarioCase) -> u64 {
    case.config
        .max_ticks
        .saturating_mul(case.config.spawns.len().max(1) as u64)
}

/// Dispatch priority is independent of result order and all sampler assignment.
fn execute_episode_jobs<T: Send, F: Fn(usize) -> T + Sync>(
    pool: &rayon::ThreadPool,
    count: usize,
    schedule: EpisodeSchedule,
    estimate: impl Fn(usize) -> u64,
    run: F,
) -> Vec<T> {
    if schedule.is_input_order() {
        return pool.install(|| (0..count).into_par_iter().map(&run).collect());
    }
    let estimates: Vec<_> = (0..count).map(estimate).collect();
    let mut order: Vec<_> = (0..count).collect();
    order.sort_by(|&a, &b| estimates[b].cmp(&estimates[a]).then(a.cmp(&b)));
    let next = AtomicUsize::new(0);
    let slots: Vec<_> = (0..count).map(|_| Mutex::new(None)).collect();
    pool.scope(|scope| {
        for _ in 0..pool.current_num_threads().min(order.len()) {
            let run = &run;
            let order = &order;
            let next = &next;
            let slots = &slots;
            scope.spawn(move |_| {
                loop {
                    let position = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&index) = order.get(position) else {
                        break;
                    };
                    *slots[index].lock().expect("episode result slot poisoned") = Some(run(index));
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .expect("episode result slot poisoned")
                .expect("episode worker omitted result")
        })
        .collect()
}

const GRADIENT_CONFIG_VERSION: u32 = 1;
const GRADIENT_CHECKPOINT_VERSION: u32 = 1;
const MAX_GRADIENT_ITERATIONS: usize = 100_000;
const MAX_IMITATION_EXAMPLES: usize = 250_000;
const MAX_GRADIENT_BATCH: usize = 4096;

fn actor_archive_disabled(interval: &usize) -> bool {
    *interval == 0
}
fn enabled(value: &bool) -> bool {
    *value
}
fn disabled(value: &bool) -> bool {
    !*value
}

fn is_one(value: &usize) -> bool {
    *value == 1
}

fn default_one() -> usize {
    1
}

fn normalize_feature_schema(raw: &str) -> Result<&'static str, String> {
    match raw {
        "v1" | platoon_policy::FEATURE_SCHEMA => Ok(platoon_policy::FEATURE_SCHEMA),
        "v2" | platoon_policy::FEATURE_SCHEMA_V2 => Ok(platoon_policy::FEATURE_SCHEMA_V2),
        "v3" | platoon_policy::FEATURE_SCHEMA_V3 => Ok(platoon_policy::FEATURE_SCHEMA_V3),
        "v4" | platoon_policy::FEATURE_SCHEMA_V4 => Ok(platoon_policy::FEATURE_SCHEMA_V4),
        other => Err(format!("unsupported feature_schema {other:?}")),
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StepRewardMode {
    #[default]
    TerminalOnly,
    CombatShapedV1,
}

impl StepRewardMode {
    pub fn is_terminal_only(&self) -> bool {
        *self == Self::TerminalOnly
    }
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
    GroupRelative,
}

impl ActorAdvantageBaseline {
    pub fn is_gae(&self) -> bool {
        *self == Self::Gae
    }
}

/// Scaling of the eligible actor advantages before the PPO actor step. `standardize` (default, omitted from
/// serialization) subtracts the batch mean, which turns an exact-zero reference delta into nonzero credit.
/// `rms_scale` is opt-in and only defined for `initial_reference` credit: it divides by the RMS of the eligible
/// advantages without subtracting a mean, so exact zeros stay zero and nonzero signs survive when the scaled
/// value remains representable as nonzero f32. It is a numeric contract, not evidence that training improves.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActorAdvantageNormalization {
    #[default]
    Standardize,
    RmsScale,
}

impl ActorAdvantageNormalization {
    pub fn is_standardize(&self) -> bool {
        *self == Self::Standardize
    }
}

/// Lower bound of the RMS denominator, equal to the standardizer's deviation floor.
const RMS_DENOMINATOR_FLOOR: f64 = 1.0e-6;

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
    /// Exact scenario seed lists replace the partition defaults when present.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "unique_seed_overrides"
    )]
    pub scenario_seed_overrides: BTreeMap<PathBuf, Vec<u64>>,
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
    /// Write a complete exclusive iteration-zero state during the counted startup.
    #[serde(skip_serializing_if = "disabled")]
    pub record_initial_state: bool,
    /// Reward contract for sampled PPO rewards, greedy train/development
    /// evaluation and baselines. `legacy` is omitted from serialized configs.
    #[serde(skip_serializing_if = "RewardProfile::is_legacy")]
    pub reward_profile: RewardProfile,
    /// Explicit acknowledgement for starting a new PPO run with a frozen
    /// reward contract that predates the V3 safeguards. Never needed to resume.
    #[serde(skip_serializing_if = "disabled")]
    pub allow_unsafe_reward: bool,
    /// Explicitly permit unqualified research training without mission-effect validation.
    #[serde(skip_serializing_if = "disabled")]
    pub research_only: bool,
    #[serde(skip_serializing_if = "ActorAdvantageBaseline::is_gae")]
    pub actor_advantage_baseline: ActorAdvantageBaseline,
    /// Opt-in scale-only actor advantage normalization (see `ActorAdvantageNormalization`).
    #[serde(skip_serializing_if = "ActorAdvantageNormalization::is_standardize")]
    pub actor_advantage_normalization: ActorAdvantageNormalization,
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
    /// Omitted defaults preserve old experiment fingerprints. Sampled batches
    /// can skip repeating all six scripted comparison policies every cycle.
    #[serde(skip_serializing_if = "enabled")]
    pub scripted_baselines: bool,
    /// Parallel native evaluation with stable input-order accumulation.
    #[serde(skip_serializing_if = "disabled")]
    pub parallel_evaluation: bool,
    /// Static max_ticks * max(initial spawn count, 1) heuristic, version 1.
    /// Does not enable parallel evaluation or alter episode/sample assignment.
    #[serde(skip_serializing_if = "EpisodeSchedule::is_input_order")]
    pub episode_schedule: EpisodeSchedule,
    /// Fuse independent initial PPO jobs, preserving canonical consumption.
    #[serde(skip_serializing_if = "InitialPhaseFusion::is_separate")]
    pub initial_phase_fusion: InitialPhaseFusion,
    /// Collect the optional `initial_reference` rows on the worker pool. Slots are enumerated in canonical
    /// case/seed order and reduced in that order, so rows, scores, hashes, ticks and error precedence match
    /// the serial collector. Defined only for `initial_reference` credit; part of experiment identity when
    /// enabled and omitted from serialization when false.
    #[serde(skip_serializing_if = "disabled")]
    pub parallel_initial_reference: bool,
    /// Optional tick interval between learned platoon policy queries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_decision_interval: Option<u64>,
    /// Opt-in intermediate potential-based step reward mode for PPO.
    #[serde(default, skip_serializing_if = "StepRewardMode::is_terminal_only")]
    pub step_reward_mode: StepRewardMode,
    /// Normalize PPO actor and critic loss per episode instead of per decision.
    #[serde(default, skip_serializing_if = "disabled")]
    pub episode_weighted_loss: bool,
    /// Independent rollout samples per `(case, seed)` per PPO iteration.
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub rollouts_per_case: usize,
    /// Trailing window size for development incumbent selection (`1` = single-eval argmax).
    #[serde(default = "default_one", skip_serializing_if = "is_one")]
    pub selection_window: usize,
    /// Explicit platoon feature schema (`v1`..`v4` or full schema string) for fresh/loaded actors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feature_schema: Option<String>,
    /// Optional final actor learning rate reached linearly over `learning_rate_decay_iterations`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_rate_final: Option<f32>,
    /// Iteration count over which linear learning-rate decay reaches `learning_rate_final`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_rate_decay_iterations: Option<usize>,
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
            scenario_seed_overrides: BTreeMap::new(),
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
            record_initial_state: false,
            reward_profile: RewardProfile::Legacy,
            allow_unsafe_reward: false,
            research_only: false,
            actor_advantage_baseline: ActorAdvantageBaseline::Gae,
            actor_advantage_normalization: ActorAdvantageNormalization::Standardize,
            actor_archive_interval: 0,
            sampling_temperature: 1.0,
            scripted_baselines: true,
            parallel_evaluation: false,
            episode_schedule: EpisodeSchedule::InputOrder,
            initial_phase_fusion: InitialPhaseFusion::Separate,
            parallel_initial_reference: false,
            policy_decision_interval: None,
            step_reward_mode: StepRewardMode::TerminalOnly,
            episode_weighted_loss: false,
            rollouts_per_case: 1,
            selection_window: 1,
            feature_schema: None,
            learning_rate_final: None,
            learning_rate_decay_iterations: None,
        }
    }
}

impl GradientTrainingConfig {
    /// True when sampled training uses a non-default exploration temperature.
    fn tempered(&self) -> bool {
        self.sampling_temperature != 1.0
    }

    fn scheduled_learning_rates(&self, completed_iterations: usize) -> (f32, f32) {
        if let (Some(lr_final), Some(decay_iters)) = (
            self.learning_rate_final,
            self.learning_rate_decay_iterations,
        ) {
            let progress =
                (completed_iterations as f32 / (decay_iters - 1) as f32).clamp(0.0, 1.0);
            let actor_lr = self.learning_rate + (lr_final - self.learning_rate) * progress;
            let critic_lr = (self.critic_learning_rate * (actor_lr / self.learning_rate))
                .max(f32::MIN_POSITIVE);
            (actor_lr, critic_lr)
        } else {
            (self.learning_rate, self.critic_learning_rate)
        }
    }

    fn validate_shape(&self) -> Result<(), String> {
        if !self.initial_phase_fusion.is_separate()
            && (self.algorithm != GradientAlgorithm::Ppo || !self.parallel_evaluation)
        {
            return Err("initial_phase_fusion requires PPO and parallel_evaluation".into());
        }
        if self.actor_advantage_baseline == ActorAdvantageBaseline::InitialReference
            && (self.algorithm != GradientAlgorithm::Ppo
                || self.gamma != 1.0
                || self.gae_lambda != 1.0
                || self.initial_policy.is_none())
        {
            return Err("initial_reference actor advantage requires PPO, gamma=1, gae_lambda=1 and explicit initial_policy".into());
        }
        if self.actor_advantage_normalization == ActorAdvantageNormalization::RmsScale
            && self.actor_advantage_baseline != ActorAdvantageBaseline::InitialReference
        {
            return Err("rms_scale actor advantage normalization is defined only for initial_reference credit".into());
        }
        if self.parallel_initial_reference
            && self.actor_advantage_baseline != ActorAdvantageBaseline::InitialReference
        {
            return Err(
                "parallel_initial_reference is defined only for initial_reference credit".into(),
            );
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
        if self.hidden > 256 || self.epochs == 0 || self.epochs > 100 {
            return Err("hidden must be 0..=256 and epochs must be 1..=100".into());
        }
        if self.policy_decision_interval == Some(0) {
            return Err("policy_decision_interval must be >= 1 when set".into());
        }
        if !(1..=16).contains(&self.rollouts_per_case) {
            return Err("rollouts_per_case must be 1..=16".into());
        }
        if self.rollouts_per_case > 1
            && (self.algorithm != GradientAlgorithm::Ppo
                || self.actor_advantage_baseline == ActorAdvantageBaseline::InitialReference)
        {
            return Err(
                "rollouts_per_case > 1 requires PPO without initial_reference baseline".into(),
            );
        }
        if self.actor_advantage_baseline == ActorAdvantageBaseline::GroupRelative
            && (self.algorithm != GradientAlgorithm::Ppo || self.rollouts_per_case < 2)
        {
            return Err(
                "group_relative actor advantage requires PPO and rollouts_per_case >= 2".into(),
            );
        }
        if !self.step_reward_mode.is_terminal_only() && self.algorithm != GradientAlgorithm::Ppo {
            return Err("combat_shaped_v1 step_reward_mode requires PPO".into());
        }
        if self.episode_weighted_loss && self.algorithm != GradientAlgorithm::Ppo {
            return Err("episode_weighted_loss requires PPO".into());
        }
        if !(1..=32).contains(&self.selection_window) {
            return Err("selection_window must be 1..=32".into());
        }
        if let Some(schema) = &self.feature_schema {
            normalize_feature_schema(schema)?;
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
        if self.learning_rate_final.is_some() != self.learning_rate_decay_iterations.is_some() {
            return Err(
                "learning_rate_final and learning_rate_decay_iterations must be set together"
                    .into(),
            );
        }
        if let (Some(lr_final), Some(decay_iters)) = (
            self.learning_rate_final,
            self.learning_rate_decay_iterations,
        ) {
            if !lr_final.is_finite() || lr_final <= 0.0 || lr_final > self.learning_rate {
                return Err(
                    "learning_rate_final must be finite, positive, and <= learning_rate".into(),
                );
            }
            if !(2..=MAX_GRADIENT_ITERATIONS).contains(&decay_iters) {
                return Err(format!(
                    "learning_rate_decay_iterations must be 2..={MAX_GRADIENT_ITERATIONS}"
                ));
            }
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
        if !self.scenario_seed_overrides.is_empty() {
            self.as_parent_config().validate_shape()?;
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
            scenario_seed_overrides: self.scenario_seed_overrides.clone(),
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recent_development_scores: Vec<f64>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    promotion_status: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActorArchiveReport {
    count: usize,
    latest_iteration: Option<usize>,
}

/// Canonical reference slots: case-major, then each case's seed order.
fn reference_slots(config: &GradientTrainingConfig, cases: &[ScenarioCase]) -> Vec<(usize, u64)> {
    cases
        .iter()
        .enumerate()
        .flat_map(|(case_index, case)| {
            gradient_case_seeds(config, &case.source, &config.seeds)
                .iter()
                .map(move |&seed| (case_index, seed))
        })
        .collect()
}

/// Reference-specific validation of one finished native episode. This is deliberately not the ordinary
/// evaluation reduction: it rejects any engine-order rejection and has its own score finiteness check.
fn reference_slot_result(
    case: &ScenarioCase,
    config: &GradientTrainingConfig,
    metrics: &EpisodeMetrics,
) -> Result<(f64, u64), String> {
    if metrics.summary.rejected != 0 {
        return Err("initial reference episode rejected engine orders".into());
    }
    let outcome = metrics
        .summary
        .outcomes
        .iter()
        .find(|outcome| outcome.side as usize == config.side)
        .ok_or("initial reference omitted controlled outcome")?;
    if config.reward_profile.uses_resource_value()
        && !reward::resource_accounting_valid_for(config.reward_profile, outcome)
    {
        return Err("initial reference has invalid resource accounting".into());
    }
    let score = case
        .reward(
            config.reward_profile,
            config.side,
            outcome,
            metrics.summary.actions_for_reward(config.side, config.reward_profile.uses_side_action_count()).expect("live episode has action counts"),
            &metrics.objective_success_ticks,
            metrics.summary.ticks,
        )
        .total;
    if !score.is_finite() {
        return Err("initial reference score is non-finite".into());
    }
    Ok((score, metrics.summary.ticks))
}

/// Telemetry is marked completed only after reference validation succeeds; any early return drops `active`
/// and records the slot as failed.
fn finish_reference_slot(
    active: ActiveJob<'_>,
    case: &ScenarioCase,
    config: &GradientTrainingConfig,
    metrics: &EpisodeMetrics,
) -> Result<(f64, u64), String> {
    let result = reference_slot_result(case, config, metrics)?;
    active.finish(result.1);
    Ok(result)
}

/// One independent slot: the unchanged, untempered actor, no sampler RNG and no shared mutable state.
fn run_reference_slot(
    case: &ScenarioCase,
    seed: u64,
    config: &GradientTrainingConfig,
    actor: &DensePolicy,
    activity: &Activity,
    index: usize,
    #[cfg(test)] injection: Option<&parallel_initial_reference_tests::ReferenceInjection>,
) -> Result<(f64, u64), String> {
    let active = activity.start(
        index,
        &case.source,
        seed,
        None,
        estimated_episode_work(case),
    );
    #[cfg(test)]
    if let Some(injection) = injection {
        injection.slot(index)?;
    }
    let mut episode = case.config.clone();
    episode.seed = seed;
    let bot = &mut episode.bots[config.side];
    bot.platoon_policy = PlatoonPolicy::Learned;
    bot.platoon_model = Some(actor.clone());
    bot.policy_decision_interval = config.policy_decision_interval;
    let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
    finish_reference_slot(active, case, config, &metrics)
}

/// Ordered reduction of independently produced slots. The scenario hash of a case is read only when the
/// canonical walk reaches that case, so an earlier slot error still wins over a later hash error (and a case's
/// own hash error precedes its own slot results), exactly as in the serial collector.
fn reduce_reference_rows(
    case_count: usize,
    slots: &[(usize, u64)],
    results: Vec<Result<(f64, u64), String>>,
    mut hash_of: impl FnMut(usize) -> Result<String, String>,
) -> Result<Vec<InitialReferenceRow>, String> {
    if results.len() != slots.len() {
        return Err("initial reference result count differs from canonical slots".into());
    }
    let mut results = results.into_iter();
    let mut rows = Vec::with_capacity(slots.len());
    let mut next = 0;
    for case_index in 0..case_count {
        let scenario_sha256 = hash_of(case_index)?;
        while let Some(&(slot_case, seed)) = slots.get(next) {
            if slot_case != case_index {
                break;
            }
            let (score, ticks) = results.next().expect("result count was checked")?;
            rows.push(InitialReferenceRow {
                case_index,
                scenario_sha256: scenario_sha256.clone(),
                seed,
                score,
                ticks,
            });
            next += 1;
        }
    }
    if next != slots.len() {
        return Err("initial reference slots are not in canonical case order".into());
    }
    Ok(rows)
}

fn initial_reference_capacity(config: &GradientTrainingConfig) -> usize {
    if config.parallel_initial_reference {
        config.workers
    } else {
        1
    }
}

fn collect_reference_rows(
    config: &GradientTrainingConfig,
    cases: &[ScenarioCase],
    actor: &DensePolicy,
    pool: &rayon::ThreadPool,
    activity: &Activity,
) -> Result<Vec<InitialReferenceRow>, String> {
    // Capture on the startup caller, then borrow this Arc in the dispatched
    // jobs. A worker-local lookup would miss the calling test's scoped hook.
    #[cfg(test)]
    let injection = parallel_initial_reference_tests::current_injection();
    if !config.parallel_initial_reference {
        let mut rows = Vec::new();
        for (case_index, case) in cases.iter().enumerate() {
            #[cfg(test)]
            if let Some(injection) = &injection {
                injection.hash(case_index)?;
            }
            let scenario_sha256 = sha256(&fs::read(&case.source).map_err(display_err)?);
            for &seed in gradient_case_seeds(config, &case.source, &config.seeds) {
                let (score, ticks) = run_reference_slot(
                    case,
                    seed,
                    config,
                    actor,
                    activity,
                    rows.len(),
                    #[cfg(test)]
                    injection.as_deref(),
                )?;
                rows.push(InitialReferenceRow {
                    case_index,
                    scenario_sha256: scenario_sha256.clone(),
                    seed,
                    score,
                    ticks,
                });
            }
        }
        return Ok(rows);
    }
    let slots = reference_slots(config, cases);
    let results = execute_episode_jobs(
        pool,
        slots.len(),
        config.episode_schedule,
        |index| estimated_episode_work(&cases[slots[index].0]),
        |index| {
            let (case_index, seed) = slots[index];
            run_reference_slot(
                &cases[case_index],
                seed,
                config,
                actor,
                activity,
                index,
                #[cfg(test)]
                injection.as_deref(),
            )
        },
    );
    reduce_reference_rows(cases.len(), &slots, results, |case_index| {
        #[cfg(test)]
        if let Some(injection) = &injection {
            injection.hash(case_index)?;
        }
        Ok(sha256(
            &fs::read(&cases[case_index].source).map_err(display_err)?,
        ))
    })
}

fn collect_initial_reference(
    config: &GradientTrainingConfig,
    cases: &[ScenarioCase],
    actor: &DensePolicy,
    input_fingerprint: &str,
    pool: &rayon::ThreadPool,
) -> Result<Option<InitialReference>, String> {
    if config.actor_advantage_baseline != ActorAdvantageBaseline::InitialReference {
        return Ok(None);
    }
    #[cfg(not(test))]
    let activity = Activity::new(
        "initial_reference",
        reference_slots(config, cases).len(),
        initial_reference_capacity(config),
    );
    #[cfg(test)]
    let activity = match parallel_initial_reference_tests::current_injection() {
        Some(injection) => Activity::with_path(
            Some(injection.activity.clone()),
            "initial_reference",
            reference_slots(config, cases).len(),
            initial_reference_capacity(config),
        ),
        None => Activity::new(
            "initial_reference",
            reference_slots(config, cases).len(),
            initial_reference_capacity(config),
        ),
    };
    activity.with_heartbeat(|| {
        let rows = collect_reference_rows(config, cases, actor, pool, &activity)?;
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
    })
}

fn validate_initial_reference(checkpoint: &GradientCheckpoint) -> Result<(), String> {
    let config = &checkpoint.config;
    if config.actor_advantage_baseline != ActorAdvantageBaseline::InitialReference {
        return if checkpoint.initial_reference.is_none() {
            Ok(())
        } else if config.actor_advantage_baseline.is_gae() {
            Err("GAE checkpoint must not contain initial reference rows".into())
        } else {
            Err("non-initial-reference checkpoint must not contain initial reference rows".into())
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
        || table.rows.len()
            != config
                .train
                .iter()
                .map(|path| gradient_case_seeds(config, path, &config.seeds).len())
                .sum::<usize>()
        || table.episodes != table.rows.len() as u64
        || table.rows_sha256 != sha256(&serde_json::to_vec(&table.rows).map_err(display_err)?)
    {
        return Err("initial reference identity, rows or integrity hash mismatch".into());
    }
    let mut total_ticks = 0u64;
    let expected = config
        .train
        .iter()
        .enumerate()
        .flat_map(|(case_index, path)| {
            gradient_case_seeds(config, path, &config.seeds)
                .iter()
                .map(move |&seed| (case_index, seed))
        });
    for (row, (case_index, seed)) in table.rows.iter().zip(expected) {
        let scenario = config.train[case_index]
            .canonicalize()
            .map_err(display_err)?;
        let scenario_config: ach_minibar::EpisodeConfig =
            serde_json::from_slice(&fs::read(&scenario).map_err(display_err)?)
                .map_err(display_err)?;
        if row.case_index != case_index
            || row.scenario_sha256 != sha256(&fs::read(&scenario).map_err(display_err)?)
            || row.seed != seed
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
    {
        let input: serde_json::Value = serde_json::from_slice(&raw).map_err(display_err)?;
        if input.get("reward_profile").and_then(serde_json::Value::as_str).is_none() {
            return Err("new PPO runs require an explicit reward_profile; use resource_value_v3, or explicitly acknowledge an older reward contract".into());
        }
        if config.reward_profile != RewardProfile::ResourceValueV3 {
            if !config.allow_unsafe_reward {
                return Err("new PPO runs using a pre-V3 reward require allow_unsafe_reward=true; frozen checkpoints can still resume".into());
            }
            eprintln!("warning: requested a pre-V3 reward contract; preservation and action-accounting safeguards are not active");
        }
        if !config.research_only {
            return Err("new gradient training requires research_only=true: mission-effect evidence is not enforced and results are unqualified".into());
        }
        eprintln!("warning: research-only gradient training; policy is unqualified and mission-effect evidence is unavailable");
    }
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
    resolve_gradient_paths(&mut config, &config_dir)?;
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
    // Validate output publication before any expensive native startup episodes.
    // In particular a missing parent must fail before work becomes unrecordable.
    fs::create_dir(output).map_err(display_err)?;
    let baselines = if config.scripted_baselines {
        pool.install(|| evaluate_baselines(&development, &parent_config))?
    } else {
        Vec::new()
    };
    let (baseline_stats, train_stats, warm) =
        collect_initial_phases(&config, &actor, &rng, &train, &development, &pool, true)?;
    // Explicit one-time work; this never touches the sampler/optimizer RNG.
    let initial_reference =
        collect_initial_reference(&config, &train, &actor, &fingerprint, &pool)?;
    let reference_episodes = initial_reference.as_ref().map_or(0, |table| table.episodes);
    let reference_ticks = initial_reference
        .as_ref()
        .map_or(0, |table| table.native_ticks);
    let recent_development_scores = if config.selection_window > 1 {
        vec![baseline_stats.score]
    } else {
        Vec::new()
    };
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
        recent_development_scores,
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
    if checkpoint.config.record_initial_state {
        initial_snapshot::publish(output, &checkpoint, &raw)?;
    }
    save_gradient_artifacts(output, &checkpoint)?;
    if checkpoint.config.actor_archive_interval > 0 {
        write_actor_archive(output, &checkpoint, 0)?;
        save_gradient_report(output, &checkpoint, Some(0))?;
    }
    let target = checkpoint.config.iterations;
    gradient_train_loop(
        output,
        &mut checkpoint,
        train,
        development,
        pool,
        target,
        warm,
    )
}

/// Start an immutable new PPO data batch while retaining all learning state.
/// Ordinary resume still rejects changed data. Batch-local model selection is
/// reset because scores from different sampled encounters are not comparable.
pub fn fork_run(
    source: &Path,
    config_path: &Path,
    output: &Path,
    iterations_override: Option<usize>,
) -> Result<(), String> {
    if output.exists() {
        return Err(format!("refusing to overwrite {}", output.display()));
    }
    let source_bytes = fs::read(source.join("checkpoint.json")).map_err(display_err)?;
    let old: GradientCheckpoint = serde_json::from_slice(&source_bytes).map_err(display_err)?;
    if !old.config.research_only {
        return Err("gradient forks require a research-only source checkpoint; frozen checkpoints may resume in place".into());
    }
    if old.schema_version != GRADIENT_CHECKPOINT_VERSION || old.build_identity != build_identity() {
        return Err("fork source checkpoint/runtime identity differs".into());
    }
    old.config.validate_shape()?;
    if old.config.algorithm != GradientAlgorithm::Ppo || old.completed_iterations == 0 {
        return Err("fork requires a committed PPO update".into());
    }
    let old_parent = old.config.as_parent_config();
    if gradient_fingerprint(&old.config, &old_parent)? != old.input_fingerprint
        || gradient_bundle_inputs(&old.config, &old_parent)? != old.bundle_inputs
    {
        return Err("fork source input identity changed".into());
    }
    platoon_policy::validate_model(&old.actor).map_err(display_err)?;
    platoon_policy::validate_model(&old.best_actor).map_err(display_err)?;
    old.critic.validate().map_err(display_err)?;
    validate_adam_state(&old.actor_optimizer, old.actor.parameters.len())?;
    validate_adam_state(&old.critic_optimizer, old.critic.parameters.len())?;
    validate_initial_reference(&old)?;
    if old.rng.state == 0
        || old.critic.input_names != old.actor.input_names
        || old.critic.feature_schema != old.actor.feature_schema
        || old.critic.hidden != old.actor.hidden
        || old.critic.action_names != ["value"]
        || old.completed_iterations > old.config.iterations
    {
        return Err("fork source contains inconsistent learning state".into());
    }
    let mut config: GradientTrainingConfig =
        serde_json::from_slice(&fs::read(config_path).map_err(display_err)?)
            .map_err(display_err)?;
    let target = iterations_override.unwrap_or(config.iterations);
    if target > MAX_GRADIENT_ITERATIONS {
        return Err("fork iteration limit exceeded".into());
    }
    config.iterations = target.max(1);
    config.validate_shape()?;
    let canonical = config_path.canonicalize().map_err(display_err)?;
    resolve_gradient_paths(
        &mut config,
        canonical.parent().ok_or("config has no parent")?,
    )?;
    let semantic = |cfg: &GradientTrainingConfig| -> Result<serde_json::Value, String> {
        let mut value = serde_json::to_value(cfg).map_err(display_err)?;
        for field in [
            "train",
            "development",
            "seeds",
            "development_seeds",
            "scenario_seed_overrides",
            "iterations",
            "initial_policy",
        ] {
            value
                .as_object_mut()
                .ok_or("invalid config object")?
                .remove(field);
        }
        Ok(value)
    };
    if semantic(&config)? != semantic(&old.config)? {
        return Err("fork optimizer, algorithm or feature controls changed".into());
    }
    let mut check_rng = old.rng.clone();
    if initial_actor(&config, &mut check_rng)? != old.actor {
        return Err("fork initial policy differs from source raw actor".into());
    }
    let parent = config.as_parent_config();
    let fingerprint = gradient_fingerprint(&config, &parent)?;
    let inputs = gradient_bundle_inputs(&config, &parent)?;
    let train = prepare_cases(&config.train, config.side)?;
    let development = prepare_cases(&config.development, config.side)?;
    validate_resolved_partitions(&train, &development)?;
    let pool = worker_pool(config.workers)?;
    let baselines = if config.scripted_baselines {
        pool.install(|| evaluate_baselines(&development, &parent))?
    } else {
        Vec::new()
    };
    let (dev, baseline, warm) = collect_initial_phases(
        &config,
        &old.actor,
        &old.rng,
        &train,
        &development,
        &pool,
        target > 0,
    )?;
    let initial_reference =
        collect_initial_reference(&config, &train, &old.actor, &fingerprint, &pool)?;
    let reference_episodes = initial_reference.as_ref().map_or(0, |r| r.episodes);
    let reference_ticks = initial_reference.as_ref().map_or(0, |r| r.native_ticks);
    let lineage = serde_json::json!({"schema_version":1,"source_checkpoint":source.canonicalize().map_err(display_err)?.join("checkpoint.json"),"source_checkpoint_sha256":sha256(&source_bytes),"source_input_fingerprint":old.input_fingerprint,"parent_iterations":old.completed_iterations,"parent_episodes":old.completed_episodes,"parent_ticks":old.native_ticks,"transfer":"raw actor, critic, actor Adam, critic Adam and sampler RNG unchanged; fresh batch-local evaluation"});
    let recent_development_scores = if config.selection_window > 1 {
        vec![dev.score]
    } else {
        Vec::new()
    };
    let mut checkpoint = GradientCheckpoint {
        schema_version: GRADIENT_CHECKPOINT_VERSION,
        build_identity: build_identity(),
        config,
        input_fingerprint: fingerprint,
        bundle_inputs: inputs,
        actor: old.actor.clone(),
        critic: old.critic,
        actor_optimizer: old.actor_optimizer,
        critic_optimizer: old.critic_optimizer,
        rng: old.rng,
        completed_iterations: 0,
        best_development_score: dev.score,
        recent_development_scores,
        best_train_rollout_score_before_update: baseline.score,
        best_train_rollout_behavior: RolloutBehavior::Greedy,
        best_iteration: 0,
        best_actor: old.actor,
        completed_episodes: (dev.episodes
            + baseline.episodes
            + baselines.iter().map(|b| b.stats.episodes).sum::<usize>())
            as u64
            + reference_episodes,
        native_ticks: dev.native_ticks
            + baseline.native_ticks
            + baselines.iter().map(|b| b.stats.native_ticks).sum::<u64>()
            + reference_ticks,
        imitation_examples: Vec::new(),
        baselines,
        initial_reference,
    };
    fs::create_dir(output).map_err(display_err)?;
    atomic_write(
        &output.join("fork-source.json"),
        &serde_json::to_vec_pretty(&lineage).map_err(display_err)?,
    )?;
    save_gradient_artifacts(output, &checkpoint)?;
    if checkpoint.config.actor_archive_interval > 0 {
        write_actor_archive(output, &checkpoint, 0)?;
        save_gradient_report(output, &checkpoint, Some(0))?;
    }
    gradient_train_loop(
        output,
        &mut checkpoint,
        train,
        development,
        pool,
        target,
        warm,
    )
}

fn evaluate_for_config(
    cases: &[ScenarioCase],
    config: &GradientTrainingConfig,
    model: &DensePolicy,
    pool: &rayon::ThreadPool,
    training: bool,
) -> Result<EvaluationStats, String> {
    let defaults = if training {
        &config.seeds
    } else {
        &config.development_seeds
    };
    let parent = config.as_parent_config();
    if !config.parallel_evaluation {
        return pool.install(|| {
            if config.policy_decision_interval.is_none()
                && std::env::var_os("ACH_TRAIN_ACTIVITY_FILE").is_none()
            {
                evaluate_cases(cases, &parent, model, defaults)
            } else {
                evaluate_gradient_policy(
                    cases,
                    &parent,
                    PlatoonPolicy::Learned,
                    Some(model),
                    config.policy_decision_interval,
                    defaults,
                    if training {
                        "training_evaluation"
                    } else {
                        "development_evaluation"
                    },
                )
            }
        });
    }
    let jobs: Vec<_> = cases
        .iter()
        .enumerate()
        .flat_map(|(index, c)| {
            gradient_case_seeds(config, &c.source, defaults)
                .iter()
                .map(move |&seed| (index, seed))
        })
        .collect();
    let activity = Activity::new(
        if training {
            "training_evaluation"
        } else {
            "development_evaluation"
        },
        jobs.len(),
        config.workers,
    );
    let run = |job_index: usize| {
        let (index, seed) = jobs[job_index];
        run_evaluation_job(&cases[index], seed, config, model, &activity, job_index)
    };
    let results: Vec<Result<EpisodeMetrics, String>> = activity.with_heartbeat(|| {
        execute_episode_jobs(
            pool,
            jobs.len(),
            config.episode_schedule,
            |i| estimated_episode_work(&cases[jobs[i].0]),
            run,
        )
    });
    reduce_evaluation_results(cases, config, &jobs, results)
}

fn run_evaluation_job(
    case: &ScenarioCase,
    seed: u64,
    config: &GradientTrainingConfig,
    model: &DensePolicy,
    activity: &Activity,
    job_index: usize,
) -> Result<EpisodeMetrics, String> {
    let active = activity.start(
        job_index,
        &case.source,
        seed,
        None,
        estimated_episode_work(case),
    );
    let mut episode = case.config.clone();
    episode.seed = seed;
    episode.bots[config.side].platoon_policy = PlatoonPolicy::Learned;
    episode.bots[config.side].platoon_model = Some(model.clone());
    episode.bots[config.side].policy_decision_interval = config.policy_decision_interval;
    let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
    active.finish(metrics.summary.ticks);
    Ok(metrics)
}

fn reduce_evaluation_results(
    cases: &[ScenarioCase],
    config: &GradientTrainingConfig,
    jobs: &[(usize, u64)],
    results: Vec<Result<EpisodeMetrics, String>>,
) -> Result<EvaluationStats, String> {
    let mut stats = EvaluationStats::default();
    for ((index, _), metrics) in jobs.iter().zip(results) {
        let metrics = metrics?;
        if config.reward_profile.uses_resource_value()
            && !metrics
                .summary
                .outcomes
                .iter()
                .find(|o| o.side as usize == config.side)
                .is_some_and(|outcome| reward::resource_accounting_valid_for(config.reward_profile, outcome))
        {
            return Err("native evaluation has invalid resource accounting".into());
        }
        accumulate(
            &mut stats,
            &metrics,
            config.side,
            &cases[*index],
            config.reward_profile,
        );
    }
    finish_stats(&mut stats);
    Ok(stats)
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
        || (checkpoint.config.selection_window == 1 && !checkpoint.recent_development_scores.is_empty())
        || checkpoint.recent_development_scores.len() > checkpoint.config.selection_window
        || checkpoint
            .recent_development_scores
            .iter()
            .any(|score| !score.is_finite())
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
    gradient_train_loop(
        run_dir,
        &mut checkpoint,
        train,
        development,
        pool,
        target,
        None,
    )
}

fn resolve_gradient_paths(config: &mut GradientTrainingConfig, base: &Path) -> Result<(), String> {
    let mut parent = config.as_parent_config();
    resolve_config_paths(&mut parent, base)?;
    config.train = parent.train;
    config.development = parent.development;
    config.scenario_seed_overrides = parent.scenario_seed_overrides;
    if let Some(path) = config.initial_policy.as_mut() {
        resolve_path(path, base);
    }
    Ok(())
}

fn gradient_case_seeds<'a>(
    config: &'a GradientTrainingConfig,
    path: &Path,
    defaults: &'a [u64],
) -> &'a [u64] {
    config
        .scenario_seed_overrides
        .get(path)
        .map_or(defaults, Vec::as_slice)
}

// Preserve the original evaluation path and arithmetic for legacy experiments.
fn evaluate_cases(
    cases: &[ScenarioCase],
    config: &TrainingConfig,
    model: &DensePolicy,
    seeds: &[u64],
) -> Result<EvaluationStats, String> {
    if config.scenario_seed_overrides.is_empty() {
        return super::evaluate_cases(cases, config, model, seeds);
    }
    evaluate_gradient_policy(
        cases,
        config,
        PlatoonPolicy::Learned,
        Some(model),
        None,
        seeds,
        "serial_evaluation",
    )
}

fn evaluate_gradient_policy(
    cases: &[ScenarioCase],
    config: &TrainingConfig,
    policy: PlatoonPolicy,
    model: Option<&DensePolicy>,
    policy_decision_interval: Option<u64>,
    defaults: &[u64],
    phase: &'static str,
) -> Result<EvaluationStats, String> {
    let activity = Activity::new(
        phase,
        cases
            .iter()
            .map(|case| {
                config
                    .scenario_seed_overrides
                    .get(&case.source)
                    .map_or(defaults, Vec::as_slice)
                    .len()
            })
            .sum(),
        1,
    );
    activity.with_heartbeat(|| {
        let mut stats = EvaluationStats::default();
        for case in cases {
            let seeds = config
                .scenario_seed_overrides
                .get(&case.source)
                .map_or(defaults, Vec::as_slice);
            for &seed in seeds {
                let active = activity.start(
                    stats.episodes,
                    &case.source,
                    seed,
                    None,
                    estimated_episode_work(case),
                );
                let mut episode = case.config.clone();
                episode.seed = seed;
                episode.bots[config.side].platoon_policy = policy;
                episode.bots[config.side].platoon_model = model.cloned();
                if policy == PlatoonPolicy::Learned {
                    episode.bots[config.side].policy_decision_interval = policy_decision_interval;
                }
                let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
                active.finish(metrics.summary.ticks);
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
    })
}

fn evaluate_baselines(
    cases: &[ScenarioCase],
    config: &TrainingConfig,
) -> Result<Vec<BaselineResult>, String> {
    if config.scenario_seed_overrides.is_empty()
        && std::env::var_os("ACH_TRAIN_ACTIVITY_FILE").is_none()
    {
        return super::evaluate_baselines(cases, config);
    }
    [
        ("legacy", PlatoonPolicy::Legacy),
        ("coordinated", PlatoonPolicy::Coordinated),
        ("direct", PlatoonPolicy::Direct),
        ("screen", PlatoonPolicy::Screen),
        ("pincer", PlatoonPolicy::Pincer),
        ("regroup", PlatoonPolicy::Regroup),
    ]
    .into_iter()
    .map(|(name, policy)| {
        Ok(BaselineResult {
            policy: name.into(),
            stats: evaluate_gradient_policy(
                cases,
                config,
                policy,
                None,
                None,
                &config.development_seeds,
                "scripted_evaluation",
            )?,
        })
    })
    .collect()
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
        promotion_status: checkpoint.config.research_only.then(|| "research_only_unqualified".into()),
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
        || metadata.promotion_status.as_deref() != checkpoint.config.research_only.then_some("research_only_unqualified")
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
    let expected_schema = config
        .feature_schema
        .as_deref()
        .map(normalize_feature_schema)
        .transpose()?;
    if let Some(path) = &config.initial_policy {
        let model = DensePolicy::from_json(&fs::read_to_string(path).map_err(display_err)?)
            .map_err(display_err)?;
        platoon_policy::validate_model(&model).map_err(display_err)?;
        if model.hidden != config.hidden
            || expected_schema.is_some_and(|schema| model.feature_schema != schema)
        {
            return Err("initial policy schema or dimensions do not match configured actor".into());
        }
        return Ok(model);
    }
    let mut template = match expected_schema {
        None | Some(platoon_policy::FEATURE_SCHEMA) => platoon_policy::new_model(config.hidden),
        Some(platoon_policy::FEATURE_SCHEMA_V2) => platoon_policy::new_model_v2(config.hidden),
        Some(platoon_policy::FEATURE_SCHEMA_V3) => platoon_policy::new_model_v3(config.hidden),
        Some(platoon_policy::FEATURE_SCHEMA_V4) => platoon_policy::new_model_v4(config.hidden),
        Some(_) => unreachable!("validated feature schema"),
    }
    .map_err(display_err)?;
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

/// Keep legacy history metadata unchanged; expose opt-in RMS credit even at T=1.
fn append_actor_advantage_history(
    row: &mut serde_json::Value,
    config: &GradientTrainingConfig,
    episodes: &[TemperatureEpisode],
    actor_advantage: Option<serde_json::Value>,
) {
    if config.actor_advantage_normalization == ActorAdvantageNormalization::RmsScale {
        row["actor_advantage_normalization"] = "rms_scale".into();
    }
    if config.tempered() {
        row["sampling_temperature"] = temperature_summary(
            config.sampling_temperature,
            episodes,
            actor_advantage.unwrap_or(serde_json::Value::Null),
        );
    } else if config.actor_advantage_normalization == ActorAdvantageNormalization::RmsScale
        || (config.diagnostics
            && config.actor_advantage_baseline == ActorAdvantageBaseline::InitialReference)
    {
        row["actor_advantage"] = actor_advantage.unwrap_or(serde_json::Value::Null);
    }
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
    actor_weight: f64,
    critic_weight: f64,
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

/// Scale-only normalization of the eligible actor advantages: divide by their RMS (floored), subtract nothing.
/// Ineligible samples neither contribute to the RMS nor change. Exact zeros stay zero; extreme dynamic range
/// can underflow scaled nonzero f32 values to zero.
/// Non-finite inputs are refused before any sample is touched. Returns the denominator that was used.
fn rms_scale_actor_advantages(samples: &mut [PpoSample]) -> Result<f64, String> {
    let eligible: Vec<f64> = samples
        .iter()
        .filter(|sample| sample.actor_eligible)
        .map(|sample| f64::from(sample.advantage))
        .collect();
    if eligible.iter().any(|value| !value.is_finite()) {
        return Err("rms_scale actor advantage input is non-finite".into());
    }
    if eligible.is_empty() {
        return Ok(1.0);
    }
    let rms =
        (eligible.iter().map(|value| value * value).sum::<f64>() / eligible.len() as f64).sqrt();
    if !rms.is_finite() {
        return Err("rms_scale actor advantage denominator is non-finite".into());
    }
    let denominator = rms.max(RMS_DENOMINATOR_FLOOR);
    for sample in samples.iter_mut().filter(|sample| sample.actor_eligible) {
        let scaled = f64::from(sample.advantage) / denominator;
        if !scaled.is_finite() || scaled.abs() > f64::from(f32::MAX) {
            return Err("rms_scale actor advantage overflowed f32".into());
        }
        sample.advantage = scaled as f32;
    }
    Ok(denominator)
}

#[derive(Clone, Copy)]
struct RolloutJob {
    case_index: usize,
    seed: u64,
}

type RawRollout = Result<(usize, u64, PolicyEpisode, RewardComponents), String>;

/// Ephemeral speculative work. The real sampler advances only at consumption.
struct WarmRollouts {
    rng_before: DeterministicRng,
    rng_after: DeterministicRng,
    sample_seeds: Vec<u64>,
    collection_seconds: Option<f64>,
    runs: Result<Vec<RawRollout>, String>,
}

impl WarmRollouts {
    fn consume(self, rng: &mut DeterministicRng) -> Result<Vec<RawRollout>, String> {
        if *rng != self.rng_before {
            return Err("warm rollout sampler pre-state mismatch".into());
        }
        for expected in self.sample_seeds {
            if rng.next_u64() != expected {
                return Err("warm rollout sampler seed mismatch".into());
            }
        }
        if *rng != self.rng_after {
            return Err("warm rollout sampler post-state mismatch".into());
        }
        self.runs
    }
}

enum InitialResult {
    Evaluation(Box<Result<EpisodeMetrics, String>>),
    Rollout(Box<RawRollout>),
}

/// Group reductions retain the original error precedence and accumulation order.
fn collect_initial_phases(
    config: &GradientTrainingConfig,
    actor: &DensePolicy,
    rng: &DeterministicRng,
    train: &[ScenarioCase],
    development: &[ScenarioCase],
    pool: &rayon::ThreadPool,
    collect_first_rollout: bool,
) -> Result<(EvaluationStats, EvaluationStats, Option<WarmRollouts>), String> {
    if config.initial_phase_fusion.is_separate() {
        let dev = evaluate_for_config(development, config, actor, pool, false)?;
        let train = evaluate_for_config(train, config, actor, pool, true)?;
        return Ok((dev, train, None));
    }
    let evaluation_jobs = |cases: &[ScenarioCase], defaults: &[u64]| -> Vec<(usize, u64)> {
        cases
            .iter()
            .enumerate()
            .flat_map(|(index, case)| {
                gradient_case_seeds(config, &case.source, defaults)
                    .iter()
                    .map(move |&seed| (index, seed))
            })
            .collect()
    };
    let dev_jobs = evaluation_jobs(development, &config.development_seeds);
    let train_jobs = evaluation_jobs(train, &config.seeds);
    let mut preview_rng = rng.clone();
    let rollout_jobs: Vec<_> = if collect_first_rollout {
        train_jobs
            .iter()
            .flat_map(|&(case_index, seed)| {
                std::iter::repeat_n(RolloutJob { case_index, seed }, config.rollouts_per_case)
            })
            .map(|job| (job, preview_rng.next_u64()))
            .collect()
    } else {
        Vec::new()
    };
    // Setup failures belong after baseline checkpoint/archive/reference work.
    let rollout_actor = if collect_first_rollout {
        actor_view(actor, config.sampling_temperature).map(Some)
    } else {
        Ok(None)
    };
    let dev_end = dev_jobs.len();
    let train_end = dev_end + train_jobs.len();
    let count = train_end
        + if rollout_actor.is_ok() {
            rollout_jobs.len()
        } else {
            0
        };
    let mut activity = Activity::new("initial_phase_fusion", count, config.workers);
    if let Some(state) = &mut activity.state {
        state.fused_group_ends = Some((dev_end, train_end));
    }
    let collection_clock = activity.state.as_ref().map(|_| Instant::now());
    let results = activity.with_heartbeat(|| {
        execute_episode_jobs(
            pool,
            count,
            config.episode_schedule,
            |index| {
                if index < dev_end {
                    estimated_episode_work(&development[dev_jobs[index].0])
                } else if index < train_end {
                    estimated_episode_work(&train[train_jobs[index - dev_end].0])
                } else {
                    estimated_episode_work(&train[rollout_jobs[index - train_end].0.case_index])
                }
            },
            |index| {
                if index < dev_end {
                    let (case_index, seed) = dev_jobs[index];
                    InitialResult::Evaluation(Box::new(run_evaluation_job(
                        &development[case_index],
                        seed,
                        config,
                        actor,
                        &activity,
                        index,
                    )))
                } else if index < train_end {
                    let (case_index, seed) = train_jobs[index - dev_end];
                    InitialResult::Evaluation(Box::new(run_evaluation_job(
                        &train[case_index],
                        seed,
                        config,
                        actor,
                        &activity,
                        index,
                    )))
                } else {
                    let (job, sampler_seed) = &rollout_jobs[index - train_end];
                    InitialResult::Rollout(Box::new(run_rollout_job(
                        config,
                        rollout_actor
                            .as_ref()
                            .expect("rollout setup succeeded")
                            .as_ref()
                            .expect("positive target")
                            .as_ref(),
                        false,
                        &train[job.case_index],
                        job,
                        *sampler_seed,
                        &activity,
                        index,
                    )))
                }
            },
        )
    });
    let collection_seconds = collection_clock.map(|clock| clock.elapsed().as_secs_f64());
    drop(activity);
    let mut dev_results = Vec::with_capacity(dev_jobs.len());
    let mut train_results = Vec::with_capacity(train_jobs.len());
    let mut runs = Vec::with_capacity(rollout_jobs.len());
    for (index, result) in results.into_iter().enumerate() {
        match result {
            InitialResult::Evaluation(value) if index < dev_end => dev_results.push(*value),
            InitialResult::Evaluation(value) => train_results.push(*value),
            InitialResult::Rollout(value) => runs.push(*value),
        }
    }
    let dev = reduce_evaluation_results(development, config, &dev_jobs, dev_results)?;
    let baseline = reduce_evaluation_results(train, config, &train_jobs, train_results)?;
    let warm = if collect_first_rollout {
        Some(WarmRollouts {
            rng_before: rng.clone(),
            rng_after: preview_rng,
            collection_seconds,
            sample_seeds: rollout_jobs.iter().map(|(_, seed)| *seed).collect(),
            runs: rollout_actor.map(|_| runs),
        })
    } else {
        None
    };
    Ok((dev, baseline, warm))
}

struct RolloutBatch {
    imitation: Vec<ImitationExample>,
    ppo: Vec<PpoSample>,
    score: f64,
    episodes: u64,
    ticks: u64,
    mean_unforced_decisions: f64,
    mean_plan_switches: f64,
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
    mut warm: Option<WarmRollouts>,
) -> Result<(), String> {
    while checkpoint.completed_iterations < target_iteration {
        let iteration_start = Instant::now();
        let phase_clock = std::env::var_os("ACH_TRAIN_ACTIVITY_FILE").map(|_| Instant::now());
        let iteration = checkpoint.completed_iterations;
        let used_warm_rollouts = warm.is_some();
        let warm_collection_seconds = warm.as_ref().and_then(|warm| warm.collection_seconds);
        let rollout = if let Some(warm) = warm.take() {
            if iteration != 0 {
                return Err("warm rollouts require initial iteration".into());
            }
            let runs = warm.consume(&mut checkpoint.rng)?;
            reduce_rollout_results(checkpoint, &train, runs)?
        } else {
            collect_training_rollouts(checkpoint, &train, iteration, &pool)?
        };
        let rollout_seconds = phase_clock.map(|start| start.elapsed().as_secs_f64());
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
        let update_activity = Activity::new("optimizer_update", 0, 1);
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
        drop(update_activity);
        let update_end_seconds = phase_clock.map(|start| start.elapsed().as_secs_f64());
        let dev = evaluate_for_config(
            &development,
            &checkpoint.config,
            &checkpoint.actor,
            &pool,
            false,
        )?;
        let development_end_seconds = phase_clock.map(|start| start.elapsed().as_secs_f64());
        checkpoint.completed_episodes += dev.episodes as u64;
        checkpoint.native_ticks += dev.native_ticks;
        let (changed, selection_score) = if checkpoint.config.selection_window > 1 {
            checkpoint.recent_development_scores.push(dev.score);
            while checkpoint.recent_development_scores.len() > checkpoint.config.selection_window {
                checkpoint.recent_development_scores.remove(0);
            }
            let window_mean = checkpoint.recent_development_scores.iter().sum::<f64>()
                / checkpoint.recent_development_scores.len() as f64;
            (window_mean > checkpoint.best_development_score, Some(window_mean))
        } else {
            (dev.score > checkpoint.best_development_score, None)
        };
        if changed {
            checkpoint.best_development_score = selection_score.unwrap_or(dev.score);
            checkpoint.best_train_rollout_score_before_update = train_rollout_score_before_update;
            checkpoint.best_train_rollout_behavior = rollout_behavior;
            checkpoint.best_iteration = iteration + 1;
            checkpoint.best_actor = checkpoint.actor.clone();
        }
        checkpoint.completed_iterations += 1;
        let elapsed_seconds = iteration_start.elapsed().as_secs_f64().max(0.001);
        let iteration_episodes = rollout.episodes + dev.episodes as u64;
        let iteration_ticks = rollout.ticks + dev.native_ticks;
        // Warm rollouts were executed before iteration_start. Keep the step clock
        // and committed work accounting unchanged, but count only work inside
        // that clock for rates. This first step cannot estimate later full steps.
        let timed_episodes = if used_warm_rollouts {
            dev.episodes as u64
        } else {
            iteration_episodes
        };
        let timed_native_ticks = if used_warm_rollouts {
            dev.native_ticks
        } else {
            iteration_ticks
        };
        let episodes_per_second = timed_episodes as f64 / elapsed_seconds;
        let ticks_per_second = timed_native_ticks as f64 / elapsed_seconds;
        let remaining_iterations = target_iteration.saturating_sub(checkpoint.completed_iterations);
        let eta_seconds = if used_warm_rollouts && remaining_iterations > 0 {
            None
        } else {
            Some(remaining_iterations as f64 * elapsed_seconds)
        };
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
        if let Some(sel) = selection_score {
            row["development_selection_score"] = sel.into();
        }
        if used_warm_rollouts {
            row["throughput_scope"] = "iteration_step_excluding_precollected_rollout".into();
            row["timed_episodes"] = timed_episodes.into();
            row["timed_native_ticks"] = timed_native_ticks.into();
            row["eta_scope"] = if remaining_iterations > 0 {
                "unavailable_until_full_rollout_iteration"
            } else {
                "completed"
            }
            .into();
        }
        if let (Some(rollout_seconds), Some(update_end_seconds), Some(development_end_seconds)) =
            (rollout_seconds, update_end_seconds, development_end_seconds)
        {
            row["phase_timings"] = serde_json::json!({"schema_version":1,"rollout_seconds":rollout_seconds,"update_seconds":update_end_seconds-rollout_seconds,"development_seconds":development_end_seconds-update_end_seconds});
            if let Some(seconds) = warm_collection_seconds {
                row["phase_timings"]["rollout_scope"] =
                    "warm_result_consumption_and_reduction".into();
                row["phase_timings"]["initial_fused_collection_seconds"] = seconds.into();
            }
        }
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
        append_actor_advantage_history(
            &mut row,
            &checkpoint.config,
            &rollout.temperature_episodes,
            ppo_actor_advantage,
        );
        if let Some(sel) = selection_score {
            row["development_selection_score"] = sel.into();
        }
        if checkpoint.config.diagnostics {
            row["diagnostics"] = serde_json::json!({
                "schema_version": 1,
                "action_names": ach_core::platoon_policy::ACTION_NAMES,
                "mean_unforced_decisions": rollout.mean_unforced_decisions,
                "mean_plan_switches": rollout.mean_plan_switches,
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
            "gradient {}/{} {:?} train {:.2} dev {:.2} best {:.2}; {} episodes, {} ticks, {:.1} episodes/s, {:.1} ticks/s, ETA {}{}{}",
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
            eta_seconds.map_or_else(|| "unavailable".into(), |seconds| format!("{seconds:.0}s")),
            if changed { " | incumbent updated" } else { "" },
            if used_warm_rollouts {
                " | rates exclude precollected rollout work"
            } else {
                ""
            },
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
    let teacher_rollout =
        checkpoint.config.algorithm == GradientAlgorithm::Imitation && iteration == 0;
    let config = &checkpoint.config;
    let jobs: Vec<_> = cases
        .iter()
        .enumerate()
        .flat_map(|(case_index, case)| {
            gradient_case_seeds(config, &case.source, &config.seeds)
                .iter()
                .flat_map(move |&seed| {
                    std::iter::repeat_n(RolloutJob { case_index, seed }, config.rollouts_per_case)
                })
        })
        .map(|job| (job, checkpoint.rng.next_u64()))
        .collect();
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
    let activity = Activity::new("rollouts", jobs.len(), config.workers);
    let runs: Vec<RawRollout> = activity
        .with_heartbeat(|| {
            execute_episode_jobs(
                pool,
                jobs.len(),
                config.episode_schedule,
                |i| estimated_episode_work(&cases[jobs[i].0.case_index]),
                |job_index| {
                    let (job, sample_seed) = &jobs[job_index];
                    run_rollout_job(
                        config,
                        rollout_actor.as_ref(),
                        teacher_rollout,
                        &cases[job.case_index],
                        job,
                        *sample_seed,
                        &activity,
                        job_index,
                    )
                },
            )
        });
    reduce_rollout_results(checkpoint, cases, runs)
}

#[allow(clippy::too_many_arguments)]
fn run_rollout_job(
    config: &GradientTrainingConfig,
    model: &DensePolicy,
    teacher_rollout: bool,
    case: &ScenarioCase,
    job: &RolloutJob,
    sample_seed: u64,
    activity: &Activity,
    job_index: usize,
) -> RawRollout {
    let profile = config.reward_profile;

    let active = activity.start(
        job_index,
        &case.source,
        job.seed,
        Some(sample_seed),
        estimated_episode_work(case),
    );
    let mut episode_config = case.config.clone();
    episode_config.seed = job.seed;
    let bot = &mut episode_config.bots[config.side];
    bot.platoon_policy = PlatoonPolicy::Learned;
    bot.platoon_model = Some(model.clone());
    bot.policy_decision_interval = config.policy_decision_interval;
    bot.policy_sampling = if config.algorithm == GradientAlgorithm::Ppo {
        Some(PolicySamplingConfig { seed: sample_seed })
    } else {
        None
    };
    bot.policy_teacher = config.teacher;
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
        .find(|outcome| outcome.side as usize == config.side)
        .ok_or("native training rollout omitted the controlled side outcome")?;
    let components = case.reward(
        profile,
        config.side,
        outcome,
        episode.summary.actions_for_reward(config.side, profile.uses_side_action_count()).expect("live episode has action counts"),
        &episode.objective_success_ticks,
        episode.summary.ticks,
    );
    if !components.total.is_finite()
        || (profile.uses_resource_value()
            && !reward::resource_accounting_valid_for(profile, outcome))
    {
        return Err("native rollout reward is non-finite".into());
    }
    active.finish(episode.summary.ticks);
    Ok((job.case_index, job.seed, episode, components))
}

struct PendingPpoEpisode {
    case_index: usize,
    seed: u64,
    reward: f64,
    decisions: Vec<PolicyDecision>,
    step_snapshots: Vec<PolicyStepSnapshot>,
    final_snapshot: Option<PolicyStepSnapshot>,
    reference_score: Option<f64>,
}

fn combat_shaped_step_rewards(
    decisions: &[PolicyDecision],
    all_snapshots: &[PolicyStepSnapshot],
    final_snapshot: Option<PolicyStepSnapshot>,
    side: u8,
) -> Result<Vec<f32>, String> {
    if decisions.is_empty() {
        return Ok(Vec::new());
    }
    let snapshots: Vec<&PolicyStepSnapshot> = all_snapshots
        .iter()
        .filter(|snap| snap.side == side)
        .collect();
    if snapshots.len() != decisions.len() {
        return Err(format!(
            "policy decision count ({}) differs from step snapshot count ({})",
            decisions.len(),
            snapshots.len()
        ));
    }
    let first = snapshots[0];
    let init_own = (first.own_combat_value + first.own_lost_value).max(1.0);
    let init_enemy = (first.enemy_combat_value + first.enemy_lost_value).max(1.0);
    let phi = |snap: &PolicyStepSnapshot| -> f64 {
        let enemy_attrition = (snap.enemy_lost_value / init_enemy).clamp(0.0, 1.0);
        let own_attrition = (snap.own_lost_value / init_own).clamp(0.0, 1.0);
        let asset = snap
            .protected_asset_health_fraction
            .map_or(0.0, |h| f64::from(h.clamp(0.0, 1.0)));
        let raid = snap
            .raid_target_damage_fraction
            .map_or(0.0, |d| f64::from(d.clamp(0.0, 1.0)));
        0.12 * (enemy_attrition - own_attrition) + 0.10 * asset + 0.15 * raid
    };
    let mut rewards = Vec::with_capacity(snapshots.len());
    for t in 0..snapshots.len() {
        let curr_phi = phi(snapshots[t]);
        let next_snap = snapshots
            .get(t + 1)
            .copied()
            .or(final_snapshot.as_ref())
            .unwrap_or(snapshots[t]);
        let delta = (phi(next_snap) - curr_phi).clamp(-0.25, 0.25);
        if !delta.is_finite() {
            return Err("shaped step reward is non-finite".into());
        }
        rewards.push(delta as f32);
    }
    Ok(rewards)
}

fn reduce_rollout_results(
    checkpoint: &GradientCheckpoint,
    cases: &[ScenarioCase],
    runs: Vec<RawRollout>,
) -> Result<RolloutBatch, String> {
    let profile = checkpoint.config.reward_profile;
    let use_remediation_ppo = checkpoint.config.algorithm == GradientAlgorithm::Ppo
        && (checkpoint.config.actor_advantage_baseline == ActorAdvantageBaseline::GroupRelative
            || !checkpoint.config.step_reward_mode.is_terminal_only()
            || checkpoint.config.episode_weighted_loss);
    let mut result = RolloutBatch {
        imitation: Vec::new(),
        ppo: Vec::new(),
        score: 0.0,
        episodes: 0,
        ticks: 0,
        mean_unforced_decisions: 0.0,
        mean_plan_switches: 0.0,
        diagnostics: Vec::new(),
        reward_components: None,
        temperature_episodes: Vec::new(),
    };
    let mut unforced_total = 0_usize;
    let mut switches_total = 0_usize;
    let mut pending_ppo = Vec::new();
    for (run_index, run) in runs.into_iter().enumerate() {
        let (case_index, seed, episode, components) = run?;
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
                if !checkpoint
                    .config
                    .actor_advantage_normalization
                    .is_standardize()
                {
                    diagnostic["actor_advantage_normalization"] = "rms_scale".into();
                }
                diagnostic["initial_reference_score"] = reference.into();
                diagnostic["reference_score_delta"] = (reward - reference).into();
                diagnostic["reference_actor_advantage"] = ((reward - reference) / 1000.0).into();
            }
            result.diagnostics.push(diagnostic);
        }
        unforced_total += decisions
            .iter()
            .filter(|decision| decision.mask.iter().filter(|enabled| **enabled).count() > 1)
            .count();
        switches_total += count_plan_switches(&decisions);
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
                if use_remediation_ppo {
                    pending_ppo.push(PendingPpoEpisode {
                        case_index,
                        seed,
                        reward,
                        decisions,
                        step_snapshots: episode.step_snapshots,
                        final_snapshot: episode.final_step_snapshots[checkpoint.config.side],
                        reference_score,
                    });
                } else {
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
    }
    if result.episodes == 0 {
        return Err("gradient training produced no episodes".into());
    }
    result.score /= result.episodes as f64;
    result.mean_unforced_decisions = unforced_total as f64 / result.episodes as f64;
    result.mean_plan_switches = switches_total as f64 / result.episodes as f64;

    if !pending_ppo.is_empty() {
        let mut group_totals: BTreeMap<(usize, u64), (f64, usize)> = BTreeMap::new();
        if checkpoint.config.actor_advantage_baseline == ActorAdvantageBaseline::GroupRelative {
            for ep in &pending_ppo {
                let entry = group_totals.entry((ep.case_index, ep.seed)).or_insert((0.0, 0));
                entry.0 += ep.reward / 1000.0;
                entry.1 += 1;
            }
        }
        let gamma = checkpoint.config.gamma;
        let lambda = checkpoint.config.gae_lambda;
        let side = checkpoint.config.side as u8;
        for ep in pending_ppo {
            if ep.decisions.is_empty() {
                continue;
            }
            let mut values = Vec::with_capacity(ep.decisions.len());
            for decision in &ep.decisions {
                let value = checkpoint.critic.logits(&decision.inputs).map_err(display_err)?[0];
                if !value.is_finite() {
                    return Err("critic produced a non-finite value".into());
                }
                values.push(value);
            }
            let shaped_deltas = match checkpoint.config.step_reward_mode {
                StepRewardMode::TerminalOnly => None,
                StepRewardMode::CombatShapedV1 => Some(combat_shaped_step_rewards(
                    &ep.decisions,
                    &ep.step_snapshots,
                    ep.final_snapshot,
                    side,
                )?),
            };
            let mut critic_rewards = shaped_deltas
                .clone()
                .unwrap_or_else(|| vec![0.0; ep.decisions.len()]);
            *critic_rewards.last_mut().expect("nonempty decisions") += ep.reward as f32 / 1000.0;
            let (gae_advantages, return_targets) =
                generalized_advantages(&critic_rewards, &values, gamma, lambda);

            let actor_advantages = match checkpoint.config.actor_advantage_baseline {
                ActorAdvantageBaseline::Gae => gae_advantages,
                ActorAdvantageBaseline::InitialReference => {
                    let reference = ep
                        .reference_score
                        .ok_or("initial reference rows missing for episode")?;
                    let delta = (ep.reward - reference) / 1000.0;
                    if !delta.is_finite() || delta.abs() > f64::from(f32::MAX) {
                        return Err("initial reference actor advantage is non-finite".into());
                    }
                    let delta = delta as f32;
                    if let Some(mut rewards) = shaped_deltas {
                        *rewards.last_mut().expect("nonempty decisions") += delta;
                        discounted_returns_to_go(&rewards, gamma)
                    } else {
                        vec![delta; ep.decisions.len()]
                    }
                }
                ActorAdvantageBaseline::GroupRelative => {
                    let (sum, count) = group_totals[&(ep.case_index, ep.seed)];
                    let group_mean = sum / count as f64;
                    let delta = ep.reward / 1000.0 - group_mean;
                    if !delta.is_finite() || delta.abs() > f64::from(f32::MAX) {
                        return Err("group_relative actor advantage is non-finite".into());
                    }
                    let delta = delta as f32;
                    if let Some(mut rewards) = shaped_deltas {
                        *rewards.last_mut().expect("nonempty decisions") += delta;
                        discounted_returns_to_go(&rewards, gamma)
                    } else {
                        vec![delta; ep.decisions.len()]
                    }
                }
            };

            let eligible_flags: Vec<bool> = ep.decisions.iter().map(actor_eligible).collect();
            let eligible_count = eligible_flags.iter().filter(|e| **e).count();
            let total_count = ep.decisions.len();
            let (ep_actor_weight, ep_critic_weight) = if checkpoint.config.episode_weighted_loss {
                (
                    if eligible_count > 0 {
                        1.0 / eligible_count as f64
                    } else {
                        0.0
                    },
                    if total_count > 0 {
                        1.0 / total_count as f64
                    } else {
                        0.0
                    },
                )
            } else {
                (1.0, 1.0)
            };

            for ((decision, eligible), (advantage, return_target)) in ep
                .decisions
                .into_iter()
                .zip(eligible_flags)
                .zip(actor_advantages.into_iter().zip(return_targets))
            {
                result.ppo.push(PpoSample {
                    decision,
                    advantage,
                    return_target,
                    actor_eligible: eligible,
                    actor_weight: if eligible { ep_actor_weight } else { 0.0 },
                    critic_weight: ep_critic_weight,
                });
            }
        }
    }

    match checkpoint.config.algorithm {
        GradientAlgorithm::Imitation if result.imitation.is_empty() => {
            return Err("native imitation rollouts produced no unforced decisions".into());
        }
        _ => {}
    }
    Ok(result)
}

fn discounted_returns_to_go(rewards: &[f32], gamma: f32) -> Vec<f32> {
    let mut returns = vec![0.0; rewards.len()];
    let mut running = 0.0_f32;
    for i in (0..rewards.len()).rev() {
        running = rewards[i] + gamma * running;
        returns[i] = running;
    }
    returns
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
        .map(|(decision, (advantage, return_target))| {
            let eligible = actor_eligible(&decision);
            PpoSample {
                actor_eligible: eligible,
                decision,
                advantage,
                return_target,
                actor_weight: if eligible { 1.0 } else { 0.0 },
                critic_weight: 1.0,
            }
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
    let (actor_lr, _) = checkpoint
        .config
        .scheduled_learning_rates(checkpoint.completed_iterations);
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
                actor_lr,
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
    let n = samples.len() as f64;
    let mse = values
        .iter()
        .zip(samples)
        .map(|(value, sample)| (value - f64::from(sample.return_target)).powi(2))
        .sum::<f64>()
        / n;
    let target_mean = samples
        .iter()
        .map(|sample| f64::from(sample.return_target))
        .sum::<f64>()
        / n;
    let target_variance = samples
        .iter()
        .map(|sample| (f64::from(sample.return_target) - target_mean).powi(2))
        .sum::<f64>()
        / n;
    let explained_variance = (target_variance > 1.0e-12).then(|| 1.0 - mse / target_variance);
    Ok(serde_json::json!({
        "raw_actor_advantage": diagnostic_statistics(samples.iter()
            .filter(|sample| sample.actor_eligible).map(|sample| f64::from(sample.advantage))),
        "critic_value_before_update": diagnostic_statistics(values),
        "critic_return_target": diagnostic_statistics(samples.iter().map(|sample| f64::from(sample.return_target))),
        "critic_mse_before_update": mse,
        "critic_explained_variance": explained_variance,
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
    let report_actor_advantage = tempered
        || checkpoint.config.actor_advantage_normalization == ActorAdvantageNormalization::RmsScale
        || (checkpoint.config.diagnostics
            && checkpoint.config.actor_advantage_baseline
                == ActorAdvantageBaseline::InitialReference);
    let temperature = checkpoint.config.sampling_temperature;
    if samples.is_empty() {
        return Ok(PpoUpdate {
            diagnostics: None,
            actor_advantage: report_actor_advantage.then(|| actor_advantage_counts(&[], &[])),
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
    let raw_actor_advantages: Option<Vec<f32>> = report_actor_advantage.then(|| {
        samples
            .iter()
            .filter(|sample| sample.actor_eligible)
            .map(|sample| sample.advantage)
            .collect()
    });
    let episode_weighted = checkpoint.config.episode_weighted_loss;
    if checkpoint.config.actor_advantage_normalization == ActorAdvantageNormalization::RmsScale {
        rms_scale_actor_advantages(&mut samples)?;
    } else if episode_weighted {
        let weight_sum: f64 = samples
            .iter()
            .filter(|sample| sample.actor_eligible && sample.actor_weight > 0.0)
            .map(|sample| sample.actor_weight)
            .sum();
        if weight_sum > 0.0 {
            let mean = samples
                .iter()
                .filter(|sample| sample.actor_eligible && sample.actor_weight > 0.0)
                .map(|sample| sample.actor_weight * f64::from(sample.advantage))
                .sum::<f64>()
                / weight_sum;
            let variance = samples
                .iter()
                .filter(|sample| sample.actor_eligible && sample.actor_weight > 0.0)
                .map(|sample| sample.actor_weight * (f64::from(sample.advantage) - mean).powi(2))
                .sum::<f64>()
                / weight_sum;
            let stddev = variance.sqrt().max(1.0e-6);
            for sample in samples.iter_mut().filter(|sample| sample.actor_eligible) {
                sample.advantage = ((f64::from(sample.advantage) - mean) / stddev) as f32;
            }
        }
    } else if !actor_advantages.is_empty() {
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
    let (actor_lr, critic_lr) = checkpoint
        .config
        .scheduled_learning_rates(checkpoint.completed_iterations);
    let mut actor_sum = GradientAccumulator::new(checkpoint.actor.parameters.len());
    let mut critic_sum = GradientAccumulator::new(checkpoint.critic.parameters.len());
    for _ in 0..checkpoint.config.epochs {
        let mut indices: Vec<_> = (0..samples.len()).collect();
        checkpoint.rng.shuffle(&mut indices);
        for batch in indices.chunks(checkpoint.config.batch_size) {
            // Re-derived per minibatch: the base actor changes after each step.
            let sampled_actor = actor_view(&checkpoint.actor, temperature)?;
            // Validate once per parameter update instead of once per sample.
            sampled_actor
                .validate()
                .map_err(|e| format!("invalid policy: {e}"))?;
            checkpoint
                .critic
                .validate()
                .map_err(|e| format!("invalid policy: {e}"))?;
            actor_sum.clear();
            critic_sum.clear();
            let mut actor_examples = 0;
            let mut actor_weight_sum = 0.0_f64;
            let mut critic_weight_sum = 0.0_f64;
            for &index in batch {
                let sample = &samples[index];
                let decision = &sample.decision;
                if episode_weighted {
                    if sample.actor_eligible && sample.actor_weight > 0.0 {
                        ppo_accumulate_gradient_trusted_weighted(
                            &sampled_actor,
                            &decision.inputs,
                            &decision.mask,
                            decision.action,
                            decision.log_probability,
                            sample.advantage,
                            checkpoint.config.clip,
                            checkpoint.config.entropy,
                            sample.actor_weight,
                            &mut actor_sum,
                        )?;
                        actor_examples += 1;
                        actor_weight_sum += sample.actor_weight;
                    }
                    if sample.critic_weight > 0.0 {
                        value_accumulate_gradient_trusted_weighted(
                            &checkpoint.critic,
                            &decision.inputs,
                            sample.return_target,
                            sample.critic_weight,
                            &mut critic_sum,
                        )?;
                        critic_weight_sum += sample.critic_weight;
                    }
                } else {
                    if sample.actor_eligible {
                        ppo_accumulate_gradient_trusted(
                            &sampled_actor,
                            &decision.inputs,
                            &decision.mask,
                            decision.action,
                            decision.log_probability,
                            sample.advantage,
                            checkpoint.config.clip,
                            checkpoint.config.entropy,
                            &mut actor_sum,
                        )?;
                        actor_examples += 1;
                    }
                    value_accumulate_gradient_trusted(
                        &checkpoint.critic,
                        &decision.inputs,
                        sample.return_target,
                        &mut critic_sum,
                    )?;
                }
            }
            let actor_denom = if episode_weighted {
                if actor_weight_sum > 0.0 {
                    actor_weight_sum
                } else {
                    1.0
                }
            } else {
                actor_examples.max(1) as f64
            };
            let critic_denom = if episode_weighted {
                if critic_weight_sum > 0.0 {
                    critic_weight_sum
                } else {
                    1.0
                }
            } else {
                batch.len() as f64
            };
            let mut actor_gradient: Vec<f64> = actor_sum
                .sum()
                .iter()
                .map(|value| value / actor_denom)
                .collect();
            if tempered {
                pull_back_final_layer(&mut actor_gradient, &checkpoint.actor, temperature)?;
            }
            let actor_gradient: Vec<f32> = actor_gradient
                .into_iter()
                .map(|value| value as f32)
                .collect();
            let critic_gradient: Vec<f32> = critic_sum
                .sum()
                .iter()
                .map(|value| (value / critic_denom) as f32)
                .collect();
            let reference_zero_gradient = checkpoint.config.actor_advantage_baseline
                == ActorAdvantageBaseline::InitialReference
                && checkpoint.config.entropy == 0.0
                && actor_gradient.iter().all(|value| *value == 0.0);
            if actor_examples > 0 && !reference_zero_gradient {
                checkpoint.actor_optimizer.update(
                    &mut checkpoint.actor.parameters,
                    &actor_gradient,
                    actor_lr,
                    1.0,
                )?;
            }
            if !episode_weighted || critic_weight_sum > 0.0 {
                checkpoint.critic_optimizer.update(
                    &mut checkpoint.critic.parameters,
                    &critic_gradient,
                    critic_lr,
                    1.0,
                )?;
            }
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
        &output.join(if checkpoint.config.research_only { "research-best-policy.json" } else { "best-policy.json" }),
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
        "promotion_status": if checkpoint.config.research_only { "research_only_unqualified" } else { "unpromoted" },
        "reward_contract": reward::gradient_contract(checkpoint.config.reward_profile),
        "imitation_examples": checkpoint.imitation_examples.len(),
        "teacher_label_origin": checkpoint.config.teacher,
    });
    if let Some(reference) = &checkpoint.initial_reference {
        report["initial_reference"] = serde_json::to_value(reference).map_err(display_err)?;
        report["actor_advantage_baseline"] = "initial_reference".into();
        if !checkpoint
            .config
            .actor_advantage_normalization
            .is_standardize()
        {
            report["actor_advantage_normalization"] = "rms_scale".into();
        }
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
mod phase_fusion_tests {
    use super::*;

    #[test]
    fn warm_work_defers_errors_and_real_rng_until_consumed_once() {
        let mut real = DeterministicRng::new(17);
        let original = real.clone();
        let make_warm = || {
            let mut preview = original.clone();
            let seeds = (0..4).map(|_| preview.next_u64()).collect();
            WarmRollouts {
                rng_before: original.clone(),
                rng_after: preview,
                sample_seeds: seeds,
                collection_seconds: None,
                runs: Err("deferred rollout setup failure".into()),
            }
        };
        drop(make_warm());
        assert_eq!(real, original);
        let warm = make_warm();
        let expected = warm.rng_after.clone();
        assert_eq!(real, original);
        assert_eq!(
            warm.consume(&mut real).err().unwrap(),
            "deferred rollout setup failure"
        );
        assert_eq!(real, expected);
        let before_mismatch = real.clone();
        assert_eq!(
            make_warm().consume(&mut real).err().unwrap(),
            "warm rollout sampler pre-state mismatch"
        );
        assert_eq!(real, before_mismatch);
    }

    #[test]
    fn fused_activity_keeps_global_and_group_indices_and_disabled_path() {
        let disabled = Activity::with_path(None, "initial_phase_fusion", 3, 2);
        assert!(disabled.state.is_none());
        assert!(
            disabled
                .start(2, Path::new("unused"), 7, Some(11), 20)
                .started
                .is_none()
        );
        let path = std::env::temp_dir().join(format!(
            "ach-fused-activity-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut activity = Activity::with_path(Some(path.clone()), "initial_phase_fusion", 3, 2);
        activity.state.as_mut().unwrap().fused_group_ends = Some((1, 2));
        let dev = activity.start(0, Path::new("dev"), 7, None, 20);
        let rollout = activity.start(2, Path::new("train"), 9, Some(11), 20);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["active_workers"], 2);
        assert_eq!(value["active_jobs"][0]["group"], "development_evaluation");
        assert_eq!(value["active_jobs"][1]["group"], "rollouts");
        assert_eq!(value["active_jobs"][1]["job_index"], 2);
        assert_eq!(value["active_jobs"][1]["group_job_index"], 0);
        dev.finish(3);
        drop(rollout);
        activity.start(1, Path::new("train"), 9, None, 20).finish(5);
        drop(activity);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["completed_episodes"], 2);
        assert_eq!(value["failed_episodes"], 1);
        assert_eq!(value["native_ticks"], 8);
        assert_eq!(value["peak_active_workers"], 2);
        assert_eq!(value["joined"], true);
        fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::*;
    use std::sync::{Barrier, Condvar};

    #[test]
    fn priority_queue_ties_use_canonical_index_and_visit_every_job_once() {
        let pool = worker_pool(1).unwrap();
        let visited = Mutex::new(Vec::new());
        let result = execute_episode_jobs(
            &pool,
            4,
            EpisodeSchedule::LongestEstimatedWorkFirstV1,
            |i| [2, 8, 8, 1][i],
            |i| {
                visited.lock().unwrap().push(i);
                i
            },
        );
        assert_eq!(*visited.lock().unwrap(), [1, 2, 0, 3]);
        assert_eq!(result, [0, 1, 2, 3]);
    }

    #[test]
    fn reversed_completion_preserves_canonical_float_reduction_and_seed_pairing() {
        let pool = worker_pool(4).unwrap();
        let barrier = Barrier::new(4);
        let turn = (Mutex::new(3), Condvar::new());
        let completed = Mutex::new(Vec::new());
        // Non-associative values expose accidentally reducing completion order.
        let values = [1e16_f64, 1.0, -1e16, 1.0];
        let seeds = [101_u64, 103, 107, 109];
        let result = execute_episode_jobs(
            &pool,
            4,
            EpisodeSchedule::LongestEstimatedWorkFirstV1,
            |i| i as u64,
            |i| {
                barrier.wait();
                let mut next = turn.0.lock().unwrap();
                while *next != i {
                    next = turn.1.wait(next).unwrap();
                }
                completed.lock().unwrap().push(i);
                *next = next.saturating_sub(1);
                turn.1.notify_all();
                (seeds[i], values[i])
            },
        );
        assert_eq!(*completed.lock().unwrap(), [3, 2, 1, 0]);
        assert_eq!(result.iter().map(|r| r.0).collect::<Vec<_>>(), seeds);
        assert_eq!(result.iter().map(|r| r.1).sum::<f64>(), 1.0);
    }

    #[test]
    fn disabled_activity_has_no_state_clock_or_job_allocation() {
        let activity = Activity::with_path(None, "test", 1, 1);
        assert!(activity.state.is_none());
        let job = activity.start(0, Path::new("unused"), 7, None, 20);
        assert!(job.started.is_none());
        job.finish(11);
    }

    #[test]
    fn activity_tracks_real_active_jobs_errors_and_joined_totals() {
        let path = std::env::temp_dir().join(format!(
            "ach-activity-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let activity = Activity::with_path(Some(path.clone()), "test", 2, 4);
        let first = activity.start(0, Path::new("case-a"), 7, Some(19), 40);
        let second = activity.start(1, Path::new("case-b"), 11, Some(23), 80);
        let read =
            || serde_json::from_slice::<serde_json::Value>(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(read()["active_workers"], 2);
        first.finish(13);
        assert_eq!(read()["active_workers"], 1);
        drop(second); // An error return must release the active slot too.
        drop(activity);
        let value = read();
        assert_eq!(value["active_workers"], 0);
        assert_eq!(value["peak_active_workers"], 2);
        assert_eq!(value["worker_capacity"], 4);
        assert_eq!(value["completed_episodes"], 1);
        assert_eq!(value["finished_episodes"], 2);
        assert_eq!(value["failed_episodes"], 1);
        assert_eq!(value["native_ticks"], 13);
        assert_eq!(value["joined"], true);
        assert_eq!(value["recent_jobs"][0]["seed"], 7);
        assert_eq!(value["recent_jobs"][0]["sampler_seed"], 19);
        assert_eq!(value["recent_jobs"][1]["failed"], true);
        assert!(value["recent_jobs"][1]["native_ticks"].is_null());
        assert!(value["single_job_tail_seconds"].as_f64().unwrap() >= 0.0);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn activity_heartbeat_refreshes_blocked_job_elapsed_and_tail_without_inventing_work() {
        let path = std::env::temp_dir().join(format!(
            "ach-heartbeat-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let activity = Activity::with_path(Some(path.clone()), "test", 2, 1);
        activity.with_heartbeat_interval(std::time::Duration::from_millis(5), || {
            activity.start(0, Path::new("fast"), 7, None, 1).finish(11);
            let slow = activity.start(1, Path::new("blocked"), 9, Some(13), 100);
            let initial: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            let deadline = Instant::now() + std::time::Duration::from_secs(2);
            let current = loop {
                let value: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                if value["elapsed_seconds"].as_f64().unwrap()
                    > initial["elapsed_seconds"].as_f64().unwrap() + 0.02
                    || Instant::now() >= deadline
                {
                    break value;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            };
            assert!(
                current["elapsed_seconds"].as_f64().unwrap()
                    > initial["elapsed_seconds"].as_f64().unwrap() + 0.02
            );
            assert!(
                current["single_job_tail_seconds"].as_f64().unwrap()
                    > initial["single_job_tail_seconds"].as_f64().unwrap()
            );
            assert!(
                current["active_jobs"][0]["duration_seconds"]
                    .as_f64()
                    .unwrap()
                    >= 0.02
            );
            assert_eq!(current["completed_episodes"], 1);
            assert_eq!(current["failed_episodes"], 0);
            assert_eq!(current["native_ticks"], 11);
            assert_eq!(current["active_workers"], 1);
            assert_eq!(current["joined"], false);
            slow.finish(17);
        });
        drop(activity);
        let joined = fs::read(&path).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&joined).unwrap();
        assert_eq!(value["joined"], true);
        assert_eq!(value["completed_episodes"], 2);
        assert_eq!(value["native_ticks"], 28);
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert_eq!(fs::read(&path).unwrap(), joined);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn activity_heartbeat_shutdown_is_immediate_on_error_and_panic() {
        let path = std::env::temp_dir().join(format!(
            "ach-heartbeat-shutdown-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let activity = Activity::with_path(Some(path.clone()), "test", 2, 1);
        let started = Instant::now();
        let result: Result<(), &str> = activity
            .with_heartbeat_interval(std::time::Duration::from_secs(60), || Err("injected"));
        assert_eq!(result, Err("injected"));
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        let result = std::panic::catch_unwind(|| {
            activity.with_heartbeat_interval(std::time::Duration::from_secs(60), || {
                let _job = activity.start(0, Path::new("panic"), 7, None, 1);
                panic!("injected job panic");
            });
        });
        assert!(result.is_err());
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        drop(activity);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(value["failed_episodes"], 1);
        assert_eq!(value["native_ticks"], 0);
        assert_eq!(value["joined"], true);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn activity_heartbeat_disabled_runs_non_send_work_on_calling_thread() {
        let activity = Activity::with_path(None, "disabled", 1, 1);
        let value = std::rc::Rc::new(std::cell::Cell::new(0));
        let thread = std::thread::current().id();
        let result = activity.with_heartbeat(|| {
            assert_eq!(std::thread::current().id(), thread);
            value.set(7);
            13
        });
        assert_eq!(result, 13);
        assert_eq!(value.get(), 7);
        assert!(activity.state.is_none());
    }

    #[test]
    fn activity_finished_retention_is_bounded_without_losing_phase_totals() {
        // An unwritable optional path must not abort work.
        let activity = Activity::with_path(Some(PathBuf::new()), "test", 259, 1);
        for i in 0..259 {
            activity
                .start(i, Path::new("case"), i as u64, None, 20)
                .finish(3);
        }
        let state = activity.state.as_ref().unwrap();
        let counts = state.counts.lock().unwrap();
        assert_eq!(counts.finished.len(), 256);
        assert_eq!(counts.finished[0]["job_index"], 3);
        assert_eq!(counts.completed, 259);
        assert_eq!(counts.ticks, 777);
        assert!(counts.active.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_archive_marks_and_validates_sidecar_without_changing_legacy_shape() {
        let root = std::env::temp_dir().join(format!("ach-archive-status-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let actor = platoon_policy::new_model(2).unwrap();
        let mut rng = DeterministicRng::new(1);
        let critic = new_critic(&actor, &mut rng).unwrap();
        let mut checkpoint = GradientCheckpoint {
            schema_version: GRADIENT_CHECKPOINT_VERSION, build_identity: serde_json::Value::Null,
            config: GradientTrainingConfig { actor_archive_interval: 1, research_only: true, ..Default::default() },
            input_fingerprint: "test".into(), bundle_inputs: vec![], actor: actor.clone(), critic: critic.clone(),
            actor_optimizer: Adam::new(actor.parameters.len()), critic_optimizer: Adam::new(critic.parameters.len()), rng,
            completed_iterations: 0, best_development_score: 0.0, recent_development_scores: vec![],
            best_train_rollout_score_before_update: 0.0, best_train_rollout_behavior: RolloutBehavior::Greedy,
            best_iteration: 0, best_actor: actor, completed_episodes: 0, native_ticks: 0,
            imitation_examples: vec![], baselines: vec![], initial_reference: None,
        };
        let research = root.join("research");
        write_actor_archive(&research, &checkpoint, 0).unwrap();
        validate_actor_archive(&research, &checkpoint, 0).unwrap();
        let (_, metadata_path) = actor_archive_paths(&research, 0);
        let mut metadata: serde_json::Value = serde_json::from_slice(&fs::read(&metadata_path).unwrap()).unwrap();
        assert_eq!(metadata["promotion_status"], "research_only_unqualified");
        metadata.as_object_mut().unwrap().remove("promotion_status");
        fs::write(&metadata_path, serde_json::to_vec(&metadata).unwrap()).unwrap();
        assert!(validate_actor_archive(&research, &checkpoint, 0).is_err());
        checkpoint.config.research_only = false;
        let legacy = root.join("legacy");
        write_actor_archive(&legacy, &checkpoint, 0).unwrap();
        validate_actor_archive(&legacy, &checkpoint, 0).unwrap();
        let (_, legacy_metadata) = actor_archive_paths(&legacy, 0);
        let value: serde_json::Value = serde_json::from_slice(&fs::read(legacy_metadata).unwrap()).unwrap();
        assert!(value.get("promotion_status").is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exact_reference_validation_checks_nonuniform_row_order_after_rehash() {
        let root = std::env::temp_dir().join(format!(
            "ach-gradient-reference-order-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let actor = platoon_policy::new_model(2).unwrap();
        let policy = root.join("actor.json");
        fs::write(&policy, actor.to_json().unwrap()).unwrap();
        let mut paths = Vec::new();
        for name in ["first.json", "second.json"] {
            let path = root.join(name);
            fs::write(
                &path,
                serde_json::to_vec(&ach_minibar::EpisodeConfig::default()).unwrap(),
            )
            .unwrap();
            paths.push(path.canonicalize().unwrap());
        }
        let config = GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            train: paths.clone(),
            seeds: vec![99],
            scenario_seed_overrides: [
                (paths[0].clone(), vec![23, 17]),
                (paths[1].clone(), vec![31]),
            ]
            .into(),
            initial_policy: Some(policy.clone()),
            actor_advantage_baseline: ActorAdvantageBaseline::InitialReference,
            gamma: 1.0,
            gae_lambda: 1.0,
            ..Default::default()
        };
        let critic = new_critic(&actor, &mut DeterministicRng::new(1)).unwrap();
        let mut checkpoint = ppo_checkpoint(&actor, critic, config);
        let rows: Vec<_> = [(0, 23), (0, 17), (1, 31)]
            .into_iter()
            .map(|(case_index, seed)| InitialReferenceRow {
                case_index,
                scenario_sha256: sha256(&fs::read(&paths[case_index]).unwrap()),
                seed,
                score: seed as f64,
                ticks: 1,
            })
            .collect();
        checkpoint.completed_episodes = 3;
        checkpoint.native_ticks = 3;
        checkpoint.initial_reference = Some(InitialReference {
            schema_version: 1,
            initial_policy_sha256: sha256(&fs::read(policy).unwrap()),
            input_fingerprint: checkpoint.input_fingerprint.clone(),
            build_identity: checkpoint.build_identity.clone(),
            side: checkpoint.config.side,
            reward_profile: checkpoint.config.reward_profile,
            rows_sha256: sha256(&serde_json::to_vec(&rows).unwrap()),
            rows,
            episodes: 3,
            native_ticks: 3,
        });
        validate_initial_reference(&checkpoint).unwrap();
        let table = checkpoint.initial_reference.as_mut().unwrap();
        table.rows.swap(1, 2);
        table.rows_sha256 = sha256(&serde_json::to_vec(&table.rows).unwrap());
        assert!(
            validate_initial_reference(&checkpoint)
                .unwrap_err()
                .contains("scenario/seed order")
        );
        let _ = fs::remove_dir_all(root);
    }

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
                actor_weight: 1.0,
                critic_weight: 1.0,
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
                actor_weight: 0.0,
                critic_weight: 1.0,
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
            recent_development_scores: Vec::new(),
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
            recent_development_scores: Vec::new(),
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
            actor_weight: 1.0,
            critic_weight: 1.0,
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
            recent_development_scores: Vec::new(),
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
                    actor_weight: 1.0,
                    critic_weight: 1.0,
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

/// ACH-1191: opt-in scale-only actor advantage normalization for `initial_reference` credit. Pure numeric and
/// in-memory synthetic samples only: no World, rollout, scenario file or optimizer subprocess.
#[cfg(test)]
mod rms_scale_tests {
    use super::*;

    fn decision(action: usize, x: f32, actor: &DensePolicy) -> PolicyDecision {
        let mask = [true, true, true, true];
        let mut decision = PolicyDecision {
            side: 0,
            tick: ach_core::Tick(0),
            mission: ach_core::MissionKey {
                id: ach_core::MissionId(1),
                revision: 0,
            },
            inputs: vec![x],
            logits: vec![0.0; 4],
            mask,
            action,
            log_probability: 0.0,
            teacher_action: action,
            behavior: PolicyBehavior::Sampled,
        };
        decision.log_probability =
            crate::gradient::action_distribution(actor, &decision.inputs, &mask).unwrap()[action]
                .ln();
        decision
    }

    fn actor() -> DensePolicy {
        let mut actor = DensePolicy::zeroed(
            "test",
            vec!["x".into()],
            vec!["a".into(), "b".into(), "c".into(), "d".into()],
            0,
        )
        .unwrap();
        for (index, parameter) in actor.parameters.iter_mut().enumerate() {
            *parameter = ((index as f32) * 0.41).sin() * 0.5;
        }
        actor
    }

    fn samples(values: &[(f32, bool)]) -> Vec<PpoSample> {
        let actor = actor();
        values
            .iter()
            .enumerate()
            .map(|(index, (advantage, eligible))| PpoSample {
                decision: decision(index % 4, 0.3 + index as f32 * 0.2, &actor),
                advantage: *advantage,
                return_target: 0.25 + index as f32,
                actor_eligible: *eligible,
                actor_weight: if *eligible { 1.0 } else { 0.0 },
                critic_weight: 1.0,
            })
            .collect()
    }

    fn eligible(values: &[f32]) -> Vec<(f32, bool)> {
        values.iter().map(|value| (*value, true)).collect()
    }

    fn advantages(samples: &[PpoSample]) -> Vec<f32> {
        samples.iter().map(|sample| sample.advantage).collect()
    }

    fn config(normalization: ActorAdvantageNormalization, entropy: f32) -> GradientTrainingConfig {
        GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            epochs: 1,
            batch_size: 16,
            learning_rate: 0.05,
            entropy,
            gamma: 1.0,
            gae_lambda: 1.0,
            actor_advantage_baseline: ActorAdvantageBaseline::InitialReference,
            actor_advantage_normalization: normalization,
            ..GradientTrainingConfig::default()
        }
    }

    fn checkpoint(config: GradientTrainingConfig) -> GradientCheckpoint {
        let actor = actor();
        let critic =
            DensePolicy::zeroed("critic", vec!["x".into()], vec!["value".into()], 0).unwrap();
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
            recent_development_scores: Vec::new(),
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

    fn probability(actor: &DensePolicy, action: usize, x: f32) -> f64 {
        f64::from(crate::gradient::action_distribution(actor, &[x], &[true; 4]).unwrap()[action])
    }

    #[test]
    fn initial_snapshot_captures_complete_pre_update_state_and_rejects_missing_provenance() {
        let mut state = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.0));
        assert!(initial_snapshot::record(&state, b"config", b"executable").is_err());
        state.build_identity = build_identity();
        state.bundle_inputs.push(BundleInput {
            role: "initial_policy".into(),
            path: "synthetic.json".into(),
            sha256: sha256(b"synthetic"),
        });
        let mut semantic = state.config.clone();
        semantic.iterations = 0;
        state.input_fingerprint = sha256(
            &serde_json::to_vec(&(&state.build_identity, semantic, &state.bundle_inputs)).unwrap(),
        );
        if let Some(reference) = &mut state.initial_reference {
            reference.rows_sha256 = sha256(&serde_json::to_vec(&reference.rows).unwrap());
        }
        let before = serde_json::to_value(&state).unwrap();
        let bytes = initial_snapshot::record(&state, b"config", b"executable").unwrap();
        state.completed_iterations = 1;
        state.actor.parameters[0] += 1.0;
        let captured: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(captured["checkpoint"], before);
        assert_eq!(captured["executable_sha256"], sha256(b"executable"));
        assert_eq!(captured["config_source_sha256"], sha256(b"config"));
        let material = captured["fingerprint_material_json"].as_str().unwrap();
        assert_eq!(sha256(material.as_bytes()), state.input_fingerprint);
        assert!(initial_snapshot::record(&state, b"config", b"executable").is_err());
    }

    #[test]
    fn diagnostic_reference_counters_match_presence_without_changing_learning_or_rng() {
        for normalization in [
            ActorAdvantageNormalization::Standardize,
            ActorAdvantageNormalization::RmsScale,
        ] {
            let mut ordinary = checkpoint(config(normalization, 0.0));
            let mut observed = ordinary.clone();
            observed.config.diagnostics = true;
            let batch = samples(&eligible(&[-1.0, 0.0, 0.0]));
            train_ppo(&mut ordinary, batch.clone()).unwrap();
            let update = train_ppo(&mut observed, batch).unwrap();
            let counts = update.actor_advantage.unwrap();
            assert_eq!(counts["eligible"], 3);
            assert_eq!(counts["raw_zero"], 2);
            assert_eq!(
                counts["standardized_zero"],
                if normalization == ActorAdvantageNormalization::RmsScale {
                    2
                } else {
                    0
                }
            );
            assert_eq!(
                counts["zero_raw_made_positive"],
                if normalization == ActorAdvantageNormalization::Standardize {
                    2
                } else {
                    0
                }
            );
            let mut row = serde_json::json!({});
            append_actor_advantage_history(&mut row, &observed.config, &[], Some(counts.clone()));
            assert_eq!(row["actor_advantage"], counts);
            assert_eq!(ordinary.actor, observed.actor);
            assert_eq!(ordinary.critic, observed.critic);
            assert_eq!(
                serde_json::to_value(&ordinary.actor_optimizer).unwrap(),
                serde_json::to_value(&observed.actor_optimizer).unwrap()
            );
            assert_eq!(
                serde_json::to_value(&ordinary.critic_optimizer).unwrap(),
                serde_json::to_value(&observed.critic_optimizer).unwrap()
            );
            assert_eq!(
                serde_json::to_value(&ordinary.rng).unwrap(),
                serde_json::to_value(&observed.rng).unwrap()
            );
        }
    }

    #[test]
    fn exact_zeros_and_signs_survive_where_standardization_would_move_them() {
        // The motivating case: raw [-1, 0, 0].
        let mut mixed = samples(&eligible(&[-1.0, 0.0, 0.0]));
        let denominator = rms_scale_actor_advantages(&mut mixed).unwrap();
        assert!((denominator - (1.0_f64 / 3.0).sqrt()).abs() < 1.0e-12);
        let out = advantages(&mixed);
        assert_eq!(out[1], 0.0);
        assert_eq!(out[2], 0.0);
        assert!(
            out[0] < 0.0 && ((-out[0] as f64) - 3.0_f64.sqrt()).abs() < 1.0e-6,
            "{out:?}"
        );
        // What the default standardizer does to the same input: zeros become positive credit.
        let raw = [-1.0_f64, 0.0, 0.0];
        let mean = raw.iter().sum::<f64>() / 3.0;
        let deviation = (raw.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 3.0).sqrt();
        assert!((0.0 - mean) / deviation > 0.0);

        // A constant negative delta is kept (standardization erases it to zero).
        let mut constant = samples(&eligible(&[-2.0, -2.0, -2.0]));
        rms_scale_actor_advantages(&mut constant).unwrap();
        assert_eq!(advantages(&constant), vec![-1.0, -1.0, -1.0]);

        // All zero stays exactly zero (floored denominator, no 0/0).
        let mut zero = samples(&eligible(&[0.0, 0.0, 0.0, 0.0]));
        let floor = rms_scale_actor_advantages(&mut zero).unwrap();
        assert_eq!(floor, RMS_DENOMINATOR_FLOOR);
        assert!(
            advantages(&zero)
                .iter()
                .all(|value| *value == 0.0 && value.is_sign_positive())
        );

        // Mixed signs and magnitudes against an independent derivation; no mean is subtracted.
        let values = [3.0_f32, -1.0, 0.0, 2.0, -0.25];
        let rms = (values.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / 5.0).sqrt();
        let mut mixed = samples(&eligible(&values));
        rms_scale_actor_advantages(&mut mixed).unwrap();
        for (out, raw) in advantages(&mixed).into_iter().zip(values) {
            assert_eq!(out, (f64::from(raw) / rms) as f32);
            assert_eq!(out == 0.0, raw == 0.0);
            assert_eq!(out.is_sign_negative(), raw.is_sign_negative());
        }

        // A single eligible sample keeps its sign (standardization maps it to zero).
        let mut single = samples(&eligible(&[-0.5]));
        rms_scale_actor_advantages(&mut single).unwrap();
        assert_eq!(advantages(&single), vec![-1.0]);
    }

    #[test]
    fn ineligible_samples_are_excluded_from_the_rms_and_never_changed() {
        let mut mixed = samples(&[
            (-1.0, true),
            (0.0, true),
            (0.0, true),
            (1000.0, false),
            (-1000.0, false),
        ]);
        let before: Vec<_> = mixed
            .iter()
            .map(|s| (s.decision.action, s.return_target))
            .collect();
        let denominator = rms_scale_actor_advantages(&mut mixed).unwrap();
        assert!(
            (denominator - (1.0_f64 / 3.0).sqrt()).abs() < 1.0e-12,
            "the masked samples leaked into the RMS"
        );
        let out = advantages(&mixed);
        assert_eq!((out[3], out[4]), (1000.0, -1000.0));
        // Critic targets and decisions are untouched.
        assert_eq!(
            mixed
                .iter()
                .map(|s| (s.decision.action, s.return_target))
                .collect::<Vec<_>>(),
            before
        );
        // No eligible sample at all is a no-op.
        let mut none = samples(&[(5.0, false)]);
        rms_scale_actor_advantages(&mut none).unwrap();
        assert_eq!(advantages(&none), vec![5.0]);
    }

    #[test]
    fn non_finite_or_overflowing_inputs_are_refused_before_any_sample_changes() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let mut batch = samples(&eligible(&[1.0, bad, -1.0]));
            let before = advantages(&batch);
            assert!(rms_scale_actor_advantages(&mut batch).is_err());
            assert_eq!(
                advantages(&batch)
                    .iter()
                    .map(|v| v.to_bits())
                    .collect::<Vec<_>>(),
                before.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );
        }
        // A non-finite value on an INELIGIBLE sample is not an eligible input.
        let mut masked = samples(&[(1.0, true), (f32::NAN, false)]);
        assert!(rms_scale_actor_advantages(&mut masked).is_ok());
        // Squares overflow f64 only beyond f32 range, so a huge finite pair is still normalized to unit RMS.
        let mut huge = samples(&eligible(&[f32::MAX, -f32::MAX]));
        rms_scale_actor_advantages(&mut huge).unwrap();
        assert!(
            advantages(&huge)
                .iter()
                .all(|v| v.is_finite() && v.abs() == 1.0)
        );
    }

    #[test]
    fn default_omission_explicit_standardize_and_opt_in_serialization() {
        let default = GradientTrainingConfig::default();
        assert!(default.actor_advantage_normalization.is_standardize());
        let default_json = serde_json::to_value(&default).unwrap();
        assert!(
            default_json.get("actor_advantage_normalization").is_none(),
            "default must be omitted"
        );
        // Explicit standardize is the same bytes as omitted, so the fingerprint input is identical.
        let mut explicit = default.clone();
        explicit.actor_advantage_normalization = ActorAdvantageNormalization::Standardize;
        assert_eq!(
            serde_json::to_vec(&explicit).unwrap(),
            serde_json::to_vec(&default).unwrap()
        );
        let parsed: GradientTrainingConfig = serde_json::from_value(
            serde_json::json!({"actor_advantage_normalization": "standardize"}),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_vec(&parsed).unwrap(),
            serde_json::to_vec(&default).unwrap()
        );
        // An old config without the key still loads as the default.
        let old: GradientTrainingConfig = serde_json::from_value(default_json).unwrap();
        assert!(old.actor_advantage_normalization.is_standardize());
        // The opt-in is distinct on the wire and round-trips.
        let opt_in = config(ActorAdvantageNormalization::RmsScale, 0.0);
        let value = serde_json::to_value(&opt_in).unwrap();
        assert_eq!(value["actor_advantage_normalization"], "rms_scale");
        let back: GradientTrainingConfig = serde_json::from_value(value).unwrap();
        assert_eq!(
            back.actor_advantage_normalization,
            ActorAdvantageNormalization::RmsScale
        );
        let mut as_standardize = opt_in.clone();
        as_standardize.actor_advantage_normalization = ActorAdvantageNormalization::Standardize;
        assert_ne!(
            serde_json::to_vec(&opt_in).unwrap(),
            serde_json::to_vec(&as_standardize).unwrap()
        );
        assert!(
            serde_json::from_value::<GradientTrainingConfig>(
                serde_json::json!({"actor_advantage_normalization": "mean_center"})
            )
            .is_err()
        );
    }

    #[test]
    fn the_opt_in_is_valid_only_with_initial_reference_credit() {
        let base = |normalization, baseline| GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            train: vec!["train.json".into()],
            development: vec!["dev.json".into()],
            gamma: 1.0,
            gae_lambda: 1.0,
            initial_policy: Some("initial.json".into()),
            actor_advantage_baseline: baseline,
            actor_advantage_normalization: normalization,
            ..GradientTrainingConfig::default()
        };
        base(
            ActorAdvantageNormalization::RmsScale,
            ActorAdvantageBaseline::InitialReference,
        )
        .validate_shape()
        .unwrap();
        base(
            ActorAdvantageNormalization::Standardize,
            ActorAdvantageBaseline::InitialReference,
        )
        .validate_shape()
        .unwrap();
        base(
            ActorAdvantageNormalization::Standardize,
            ActorAdvantageBaseline::Gae,
        )
        .validate_shape()
        .unwrap();
        let error = base(
            ActorAdvantageNormalization::RmsScale,
            ActorAdvantageBaseline::Gae,
        )
        .validate_shape()
        .unwrap_err();
        assert!(error.contains("initial_reference"), "{error}");
        // The existing reference prerequisites still apply.
        let mut missing_policy = base(
            ActorAdvantageNormalization::RmsScale,
            ActorAdvantageBaseline::InitialReference,
        );
        missing_policy.initial_policy = None;
        assert!(missing_policy.validate_shape().is_err());
    }

    #[test]
    fn the_actor_step_follows_the_preserved_sign_and_zero_credit_is_a_no_op() {
        let x = 0.5_f32;
        // A lone negative-credit sample lowers its action's probability; positive raises it. Standardize would
        // give a singleton zero credit and no step at all.
        for (advantage, action) in [(-0.6_f32, 1_usize), (0.6, 2)] {
            let mut rms = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.0));
            let before = probability(&rms.actor, action, x);
            let batch = vec![PpoSample {
                decision: decision(action, x, &rms.actor),
                advantage,
                return_target: 0.1,
                actor_eligible: true,
                actor_weight: 1.0,
                critic_weight: 1.0,
            }];
            train_ppo(&mut rms, batch.clone()).unwrap();
            let after = probability(&rms.actor, action, x);
            assert_eq!(
                after < before,
                advantage < 0.0,
                "advantage {advantage}: {before} -> {after}"
            );
            let mut standard = checkpoint(config(ActorAdvantageNormalization::Standardize, 0.0));
            let untouched = standard.actor.parameters.clone();
            train_ppo(&mut standard, batch).unwrap();
            assert_eq!(
                standard.actor.parameters, untouched,
                "standardization erases a singleton's credit"
            );
        }

        // All-zero credit with no entropy: the actor optimizer does not run; parameters, moments and step counter
        // are exactly the checkpoint's. The critic still trains on its unchanged GAE-path targets.
        let mut zero = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.0));
        let (parameters, optimizer) = (
            zero.actor.parameters.clone(),
            format!("{:?}", zero.actor_optimizer),
        );
        let critic_before = zero.critic.parameters.clone();
        let batch = samples(&eligible(&[0.0, 0.0, 0.0]));
        train_ppo(&mut zero, batch).unwrap();
        assert_eq!(zero.actor.parameters, parameters);
        assert_eq!(format!("{:?}", zero.actor_optimizer), optimizer);
        assert_ne!(
            zero.critic.parameters, critic_before,
            "critic targets must still drive the critic"
        );

        // A declared entropy objective is separate: zero credit does not suppress it.
        let mut entropy = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.05));
        let parameters = entropy.actor.parameters.clone();
        train_ppo(&mut entropy, samples(&eligible(&[0.0, 0.0, 0.0]))).unwrap();
        assert_ne!(
            entropy.actor.parameters, parameters,
            "entropy must still move the actor"
        );
    }

    #[test]
    fn temperature_one_rms_reports_eligible_zero_and_sign_counts_without_changing_default_shape() {
        let mut batch = samples(&[(-1.0, true), (0.0, true), (0.0, true), (1000.0, false)]);
        batch[3].decision.mask = [false, false, false, true];
        batch[3].decision.log_probability = 0.0;
        batch[3].actor_eligible = actor_eligible(&batch[3].decision);
        assert!(!batch[3].actor_eligible, "singleton masks are critic-only");

        let mut rms = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.0));
        rms.config.initial_policy = Some("synthetic-in-memory-actor.json".into());
        assert_eq!(rms.config.sampling_temperature, 1.0);
        assert_eq!(
            rms.config.actor_advantage_baseline,
            ActorAdvantageBaseline::InitialReference
        );
        let update = train_ppo(&mut rms, batch.clone()).unwrap();
        let counts = update
            .actor_advantage
            .expect("RMS must report actor credit at T=1");
        assert_eq!(counts["eligible"], 3);
        assert_eq!(counts["raw_zero"], 2);
        assert_eq!(counts["raw_negative"], 1);
        assert_eq!(counts["standardized_zero"], 2);
        assert_eq!(counts["standardized_negative"], 1);
        assert_eq!(counts["standardized_positive"], 0);
        assert_eq!(counts["zero_raw_made_positive"], 0);
        assert_eq!(counts["zero_raw_made_negative"], 0);
        let mut row = serde_json::json!({"iteration": 1});
        append_actor_advantage_history(&mut row, &rms.config, &[], Some(counts.clone()));
        assert_eq!(row["actor_advantage_normalization"], "rms_scale");
        assert_eq!(row["actor_advantage"], counts);
        assert!(
            row.get("sampling_temperature").is_none(),
            "do not invent a temperature episode summary at T=1"
        );

        let mut standard = checkpoint(config(ActorAdvantageNormalization::Standardize, 0.0));
        assert_eq!(standard.config.sampling_temperature, 1.0);
        let update = train_ppo(&mut standard, batch).unwrap();
        assert!(
            update.actor_advantage.is_none(),
            "default Standardize T=1 keeps its existing report shape"
        );
        let mut row = serde_json::json!({"iteration": 1});
        let before = row.clone();
        append_actor_advantage_history(&mut row, &standard.config, &[], update.actor_advantage);
        assert_eq!(row, before, "default T=1 history remains unchanged");
    }

    #[test]
    fn zero_credit_samples_get_no_policy_gradient_from_the_credit_itself() {
        // Samples [-1, 0, 0] at distinct inputs: only the first contributes. Removing the zero-credit samples
        // (as ineligible) must leave the update to the first sample's own gradient direction unchanged in sign
        // for its action, and the zero-credit actions' log-probabilities must not be pushed up by the credit.
        let mut with_zeros = checkpoint(config(ActorAdvantageNormalization::RmsScale, 0.0));
        let probabilities_before = [
            probability(&with_zeros.actor, 0, 0.3),
            probability(&with_zeros.actor, 1, 0.5),
            probability(&with_zeros.actor, 2, 0.7),
        ];
        let batch = samples(&eligible(&[-1.0, 0.0, 0.0]));
        train_ppo(&mut with_zeros, batch).unwrap();
        let first_after = probability(&with_zeros.actor, 0, 0.3);
        assert!(
            first_after < probabilities_before[0],
            "the negative-credit action did not lose probability"
        );
        // Standardization of the same batch would have made the two zero-credit samples positive credit.
        let mut standard = checkpoint(config(ActorAdvantageNormalization::Standardize, 0.0));
        train_ppo(&mut standard, samples(&eligible(&[-1.0, 0.0, 0.0]))).unwrap();
        assert_ne!(
            standard.actor.parameters, with_zeros.actor.parameters,
            "the two modes must differ on this batch"
        );
    }
}
