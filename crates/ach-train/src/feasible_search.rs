//! Deterministic antithetic proposals for opt-in feasible incumbent search.
use ach_core::{platoon_policy, policy::DensePolicy};
use minibar::learn::rng::Rng;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{MapAccess, Visitor},
};
use std::{collections::BTreeMap, fmt};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Adaptive,
    FixedCenter,
}

/// Actual standard deviations. Unlisted parameters use TrainingConfig::sigma.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeasibleSearchConfig {
    pub mode: SearchMode,
    /// Infeasible equal-key proposals only: prefer higher existing reward sum.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bootstrap_reward_tiebreak: bool,
    /// During bootstrap, adopt only proposals that preserve each reference
    /// row's losses and do not regress previously qualified goals.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bootstrap_preserve_reference: bool,
    /// Cycle these factors over global antithetic pair indices. Order and
    /// repeated entries intentionally determine the exploration allocation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pair_scale_multipliers: Option<Vec<f32>>,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "unique_scales"
    )]
    pub output_bias_sigma: BTreeMap<String, f32>,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "unique_scales"
    )]
    pub input_weight_sigma: BTreeMap<String, f32>,
}

fn unique_scales<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, f32>, D::Error> {
    struct Scales;
    impl<'de> Visitor<'de> for Scales {
        type Value = BTreeMap<String, f32>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("unique named parameter scales")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut result = BTreeMap::new();
            while let Some((key, value)) = map.next_entry::<String, f32>()? {
                if result.insert(key.clone(), value).is_some() {
                    return Err(serde::de::Error::custom(format!(
                        "duplicate parameter scale: {key}"
                    )));
                }
            }
            Ok(result)
        }
    }
    deserializer.deserialize_map(Scales)
}

impl FeasibleSearchConfig {
    pub fn validate(&self) -> Result<(), String> {
        if let Some(multipliers) = &self.pair_scale_multipliers
            && (multipliers.is_empty()
                || multipliers.len() > 256
                || multipliers
                    .iter()
                    .any(|factor| !factor.is_finite() || *factor <= 0.0))
        {
            return Err(
                "pair_scale_multipliers must contain 1..=256 finite positive factors".into(),
            );
        }
        for (name, sigma) in self
            .output_bias_sigma
            .iter()
            .chain(&self.input_weight_sigma)
        {
            if name.trim().is_empty() || !sigma.is_finite() || *sigma <= 0.0 {
                return Err(format!(
                    "parameter scale {name:?} must be finite and positive"
                ));
            }
        }
        for name in self.output_bias_sigma.keys() {
            if !platoon_policy::ACTION_NAMES.contains(&name.as_str()) {
                return Err(format!("unknown output bias action: {name}"));
            }
        }
        Ok(())
    }

    pub(crate) fn scales(&self, model: &DensePolicy, sigma: f32) -> Result<Vec<f32>, String> {
        self.validate()?;
        platoon_policy::validate_model(model).map_err(|e| e.to_string())?;
        if !sigma.is_finite() || sigma <= 0.0 {
            return Err("invalid base sigma".into());
        }
        let inputs = model.input_names.len();
        let mut scales = vec![sigma; model.parameters.len()];
        let rows = if model.hidden == 0 {
            model.action_names.len()
        } else {
            model.hidden
        };
        for (name, &value) in &self.input_weight_sigma {
            let index = model
                .input_names
                .iter()
                .position(|n| n == name)
                .ok_or_else(|| format!("unknown input weight name for model schema: {name}"))?;
            for row in 0..rows {
                scales[row * (inputs + 1) + 1 + index] = value;
            }
        }
        let (offset, stride) = if model.hidden == 0 {
            (0, inputs + 1)
        } else {
            (model.hidden * (inputs + 1), model.hidden + 1)
        };
        for (name, &value) in &self.output_bias_sigma {
            let index = model
                .action_names
                .iter()
                .position(|n| n == name)
                .ok_or_else(|| format!("unknown output bias action: {name}"))?;
            scales[offset + index * stride] = value;
        }
        Ok(scales)
    }
}

/// Sampling state is independent of Adam. A generation and pair select the full
/// Gaussian stream, so interrupted runs reproduce proposals exactly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SearchState {
    pub version: u32,
    pub generation: u64,
    pub center: Vec<f32>,
    pub adoptions: u64,
    pub feasible_proposals: u64,
    pub last_feasible_proposals: u64,
}
impl SearchState {
    pub fn new(model: &DensePolicy) -> Self {
        Self {
            version: 1,
            generation: 0,
            center: model.parameters.clone(),
            adoptions: 0,
            feasible_proposals: 0,
            last_feasible_proposals: 0,
        }
    }
    pub fn propose(
        &self,
        config: &FeasibleSearchConfig,
        model: &DensePolicy,
        sigma: f32,
        population: usize,
        seed: u64,
    ) -> Result<Vec<Vec<f32>>, String> {
        if self.version != 1
            || self.center.len() != model.parameters.len()
            || self.center.iter().any(|v| !v.is_finite())
            || population < 2
            || !population.is_multiple_of(2)
            || self.generation > u32::MAX as u64
        {
            return Err("invalid feasible search state or population".into());
        }
        let scales = config.scales(model, sigma)?;
        let mut candidates = Vec::with_capacity(population);
        for pair in 0..population / 2 {
            let mut rng = Rng::for_stream(
                seed ^ 0x4143_4853_4541_5243,
                (self.generation << 32) | pair as u64,
            );
            let mut noise: Vec<_> = scales.iter().map(|sd| sd * rng.gaussian()).collect();
            if let Some(multipliers) = &config.pair_scale_multipliers {
                let global_pair = self
                    .generation
                    .checked_mul((population / 2) as u64)
                    .and_then(|offset| offset.checked_add(pair as u64))
                    .ok_or("feasible search pair index overflow")?;
                let factor = multipliers[(global_pair % multipliers.len() as u64) as usize];
                for coordinate in &mut noise {
                    *coordinate *= factor;
                }
            }
            for sign in [1.0, -1.0] {
                let candidate: Vec<_> = self
                    .center
                    .iter()
                    .zip(&noise)
                    .map(|(t, e)| t + sign * e)
                    .collect();
                if candidate.iter().any(|v| !v.is_finite()) {
                    return Err("nonfinite feasible search proposal".into());
                }
                candidates.push(candidate);
            }
        }
        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::platoon_policy;

    #[test]
    fn multiscale_defaults_and_all_ones_preserve_proposal_bits() {
        let model = platoon_policy::new_model(8).unwrap();
        let config = FeasibleSearchConfig::default();
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("pair_scale_multipliers")
                .is_none()
        );
        let decoded: FeasibleSearchConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(decoded.pair_scale_multipliers, None);
        assert!(!decoded.bootstrap_preserve_reference);
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("bootstrap_preserve_reference")
                .is_none()
        );
        let guarded: FeasibleSearchConfig =
            serde_json::from_str(r#"{"bootstrap_preserve_reference":true}"#).unwrap();
        assert!(guarded.bootstrap_preserve_reference);
        let ones = FeasibleSearchConfig {
            pair_scale_multipliers: Some(vec![1.0, 1.0]),
            ..config.clone()
        };
        let mut state = SearchState::new(&model);
        state.center.fill(0.125);
        for generation in [0, 5] {
            state.generation = generation;
            let baseline = state.propose(&config, &model, 0.01, 16, 19).unwrap();
            let scaled = state.propose(&ones, &model, 0.01, 16, 19).unwrap();
            for pair in 0..8 {
                let mut rng =
                    Rng::for_stream(19 ^ 0x4143_4853_4541_5243, (generation << 32) | pair as u64);
                for coordinate in 0..model.parameters.len() {
                    let noise = 0.01 * rng.gaussian();
                    for (sign_index, sign) in [1.0, -1.0].into_iter().enumerate() {
                        let index = pair * 2 + sign_index;
                        let expected = 0.125 + sign * noise;
                        assert_eq!(baseline[index][coordinate].to_bits(), expected.to_bits());
                        assert_eq!(
                            scaled[index][coordinate].to_bits(),
                            baseline[index][coordinate].to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn multiscale_uses_global_pair_index_and_shared_antithetic_named_noise() {
        for hidden in [0, 8] {
            let model = platoon_policy::new_model_v2(hidden).unwrap();
            let base = FeasibleSearchConfig {
                output_bias_sigma: [("pincer".into(), 1.5)].into(),
                input_weight_sigma: [("mission_raid".into(), 0.1)].into(),
                ..Default::default()
            };
            let config = FeasibleSearchConfig {
                pair_scale_multipliers: Some(vec![1.0, 0.3, 0.1, 0.03]),
                ..base.clone()
            };
            for population in [2, 16] {
                let mut state = SearchState::new(&model);
                for generation in 0..4 {
                    state.generation = generation;
                    let baseline = state.propose(&base, &model, 0.01, population, 89).unwrap();
                    let proposals = state
                        .propose(&config, &model, 0.01, population, 89)
                        .unwrap();
                    let resumed: SearchState =
                        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
                    assert_eq!(
                        proposals,
                        resumed
                            .propose(&config, &model, 0.01, population, 89)
                            .unwrap()
                    );
                    let fixed = FeasibleSearchConfig {
                        mode: SearchMode::FixedCenter,
                        ..config.clone()
                    };
                    assert_eq!(
                        proposals,
                        state.propose(&fixed, &model, 0.01, population, 89).unwrap()
                    );
                    for candidate in 0..population {
                        let pair_index = generation as usize * (population / 2) + candidate / 2;
                        let multiplier =
                            config.pair_scale_multipliers.as_ref().unwrap()[pair_index % 4];
                        for coordinate in 0..model.parameters.len() {
                            assert_eq!(
                                proposals[candidate][coordinate].to_bits(),
                                (baseline[candidate][coordinate] * multiplier).to_bits()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn multiscale_rejects_invalid_schedules_without_reordering_duplicates() {
        for schedule in [
            vec![],
            vec![0.0],
            vec![-1.0],
            vec![f32::NAN],
            vec![f32::INFINITY],
            vec![1.0; 257],
        ] {
            let config = FeasibleSearchConfig {
                pair_scale_multipliers: Some(schedule),
                ..Default::default()
            };
            assert!(config.validate().is_err());
        }
        let config: FeasibleSearchConfig =
            serde_json::from_str(r#"{"pair_scale_multipliers":[0.1,1,0.1]}"#).unwrap();
        assert!(config.validate().is_ok());
        assert_eq!(config.pair_scale_multipliers, Some(vec![0.1, 1.0, 0.1]));
        let empty: FeasibleSearchConfig =
            serde_json::from_str(r#"{"pair_scale_multipliers":[]}"#).unwrap();
        assert!(empty.validate().is_err());
    }

    #[test]
    fn named_bias_scale_changes_only_the_requested_output_bias() {
        for hidden in [0, 8] {
            let model = platoon_policy::new_model(hidden).unwrap();
            let config = FeasibleSearchConfig {
                output_bias_sigma: [("pincer".into(), 1.5)].into(),
                ..Default::default()
            };
            let scales = config.scales(&model, 0.01).unwrap();
            let index = if hidden == 0 { 2 * 44 } else { 8 * 44 + 2 * 9 };
            assert_eq!(scales[index], 1.5);
            assert_eq!(scales.iter().filter(|&&s| s == 1.5).count(), 1);
            assert_eq!(
                scales.iter().filter(|&&s| s == 0.01).count(),
                scales.len() - 1
            );
            let state = SearchState::new(&model);
            let proposals = state.propose(&config, &model, 0.01, 8, 19).unwrap();
            let normal = state
                .propose(&FeasibleSearchConfig::default(), &model, 0.01, 8, 19)
                .unwrap();
            for (wide, narrow) in proposals.iter().zip(normal) {
                for i in 0..wide.len() {
                    if i == index {
                        assert!((wide[i] / narrow[i] - 150.0).abs() < 0.001);
                    } else {
                        assert_eq!(wide[i], narrow[i]);
                    }
                }
            }
        }
    }

    #[test]
    fn proposals_resume_exactly_and_fixed_center_keeps_the_initializer() {
        let model = platoon_policy::new_model(8).unwrap();
        let config = FeasibleSearchConfig::default();
        let mut state = SearchState::new(&model);
        let first = state.propose(&config, &model, 0.01, 4, 7).unwrap();
        assert_eq!(first, state.propose(&config, &model, 0.01, 4, 7).unwrap());
        state.generation += 1;
        state.center = first[0].clone();
        let resumed: SearchState =
            serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        assert_eq!(
            state.propose(&config, &model, 0.01, 4, 7).unwrap(),
            resumed.propose(&config, &model, 0.01, 4, 7).unwrap()
        );
        assert_ne!(first, resumed.propose(&config, &model, 0.01, 4, 7).unwrap());
        let fixed = FeasibleSearchConfig {
            mode: SearchMode::FixedCenter,
            ..config
        };
        assert_eq!(fixed.mode, SearchMode::FixedCenter);
        let frozen = SearchState::new(&model);
        assert_eq!(frozen.center, model.parameters);
    }

    #[test]
    fn malformed_named_scales_are_rejected() {
        for json in [
            r#"{"output_bias_sigma":{"pincer":1,"pincer":2}}"#,
            r#"{"output_bias_sigma":{"pincer":0}}"#,
            r#"{"output_bias_sigma":{"missing":1}}"#,
            r#"{"input_weight_sigma":{"mission_raid":1,"mission_raid":2}}"#,
        ] {
            let parsed = serde_json::from_str::<FeasibleSearchConfig>(json);
            assert!(parsed.is_err() || parsed.unwrap().validate().is_err());
        }
    }

    #[test]
    fn input_scales_follow_named_columns_in_both_architectures() {
        for hidden in [0, 8] {
            let model = platoon_policy::new_model(hidden).unwrap();
            let config = FeasibleSearchConfig {
                input_weight_sigma: [("mission_raid".into(), 0.1)].into(),
                ..Default::default()
            };
            let scales = config.scales(&model, 0.01).unwrap();
            let rows = if hidden == 0 { 4 } else { hidden };
            assert_eq!(scales.iter().filter(|&&s| s == 0.1).count(), rows);
            for row in 0..rows {
                assert_eq!(scales[row * 44 + 5], 0.1);
            }
            let bad = FeasibleSearchConfig {
                input_weight_sigma: [("missing".into(), 0.1)].into(),
                ..Default::default()
            };
            assert!(bad.scales(&model, 0.01).is_err());
        }
    }

    #[test]
    fn v2_explores_all_new_input_columns_without_widening_inherited_weights() {
        for hidden in [0, 8] {
            let model = platoon_policy::new_model_v2(hidden).unwrap();
            let config = FeasibleSearchConfig {
                input_weight_sigma: platoon_policy::EXTRA_INPUT_NAMES_V2
                    .iter()
                    .map(|name| ((*name).into(), 0.1))
                    .collect(),
                output_bias_sigma: [("pincer".into(), 1.5)].into(),
                ..Default::default()
            };
            let scales = config.scales(&model, 0.01).unwrap();
            let rows = if hidden == 0 {
                model.action_names.len()
            } else {
                hidden
            };
            let inputs = model.input_names.len();
            for row in 0..rows {
                for (column, name) in model.input_names.iter().enumerate() {
                    let expected = if config.input_weight_sigma.contains_key(name) {
                        0.1
                    } else {
                        0.01
                    };
                    assert_eq!(scales[row * (inputs + 1) + column + 1], expected);
                }
            }
            assert_eq!(scales.iter().filter(|&&sd| sd == 0.1).count(), rows * 21);
            assert_eq!(scales.iter().filter(|&&sd| sd == 1.5).count(), 1);
            let state = SearchState::new(&model);
            let fixed = FeasibleSearchConfig {
                mode: SearchMode::FixedCenter,
                ..config.clone()
            };
            assert_eq!(
                state.propose(&config, &model, 0.01, 4, 89).unwrap(),
                state.propose(&fixed, &model, 0.01, 4, 89).unwrap()
            );
            assert!(
                config
                    .scales(&platoon_policy::new_model(hidden).unwrap(), 0.01)
                    .is_err()
            );
        }
    }
}
