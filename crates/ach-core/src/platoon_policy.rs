//! Versioned observation-legal features for the shared platoon plan selector.
use crate::{policy::DensePolicy, *};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicySamplingConfig {
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyTeacher {
    #[default]
    Coordinated,
    Direct,
}
impl PolicyTeacher {
    pub fn is_coordinated(&self) -> bool {
        *self == Self::Coordinated
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyBehavior {
    Greedy,
    Sampled,
    Teacher,
}

/// A decision at the actor's legal observation boundary. Referee rewards are
/// attached by the trainer only after the native episode has completed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyDecision {
    pub side: u8,
    pub tick: Tick,
    pub mission: MissionKey,
    pub inputs: Vec<f32>,
    pub logits: Vec<f32>,
    pub mask: [bool; 4],
    pub action: usize,
    pub log_probability: f32,
    pub teacher_action: usize,
    pub behavior: PolicyBehavior,
}

pub fn probabilities(logits: &[f32], mask: &[bool]) -> Result<Vec<f32>, CoreError> {
    if logits.len() != mask.len()
        || logits.is_empty()
        || logits.iter().any(|x| !x.is_finite())
        || !mask.iter().any(|x| *x)
    {
        return Err(CoreError::InvalidInput);
    }
    let max = logits
        .iter()
        .zip(mask)
        .filter_map(|(x, m)| m.then_some(*x))
        .fold(f32::NEG_INFINITY, f32::max);
    let mut values = vec![0.0; logits.len()];
    let mut total = 0.0_f64;
    for (i, (&logit, &enabled)) in logits.iter().zip(mask).enumerate() {
        if enabled {
            let p = (f64::from(logit) - f64::from(max)).exp();
            values[i] = p as f32;
            total += p;
        }
    }
    for p in &mut values {
        *p = (f64::from(*p) / total) as f32;
    }
    Ok(values)
}

pub(crate) fn sample_action(probabilities: &[f32], random: &mut u64) -> usize {
    // SplitMix64: separate actor randomness; never consumes the engine RNG.
    *random = random.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *random;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^= z >> 31;
    let draw = ((z >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64));
    let mut sum = 0.0;
    let mut last = 0;
    for (i, p) in probabilities.iter().enumerate() {
        if *p > 0.0 {
            last = i;
            sum += f64::from(*p);
            if draw < sum {
                return i;
            }
        }
    }
    last
}

pub const FEATURE_SCHEMA: &str = "ach-platoon-features-v1";
pub const ACTION_NAMES: [&str; 4] = ["direct", "screen", "pincer", "regroup"];
pub const INPUT_NAMES: [&str; 43] = [
    "mission_hold",
    "mission_withdraw",
    "mission_delay",
    "mission_defend",
    "mission_raid",
    "intent_preserve",
    "intent_raid",
    "intent_sacrifice",
    "own_combat_count_16",
    "current_contacts_16",
    "unknown_contact_fraction",
    "own_health_fraction",
    "own_min_range_512",
    "own_max_range_512",
    "known_enemy_max_range_512",
    "known_contact_fraction",
    "own_mean_speed_100",
    "known_enemy_mean_speed_100",
    "squads_8",
    "centroid_to_objective_map_fraction",
    "centroid_to_rally_map_fraction",
    "protected_asset_present",
    "protected_asset_health_fraction",
    "nearest_contact_to_asset_map_fraction",
    "remaining_deadline_fraction",
    "current_direct",
    "current_screen",
    "current_pincer",
    "current_regroup",
    "plan_age_300_ticks",
    "mean_squad_quality",
    "support_cohesion_fraction",
    "stage_approach",
    "stage_staging",
    "stage_commit",
    "stage_screen",
    "stage_engaged",
    "stage_assemble",
    "stage_assembled",
    "stage_withdraw",
    "stage_expired",
    "stage_age_300_ticks",
    "plan_dwell_remaining_60_ticks",
];

#[derive(Clone, Copy, Debug)]
pub struct PlatoonPolicyContext {
    pub plan: Option<usize>,
    pub plan_started: Tick,
    pub stage: Option<usize>,
    pub stage_started: Tick,
    pub mean_squad_quality: f32,
}
impl Default for PlatoonPolicyContext {
    fn default() -> Self {
        Self {
            plan: None,
            plan_started: Tick(0),
            stage: None,
            stage_started: Tick(0),
            mean_squad_quality: 1.0,
        }
    }
}

pub fn new_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA,
        INPUT_NAMES.iter().map(|s| (*s).into()).collect(),
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        hidden,
    )
}
pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    model.validate()?;
    if model.feature_schema != FEATURE_SCHEMA
        || model.input_names != INPUT_NAMES
        || model.action_names != ACTION_NAMES
    {
        return Err(CoreError::UnsupportedSchema);
    }
    Ok(())
}

pub fn action_mask(
    order: &MissionOrder,
    s: &ActorSnapshot,
    context: PlatoonPolicyContext,
) -> [bool; 4] {
    let protected = match order.success {
        SuccessCondition::ProtectUntil { target, .. } => Some(target),
        _ if order.kind == MissionKind::Defend => order.target,
        _ => None,
    };
    let asset_lost = protected.is_some_and(|id| {
        s.own(id)
            .is_none_or(|unit| !unit.active || unit.health <= 0.0 || !unit.position.finite())
    });
    // Match lifecycle overrides before the planner's ordinary minimum dwell.
    if order.kind == MissionKind::Withdraw
        || s.tick >= order.deadline.min(order.expires)
        || asset_lost
    {
        return [false, false, false, true];
    }
    if let Some(plan) = context.plan.filter(|&plan| plan < 4)
        && s.tick.0 < context.plan_started.0.saturating_add(60)
    {
        let mut mask = [false; 4];
        mask[plan] = true;
        return mask;
    }
    [true; 4]
}

/// Option-aware actor mask. `RaidPlanMask::All` is exactly [`action_mask`].
/// `NoScreen` clears Screen only from a learned Raid mask that is otherwise
/// free of protected-asset goals and still has another legal action, so
/// lifecycle, Withdraw, asset-loss and dwell masks are never narrowed or emptied.
pub fn action_mask_with_raid_plan_mask(
    order: &MissionOrder,
    s: &ActorSnapshot,
    context: PlatoonPolicyContext,
    raid_plan_mask: RaidPlanMask,
) -> [bool; 4] {
    let mut mask = action_mask(order, s, context);
    if raid_plan_mask == RaidPlanMask::NoScreen
        && order.kind == MissionKind::Raid
        && !matches!(order.success, SuccessCondition::ProtectUntil { .. })
        && mask[1]
        && mask.iter().filter(|legal| **legal).count() > 1
    {
        mask[1] = false;
    }
    mask
}

pub fn features(
    order: &MissionOrder,
    s: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
    context: PlatoonPolicyContext,
) -> [f32; 43] {
    let mut x = [0.0; 43];
    x[match order.kind {
        MissionKind::Hold => 0,
        MissionKind::Withdraw => 1,
        MissionKind::Delay => 2,
        MissionKind::Defend => 3,
        MissionKind::Raid => 4,
    }] = 1.0;
    x[match order.intent {
        Doctrine::Preserve => 5,
        Doctrine::Raid => 6,
        Doctrine::Sacrifice => 7,
    }] = 1.0;
    let units: Vec<_> = members
        .values()
        .flatten()
        .filter_map(|id| s.own(*id))
        .filter(|u| u.active && u.health > 0.0 && u.role == UnitRole::Combat)
        .collect();
    let contacts: Vec<_> = s.current_contacts().collect();
    let profiles: Vec<_> = contacts
        .iter()
        .filter_map(|c| s.profile_for_contact(c))
        .collect();
    let fraction =
        |numerator: f32, denominator: f32| (numerator / denominator.max(1.0)).clamp(0.0, 1.0);
    x[8] = fraction(units.len() as f32, 16.0);
    x[9] = fraction(contacts.len() as f32, 16.0);
    x[10] = fraction(
        (contacts.len() - profiles.len()) as f32,
        contacts.len() as f32,
    );
    x[11] = fraction(
        units.iter().map(|u| u.health).sum(),
        units.iter().map(|u| u.max_health).sum(),
    );
    x[12] = fraction(
        units
            .iter()
            .map(|u| u.range)
            .reduce(f32::min)
            .unwrap_or(0.0),
        512.0,
    );
    x[13] = fraction(units.iter().map(|u| u.range).fold(0.0, f32::max), 512.0);
    x[14] = fraction(profiles.iter().map(|p| p.range).fold(0.0, f32::max), 512.0);
    x[15] = fraction(profiles.len() as f32, contacts.len() as f32);
    x[16] = fraction(
        units.iter().map(|u| u.speed).sum::<f32>() / units.len().max(1) as f32,
        100.0,
    );
    x[17] = fraction(
        profiles.iter().map(|p| p.speed).sum::<f32>() / profiles.len().max(1) as f32,
        100.0,
    );
    x[18] = fraction(
        members
            .values()
            .filter(|ids| {
                ids.iter()
                    .any(|id| s.own(*id).is_some_and(|u| u.active && u.health > 0.0))
            })
            .count() as f32,
        8.0,
    );
    let centroid = if units.is_empty() {
        order.region.center
    } else {
        Point2::new(
            units.iter().map(|u| u.position.x).sum::<f32>() / units.len() as f32,
            units.iter().map(|u| u.position.z).sum::<f32>() / units.len() as f32,
        )
    };
    let diagonal = s.map_size.x.hypot(s.map_size.z).max(1.0);
    x[19] = fraction(centroid.distance(order.region.center), diagonal);
    x[20] = fraction(centroid.distance(order.rally), diagonal);
    let asset = (order.kind == MissionKind::Defend)
        .then_some(order.target)
        .flatten()
        .and_then(|id| s.own(id))
        .filter(|u| u.active && u.health > 0.0);
    x[21] = f32::from(asset.is_some());
    if let Some(asset) = asset {
        x[22] = fraction(asset.health, asset.max_health);
        x[23] = fraction(
            contacts
                .iter()
                .map(|c| c.position.distance(asset.position))
                .fold(diagonal, f32::min),
            diagonal,
        );
    }
    x[24] = fraction(
        order.deadline.0.saturating_sub(s.tick.0) as f32,
        order.deadline.0.saturating_sub(order.issued.0) as f32,
    );
    if let Some(plan) = context.plan.filter(|&plan| plan < 4) {
        x[25 + plan] = 1.0;
        x[29] = fraction(
            s.tick.0.saturating_sub(context.plan_started.0) as f32,
            300.0,
        );
        x[42] = fraction(
            context
                .plan_started
                .0
                .saturating_add(60)
                .saturating_sub(s.tick.0) as f32,
            60.0,
        );
    }
    x[30] = context.mean_squad_quality.clamp(0.0, 1.0);
    let reach = units.iter().map(|u| u.range).fold(64.0, f32::max);
    x[31] = fraction(
        units
            .iter()
            .filter(|u| u.position.distance(centroid) <= reach)
            .count() as f32,
        units.len() as f32,
    );
    if let Some(stage) = context.stage.filter(|&stage| stage < 9) {
        x[32 + stage] = 1.0;
        x[41] = fraction(
            s.tick.0.saturating_sub(context.stage_started.0) as f32,
            300.0,
        );
    }
    x
}
