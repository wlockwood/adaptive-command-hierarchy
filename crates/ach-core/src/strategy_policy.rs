//! Dense posture selection over the actor observations used by Strategy.
use crate::policy::DensePolicy;
use crate::strategic_opening::{StrategicInput, StrategicPosture};
use crate::{CoreError, Tick};
use serde::{Deserialize, Serialize};

pub const STRATEGY_POLICY_SCHEMA: &str = "ach-strategy-policy-v1";
pub const STRATEGY_POLICY_SCHEMA_V2: &str = "ach-strategy-policy-v2";
pub const ACTION_COUNT: usize = 4;
pub const ACTION_NAMES: [&str; ACTION_COUNT] = [
    "expand_economy",
    "reinforce_defense",
    "apply_pressure",
    "recover_energy",
];
pub const POSTURES: [StrategicPosture; ACTION_COUNT] = [
    StrategicPosture::ExpandEconomy,
    StrategicPosture::ReinforceDefense,
    StrategicPosture::ApplyPressure,
    StrategicPosture::RecoverEnergy,
];
pub const FEATURE_COUNT: usize = 25;
pub const INPUT_NAMES: [&str; FEATURE_COUNT] = [
    "tick_fraction",
    "metal_stock_scale",
    "energy_stock_scale",
    "net_energy_flow_scale",
    "remaining_metal_authorization_fraction",
    "remaining_energy_authorization_fraction",
    "economy_metal_charge_fraction",
    "economy_energy_charge_fraction",
    "military_metal_charge_fraction",
    "military_energy_charge_fraction",
    "bootstrap_ready",
    "defense_shortfall_scale",
    "raid_shortfall_scale",
    "visible_opportunity",
    "urgent_defense",
    "anonymous_contacts_scale",
    "posture_dwell_fraction",
    "current_expand_economy",
    "current_reinforce_defense",
    "current_apply_pressure",
    "current_recover_energy",
    "baseline_expand_economy",
    "baseline_reinforce_defense",
    "baseline_apply_pressure",
    "baseline_recover_energy",
];
pub const FEATURE_COUNT_V2: usize = FEATURE_COUNT + 7;
pub const INPUT_NAMES_V2: [&str; FEATURE_COUNT_V2] = [
    "tick_fraction", "metal_stock_scale", "energy_stock_scale", "net_energy_flow_scale",
    "remaining_metal_authorization_fraction", "remaining_energy_authorization_fraction",
    "economy_metal_charge_fraction", "economy_energy_charge_fraction",
    "military_metal_charge_fraction", "military_energy_charge_fraction", "bootstrap_ready",
    "defense_shortfall_scale", "raid_shortfall_scale", "visible_opportunity", "urgent_defense",
    "anonymous_contacts_scale", "posture_dwell_fraction", "current_expand_economy",
    "current_reinforce_defense", "current_apply_pressure", "current_recover_energy",
    "baseline_expand_economy", "baseline_reinforce_defense", "baseline_apply_pressure",
    "baseline_recover_energy", "net_metal_flow_scale", "friendly_economy_count_scale",
    "friendly_combat_value_scale", "visible_hostile_combat_scale", "visible_hostile_economy_scale",
    "first_contact_tick_fraction", "recent_casualty_metal_scale",
];

/// Values derived only from the acting side's own state and current disclosed contacts.
#[derive(Clone, Debug, PartialEq)]
pub struct StrategyActorObservationsV2 {
    pub net_metal_flow: f64,
    pub friendly_economy_count: u32,
    pub friendly_combat_value: f64,
    pub visible_hostile_combat_count: u32,
    pub visible_hostile_economy_count: u32,
    pub first_contact_tick: Option<Tick>,
    pub recent_casualty_metal: f64,
}

impl StrategyActorObservationsV2 {
    pub fn validate(&self, tick: Tick) -> Result<(), CoreError> {
        if !self.net_metal_flow.is_finite() || !self.friendly_combat_value.is_finite()
            || self.friendly_combat_value < 0. || !self.recent_casualty_metal.is_finite()
            || self.recent_casualty_metal < 0. || self.first_contact_tick.is_some_and(|first| first > tick)
        { return Err(CoreError::InvalidInput); }
        Ok(())
    }
}

const CURRENT_OFFSET: usize = FEATURE_COUNT - 2 * ACTION_COUNT;
const BASELINE_OFFSET: usize = FEATURE_COUNT - ACTION_COUNT;
const IDENTITY_MARGIN: f32 = 16.;

/// Captured only at eligible decisions, after the controller establishes the mask.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StrategyPolicyDecisionWire")]
pub struct StrategyPolicyDecision {
    pub tick: Tick,
    pub inputs: [f32; FEATURE_COUNT],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs_v2: Option<Vec<f32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs_v3: Option<Vec<f32>>,
    pub logits: Vec<f32>,
    pub mask: Vec<bool>,
    pub action: usize,
    pub baseline: usize,
    #[serde(default, skip_serializing_if = "is_false")]
    pub applies_doctrine: bool,
    pub log_probability: f32,
}
fn is_false(value: &bool) -> bool { !*value }

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StrategyPolicyDecisionWire {
    tick: Tick,
    inputs: [f32; FEATURE_COUNT],
    #[serde(default)] inputs_v2: Option<Vec<f32>>,
    #[serde(default, deserialize_with = "present_optional")] inputs_v3: Option<Option<Vec<f32>>>,
    logits: Vec<f32>,
    mask: Vec<bool>,
    action: usize,
    baseline: usize,
    #[serde(default, deserialize_with = "present_optional")] applies_doctrine: Option<Option<bool>>,
    log_probability: f32,
}

fn present_optional<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where D: serde::Deserializer<'de>, T: Deserialize<'de> {
    Option::<T>::deserialize(deserializer).map(Some)
}

impl TryFrom<StrategyPolicyDecisionWire> for StrategyPolicyDecision {
    type Error = &'static str;
    fn try_from(wire: StrategyPolicyDecisionWire) -> Result<Self, Self::Error> {
        let v3 = match wire.inputs_v3 {
            None => None,
            Some(Some(inputs)) => Some(inputs),
            Some(None) => return Err("invalid v3 strategy inputs"),
        };
        let count = if v3.is_some() { 5 } else { ACTION_COUNT };
        if wire.mask.len() != count || wire.logits.len() != count
            || v3.as_ref().is_some_and(|inputs| inputs.len() != 37)
            || (v3.is_none() && wire.applies_doctrine.is_some())
            || matches!(wire.applies_doctrine, Some(None)) {
            return Err("invalid strategy decision width");
        }
        Ok(Self { tick: wire.tick, inputs: wire.inputs, inputs_v2: wire.inputs_v2,
            inputs_v3: v3, logits: wire.logits, mask: wire.mask,
            action: wire.action, baseline: wire.baseline, applies_doctrine: wire.applies_doctrine.flatten().unwrap_or(false),
            log_probability: wire.log_probability })
    }
}

impl StrategyPolicyDecision {
    pub fn forced(&self) -> bool {
        self.mask.iter().filter(|&&enabled| enabled).count() == 1
    }
}

/// The controller owns cadence and hard overrides for the candidate postures.
pub(crate) struct StrategyPolicyContext {
    pub current: Option<StrategicPosture>,
    pub dwell_ticks: u64,
    pub minimum_hold_ticks: u64,
    pub baseline: StrategicPosture,
    pub forced: bool,
    pub selection: StrategySelection,
    pub observations_v2: Option<StrategyActorObservationsV2>,
    pub observations_v3: Option<crate::strategy_policy_v3::StrategyActorObservationsV3>,
}

#[derive(Clone, Copy)]
pub(crate) enum StrategySelection {
    Model,
    Baseline,
    Prefer(usize),
}

pub fn new_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        STRATEGY_POLICY_SCHEMA,
        INPUT_NAMES.map(str::to_owned).to_vec(),
        ACTION_NAMES.map(str::to_owned).to_vec(),
        hidden,
    )
}

/// The scripted action is encoded after cadence, emergency and dwell arbitration.
pub fn identity_model() -> Result<DensePolicy, CoreError> {
    let mut model = new_model(0)?;
    for action in 0..ACTION_COUNT {
        model.parameters[action * (FEATURE_COUNT + 1) + 1 + BASELINE_OFFSET + action] =
            IDENTITY_MARGIN;
    }
    Ok(model)
}

pub fn identity_model_v2() -> Result<DensePolicy, CoreError> {
    let mut model = DensePolicy::zeroed(STRATEGY_POLICY_SCHEMA_V2,
        INPUT_NAMES_V2.map(str::to_owned).to_vec(), ACTION_NAMES.map(str::to_owned).to_vec(), 0)?;
    for action in 0..ACTION_COUNT {
        model.parameters[action * (FEATURE_COUNT_V2 + 1) + 1 + BASELINE_OFFSET + action] = IDENTITY_MARGIN;
    }
    Ok(model)
}

pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    model.validate()?;
    if !((model.feature_schema == STRATEGY_POLICY_SCHEMA && model.input_names == INPUT_NAMES)
        || (model.feature_schema == STRATEGY_POLICY_SCHEMA_V2 && model.input_names == INPUT_NAMES_V2))
        || model.action_names != ACTION_NAMES
    {
        return Err(CoreError::UnsupportedSchema);
    }
    Ok(())
}

fn index(posture: StrategicPosture) -> usize {
    match posture {
        StrategicPosture::ExpandEconomy => 0,
        StrategicPosture::ReinforceDefense => 1,
        StrategicPosture::ApplyPressure => 2,
        StrategicPosture::RecoverEnergy => 3,
        StrategicPosture::SiegePush => 2,
    }
}

fn fraction(value: f64, limit: f64) -> f32 {
    if limit > 0. {
        (value / limit).clamp(0., 1.) as f32
    } else {
        0.
    }
}

fn scale(value: f64, typical: f64) -> f32 {
    (value / typical).tanh() as f32
}

fn features(
    input: &StrategicInput,
    context: &StrategyPolicyContext,
) -> Result<[f32; FEATURE_COUNT], CoreError> {
    let charges = input.category_charges.ok_or(CoreError::Missing)?;
    let pending = input
        .bootstrap_economy
        .as_ref()
        .map_or(crate::ResourceAmount::default(), |proof| {
            proof.unreserved_cost
        });
    let remaining = input
        .lifetime_limit
        .minus(input.lifetime_used.plus(pending));
    let limit = input.lifetime_limit;
    let mut features = [0.; FEATURE_COUNT];
    features[..CURRENT_OFFSET].copy_from_slice(&[
        fraction(input.tick.0 as f64, input.horizon.0 as f64),
        scale(input.stocks.metal, 500.),
        scale(input.stocks.energy, 2000.),
        scale(input.net_energy_flow, 30.),
        fraction(remaining.metal, limit.metal),
        fraction(remaining.energy, limit.energy),
        fraction(charges.economy.metal, limit.metal),
        fraction(charges.economy.energy, limit.energy),
        fraction(charges.military.metal, limit.metal),
        fraction(charges.military.energy, limit.energy),
        f32::from(input.bootstrap_ready),
        scale(input.defense_shortfall.ok_or(CoreError::Missing)?, 100.),
        scale(input.raid_shortfall.ok_or(CoreError::Missing)?, 100.),
        f32::from(input.visible_opportunity),
        f32::from(input.urgent_defense),
        scale(f64::from(input.anonymous_contacts), 4.),
        fraction(
            context.dwell_ticks as f64,
            context.minimum_hold_ticks.max(1) as f64,
        ),
    ]);
    if let Some(current) = context.current.filter(|value| *value != StrategicPosture::SiegePush) {
        features[CURRENT_OFFSET + index(current)] = 1.;
    }
    if context.baseline != StrategicPosture::SiegePush {
        features[BASELINE_OFFSET + index(context.baseline)] = 1.;
    }
    Ok(features)
}

pub(crate) fn decide_strategy_action(
    model: &DensePolicy,
    input: &StrategicInput,
    context: StrategyPolicyContext,
    sample: Option<f64>,
) -> Result<StrategyPolicyDecision, CoreError> {
    let inputs = features(input, &context)?;
    let v3 = model.feature_schema == crate::strategy_policy_v3::SCHEMA;
    let legacy_baseline = index(context.baseline);
    let baseline = if v3 && context.baseline == StrategicPosture::SiegePush { 3 }
                   else if v3 && legacy_baseline == 3 { 4 } else { legacy_baseline };
    let action_count = if v3 { 5 } else { ACTION_COUNT };
    let mask: Vec<bool> = (0..action_count).map(|action| {
        if context.forced {
            action == baseline
        } else if v3 {
            !matches!(action, 2 | 3) || input.visible_opportunity
        } else {
            POSTURES[action] != StrategicPosture::ApplyPressure || input.visible_opportunity
        }
    }).collect();
    let observed_v2 = if v3 { context.observations_v3.as_ref().map(|value| &value.v2) }
                      else { context.observations_v2.as_ref() };
    let expanded = if model.feature_schema == STRATEGY_POLICY_SCHEMA_V2 || v3 {
        let observed = observed_v2.ok_or(CoreError::Missing)?;
        observed.validate(input.tick)?;
        let mut values = inputs.to_vec();
        values.extend([
            scale(observed.net_metal_flow, 10.),
            scale(f64::from(observed.friendly_economy_count), 10.),
            scale(observed.friendly_combat_value, 1000.),
            scale(f64::from(observed.visible_hostile_combat_count), 10.),
            scale(f64::from(observed.visible_hostile_economy_count), 10.),
            observed.first_contact_tick.map_or(1., |tick| fraction(tick.0 as f64, input.horizon.0 as f64)),
            scale(observed.recent_casualty_metal, 500.),
        ]);
        Some(values)
    } else { None };
    let inputs_v3 = if v3 {
        let observed = context.observations_v3.as_ref().ok_or(CoreError::Missing)?;
        let legacy: [f32; FEATURE_COUNT_V2] = expanded.as_deref().ok_or(CoreError::Missing)?
            .try_into().map_err(|_| CoreError::InvalidInput)?;
        Some(crate::strategy_policy_v3::typed_features(&legacy, observed.turrets,
            observed.mobile_combat, observed.commander_seen,
            context.current == Some(StrategicPosture::SiegePush),
            context.baseline == StrategicPosture::SiegePush)?.to_vec())
    } else { None };
    let inputs_v2 = if v3 { None } else { expanded };
    let logits = model.logits(inputs_v3.as_deref().or(inputs_v2.as_deref()).unwrap_or(&inputs))?;
    if logits.len() != action_count { return Err(CoreError::InvalidInput); }
    let mut best = baseline;
    for action in 0..action_count {
        if mask[action] && logits[action] > logits[best] {
            best = action;
        }
    }
    let weights: Vec<f64> = (0..action_count).map(|action| {
        if mask[action] {
            (f64::from(logits[action]) - f64::from(logits[best])).exp()
        } else {
            0.
        }
    }).collect();
    let total = weights.iter().sum::<f64>();
    let action = match (context.selection, sample) {
        (StrategySelection::Baseline, _) => baseline,
        (StrategySelection::Prefer(action), _) if mask[action] => action,
        (StrategySelection::Prefer(_), _) => baseline,
        (StrategySelection::Model, Some(draw)) => {
        let mut remaining = draw * total;
        let mut action = best;
        for (index, weight) in weights
            .iter()
            .enumerate()
            .filter(|(_, weight)| **weight > 0.)
        {
            action = index;
            remaining -= weight;
            if remaining < 0. {
                break;
            }
        }
        action
        }
        (StrategySelection::Model, None) => best,
    };
    let log_probability = (f64::from(logits[action]) - f64::from(logits[best]) - total.ln()) as f32;
    Ok(StrategyPolicyDecision {
        tick: input.tick,
        inputs,
        inputs_v2,
        inputs_v3,
        logits,
        mask,
        action,
        baseline,
        applies_doctrine: false,
        log_probability,
    })
}
