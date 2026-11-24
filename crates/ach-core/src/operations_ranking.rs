//! Deterministic Operations objective-ranking baseline (ACH-1290).
//!
//! Pure, bounded ($O(N \log N)$, $N \le 64$) candidate scorer over actor-legal
//! theater facts. Represents `DefendAsset`, `Raid`, `Recon`, and `Defer`
//! alternatives without forcing any objective to be actionable.
//!
//! Invariants:
//! - Unknown enemy identity NEVER collapses to zero threat.
//! - Unknown route feasibility NEVER collapses to instant delivery (`0.0` ETA).
//! - Permutation invariant deterministic sorting and tie breaking.
//! - Returns unmet capability needs descriptively without allocating units,
//!   mutating mission revisions, or granting resource/unit authorizations.

use crate::capability_supply::Capability;
use crate::{CoreError, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Bounded candidate pool per evaluation pass.
pub const MAX_CANDIDATE_OBJECTIVES: usize = 64;
/// Maximum declared capabilities per candidate objective.
pub const MAX_CAPABILITY_NEEDS: usize = 8;

/// Identifier for one candidate theater objective.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectiveId(pub u64);

/// Alternative objective archetypes evaluated by Operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveKind {
    DefendAsset,
    Raid,
    Recon,
    Defer,
}

/// Configuration weights and conservative uncertainty priors.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankingConfig {
    /// Threat floor multiplier added to `known_threat_value` (or unit baseline) when
    /// enemy composition/identity is unknown (`enemy_identity_known == false`).
    pub unknown_enemy_threat_floor: f64,
    /// Relative risk weight deducted per unit of threat/required-force mismatch.
    pub threat_risk_weight: f64,
    /// Conservative prior applied to an unknown travel ETA, uncertain route,
    /// or unknown delivery ETA. Unknown travel and delivery are accounted separately.
    pub unknown_route_travel_seconds: f64,
    /// Score penalty multiplier for unknown route, travel, or delivery timing.
    pub unknown_route_score_penalty: f64,
    /// Weight multiplied by `(1 + urgency * urgent_defense_boost)` on critical defense.
    pub critical_defense_boost: f64,
    /// Minimum net score above which an objective beats baseline `Defer`.
    pub defer_baseline_score: f64,
}

impl Default for RankingConfig {
    fn default() -> Self {
        Self {
            unknown_enemy_threat_floor: 250.0,
            threat_risk_weight: 0.45,
            unknown_route_travel_seconds: 35.0,
            unknown_route_score_penalty: 0.35,
            critical_defense_boost: 2.25,
            defer_baseline_score: 0.05,
        }
    }
}

/// Actor-legal theater objective candidate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveCandidate {
    pub id: ObjectiveId,
    pub kind: ObjectiveKind,
    /// Strategic theater value if accomplished (0.0 for irrelevant sectors).
    pub strategic_value: f64,
    /// Non-zero for named critical assets facing active pressure.
    pub critical_defense_urgency: u8,
    pub protected_asset: Option<UnitId>,
    pub deadline: Tick,
    pub required_force_value: f64,
    pub required_capabilities: Vec<Capability>,
    /// Currently available capabilities applicable to this objective (at most [`MAX_CAPABILITY_NEEDS`]).
    pub matched_capabilities: Vec<Capability>,
    /// `None` means unknown travel ETA (conservative penalty applied, never 0.0).
    pub travel_eta_seconds: Option<f64>,
    /// `None` means unknown delivery/reinforcement ETA.
    pub delivery_eta_seconds: Option<f64>,
    pub route_known_feasible: Option<bool>,
    pub enemy_identity_known: bool,
    pub known_threat_value: f64,
    /// Switching/abandonment penalty incurred if choosing this replaces or drops obligation.
    pub abandonment_cost: f64,
}

/// Full input bundle to [`rank_objectives`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankingInput {
    pub now: Tick,
    /// Actor-known ready force value available to commit.
    pub available_force_value: f64,
    pub candidates: Vec<ObjectiveCandidate>,
}

/// Actionability status of one ranked candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnactionableReason {
    ImpossibleDeadline,
    RouteInfeasible,
    IrrelevantSector,
    InsufficientForce,
    MissingCapability,
    BelowDeferThreshold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actionability {
    Actionable,
    HoldDefer,
    Unactionable(UnactionableReason),
}

/// Explicit missing force/capability demand surfaced for existing authorization services.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UnmetCapabilityNeed {
    pub objective: ObjectiveId,
    pub missing_capabilities: Vec<Capability>,
    pub unmet_force_value: f64,
    pub effective_eta_seconds: f64,
}

/// Detailed score breakdown & explanation for one candidate objective.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankedObjective {
    pub id: ObjectiveId,
    pub kind: ObjectiveKind,
    pub actionability: Actionability,
    pub net_score: f64,
    pub value_per_second: f64,
    pub effective_eta_seconds: f64,
    pub effective_threat_value: f64,
    pub uncertainty_penalty: f64,
    pub abandonment_penalty: f64,
    pub deadline: Tick,
    pub unmet_need: Option<UnmetCapabilityNeed>,
    pub explanation: String,
}

/// Bounded deterministic ranking output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RankingReport {
    pub tick: Tick,
    pub ranked: Vec<RankedObjective>,
    pub top_actionable: Option<ObjectiveId>,
    pub recommended_defer: bool,
}

/// Deterministically rank candidate objectives in $O(N \log N)$ time ($N \le 64$).
/// Each candidate is evaluated independently against the same available force.
pub fn rank_objectives(
    config: &RankingConfig,
    input: &RankingInput,
) -> Result<RankingReport, CoreError> {
    validate(config, input)?;

    let mut ranked = Vec::with_capacity(input.candidates.len());
    for cand in &input.candidates {
        ranked.push(score_one(config, input.now, input.available_force_value, cand)?);
    }

    // Permutation-invariant deterministic ordering:
    // 1. Actionability class (Actionable > HoldDefer > Unactionable)
    // 2. Higher net_score
    // 3. Tighter deadline (earlier Tick)
    // 4. Lower effective ETA
    // 5. Lower ObjectiveId
    ranked.sort_by(|a, b| {
        actionability_rank(b.actionability)
            .cmp(&actionability_rank(a.actionability))
            .then_with(|| b.net_score.total_cmp(&a.net_score))
            .then_with(|| a.deadline.cmp(&b.deadline))
            .then_with(|| a.effective_eta_seconds.total_cmp(&b.effective_eta_seconds))
            .then_with(|| a.id.cmp(&b.id))
    });

    let top = ranked.first();
    let top_actionable = top
        .filter(|r| r.actionability == Actionability::Actionable)
        .map(|r| r.id);
    let recommended_defer = top_actionable.is_none();

    Ok(RankingReport {
        tick: input.now,
        ranked,
        top_actionable,
        recommended_defer,
    })
}

fn actionability_rank(a: Actionability) -> u8 {
    match a {
        Actionability::Actionable => 2,
        Actionability::HoldDefer => 1,
        Actionability::Unactionable(_) => 0,
    }
}

fn score_one(
    cfg: &RankingConfig,
    now: Tick,
    available_force: f64,
    c: &ObjectiveCandidate,
) -> Result<RankedObjective, CoreError> {
    if c.kind == ObjectiveKind::Defer {
        return Ok(RankedObjective {
            id: c.id,
            kind: c.kind,
            actionability: Actionability::HoldDefer,
            net_score: cfg.defer_baseline_score.max(c.strategic_value),
            value_per_second: 0.0,
            effective_eta_seconds: 0.0,
            effective_threat_value: 0.0,
            uncertainty_penalty: 0.0,
            abandonment_penalty: 0.0,
            deadline: c.deadline,
            unmet_need: None,
            explanation: "explicit defer alternative keeps forces uncommitted when candidates are risky, impossible, or irrelevant".into(),
        });
    }

    // 1. Travel & delivery ETA: unknown NEVER becomes instant (0.0).
    let travel_eta = match c.route_known_feasible {
        Some(true) => c
            .travel_eta_seconds
            .unwrap_or(cfg.unknown_route_travel_seconds),
        None => c
            .travel_eta_seconds
            .map_or(cfg.unknown_route_travel_seconds, |t| {
                t.max(cfg.unknown_route_travel_seconds)
            }),
        Some(false) => cfg.unknown_route_travel_seconds,
    };
    let delivery_eta = c
        .delivery_eta_seconds
        .unwrap_or(cfg.unknown_route_travel_seconds);
    let effective_eta = travel_eta + delivery_eta;
    let route_unknown = c.route_known_feasible.is_none()
        || c.travel_eta_seconds.is_none()
        || c.delivery_eta_seconds.is_none();

    // 2. Threat & uncertainty: unknown enemy NEVER becomes zero threat.
    let effective_threat = if c.enemy_identity_known {
        c.known_threat_value
    } else {
        c.known_threat_value.max(cfg.unknown_enemy_threat_floor)
            + cfg.unknown_enemy_threat_floor * 0.25
    };
    let mut uncertainty_penalty = 0.0;
    if !c.enemy_identity_known {
        uncertainty_penalty += cfg.unknown_enemy_threat_floor * 0.05;
    }
    if route_unknown {
        uncertainty_penalty += c.strategic_value * cfg.unknown_route_score_penalty;
    }

    // 3. Capability and force shortfall check.
    let missing_caps: Vec<Capability> = c
        .required_capabilities
        .iter()
        .copied()
        .filter(|req| !c.matched_capabilities.contains(req))
        .collect();
    let force_shortfall = (c.required_force_value - available_force).max(0.0);
    let unmet_need = if !missing_caps.is_empty() || force_shortfall > 1e-6 {
        Some(UnmetCapabilityNeed {
            objective: c.id,
            missing_capabilities: missing_caps.clone(),
            unmet_force_value: force_shortfall,
            effective_eta_seconds: effective_eta,
        })
    } else {
        None
    };

    // 4. Time window & deadline feasibility.
    let remaining_ticks = c.deadline.0.saturating_sub(now.0);
    let remaining_secs = remaining_ticks as f64 / 30.0;
    let eta_ticks = (effective_eta * 30.0).ceil();
    let deadline_impossible = now.0 >= c.deadline.0
        || !eta_ticks.is_finite()
        || eta_ticks >= u64::MAX as f64
        || now.0.saturating_add(eta_ticks as u64) >= c.deadline.0;

    let defense_mult = if c.kind == ObjectiveKind::DefendAsset && c.protected_asset.is_some() {
        1.0 + f64::from(c.critical_defense_urgency) * cfg.critical_defense_boost
    } else {
        1.0
    };
    let time_denom = effective_eta.max(1.0);
    let urgency_tightness = if remaining_secs > effective_eta {
        1.0 + (10.0 / (remaining_secs - effective_eta).max(1.0)).min(2.0)
    } else {
        0.0
    };
    let value_per_second = (c.strategic_value * defense_mult * urgency_tightness) / time_denom;
    let threat_mismatch = (effective_threat - available_force).max(0.0) * cfg.threat_risk_weight
        + effective_threat * 0.02;
    let raw_net = value_per_second - threat_mismatch - uncertainty_penalty - c.abandonment_cost;

    // 5. Determine actionability honestly.
    let (actionability, explanation) = if c.route_known_feasible == Some(false) {
        (
            Actionability::Unactionable(UnactionableReason::RouteInfeasible),
            "route feasibility is blocked/infeasible".to_string(),
        )
    } else if deadline_impossible {
        (
            Actionability::Unactionable(UnactionableReason::ImpossibleDeadline),
            "effective travel/delivery ETA meets or exceeds deadline".to_string(),
        )
    } else if c.strategic_value <= 0.0 {
        (
            Actionability::Unactionable(UnactionableReason::IrrelevantSector),
            "zero strategic value (irrelevant sector/high ground rejected)".to_string(),
        )
    } else if !missing_caps.is_empty() {
        (
            Actionability::Unactionable(UnactionableReason::MissingCapability),
            "required actor capabilities missing from available forces".to_string(),
        )
    } else if force_shortfall > 1e-6 {
        (
            Actionability::Unactionable(UnactionableReason::InsufficientForce),
            "available force below required threshold; unmet shortfall surfaced".to_string(),
        )
    } else if raw_net <= cfg.defer_baseline_score {
        (
            Actionability::Unactionable(UnactionableReason::BelowDeferThreshold),
            "risk, uncertainty, or abandonment cost outweighs expected value over time".to_string(),
        )
    } else {
        (
            Actionability::Actionable,
            "actionable within deadline, force, and uncertainty bounds".to_string(),
        )
    };

    Ok(RankedObjective {
        id: c.id,
        kind: c.kind,
        actionability,
        net_score: raw_net,
        value_per_second,
        effective_eta_seconds: effective_eta,
        effective_threat_value: effective_threat,
        uncertainty_penalty,
        abandonment_penalty: c.abandonment_cost,
        deadline: c.deadline,
        unmet_need,
        explanation,
    })
}

fn validate(cfg: &RankingConfig, input: &RankingInput) -> Result<(), CoreError> {
    if ![
        cfg.unknown_enemy_threat_floor,
        cfg.threat_risk_weight,
        cfg.unknown_route_travel_seconds,
        cfg.unknown_route_score_penalty,
        cfg.critical_defense_boost,
        cfg.defer_baseline_score,
    ]
    .iter()
    .all(|v| v.is_finite() && *v >= 0.0)
        || cfg.unknown_enemy_threat_floor <= 0.0
        || cfg.unknown_route_travel_seconds <= 0.0
    {
        return Err(CoreError::InvalidInput);
    }
    if input.candidates.len() > MAX_CANDIDATE_OBJECTIVES
        || !input.available_force_value.is_finite()
        || input.available_force_value < 0.0
    {
        return Err(CoreError::InvalidInput);
    }
    let mut ids = BTreeSet::new();
    for c in &input.candidates {
        if c.id.0 == 0 || !ids.insert(c.id) {
            return Err(CoreError::InvalidInput);
        }
        if c.required_capabilities.len() > MAX_CAPABILITY_NEEDS
            || c.matched_capabilities.len() > MAX_CAPABILITY_NEEDS
        {
            return Err(CoreError::InvalidInput);
        }
        if ![
            c.strategic_value,
            c.required_force_value,
            c.known_threat_value,
            c.abandonment_cost,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
        {
            return Err(CoreError::InvalidInput);
        }
        if c.travel_eta_seconds
            .is_some_and(|t| !t.is_finite() || t < 0.0)
            || c.delivery_eta_seconds
                .is_some_and(|t| !t.is_finite() || t < 0.0)
        {
            return Err(CoreError::InvalidInput);
        }
    }
    Ok(())
}
