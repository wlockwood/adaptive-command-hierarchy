//! Isolated Operations PPO learning kernel and fast tabletop simulator
//! (`ach-operations-ppo-v1`).
//!
//! Trains the five-action Operations selector (`ach-operations-policy-v1`:
//! defer, defend_urgent, defend_secondary, raid_primary, recon) independently
//! of MiniBAR using GAE + masked PPO over multi-step tabletop theater scenarios.
use crate::gradient::{
    Adam, GradientAccumulator, action_log_probability, ppo_accumulate_gradient_trusted_weighted,
    value_accumulate_gradient_trusted_weighted,
};
use crate::opening_ppo::EpisodeBudget;
use ach_core::capability_supply::Capability;
use ach_core::operations_policy::{
    ACTION_COUNT, ACTION_DEFEND_SECONDARY, ACTION_DEFEND_URGENT, ACTION_DEFER, ACTION_NAMES,
    ACTION_RAID_PRIMARY, ACTION_RECON, FEATURE_COUNT, OPERATIONS_POLICY_SCHEMA,
    OperationsPolicyContext, OperationsRng, decide_operations_action, new_critic, resolve_slots,
    validate_model,
};
use ach_core::operations_ranking::{
    ObjectiveCandidate, ObjectiveId, ObjectiveKind, RankingConfig,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_core::policy::DensePolicy;
use ach_core::{Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const OPERATIONS_PPO_SCHEMA: &str = "ach-operations-ppo-v1";
pub const FEATURE_SCHEMA: &str = OPERATIONS_POLICY_SCHEMA;
const CRITIC_OUTPUT: &str = "value";
const MAX_EPISODES_PER_UPDATE: usize = 256;
const MAX_STEPS_PER_EPISODE: usize = 128;
const MAX_ID_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsPpoConfig {
    pub schema: String,
    pub reward_contract: String,
    pub advantage_clip: f32,
    pub clip: f32,
    pub entropy_coefficient: f32,
    pub actor_learning_rate: f32,
    pub critic_learning_rate: f32,
    pub max_grad_norm: f32,
    pub epochs: usize,
    pub minibatch_size: usize,
    pub log_prob_tolerance: f32,
    pub gamma: f64,
    pub gae_lambda: f64,
    pub normalize_advantages: bool,
    pub max_episodes_per_update: usize,
    pub max_steps_per_episode: usize,
}

impl OperationsPpoConfig {
    pub fn new(reward_contract: &str) -> Self {
        Self {
            schema: OPERATIONS_PPO_SCHEMA.into(),
            reward_contract: reward_contract.into(),
            advantage_clip: 5.0,
            clip: 0.2,
            entropy_coefficient: 0.02,
            actor_learning_rate: 0.005,
            critic_learning_rate: 0.005,
            max_grad_norm: 1.0,
            epochs: 4,
            minibatch_size: 32,
            log_prob_tolerance: 1.0e-4,
            gamma: 0.99,
            gae_lambda: 0.95,
            normalize_advantages: true,
            max_episodes_per_update: 64,
            max_steps_per_episode: 64,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let in_range = |v: f32, lo: f32, hi: f32| v.is_finite() && v > lo && v <= hi;
        if self.schema != OPERATIONS_PPO_SCHEMA {
            return Err("operations PPO config schema mismatch".into());
        }
        check_id("reward_contract", &self.reward_contract)?;
        if !(in_range(self.advantage_clip, 0.0, 100.0)
            && in_range(self.clip, 0.0, 0.5)
            && self.entropy_coefficient.is_finite()
            && (0.0..=0.1).contains(&self.entropy_coefficient)
            && in_range(self.actor_learning_rate, 0.0, 0.1)
            && in_range(self.critic_learning_rate, 0.0, 0.1)
            && in_range(self.max_grad_norm, 0.0, 100.0)
            && in_range(self.log_prob_tolerance, 0.0, 0.01)
            && self.gamma.is_finite()
            && (0.0..=1.0).contains(&self.gamma)
            && self.gae_lambda.is_finite()
            && (0.0..=1.0).contains(&self.gae_lambda)
            && (1..=16).contains(&self.epochs)
            && (1..=4096).contains(&self.minibatch_size)
            && (1..=MAX_EPISODES_PER_UPDATE).contains(&self.max_episodes_per_update)
            && (1..=MAX_STEPS_PER_EPISODE).contains(&self.max_steps_per_episode))
        {
            return Err("operations PPO hyperparameter outside declared bound".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsStep {
    pub tick: u64,
    pub inputs: Vec<f32>,
    pub mask: [bool; ACTION_COUNT],
    pub action: usize,
    pub log_probability: f32,
    pub behavior: PolicyBehavior,
    pub step_reward: f64,
    /// Windowed tabletop credit requires a choice that can change execution.
    /// Older episodes use the original mask-based eligibility rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_credit: Option<bool>,
}

impl OperationsStep {
    pub fn legal_count(&self) -> usize {
        self.mask.iter().filter(|m| **m).count()
    }

    pub fn is_forced(&self) -> bool {
        self.legal_count() <= 1
    }

    pub fn actor_eligible(&self) -> bool {
        self.behavior == PolicyBehavior::Sampled
            && !self.is_forced()
            && self.actor_credit != Some(false)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsEpisode {
    pub episode_id: String,
    pub scenario_id: String,
    pub horizon_ticks: u64,
    pub decision_interval_ticks: u64,
    pub actor_update_index: u64,
    pub feature_schema: String,
    pub action_names: Vec<String>,
    pub reward_contract: String,
    pub total_reward: Option<f64>,
    pub steps: Vec<OperationsStep>,
}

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsPpoState {
    schema: String,
    config: OperationsPpoConfig,
    actor: DensePolicy,
    critic: DensePolicy,
    actor_optimizer: Adam,
    critic_optimizer: Adam,
    budget: EpisodeBudget,
    rng: ShuffleRng,
    updates: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OperationsUpdateReport {
    pub update_index: u64,
    pub episodes: usize,
    pub steps: usize,
    pub forced_steps: usize,
    pub non_sampled_steps: usize,
    pub actor_samples: usize,
    pub actor_samples_by_action: [usize; ACTION_COUNT],
    pub mean_episode_reward: f64,
    pub clipped_advantages: usize,
    pub mean_advantage: f64,
    pub actor_optimizer_steps: u64,
    pub critic_optimizer_steps: u64,
    pub actor_loss: f64,
    pub critic_loss: f64,
    pub actor_changed: bool,
    pub approx_kl: f64,
}

struct Sample {
    inputs: Vec<f32>,
    mask: [bool; ACTION_COUNT],
    action: usize,
    old_log_probability: f32,
    advantage: f32,
    return_target: f32,
    actor_eligible: bool,
}

impl OperationsPpoState {
    pub fn new(
        config: OperationsPpoConfig,
        actor: DensePolicy,
        critic: DensePolicy,
        max_episodes: u64,
        shuffle_seed: u64,
    ) -> Result<Self, String> {
        let state = Self {
            schema: OPERATIONS_PPO_SCHEMA.into(),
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

    pub fn new_from_actor(
        config: OperationsPpoConfig,
        actor: DensePolicy,
        max_episodes: u64,
        shuffle_seed: u64,
    ) -> Result<Self, String> {
        validate_model(&actor).map_err(|e| format!("operations actor contract: {e}"))?;
        let critic = new_critic(actor.hidden, shuffle_seed)
            .map_err(|e| format!("critic init: {e}"))?;
        Self::new(config, actor, critic, max_episodes, shuffle_seed)
    }

    pub fn actor(&self) -> &DensePolicy {
        &self.actor
    }

    pub fn critic(&self) -> &DensePolicy {
        &self.critic
    }

    pub fn config(&self) -> &OperationsPpoConfig {
        &self.config
    }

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
        if self.schema != OPERATIONS_PPO_SCHEMA {
            return Err("operations PPO checkpoint schema mismatch".into());
        }
        self.config.validate()?;
        self.budget.validate_summary()?;
        validate_model(&self.actor).map_err(|e| format!("operations actor contract: {e}"))?;
        self.critic.validate().map_err(|e| format!("critic: {e}"))?;
        if self.critic.feature_schema != self.actor.feature_schema
            || self.critic.input_names != self.actor.input_names
            || self.critic.action_names != [CRITIC_OUTPUT]
        {
            return Err("critic must share actor inputs and have one `value` output".into());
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
                                n.is_finite() && (*field != "second_moment" || n >= 0.0)
                            })
                        })
                })
            });
            if !ok {
                return Err(format!("{what} optimizer state does not match its model"));
            }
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

    /// One atomic PPO update using GAE over recorded episodes.
    pub fn update(
        &mut self,
        episodes: &[OperationsEpisode],
    ) -> Result<OperationsUpdateReport, String> {
        let mut next = self.clone();
        let report = next.apply(episodes)?;
        *self = next;
        Ok(report)
    }

    fn apply(&mut self, episodes: &[OperationsEpisode]) -> Result<OperationsUpdateReport, String> {
        let config = self.config.clone();
        if episodes.is_empty() || episodes.len() > config.max_episodes_per_update {
            return Err("episode batch is empty or larger than max_episodes_per_update".into());
        }
        if episodes.len() as u64 > self.budget.outstanding() {
            return Err("batch exceeds outstanding reserved episode budget".into());
        }

        let mut ids = BTreeSet::new();
        let mut all_samples: Vec<Sample> = Vec::new();
        let mut raw_advantages: Vec<f64> = Vec::new();
        let mut report = OperationsUpdateReport {
            update_index: self.updates,
            episodes: episodes.len(),
            ..OperationsUpdateReport::default()
        };
        let mut episode_reward_sum = 0.0;

        for episode in episodes {
            if !ids.insert(episode.episode_id.as_str()) {
                return Err(format!("duplicate episode id {}", episode.episode_id));
            }
            let total_reward = self.validate_episode(episode)?;
            episode_reward_sum += total_reward;

            let n = episode.steps.len();
            let mut values = Vec::with_capacity(n);
            for step in &episode.steps {
                let v = f64::from(
                    self.critic
                        .logits(&step.inputs)
                        .map_err(|e| format!("critic forward: {e}"))?[0],
                );
                if !v.is_finite() {
                    return Err("critic value estimate is non-finite".into());
                }
                values.push(v);
            }

            let mut advantages = vec![0.0_f64; n];
            let mut returns = vec![0.0_f64; n];
            let mut gae = 0.0_f64;
            for t in (0..n).rev() {
                let next_v = if t + 1 < n { values[t + 1] } else { 0.0 };
                let delta = episode.steps[t].step_reward + config.gamma * next_v - values[t];
                gae = delta + config.gamma * config.gae_lambda * gae;
                advantages[t] = gae;
                returns[t] = gae + values[t];
                if !advantages[t].is_finite() || !returns[t].is_finite() {
                    return Err("non-finite GAE advantage or return".into());
                }
            }

            for (t, step) in episode.steps.iter().enumerate() {
                report.steps += 1;
                report.forced_steps += usize::from(step.is_forced());
                report.non_sampled_steps +=
                    usize::from(step.behavior != PolicyBehavior::Sampled);
                let eligible = step.actor_eligible();
                if eligible {
                    report.actor_samples += 1;
                    report.actor_samples_by_action[step.action] += 1;
                    raw_advantages.push(advantages[t]);
                }
                all_samples.push(Sample {
                    inputs: step.inputs.clone(),
                    mask: step.mask,
                    action: step.action,
                    old_log_probability: step.log_probability,
                    advantage: advantages[t] as f32,
                    return_target: returns[t] as f32,
                    actor_eligible: eligible,
                });
            }
        }
        report.mean_episode_reward = episode_reward_sum / episodes.len() as f64;

        // Standardize actor advantages across the batch if enabled.
        let mut adv_mean = 0.0_f64;
        let mut adv_std = 1.0_f64;
        if config.normalize_advantages && raw_advantages.len() >= 2 {
            adv_mean = raw_advantages.iter().sum::<f64>() / raw_advantages.len() as f64;
            let var = raw_advantages
                .iter()
                .map(|a| {
                    let d = *a - adv_mean;
                    d * d
                })
                .sum::<f64>()
                / raw_advantages.len() as f64;
            adv_std = var.sqrt().max(1.0e-6);
        }

        let bound = f64::from(config.advantage_clip);
        let mut actor_indices = Vec::new();
        let mut adv_sum = 0.0_f64;
        for (idx, s) in all_samples.iter_mut().enumerate() {
            if s.actor_eligible {
                let raw = if config.normalize_advantages && raw_advantages.len() >= 2 {
                    (f64::from(s.advantage) - adv_mean) / adv_std
                } else {
                    f64::from(s.advantage)
                };
                if raw.abs() > bound {
                    report.clipped_advantages += 1;
                }
                s.advantage = raw.clamp(-bound, bound) as f32;
                adv_sum += f64::from(s.advantage);
                actor_indices.push(idx);
            }
        }
        report.mean_advantage = if actor_indices.is_empty() {
            0.0
        } else {
            adv_sum / actor_indices.len() as f64
        };

        let actor_before = self.actor.parameters.clone();
        let actor_steps_before = self.actor_optimizer.step();
        let critic_steps_before = self.critic_optimizer.step();
        let mut actor_acc = GradientAccumulator::new(self.actor.parameters.len());
        let mut critic_acc = GradientAccumulator::new(self.critic.parameters.len());

        for _ in 0..config.epochs {
            let mut order = actor_indices.clone();
            self.rng.shuffle(&mut order);
            for batch in order.chunks(config.minibatch_size) {
                self.actor
                    .validate()
                    .map_err(|e| format!("invalid actor: {e}"))?;
                actor_acc.clear();
                let w = 1.0 / batch.len() as f64;
                for &idx in batch {
                    let s = &all_samples[idx];
                    let loss = ppo_accumulate_gradient_trusted_weighted(
                        &self.actor,
                        &s.inputs,
                        &s.mask,
                        s.action,
                        s.old_log_probability,
                        s.advantage,
                        config.clip,
                        config.entropy_coefficient,
                        w,
                        &mut actor_acc,
                    )?;
                    report.actor_loss = loss;
                }
                let gradient: Vec<f32> = actor_acc.sum().iter().map(|v| *v as f32).collect();
                self.actor_optimizer.update(
                    &mut self.actor.parameters,
                    &gradient,
                    config.actor_learning_rate,
                    config.max_grad_norm,
                )?;
            }

            let mut all_order: Vec<usize> = (0..all_samples.len()).collect();
            self.rng.shuffle(&mut all_order);
            for batch in all_order.chunks(config.minibatch_size) {
                self.critic
                    .validate()
                    .map_err(|e| format!("invalid critic: {e}"))?;
                critic_acc.clear();
                let w = 1.0 / batch.len() as f64;
                for &idx in batch {
                    let s = &all_samples[idx];
                    let loss = value_accumulate_gradient_trusted_weighted(
                        &self.critic,
                        &s.inputs,
                        s.return_target,
                        w,
                        &mut critic_acc,
                    )?;
                    report.critic_loss = loss;
                }
                let gradient: Vec<f32> = critic_acc.sum().iter().map(|v| *v as f32).collect();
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
        if !actor_indices.is_empty() {
            let mut kl = 0.0;
            for &idx in &actor_indices {
                let s = &all_samples[idx];
                let lp = action_log_probability(&self.actor, &s.inputs, &s.mask, s.action)?;
                kl += f64::from(s.old_log_probability) - lp;
            }
            report.approx_kl = kl / actor_indices.len() as f64;
        }
        self.budget.reserve_consume_completed(episodes.len() as u64)?;
        self.updates = self
            .updates
            .checked_add(1)
            .ok_or("operations update index exhausted")?;
        Ok(report)
    }

    fn validate_episode(&self, episode: &OperationsEpisode) -> Result<f64, String> {
        let id = episode.episode_id.as_str();
        check_id("episode_id", id)?;
        check_id("scenario_id", &episode.scenario_id)?;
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
            return fail("episode was produced by a different actor version");
        }
        let reward = match episode.total_reward {
            Some(r) if r.is_finite() => r,
            Some(_) => return fail("total reward is non-finite"),
            None => return fail("total reward is missing"),
        };
        if episode.horizon_ticks == 0
            || episode.decision_interval_ticks == 0
            || episode.decision_interval_ticks > episode.horizon_ticks
        {
            return fail("invalid horizon or decision interval");
        }
        if episode.steps.is_empty() || episode.steps.len() > self.config.max_steps_per_episode {
            return fail("step count is zero or exceeds max_steps_per_episode");
        }
        let mut previous = None;
        for step in &episode.steps {
            if step.tick >= episode.horizon_ticks
                || step.tick % episode.decision_interval_ticks != 0
                || previous.is_some_and(|p| step.tick <= p)
            {
                return fail("step tick is out of range, off-interval, or non-increasing");
            }
            previous = Some(step.tick);
            if !step.step_reward.is_finite() {
                return fail("step reward is non-finite");
            }
            if step.inputs.len() != FEATURE_COUNT
                || step.inputs.iter().any(|x| !x.is_finite() || x.abs() > 1.0)
            {
                return fail("step inputs have wrong size or invalid values");
            }
            if !step.mask[ACTION_DEFER] || step.action >= ACTION_COUNT || !step.mask[step.action] {
                return fail("step action is masked or out of bounds");
            }
            if !step.log_probability.is_finite() || step.log_probability > 1.0e-6 {
                return fail("step log probability is invalid");
            }
            if step.behavior == PolicyBehavior::Sampled {
                let recomputed =
                    action_log_probability(&self.actor, &step.inputs, &step.mask, step.action)
                        .map_err(|e| format!("episode {id}: {e}"))?;
                if !recomputed.is_finite()
                    || (recomputed - f64::from(step.log_probability)).abs()
                        > f64::from(self.config.log_prob_tolerance)
                {
                    return fail("stored log probability disagrees with current actor");
                }
            }
        }
        Ok(reward)
    }
}

trait BudgetExt {
    fn validate_summary(&self) -> Result<(), String>;
    fn reserve_consume_completed(&mut self, count: u64) -> Result<(), String>;
}

impl BudgetExt for EpisodeBudget {
    fn validate_summary(&self) -> Result<(), String> {
        let spent = self.completed().checked_add(self.failed());
        if self.reserved() > self.max_episodes() || spent.is_none_or(|s| s > self.reserved()) {
            return Err("episode budget ledger is inconsistent".into());
        }
        Ok(())
    }

    fn reserve_consume_completed(&mut self, count: u64) -> Result<(), String> {
        if count > self.outstanding() {
            return Err("batch exceeds outstanding reserved budget".into());
        }
        // Reconstruct updated completed via serde since fields are private in opening_ppo.
        let mut value = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let completed = value["completed"]
            .as_u64()
            .ok_or("invalid budget serialization")?;
        value["completed"] = serde_json::Value::from(completed + count);
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn check_id(what: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > MAX_ID_BYTES || value.contains('#') {
        return Err(format!("{what} is empty, too long or contains '#'"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Fast, simulator-free tabletop theater environment
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabletopArch {
    TwoFrontArbitration,
    RadarDiscoveryThenRaid,
    ProducibleSupplyDelivery,
    UnaffordableOrLateDefer,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabletopAssetSpec {
    pub id: u64,
    pub strategic_value: f64,
    pub threat_urgency: u8,
    pub threat_value: f64,
    pub required_force: f64,
    pub deadline_step: usize,
    pub attack_arrives_step: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TabletopRaidSpec {
    pub id: u64,
    pub strategic_value: f64,
    pub required_force: f64,
    pub threat_value: f64,
    pub initially_radar_only: bool,
    pub deadline_step: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OperationsTabletopScenario {
    pub scenario_id: String,
    pub arch: TabletopArch,
    pub max_steps: usize,
    pub decision_interval_ticks: u64,
    pub initial_ready_force: f64,
    pub defense_priority: u8,
    pub raid_priority: u8,
    pub producible_ground_combat: bool,
    pub supply_affordable: bool,
    pub supply_delivery_steps: usize,
    /// Latent outcome of a hypothetical request. With no calibration, use the
    /// same deterministic delay for the forecast and the simulation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realized_delivery: Option<TabletopDeliveryOutcome>,
    /// Route paid supply to the authorized objective. An override scopes new
    /// admissions, while agreement leaves the ordinary requests eligible.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub route_supply_by_objective: bool,
    /// A finite schedule of funded, executable quotes. An omitted schedule
    /// retains legacy behavior. An empty schedule means no quote was available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admission_schedule: Option<Vec<TabletopAdmissionWindow>>,
    pub supply_force_gain: f64,
    pub assets: Vec<TabletopAssetSpec>,
    pub raid: Option<TabletopRaidSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabletopDeliveryOutcome {
    ReadyAfter(usize),
    /// Both delays are relative to the funded admission. `None` records an
    /// on-time assembly that produced no observed scoped effect.
    ReadyThenEffect {
        ready_after: usize,
        effect_after: Option<usize>,
    },
    NoReadyAssembly,
}

impl TabletopDeliveryOutcome {
    fn valid_for_admission(self) -> bool {
        let bounds = 1..=MAX_STEPS_PER_EPISODE;
        match self {
            Self::ReadyAfter(delay) => bounds.contains(&delay),
            Self::ReadyThenEffect {
                ready_after,
                effect_after,
            } => {
                bounds.contains(&ready_after)
                    && effect_after
                        .is_none_or(|effect| (ready_after..=MAX_STEPS_PER_EPISODE).contains(&effect))
            }
            Self::NoReadyAssembly => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabletopSupplyObjective {
    DefendPrimary,
    DefendSecondary,
    Raid,
}

impl TabletopSupplyObjective {
    fn objective(self, scenario: &OperationsTabletopScenario) -> Option<ObjectiveId> {
        let id = match self {
            Self::DefendPrimary => scenario.assets.first()?.id,
            Self::DefendSecondary => scenario.assets.get(1)?.id,
            Self::Raid => scenario.raid.as_ref()?.id,
        };
        Some(ObjectiveId(id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabletopAdmissionOffer {
    pub objective: TabletopSupplyObjective,
    pub forecast_steps: usize,
    pub outcome: TabletopDeliveryOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TabletopAdmissionWindow {
    pub step: usize,
    pub offers: Vec<TabletopAdmissionOffer>,
}

pub fn validate_admission_schedule(
    windows: &[TabletopAdmissionWindow],
    horizon: usize,
) -> Result<(), &'static str> {
    if windows.windows(2).any(|pair| pair[0].step >= pair[1].step) {
        return Err("Operations admission windows must be ordered and unique");
    }
    for window in windows {
        let mut objectives = BTreeSet::new();
        if window.step >= horizon
            || window.offers.is_empty()
            || window.offers.iter().any(|offer| {
                !objectives.insert(offer.objective)
                    || offer.forecast_steps == 0
                    || window.step.saturating_add(offer.forecast_steps) >= horizon
                    || !offer.outcome.valid_for_admission()
            })
        {
            return Err("invalid Operations admission window or quote");
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct PendingTabletopDelivery {
    resolves_at: usize,
    arrived: bool,
    contributes_at: Option<usize>,
    destination: Option<ObjectiveId>,
}

/// Deterministic suite covering all 4 Operations decision regimes.
pub fn standard_tabletop_suite() -> Vec<OperationsTabletopScenario> {
    vec![
        // 1. Two-front arbitration: urgent threatened factory must be defended first,
        // leaving force to survive before committing to secondary objectives.
        OperationsTabletopScenario {
            scenario_id: "two-front-urgent-defend".into(),
            arch: TabletopArch::TwoFrontArbitration,
            max_steps: 4,
            decision_interval_ticks: 150,
            initial_ready_force: 320.0,
            defense_priority: 180,
            raid_priority: 140,
            producible_ground_combat: false,
            supply_affordable: false,
            supply_delivery_steps: 2,
            realized_delivery: None,
            route_supply_by_objective: false,
            admission_schedule: None,
            supply_force_gain: 0.0,
            assets: vec![
                TabletopAssetSpec {
                    id: 101,
                    strategic_value: 1000.0,
                    threat_urgency: 2,
                    threat_value: 200.0,
                    required_force: 280.0,
                    deadline_step: 3,
                    attack_arrives_step: 1,
                },
                TabletopAssetSpec {
                    id: 102,
                    strategic_value: 450.0,
                    threat_urgency: 0,
                    threat_value: 40.0,
                    required_force: 200.0,
                    deadline_step: 4,
                    attack_arrives_step: 3,
                },
            ],
            raid: Some(TabletopRaidSpec {
                id: 201,
                strategic_value: 800.0,
                required_force: 260.0,
                threat_value: 120.0,
                initially_radar_only: false,
                deadline_step: 4,
            }),
        },
        // 2. Radar discovery then Raid: anonymous contact must be reconned before raid unlocks.
        OperationsTabletopScenario {
            scenario_id: "radar-then-raid".into(),
            arch: TabletopArch::RadarDiscoveryThenRaid,
            max_steps: 4,
            decision_interval_ticks: 150,
            initial_ready_force: 360.0,
            defense_priority: 90,
            raid_priority: 200,
            producible_ground_combat: false,
            supply_affordable: false,
            supply_delivery_steps: 2,
            realized_delivery: None,
            route_supply_by_objective: false,
            admission_schedule: None,
            supply_force_gain: 0.0,
            assets: vec![TabletopAssetSpec {
                id: 111,
                strategic_value: 300.0,
                threat_urgency: 0,
                threat_value: 20.0,
                required_force: 200.0,
                deadline_step: 4,
                attack_arrives_step: 4,
            }],
            raid: Some(TabletopRaidSpec {
                id: 211,
                strategic_value: 1200.0,
                required_force: 300.0,
                threat_value: 80.0,
                initially_radar_only: true,
                deadline_step: 4,
            }),
        },
        // 3. Producible capability shortfall: force starts short (120 < 300),
        // QM delivery arrives after 1 step and enables raid/defense.
        OperationsTabletopScenario {
            scenario_id: "producible-supply-delivery".into(),
            arch: TabletopArch::ProducibleSupplyDelivery,
            max_steps: 4,
            decision_interval_ticks: 150,
            initial_ready_force: 120.0,
            defense_priority: 120,
            raid_priority: 190,
            producible_ground_combat: true,
            supply_affordable: true,
            supply_delivery_steps: 1,
            realized_delivery: None,
            route_supply_by_objective: false,
            admission_schedule: None,
            supply_force_gain: 340.0,
            assets: vec![TabletopAssetSpec {
                id: 121,
                strategic_value: 600.0,
                threat_urgency: 0,
                threat_value: 50.0,
                required_force: 300.0,
                deadline_step: 4,
                attack_arrives_step: 3,
            }],
            raid: Some(TabletopRaidSpec {
                id: 221,
                strategic_value: 1100.0,
                required_force: 300.0,
                threat_value: 90.0,
                initially_radar_only: false,
                deadline_step: 4,
            }),
        },
        // 4. Unaffordable / overmatched trap: supply request fails (unaffordable) and
        // raid threat is overwhelming; defer preserves resources cleanly.
        OperationsTabletopScenario {
            scenario_id: "unaffordable-defer-trap".into(),
            arch: TabletopArch::UnaffordableOrLateDefer,
            max_steps: 3,
            decision_interval_ticks: 150,
            initial_ready_force: 120.0,
            defense_priority: 100,
            raid_priority: 180,
            producible_ground_combat: true,
            supply_affordable: false,
            supply_delivery_steps: 1,
            realized_delivery: None,
            route_supply_by_objective: false,
            admission_schedule: None,
            supply_force_gain: 0.0,
            assets: vec![TabletopAssetSpec {
                id: 131,
                strategic_value: 500.0,
                threat_urgency: 0,
                threat_value: 650.0,
                required_force: 350.0,
                deadline_step: 3,
                attack_arrives_step: 3,
            }],
            raid: Some(TabletopRaidSpec {
                id: 231,
                strategic_value: 700.0,
                required_force: 350.0,
                threat_value: 700.0,
                initially_radar_only: false,
                deadline_step: 3,
            }),
        },
    ]
}

/// Simulate one full multi-step Operations episode in the tabletop sandbox.
pub fn simulate_tabletop_episode(
    scenario: &OperationsTabletopScenario,
    model: &DensePolicy,
    behavior: PolicyBehavior,
    rng: &mut OperationsRng,
    episode_id: &str,
    reward_contract: &str,
    actor_update_index: u64,
) -> Result<OperationsEpisode, String> {
    validate_model(model).map_err(|e| format!("invalid operations policy: {e}"))?;
    let horizon_ticks = (scenario.max_steps as u64)
        .checked_mul(scenario.decision_interval_ticks)
        .filter(|&ticks| ticks > 0 && scenario.max_steps <= MAX_STEPS_PER_EPISODE)
        .ok_or("invalid tabletop horizon")?;
    if scenario.supply_delivery_steps == 0
        || matches!(
            scenario.realized_delivery,
            Some(
                TabletopDeliveryOutcome::ReadyAfter(0)
                    | TabletopDeliveryOutcome::ReadyThenEffect { .. }
            )
        )
    {
        return Err(
            "tabletop delivery delays must be positive and scoped effects require a funded offer"
                .into(),
        );
    }
    if let Some(schedule) = &scenario.admission_schedule {
        if !scenario.route_supply_by_objective || !scenario.producible_ground_combat {
            return Err("Operations admission windows require scoped, producible supply".into());
        }
        validate_admission_schedule(schedule, scenario.max_steps)?;
        if schedule
            .iter()
            .flat_map(|window| &window.offers)
            .any(|offer| offer.objective.objective(scenario).is_none())
        {
            return Err("Operations admission quote has no matching objective".into());
        }
    }
    let windowed = scenario.admission_schedule.is_some();
    let calibrated = scenario.realized_delivery.is_some() || windowed;
    let scoped = scenario.route_supply_by_objective;
    let delivery = |step: usize, deadline, destination, forecast_steps, outcome| {
        let forecast = step.saturating_add(forecast_steps);
        if forecast >= deadline {
            return None;
        }
        let ready_at = match outcome {
            Some(
                TabletopDeliveryOutcome::ReadyAfter(delay)
                | TabletopDeliveryOutcome::ReadyThenEffect { ready_after: delay, .. },
            ) => step.saturating_add(delay),
            Some(TabletopDeliveryOutcome::NoReadyAssembly) => deadline,
            None => forecast,
        };
        let contributes_at = match outcome {
            Some(TabletopDeliveryOutcome::ReadyThenEffect { effect_after, .. }) => {
                effect_after.map(|delay| step.saturating_add(delay))
            }
            _ => Some(ready_at),
        }
        .filter(|&at| at < deadline);
        Some(PendingTabletopDelivery {
            resolves_at: ready_at.min(deadline),
            arrived: ready_at < deadline,
            contributes_at,
            destination,
        })
    };
    let schedule_delivery = |step, deadline, destination| {
        if let Some(schedule) = &scenario.admission_schedule {
            let index = schedule
                .binary_search_by_key(&step, |window| window.step)
                .ok()?;
            let offer = schedule[index]
                .offers
                .iter()
                .find(|offer| offer.objective.objective(scenario) == destination)?;
            return delivery(
                step,
                deadline,
                destination,
                offer.forecast_steps,
                Some(offer.outcome),
            );
        }
        if !scenario.supply_affordable {
            return None;
        }
        delivery(
            step,
            deadline,
            destination,
            scenario.supply_delivery_steps,
            scenario.realized_delivery,
        )
    };

    let mut available_force = scenario.initial_ready_force;
    let mut asset_defended = vec![false; scenario.assets.len()];
    let mut asset_destroyed = vec![false; scenario.assets.len()];
    let mut raid_discovered = scenario
        .raid
        .as_ref()
        .is_some_and(|r| !r.initially_radar_only);
    let mut raid_destroyed = false;
    let mut raid_active = false;
    let mut recon_arrives_step: Option<usize> = None;
    let mut pending_deliveries: Vec<PendingTabletopDelivery> = Vec::new();
    let mut assigned_force = BTreeMap::<ObjectiveId, f64>::new();
    let mut recent_delivery_arrived = false;
    let mut recent_report_at_risk = false;

    let mut steps = Vec::with_capacity(scenario.max_steps);
    let mut total_reward = 0.0_f64;

    for step_idx in 0..scenario.max_steps {
        let mut step_reward = 0.0_f64;

        // 1. Resolve incoming delivery or recon completion at start of step.
        pending_deliveries.retain(|delivery| {
            if step_idx < delivery.resolves_at {
                return true;
            }
            if !delivery.arrived {
                recent_report_at_risk = true;
                step_reward -= 0.7;
                return false;
            }
            if delivery.resolves_at == step_idx {
                recent_delivery_arrived = true;
            }
            let Some(contributes_at) = delivery.contributes_at else {
                return false;
            };
            if step_idx < contributes_at {
                return true;
            }
            if let Some(objective) = delivery.destination {
                *assigned_force.entry(objective).or_default() += scenario.supply_force_gain;
            } else {
                available_force += scenario.supply_force_gain;
            }
            step_reward += 0.2;
            false
        });
        if let Some(arrives) = recon_arrives_step
            && step_idx >= arrives
        {
            raid_discovered = true;
            recon_arrives_step = None;
            step_reward += 0.3;
        }

        // 2. Build actor-legal candidates from current knowledge.
        let mut candidates = Vec::new();
        for (i, asset) in scenario.assets.iter().enumerate() {
            if asset_destroyed[i] || asset_defended[i] || step_idx >= asset.deadline_step {
                continue;
            }
            let objective = ObjectiveId(asset.id);
            let required = (asset.required_force - assigned_force.get(&objective).copied().unwrap_or_default()).max(0.0);
            let eta = if available_force >= required {
                1.0
            } else {
                (scenario.supply_delivery_steps as f64)
                    * (scenario.decision_interval_ticks as f64 / 30.0)
            };
            candidates.push(ObjectiveCandidate {
                id: objective,
                kind: ObjectiveKind::DefendAsset,
                strategic_value: asset.strategic_value * f64::from(scenario.defense_priority) / 100.0,
                critical_defense_urgency: asset.threat_urgency,
                protected_asset: Some(UnitId(asset.id)),
                deadline: Tick((asset.deadline_step as u64) * scenario.decision_interval_ticks),
                required_force_value: required,
                required_capabilities: vec![Capability::GroundCombat],
                matched_capabilities: if available_force > 0.0 || assigned_force.contains_key(&objective) {
                    vec![Capability::GroundCombat]
                } else {
                    vec![]
                },
                travel_eta_seconds: Some(3.0),
                delivery_eta_seconds: Some(eta),
                route_known_feasible: Some(true),
                enemy_identity_known: true,
                known_threat_value: asset.threat_value,
                abandonment_cost: 0.0,
            });
        }
        let mut anon_count = 0_u32;
        if let Some(raid) = &scenario.raid
            && !raid_destroyed
            && step_idx < raid.deadline_step
        {
            if raid_discovered {
                let objective = ObjectiveId(raid.id);
                let required = (raid.required_force - assigned_force.get(&objective).copied().unwrap_or_default()).max(0.0);
                let eta = if available_force >= required {
                    1.0
                } else {
                    (scenario.supply_delivery_steps as f64)
                        * (scenario.decision_interval_ticks as f64 / 30.0)
                };
                candidates.push(ObjectiveCandidate {
                    id: objective,
                    kind: ObjectiveKind::Raid,
                    strategic_value: raid.strategic_value * f64::from(scenario.raid_priority) / 100.0,
                    critical_defense_urgency: 0,
                    protected_asset: None,
                    deadline: Tick((raid.deadline_step as u64) * scenario.decision_interval_ticks),
                    required_force_value: required,
                    required_capabilities: vec![Capability::GroundCombat],
                    matched_capabilities: if available_force > 0.0 || assigned_force.contains_key(&objective) {
                        vec![Capability::GroundCombat]
                    } else {
                        vec![]
                    },
                    travel_eta_seconds: Some(3.0),
                    delivery_eta_seconds: Some(eta),
                    route_known_feasible: Some(true),
                    enemy_identity_known: true,
                    known_threat_value: raid.threat_value,
                    abandonment_cost: 0.0,
                });
            } else {
                anon_count = 1;
                candidates.push(ObjectiveCandidate {
                    id: ObjectiveId(raid.id + 1000),
                    kind: ObjectiveKind::Recon,
                    strategic_value: 350.0,
                    critical_defense_urgency: 0,
                    protected_asset: None,
                    deadline: Tick((raid.deadline_step as u64) * scenario.decision_interval_ticks),
                    required_force_value: 0.0,
                    required_capabilities: vec![Capability::Recon],
                    matched_capabilities: vec![Capability::Recon],
                    travel_eta_seconds: Some(4.0),
                    delivery_eta_seconds: Some(1.0),
                    route_known_feasible: Some(true),
                    enemy_identity_known: false,
                    known_threat_value: 0.0,
                    abandonment_cost: 0.0,
                });
            }
        }

        let mut producible = BTreeSet::new();
        if scenario.producible_ground_combat {
            producible.insert(Capability::GroundCombat);
        }

        let tick = Tick((step_idx as u64) * scenario.decision_interval_ticks);
        let ctx = OperationsPolicyContext {
            tick,
            horizon_ticks,
            available_force_value: available_force,
            defense_priority: scenario.defense_priority,
            raid_priority: scenario.raid_priority,
            active_defend_missions: asset_defended.iter().filter(|d| **d).count() as u32,
            active_raid_present: raid_active,
            pending_supply_requests: pending_deliveries
                .iter()
                .filter(|delivery| delivery.resolves_at > step_idx)
                .count() as u32,
            recent_delivery_arrived,
            recent_report_at_risk,
            anonymous_or_stale_contacts: anon_count,
            producible_capabilities: producible,
            candidates,
            ranking_config: RankingConfig::default(),
        };

        let decision = decide_operations_action(model, &ctx, behavior, rng)
            .map_err(|e| format!("operations decision error: {e}"))?;
        recent_delivery_arrived = false;
        recent_report_at_risk = false;
        let free_needed = |objective: ObjectiveId, total: f64| {
            (total - assigned_force.get(&objective).copied().unwrap_or_default()).max(0.0)
        };
        let scoped_admissions =
            |force: f64,
             defended: &[bool],
             raid_finished: bool,
             pending: &[PendingTabletopDelivery]| {
                ctx.candidates
                    .iter()
                    .filter(|candidate| {
                        candidate.required_force_value > force
                            && !pending.iter().any(|paid| {
                                paid.resolves_at > step_idx && paid.destination == Some(candidate.id)
                            })
                            && match candidate.kind {
                                ObjectiveKind::DefendAsset => {
                                    scenario.assets.iter().enumerate().any(|(index, asset)| {
                                        asset.id == candidate.id.0 && !defended[index]
                                    })
                                }
                                ObjectiveKind::Raid => !raid_finished,
                                _ => false,
                            }
                    })
                    .filter_map(|candidate| {
                        let deadline =
                            (candidate.deadline.0 / scenario.decision_interval_ticks) as usize;
                        schedule_delivery(step_idx, deadline, Some(candidate.id)).map(|delivery| {
                            let priority = if candidate.kind == ObjectiveKind::DefendAsset {
                                scenario.defense_priority
                            } else {
                                scenario.raid_priority
                            };
                            (
                                std::cmp::Reverse(priority),
                                deadline,
                                candidate.id,
                                delivery,
                            )
                        })
                    })
                    .collect::<Vec<_>>()
            };
        let choose_admission = |admissions: &[(
            std::cmp::Reverse<u8>,
            usize,
            ObjectiveId,
            PendingTabletopDelivery,
        )],
                                action,
                                objective| {
            admissions
                .iter()
                .filter(|(_, _, id, _)| action == decision.teacher_action || Some(*id) == objective)
                .min_by_key(|(priority, deadline, id, _)| (*priority, *deadline, *id))
                .map(|(_, _, _, delivery)| *delivery)
        };
        let actor_credit = if windowed {
            let (_, slots, _) =
                resolve_slots(&ctx).map_err(|error| format!("Operations credit slots: {error}"))?;
            let admissions = scoped_admissions(
                available_force,
                &asset_defended,
                raid_destroyed,
                &pending_deliveries,
            );
            let baseline = choose_admission(&admissions, decision.teacher_action, None)
                .and_then(|delivery| delivery.destination);
            Some(decision.mask.iter().enumerate().any(|(action, &legal)| {
                if !legal {
                    return false;
                }
                let candidate = action.checked_sub(1).and_then(|slot| slots[slot].as_ref());
                let immediate = candidate.is_some_and(|candidate| match candidate.kind {
                    ObjectiveKind::DefendAsset | ObjectiveKind::Raid => {
                        candidate.required_force_value <= available_force
                    }
                    ObjectiveKind::Recon => !raid_discovered && recon_arrives_step.is_none(),
                    _ => false,
                });
                immediate
                    || choose_admission(
                        &admissions,
                        action,
                        candidate.map(|candidate| candidate.id),
                    )
                    .and_then(|delivery| delivery.destination)
                        != baseline
            }))
        } else {
            None
        };

        // 3. Apply chosen action.
        match decision.action {
            ACTION_DEFEND_URGENT | ACTION_DEFEND_SECONDARY => {
                if let Some(obj_id) = decision.selected_objective
                    && let Some((idx, asset)) = scenario
                        .assets
                        .iter()
                        .enumerate()
                        .find(|(_, a)| a.id == obj_id.0)
                {
                    let needed = free_needed(obj_id, asset.required_force);
                    if available_force >= needed {
                        available_force -= needed;
                        asset_defended[idx] = true;
                        step_reward += if asset.threat_urgency > 0 { 0.8 } else { 0.3 };
                    } else if !scoped && pending_deliveries.is_empty() && scenario.producible_ground_combat {
                        if let Some(delivery) = schedule_delivery(step_idx, asset.deadline_step, None) {
                            pending_deliveries.push(delivery);
                            if !calibrated {
                                step_reward += 0.15;
                            }
                        } else {
                            recent_report_at_risk = true;
                            step_reward -= 0.7;
                        }
                    } else if !scoped {
                        step_reward -= 0.25;
                    }
                } else {
                    step_reward -= 0.25;
                }
            }
            ACTION_RAID_PRIMARY => {
                if let Some(raid) = &scenario.raid
                    && !raid_destroyed
                    && raid_discovered
                {
                    let objective = ObjectiveId(raid.id);
                    if available_force >= free_needed(objective, raid.required_force) {
                        if !scenario.supply_affordable && raid.threat_value > available_force * 1.4 {
                            available_force = 0.0;
                            step_reward -= 0.9;
                        } else {
                            raid_destroyed = true;
                            raid_active = true;
                            available_force -= free_needed(objective, raid.required_force * 0.5);
                            step_reward += raid.strategic_value / 600.0;
                        }
                    } else if !scoped && pending_deliveries.is_empty() && scenario.producible_ground_combat {
                        if let Some(delivery) = schedule_delivery(step_idx, raid.deadline_step, None) {
                            pending_deliveries.push(delivery);
                            raid_active = true;
                            if !calibrated {
                                step_reward += 0.15;
                            }
                        } else {
                            recent_report_at_risk = true;
                            step_reward -= 0.7;
                        }
                    } else if !scoped {
                        step_reward -= 0.25;
                    }
                } else {
                    step_reward -= 0.25;
                }
            }
            ACTION_RECON => {
                if !raid_discovered && recon_arrives_step.is_none() {
                    recon_arrives_step = Some(step_idx + 1);
                    step_reward += 0.5;
                } else if !windowed {
                    step_reward -= 0.2;
                }
            }
            ACTION_DEFER if windowed => {}
            ACTION_DEFER => {
                if scenario.arch == TabletopArch::UnaffordableOrLateDefer {
                    step_reward += 0.35;
                } else if !pending_deliveries.is_empty()
                    || recon_arrives_step.is_some()
                    || decision.forced()
                {
                    if !calibrated {
                        step_reward += 0.05;
                    }
                } else {
                    step_reward -= 0.15;
                }
            }
            _ => unreachable!(),
        }

        if scoped && scenario.producible_ground_combat {
            let offers = scoped_admissions(
                available_force,
                &asset_defended,
                raid_destroyed,
                &pending_deliveries,
            );
            if let Some(delivery) =
                choose_admission(&offers, decision.action, decision.selected_objective)
            {
                pending_deliveries.push(delivery);
            }
        }

        // 4. Resolve enemy attacks scheduled for this step.
        for (i, asset) in scenario.assets.iter().enumerate() {
            if !asset_destroyed[i] && step_idx + 1 == asset.attack_arrives_step {
                if asset_defended[i] {
                    step_reward += asset.strategic_value / 600.0;
                } else {
                    asset_destroyed[i] = true;
                    recent_report_at_risk = true;
                    step_reward -= asset.strategic_value / 400.0;
                }
            }
        }

        // An unresolved request whose exclusive deadline equals the horizon
        // has no following observation. Price the expiry in terminal credit.
        if step_idx + 1 == scenario.max_steps {
            step_reward -= 0.7 * pending_deliveries.iter().filter(|delivery| {
                !delivery.arrived && delivery.resolves_at == scenario.max_steps
            }).count() as f64;
        }
        total_reward += step_reward;
        steps.push(OperationsStep {
            tick: tick.0,
            inputs: decision.inputs,
            mask: decision.mask,
            action: decision.action,
            log_probability: decision.log_probability,
            behavior,
            step_reward,
            actor_credit,
        });
    }

    Ok(OperationsEpisode {
        episode_id: episode_id.into(),
        scenario_id: scenario.scenario_id.clone(),
        horizon_ticks,
        decision_interval_ticks: scenario.decision_interval_ticks,
        actor_update_index,
        feature_schema: FEATURE_SCHEMA.into(),
        action_names: ACTION_NAMES.iter().map(|s| (*s).to_owned()).collect(),
        reward_contract: reward_contract.into(),
        total_reward: Some(total_reward),
        steps,
    })
}

/// Evaluate mean greedy return across a slice of tabletop scenarios.
pub fn evaluate_tabletop_suite(
    model: &DensePolicy,
    suite: &[OperationsTabletopScenario],
    reward_contract: &str,
) -> Result<f64, String> {
    if suite.is_empty() {
        return Err("empty tabletop evaluation suite".into());
    }
    let mut sum = 0.0;
    let mut rng = OperationsRng::new(0);
    for (idx, sc) in suite.iter().enumerate() {
        let ep = simulate_tabletop_episode(
            sc,
            model,
            PolicyBehavior::Greedy,
            &mut rng,
            &format!("eval-{idx}"),
            reward_contract,
            0,
        )?;
        sum += ep.total_reward.unwrap_or(0.0);
    }
    Ok(sum / suite.len() as f64)
}
