//! Observation-legal, shared selection between two actual route candidates.
//!
//! This is a separate policy contract, not a hierarchy tier or per-unit model.
//! Candidate facts must come from body-clear routes built with actor-known
//! terrain, threats and obstacles. A preference does not authorize a route.
use crate::{CoreError, MissionKind, Point2, policy::DensePolicy};
use serde::{Deserialize, Serialize};

pub const FEATURE_SCHEMA: &str = "ach-terrain-route-features-v1";
pub const ACTION_NAMES: [&str; 2] = ["shortest", "safer"];
pub const INPUT_NAMES: [&str; 31] = [
    "mission_hold",
    "mission_withdraw",
    "mission_delay",
    "mission_defend",
    "mission_raid",
    "speed_100",
    "body_radius_128",
    "remaining_ticks_18000",
    "map_diagonal_16384",
    "known_threats_64",
    "unknown_threats_64",
    "shortest_available",
    "shortest_length_map_fraction",
    "shortest_eta_deadline_fraction",
    "shortest_known_threat_exposure_map_16",
    "shortest_threat_exposure_complete",
    "shortest_elevation_delta_map_fraction",
    "shortest_elevation_known",
    "shortest_minimum_width_body_fraction",
    "shortest_width_known",
    "shortest_waypoints_65536",
    "safer_available",
    "safer_length_map_fraction",
    "safer_eta_deadline_fraction",
    "safer_known_threat_exposure_map_16",
    "safer_threat_exposure_complete",
    "safer_elevation_delta_map_fraction",
    "safer_elevation_known",
    "safer_minimum_width_body_fraction",
    "safer_width_known",
    "safer_waypoints_65536",
];

pub const SAMPLED_DECISION_VERSION: u32 = 1;

const FEATURE_VERSION: u32 = 1;
const MAX_WAYPOINTS: usize = 65_536;
const TICKS_PER_SECOND: f64 = 30.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteCandidateFacts {
    pub length: f64,
    /// Exposure to disclosed threats only; zero does not establish safety.
    pub threat_cost: f64,
    pub maximum_elevation: Option<f32>,
    pub minimum_width: Option<f32>,
    pub waypoints: usize,
}

pub struct RoutePolicyInput<'a> {
    pub mission: MissionKind,
    /// World units per second; simulation time uses 30 ticks per second.
    pub speed: f32,
    pub radius: f32,
    pub remaining_ticks: u64,
    pub map_size: Point2,
    pub start_elevation: Option<f32>,
    pub known_threats: usize,
    pub unknown_threats: usize,
    pub shortest: Option<&'a RouteCandidateFacts>,
    pub safer: Option<&'a RouteCandidateFacts>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteFeatures {
    pub schema_version: u32,
    pub inputs: Vec<f32>,
    pub action_mask: [bool; 2],
}

/// Pure route-specific sample; unrelated to the four-action platoon trace.
/// Version 1 uses the existing ordered f32 route forward pass, followed by
/// max-subtracted f64 softmax at the recorded positive temperature. Underflow
/// may give a route zero probability; such a route is never sampled. The
/// chosen log probability is the natural log of its returned probability.
/// Future gradient code must establish parity with this numerical contract.
#[derive(Clone, Debug, PartialEq)]
pub struct SampledRouteDecision {
    pub schema_version: u32,
    pub temperature: f64,
    pub mask: [bool; 2],
    pub action: Option<usize>,
    pub probabilities: [f64; 2],
    pub log_probability: Option<f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SampledRouteDecisionFields {
    schema_version: u32,
    temperature: f64,
    mask: [bool; 2],
    action: Option<usize>,
    probabilities: [f64; 2],
    log_probability: Option<f64>,
}

impl SampledRouteDecision {
    /// Validate both numeric values and mask/action/probability consistency.
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.schema_version != SAMPLED_DECISION_VERSION {
            return Err(CoreError::UnsupportedSchema);
        }
        if !self.temperature.is_finite()
            || self.temperature <= 0.0
            || self.probabilities.iter().enumerate().any(|(index, p)| {
                !p.is_finite() || !(0.0..=1.0).contains(p) || (!self.mask[index] && *p != 0.0)
            })
        {
            return Err(CoreError::InvalidInput);
        }
        let enabled = self.mask.iter().filter(|enabled| **enabled).count();
        if enabled == 0 {
            return if self.action.is_none()
                && self.log_probability.is_none()
                && self.probabilities == [0.0; 2]
            {
                Ok(())
            } else {
                Err(CoreError::InvalidInput)
            };
        }
        let Some(action) = self.action else {
            return Err(CoreError::InvalidInput);
        };
        let Some(log_probability) = self.log_probability else {
            return Err(CoreError::InvalidInput);
        };
        if action >= 2
            || !self.mask[action]
            || self.probabilities[action] <= 0.0
            || !log_probability.is_finite()
            || log_probability > 0.0
            || (self.probabilities.iter().sum::<f64>() - 1.0).abs() > 1e-12
            || (log_probability - self.probabilities[action].ln()).abs()
                > 1e-12 * log_probability.abs().max(1.0)
            || (enabled == 1 && (self.probabilities[action] != 1.0 || log_probability != 0.0))
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}

impl Serialize for SampledRouteDecision {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(|error| {
            serde::ser::Error::custom(format!("invalid sampled route decision: {error:?}"))
        })?;
        SampledRouteDecisionFields {
            schema_version: self.schema_version,
            temperature: self.temperature,
            mask: self.mask,
            action: self.action,
            probabilities: self.probabilities,
            log_probability: self.log_probability,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SampledRouteDecision {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let fields = SampledRouteDecisionFields::deserialize(deserializer)?;
        let decision = Self {
            schema_version: fields.schema_version,
            temperature: fields.temperature,
            mask: fields.mask,
            action: fields.action,
            probabilities: fields.probabilities,
            log_probability: fields.log_probability,
        };
        decision.validate().map_err(|error| {
            serde::de::Error::custom(format!("invalid sampled route decision: {error:?}"))
        })?;
        Ok(decision)
    }
}

/// All inputs lie in [0,1], except signed elevation differences in [-1,1].
/// Scales saturate and never infer unknown terrain or enemy capabilities.
/// Missing elevation is encoded as +1 with known=0, missing width as 0 with
/// known=0. These placeholders represent uncertainty, not observed geometry.
/// Threat exposure is the measured known cost, with completeness=0 whenever
/// there are contacts whose threat profile is unknown. Missing routes receive
/// conservative length/time/exposure/elevation placeholders and are masked.
pub fn route_features(input: &RoutePolicyInput<'_>) -> Result<RouteFeatures, CoreError> {
    if !input.map_size.finite()
        || input.map_size.x <= 0.0
        || input.map_size.z <= 0.0
        || !nonnegative(input.speed)
        || !nonnegative(input.radius)
        || input.start_elevation.is_some_and(|v| !v.is_finite())
    {
        return Err(CoreError::InvalidInput);
    }
    let diagonal = f64::from(input.map_size.x).hypot(f64::from(input.map_size.z));
    let mut values = vec![0.0; 5];
    values[match input.mission {
        MissionKind::Hold => 0,
        MissionKind::Withdraw => 1,
        MissionKind::Delay => 2,
        MissionKind::Defend => 3,
        MissionKind::Raid => 4,
    }] = 1.0;
    values.extend([
        unit(f64::from(input.speed) / 100.0),
        unit(f64::from(input.radius) / 128.0),
        unit(input.remaining_ticks as f64 / 18_000.0),
        unit(diagonal / 16_384.0),
        unit(input.known_threats as f64 / 64.0),
        unit(input.unknown_threats as f64 / 64.0),
    ]);
    let mut mask = [false; 2];
    for (index, candidate) in [input.shortest, input.safer].into_iter().enumerate() {
        let Some(candidate) = candidate else {
            values.extend([0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
            continue;
        };
        if !candidate.length.is_finite()
            || candidate.length < 0.0
            || !candidate.threat_cost.is_finite()
            || candidate.threat_cost < 0.0
            || candidate.maximum_elevation.is_some_and(|v| !v.is_finite())
            || candidate.minimum_width.is_some_and(|v| !nonnegative(v))
            || candidate.waypoints > MAX_WAYPOINTS
        {
            return Err(CoreError::InvalidInput);
        }
        let seconds = if candidate.length == 0.0 {
            0.0
        } else if input.speed == 0.0 {
            f64::INFINITY
        } else {
            candidate.length / f64::from(input.speed)
        };
        let remaining = input.remaining_ticks as f64 / TICKS_PER_SECOND;
        let eta_fraction = if seconds == 0.0 {
            0.0
        } else if remaining == 0.0 {
            1.0
        } else {
            unit(seconds / remaining)
        };
        let elevation = candidate.maximum_elevation.zip(input.start_elevation);
        values.extend([
            1.0,
            unit(candidate.length / diagonal),
            eta_fraction,
            unit(candidate.threat_cost / (diagonal * 16.0)),
            f32::from(input.unknown_threats == 0),
            elevation.map_or(1.0, |(maximum, start)| {
                ((f64::from(maximum) - f64::from(start)) / diagonal).clamp(-1.0, 1.0) as f32
            }),
            f32::from(elevation.is_some()),
            candidate.minimum_width.map_or(0.0, |width| {
                unit(f64::from(width) / (2.0 * f64::from(input.radius)).max(1.0))
            }),
            f32::from(candidate.minimum_width.is_some()),
            unit(candidate.waypoints as f64 / MAX_WAYPOINTS as f64),
        ]);
        mask[index] = seconds <= remaining
            && candidate
                .minimum_width
                .is_none_or(|width| f64::from(width) >= 2.0 * f64::from(input.radius));
    }
    Ok(RouteFeatures {
        schema_version: FEATURE_VERSION,
        inputs: values,
        action_mask: mask,
    })
}

pub fn validate_route_model(model: &DensePolicy) -> Result<(), CoreError> {
    model.validate()?;
    if model.feature_schema != FEATURE_SCHEMA {
        return Err(CoreError::UnsupportedSchema);
    }
    if !model.input_names.iter().map(String::as_str).eq(INPUT_NAMES)
        || !model
            .action_names
            .iter()
            .map(String::as_str)
            .eq(ACTION_NAMES)
    {
        return Err(CoreError::InvalidInput);
    }
    Ok(())
}

/// Evaluate only enabled output rows. Disabled logits cannot overflow or win;
/// equal enabled logits retain the first action (shortest). Hidden activations
/// and enabled logits follow DensePolicy's documented flat parameter layout.
pub fn select_route(
    model: &DensePolicy,
    features: &RouteFeatures,
) -> Result<Option<usize>, CoreError> {
    let logits = enabled_route_logits(model, features)?;
    let mut best = None;
    let mut best_logit = f32::NEG_INFINITY;
    for (action, logit) in logits.into_iter().enumerate() {
        if let Some(logit) = logit
            && (best.is_none() || logit > best_logit)
        {
            best = Some(action);
            best_logit = logit;
        }
    }
    Ok(best)
}

/// Sample from the two proved candidates without reading or advancing RNG.
/// The caller supplies a finite uniform draw in [0,1); the CDF uses half-open
/// intervals in action order. A caller needing RNG stability should only draw
/// for a genuine choice; any valid supplied draw works for forced/empty masks.
/// Temperature must be finite and positive, even when no action is enabled.
/// This API provides sampling only, not a trainer or execution authorization.
pub fn sample_route(
    model: &DensePolicy,
    features: &RouteFeatures,
    temperature: f64,
    uniform_draw: f64,
) -> Result<SampledRouteDecision, CoreError> {
    if !temperature.is_finite()
        || temperature <= 0.0
        || !uniform_draw.is_finite()
        || !(0.0..1.0).contains(&uniform_draw)
    {
        return Err(CoreError::InvalidInput);
    }
    let logits = enabled_route_logits(model, features)?;
    let mut probabilities = [0.0; 2];
    let maximum = logits.iter().flatten().copied().max_by(f32::total_cmp);
    let action = if let Some(maximum) = maximum {
        for (index, logit) in logits.into_iter().enumerate() {
            if let Some(logit) = logit {
                // Subtract after promotion, before dividing: even extreme
                // finite logits/temperatures cannot create positive infinity
                // or inf-inf. A negative infinite ratio safely exponentiates
                // to zero, with at least the maximum retaining unit weight.
                probabilities[index] =
                    ((f64::from(logit) - f64::from(maximum)) / temperature).exp();
            }
        }
        let sum = probabilities.iter().sum::<f64>();
        for probability in &mut probabilities {
            *probability /= sum;
        }
        Some(if uniform_draw < probabilities[0] {
            0
        } else {
            1
        })
    } else {
        None
    };
    let decision = SampledRouteDecision {
        schema_version: SAMPLED_DECISION_VERSION,
        temperature,
        mask: features.action_mask,
        action,
        probabilities,
        log_probability: action.map(|action| probabilities[action].ln()),
    };
    decision.validate()?;
    Ok(decision)
}

// Shared, unchanged f32 bias-first accumulation/tanh semantics. Disabled
// output rows are skipped rather than evaluated, including their overflow.
fn enabled_route_logits(
    model: &DensePolicy,
    features: &RouteFeatures,
) -> Result<[Option<f32>; 2], CoreError> {
    validate_route_model(model)?;
    if features.schema_version != FEATURE_VERSION {
        return Err(CoreError::UnsupportedSchema);
    }
    if features.inputs.len() != INPUT_NAMES.len()
        || features.inputs.iter().enumerate().any(|(index, v)| {
            !v.is_finite() || *v > 1.0 || *v < if matches!(index, 16 | 26) { -1.0 } else { 0.0 }
        })
        || features
            .action_mask
            .iter()
            .enumerate()
            .any(|(index, enabled)| *enabled && features.inputs[11 + index * 10] != 1.0)
    {
        return Err(CoreError::InvalidInput);
    }
    if !features.action_mask.iter().any(|v| *v) {
        return Ok([None; 2]);
    }
    let mut offset = 0;
    let mut hidden = Vec::with_capacity(model.hidden);
    for _ in 0..model.hidden {
        hidden.push(dot_row(&model.parameters, &mut offset, &features.inputs)?.tanh());
    }
    let sources = if model.hidden == 0 {
        features.inputs.as_slice()
    } else {
        hidden.as_slice()
    };
    let mut logits = [None; 2];
    for (action, enabled) in features.action_mask.iter().enumerate() {
        if !enabled {
            offset += sources.len() + 1;
            continue;
        }
        logits[action] = Some(dot_row(&model.parameters, &mut offset, sources)?);
    }
    Ok(logits)
}

pub fn zeroed_route_model(hidden: usize) -> Result<DensePolicy, CoreError> {
    DensePolicy::zeroed(
        FEATURE_SCHEMA,
        INPUT_NAMES.into_iter().map(str::to_owned).collect(),
        ACTION_NAMES.into_iter().map(str::to_owned).collect(),
        hidden,
    )
}

fn dot_row(parameters: &[f32], offset: &mut usize, sources: &[f32]) -> Result<f32, CoreError> {
    let mut value = parameters[*offset];
    *offset += 1;
    for source in sources {
        value += parameters[*offset] * source;
        *offset += 1;
    }
    if !value.is_finite() {
        return Err(CoreError::InvalidInput);
    }
    Ok(value)
}

fn unit(value: f64) -> f32 {
    value.clamp(0.0, 1.0) as f32
}

fn nonnegative(value: f32) -> bool {
    value.is_finite() && value >= 0.0
}
