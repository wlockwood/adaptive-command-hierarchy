//! Check greedy sandbox checkpoints against pinned, historical actor observations.
use ach_core::{CoreError, policy::DensePolicy};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Witness {
    inputs: Vec<f32>,
    mask: Vec<bool>,
    teacher_action: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeRetention {
    schema: String,
    feature_schema: String,
    witnesses: Vec<Witness>,
}

impl NativeRetention {
    pub fn parse(
        bytes: &[u8],
        feature_schema: &str,
        input_count: usize,
        action_count: usize,
    ) -> Result<Self, String> {
        let data: Self = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        if data.schema != "ach-native-policy-retention-v1"
            || data.feature_schema != feature_schema
            || !(1..=256).contains(&data.witnesses.len())
        {
            return Err("invalid native retention schema or witness count".into());
        }
        for witness in &data.witnesses {
            if witness.inputs.len() != input_count
                || !witness.inputs.iter().all(|value| value.is_finite())
                || witness.mask.len() != action_count
                || witness.mask.first() != Some(&true)
                || witness.mask.get(witness.teacher_action) != Some(&true)
                || witness.mask.iter().filter(|legal| **legal).count() < 2
            {
                return Err("invalid native retention observation or legal action".into());
            }
        }
        Ok(data)
    }

    pub fn count(&self) -> usize {
        self.witnesses.len()
    }

    pub fn accepts(
        &self,
        actor: &DensePolicy,
        logits: impl Fn(&DensePolicy, &[f32]) -> Result<Vec<f64>, CoreError>,
    ) -> Result<bool, String> {
        for witness in &self.witnesses {
            let values = logits(actor, &witness.inputs).map_err(|error| error.to_string())?;
            if values.len() != witness.mask.len() || !values.iter().all(|value| value.is_finite()) {
                return Err("invalid native retention logits".into());
            }
            let mut winner = 0;
            for (action, legal) in witness.mask.iter().enumerate().skip(1) {
                if *legal && values[action] > values[winner] {
                    winner = action;
                }
            }
            if winner != witness.teacher_action {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
