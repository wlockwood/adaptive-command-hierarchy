//! Small simulator-independent dense policies and JSON checkpoint primitives.
use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const POLICY_SCHEMA_VERSION: u32 = 1;
const MAX_INPUTS: usize = 256;
const MAX_ACTIONS: usize = 16;
const MAX_HIDDEN: usize = 256;
const MAX_PARAMETERS: usize = 65_536;

/// A dense tanh MLP with a stable flat parameter layout.
///
/// For `hidden == 0`, each output row is `[bias, input_0, ..., input_n]`.
/// Otherwise, hidden rows come first as `[bias, input_0, ..., input_n]`,
/// followed by output rows as `[bias, hidden_0, ..., hidden_n]`. Rows and
/// neurons are stored in order. Hidden activations use `tanh`; outputs are
/// unnormalized linear logits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DensePolicy {
    pub schema_version: u32,
    pub feature_schema: String,
    pub input_names: Vec<String>,
    pub action_names: Vec<String>,
    pub hidden: usize,
    pub parameters: Vec<f32>,
}

impl DensePolicy {
    pub fn zeroed(
        feature_schema: &str,
        input_names: Vec<String>,
        action_names: Vec<String>,
        hidden: usize,
    ) -> Result<Self, CoreError> {
        let policy = Self {
            schema_version: POLICY_SCHEMA_VERSION,
            feature_schema: feature_schema.to_owned(),
            input_names,
            action_names,
            hidden,
            parameters: Vec::new(),
        };
        let count = policy.expected_parameter_count()?;
        let mut policy = policy;
        policy.parameters.resize(count, 0.0);
        policy.validate()?;
        Ok(policy)
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version != POLICY_SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchema);
        }
        let count = self.expected_parameter_count()?;
        if self.parameters.len() != count || self.parameters.iter().any(|p| !p.is_finite()) {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }

    /// Returns one linear logit per action in `action_names` order.
    pub fn logits(&self, inputs: &[f32]) -> Result<Vec<f32>, CoreError> {
        self.validate()?;
        if inputs.len() != self.input_names.len() || inputs.iter().any(|x| !x.is_finite()) {
            return Err(CoreError::InvalidInput);
        }

        let mut offset = 0;
        let mut hidden_values = Vec::with_capacity(self.hidden);
        for _ in 0..self.hidden {
            let mut value = self.parameters[offset];
            offset += 1;
            for input in inputs {
                value += self.parameters[offset] * input;
                offset += 1;
            }
            if !value.is_finite() {
                return Err(CoreError::InvalidInput);
            }
            hidden_values.push(value.tanh());
        }

        let sources: &[f32] = if self.hidden == 0 {
            inputs
        } else {
            &hidden_values
        };
        let mut logits = Vec::with_capacity(self.action_names.len());
        for _ in &self.action_names {
            let mut value = self.parameters[offset];
            offset += 1;
            for source in sources {
                value += self.parameters[offset] * source;
                offset += 1;
            }
            if !value.is_finite() {
                return Err(CoreError::InvalidInput);
            }
            logits.push(value);
        }
        Ok(logits)
    }

    /// Chooses the highest-logit enabled action; equal logits keep the first.
    pub fn choose(&self, inputs: &[f32], mask: &[bool]) -> Result<usize, CoreError> {
        if mask.len() != self.action_names.len() || !mask.iter().any(|enabled| *enabled) {
            return Err(CoreError::InvalidInput);
        }
        let logits = self.logits(inputs)?;
        let mut best: Option<usize> = None;
        for (index, (logit, enabled)) in logits.iter().zip(mask).enumerate() {
            if *enabled && best.is_none_or(|current| *logit > logits[current]) {
                best = Some(index);
            }
        }
        best.ok_or(CoreError::InvalidInput)
    }

    pub fn to_json(&self) -> Result<String, CoreError> {
        self.validate()?;
        serde_json::to_string(self).map_err(|_| CoreError::InvalidInput)
    }

    /// Parses and validates a checkpoint before returning it.
    pub fn from_json(json: &str) -> Result<Self, CoreError> {
        let policy: Self = serde_json::from_str(json).map_err(|_| CoreError::InvalidInput)?;
        policy.validate()?;
        Ok(policy)
    }

    fn expected_parameter_count(&self) -> Result<usize, CoreError> {
        if self.feature_schema.trim().is_empty()
            || self.input_names.is_empty()
            || self.input_names.len() > MAX_INPUTS
            || self.action_names.is_empty()
            || self.action_names.len() > MAX_ACTIONS
            || self.hidden > MAX_HIDDEN
            || !unique_nonempty(&self.input_names)
            || !unique_nonempty(&self.action_names)
        {
            return Err(CoreError::InvalidInput);
        }

        let inputs = self.input_names.len();
        let actions = self.action_names.len();
        let count = if self.hidden == 0 {
            actions.checked_mul(inputs + 1)
        } else {
            self.hidden
                .checked_mul(inputs + 1)
                .and_then(|hidden| actions.checked_mul(self.hidden + 1)?.checked_add(hidden))
        }
        .ok_or(CoreError::InvalidInput)?;
        if count > MAX_PARAMETERS {
            return Err(CoreError::InvalidInput);
        }
        Ok(count)
    }
}

fn unique_nonempty(names: &[String]) -> bool {
    let mut unique = BTreeSet::new();
    names
        .iter()
        .all(|name| !name.trim().is_empty() && unique.insert(name))
}
