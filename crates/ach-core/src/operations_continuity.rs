//! Operations plan-continuity policy (ACH-1291).
//!
//! Pure, deterministic mission revision/reassignment decision service over
//! existing [`MissionKey`], [`MissionReport`], and caller-supplied candidate
//! values and current-plan facts.
//!
//! Invariants:
//! - Never directly transfers units or mutates unit ownership tokens.
//! - A requested cancellation NEVER frees resources or units until an explicit
//!   owning-lifecycle Cancel/ACK barrier completes or terminal confirmation arrives.
//! - Unknown reports stay explicitly `Unknown` rather than inventing infeasibility.
//! - Protected-asset obligations are preserved across non-fatal score noise or
//!   merely tactical `AtRisk` reports while the protected asset remains live.

use crate::{
    CoreError, Feasibility, MissionId, MissionKey, MissionKind, MissionReport, MissionStatus,
    ResourceAmount, Tick, UnitId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Policy thresholds governing continuity vs revision/reassignment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContinuityConfig {
    /// Minimum commitment age (ticks) before discretionary value-based switching.
    pub min_commitment_age_ticks: u64,
    /// Net score multiplier (`(cand.score - cand.switch_cost) >= current * ratio`)
    /// required to overcome commitment hysteresis.
    pub score_hysteresis_ratio: f64,
    /// Minimum net score improvement required when pre-empting with an emergency.
    pub emergency_min_net_score: f64,
}

impl Default for ContinuityConfig {
    fn default() -> Self {
        Self {
            min_commitment_age_ticks: 90,
            score_hysteresis_ratio: 1.25,
            emergency_min_net_score: 0.0,
        }
    }
}

/// Owning-lifecycle cancellation barrier state reported by host/runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CancelBarrierState {
    None,
    /// Cancellation requested at `since`; resources and unit tokens STILL locked.
    CancelRequested {
        since: Tick,
        revision: u32,
    },
    /// Owning lifecycle acknowledged cancellation; resources and tokens may now release.
    CancelAcked {
        acked_at: Tick,
        revision: u32,
    },
}

/// Snapshot of the currently active Operations mission plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CurrentPlanFact {
    pub mission: MissionKey,
    pub kind: MissionKind,
    pub issued: Tick,
    pub expires: Tick,
    pub deadline: Tick,
    pub score: f64,
    pub protected_asset: Option<UnitId>,
    pub protected_asset_live: bool,
    pub target_present: bool,
    pub cancel_state: CancelBarrierState,
    pub held_units_count: usize,
    pub held_resources: ResourceAmount,
}

/// Timestamped, sequenced mission report to filter duplicates and out-of-order arrivals.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SequencedReport {
    pub observed_at: Tick,
    pub sequence: u64,
    pub report: MissionReport,
}

/// Candidate plan scored externally by caller (no dependency on ACH-1290 scorer).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanCandidate {
    pub mission_id: MissionId,
    pub kind: MissionKind,
    pub score: f64,
    pub switch_cost: f64,
    pub emergency: bool,
    pub protected_asset: Option<UnitId>,
    pub feasibility: Feasibility,
    pub expires: Tick,
    pub deadline: Tick,
}

/// Explicit cause explaining the continuity verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContinuityReason {
    InitialSelection,
    HysteresisHeld,
    ProtectedAssetHeld,
    TargetLost,
    MissionInfeasible,
    ObjectiveCompleted,
    CommitmentExpired,
    UrgentEmergencyThreat,
    SwitchThresholdCleared,
    AwaitingCancelAckBarrier,
    CancelAckClearedRelease,
    ReportUnknownHeld,
    NoFeasibleCandidate,
}

/// Pure continuity decision. Never issues unit transfers directly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ContinuityAction {
    Keep {
        mission: MissionKey,
        next_revision_hint: Option<u32>,
    },
    HoldUnknown {
        mission: MissionKey,
        observed_status: MissionStatus,
    },
    AdoptNew {
        mission_id: MissionId,
        revision: u32,
        net_score: f64,
    },
    RequestCancel {
        mission: MissionKey,
        barrier_revision: u32,
        units_still_locked: usize,
        resources_still_locked: ResourceAmount,
        pending_replacement: Option<MissionId>,
    },
    FinalizeRelease {
        mission: MissionKey,
        units_releasable: usize,
        resources_releasable: ResourceAmount,
        next_candidate: Option<MissionId>,
        next_revision: Option<u32>,
    },
    Idle,
}

/// Full decision record including commitment age, switch cost audit, and stale report counts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContinuityDecision {
    pub tick: Tick,
    pub action: ContinuityAction,
    pub reason: ContinuityReason,
    pub commitment_age_ticks: u64,
    pub switch_cost_evaluated: f64,
    pub effective_feasibility: Feasibility,
    pub duplicate_or_stale_reports_ignored: usize,
}

/// Input bundle for one continuity evaluation pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContinuityInput {
    pub now: Tick,
    pub current: Option<CurrentPlanFact>,
    pub reports: Vec<SequencedReport>,
    pub candidates: Vec<PlanCandidate>,
}

const MAX_INPUT_BATCH: usize = 4096;
const MAX_TRACKED_WATERMARKS: usize = 1024;
const MAX_TRACKED_REVISIONS: usize = 4096;

/// Stateful continuity policy engine tracking monotonic mission revisions and
/// per-mission report watermarks across out-of-order/duplicate observations.
/// Once the revision ledger is full, new mission IDs cannot be admitted to
/// this policy instance. Existing IDs retain their revision history.
#[derive(Debug, Default)]
pub struct PlanContinuityPolicy {
    config: ContinuityConfig,
    report_watermarks: BTreeMap<MissionKey, (Tick, u64, MissionReport)>,
    highest_revision: BTreeMap<MissionId, u32>,
    pending_cancel_barriers: BTreeMap<MissionKey, (u32, Tick)>,
    last_tick: Option<Tick>,
}

impl PlanContinuityPolicy {
    pub fn new(config: ContinuityConfig) -> Result<Self, CoreError> {
        if !config.score_hysteresis_ratio.is_finite()
            || config.score_hysteresis_ratio < 1.0
            || !config.emergency_min_net_score.is_finite()
            || config.emergency_min_net_score < 0.0
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            config,
            report_watermarks: BTreeMap::new(),
            highest_revision: BTreeMap::new(),
            pending_cancel_barriers: BTreeMap::new(),
            last_tick: None,
        })
    }

    /// Evaluate plan continuity without transferring any unit tokens or mutating
    /// resource reservations prior to owning-lifecycle confirmation.
    pub fn evaluate(&mut self, input: &ContinuityInput) -> Result<ContinuityDecision, CoreError> {
        validate_input(input)?;
        if self.last_tick.is_some_and(|prev| input.now < prev) {
            return Err(CoreError::InvalidInput);
        }

        let curr_key = input.current.as_ref().map(|c| c.mission);

        // Validate cancel barrier state against recorded transition barriers BEFORE mutating state.
        if let Some(curr) = &input.current {
            match self.highest_revision.get(&curr.mission.id) {
                Some(&highest)
                    if curr.mission.revision < highest
                        && !self.pending_cancel_barriers.contains_key(&curr.mission) =>
                {
                    return Err(CoreError::StaleRevision);
                }
                None if self.highest_revision.len() >= MAX_TRACKED_REVISIONS => {
                    return Err(CoreError::BudgetUnavailable);
                }
                _ => {}
            }
            match curr.cancel_state {
                CancelBarrierState::CancelRequested { since, revision } => {
                    if since < curr.issued || since > input.now {
                        return Err(CoreError::ConflictingRevision);
                    }
                    if let Some(&(expected, requested_at)) =
                        self.pending_cancel_barriers.get(&curr.mission)
                    {
                        if revision != expected || since < requested_at {
                            return Err(CoreError::ConflictingRevision);
                        }
                    } else {
                        let min_known = self
                            .highest_revision
                            .get(&curr.mission.id)
                            .copied()
                            .unwrap_or(0)
                            .max(curr.mission.revision);
                        if revision <= min_known {
                            return Err(CoreError::ConflictingRevision);
                        }
                    }
                }
                CancelBarrierState::CancelAcked { acked_at, revision } => {
                    let Some(&(expected, requested_at)) =
                        self.pending_cancel_barriers.get(&curr.mission)
                    else {
                        return Err(CoreError::ConflictingRevision);
                    };
                    if revision != expected || acked_at < requested_at || acked_at > input.now {
                        return Err(CoreError::ConflictingRevision);
                    }
                }
                CancelBarrierState::None => {}
            }
        }

        self.last_tick = Some(input.now);
        self.pending_cancel_barriers
            .retain(|key, _| curr_key.is_some_and(|ck| *key == ck));

        // 1. Ingest reports idempotently, discarding duplicates and out-of-order arrivals.
        let mut stale_ignored = 0usize;
        for seq in &input.reports {
            let stamp = (seq.observed_at, seq.sequence);
            match self.report_watermarks.get(&seq.report.mission) {
                Some((prev_t, prev_s, _)) if stamp <= (*prev_t, *prev_s) => {
                    stale_ignored += 1;
                }
                _ => {
                    self.report_watermarks.insert(
                        seq.report.mission,
                        (seq.observed_at, seq.sequence, seq.report.clone()),
                    );
                }
            }
        }
        self.prune_report_watermarks(curr_key);

        if let Some(mission) = curr_key {
            self.highest_revision
                .entry(mission.id)
                .and_modify(|r| *r = (*r).max(mission.revision))
                .or_insert(mission.revision);
        }

        // Best feasible replacement candidate (net score = score - switch_cost).
        let best_cand = pick_best_candidate(input.now, &input.candidates, |id| {
            self.proposed_next_revision(id)
        });

        // 2. If no active mission exists, propose adoption of best feasible candidate
        // without advancing revision on repeated polls prior to lifecycle confirmation.
        let Some(curr) = &input.current else {
            if let Some((cand, revision)) = best_cand {
                return Ok(ContinuityDecision {
                    tick: input.now,
                    action: ContinuityAction::AdoptNew {
                        mission_id: cand.mission_id,
                        revision,
                        net_score: cand.score - cand.switch_cost,
                    },
                    reason: ContinuityReason::InitialSelection,
                    commitment_age_ticks: 0,
                    switch_cost_evaluated: cand.switch_cost,
                    effective_feasibility: cand.feasibility,
                    duplicate_or_stale_reports_ignored: stale_ignored,
                });
            }
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::Idle,
                reason: ContinuityReason::NoFeasibleCandidate,
                commitment_age_ticks: 0,
                switch_cost_evaluated: 0.0,
                effective_feasibility: Feasibility::Unknown,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        };

        let next_revision = best_cand.map(|(_, revision)| revision);
        let best_cand = best_cand.map(|(candidate, _)| candidate);

        let age = input.now.0.saturating_sub(curr.issued.0);
        let latest_report = self
            .report_watermarks
            .get(&curr.mission)
            .map(|(_, _, r)| r.clone());
        let effective_feasibility = latest_report
            .as_ref()
            .map_or(Feasibility::Unknown, |r| r.feasibility);

        // 3. Enforce explicit Cancel/ACK barrier before releasing resources or adopting replacement.
        match curr.cancel_state {
            CancelBarrierState::CancelAcked { .. } => {
                return Ok(ContinuityDecision {
                    tick: input.now,
                    action: ContinuityAction::FinalizeRelease {
                        mission: curr.mission,
                        units_releasable: curr.held_units_count,
                        resources_releasable: curr.held_resources,
                        next_candidate: best_cand.map(|c| c.mission_id),
                        next_revision,
                    },
                    reason: ContinuityReason::CancelAckClearedRelease,
                    commitment_age_ticks: age,
                    switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                    effective_feasibility,
                    duplicate_or_stale_reports_ignored: stale_ignored,
                });
            }
            CancelBarrierState::CancelRequested { since, revision } => {
                self.pending_cancel_barriers
                    .insert(curr.mission, (revision, since));
                self.highest_revision
                    .entry(curr.mission.id)
                    .and_modify(|r| *r = (*r).max(revision))
                    .or_insert(revision);
                // Resources & units remain locked until lifecycle ACKs! Do NOT adopt next plan yet.
                return Ok(ContinuityDecision {
                    tick: input.now,
                    action: ContinuityAction::RequestCancel {
                        mission: curr.mission,
                        barrier_revision: revision,
                        units_still_locked: curr.held_units_count,
                        resources_still_locked: curr.held_resources,
                        pending_replacement: best_cand.map(|c| c.mission_id),
                    },
                    reason: ContinuityReason::AwaitingCancelAckBarrier,
                    commitment_age_ticks: age,
                    switch_cost_evaluated: 0.0,
                    effective_feasibility,
                    duplicate_or_stale_reports_ignored: stale_ignored,
                });
            }
            CancelBarrierState::None => {}
        }

        // 4. Terminal lifecycle confirmation from report -> owning lifecycle permits release.
        if let Some(ref rep) = latest_report
            && rep.status.terminal()
        {
            let reason = if rep.status == MissionStatus::Completed {
                ContinuityReason::ObjectiveCompleted
            } else {
                ContinuityReason::MissionInfeasible
            };
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::FinalizeRelease {
                    mission: curr.mission,
                    units_releasable: curr.held_units_count,
                    resources_releasable: curr.held_resources,
                    next_candidate: best_cand.map(|c| c.mission_id),
                    next_revision,
                },
                reason,
                commitment_age_ticks: age,
                switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                effective_feasibility: rep.feasibility,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        // 5. Mandatory termination checks: target lost, infeasible report, or expired commitment.
        let target_lost = curr.protected_asset.is_some() && !curr.protected_asset_live
            || (curr.protected_asset.is_none() && !curr.target_present);
        if target_lost {
            let barrier_rev = self.ensure_cancel_barrier_revision(curr.mission, input.now)?;
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::RequestCancel {
                    mission: curr.mission,
                    barrier_revision: barrier_rev,
                    units_still_locked: curr.held_units_count,
                    resources_still_locked: curr.held_resources,
                    pending_replacement: best_cand.map(|c| c.mission_id),
                },
                reason: ContinuityReason::TargetLost,
                commitment_age_ticks: age,
                switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                effective_feasibility,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        if latest_report
            .as_ref()
            .is_some_and(|r| r.feasibility == Feasibility::Infeasible)
        {
            let barrier_rev = self.ensure_cancel_barrier_revision(curr.mission, input.now)?;
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::RequestCancel {
                    mission: curr.mission,
                    barrier_revision: barrier_rev,
                    units_still_locked: curr.held_units_count,
                    resources_still_locked: curr.held_resources,
                    pending_replacement: best_cand.map(|c| c.mission_id),
                },
                reason: ContinuityReason::MissionInfeasible,
                commitment_age_ticks: age,
                switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                effective_feasibility: Feasibility::Infeasible,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        if input.now >= curr.expires || input.now >= curr.deadline {
            let barrier_rev = self.ensure_cancel_barrier_revision(curr.mission, input.now)?;
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::RequestCancel {
                    mission: curr.mission,
                    barrier_revision: barrier_rev,
                    units_still_locked: curr.held_units_count,
                    resources_still_locked: curr.held_resources,
                    pending_replacement: best_cand.map(|c| c.mission_id),
                },
                reason: ContinuityReason::CommitmentExpired,
                commitment_age_ticks: age,
                switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                effective_feasibility,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        // 6. Unknown report fails safe into explicit Unknown hold rather than spuriously dropping plan.
        if let Some(ref rep) = latest_report
            && rep.feasibility == Feasibility::Unknown
            && !matches!(best_cand, Some(c) if c.emergency && (c.score - c.switch_cost) >= self.config.emergency_min_net_score)
        {
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::HoldUnknown {
                    mission: curr.mission,
                    observed_status: rep.status,
                },
                reason: ContinuityReason::ReportUnknownHeld,
                commitment_age_ticks: age,
                switch_cost_evaluated: 0.0,
                effective_feasibility: Feasibility::Unknown,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        // 7. Protected-asset obligation: do not abandon a live defended asset for non-emergency score changes.
        if curr.protected_asset.is_some()
            && curr.protected_asset_live
            && !matches!(
                best_cand,
                Some(c)
                    if c.emergency
                        && (c.score - c.switch_cost) >= self.config.emergency_min_net_score
                        && c.protected_asset != curr.protected_asset
            )
        {
            return Ok(ContinuityDecision {
                tick: input.now,
                action: ContinuityAction::Keep {
                    mission: curr.mission,
                    next_revision_hint: self.proposed_next_revision(curr.mission.id),
                },
                reason: ContinuityReason::ProtectedAssetHeld,
                commitment_age_ticks: age,
                switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
                effective_feasibility,
                duplicate_or_stale_reports_ignored: stale_ignored,
            });
        }

        // 8. Check urgent emergency or mature hysteresis-cleared switch.
        if let Some(cand) = best_cand
            && cand.mission_id != curr.mission.id
        {
            let net_score = cand.score - cand.switch_cost;
            if cand.emergency && net_score >= self.config.emergency_min_net_score {
                let barrier_rev = self.ensure_cancel_barrier_revision(curr.mission, input.now)?;
                return Ok(ContinuityDecision {
                    tick: input.now,
                    action: ContinuityAction::RequestCancel {
                        mission: curr.mission,
                        barrier_revision: barrier_rev,
                        units_still_locked: curr.held_units_count,
                        resources_still_locked: curr.held_resources,
                        pending_replacement: Some(cand.mission_id),
                    },
                    reason: ContinuityReason::UrgentEmergencyThreat,
                    commitment_age_ticks: age,
                    switch_cost_evaluated: cand.switch_cost,
                    effective_feasibility,
                    duplicate_or_stale_reports_ignored: stale_ignored,
                });
            }

            let threshold_cleared = if curr.score == 0.0 {
                net_score > 0.0
            } else {
                net_score >= curr.score * self.config.score_hysteresis_ratio
            };
            if age >= self.config.min_commitment_age_ticks && threshold_cleared {
                let barrier_rev = self.ensure_cancel_barrier_revision(curr.mission, input.now)?;
                return Ok(ContinuityDecision {
                    tick: input.now,
                    action: ContinuityAction::RequestCancel {
                        mission: curr.mission,
                        barrier_revision: barrier_rev,
                        units_still_locked: curr.held_units_count,
                        resources_still_locked: curr.held_resources,
                        pending_replacement: Some(cand.mission_id),
                    },
                    reason: ContinuityReason::SwitchThresholdCleared,
                    commitment_age_ticks: age,
                    switch_cost_evaluated: cand.switch_cost,
                    effective_feasibility,
                    duplicate_or_stale_reports_ignored: stale_ignored,
                });
            }
        }

        // Default: keep active plan, preventing priority/score noise churn.
        Ok(ContinuityDecision {
            tick: input.now,
            action: ContinuityAction::Keep {
                mission: curr.mission,
                next_revision_hint: self.proposed_next_revision(curr.mission.id),
            },
            reason: ContinuityReason::HysteresisHeld,
            commitment_age_ticks: age,
            switch_cost_evaluated: best_cand.map_or(0.0, |c| c.switch_cost),
            effective_feasibility,
            duplicate_or_stale_reports_ignored: stale_ignored,
        })
    }

    fn proposed_next_revision(&self, mission: MissionId) -> Option<u32> {
        match self.highest_revision.get(&mission) {
            Some(revision) => revision.checked_add(1),
            None => (self.highest_revision.len() < MAX_TRACKED_REVISIONS).then_some(1),
        }
    }

    fn ensure_cancel_barrier_revision(
        &mut self,
        mission: MissionKey,
        now: Tick,
    ) -> Result<u32, CoreError> {
        if let Some(&(rev, _)) = self.pending_cancel_barriers.get(&mission) {
            return Ok(rev);
        }
        let next = self
            .proposed_next_revision(mission.id)
            .ok_or(CoreError::InvalidInput)?;
        self.highest_revision.insert(mission.id, next);
        self.pending_cancel_barriers.insert(mission, (next, now));
        Ok(next)
    }

    fn prune_report_watermarks(&mut self, curr_key: Option<MissionKey>) {
        if self.report_watermarks.len() > MAX_TRACKED_WATERMARKS {
            let mut evictable: Vec<(bool, Tick, u64, MissionKey)> = self
                .report_watermarks
                .iter()
                .filter(|(k, _)| Some(**k) != curr_key)
                .map(|(k, (t, s, r))| (!r.status.terminal(), *t, *s, *k))
                .collect();
            evictable.sort();
            let to_remove = self.report_watermarks.len() - MAX_TRACKED_WATERMARKS;
            for (_, _, _, k) in evictable.into_iter().take(to_remove) {
                self.report_watermarks.remove(&k);
            }
        }
    }
}

fn pick_best_candidate(
    now: Tick,
    candidates: &[PlanCandidate],
    next_revision: impl Fn(MissionId) -> Option<u32>,
) -> Option<(&PlanCandidate, u32)> {
    candidates
        .iter()
        .filter(|c| {
            c.mission_id.0 != 0
                && c.feasibility != Feasibility::Infeasible
                && c.feasibility != Feasibility::Unknown
                && now < c.expires
                && now < c.deadline
        })
        .filter_map(|candidate| next_revision(candidate.mission_id).map(|rev| (candidate, rev)))
        .max_by(|(a, _), (b, _)| {
            let net_a = a.score - a.switch_cost;
            let net_b = b.score - b.switch_cost;
            a.emergency
                .cmp(&b.emergency)
                .then_with(|| net_a.total_cmp(&net_b))
                .then_with(|| b.mission_id.cmp(&a.mission_id))
        })
}

fn validate_input(input: &ContinuityInput) -> Result<(), CoreError> {
    if input.reports.len() > MAX_INPUT_BATCH || input.candidates.len() > MAX_INPUT_BATCH {
        return Err(CoreError::InvalidInput);
    }
    if let Some(curr) = &input.current {
        if curr.mission.id.0 == 0
            || curr.mission.revision == 0
            || !curr.score.is_finite()
            || curr.score < 0.0
            || !curr.held_resources.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        match curr.cancel_state {
            CancelBarrierState::CancelRequested { revision: 0, .. }
            | CancelBarrierState::CancelAcked { revision: 0, .. } => {
                return Err(CoreError::InvalidInput);
            }
            _ => {}
        }
    }
    for cand in &input.candidates {
        if cand.mission_id.0 == 0
            || !cand.score.is_finite()
            || cand.score < 0.0
            || !cand.switch_cost.is_finite()
            || cand.switch_cost < 0.0
        {
            return Err(CoreError::InvalidInput);
        }
    }
    Ok(())
}
