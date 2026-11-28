//! Deterministic complete-plan planner for platoons (ACH-501).
//!
//! A platoon owns two or more persistent squads. Instead of giving every squad
//! the same job, the planner picks ONE complete plan for the whole platoon and
//! gives each squad its own role, anchor and formation-mode request inside it:
//!
//! - `Direct`: concentrated attack. One `Spearhead` squad takes the objective;
//!   `Support` squads trail it (stage `Approach`, hold mode), then join
//!   (stage `Commit`, charge mode).
//! - `Screen`: cover an asset or sector. A `Screen` squad takes the threat
//!   side, `CoverLeft`/`CoverRight` squads cover its flanks. Stage `Screen`
//!   holds, stage `Engaged` lets the front squad fight.
//! - `Pincer`: flank, stage, then commit. `FlankLeft`/`FlankRight` squads
//!   stage on opposite sides of the objective (stage `Staging`, hold mode),
//!   a `Fix` squad holds the front; all then charge (stage `Commit`).
//! - `Regroup`: assemble at the rally (or on the protected asset). Stage
//!   `Assemble`, then `Assembled`; `Withdraw`/`Expired` are lifecycle stages.
//!
//! Output is only data for the five frozen formation executors: a
//! `SquadAssignment` plus a requested `FormationMode` per squad. Nothing here
//! moves a unit. The planner never reads neural state.
//!
//! # Rule
//!
//! Plan selection (`requested == None` is the heuristic, `Some(kind)` a fixed
//! complete-plan choice):
//!
//! 1. Lifecycle always wins and ignores the hold time: a WITHDRAW order or an
//!    order past `min(deadline, expires)` forces `Regroup` (stage `Withdraw` /
//!    `Expired`); a lost protected asset forces `Regroup` (stage `Assemble`).
//! 2. A new `MissionKey` resets every piece of planner state (plan, stage,
//!    slots, anchors, focus, peak health). Nothing carries over.
//! 3. Otherwise a chosen plan is kept for at least `MIN_PLAN_TICKS` (60). A
//!    different request or heuristic result inside that window is reported as
//!    `pending` and takes effect on the first update after the window.
//! 4. Heuristic: protecting an asset -> `Screen`, or `Direct` against an
//!    intruder that is inside the asset leash, fully identified, and at most
//!    half our health while we have at least two squads. Hold and Delay ->
//!    `Screen`. Raid -> `Pincer` when at least two squads exist and the target
//!    is a CURRENT, IDENTIFIED contact with position error <= 48, else
//!    `Direct`. Hold/Raid/Delay -> `Regroup` while the force is weak (live
//!    health under 35% of its peak, until it is back over 50%), a current
//!    contact exists, and the order permits `EmergencyRetreat`.
//!
//! Information handling: only `Visibility::LineOfSight/Radar/Sonar` contacts
//! are live. Ghost and remembered contacts never become targets, objectives or
//! threats. A previously observed, identified stationary factory can supply a
//! search waypoint while hidden; it never supplies a live firing target or
//! destruction evidence. Other hidden targets use the goal region. A current
//! contact with no identity is a legal position but its strength and range are
//! never guessed: it blocks `Pincer`, `Kite`/`Charge` decisions based on its
//! range, and the Defend counter-attack rule.
//!
//! Hold guards (ACH-1164): `order.region` is movement authority and may be far
//! wider than the `OccupyUntil` site a Hold occupies. A Hold with a narrower
//! site only takes tactical focus on contacts inside the site widened by the
//! squad's own weapon leash, keeps its screen anchors there, and holds rather
//! than closing on a contact while its engaged stage dwells with nothing local.
//! Raid, Delay and protected-asset missions keep their previous scope.
//!
//! Stability: anchors are held until the stage or plan changes, or any squad's
//! freshly computed anchor is more than `REANCHOR_DISTANCE` from the held one,
//! in which case all anchors of the platoon move together. Roles ("slots") are
//! per squad id, assigned once per plan (strongest squad first) and reserved
//! for squads that lose all their units.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A chosen plan is kept at least this many ticks (unless lifecycle wins).
pub const MIN_PLAN_TICKS: u64 = 60;
/// A stage that can flap (screen engagement) is kept at least this long.
pub const STAGE_DWELL_TICKS: u64 = 30;
/// Approach/staging gives up waiting and commits after this many ticks.
pub const STAGING_TIMEOUT_TICKS: u64 = 240;
/// Commit regardless of staging when this close to the deadline.
pub const URGENT_TICKS: u64 = 150;
/// Held anchors move only when a fresh anchor is farther than this.
pub const REANCHOR_DISTANCE: f32 = 48.0;
/// A squad counts as in place when its centroid is this close to its anchor.
pub const ARRIVED_DISTANCE: f32 = 80.0;
/// Health fraction (live over peak) that starts / ends a weak-force regroup.
pub const WEAK_ENTER: f32 = 0.35;
pub const WEAK_EXIT: f32 = 0.50;
/// Anchors stay this far inside the region edge (executor slot offsets and
/// its own 32 unit guard band need the room).
const ANCHOR_MARGIN: f32 = 64.0;
const RANGE_MARGIN: f32 = 1.15;
/// Position error above which a contact is too blurry to flank.
const MAX_FLANK_ERROR: f32 = 48.0;
const MIN_LEASH: f32 = 90.0;
/// ACH-1034 gated readiness: longest a non-front squad is staged at standoff
/// (45 s at 30 ticks/s, the approach pacer's maximum hold).
pub const GATED_HOLD_CAP_TICKS: u64 = 1350;
/// Distance beyond a known armed contact's weapon range that counts as exposed.
const GATED_EXPOSURE_MARGIN: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatoonPlanKind {
    Direct,
    Screen,
    Pincer,
    Regroup,
}
impl PlatoonPlanKind {
    /// Stable action order shared with checkpoints and the policy schema.
    pub const ALL: [Self; 4] = [Self::Direct, Self::Screen, Self::Pincer, Self::Regroup];
    fn initial_stage(self) -> PlanStage {
        match self {
            Self::Direct => PlanStage::Approach,
            Self::Screen => PlanStage::Screen,
            Self::Pincer => PlanStage::Staging,
            Self::Regroup => PlanStage::Assemble,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStage {
    Approach,
    Staging,
    Commit,
    Screen,
    Engaged,
    Assemble,
    Assembled,
    Withdraw,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SquadRole {
    Spearhead,
    Support,
    FlankLeft,
    FlankRight,
    Fix,
    Screen,
    CoverLeft,
    CoverRight,
    Assemble,
    Withdraw,
}

/// What the squad's `assignment.target` is, in terms of legal knowledge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanTargetState {
    /// No target id is carried.
    None,
    /// The target is the own protected asset.
    ProtectedAsset,
    /// A current, identified contact.
    Live,
    /// A current contact whose identity is unknown (radar blip).
    LiveUnidentified,
    /// Ordered target that is not currently sensed (remembered, ghost, absent).
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquadPlanReport {
    pub squad: SquadId,
    pub role: SquadRole,
    pub anchor: Point2,
    pub target: Option<UnitId>,
    pub target_state: PlanTargetState,
    pub mode: FormationMode,
    pub units: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlatoonPlanReport {
    pub mission: MissionKey,
    pub plan: PlatoonPlanKind,
    pub stage: PlanStage,
    /// Tick the current plan was adopted.
    pub started: Tick,
    /// Tick the current stage was entered.
    pub stage_started: Tick,
    pub requested: Option<PlatoonPlanKind>,
    /// A different plan wanted but held back by the minimum plan time.
    pub pending: Option<PlatoonPlanKind>,
    pub squads: Vec<SquadPlanReport>,
    pub rationale: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SquadDirective {
    pub assignment: SquadAssignment,
    pub role: SquadRole,
    pub mode: FormationMode,
    /// Formation preference is delegated during authorized local combat.
    pub selector_allowed: bool,
    /// Movement and contact authority for a defensive formation choice.
    pub(crate) selector_region: Option<Region>,
}

pub(crate) fn is_formation_threat(snapshot: &ActorSnapshot, contact: &Contact) -> bool {
    contact.position_error <= MAX_FLANK_ERROR
        && snapshot.profile_for_contact(contact).is_some_and(|profile| {
            profile.role == UnitRole::Combat && profile.range > 0.0 && profile.damage > 0.0
        })
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlatoonPlanOutput {
    /// One per squad that has at least one live unit, ascending `SquadId`.
    pub directives: Vec<SquadDirective>,
    pub report: PlatoonPlanReport,
    /// The plan, stage or mission changed during this update.
    pub changed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PlatoonPlanner {
    mission: Option<MissionKey>,
    plan: Option<PlatoonPlanKind>,
    stage: Option<PlanStage>,
    plan_started: Tick,
    stage_started: Tick,
    /// Role slot per squad. Reserved for squads that lose every unit.
    slots: BTreeMap<SquadId, usize>,
    anchors: BTreeMap<SquadId, Point2>,
    focus: Option<UnitId>,
    /// Shared tactical focus; the ordered strategic target remains unchanged.
    engagement: Option<UnitId>,
    /// Last position actually observed for this mission's stationary factory.
    /// Used for search navigation only, never inferred live target knowledge.
    ordered_search: Option<Point2>,
    peak_health: f32,
    weak: bool,
    readiness: EngagementReadiness,
    /// Tick the readiness gate first staged a non-front squad this plan.
    gate_since: Option<Tick>,
    /// The gate released (front in place, urgent, or hold cap): never re-staged.
    gate_open: bool,
    /// The gate is currently staging non-front squads (set by `update_gate`).
    gate_staging: bool,
    /// Peak total health of armed current contacts seen this plan: the legally
    /// observed defense a non-front squad would otherwise walk into.
    defense_seen: f32,
    /// Squads released individually because a member was already exposed.
    gate_released: BTreeSet<SquadId>,
}

type Dir = (f32, f32);

fn unit_dir(from: Point2, to: Point2) -> Option<Dir> {
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let d = dx.hypot(dz);
    (d.is_finite() && d > 0.001).then(|| (dx / d, dz / d))
}
fn perp(d: Dir) -> Dir {
    (-d.1, d.0)
}
fn along(p: Point2, d: Dir, distance: f32) -> Point2 {
    Point2::new(p.x + d.0 * distance, p.z + d.1 * distance)
}
/// 0, +48, -48, +96, -96 ... for ordinals 0, 1, 2, 3, 4 ...
fn lateral(ordinal: usize) -> f32 {
    let step = ordinal.div_ceil(2) as f32 * 48.0;
    if ordinal % 2 == 1 { step } else { -step + 0.0 }
}
/// How close the lead squad must be to the objective for Direct to commit.
fn commit_distance(g: &Geometry) -> f32 {
    (1.5 * g.reach).max(120.0)
}
fn role_at(plan: PlatoonPlanKind, slot: usize) -> (SquadRole, usize) {
    match plan {
        PlatoonPlanKind::Direct if slot == 0 => (SquadRole::Spearhead, 0),
        PlatoonPlanKind::Direct => (SquadRole::Support, slot - 1),
        PlatoonPlanKind::Screen if slot == 0 => (SquadRole::Screen, 0),
        PlatoonPlanKind::Screen => {
            let j = slot - 1;
            let role = if j.is_multiple_of(2) {
                SquadRole::CoverLeft
            } else {
                SquadRole::CoverRight
            };
            (role, j / 2)
        }
        PlatoonPlanKind::Pincer => {
            let role = [SquadRole::FlankLeft, SquadRole::FlankRight, SquadRole::Fix][slot % 3];
            (role, slot / 3)
        }
        PlatoonPlanKind::Regroup => (SquadRole::Assemble, slot),
    }
}

struct SquadFacts {
    id: SquadId,
    units: Vec<UnitId>,
    centroid: Point2,
    strength: f32,
    shortest: f32,
    longest: f32,
    /// Slowest positive member speed; 0 when no member reports one.
    speed: f32,
}

/// Everything the planner may legally know this tick, derived from the
/// snapshot, the order and the squad membership.
struct Facts<'a> {
    now: Tick,
    order: &'a MissionOrder,
    snapshot: &'a ActorSnapshot,
    squads: Vec<SquadFacts>,
    total_health: f32,
    reach: f32,
    asset: Option<&'a OwnUnit>,
    asset_lost: bool,
    /// Current (line of sight / radar / sonar) contacts only.
    contacts: Vec<&'a Contact>,
}
impl<'a> Facts<'a> {
    fn new(
        order: &'a MissionOrder,
        snapshot: &'a ActorSnapshot,
        members: &BTreeMap<SquadId, Vec<UnitId>>,
    ) -> Self {
        let mut claimed = BTreeSet::new();
        let mut squads = vec![];
        let mut total_health = 0.0;
        for (&id, listed) in members {
            let mut units: Vec<&OwnUnit> = listed
                .iter()
                .filter_map(|unit| snapshot.own(*unit))
                .filter(|u| u.active && u.health > 0.0 && u.position.finite())
                .filter(|u| claimed.insert(u.id))
                .collect();
            if units.is_empty() {
                continue;
            }
            units.sort_by_key(|u| u.id);
            let n = units.len() as f32;
            let combat = || units.iter().filter(|u| u.role == UnitRole::Combat);
            total_health += units.iter().map(|u| u.health).sum::<f32>();
            squads.push(SquadFacts {
                id,
                units: units.iter().map(|u| u.id).collect(),
                centroid: Point2::new(
                    units.iter().map(|u| u.position.x).sum::<f32>() / n,
                    units.iter().map(|u| u.position.z).sum::<f32>() / n,
                ),
                strength: combat().map(|u| u.health).sum(),
                shortest: combat().map(|u| u.range).fold(f32::INFINITY, f32::min),
                longest: combat().map(|u| u.range).fold(0.0, f32::max),
                speed: combat()
                    .filter(|u| u.speed.is_finite() && u.speed > 0.0)
                    .map(|u| u.speed)
                    .fold(f32::INFINITY, f32::min),
            });
        }
        for s in &mut squads {
            if !s.shortest.is_finite() {
                s.shortest = 0.0;
            }
            if !s.speed.is_finite() {
                s.speed = 0.0;
            }
        }
        let protected = match order.success {
            SuccessCondition::ProtectUntil { target, .. } => Some(target),
            _ if order.kind == MissionKind::Defend => order.target,
            _ => None,
        };
        let asset = protected
            .and_then(|id| snapshot.own(id))
            .filter(|u| u.active && u.health > 0.0 && u.position.finite());
        let reach = squads.iter().map(|s| s.longest).fold(60.0, f32::max);
        Self {
            now: snapshot.tick,
            order,
            snapshot,
            squads,
            total_health,
            reach,
            asset_lost: protected.is_some() && asset.is_none(),
            asset,
            contacts: snapshot
                .current_contacts()
                .filter(|c| c.position.finite())
                .collect(),
        }
    }
    fn leash(&self) -> f32 {
        self.reach.max(MIN_LEASH)
    }
    fn contact(&self, id: UnitId) -> Option<&'a Contact> {
        self.contacts.iter().copied().find(|c| c.id == id)
    }
    fn nearest(&self, to: Point2, within: impl Fn(&Contact) -> bool) -> Option<&'a Contact> {
        self.contacts
            .iter()
            .copied()
            .filter(|c| within(c))
            .min_by(|a, b| {
                a.position
                    .distance(to)
                    .total_cmp(&b.position.distance(to))
                    .then_with(|| a.id.cmp(&b.id))
            })
    }
    fn goal_center(&self) -> Point2 {
        match &self.order.success {
            SuccessCondition::OccupyUntil { region, .. }
            | SuccessCondition::Reach { region }
            | SuccessCondition::SettleFormation { region, .. }
            | SuccessCondition::Attrition { region, .. } => region.center,
            _ => self.order.region.center,
        }
    }
    fn bound(&self) -> Region {
        let r = self.order.region.radius;
        Region {
            center: self.order.region.center,
            radius: (r - ANCHOR_MARGIN).max(r * 0.5),
        }
    }
    /// ACH-1164: where a Hold guard may take tactical focus. `order.region` is
    /// movement authority and can be a whole-map envelope; a Hold that occupies
    /// a narrower `OccupyUntil` site focuses only on contacts that can reach
    /// that site: its occupation circle widened by the squad's own weapon
    /// leash (the same `leash()` a protected asset uses), never by a new
    /// global radius. Other missions, including Raid, are unaffected, and an
    /// occupation region equal to the order region adds no restriction.
    fn guard_scope(&self) -> Option<Region> {
        match self.order.success {
            SuccessCondition::OccupyUntil { region, .. }
                if self.order.kind == MissionKind::Hold && self.asset.is_none() =>
            {
                Some(Region {
                    center: region.center,
                    radius: region.radius + self.leash(),
                })
            }
            _ => None,
        }
    }
    /// A contact position the mission region allows the squad to focus on.
    fn focusable(&self, p: Point2) -> bool {
        self.order.region.contains(p) && self.guard_scope().is_none_or(|g| g.contains(p))
    }
    /// Current contacts the screen fights: within the asset leash when an
    /// asset is protected, otherwise inside the mission region (a Hold guard:
    /// inside its occupation scope as well).
    fn in_scope(&self) -> Vec<&'a Contact> {
        let leash = self.leash();
        let asset = self.asset.map(|a| a.position);
        self.contacts
            .iter()
            .copied()
            .filter(|c| match asset {
                Some(a) => a.distance(c.position) <= leash,
                None => self.focusable(c.position),
            })
            .collect()
    }
    fn identified(&self, c: &Contact) -> bool {
        self.snapshot.profile_for_contact(c).is_some()
    }
}

/// Where everything is, this tick.
struct Geometry {
    objective: Point2,
    /// Retreat side: the asset, otherwise the rally.
    home: Point2,
    rally: Point2,
    /// Direction from our side toward the objective / threat.
    axis: Dir,
    /// Center the screen is built around, and the direction it faces.
    screen_center: Point2,
    screen_axis: Dir,
    defend_bound: Option<Region>,
    /// Hold guard occupation scope: engaged screen anchors never leave it.
    guard_bound: Option<Region>,
    asset: Option<Point2>,
    bound: Region,
    map: Point2,
    reach: f32,
}
impl Geometry {
    /// Clamp into the protected-asset leash circle, the mission region
    /// (with margin) and the map. Always finite.
    fn fit(&self, p: Point2) -> Point2 {
        let mut p = if p.finite() { p } else { self.bound.center };
        if let Some(d) = self.defend_bound {
            p = d.constrain(p);
        }
        for _ in 0..4 {
            p = self.bound.constrain(p);
            let q = p.clamp(self.map);
            if q == p {
                return p;
            }
            p = q;
        }
        if self.bound.contains(p) {
            p
        } else {
            self.bound.center.clamp(self.map)
        }
    }
    /// ACH-1164: the movement authority handed to the formation executor. The
    /// executor derives Charge/Kite/Orbit destinations from the contact and the
    /// unit's range and clamps them only to `assignment.region`, so a screening
    /// Hold guard must carry its occupation scope there, not the broad order
    /// region. Transit and every other mission keep `broad`, and a scope that is
    /// not inside the mission authority never widens it.
    fn authority(&self, role: SquadRole, broad: Region) -> Region {
        match self.guard_bound {
            Some(guard)
                if matches!(
                    role,
                    SquadRole::Screen | SquadRole::CoverLeft | SquadRole::CoverRight
                ) && broad.center.distance(guard.center) + guard.radius <= broad.radius =>
            {
                guard
            }
            _ => broad,
        }
    }
}

impl PlatoonPlanner {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn plan(&self) -> Option<PlatoonPlanKind> {
        self.plan
    }
    pub fn stage(&self) -> Option<PlanStage> {
        self.stage
    }
    pub(crate) fn raid_strike_squad(&self, mission: MissionKey, squad: SquadId) -> bool {
        if self.mission != Some(mission)
            || !matches!(self.stage, Some(PlanStage::Commit | PlanStage::Engaged))
        {
            return false;
        }
        self.plan.zip(self.slots.get(&squad)).is_some_and(|(plan, slot)| {
            matches!(role_at(plan, *slot).0, SquadRole::Spearhead | SquadRole::FlankLeft | SquadRole::FlankRight)
        })
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn update(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        members: &BTreeMap<SquadId, Vec<UnitId>>,
        requested: Option<PlatoonPlanKind>,
    ) -> PlatoonPlanOutput {
        self.update_with_execution(
            order,
            snapshot,
            members,
            requested,
            CombatExecution::Coordinated,
        )
    }

    pub fn update_with_execution(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        members: &BTreeMap<SquadId, Vec<UnitId>>,
        requested: Option<PlatoonPlanKind>,
        execution: CombatExecution,
    ) -> PlatoonPlanOutput {
        self.update_with_options(
            order,
            snapshot,
            members,
            requested,
            execution,
            EngagementReadiness::Off,
        )
    }

    pub fn update_with_options(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        members: &BTreeMap<SquadId, Vec<UnitId>>,
        requested: Option<PlatoonPlanKind>,
        execution: CombatExecution,
        readiness: EngagementReadiness,
    ) -> PlatoonPlanOutput {
        let now = snapshot.tick;
        if !order.region.valid()
            || !order.rally.finite()
            || !snapshot.map_size.finite()
            || snapshot.map_size.x <= 0.0
            || snapshot.map_size.z <= 0.0
        {
            return self.invalid(order, now, requested);
        }
        if self.mission != Some(order.key()) {
            *self = Self::default();
            self.mission = Some(order.key());
        }
        self.readiness = readiness;
        let before = (self.plan, self.stage);
        let facts = Facts::new(order, snapshot, members);
        self.peak_health = self.peak_health.max(facts.total_health);
        let fraction = if self.peak_health > 0.0 {
            facts.total_health / self.peak_health
        } else {
            1.0
        };
        if fraction < WEAK_ENTER {
            self.weak = true;
        } else if fraction >= WEAK_EXIT {
            self.weak = false;
        }

        // Target knowledge. Only current contacts are live.
        let (mut objective_contact, mut target_id, mut target_state) = self.resolve_target(&facts);

        // Plan selection.
        let lifecycle = Self::lifecycle(&facts);
        let mut rationale = String::new();
        let mut pending = None;
        let desired = if lifecycle.is_some() {
            rationale.push_str(match lifecycle {
                Some(PlanStage::Withdraw) => "lifecycle: withdraw order",
                Some(PlanStage::Expired) => "lifecycle: order deadline or expiry reached",
                _ => "lifecycle: protected asset lost",
            });
            PlatoonPlanKind::Regroup
        } else if let Some(kind) = requested {
            rationale.push_str("requested: fixed plan");
            kind
        } else {
            let (kind, why) = self.heuristic(&facts, objective_contact);
            rationale.push_str("heuristic: ");
            rationale.push_str(why);
            kind
        };
        match self.plan {
            None => self.start(desired, now),
            Some(current) if lifecycle.is_some() => {
                if current != PlatoonPlanKind::Regroup {
                    self.start(PlatoonPlanKind::Regroup, now);
                }
            }
            Some(current) if current == desired => {}
            Some(current) => {
                let held = now.0.saturating_sub(self.plan_started.0);
                if held >= MIN_PLAN_TICKS {
                    self.start(desired, now);
                } else {
                    pending = Some(desired);
                    rationale.push_str(&format!(
                        "; keeping {current:?} for {} more ticks before {desired:?}",
                        MIN_PLAN_TICKS - held
                    ));
                }
            }
        }
        let plan = self.plan.expect("plan chosen");
        // Lifecycle stages are forced; the asset-lost assembly may progress
        // from `Assemble` to `Assembled` on its own.
        if let Some(stage) = lifecycle {
            let settled = match stage {
                PlanStage::Assemble => {
                    matches!(self.stage, Some(PlanStage::Assemble | PlanStage::Assembled))
                }
                _ => self.stage == Some(stage),
            };
            if !settled {
                self.set_stage(stage, now);
            }
        }

        self.assign_slots(&facts.squads);
        let previous_engagement = self.engagement;
        let engagement = if execution.coordinates_engagement() {
            self.select_engagement(&facts, plan)
        } else {
            self.ordered_search = None;
            None
        };
        self.engagement = engagement.map(|contact| contact.id);
        if let Some(contact) = engagement {
            objective_contact = Some(contact);
            target_id = Some(contact.id);
            target_state = PlanTargetState::Live;
            if self.stage != Some(PlanStage::Engaged) {
                self.set_stage(PlanStage::Engaged, now);
            }
            rationale.push_str("; shared combat engagement");
        } else if previous_engagement.is_some()
            && matches!(plan, PlatoonPlanKind::Direct | PlatoonPlanKind::Pincer)
            && self.stage == Some(PlanStage::Engaged)
        {
            // Ungated, the end of a shared engagement always commits. Gated, it
            // commits only when the front is in place (or the gate released);
            // otherwise the squads return to their pre-engagement staging.
            let ready = self.readiness == EngagementReadiness::Off
                || self.commit_ready(&facts, &self.geometry(&facts, objective_contact))
                || !self.outweighed(&facts);
            if ready {
                self.set_stage(PlanStage::Commit, now);
            } else {
                self.set_stage(plan.initial_stage(), now);
                rationale.push_str("; engagement ended before the front was in place");
            }
        }
        let geometry = self.geometry(&facts, objective_contact);
        self.update_gate(&facts, &geometry, now);
        let mut candidates = self.candidates(&facts, &geometry, lifecycle.is_some());
        if let Some(next) = self.advance(&facts, &geometry) {
            self.set_stage(next, now);
            candidates = self.candidates(&facts, &geometry, lifecycle.is_some());
        }
        let stage = self.stage.expect("stage chosen");
        self.adopt(
            candidates,
            (self.plan, self.stage) != before || previous_engagement != self.engagement,
        );

        let mut directives = vec![];
        let mut squads = vec![];
        let scope = facts.in_scope();
        let formation_authorized = lifecycle.is_none()
            && order
                .deviations
                .contains(&PermittedDeviation::ChangeFormation)
            && order.deviations.contains(&PermittedDeviation::Reposition);
        let defensive_contact = execution.coordinates_engagement()
            && matches!(
                order.kind,
                MissionKind::Defend | MissionKind::Hold | MissionKind::Delay
            )
            && scope.iter().any(|contact| {
                order.region.contains(contact.position)
                    && is_formation_threat(snapshot, contact)
            });
        let defensive_region = geometry
            .defend_bound
            .filter(|bound| {
                order.region.center.distance(bound.center) + bound.radius <= order.region.radius
            })
            .unwrap_or_else(|| geometry.authority(SquadRole::Screen, order.region));
        for sq in &facts.squads {
            let slot = self.slots[&sq.id];
            let (base_role, _) = role_at(plan, slot);
            let role = if matches!(stage, PlanStage::Withdraw | PlanStage::Expired) {
                SquadRole::Withdraw
            } else {
                base_role
            };
            let anchor = self.anchors[&sq.id];
            let mode = if self.engagement.is_some()
                && plan != PlatoonPlanKind::Regroup
                && !matches!(stage, PlanStage::Withdraw | PlanStage::Expired)
                && order
                    .deviations
                    .contains(&PermittedDeviation::ChangeFormation)
            {
                // Firing support holds its station; the line spreads around
                // the shared contact. Do not make engagement an all-role retreat.
                if base_role == SquadRole::Support {
                    FormationMode::Hold
                } else {
                    FormationMode::Encircle
                }
            } else {
                Self::mode(order, plan, stage, base_role, sq, &facts, &scope)
            };
            let kind = if stage == PlanStage::Expired {
                // Mirror the runtime's terminal handling.
                if matches!(
                    order.kind,
                    MissionKind::Raid | MissionKind::Delay | MissionKind::Withdraw
                ) {
                    MissionKind::Withdraw
                } else {
                    MissionKind::Hold
                }
            } else {
                order.kind
            };
            let attacking = matches!(plan, PlatoonPlanKind::Direct | PlatoonPlanKind::Pincer)
                && matches!(
                    role,
                    SquadRole::Spearhead | SquadRole::FlankLeft | SquadRole::FlankRight | SquadRole::Fix
                );
            let defensive = defensive_contact
                && sq.longest > 0.0
                && ((plan == PlatoonPlanKind::Screen
                    && stage == PlanStage::Engaged
                    && role == SquadRole::Screen)
                    || (attacking && stage == PlanStage::Commit));
            directives.push(SquadDirective {
                assignment: SquadAssignment {
                    units: sq.units.clone(),
                    key: order.key(),
                    squad: sq.id,
                    revision: order.revision,
                    kind,
                    anchor,
                    region: geometry.authority(role, order.region),
                    rally: order.rally,
                    target: target_id,
                    deadline: order.deadline,
                    expires: order.expires,
                    may_retreat: order
                        .deviations
                        .contains(&PermittedDeviation::EmergencyRetreat),
                    preset_revision: 1,
                },
                role,
                mode,
                selector_allowed: formation_authorized
                    && (defensive
                        || (attacking && stage == PlanStage::Engaged && mode != FormationMode::Hold)),
                selector_region: (formation_authorized && defensive).then_some(defensive_region),
            });
            squads.push(SquadPlanReport {
                squad: sq.id,
                role,
                anchor,
                target: target_id,
                target_state,
                mode,
                units: sq.units.len(),
            });
        }
        rationale.push_str(&format!("; stage {stage:?}"));
        PlatoonPlanOutput {
            directives,
            report: PlatoonPlanReport {
                mission: order.key(),
                plan,
                stage,
                started: self.plan_started,
                stage_started: self.stage_started,
                requested,
                pending,
                squads,
                rationale,
            },
            changed: (self.plan, self.stage) != before || previous_engagement != self.engagement,
        }
    }

    fn invalid(
        &self,
        order: &MissionOrder,
        now: Tick,
        requested: Option<PlatoonPlanKind>,
    ) -> PlatoonPlanOutput {
        PlatoonPlanOutput {
            directives: vec![],
            report: PlatoonPlanReport {
                mission: order.key(),
                plan: self.plan.or(requested).unwrap_or(PlatoonPlanKind::Direct),
                stage: self.stage.unwrap_or(PlanStage::Approach),
                started: self.plan_started,
                stage_started: now,
                requested,
                pending: None,
                squads: vec![],
                rationale: "invalid order region, rally or map: no directives".into(),
            },
            changed: false,
        }
    }

    fn lifecycle(f: &Facts) -> Option<PlanStage> {
        let end = f.order.deadline.min(f.order.expires);
        if f.order.kind == MissionKind::Withdraw {
            Some(PlanStage::Withdraw)
        } else if f.now >= end {
            Some(PlanStage::Expired)
        } else if f.asset_lost {
            Some(PlanStage::Assemble)
        } else {
            None
        }
    }

    fn start(&mut self, plan: PlatoonPlanKind, now: Tick) {
        self.plan = Some(plan);
        self.plan_started = now;
        self.stage = Some(plan.initial_stage());
        self.stage_started = now;
        self.slots.clear();
        self.anchors.clear();
        self.engagement = None;
        self.gate_since = None;
        self.gate_open = false;
        self.gate_staging = false;
        self.defense_seen = 0.0;
        self.gate_released.clear();
    }

    /// One member exchanging range with a known combat contact engages the
    /// whole attacking platoon. Team contacts are already shared; each unit's
    /// executor subsequently uses its own range to reach a firing position.
    /// Never chase remembered contacts or replace the mission's named target.
    fn select_engagement<'a>(&self, f: &Facts<'a>, plan: PlatoonPlanKind) -> Option<&'a Contact> {
        let target = f.order.target?;
        if Self::lifecycle(f).is_some()
            || f.order.kind != MissionKind::Raid
            || !matches!(f.order.success, SuccessCondition::Destroy { target: success_target } if success_target == target)
            || !matches!(plan, PlatoonPlanKind::Direct | PlatoonPlanKind::Pincer)
            || !f.order.deviations.contains(&PermittedDeviation::Reposition)
        {
            return None;
        }
        let own: Vec<_> = f
            .squads
            .iter()
            .flat_map(|sq| &sq.units)
            .filter_map(|id| f.snapshot.own(*id))
            .filter(|u| u.role == UnitRole::Combat && u.range > 0.0)
            .collect();
        let eligible = |c: &&Contact| {
            c.id != target
                && f.order.region.contains(c.position)
                && c.position_error <= MAX_FLANK_ERROR
                && f.snapshot
                    .profile_for_contact(c)
                    .is_some_and(|p| p.role == UnitRole::Combat && p.range > 0.0 && p.damage > 0.0)
        };
        let in_range = |c: &Contact, margin: f32| {
            let enemy_range = f
                .snapshot
                .profile_for_contact(c)
                .expect("eligible contact")
                .range;
            own.iter()
                .any(|u| u.position.distance(c.position) <= u.range.max(enemy_range) + margin)
        };
        let distance = |c: &Contact| {
            own.iter()
                .map(|u| u.position.distance(c.position))
                .sum::<f32>()
        };
        let best = f
            .contacts
            .iter()
            .copied()
            .filter(eligible)
            .filter(|c| in_range(c, 0.0))
            .min_by(|a, b| {
                distance(a)
                    .total_cmp(&distance(b))
                    .then_with(|| a.id.cmp(&b.id))
            });
        if let Some(current) = self
            .engagement
            .and_then(|id| f.contact(id))
            .filter(eligible)
            .filter(|c| in_range(c, REANCHOR_DISTANCE * 2.0))
        {
            // A detached scout must not pin every squad onto a far enemy
            // when a much nearer threat engages the main force. Preserve
            // the focus across near ties to avoid whole-platoon twitching.
            let margin = REANCHOR_DISTANCE * 2.0 * own.len() as f32;
            if best.is_none_or(|candidate| distance(candidate) + margin >= distance(current)) {
                return Some(current);
            }
        }
        best
    }
    /// The durable front: the strongest squad (slot 0), by live health.
    fn front<'a>(&self, f: &'a Facts) -> Option<&'a SquadFacts> {
        f.squads.iter().find(|s| self.slots.get(&s.id) == Some(&0))
    }

    /// Gated commitment is satisfied: the front squad is within the commit
    /// distance of the objective, or there is nothing left to wait for.
    fn commit_ready(&self, f: &Facts, g: &Geometry) -> bool {
        self.gate_open
            || f.order.deadline.0.saturating_sub(f.now.0) <= URGENT_TICKS
            || self
                .front(f)
                .is_none_or(|s| s.centroid.distance(g.objective) <= commit_distance(g))
    }

    /// Some non-front squad is outweighed by the armed defense observed so far.
    fn outweighed(&self, f: &Facts) -> bool {
        f.squads
            .iter()
            .any(|s| self.slots.get(&s.id) != Some(&0) && self.defense_seen > s.strength)
    }

    /// Maintain the readiness gate: open it (latched) when the front is in
    /// place, the deadline is urgent or the hold cap is reached; release any
    /// squad with a member already inside a known armed contact's envelope.
    fn update_gate(&mut self, f: &Facts, g: &Geometry, now: Tick) {
        self.gate_staging = false;
        if self.readiness == EngagementReadiness::Gated {
            let power: f32 = f
                .contacts
                .iter()
                .filter_map(|c| {
                    f.snapshot
                        .profile_for_contact(c)
                        .filter(|p| p.range > 0.0 && p.damage > 0.0)
                        .map(|p| p.health * c.health_fraction.unwrap_or(1.0))
                })
                .sum();
            self.defense_seen = self.defense_seen.max(power);
        }
        let active = self.readiness == EngagementReadiness::Gated
            && self.plan == Some(PlatoonPlanKind::Direct)
            && f.order.kind == MissionKind::Raid
            && f.order.deviations.contains(&PermittedDeviation::Reposition)
            && f.squads.len() >= 2
            && !matches!(
                self.stage,
                Some(PlanStage::Withdraw | PlanStage::Expired | PlanStage::Assemble)
            );
        if !active {
            self.gate_since = None;
            return;
        }
        if self.commit_ready(f, g) {
            self.gate_open = true;
            return;
        }
        let since = *self.gate_since.get_or_insert(now);
        if now.0.saturating_sub(since.0) >= GATED_HOLD_CAP_TICKS {
            self.gate_open = true;
            return;
        }
        let armed: Vec<(Point2, f32)> = f
            .contacts
            .iter()
            .filter_map(|c| {
                f.snapshot
                    .profile_for_contact(c)
                    .filter(|p| p.range > 0.0 && p.damage > 0.0)
                    .map(|p| (c.position, p.range + GATED_EXPOSURE_MARGIN))
            })
            .collect();
        for sq in &f.squads {
            let exposed = sq
                .units
                .iter()
                .filter_map(|id| f.snapshot.own(*id))
                .any(|u| {
                    armed
                        .iter()
                        .any(|(at, reach)| u.position.distance(*at) <= *reach)
                });
            if exposed {
                self.gate_released.insert(sq.id);
            }
        }
        self.gate_staging = true;
    }

    /// Standoff distance from the objective at which a non-front squad waits
    /// while the gate is closed and observed armed defenders outweigh it. The squad then covers `standoff - its range`
    /// in the time the front needs to cover `commit distance - its range`, so
    /// both reach weapon range together. `None` leaves the original trail
    /// anchor (gate off, open, released, or speeds unknown).
    fn standoff(&self, f: &Facts, g: &Geometry, sq: &SquadFacts) -> Option<f32> {
        if !self.gate_staging
            || self.defense_seen <= sq.strength
            || self.stage == Some(PlanStage::Commit)
            || self.gate_released.contains(&sq.id)
            || self.slots.get(&sq.id) == Some(&0)
        {
            return None;
        }
        let front = self.front(f)?;
        if sq.speed <= 0.0 || front.speed <= 0.0 {
            return None;
        }
        let front_travel = (commit_distance(g) - front.shortest).max(0.0);
        Some(sq.shortest + sq.speed * front_travel / front.speed)
    }

    fn set_stage(&mut self, stage: PlanStage, now: Tick) {
        self.stage = Some(stage);
        self.stage_started = now;
    }

    /// Returns the contact the plan aims at (current only), the id carried in
    /// the assignment, and its knowledge state.
    fn resolve_target<'a>(
        &mut self,
        f: &Facts<'a>,
    ) -> (Option<&'a Contact>, Option<UnitId>, PlanTargetState) {
        let state_of = |c: &Contact| {
            if f.identified(c) {
                PlanTargetState::Live
            } else {
                PlanTargetState::LiveUnidentified
            }
        };
        if f.asset.is_some() {
            self.focus = None;
            return (None, f.order.target, PlanTargetState::ProtectedAsset);
        }
        if f.asset_lost {
            self.focus = None;
            return (None, f.order.target, PlanTargetState::None);
        }
        if let Some(id) = f.order.target {
            self.focus = None;
            if let Some(contact) = f.contact(id)
                && contact.position_error <= MAX_FLANK_ERROR
                && f.snapshot
                    .profile_for_contact(contact)
                    .is_some_and(|profile| {
                        profile.role == UnitRole::Factory && profile.speed == 0.0
                    })
            {
                self.ordered_search = Some(contact.position);
            }
            return match f.contact(id) {
                Some(c) => (Some(c), Some(id), state_of(c)),
                None => (None, Some(id), PlanTargetState::Hidden),
            };
        }
        // No ordered target: stay on one current contact in the region
        // until it is no longer sensed, then take the nearest one.
        let kept = self
            .focus
            .and_then(|id| f.contact(id))
            .filter(|c| f.focusable(c.position));
        let chosen = kept.or_else(|| f.nearest(f.goal_center(), |c| f.focusable(c.position)));
        self.focus = chosen.map(|c| c.id);
        match chosen {
            Some(c) => (Some(c), Some(c.id), state_of(c)),
            None => (None, None, PlanTargetState::None),
        }
    }

    fn heuristic(&self, f: &Facts, target: Option<&Contact>) -> (PlatoonPlanKind, &'static str) {
        use PlatoonPlanKind::*;
        if f.asset.is_some() {
            let scope = f.in_scope();
            let known = !scope.is_empty() && scope.iter().all(|c| f.identified(c));
            if known && f.squads.len() >= 2 {
                let enemy: f32 = scope
                    .iter()
                    .filter_map(|c| {
                        f.snapshot
                            .profile_for_contact(c)
                            .map(|p| p.health * c.health_fraction.unwrap_or(1.0))
                    })
                    .sum();
                let own: f32 = f.squads.iter().map(|s| s.strength).sum();
                if own >= 2.0 * enemy {
                    return (
                        Direct,
                        "identified intruder inside the asset leash is outmatched; concentrate on it",
                    );
                }
            }
            return (Screen, "protect the asset: cover it from the threat side");
        }
        let weak = self.weak
            && !f.contacts.is_empty()
            && f.order
                .deviations
                .contains(&PermittedDeviation::EmergencyRetreat);
        if weak {
            return (Regroup, "force is weak with enemies sensed: regroup");
        }
        match f.order.kind {
            MissionKind::Raid => {
                if f.squads.len() >= 2
                    && target
                        .is_some_and(|c| f.identified(c) && c.position_error <= MAX_FLANK_ERROR)
                {
                    (
                        Pincer,
                        "identified current target and two or more squads: flank and commit",
                    )
                } else if f.squads.len() < 2 {
                    (Direct, "single squad: concentrated attack")
                } else {
                    (
                        Direct,
                        "target not currently identified: concentrated approach",
                    )
                }
            }
            _ => (Screen, "hold the sector: cover it"),
        }
    }

    fn assign_slots(&mut self, squads: &[SquadFacts]) {
        let mut used: BTreeSet<usize> = self.slots.values().copied().collect();
        let mut fresh: Vec<&SquadFacts> = squads
            .iter()
            .filter(|s| !self.slots.contains_key(&s.id))
            .collect();
        fresh.sort_by(|a, b| b.strength.total_cmp(&a.strength).then(a.id.cmp(&b.id)));
        for s in fresh {
            let mut slot = 0;
            while used.contains(&slot) {
                slot += 1;
            }
            used.insert(slot);
            self.slots.insert(s.id, slot);
        }
    }

    fn geometry(&self, f: &Facts, target: Option<&Contact>) -> Geometry {
        let order = f.order;
        let bound = f.bound();
        let map = f.snapshot.map_size;
        let mut g = Geometry {
            objective: bound.center,
            home: order.rally,
            rally: order.rally,
            axis: (1.0, 0.0),
            screen_center: bound.center,
            screen_axis: (1.0, 0.0),
            defend_bound: None,
            guard_bound: f.guard_scope(),
            asset: None,
            bound,
            map,
            reach: f.reach,
        };
        if let Some(asset) = f.asset {
            let a = asset.position;
            let default_axis = unit_dir(order.rally, a).unwrap_or((1.0, 0.0));
            let threat = f.nearest(a, |c| order.region.contains(c.position));
            let axis = threat
                .and_then(|t| unit_dir(a, t.position))
                .unwrap_or(default_axis);
            let leash = f.leash();
            g.objective = match threat {
                Some(t) => along(a, axis, a.distance(t.position).min(leash)),
                None => along(a, axis, (f.reach * 0.6).clamp(40.0, 100.0)),
            };
            g.home = a;
            g.axis = axis;
            g.screen_center = a;
            g.screen_axis = axis;
            g.asset = Some(a);
            g.defend_bound = Some(Region {
                center: a,
                radius: leash.max(120.0),
            });
            return g;
        }
        let raw = target.map_or_else(
            || self.ordered_search.unwrap_or_else(|| f.goal_center()),
            |c| c.position,
        );
        let o = g.fit(raw);
        g.objective = o;
        g.axis = unit_dir(order.rally, o)
            .or_else(|| unit_dir(order.region.center, o))
            .unwrap_or((1.0, 0.0));
        let stand = (f.reach * 1.2).max(100.0);
        g.screen_center = g.fit(along(o, g.axis, -stand));
        g.screen_axis = g.axis;
        g
    }

    fn candidates(&self, f: &Facts, g: &Geometry, lifecycle: bool) -> BTreeMap<SquadId, Point2> {
        let plan = self.plan.expect("plan");
        let stage = self.stage.expect("stage");
        let order = f.order;
        let reposition = lifecycle || order.deviations.contains(&PermittedDeviation::Reposition);
        let commit = stage == PlanStage::Commit;
        let o = g.objective;
        let a = g.axis;
        let p = perp(a);
        let d = (1.5 * g.reach).clamp(90.0, 220.0);
        let l = d.clamp(80.0, 200.0);
        let mut out = BTreeMap::new();
        for sq in &f.squads {
            let slot = self.slots[&sq.id];
            let (role, ord) = role_at(plan, slot);
            let m = ord as f32;
            let raw = if !reposition {
                Point2::new(
                    order.region.center.x,
                    order.region.center.z + (sq.id.0.saturating_sub(1)) as f32 * 40.0,
                )
            } else {
                match role {
                    SquadRole::Spearhead => o,
                    SquadRole::Support => {
                        let back = unit_dir(o, g.home).unwrap_or((-a.0, -a.1));
                        let trail = if commit {
                            40.0
                        } else {
                            (1.2 * g.reach).clamp(80.0, 160.0)
                        };
                        let trail = self.standoff(f, g, sq).map_or(trail, |d| d.max(trail));
                        let side = lateral(ord + 1);
                        along(along(o, back, trail), perp(back), side)
                    }
                    SquadRole::FlankLeft if commit => along(o, p, 40.0 + 24.0 * m),
                    SquadRole::FlankRight if commit => along(o, p, -(40.0 + 24.0 * m)),
                    SquadRole::FlankLeft => along(along(o, p, l + 48.0 * m), a, -0.4 * d),
                    SquadRole::FlankRight => along(along(o, p, -(l + 48.0 * m)), a, -0.4 * d),
                    SquadRole::Fix => {
                        let back = if commit { 60.0 } else { d };
                        along(along(o, a, -back), p, lateral(ord))
                    }
                    SquadRole::Screen => along(
                        g.screen_center,
                        g.screen_axis,
                        (0.6 * g.reach).clamp(40.0, 100.0),
                    ),
                    SquadRole::CoverLeft | SquadRole::CoverRight => {
                        let sign = if role == SquadRole::CoverLeft {
                            1.0
                        } else {
                            -1.0
                        };
                        let base = along(g.screen_center, g.screen_axis, 20.0);
                        along(base, perp(g.screen_axis), sign * (60.0 + 48.0 * m))
                    }
                    SquadRole::Assemble | SquadRole::Withdraw => {
                        along(g.asset.unwrap_or(g.rally), (0.0, 1.0), lateral(ord))
                    }
                }
            };
            let mut anchor = g.fit(raw);
            if matches!(
                role,
                SquadRole::Screen | SquadRole::CoverLeft | SquadRole::CoverRight
            ) && let Some(guard) = g.guard_bound
            {
                // Transit (Regroup/Withdraw/non-reposition) keeps the broad
                // authority; a screening guard keeps its anchors near the site,
                // and mission authority (region, map) still has the last word.
                anchor = g.fit(guard.constrain(anchor));
            }
            out.insert(sq.id, anchor);
        }
        out
    }

    /// The next stage, if the current one is complete.
    fn advance(&self, f: &Facts, g: &Geometry) -> Option<PlanStage> {
        let plan = self.plan?;
        let stage = self.stage?;
        let age = f.now.0.saturating_sub(self.stage_started.0);
        let urgent = f.order.deadline.0.saturating_sub(f.now.0) <= URGENT_TICKS;
        let arrived = || {
            !f.squads.is_empty()
                && f.squads.iter().all(|s| {
                    self.anchors
                        .get(&s.id)
                        .is_some_and(|a| a.distance(s.centroid) <= ARRIVED_DISTANCE)
                })
        };
        match (plan, stage) {
            (PlatoonPlanKind::Direct, PlanStage::Approach) => {
                let close = commit_distance(g);
                let lead_close = f
                    .squads
                    .iter()
                    .find(|s| self.slots.get(&s.id) == Some(&0))
                    .is_some_and(|s| s.centroid.distance(g.objective) <= close);
                let timeout = if self.readiness == EngagementReadiness::Gated {
                    GATED_HOLD_CAP_TICKS
                } else {
                    STAGING_TIMEOUT_TICKS
                };
                (lead_close || age >= timeout || urgent).then_some(PlanStage::Commit)
            }
            (PlatoonPlanKind::Pincer, PlanStage::Staging) => {
                (arrived() || age >= STAGING_TIMEOUT_TICKS || urgent).then_some(PlanStage::Commit)
            }
            (PlatoonPlanKind::Screen, PlanStage::Screen) => {
                (!f.in_scope().is_empty()).then_some(PlanStage::Engaged)
            }
            (PlatoonPlanKind::Screen, PlanStage::Engaged) => {
                (f.in_scope().is_empty() && age >= STAGE_DWELL_TICKS).then_some(PlanStage::Screen)
            }
            (PlatoonPlanKind::Regroup, PlanStage::Assemble) => {
                arrived().then_some(PlanStage::Assembled)
            }
            _ => None,
        }
    }

    /// Keep held anchors unless the stage or plan changed or any squad's
    /// fresh anchor drifted past the re-anchor distance; then move all.
    fn adopt(&mut self, fresh: BTreeMap<SquadId, Point2>, changed: bool) {
        let drifted = fresh.iter().any(|(id, p)| {
            self.anchors
                .get(id)
                .is_some_and(|old| old.distance(*p) > REANCHOR_DISTANCE)
        });
        for (id, p) in fresh {
            if changed || drifted || !self.anchors.contains_key(&id) {
                self.anchors.insert(id, p);
            }
        }
    }

    fn mode(
        order: &MissionOrder,
        plan: PlatoonPlanKind,
        stage: PlanStage,
        role: SquadRole,
        sq: &SquadFacts,
        f: &Facts,
        scope: &[&Contact],
    ) -> FormationMode {
        if !order
            .deviations
            .contains(&PermittedDeviation::ChangeFormation)
            && !matches!(stage, PlanStage::Withdraw | PlanStage::Expired)
        {
            return if order.kind == MissionKind::Raid {
                FormationMode::Charge
            } else {
                FormationMode::Hold
            };
        }
        match (plan, stage, role) {
            (PlatoonPlanKind::Direct | PlatoonPlanKind::Pincer, PlanStage::Engaged, _) => {
                FormationMode::Kite
            }
            (PlatoonPlanKind::Direct, _, SquadRole::Spearhead) => FormationMode::Charge,
            (PlatoonPlanKind::Direct, PlanStage::Commit, _)
            | (PlatoonPlanKind::Pincer, PlanStage::Commit, _) => FormationMode::Charge,
            (PlatoonPlanKind::Screen, PlanStage::Engaged, SquadRole::Screen) => {
                if order.kind == MissionKind::Delay {
                    return FormationMode::Kite;
                }
                if scope.is_empty() && f.guard_scope().is_some() {
                    // Dwell after the local threat is gone: stay on the site
                    // rather than closing on whatever contact is nearest.
                    return FormationMode::Hold;
                }
                let threat = scope.iter().try_fold(0.0_f32, |worst, c| {
                    f.snapshot
                        .profile_for_contact(c)
                        .map(|p| worst.max(p.range))
                });
                match threat {
                    Some(t) if sq.longest > 0.0 && sq.shortest > t * RANGE_MARGIN => {
                        FormationMode::Kite
                    }
                    Some(t) if t > sq.longest * RANGE_MARGIN && sq.longest > 0.0 => {
                        FormationMode::Charge
                    }
                    _ => FormationMode::Hold,
                }
            }
            _ => FormationMode::Hold,
        }
    }
}
