//! ACH-811 experimental execution, derived from Claude's ACH-809 prototype: observation-legal, range/speed-aware approach pacing.
//!
//! Staggered arrival (ACH-806 metrics, ACH-809 report): fast short-range
//! members (Blitz, Pawn) reach the defenders 15-25 s before slow support
//! (Centurion, Rocketeer, Shellshocker) and die before the support can fire.
//! This pacer post-processes the movement proposals the formation executors
//! already produced and holds an "ahead of schedule" member where it stands
//! until the slowest cohort member's remaining travel time has shrunk to
//! (within `SLACK_S` of) its own, so cohort members reach their own, unchanged,
//! destinations -- or their own weapon range of the nearest known armed enemy --
//! together.
//!
//! Legal inputs only: each unit's own position, `speed`, `range`, health and
//! the destination its formation executor chose; the current shared contacts
//! (identified, `position_error <= MAX_CONTACT_ERROR`, to know the enemy's
//! range and position); the order and its lifecycle. It never reads
//! referee/world data, never invents a target and never changes a destination
//! except to substitute the unit's own current position (a hold).
//!
//! Safety properties (tested in `tests/sync_approach.rs`):
//! - the slowest cohort member is never held; a released unit is never
//!   re-held; a unit that can already fire, or stands inside a known armed
//!   enemy's weapon range, is never newly held and is released;
//! - detached units (far from the median unit) neither set the schedule nor
//!   are held, and a held unit that leaves the cohort is released at once;
//! - a free-moving unit that stops making ETA progress (blocked, stuck) stops
//!   setting the schedule after `STALL_S`;
//! - every hold is finite (`MAX_HOLD_S`) and stops when the deadline reserve
//!   would be consumed;
//! - a hold point must lie inside the same map inset and region guard the
//!   formation executor uses, otherwise the original proposal is untouched;
//! - nothing is held outside a named-target RAID/Destroy order that permits
//!   `Reposition`, before its deadline/expiry; `clear()` drops all state.
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

/// Contacts blurrier than this are never used to estimate enemy position.
const MAX_CONTACT_ERROR: f32 = 48.0;

// Fixed experimental schedule; changing these values changes execution semantics.
const SLACK_S: f32 = 1.5;
const COHORT_RADIUS: f32 = 1000.0;
const ARRIVE_SLACK: f32 = 24.0;
const RESERVE_S: f32 = 15.0;
const MAX_HOLD_S: f32 = 45.0;
const STALL_S: f32 = 6.0;
const STALL_EPS_S: f32 = 0.5;
const THREAT_MARGIN: f32 = 40.0;

#[derive(Default)]
pub struct ApproachPacer {
    mission: Option<MissionKey>,
    /// Units that will not be held again this mission.
    released: BTreeSet<UnitId>,
    /// Units currently held, with their latched hold point and first-hold tick.
    held: BTreeMap<UnitId, (Point2, Tick)>,
    /// Per free-moving unit: best ETA seen and the tick it was last improved.
    progress: BTreeMap<UnitId, (f32, Tick)>,
    stalled: BTreeSet<UnitId>,
    last_report: String,
}

impl ApproachPacer {
    /// Drop every hold, latch and stall mark (disabled, retreat, terminal).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Units currently held (for reports and tests).
    pub fn held_units(&self) -> Vec<UnitId> {
        self.held.keys().copied().collect()
    }

    /// Returns the (possibly modified) commands and an event detail when the
    /// held set changed. `goals` maps each moving member to the destination its
    /// formation executor chose this tick.
    pub fn pace(
        &mut self,
        order: &MissionOrder,
        s: &ActorSnapshot,
        goals: &BTreeMap<UnitId, Point2>,
        mut commands: Vec<CommandProposal>,
        enabled: bool,
    ) -> (Vec<CommandProposal>, Option<String>) {
        if self.mission != Some(order.key()) {
            self.clear();
            self.mission = Some(order.key());
        }
        let eligible_order = enabled
            && order.kind == MissionKind::Raid
            && order.deviations.contains(&PermittedDeviation::Reposition)
            && order.target.is_some_and(
                |t| matches!(order.success, SuccessCondition::Destroy { target } if target == t),
            )
            && s.tick < order.deadline.min(order.expires);
        if !eligible_order {
            self.clear();
            return (commands, None);
        }
        // Eligible movers: live armed combat units with a chosen destination.
        let movers: Vec<&OwnUnit> = goals
            .keys()
            .filter_map(|id| s.own(*id))
            .filter(|u| {
                u.active
                    && u.health > 0.0
                    && u.role == UnitRole::Combat
                    && u.speed > 0.0
                    && u.range > 0.0
                    && u.position.finite()
            })
            .collect();
        if movers.len() < 2 {
            self.released.extend(self.held.keys().copied());
            self.held.clear();
            return (commands, None);
        }
        // Cohort: near the median position, so a detached scout neither stalls
        // the force nor is itself held.
        let median = |mut v: Vec<f32>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let center = Point2::new(
            median(movers.iter().map(|u| u.position.x).collect()),
            median(movers.iter().map(|u| u.position.z).collect()),
        );
        let cohort: Vec<&OwnUnit> = movers
            .iter()
            .copied()
            .filter(|u| u.position.distance(center) <= COHORT_RADIUS)
            .collect();
        // A held unit that is dead, no longer a mover, or left the cohort
        // resumes at once.
        self.released.extend(
            self.held
                .keys()
                .filter(|id| !cohort.iter().any(|u| u.id == **id))
                .copied(),
        );
        self.held.retain(|id, _| cohort.iter().any(|u| u.id == *id));
        if cohort.len() < 2 {
            self.released.extend(self.held.keys().copied());
            self.held.clear();
            return (commands, None);
        }
        // Known armed enemies: current, identified, precise, combat role.
        let threats: Vec<(Point2, f32)> = s
            .current_contacts()
            .filter(|c| c.position.finite() && c.position_error <= MAX_CONTACT_ERROR)
            .filter_map(|c| {
                s.profile_for_contact(c)
                    .filter(|pr| pr.role == UnitRole::Combat && pr.range > 0.0 && pr.damage > 0.0)
                    .map(|pr| (c.position, pr.range))
            })
            .collect();
        let eta = |u: &OwnUnit| {
            let nearest = threats
                .iter()
                .map(|(pos, _)| pos.distance(u.position))
                .fold(f32::INFINITY, f32::min);
            if nearest.is_finite() {
                (nearest - u.range).max(0.0) / u.speed
            } else {
                (u.position.distance(goals[&u.id]) - ARRIVE_SLACK).max(0.0) / u.speed
            }
        };
        let exposed = |u: &OwnUnit| {
            threats
                .iter()
                .any(|(pos, range)| pos.distance(u.position) <= range + THREAT_MARGIN)
        };
        // Progress watchdog: a free-moving (not held) unit that makes no ETA
        // progress is stalled (blocked, or lost) and must not stall the rest.
        for u in &cohort {
            let e = eta(u);
            let moving = !self.held.contains_key(&u.id);
            let entry = self.progress.entry(u.id).or_insert((e, s.tick));
            if !moving {
                // Waiting by design is not a stall; restart its clock.
                *entry = (e, s.tick);
            } else if e + STALL_EPS_S < entry.0 {
                *entry = (e, s.tick);
                self.stalled.remove(&u.id);
            } else if e > 1.0 && s.tick.0.saturating_sub(entry.1.0) as f32 / 30.0 >= STALL_S {
                self.stalled.insert(u.id);
            }
        }
        let slowest = cohort
            .iter()
            .filter(|u| !self.stalled.contains(&u.id))
            .map(|u| eta(u))
            .fold(0.0_f32, f32::max);
        let time_left = order.deadline.min(order.expires).0.saturating_sub(s.tick.0) as f32 / 30.0;
        let urgent = time_left < slowest + RESERVE_S;
        // Same legality the executor applies to its own destinations.
        let inset = 32.0_f32.min(s.map_size.x.min(s.map_size.z) * 0.25);
        let guard = Region {
            center: order.region.center,
            radius: (order.region.radius - 32.0).max(0.0),
        };
        let fires = |w: &OwnUnit| {
            s.current_contacts()
                .any(|c| c.position.finite() && c.position.distance(w.position) <= w.range)
        };
        for u in &cohort {
            if self.released.contains(&u.id) {
                self.held.remove(&u.id);
                continue;
            }
            let can_fire = fires(u);
            let held_for = self.held.get(&u.id).map_or(0.0, |(_, since)| {
                s.tick.0.saturating_sub(since.0) as f32 / 30.0
            });
            let ahead = !self.stalled.contains(&u.id) && eta(u) + SLACK_S < slowest;
            let capped = held_for >= MAX_HOLD_S;
            if urgent || !ahead || capped || can_fire || exposed(u) {
                self.released.insert(u.id);
                self.held.remove(&u.id);
                continue;
            }
            if !self.held.contains_key(&u.id) {
                // The hold point is the unit's own current position; it must
                // satisfy the executor's map inset and region guard.
                let here = u.position;
                let legal = guard.contains(here)
                    && here.x >= inset
                    && here.z >= inset
                    && here.x <= s.map_size.x - inset
                    && here.z <= s.map_size.z - inset;
                if !legal {
                    self.released.insert(u.id);
                    continue;
                }
                self.held.insert(u.id, (here, s.tick));
            }
        }
        for command in &mut commands {
            if let CoreCommand::CombatIntent {
                unit,
                destination: Some(destination),
                ..
            } = &mut command.command
                && let Some((point, _)) = self.held.get(unit)
            {
                *destination = *point;
            }
        }
        let report = format!(
            "slowest_eta_s={slowest:.1} cohort={} held={:?}",
            cohort.len(),
            self.held.keys().map(|u| u.0).collect::<Vec<_>>()
        );
        let key: String = format!("{:?}", self.held.keys().collect::<Vec<_>>());
        let changed = key != self.last_report;
        self.last_report = key;
        (commands, changed.then_some(report))
    }
}
