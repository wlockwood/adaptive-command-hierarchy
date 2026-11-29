//! Actor-visible formation selection. Formation geometry and orders remain in
//! the fixed executor.
use crate::brains::{platoon_plan::SquadRole, squad::SquadController};
use crate::policy::DensePolicy;
use crate::{
    ActorSnapshot, CoreError, FormationMode, FormationState, MissionKind, Point2, SquadAssignment,
    Tick,
};
use serde::{Deserialize, Serialize};

#[path = "squad_policy/deferred.rs"]
mod deferred;
use deferred::deferred_input_names;
pub use deferred::identity_model_with_deferred_role;
pub(crate) use deferred::{DeferredSquadChoice, local_combat_inputs};
#[path = "squad_policy/post_contact.rs"]
pub(crate) mod post_contact;
pub use post_contact::{PostContactEvent, identity_model_with_post_contact_role};

pub const FEATURE_SCHEMA: &str = "ach-squad-policy-v1";
pub const ROLE_FEATURE_SCHEMA: &str = "ach-squad-policy-v2";
/// Role-aware actor evaluated only at the side's first free choice under this schema.
pub const OPENING_ROLE_FEATURE_SCHEMA: &str = "ach-squad-policy-v3";
pub const DEFERRED_ROLE_FEATURE_SCHEMA: &str = "ach-squad-policy-v4";
pub const POST_CONTACT_FEATURE_SCHEMA: &str = "ach-squad-policy-v5";
pub const ACTION_NAMES: [&str; 5] = ["charge", "hold", "orbit", "encircle", "kite"];
pub const MODES: [FormationMode; 5] = [
    FormationMode::Charge,
    FormationMode::Hold,
    FormationMode::Orbit,
    FormationMode::Encircle,
    FormationMode::Kite,
];
const HOLD: usize = 1;
const BASELINE_START: usize = 24;
pub const INPUT_NAMES: [&str; 29] = [
    "mission_hold",
    "mission_defend",
    "mission_raid",
    "mission_delay",
    "mission_withdraw",
    "current_charge",
    "current_hold",
    "current_orbit",
    "current_encircle",
    "current_kite",
    "mode_age_120_ticks",
    "dwell_remaining_30_ticks",
    "member_count_16",
    "health_fraction",
    "min_range_share",
    "max_range_share",
    "range_advantage",
    "range_even",
    "range_disadvantage",
    "range_unknown",
    "speed_share",
    "anchor_distance_map_fraction",
    "protected_asset_present",
    "asset_distance_map_fraction",
    "tactical_charge",
    "tactical_hold",
    "tactical_orbit",
    "tactical_encircle",
    "tactical_kite",
];
const ROLE_FEATURES: [(&str, SquadRole); 10] = [
    ("role_spearhead", SquadRole::Spearhead),
    ("role_support", SquadRole::Support),
    ("role_flank_left", SquadRole::FlankLeft),
    ("role_flank_right", SquadRole::FlankRight),
    ("role_fix", SquadRole::Fix),
    ("role_screen", SquadRole::Screen),
    ("role_cover_left", SquadRole::CoverLeft),
    ("role_cover_right", SquadRole::CoverRight),
    ("role_assemble", SquadRole::Assemble),
    ("role_withdraw", SquadRole::Withdraw),
];

pub fn action_index(mode: FormationMode) -> usize {
    MODES
        .iter()
        .position(|candidate| *candidate == mode)
        .unwrap()
}

pub(crate) fn lifecycle_legal(assignment: &SquadAssignment, snapshot: &ActorSnapshot) -> [bool; 5] {
    if assignment.kind == MissionKind::Withdraw
        || snapshot.tick >= assignment.expires
        || !assignment.units.iter().any(|id| {
            snapshot
                .own(*id)
                .is_some_and(|unit| unit.active && unit.health > 0.0)
        })
    {
        return only_action(HOLD);
    }
    let contact = snapshot.current_contacts().next().is_some();
    [true, true, contact, contact, contact]
}

fn only_action(action: usize) -> [bool; 5] {
    std::array::from_fn(|index| index == action)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SquadPolicyContext {
    pub inputs: [f32; INPUT_NAMES.len()],
    pub mask: [bool; 5],
    pub tactical: FormationMode,
}

impl SquadPolicyContext {
    pub fn observe(
        assignment: &SquadAssignment,
        snapshot: &ActorSnapshot,
        state: Option<&FormationState>,
    ) -> Self {
        let mut inputs = [0.0; INPUT_NAMES.len()];
        inputs[match assignment.kind {
            MissionKind::Hold => 0,
            MissionKind::Defend => 1,
            MissionKind::Raid => 2,
            MissionKind::Delay => 3,
            MissionKind::Withdraw => 4,
        }] = 1.0;
        let mut mask = lifecycle_legal(assignment, snapshot);
        if let Some(state) = state {
            let active = action_index(state.accepted);
            inputs[5 + active] = 1.0;
            inputs[10] =
                (snapshot.tick.0.saturating_sub(state.mode_started.0) as f32 / 120.0).min(1.0);
            inputs[11] =
                (state.dwell_until.0.saturating_sub(snapshot.tick.0) as f32 / 30.0).min(1.0);
            if mask[active] && (snapshot.tick < state.dwell_until || state.return_state.is_some()) {
                mask = only_action(active);
            }
        }

        let mut count = 0;
        let mut health = 0.0;
        let mut capacity = 0.0;
        let mut min_range = f32::INFINITY;
        let mut max_range = 0.0_f32;
        let mut speed = f32::INFINITY;
        let mut center = Point2::new(0.0, 0.0);
        for unit in assignment
            .units
            .iter()
            .filter_map(|id| snapshot.own(*id))
            .filter(|unit| unit.active && unit.health > 0.0)
        {
            count += 1;
            health += unit.health;
            capacity += unit.max_health;
            min_range = min_range.min(unit.range);
            max_range = max_range.max(unit.range);
            speed = speed.min(unit.speed);
            center.x += unit.position.x;
            center.z += unit.position.z;
        }
        let asset = assignment
            .target
            .and_then(|id| snapshot.own(id))
            .filter(|unit| unit.active && unit.health > 0.0);
        let tactical =
            if assignment.kind == MissionKind::Withdraw || snapshot.tick >= assignment.expires {
                FormationMode::Hold
            } else {
                SquadController::tactical_mode(assignment, snapshot)
            };
        inputs[BASELINE_START + action_index(tactical)] = 1.0;
        inputs[19] = 1.0;
        if count > 0 {
            inputs[12] = (count as f32 / 16.0).min(1.0);
            inputs[13] = (health / capacity).clamp(0.0, 1.0);
            let mut contacts = snapshot
                .current_contacts()
                .filter(|contact| {
                    SquadController::tactical_contact(
                        assignment, snapshot, max_range, asset, contact,
                    )
                })
                .peekable();
            let threat = if contacts.peek().is_none() {
                None
            } else {
                contacts.try_fold((0.0_f32, 0.0_f32), |(range, speed), contact| {
                    let profile = snapshot.profile_for_contact(contact)?;
                    Some((range.max(profile.range), speed.max(profile.speed)))
                })
            };
            let share = |own: f32, enemy: f32| {
                if own > 0.0 || enemy > 0.0 {
                    own / (own + enemy)
                } else {
                    0.5
                }
            };
            if let Some((range, enemy_speed)) = threat {
                inputs[14] = share(min_range, range);
                inputs[15] = share(max_range, range);
                let class = if min_range > range * 1.15 {
                    16
                } else if range > max_range * 1.15 {
                    18
                } else {
                    17
                };
                inputs[19] = 0.0;
                inputs[class] = 1.0;
                inputs[20] = share(speed, enemy_speed);
            }
            center.x /= count as f32;
            center.z /= count as f32;
            let diagonal = snapshot.map_size.x.hypot(snapshot.map_size.z).max(1.0);
            inputs[21] = (center.distance(assignment.anchor) / diagonal).min(1.0);
            if let Some(asset) = asset {
                inputs[22] = 1.0;
                inputs[23] = (center.distance(asset.position) / diagonal).min(1.0);
            }
        }
        Self {
            inputs,
            mask,
            tactical,
        }
    }
}

pub fn new_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA,
        INPUT_NAMES.map(String::from).into(),
        ACTION_NAMES.map(String::from).into(),
        hidden,
    )
}

pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    model.validate()?;
    validate_schema(model)
}

fn validate_schema(model: &DensePolicy) -> Result<(), CoreError> {
    let names = model.input_names.iter().map(String::as_str);
    let supported = match model.feature_schema.as_str() {
        FEATURE_SCHEMA => names.eq(INPUT_NAMES),
        ROLE_FEATURE_SCHEMA | OPENING_ROLE_FEATURE_SCHEMA => {
            names.eq(INPUT_NAMES.into_iter().chain(ROLE_FEATURES.map(|(name, _)| name)))
        }
        DEFERRED_ROLE_FEATURE_SCHEMA => names.eq(deferred_input_names().iter().map(String::as_str)),
        POST_CONTACT_FEATURE_SCHEMA => names.eq(post_contact::input_names()),
        _ => false,
    };
    if !supported || !model
            .action_names
            .iter()
            .map(String::as_str)
            .eq(ACTION_NAMES)
    {
        return Err(CoreError::UnsupportedSchema);
    }
    Ok(())
}

/// A finite Tactical logit preference gives greedy identity and leaves
/// all legal modes available during exploration.
pub fn identity_model() -> Result<DensePolicy, CoreError> {
    Ok(with_tactical_prior(new_model(0)?))
}

pub fn identity_model_with_role() -> Result<DensePolicy, CoreError> {
    let inputs = INPUT_NAMES.into_iter().chain(ROLE_FEATURES.map(|(name, _)| name));
    let model = DensePolicy::zeroed(
        ROLE_FEATURE_SCHEMA,
        inputs.map(String::from).collect(),
        ACTION_NAMES.map(String::from).into(),
        0,
    )?;
    Ok(with_tactical_prior(model))
}

fn with_tactical_prior(mut model: DensePolicy) -> DensePolicy {
    let width = model.input_names.len() + 1;
    for action in 0..MODES.len() {
        model.parameters[action * width + 1 + BASELINE_START + action] = 1.0;
    }
    model
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadDecision {
    pub inputs: Vec<f32>,
    pub mask: [bool; 5],
    pub action: usize,
    pub log_probability: f32,
    pub sampled: bool,
}

/// Opt-in evidence emitted at executor cadence, including polls without a
/// selector decision and handoffs back to the parent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SquadExecutionTrace {
    /// Decimal ID preserves all bits in the JSON replay.
    pub squad: String,
    pub tick: Tick,
    pub before: Option<FormationMode>,
    pub accepted: FormationMode,
    pub assignment_reset: bool,
    pub authority_override: bool,
    pub dwell_violation: bool,
    pub persistence_violation: bool,
    pub decision: Option<SquadDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_contact: Option<PostContactEvent>,
}

impl SquadDecision {
    pub fn mode(&self) -> FormationMode {
        MODES[self.action]
    }
}

pub fn decide_squad_action(
    model: &DensePolicy,
    context: &SquadPolicyContext,
    seed: Option<u64>,
) -> Result<SquadDecision, CoreError> {
    decide_squad_action_for_role(model, context, None, seed)
}

/// An active directive supplies only this squad's assigned role. Legacy
/// delegation and standalone controls use an all-zero role suffix.
pub fn decide_squad_action_for_role(
    model: &DensePolicy,
    context: &SquadPolicyContext,
    role: Option<SquadRole>,
    seed: Option<u64>,
) -> Result<SquadDecision, CoreError> {
    decide_squad_action_with_scope(model, context, role, seed, false)
}

pub(crate) fn decide_squad_action_with_scope(
    model: &DensePolicy,
    context: &SquadPolicyContext,
    role: Option<SquadRole>,
    mut seed: Option<u64>,
    tactical_only: bool,
) -> Result<SquadDecision, CoreError> {
    validate_schema(model)?;
    if matches!(model.feature_schema.as_str(), DEFERRED_ROLE_FEATURE_SCHEMA | POST_CONTACT_FEATURE_SCHEMA) {
        return Err(CoreError::UnsupportedConstraint);
    }
    let mut inputs = context.inputs.to_vec();
    if model.feature_schema != FEATURE_SCHEMA {
        inputs.extend(ROLE_FEATURES.map(|(_, expected)| f32::from(role == Some(expected))));
    }
    let forced_opening = model.feature_schema == OPENING_ROLE_FEATURE_SCHEMA
        && context.mask.iter().filter(|&&legal| legal).count() <= 1;
    let learned_logits;
    let logits = if tactical_only || forced_opening {
        seed = None;
        tactical_logits(context)
    } else {
        learned_logits = model.logits(&inputs)?;
        &learned_logits
    };
    choose_from_logits(context, inputs, logits, seed)
}

fn tactical_logits(context: &SquadPolicyContext) -> &[f32] {
    &context.inputs[BASELINE_START..BASELINE_START + MODES.len()]
}

fn choose_from_logits(
    context: &SquadPolicyContext,
    inputs: Vec<f32>,
    logits: &[f32],
    mut seed: Option<u64>,
) -> Result<SquadDecision, CoreError> {
    let mut best = None;
    for (index, logit) in logits.iter().enumerate() {
        if context.mask[index] && best.is_none_or(|current| *logit > logits[current]) {
            best = Some(index);
        }
    }
    let best = best.ok_or(CoreError::InvalidInput)?;
    let weights = std::array::from_fn::<_, 5, _>(|i| {
        if context.mask[i] {
            (f64::from(logits[i]) - f64::from(logits[best])).exp()
        } else {
            0.0
        }
    });
    let total: f64 = weights.iter().sum();
    let action = if let Some(random) = &mut seed {
        let probabilities = weights.map(|weight| (weight / total) as f32);
        crate::platoon_policy::sample_action(&probabilities, random)
    } else {
        best
    };
    let log_probability = f64::from(logits[action]) - f64::from(logits[best]) - total.ln();
    Ok(SquadDecision {
        inputs,
        mask: context.mask,
        action,
        log_probability: log_probability as f32,
        sampled: seed.is_some(),
    })
}

#[cfg(test)]
mod deferred_tests {
    use super::*;

    #[test]
    fn waits_for_a_later_free_poll_and_uses_at_most_one_override() {
        let mut actor = DensePolicy::zeroed(
            DEFERRED_ROLE_FEATURE_SCHEMA,
            deferred_input_names(),
            ACTION_NAMES.map(String::from).into(),
            0,
        )
        .unwrap();
        let width = actor.input_names.len() + 1;
        let at = |name: &str| 1 + actor.input_names.iter().position(|input| input == name).unwrap();
        let holding = at("tactical_hold");
        let later_holding = at("later_tactical_hold");
        let later_window = at("later_window");
        let opening_window = at("opening_window");
        actor.parameters[width + holding] = 1.;
        actor.parameters[width + later_holding] = 1.;
        actor.parameters[later_window] = 2.;
        validate_model(&actor).unwrap();

        let mut state = DeferredSquadChoice::default();
        let mut context = SquadPolicyContext {
            inputs: [0.; INPUT_NAMES.len()],
            mask: [false, true, false, false, false],
            tactical: FormationMode::Hold,
        };
        context.inputs[BASELINE_START + 1] = 1.;
        fn mode(
            state: &mut DeferredSquadChoice,
            actor: &DensePolicy,
            context: &SquadPolicyContext,
            tick: u64,
        ) -> FormationMode {
            state
                .decide(actor, context, None, Tick(tick), || [0.; 11], None)
                .unwrap()
                .mode()
        }
        assert_eq!(mode(&mut state, &actor, &context, 9), FormationMode::Hold);
        context.mask[0] = true;
        assert_eq!(mode(&mut state, &actor, &context, 12), FormationMode::Hold);
        assert_eq!(mode(&mut state, &actor, &context, 15), FormationMode::Hold);
        context.inputs[6] = 1.;
        assert_eq!(mode(&mut state, &actor, &context, 12), FormationMode::Hold);
        assert_eq!(mode(&mut state, &actor, &context, 18), FormationMode::Charge);
        assert_eq!(mode(&mut state, &actor, &context, 30), FormationMode::Hold);

        actor.parameters[opening_window] = 2.;
        let mut state = DeferredSquadChoice::default();
        assert_eq!(mode(&mut state, &actor, &context, 12), FormationMode::Charge);
        assert_eq!(mode(&mut state, &actor, &context, 18), FormationMode::Hold);
    }
}
