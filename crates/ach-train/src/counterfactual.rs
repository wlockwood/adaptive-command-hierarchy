//! Exact 4-arm counterfactual macro-plan collection, training, and offline evaluation.
use crate::atomic_publication;
use crate::gradient::{Adam, CounterfactualLoss, counterfactual_loss_and_gradient_with_dropout};
use crate::reward::{self, RewardProfile, SuccessClock};
use ach_core::{MissionKind, PlatoonPolicy, platoon_policy, policy::DensePolicy};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

pub const DATASET_SCHEMA_VERSION: u32 = 1;
pub const SCENARIO_IDENTITY_VERSION: u32 = 2;

pub const CONSTANT_PLANS: [(&str, PlatoonPolicy); 4] = [
    ("direct", PlatoonPolicy::Direct),
    ("screen", PlatoonPolicy::Screen),
    ("pincer", PlatoonPolicy::Pincer),
    ("regroup", PlatoonPolicy::Regroup),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArmOutcome {
    pub score: f64,
    pub goal_win: bool,
    pub referee_success: bool,
    pub ticks: u64,
    pub surviving_units: usize,
    pub losses: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_combat_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health_weighted_combat_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reinforcement_loss_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noncombat_loss_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_health_fraction: Option<f32>,
}

/// Development-panel feasibility is a research selection check, not promotion.
/// The latter requires independently collected mission-effect evidence that this
/// collector cannot yet produce.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SelectionGate {
    pub contract: String,
    pub baseline: String,
    pub baseline_fallbacks: usize,
    pub feasible: bool,
    pub promotion_qualified: bool,
    pub reasons: Vec<String>,
}

/// Compare the selected actions to pincer (first legal action when masked),
/// paired on every row. All populated mission/terrain slices must retain
/// objective success, survival and asset/readiness metrics. Per-battle tail
/// guards additionally reject newly catastrophic losses (75% of starting
/// roster count or initial health-weighted value plus reinforcement losses),
/// a failed mission with at least 50% losses on either measure, destruction of a
/// protected asset, or any increase in noncombat loss value. These conservative
/// thresholds are selection policy, not an estimate of tactical sufficiency.
/// Unknown evidence rejects the candidate; no outcome from a different scenario
/// is substituted.
pub fn assess_selection_gate(
    rows: &[CounterfactualRow],
    actions: &[usize],
) -> Result<SelectionGate, String> {
    if rows.is_empty() || rows.len() != actions.len() {
        return Err("selection gate requires one action per nonempty row".into());
    }
    #[derive(Default)]
    struct Totals {
        wins: i64,
        referee: i64,
        losses: i128,
        combat: f64,
        reinforcement: f64,
        noncombat: f64,
        asset: f64,
    }
    let mut buckets: BTreeMap<String, Totals> = BTreeMap::new();
    let mut reasons = Vec::new();
    let mut fallbacks = 0;
    for (row, &action) in rows.iter().zip(actions) {
        if action >= 4 || !row.mask[action] {
            return Err(format!("invalid selected action on {}", row.file));
        }
        let baseline = if row.mask[2] {
            2
        } else {
            fallbacks += 1;
            row.mask
                .iter()
                .position(|&x| x)
                .ok_or("empty action mask")?
        };
        let selected = row.arms[action]
            .as_ref()
            .ok_or("missing selected outcome")?;
        let reference = row.arms[baseline]
            .as_ref()
            .ok_or("missing baseline outcome")?;
        let (Some(si), Some(bi), Some(sc), Some(bc), Some(sr), Some(br), Some(sn), Some(bn)) = (
            selected.initial_combat_value,
            reference.initial_combat_value,
            selected.health_weighted_combat_value,
            reference.health_weighted_combat_value,
            selected.reinforcement_loss_value,
            reference.reinforcement_loss_value,
            selected.noncombat_loss_value,
            reference.noncombat_loss_value,
        ) else {
            reasons.push(format!(
                "{}: missing readiness or noncombat evidence",
                row.file
            ));
            continue;
        };
        if [si, bi, sc, bc, sr, br, sn, bn]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.0)
            || si <= 0.0
            || bi <= 0.0
            || (si - bi).abs() > 1e-9 * si.max(bi).max(1.0)
            || sc > si + 1e-9 * si.max(1.0)
            || bc > bi + 1e-9 * bi.max(1.0)
        {
            reasons.push(format!(
                "{}: invalid readiness or noncombat evidence",
                row.file
            ));
            continue;
        }
        if row.initial_combat == 0 {
            reasons.push(format!("{}: missing initial combat roster", row.file));
            continue;
        }
        let selected_loss = selected.losses as u128;
        let reference_loss = reference.losses as u128;
        let initial = row.initial_combat as u128;
        let selected_value_loss = (si - sc).max(0.0) + sr;
        let reference_value_loss = (bi - bc).max(0.0) + br;
        if selected_value_loss >= 0.75 * si && selected_value_loss > reference_value_loss + 1e-9 {
            reasons.push(format!(
                "{}: catastrophic health-weighted combat value loss versus baseline",
                row.file
            ));
        }
        if !selected.referee_success
            && reference.referee_success
            && selected_value_loss >= 0.5 * si
            && selected_value_loss > reference_value_loss + 1e-9
        {
            reasons.push(format!(
                "{}: failed mission with severe combat value loss versus baseline",
                row.file
            ));
        }
        if selected_loss * 4 >= initial * 3 && selected_loss > reference_loss {
            reasons.push(format!(
                "{}: catastrophic combat losses versus baseline",
                row.file
            ));
        }
        if !selected.referee_success
            && reference.referee_success
            && selected_loss * 2 >= initial
            && selected_loss > reference_loss
        {
            reasons.push(format!(
                "{}: failed mission with severe combat losses versus baseline",
                row.file
            ));
        }
        if sn > bn + 1e-9 {
            reasons.push(format!(
                "{}: noncombat loss value worsened versus baseline",
                row.file
            ));
        }
        let asset = match (
            selected.protected_health_fraction,
            reference.protected_health_fraction,
        ) {
            (None, None) if row.mission != "defend" => 0.0,
            (Some(a), Some(b))
                if a.is_finite()
                    && b.is_finite()
                    && (0.0..=1.0).contains(&a)
                    && (0.0..=1.0).contains(&b) =>
            {
                if a == 0.0 && b > 0.0 {
                    reasons.push(format!(
                        "{}: protected asset destroyed versus baseline",
                        row.file
                    ));
                }
                f64::from(a) - f64::from(b)
            }
            _ => {
                reasons.push(format!(
                    "{}: missing or invalid protected asset evidence",
                    row.file
                ));
                continue;
            }
        };
        for key in [
            "overall".to_string(),
            format!("mission:{}", row.mission),
            format!("terrain:{}", row.terrain),
            format!("mission-terrain:{}/{}", row.mission, row.terrain),
        ] {
            let t = buckets.entry(key).or_default();
            t.wins += i64::from(selected.goal_win) - i64::from(reference.goal_win);
            t.referee += i64::from(selected.referee_success) - i64::from(reference.referee_success);
            t.losses += selected.losses as i128 - reference.losses as i128;
            t.combat += sc - bc;
            t.reinforcement += sr - br;
            t.noncombat += sn - bn;
            t.asset += asset;
        }
    }
    for (key, t) in buckets {
        if t.wins < 0
            || t.referee < 0
            || t.losses > 0
            || t.combat < -1e-9
            || t.reinforcement > 1e-9
            || t.noncombat > 1e-9
            || t.asset < -1e-9
        {
            reasons.push(format!(
                "{key}: outcome or readiness regressed versus baseline"
            ));
        }
    }
    Ok(SelectionGate {
        contract: "ach-counterfactual-selection-v4".into(),
        baseline: "pincer_or_first_legal".into(),
        baseline_fallbacks: fallbacks,
        feasible: reasons.is_empty(),
        promotion_qualified: false,
        reasons,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CounterfactualRow {
    /// SHA-256 of the effective scenario and its external inputs, including seed.
    /// Absent in historical datasets, which remain readable but cannot establish
    /// split independence for a new fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scenario_identity_version: Option<u32>,
    pub file: String,
    pub name: String,
    pub seed: u64,
    pub mission: String,
    pub terrain: String,
    pub terrain_map_name: Option<String>,
    pub initial_combat: usize,
    pub decision_tick: u64,
    pub inputs: Vec<f32>,
    pub mask: [bool; 4],
    pub teacher_action: usize,
    pub arms: [Option<ArmOutcome>; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordinated: Option<ArmOutcome>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CounterfactualDataset {
    pub schema_version: u32,
    pub scenarios_dir: String,
    pub prefix: String,
    pub side: usize,
    pub reward_profile: RewardProfile,
    pub feature_schema: String,
    pub input_names: Vec<String>,
    pub action_names: Vec<String>,
    pub rows: Vec<CounterfactualRow>,
}

#[derive(Clone, Debug)]
pub struct CollectConfig {
    pub scenarios_dir: PathBuf,
    pub prefix: String,
    pub seeds: Option<Vec<u64>>,
    pub workers: usize,
    pub side: usize,
    pub reward_profile: RewardProfile,
    pub feature_schema: String,
    pub include_coordinated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeatureScaler {
    pub mean: Vec<f64>,
    pub std: Vec<f64>,
    pub active: Vec<bool>,
}

impl FeatureScaler {
    pub fn fit(rows: &[CounterfactualRow], dim: usize) -> Result<Self, String> {
        if rows.is_empty() {
            return Err("cannot fit feature scaler on empty dataset".into());
        }
        if dim == 0 {
            return Err("feature dimension must be non-zero".into());
        }
        let mut sum = vec![0.0_f64; dim];
        for row in rows {
            if row.inputs.len() != dim || row.inputs.iter().any(|v| !v.is_finite()) {
                return Err(format!(
                    "row {} has invalid input length or non-finite value",
                    row.file
                ));
            }
            for (j, &val) in row.inputs.iter().enumerate() {
                sum[j] += f64::from(val);
            }
        }
        let n = rows.len() as f64;
        let mean: Vec<f64> = sum.into_iter().map(|s| s / n).collect();
        let mut var_sum = vec![0.0_f64; dim];
        for row in rows {
            for (j, &val) in row.inputs.iter().enumerate() {
                let d = f64::from(val) - mean[j];
                var_sum[j] += d * d;
            }
        }
        let mut std = vec![1.0_f64; dim];
        let mut active = vec![false; dim];
        for j in 0..dim {
            let s = (var_sum[j] / n).max(0.0).sqrt();
            if s >= 1.0e-4 {
                std[j] = s;
                active[j] = true;
            }
        }
        Ok(Self { mean, std, active })
    }

    pub fn active_count(&self) -> usize {
        self.active.iter().filter(|&&a| a).count()
    }

    pub fn transform(&self, raw: &[f32]) -> Result<Vec<f32>, String> {
        if raw.len() != self.mean.len() || raw.iter().any(|v| !v.is_finite()) {
            return Err("raw feature vector length mismatch or non-finite value".into());
        }
        Ok(raw
            .iter()
            .enumerate()
            .map(|(j, &v)| {
                if self.active[j] {
                    ((f64::from(v) - self.mean[j]) / self.std[j]) as f32
                } else {
                    0.0
                }
            })
            .collect())
    }
}

/// Absorb standardized input affine scaling directly into a DensePolicy's first layer
/// so runtime inference works identically on raw snapshot features.
pub fn fold_scaler_into_policy(
    model: &DensePolicy,
    scaler: &FeatureScaler,
) -> Result<DensePolicy, String> {
    model
        .validate()
        .map_err(|e| format!("invalid policy for scaler folding: {e}"))?;
    let dim = model.input_names.len();
    if scaler.mean.len() != dim || scaler.std.len() != dim || scaler.active.len() != dim {
        return Err("scaler dimension does not match policy input count".into());
    }
    let mut folded = model.clone();
    let rows = if model.hidden == 0 {
        model.action_names.len()
    } else {
        model.hidden
    };
    let stride = dim + 1;
    for row in 0..rows {
        let start = row * stride;
        let mut bias = f64::from(model.parameters[start]);
        for j in 0..dim {
            let w = f64::from(model.parameters[start + 1 + j]);
            if scaler.active[j] {
                let s = scaler.std[j];
                bias -= w * scaler.mean[j] / s;
                folded.parameters[start + 1 + j] = (w / s) as f32;
            } else {
                folded.parameters[start + 1 + j] = 0.0;
            }
        }
        if !bias.is_finite() {
            return Err("folded bias became non-finite".into());
        }
        folded.parameters[start] = bias as f32;
    }
    folded
        .validate()
        .map_err(|e| format!("folded policy invalid: {e}"))?;
    Ok(folded)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PolicyAggregate {
    pub mean_score: f64,
    pub win_rate: f64,
    pub referee_success_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstantStrategySummary {
    pub plan: String,
    pub mean_score: f64,
    pub win_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerMissionConstantSummary {
    pub per_mission_plan: BTreeMap<String, String>,
    pub mean_score: f64,
    pub win_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OracleSummary {
    pub mean_score: f64,
    pub win_rate: f64,
    pub score_gain_over_best_global: f64,
    pub win_rate_gain_over_best_global: f64,
    pub score_gain_over_best_per_mission: f64,
    pub win_rate_gain_over_best_per_mission: f64,
    pub plan_counts: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BucketSummary {
    pub count: usize,
    pub policies: BTreeMap<String, PolicyAggregate>,
    #[serde(default)]
    pub constant_availability: BTreeMap<String, ConstantAvailability>,
    pub best_global_constant: ConstantStrategySummary,
    pub best_per_mission_constant: PerMissionConstantSummary,
    pub oracle_by_win_then_score: OracleSummary,
    pub oracle_by_score: OracleSummary,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConstantAvailability {
    pub available: usize,
    pub fallback: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DatasetEvalSummary {
    pub overall: BucketSummary,
    pub by_mission: BTreeMap<String, BucketSummary>,
    pub by_terrain: BTreeMap<String, BucketSummary>,
    pub by_mission_terrain: BTreeMap<String, BucketSummary>,
    pub action_counts: [usize; 4],
    pub gain_over_best_global_win_rate: f64,
    pub gain_over_best_global_score: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FitConfig {
    pub hidden: usize,
    pub loss: CounterfactualLoss,
    pub learning_rate: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_rate_final: Option<f32>,
    pub weight_decay: f32,
    pub dropout: f32,
    pub epochs: usize,
    pub batch_size: usize,
    pub restarts: usize,
    pub seed: u64,
    pub reward_scale: f64,
}

impl Default for FitConfig {
    fn default() -> Self {
        Self {
            hidden: 16,
            loss: CounterfactualLoss::Hybrid {
                entropy_coeff: 0.005,
            },
            learning_rate: 0.01,
            learning_rate_final: None,
            weight_decay: 0.01,
            dropout: 0.1,
            epochs: 150,
            batch_size: 64,
            restarts: 5,
            seed: 1,
            reward_scale: 1000.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EpochRecord {
    pub epoch: usize,
    pub lr: f32,
    pub train_loss: f64,
    pub dev_mean_score: f64,
    pub dev_win_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RestartSummary {
    pub restart: usize,
    pub best_epoch: usize,
    pub best_train_loss: f64,
    pub best_dev_mean_score: f64,
    pub best_dev_win_rate: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FitResult {
    pub config: FitConfig,
    pub scaler: FeatureScaler,
    pub policy: DensePolicy,
    pub best_restart: usize,
    pub best_epoch: usize,
    pub train: DatasetEvalSummary,
    pub dev: DatasetEvalSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<DatasetEvalSummary>,
    pub restarts: Vec<RestartSummary>,
    pub best_restart_history: Vec<EpochRecord>,
    pub selection_gate: SelectionGate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepConfig {
    pub hiddens: Vec<usize>,
    pub weight_decays: Vec<f32>,
    pub losses: Vec<CounterfactualLoss>,
    pub dropouts: Vec<f32>,
    pub learning_rate: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learning_rate_final: Option<f32>,
    pub epochs: usize,
    pub batch_size: usize,
    pub restarts: usize,
    pub seed: u64,
    pub reward_scale: f64,
    pub workers: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepCandidateSummary {
    pub candidate_index: usize,
    pub config: FitConfig,
    pub active_features: usize,
    pub best_restart: usize,
    pub best_epoch: usize,
    pub train_win_rate: f64,
    pub train_mean_score: f64,
    pub dev_win_rate: f64,
    pub dev_mean_score: f64,
    pub dev_gain_over_best_global_win_rate: f64,
    pub dev_gain_over_best_global_score: f64,
    pub dev_action_counts: [usize; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SweepResult {
    pub winner_index: usize,
    pub winner: FitResult,
    pub candidates: Vec<SweepCandidateSummary>,
}

pub fn normalize_feature_schema(raw: &str) -> Result<&'static str, String> {
    match raw {
        "v1" | platoon_policy::FEATURE_SCHEMA => Ok(platoon_policy::FEATURE_SCHEMA),
        "v2" | platoon_policy::FEATURE_SCHEMA_V2 => Ok(platoon_policy::FEATURE_SCHEMA_V2),
        "v3" | platoon_policy::FEATURE_SCHEMA_V3 => Ok(platoon_policy::FEATURE_SCHEMA_V3),
        "v4" | platoon_policy::FEATURE_SCHEMA_V4 => Ok(platoon_policy::FEATURE_SCHEMA_V4),
        other => Err(format!("unsupported feature_schema {other:?}")),
    }
}

pub fn new_template_model(schema: &str, hidden: usize) -> Result<DensePolicy, String> {
    match normalize_feature_schema(schema)? {
        platoon_policy::FEATURE_SCHEMA => platoon_policy::new_model(hidden),
        platoon_policy::FEATURE_SCHEMA_V2 => platoon_policy::new_model_v2(hidden),
        platoon_policy::FEATURE_SCHEMA_V3 => platoon_policy::new_model_v3(hidden),
        platoon_policy::FEATURE_SCHEMA_V4 => platoon_policy::new_model_v4(hidden),
        _ => unreachable!("normalized schema"),
    }
    .map_err(|e| e.to_string())
}

pub fn load_dataset(path: &Path) -> Result<CounterfactualDataset, String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("read counterfactual dataset {}: {e}", path.display()))?;
    let ds: CounterfactualDataset = serde_json::from_str(&raw)
        .map_err(|e| format!("parse counterfactual dataset {}: {e}", path.display()))?;
    validate_dataset(&ds)?;
    Ok(ds)
}

pub fn save_dataset(path: &Path, dataset: &CounterfactualDataset) -> Result<(), String> {
    if path.exists() {
        return Err(format!("refusing to overwrite existing {}", path.display()));
    }
    validate_dataset(dataset)?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(dataset)
        .map_err(|e| format!("serialize counterfactual dataset: {e}"))?;
    atomic_publication::write(path, &bytes)
}

pub fn validate_dataset(ds: &CounterfactualDataset) -> Result<(), String> {
    if ds.schema_version != DATASET_SCHEMA_VERSION {
        return Err(format!(
            "unsupported counterfactual dataset schema {}",
            ds.schema_version
        ));
    }
    if ds.input_names.is_empty() || ds.action_names.len() != 4 {
        return Err("dataset must have non-empty inputs and 4 actions".into());
    }
    if ds.rows.is_empty() {
        return Err("dataset contains zero rows".into());
    }
    for (idx, row) in ds.rows.iter().enumerate() {
        if row.inputs.len() != ds.input_names.len() || row.inputs.iter().any(|v| !v.is_finite()) {
            return Err(format!("row {idx} ({}) has invalid input vector", row.file));
        }
        if !row.mask.iter().any(|&m| m) {
            return Err(format!("row {idx} ({}) has empty action mask", row.file));
        }
        for a in 0..4 {
            if row.mask[a] && row.arms[a].is_none() {
                return Err(format!(
                    "row {idx} ({}) missing outcome for legal arm {}",
                    row.file, CONSTANT_PLANS[a].0
                ));
            }
            if let Some(arm) = &row.arms[a]
                && !arm.score.is_finite()
            {
                return Err(format!(
                    "row {idx} ({}) has non-finite score on arm {}",
                    row.file, CONSTANT_PLANS[a].0
                ));
            }
        }
    }
    Ok(())
}

pub fn ensure_compatible_datasets(datasets: &[&CounterfactualDataset]) -> Result<(), String> {
    let Some(first) = datasets.first() else {
        return Err("at least one dataset is required".into());
    };
    validate_dataset(first)?;
    for ds in &datasets[1..] {
        validate_dataset(ds)?;
        if ds.feature_schema != first.feature_schema
            || ds.side != first.side
            || ds.input_names != first.input_names
            || ds.action_names != first.action_names
            || ds.reward_profile != first.reward_profile
        {
            return Err(format!(
                "dataset schema/reward mismatch: expected ({}, {} inputs, {:?}) got ({}, {} inputs, {:?})",
                first.feature_schema,
                first.input_names.len(),
                first.reward_profile,
                ds.feature_schema,
                ds.input_names.len(),
                ds.reward_profile,
            ));
        }
    }
    Ok(())
}

/// Enforce independent scenario identities across all shards and splits.
/// Historical rows lacking identities can still be loaded and evaluated, but
/// cannot be silently treated as independent evidence for a new model.
fn ensure_disjoint_datasets(datasets: &[&CounterfactualDataset]) -> Result<(), String> {
    let mut seen = BTreeMap::new();
    for (dataset_index, dataset) in datasets.iter().enumerate() {
        for row in &dataset.rows {
            let id = row.scenario_identity.as_deref().ok_or_else(|| format!(
                "scenario identity missing for {}; historical dataset is readable but split independence is unverified", row.file
            ))?;
            if row.scenario_identity_version != Some(SCENARIO_IDENTITY_VERSION) {
                return Err(format!(
                    "scenario identity version for {} is missing or obsolete; recollect to verify split independence",
                    row.file
                ));
            }
            if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("invalid scenario identity for {}", row.file));
            }
            if let Some((previous, file)) =
                seen.insert(id.to_ascii_lowercase(), (dataset_index, &row.file))
            {
                return Err(format!(
                    "duplicate or overlapping scenario {} (dataset {previous}) and {} (dataset {dataset_index})",
                    file, row.file
                ));
            }
        }
    }
    Ok(())
}

fn mission_label(mission: MissionKind) -> &'static str {
    match mission {
        MissionKind::Hold => "hold",
        MissionKind::Withdraw => "withdraw",
        MissionKind::Delay => "delay",
        MissionKind::Defend => "defend",
        MissionKind::Raid => "raid",
    }
}

fn resolve_rel(path: &mut PathBuf, base: &Path) {
    if path.is_relative() {
        *path = base.join(&*path);
    }
}

fn load_episode_config(path: &Path) -> Result<EpisodeConfig, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut cfg: EpisodeConfig =
        serde_json::from_str(&raw).map_err(|e| format!("parse {}: {e}", path.display()))?;
    if let Some(parent) = path.parent() {
        if let Some(p) = cfg.map_path.as_mut() {
            resolve_rel(p, parent);
        }
        if let Some(p) = cfg.catalog_path.as_mut() {
            resolve_rel(p, parent);
        }
        for refuge in cfg.armed_refuge.iter_mut().flatten() {
            resolve_rel(&mut refuge.definition_table_path, parent);
        }
    }
    Ok(cfg)
}

fn scenario_identity(cfg: &EpisodeConfig, side: usize) -> Result<String, String> {
    // Replace location-dependent paths by their exact contents. Exclude the
    // display name, so copying or renaming a battle does not conceal overlap.
    let mut canonical = cfg.clone();
    canonical.name.clear();
    canonical.replay_full_rate = false;
    let bot = canonical
        .bots
        .get_mut(side)
        .ok_or("invalid identity side")?;
    bot.platoon_policy = PlatoonPolicy::Direct;
    bot.platoon_model = None;
    bot.policy_decision_interval = None;
    bot.policy_sampling = None;
    bot.policy_teacher_rollout = false;
    bot.policy_trace = false;
    let pin = |path: &mut PathBuf| -> Result<(), String> {
        let bytes =
            fs::read(&*path).map_err(|e| format!("read scenario input {}: {e}", path.display()))?;
        *path = PathBuf::from(format!("sha256:{}", crate::sha256(&bytes)));
        Ok(())
    };
    for path in [&mut canonical.map_path, &mut canonical.catalog_path]
        .into_iter()
        .flatten()
    {
        pin(path)?;
    }
    for refuge in canonical.armed_refuge.iter_mut().flatten() {
        pin(&mut refuge.definition_table_path)?;
    }
    let bytes =
        serde_json::to_vec(&canonical).map_err(|e| format!("serialize scenario identity: {e}"))?;
    Ok(crate::sha256(&bytes))
}

fn classify_terrain(cfg: &EpisodeConfig) -> (String, Option<String>) {
    let Some(map_path) = cfg.map_path.as_ref() else {
        return ("flat".into(), Some("default-flat".into()));
    };
    let Ok(raw) = fs::read_to_string(map_path) else {
        return ("unknown".into(), None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return ("unknown".into(), None);
    };
    let map_name = value
        .get("map_name")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(name) = map_name.as_deref() {
        let lower = name.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("ach authored terrain library:") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return (trimmed.to_string(), map_name);
            }
        }
        if lower.contains("ridge") {
            return ("ridge".into(), map_name);
        }
        if lower.contains("flat") {
            return ("flat".into(), map_name);
        }
    }
    if let Some(values) = value
        .get("heights")
        .and_then(|h| h.get("values"))
        .and_then(|v| v.as_array())
    {
        let mut min_h = f64::INFINITY;
        let mut max_h = f64::NEG_INFINITY;
        for h in values.iter().filter_map(|v| v.as_f64()) {
            min_h = min_h.min(h);
            max_h = max_h.max(h);
        }
        if min_h.is_finite() && max_h.is_finite() {
            let label = if (max_h - min_h).abs() > 1e-3 {
                "ridge"
            } else {
                "flat"
            };
            return (label.into(), map_name);
        }
    }
    ("unknown".into(), map_name)
}

fn collect_scenario_files(dir: &Path, prefix: &str) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry {}: {e}", dir.display()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with(prefix)
            && name.ends_with(".json")
            && !name.ends_with("-map.json")
            && !name.ends_with("-catalog.json")
            && !name.ends_with("-definition-table.json")
        {
            files.push(path);
        }
    }
    files.sort();
    if files.is_empty() {
        return Err(format!(
            "no scenario files matching '{prefix}*.json' in {}",
            dir.display()
        ));
    }
    Ok(files)
}

fn evaluate_arm(
    prepared: &PreparedEpisode,
    base_config: &EpisodeConfig,
    side: usize,
    reward_profile: RewardProfile,
    initial_combat: usize,
    policy: PlatoonPolicy,
) -> Result<ArmOutcome, String> {
    let mut cfg = base_config.clone();
    let bot = &mut cfg.bots[side];
    bot.platoon_policy = policy;
    bot.platoon_model = None;
    bot.policy_decision_interval = None;
    bot.policy_sampling = None;
    bot.policy_teacher_rollout = false;
    bot.policy_trace = false;
    let deadline = bot.deadline.0;
    let expires = bot.expires.0;
    let mission = bot.mission;

    let metrics = prepared
        .run_metrics(&cfg)
        .map_err(|e| format!("run_metrics {} ({policy:?}): {e}", cfg.name))?;
    let outcome = metrics
        .summary
        .outcomes
        .iter()
        .find(|o| o.side as usize == side)
        .ok_or_else(|| format!("missing side {side} outcome in {}", cfg.name))?;
    let clock = SuccessClock {
        success_tick: metrics.objective_success_ticks[side],
        issue_tick: reward::ISSUE_TICK,
        deadline,
        expires,
        episode_ticks: metrics.summary.ticks,
    };
    let score = checked_outcome_score(
        reward_profile,
        outcome,
        mission,
        initial_combat,
        metrics
            .summary
            .actions_for_reward(side, reward_profile.uses_side_action_count())
            .ok_or_else(|| {
                format!(
                    "missing per-side action count for side {side} in {}",
                    cfg.name
                )
            })?,
        Some(&clock),
    )
    .map_err(|e| format!("{e} in {} ({policy:?})", cfg.name))?;
    let goal_win = reward::goal_qualified_for(reward_profile, outcome, mission, initial_combat);
    Ok(ArmOutcome {
        score,
        goal_win,
        referee_success: outcome.success,
        ticks: metrics.summary.ticks,
        surviving_units: outcome.surviving_units,
        losses: outcome.losses,
        initial_combat_value: outcome
            .combat_value
            .as_ref()
            .map(|v| v.initial.metal + v.initial.energy / 60.0),
        health_weighted_combat_value: outcome
            .combat_readiness
            .as_ref()
            .and_then(|r| r.initial_combat_health_weighted_surviving.as_ref())
            .map(|v| v.metal + v.energy / 60.0),
        reinforcement_loss_value: outcome
            .combat_readiness
            .as_ref()
            .and_then(|r| r.reinforcement_combat_lost.as_ref())
            .map(|v| v.metal + v.energy / 60.0),
        noncombat_loss_value: outcome
            .combat_readiness
            .as_ref()
            .map(|r| r.noncombat_lost.metal + r.noncombat_lost.energy / 60.0),
        protected_health_fraction: outcome.protected_target_health_fraction,
    })
}

fn checked_outcome_score(
    profile: RewardProfile,
    outcome: &ach_minibar::SideOutcome,
    mission: MissionKind,
    initial_combat: usize,
    actions: usize,
    clock: Option<&SuccessClock>,
) -> Result<f64, String> {
    if profile.uses_resource_value() && !reward::resource_accounting_valid_for(profile, outcome) {
        return Err("invalid resource accounting".into());
    }
    let score =
        reward::score_components(profile, outcome, mission, initial_combat, actions, clock).total;
    if !score.is_finite() {
        return Err("non-finite score".into());
    }
    Ok(score)
}

#[cfg(test)]
mod checked_outcome_tests {
    use super::*;
    use ach_core::MissionStatus;
    use ach_minibar::{CombatValueOutcome, ResourceTotals, SideOutcome};

    #[test]
    fn missing_v3_readiness_cannot_become_a_finite_training_reward() {
        let value = ResourceTotals {
            metal: 1000.0,
            energy: 0.0,
        };
        let outcome = SideOutcome {
            side: 0,
            mission: MissionKind::Defend,
            success: true,
            actor_completed: true,
            actor_status: MissionStatus::Completed,
            actor_reason: None,
            surviving_units: 4,
            losses: 0,
            delivered: false,
            delivered_on_time: false,
            protected_target: None,
            protected_target_health_fraction: None,
            protected_target_health_deficit: None,
            raid_target_damage_fraction: None,
            economy: None,
            combat_readiness: None,
            combat_value: Some(CombatValueOutcome {
                initial: value.clone(),
                lost: ResourceTotals::default(),
                surviving: value,
                minimum_initial_unit_value: 100.0,
            }),
        };
        assert!(
            checked_outcome_score(
                RewardProfile::ResourceValueV3,
                &outcome,
                MissionKind::Defend,
                4,
                0,
                None
            )
            .is_err()
        );
        assert!(
            checked_outcome_score(
                RewardProfile::ResourceValueV2,
                &outcome,
                MissionKind::Defend,
                4,
                0,
                None
            )
            .is_ok()
        );
        let mut legacy = outcome;
        legacy.combat_value = None;
        assert!(
            checked_outcome_score(
                RewardProfile::Legacy,
                &legacy,
                MissionKind::Defend,
                4,
                0,
                None
            )
            .is_ok()
        );
        assert!(
            checked_outcome_score(
                RewardProfile::SuccessTimeV1,
                &legacy,
                MissionKind::Defend,
                4,
                0,
                None
            )
            .is_ok()
        );
    }
}

fn collect_single_row(
    path: &Path,
    seed_override: Option<u64>,
    config: &CollectConfig,
    template_model: &DensePolicy,
) -> Result<CounterfactualRow, String> {
    let mut cfg = load_episode_config(path)?;
    if let Some(seed) = seed_override {
        cfg.seed = seed;
    }
    let (terrain, terrain_map_name) = classify_terrain(&cfg);
    let prepared =
        PreparedEpisode::new(&cfg).map_err(|e| format!("prepare {}: {e}", path.display()))?;
    let initial_combat = prepared
        .initial_combat_count(&cfg, config.side as u8)
        .map_err(|e| format!("initial_combat {}: {e}", path.display()))?;
    if initial_combat == 0 {
        return Err(format!(
            "scenario {} has zero combat spawns",
            path.display()
        ));
    }
    let mission = mission_label(cfg.bots[config.side].mission).to_string();

    // 1-tick probe extracts the exact legal t=0 feature vector, action mask, and teacher choice.
    let mut probe = cfg.clone();
    probe.max_ticks = 1;
    let bot = &mut probe.bots[config.side];
    bot.platoon_policy = PlatoonPolicy::Learned;
    bot.platoon_model = Some(template_model.clone());
    bot.policy_decision_interval = Some(1_000_000);
    bot.policy_sampling = None;
    bot.policy_teacher_rollout = false;
    bot.policy_trace = false;
    let probe_ep = prepared
        .run_policy_episode(&probe)
        .map_err(|e| format!("probe {}: {e}", path.display()))?;
    let initial_decision = probe_ep
        .decisions
        .into_iter()
        .find(|d| d.side as usize == config.side)
        .ok_or_else(|| format!("missing initial policy decision in {}", path.display()))?;

    let mut arms: [Option<ArmOutcome>; 4] = [None, None, None, None];
    for (idx, (_, policy)) in CONSTANT_PLANS.iter().enumerate() {
        if initial_decision.mask[idx] {
            arms[idx] = Some(evaluate_arm(
                &prepared,
                &cfg,
                config.side,
                config.reward_profile,
                initial_combat,
                *policy,
            )?);
        }
    }
    let coordinated = if config.include_coordinated {
        Some(evaluate_arm(
            &prepared,
            &cfg,
            config.side,
            config.reward_profile,
            initial_combat,
            PlatoonPolicy::Coordinated,
        )?)
    } else {
        None
    };

    Ok(CounterfactualRow {
        scenario_identity: Some(scenario_identity(&cfg, config.side)?),
        scenario_identity_version: Some(SCENARIO_IDENTITY_VERSION),
        file: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string(),
        name: cfg.name,
        seed: cfg.seed,
        mission,
        terrain,
        terrain_map_name,
        initial_combat,
        decision_tick: initial_decision.tick.0,
        inputs: initial_decision.inputs,
        mask: initial_decision.mask,
        teacher_action: initial_decision.teacher_action,
        arms,
        coordinated,
    })
}

pub fn collect_dataset(config: &CollectConfig) -> Result<CounterfactualDataset, String> {
    if config.side > 1 {
        return Err("side must be 0 or 1".into());
    }
    if config.workers == 0 || config.workers > 64 {
        return Err("workers must be 1..=64".into());
    }
    if let Some(seeds) = &config.seeds {
        if seeds.is_empty() {
            return Err("--seeds must not be empty when supplied".into());
        }
        let uniq: BTreeSet<u64> = seeds.iter().copied().collect();
        if uniq.len() != seeds.len() {
            return Err("--seeds must not contain duplicate values".into());
        }
    }

    let schema = normalize_feature_schema(&config.feature_schema)?;
    let template_model = new_template_model(schema, 0)?;
    let files = collect_scenario_files(&config.scenarios_dir, &config.prefix)?;
    let mut jobs: Vec<(PathBuf, Option<u64>)> = Vec::new();
    match &config.seeds {
        None => {
            for path in files {
                jobs.push((path, None));
            }
        }
        Some(seeds) => {
            for path in &files {
                for &seed in seeds {
                    jobs.push((path.clone(), Some(seed)));
                }
            }
        }
    }

    let total = jobs.len();
    let completed = AtomicUsize::new(0);
    let started = Instant::now();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.workers)
        .build()
        .map_err(|e| format!("failed to build rayon pool: {e}"))?;

    let rows: Vec<CounterfactualRow> = pool.install(|| {
        jobs.par_iter()
            .map(|(path, seed_override)| {
                let row = collect_single_row(path, *seed_override, config, &template_model)?;
                let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                if total >= 16 && (done == total || done.is_multiple_of(64)) {
                    let elapsed = started.elapsed().as_secs_f64();
                    let rate = done as f64 / elapsed.max(1e-3);
                    let eta = (total.saturating_sub(done)) as f64 / rate.max(1e-6);
                    eprintln!(
                        "[collect] {done}/{total} ({:.1}%) elapsed={elapsed:.1}s eta={eta:.1}s",
                        100.0 * done as f64 / total as f64
                    );
                }
                Ok(row)
            })
            .collect::<Result<Vec<_>, String>>()
    })?;

    let dataset = CounterfactualDataset {
        schema_version: DATASET_SCHEMA_VERSION,
        scenarios_dir: config.scenarios_dir.display().to_string(),
        prefix: config.prefix.clone(),
        side: config.side,
        reward_profile: config.reward_profile,
        feature_schema: template_model.feature_schema,
        input_names: template_model.input_names,
        action_names: template_model.action_names,
        rows,
    };
    validate_dataset(&dataset)?;
    Ok(dataset)
}

fn summarize_bucket_rows<'a>(
    rows: &[&'a CounterfactualRow],
    learned_outcomes: &[(&'a CounterfactualRow, &ArmOutcome)],
) -> BucketSummary {
    let n = rows.len() as f64;
    let has_coordinated = rows.iter().all(|r| r.coordinated.is_some());
    let mut policies = BTreeMap::new();

    // Explicitly label any policy that falls back when its preferred arm is masked.
    let constant_arm_for = |row: &'a CounterfactualRow, idx: usize| -> &'a ArmOutcome {
        row.arms[idx]
            .as_ref()
            .filter(|_| row.mask[idx])
            .unwrap_or_else(|| {
                row.arms
                    .iter()
                    .zip(row.mask)
                    .filter_map(|(arm, legal)| if legal { arm.as_ref() } else { None })
                    .next()
                    .expect("validated row has at least one legal arm")
            })
    };

    let mut constant_availability = BTreeMap::new();
    for (idx, (pname, _)) in CONSTANT_PLANS.iter().enumerate() {
        let available = rows
            .iter()
            .filter(|r| r.mask[idx] && r.arms[idx].is_some())
            .count();
        constant_availability.insert(
            (*pname).to_string(),
            ConstantAvailability {
                available,
                fallback: rows.len() - available,
            },
        );
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut ref_wins = 0usize;
        for row in rows {
            let out = constant_arm_for(row, idx);
            score_sum += out.score;
            if out.goal_win {
                wins += 1;
            }
            if out.referee_success {
                ref_wins += 1;
            }
        }
        policies.insert(
            if available == rows.len() {
                (*pname).to_string()
            } else {
                format!("{pname}_or_first_legal")
            },
            PolicyAggregate {
                mean_score: score_sum / n,
                win_rate: wins as f64 / n,
                referee_success_rate: ref_wins as f64 / n,
            },
        );
    }

    if has_coordinated {
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut ref_wins = 0usize;
        for row in rows {
            let out = row.coordinated.as_ref().expect("checked coordinated");
            score_sum += out.score;
            if out.goal_win {
                wins += 1;
            }
            if out.referee_success {
                ref_wins += 1;
            }
        }
        policies.insert(
            "coordinated".into(),
            PolicyAggregate {
                mean_score: score_sum / n,
                win_rate: wins as f64 / n,
                referee_success_rate: ref_wins as f64 / n,
            },
        );
    }

    {
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut ref_wins = 0usize;
        for (_, out) in learned_outcomes {
            score_sum += out.score;
            if out.goal_win {
                wins += 1;
            }
            if out.referee_success {
                ref_wins += 1;
            }
        }
        policies.insert(
            "learned".into(),
            PolicyAggregate {
                mean_score: score_sum / n,
                win_rate: wins as f64 / n,
                referee_success_rate: ref_wins as f64 / n,
            },
        );
    }

    let best_global = CONSTANT_PLANS
        .iter()
        .map(|(name, _)| {
            let key = if constant_availability[*name].fallback == 0 {
                (*name).to_string()
            } else {
                format!("{name}_or_first_legal")
            };
            (key.clone(), &policies[&key])
        })
        .max_by(|(na, a), (nb, b)| {
            a.win_rate
                .total_cmp(&b.win_rate)
                .then_with(|| a.mean_score.total_cmp(&b.mean_score))
                .then_with(|| nb.cmp(na))
        })
        .map(|(name, agg)| ConstantStrategySummary {
            plan: name,
            mean_score: agg.mean_score,
            win_rate: agg.win_rate,
        })
        .expect("4 constant plans");

    let mut by_mission_rows: BTreeMap<&str, Vec<&CounterfactualRow>> = BTreeMap::new();
    for row in rows {
        by_mission_rows
            .entry(row.mission.as_str())
            .or_default()
            .push(*row);
    }
    let mut per_mission_plan = BTreeMap::new();
    let mut pm_score_sum = 0.0;
    let mut pm_wins = 0usize;
    for (mission, mrows) in by_mission_rows {
        let (best_idx, best_plan, _, _) = CONSTANT_PLANS
            .iter()
            .enumerate()
            .map(|(idx, (pname, _))| {
                let mut ms = 0.0;
                let mut mw = 0usize;
                for r in &mrows {
                    let o = constant_arm_for(r, idx);
                    ms += o.score;
                    if o.goal_win {
                        mw += 1;
                    }
                }
                (idx, *pname, mw, ms)
            })
            .max_by(|a, b| {
                a.2.cmp(&b.2)
                    .then_with(|| a.3.total_cmp(&b.3))
                    .then_with(|| b.1.cmp(a.1))
            })
            .expect("4 constant plans");
        let label = if mrows
            .iter()
            .all(|r| r.mask[best_idx] && r.arms[best_idx].is_some())
        {
            best_plan.to_string()
        } else {
            format!("{best_plan}_or_first_legal")
        };
        per_mission_plan.insert(mission.to_string(), label);
        for r in &mrows {
            let o = constant_arm_for(r, best_idx);
            pm_score_sum += o.score;
            if o.goal_win {
                pm_wins += 1;
            }
        }
    }
    let best_per_mission = PerMissionConstantSummary {
        per_mission_plan,
        mean_score: pm_score_sum / n,
        win_rate: pm_wins as f64 / n,
    };

    let build_oracle = |by_win: bool| -> OracleSummary {
        let mut score_sum = 0.0;
        let mut wins = 0usize;
        let mut counts = BTreeMap::new();
        for (pname, _) in CONSTANT_PLANS {
            counts.insert(pname.to_string(), 0usize);
        }
        for r in rows {
            let (plan, out) = CONSTANT_PLANS
                .iter()
                .enumerate()
                .filter_map(|(idx, (pname, _))| {
                    r.mask[idx]
                        .then(|| r.arms[idx].as_ref().map(|arm| (*pname, arm)))
                        .flatten()
                })
                .max_by(|(na, a), (nb, b)| {
                    if by_win {
                        a.goal_win
                            .cmp(&b.goal_win)
                            .then_with(|| a.score.total_cmp(&b.score))
                            .then_with(|| nb.cmp(na))
                    } else {
                        a.score
                            .total_cmp(&b.score)
                            .then_with(|| a.goal_win.cmp(&b.goal_win))
                            .then_with(|| nb.cmp(na))
                    }
                })
                .expect("at least one legal arm");
            score_sum += out.score;
            if out.goal_win {
                wins += 1;
            }
            *counts.entry(plan.to_string()).or_insert(0) += 1;
        }
        let mean_score = score_sum / n;
        let win_rate = wins as f64 / n;
        OracleSummary {
            mean_score,
            win_rate,
            score_gain_over_best_global: mean_score - best_global.mean_score,
            win_rate_gain_over_best_global: win_rate - best_global.win_rate,
            score_gain_over_best_per_mission: mean_score - best_per_mission.mean_score,
            win_rate_gain_over_best_per_mission: win_rate - best_per_mission.win_rate,
            plan_counts: counts,
        }
    };

    let oracle_by_win_then_score = build_oracle(true);
    let oracle_by_score = build_oracle(false);

    BucketSummary {
        count: rows.len(),
        policies,
        constant_availability,
        best_global_constant: best_global,
        best_per_mission_constant: best_per_mission,
        oracle_by_win_then_score,
        oracle_by_score,
    }
}

pub fn evaluate_policy_on_rows(
    model: &DensePolicy,
    rows: &[CounterfactualRow],
) -> Result<DatasetEvalSummary, String> {
    if rows.is_empty() {
        return Err("cannot evaluate policy on zero rows".into());
    }
    model
        .validate()
        .map_err(|e| format!("invalid policy for offline evaluation: {e}"))?;
    let mut action_counts = [0usize; 4];
    let mut row_outcomes: Vec<(&CounterfactualRow, &ArmOutcome)> = Vec::with_capacity(rows.len());
    for row in rows {
        let action = model
            .choose(&row.inputs, &row.mask)
            .map_err(|e| format!("policy choose on {}: {e}", row.file))?;
        action_counts[action] += 1;
        let out = row.arms[action].as_ref().ok_or_else(|| {
            format!(
                "missing outcome on {} for legal chosen arm {}",
                row.file, CONSTANT_PLANS[action].0
            )
        })?;
        row_outcomes.push((row, out));
    }

    let all_rows: Vec<&CounterfactualRow> = rows.iter().collect();
    let overall = summarize_bucket_rows(&all_rows, &row_outcomes);

    let mut mission_groups: BTreeMap<
        String,
        (
            Vec<&CounterfactualRow>,
            Vec<(&CounterfactualRow, &ArmOutcome)>,
        ),
    > = BTreeMap::new();
    let mut terrain_groups: BTreeMap<
        String,
        (
            Vec<&CounterfactualRow>,
            Vec<(&CounterfactualRow, &ArmOutcome)>,
        ),
    > = BTreeMap::new();
    let mut mt_groups: BTreeMap<
        String,
        (
            Vec<&CounterfactualRow>,
            Vec<(&CounterfactualRow, &ArmOutcome)>,
        ),
    > = BTreeMap::new();
    for &(row, out) in &row_outcomes {
        let m_entry = mission_groups.entry(row.mission.clone()).or_default();
        m_entry.0.push(row);
        m_entry.1.push((row, out));
        let t_entry = terrain_groups.entry(row.terrain.clone()).or_default();
        t_entry.0.push(row);
        t_entry.1.push((row, out));
        let mt_entry = mt_groups
            .entry(format!("{}/{}", row.mission, row.terrain))
            .or_default();
        mt_entry.0.push(row);
        mt_entry.1.push((row, out));
    }

    let by_mission = mission_groups
        .into_iter()
        .map(|(k, (r, lo))| (k, summarize_bucket_rows(&r, &lo)))
        .collect();
    let by_terrain = terrain_groups
        .into_iter()
        .map(|(k, (r, lo))| (k, summarize_bucket_rows(&r, &lo)))
        .collect();
    let by_mission_terrain = mt_groups
        .into_iter()
        .map(|(k, (r, lo))| (k, summarize_bucket_rows(&r, &lo)))
        .collect();

    let learned = &overall.policies["learned"];
    let gain_over_best_global_win_rate = learned.win_rate - overall.best_global_constant.win_rate;
    let gain_over_best_global_score = learned.mean_score - overall.best_global_constant.mean_score;

    Ok(DatasetEvalSummary {
        overall,
        by_mission,
        by_terrain,
        by_mission_terrain,
        action_counts,
        gain_over_best_global_win_rate,
        gain_over_best_global_score,
    })
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn unit_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }

    fn unit_f32(&mut self) -> f32 {
        self.unit_f64() as f32
    }

    fn shuffle(&mut self, slice: &mut [usize]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }
}

fn init_policy_for_fit(
    feature_schema: &str,
    input_names: &[String],
    action_names: &[String],
    hidden: usize,
    rng: &mut SplitMix64,
) -> Result<DensePolicy, String> {
    let mut model = DensePolicy::zeroed(
        feature_schema,
        input_names.to_vec(),
        action_names.to_vec(),
        hidden,
    )
    .map_err(|e| format!("failed to allocate policy: {e}"))?;
    if hidden > 0 {
        let inputs = input_names.len();
        let in_limit = (6.0_f32 / (inputs + hidden) as f32).sqrt();
        let mut offset = 0usize;
        for _ in 0..hidden {
            model.parameters[offset] = 0.0;
            offset += 1;
            for _ in 0..inputs {
                model.parameters[offset] = (2.0 * rng.unit_f32() - 1.0) * in_limit;
                offset += 1;
            }
        }
        let out_limit = (6.0_f32 / (hidden + action_names.len()) as f32).sqrt();
        for _ in action_names {
            model.parameters[offset] = 0.0;
            offset += 1;
            for _ in 0..hidden {
                model.parameters[offset] = (2.0 * rng.unit_f32() - 1.0) * out_limit;
                offset += 1;
            }
        }
    }
    model.validate().map_err(|e| e.to_string())?;
    Ok(model)
}

fn eval_scaled_greedy(
    model: &DensePolicy,
    inputs: &[Vec<f32>],
    rows: &[CounterfactualRow],
) -> Result<(f64, f64, Vec<usize>), String> {
    let mut score_sum = 0.0;
    let mut wins = 0usize;
    let mut actions = Vec::with_capacity(rows.len());
    for (x, row) in inputs.iter().zip(rows) {
        let action = model
            .choose(x, &row.mask)
            .map_err(|e| format!("eval choose {}: {e}", row.file))?;
        let out = row.arms[action]
            .as_ref()
            .ok_or_else(|| format!("missing outcome for legal arm in {}", row.file))?;
        score_sum += out.score;
        actions.push(action);
        if out.goal_win {
            wins += 1;
        }
    }
    let n = rows.len() as f64;
    Ok((score_sum / n, wins as f64 / n, actions))
}

fn pincer_fallback_policy(template: &DensePolicy) -> DensePolicy {
    let mut model = template.clone();
    model.parameters.fill(0.0);
    let stride = if model.hidden == 0 {
        model.input_names.len() + 1
    } else {
        model.hidden + 1
    };
    let start = if model.hidden == 0 {
        0
    } else {
        model.hidden * (model.input_names.len() + 1)
    };
    // Ranking is pincer, direct, screen, regroup, matching first legal fallback.
    for (a, bias) in [2.0, 1.0, 3.0, 0.0].into_iter().enumerate() {
        model.parameters[start + a * stride] = bias;
    }
    model
}

fn validate_fit_config(config: &FitConfig) -> Result<(), String> {
    if config.hidden > 256 {
        return Err("hidden must be 0..=256".into());
    }
    if !config.learning_rate.is_finite() || config.learning_rate <= 0.0 {
        return Err("learning_rate must be finite and positive".into());
    }
    if let Some(lr_final) = config.learning_rate_final
        && (!lr_final.is_finite() || lr_final <= 0.0 || lr_final > config.learning_rate)
    {
        return Err("learning_rate_final must be in (0, learning_rate]".into());
    }
    if !config.weight_decay.is_finite() || config.weight_decay < 0.0 {
        return Err("weight_decay must be finite and nonnegative".into());
    }
    if !config.dropout.is_finite() || config.dropout < 0.0 || config.dropout >= 1.0 {
        return Err("dropout must be in [0, 1)".into());
    }
    if config.epochs == 0 || config.batch_size == 0 || config.restarts == 0 {
        return Err("epochs, batch_size, and restarts must each be >= 1".into());
    }
    if !config.reward_scale.is_finite() || config.reward_scale <= 0.0 {
        return Err("reward_scale must be finite and positive".into());
    }
    match config.loss {
        CounterfactualLoss::AdvantageMse => {}
        CounterfactualLoss::ExpectedReward { entropy_coeff }
        | CounterfactualLoss::Hybrid { entropy_coeff } => {
            if !entropy_coeff.is_finite() || entropy_coeff < 0.0 {
                return Err("entropy_coeff must be finite and nonnegative".into());
            }
        }
    }
    Ok(())
}

pub fn fit_counterfactual(
    train_datasets: &[&CounterfactualDataset],
    dev: &CounterfactualDataset,
    test: Option<&CounterfactualDataset>,
    config: &FitConfig,
) -> Result<FitResult, String> {
    validate_fit_config(config)?;
    let mut all_datasets: Vec<&CounterfactualDataset> = train_datasets.to_vec();
    all_datasets.push(dev);
    if let Some(t) = test {
        all_datasets.push(t);
    }
    ensure_compatible_datasets(&all_datasets)?;
    if train_datasets.is_empty() {
        return Err("at least one training dataset is required".into());
    }
    ensure_disjoint_datasets(&all_datasets)?;

    let first = train_datasets[0];
    let mut train_rows: Vec<CounterfactualRow> = Vec::new();
    for ds in train_datasets {
        train_rows.extend(ds.rows.iter().cloned());
    }
    let dim = first.input_names.len();
    let scaler = FeatureScaler::fit(&train_rows, dim)?;

    let train_x: Vec<Vec<f32>> = train_rows
        .iter()
        .map(|r| scaler.transform(&r.inputs))
        .collect::<Result<Vec<_>, _>>()?;
    let dev_x: Vec<Vec<f32>> = dev
        .rows
        .iter()
        .map(|r| scaler.transform(&r.inputs))
        .collect::<Result<Vec<_>, _>>()?;
    let train_rewards: Vec<[f64; 4]> = train_rows
        .iter()
        .map(|r| {
            std::array::from_fn(|a| {
                if r.mask[a] {
                    r.arms[a].as_ref().expect("validated").score / config.reward_scale
                } else {
                    0.0
                }
            })
        })
        .collect();

    let lr_end = config
        .learning_rate_final
        .unwrap_or(config.learning_rate * 0.1);

    let mut global_best: Option<(usize, usize, f64, f64, f64, DensePolicy, Vec<EpochRecord>)> =
        None;
    let mut restart_summaries = Vec::with_capacity(config.restarts);

    for restart in 0..config.restarts {
        let rseed = config
            .seed
            .wrapping_add((restart as u64).wrapping_mul(0x9e3779b97f4a7c15));
        let mut rng = SplitMix64::new(rseed);
        let mut model = init_policy_for_fit(
            &first.feature_schema,
            &first.input_names,
            &first.action_names,
            config.hidden,
            &mut rng,
        )?;
        let n_params = model.parameters.len();
        let mut adam = Adam::new(n_params);

        let baseline_model = pincer_fallback_policy(&model);
        let (init_dev_score, init_dev_win, baseline_actions) =
            eval_scaled_greedy(&baseline_model, &dev_x, &dev.rows)?;
        let baseline_gate = assess_selection_gate(&dev.rows, &baseline_actions)?;
        if !baseline_gate.feasible {
            return Err(format!(
                "selection baseline lacks required outcome evidence: {}",
                baseline_gate.reasons.join("; ")
            ));
        }
        let mut best_epoch = 0usize;
        let mut best_dev_score = init_dev_score;
        let mut best_dev_win = init_dev_win;
        let mut best_train_loss = f64::INFINITY;
        let mut best_model = baseline_model;
        let mut history = Vec::with_capacity(config.epochs + 1);
        history.push(EpochRecord {
            epoch: 0,
            lr: config.learning_rate,
            train_loss: f64::NAN,
            dev_mean_score: init_dev_score,
            dev_win_rate: init_dev_win,
        });

        let mut indices: Vec<usize> = (0..train_rows.len()).collect();
        let mut batch_grad = vec![0.0_f64; n_params];
        let mut drop_mask = vec![1.0_f64; config.hidden];
        let keep_prob = 1.0 - f64::from(config.dropout);
        let drop_scale = 1.0 / keep_prob;

        for epoch in 1..=config.epochs {
            let lr = if config.epochs <= 1 {
                config.learning_rate
            } else {
                let t = (epoch - 1) as f32 / (config.epochs - 1) as f32;
                config.learning_rate + (lr_end - config.learning_rate) * t
            };
            rng.shuffle(&mut indices);

            let mut epoch_loss_sum = 0.0_f64;
            for chunk in indices.chunks(config.batch_size) {
                batch_grad.fill(0.0);
                for &idx in chunk {
                    let dm_opt = if config.hidden > 0 && config.dropout > 0.0 {
                        for val in &mut drop_mask {
                            *val = if rng.unit_f64() < f64::from(config.dropout) {
                                0.0
                            } else {
                                drop_scale
                            };
                        }
                        Some(drop_mask.as_slice())
                    } else {
                        None
                    };
                    let (loss, grad) = counterfactual_loss_and_gradient_with_dropout(
                        &model,
                        &train_x[idx],
                        &train_rows[idx].mask,
                        &train_rewards[idx],
                        config.loss,
                        dm_opt,
                    )?;
                    epoch_loss_sum += loss;
                    for (acc, &g) in batch_grad.iter_mut().zip(&grad) {
                        *acc += f64::from(g);
                    }
                }
                let inv = 1.0 / chunk.len() as f64;
                let mean_grad: Vec<f32> = batch_grad.iter().map(|&g| (g * inv) as f32).collect();
                let tpl = model.clone();
                adam.update_with_weight_decay(
                    &tpl,
                    &mut model.parameters,
                    &mean_grad,
                    lr,
                    5.0,
                    config.weight_decay,
                )?;
            }

            let train_loss = epoch_loss_sum / train_rows.len() as f64;
            let (dev_score, dev_win, actions) = eval_scaled_greedy(&model, &dev_x, &dev.rows)?;
            history.push(EpochRecord {
                epoch,
                lr,
                train_loss,
                dev_mean_score: dev_score,
                dev_win_rate: dev_win,
            });

            let better = assess_selection_gate(&dev.rows, &actions)?.feasible
                && (dev_score > best_dev_score
                    || (dev_score == best_dev_score
                        && (dev_win > best_dev_win
                            || (dev_win == best_dev_win && train_loss < best_train_loss))));
            if better {
                best_epoch = epoch;
                best_dev_score = dev_score;
                best_dev_win = dev_win;
                best_train_loss = train_loss;
                best_model = model.clone();
            }
        }

        restart_summaries.push(RestartSummary {
            restart,
            best_epoch,
            best_train_loss: if best_train_loss.is_finite() {
                best_train_loss
            } else {
                0.0
            },
            best_dev_mean_score: best_dev_score,
            best_dev_win_rate: best_dev_win,
        });

        let replace_global = match &global_best {
            None => true,
            Some((_, _, g_score, g_win, g_loss, _, _)) => {
                best_dev_score > *g_score
                    || (best_dev_score == *g_score
                        && (best_dev_win > *g_win
                            || (best_dev_win == *g_win && best_train_loss < *g_loss)))
            }
        };
        if replace_global {
            global_best = Some((
                restart,
                best_epoch,
                best_dev_score,
                best_dev_win,
                best_train_loss,
                best_model,
                history,
            ));
        }
    }

    let (best_restart, best_epoch, _, _, _, best_model, best_restart_history) =
        global_best.expect("at least one restart");
    let folded = fold_scaler_into_policy(&best_model, &scaler)?;
    let selected_actions = dev
        .rows
        .iter()
        .map(|row| {
            folded
                .choose(&row.inputs, &row.mask)
                .map_err(|e| e.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let selection_gate = assess_selection_gate(&dev.rows, &selected_actions)?;
    if !selection_gate.feasible {
        return Err("folded selected policy fails selection gate".into());
    }
    let train_eval = evaluate_policy_on_rows(&folded, &train_rows)?;
    let dev_eval = evaluate_policy_on_rows(&folded, &dev.rows)?;
    let test_eval = test
        .map(|t| evaluate_policy_on_rows(&folded, &t.rows))
        .transpose()?;

    Ok(FitResult {
        config: config.clone(),
        scaler,
        policy: folded,
        best_restart,
        best_epoch,
        train: train_eval,
        dev: dev_eval,
        test: test_eval,
        restarts: restart_summaries,
        best_restart_history,
        selection_gate,
    })
}

pub fn sweep_counterfactual(
    train_datasets: &[&CounterfactualDataset],
    dev: &CounterfactualDataset,
    test: Option<&CounterfactualDataset>,
    config: &SweepConfig,
) -> Result<SweepResult, String> {
    if config.hiddens.is_empty()
        || config.weight_decays.is_empty()
        || config.losses.is_empty()
        || config.dropouts.is_empty()
    {
        return Err("sweep grids must all be non-empty".into());
    }
    if config.workers == 0 || config.workers > 64 {
        return Err("workers must be 1..=64".into());
    }
    let mut all_datasets: Vec<&CounterfactualDataset> = train_datasets.to_vec();
    all_datasets.push(dev);
    if let Some(t) = test {
        all_datasets.push(t);
    }
    ensure_compatible_datasets(&all_datasets)?;
    if train_datasets.is_empty() {
        return Err("at least one training dataset is required".into());
    }
    ensure_disjoint_datasets(&all_datasets)?;

    let mut fit_configs = Vec::new();
    for &hidden in &config.hiddens {
        let drops: Vec<f32> = if hidden == 0 {
            vec![0.0]
        } else {
            config.dropouts.clone()
        };
        for &weight_decay in &config.weight_decays {
            for &loss in &config.losses {
                for &dropout in &drops {
                    let c = FitConfig {
                        hidden,
                        loss,
                        learning_rate: config.learning_rate,
                        learning_rate_final: config.learning_rate_final,
                        weight_decay,
                        dropout,
                        epochs: config.epochs,
                        batch_size: config.batch_size,
                        restarts: config.restarts,
                        seed: config
                            .seed
                            .wrapping_add((fit_configs.len() as u64).wrapping_mul(1009)),
                        reward_scale: config.reward_scale,
                    };
                    validate_fit_config(&c)?;
                    fit_configs.push(c);
                }
            }
        }
    }

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.workers)
        .build()
        .map_err(|e| format!("failed to build rayon pool: {e}"))?;

    // Never touch `test` during grid selection: pass `None` while sweeping!
    let fits: Vec<FitResult> = pool.install(|| {
        fit_configs
            .par_iter()
            .map(|fc| fit_counterfactual(train_datasets, dev, None, fc))
            .collect::<Result<Vec<_>, String>>()
    })?;

    let mut candidates = Vec::with_capacity(fits.len());
    for (idx, fit) in fits.iter().enumerate() {
        let tr = &fit.train.overall.policies["learned"];
        let dv = &fit.dev.overall.policies["learned"];
        candidates.push(SweepCandidateSummary {
            candidate_index: idx,
            config: fit.config.clone(),
            active_features: fit.scaler.active_count(),
            best_restart: fit.best_restart,
            best_epoch: fit.best_epoch,
            train_win_rate: tr.win_rate,
            train_mean_score: tr.mean_score,
            dev_win_rate: dv.win_rate,
            dev_mean_score: dv.mean_score,
            dev_gain_over_best_global_win_rate: fit.dev.gain_over_best_global_win_rate,
            dev_gain_over_best_global_score: fit.dev.gain_over_best_global_score,
            dev_action_counts: fit.dev.action_counts,
        });
    }

    let winner_index = (0..candidates.len())
        .max_by(|&a, &b| {
            let ca = &candidates[a];
            let cb = &candidates[b];
            ca.dev_mean_score
                .total_cmp(&cb.dev_mean_score)
                .then_with(|| ca.dev_win_rate.total_cmp(&cb.dev_win_rate))
                .then_with(|| cb.config.hidden.cmp(&ca.config.hidden))
                .then_with(|| ca.config.weight_decay.total_cmp(&cb.config.weight_decay))
                .then_with(|| b.cmp(&a))
        })
        .expect("at least one sweep candidate");

    let mut winner = fits.into_iter().nth(winner_index).expect("winner index");
    if let Some(t) = test {
        winner.test = Some(evaluate_policy_on_rows(&winner.policy, &t.rows)?);
    }

    Ok(SweepResult {
        winner_index,
        winner,
        candidates,
    })
}
