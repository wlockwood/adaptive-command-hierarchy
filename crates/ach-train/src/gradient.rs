//! Analytic gradients for the portable `DensePolicy` parameter layout.

use ach_core::policy::DensePolicy;
use serde::{Deserialize, Serialize};

/// Returns a masked action distribution using a numerically stable softmax.
pub fn action_distribution(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
) -> Result<Vec<f32>, String> {
    let logits = checked_logits(model, inputs)?;
    distribution_from_logits(&logits, mask)
}

/// Masked, numerically stable softmax over logits that were already computed.
fn distribution_from_logits(logits: &[f64], mask: &[bool]) -> Result<Vec<f32>, String> {
    validate_mask(mask, logits.len())?;
    let max_logit = logits
        .iter()
        .zip(mask)
        .filter_map(|(logit, enabled)| enabled.then_some(*logit))
        .fold(f64::NEG_INFINITY, f64::max);
    let mut probabilities = vec![0.0; logits.len()];
    let mut total = 0.0;
    for (index, (&logit, &enabled)) in logits.iter().zip(mask).enumerate() {
        if enabled {
            let value = (logit - max_logit).exp();
            probabilities[index] = value as f32;
            total += value;
        }
    }
    if !total.is_finite() || total <= 0.0 {
        return Err("masked softmax normalization is invalid".into());
    }
    for probability in &mut probabilities {
        *probability = (f64::from(*probability) / total) as f32;
    }
    if probabilities.iter().any(|p| !p.is_finite()) {
        return Err("masked softmax produced a non-finite probability".into());
    }
    Ok(probabilities)
}

/// Cross entropy against one valid demonstrated action.
pub fn supervised_loss_and_gradient(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    target: usize,
) -> Result<(f64, Vec<f32>), String> {
    let cache = forward(model, inputs)?;
    validate_mask(mask, cache.logits.len())?;
    if target >= mask.len() || !mask[target] {
        return Err("supervised target action is masked or out of range".into());
    }
    let (log_probabilities, probabilities) = masked_log_softmax(&cache.logits, mask)?;
    let loss = -log_probabilities[target];
    if !loss.is_finite() {
        return Err("supervised loss is non-finite".into());
    }
    let mut dlogits = probabilities;
    dlogits[target] -= 1.0;
    let gradient = backward(model, inputs, &cache, &dlogits)?;
    Ok((loss, gradient))
}

fn masked_log_softmax(logits: &[f64], mask: &[bool]) -> Result<(Vec<f64>, Vec<f64>), String> {
    validate_mask(mask, logits.len())?;
    let max_logit = logits
        .iter()
        .zip(mask)
        .filter_map(|(logit, enabled)| enabled.then_some(*logit))
        .fold(f64::NEG_INFINITY, f64::max);
    let normalizer = logits
        .iter()
        .zip(mask)
        .filter_map(|(logit, enabled)| enabled.then_some((*logit - max_logit).exp()))
        .sum::<f64>();
    if !normalizer.is_finite() || normalizer <= 0.0 {
        return Err("masked log-softmax normalization is invalid".into());
    }
    let log_normalizer = normalizer.ln();
    let mut log_probabilities = vec![f64::NEG_INFINITY; logits.len()];
    let mut probabilities = vec![0.0; logits.len()];
    for (index, (&logit, &enabled)) in logits.iter().zip(mask).enumerate() {
        if enabled {
            let log_probability = logit - max_logit - log_normalizer;
            let probability = log_probability.exp();
            if !log_probability.is_finite() || !probability.is_finite() {
                return Err("masked log-softmax produced a non-finite value".into());
            }
            log_probabilities[index] = log_probability;
            probabilities[index] = probability;
        }
    }
    Ok((log_probabilities, probabilities))
}

/// Stable read-only log probability for optimizer diagnostics, including tails
/// that cannot be represented by the f32 probability distribution.
pub(crate) fn action_log_probability(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
) -> Result<f64, String> {
    let logits = checked_logits(model, inputs)?;
    if action >= mask.len() || !mask[action] {
        return Err("diagnostic action is masked or out of range".into());
    }
    Ok(masked_log_softmax(&logits, mask)?.0[action])
}

/// PPO clipped policy loss plus the negative entropy bonus.
// Keep the rollout-derived PPO arguments explicit at this public boundary.
#[allow(clippy::too_many_arguments)]
pub fn ppo_loss_and_gradient(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
) -> Result<(f64, Vec<f32>), String> {
    ppo_loss_and_gradient_impl(
        model,
        inputs,
        mask,
        action,
        old_log_prob,
        advantage,
        clip,
        entropy_coefficient,
        false,
        backward,
    )
}

/// Identical to [`ppo_loss_and_gradient`] but skips re-validating `model`.
/// The caller must have called `model.validate()` on this exact, unmodified
/// policy; a per-sample loop should validate once per parameter update.
#[allow(clippy::too_many_arguments)]
pub fn ppo_loss_and_gradient_trusted(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
) -> Result<(f64, Vec<f32>), String> {
    ppo_loss_and_gradient_impl(
        model,
        inputs,
        mask,
        action,
        old_log_prob,
        advantage,
        clip,
        entropy_coefficient,
        true,
        backward,
    )
}

/// Accumulate the legacy f32 sample gradient without allocating a parameter
/// vector per sample. The caller must validate the unchanged model first.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ppo_accumulate_gradient_trusted(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
    accumulator: &mut GradientAccumulator,
) -> Result<f64, String> {
    ppo_loss_and_gradient_impl(
        model,
        inputs,
        mask,
        action,
        old_log_prob,
        advantage,
        clip,
        entropy_coefficient,
        true,
        |model, inputs, cache, dlogits| accumulator.accumulate(model, inputs, cache, dlogits),
    )
    .map(|(loss, ())| loss)
}

#[allow(clippy::too_many_arguments)]
fn ppo_loss_and_gradient_impl<G>(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
    trusted: bool,
    finish_gradient: impl FnOnce(&DensePolicy, &[f32], &ForwardCache, &[f64]) -> Result<G, String>,
) -> Result<(f64, G), String> {
    if !old_log_prob.is_finite()
        || !advantage.is_finite()
        || !clip.is_finite()
        || clip < 0.0
        || !entropy_coefficient.is_finite()
        || entropy_coefficient < 0.0
    {
        return Err("PPO inputs must be finite and coefficients nonnegative".into());
    }
    let cache = if trusted {
        forward_trusted(model, inputs)?
    } else {
        forward(model, inputs)?
    };
    validate_mask(mask, cache.logits.len())?;
    if action >= mask.len() || !mask[action] {
        return Err("PPO action is masked or out of range".into());
    }
    // Reuse the logits from the single forward pass above.
    let probabilities = distribution_from_logits(&cache.logits, mask)?;
    let new_log_prob = f64::from(probabilities[action]).ln();
    let log_ratio = new_log_prob - f64::from(old_log_prob);
    let ratio = log_ratio.exp();
    if !ratio.is_finite() {
        return Err("PPO probability ratio is non-finite".into());
    }
    let adv = f64::from(advantage);
    let clipped_ratio = ratio.clamp(1.0 - f64::from(clip), 1.0 + f64::from(clip));
    let unclipped_objective = ratio * adv;
    let clipped_objective = clipped_ratio * adv;
    let clipped_branch = clipped_objective < unclipped_objective;
    let policy_loss = -unclipped_objective.min(clipped_objective);
    let mut entropy = 0.0;
    let mut expected_log_probability = 0.0;
    for &probability in &probabilities {
        if probability > 0.0 {
            let p = f64::from(probability);
            let lp = p.ln();
            entropy -= p * lp;
            expected_log_probability += p * lp;
        }
    }
    let loss = policy_loss - f64::from(entropy_coefficient) * entropy;
    if !loss.is_finite() {
        return Err("PPO loss is non-finite".into());
    }

    let policy_log_derivative = if clipped_branch { 0.0 } else { -adv * ratio };
    let mut dlogits = vec![0.0; probabilities.len()];
    for (i, &probability) in probabilities.iter().enumerate() {
        let p = f64::from(probability);
        let policy = policy_log_derivative * (if i == action { 1.0 } else { 0.0 } - p);
        let entropy_loss =
            f64::from(entropy_coefficient) * p * (p.ln_or_zero() - expected_log_probability);
        dlogits[i] = policy + entropy_loss;
    }
    let gradient = finish_gradient(model, inputs, &cache, &dlogits)?;
    Ok((loss, gradient))
}

/// Opening PPO loss using the learner's f64 forward distribution throughout.
/// Log probabilities remain finite for tails that underflow an f32 probability;
/// gradients narrow only after backpropagation. The legacy PPO helper is unchanged.
#[allow(clippy::too_many_arguments)]
pub fn ppo_loss_and_gradient_precise(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
) -> Result<(f64, Vec<f32>), String> {
    ppo_loss_and_gradient_precise_impl(
        model,
        inputs,
        mask,
        action,
        old_log_prob,
        advantage,
        clip,
        entropy_coefficient,
        false,
    )
}

/// Identical to [`ppo_loss_and_gradient_precise`] after the caller validates
/// this exact model. Validate again after every parameter update.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ppo_loss_and_gradient_precise_trusted(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
) -> Result<(f64, Vec<f32>), String> {
    ppo_loss_and_gradient_precise_impl(
        model,
        inputs,
        mask,
        action,
        old_log_prob,
        advantage,
        clip,
        entropy_coefficient,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn ppo_loss_and_gradient_precise_impl(
    model: &DensePolicy,
    inputs: &[f32],
    mask: &[bool],
    action: usize,
    old_log_prob: f32,
    advantage: f32,
    clip: f32,
    entropy_coefficient: f32,
    trusted: bool,
) -> Result<(f64, Vec<f32>), String> {
    if !old_log_prob.is_finite()
        || !advantage.is_finite()
        || !clip.is_finite()
        || clip < 0.0
        || !entropy_coefficient.is_finite()
        || entropy_coefficient < 0.0
    {
        return Err("PPO inputs must be finite and coefficients nonnegative".into());
    }
    let cache = if trusted {
        forward_trusted(model, inputs)?
    } else {
        forward(model, inputs)?
    };
    validate_mask(mask, cache.logits.len())?;
    if action >= mask.len() || !mask[action] {
        return Err("PPO action is masked or out of range".into());
    }
    let (log_probabilities, probabilities) = masked_log_softmax(&cache.logits, mask)?;
    let ratio = (log_probabilities[action] - f64::from(old_log_prob)).exp();
    if !ratio.is_finite() {
        return Err("PPO probability ratio is non-finite".into());
    }
    let adv = f64::from(advantage);
    let clipped_ratio = ratio.clamp(1.0 - f64::from(clip), 1.0 + f64::from(clip));
    let unclipped_objective = ratio * adv;
    let clipped_objective = clipped_ratio * adv;
    let clipped_branch = clipped_objective < unclipped_objective;
    let policy_loss = -unclipped_objective.min(clipped_objective);
    // Skip masked entries explicitly: their log probabilities are -infinity.
    let expected_log_probability: f64 = probabilities
        .iter()
        .zip(&log_probabilities)
        .zip(mask)
        .filter_map(|((&p, &lp), &enabled)| enabled.then_some(p * lp))
        .sum();
    let loss = policy_loss + f64::from(entropy_coefficient) * expected_log_probability;
    if !loss.is_finite() {
        return Err("PPO loss is non-finite".into());
    }
    let policy_log_derivative = if clipped_branch { 0.0 } else { -adv * ratio };
    let mut dlogits = vec![0.0; probabilities.len()];
    for i in 0..probabilities.len() {
        if mask[i] {
            let p = probabilities[i];
            let policy = policy_log_derivative * (if i == action { 1.0 } else { 0.0 } - p);
            let entropy_loss = f64::from(entropy_coefficient)
                * p
                * (log_probabilities[i] - expected_log_probability);
            dlogits[i] = policy + entropy_loss;
        }
    }
    let gradient = backward(model, inputs, &cache, &dlogits)?;
    Ok((loss, gradient))
}

/// Half squared error for a one-output value network.
pub fn value_loss_and_gradient(
    model: &DensePolicy,
    inputs: &[f32],
    return_target: f32,
) -> Result<(f64, Vec<f32>), String> {
    value_loss_and_gradient_impl(model, inputs, return_target, false, backward)
}

/// Identical to [`value_loss_and_gradient`] but skips re-validating `model`;
/// the caller must have validated this exact, unmodified policy.
pub fn value_loss_and_gradient_trusted(
    model: &DensePolicy,
    inputs: &[f32],
    return_target: f32,
) -> Result<(f64, Vec<f32>), String> {
    value_loss_and_gradient_impl(model, inputs, return_target, true, backward)
}

/// Accumulate rounded f32 sample gradients using reusable parameter scratch.
/// The caller must have validated this exact, unchanged model.
pub(crate) fn value_accumulate_gradient_trusted(
    model: &DensePolicy,
    inputs: &[f32],
    return_target: f32,
    accumulator: &mut GradientAccumulator,
) -> Result<f64, String> {
    value_loss_and_gradient_impl(
        model,
        inputs,
        return_target,
        true,
        |model, inputs, cache, dlogits| accumulator.accumulate(model, inputs, cache, dlogits),
    )
    .map(|(loss, ())| loss)
}

fn value_loss_and_gradient_impl<G>(
    model: &DensePolicy,
    inputs: &[f32],
    return_target: f32,
    trusted: bool,
    finish_gradient: impl FnOnce(&DensePolicy, &[f32], &ForwardCache, &[f64]) -> Result<G, String>,
) -> Result<(f64, G), String> {
    if model.action_names.len() != 1 || !return_target.is_finite() {
        return Err("value model needs one output and a finite return target".into());
    }
    let cache = if trusted {
        forward_trusted(model, inputs)?
    } else {
        forward(model, inputs)?
    };
    let error = cache.logits[0] - f64::from(return_target);
    let loss = 0.5 * error * error;
    let gradient = finish_gradient(model, inputs, &cache, &[error])?;
    Ok((loss, gradient))
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Adam {
    first_moment: Vec<f32>,
    second_moment: Vec<f32>,
    step: u64,
}

impl Adam {
    pub fn new(parameter_count: usize) -> Self {
        Self {
            first_moment: vec![0.0; parameter_count],
            second_moment: vec![0.0; parameter_count],
            step: 0,
        }
    }

    pub fn step(&self) -> u64 {
        self.step
    }

    pub fn update(
        &mut self,
        parameters: &mut [f32],
        gradient: &[f32],
        learning_rate: f32,
        max_grad_norm: f32,
    ) -> Result<(), String> {
        if parameters.len() != self.first_moment.len()
            || parameters.len() != self.second_moment.len()
            || parameters.len() != gradient.len()
            || parameters.iter().chain(gradient).any(|v| !v.is_finite())
            || self
                .first_moment
                .iter()
                .chain(&self.second_moment)
                .any(|v| !v.is_finite())
            || !learning_rate.is_finite()
            || learning_rate <= 0.0
            || !max_grad_norm.is_finite()
            || max_grad_norm <= 0.0
        {
            return Err("Adam parameters, gradient, or settings are invalid".into());
        }
        let next_step = self.step.checked_add(1).ok_or("Adam step overflow")?;
        let norm = gradient
            .iter()
            .map(|g| f64::from(*g) * f64::from(*g))
            .sum::<f64>()
            .sqrt();
        let scale = if norm > f64::from(max_grad_norm) {
            f64::from(max_grad_norm) / norm
        } else {
            1.0
        };
        let correction1 = 1.0 - 0.9_f64.powf(next_step as f64);
        let correction2 = 1.0 - 0.999_f64.powf(next_step as f64);
        let next_values = |parameter: f32, first: f32, second: f32, gradient: f32| {
            let g = f64::from(gradient) * scale;
            let first = 0.9 * f64::from(first) + 0.1 * g;
            let second = 0.999 * f64::from(second) + 0.001 * g * g;
            let update = f64::from(learning_rate) * (first / correction1)
                / ((second / correction2).sqrt() + 1.0e-8);
            let parameter = f64::from(parameter) - update;
            (first, second, parameter)
        };
        // Validate every candidate before writing any state. Recomputing each
        // independent scalar result below avoids three parameter-sized scratch
        // allocations while retaining rollback if a later candidate overflows.
        let f32_max = f64::from(f32::MAX);
        for (i, &parameter) in parameters.iter().enumerate() {
            let (first, second, parameter) = next_values(
                parameter,
                self.first_moment[i],
                self.second_moment[i],
                gradient[i],
            );
            if !first.is_finite()
                || !second.is_finite()
                || !parameter.is_finite()
                || first.abs() > f32_max
                || second > f32_max
                || parameter.abs() > f32_max
            {
                return Err("Adam update would produce non-finite state".into());
            }
        }
        for (i, parameter) in parameters.iter_mut().enumerate() {
            let (first, second, next_parameter) = next_values(
                *parameter,
                self.first_moment[i],
                self.second_moment[i],
                gradient[i],
            );
            self.first_moment[i] = first as f32;
            self.second_moment[i] = second as f32;
            *parameter = next_parameter as f32;
        }
        self.step = next_step;
        Ok(())
    }
}

struct ForwardCache {
    logits: Vec<f64>,
    hidden_values: Vec<f64>,
}

fn checked_logits(model: &DensePolicy, inputs: &[f32]) -> Result<Vec<f64>, String> {
    Ok(forward(model, inputs)?.logits)
}

fn forward(model: &DensePolicy, inputs: &[f32]) -> Result<ForwardCache, String> {
    model
        .validate()
        .map_err(|e| format!("invalid policy: {e}"))?;
    forward_trusted(model, inputs)
}

/// Forward pass that assumes `model.validate()` already succeeded.
fn forward_trusted(model: &DensePolicy, inputs: &[f32]) -> Result<ForwardCache, String> {
    if inputs.len() != model.input_names.len() || inputs.iter().any(|x| !x.is_finite()) {
        return Err("input vector has the wrong size or a non-finite value".into());
    }
    let mut offset = 0;
    let mut hidden_values = Vec::with_capacity(model.hidden);
    for _ in 0..model.hidden {
        let mut activation = f64::from(model.parameters[offset]);
        offset += 1;
        for input in inputs {
            activation += f64::from(model.parameters[offset]) * f64::from(*input);
            offset += 1;
        }
        let value = activation.tanh();
        if !value.is_finite() {
            return Err("hidden activation is non-finite".into());
        }
        hidden_values.push(value);
    }
    // Borrow the hidden activations; only the input-only (hidden == 0) layout
    // needs an f64 copy of the inputs.
    let widened_inputs: Vec<f64>;
    let sources: &[f64] = if model.hidden == 0 {
        widened_inputs = inputs.iter().map(|x| f64::from(*x)).collect();
        &widened_inputs
    } else {
        &hidden_values
    };
    let mut logits = Vec::with_capacity(model.action_names.len());
    for _ in &model.action_names {
        let mut value = f64::from(model.parameters[offset]);
        offset += 1;
        for source in sources {
            value += f64::from(model.parameters[offset]) * source;
            offset += 1;
        }
        if !value.is_finite() {
            return Err("policy logit is non-finite".into());
        }
        logits.push(value);
    }
    Ok(ForwardCache {
        logits,
        hidden_values,
    })
}

fn backward(
    model: &DensePolicy,
    inputs: &[f32],
    cache: &ForwardCache,
    dlogits: &[f64],
) -> Result<Vec<f32>, String> {
    let mut gradient = vec![0.0_f64; model.parameters.len()];
    backward_into(model, inputs, cache, dlogits, &mut gradient)?;
    Ok(gradient.into_iter().map(|value| value as f32).collect())
}

/// Reusable parameter-sized scratch and minibatch totals. Each sample is
/// checked and rounded to f32 before widening into the f64 sum, matching the
/// allocating helpers exactly. A failed sample leaves the totals unchanged.
pub(crate) struct GradientAccumulator {
    sample: Vec<f64>,
    total: Vec<f64>,
}

impl GradientAccumulator {
    pub(crate) fn new(parameters: usize) -> Self {
        Self {
            sample: vec![0.0; parameters],
            total: vec![0.0; parameters],
        }
    }

    pub(crate) fn clear(&mut self) {
        self.total.fill(0.0);
    }

    pub(crate) fn sum(&self) -> &[f64] {
        &self.total
    }

    fn accumulate(
        &mut self,
        model: &DensePolicy,
        inputs: &[f32],
        cache: &ForwardCache,
        dlogits: &[f64],
    ) -> Result<(), String> {
        backward_into(model, inputs, cache, dlogits, &mut self.sample)?;
        for (total, value) in self.total.iter_mut().zip(&self.sample) {
            *total += f64::from(*value as f32);
        }
        Ok(())
    }
}

fn backward_into(
    model: &DensePolicy,
    inputs: &[f32],
    cache: &ForwardCache,
    dlogits: &[f64],
    gradient: &mut [f64],
) -> Result<(), String> {
    if dlogits.len() != model.action_names.len() {
        return Err("output gradient has the wrong size".into());
    }
    if gradient.len() != model.parameters.len() {
        return Err("parameter gradient has the wrong size".into());
    }
    gradient.fill(0.0);
    let widened_inputs: Vec<f64>;
    let output_sources: &[f64] = if model.hidden == 0 {
        widened_inputs = inputs.iter().map(|x| f64::from(*x)).collect();
        &widened_inputs
    } else {
        &cache.hidden_values
    };
    let output_row = output_sources.len() + 1;
    let output_start = model.hidden * (inputs.len() + 1);
    let mut dhidden = vec![0.0; model.hidden];
    for (action, &delta) in dlogits.iter().enumerate() {
        let start = output_start + action * output_row;
        gradient[start] += delta;
        for (source, value) in output_sources.iter().enumerate() {
            gradient[start + source + 1] += delta * value;
            if model.hidden > 0 {
                dhidden[source] += delta * f64::from(model.parameters[start + source + 1]);
            }
        }
    }
    for (hidden, hidden_gradient) in dhidden.iter().enumerate() {
        let delta = hidden_gradient * (1.0 - cache.hidden_values[hidden].powi(2));
        let start = hidden * (inputs.len() + 1);
        gradient[start] += delta;
        for (i, input) in inputs.iter().enumerate() {
            gradient[start + i + 1] += delta * f64::from(*input);
        }
    }
    if gradient.iter().any(|value| {
        !value.is_finite() || *value > f64::from(f32::MAX) || *value < -f64::from(f32::MAX)
    }) {
        return Err("gradient is non-finite or outside f32 range".into());
    }
    Ok(())
}

fn validate_mask(mask: &[bool], actions: usize) -> Result<(), String> {
    if mask.len() != actions || !mask.iter().any(|enabled| *enabled) {
        return Err("action mask has the wrong size or masks every action".into());
    }
    Ok(())
}

trait LnOrZero {
    fn ln_or_zero(self) -> f64;
}

impl LnOrZero for f64 {
    fn ln_or_zero(self) -> f64 {
        if self > 0.0 { self.ln() } else { 0.0 }
    }
}

#[cfg(test)]
mod accumulation_tests {
    use super::*;

    fn policy(hidden: usize, outputs: usize) -> DensePolicy {
        let mut model = DensePolicy::zeroed(
            "accumulation-test-v1",
            vec!["x".into(), "y".into()],
            (0..outputs).map(|i| format!("a{i}")).collect(),
            hidden,
        )
        .unwrap();
        for (i, parameter) in model.parameters.iter_mut().enumerate() {
            *parameter = (i as f32 - 2.0) * 0.07;
        }
        model
    }

    #[test]
    fn reusable_accumulation_matches_rounded_sample_gradients_exactly() {
        for hidden in [0, 2] {
            let actor = policy(hidden, 3);
            let critic = policy(hidden, 1);
            let mut actor_sum = GradientAccumulator::new(actor.parameters.len());
            let mut critic_sum = GradientAccumulator::new(critic.parameters.len());
            // Reuse both sample scratch and batch totals after a reset.
            for _ in 0..2 {
                actor_sum.clear();
                critic_sum.clear();
                let mut expected_actor = vec![0.0_f64; actor.parameters.len()];
                let mut expected_critic = vec![0.0_f64; critic.parameters.len()];
                for (inputs, advantage, log_offset) in [
                    ([0.37, -0.61], 0.7, 0.08),
                    ([-0.21, 0.48], 1.0, 0.5),
                    ([0.11, 0.23], -1.0, -0.5),
                ] {
                    let mask = [true, false, true];
                    let old =
                        action_distribution(&actor, &inputs, &mask).unwrap()[2].ln() - log_offset;
                    let (loss, gradient) =
                        ppo_loss_and_gradient(&actor, &inputs, &mask, 2, old, advantage, 0.2, 0.13)
                            .unwrap();
                    let actual_loss = ppo_accumulate_gradient_trusted(
                        &actor,
                        &inputs,
                        &mask,
                        2,
                        old,
                        advantage,
                        0.2,
                        0.13,
                        &mut actor_sum,
                    )
                    .unwrap();
                    assert_eq!(actual_loss, loss);
                    for (total, value) in expected_actor.iter_mut().zip(gradient) {
                        *total += f64::from(value);
                    }
                    let (loss, gradient) =
                        value_loss_and_gradient(&critic, &inputs, advantage).unwrap();
                    assert_eq!(
                        value_accumulate_gradient_trusted(
                            &critic,
                            &inputs,
                            advantage,
                            &mut critic_sum
                        )
                        .unwrap(),
                        loss
                    );
                    for (total, value) in expected_critic.iter_mut().zip(gradient) {
                        *total += f64::from(value);
                    }
                }
                assert_eq!(actor_sum.sum(), expected_actor);
                assert_eq!(critic_sum.sum(), expected_critic);
            }
        }
    }

    #[test]
    fn accumulation_rejects_bad_samples_without_changing_totals() {
        let actor = policy(2, 3);
        let mut totals = GradientAccumulator::new(actor.parameters.len());
        ppo_accumulate_gradient_trusted(
            &actor,
            &[0.2, 0.4],
            &[true, false, true],
            2,
            -0.7,
            1.0,
            0.2,
            0.1,
            &mut totals,
        )
        .unwrap();
        let before = totals.sum().to_vec();
        for (inputs, mask, action, old, advantage, clip, entropy) in [
            (vec![0.1], vec![true, false, true], 2, -0.7, 1.0, 0.2, 0.1),
            (
                vec![f32::NAN, 0.1],
                vec![true, false, true],
                2,
                -0.7,
                1.0,
                0.2,
                0.1,
            ),
            (vec![0.2, 0.4], vec![true, true], 1, -0.7, 1.0, 0.2, 0.1),
            (
                vec![0.2, 0.4],
                vec![true, false, true],
                1,
                -0.7,
                1.0,
                0.2,
                0.1,
            ),
            (
                vec![0.2, 0.4],
                vec![true, false, true],
                2,
                f32::NAN,
                1.0,
                0.2,
                0.1,
            ),
            (
                vec![0.2, 0.4],
                vec![true, false, true],
                2,
                -0.7,
                f32::INFINITY,
                0.2,
                0.1,
            ),
            (
                vec![0.2, 0.4],
                vec![true, false, true],
                2,
                -0.7,
                1.0,
                -0.2,
                0.1,
            ),
            (
                vec![0.2, 0.4],
                vec![true, false, true],
                2,
                -0.7,
                1.0,
                0.2,
                -0.1,
            ),
        ] {
            assert!(
                ppo_accumulate_gradient_trusted(
                    &actor,
                    &inputs,
                    &mask,
                    action,
                    old,
                    advantage,
                    clip,
                    entropy,
                    &mut totals
                )
                .is_err()
            );
            assert_eq!(totals.sum(), before);
        }
        let critic = policy(2, 1);
        let mut totals = GradientAccumulator::new(critic.parameters.len());
        assert!(
            value_accumulate_gradient_trusted(&critic, &[0.2, 0.4], f32::NAN, &mut totals).is_err()
        );
        assert!(totals.sum().iter().all(|v| *v == 0.0));
    }

    #[test]
    fn precise_trusted_preserves_finite_tails_and_sample_validation() {
        for hidden in [0, 2] {
            let mut actor = policy(hidden, 3);
            if hidden == 0 {
                actor.parameters[0] = -200.0;
            }
            for (inputs, mask, action, old, advantage, clip, entropy) in [
                (
                    vec![0.2, 0.4],
                    vec![true, false, true],
                    0,
                    -200.0,
                    1.0,
                    0.2,
                    0.1,
                ),
                (
                    vec![0.2, 0.4],
                    vec![true, false, true],
                    1,
                    -0.7,
                    1.0,
                    0.2,
                    0.1,
                ),
                (
                    vec![f32::NAN, 0.4],
                    vec![true, false, true],
                    0,
                    -0.7,
                    1.0,
                    0.2,
                    0.1,
                ),
                (
                    vec![0.2, 0.4],
                    vec![true, false, true],
                    0,
                    -0.7,
                    1.0,
                    -0.2,
                    0.1,
                ),
            ] {
                assert_eq!(
                    ppo_loss_and_gradient_precise_trusted(
                        &actor, &inputs, &mask, action, old, advantage, clip, entropy
                    ),
                    ppo_loss_and_gradient_precise(
                        &actor, &inputs, &mask, action, old, advantage, clip, entropy
                    ),
                );
            }
        }
    }

    #[test]
    fn overflowing_sample_does_not_partially_accumulate_and_workspace_can_recover() {
        let mut critic = policy(0, 1);
        critic.parameters = vec![0.0, f32::MAX, 0.0];
        critic.validate().unwrap();
        let mut totals = GradientAccumulator::new(critic.parameters.len());
        value_accumulate_gradient_trusted(&critic, &[0.0, 0.0], 1.0, &mut totals).unwrap();
        let before = totals.sum().to_vec();
        let expected = value_loss_and_gradient(&critic, &[2.0, 0.0], 1.0).unwrap_err();
        assert_eq!(
            value_accumulate_gradient_trusted(&critic, &[2.0, 0.0], 1.0, &mut totals).unwrap_err(),
            expected
        );
        assert_eq!(totals.sum(), before);
        value_accumulate_gradient_trusted(&critic, &[0.0, 0.0], 1.0, &mut totals).unwrap();
        assert_eq!(totals.sum(), &[-2.0, 0.0, 0.0]);
    }
}
