//! Pure PPO learning kernel for the four-class opening investment head
//! (`ach-opening-investment-v1`: defer, mex, power, llt).
//!
//! No simulator, no World, no `run_opening`: callers hand in already-recorded
//! episodes. The kernel validates them, turns paired-reference rewards into
//! actor advantages, and applies masked PPO plus a separate critic, reusing
//! the generic math in `crate::gradient`. Evidence that is missing, invalid,
//! rejected or unresolved is refused, never treated as zero.

use crate::gradient::{
    Adam, ppo_loss_and_gradient_precise_trusted as ppo_loss_and_gradient,
    value_loss_and_gradient_trusted as value_loss_and_gradient,
};
use ach_core::policy::DensePolicy;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const OPENING_PPO_SCHEMA: &str = "ach-opening-ppo-v1";
pub const FEATURE_SCHEMA: &str = "ach-opening-investment-v1";
pub const ACTION_NAMES: [&str; 4] = ["defer", "mex", "power", "llt"];
pub const ACTION_COUNT: usize = 4;
const CRITIC_OUTPUT: &str = "value";
const MAX_EPISODES_PER_UPDATE: usize = 64;
const MAX_STEPS_PER_EPISODE: usize = 256;
const MAX_ID_BYTES: usize = 256;

/// Explicitly bounded hyperparameters (see `validate`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningPpoConfig {
    pub schema: String,
    /// Frozen id of the scalar reward contract; episodes must carry the same id.
    pub reward_contract: String,
    /// Advantage = (sampled - reference) / scale, in (1e-6, 1e6).
    pub advantage_scale: f64,
    /// Absolute advantage bound after scaling, in (0, 100].
    pub advantage_clip: f32,
    /// PPO ratio clip, in (0, 0.5].
    pub clip: f32,
    /// Entropy bonus, in [0, 0.1].
    pub entropy_coefficient: f32,
    pub actor_learning_rate: f32,
    pub critic_learning_rate: f32,
    pub max_grad_norm: f32,
    /// 1..=16 passes per update.
    pub epochs: usize,
    /// 1..=4096 samples per optimizer step.
    pub minibatch_size: usize,
    /// Max |stored - recomputed| log probability for sampled steps, in (0, 0.01].
    pub log_prob_tolerance: f32,
    pub max_episodes_per_update: usize,
    pub max_steps_per_episode: usize,
}

impl OpeningPpoConfig {
    pub fn new(reward_contract: &str) -> Self {
        Self {
            schema: OPENING_PPO_SCHEMA.into(),
            reward_contract: reward_contract.into(),
            advantage_scale: 1.0,
            advantage_clip: 5.0,
            clip: 0.2,
            entropy_coefficient: 0.01,
            actor_learning_rate: 0.01,
            critic_learning_rate: 0.01,
            max_grad_norm: 1.0,
            epochs: 4,
            minibatch_size: 32,
            log_prob_tolerance: 1.0e-4,
            max_episodes_per_update: 16,
            max_steps_per_episode: 128,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let in_range = |v: f32, lo: f32, hi: f32| v.is_finite() && v > lo && v <= hi;
        if self.schema != OPENING_PPO_SCHEMA {
            return Err("opening PPO config schema mismatch".into());
        }
        check_id("reward_contract", &self.reward_contract)?;
        if !(self.advantage_scale.is_finite()
            && self.advantage_scale > 1.0e-6
            && self.advantage_scale < 1.0e6
            && in_range(self.advantage_clip, 0.0, 100.0)
            && in_range(self.clip, 0.0, 0.5)
            && self.entropy_coefficient.is_finite()
            && (0.0..=0.1).contains(&self.entropy_coefficient)
            && in_range(self.actor_learning_rate, 0.0, 0.1)
            && in_range(self.critic_learning_rate, 0.0, 0.1)
            && in_range(self.max_grad_norm, 0.0, 100.0)
            && in_range(self.log_prob_tolerance, 0.0, 0.01)
            && (1..=16).contains(&self.epochs)
            && (1..=4096).contains(&self.minibatch_size)
            && (1..=MAX_EPISODES_PER_UPDATE).contains(&self.max_episodes_per_update)
            && (1..=MAX_STEPS_PER_EPISODE).contains(&self.max_steps_per_episode))
        {
            return Err("opening PPO hyperparameter outside its declared bound".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionBehavior {
    Sampled,
    Greedy,
    Teacher,
}

/// One recorded decision of one side (mirrors the investment decision trace).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningStep {
    pub side: u8,
    pub tick: u64,
    pub inputs: Vec<f32>,
    /// Class legality in `ACTION_NAMES` order; `defer` must be true.
    pub mask: [bool; ACTION_COUNT],
    pub action: usize,
    /// Behavior-policy ln-probability of `action` under the masked softmax.
    pub log_probability: f32,
    pub behavior: DecisionBehavior,
}

impl OpeningStep {
    pub fn legal_count(&self) -> usize {
        self.mask.iter().filter(|m| **m).count()
    }

    /// Forced step: only `defer` is legal. Critic-only.
    pub fn is_forced(&self) -> bool {
        self.legal_count() <= 1
    }

    pub fn actor_eligible(&self) -> bool {
        self.behavior == DecisionBehavior::Sampled && !self.is_forced()
    }
}

/// Reward evidence shared by sampled episodes and reference episodes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningEpisode {
    pub episode_id: String,
    /// Layout/orientation/seed key shared with the paired baseline reference.
    pub pair_key: String,
    pub side: u8,
    pub horizon_ticks: u64,
    pub decision_interval_ticks: u64,
    /// `OpeningPpoState::updates()` of the actor that produced the episode.
    pub actor_update_index: u64,
    pub feature_schema: String,
    pub action_names: Vec<String>,
    pub reward_contract: String,
    /// `None` means missing evidence and is refused.
    pub reward: Option<f64>,
    pub rejected_orders: u32,
    pub unresolved_jobs: u32,
    pub steps: Vec<OpeningStep>,
}

/// Cached baseline reference for one (pair_key, side).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairedReference {
    pub pair_key: String,
    pub side: u8,
    pub horizon_ticks: u64,
    pub decision_interval_ticks: u64,
    pub reward_contract: String,
    pub reward: Option<f64>,
    pub rejected_orders: u32,
    pub unresolved_jobs: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceCache {
    entries: BTreeMap<String, PairedReference>,
}

impl ReferenceCache {
    fn key(pair_key: &str, side: u8) -> String {
        format!("{pair_key}#{side}")
    }

    /// Re-inserting identical evidence is a no-op; conflicting evidence refuses.
    pub fn insert(&mut self, reference: PairedReference) -> Result<(), String> {
        check_id("reference pair_key", &reference.pair_key)?;
        let key = Self::key(&reference.pair_key, reference.side);
        match self.entries.get(&key) {
            Some(existing) if *existing != reference => {
                Err(format!("conflicting reference for {key}"))
            }
            Some(_) => Ok(()),
            None => {
                self.entries.insert(key, reference);
                Ok(())
            }
        }
    }

    pub fn get(&self, pair_key: &str, side: u8) -> Option<&PairedReference> {
        self.entries.get(&Self::key(pair_key, side))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Small finite-episode ledger. Reserve BEFORE running native episodes; every
/// sampled episode consumed by `update` and every `record_failed` aborted one
/// counts, nothing resets. Reference episodes are the caller's to reserve.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EpisodeBudget {
    max_episodes: u64,
    reserved: u64,
    completed: u64,
    failed: u64,
}

impl EpisodeBudget {
    pub fn new(max_episodes: u64) -> Self {
        Self {
            max_episodes,
            reserved: 0,
            completed: 0,
            failed: 0,
        }
    }

    pub fn reserve(&mut self, count: u64) -> Result<(), String> {
        let next = self.reserved.checked_add(count).ok_or("budget overflow")?;
        if next > self.max_episodes {
            return Err("episode budget exhausted; reservation refused".into());
        }
        self.reserved = next;
        Ok(())
    }

    pub fn record_failed(&mut self, count: u64) -> Result<(), String> {
        if count > self.outstanding() {
            return Err("failed episodes exceed outstanding reservations".into());
        }
        self.failed += count;
        Ok(())
    }

    pub fn outstanding(&self) -> u64 {
        self.reserved - self.completed - self.failed
    }

    pub fn reserved(&self) -> u64 {
        self.reserved
    }

    pub fn completed(&self) -> u64 {
        self.completed
    }

    pub fn failed(&self) -> u64 {
        self.failed
    }

    pub fn max_episodes(&self) -> u64 {
        self.max_episodes
    }

    fn validate(&self) -> Result<(), String> {
        let spent = self.completed.checked_add(self.failed);
        if self.reserved > self.max_episodes || spent.is_none_or(|s| s > self.reserved) {
            return Err("episode budget ledger is inconsistent".into());
        }
        Ok(())
    }
}

/// Deterministic splitmix64 stream used only for minibatch shuffling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShuffleRng {
    state: u64,
}

impl ShuffleRng {
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn shuffle(&mut self, items: &mut [usize]) {
        for i in (1..items.len()).rev() {
            let j = (self.next() % (i as u64 + 1)) as usize;
            items.swap(i, j);
        }
    }
}

/// Learner state and checkpoint. Cloned, updated and committed atomically.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningPpoState {
    schema: String,
    config: OpeningPpoConfig,
    actor: DensePolicy,
    critic: DensePolicy,
    actor_optimizer: Adam,
    critic_optimizer: Adam,
    budget: EpisodeBudget,
    rng: ShuffleRng,
    updates: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UpdateReport {
    pub update_index: u64,
    pub episodes: usize,
    pub steps: usize,
    pub forced_steps: usize,
    pub non_sampled_steps: usize,
    pub actor_samples: usize,
    pub actor_samples_by_class: [usize; ACTION_COUNT],
    pub clipped_advantages: usize,
    pub mean_advantage: f64,
    pub actor_optimizer_steps: u64,
    pub critic_optimizer_steps: u64,
    pub actor_loss: f64,
    pub critic_loss: f64,
    pub actor_changed: bool,
    /// Mean (old - new) log probability over actor samples after the update.
    pub approx_kl: f64,
}

struct Sample {
    inputs: Vec<f32>,
    mask: [bool; ACTION_COUNT],
    action: usize,
    old_log_probability: f32,
    advantage: f32,
    return_target: f32,
}

impl OpeningPpoState {
    pub fn new(
        config: OpeningPpoConfig,
        actor: DensePolicy,
        critic: DensePolicy,
        max_episodes: u64,
        shuffle_seed: u64,
    ) -> Result<Self, String> {
        let state = Self {
            schema: OPENING_PPO_SCHEMA.into(),
            actor_optimizer: Adam::new(actor.parameters.len()),
            critic_optimizer: Adam::new(critic.parameters.len()),
            config,
            actor,
            critic,
            budget: EpisodeBudget::new(max_episodes),
            rng: ShuffleRng {
                state: shuffle_seed,
            },
            updates: 0,
        };
        state.validate()?;
        Ok(state)
    }

    pub fn actor(&self) -> &DensePolicy {
        &self.actor
    }

    pub fn critic(&self) -> &DensePolicy {
        &self.critic
    }

    pub fn config(&self) -> &OpeningPpoConfig {
        &self.config
    }

    /// Number of successful updates; episodes must be tagged with it.
    pub fn updates(&self) -> u64 {
        self.updates
    }

    pub fn budget(&self) -> &EpisodeBudget {
        &self.budget
    }

    pub fn budget_mut(&mut self) -> &mut EpisodeBudget {
        &mut self.budget
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != OPENING_PPO_SCHEMA {
            return Err("opening PPO checkpoint schema mismatch".into());
        }
        self.config.validate()?;
        self.budget.validate()?;
        ach_core::opening_investment::validate_model(&self.actor)
            .map_err(|e| format!("opening actor contract: {e}"))?;
        self.critic.validate().map_err(|e| format!("critic: {e}"))?;
        let names_match = self.actor.action_names.iter().eq(ACTION_NAMES.iter());
        if self.actor.feature_schema != FEATURE_SCHEMA || !names_match {
            return Err("actor is not an ach-opening-investment-v1 four-class head".into());
        }
        if self.critic.feature_schema != self.actor.feature_schema
            || self.critic.input_names != self.actor.input_names
            || self.critic.action_names != [CRITIC_OUTPUT]
        {
            return Err("critic must share the actor inputs and have one `value` output".into());
        }
        for (optimizer, model, what) in [
            (&self.actor_optimizer, &self.actor, "actor"),
            (&self.critic_optimizer, &self.critic, "critic"),
        ] {
            let value = serde_json::to_value(optimizer).map_err(|e| e.to_string())?;
            let ok = ["first_moment", "second_moment"].iter().all(|field| {
                value[field].as_array().is_some_and(|moments| {
                    moments.len() == model.parameters.len()
                        && moments.iter().all(|m| {
                            m.as_f64().is_some_and(|n| {
                                n.is_finite() && (*field != "second_moment" || n >= 0.)
                            })
                        })
                })
            });
            if !ok {
                return Err(format!("{what} optimizer state does not match its model"));
            }
        }
        if self.updates > self.budget.completed() {
            return Err("checkpoint updates exceed completed episode budget".into());
        }
        if self.actor_optimizer.step() > self.updates.saturating_mul(1 << 20)
            || self.critic_optimizer.step() > self.updates.saturating_mul(1 << 20)
        {
            return Err("optimizer step count exceeds the update count bound".into());
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, String> {
        self.validate()?;
        serde_json::to_string(self).map_err(|e| e.to_string())
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let state: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        state.validate()?;
        Ok(state)
    }

    /// One PPO update. Atomic: on any error `self` is unchanged.
    pub fn update(
        &mut self,
        episodes: &[OpeningEpisode],
        references: &ReferenceCache,
    ) -> Result<UpdateReport, String> {
        let mut next = self.clone();
        let report = next.apply(episodes, references)?;
        *self = next;
        Ok(report)
    }

    fn apply(
        &mut self,
        episodes: &[OpeningEpisode],
        references: &ReferenceCache,
    ) -> Result<UpdateReport, String> {
        let config = self.config.clone();
        if episodes.is_empty() || episodes.len() > config.max_episodes_per_update {
            return Err("episode batch is empty or larger than max_episodes_per_update".into());
        }
        if episodes.len() as u64 > self.budget.outstanding() {
            return Err("batch exceeds the outstanding reserved episode budget".into());
        }
        let mut ids = BTreeSet::new();
        let mut samples = Vec::new();
        let mut critic_samples = Vec::new();
        let mut report = UpdateReport {
            update_index: self.updates,
            episodes: episodes.len(),
            ..UpdateReport::default()
        };
        let mut advantage_sum = 0.0;
        for episode in episodes {
            if !ids.insert(episode.episode_id.as_str()) {
                return Err(format!("duplicate episode id {}", episode.episode_id));
            }
            let reward = self.validate_episode(episode)?;
            let reference = references
                .get(&episode.pair_key, episode.side)
                .ok_or_else(|| format!("no paired reference for {}", episode.episode_id))?;
            let reference_reward = validate_reference(episode, reference, &config)?;
            // Subtract in f64 before narrowing so small gains survive.
            let raw = (reward - reference_reward) / config.advantage_scale;
            let bound = f64::from(config.advantage_clip);
            if !raw.is_finite() {
                return Err("advantage is non-finite".into());
            }
            if raw.abs() > bound {
                report.clipped_advantages += 1;
            }
            let advantage = raw.clamp(-bound, bound) as f32;
            let target = reward / config.advantage_scale;
            if !target.is_finite() || target.abs() > f64::from(f32::MAX) {
                return Err("critic return target is out of range".into());
            }
            for step in &episode.steps {
                report.steps += 1;
                report.forced_steps += usize::from(step.is_forced());
                report.non_sampled_steps += usize::from(step.behavior != DecisionBehavior::Sampled);
                let sample = Sample {
                    inputs: step.inputs.clone(),
                    mask: step.mask,
                    action: step.action,
                    old_log_probability: step.log_probability,
                    advantage,
                    return_target: target as f32,
                };
                if step.actor_eligible() {
                    report.actor_samples += 1;
                    report.actor_samples_by_class[step.action] += 1;
                    advantage_sum += f64::from(advantage);
                    samples.push(sample);
                } else {
                    critic_samples.push(sample);
                }
            }
        }
        if report.steps == 0 {
            return Err("batch contains no decisions".into());
        }
        report.mean_advantage = if samples.is_empty() {
            0.0
        } else {
            advantage_sum / samples.len() as f64
        };

        // Critic sees every step; the actor sees only eligible ones.
        let all: Vec<&Sample> = samples.iter().chain(critic_samples.iter()).collect();
        let actor_before = self.actor.parameters.clone();
        let actor_steps_before = self.actor_optimizer.step();
        let critic_steps_before = self.critic_optimizer.step();
        for _ in 0..config.epochs {
            let mut order: Vec<usize> = (0..samples.len()).collect();
            self.rng.shuffle(&mut order);
            for batch in order.chunks(config.minibatch_size) {
                // Parameters stay unchanged throughout this minibatch.
                self.actor
                    .validate()
                    .map_err(|e| format!("invalid policy: {e}"))?;
                let mut sum = vec![0.0_f64; self.actor.parameters.len()];
                for &i in batch {
                    let s = &samples[i];
                    let (loss, gradient) = ppo_loss_and_gradient(
                        &self.actor,
                        &s.inputs,
                        &s.mask,
                        s.action,
                        s.old_log_probability,
                        s.advantage,
                        config.clip,
                        config.entropy_coefficient,
                    )?;
                    report.actor_loss = loss;
                    accumulate(&mut sum, &gradient, batch.len());
                }
                let gradient: Vec<f32> = sum.iter().map(|v| *v as f32).collect();
                self.actor_optimizer.update(
                    &mut self.actor.parameters,
                    &gradient,
                    config.actor_learning_rate,
                    config.max_grad_norm,
                )?;
            }
            let mut order: Vec<usize> = (0..all.len()).collect();
            self.rng.shuffle(&mut order);
            for batch in order.chunks(config.minibatch_size) {
                self.critic
                    .validate()
                    .map_err(|e| format!("invalid policy: {e}"))?;
                let mut sum = vec![0.0_f64; self.critic.parameters.len()];
                for &i in batch {
                    let (loss, gradient) = value_loss_and_gradient(
                        &self.critic,
                        &all[i].inputs,
                        all[i].return_target,
                    )?;
                    report.critic_loss = loss;
                    accumulate(&mut sum, &gradient, batch.len());
                }
                let gradient: Vec<f32> = sum.iter().map(|v| *v as f32).collect();
                self.critic_optimizer.update(
                    &mut self.critic.parameters,
                    &gradient,
                    config.critic_learning_rate,
                    config.max_grad_norm,
                )?;
            }
        }
        self.actor.validate().map_err(|e| format!("actor: {e}"))?;
        self.critic.validate().map_err(|e| format!("critic: {e}"))?;
        report.actor_optimizer_steps = self.actor_optimizer.step() - actor_steps_before;
        report.critic_optimizer_steps = self.critic_optimizer.step() - critic_steps_before;
        report.actor_changed = self.actor.parameters != actor_before;
        if !samples.is_empty() {
            let mut kl = 0.0;
            for s in &samples {
                let log_probability = crate::gradient::action_log_probability(
                    &self.actor,
                    &s.inputs,
                    &s.mask,
                    s.action,
                )?;
                kl += f64::from(s.old_log_probability) - log_probability;
            }
            report.approx_kl = kl / samples.len() as f64;
        }
        self.budget.completed += episodes.len() as u64;
        self.updates = self
            .updates
            .checked_add(1)
            .ok_or("opening update index exhausted")?;
        Ok(report)
    }

    /// Validates one sampled episode against schema, model and the current
    /// actor; returns its finite reward.
    fn validate_episode(&self, episode: &OpeningEpisode) -> Result<f64, String> {
        let id = episode.episode_id.as_str();
        check_id("episode_id", id)?;
        check_id("pair_key", &episode.pair_key)?;
        let fail = |what: &str| Err(format!("episode {id}: {what}"));
        if episode.feature_schema != FEATURE_SCHEMA
            || !episode.action_names.iter().eq(ACTION_NAMES.iter())
        {
            return fail("feature/action schema mismatch");
        }
        if episode.reward_contract != self.config.reward_contract {
            return fail("reward contract mismatch");
        }
        if episode.actor_update_index != self.updates {
            return fail("episode was produced by a different actor version (off-policy)");
        }
        if episode.rejected_orders > 0 || episode.unresolved_jobs > 0 {
            return fail("rejected orders or unresolved jobs; episode is an error");
        }
        let reward = match episode.reward {
            Some(r) if r.is_finite() => r,
            Some(_) => return fail("reward is non-finite"),
            None => return fail("reward is missing"),
        };
        check_horizon(episode.horizon_ticks, episode.decision_interval_ticks)
            .map_err(|e| format!("episode {id}: {e}"))?;
        if episode.steps.is_empty() || episode.steps.len() > self.config.max_steps_per_episode {
            return fail("step count is zero or above max_steps_per_episode");
        }
        let mut previous: Option<u64> = None;
        for step in &episode.steps {
            if step.side != episode.side {
                return fail("step side differs from episode side");
            }
            if step.tick >= episode.horizon_ticks
                || step.tick % episode.decision_interval_ticks != 0
                || previous.is_some_and(|p| step.tick <= p)
            {
                return fail("step tick is out of range, off-interval or not increasing");
            }
            previous = Some(step.tick);
            if step.inputs.len() != self.actor.input_names.len()
                || step.inputs.iter().any(|x| !x.is_finite() || x.abs() > 1.)
            {
                return fail("step inputs have the wrong size or a non-finite value");
            }
            if !step.mask[0] {
                return fail("defer must always be legal");
            }
            if step.action >= ACTION_COUNT || !step.mask[step.action] {
                return fail("step action is out of range or masked");
            }
            if !step.log_probability.is_finite() || step.log_probability > 1.0e-6 {
                return fail("step log probability is non-finite or positive");
            }
            if step.behavior == DecisionBehavior::Sampled {
                let recomputed = crate::gradient::action_log_probability(
                    &self.actor,
                    &step.inputs,
                    &step.mask,
                    step.action,
                )
                .map_err(|e| format!("episode {id}: {e}"))?;
                if !recomputed.is_finite()
                    || (recomputed - f64::from(step.log_probability)).abs()
                        > f64::from(self.config.log_prob_tolerance)
                {
                    return fail("stored log probability disagrees with the current actor");
                }
            }
        }
        Ok(reward)
    }
}

fn validate_reference(
    episode: &OpeningEpisode,
    reference: &PairedReference,
    config: &OpeningPpoConfig,
) -> Result<f64, String> {
    let id = episode.episode_id.as_str();
    if reference.pair_key != episode.pair_key
        || reference.side != episode.side
        || reference.horizon_ticks != episode.horizon_ticks
        || reference.decision_interval_ticks != episode.decision_interval_ticks
    {
        return Err(format!("episode {id}: reference pair/side/tick mismatch"));
    }
    if reference.reward_contract != config.reward_contract {
        return Err(format!("episode {id}: reference reward contract mismatch"));
    }
    if reference.rejected_orders > 0 || reference.unresolved_jobs > 0 {
        return Err(format!("episode {id}: reference is rejected or unresolved"));
    }
    match reference.reward {
        Some(r) if r.is_finite() => Ok(r),
        _ => Err(format!(
            "episode {id}: reference reward missing or non-finite"
        )),
    }
}

fn check_horizon(horizon: u64, interval: u64) -> Result<(), String> {
    if horizon == 0 || interval == 0 || interval > horizon {
        return Err("horizon and decision interval must be positive".into());
    }
    Ok(())
}

fn check_id(what: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > MAX_ID_BYTES || value.contains('#') {
        return Err(format!("{what} is empty, too long or contains '#'"));
    }
    Ok(())
}

fn accumulate(sum: &mut [f64], gradient: &[f32], batch: usize) {
    for (total, g) in sum.iter_mut().zip(gradient) {
        *total += f64::from(*g) / batch as f64;
    }
}
