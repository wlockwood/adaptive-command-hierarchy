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
pub const FEATURE_SCHEMA_V2: &str = "ach-platoon-features-v2";
pub const FEATURE_SCHEMA_V3: &str = "ach-platoon-features-v3";
pub const FEATURE_SCHEMA_V4: &str = "ach-platoon-features-v4";
/// Fixed valuation convention, not an exchange rate or a referee reward.
pub const VALUE_ENERGY_PER_METAL: f64 = 60.0;
pub const EXTRA_INPUT_NAMES_V4: [&str; 16] = [
    "terrain_known",
    "terrain_elevation_span_256",
    "own_mean_elevation_rel_128",
    "objective_elevation_rel_128",
    "contact_mean_elevation_rel_128",
    "own_minus_contact_elevation_128",
    "own_minus_objective_elevation_128",
    "direct_corridor_passable_fraction",
    "direct_corridor_max_rise_128",
    "left_flank_passable_fraction",
    "right_flank_passable_fraction",
    "flank_passability_asymmetry",
    "left_flank_elevation_rel_128",
    "right_flank_elevation_rel_128",
    "own_local_passable_fraction",
    "objective_local_passable_fraction",
];
pub const EXTRA_INPUT_NAMES_V3: [&str; 12] = [
    "own_combat_count_scale",
    "current_contacts_scale",
    "live_squads_scale",
    "own_combat_value_scale",
    "identified_enemy_combat_value_scale",
    "identified_enemy_combat_value_share",
    "own_combat_cost_known_fraction",
    "current_enemy_cost_known_fraction",
    "combat_value_share_known",
    "own_resource_metal_scale",
    "own_resource_energy_scale",
    "unknown_current_contacts_scale",
];
pub const EXTRA_INPUT_NAMES_V2: [&str; 21] = [
    "target_position_known",
    "target_current_los",
    "target_dx_map_fraction",
    "target_dz_map_fraction",
    "target_distance_map_fraction",
    "target_health_known",
    "target_health_fraction",
    "own_sight_known_fraction",
    "best_geometric_witness_slack_512",
    "own_geometric_witness_fraction",
    "own_in_contact_weapon_range_fraction",
    "arrival_eta_spread_60_seconds",
    "arrival_lag_fraction",
    "min_pair_surface_clearance_256",
    "close_pair_surface_fraction",
    "local_known_enemy_health_share",
    "local_known_enemy_dps_share",
    "own_short_range_fraction",
    "own_long_range_fraction",
    "remembered_contact_fraction",
    "nearest_current_contact_map_fraction",
];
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
    let compatible = match model.feature_schema.as_str() {
        FEATURE_SCHEMA => model.input_names == INPUT_NAMES,
        FEATURE_SCHEMA_V2 => model.input_names.iter().map(String::as_str).eq(INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .copied()),
        FEATURE_SCHEMA_V3 => model.input_names.iter().map(String::as_str).eq(INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .chain(EXTRA_INPUT_NAMES_V3.iter())
            .copied()),
        FEATURE_SCHEMA_V4 => model.input_names.iter().map(String::as_str).eq(INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .chain(EXTRA_INPUT_NAMES_V3.iter())
            .chain(EXTRA_INPUT_NAMES_V4.iter())
            .copied()),
        _ => false,
    };
    if !compatible || model.action_names != ACTION_NAMES {
        return Err(CoreError::UnsupportedSchema);
    }
    Ok(())
}

pub fn new_model_v2(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA_V2,
        INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .map(|s| (*s).into())
            .collect(),
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        hidden,
    )
}

fn upgrade_rows(model: &DensePolicy, mut upgraded: DensePolicy) -> DensePolicy {
    let rows = if model.hidden == 0 {
        ACTION_NAMES.len()
    } else {
        model.hidden
    };
    let old_stride = model.input_names.len() + 1;
    let new_stride = upgraded.input_names.len() + 1;
    for row in 0..rows {
        upgraded.parameters[row * new_stride..row * new_stride + old_stride]
            .copy_from_slice(&model.parameters[row * old_stride..(row + 1) * old_stride]);
    }
    if model.hidden > 0 {
        upgraded.parameters[rows * new_stride..]
            .copy_from_slice(&model.parameters[rows * old_stride..]);
    }
    upgraded
}

/// Expand input rows without changing any legacy coefficient or output row.
/// Newly exposed facts initially have zero weight, preserving legacy logits.
pub fn upgrade_model_v2(model: &DensePolicy) -> Result<DensePolicy, CoreError> {
    validate_model(model)?;
    if matches!(
        model.feature_schema.as_str(),
        FEATURE_SCHEMA_V3 | FEATURE_SCHEMA_V4
    ) {
        return Err(CoreError::UnsupportedSchema);
    }
    if model.feature_schema == FEATURE_SCHEMA_V2 {
        return Ok(model.clone());
    }
    Ok(upgrade_rows(model, new_model_v2(model.hidden)?))
}

pub fn new_model_v3(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA_V3,
        INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .chain(EXTRA_INPUT_NAMES_V3.iter())
            .map(|s| (*s).into())
            .collect(),
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        hidden,
    )
}

/// Keep the original bias, every existing input coefficient, and output rows;
/// append zero input coefficients so upgrading preserves the old logits.
pub fn upgrade_model_v3(model: &DensePolicy) -> Result<DensePolicy, CoreError> {
    validate_model(model)?;
    if model.feature_schema == FEATURE_SCHEMA_V4 {
        return Err(CoreError::UnsupportedSchema);
    }
    if model.feature_schema == FEATURE_SCHEMA_V3 {
        return Ok(model.clone());
    }
    Ok(upgrade_rows(model, new_model_v3(model.hidden)?))
}

pub fn new_model_v4(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA_V4,
        INPUT_NAMES
            .iter()
            .chain(EXTRA_INPUT_NAMES_V2.iter())
            .chain(EXTRA_INPUT_NAMES_V3.iter())
            .chain(EXTRA_INPUT_NAMES_V4.iter())
            .map(|s| (*s).into())
            .collect(),
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        hidden,
    )
}

/// Upgrade v1, v2, or v3 to `ach-platoon-features-v4`, zero-padding new terrain weights
/// so logits are unchanged until trained.
pub fn upgrade_model_v4(model: &DensePolicy) -> Result<DensePolicy, CoreError> {
    validate_model(model)?;
    if model.feature_schema == FEATURE_SCHEMA_V4 {
        return Ok(model.clone());
    }
    Ok(upgrade_rows(model, new_model_v4(model.hidden)?))
}

/// The checkpoint owns its feature schema; legacy checkpoints keep exactly
/// their original 43 inputs and all action masks/executors remain unchanged.
pub fn model_features(
    model: &DensePolicy,
    order: &MissionOrder,
    s: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
    context: PlatoonPolicyContext,
) -> Result<Vec<f32>, CoreError> {
    validate_model(model)?;
    let mut x = features(order, s, members, context).to_vec();
    if matches!(
        model.feature_schema.as_str(),
        FEATURE_SCHEMA_V2 | FEATURE_SCHEMA_V3 | FEATURE_SCHEMA_V4
    ) {
        x.extend(features_v2_extra(order, s, members));
    }
    if matches!(
        model.feature_schema.as_str(),
        FEATURE_SCHEMA_V3 | FEATURE_SCHEMA_V4
    ) {
        x.extend(features_v3_extra(s, members));
    }
    if model.feature_schema == FEATURE_SCHEMA_V4 {
        x.extend(features_v4_extra(order, s, members));
    }
    Ok(x)
}

fn features_v3_extra(s: &ActorSnapshot, members: &BTreeMap<SquadId, Vec<UnitId>>) -> [f32; 12] {
    let live = |u: &&OwnUnit| u.active && u.health > 0.0;
    let ids: std::collections::BTreeSet<_> = members.values().flatten().copied().collect();
    let own: Vec<_> = ids
        .iter()
        .filter_map(|id| s.own(*id))
        .filter(live)
        .filter(|u| u.role == UnitRole::Combat)
        .collect();
    let current: Vec<_> = s.current_contacts().collect();
    let live_squads = members
        .values()
        .filter(|ids| {
            ids.iter()
                .any(|id| s.own(*id).is_some_and(|u| u.active && u.health > 0.0))
        })
        .count();
    // Identified noncombat units are excluded by the public physical profile
    // role. Unknown identities remain explicit unknown potential combatants.
    let enemies: Vec<_> = current
        .iter()
        .filter(|c| {
            s.profile_for_contact(c)
                .is_none_or(|p| p.role == UnitRole::Combat)
        })
        .collect();
    let cost = |p: &UnitProfile| {
        p.cost
            .valid()
            .then_some(p.cost.metal + p.cost.energy / VALUE_ENERGY_PER_METAL)
    };
    let own_values: Vec<_> = own
        .iter()
        .filter_map(|u| s.profiles.get(&u.definition))
        .filter_map(cost)
        .collect();
    let enemy_values: Vec<_> = enemies
        .iter()
        .filter_map(|c| s.profile_for_contact(c))
        .filter_map(cost)
        .collect();
    let own_value: f64 = own_values.iter().sum();
    let enemy_value: f64 = enemy_values.iter().sum();
    let fraction = |n: usize, d: usize| n as f32 / d.max(1) as f32;
    // Smooth bounded counts: no global hard cap at 16, 128, or 512.
    let count_scale = |n: usize, half: f64| (n as f64 / (n as f64 + half)) as f32;
    // Bounded log resource/value scale, half-height at 10,000 metal-equivalent.
    let value_scale = |v: f64| {
        let log = v.max(0.0).ln_1p();
        (log / (log + 10000.0_f64.ln_1p())) as f32
    };
    let complete =
        !own.is_empty() && own_values.len() == own.len() && enemy_values.len() == enemies.len();
    [
        count_scale(own.len(), 16.0),
        count_scale(current.len(), 16.0),
        count_scale(live_squads, 8.0),
        value_scale(own_value),
        value_scale(enemy_value),
        if enemy_value + own_value > 0.0 {
            (enemy_value / (enemy_value + own_value)) as f32
        } else {
            0.0
        },
        fraction(own_values.len(), own.len()),
        fraction(enemy_values.len(), enemies.len()),
        f32::from(complete),
        value_scale(s.resources.metal),
        value_scale(s.resources.energy / VALUE_ENERGY_PER_METAL),
        count_scale(enemies.len() - enemy_values.len(), 16.0),
    ]
}

fn features_v2_extra(
    order: &MissionOrder,
    s: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
) -> [f32; 21] {
    let mut x = [0.0; 21];
    let fraction = |n: usize, d: usize| n as f32 / d.max(1) as f32;
    let live = |u: &&OwnUnit| u.active && u.health > 0.0;
    // Stable set order also prevents accidental duplicate roster IDs from
    // counting the same unit twice in physical geometry or force strength.
    let ids: std::collections::BTreeSet<_> = members.values().flatten().copied().collect();
    let own: Vec<_> = ids
        .iter()
        .filter_map(|id| s.own(*id))
        .filter(live)
        .filter(|u| u.role == UnitRole::Combat)
        .collect();
    let observers: Vec<_> = s.units.iter().filter(live).collect();
    let current: Vec<_> = s.current_contacts().collect();
    let diagonal = s.map_size.x.hypot(s.map_size.z).max(1.0);
    let centroid = if own.is_empty() {
        None
    } else {
        Some(Point2::new(
            own.iter().map(|u| u.position.x).sum::<f32>() / own.len() as f32,
            own.iter().map(|u| u.position.z).sum::<f32>() / own.len() as f32,
        ))
    };
    let target_id = order.target.or(match order.success {
        SuccessCondition::ProtectUntil { target, .. } | SuccessCondition::Destroy { target } => {
            Some(target)
        }
        _ => None,
    });
    let asset = target_id
        .and_then(|id| s.own(id))
        .filter(|u| u.active && u.health > 0.0);
    let contact = target_id.and_then(|id| s.contacts.iter().find(|c| c.id == id));
    // Remembered positions remain explicitly observed memory, never hidden
    // current positions or a substitute for live target/health evidence.
    let target_position = asset
        .map(|u| u.position)
        .or_else(|| contact.map(|c| c.position));
    x[0] = f32::from(target_position.is_some());
    x[1] = f32::from(contact.is_some_and(|c| c.visibility == Visibility::LineOfSight));
    if let (Some(target), Some(center)) = (target_position, centroid) {
        x[2] = ((target.x - center.x) / diagonal).clamp(-1.0, 1.0);
        x[3] = ((target.z - center.z) / diagonal).clamp(-1.0, 1.0);
        x[4] = (target.distance(center) / diagonal).clamp(0.0, 1.0);
    }
    let health = asset.map(|u| u.health / u.max_health).or_else(|| {
        contact
            .filter(|c| c.current())
            .and_then(|c| c.health_fraction)
    });
    x[5] = f32::from(health.is_some());
    x[6] = health.unwrap_or(0.0).clamp(0.0, 1.0);
    x[7] = fraction(
        observers
            .iter()
            .filter(|u| s.own_sight_ranges.contains_key(&u.id))
            .count(),
        observers.len(),
    );
    if let Some(target) = target_position {
        let slacks: Vec<_> = observers
            .iter()
            .filter_map(|u| {
                s.own_sight_ranges
                    .get(&u.id)
                    .map(|sight| sight - u.position.distance(target))
            })
            .collect();
        // A geometric range margin is not terrain/cloak visibility evidence.
        x[8] = slacks
            .iter()
            .copied()
            .reduce(f32::max)
            .map_or(0.0, |v| (v / 512.0).clamp(-1.0, 1.0));
        x[9] = fraction(
            slacks.iter().filter(|v| **v >= 0.0).count(),
            observers.len(),
        );
        let etas: Vec<_> = own
            .iter()
            .map(|u| {
                let distance = (u.position.distance(target) - u.range).max(0.0);
                if distance == 0.0 {
                    0.0
                } else if u.speed > 0.0 {
                    (distance / u.speed).min(3600.0)
                } else {
                    3600.0
                }
            })
            .collect();
        if let Some(best) = etas.iter().copied().reduce(f32::min) {
            let last = etas.iter().copied().fold(best, f32::max);
            x[11] = ((last - best) / 60.0).clamp(0.0, 1.0);
            x[12] = fraction(
                etas.iter().filter(|eta| **eta > best + 5.0).count(),
                etas.len(),
            );
        }
    }
    x[10] = fraction(
        own.iter()
            .filter(|u| {
                u.range > 0.0
                    && current
                        .iter()
                        .any(|c| u.position.distance(c.position) <= u.range)
            })
            .count(),
        own.len(),
    );
    let radius = |u: &OwnUnit| {
        s.profiles
            .get(&u.definition)
            .map(|p| p.combat.radius)
            .filter(|r| *r > 0.0)
    };
    let mut clearances = Vec::new();
    for (i, a) in own.iter().enumerate() {
        for b in &own[i + 1..] {
            if let (Some(ar), Some(br)) = (radius(a), radius(b)) {
                clearances.push(a.position.distance(b.position) - ar - br);
            }
        }
    }
    x[13] = clearances
        .iter()
        .copied()
        .reduce(f32::min)
        .map_or(0.0, |v| (v / 256.0).clamp(-1.0, 1.0));
    x[14] = fraction(
        clearances.iter().filter(|v| **v < 96.0).count(),
        clearances.len(),
    );
    // Local means a current contact within a 512-unit margin of an exchange
    // range of a member. Identified factories never inflate combat strength.
    let enemies: Vec<_> = current
        .iter()
        .filter_map(|c| {
            let p = s.profile_for_contact(c)?;
            (p.role == UnitRole::Combat
                && own
                    .iter()
                    .any(|u| u.position.distance(c.position) <= u.range.max(p.range) + 512.0))
            .then_some((*c, p))
        })
        .collect();
    let own_hp: f64 = own.iter().map(|u| f64::from(u.health)).sum();
    let enemy_hp: f64 = enemies
        .iter()
        .filter_map(|(c, p)| {
            c.health_fraction
                .map(|h| f64::from(h) * f64::from(p.health))
        })
        .sum();
    let own_dps: f64 = own
        .iter()
        .filter_map(|u| s.profiles.get(&u.definition))
        .map(|p| f64::from(p.combat.nominal_dps))
        .sum();
    let enemy_dps: f64 = enemies
        .iter()
        .map(|(_, p)| f64::from(p.combat.nominal_dps))
        .sum();
    let share = |enemy: f64, friendly: f64| {
        if enemy + friendly > 0.0 {
            (enemy / (enemy + friendly)) as f32
        } else {
            0.0
        }
    };
    x[15] = share(enemy_hp, own_hp);
    x[16] = share(enemy_dps, own_dps);
    x[17] = fraction(own.iter().filter(|u| u.range < 256.0).count(), own.len());
    x[18] = fraction(own.iter().filter(|u| u.range >= 600.0).count(), own.len());
    x[19] = fraction(
        s.contacts
            .iter()
            .filter(|c| matches!(c.visibility, Visibility::Remembered | Visibility::Ghost))
            .count(),
        s.contacts.len(),
    );
    if let Some(center) = centroid {
        x[20] = current
            .iter()
            .map(|c| center.distance(c.position))
            .reduce(f32::min)
            .map_or(0.0, |d| (d / diagonal).clamp(0.0, 1.0));
    }
    x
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
/// `AssaultOnly` additionally clears `Regroup` when `EmergencyRetreat` is not
/// permitted.
pub fn action_mask_with_raid_plan_mask(
    order: &MissionOrder,
    s: &ActorSnapshot,
    context: PlatoonPolicyContext,
    raid_plan_mask: RaidPlanMask,
) -> [bool; 4] {
    let mut mask = action_mask(order, s, context);
    if matches!(
        raid_plan_mask,
        RaidPlanMask::NoScreen | RaidPlanMask::AssaultOnly
    ) && order.kind == MissionKind::Raid
        && !matches!(order.success, SuccessCondition::ProtectUntil { .. })
    {
        if mask[1] && mask.iter().filter(|legal| **legal).count() > 1 {
            mask[1] = false;
        }
        if raid_plan_mask == RaidPlanMask::AssaultOnly
            && !order
                .deviations
                .contains(&PermittedDeviation::EmergencyRetreat)
            && mask[3]
            && mask.iter().filter(|legal| **legal).count() > 1
        {
            mask[3] = false;
        }
    }
    mask
}

/// Platoon-membership-aware actor mask. Matches `action_mask_with_raid_plan_mask`
/// for `All` and `NoScreen`, and under `AssaultOnly` also removes `Pincer`
/// on free Raids when fewer than two squads have live active combat units.
pub fn action_mask_for_platoon(
    order: &MissionOrder,
    s: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
    context: PlatoonPolicyContext,
    raid_plan_mask: RaidPlanMask,
) -> [bool; 4] {
    let mut mask = action_mask_with_raid_plan_mask(order, s, context, raid_plan_mask);
    if raid_plan_mask == RaidPlanMask::AssaultOnly
        && order.kind == MissionKind::Raid
        && !matches!(order.success, SuccessCondition::ProtectUntil { .. })
    {
        let live_squads = members
            .values()
            .filter(|ids| {
                ids.iter().any(|id| {
                    s.own(*id)
                        .is_some_and(|u| u.active && u.health > 0.0 && u.position.finite())
                })
            })
            .count();
        if live_squads < 2 && mask[2] && mask.iter().filter(|&&b| b).count() > 1 {
            mask[2] = false;
        }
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

/// Observation-legal terrain/corridor features computed with O(1) lookups directly
/// on `ActorSnapshot::known_terrain` without re-validating the entire map.
pub fn features_v4_extra(
    order: &MissionOrder,
    s: &ActorSnapshot,
    members: &BTreeMap<SquadId, Vec<UnitId>>,
) -> [f32; 16] {
    let Some(terrain) = s.known_terrain.as_deref() else {
        return [0.0; 16];
    };
    let mut x = [0.0_f32; 16];
    x[0] = 1.0;

    let mut min_h = f32::INFINITY;
    let mut max_h = f32::NEG_INFINITY;
    let mut sum_h = 0.0_f64;
    let mut count_h = 0_usize;
    for &h in &terrain.heights.values {
        if h.is_finite() {
            min_h = min_h.min(h);
            max_h = max_h.max(h);
            sum_h += f64::from(h);
            count_h += 1;
        }
    }
    let mean_h = if count_h > 0 {
        (sum_h / count_h as f64) as f32
    } else {
        0.0
    };
    if count_h > 0 && min_h.is_finite() && max_h.is_finite() {
        x[1] = ((max_h - min_h).max(0.0) / 256.0).clamp(0.0, 1.0);
    }

    let live = |u: &&OwnUnit| u.active && u.health > 0.0 && u.position.finite();
    let ids: std::collections::BTreeSet<_> = members.values().flatten().copied().collect();
    let units: Vec<_> = ids
        .iter()
        .filter_map(|id| s.own(*id))
        .filter(live)
        .filter(|u| u.role == UnitRole::Combat)
        .collect();
    let contacts: Vec<_> = s
        .current_contacts()
        .filter(|c| c.position.finite())
        .collect();

    let own_centroid = if units.is_empty() {
        order.region.center
    } else {
        Point2::new(
            units.iter().map(|u| u.position.x).sum::<f32>() / units.len() as f32,
            units.iter().map(|u| u.position.z).sum::<f32>() / units.len() as f32,
        )
    };
    let target_id = order.target.or(match order.success {
        SuccessCondition::ProtectUntil { target, .. } | SuccessCondition::Destroy { target } => {
            Some(target)
        }
        _ => None,
    });
    let objective_pos = if order.kind == MissionKind::Defend {
        target_id
            .and_then(|id| s.own(id))
            .filter(live)
            .map(|u| u.position)
            .unwrap_or(order.region.center)
    } else if order.kind == MissionKind::Raid {
        target_id
            .and_then(|id| contacts.iter().copied().find(|c| c.id == id))
            .map(|c| c.position)
            .unwrap_or(order.region.center)
    } else {
        order.region.center
    };
    let contact_centroid = if contacts.is_empty() {
        None
    } else {
        Some(Point2::new(
            contacts.iter().map(|c| c.position.x).sum::<f32>() / contacts.len() as f32,
            contacts.iter().map(|c| c.position.z).sum::<f32>() / contacts.len() as f32,
        ))
    };

    let own_elev = if units.is_empty() {
        terrain.elevation_at(own_centroid)
    } else {
        let mut sum = 0.0_f64;
        let mut n = 0_usize;
        for u in &units {
            if let Some(e) = terrain.elevation_at(u.position) {
                sum += f64::from(e);
                n += 1;
            }
        }
        if n > 0 {
            Some((sum / n as f64) as f32)
        } else {
            terrain.elevation_at(own_centroid)
        }
    };
    let obj_elev = terrain.elevation_at(objective_pos);
    let contact_elev = if contacts.is_empty() {
        None
    } else {
        let mut sum = 0.0_f64;
        let mut n = 0_usize;
        for c in &contacts {
            if let Some(e) = terrain.elevation_at(c.position) {
                sum += f64::from(e);
                n += 1;
            }
        }
        (n > 0).then(|| (sum / n as f64) as f32)
    };

    let rel = |a: Option<f32>, b: Option<f32>| -> f32 {
        match (a, b) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() => {
                ((a - b) / 128.0).clamp(-1.0, 1.0)
            }
            _ => 0.0,
        }
    };
    x[2] = rel(own_elev, Some(mean_h));
    x[3] = rel(obj_elev, Some(mean_h));
    x[4] = rel(contact_elev, Some(mean_h));
    x[5] = rel(own_elev, contact_elev);
    x[6] = rel(own_elev, obj_elev);

    let mut class_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for u in &units {
        if let Some(class) = s.own_movement_classes.get(&u.id) {
            *class_counts.entry(class.as_str()).or_insert(0) += 1;
        }
    }
    let move_class = class_counts
        .into_iter()
        .max_by(|(ca, na), (cb, nb)| na.cmp(nb).then_with(|| cb.cmp(ca)))
        .map(|(cls, _)| cls)
        .or_else(|| {
            terrain
                .passability
                .first()
                .map(|layer| layer.movement_class.as_str())
        });

    let start = own_centroid;
    let goal = contact_centroid.unwrap_or_else(|| {
        if order.kind == MissionKind::Defend {
            let to_center_x = order.region.center.x - start.x;
            let to_center_z = order.region.center.z - start.z;
            if to_center_x.hypot(to_center_z) > 1.0 {
                Point2::new(
                    (order.region.center.x + to_center_x).clamp(0.0, s.map_size.x),
                    (order.region.center.z + to_center_z).clamp(0.0, s.map_size.z),
                )
            } else {
                objective_pos
            }
        } else {
            objective_pos
        }
    });
    let dx = goal.x - start.x;
    let dz = goal.z - start.z;
    let dist = dx.hypot(dz);
    let (fwd_x, fwd_z) = if dist > 1.0 {
        (dx / dist, dz / dist)
    } else {
        (1.0, 0.0)
    };
    let (left_x, left_z) = (-fwd_z, fwd_x);
    let flank_offset = (dist * 0.35).clamp(192.0, 768.0);
    let base_own_elev = own_elev.unwrap_or(mean_h);
    const FRACTIONS: [f32; 5] = [0.15, 0.325, 0.5, 0.675, 0.85];

    let mut direct_pass = 0_usize;
    let mut direct_max_rise = 0.0_f32;
    let mut left_pass = 0_usize;
    let mut right_pass = 0_usize;
    let mut left_elev_sum = 0.0_f64;
    let mut left_elev_count = 0_usize;
    let mut right_elev_sum = 0.0_f64;
    let mut right_elev_count = 0_usize;

    for t in FRACTIONS {
        let px = start.x + dx * t;
        let pz = start.z + dz * t;
        let direct_pt = Point2::new(px, pz);
        if let Some(cls) = move_class
            && terrain.cell_passable_at(cls, direct_pt) == Some(true)
        {
            direct_pass += 1;
        }
        if let Some(e) = terrain.elevation_at(direct_pt) {
            direct_max_rise = direct_max_rise.max(((e - base_own_elev).max(0.0) / 128.0).clamp(0.0, 1.0));
        }

        let offset = flank_offset * (std::f32::consts::PI * t).sin();
        let left_pt = Point2::new(px + left_x * offset, pz + left_z * offset);
        let right_pt = Point2::new(px - left_x * offset, pz - left_z * offset);
        if let Some(cls) = move_class {
            if terrain.cell_passable_at(cls, left_pt) == Some(true) {
                left_pass += 1;
            }
            if terrain.cell_passable_at(cls, right_pt) == Some(true) {
                right_pass += 1;
            }
        }
        if let Some(e) = terrain.elevation_at(left_pt) {
            left_elev_sum += f64::from((e - mean_h) / 128.0);
            left_elev_count += 1;
        }
        if let Some(e) = terrain.elevation_at(right_pt) {
            right_elev_sum += f64::from((e - mean_h) / 128.0);
            right_elev_count += 1;
        }
    }

    x[7] = direct_pass as f32 / FRACTIONS.len() as f32;
    x[8] = direct_max_rise.clamp(0.0, 1.0);
    x[9] = left_pass as f32 / FRACTIONS.len() as f32;
    x[10] = right_pass as f32 / FRACTIONS.len() as f32;
    x[11] = (x[9] - x[10]).clamp(-1.0, 1.0);
    x[12] = if left_elev_count > 0 {
        ((left_elev_sum / left_elev_count as f64) as f32).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    x[13] = if right_elev_count > 0 {
        ((right_elev_sum / right_elev_count as f64) as f32).clamp(-1.0, 1.0)
    } else {
        0.0
    };

    let local_pass = |center: Point2| -> f32 {
        let Some(cls) = move_class else {
            return 0.0;
        };
        const OFFSETS: [(f32, f32); 5] = [
            (0.0, 0.0),
            (192.0, 0.0),
            (-192.0, 0.0),
            (0.0, 192.0),
            (0.0, -192.0),
        ];
        let count = OFFSETS
            .into_iter()
            .filter(|&(ox, oz)| {
                terrain.cell_passable_at(cls, Point2::new(center.x + ox, center.z + oz))
                    == Some(true)
            })
            .count();
        count as f32 / OFFSETS.len() as f32
    };
    x[14] = local_pass(own_centroid);
    x[15] = local_pass(objective_pos);

    for value in &mut x {
        if !value.is_finite() {
            *value = 0.0;
        }
    }
    x
}
