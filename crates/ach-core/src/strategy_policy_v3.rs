//! Versioned five-doctrine policy primitives. Runtime wiring is separate.
use crate::{CoreError, policy::DensePolicy};

#[derive(Clone, Debug, PartialEq)]
pub struct StrategyActorObservationsV3 {
    pub v2: crate::strategy_policy::StrategyActorObservationsV2,
    pub turrets: u32,
    pub mobile_combat: u32,
    pub commander_seen: bool,
}

pub const SCHEMA: &str = "ach-strategy-policy-v3";
pub const ACTION_NAMES: [&str; 5] = [
    "eco_boom", "fortify_defense", "raider_pressure", "siege_push", "energy_stabilize",
];
// The v2 prefix is retained so old legal features keep their meaning. The
// additional current/baseline siege indicators complete the five-way anchor.
pub const INPUT_NAMES: [&str; 37] = [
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
    "visible_hostile_turrets_scale", "visible_hostile_mobile_combat_scale",
    "visible_hostile_commander_seen", "current_siege_push", "baseline_siege_push",
];

/// Declared preferences; the runtime must still check offers, affordability,
/// safety, authorization and producer capabilities before issuing any work.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Doctrine {
    pub economy_share: f64,
    pub military_share: f64,
    pub defense_priority: u8,
    pub raid_priority: u8,
    pub defense_multiplier: f64,
    pub raid_multiplier: f64,
    pub construction_preference: &'static [&'static str],
    pub factory_preference: &'static [&'static str],
}

pub fn doctrine(action: usize) -> Result<Doctrine, CoreError> {
    let profile = match action {
        0 => Doctrine { economy_share: 0.75, military_share: 0.25, defense_priority: 130,
            raid_priority: 60, defense_multiplier: 1., raid_multiplier: 0.25,
            construction_preference: &["armmex", "armsolar", "armwin", "armllt"],
            factory_preference: &["armpw", "armwar", "armrock"] },
        1 => Doctrine { economy_share: 0.25, military_share: 0.75, defense_priority: 210,
            raid_priority: 100, defense_multiplier: 1.6, raid_multiplier: 0.4,
            construction_preference: &["armllt", "armmex", "armsolar", "armwin"],
            factory_preference: &["armwar", "armpw"] },
        2 => Doctrine { economy_share: 0.25, military_share: 0.75, defense_priority: 130,
            raid_priority: 190, defense_multiplier: 0.9, raid_multiplier: 1.6,
            construction_preference: &["armmex", "armsolar", "armwin", "armllt"],
            factory_preference: &["armpw", "armwar", "armrock"] },
        3 => Doctrine { economy_share: 0.25, military_share: 0.75, defense_priority: 130,
            raid_priority: 185, defense_multiplier: 1., raid_multiplier: 1.5,
            construction_preference: &["armmex", "armsolar", "armwin", "armllt"],
            factory_preference: &["armrock", "armwar", "armpw"] },
        4 => Doctrine { economy_share: 0.65, military_share: 0.35, defense_priority: 170,
            raid_priority: 60, defense_multiplier: 1., raid_multiplier: 0.3,
            construction_preference: &["armsolar", "armwin", "armmex", "armllt"],
            factory_preference: &["armpw", "armwar", "armrock"] },
        _ => return Err(CoreError::InvalidInput),
    };
    Ok(profile)
}

/// Extend an already actor-legal v2 snapshot with identified contact facts.
pub fn typed_features(v2: &[f32; 32], turrets: u32, mobile_combat: u32,
                      commander_seen: bool, current_siege: bool,
                      baseline_siege: bool) -> Result<[f32; 37], CoreError> {
    if v2.iter().any(|value| !value.is_finite())
        || v2[21..25].iter().any(|value| *value != 0. && *value != 1.)
        || v2[21..25].iter().sum::<f32>() + f32::from(baseline_siege) != 1.
    {
        return Err(CoreError::InvalidInput);
    }
    let mut inputs = [0.; 37];
    inputs[..32].copy_from_slice(v2);
    inputs[32] = (turrets as f32 / 10.).tanh();
    inputs[33] = (mobile_combat as f32 / 10.).tanh();
    inputs[34] = f32::from(commander_seen);
    inputs[35] = f32::from(current_siege);
    inputs[36] = f32::from(baseline_siege);
    Ok(inputs)
}

pub fn new_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(SCHEMA, INPUT_NAMES.map(str::to_owned).to_vec(),
                        ACTION_NAMES.map(str::to_owned).to_vec(), hidden)
}

pub fn validate_model(model: &DensePolicy) -> Result<(), CoreError> {
    model.validate()?;
    if model.feature_schema != SCHEMA || model.input_names != INPUT_NAMES
        || model.action_names != ACTION_NAMES || !matches!(model.hidden, 0 | 16 | 32) {
        return Err(CoreError::UnsupportedSchema);
    }
    let rows = if model.hidden == 0 { ACTION_NAMES.len() } else { model.hidden };
    let width = INPUT_NAMES.len() + 1;
    if (0..rows).any(|row| [17, 18, 19, 20, 35].into_iter()
        .any(|feature| model.parameters[row * width + 1 + feature] != 0.)) {
        return Err(CoreError::InvalidInput);
    }
    Ok(())
}

/// Five one-hot baseline features select the teacher action without overrides.
pub fn identity_model() -> Result<DensePolicy, CoreError> {
    let mut model = new_model(0)?;
    for (action, baseline_feature) in [21, 22, 23, 36, 24].into_iter().enumerate() {
        model.parameters[action * (INPUT_NAMES.len() + 1) + 1 + baseline_feature] = 16.;
    }
    Ok(model)
}

/// Identity-anchored wider models reserve their first five hidden units for
/// baseline selection. Remaining hidden units and output weights start at zero.
pub fn anchored_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    if hidden == 0 { return identity_model(); }
    if !matches!(hidden, 16 | 32) { return Err(CoreError::InvalidInput); }
    let mut model = new_model(hidden)?;
    let width = INPUT_NAMES.len() + 1;
    let output_offset = hidden * width;
    for (action, baseline_feature) in [21, 22, 23, 36, 24].into_iter().enumerate() {
        model.parameters[action * width + 1 + baseline_feature] = 1.;
        model.parameters[output_offset + action * (hidden + 1) + 1 + action] = 16. / 1_f32.tanh();
    }
    Ok(model)
}
