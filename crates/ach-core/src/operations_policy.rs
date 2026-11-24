//! Actor-legal Operations policy head (`ach-operations-policy-v1`).
//!
//! Pure, bounded, simulator-independent 5-action selector over the top
//! deterministic candidates from `operations_ranking`:
//! `{defer, defend_urgent, defend_secondary, raid_primary, recon}`.
//!
//! No hidden-world access, no unit transfers, and no spending grants.
use crate::capability_supply::Capability;
use crate::operations_ranking::{
    Actionability, MAX_CANDIDATE_OBJECTIVES, ObjectiveCandidate, ObjectiveId, ObjectiveKind,
    RankedObjective, RankingConfig, RankingInput, RankingReport, UnactionableReason,
    rank_objectives,
};
use crate::platoon_policy::PolicyBehavior;
use crate::policy::DensePolicy;
use crate::{CoreError, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const OPERATIONS_POLICY_SCHEMA: &str = "ach-operations-policy-v1";
pub const ACTION_DEFER: usize = 0;
pub const ACTION_DEFEND_URGENT: usize = 1;
pub const ACTION_DEFEND_SECONDARY: usize = 2;
pub const ACTION_RAID_PRIMARY: usize = 3;
pub const ACTION_RECON: usize = 4;
pub const ACTION_COUNT: usize = 5;
pub const ACTION_NAMES: [&str; ACTION_COUNT] = [
    "defer",
    "defend_urgent",
    "defend_secondary",
    "raid_primary",
    "recon",
];
pub const FEATURE_COUNT: usize = 48;
/// Default identity logit margin: greedy baseline winner with negligible sampled tail.
pub const IDENTITY_MARGIN: f32 = 16.0;
pub const MAX_MARGIN: f32 = 64.0;

const GLOBAL_COUNT: usize = 11;
const BASELINE_OFFSET: usize = GLOBAL_COUNT;
const SLOT_OFFSET: usize = BASELINE_OFFSET + ACTION_COUNT;
const SLOT_WIDTH: usize = 8;

pub const INPUT_NAMES: [&str; FEATURE_COUNT] = [
    "tick_fraction",
    "available_force_scale",
    "defense_priority_scale",
    "raid_priority_scale",
    "active_defend_missions_scale",
    "active_raid_present",
    "pending_supply_requests_scale",
    "recent_delivery_arrived",
    "recent_report_at_risk",
    "anonymous_or_stale_contacts_scale",
    "ground_combat_producible",
    "baseline_defer",
    "baseline_defend_urgent",
    "baseline_defend_secondary",
    "baseline_raid_primary",
    "baseline_recon",
    "defend_urgent_present",
    "defend_urgent_actionable",
    "defend_urgent_producible_shortfall",
    "defend_urgent_net_score_tanh",
    "defend_urgent_required_force_scale",
    "defend_urgent_effective_eta_scale",
    "defend_urgent_time_slack_fraction",
    "defend_urgent_threat_or_urgency",
    "defend_secondary_present",
    "defend_secondary_actionable",
    "defend_secondary_producible_shortfall",
    "defend_secondary_net_score_tanh",
    "defend_secondary_required_force_scale",
    "defend_secondary_effective_eta_scale",
    "defend_secondary_time_slack_fraction",
    "defend_secondary_threat_or_urgency",
    "raid_primary_present",
    "raid_primary_actionable",
    "raid_primary_producible_shortfall",
    "raid_primary_net_score_tanh",
    "raid_primary_required_force_scale",
    "raid_primary_effective_eta_scale",
    "raid_primary_time_slack_fraction",
    "raid_primary_threat_or_urgency",
    "recon_present",
    "recon_actionable",
    "recon_producible_shortfall",
    "recon_net_score_tanh",
    "recon_required_force_scale",
    "recon_effective_eta_scale",
    "recon_time_slack_fraction",
    "recon_threat_or_urgency",
];

/// Summary of the ranked candidate bound to one of the 4 non-defer action slots.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OperationsSlotCandidate {
    pub objective: ObjectiveId,
    pub kind: ObjectiveKind,
    pub actionability: Actionability,
    pub net_score: f64,
    pub value_per_second: f64,
    pub effective_eta_seconds: f64,
    pub effective_threat_value: f64,
    pub required_force_value: f64,
    pub critical_defense_urgency: u8,
    pub deadline: Tick,
    pub route_known_feasible: Option<bool>,
    pub enemy_identity_known: bool,
    pub producible_shortfall: bool,
}

/// Actor-legal theater context consumed by the Operations policy head.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OperationsPolicyContext {
    pub tick: Tick,
    pub horizon_ticks: u64,
    pub available_force_value: f64,
    pub defense_priority: u8,
    pub raid_priority: u8,
    pub active_defend_missions: u32,
    pub active_raid_present: bool,
    pub pending_supply_requests: u32,
    pub recent_delivery_arrived: bool,
    pub recent_report_at_risk: bool,
    pub anonymous_or_stale_contacts: u32,
    pub producible_capabilities: BTreeSet<Capability>,
    pub candidates: Vec<ObjectiveCandidate>,
    pub ranking_config: RankingConfig,
}

impl OperationsPolicyContext {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.horizon_ticks == 0
            || !self.available_force_value.is_finite()
            || self.available_force_value < 0.0
            || self.candidates.len() > MAX_CANDIDATE_OBJECTIVES
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}

/// Actor decision record for one Operations poll.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsPolicyDecision {
    pub tick: Tick,
    pub inputs: Vec<f32>,
    pub logits: Vec<f64>,
    pub mask: [bool; ACTION_COUNT],
    pub action: usize,
    pub log_probability: f32,
    pub teacher_action: usize,
    pub behavior: PolicyBehavior,
    pub selected_objective: Option<ObjectiveId>,
}

impl OperationsPolicyDecision {
    /// True when `defer` was the only legal action.
    pub fn forced(&self) -> bool {
        self.mask.iter().filter(|m| **m).count() == 1
    }

    pub fn actor_eligible(&self) -> bool {
        !self.forced()
    }

    pub fn ppo_eligible(&self) -> bool {
        self.behavior == PolicyBehavior::Sampled && self.actor_eligible()
    }

    pub fn validate(&self) -> Result<(), CoreError> {
        if self.inputs.len() != FEATURE_COUNT
            || self.inputs.iter().any(|x| !x.is_finite() || x.abs() > 1.0)
            || self.logits.len() != ACTION_COUNT
            || !self.log_probability.is_finite()
            || self.log_probability > 1e-6
            || !self.mask[ACTION_DEFER]
            || self.action >= ACTION_COUNT
            || !self.mask[self.action]
            || self.teacher_action >= ACTION_COUNT
            || !self.mask[self.teacher_action]
        {
            return Err(CoreError::InvalidInput);
        }
        let logp = masked_log_probabilities_f64(&self.logits, &self.mask)?;
        if (f64::from(self.log_probability) - logp[self.action]).abs() > 1e-4 {
            return Err(CoreError::InvalidInput);
        }
        if self.forced() && (self.action != ACTION_DEFER || self.log_probability != 0.0) {
            return Err(CoreError::InvalidInput);
        }
        let consistent = match self.behavior {
            PolicyBehavior::Teacher => self.action == self.teacher_action,
            PolicyBehavior::Greedy => self.action == greedy_action(&self.logits, &self.mask),
            PolicyBehavior::Sampled => true,
        };
        consistent.then_some(()).ok_or(CoreError::InvalidInput)
    }
}

/// Deterministic actor-side SplitMix64 sampler (never consumes engine RNG).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationsRng {
    state: u64,
}

impl OperationsRng {
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub const fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn next_unit(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }
}

fn sat(x: f64, scale: f64) -> f32 {
    if x <= 0.0 {
        0.0
    } else {
        (x / (x + scale)) as f32
    }
}

/// Top-2 Defend, top-1 Raid, and top-1 Recon slots paired with their input
/// candidates and the underlying ranking report.
pub type ResolvedSlots = (
    [Option<RankedObjective>; 4],
    [Option<ObjectiveCandidate>; 4],
    RankingReport,
);

/// Rank all candidates via `operations_ranking` and map top-2 Defend, top-1 Raid,
/// and top-1 Recon candidates into slots 0..4 (matching actions 1..=4).
pub fn resolve_slots(ctx: &OperationsPolicyContext) -> Result<ResolvedSlots, CoreError> {
    ctx.validate()?;
    let input = RankingInput {
        now: ctx.tick,
        available_force_value: ctx.available_force_value,
        candidates: ctx.candidates.clone(),
    };
    let report = rank_objectives(&ctx.ranking_config, &input)?;
    let mut ranked_slots: [Option<RankedObjective>; 4] = [None, None, None, None];
    let mut cand_slots: [Option<ObjectiveCandidate>; 4] = [None, None, None, None];

    for ranked in &report.ranked {
        let cand = ctx
            .candidates
            .iter()
            .find(|c| c.id == ranked.id)
            .ok_or(CoreError::InvalidInput)?;
        let slot_idx = match ranked.kind {
            ObjectiveKind::DefendAsset => {
                if ranked_slots[0].is_none() {
                    Some(0)
                } else if ranked_slots[1].is_none() {
                    Some(1)
                } else {
                    None
                }
            }
            ObjectiveKind::Raid if ranked_slots[2].is_none() => Some(2),
            ObjectiveKind::Recon if ranked_slots[3].is_none() => Some(3),
            _ => None,
        };
        if let Some(idx) = slot_idx {
            ranked_slots[idx] = Some(ranked.clone());
            cand_slots[idx] = Some(cand.clone());
        }
    }
    Ok((ranked_slots, cand_slots, report))
}

fn slot_producible_shortfall(
    ctx: &OperationsPolicyContext,
    ranked: &RankedObjective,
    cand: &ObjectiveCandidate,
) -> bool {
    let remaining_deadline_seconds = cand.deadline.0.saturating_sub(ctx.tick.0) as f64 / 30.0;
    if !ranked.effective_eta_seconds.is_finite()
        || ranked.effective_eta_seconds >= remaining_deadline_seconds
    {
        return false;
    }
    match ranked.actionability {
        Actionability::Unactionable(UnactionableReason::MissingCapability) => {
            ranked.unmet_need.as_ref().is_some_and(|need| {
                !need.missing_capabilities.is_empty()
                    && need
                        .missing_capabilities
                        .iter()
                        .all(|cap| ctx.producible_capabilities.contains(cap))
            })
        }
        Actionability::Unactionable(UnactionableReason::InsufficientForce) => {
            !ctx.producible_capabilities.is_empty()
                && cand
                    .required_capabilities
                    .iter()
                    .all(|cap| ctx.producible_capabilities.contains(cap))
        }
        _ => false,
    }
}

fn slot_is_legal(
    ctx: &OperationsPolicyContext,
    ranked: &RankedObjective,
    cand: &ObjectiveCandidate,
) -> bool {
    ranked.actionability == Actionability::Actionable
        || slot_producible_shortfall(ctx, ranked, cand)
        || (cand.kind == ObjectiveKind::Recon
            && ranked.actionability
                == Actionability::Unactionable(UnactionableReason::BelowDeferThreshold))
}

/// Inspect the 4 non-defer slots resolved from `ctx`.
pub fn slot_candidates(
    ctx: &OperationsPolicyContext,
) -> Result<[Option<OperationsSlotCandidate>; 4], CoreError> {
    let (ranked_slots, cand_slots, _) = resolve_slots(ctx)?;
    let mut out: [Option<OperationsSlotCandidate>; 4] = [None, None, None, None];
    for idx in 0..4 {
        if let (Some(r), Some(c)) = (&ranked_slots[idx], &cand_slots[idx]) {
            out[idx] = Some(OperationsSlotCandidate {
                objective: r.id,
                kind: r.kind,
                actionability: r.actionability,
                net_score: r.net_score,
                value_per_second: r.value_per_second,
                effective_eta_seconds: r.effective_eta_seconds,
                effective_threat_value: r.effective_threat_value,
                required_force_value: c.required_force_value,
                critical_defense_urgency: c.critical_defense_urgency,
                deadline: r.deadline,
                route_known_feasible: c.route_known_feasible,
                enemy_identity_known: c.enemy_identity_known,
                producible_shortfall: slot_producible_shortfall(ctx, r, c),
            });
        }
    }
    Ok(out)
}

fn action_mask_from(
    ctx: &OperationsPolicyContext,
    slots: &[Option<RankedObjective>; 4],
    cands: &[Option<ObjectiveCandidate>; 4],
) -> [bool; ACTION_COUNT] {
    let mut mask = [true, false, false, false, false];
    for idx in 0..4 {
        if let (Some(r), Some(c)) = (&slots[idx], &cands[idx]) {
            mask[idx + 1] = slot_is_legal(ctx, r, c);
        }
    }
    mask
}

/// Legality mask over the 5 Operations actions. `defer` is always legal.
pub fn action_mask(ctx: &OperationsPolicyContext) -> Result<[bool; ACTION_COUNT], CoreError> {
    let (slots, cands, _) = resolve_slots(ctx)?;
    Ok(action_mask_from(ctx, &slots, &cands))
}

fn baseline_action_from(
    ctx: &OperationsPolicyContext,
    slots: &[Option<RankedObjective>; 4],
    cands: &[Option<ObjectiveCandidate>; 4],
    mask: &[bool; ACTION_COUNT],
) -> usize {
    if mask[ACTION_DEFEND_URGENT]
        && let (Some(r), Some(c)) = (&slots[0], &cands[0])
        && (ctx.recent_report_at_risk || c.critical_defense_urgency > 0)
        && r.net_score > ctx.ranking_config.defer_baseline_score
    {
        return ACTION_DEFEND_URGENT;
    }

    if mask[ACTION_RECON] && !mask[ACTION_RAID_PRIMARY] && !ctx.active_raid_present {
        return ACTION_RECON;
    }

    if mask[ACTION_RAID_PRIMARY]
        && !ctx.active_raid_present
        && let Some(r) = &slots[2]
        && r.net_score > ctx.ranking_config.defer_baseline_score
    {
        return ACTION_RAID_PRIMARY;
    }

    if ctx.active_raid_present
        && ctx.defense_priority >= 100
        && mask[ACTION_DEFEND_URGENT]
        && let Some(r) = &slots[0]
        && r.net_score > ctx.ranking_config.defer_baseline_score
    {
        return ACTION_DEFEND_URGENT;
    }

    let mut best_action = None;
    let mut best_score = ctx.ranking_config.defer_baseline_score;
    for (idx, slot) in slots.iter().enumerate() {
        let action = idx + 1;
        if mask[action]
            && let Some(r) = slot
            && r.net_score > best_score
        {
            best_score = r.net_score;
            best_action = Some(action);
        }
    }
    if let Some(action) = best_action {
        return action;
    }

    if !mask[ACTION_RAID_PRIMARY] && ctx.anonymous_or_stale_contacts > 0 && mask[ACTION_RECON] {
        return ACTION_RECON;
    }

    ACTION_DEFER
}

/// Deterministic scripted baseline action for `ctx`.
pub fn baseline_action(ctx: &OperationsPolicyContext) -> Result<usize, CoreError> {
    let (slots, cands, _) = resolve_slots(ctx)?;
    let mask = action_mask_from(ctx, &slots, &cands);
    Ok(baseline_action_from(ctx, &slots, &cands, &mask))
}

/// Extract the 48 finite features in `[-1.0, 1.0]` ordered as [`INPUT_NAMES`].
pub fn operations_features(
    ctx: &OperationsPolicyContext,
) -> Result<[f32; FEATURE_COUNT], CoreError> {
    let (slots, cands, _) = resolve_slots(ctx)?;
    let mask = action_mask_from(ctx, &slots, &cands);
    let baseline = baseline_action_from(ctx, &slots, &cands, &mask);

    let mut f = Vec::with_capacity(FEATURE_COUNT);
    f.push((ctx.tick.0 as f64 / ctx.horizon_ticks as f64).clamp(0.0, 1.0) as f32);
    f.push(sat(ctx.available_force_value, 600.0));
    f.push((f64::from(ctx.defense_priority) / 220.0).clamp(0.0, 1.0) as f32);
    f.push((f64::from(ctx.raid_priority) / 220.0).clamp(0.0, 1.0) as f32);
    f.push(sat(f64::from(ctx.active_defend_missions), 4.0));
    f.push(f32::from(u8::from(ctx.active_raid_present)));
    f.push(sat(f64::from(ctx.pending_supply_requests), 4.0));
    f.push(f32::from(u8::from(ctx.recent_delivery_arrived)));
    f.push(f32::from(u8::from(ctx.recent_report_at_risk)));
    f.push(sat(f64::from(ctx.anonymous_or_stale_contacts), 4.0));
    f.push(f32::from(u8::from(
        ctx.producible_capabilities.contains(&Capability::GroundCombat),
    )));
    debug_assert_eq!(f.len(), GLOBAL_COUNT);

    for action in 0..ACTION_COUNT {
        f.push(f32::from(u8::from(action == baseline)));
    }
    debug_assert_eq!(f.len(), SLOT_OFFSET);

    for idx in 0..4 {
        match (&slots[idx], &cands[idx]) {
            (Some(r), Some(c)) => {
                let remaining_secs = c.deadline.0.saturating_sub(ctx.tick.0) as f64 / 30.0;
                let threat_part = (r.effective_threat_value / 600.0).clamp(0.0, 1.0);
                let urgency_part = (f64::from(c.critical_defense_urgency) / 3.0).clamp(0.0, 1.0);
                let threat_or_urgency = (0.5 * threat_part + 0.5 * urgency_part) as f32;
                f.extend([
                    1.0,
                    f32::from(u8::from(r.actionability == Actionability::Actionable)),
                    f32::from(u8::from(slot_producible_shortfall(ctx, r, c))),
                    (r.net_score / 100.0).tanh() as f32,
                    sat(c.required_force_value, 600.0),
                    sat(r.effective_eta_seconds, 60.0),
                    ((remaining_secs - r.effective_eta_seconds) / 120.0).clamp(-1.0, 1.0) as f32,
                    threat_or_urgency,
                ]);
            }
            _ => f.extend([0.0; SLOT_WIDTH]),
        }
    }

    debug_assert_eq!(f.len(), FEATURE_COUNT);
    let out: [f32; FEATURE_COUNT] = f.try_into().map_err(|_| CoreError::InvalidInput)?;
    if out.iter().any(|x| !x.is_finite() || x.abs() > 1.0) {
        return Err(CoreError::InvalidInput);
    }
    Ok(out)
}

fn names_match(actual: &[String], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, e)| a == e)
}

pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    if model.feature_schema != OPERATIONS_POLICY_SCHEMA
        || !names_match(&model.input_names, &INPUT_NAMES)
        || !names_match(&model.action_names, &ACTION_NAMES)
    {
        return Err(CoreError::UnsupportedSchema);
    }
    model.validate()
}

pub fn zeroed_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        OPERATIONS_POLICY_SCHEMA,
        INPUT_NAMES.iter().map(|n| (*n).to_owned()).collect(),
        ACTION_NAMES.iter().map(|n| (*n).to_owned()).collect(),
        hidden,
    )
}

fn xavier_init(model: &mut DensePolicy, seed: u64) {
    let mut rng = OperationsRng::new(seed);
    let inputs = model.input_names.len();
    let outputs = model.action_names.len();
    if model.hidden == 0 {
        let limit = (6.0 / (inputs + outputs) as f64).sqrt();
        let row = inputs + 1;
        for a in 0..outputs {
            for i in 1..row {
                model.parameters[a * row + i] = ((rng.next_unit() * 2.0 - 1.0) * limit) as f32;
            }
        }
    } else {
        let limit_h = (6.0 / (inputs + model.hidden) as f64).sqrt();
        let h_row = inputs + 1;
        for h in 0..model.hidden {
            for i in 1..h_row {
                model.parameters[h * h_row + i] = ((rng.next_unit() * 2.0 - 1.0) * limit_h) as f32;
            }
        }
        let out_start = model.hidden * h_row;
        let limit_o = (6.0 / (model.hidden + outputs) as f64).sqrt();
        let o_row = model.hidden + 1;
        for a in 0..outputs {
            for j in 1..o_row {
                model.parameters[out_start + a * o_row + j] =
                    ((rng.next_unit() * 2.0 - 1.0) * limit_o) as f32;
            }
        }
    }
}

/// Deterministic Xavier/Glorot uniform initialization for Operations policies.
pub fn new_model(hidden: usize, seed: u64) -> Result<DensePolicy, CoreError> {
    let mut model = zeroed_model(hidden)?;
    xavier_init(&mut model, seed ^ 0x4f50_535f_504f_4c59);
    model.validate()?;
    Ok(model)
}

/// Deterministic Xavier/Glorot uniform initialization for Operations value critics.
pub fn new_critic(hidden: usize, seed: u64) -> Result<DensePolicy, CoreError> {
    let mut critic = DensePolicy::zeroed(
        OPERATIONS_POLICY_SCHEMA,
        INPUT_NAMES.iter().map(|n| (*n).to_owned()).collect(),
        vec!["value".into()],
        hidden,
    )?;
    xavier_init(&mut critic, seed ^ 0x4f50_535f_4352_4954);
    critic.validate()?;
    Ok(critic)
}

/// Identity model: `logit(a) = margin * baseline_a`. Reproduces the scripted
/// baseline greedily via the explicit baseline one-hot inputs.
pub fn identity_model_with_margin(margin: f32) -> Result<DensePolicy, CoreError> {
    if !margin.is_finite() || !(0.0..=MAX_MARGIN).contains(&margin) {
        return Err(CoreError::InvalidInput);
    }
    let mut model = zeroed_model(0)?;
    let row = FEATURE_COUNT + 1;
    for action in 0..ACTION_COUNT {
        model.parameters[action * row + 1 + BASELINE_OFFSET + action] = margin;
    }
    model.validate()?;
    Ok(model)
}

pub fn identity_model() -> Result<DensePolicy, CoreError> {
    identity_model_with_margin(IDENTITY_MARGIN)
}

pub fn model_logits_f64(model: &DensePolicy, inputs: &[f32]) -> Result<Vec<f64>, CoreError> {
    validate_model(model)?;
    if inputs.len() != model.input_names.len() || inputs.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidInput);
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
            return Err(CoreError::InvalidInput);
        }
        hidden_values.push(value);
    }
    let sources: Vec<f64> = if model.hidden == 0 {
        inputs.iter().map(|x| f64::from(*x)).collect()
    } else {
        hidden_values
    };
    let mut logits = Vec::with_capacity(model.action_names.len());
    for _ in &model.action_names {
        let mut value = f64::from(model.parameters[offset]);
        offset += 1;
        for source in &sources {
            value += f64::from(model.parameters[offset]) * source;
            offset += 1;
        }
        if !value.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        logits.push(value);
    }
    Ok(logits)
}

fn check_mask(mask: &[bool; ACTION_COUNT]) -> Result<(), CoreError> {
    mask[ACTION_DEFER]
        .then_some(())
        .ok_or(CoreError::InvalidInput)
}

pub fn masked_log_probabilities(
    logits: &[f32],
    mask: &[bool; ACTION_COUNT],
) -> Result<[f64; ACTION_COUNT], CoreError> {
    masked_log_probabilities_f64(
        &logits.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(),
        mask,
    )
}

pub fn masked_log_probabilities_f64(
    logits: &[f64],
    mask: &[bool; ACTION_COUNT],
) -> Result<[f64; ACTION_COUNT], CoreError> {
    check_mask(mask)?;
    if logits.len() != ACTION_COUNT || logits.iter().any(|x| !x.is_finite()) {
        return Err(CoreError::InvalidInput);
    }
    let max = (0..ACTION_COUNT)
        .filter(|&i| mask[i])
        .map(|i| logits[i])
        .fold(f64::NEG_INFINITY, f64::max);
    let total: f64 = (0..ACTION_COUNT)
        .filter(|&i| mask[i])
        .map(|i| (logits[i] - max).exp())
        .sum();
    if !total.is_finite() || total <= 0.0 {
        return Err(CoreError::InvalidInput);
    }
    let log_total = total.ln();
    let mut out = [f64::NEG_INFINITY; ACTION_COUNT];
    for i in (0..ACTION_COUNT).filter(|&i| mask[i]) {
        out[i] = logits[i] - max - log_total;
    }
    Ok(out)
}

fn greedy_action(logits: &[f64], mask: &[bool; ACTION_COUNT]) -> usize {
    let mut best = ACTION_DEFER;
    for i in 1..ACTION_COUNT {
        if mask[i] && logits[i] > logits[best] {
            best = i;
        }
    }
    best
}

pub fn choose_action(
    logits: &[f32],
    mask: &[bool; ACTION_COUNT],
    teacher_action: usize,
    behavior: PolicyBehavior,
    rng: &mut OperationsRng,
) -> Result<(usize, f32), CoreError> {
    choose_action_f64(
        &logits.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(),
        mask,
        teacher_action,
        behavior,
        rng,
    )
}

fn choose_action_f64(
    logits: &[f64],
    mask: &[bool; ACTION_COUNT],
    teacher_action: usize,
    behavior: PolicyBehavior,
    rng: &mut OperationsRng,
) -> Result<(usize, f32), CoreError> {
    let logp = masked_log_probabilities_f64(logits, mask)?;
    if teacher_action >= ACTION_COUNT || !mask[teacher_action] {
        return Err(CoreError::InvalidInput);
    }
    let legal = mask.iter().filter(|m| **m).count();
    let action = if legal == 1 {
        ACTION_DEFER
    } else {
        match behavior {
            PolicyBehavior::Teacher => teacher_action,
            PolicyBehavior::Greedy => greedy_action(logits, mask),
            PolicyBehavior::Sampled => {
                let draw = rng.next_unit();
                let mut sum = 0.0;
                let mut last = ACTION_DEFER;
                let mut picked = None;
                for i in (0..ACTION_COUNT).filter(|&i| mask[i]) {
                    last = i;
                    sum += logp[i].exp();
                    if draw < sum {
                        picked = Some(i);
                        break;
                    }
                }
                picked.unwrap_or(last)
            }
        }
    };
    Ok((action, logp[action] as f32))
}

/// Evaluate `model` on `ctx` under `behavior`, returning a validated decision record.
pub fn decide_operations_action(
    model: &DensePolicy,
    ctx: &OperationsPolicyContext,
    behavior: PolicyBehavior,
    rng: &mut OperationsRng,
) -> Result<OperationsPolicyDecision, CoreError> {
    validate_model(model)?;
    let (slots, cands, _) = resolve_slots(ctx)?;
    let mask = action_mask_from(ctx, &slots, &cands);
    let teacher_action = baseline_action_from(ctx, &slots, &cands, &mask);
    let inputs = operations_features(ctx)?;
    let logits = model_logits_f64(model, &inputs)?;
    let (action, log_probability) =
        choose_action_f64(&logits, &mask, teacher_action, behavior, rng)?;
    let selected_objective = if action == ACTION_DEFER {
        None
    } else {
        slots[action - 1].as_ref().map(|r| r.id)
    };
    let decision = OperationsPolicyDecision {
        tick: ctx.tick,
        inputs: inputs.to_vec(),
        logits,
        mask,
        action,
        log_probability,
        teacher_action,
        behavior,
        selected_objective,
    };
    decision.validate()?;
    Ok(decision)
}

/// Model-free baseline decision (`Teacher` over zero logits).
pub fn baseline_decision(
    ctx: &OperationsPolicyContext,
) -> Result<OperationsPolicyDecision, CoreError> {
    let (slots, cands, _) = resolve_slots(ctx)?;
    let mask = action_mask_from(ctx, &slots, &cands);
    let teacher_action = baseline_action_from(ctx, &slots, &cands, &mask);
    let inputs = operations_features(ctx)?;
    let logits = vec![0.0; ACTION_COUNT];
    let mut rng = OperationsRng::new(0);
    let (action, log_probability) =
        choose_action_f64(&logits, &mask, teacher_action, PolicyBehavior::Teacher, &mut rng)?;
    let selected_objective = if action == ACTION_DEFER {
        None
    } else {
        slots[action - 1].as_ref().map(|r| r.id)
    };
    let decision = OperationsPolicyDecision {
        tick: ctx.tick,
        inputs: inputs.to_vec(),
        logits,
        mask,
        action,
        log_probability,
        teacher_action,
        behavior: PolicyBehavior::Teacher,
        selected_objective,
    };
    decision.validate()?;
    Ok(decision)
}
