//! Training reward profiles (ACH-849).
//!
//! `Legacy` is the frozen `score_outcome` contract and is the default, so
//! existing configs, fingerprints, checkpoints and campaigns are unchanged.
//!
//! `SuccessTimeV1` keeps the Legacy goal ordering and adds one bounded,
//! non-negative bonus for finishing a *requested Raid or Withdraw* earlier,
//! measured by the referee's first objective-success tick (ACH-850), plus two
//! small corrections that make the bonus safe to add:
//!
//! ```text
//! N      = max(initial_combat, 1)
//! B      = 3 / N                               (time budget)
//! credit = min(surviving_units, N - losses)    (reinforcements never erase a loss)
//! excess = max(losses - initial_combat, 0)     (losses beyond the whole roster)
//! debt   = (12 / N) * excess                   (ACH-853, see below)
//! total  = 1000 * qualified_goal               (Withdraw gate uses `credit`)
//!        + 12 * clamp(credit / N, 0, 1) - debt (the `survival` component)
//!        +  8 * protected_asset_health
//!        + 20 * retained_raid_damage
//!        + B * (1 - completion / window)       (time bonus; 0 unless eligible)
//!        - (min(actions / 250, 3) / 12) * B    (action tie-breaker, at most B / 4)
//! ```
//!
//! `window = min(deadline, expires) - issue_tick` and
//! `completion = objective_success_tick - issue_tick`.
//!
//! # Excess-loss debt (ACH-853)
//!
//! `credit` saturates at zero once `losses >= N`, so with reinforcements two
//! outcomes with losses `N` and `N + 1` (and equal survivors) would both earn
//! zero survival reward and the faster one could win from the time bonus. The
//! `survival` component therefore also subtracts `12 / N` for every combat
//! loss beyond the initial roster. `survival` can be negative (down to
//! `-(12 / N) * excess`); it is still one component, so
//! `primary + survival + protected_asset + raid_progress + time_bonus -
//! action_penalty == total` holds exactly. Every additional loss, at any loss
//! count, then costs at least `12 / N`, strictly more than the largest
//! possible time-plus-action advantage `B + B / 4 = 3.75 / N`. Below the
//! roster (`losses <= N`) the debt is zero and the ACH-849 formula is unchanged.

use super::{goal_qualified, raid_progress_reward, score_outcome};
use ach_core::{MissionKind, MissionStatus};
use ach_minibar::SideOutcome;
use serde::{Deserialize, Serialize};

/// Tick at which `EpisodeConfig` issues the single requested mission: the
/// operations controller creates the order on the first actor poll (tick 0).
pub const ISSUE_TICK: u64 = 0;
/// Numerator of the per-episode time budget `B = 3 / max(initial_combat, 1)`:
/// strictly below one casualty (`12 / N`) even with the maximum action credit.
pub const TIME_BUDGET_NUMERATOR: f64 = 3.0;
/// The legacy action penalty (cap 3) is divided by this, bounding the new
/// profile's penalty at `B / 4`.
pub const ACTION_PENALTY_DIVISOR: f64 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardProfile {
    /// The frozen `score_outcome` contract; omitted from serialized configs.
    #[default]
    Legacy,
    /// Legacy ordering plus the bounded successful-completion time bonus.
    SuccessTimeV1,
    /// Opt-in source-cost combat preservation; metal + energy / 60.
    ResourceValueV1,
    /// Resource value with referee-confirmed completion for named Raid kills.
    ResourceValueV2,
    /// V2 with loss-aware 75% combat-value retention on every mission, and
    /// per-side action accounting. This is a conservative policy threshold,
    /// not a universal definition of an acceptable tactical sacrifice.
    ResourceValueV3,
}

impl RewardProfile {
    /// Frozen profiles retain their historical episode-wide action count.
    /// New contracts can opt into per-side accounting explicitly.
    pub fn uses_side_action_count(self) -> bool {
        self == Self::ResourceValueV3
    }

    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }

    pub(crate) fn uses_resource_value(self) -> bool {
        matches!(self, Self::ResourceValueV1 | Self::ResourceValueV2 | Self::ResourceValueV3)
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::SuccessTimeV1 => "success_time_v1",
            Self::ResourceValueV1 => "resource_value_v1",
            Self::ResourceValueV2 => "resource_value_v2",
            Self::ResourceValueV3 => "resource_value_v3",
        }
    }
}

/// Typed clock facts for one controlled side of one finished episode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SuccessClock {
    /// First referee objective-success tick (`objective_success_ticks[side]`).
    pub success_tick: Option<u64>,
    /// Tick the requested order was issued (always `ISSUE_TICK` today).
    pub issue_tick: u64,
    /// Requested mission deadline (`BotConfig::deadline`).
    pub deadline: u64,
    /// Requested mission expiry (`BotConfig::expires`).
    pub expires: u64,
    /// Ticks the episode actually ran.
    pub episode_ticks: u64,
}

/// Why a time bonus was or was not paid. Visible in diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeBonusStatus {
    Awarded,
    ProfileLegacy,
    /// Requested mission is not Raid or Withdraw (Hold/Defend/Delay are durations).
    MissionIneligible,
    /// The final retained mission differs from the requested mission.
    MissionMismatch,
    /// Final retained goal qualification failed.
    NotQualified,
    /// Actor and referee do not both report completion.
    ActorRefereeDisagreement,
    ClockMissing,
    /// Reversed/zero window, tick before issue, or tick after the episode end.
    ClockInvalid,
    /// Success tick later than the requested effective deadline.
    OutOfDeadline,
    ResourceAccountingInvalid,
}

/// Named reward components for one side of one episode.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RewardComponents {
    pub profile: RewardProfile,
    pub primary: f64,
    /// `12 * clamp(credit / N, 0, 1) - excess_loss_debt` (can be negative).
    pub survival: f64,
    pub protected_asset: f64,
    pub raid_progress: f64,
    pub time_bonus: f64,
    /// Positive magnitude that is subtracted from `total`.
    pub action_penalty: f64,
    pub total: f64,
    /// Informational, already inside `survival` (not subtracted again):
    /// `(12 / N) * max(losses - initial_combat, 0)`; 0 for Legacy.
    pub excess_loss_debt: f64,
    /// `B`, the maximum time bonus for this episode (0 for Legacy).
    pub time_budget: f64,
    /// `completion / window` when a bonus was assessed and awarded.
    pub time_fraction: Option<f64>,
    pub time_status: TimeBonusStatus,
    pub credited_survivors: usize,
    /// Combat losses beyond the initial roster (0 for Legacy).
    pub excess_losses: usize,
}

/// Sums of components over episodes (means are `sum / episodes`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RewardTotals {
    pub episodes: usize,
    pub primary: f64,
    pub survival: f64,
    pub protected_asset: f64,
    pub raid_progress: f64,
    pub time_bonus: f64,
    pub action_penalty: f64,
    pub total: f64,
    /// Sum of the informational `excess_loss_debt` (already inside `survival`).
    #[serde(default)]
    pub excess_loss_debt: f64,
    pub time_bonus_awarded: usize,
    pub time_fraction_sum: f64,
}

impl RewardTotals {
    pub fn add(&mut self, components: &RewardComponents) {
        self.episodes += 1;
        self.primary += components.primary;
        self.survival += components.survival;
        self.protected_asset += components.protected_asset;
        self.raid_progress += components.raid_progress;
        self.time_bonus += components.time_bonus;
        self.action_penalty += components.action_penalty;
        self.total += components.total;
        self.excess_loss_debt += components.excess_loss_debt;
        if let Some(fraction) = components.time_fraction {
            self.time_bonus_awarded += 1;
            self.time_fraction_sum += fraction;
        }
    }

    /// Per-episode means keyed by component name (nulls when empty).
    pub fn means(&self) -> serde_json::Value {
        let n = self.episodes as f64;
        let mean = |sum: f64| (self.episodes > 0).then(|| sum / n);
        serde_json::json!({
            "episodes": self.episodes,
            "primary": mean(self.primary),
            "survival": mean(self.survival),
            "protected_asset": mean(self.protected_asset),
            "raid_progress": mean(self.raid_progress),
            "time_bonus": mean(self.time_bonus),
            "action_penalty": mean(self.action_penalty),
            "total": mean(self.total),
            "excess_loss_debt": mean(self.excess_loss_debt),
            "time_bonus_awarded": self.time_bonus_awarded,
            "mean_awarded_time_fraction": (self.time_bonus_awarded > 0)
                .then(|| self.time_fraction_sum / self.time_bonus_awarded as f64),
        })
    }
}

/// Survivors that count toward retention: reinforcements can refill the
/// roster but must never erase an authoritative combat loss.
pub fn credited_survivors(outcome: &SideOutcome, initial_combat: usize) -> usize {
    outcome
        .surviving_units
        .min(initial_combat.saturating_sub(outcome.losses))
}

/// Combat losses beyond the whole initial roster (ACH-853): the part of
/// `losses` that [`credited_survivors`] can no longer see because it saturates
/// at zero. Uses `initial_combat` itself, not `N = max(initial_combat, 1)`, so
/// it is exactly the saturated remainder of `initial_combat - losses`.
pub fn excess_losses(outcome: &SideOutcome, initial_combat: usize) -> usize {
    outcome.losses.saturating_sub(initial_combat)
}

/// `success_time_v1` survival-side penalty `(12 / N) * excess_losses`
/// (positive magnitude; already included in the `survival` component).
pub fn excess_loss_debt(outcome: &SideOutcome, initial_combat: usize) -> f64 {
    12.0 / initial_combat.max(1) as f64 * excess_losses(outcome, initial_combat) as f64
}

/// Goal qualification under `profile`. Identical to the legacy gate except the
/// new profile applies the Withdraw 75 percent retention gate to credited
/// survivors.
pub fn goal_qualified_for(
    profile: RewardProfile,
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
) -> bool {
    match profile {
        RewardProfile::Legacy => goal_qualified(outcome, requested_mission, initial_combat),
        RewardProfile::ResourceValueV1 | RewardProfile::ResourceValueV2 | RewardProfile::ResourceValueV3 => {
            resource_values(outcome).is_some_and(|(initial, lost, surviving)| {
                // The referee latches objective success and named target damage in the
                // mission window. This training signal never enters the actor's view.
                let verified_raid_kill = matches!(profile, RewardProfile::ResourceValueV2 | RewardProfile::ResourceValueV3)
                    && requested_mission == MissionKind::Raid
                    && outcome.raid_target_damage_fraction == Some(1.0);
                outcome.success
                    && (verified_raid_kill
                        || (outcome.actor_completed
                            && outcome.actor_status == MissionStatus::Completed))
                    && outcome.mission == requested_mission
                    && (if profile == RewardProfile::ResourceValueV3 {
                        v3_health_credit(outcome, initial, lost, surviving)
                            .is_some_and(|credit| credit >= 0.75 * initial)
                    } else {
                        requested_mission != MissionKind::Withdraw
                            || surviving.min((initial - lost).max(0.0)) >= 0.75 * initial
                    })
            })
        }
        RewardProfile::SuccessTimeV1 => {
            outcome.success
                && outcome.mission == requested_mission
                && (requested_mission != MissionKind::Withdraw
                    || credited_survivors(outcome, initial_combat).saturating_mul(4)
                        >= initial_combat.saturating_mul(3))
        }
    }
}

/// Cost accounting is mandatory for the resource profile. Zero initial combat
/// value, negative values, and non-finite source costs are invalid, never counts.
pub fn resource_accounting_valid(outcome: &SideOutcome) -> bool {
    resource_values(outcome).is_some()
}

/// Validate all evidence required by the selected resource reward contract.
pub fn resource_accounting_valid_for(profile: RewardProfile, outcome: &SideOutcome) -> bool {
    let Some((initial, lost, surviving)) = resource_values(outcome) else {
        return false;
    };
    profile != RewardProfile::ResourceValueV3
        || v3_health_credit(outcome, initial, lost, surviving).is_some()
}

fn resource_values(outcome: &SideOutcome) -> Option<(f64, f64, f64)> {
    let value = outcome.combat_value.as_ref()?;
    let weighted = |r: &ach_minibar::ResourceTotals| {
        (r.metal.is_finite() && r.energy.is_finite() && r.metal >= 0.0 && r.energy >= 0.0)
            .then_some(r.metal + r.energy / 60.0)
            .filter(|v| v.is_finite())
    };
    let initial = weighted(&value.initial)?;
    (initial > 0.0
        && value.minimum_initial_unit_value.is_finite()
        && value.minimum_initial_unit_value >= 0.0
        && value.minimum_initial_unit_value <= initial)
        .then_some((initial, weighted(&value.lost)?, weighted(&value.surviving)?))
}

/// Credit health-weighted surviving original units, less reinforcement losses.
/// Original losses are already reflected in the original survivors' health;
/// subtracting all losses again would double-charge those original units.
/// Missing or inconsistent evidence must never imply a healthy force.
fn v3_health_credit(outcome: &SideOutcome, initial: f64, lost: f64, surviving: f64) -> Option<f64> {
    let readiness = outcome.combat_readiness.as_ref()?;
    let health = readiness.initial_combat_health_weighted_surviving.as_ref()?;
    let replacement_losses = readiness.reinforcement_combat_lost.as_ref()?;
    if !health.metal.is_finite() || !health.energy.is_finite() || health.metal < 0.0 || health.energy < 0.0 {
        return None;
    }
    if !replacement_losses.metal.is_finite() || !replacement_losses.energy.is_finite()
        || replacement_losses.metal < 0.0 || replacement_losses.energy < 0.0 {
        return None;
    }
    let weighted = health.metal + health.energy / 60.0;
    let replacement = replacement_losses.metal + replacement_losses.energy / 60.0;
    let tolerance = initial.max(surviving).max(1.0) * 1.0e-9;
    if !weighted.is_finite() || !replacement.is_finite() || replacement > lost + tolerance
        || weighted > initial + tolerance || weighted > surviving + tolerance
        || weighted > (initial - (lost - replacement).max(0.0)).max(0.0) + tolerance {
        return None;
    }
    Some(weighted.min(initial) - replacement)
}

/// Time budget `B` for an episode.
pub fn time_budget(initial_combat: usize) -> f64 {
    TIME_BUDGET_NUMERATOR / initial_combat.max(1) as f64
}

fn assess_time(
    outcome: &SideOutcome,
    requested: MissionKind,
    initial_combat: usize,
    clock: Option<&SuccessClock>,
) -> (TimeBonusStatus, Option<f64>) {
    if !matches!(requested, MissionKind::Raid | MissionKind::Withdraw) {
        return (TimeBonusStatus::MissionIneligible, None);
    }
    if outcome.mission != requested {
        return (TimeBonusStatus::MissionMismatch, None);
    }
    if !goal_qualified_for(
        RewardProfile::SuccessTimeV1,
        outcome,
        requested,
        initial_combat,
    ) {
        return (TimeBonusStatus::NotQualified, None);
    }
    if !(outcome.actor_completed && outcome.actor_status == MissionStatus::Completed) {
        return (TimeBonusStatus::ActorRefereeDisagreement, None);
    }
    let Some(clock) = clock else {
        return (TimeBonusStatus::ClockMissing, None);
    };
    let Some(tick) = clock.success_tick else {
        return (TimeBonusStatus::ClockMissing, None);
    };
    // A reversed window (expires before deadline), an empty window, a tick
    // before issue or a tick past the end of the episode are corrupt clocks.
    if clock.deadline == 0
        || clock.expires < clock.deadline
        || clock.deadline <= clock.issue_tick
        || tick < clock.issue_tick
        || tick > clock.episode_ticks
    {
        return (TimeBonusStatus::ClockInvalid, None);
    }
    let effective_deadline = clock.deadline.min(clock.expires);
    if tick > effective_deadline {
        return (TimeBonusStatus::OutOfDeadline, None);
    }
    let window = (effective_deadline - clock.issue_tick) as f64;
    let fraction = ((tick - clock.issue_tick) as f64 / window).clamp(0.0, 1.0);
    (TimeBonusStatus::Awarded, Some(fraction))
}

/// Score one side of one episode under `profile` with named components.
pub fn score_components(
    profile: RewardProfile,
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
    actions: usize,
    clock: Option<&SuccessClock>,
) -> RewardComponents {
    let initial = initial_combat.max(1) as f64;
    let asset_health = outcome
        .protected_target_health_fraction
        .unwrap_or(0.0)
        .clamp(0.0, 1.0) as f64;
    let raid_reward = raid_progress_reward(
        requested_mission,
        outcome.mission,
        outcome.raid_target_damage_fraction,
    );
    let capped_actions = (actions as f64 / 250.0).min(3.0);
    match profile {
        RewardProfile::ResourceValueV1 | RewardProfile::ResourceValueV2 | RewardProfile::ResourceValueV3 => {
            let Some((initial_value, lost, _surviving, credit)) = resource_values(outcome).and_then(|(initial, lost, surviving)| {
                let credit = if profile == RewardProfile::ResourceValueV3 {
                    v3_health_credit(outcome, initial, lost, surviving)?
                } else {
                    surviving.min((initial - lost).max(0.0))
                };
                Some((initial, lost, surviving, credit))
            }) else {
                return RewardComponents {
                    profile,
                    primary: 0.0,
                    survival: -1.0e9,
                    protected_asset: 0.0,
                    raid_progress: 0.0,
                    time_bonus: 0.0,
                    action_penalty: 0.0,
                    total: -1.0e9,
                    excess_loss_debt: 0.0,
                    time_budget: 0.0,
                    time_fraction: None,
                    time_status: TimeBonusStatus::ResourceAccountingInvalid,
                    credited_survivors: 0,
                    excess_losses: 0,
                };
            };
            let qualified = goal_qualified_for(profile, outcome, requested_mission, initial_combat);
            let primary = if qualified { 1000.0 } else { 0.0 };
            // V3 must not reward failed or unacceptable raids for partial
            // damage that can outweigh the price of sacrificing the force.
            // Older profiles retain their frozen damage-progress contract.
            let raid_reward = if profile == RewardProfile::ResourceValueV3 && !qualified {
                0.0
            } else {
                raid_reward
            };
            let debt = if profile == RewardProfile::ResourceValueV3 {
                12.0 * (-credit).max(0.0) / initial_value
            } else {
                12.0 * (lost - initial_value).max(0.0) / initial_value
            };
            let survival = 12.0 * (credit / initial_value).clamp(0.0, 1.0) - debt;
            let protected_asset = 8.0 * asset_health;
            // Completion is only a small tie-breaker after qualified mission value.
            // The resource profile uses its own Withdraw gate before clock checks.
            let mut clock_outcome = outcome.clone();
            clock_outcome.surviving_units = initial_combat;
            clock_outcome.losses = 0;
            let (time_status, time_fraction) = if qualified {
                assess_time(&clock_outcome, requested_mission, initial_combat, clock)
            } else {
                (TimeBonusStatus::NotQualified, None)
            };
            // Maximum timing plus action advantage is 3.75 * min / initial,
            // strictly below one minimum-cost initial casualty (12 * min / initial).
            let budget = 3.0
                * outcome
                    .combat_value
                    .as_ref()
                    .unwrap()
                    .minimum_initial_unit_value
                / initial_value;
            let time_bonus = time_fraction.map_or(0.0, |fraction| budget * (1.0 - fraction));
            let action_penalty = capped_actions / ACTION_PENALTY_DIVISOR * budget;
            RewardComponents {
                profile,
                primary,
                survival,
                protected_asset,
                raid_progress: raid_reward,
                time_bonus,
                action_penalty,
                total: primary + survival + protected_asset + raid_reward + time_bonus
                    - action_penalty,
                excess_loss_debt: debt,
                time_budget: budget,
                time_fraction,
                time_status,
                // These remain informational count diagnostics, never the cost gate.
                credited_survivors: credited_survivors(outcome, initial_combat),
                excess_losses: excess_losses(outcome, initial_combat),
            }
        }
        RewardProfile::Legacy => {
            let surviving_fraction = (outcome.surviving_units as f64 / initial).clamp(0.0, 1.0);
            let primary = if goal_qualified(outcome, requested_mission, initial_combat) {
                1000.0
            } else {
                0.0
            };
            RewardComponents {
                profile,
                primary,
                survival: 12.0 * surviving_fraction,
                protected_asset: 8.0 * asset_health,
                raid_progress: raid_reward,
                time_bonus: 0.0,
                action_penalty: capped_actions,
                total: score_outcome(outcome, requested_mission, initial_combat, actions),
                time_budget: 0.0,
                time_fraction: None,
                time_status: TimeBonusStatus::ProfileLegacy,
                credited_survivors: outcome.surviving_units,
                excess_loss_debt: 0.0,
                excess_losses: 0,
            }
        }
        RewardProfile::SuccessTimeV1 => {
            let credited = credited_survivors(outcome, initial_combat);
            let surviving_fraction = (credited as f64 / initial).clamp(0.0, 1.0);
            let primary = if goal_qualified_for(profile, outcome, requested_mission, initial_combat)
            {
                1000.0
            } else {
                0.0
            };
            let budget = time_budget(initial_combat);
            let (time_status, time_fraction) =
                assess_time(outcome, requested_mission, initial_combat, clock);
            let time_bonus = time_fraction.map_or(0.0, |fraction| budget * (1.0 - fraction));
            // ACH-853: `credited` saturates at zero at `losses >= N`; the debt
            // keeps every further loss worth `12 / N`.
            let excess_loss_debt = excess_loss_debt(outcome, initial_combat);
            let survival = 12.0 * surviving_fraction - excess_loss_debt;
            let protected_asset = 8.0 * asset_health;
            let action_penalty = capped_actions / ACTION_PENALTY_DIVISOR * budget;
            RewardComponents {
                profile,
                primary,
                survival,
                protected_asset,
                raid_progress: raid_reward,
                time_bonus,
                action_penalty,
                total: primary + survival + protected_asset + raid_reward + time_bonus
                    - action_penalty,
                time_budget: budget,
                time_fraction,
                time_status,
                credited_survivors: credited,
                excess_loss_debt,
                excess_losses: excess_losses(outcome, initial_combat),
            }
        }
    }
}

/// Convenience scalar form of [`score_components`].
pub fn score_outcome_for(
    profile: RewardProfile,
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
    actions: usize,
    clock: Option<&SuccessClock>,
) -> f64 {
    score_components(
        profile,
        outcome,
        requested_mission,
        initial_combat,
        actions,
        clock,
    )
    .total
}

/// Report string for the gradient `reward_contract` field.
pub fn gradient_contract(profile: RewardProfile) -> &'static str {
    match profile {
        RewardProfile::ResourceValueV1 => {
            "resource_value_v1: mandatory referee initial/lost/surviving combat metal + energy/60; primary qualified requested goal 1000 requires matching mission, referee success and actor completed status; Withdraw retains >=75% initial value with credit=min(surviving,max(initial-lost,0)); survival=12*credit/initial - 12*max(lost-initial,0)/initial; protected asset health 8; retained named raid damage 20; qualified Raid/Withdraw completion bonus B*(1-fraction), B=3*minimum_initial_unit_value/initial_value, action penalty <=B/4; invalid accounting scores -1e9; training terminal reward is score/1000"
        }
        RewardProfile::ResourceValueV2 => {
            "resource_value_v2: resource_value_v1 scoring with primary goal credit for matching named Raids whose referee confirms objective success and full target damage even when the actor did not confirm the kill; time bonus still requires actor completion"
        }
        RewardProfile::ResourceValueV3 => {
            "resource_value_v3: resource_value_v2 with original-roster health-weighted surviving value minus reinforcement combat losses >=75% of initial for every qualified mission; missing or invalid identity-backed evidence scores -1e9; no raid progress for unqualified missions; per-side issued action count; 75% is an explicit conservative policy threshold, not a universal tactical requirement"
        }
        RewardProfile::Legacy => {
            "existing retained-goal score_outcome; training terminal reward is score / 1000"
        }
        RewardProfile::SuccessTimeV1 => {
            "success_time_v1: retained-goal score_outcome ordering (primary 1000, survival 12*credit/N - (12/N)*max(losses-initial_combat,0), asset 8, raid 20) with credit=min(surviving, N-losses) so reinforcements never erase casualties and every loss past the whole roster still costs 12/N; plus time bonus B*(1-completion/window), B=3/N, only for qualified Raid/Withdraw with actor+referee completion and a valid first-success tick within min(deadline,expires)-issue; action penalty min(actions/250,3)/12*B (max B/4); training terminal reward is score / 1000"
        }
    }
}

/// Report object for the ES `reward_contract` field. Legacy is the frozen shape.
pub fn es_contract(profile: RewardProfile) -> serde_json::Value {
    match profile {
        RewardProfile::ResourceValueV1 | RewardProfile::ResourceValueV2 => serde_json::json!({
            "schema": if profile == RewardProfile::ResourceValueV2 {
                "ach-mission-effect-v2+resource-value-v2"
            } else {
                "ach-mission-effect-v2+resource-value-v1"
            },
            "profile": profile.name(),
            "combat_value": "source UnitDef metal + energy / 60, includes all Combat-role units",
            "goal_requires": if profile == RewardProfile::ResourceValueV2 {
                "matching requested mission and referee success, plus actor completion or full named Raid target damage"
            } else {
                "matching requested mission, referee success, actor_completed and Completed actor status"
            },
            "qualified_requested_goal": 1000,
            "withdraw_retention": "min(surviving_value,max(initial_value-lost_value,0)) >= 0.75*initial_value",
            "survival": "12*min(surviving_value,max(initial_value-lost_value,0))/initial_value - 12*max(lost_value-initial_value,0)/initial_value",
            "protected_asset_health_cap": 8,
            "retained_named_raid_damage_cap": 20,
            "time_budget": "3 * minimum_initial_unit_value / initial_value",
            "action_penalty_cap": "time_budget / 4",
            "invalid_accounting": "hard invalid; score -1e9",
            "engine_rejection": "hard invalid"
        }),
        RewardProfile::ResourceValueV3 => {
            let mut contract = es_contract(RewardProfile::ResourceValueV2);
            contract["schema"] = serde_json::json!("ach-mission-effect-v2+resource-value-v3");
            contract["profile"] = serde_json::json!(profile.name());
            contract["all_mission_retention"] = serde_json::json!("original_roster_health_weighted_value - reinforcement_lost_value >= 0.75*initial_value");
            contract["survival"] = serde_json::json!("12*(original_roster_health_weighted_value - reinforcement_lost_value)/initial_value");
            contract["retained_named_raid_damage_cap"] = serde_json::json!("20 only when goal qualifies; otherwise 0");
            contract["invalid_accounting"] = serde_json::json!("invalid or missing original-roster health accounting is hard invalid; score -1e9");
            contract["action_count_scope"] = serde_json::json!("controlled_side");
            contract
        }
        RewardProfile::Legacy => serde_json::json!({
            "schema": "ach-mission-effect-v2",
            "qualified_requested_goal": 1000,
            "survival_cap": 12,
            "protected_asset_health_cap": 8,
            "retained_named_raid_damage_cap": 20,
            "action_penalty_cap": 3,
            "engine_rejection": "hard invalid"
        }),
        RewardProfile::SuccessTimeV1 => serde_json::json!({
            "schema": "ach-mission-effect-v2+success-time-v1",
            "profile": "success_time_v1",
            "qualified_requested_goal": 1000,
            "survival_cap": 12,
            "survival_credit": "min(surviving_units, initial_combat - losses)",
            "excess_loss_debt": "(12 / max(initial_combat, 1)) * max(losses - initial_combat, 0), subtracted inside the survival component (survival can be negative)",
            "protected_asset_health_cap": 8,
            "retained_named_raid_damage_cap": 20,
            "time_budget": "3 / max(initial_combat, 1)",
            "time_bonus": "time_budget * (1 - completion / window), clamped to [0, time_budget]",
            "time_window": "min(deadline, expires) - issue_tick",
            "time_bonus_missions": ["raid", "withdraw"],
            "time_bonus_requires": "qualified retained goal, matching mission, actor completion and referee success, valid first-success tick within the window",
            "action_penalty_cap": "time_budget / 4 (= min(actions / 250, 3) / 12 * time_budget)",
            "engine_rejection": "hard invalid"
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAID: MissionKind = MissionKind::Raid;
    const WITHDRAW: MissionKind = MissionKind::Withdraw;
    const V1: RewardProfile = RewardProfile::SuccessTimeV1;

    fn outcome(
        mission: MissionKind,
        success: bool,
        survivors: usize,
        losses: usize,
    ) -> SideOutcome {
        SideOutcome {
            side: 0,
            mission,
            success,
            actor_completed: success,
            actor_status: if success {
                MissionStatus::Completed
            } else {
                MissionStatus::Failed
            },
            actor_reason: None,
            surviving_units: survivors,
            losses,
            delivered: false,
            delivered_on_time: false,
            protected_target: None,
            protected_target_health_fraction: None,
            protected_target_health_deficit: None,
            raid_target_damage_fraction: (mission == MissionKind::Raid).then_some(1.0),
            economy: None,
            combat_readiness: None,
            combat_value: None,
        }
    }

    fn clock(tick: u64) -> SuccessClock {
        SuccessClock {
            success_tick: Some(tick),
            issue_tick: 0,
            deadline: 100,
            expires: 140,
            episode_ticks: 120,
        }
    }

    fn v1(
        o: &SideOutcome,
        requested: MissionKind,
        actions: usize,
        clock: Option<SuccessClock>,
    ) -> RewardComponents {
        score_components(V1, o, requested, 4, actions, clock.as_ref())
    }

    fn win(mission: MissionKind) -> SideOutcome {
        outcome(mission, true, 4, 0)
    }

    #[test]
    fn faster_successful_raid_and_withdraw_win_despite_more_actions() {
        for mission in [RAID, WITHDRAW] {
            let o = win(mission);
            let slow = v1(&o, mission, 0, Some(clock(90)));
            // Half the elapsed time but 500 extra commands.
            let fast = v1(&o, mission, 500, Some(clock(40)));
            assert_eq!(slow.time_status, TimeBonusStatus::Awarded);
            assert_eq!(fast.time_status, TimeBonusStatus::Awarded);
            assert!(fast.time_bonus > slow.time_bonus);
            assert!(fast.total > slow.total, "{mission:?}: {fast:?} vs {slow:?}");
            // B = 3/4: bonus 0.75*(1-0.4) and penalty 2/12*0.75.
            assert!((fast.time_bonus - 0.45).abs() < 1.0e-12);
            assert!((fast.action_penalty - 0.125).abs() < 1.0e-12);
            // Strictly monotone at identical outcomes and commands.
            let totals: Vec<f64> = (1..=100)
                .map(|t| v1(&o, mission, 120, Some(clock(t))).total)
                .collect();
            assert!(totals.windows(2).all(|pair| pair[0] > pair[1]));
        }
    }

    #[test]
    fn time_bonus_is_bounded_and_action_cost_is_a_small_tie_breaker() {
        let o = win(RAID);
        let budget = time_budget(4);
        assert_eq!(budget, 0.75);
        let earliest = v1(&o, RAID, 0, Some(clock(0)));
        assert!((earliest.time_bonus - budget).abs() < 1.0e-12);
        let maxed = v1(&o, RAID, 1_000_000, Some(clock(100)));
        assert_eq!(maxed.time_bonus, 0.0);
        assert!((maxed.action_penalty - budget / 4.0).abs() < 1.0e-12);
        // A saving of more than 25 percent of the window beats the maximum
        // action-count penalty; a smaller saving does not.
        let slow = v1(&o, RAID, 0, Some(clock(100)));
        assert!(v1(&o, RAID, 1_000_000, Some(clock(74))).total > slow.total);
        assert!(v1(&o, RAID, 1_000_000, Some(clock(76))).total < slow.total);
    }

    #[test]
    fn faster_failure_gets_no_time_bonus() {
        for mission in [RAID, WITHDRAW] {
            let failed = outcome(mission, false, 4, 0);
            let early = v1(&failed, mission, 10, Some(clock(2)));
            let late = v1(&failed, mission, 10, Some(clock(99)));
            assert_eq!(early.time_bonus, 0.0);
            assert_eq!(early.time_status, TimeBonusStatus::NotQualified);
            assert_eq!(early.total, late.total);
            // A latch that is not retained at the end is also a failure.
            let mut dropped = win(mission);
            dropped.success = false;
            assert_eq!(v1(&dropped, mission, 0, Some(clock(2))).time_bonus, 0.0);
        }
    }

    #[test]
    fn withdraw_below_retention_gate_is_not_qualified_and_earns_no_bonus() {
        let weak = outcome(WITHDRAW, true, 2, 2);
        let components = v1(&weak, WITHDRAW, 0, Some(clock(2)));
        assert_eq!(components.primary, 0.0);
        assert_eq!(components.time_bonus, 0.0);
        assert_eq!(components.time_status, TimeBonusStatus::NotQualified);
    }

    #[test]
    fn duration_missions_never_receive_an_early_bonus() {
        for mission in [MissionKind::Hold, MissionKind::Defend, MissionKind::Delay] {
            let o = win(mission);
            let early = v1(&o, mission, 0, Some(clock(1)));
            let late = v1(&o, mission, 0, Some(clock(100)));
            assert_eq!(early.time_bonus, 0.0);
            assert_eq!(early.time_status, TimeBonusStatus::MissionIneligible);
            assert_eq!(early.total, late.total);
        }
    }

    #[test]
    fn mismatch_disagreement_and_bad_clocks_earn_zero() {
        let zero = |c: &RewardComponents, status: TimeBonusStatus| {
            assert_eq!(c.time_bonus, 0.0, "{status:?}");
            assert_eq!(c.time_status, status);
            assert!(c.time_fraction.is_none());
        };
        // Wrong final mission (requested Raid, retained Withdraw).
        zero(
            &v1(&win(WITHDRAW), RAID, 0, Some(clock(5))),
            TimeBonusStatus::MissionMismatch,
        );
        // Actor and referee disagree.
        let mut referee_only = win(RAID);
        referee_only.actor_completed = false;
        referee_only.actor_status = MissionStatus::Failed;
        zero(
            &v1(&referee_only, RAID, 0, Some(clock(5))),
            TimeBonusStatus::ActorRefereeDisagreement,
        );
        let mut status_only = win(RAID);
        status_only.actor_status = MissionStatus::Failed;
        zero(
            &v1(&status_only, RAID, 0, Some(clock(5))),
            TimeBonusStatus::ActorRefereeDisagreement,
        );
        // No clock at all, and a clock without a success tick.
        zero(
            &v1(&win(RAID), RAID, 0, None),
            TimeBonusStatus::ClockMissing,
        );
        let mut none = clock(5);
        none.success_tick = None;
        zero(
            &v1(&win(RAID), RAID, 0, Some(none)),
            TimeBonusStatus::ClockMissing,
        );
        // Out of deadline: past min(deadline, expires), even before expiry.
        zero(
            &v1(&win(RAID), RAID, 0, Some(clock(101))),
            TimeBonusStatus::OutOfDeadline,
        );
        // Reversed window: expires before the deadline.
        let mut reversed = clock(5);
        reversed.expires = 90;
        zero(
            &v1(&win(RAID), RAID, 0, Some(reversed)),
            TimeBonusStatus::ClockInvalid,
        );
        // Zero deadline, empty window, and a tick beyond the episode end.
        let mut zero_deadline = clock(0);
        zero_deadline.deadline = 0;
        zero(
            &v1(&win(RAID), RAID, 0, Some(zero_deadline)),
            TimeBonusStatus::ClockInvalid,
        );
        let mut beyond = clock(50);
        beyond.episode_ticks = 49;
        zero(
            &v1(&win(RAID), RAID, 0, Some(beyond)),
            TimeBonusStatus::ClockInvalid,
        );
    }

    #[test]
    fn issue_tick_and_deadline_edges_are_clamped() {
        let o = win(WITHDRAW);
        let budget = time_budget(4);
        // tick0 == success tick: the full budget.
        let at_issue = v1(&o, WITHDRAW, 0, Some(clock(0)));
        assert_eq!(at_issue.time_fraction, Some(0.0));
        assert!((at_issue.time_bonus - budget).abs() < 1.0e-12);
        // success tick == deadline: awarded but worth nothing.
        let at_deadline = v1(&o, WITHDRAW, 0, Some(clock(100)));
        assert_eq!(at_deadline.time_status, TimeBonusStatus::Awarded);
        assert_eq!(at_deadline.time_fraction, Some(1.0));
        assert_eq!(at_deadline.time_bonus, 0.0);
        // One tick later is out of deadline and also zero.
        assert_eq!(
            v1(&o, WITHDRAW, 0, Some(clock(101))).time_status,
            TimeBonusStatus::OutOfDeadline
        );
        // Non-zero issue tick shifts both numerator and denominator.
        let shifted = |tick| SuccessClock {
            success_tick: Some(tick),
            issue_tick: 10,
            deadline: 110,
            expires: 150,
            episode_ticks: 120,
        };
        let early = v1(&o, WITHDRAW, 0, Some(shifted(10)));
        assert_eq!(early.time_fraction, Some(0.0));
        let mid = v1(&o, WITHDRAW, 0, Some(shifted(60)));
        assert_eq!(mid.time_fraction, Some(0.5));
        assert!((mid.time_bonus - budget * 0.5).abs() < 1.0e-12);
        assert_eq!(
            v1(&o, WITHDRAW, 0, Some(shifted(9))).time_status,
            TimeBonusStatus::ClockInvalid
        );
        // Deadline equal to issue is an empty window.
        let mut empty = shifted(10);
        empty.deadline = 10;
        assert_eq!(
            v1(&o, WITHDRAW, 0, Some(empty)).time_status,
            TimeBonusStatus::ClockInvalid
        );
        // expires == deadline is the tightest legal window and still works.
        let mut tight = clock(50);
        tight.expires = 100;
        assert_eq!(v1(&o, WITHDRAW, 0, Some(tight)).time_fraction, Some(0.5));
    }

    #[test]
    fn fastest_extra_casualty_never_beats_slowest_lower_casualty() {
        // Equal remaining facts: same mission, damage, asset and success.
        for mission in [RAID, WITHDRAW] {
            // The Withdraw gate legitimately differs once a second unit is lost.
            let max_fewer = if mission == RAID { 1 } else { 0 };
            for fewer in 0..=max_fewer {
                let slow_clean = outcome(mission, true, 4 - fewer, fewer);
                let fast_costly = outcome(mission, true, 4 - fewer - 1, fewer + 1);
                let slowest = v1(&slow_clean, mission, 1_000_000, Some(clock(100)));
                let fastest = v1(&fast_costly, mission, 0, Some(clock(0)));
                assert_eq!(slowest.primary, fastest.primary, "gate must not differ");
                assert!(
                    slowest.total > fastest.total,
                    "{mission:?} {fewer}: {slowest:?} vs {fastest:?}"
                );
            }
        }
    }

    /// Reinforced outcome: `alive` survivors (reinforcements keep the roster
    /// populated) and exactly `losses` authoritative combat losses.
    fn reinforced(mission: MissionKind, alive: usize, losses: usize) -> SideOutcome {
        outcome(mission, true, alive, losses)
    }

    fn v1n(
        o: &SideOutcome,
        requested: MissionKind,
        initial_combat: usize,
        actions: usize,
        clock: Option<SuccessClock>,
    ) -> RewardComponents {
        score_components(V1, o, requested, initial_combat, actions, clock.as_ref())
    }

    #[test]
    fn extra_loss_stays_strictly_worse_past_the_initial_roster_size() {
        // ACH-853: losses N versus N+1 (and N-1 versus N) with reinforcements
        // alive and every other fact equal. The fastest, cheapest extra-loss
        // result must lose to the slowest, most expensive fewer-loss result.
        for mission in [RAID, WITHDRAW] {
            for n in [1_usize, 2, 4, 12] {
                for alive in [1_usize, 2, 7] {
                    for fewer in n.saturating_sub(1)..=n + 3 {
                        let slow_fewer = reinforced(mission, alive, fewer);
                        let fast_more = reinforced(mission, alive, fewer + 1);
                        let slowest = v1n(&slow_fewer, mission, n, 1_000_000, Some(clock(100)));
                        let fastest = v1n(&fast_more, mission, n, 0, Some(clock(0)));
                        assert!(
                            slowest.total > fastest.total,
                            "{mission:?} N={n} alive={alive} {fewer}->{}: {slowest:?} vs {fastest:?}",
                            fewer + 1
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn each_extra_loss_costs_exactly_one_casualty_gap_in_the_saturated_branch() {
        // Same clock and actions, Raid: the gap between consecutive loss counts
        // is 12/N for every loss count on both sides of N.
        for n in [1_usize, 2, 4, 12] {
            let gap = 12.0 / n as f64;
            let totals: Vec<f64> = (n - 1..=n + 4)
                .map(|losses| v1n(&reinforced(RAID, 2, losses), RAID, n, 40, Some(clock(30))).total)
                .collect();
            for pair in totals.windows(2) {
                assert!(
                    (pair[0] - pair[1] - gap).abs() < 1.0e-9,
                    "N={n} gap {} vs {gap}",
                    pair[0] - pair[1]
                );
            }
        }
    }

    #[test]
    fn huge_loss_counts_remain_finite_and_ordered() {
        for mission in [RAID, WITHDRAW] {
            let huge = v1n(
                &reinforced(mission, 3, usize::MAX),
                mission,
                4,
                1_000_000,
                Some(clock(100)),
            );
            assert!(huge.total.is_finite() && huge.survival.is_finite());
            let big = v1n(
                &reinforced(mission, 3, 1_000_000),
                mission,
                4,
                0,
                Some(clock(0)),
            );
            let bigger = v1n(
                &reinforced(mission, 3, 1_000_001),
                mission,
                4,
                0,
                Some(clock(0)),
            );
            assert!(big.total.is_finite() && bigger.total.is_finite());
            assert!(big.total > bigger.total, "{big:?} vs {bigger:?}");
            assert!(big.total > huge.total);
        }
    }

    #[test]
    fn excess_loss_debt_boundaries_components_and_contract() {
        // N = 4, two reinforcements alive; losses 3 / 4 / 5 / 6.
        let at = |losses| v1n(&reinforced(RAID, 2, losses), RAID, 4, 0, Some(clock(50)));
        let (n_minus_1, n, n_plus_1, n_plus_2) = (at(3), at(4), at(5), at(6));
        // Below and at the roster size the debt is zero and ACH-849 holds.
        assert_eq!(n_minus_1.excess_loss_debt, 0.0);
        assert_eq!(n.excess_loss_debt, 0.0);
        assert_eq!((n_minus_1.excess_losses, n.excess_losses), (0, 0));
        assert_eq!(n_minus_1.credited_survivors, 1);
        assert_eq!(n.credited_survivors, 0);
        assert_eq!(n_minus_1.survival, 3.0);
        assert_eq!(n.survival, 0.0);
        // Past the roster each loss is worth exactly 12 / N = 3 and survival
        // goes negative.
        assert_eq!(n_plus_1.excess_losses, 1);
        assert_eq!(n_plus_1.excess_loss_debt, 3.0);
        assert_eq!(n_plus_1.survival, -3.0);
        assert_eq!(n_plus_2.survival, -6.0);
        assert_eq!(n_plus_2.credited_survivors, 0);
        for c in [&n_minus_1, &n, &n_plus_1, &n_plus_2] {
            // The debt is inside `survival`; the identity still sums to total.
            assert!(
                (c.total
                    - (c.primary
                        + c.survival
                        + c.protected_asset
                        + c.raid_progress
                        + c.time_bonus
                        - c.action_penalty))
                    .abs()
                    < 1.0e-9
            );
        }
        // Totals/means expose the informational debt.
        let mut totals = RewardTotals::default();
        totals.add(&n_plus_1);
        totals.add(&n_plus_2);
        assert_eq!(totals.excess_loss_debt, 9.0);
        assert_eq!(totals.means()["excess_loss_debt"], 4.5);
        // Degenerate roster: N = max(0, 1) = 1; one loss is one whole roster of debt.
        let degenerate = v1n(&reinforced(RAID, 1, 1), RAID, 0, 0, Some(clock(50)));
        assert_eq!(degenerate.excess_losses, 1);
        assert_eq!(degenerate.excess_loss_debt, 12.0);
        // Legacy is untouched and reports no debt.
        let legacy = score_components(
            RewardProfile::Legacy,
            &reinforced(RAID, 2, 9),
            RAID,
            4,
            0,
            None,
        );
        assert_eq!((legacy.excess_loss_debt, legacy.excess_losses), (0.0, 0));
        assert_eq!(
            legacy.total.to_bits(),
            score_outcome(&reinforced(RAID, 2, 9), RAID, 4, 0).to_bits()
        );
        // The disclosed contracts name the formula.
        assert!(gradient_contract(V1).contains("12/N)*max(losses-initial_combat,0)"));
        assert!(
            es_contract(V1)["excess_loss_debt"]
                .as_str()
                .unwrap()
                .contains("max(losses - initial_combat, 0)")
        );
        assert!(
            es_contract(RewardProfile::Legacy)
                .get("excess_loss_debt")
                .is_none()
        );
        assert!(!gradient_contract(RewardProfile::Legacy).contains("excess"));
    }

    #[test]
    fn reinforcement_or_clamped_survivors_cannot_erase_a_casualty() {
        // One original unit lost, one reinforcement arrived: the roster is
        // full, but the loss is real and authoritative.
        let refilled = outcome(RAID, true, 4, 1);
        let overfilled = outcome(RAID, true, 5, 1);
        let clean = outcome(RAID, true, 4, 0);
        // Legacy cannot tell these apart (documented limitation).
        let legacy = |o: &SideOutcome| score_outcome(o, RAID, 4, 0);
        assert_eq!(legacy(&refilled), legacy(&clean));
        assert_eq!(legacy(&overfilled), legacy(&clean));
        // The new profile credits min(surviving, N - losses).
        assert_eq!(credited_survivors(&refilled, 4), 3);
        assert_eq!(credited_survivors(&overfilled, 4), 3);
        let slowest_clean = v1(&clean, RAID, 1_000_000, Some(clock(100)));
        for costly in [&refilled, &overfilled] {
            let fastest = v1(costly, RAID, 0, Some(clock(0)));
            assert!(slowest_clean.total > fastest.total, "{fastest:?}");
            assert!((slowest_clean.survival - fastest.survival - 3.0).abs() < 1.0e-12);
        }
        // Withdraw retention gate also uses credited survivors: losing two of
        // four and replacing one still fails the 75 percent gate.
        let weak = outcome(WITHDRAW, true, 3, 2);
        assert!(goal_qualified_for(
            RewardProfile::Legacy,
            &weak,
            WITHDRAW,
            4
        ));
        assert!(!goal_qualified_for(V1, &weak, WITHDRAW, 4));
        // Without reinforcement the two gates agree.
        for survivors in 0..=4 {
            let o = outcome(WITHDRAW, true, survivors, 4 - survivors);
            assert_eq!(
                goal_qualified_for(RewardProfile::Legacy, &o, WITHDRAW, 4),
                goal_qualified_for(V1, &o, WITHDRAW, 4)
            );
        }
    }

    #[test]
    fn legacy_profile_is_bit_identical_to_score_outcome() {
        for mission in [
            MissionKind::Raid,
            MissionKind::Withdraw,
            MissionKind::Hold,
            MissionKind::Defend,
            MissionKind::Delay,
        ] {
            for success in [false, true] {
                for survivors in 0..=6 {
                    for actions in [0, 1, 249, 250, 751, 100_000] {
                        let mut o = outcome(
                            mission,
                            success,
                            survivors,
                            4_usize.saturating_sub(survivors),
                        );
                        o.protected_target_health_fraction = Some(0.37);
                        let expected = score_outcome(&o, mission, 4, actions);
                        // A present clock must be ignored by Legacy.
                        let components = score_components(
                            RewardProfile::Legacy,
                            &o,
                            mission,
                            4,
                            actions,
                            Some(&clock(3)),
                        );
                        assert_eq!(components.total.to_bits(), expected.to_bits());
                        assert_eq!(components.time_bonus, 0.0);
                        assert_eq!(components.time_status, TimeBonusStatus::ProfileLegacy);
                        assert_eq!(
                            score_outcome_for(RewardProfile::Legacy, &o, mission, 4, actions, None)
                                .to_bits(),
                            expected.to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn components_are_named_and_sum_to_the_total() {
        let mut o = win(RAID);
        o.protected_target_health_fraction = Some(0.5);
        o.raid_target_damage_fraction = Some(0.25);
        let c = v1(&o, RAID, 500, Some(clock(25)));
        assert_eq!(c.primary, 1000.0);
        assert_eq!(c.survival, 12.0);
        assert_eq!(c.protected_asset, 4.0);
        assert_eq!(c.raid_progress, 5.0);
        assert!((c.time_bonus - 0.75 * 0.75).abs() < 1.0e-12);
        assert!((c.action_penalty - 2.0 / 12.0 * 0.75).abs() < 1.0e-12);
        assert!(
            (c.total
                - (c.primary + c.survival + c.protected_asset + c.raid_progress + c.time_bonus
                    - c.action_penalty))
                .abs()
                < 1.0e-9
        );
        let json = serde_json::to_value(&c).unwrap();
        for key in [
            "profile",
            "primary",
            "survival",
            "protected_asset",
            "raid_progress",
            "time_bonus",
            "action_penalty",
            "total",
            "time_budget",
            "time_fraction",
            "time_status",
            "credited_survivors",
        ] {
            assert!(json.get(key).is_some(), "missing component {key}");
        }
        assert_eq!(json["time_status"], "awarded");
        assert_eq!(json["profile"], "success_time_v1");
        let mut totals = RewardTotals::default();
        totals.add(&c);
        totals.add(&v1(&o, RAID, 0, None));
        let means = totals.means();
        assert_eq!(means["episodes"], 2);
        assert_eq!(means["time_bonus_awarded"], 1);
        assert!((means["time_bonus"].as_f64().unwrap() - 0.75 * 0.75 / 2.0).abs() < 1.0e-12);
        assert_eq!(
            RewardTotals::default().means()["total"],
            serde_json::Value::Null
        );
    }

    #[test]
    fn es_and_ppo_paths_share_one_reward_for_the_same_native_episode() {
        use ach_core::{PlatoonPolicy, Point2, Tick, platoon_policy};
        use ach_minibar::EpisodeConfig;

        let dir = std::env::temp_dir().join(format!(
            "ach-reward-native-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut scenario = EpisodeConfig {
            max_ticks: 24,
            ..EpisodeConfig::default()
        };
        for bot in &mut scenario.bots {
            bot.deadline = Tick(24);
            bot.expires = Tick(36);
        }
        scenario.bots[0].mission = WITHDRAW;
        scenario.bots[0].rally = Point2::new(200.0, 220.0);
        let path = dir.join("withdraw.json");
        std::fs::write(&path, serde_json::to_vec(&scenario).unwrap()).unwrap();
        let cases = crate::prepare_cases(&[path], 0).unwrap();
        let case = &cases[0];
        let model = platoon_policy::new_model(2).unwrap();
        for profile in [RewardProfile::Legacy, V1] {
            let config = crate::TrainingConfig {
                reward_profile: profile,
                hidden: 2,
                ..crate::TrainingConfig::default()
            };
            // ES / greedy train+development evaluation path.
            let stats = crate::evaluate_cases(&cases, &config, &model, &[7]).unwrap();

            let mut episode = case.config.clone();
            episode.seed = 7;
            episode.bots[0].platoon_policy = PlatoonPolicy::Learned;
            episode.bots[0].platoon_model = Some(model.clone());
            let metrics = case.prepared.run_metrics(&episode).unwrap();
            // PPO sampled-rollout path (greedy here: no sampling seed).
            episode.bots[0].policy_trace = true;
            let policy = case.prepared.run_policy_episode(&episode).unwrap();
            assert_eq!(metrics.summary, policy.summary);
            assert_eq!(
                metrics.objective_success_ticks,
                policy.objective_success_ticks
            );

            let reward = |summary: &ach_minibar::EpisodeSummary, ticks: &[Option<u64>; 2]| {
                let outcome = summary.outcomes.iter().find(|o| o.side == 0).unwrap();
                case.reward(
                    profile,
                    0,
                    outcome,
                    summary.issued_actions,
                    ticks,
                    summary.ticks,
                )
            };
            let es = reward(&metrics.summary, &metrics.objective_success_ticks);
            let ppo = reward(&policy.summary, &policy.objective_success_ticks);
            assert_eq!(es, ppo);
            assert_eq!(stats.score, es.total);
            let legacy_total = {
                let outcome = metrics
                    .summary
                    .outcomes
                    .iter()
                    .find(|o| o.side == 0)
                    .unwrap();
                score_outcome(
                    outcome,
                    WITHDRAW,
                    case.initial_combat,
                    metrics.summary.issued_actions,
                )
            };
            if profile == RewardProfile::Legacy {
                assert_eq!(es.total.to_bits(), legacy_total.to_bits());
                assert!(stats.reward_components.is_none());
            } else {
                let components = stats.reward_components.as_ref().unwrap();
                assert_eq!(components.episodes, 1);
                assert_eq!(es.time_status, TimeBonusStatus::Awarded, "{es:?}");
                let tick = metrics.objective_success_ticks[0].unwrap();
                assert_eq!(es.time_fraction, Some(tick as f64 / 24.0));
                assert!(es.time_bonus > 0.0);
                assert_eq!(components.time_bonus, es.time_bonus);
            }
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn profile_names_and_contract_strings_are_distinct_and_legacy_is_frozen() {
        assert_eq!(RewardProfile::default(), RewardProfile::Legacy);
        assert_eq!(
            serde_json::to_string(&RewardProfile::SuccessTimeV1).unwrap(),
            "\"success_time_v1\""
        );
        assert!(serde_json::from_str::<RewardProfile>("\"success_time_v2\"").is_err());
        assert_eq!(
            gradient_contract(RewardProfile::Legacy),
            "existing retained-goal score_outcome; training terminal reward is score / 1000"
        );
        assert!(gradient_contract(V1).contains("success_time_v1"));
        assert_eq!(
            es_contract(RewardProfile::Legacy)["schema"],
            "ach-mission-effect-v2"
        );
        assert_eq!(es_contract(RewardProfile::Legacy)["action_penalty_cap"], 3);
        assert_eq!(es_contract(V1)["profile"], "success_time_v1");
    }
}
