//! Versioned, observation-legal terrain choice contract (ACH-1054).
//!
//! A *choice* selects among a few already-proved candidates for one movement
//! group: keep the existing executor (`default`), the shortest body-clear route,
//! the disclosed-threat-priced safer route, one local station (high point or
//! choke exit), or refuse and report back to the parent. This module is pure and
//! std-only. It builds no geometry and executes nothing. Callers supply facts
//! measured from actor-known terrain, contacts and own structures, and execute
//! the result through the existing mission, owner, epoch, deadline and combat
//! positioning machinery. A waypoint or station is never a final goal: every
//! candidate must declare that it `retains_final_goal`, and arrival at it
//! earns nothing here.
//!
//! Compatibility: this is a new schema family. `ach-terrain-route-features-v1`
//! (31 inputs, two actions) and every `ach-platoon-features-*` model (including
//! the legacy 64-input one) keep their own loaders unchanged; `classify_schema`
//! only routes an exact schema string and never reinterprets another family's
//! weights.
//!
//! No universal hill bonus: elevation appears as a signed fact for the learner,
//! but the deterministic chooser never rewards height. A station can win only
//! through measured sensor/fire usefulness or disclosed-threat reduction.
//! Unknown facts stay unknown: they are encoded with a known flag and a neutral
//! placeholder, unknown reachability disables a candidate, and unknown enemy
//! profiles make a threat reduction uncounted rather than assumed.
//!
//! Registered in `lib.rs` (ACH-1054 H1, 2026-10-30). Nothing in the runtime
//! calls it yet; `terrain_choice_capture` adapts existing route facts to it.

pub const FEATURE_SCHEMA: &str = "ach-terrain-choice-features-v1";
pub const FEATURE_VERSION: u32 = 1;
pub const ROUTE_SCHEMA_V1: &str = "ach-terrain-route-features-v1";
pub const PLATOON_SCHEMAS: [&str; 4] = [
    "ach-platoon-features-v1",
    "ach-platoon-features-v2",
    "ach-platoon-features-v3",
    "ach-platoon-features-v4",
];

pub const SLOTS: usize = 5;
pub const SLOT_NAMES: [&str; SLOTS] = ["default", "shortest", "safer", "station", "refuse"];
pub const DEFAULT: usize = 0;
pub const SHORTEST: usize = 1;
pub const SAFER: usize = 2;
pub const STATION: usize = 3;
pub const REFUSE: usize = 4;

pub const CONTEXT_NAMES: [&str; 12] = [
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
    "force_units_256",
];
pub const FACT_NAMES: [&str; 16] = [
    "available",
    "reach_unknown",
    "length_map_fraction",
    "effective_eta_deadline_fraction",
    "extra_time_deadline_fraction",
    "disclosed_threat_exposure_map_16",
    "height_change_map_fraction",
    "relief_map_fraction",
    "height_known",
    "formation_capacity_ratio",
    "width_known",
    "sensor_gain",
    "fire_gain",
    "usefulness_known",
    "own_structure_clear",
    "stages_over_8",
];
pub const INPUT_COUNT: usize = CONTEXT_NAMES.len() + SLOTS * FACT_NAMES.len();

const TICKS_PER_SECOND: f64 = 30.0;
const MAX_STAGES: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mission {
    Hold,
    Withdraw,
    Delay,
    Defend,
    Raid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Reachable,
    Blocked,
    /// Map or movement class not disclosed. Never treated as passable.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChoiceError {
    Invalid(&'static str),
}

/// Measured facts for one candidate. Distances are world units; heights are
/// elevations. `None` means unknown, never zero.
#[derive(Clone, Debug, PartialEq)]
pub struct CandidateFacts {
    pub reach: Reach,
    /// Path length from the group's current position to the candidate end.
    pub length: f64,
    /// Peak elevation reached along the executed path minus the start
    /// elevation (the same quantity as the route-v1 elevation delta, so a
    /// route candidate adapts without reinterpretation). The end-point
    /// advantage of a station is carried separately by `relief`; end minus
    /// start is not used because both route kinds share one goal.
    pub height_change: Option<f32>,
    /// End elevation minus the mean elevation of a surrounding ring.
    pub relief: Option<f32>,
    /// Narrowest usable cross-section on the path or at the station.
    pub min_width: Option<f32>,
    /// Exposure to *disclosed* threats only. Zero does not establish safety.
    pub threat_cost: f64,
    /// Share (0..=1) of the objective area newly observable from the end.
    pub sensor_gain: Option<f32>,
    /// Share (0..=1) of disclosed contact area inside height-aware range.
    pub fire_gain: Option<f32>,
    /// Actor-known own structures and nanoframes, separate from the immutable
    /// map. `Some(false)` blocks the candidate; `None` is unknown.
    pub own_structure_clear: Option<bool>,
    /// The candidate preserves the parent's final goal after any waypoint.
    pub retains_final_goal: bool,
}

impl CandidateFacts {
    pub fn unavailable() -> Self {
        Self {
            reach: Reach::Unknown,
            length: 0.0,
            height_change: None,
            relief: None,
            min_width: None,
            threat_cost: 0.0,
            sensor_gain: None,
            fire_gain: None,
            own_structure_clear: None,
            retains_final_goal: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceContext {
    pub mission: Mission,
    /// World units per second.
    pub speed: f32,
    pub radius: f32,
    pub remaining_ticks: u64,
    pub map_diagonal: f32,
    pub known_threats: usize,
    pub unknown_threats: usize,
    /// True when the disclosed threat list is complete for this decision.
    pub threats_complete: bool,
    pub force_units: usize,
    /// Lateral width the whole group needs to pass abreast.
    pub formation_width: f32,
    /// Seconds between staged waves when the group cannot pass together.
    pub stage_gap_seconds: f32,
    /// The existing executor can legally run unchanged.
    pub baseline_legal: bool,
    /// The parent allows declining the plan and reporting back.
    pub refusal_allowed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceFeatures {
    pub schema_version: u32,
    pub inputs: Vec<f32>,
    pub action_mask: [bool; SLOTS],
    /// Seconds including staged waves, per slot; `None` when unavailable.
    pub effective_eta: [Option<f64>; SLOTS],
    pub stages: [u32; SLOTS],
}

pub fn input_names() -> Vec<String> {
    let mut names: Vec<String> = CONTEXT_NAMES.iter().map(|n| (*n).to_owned()).collect();
    for slot in SLOT_NAMES {
        for fact in FACT_NAMES {
            names.push(format!("{slot}_{fact}"));
        }
    }
    names
}

fn unit(value: f64) -> f32 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(0.0, 1.0) as f32
    }
}

fn finite_nonneg(value: f64) -> bool {
    value.is_finite() && value >= 0.0
}

fn validate(ctx: &ChoiceContext, facts: &[CandidateFacts; SLOTS]) -> Result<(), ChoiceError> {
    if !ctx.speed.is_finite() || ctx.speed < 0.0 {
        return Err(ChoiceError::Invalid("speed"));
    }
    if !ctx.radius.is_finite() || ctx.radius < 0.0 {
        return Err(ChoiceError::Invalid("radius"));
    }
    if !ctx.map_diagonal.is_finite() || ctx.map_diagonal <= 0.0 {
        return Err(ChoiceError::Invalid("map_diagonal"));
    }
    if !ctx.formation_width.is_finite() || ctx.formation_width < 0.0 {
        return Err(ChoiceError::Invalid("formation_width"));
    }
    if !ctx.stage_gap_seconds.is_finite() || ctx.stage_gap_seconds < 0.0 {
        return Err(ChoiceError::Invalid("stage_gap_seconds"));
    }
    for f in facts {
        let optional = |v: Option<f32>| v.is_none_or(|v| v.is_finite());
        let share = |v: Option<f32>| v.is_none_or(|v| v.is_finite() && (0.0..=1.0).contains(&v));
        if !finite_nonneg(f.length)
            || !finite_nonneg(f.threat_cost)
            || !optional(f.height_change)
            || !optional(f.relief)
            || !f.min_width.is_none_or(|w| w.is_finite() && w >= 0.0)
            || !share(f.sensor_gain)
            || !share(f.fire_gain)
        {
            return Err(ChoiceError::Invalid("candidate fact"));
        }
    }
    Ok(())
}

/// Stage count to pass a width: 1 when the group fits, else ceil(required/width).
pub fn stages_for(formation_width: f32, min_width: Option<f32>, radius: f32) -> Option<u32> {
    let width = min_width?;
    if width < 2.0 * radius || width <= 0.0 {
        return None; // body cannot fit at all
    }
    if formation_width <= width || formation_width == 0.0 {
        return Some(1);
    }
    Some((f64::from(formation_width) / f64::from(width)).ceil() as u32)
}

/// Build the fixed-size input vector and legality mask. All inputs lie in
/// [0,1] except the two signed height inputs in [-1,1].
pub fn choice_features(
    ctx: &ChoiceContext,
    facts: &[CandidateFacts; SLOTS],
) -> Result<ChoiceFeatures, ChoiceError> {
    validate(ctx, facts)?;
    let diagonal = f64::from(ctx.map_diagonal);
    let remaining = ctx.remaining_ticks as f64 / TICKS_PER_SECOND;
    let mut inputs = vec![0.0f32; CONTEXT_NAMES.len()];
    inputs[match ctx.mission {
        Mission::Hold => 0,
        Mission::Withdraw => 1,
        Mission::Delay => 2,
        Mission::Defend => 3,
        Mission::Raid => 4,
    }] = 1.0;
    inputs[5] = unit(f64::from(ctx.speed) / 100.0);
    inputs[6] = unit(f64::from(ctx.radius) / 128.0);
    inputs[7] = unit(ctx.remaining_ticks as f64 / 18_000.0);
    inputs[8] = unit(diagonal / 16_384.0);
    inputs[9] = unit(ctx.known_threats as f64 / 64.0);
    inputs[10] = unit(ctx.unknown_threats as f64 / 64.0);
    inputs[11] = unit(ctx.force_units as f64 / 256.0);

    let mut mask = [false; SLOTS];
    let mut eta_out = [None; SLOTS];
    let mut stages_out = [0u32; SLOTS];
    // Default baseline time is the reference for "extra time".
    let eta_of = |f: &CandidateFacts, stages: u32| -> Option<f64> {
        if f.length == 0.0 && stages <= 1 {
            return Some(0.0);
        }
        if ctx.speed == 0.0 {
            return None;
        }
        Some(
            f.length / f64::from(ctx.speed)
                + f64::from(stages.saturating_sub(1)) * f64::from(ctx.stage_gap_seconds),
        )
    };
    let mut etas = [None; SLOTS];
    let mut stage_counts = [1u32; SLOTS];
    for (slot, f) in facts.iter().enumerate() {
        if slot == REFUSE {
            continue;
        }
        let stages = match f.min_width {
            Some(_) => stages_for(ctx.formation_width, f.min_width, ctx.radius),
            None => Some(1),
        };
        stage_counts[slot] = stages.unwrap_or(0);
        etas[slot] = stages.and_then(|s| eta_of(f, s));
    }
    let default_eta = etas[DEFAULT].unwrap_or(0.0);

    for (slot, f) in facts.iter().enumerate() {
        let (enabled, row): (bool, [f32; 16]) = if slot == REFUSE {
            let enabled = ctx.refusal_allowed;
            let mut row = [0.0f32; 16];
            row[0] = f32::from(enabled);
            // Placeholders for geometry that a refusal does not have.
            row[9] = 1.0;
            row[14] = 1.0;
            (enabled, row)
        } else {
            let stages = stage_counts[slot];
            let eta = etas[slot];
            let structure_ok = f.own_structure_clear != Some(false);
            let route_like = slot != STATION;
            let width_ok = stages >= 1
                && (!route_like
                    || f.min_width
                        .is_none_or(|w| f64::from(w) >= 2.0 * f64::from(ctx.radius)));
            let base = if slot == DEFAULT {
                ctx.baseline_legal
            } else {
                true
            };
            let enabled = base
                && f.reach == Reach::Reachable
                && f.retains_final_goal
                && structure_ok
                && width_ok
                && eta.is_some_and(|e| e <= remaining);
            let extra = eta.map_or(1.0, |e| ((e - default_eta) / remaining.max(1e-9)).max(0.0));
            let known_height = f.height_change.is_some() && f.relief.is_some();
            let useful_known = f.sensor_gain.is_some() && f.fire_gain.is_some();
            let row = [
                f32::from(enabled),
                f32::from(f.reach == Reach::Unknown),
                unit(f.length / diagonal),
                eta.map_or(1.0, |e| unit(e / remaining.max(1e-9))),
                unit(extra),
                unit(f.threat_cost / (diagonal * 16.0)),
                f.height_change
                    .map_or(0.0, |h| (f64::from(h) / diagonal).clamp(-1.0, 1.0) as f32),
                f.relief
                    .map_or(0.0, |h| (f64::from(h) / diagonal).clamp(-1.0, 1.0) as f32),
                f32::from(known_height),
                f.min_width.map_or(0.0, |w| {
                    if ctx.formation_width <= 0.0 {
                        1.0
                    } else {
                        unit(f64::from(w) / f64::from(ctx.formation_width))
                    }
                }),
                f32::from(f.min_width.is_some()),
                f.sensor_gain.unwrap_or(0.0),
                f.fire_gain.unwrap_or(0.0),
                f32::from(useful_known),
                f32::from(f.own_structure_clear == Some(true)),
                unit((f64::from(stages.max(1)) - 1.0) / MAX_STAGES),
            ];
            (enabled, row)
        };
        mask[slot] = enabled;
        eta_out[slot] = etas[slot].filter(|_| enabled);
        stages_out[slot] = if enabled && slot != REFUSE {
            stage_counts[slot]
        } else {
            0
        };
        inputs.extend_from_slice(&row);
    }
    debug_assert_eq!(inputs.len(), INPUT_COUNT);
    Ok(ChoiceFeatures {
        schema_version: FEATURE_VERSION,
        inputs,
        action_mask: mask,
        effective_eta: eta_out,
        stages: stages_out,
    })
}

/// Index of the first of the two signed inputs in a slot's block.
pub fn signed_input_indices() -> Vec<usize> {
    (0..SLOTS)
        .flat_map(|slot| {
            let base = CONTEXT_NAMES.len() + slot * FACT_NAMES.len();
            [base + 6, base + 7]
        })
        .collect()
}

pub fn inputs_in_range(features: &ChoiceFeatures) -> bool {
    let signed = signed_input_indices();
    features.inputs.len() == INPUT_COUNT
        && features.inputs.iter().enumerate().all(|(i, v)| {
            v.is_finite() && *v <= 1.0 && *v >= if signed.contains(&i) { -1.0 } else { 0.0 }
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChooserParams {
    /// Minimum fractional reduction of the default's disclosed threat cost.
    pub min_threat_reduction: f64,
    /// Minimum added sensor+fire usefulness (each 0..=1, summed, over default).
    pub min_usefulness_gain: f64,
    /// Largest extra time, as a fraction of the slack left after the default.
    pub max_slack_fraction: f64,
}

impl Default for ChooserParams {
    fn default() -> Self {
        Self {
            min_threat_reduction: 0.25,
            min_usefulness_gain: 0.20,
            max_slack_fraction: 0.25,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Nothing beat the default by the declared evidence margins.
    KeptDefault,
    ThreatReduction,
    Usefulness,
    /// Default illegal and no candidate legal; parent allows refusal.
    NoLegalCandidateRefused,
    /// Nothing legal and refusal not allowed: guard-safe hold, no sample.
    NoLegalCandidateHold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub slot: Option<usize>,
    pub reason: Reason,
    /// The disclosed-threat reduction counted (0 when unknown profiles exist).
    pub counted_threat_reduction: f64,
    pub counted_usefulness_gain: f64,
}

/// Deterministic, evidence-priced rule. It is the control a learned selector
/// must beat. Height has no term of its own.
pub fn choose_deterministic(
    ctx: &ChoiceContext,
    facts: &[CandidateFacts; SLOTS],
    features: &ChoiceFeatures,
    params: ChooserParams,
) -> Choice {
    let mask = features.action_mask;
    if !mask[DEFAULT] {
        // The default is illegal; fall back to the legal candidate with the
        // lowest disclosed threat, else refuse, else hold.
        let best = (1..REFUSE).filter(|s| mask[*s]).min_by(|a, b| {
            facts[*a]
                .threat_cost
                .partial_cmp(&facts[*b].threat_cost)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.cmp(b))
        });
        return match best {
            Some(slot) => Choice {
                slot: Some(slot),
                reason: Reason::ThreatReduction,
                counted_threat_reduction: 0.0,
                counted_usefulness_gain: 0.0,
            },
            None if mask[REFUSE] => Choice {
                slot: Some(REFUSE),
                reason: Reason::NoLegalCandidateRefused,
                counted_threat_reduction: 0.0,
                counted_usefulness_gain: 0.0,
            },
            None => Choice {
                slot: None,
                reason: Reason::NoLegalCandidateHold,
                counted_threat_reduction: 0.0,
                counted_usefulness_gain: 0.0,
            },
        };
    }
    let remaining = ctx.remaining_ticks as f64 / TICKS_PER_SECOND;
    let default_eta = features.effective_eta[DEFAULT].unwrap_or(0.0);
    let slack = (remaining - default_eta).max(0.0);
    let default_facts = &facts[DEFAULT];
    // An unknown enemy profile or incomplete contact list means a measured
    // reduction in disclosed exposure may not be a reduction in real risk.
    let threat_counts = ctx.threats_complete && ctx.unknown_threats == 0;
    let default_use = usefulness(default_facts);

    let mut best: Option<(usize, f64, Reason, f64, f64)> = None;
    for slot in 1..REFUSE {
        if !mask[slot] {
            continue;
        }
        let eta = features.effective_eta[slot].unwrap_or(f64::INFINITY);
        let extra = (eta - default_eta).max(0.0);
        if extra > params.max_slack_fraction * slack {
            continue;
        }
        let f = &facts[slot];
        let reduction = if threat_counts && default_facts.threat_cost > 0.0 {
            ((default_facts.threat_cost - f.threat_cost) / default_facts.threat_cost).max(0.0)
        } else {
            0.0
        };
        let gain = match (usefulness(f), default_use) {
            (Some(u), Some(d)) => (u - d).max(0.0),
            _ => 0.0,
        };
        let (benefit, reason) = if reduction >= params.min_threat_reduction && reduction >= gain {
            (reduction, Reason::ThreatReduction)
        } else if gain >= params.min_usefulness_gain {
            (gain, Reason::Usefulness)
        } else {
            continue;
        };
        // Strictly greater benefit wins; ties keep the lower slot index.
        if best.is_none_or(|(_, b, ..)| benefit > b) {
            best = Some((slot, benefit, reason, reduction, gain));
        }
    }
    match best {
        Some((slot, _, reason, reduction, gain)) => Choice {
            slot: Some(slot),
            reason,
            counted_threat_reduction: reduction,
            counted_usefulness_gain: gain,
        },
        None => Choice {
            slot: Some(DEFAULT),
            reason: Reason::KeptDefault,
            counted_threat_reduction: 0.0,
            counted_usefulness_gain: 0.0,
        },
    }
}

fn usefulness(f: &CandidateFacts) -> Option<f64> {
    Some(f64::from(f.sensor_gain?) + f64::from(f.fire_gain?))
}

/// FNV-1a hash of a polyline's quantized (1/8 unit) points. Candidate identity
/// is the geometry, never scalar facts alone.
pub fn polyline_hash(points: &[(f32, f32)]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (x, z) in points {
        for value in [x, z] {
            let q = (f64::from(*value) * 8.0).round() as i64;
            for byte in q.to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    hash
}

/// A choice is *effective* only if at least two enabled slots have distinct
/// geometry. Identical polylines are no action headroom, however different
/// their scalar facts look.
pub fn effective_choice(mask: &[bool; SLOTS], hashes: &[Option<u64>; SLOTS]) -> bool {
    let mut seen: Vec<Option<u64>> = Vec::new();
    for slot in 0..SLOTS {
        if mask[slot] {
            let key = if slot == REFUSE { None } else { hashes[slot] };
            if !seen.contains(&key) {
                seen.push(key);
            }
        }
    }
    seen.len() >= 2
}

// ---------------------------------------------------------------------------
// Pinned route kind (ACH-1092 review R1): one sampled kind held across the
// 90-tick selection refreshes while mission, owner, epoch and goal are fixed.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinKey {
    pub mission_key: u64,
    pub owner: u64,
    pub epoch: u64,
    /// Hash of the movement class; a class change ends the pin.
    pub class_hash: u64,
    pub goal_bits: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinStatus {
    /// The pinned slot was legal and applied.
    Applied,
    /// Pinned slot illegal this refresh; fallback applied for this refresh only.
    FallbackThisRefresh,
    /// Mission, owner, epoch or goal changed: the pin has ended for good.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshRecord {
    pub refresh: u32,
    pub status: PinStatus,
    pub applied_slot: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct RoutePin {
    key: PinKey,
    slot: usize,
    ended: bool,
    refreshes: Vec<RefreshRecord>,
}

impl RoutePin {
    /// Observe identity changes even while combat temporarily owns movement.
    /// Once ended, returning to an earlier identity never revives this pin.
    pub fn observe_key(&mut self, current: &PinKey) {
        self.ended |= current != &self.key;
    }
    pub fn observe_mission(&mut self, mission_key: u64) {
        self.ended |= mission_key != self.key.mission_key;
    }
    /// Observe authority even on a tick with no movement proposal. Losing
    /// ownership ends the pin; undisclosed movement class remains unknown.
    pub fn observe_owner_class(&mut self, owner: Option<(u64, u64)>, class_hash: Option<u64>) {
        self.ended |= owner != Some((self.key.owner, self.key.epoch))
            || class_hash.is_some_and(|class| class != self.key.class_hash);
    }

    /// Pin a sampled kind. Only route/station kinds can be pinned; the default
    /// and refusal are not interventions.
    pub fn new(key: PinKey, slot: usize) -> Result<Self, ChoiceError> {
        if !(SHORTEST..=STATION).contains(&slot) {
            return Err(ChoiceError::Invalid("pinned slot"));
        }
        Ok(Self {
            key,
            slot,
            ended: false,
            refreshes: Vec::new(),
        })
    }

    pub fn slot(&self) -> usize {
        self.slot
    }

    pub fn log(&self) -> &[RefreshRecord] {
        &self.refreshes
    }

    /// Apply the pin at one fresh selection. `mask` is the legality at this
    /// refresh; `fallback` is the declared fixed fallback slot.
    pub fn refresh(
        &mut self,
        current: &PinKey,
        mask: &[bool; SLOTS],
        fallback: usize,
    ) -> RefreshRecord {
        let index = self.refreshes.len() as u32;
        if current != &self.key {
            self.ended = true;
        }
        let fallback_slot = (fallback < SLOTS && mask[fallback]).then_some(fallback);
        let record = if self.ended {
            RefreshRecord {
                refresh: index,
                status: PinStatus::Ended,
                applied_slot: fallback_slot,
            }
        } else if mask[self.slot] {
            RefreshRecord {
                refresh: index,
                status: PinStatus::Applied,
                applied_slot: Some(self.slot),
            }
        } else {
            RefreshRecord {
                refresh: index,
                status: PinStatus::FallbackThisRefresh,
                applied_slot: fallback_slot,
            }
        };
        self.refreshes.push(record);
        record
    }
}

/// Route-v1 action indices (`terrain_route_policy::ACTION_NAMES`).
pub const V1_SHORTEST: usize = 0;
pub const V1_SAFER: usize = 1;

/// Result of applying a pin at one route-v1 fresh selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct V1Refresh {
    pub record: RefreshRecord,
    /// Route-v1 action to execute (0 shortest, 1 safer); `None` when neither
    /// the pinned kind nor the fallback is legal (guard-safe hold, no sample).
    pub action: Option<usize>,
    /// Hash of the executed polyline, when known.
    pub applied_hash: Option<u64>,
    /// Both kinds were legal and had different geometry at this refresh.
    /// Measured per refresh; never assumed from the sampled kind.
    pub candidates_distinct: bool,
}

impl RoutePin {
    /// Pin a route-v1 action (0 shortest, 1 safer).
    pub fn new_route_v1(key: PinKey, action: usize) -> Result<Self, ChoiceError> {
        match action {
            V1_SHORTEST => Self::new(key, SHORTEST),
            V1_SAFER => Self::new(key, SAFER),
            _ => Err(ChoiceError::Invalid("route-v1 action")),
        }
    }

    /// Apply the pin to the two-action route-v1 mask at one fresh selection
    /// and record the polyline hashes, so that "the arms stayed distinct" is
    /// measured per refresh. `fallback` is a route-v1 action index.
    pub fn refresh_route_v1(
        &mut self,
        current: &PinKey,
        mask: [bool; 2],
        hashes: [Option<u64>; 2],
        fallback: usize,
    ) -> V1Refresh {
        let wide = [false, mask[V1_SHORTEST], mask[V1_SAFER], false, false];
        let fallback_slot = match fallback {
            V1_SHORTEST => SHORTEST,
            V1_SAFER => SAFER,
            _ => SLOTS, // no legal fallback
        };
        let record = self.refresh(current, &wide, fallback_slot);
        let action = record.applied_slot.map(|slot| slot - SHORTEST);
        let applied_hash = action.and_then(|a| hashes[a]);
        let candidates_distinct =
            mask[0] && mask[1] && matches!((hashes[0], hashes[1]), (Some(a), Some(b)) if a != b);
        V1Refresh {
            record,
            action,
            applied_hash,
            candidates_distinct,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchemaKind {
    PlatoonLegacyFamily,
    RouteV1,
    ChoiceV1,
    Unknown,
}

/// Route a model to its own loader by exact schema name. It never converts.
pub fn classify_schema(schema: &str) -> SchemaKind {
    if schema == FEATURE_SCHEMA {
        SchemaKind::ChoiceV1
    } else if schema == ROUTE_SCHEMA_V1 {
        SchemaKind::RouteV1
    } else if PLATOON_SCHEMAS.contains(&schema) {
        SchemaKind::PlatoonLegacyFamily
    } else {
        SchemaKind::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> ChoiceContext {
        ChoiceContext {
            mission: Mission::Raid,
            speed: 50.0,
            radius: 20.0,
            remaining_ticks: 18_000, // 600 s
            map_diagonal: 8_000.0,
            known_threats: 3,
            unknown_threats: 0,
            threats_complete: true,
            force_units: 10,
            formation_width: 200.0,
            stage_gap_seconds: 10.0,
            baseline_legal: true,
            refusal_allowed: true,
        }
    }

    fn route(length: f64, threat: f64) -> CandidateFacts {
        CandidateFacts {
            reach: Reach::Reachable,
            length,
            height_change: Some(0.0),
            relief: Some(0.0),
            min_width: Some(400.0),
            threat_cost: threat,
            sensor_gain: Some(0.1),
            fire_gain: Some(0.1),
            own_structure_clear: Some(true),
            retains_final_goal: true,
        }
    }

    fn facts() -> [CandidateFacts; SLOTS] {
        [
            route(2_000.0, 40_000.0),
            route(2_000.0, 40_000.0),
            route(2_600.0, 10_000.0),
            CandidateFacts::unavailable(),
            CandidateFacts::unavailable(),
        ]
    }

    /// Safer route offers nothing over the default: isolates the station.
    fn no_safer_advantage() -> [CandidateFacts; SLOTS] {
        let mut f = facts();
        f[SAFER] = route(2_000.0, 40_000.0);
        f
    }

    fn build(c: &ChoiceContext, f: &[CandidateFacts; SLOTS]) -> ChoiceFeatures {
        choice_features(c, f).unwrap()
    }

    #[test]
    fn names_counts_and_ranges_are_consistent() {
        let names = input_names();
        assert_eq!(names.len(), INPUT_COUNT);
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "input names must be unique");
        let features = build(&ctx(), &facts());
        assert_eq!(features.inputs.len(), INPUT_COUNT);
        assert!(inputs_in_range(&features));
        assert_eq!(features.schema_version, FEATURE_VERSION);
    }

    #[test]
    fn schema_families_never_alias() {
        assert_ne!(FEATURE_SCHEMA, ROUTE_SCHEMA_V1);
        assert_eq!(classify_schema(FEATURE_SCHEMA), SchemaKind::ChoiceV1);
        assert_eq!(classify_schema(ROUTE_SCHEMA_V1), SchemaKind::RouteV1);
        for schema in PLATOON_SCHEMAS {
            assert_eq!(classify_schema(schema), SchemaKind::PlatoonLegacyFamily);
        }
        assert_eq!(
            classify_schema("ach-terrain-choice-features-v2"),
            SchemaKind::Unknown
        );
        assert_eq!(classify_schema(""), SchemaKind::Unknown);
        // The legacy route model keeps its 31 inputs / 2 actions; this family
        // is strictly larger and has a distinct action vocabulary.
        const { assert!(INPUT_COUNT > 31 && SLOTS > 2) };
    }

    #[test]
    fn unknown_reach_or_lost_goal_or_blocked_structure_disables_a_candidate() {
        let mut f = facts();
        f[SHORTEST].reach = Reach::Unknown;
        f[SAFER].retains_final_goal = false;
        let features = build(&ctx(), &f);
        assert_eq!(features.action_mask, [true, false, false, false, true]);
        let mut f = facts();
        f[SAFER].own_structure_clear = Some(false);
        assert!(!build(&ctx(), &f).action_mask[SAFER]);
        // Unknown own-structure state is not a block, but it is not "clear".
        f[SAFER].own_structure_clear = None;
        let features = build(&ctx(), &f);
        assert!(features.action_mask[SAFER]);
        let off = CONTEXT_NAMES.len() + SAFER * FACT_NAMES.len();
        assert_eq!(features.inputs[off + 14], 0.0);
    }

    #[test]
    fn deadline_and_body_width_gate_candidates() {
        let mut c = ctx();
        c.remaining_ticks = 30 * 45; // 45 s: 2000/50 = 40 s ok, 2600/50 = 52 s not
        let features = build(&c, &facts());
        assert!(features.action_mask[SHORTEST] && !features.action_mask[SAFER]);
        let mut f = facts();
        f[SHORTEST].min_width = Some(30.0); // narrower than the 40 unit body
        assert!(!build(&ctx(), &f).action_mask[SHORTEST]);
    }

    #[test]
    fn narrow_crossing_stages_the_group_and_charges_time() {
        let mut f = facts();
        f[SAFER].min_width = Some(100.0); // 200 wide formation: two waves
        let features = build(&ctx(), &f);
        assert_eq!(features.stages[SAFER], 2);
        let base = 2_600.0 / 50.0;
        assert!((features.effective_eta[SAFER].unwrap() - (base + 10.0)).abs() < 1e-9);
        let off = CONTEXT_NAMES.len() + SAFER * FACT_NAMES.len();
        assert!(
            (features.inputs[off + 9] - 0.5).abs() < 1e-6,
            "capacity ratio"
        );
        assert!(features.inputs[off + 15] > 0.0);
        // Too many stages to meet the deadline disables it, rather than funneling.
        let mut c = ctx();
        c.remaining_ticks = 30 * 55;
        assert!(!build(&c, &f).action_mask[SAFER]);
    }

    #[test]
    fn height_alone_never_changes_the_deterministic_choice() {
        let c = ctx();
        let mut low = no_safer_advantage();
        low[STATION] = CandidateFacts {
            height_change: Some(0.0),
            relief: Some(0.0),
            ..route(2_100.0, 40_000.0)
        };
        let mut high = low.clone();
        high[STATION].height_change = Some(500.0);
        high[STATION].relief = Some(500.0);
        let a = choose_deterministic(&c, &low, &build(&c, &low), ChooserParams::default());
        let b = choose_deterministic(&c, &high, &build(&c, &high), ChooserParams::default());
        assert_eq!(a, b);
        assert_eq!(a.slot, Some(DEFAULT));
        // But the height input is visible to a learner.
        let off = CONTEXT_NAMES.len() + STATION * FACT_NAMES.len();
        assert_ne!(
            build(&c, &low).inputs[off + 6],
            build(&c, &high).inputs[off + 6]
        );
    }

    #[test]
    fn station_wins_only_with_measured_usefulness_and_bounded_time() {
        let c = ctx();
        let mut f = no_safer_advantage();
        f[STATION] = CandidateFacts {
            sensor_gain: Some(0.5),
            fire_gain: Some(0.4),
            ..route(2_100.0, 40_000.0)
        };
        let features = build(&c, &f);
        let choice = choose_deterministic(&c, &f, &features, ChooserParams::default());
        assert_eq!(choice.slot, Some(STATION));
        assert_eq!(choice.reason, Reason::Usefulness);
        assert!((choice.counted_usefulness_gain - 0.7).abs() < 1e-6);
        // Unknown usefulness is not counted.
        f[STATION].fire_gain = None;
        let features = build(&c, &f);
        let choice = choose_deterministic(&c, &f, &features, ChooserParams::default());
        assert_eq!(choice.slot, Some(DEFAULT));
        // A useful station that costs too much time is rejected.
        let mut f = no_safer_advantage();
        f[STATION] = CandidateFacts {
            sensor_gain: Some(0.5),
            fire_gain: Some(0.4),
            ..route(8_000.0, 40_000.0)
        };
        let mut c2 = c.clone();
        c2.remaining_ticks = 30 * 400;
        let features = build(&c2, &f);
        assert!(features.action_mask[STATION]);
        let choice = choose_deterministic(&c2, &f, &features, ChooserParams::default());
        assert_eq!(choice.slot, Some(DEFAULT));
    }

    #[test]
    fn safer_route_needs_a_counted_threat_reduction() {
        let c = ctx();
        let f = facts(); // safer cuts threat 40000 -> 10000, +12 s of 600 s slack
        let choice = choose_deterministic(&c, &f, &build(&c, &f), ChooserParams::default());
        assert_eq!(choice.slot, Some(SAFER));
        assert_eq!(choice.reason, Reason::ThreatReduction);
        // Unknown enemy profiles: the reduction is uncounted, default is kept.
        let mut unknown = c.clone();
        unknown.unknown_threats = 2;
        let choice =
            choose_deterministic(&unknown, &f, &build(&unknown, &f), ChooserParams::default());
        assert_eq!(choice.slot, Some(DEFAULT));
        assert_eq!(choice.counted_threat_reduction, 0.0);
        let mut incomplete = c.clone();
        incomplete.threats_complete = false;
        let choice = choose_deterministic(
            &incomplete,
            &f,
            &build(&incomplete, &f),
            ChooserParams::default(),
        );
        assert_eq!(choice.slot, Some(DEFAULT));
        // Zero disclosed exposure on the default is not a reason to switch.
        let mut quiet = facts();
        quiet[DEFAULT].threat_cost = 0.0;
        let choice = choose_deterministic(&c, &quiet, &build(&c, &quiet), ChooserParams::default());
        assert_eq!(choice.slot, Some(DEFAULT));
    }

    #[test]
    fn illegal_default_falls_back_then_refuses_then_holds() {
        let mut c = ctx();
        c.baseline_legal = false;
        let f = facts();
        let choice = choose_deterministic(&c, &f, &build(&c, &f), ChooserParams::default());
        assert_eq!(
            choice.slot,
            Some(SAFER),
            "lowest disclosed threat among legal"
        );
        let mut none = facts();
        none[SHORTEST] = CandidateFacts::unavailable();
        none[SAFER] = CandidateFacts::unavailable();
        let choice = choose_deterministic(&c, &none, &build(&c, &none), ChooserParams::default());
        assert_eq!(
            (choice.slot, choice.reason),
            (Some(REFUSE), Reason::NoLegalCandidateRefused)
        );
        c.refusal_allowed = false;
        let choice = choose_deterministic(&c, &none, &build(&c, &none), ChooserParams::default());
        assert_eq!(
            (choice.slot, choice.reason),
            (None, Reason::NoLegalCandidateHold)
        );
    }

    #[test]
    fn identical_polylines_are_not_an_effective_choice() {
        let a = [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0)];
        let b = [(0.0, 0.0), (100.0, 40.0), (100.0, 50.0)];
        assert_eq!(polyline_hash(&a), polyline_hash(&a));
        assert_ne!(polyline_hash(&a), polyline_hash(&b));
        let mask = [true, true, true, false, false];
        let same = [
            Some(polyline_hash(&a)),
            Some(polyline_hash(&a)),
            Some(polyline_hash(&a)),
            None,
            None,
        ];
        assert!(!effective_choice(&mask, &same));
        let diff = [
            Some(polyline_hash(&a)),
            Some(polyline_hash(&a)),
            Some(polyline_hash(&b)),
            None,
            None,
        ];
        assert!(effective_choice(&mask, &diff));
        // Refusal is a distinct outcome from any geometry.
        let mask = [true, false, false, false, true];
        assert!(effective_choice(&mask, &same));
    }

    fn key(epoch: u64) -> PinKey {
        PinKey {
            mission_key: 7,
            owner: 3,
            epoch,
            class_hash: 11,
            goal_bits: (100.0f32.to_bits(), 200.0f32.to_bits()),
        }
    }

    #[test]
    fn pin_survives_refreshes_and_falls_back_only_for_the_inadmissible_one() {
        let mut pin = RoutePin::new(key(1), SAFER).unwrap();
        let ok = [true, true, true, false, false];
        let no_safer = [true, true, false, false, false];
        assert_eq!(
            pin.refresh(&key(1), &ok, SHORTEST).applied_slot,
            Some(SAFER)
        );
        let second = pin.refresh(&key(1), &no_safer, SHORTEST);
        assert_eq!(
            (second.status, second.applied_slot),
            (PinStatus::FallbackThisRefresh, Some(SHORTEST))
        );
        let third = pin.refresh(&key(1), &ok, SHORTEST);
        assert_eq!(
            (third.status, third.applied_slot),
            (PinStatus::Applied, Some(SAFER))
        );
        assert_eq!(pin.log().len(), 3);
        assert_eq!(pin.log()[1].refresh, 1);
    }

    #[test]
    fn pin_ends_for_good_on_owner_epoch_or_goal_change() {
        let mut pin = RoutePin::new(key(1), SAFER).unwrap();
        let ok = [true, true, true, false, false];
        pin.refresh(&key(1), &ok, SHORTEST);
        let ended = pin.refresh(&key(2), &ok, SHORTEST);
        assert_eq!(
            (ended.status, ended.applied_slot),
            (PinStatus::Ended, Some(SHORTEST))
        );
        // Returning to the old key does not revive it.
        assert_eq!(pin.refresh(&key(1), &ok, SHORTEST).status, PinStatus::Ended);
        let mut classed = key(1);
        classed.class_hash = 12;
        let mut pin = RoutePin::new(key(1), SAFER).unwrap();
        assert_eq!(
            pin.refresh(&classed, &ok, SHORTEST).status,
            PinStatus::Ended
        );
        let mut moved = key(1);
        moved.goal_bits.0 = 101.0f32.to_bits();
        let mut pin = RoutePin::new(key(1), SHORTEST).unwrap();
        assert_eq!(pin.refresh(&moved, &ok, SHORTEST).status, PinStatus::Ended);
        assert!(RoutePin::new(key(1), DEFAULT).is_err());
        assert!(RoutePin::new(key(1), REFUSE).is_err());
        // An illegal fallback yields no applied slot rather than an invented one.
        let mut pin = RoutePin::new(key(1), SAFER).unwrap();
        let rec = pin.refresh(&key(1), &[false; SLOTS], SHORTEST);
        assert_eq!(rec.applied_slot, None);
    }

    #[test]
    fn route_v1_pin_records_distinctness_and_falls_back_for_one_refresh() {
        let mut pin = RoutePin::new_route_v1(key(1), V1_SAFER).unwrap();
        let both = [true, true];
        let h = [Some(1), Some(2)];
        let first = pin.refresh_route_v1(&key(1), both, h, V1_SHORTEST);
        assert_eq!(
            (first.action, first.applied_hash, first.candidates_distinct),
            (Some(V1_SAFER), Some(2), true)
        );
        // Safer inadmissible at the next refresh: shortest for that refresh only.
        let second = pin.refresh_route_v1(&key(1), [true, false], [Some(1), None], V1_SHORTEST);
        assert_eq!(second.record.status, PinStatus::FallbackThisRefresh);
        assert_eq!(
            (second.action, second.candidates_distinct),
            (Some(0), false)
        );
        // Pin resumes; identical geometry is flagged as no effective choice.
        let third = pin.refresh_route_v1(&key(1), both, [Some(5), Some(5)], V1_SHORTEST);
        assert_eq!(third.action, Some(V1_SAFER));
        assert!(!third.candidates_distinct);
        // No legal fallback and no legal pinned kind: hold, no action.
        let none = pin.refresh_route_v1(&key(1), [false, false], [None, None], V1_SHORTEST);
        assert_eq!(none.action, None);
        assert_eq!(pin.log().len(), 4);
        assert!(RoutePin::new_route_v1(key(1), 2).is_err());
    }

    #[test]
    fn invalid_inputs_are_rejected_not_clamped() {
        let mut f = facts();
        f[SAFER].sensor_gain = Some(1.5);
        assert!(choice_features(&ctx(), &f).is_err());
        let mut f = facts();
        f[SHORTEST].length = f64::NAN;
        assert!(choice_features(&ctx(), &f).is_err());
        let mut c = ctx();
        c.map_diagonal = 0.0;
        assert!(choice_features(&c, &facts()).is_err());
    }

    #[test]
    fn flat_and_large_force_controls_keep_the_default() {
        // Flat map: all candidates identical, nothing beats the default.
        let c = ctx();
        let f = [
            route(2_000.0, 5_000.0),
            route(2_000.0, 5_000.0),
            route(2_000.0, 5_000.0),
            route(2_000.0, 5_000.0),
            CandidateFacts::unavailable(),
        ];
        let choice = choose_deterministic(&c, &f, &build(&c, &f), ChooserParams::default());
        assert_eq!(choice.slot, Some(DEFAULT));
        // Large force through a narrow gate: staged time pushes the safer
        // route past the slack bound, so the default is kept.
        let mut big = ctx();
        big.force_units = 200;
        big.formation_width = 1_200.0;
        big.stage_gap_seconds = 30.0;
        big.remaining_ticks = 30 * 200;
        let mut f = facts();
        f[SAFER].min_width = Some(150.0); // 8 waves: far over the deadline
        let features = build(&big, &f);
        assert!(!features.action_mask[SAFER]);
        let choice = choose_deterministic(&big, &f, &features, ChooserParams::default());
        assert_ne!(choice.slot, Some(SAFER));
    }
}
