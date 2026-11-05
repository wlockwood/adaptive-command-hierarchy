//! Opt-in evasive reconnaissance (ACH-1011).
//!
//! A unit is a scout only while a parent-issued [`ScoutJob`] of kind
//! `Reconnaissance` is active for it. Nothing is inferred from a unit
//! definition, cost, speed or identifier: an unassigned cheap unit is an
//! ordinary platoon member, and a `Chaff` job is the explicit, separate
//! assignment under which the unit may be committed to combat. Releasing or
//! changing a job (its `until` tick, a later job for the same unit, or an
//! ended/withdrawn mission) returns the unit to ordinary platoon control.
//!
//! The controller only reads the legal [`ActorSnapshot`]: own pose and health,
//! hostile contacts (with their age and position error), the profiles the side
//! knows, the map bounds and the mission authority region. It never sees
//! referee state. Every destination is a plain `Move` waypoint, so legality
//! (authority region, map bounds, ownership epoch) is enforced by the unchanged
//! scheduler and adapter.
//!
//! Decision ladder per scout (highest priority first):
//! 1. escape: inside a known keep-out envelope, or just took damage;
//! 2. bounded peek and withdrawal when safe sight cannot exceed a slow-shot
//!    threat's reach (never against fast/direct or unknown-reach threats);
//! 3. irregular orbit of the most useful contact on a ring that is inside own
//!    sight and outside every keep-out, with a safe straight route;
//! 4. another observation target, then search of the survey area, then hold.
//!
//! Jitter is only a proposed tactic. It is seeded (`ScoutingConfig::seed`
//! and the unit id), persistent (a waypoint is kept for a finite randomized
//! interval), throttled (a minimum reissue interval and minimum leg) and never
//! changes the keep-out geometry: variation happens strictly inside the safe
//! set. MiniBAR accepts positional `Move` orders only, so speed variation is
//! approximated by randomized leg length, not commanded speed.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Whether the opt-in evasive reconnaissance behavior is available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoutingPolicy {
    #[default]
    Off,
    Evasive,
}

/// Whether orbit legs vary. `Off` is a deterministic fixed-radius, fixed-leg,
/// fixed-direction orbit inside the same safe set: the control for asking
/// whether jitter helps at all. Escape and search still use the seeded stream.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoutJitter {
    #[default]
    On,
    Off,
}
impl ScoutJitter {
    pub fn is_on(&self) -> bool {
        *self == Self::On
    }
}

/// The explicit job a parent assigns to a unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoutJobKind {
    /// Preserve the unit and gather intelligence; avoid committing to combat.
    Reconnaissance,
    /// Explicit screening job. The unit remains an ordinary combat member of
    /// its squad and is deliberately exempt from evasion while this job is
    /// active. No exemption exists without this assignment.
    Chaff,
}

/// A time-bounded job. The latest active entry for a unit wins.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoutJob {
    pub unit: UnitId,
    pub kind: ScoutJobKind,
    #[serde(default)]
    pub from: Tick,
    /// Exclusive end. `None` lasts while the mission remains active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Tick>,
    /// Reconnaissance survey area; the mission objective region when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Region>,
}
impl ScoutJob {
    pub fn active_at(&self, tick: Tick) -> bool {
        self.from <= tick && self.until.is_none_or(|end| tick < end)
    }
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// Opt-in scouting configuration. Omitted from serialization when default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ScoutingConfig {
    pub policy: ScoutingPolicy,
    /// Seed of the reproducible variation; combined with each unit id.
    #[serde(skip_serializing_if = "is_zero")]
    pub seed: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub jobs: Vec<ScoutJob>,
    #[serde(skip_serializing_if = "ScoutJitter::is_on")]
    pub jitter: ScoutJitter,
}
impl ScoutingConfig {
    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.policy == ScoutingPolicy::Off
            && (!self.jobs.is_empty() || self.seed != 0 || !self.jitter.is_on())
        {
            return Err(CoreError::InvalidInput);
        }
        for job in &self.jobs {
            if job.until.is_some_and(|end| end <= job.from)
                || job.area.is_some_and(|area| !area.valid())
                || (job.kind == ScoutJobKind::Chaff && job.area.is_some())
            {
                return Err(CoreError::InvalidInput);
            }
        }
        Ok(())
    }
    /// The latest-starting job active for `unit` at `tick`, if any.
    pub fn active_job(&self, unit: UnitId, tick: Tick) -> Option<&ScoutJob> {
        self.jobs
            .iter()
            .filter(|job| job.unit == unit && job.active_at(tick))
            .max_by_key(|job| job.from)
    }
}

// --- tuning constants (documented in the manifest disclosure) ---------------
/// Fraction of own sight usable as the outer observation ring.
pub const SIGHT_FRACTION: f32 = 0.9;
/// Margin outside a threat's reach: fixed part plus a fraction of its reach.
pub const MARGIN_MIN: f32 = 24.0;
pub const MARGIN_FRACTION: f32 = 0.12;
/// A damaged scout keeps this much more margin and never peeks.
pub const WARY_FACTOR: f32 = 1.5;
pub const WARY_TICKS: u64 = 300;
pub const DAMAGED_FRACTION: f32 = 0.5;
/// Slowest shot (seconds from launch to impact at maximum range) that a bounded
/// peek may deliberately enter. Faster, hitscan or unknown weapons never qualify.
pub const SLOW_SHOT_SECONDS: f32 = 1.0;
/// Seconds of threat motion allowed for between decisions, plus the cadence.
pub const REACTION_SECONDS: f32 = 1.0;
/// Mobile remembered contacts older than this are no longer treated as a threat.
pub const STALE_FORGET_SECONDS: f32 = 90.0;
pub const LEG_TICKS: (u64, u64) = (45, 105);
pub const MIN_ISSUE_TICKS: u64 = 30;
pub const REVERSE_DWELL_TICKS: u64 = 150;
pub const MAX_TURN_DEGREES: f32 = 100.0;
pub const DWELL_BUDGET_TICKS: u64 = 600;
pub const DONE_TICKS: u64 = 900;
/// Search and orbit candidates keep this much clearance so a stale contact's
/// growing zone does not invalidate them a few ticks later.
pub const CANDIDATE_SLACK: f32 = 32.0;
/// Clearance beyond the keep-out at which an escape is considered complete.
pub const ESCAPE_EXIT_CLEARANCE: f32 = 40.0;
pub const PEEK_DWELL_TICKS: u64 = 45;
pub const PEEK_MAX_TICKS: u64 = 240;
pub const PEEK_COOLDOWN_TICKS: u64 = 600;
pub const MIN_BAND: f32 = 24.0;
const COVERAGE_CELL: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScoutMode {
    Approach,
    Orbit,
    Peek,
    Withdraw,
    Escape,
    Search,
    Hold,
}

/// A scout passed to the controller by the runtime.
#[derive(Clone, Copy, Debug)]
pub struct ScoutAssignmentView {
    pub unit: UnitId,
    pub area: Option<Region>,
}

/// One issued move/cancel order plus the mode used for its explanatory record.
#[derive(Clone, Debug)]
pub struct ScoutCommandOut {
    pub unit: UnitId,
    /// `None` explicitly cancels the scout's previously issued move order.
    pub destination: Option<Point2>,
    pub mode: ScoutMode,
}

#[derive(Default)]
pub struct ScoutStepOut {
    pub commands: Vec<ScoutCommandOut>,
    pub events: Vec<DecisionEvent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PeekStage {
    Approach,
    Dwell,
}
#[derive(Clone, Copy, Debug)]
struct Peek {
    contact: UnitId,
    stage: PeekStage,
    started: Tick,
    stage_since: Tick,
}

struct ScoutState {
    mission: Option<crate::MissionKey>,
    rng: u64,
    jitter: bool,
    waypoint: Option<Point2>,
    mode: ScoutMode,
    hold_commanded: bool,
    issued: Option<Tick>,
    until: Tick,
    dir: f32,
    last_reverse: Tick,
    last_health: f32,
    wary_until: Tick,
    dwell: BTreeMap<UnitId, Tick>,
    retired: BTreeMap<UnitId, u32>,
    done: BTreeMap<UnitId, Tick>,
    peek: Option<Peek>,
    peek_cooldown: BTreeMap<UnitId, Tick>,
}

#[derive(Clone, Copy)]
struct Threat {
    id: UnitId,
    position: Point2,
    /// Static zone before any allowance for the threat moving: weapon reach,
    /// both radii, sensor error and margin.
    base: f32,
    /// Top speed (zero for static or unknown-immobile threats).
    speed: f32,
    /// Full conservative zone including the growth of a stale contact.
    keepout: f32,
    /// The measured zone: what is known now, without stale growth. Only this
    /// can interrupt a leg or trigger an escape.
    core: f32,
    reach: f32,
    /// Can move (or is unknown): fleeing it needs a real leg, not a token step.
    mobile: bool,
    /// Fast, hitscan or unknown weapons are hard; identified slow shots are soft.
    hard: bool,
    stale: bool,
    age: f32,
    identified: bool,
}

struct Coverage {
    cols: usize,
    rows: usize,
    seen: Vec<u64>,
}
impl Coverage {
    fn new(map: Point2) -> Self {
        let cols = (map.x / COVERAGE_CELL).ceil().max(1.0) as usize;
        let rows = (map.z / COVERAGE_CELL).ceil().max(1.0) as usize;
        Self {
            cols,
            rows,
            seen: vec![0; cols * rows],
        }
    }
    fn center(&self, col: usize, row: usize) -> Point2 {
        Point2::new(
            (col as f32 + 0.5) * COVERAGE_CELL,
            (row as f32 + 0.5) * COVERAGE_CELL,
        )
    }
    fn observe(&mut self, at: Point2, radius: f32, tick: Tick) {
        for row in 0..self.rows {
            for col in 0..self.cols {
                if self.center(col, row).distance(at) <= radius {
                    self.seen[row * self.cols + col] = tick.0 + 1;
                }
            }
        }
    }
    fn cell(&self, p: Point2) -> usize {
        let col = ((p.x / COVERAGE_CELL) as usize).min(self.cols - 1);
        let row = ((p.z / COVERAGE_CELL) as usize).min(self.rows - 1);
        row * self.cols + col
    }
    /// Ticks since the cell was last inside own sight (large when never).
    fn staleness(&self, p: Point2, tick: Tick) -> u64 {
        match self.seen[self.cell(p)] {
            0 => tick.0 + 100_000,
            seen => tick.0.saturating_sub(seen - 1),
        }
    }
    fn fraction(&self, area: Region) -> f32 {
        let mut total = 0;
        let mut seen = 0;
        for row in 0..self.rows {
            for col in 0..self.cols {
                if area.contains(self.center(col, row)) {
                    total += 1;
                    seen += usize::from(self.seen[row * self.cols + col] != 0);
                }
            }
        }
        if total == 0 {
            0.0
        } else {
            seen as f32 / total as f32
        }
    }
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
impl ScoutState {
    fn new(seed: u64, jitter: bool, unit: UnitId, health: f32) -> Self {
        Self {
            mission: None,
            jitter,
            rng: seed ^ unit.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xAC11_0011,
            waypoint: None,
            mode: ScoutMode::Hold,
            hold_commanded: false,
            issued: None,
            until: Tick(0),
            dir: 1.0,
            last_reverse: Tick(0),
            last_health: health,
            wary_until: Tick(0),
            dwell: BTreeMap::new(),
            retired: BTreeMap::new(),
            done: BTreeMap::new(),
            peek: None,
            peek_cooldown: BTreeMap::new(),
        }
    }
    /// Uniform in [0, 1).
    fn unit_random(&mut self) -> f32 {
        (splitmix(&mut self.rng) >> 40) as f32 / (1u64 << 24) as f32
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit_random()
    }
}

fn segment_distance(p: Point2, a: Point2, b: Point2) -> f32 {
    let (dx, dz) = (b.x - a.x, b.z - a.z);
    let len2 = dx * dx + dz * dz;
    if len2 < 1e-6 {
        return p.distance(a);
    }
    let t = (((p.x - a.x) * dx + (p.z - a.z) * dz) / len2).clamp(0.0, 1.0);
    p.distance(Point2::new(a.x + dx * t, a.z + dz * t))
}
fn clearance(p: Point2, threats: &[Threat], hard_only: bool) -> f32 {
    threats
        .iter()
        .filter(|t| !hard_only || t.hard)
        .map(|t| p.distance(t.position) - t.keepout)
        .fold(f32::INFINITY, f32::min)
}
fn core_clearance(p: Point2, threats: &[Threat], hard_only: bool) -> f32 {
    threats
        .iter()
        .filter(|t| !hard_only || t.hard)
        .map(|t| p.distance(t.position) - t.core)
        .fold(f32::INFINITY, f32::min)
}
fn core_route_clearance(a: Point2, b: Point2, threats: &[Threat], hard_only: bool) -> f32 {
    threats
        .iter()
        .filter(|t| !hard_only || t.hard)
        .map(|t| segment_distance(t.position, a, b) - t.core)
        .fold(f32::INFINITY, f32::min)
}
fn route_clearance(a: Point2, b: Point2, threats: &[Threat], hard_only: bool) -> f32 {
    threats
        .iter()
        .filter(|t| !hard_only || t.hard)
        .map(|t| segment_distance(t.position, a, b) - t.keepout)
        .fold(f32::INFINITY, f32::min)
}
fn angle_between(a: Point2, b: Point2) -> f32 {
    let (la, lb) = (a.x.hypot(a.z), b.x.hypot(b.z));
    if la < 1e-3 || lb < 1e-3 {
        return 0.0;
    }
    ((a.x * b.x + a.z * b.z) / (la * lb))
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees()
}

/// Per-decision facts shared by the ladder.
struct Ctx<'a> {
    order: &'a MissionOrder,
    s: &'a ActorSnapshot,
    cadence: u64,
    area: Region,
    own: &'a OwnUnit,
    radius: f32,
    sight: f32,
    sight_known: bool,
    speed: f32,
    heading: Option<Point2>,
    inset: f32,
}
impl Ctx<'_> {
    fn legal(&self, p: Point2) -> bool {
        p.finite()
            && p.x >= self.inset
            && p.z >= self.inset
            && p.x <= self.s.map_size.x - self.inset
            && p.z <= self.s.map_size.z - self.inset
            && self.order.region.contains(Point2::new(p.x, p.z))
            && self.order.region.center.distance(p) <= (self.order.region.radius - 16.0).max(0.0)
    }
    fn turn_degrees(&self, to: Point2) -> f32 {
        self.heading.map_or(0.0, |h| {
            angle_between(
                h,
                Point2::new(to.x - self.own.position.x, to.z - self.own.position.z),
            )
        })
    }
}

#[derive(Default)]
pub struct ScoutController {
    seed: u64,
    units: BTreeMap<UnitId, ScoutState>,
    coverage: Option<Coverage>,
    seen: BTreeMap<UnitId, bool>,
    last_info: Tick,
    jitter_off: bool,
}

impl ScoutController {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            ..Self::default()
        }
    }

    pub fn with_jitter(seed: u64, jitter: ScoutJitter) -> Self {
        Self {
            seed,
            jitter_off: !jitter.is_on(),
            ..Self::default()
        }
    }

    /// Forget a unit's private route state when runtime ownership leaves
    /// reconnaissance; a later assignment starts with a fresh command clock.
    pub fn release(&mut self, unit: UnitId) {
        self.units.remove(&unit);
    }

    pub fn step(
        &mut self,
        order: &MissionOrder,
        s: &ActorSnapshot,
        scouts: &[ScoutAssignmentView],
        cadence: u64,
    ) -> ScoutStepOut {
        let mut out = ScoutStepOut::default();
        self.units
            .retain(|id, _| scouts.iter().any(|scout| scout.unit == *id));
        let coverage = self
            .coverage
            .get_or_insert_with(|| Coverage::new(s.map_size));
        for scout in scouts {
            let Some(own) = s.own(scout.unit).filter(|u| u.active && u.health > 0.0) else {
                continue;
            };
            if let Some(sight) = sight_of(s, own).filter(|sight| *sight > 0.0) {
                coverage.observe(own.position, sight * 0.8, s.tick);
            }
        }
        // Discoveries: contacts or identities new to the scouting controller.
        let mut discovered = vec![];
        let mut identified = vec![];
        for contact in s.current_contacts() {
            let known = self.seen.get(&contact.id).copied();
            if known.is_none() {
                discovered.push(contact.id.0.to_string());
            }
            if contact.identity.is_some() && known != Some(true) {
                identified.push(contact.id.0.to_string());
            }
            if known.is_none() || (contact.identity.is_some() && known != Some(true)) {
                self.last_info = s.tick;
            }
            self.seen.insert(
                contact.id,
                contact.identity.is_some() || known == Some(true),
            );
        }
        if !scouts.is_empty() && (!discovered.is_empty() || !identified.is_empty()) {
            out.events.push(DecisionEvent {
                tier: Tier::Platoon,
                event: "scout_report".into(),
                mission: Some(order.key()),
                unit: None,
                detail:
                    serde_json::json!({"new_contacts": discovered, "newly_identified": identified})
                        .to_string(),
            });
        }
        let seed = self.seed;
        let jitter = !self.jitter_off;
        for scout in scouts {
            let Some(own) = s.own(scout.unit).filter(|u| u.active && u.health > 0.0) else {
                continue;
            };
            let state = self
                .units
                .entry(scout.unit)
                .or_insert_with(|| ScoutState::new(seed, jitter, scout.unit, own.health));
            if state.mission.is_some_and(|mission| mission != order.key()) {
                *state = ScoutState::new(seed, jitter, scout.unit, own.health);
            }
            state.mission = Some(order.key());
            let profile = s.profiles.get(&own.definition);
            let radius = profile.map_or(0.0, |p| p.combat.radius);
            let sight = sight_of(s, own);
            let sight_range = sight.unwrap_or(0.0);
            let area = survey_area(order, scout.area, s, sight_range);
            let ctx = Ctx {
                order,
                s,
                cadence,
                area,
                own,
                radius,
                sight: sight_range,
                sight_known: sight.is_some(),
                speed: own.speed.max(1.0),
                heading: s
                    .own_kinematics
                    .get(&own.id)
                    .map(|k| Point2::new(k.heading.cos(), k.heading.sin())),
                inset: radius.max(8.0) + 16.0,
            };
            let decision = decide(
                &ctx,
                state,
                self.coverage.as_ref().expect("coverage"),
                self.last_info,
            );
            if let Some(decision) = decision {
                let coverage = self.coverage.as_ref().expect("coverage").fraction(area);
                let mut detail = decision.detail;
                detail["coverage"] = serde_json::json!(coverage);
                let issued = decision.destination.is_some() || decision.cancel_order;
                detail["issued"] = serde_json::json!(issued);
                detail["cancel_order"] = serde_json::json!(decision.cancel_order);
                if issued || decision.log_only {
                    out.events.push(DecisionEvent {
                        tier: Tier::Unit,
                        event: "scout_action".into(),
                        mission: Some(order.key()),
                        unit: Some(own.id),
                        detail: detail.to_string(),
                    });
                }
                if let Some(destination) = decision.destination {
                    out.commands.push(ScoutCommandOut {
                        unit: own.id,
                        destination: Some(destination),
                        mode: decision.mode,
                    });
                } else if decision.cancel_order {
                    out.commands.push(ScoutCommandOut {
                        unit: own.id,
                        destination: None,
                        mode: decision.mode,
                    });
                }
            }
        }
        out
    }
}

fn sight_of(s: &ActorSnapshot, own: &OwnUnit) -> Option<f32> {
    s.own_sight_ranges.get(&own.id).copied()
}

/// The surveyed area: explicit job area, then the mission objective region,
/// then the area around the mission target contact, then mission authority.
fn survey_area(order: &MissionOrder, job: Option<Region>, s: &ActorSnapshot, sight: f32) -> Region {
    if let Some(area) = job {
        return area;
    }
    match order.success {
        SuccessCondition::Reach { region }
        | SuccessCondition::SettleFormation { region, .. }
        | SuccessCondition::OccupyUntil { region, .. }
        | SuccessCondition::Attrition { region, .. }
            if region.radius < order.region.radius =>
        {
            return region;
        }
        SuccessCondition::Destroy { target } => {
            if let Some(contact) = s.contacts.iter().find(|c| c.id == target) {
                return Region {
                    center: contact.position,
                    radius: (sight * 1.5).max(120.0),
                };
            }
        }
        _ => {}
    }
    // Otherwise survey around the hostile contacts already known (refresh them,
    // look beside them) rather than the whole authority region.
    let known: Vec<&Contact> = s
        .contacts
        .iter()
        .filter(|c| order.region.contains(c.position) && c.age_seconds <= STALE_FORGET_SECONDS)
        .collect();
    if !known.is_empty() && sight > 0.0 {
        let n = known.len() as f32;
        let center = Point2::new(
            known.iter().map(|c| c.position.x).sum::<f32>() / n,
            known.iter().map(|c| c.position.z).sum::<f32>() / n,
        );
        let spread = known
            .iter()
            .map(|c| c.position.distance(center))
            .fold(0.0, f32::max);
        let radius = spread + sight * 1.5;
        if radius < order.region.radius {
            return Region { center, radius };
        }
    }
    order.region
}

struct Decision {
    destination: Option<Point2>,
    cancel_order: bool,
    mode: ScoutMode,
    detail: serde_json::Value,
    /// Record a held/no-op decision whose reason matters to a replay reader.
    log_only: bool,
}

fn build_threats(ctx: &Ctx, wary: f32) -> Vec<Threat> {
    let s = ctx.s;
    let unknown_reach = s
        .profiles
        .values()
        .map(|p| p.range)
        .fold(ctx.sight, f32::max);
    let unknown_speed = s.profiles.values().map(|p| p.speed).fold(0.0, f32::max);
    let react = REACTION_SECONDS + ctx.cadence as f32 / 30.0;
    let mut threats = vec![];
    for contact in &s.contacts {
        let profile = s.profile_for_contact(contact);
        let (reach, speed, radius, flight, armed) = match profile {
            Some(p) => (
                p.range,
                p.speed,
                p.combat.radius,
                p.combat.shot_flight_seconds,
                p.range > 0.0 && p.damage > 0.0,
            ),
            None => (unknown_reach, unknown_speed, 0.0, 0.0, true),
        };
        if !armed {
            continue;
        }
        let stale = !contact.current();
        if stale && speed > 0.0 && contact.age_seconds > STALE_FORGET_SECONDS {
            continue;
        }
        let margin = (MARGIN_MIN + MARGIN_FRACTION * reach) * wary;
        let growth = speed * react;
        // A stale contact's own reported error already grows with age (the
        // engine reports the reachable displacement); the measured zone ignores
        // it, the conservative zone adds it, bounded by half our own sight.
        let sensor_error = if stale { 0.0 } else { contact.position_error };
        let base = reach + radius + ctx.radius + sensor_error + margin;
        let core = base + growth;
        let uncertainty = if stale {
            let cap = if ctx.sight > 0.0 {
                0.5 * ctx.sight
            } else {
                reach
            };
            contact
                .position_error
                .max(speed * contact.age_seconds)
                .min(cap)
        } else {
            0.0
        };
        threats.push(Threat {
            id: contact.id,
            position: contact.position,
            base,
            speed,
            keepout: core + uncertainty,
            core,
            reach,
            mobile: speed > 0.0,
            hard: profile.is_none() || flight < SLOW_SHOT_SECONDS,
            stale,
            age: contact.age_seconds,
            identified: profile.is_some(),
        });
    }
    threats
}

fn threat_json(ctx: &Ctx, threats: &[Threat]) -> serde_json::Value {
    let mut rows: Vec<_> = threats
        .iter()
        .map(|t| {
            (
                ctx.own.position.distance(t.position),
                serde_json::json!({
                    "id": t.id.0.to_string(), "reach": t.reach, "keepout": t.keepout,
                    "distance": ctx.own.position.distance(t.position),
                    "hard": t.hard, "stale": t.stale, "age": t.age, "identified": t.identified,
                }),
            )
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    serde_json::Value::Array(rows.into_iter().take(6).map(|r| r.1).collect())
}

fn decide(
    ctx: &Ctx,
    st: &mut ScoutState,
    coverage: &Coverage,
    last_info: Tick,
) -> Option<Decision> {
    let now = ctx.s.tick;
    let own = ctx.own;
    let took_damage = own.health + 0.5 < st.last_health;
    st.last_health = own.health;
    if took_damage || own.health / own.max_health.max(1.0) < DAMAGED_FRACTION {
        st.wary_until = Tick(now.0 + WARY_TICKS);
    }
    let wary = if now < st.wary_until {
        WARY_FACTOR
    } else {
        1.0
    };
    let damaged = own.health / own.max_health.max(1.0) < DAMAGED_FRACTION;
    let threats = build_threats(ctx, wary);
    let sensor_unavailable = ctx.sight <= 0.0;
    let invalid_observation_leg = sensor_unavailable
        && (matches!(
            st.mode,
            ScoutMode::Search | ScoutMode::Approach | ScoutMode::Orbit | ScoutMode::Peek
        ) || (matches!(st.mode, ScoutMode::Escape | ScoutMode::Withdraw)
            && threats.is_empty()));
    if sensor_unavailable {
        // A peek state has sensor-specific geometry and cannot be resumed
        // without a known sight range. Keep the waypoint until hold() so it
        // can explicitly cancel the already-issued engine order.
        st.peek = None;
    }
    let peeking = !sensor_unavailable && st.peek.is_some();
    // A bounded peek may deliberately sit inside identified slow-shot envelopes;
    // only hard (fast, hitscan or unknown) envelopes are inviolable then.
    let here = core_clearance(own.position, &threats, peeking);
    let reached = invalid_observation_leg
        || st
            .waypoint
            .is_none_or(|w| own.position.distance(w) <= (ctx.speed * 0.6).max(24.0));
    let expired = now >= st.until;
    let leaving = !invalid_observation_leg
        && matches!(st.mode, ScoutMode::Escape | ScoutMode::Withdraw)
        && st.waypoint.is_some()
        && !reached
        && !expired;
    let waypoint_unsafe = !invalid_observation_leg
        && !leaving
        && st.waypoint.is_some_and(|w| {
            !ctx.legal(w)
                || core_route_clearance(own.position, w, &threats, peeking) < 0.0
                || core_clearance(w, &threats, peeking) < 0.0
        });
    let emergency = took_damage || (here < 0.0 && !leaving) || waypoint_unsafe;
    let since_issue = st.issued.map_or(u64::MAX, |t| now.0.saturating_sub(t.0));
    let throttle = MIN_ISSUE_TICKS.max(2 * ctx.cadence);
    if !emergency && !invalid_observation_leg && st.waypoint.is_some() && !reached && !expired {
        return None; // persistence: the current leg is still valid
    }
    if !emergency && !invalid_observation_leg && since_issue < throttle {
        return None; // command throttling
    }

    let base = |mode: ScoutMode, reason: Option<&str>| {
        serde_json::json!({
            "mode": mode, "fallback": reason, "clearance": here,
            "health_fraction": own.health / own.max_health.max(1.0),
            "wary": wary > 1.0, "took_damage": took_damage,
            "threats": threat_json(ctx, &threats),
            "sight": ctx.sight, "sight_known": ctx.sight_known,
            "position": [own.position.x, own.position.z],
        })
    };

    // 1. Escape.
    if (here < 0.0 && !leaving) || took_damage {
        let reason = if here < 0.0 {
            "inside_known_threat_envelope"
        } else {
            "took_damage"
        };
        st.peek = None;
        return Some(escape(
            ctx,
            st,
            &threats,
            here,
            reason,
            base(ScoutMode::Escape, Some(reason)),
        ));
    }
    if !sensor_unavailable
        && let Some(peek) = st.peek
        && let Some(decision) = continue_peek(ctx, st, peek, &threats, here, &base)
    {
        return decision;
    }
    if sensor_unavailable {
        // Without an own-sight fact the geometry of observation is unknown.
        // Stay outside known threats and do nothing else.
        let reason = if ctx.sight_known {
            "sight_zero"
        } else {
            "sight_unknown"
        };
        return hold(st, &base(ScoutMode::Hold, Some(reason)));
    }

    // 2/3. Observation of the best targets, then search.
    let mut excluded = BTreeSet::new();
    let mut reason: Option<&'static str> = None;
    for _ in 0..3 {
        let Some(target) = pick_target(ctx, st, &threats, &excluded, last_info) else {
            break;
        };
        let r_hi = ctx.sight * SIGHT_FRACTION - target.position_error.min(ctx.sight * 0.25);
        let own_threat = threats.iter().find(|t| t.id == target.id);
        let r_lo = own_threat.map_or(ctx.sight * SIGHT_FRACTION * 0.6, |t| t.keepout);
        let sufficient = r_hi - r_lo >= MIN_BAND;
        if sufficient {
            st.dwell.entry(target.id).or_insert(now);
            if let Some(decision) = orbit(ctx, st, target, r_lo, r_hi, &threats, here, &base) {
                return Some(decision);
            }
            reason = Some("orbit_infeasible");
        } else {
            reason = Some("insufficient_safe_sight");
            if let Some(decision) = begin_peek(ctx, st, target, &threats, damaged, &base) {
                return Some(decision);
            }
        }
        excluded.insert(target.id);
    }
    // 4. Search the survey area, else hold outside every envelope.
    for relaxed in [false, true] {
        if let Some((destination, staleness)) = search(ctx, st, &threats, coverage, relaxed) {
            let reason = if relaxed {
                Some("stale_zone_relaxed")
            } else {
                reason.or(Some("no_observation_target"))
            };
            let mut detail = base(ScoutMode::Search, reason);
            detail["staleness"] = serde_json::json!(staleness);
            return Some(issue(ctx, st, ScoutMode::Search, destination, 150, detail));
        }
    }
    hold(st, &base(ScoutMode::Hold, reason.or(Some("no_safe_move"))))
}

fn hold(st: &mut ScoutState, detail: &serde_json::Value) -> Option<Decision> {
    let cancel_order = st.waypoint.is_some() || !st.hold_commanded;
    let changed = st.mode != ScoutMode::Hold || cancel_order;
    st.mode = ScoutMode::Hold;
    st.waypoint = None;
    st.hold_commanded = true;
    changed.then(|| Decision {
        destination: None,
        cancel_order,
        mode: ScoutMode::Hold,
        detail: detail.clone(),
        log_only: true,
    })
}

fn issue(
    ctx: &Ctx,
    st: &mut ScoutState,
    mode: ScoutMode,
    destination: Point2,
    persist_ticks: u64,
    mut detail: serde_json::Value,
) -> Decision {
    let now = ctx.s.tick;
    st.waypoint = Some(destination);
    st.mode = mode;
    st.hold_commanded = false;
    st.issued = Some(now);
    st.until = Tick(now.0 + persist_ticks);
    detail["mode"] = serde_json::json!(mode);
    detail["waypoint"] = serde_json::json!([destination.x, destination.z]);
    detail["persist_until"] = serde_json::json!(st.until.0);
    detail["direction"] = serde_json::json!(st.dir);
    Decision {
        destination: Some(destination),
        cancel_order: false,
        mode,
        detail,
        log_only: false,
    }
}

fn pick_target<'a>(
    ctx: &'a Ctx,
    st: &mut ScoutState,
    threats: &[Threat],
    excluded: &BTreeSet<UnitId>,
    last_info: Tick,
) -> Option<&'a Contact> {
    let now = ctx.s.tick;
    st.done.retain(|_, until| *until > now);
    // Never orbit a target forever: no new information within the budget retires it.
    let spent: Vec<UnitId> = st
        .dwell
        .iter()
        .filter(|(_, since)| now.0.saturating_sub(since.0.max(last_info.0)) > DWELL_BUDGET_TICKS)
        .map(|(id, _)| *id)
        .collect();
    for id in spent {
        st.dwell.remove(&id);
        // Each retirement of the same contact doubles its rest period, so a
        // harmless contact is revisited ever less often.
        let times = st.retired.entry(id).or_insert(0);
        let rest = DONE_TICKS << (*times).min(3);
        *times += 1;
        st.done.insert(id, Tick(now.0 + rest));
    }
    let mut best: Option<(f32, &Contact)> = None;
    for contact in &ctx.s.contacts {
        let stale = !contact.current();
        let known_threat = threats.iter().any(|t| t.id == contact.id);
        if excluded.contains(&contact.id)
            || st.done.contains_key(&contact.id)
            || (stale && contact.age_seconds > STALE_FORGET_SECONDS && !known_threat)
            || !ctx.order.region.contains(contact.position)
        {
            continue;
        }
        let mut score = if contact.identity.is_none() { 2.0 } else { 0.6 };
        if stale {
            score += (contact.age_seconds / 20.0).min(1.0);
        }
        if ctx.area.contains(contact.position) {
            score += 0.5;
        }
        score -= ctx.own.position.distance(contact.position) / (4.0 * ctx.sight.max(1.0));
        if best.is_none_or(|(b, c)| score > b || (score == b && contact.id < c.id)) {
            best = Some((score, contact));
        }
    }
    best.map(|(_, c)| c)
}

#[allow(clippy::too_many_arguments)]
fn orbit(
    ctx: &Ctx,
    st: &mut ScoutState,
    target: &Contact,
    r_lo: f32,
    r_hi: f32,
    threats: &[Threat],
    here: f32,
    base: &dyn Fn(ScoutMode, Option<&str>) -> serde_json::Value,
) -> Option<Decision> {
    let now = ctx.s.tick;
    let pos = ctx.own.position;
    let bearing = (pos.z - target.position.z).atan2(pos.x - target.position.x);
    let current_r = pos.distance(target.position);
    let varied = st.jitter;
    let persist = if varied {
        st.range(LEG_TICKS.0 as f32, LEG_TICKS.1 as f32) as u64
    } else {
        (LEG_TICKS.0 + LEG_TICKS.1) / 2
    };
    let can_reverse = now.0.saturating_sub(st.last_reverse.0) >= REVERSE_DWELL_TICKS;
    let reverse_roll = if varied { st.unit_random() } else { 1.0 };
    let mut best: Option<(f32, Point2, f32, bool)> = None;
    for attempt in 0..6 {
        // Direction: keep unless a bounded, rare dwell-gated reversal or a failed leg.
        let flip = attempt % 2 == 1 || (attempt == 0 && can_reverse && reverse_roll < 0.15);
        let dir = if flip { -st.dir } else { st.dir };
        // Outer half of the usable band, escalating to the sight edge on retries.
        let u = if varied { st.unit_random() } else { 0.5 };
        let r =
            (r_hi - (r_hi - r_lo) * 0.5 * u * (1.0 - attempt as f32 / 6.0)).clamp(r_lo + 2.0, r_hi);
        let leg =
            ctx.speed * persist as f32 / 30.0 * if varied { st.range(0.7, 1.0) } else { 0.85 };
        let step = (leg / r).clamp(0.2, 1.0);
        // Far from the ring: head for the near side of it first (approach).
        let approaching = (current_r - r).abs() > leg;
        let theta = bearing + if approaching { dir * 0.15 } else { dir * step };
        let candidate = Point2::new(
            target.position.x + r * theta.cos(),
            target.position.z + r * theta.sin(),
        );
        if !ctx.legal(candidate)
            || clearance(candidate, threats, false) < 0.0
            || route_clearance(pos, candidate, threats, false) < 0.0
            || pos.distance(candidate) < 48.0_f32.max(ctx.speed * 0.4)
        {
            continue;
        }
        let turn = ctx.turn_degrees(candidate);
        let penalty = if turn > MAX_TURN_DEGREES { turn } else { 0.0 };
        let score = -penalty - (attempt as f32) * 0.01;
        if best.is_none_or(|(b, ..)| score > b) {
            best = Some((score, candidate, dir, approaching));
        }
        if penalty == 0.0 {
            break;
        }
    }
    let (score, candidate, dir, approaching) = best?;
    if dir != st.dir {
        st.dir = dir;
        st.last_reverse = now;
    }
    let mode = if approaching {
        ScoutMode::Approach
    } else {
        ScoutMode::Orbit
    };
    let mut detail = base(
        mode,
        if score < 0.0 {
            Some("turn_cost_accepted")
        } else {
            None
        },
    );
    detail["contact"] = serde_json::json!(target.id.0.to_string());
    detail["ring"] = serde_json::json!([r_lo, r_hi]);
    detail["radius"] = serde_json::json!(candidate.distance(target.position));
    let _ = here;
    Some(issue(ctx, st, mode, candidate, persist, detail))
}

fn begin_peek(
    ctx: &Ctx,
    st: &mut ScoutState,
    target: &Contact,
    threats: &[Threat],
    damaged: bool,
    base: &dyn Fn(ScoutMode, Option<&str>) -> serde_json::Value,
) -> Option<Decision> {
    let now = ctx.s.tick;
    let pos = ctx.own.position;
    if damaged || ctx.s.tick < st.peek_cooldown.get(&target.id).copied().unwrap_or(Tick(0)) {
        return None;
    }
    let point = peek_point(ctx, target)?;
    // A peek may only enter envelopes of identified slow-shot threats.
    if clearance(point, threats, true) < 0.0 || route_clearance(pos, point, threats, true) < 0.0 {
        return None;
    }
    st.peek = Some(Peek {
        contact: target.id,
        stage: PeekStage::Approach,
        started: now,
        stage_since: now,
    });
    st.dwell.entry(target.id).or_insert(now);
    let mut detail = base(ScoutMode::Peek, Some("insufficient_safe_sight"));
    detail["contact"] = serde_json::json!(target.id.0.to_string());
    detail["peek_stage"] = serde_json::json!("approach");
    let travel = (pos.distance(point) / (ctx.speed / 30.0)) as u64 + 30;
    Some(issue(ctx, st, ScoutMode::Peek, point, travel, detail))
}

fn peek_point(ctx: &Ctx, target: &Contact) -> Option<Point2> {
    let pos = ctx.own.position;
    let r = (ctx.sight * SIGHT_FRACTION - target.position_error.min(ctx.sight * 0.25)).max(8.0);
    let from = if pos.distance(target.position) < 1.0 {
        Point2::new(target.position.x + 1.0, target.position.z)
    } else {
        pos
    };
    let point = target.position.toward(from, r);
    ctx.legal(point).then_some(point)
}

/// `Some(None)` means "no decision this tick"; `None` means the peek ended.
fn continue_peek(
    ctx: &Ctx,
    st: &mut ScoutState,
    peek: Peek,
    threats: &[Threat],
    here: f32,
    base: &dyn Fn(ScoutMode, Option<&str>) -> serde_json::Value,
) -> Option<Option<Decision>> {
    let now = ctx.s.tick;
    let pos = ctx.own.position;
    let Some(target) = ctx.s.contacts.iter().find(|c| c.id == peek.contact) else {
        st.peek = None;
        st.peek_cooldown
            .insert(peek.contact, Tick(now.0 + PEEK_COOLDOWN_TICKS));
        return None;
    };
    let overdue = now.0.saturating_sub(peek.started.0) > PEEK_MAX_TICKS;
    let seeing = target.current() && pos.distance(target.position) <= ctx.sight * 0.97;
    let mut stage = peek.stage;
    let mut since = peek.stage_since;
    if stage == PeekStage::Approach && seeing {
        stage = PeekStage::Dwell;
        since = now;
    }
    let dwell_done = stage == PeekStage::Dwell && now.0.saturating_sub(since.0) >= PEEK_DWELL_TICKS;
    if overdue || dwell_done {
        // Withdraw: leave every envelope, then enter cooldown.
        st.peek = None;
        st.peek_cooldown
            .insert(peek.contact, Tick(now.0 + PEEK_COOLDOWN_TICKS));
        let reason = if overdue {
            "peek_overdue"
        } else {
            "peek_complete"
        };
        let mut detail = base(ScoutMode::Withdraw, Some(reason));
        detail["contact"] = serde_json::json!(target.id.0.to_string());
        return Some(Some(escape_with(
            ctx,
            st,
            threats,
            here,
            ScoutMode::Withdraw,
            detail,
        )));
    }
    st.peek = Some(Peek {
        stage,
        stage_since: since,
        ..peek
    });
    if stage == PeekStage::Dwell {
        // Short lateral hop at sight range so the scout never sits still.
        if st.waypoint.is_some() && now < st.until && pos.distance(st.waypoint.unwrap()) > 24.0 {
            return Some(None);
        }
        let bearing = (pos.z - target.position.z).atan2(pos.x - target.position.x);
        let r = pos
            .distance(target.position)
            .min(ctx.sight * SIGHT_FRACTION);
        let theta = bearing + st.dir * 0.3;
        let hop = Point2::new(
            target.position.x + r * theta.cos(),
            target.position.z + r * theta.sin(),
        );
        if ctx.legal(hop) && route_clearance(pos, hop, threats, true) >= 0.0 {
            let mut detail = base(ScoutMode::Peek, None);
            detail["contact"] = serde_json::json!(target.id.0.to_string());
            detail["peek_stage"] = serde_json::json!("dwell");
            return Some(Some(issue(
                ctx,
                st,
                ScoutMode::Peek,
                hop,
                PEEK_DWELL_TICKS,
                detail,
            )));
        }
    }
    Some(None)
}

fn escape(
    ctx: &Ctx,
    st: &mut ScoutState,
    threats: &[Threat],
    here: f32,
    reason: &str,
    detail: serde_json::Value,
) -> Decision {
    let mut detail = detail;
    detail["fallback"] = serde_json::json!(reason);
    escape_with(ctx, st, threats, here, ScoutMode::Escape, detail)
}

/// Fraction of eight compass probes (one leg long) that stay legal: how much
/// room remains around a point. Used to avoid fleeing into a dead end.
fn openness(ctx: &Ctx, p: Point2, leg: f32) -> f32 {
    (0..8)
        .filter(|k| {
            let a = *k as f32 * std::f32::consts::FRAC_PI_4;
            ctx.legal(Point2::new(p.x + a.cos() * leg, p.z + a.sin() * leg))
        })
        .count() as f32
        / 8.0
}

fn escape_with(
    ctx: &Ctx,
    st: &mut ScoutState,
    threats: &[Threat],
    here: f32,
    mode: ScoutMode,
    mut detail: serde_json::Value,
) -> Decision {
    let pos = ctx.own.position;
    let leg = ctx.speed * 2.0;
    let phase = st.unit_random() * std::f32::consts::TAU;
    let rally = ctx.order.rally;
    // Against a mobile threat prefer the longer leg; a static one only needs the way out.
    let stride = if threats.iter().any(|t| t.mobile) {
        0.1
    } else {
        -0.2
    };
    // (score, point, end clearance, reaches clear ground)
    let mut best_exit: Option<(f32, Point2, f32)> = None;
    let mut best_open: Option<(f32, Point2, f32)> = None;
    let mut best_break: Option<(f32, Point2, f32)> = None;
    for k in 0..16 {
        let angle = phase + k as f32 * std::f32::consts::TAU / 16.0;
        for factor in [0.5_f32, 1.0, 2.0] {
            let p = Point2::new(
                pos.x + angle.cos() * leg * factor,
                pos.z + angle.sin() * leg * factor,
            );
            if !ctx.legal(p) || pos.distance(p) < ctx.speed * 0.8 {
                continue;
            }
            let end = clearance(p, threats, false).min(2.0 * leg);
            let path = route_clearance(pos, p, threats, false).min(0.0);
            let turn = ctx.turn_degrees(p) * 0.01;
            let room = openness(ctx, p, leg);
            // Length of the route spent inside an envelope: leave it fastest.
            // A threat that keeps closing at its top speed while we run is
            // allowed for: sample the route against base + speed * elapsed time.
            let exposure = (1..=12)
                .filter(|i| {
                    let f = *i as f32 / 12.0;
                    let q = Point2::new(pos.x + (p.x - pos.x) * f, pos.z + (p.z - pos.z) * f);
                    let seconds = pos.distance(q) / ctx.speed;
                    threats
                        .iter()
                        .any(|t| q.distance(t.position) < t.base + t.speed * seconds)
                })
                .count() as f32
                / 12.0
                * pos.distance(p);
            let arrival = pos.distance(p) / ctx.speed;
            let safe_on_arrival = threats
                .iter()
                .all(|t| p.distance(t.position) >= t.base + t.speed * arrival);
            let tie = 0.001 * p.distance(rally);
            let consider = |slot: &mut Option<(f32, Point2, f32)>, score: f32| {
                if slot.is_none_or(|(b, ..)| score > b) {
                    *slot = Some((score, p, end));
                }
            };
            // 1. Reach clear ground by the route with least exposure.
            if end >= ESCAPE_EXIT_CLEARANCE && safe_on_arrival {
                consider(
                    &mut best_exit,
                    1000.0 - 2.0 * exposure + stride * pos.distance(p) + 0.2 * leg * room
                        - turn
                        - tie,
                );
            }
            // 2. Gain clearance without fleeing into a dead end.
            if end > here + 1.0 {
                consider(&mut best_open, end + path + 0.5 * leg * room - turn - tie);
            }
            // 3. Cornered: break out along the route that keeps the most room
            //    from the nearest threat, rather than waiting to be caught.
            if pos.distance(p) >= 48.0 {
                consider(&mut best_break, 2.0 * path + end + leg * room - turn - tie);
            }
        }
    }
    detail["threats_considered"] = serde_json::json!(threats.len());
    let blind = threats.is_empty();
    let choice = if blind {
        // Unexplained damage: no source to flee, so break the straight line
        // with a full, open leg rather than a token step.
        let mut best: Option<(f32, Point2, f32)> = None;
        for k in 0..8 {
            let angle = phase + k as f32 * std::f32::consts::FRAC_PI_4;
            let p = Point2::new(pos.x + angle.cos() * leg, pos.z + angle.sin() * leg);
            if ctx.legal(p) {
                let score = openness(ctx, p, leg) - ctx.turn_degrees(p) * 0.001;
                if best.is_none_or(|(b, ..)| score > b) {
                    best = Some((score, p, f32::INFINITY));
                }
            }
        }
        best
    } else {
        best_exit.or(best_open).or_else(|| {
            detail["fallback"] = serde_json::json!("cornered_breakout");
            best_break
        })
    };
    match choice {
        Some((_, p, end)) => {
            if !blind && end < 0.0 && detail["fallback"] != "cornered_breakout" {
                detail["fallback"] = serde_json::json!("cornered_best_effort");
            }
            st.last_reverse = ctx.s.tick;
            let travel = (pos.distance(p) / (ctx.speed / 30.0)) as u64 + 20;
            issue(ctx, st, mode, p, travel, detail)
        }
        None => {
            let _ = here;
            detail["fallback"] = serde_json::json!("cornered_no_legal_move");
            st.mode = mode;
            Decision {
                destination: None,
                cancel_order: false,
                mode,
                detail,
                log_only: true,
            }
        }
    }
}

fn search(
    ctx: &Ctx,
    st: &mut ScoutState,
    threats: &[Threat],
    coverage: &Coverage,
    relaxed: bool,
) -> Option<(Point2, f32)> {
    let pos = ctx.own.position;
    let now = ctx.s.tick;
    let leg = ctx.speed * 4.0;
    let mut best: Option<(f32, Point2, u64)> = None;
    for k in 0..12 {
        let candidate = if k < 8 {
            let angle = st.range(0.0, std::f32::consts::TAU);
            let distance = st.range(0.5, 1.0) * leg;
            Point2::new(
                pos.x + angle.cos() * distance,
                pos.z + angle.sin() * distance,
            )
        } else {
            let angle = st.range(0.0, std::f32::consts::TAU);
            let radius = st.unit_random().sqrt() * ctx.area.radius;
            let far = Point2::new(
                ctx.area.center.x + angle.cos() * radius,
                ctx.area.center.z + angle.sin() * radius,
            );
            // Unseen ground is entered in bounded legs, never one long blind run.
            pos.toward(far, pos.distance(far).min(leg))
        };
        if !ctx.legal(candidate)
            || candidate.distance(pos) < 64.0
            || (if relaxed {
                core_clearance(candidate, threats, false)
            } else {
                clearance(candidate, threats, false)
            }) < CANDIDATE_SLACK
            || (if relaxed {
                core_route_clearance(pos, candidate, threats, false)
            } else {
                route_clearance(pos, candidate, threats, false)
            }) < CANDIDATE_SLACK
        {
            continue;
        }
        let stale = coverage.staleness(candidate, now);
        let inside = if ctx.area.contains(candidate) {
            3.0
        } else {
            0.0
        };
        let score = stale.min(20_000) as f32 / 20_000.0 + inside
            - candidate.distance(pos) * 0.0004
            - ctx.turn_degrees(candidate) * 0.002;
        if best.is_none_or(|(b, ..)| score > b) {
            best = Some((score, candidate, stale));
        }
    }
    best.map(|(_, p, stale)| (p, stale as f32))
}

#[cfg(test)]
mod focused_state_tests {
    use super::*;

    fn fixture_order(revision: u32) -> MissionOrder {
        MissionOrder::new(
            crate::MissionId(70),
            revision,
            MissionKind::Raid,
            Tick(0),
            Tick(1000),
            Region {
                center: Point2::new(500.0, 500.0),
                radius: 650.0,
            },
        )
    }

    fn fixture_snapshot(tick: u64, position: Point2, sight: Option<f32>) -> ActorSnapshot {
        let mut snapshot = ActorSnapshot::empty(0, Tick(tick), Point2::new(1000.0, 1000.0));
        snapshot.units.push(OwnUnit {
            id: UnitId(9),
            definition: "scout".into(),
            position,
            health: 60.0,
            max_health: 60.0,
            active: true,
            role: UnitRole::Combat,
            range: 100.0,
            speed: 132.0,
        });
        snapshot.profiles.insert(
            "scout".into(),
            UnitProfile {
                name: "scout".into(),
                health: 60.0,
                cost: ResourceAmount::default(),
                build_time: 1.0,
                build_power: 0.0,
                speed: 132.0,
                range: 100.0,
                damage: 0.0,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile::default(),
            },
        );
        if let Some(sight) = sight {
            snapshot.own_sight_ranges.insert(UnitId(9), sight);
        }
        snapshot
    }

    #[test]
    fn invalid_approach_is_cancelled_even_inside_issue_throttle() {
        let order = fixture_order(1);
        let snapshot = fixture_snapshot(10, Point2::new(400.0, 400.0), None);
        let own = &snapshot.units[0];
        let ctx = Ctx {
            order: &order,
            s: &snapshot,
            cadence: 3,
            area: order.region,
            own,
            radius: 8.0,
            sight: 0.0,
            sight_known: false,
            speed: 132.0,
            heading: None,
            inset: 24.0,
        };
        let mut state = ScoutState::new(1, false, own.id, own.health);
        state.mission = Some(order.key());
        state.mode = ScoutMode::Approach;
        state.waypoint = Some(Point2::new(600.0, 600.0));
        state.issued = Some(Tick(9));
        state.until = Tick(500);
        let decision = decide(&ctx, &mut state, &Coverage::new(snapshot.map_size), Tick(0))
            .expect("invalid approach must exit persistence");
        assert_eq!(decision.mode, ScoutMode::Hold);
        assert!(decision.destination.is_none());
        assert!(decision.cancel_order);
        assert_eq!(state.waypoint, None);
    }

    #[test]
    fn a_fresh_hold_cancels_once_even_without_a_private_waypoint() {
        let order = fixture_order(1);
        let snapshot = fixture_snapshot(10, Point2::new(400.0, 400.0), None);
        let own = &snapshot.units[0];
        let ctx = Ctx {
            order: &order,
            s: &snapshot,
            cadence: 3,
            area: order.region,
            own,
            radius: 8.0,
            sight: 0.0,
            sight_known: false,
            speed: 132.0,
            heading: None,
            inset: 24.0,
        };
        let mut state = ScoutState::new(1, false, own.id, own.health);
        let coverage = Coverage::new(snapshot.map_size);
        let first = decide(&ctx, &mut state, &coverage, Tick(0)).unwrap();
        assert_eq!(first.mode, ScoutMode::Hold);
        assert!(first.cancel_order);
        assert!(first.destination.is_none());
        assert!(
            decide(&ctx, &mut state, &coverage, Tick(0)).is_none(),
            "an unchanged Hold should not repeatedly cancel"
        );
    }

    #[test]
    fn missing_sight_does_not_mark_new_coverage() {
        let mut controller = ScoutController::new(3);
        let order = fixture_order(1);
        let mut first = fixture_snapshot(0, Point2::new(120.0, 120.0), Some(100.0));
        let scouts = [ScoutAssignmentView {
            unit: UnitId(9),
            area: None,
        }];
        controller.step(&order, &first, &scouts, 3);
        let coverage = controller.coverage.as_ref().unwrap();
        assert!(coverage.seen.iter().any(|seen| *seen != 0));

        first.tick = Tick(1);
        first.units[0].position = Point2::new(880.0, 880.0);
        first.own_sight_ranges.clear();
        controller.step(&order, &first, &scouts, 3);
        let coverage = controller.coverage.as_ref().unwrap();
        assert_eq!(coverage.seen[coverage.cell(first.units[0].position)], 0);
    }

    #[test]
    fn mission_revision_restarts_old_waypoint_persistence() {
        let mut controller = ScoutController::new(3);
        let first_order = fixture_order(1);
        let mut snapshot = fixture_snapshot(0, Point2::new(400.0, 400.0), Some(100.0));
        let scouts = [ScoutAssignmentView {
            unit: UnitId(9),
            area: None,
        }];
        let first = controller.step(&first_order, &snapshot, &scouts, 3);
        assert!(!first.commands.is_empty());

        snapshot.tick = Tick(1);
        let revised = fixture_order(2);
        let next = controller.step(&revised, &snapshot, &scouts, 3);
        assert!(
            !next.commands.is_empty(),
            "a new parent revision must not inherit the previous mission's waypoint/throttle"
        );
    }
}
