//! Strategy PPO against paired native posture returns at matched observations.
use super::{
    ACTION_COUNT, DensePolicy, Deserialize, INPUT_NAMES, Optimizer, Rng, Serialize, Step,
    StrategyPolicyDecision, StrategyPpoCheckpoint, StrategyTrainingConfig, Tick, append_examples,
};
use crate::gradient::action_distribution;
use std::collections::BTreeSet;

pub(super) const REGIMES: [&str; 4] = ["early_rush", "delayed_heavy", "greedy_eco", "two_front"];
const MIN_TRAINING_HEADROOM: f64 = 0.08;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrategyNativeCalibration {
    pub(super) schema: String,
    pub(super) training: Vec<NativeCase>,
    pub(super) development: Vec<NativeCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NativeCase {
    pub(super) id: String,
    pub(super) seed: u64,
    pub(super) geometry_sha256: String,
    pub(super) regime: String,
    pub(super) eligible_oracle_gain: f64,
    pub(super) choices: Vec<NativeChoice>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NativeChoice {
    pub(super) tick: Tick,
    pub(super) inputs: [f32; INPUT_NAMES.len()],
    pub(super) mask: [bool; ACTION_COUNT],
    pub(super) baseline: usize,
    // Evidence credits the tested fixed posture trajectory from the first
    // matched decision. None means no verified return for that alternative.
    pub(super) returns: [Option<f32>; ACTION_COUNT],
}

impl StrategyNativeCalibration {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != "ach-strategy-native-calibration-v1" {
            return Err("unsupported Strategy native calibration schema".into());
        }
        let (mut ids, mut seeds, mut geometry) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        for split in [&self.training, &self.development] {
            let mut regimes = BTreeSet::new();
            for case in split {
                if case.id.is_empty()
                    || !ids.insert(case.id.as_str())
                    || !seeds.insert(case.seed)
                    || case.geometry_sha256.len() != 64
                    || !case
                        .geometry_sha256
                        .bytes()
                        .all(|byte| byte.is_ascii_hexdigit())
                    || !geometry.insert(case.geometry_sha256.to_ascii_lowercase())
                {
                    return Err("Strategy case, map geometry, and seed must be unique".into());
                }
                regimes.insert(case.regime.as_str());
                if !case.eligible_oracle_gain.is_finite()
                    || case.eligible_oracle_gain < 0.
                    || case.choices.is_empty()
                    || case.choices.iter().any(|choice| !choice.valid())
                {
                    return Err(format!("invalid native Strategy evidence for {}", case.id));
                }
            }
            if regimes != REGIMES.into_iter().collect() {
                return Err(
                    "each Strategy calibration split requires all four native regimes".into(),
                );
            }
        }
        if mean_headroom(&self.training) < MIN_TRAINING_HEADROOM {
            return Err(
                "Strategy calibration has less than +0.08 eligible training headroom".into(),
            );
        }
        Ok(())
    }
}

impl NativeChoice {
    fn valid(&self) -> bool {
        self.mask.get(self.baseline) == Some(&true)
            && self.mask.iter().filter(|&&legal| legal).count() > 1
            && self.returns[self.baseline] == Some(0.)
            && self.inputs.iter().all(|value| value.is_finite())
            && self
                .returns
                .iter()
                .zip(self.mask)
                .all(|(gain, legal)| gain.is_none_or(|gain| legal && gain.is_finite()))
    }

    fn decision(
        &self,
        actor: &DensePolicy,
        rng: Option<&mut Rng>,
    ) -> Result<StrategyPolicyDecision, String> {
        let logits: [f32; ACTION_COUNT] = actor
            .logits(&self.inputs)
            .map_err(|error| error.to_string())?
            .try_into()
            .map_err(|_| "invalid Strategy logits")?;
        let probabilities = action_distribution(actor, &self.inputs, &self.mask)?;
        let mut action = self.baseline;
        if let Some(rng) = rng {
            let mut draw = rng.unit();
            for (index, probability) in probabilities.iter().copied().enumerate() {
                if probability > 0. {
                    action = index;
                    draw -= f64::from(probability);
                    if draw < 0. {
                        break;
                    }
                }
            }
        } else {
            for (index, legal) in self.mask.into_iter().enumerate() {
                if legal && logits[index] > logits[action] {
                    action = index;
                }
            }
        }
        Ok(StrategyPolicyDecision {
            tick: self.tick,
            inputs: self.inputs,
            inputs_v2: None,
            inputs_v3: None,
            logits: logits.to_vec(),
            mask: self.mask.to_vec(),
            action,
            baseline: self.baseline,
            applies_doctrine: false,
            log_probability: probabilities[action].max(f32::MIN_POSITIVE).ln(),
        })
    }
}

fn mean_headroom(cases: &[NativeCase]) -> f64 {
    cases
        .iter()
        .map(|case| case.eligible_oracle_gain)
        .sum::<f64>()
        / cases.len() as f64
}

fn development(actor: &DensePolicy, cases: &[NativeCase]) -> Result<(f64, usize), String> {
    let mut total = 0.;
    let mut unsupported = 0;
    for case in cases {
        for choice in &case.choices {
            let action = choice.decision(actor, None)?.action;
            if let Some(gain) = choice.returns[action] {
                total += f64::from(gain) / case.choices.len() as f64;
            } else {
                unsupported += 1;
            }
        }
    }
    Ok((total / cases.len() as f64, unsupported))
}

#[derive(Debug, Serialize)]
struct NativeUpdate {
    update: u32,
    actor_samples: usize,
    development_mean_return: f64,
    development_choices_without_verified_outcome: usize,
}

#[derive(Debug, Serialize)]
pub struct StrategyNativeReport {
    schema: &'static str,
    config: StrategyTrainingConfig,
    training_native_cases: usize,
    development_native_cases: usize,
    eligible_training_headroom: f64,
    eligible_development_headroom: f64,
    pub selected_update: u32,
    pub development_mean_return: f64,
    pub development_choices_without_verified_outcome: usize,
    updates: Vec<NativeUpdate>,
}

pub fn train_native_checkpoint(
    config: StrategyTrainingConfig,
    calibration: &StrategyNativeCalibration,
) -> Result<(StrategyPpoCheckpoint, StrategyNativeReport), String> {
    config.validate()?;
    calibration.validate()?;
    let mut optimizer = Optimizer::new()?;
    let mut rng = Rng(config.seed);
    let mut checkpoint = optimizer.checkpoint(config, 0, &rng);
    let mut updates = Vec::new();
    let mut best_return = 0.;
    let mut best_unsupported = 0;
    let unavailable_return = -(0.5 + f32::from(config.objective_regression_penalty) * 0.125);
    for update in 1..=config.updates {
        let mut examples = Vec::new();
        for _ in 0..config.episodes_per_update {
            let index = (rng.next() % calibration.training.len() as u64) as usize;
            let case = &calibration.training[index];
            let index = (rng.next() % case.choices.len() as u64) as usize;
            let choice = &case.choices[index];
            let decision = choice.decision(&optimizer.actor, Some(&mut rng))?;
            let reward = choice.returns[decision.action].unwrap_or(unavailable_return);
            append_examples(
                &optimizer.critic,
                vec![Step { decision, reward }],
                &mut examples,
            )?;
        }
        let actor_samples = optimizer.update(&mut examples, &mut rng)?;
        let (mean, unsupported) = development(&optimizer.actor, &calibration.development)?;
        let improves = mean > best_return + 1e-6
            || ((mean - best_return).abs() <= 1e-6 && unsupported < best_unsupported);
        if improves && (!config.preserve_validation_objectives || unsupported == 0) {
            best_return = mean;
            best_unsupported = unsupported;
            checkpoint = optimizer.checkpoint(config, update, &rng);
        }
        updates.push(NativeUpdate {
            update,
            actor_samples,
            development_mean_return: mean,
            development_choices_without_verified_outcome: unsupported,
        });
    }
    let report = StrategyNativeReport {
        schema: "ach-strategy-native-training-v1",
        config,
        training_native_cases: calibration.training.len(),
        development_native_cases: calibration.development.len(),
        eligible_training_headroom: mean_headroom(&calibration.training),
        eligible_development_headroom: mean_headroom(&calibration.development),
        selected_update: checkpoint.update,
        development_mean_return: best_return,
        development_choices_without_verified_outcome: best_unsupported,
        updates,
    };
    Ok((checkpoint, report))
}
