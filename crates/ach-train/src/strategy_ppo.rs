//! Isolated five-minute Strategy PPO with frozen tabletop subordinates.
use crate::gradient::{
    Adam, GradientAccumulator, ppo_accumulate_gradient_trusted, value_accumulate_gradient_trusted,
};
use ach_core::policy::DensePolicy;
use ach_core::strategic_opening::{
    MacroCategory, StrategicAssignment, StrategicController, StrategicInput, StrategicIntent,
    StrategicOpeningConfig,
};
use ach_core::strategy_policy::{
    ACTION_COUNT, INPUT_NAMES, POSTURES, StrategyPolicyDecision, identity_model, validate_model,
};
use ach_core::{JobId, ResourceAmount, Tick};
use serde::{Deserialize, Serialize};

#[path = "strategy_native_calibration.rs"]
mod native;
pub use native::{StrategyNativeCalibration, train_native_checkpoint};

pub const INTERVAL_TICKS: u64 = 150;
pub const STEPS_PER_EPISODE: u32 = 60;
const STEP_SECONDS: f64 = 5.;
const HORIZON_TICKS: u64 = INTERVAL_TICKS * STEPS_PER_EPISODE as u64;
const GAMMA: f32 = 0.97;
const LAMBDA: f32 = 0.94;
const REGIMES: [&str; 4] = [
    "expansion",
    "front_pressure",
    "raid_windows",
    "energy_shocks",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_final_step_pays_only_remaining_energy_and_does_not_stall() {
        let mut theater = Theater::new(&mut Rng(19));
        let mut controller = StrategicController::new(StrategicOpeningConfig::default()).unwrap();
        let mut metrics = StrategyEpisodeMetrics::default();
        theater.builder = Some(Product::Solar.order());
        let mut frame = Frame {
            wind: 0.,
            pressure: 0.,
            exposed_value: 0.,
            raid_resistance: 0.,
            anonymous_contacts: 0,
        };
        for (step, available) in [62.5, 125.].into_iter().enumerate() {
            frame.wind = theater.upkeep() - 7. * f64::from(theater.solar);
            theater.stocks.energy = available;
            theater.advance(&mut controller, step as u32, frame, None, &mut metrics);
        }
        assert_eq!(metrics.energy_stall_steps, 1);

        frame.wind = theater.upkeep() - 7. * f64::from(theater.solar);
        theater.stocks.energy = 70.;
        let forecast = theater.energy_payment();
        theater.advance(&mut controller, 2, frame, None, &mut metrics);
        assert_eq!(
            (forecast, theater.stocks.energy, metrics.energy_stall_steps),
            (12.5, 7.5, 1)
        );
        assert_eq!(theater.solar, 2);
        assert!(theater.builder.is_none());
    }

    #[test]
    fn native_calibration_requires_independent_split_and_measured_headroom() {
        use super::native::{NativeCase, NativeChoice, StrategyNativeCalibration};
        let case = |seed: u64, regime: &str| NativeCase {
            id: format!("case-{seed}"),
            geometry_sha256: format!("{seed:064x}"),
            regime: regime.into(),
            seed,
            eligible_oracle_gain: 0.25,
            choices: vec![NativeChoice {
                tick: Tick(1500),
                inputs: std::array::from_fn(|index| {
                    f32::from(INPUT_NAMES[index] == "baseline_expand_economy")
                }),
                mask: [true, true, false, true],
                baseline: 0,
                returns: [Some(0.), Some(0.25), None, None],
            }],
        };
        let mut calibration = StrategyNativeCalibration {
            schema: "ach-strategy-native-calibration-v1".into(),
            training: native::REGIMES
                .iter()
                .enumerate()
                .map(|(i, regime)| case(i as u64 + 1, regime))
                .collect(),
            development: native::REGIMES
                .iter()
                .enumerate()
                .map(|(i, regime)| case(i as u64 + 5, regime))
                .collect(),
        };
        assert!(calibration.validate().is_ok());
        let config = StrategyTrainingConfig {
            updates: 64,
            episodes_per_update: 192,
            preserve_validation_objectives: true,
            ..Default::default()
        };
        let (actor, report) = train_native_checkpoint(config, &calibration).unwrap();
        validate_model(&actor.actor).unwrap();
        assert!(report.selected_update > 0);
        assert_eq!(report.development_mean_return, 0.25);
        calibration.development[0].choices[0].returns[1] = None;
        let (_, strict) = train_native_checkpoint(config, &calibration).unwrap();
        assert_eq!(strict.selected_update, 0);
        let diagnostic_config = StrategyTrainingConfig {
            preserve_validation_objectives: false,
            ..config
        };
        let (_, diagnostic) = train_native_checkpoint(diagnostic_config, &calibration).unwrap();
        assert!(diagnostic.selected_update > 0);
        assert_eq!(diagnostic.development_mean_return, 0.1875);
        assert_eq!(diagnostic.development_choices_without_verified_outcome, 1);
        calibration.development[0].choices[0].returns[1] = Some(0.25);
        calibration.development[0].seed = calibration.training[0].seed;
        assert!(calibration.validate().unwrap_err().contains("seed"));
        calibration.development[0].seed = 5;
        for row in &mut calibration.training {
            row.eligible_oracle_gain = 0.01;
            row.choices[0].returns[1] = Some(0.01);
        }
        assert!(calibration.validate().unwrap_err().contains("headroom"));
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(self.0)
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

fn mix(mut word: u64) -> u64 {
    word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    word ^ (word >> 31)
}

#[derive(Clone, Copy)]
struct Frame {
    wind: f64,
    pressure: f64,
    exposed_value: f64,
    raid_resistance: f64,
    anonymous_contacts: u32,
}

#[derive(Clone, Copy)]
enum Product {
    Extractor,
    Solar,
    Defense,
    RaidForce,
}

impl Product {
    fn order(self) -> Work {
        let (metal, energy, seconds) = match self {
            Self::Extractor => (65., 320., 15.),
            Self::Solar => (72., 250., 10.),
            Self::Defense => (83., 410., 10.),
            Self::RaidForce => (102., 490., 15.),
        };
        Work {
            product: self,
            cost: ResourceAmount::new(metal, energy),
            energy_per_step: energy / (seconds / STEP_SECONDS),
            remaining_energy: energy,
        }
    }
}

struct Work {
    product: Product,
    cost: ResourceAmount,
    energy_per_step: f64,
    remaining_energy: f64,
}

impl Work {
    fn scheduled_payment(&self) -> f64 {
        self.energy_per_step.min(self.remaining_energy)
    }
}

struct Theater {
    stocks: ResourceAmount,
    capacity: ResourceAmount,
    baseline: ResourceAmount,
    authority: ResourceAmount,
    bootstrap_steps: u32,
    extractors: u32,
    solar: u32,
    garrison: f64,
    raiders: f64,
    builder: Option<Work>,
    factory: Option<Work>,
    last_raid: Option<u32>,
}

impl Theater {
    fn new(rng: &mut Rng) -> Self {
        Self {
            stocks: ResourceAmount::new(130. + 90. * rng.unit(), 280. + 580. * rng.unit()),
            capacity: ResourceAmount::new(800., 2000.),
            baseline: ResourceAmount::new(350., 1500.),
            authority: ResourceAmount::new(2600. + 1800. * rng.unit(), 14500. + 9000. * rng.unit()),
            bootstrap_steps: 1 + (rng.next() % 3) as u32,
            extractors: 2,
            solar: 1,
            garrison: 36.,
            raiders: 38.,
            builder: None,
            factory: None,
            last_raid: None,
        }
    }

    fn production(&self, wind: f64) -> ResourceAmount {
        ResourceAmount::new(
            1.6 + 1.3 * f64::from(self.extractors),
            wind + 7. * f64::from(self.solar),
        )
    }

    fn upkeep(&self) -> f64 {
        19. + (self.garrison + self.raiders) * 0.035
    }

    fn defense_shortfall(&self, frame: Frame) -> f64 {
        (frame.pressure - self.garrison - 0.2 * self.raiders).max(0.)
    }

    fn raid_shortfall(&self, frame: Frame) -> f64 {
        if frame.exposed_value > 0. {
            (frame.raid_resistance - self.raiders).max(0.)
        } else {
            0.
        }
    }

    fn energy_payment(&self) -> f64 {
        [self.builder.as_ref(), self.factory.as_ref()]
            .into_iter()
            .flatten()
            .map(|work| work.scheduled_payment() / STEP_SECONDS)
            .sum()
    }

    fn launch_work(
        &mut self,
        controller: &mut StrategicController,
        step: u32,
        frame: Frame,
        intent: &StrategicIntent,
    ) {
        let tick = Tick(u64::from(step) * INTERVAL_TICKS);
        let income = self.production(frame.wind).energy - self.upkeep();
        let economy = if self.stocks.energy + 8. * income < 500. {
            Product::Solar
        } else {
            Product::Extractor
        };
        let defense_gap = self.defense_shortfall(frame) * intent.defense_demand_multiplier;
        let raid_gap = self.raid_shortfall(frame) * intent.raid_demand_multiplier;
        let raid_wanted = frame.exposed_value > 0.
            && (intent.raid_priority as f64 * (raid_gap + 30.))
                > (intent.defense_priority as f64 * (defense_gap + 18.));
        let military = if raid_wanted {
            Product::RaidForce
        } else {
            Product::Defense
        };
        for (slot, product, id, category) in [
            (&mut self.builder, economy, 0, MacroCategory::Economy),
            (&mut self.factory, military, 1, MacroCategory::Military),
        ] {
            let work = product.order();
            let id = JobId(1 + 2 * u64::from(step) + id);
            if slot.is_none()
                && self.stocks.metal >= work.cost.metal
                && controller.admit(id, category, work.cost, tick).allowed()
            {
                self.stocks.metal -= work.cost.metal;
                *slot = Some(work);
            }
        }
    }

    fn advance(
        &mut self,
        controller: &mut StrategicController,
        step: u32,
        frame: Frame,
        intent: Option<&StrategicIntent>,
        metrics: &mut StrategyEpisodeMetrics,
    ) -> f32 {
        let production = self.production(frame.wind);
        self.stocks.metal =
            (self.stocks.metal + STEP_SECONDS * production.metal).min(self.capacity.metal);
        let energy = self.stocks.energy + STEP_SECONDS * (production.energy - self.upkeep());
        self.stocks.energy = energy.clamp(0., self.capacity.energy);
        if let Some(intent) = intent {
            self.launch_work(controller, step, frame, intent);
        }
        let mut stalled = energy < 0.;
        for slot in [&mut self.builder, &mut self.factory] {
            if let Some(work) = slot {
                let due = work.scheduled_payment();
                let payment = self.stocks.energy.min(due);
                self.stocks.energy -= payment;
                work.remaining_energy -= payment;
                stalled |= payment < due;
                if work.remaining_energy == 0. {
                    match work.product {
                        Product::Extractor => self.extractors += 1,
                        Product::Solar => self.solar += 1,
                        Product::Defense => self.garrison += 27.,
                        Product::RaidForce => self.raiders += 31.,
                    }
                    *slot = None;
                }
            }
        }
        let lost_assets = self.defense_shortfall(frame) * 0.048;
        self.garrison = (self.garrison * 0.985 - frame.pressure * 0.022).max(0.);
        self.raiders = (self.raiders * 0.980 - frame.pressure * 0.008).max(0.);
        let may_raid = self.last_raid.is_none_or(|last| step - last >= 3);
        let raid_value = if let Some(intent) = intent
            && may_raid
            && frame.exposed_value > 0.
            && intent.raid_priority >= 80
            && self.raiders >= frame.raid_resistance
            && self.defense_shortfall(frame) < 15.
        {
            self.last_raid = Some(step);
            self.raiders = (self.raiders - 0.15 * frame.raid_resistance).max(0.);
            frame.exposed_value
        } else {
            0.
        };
        metrics.metal_income += production.metal * STEP_SECONDS;
        metrics.defense_damage += lost_assets;
        metrics.raid_value += raid_value;
        metrics.energy_stall_steps += u32::from(stalled);
        (0.003 * production.metal + RAID_VALUE_WEIGHT * raid_value
            - DEFENSE_DAMAGE_WEIGHT * lost_assets
            - 0.08 * f64::from(stalled)) as f32
    }
}

const RAID_VALUE_WEIGHT: f64 = 0.030;
const DEFENSE_DAMAGE_WEIGHT: f64 = 0.120;

fn observed_frame(rng: &mut Rng, regime: usize, step: u32) -> Frame {
    let pressure_band = [37., 74., 45., 49.][regime];
    let attack_wave = if (step + 4) % 15 < 5 { 46. } else { 0. };
    let shock = if (step + 2) % 17 < 6 { 1. } else { 0. };
    let wind = [38., 34., 38., 16.][regime] + 9. * rng.unit() - shock * [4., 6., 6., 22.][regime];
    let eligible = rng.unit() < [0.21, 0.23, 0.49, 0.26][regime];
    let opportunity = 4. + 12. * rng.unit();
    Frame {
        wind: wind.max(0.),
        pressure: (pressure_band * (0.75 + 0.35 * rng.unit()) + attack_wave)
            * (0.8 + 0.007 * f64::from(step)),
        exposed_value: if eligible { opportunity } else { 0. },
        raid_resistance: 32. + 60. * rng.unit() + 0.45 * f64::from(step),
        anonymous_contacts: (rng.next() % 5) as u32,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrategyEpisodeMetrics {
    pub regime: usize,
    pub steps: u32,
    pub horizon_ticks: u64,
    pub bootstrap_steps: u32,
    pub postures: [u32; ACTION_COUNT],
    pub score: f64,
    pub metal_income: f64,
    pub defense_damage: f64,
    pub raid_value: f64,
    pub energy_stall_steps: u32,
    pub charged: ResourceAmount,
}

struct Step {
    decision: StrategyPolicyDecision,
    reward: f32,
}

pub fn simulate_episode(
    seed: u64,
    policy: Option<&DensePolicy>,
) -> Result<StrategyEpisodeMetrics, String> {
    rollout(seed, policy, false).map(|(metrics, _)| metrics)
}

fn rollout(
    seed: u64,
    policy: Option<&DensePolicy>,
    sampled: bool,
) -> Result<(StrategyEpisodeMetrics, Vec<Step>), String> {
    let mut environment = Rng(seed);
    let mut sampler = Rng(seed ^ 0x49a9_83e4_072b_d856);
    let regime = (environment.next() % REGIMES.len() as u64) as usize;
    let assignment = if environment.next().is_multiple_of(2) {
        StrategicAssignment::EconomyFirst
    } else {
        StrategicAssignment::MilitaryFirst
    };
    let mut theater = Theater::new(&mut environment);
    let mut controller = StrategicController::new(StrategicOpeningConfig {
        assignment,
        decision_interval_ticks: INTERVAL_TICKS,
        posture_policy: policy.cloned(),
        ..Default::default()
    })
    .map_err(|error| error.to_string())?;
    let mut metrics = StrategyEpisodeMetrics {
        regime,
        steps: STEPS_PER_EPISODE,
        horizon_ticks: HORIZON_TICKS,
        bootstrap_steps: theater.bootstrap_steps,
        ..Default::default()
    };
    let mut samples = Vec::new();
    for step in 0..STEPS_PER_EPISODE {
        let frame = observed_frame(&mut environment, regime, step);
        let charges = controller.current_charges();
        let shortfall = theater.defense_shortfall(frame);
        let input = StrategicInput {
            tick: Tick(u64::from(step) * INTERVAL_TICKS),
            horizon: Tick(HORIZON_TICKS),
            stocks: theater.stocks,
            net_energy_flow: theater.production(frame.wind).energy
                - theater.upkeep()
                - theater.energy_payment(),
            lifetime_limit: theater.authority,
            lifetime_used: theater.baseline.plus(charges.total()),
            baseline_charge: Some(theater.baseline),
            category_charges: Some(charges),
            bootstrap_ready: step >= theater.bootstrap_steps,
            bootstrap_economy: None,
            defense_shortfall: Some(shortfall),
            raid_shortfall: Some(theater.raid_shortfall(frame)),
            visible_opportunity: frame.exposed_value > 0.,
            urgent_defense: shortfall > 52.,
            anonymous_contacts: frame.anonymous_contacts,
        };
        let decision = if sampled {
            controller.decide_sampled(input, sampler.unit())
        } else {
            controller.decide(input)
        }
        .map_err(|error| {
            format!(
                "Strategy decision failed for seed {seed}, step {step}, stocks {:?}: {error}",
                theater.stocks
            )
        })?;
        if let Some(intent) = &decision.intent {
            let index = POSTURES
                .iter()
                .position(|posture| *posture == intent.posture)
                .unwrap();
            metrics.postures[index] += 1;
        }
        let reward = theater.advance(
            &mut controller,
            step,
            frame,
            decision.intent.as_ref(),
            &mut metrics,
        );
        metrics.score += f64::from(reward);
        if sampled && let Some(decision) = decision.policy {
            samples.push(Step { decision, reward });
        }
    }
    metrics.charged = theater.baseline.plus(controller.current_charges().total());
    if !theater.authority.covers(metrics.charged) {
        return Err("Strategy tabletop exceeded its lifetime authorization".into());
    }
    Ok((metrics, samples))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyTrainingConfig {
    pub updates: u32,
    pub episodes_per_update: u32,
    pub validation_episodes: u32,
    pub assessment_episodes: u32,
    pub seed: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve_validation_objectives: bool,
    /// Multiplier for the one-sided objective cost against the paired teacher.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub objective_regression_penalty: u8,
}

fn is_zero(value: &u8) -> bool {
    *value == 0
}

impl Default for StrategyTrainingConfig {
    fn default() -> Self {
        Self {
            updates: 64,
            episodes_per_update: 32,
            validation_episodes: 48,
            assessment_episodes: 128,
            seed: 20261123,
            preserve_validation_objectives: false,
            objective_regression_penalty: 0,
        }
    }
}

impl StrategyTrainingConfig {
    pub fn validate(self) -> Result<(), String> {
        if !(1..=256).contains(&self.updates)
            || !(2..=256).contains(&self.episodes_per_update)
            || !(4..=1024).contains(&self.validation_episodes)
            || !(4..=1024).contains(&self.assessment_episodes)
        {
            return Err("expected 1–256 updates, 2–256 rollout episodes per update, and 4–1024 episodes per evaluation panel".into());
        }
        if self.objective_regression_penalty > 16 {
            return Err("objective regression penalty must be in 0..=16".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyUpdate {
    pub update: u32,
    pub sampled_episodes: u32,
    pub actor_optimizer_steps: u64,
    pub actor_samples: usize,
    pub forced_samples: usize,
    pub mean_sampled_score: f64,
    pub validation_score: f64,
    #[serde(default)]
    pub validation_retained_objectives: bool,
    #[serde(default)]
    pub mean_training_objective_penalty: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StrategyPanelMetrics {
    pub episodes: u32,
    pub mean_score: f64,
    pub mean_metal_income: f64,
    pub mean_defense_damage: f64,
    pub mean_raid_value: f64,
    pub mean_energy_stall_steps: f64,
    pub postures: [u32; ACTION_COUNT],
}

impl StrategyPanelMetrics {
    fn retains_objectives(&self, baseline: &Self) -> bool {
        self.mean_defense_damage <= baseline.mean_defense_damage
            && self.mean_raid_value >= baseline.mean_raid_value
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyAssessmentCase {
    pub seed: u64,
    pub baseline: StrategyEpisodeMetrics,
    pub candidate: StrategyEpisodeMetrics,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StrategyTrainingReport {
    pub schema: String,
    pub config: StrategyTrainingConfig,
    pub regimes: [String; 4],
    pub updates: Vec<StrategyUpdate>,
    pub selected_update: u32,
    pub validation_baseline_score: f64,
    pub assessment_baseline: StrategyPanelMetrics,
    pub assessment_candidate: StrategyPanelMetrics,
    pub assessment_delta: f64,
    #[serde(default)]
    pub assessment_retained_objectives: bool,
    pub assessment_standard_error: f64,
    pub assessment_wins: u32,
    pub assessment_ties: u32,
    pub assessment_losses: u32,
    pub assessment_cases: Vec<StrategyAssessmentCase>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyPpoCheckpoint {
    schema: String,
    config: StrategyTrainingConfig,
    update: u32,
    pub actor: DensePolicy,
    critic: DensePolicy,
    actor_optimizer: Adam,
    critic_optimizer: Adam,
    shuffle_rng_state: u64,
}

struct Example {
    step: Step,
    advantage: f32,
    target: f32,
}

fn append_examples(
    critic: &DensePolicy,
    steps: Vec<Step>,
    examples: &mut Vec<Example>,
) -> Result<(), String> {
    let mut next_value = 0.;
    let mut advantage = 0.;
    for step in steps.into_iter().rev() {
        let value = critic
            .logits(&step.decision.inputs)
            .map_err(|error| error.to_string())?[0];
        advantage = step.reward + GAMMA * next_value - value + GAMMA * LAMBDA * advantage;
        examples.push(Example {
            step,
            advantage,
            target: advantage + value,
        });
        next_value = value;
    }
    Ok(())
}

fn normalize(examples: &mut [Example], actor_samples: usize) {
    if actor_samples < 2 {
        return;
    }
    let eligible = || {
        examples
            .iter()
            .filter(|sample| !sample.step.decision.forced())
    };
    let count = actor_samples as f64;
    let mean = eligible()
        .map(|sample| f64::from(sample.advantage))
        .sum::<f64>()
        / count;
    let variance = eligible()
        .map(|sample| (f64::from(sample.advantage) - mean).powi(2))
        .sum::<f64>()
        / count;
    let scale = variance.sqrt().max(1e-6);
    for sample in examples {
        sample.advantage = ((f64::from(sample.advantage) - mean) / scale).clamp(-5., 5.) as f32;
    }
}

fn average_gradient(accumulator: &GradientAccumulator, count: usize) -> Vec<f32> {
    accumulator
        .sum()
        .iter()
        .map(|sum| (sum / count as f64) as f32)
        .collect()
}

struct Optimizer {
    actor: DensePolicy,
    critic: DensePolicy,
    actor_adam: Adam,
    critic_adam: Adam,
    actor_gradient: GradientAccumulator,
    critic_gradient: GradientAccumulator,
}

impl Optimizer {
    fn checkpoint(
        &self,
        config: StrategyTrainingConfig,
        update: u32,
        shuffle: &Rng,
    ) -> StrategyPpoCheckpoint {
        StrategyPpoCheckpoint {
            schema: "ach-strategy-ppo-v1".into(),
            config,
            update,
            actor: self.actor.clone(),
            critic: self.critic.clone(),
            actor_optimizer: self.actor_adam.clone(),
            critic_optimizer: self.critic_adam.clone(),
            shuffle_rng_state: shuffle.0,
        }
    }

    fn new() -> Result<Self, String> {
        let mut actor = identity_model().map_err(|error| error.to_string())?;
        // Preserve the identity argmax while leaving enough mass for exploration.
        for parameter in &mut actor.parameters {
            *parameter *= 1.1 / 16.;
        }
        let critic = DensePolicy::zeroed(
            "ach-strategy-value-v1",
            INPUT_NAMES.map(str::to_owned).to_vec(),
            vec!["value".into()],
            0,
        )
        .map_err(|error| error.to_string())?;
        let actor_adam = Adam::new(actor.parameters.len());
        let critic_adam = Adam::new(critic.parameters.len());
        let actor_gradient = GradientAccumulator::new(actor.parameters.len());
        let critic_gradient = GradientAccumulator::new(critic.parameters.len());
        Ok(Self {
            actor,
            critic,
            actor_adam,
            critic_adam,
            actor_gradient,
            critic_gradient,
        })
    }

    fn update(&mut self, examples: &mut [Example], rng: &mut Rng) -> Result<usize, String> {
        self.actor.validate().map_err(|error| error.to_string())?;
        self.critic.validate().map_err(|error| error.to_string())?;
        let eligible = examples
            .iter()
            .filter(|sample| !sample.step.decision.forced())
            .count();
        normalize(examples, eligible);
        for _ in 0..3 {
            for index in (1..examples.len()).rev() {
                examples.swap(index, (rng.next() % (index as u64 + 1)) as usize);
            }
            for batch in examples.chunks(96) {
                self.actor_gradient.clear();
                self.critic_gradient.clear();
                let mut actor_count = 0;
                for sample in batch {
                    let decision = &sample.step.decision;
                    if !decision.forced() {
                        ppo_accumulate_gradient_trusted(
                            &self.actor,
                            &decision.inputs,
                            &decision.mask,
                            decision.action,
                            decision.log_probability,
                            sample.advantage,
                            0.2,
                            0.015,
                            &mut self.actor_gradient,
                        )?;
                        actor_count += 1;
                    }
                    value_accumulate_gradient_trusted(
                        &self.critic,
                        &decision.inputs,
                        sample.target,
                        &mut self.critic_gradient,
                    )?;
                }
                if actor_count > 0 {
                    self.actor_adam.update(
                        &mut self.actor.parameters,
                        &average_gradient(&self.actor_gradient, actor_count),
                        0.006,
                        0.5,
                    )?;
                }
                self.critic_adam.update(
                    &mut self.critic.parameters,
                    &average_gradient(&self.critic_gradient, batch.len()),
                    0.012,
                    0.5,
                )?;
            }
        }
        Ok(eligible)
    }
}

fn episode_seeds(seed: u64, start: u64, count: u32) -> impl Iterator<Item = u64> {
    (start..start + u64::from(count)).map(move |offset| mix(seed.wrapping_add(offset)))
}

fn evaluate(
    policy: Option<&DensePolicy>,
    seeds: impl Iterator<Item = u64>,
) -> Result<StrategyPanelMetrics, String> {
    summarize(seeds.map(|seed| simulate_episode(seed, policy)))
}

fn summarize(
    metrics: impl Iterator<Item = Result<StrategyEpisodeMetrics, String>>,
) -> Result<StrategyPanelMetrics, String> {
    let mut panel = StrategyPanelMetrics::default();
    for case in metrics {
        let case = case?;
        panel.episodes += 1;
        panel.mean_score += case.score;
        panel.mean_metal_income += case.metal_income;
        panel.mean_defense_damage += case.defense_damage;
        panel.mean_raid_value += case.raid_value;
        panel.mean_energy_stall_steps += f64::from(case.energy_stall_steps);
        for (total, choices) in panel.postures.iter_mut().zip(case.postures) {
            *total += choices;
        }
    }
    let episodes = f64::from(panel.episodes);
    panel.mean_score /= episodes;
    panel.mean_metal_income /= episodes;
    panel.mean_defense_damage /= episodes;
    panel.mean_raid_value /= episodes;
    panel.mean_energy_stall_steps /= episodes;
    Ok(panel)
}

/// Select among PPO updates on a validation panel, then evaluate once on an
/// independent set of paired seeds. Environment and actor RNG streams are separate.
pub fn train(
    config: StrategyTrainingConfig,
) -> Result<(DensePolicy, StrategyTrainingReport), String> {
    let (checkpoint, report) = train_checkpoint(config)?;
    Ok((checkpoint.actor, report))
}

pub fn train_checkpoint(
    config: StrategyTrainingConfig,
) -> Result<(StrategyPpoCheckpoint, StrategyTrainingReport), String> {
    config.validate()?;
    let mut optimizer = Optimizer::new()?;
    let mut shuffle = Rng(config.seed ^ 0xaa84_6078_e1dc_b7eb);
    let validation = || episode_seeds(config.seed, 1 << 32, config.validation_episodes);
    let validation_baseline = evaluate(None, validation())?;
    let mut updates = Vec::new();
    let mut best = config.preserve_validation_objectives.then(|| {
        (
            validation_baseline.mean_score,
            optimizer.checkpoint(config, 0, &shuffle),
        )
    });
    for update in 1..=config.updates {
        let mut examples = Vec::new();
        let mut sampled_score = 0.;
        let mut training_objective_penalty = 0.;
        let training_start = u64::from(update - 1) * u64::from(config.episodes_per_update);
        for seed in episode_seeds(config.seed, training_start, config.episodes_per_update) {
            let (metrics, mut steps) = rollout(seed, Some(&optimizer.actor), true)?;
            sampled_score += metrics.score;
            if config.objective_regression_penalty > 0 && !steps.is_empty() {
                let teacher = simulate_episode(seed, None)?;
                let penalty = f64::from(config.objective_regression_penalty)
                    * (DEFENSE_DAMAGE_WEIGHT
                        * (metrics.defense_damage - teacher.defense_damage).max(0.)
                        + RAID_VALUE_WEIGHT * (teacher.raid_value - metrics.raid_value).max(0.));
                // The paired reference is training feedback. It never enters
                // the decisions, or either of the independent evaluations.
                let per_step = (penalty / steps.len() as f64) as f32;
                for step in &mut steps {
                    step.reward -= per_step;
                }
                training_objective_penalty += penalty;
            }
            append_examples(&optimizer.critic, steps, &mut examples)?;
        }
        let prior_steps = optimizer.actor_adam.step();
        let actor_samples = optimizer.update(&mut examples, &mut shuffle)?;
        let validation_candidate = evaluate(Some(&optimizer.actor), validation())?;
        let validation_score = validation_candidate.mean_score;
        let validation_retained_objectives =
            validation_candidate.retains_objectives(&validation_baseline);
        updates.push(StrategyUpdate {
            update,
            sampled_episodes: config.episodes_per_update,
            actor_optimizer_steps: optimizer.actor_adam.step() - prior_steps,
            actor_samples,
            forced_samples: examples.len() - actor_samples,
            mean_sampled_score: sampled_score / f64::from(config.episodes_per_update),
            validation_score,
            validation_retained_objectives,
            mean_training_objective_penalty: training_objective_penalty
                / f64::from(config.episodes_per_update),
        });
        if (!config.preserve_validation_objectives || validation_retained_objectives)
            && best
                .as_ref()
                .is_none_or(|(best_score, _)| validation_score > *best_score)
        {
            best = Some((
                validation_score,
                optimizer.checkpoint(config, update, &shuffle),
            ));
        }
    }
    let (_, checkpoint) = best.ok_or("Strategy training produced no checkpoint")?;
    let selected_update = checkpoint.update;
    validate_model(&checkpoint.actor).map_err(|error| error.to_string())?;
    let assessment_cases: Vec<_> = episode_seeds(config.seed, 1 << 33, config.assessment_episodes)
        .map(|seed| {
            Ok(StrategyAssessmentCase {
                seed,
                baseline: simulate_episode(seed, None)?,
                candidate: simulate_episode(seed, Some(&checkpoint.actor))?,
            })
        })
        .collect::<Result<_, String>>()?;
    let assessment_baseline = summarize(
        assessment_cases
            .iter()
            .map(|case| Ok(case.baseline.clone())),
    )?;
    let assessment_candidate = summarize(
        assessment_cases
            .iter()
            .map(|case| Ok(case.candidate.clone())),
    )?;
    let assessment_delta = assessment_candidate.mean_score - assessment_baseline.mean_score;
    let assessment_retained_objectives =
        assessment_candidate.retains_objectives(&assessment_baseline);
    let mut wins = 0;
    let mut ties = 0;
    let mut losses = 0;
    let mut squared_error = 0.;
    for case in &assessment_cases {
        let delta = case.candidate.score - case.baseline.score;
        squared_error += (delta - assessment_delta).powi(2);
        if delta.abs() < 1e-8 {
            ties += 1;
        } else if delta > 0. {
            wins += 1;
        } else {
            losses += 1;
        }
    }
    let size = f64::from(config.assessment_episodes);
    let assessment_standard_error = (squared_error / ((size - 1.) * size)).sqrt();
    Ok((
        checkpoint,
        StrategyTrainingReport {
            schema: "ach-strategy-tabletop-report-v1".into(),
            config,
            regimes: REGIMES.map(str::to_owned),
            updates,
            selected_update,
            validation_baseline_score: validation_baseline.mean_score,
            assessment_baseline,
            assessment_candidate,
            assessment_delta,
            assessment_retained_objectives,
            assessment_standard_error,
            assessment_wins: wins,
            assessment_ties: ties,
            assessment_losses: losses,
            assessment_cases,
        },
    ))
}
