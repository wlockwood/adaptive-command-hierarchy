//! Optional, capability-based escort stations for an already authorized Withdraw.
//!
//! Call once with the full controlled combat roster and proposals, after the
//! existing WithdrawalNavigator and before authority/scheduling checks. This
//! layer changes destinations of live movement proposals and resumes active
//! per-unit arrivals into explicit final cohort settlement; native firing,
//! fire preferences, lease identity, rally and parent mission remain intact.
//! Completed Reach orders pass through so the navigator retains post-arrival
//! safety ownership. Threat geometry is conservative local screening, not a
//! pathfinder or an assessment that rescue is operationally viable.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const ENVELOPE: f32 = 180.0;
const STALL_TICKS: u64 = 90;
const PROGRESS_DISTANCE: f32 = 12.0;
pub(crate) const FINAL_SETTLEMENT_INSET:f32=18.;
pub(crate) fn settlement_spacing(snapshot:&ActorSnapshot)->f32 {
    snapshot.current_contacts().filter_map(|c|snapshot.profile_for_contact(c))
        .map(|p|2.*p.combat.splash_radius+36.).fold(96.,f32::max).min(192.)
}
/// Lower bound for the protected member plus one spaced outer member. This is
/// not a proof that every large cohort fits the controller's bounded search.
pub(crate) fn minimum_settlement_radius(snapshot:&ActorSnapshot,count:usize,max_radius:f32)->f32 {
    if count<=1 {return max_radius+1.;}
    settlement_spacing(snapshot).max(2.*max_radius.max(8.)+8.)+0.02
        +FINAL_SETTLEMENT_INSET.max(max_radius)+1.
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderlyWithdrawalMode {
    #[default]
    Legacy,
    Escorted,
}
impl OrderlyWithdrawalMode {
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalRole {
    Protected,
    Escort,
    Support,
    Screen,
}

/// Requests for a parent decision. None is permission to abandon an asset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalEscalation {
    ProtectedImmobile,
    ProtectedStalled,
    ProtectedUnavailable,
    MissingCapabilities,
    NoEscort,
    UnknownForce,
    ObservedPressure,
    StationBlocked,
    DeadlinePressure,
}

/// Observation-legal evidence for review, with no synthetic loss valuation or
/// unearned claim of rescue feasibility. Resource totals keep metal and energy
/// separate; missing profile counts and current unidentified contacts are explicit.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OrderlyWithdrawalReport {
    pub mission: Option<MissionKey>,
    pub tick: Tick,
    pub active: bool,
    pub roles: BTreeMap<UnitId, WithdrawalRole>,
    pub stations: BTreeMap<UnitId, Point2>,
    /// Own units outside this controlled combat cohort still occupy space.
    pub fixed_reservations: BTreeMap<UnitId, Point2>,
    pub held: Vec<UnitId>,
    pub final_settlement: bool,
    pub resumed_for_settlement: Vec<UnitId>,
    pub escalations: Vec<WithdrawalEscalation>,
    pub protected_health_fraction: Option<f32>,
    pub own_remaining_health: f32,
    pub own_nominal_dps: f32,
    pub known_hostile_nominal_dps: f32,
    pub controlled_resource_value: ResourceAmount,
    pub missing_own_profiles: usize,
    pub unknown_current_contacts: usize,
    pub ticks_to_deadline: u64,
    /// Always true in this bounded mode: EmergencyRetreat alone supplies no
    /// rescue-risk model, named release authority or separate energy budget.
    pub emergency_release_requires_parent: bool,
}

/// A pre-tactical observation. Empty planning collections in `report()` mean unobserved,
/// never that a legal station/route is clear, settlement occurred, or no unit will be held.
#[derive(Clone, Debug, PartialEq)]
pub struct CurrentWithdrawalObservation { report: OrderlyWithdrawalReport }
impl CurrentWithdrawalObservation {
    pub fn report(&self) -> &OrderlyWithdrawalReport { &self.report }
    pub fn tactical_plan_observed(&self) -> bool { false }
}

#[derive(Clone, Default)]
pub struct OrderlyWithdrawal {
    mission: Option<MissionKey>,
    roles: BTreeMap<UnitId, WithdrawalRole>,
    progress: Option<(UnitId, Point2, Tick)>,
    report: OrderlyWithdrawalReport,
}

impl OrderlyWithdrawal {
    pub fn last_report(&self) -> &OrderlyWithdrawalReport {
        &self.report
    }

    /// `controlled` is the complete explicitly leased roster, not all own units
    /// and not just the squad that happened to produce this batch. Existing
    /// fire/production commands and proposals for other mission revisions pass
    /// through byte-for-byte. During final settlement, a current mission's
    /// per-unit cancellation/cleared movement can resume under its existing
    /// Reposition and ChangeFormation authority, logged explicitly. Supplying
    /// the aggregate batch lets a protected
    /// unit's existing navigator waypoint determine the column's local heading.
    pub fn redirect(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        controlled: &[UnitId],
        completed: bool,
        mode: OrderlyWithdrawalMode,
        mut commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        let Some((units, protected_id)) = self.observe_prefix(order, snapshot, controlled, completed, mode) else {
            return commands;
        };
        let protected = units[&protected_id];
        let goal = commands
            .iter()
            .find_map(|p| {
                if p.mission != Some(order.key()) || p.valid_until <= snapshot.tick {
                    return None;
                }
                match p.command {
                    CoreCommand::CombatIntent {
                        unit,
                        destination: Some(destination),
                        ..
                    } if unit == protected_id => Some(destination),
                    _ => None,
                }
            })
            .unwrap_or(protected.position);
        // Never drive the protected unit faster than its own short native leg.
        // Everyone else's station advances with that leg, rather than their speed.
        let leg = (protected.speed * 2.0)
            .min(64.0)
            .min(protected.position.distance(goal));
        let mut center = protected.position.toward(goal, leg);
        let direction_goal = if protected.position.distance(goal) > 1.0 {
            goal
        } else {
            order.rally
        };
        let delta = (
            direction_goal.x - protected.position.x,
            direction_goal.z - protected.position.z,
        );
        let length = delta.0.hypot(delta.1);
        let forward = if length > 0.001 {
            (delta.0 / length, delta.1 / length)
        } else {
            (1.0, 0.0)
        };
        let lateral = (-forward.1, forward.0);
        let rear = snapshot
            .current_contacts()
            .min_by(|a, b| {
                a.position
                    .distance(protected.position)
                    .total_cmp(&b.position.distance(protected.position))
                    .then(a.id.cmp(&b.id))
            })
            .map(|c| {
                let dx = c.position.x - protected.position.x;
                let dz = c.position.z - protected.position.z;
                let d = dx.hypot(dz);
                if d > 0.001 {
                    (dx / d, dz / d)
                } else {
                    (-forward.0, -forward.1)
                }
            })
            .unwrap_or((-forward.0, -forward.1));
        let arrival_region = match order.success {
            SuccessCondition::Reach { region } if region.contains(center) => {
                center = region.center;
                self.report.final_settlement = true;
                Some(Region {
                    center: region.center,
                    radius: (region.radius - FINAL_SETTLEMENT_INSET).max(0.0),
                })
            }
            _ => None,
        };
        // Match the downstream CombatPositioner rather than asking it to
        // re-spread a tighter escort and invalidate the column's own geometry.
        let spacing = settlement_spacing(snapshot);
        let max_radius = units
            .values()
            .map(|u| {
                snapshot
                    .profiles
                    .get(&u.definition)
                    .map_or(16.0, |p| p.combat.radius.max(8.0))
            })
            .fold(0.0, f32::max);
        let outer_count = units.len().saturating_sub(1).max(1);
        let ring_radius = spacing.max(2.0 * max_radius + 8.0).max(if outer_count > 2 {
            spacing / (2.0 * (std::f32::consts::PI / outer_count as f32).sin())
        } else {
            spacing
        }) + 0.02;
        let terminal_bearing =
            (order.region.center.z - order.rally.z).atan2(order.region.center.x - order.rally.x);
        let mut terminal_rank = 0;
        // Match downstream fixed reservations: own factories, sensors,
        // garrisons and other non-cohort members never become vacant merely
        // because this executor has no movement authority over them.
        let mut reserved: Vec<(Point2, f32)> = snapshot
            .units
            .iter()
            .filter(|u| u.active && u.health > 0.0 && !units.contains_key(&u.id))
            .map(|u| {
                self.report.fixed_reservations.insert(u.id, u.position);
                let radius = snapshot
                    .profiles
                    .get(&u.definition)
                    .map_or(16.0, |p| p.combat.radius.max(8.0));
                (u.position, radius)
            })
            .collect();
        let mut rank = 0usize;
        // Protected first, then escort, support, screen. Sorted IDs make stable
        // stations independent of proposal and roster iteration order.
        let mut members: Vec<_> = self.roles.iter().map(|(&id, &role)| (id, role)).collect();
        members.sort_by_key(|(id, role)| (role_rank(*role), *id));
        for (id, role) in members {
            let unit = units[&id];
            let radius = snapshot
                .profiles
                .get(&unit.definition)
                .map_or(16.0, |p| p.combat.radius.max(8.0));
            let extent = (unit.range * 0.35).clamp(48.0, 100.0).max(spacing + 0.02);
            let offset = if arrival_region.is_some() && role != WithdrawalRole::Protected {
                let angle = terminal_bearing
                    + std::f32::consts::TAU * terminal_rank as f32 / outer_count as f32;
                terminal_rank += 1;
                (angle.cos() * ring_radius, angle.sin() * ring_radius)
            } else {
                match role {
                    WithdrawalRole::Protected => (0.0, 0.0),
                    WithdrawalRole::Escort => {
                        (rear.0 * (spacing + 0.02), rear.1 * (spacing + 0.02))
                    }
                    WithdrawalRole::Support => {
                        (lateral.0 * (spacing + 0.02), lateral.1 * (spacing + 0.02))
                    }
                    WithdrawalRole::Screen => {
                        let sign = if rank.is_multiple_of(2) { 1.0 } else { -1.0 };
                        rank += 1;
                        (
                            lateral.0 * extent * sign - forward.0 * 20.0,
                            lateral.1 * extent * sign - forward.1 * 20.0,
                        )
                    }
                }
            };
            let desired = Point2::new(center.x + offset.0, center.z + offset.1);
            let station = station(
                desired,
                center,
                protected.position,
                unit,
                radius,
                order,
                snapshot,
                arrival_region,
                spacing,
                &reserved,
            );
            if let Some(at) = station {
                reserved.push((at, radius));
                self.report.stations.insert(id, at);
            } else {
                // An unavailable spaced, legal station is a hold and an
                // escalation, never a license to send the screen to rally.
                reserved.push((unit.position, radius));
                self.report.held.push(id);
                self.escalate(WithdrawalEscalation::StationBlocked);
            }
        }
        for proposal in &mut commands {
            let id = proposal.command.unit();
            if proposal.mission != Some(order.key())
                || proposal.valid_until <= snapshot.tick
                || !units.contains_key(&id)
            {
                continue;
            }
            if self.report.final_settlement
                && matches!(
                    proposal.command,
                    CoreCommand::CancelOrders { .. }
                        | CoreCommand::CombatIntent {
                            destination: None,
                            target: None,
                            ..
                        }
                )
            {
                // Parent Reposition + ChangeFormation remains active before
                // group Reach completion. Settle earlier per-unit arrivals
                // into the final cohort rather than tethering it to a stop at
                // the edge of Reach. Completion still bypasses this layer.
                if let Some(&at) = self.report.stations.get(&id) {
                    proposal.command = CoreCommand::CombatIntent {
                        unit: id,
                        destination: Some(at),
                        target: None,
                        pursuit: false,
                    };
                    self.report.resumed_for_settlement.push(id);
                }
                continue;
            }
            if let CoreCommand::CombatIntent {
                destination,
                pursuit,
                target,
                ..
            } = &mut proposal.command
            {
                // Outside explicit active final settlement, cleared movements
                // remain cleared. Targeted attacks always retain their owner.
                if destination.is_none() || target.is_some() {
                    continue;
                }
                *destination = self.report.stations.get(&id).copied();
                *pursuit = false;
            }
        }
        commands
    }

    /// Current legal evidence only: command-derived stations, holds and routes have not been observed.
    /// Runs the shared prefix on a copy of actual state; progress/watch and last_report remain unchanged.
    pub fn observe_current(&self, order: &MissionOrder, snapshot: &ActorSnapshot,
        controlled: &[UnitId], completed: bool, mode: OrderlyWithdrawalMode,
    ) -> CurrentWithdrawalObservation {
        let mut view = self.clone();
        let _ = view.observe_prefix(order, snapshot, controlled, completed, mode);
        CurrentWithdrawalObservation { report: view.report }
    }

    fn observe_prefix<'a>(&mut self, order: &MissionOrder, snapshot: &'a ActorSnapshot,
        controlled: &[UnitId], completed: bool, mode: OrderlyWithdrawalMode,
    ) -> Option<(BTreeMap<UnitId, &'a OwnUnit>, UnitId)> {
        self.report = OrderlyWithdrawalReport {
            mission: Some(order.key()),
            tick: snapshot.tick,
            emergency_release_requires_parent: true,
            ticks_to_deadline: order.deadline.0.saturating_sub(snapshot.tick.0),
            ..Default::default()
        };
        if self.mission != Some(order.key()) {
            self.mission = Some(order.key());
            self.roles.clear();
            self.progress = None;
        }
        if mode == OrderlyWithdrawalMode::Legacy
            || completed
            || order.kind != MissionKind::Withdraw
            || !order.deviations.contains(&PermittedDeviation::Reposition)
            || !order
                .deviations
                .contains(&PermittedDeviation::ChangeFormation)
            || order.validate(snapshot.tick).is_err()
            || snapshot.validate().is_err()
        {
            return None;
        }
        let controlled: BTreeSet<_> = controlled.iter().copied().collect();
        let units: BTreeMap<_, _> = snapshot
            .units
            .iter()
            .filter(|u| {
                controlled.contains(&u.id)
                    && u.active
                    && u.health > 0.0
                    && u.role == UnitRole::Combat
            })
            .map(|u| (u.id, u))
            .collect();
        if units.is_empty() {
            return None;
        }
        self.report.active = true;
        if self
            .roles
            .iter()
            .any(|(id, role)| *role == WithdrawalRole::Protected && !units.contains_key(id))
        {
            self.escalate(WithdrawalEscalation::ProtectedUnavailable);
        }
        self.assign_roles(&units);
        self.report.roles = self.roles.clone();
        self.evidence(snapshot, &units);
        let Some((&protected_id, _)) = self
            .roles
            .iter()
            .find(|(_, role)| **role == WithdrawalRole::Protected)
        else {
            return None;
        };
        let protected = units[&protected_id];
        self.report.protected_health_fraction = Some(protected.health / protected.max_health);
        if protected.speed <= 0.0 {
            self.escalate(WithdrawalEscalation::ProtectedImmobile);
        }
        let protected_arrived = match order.success {
            SuccessCondition::Reach { region } => region.contains(protected.position),
            _ => protected.position.distance(order.rally) <= 32.0,
        };
        match self.progress {
            Some((id, at, since))
                if id == protected_id && protected.position.distance(at) < PROGRESS_DISTANCE =>
            {
                if snapshot.tick.0.saturating_sub(since.0) >= STALL_TICKS && !protected_arrived {
                    self.escalate(WithdrawalEscalation::ProtectedStalled);
                }
            }
            _ => self.progress = Some((protected_id, protected.position, snapshot.tick)),
        }
        Some((units, protected_id))
    }

    fn escalate(&mut self, reason: WithdrawalEscalation) {
        if !self.report.escalations.contains(&reason) {
            self.report.escalations.push(reason);
        }
    }

    fn assign_roles(&mut self, units: &BTreeMap<UnitId, &OwnUnit>) {
        self.roles.retain(|id, _| units.contains_key(id));
        if !self
            .roles
            .values()
            .any(|role| *role == WithdrawalRole::Protected)
            && let Some(unit) = units.values().max_by(|a, b| {
                a.range
                    .total_cmp(&b.range)
                    .then(b.speed.total_cmp(&a.speed))
                    .then(b.id.cmp(&a.id))
            })
        {
            self.roles.insert(unit.id, WithdrawalRole::Protected);
        }
        let protected = self
            .roles
            .iter()
            .find(|(_, role)| **role == WithdrawalRole::Protected)
            .map(|(id, _)| units[id]);
        let protected_speed = protected.map_or(0.0, |u| u.speed);
        let protected_range = protected.map_or(0.0, |u| u.range);
        if !self
            .roles
            .values()
            .any(|role| *role == WithdrawalRole::Escort)
            && let Some(unit) = units
                .values()
                .filter(|u| self.roles.get(&u.id) != Some(&WithdrawalRole::Protected))
                .max_by(|a, b| {
                    a.health
                        .total_cmp(&b.health)
                        .then(a.max_health.total_cmp(&b.max_health))
                        .then(b.id.cmp(&a.id))
                })
        {
            self.roles.insert(unit.id, WithdrawalRole::Escort);
        }
        for unit in units.values() {
            self.roles.entry(unit.id).or_insert(
                if unit.speed >= protected_speed * 1.5
                    && unit.speed > protected_speed
                    && unit.range <= protected_range * 0.6
                {
                    WithdrawalRole::Screen
                } else {
                    WithdrawalRole::Support
                },
            );
        }
        if !self
            .roles
            .values()
            .any(|role| *role == WithdrawalRole::Escort)
        {
            self.escalate(WithdrawalEscalation::NoEscort);
        }
    }

    fn evidence(&mut self, snapshot: &ActorSnapshot, units: &BTreeMap<UnitId, &OwnUnit>) {
        for unit in units.values() {
            self.report.own_remaining_health += unit.health;
            if let Some(profile) = snapshot.profiles.get(&unit.definition) {
                self.report.controlled_resource_value =
                    self.report.controlled_resource_value.plus(profile.cost);
                self.report.own_nominal_dps += profile.combat.nominal_dps;
            } else {
                self.report.missing_own_profiles += 1;
            }
        }
        if self.report.missing_own_profiles > 0 {
            self.escalate(WithdrawalEscalation::MissingCapabilities);
        }
        for contact in snapshot.current_contacts() {
            if let Some(profile) = snapshot.profile_for_contact(contact) {
                self.report.known_hostile_nominal_dps += profile.combat.nominal_dps;
                if units.values().any(|u| {
                    u.position.distance(contact.position)
                        <= profile.range + contact.position_error + 36.0
                }) {
                    self.escalate(WithdrawalEscalation::ObservedPressure);
                }
            } else {
                self.report.unknown_current_contacts += 1;
            }
        }
        if self.report.unknown_current_contacts > 0 {
            self.escalate(WithdrawalEscalation::UnknownForce);
        }
        if self.report.ticks_to_deadline <= STALL_TICKS {
            self.escalate(WithdrawalEscalation::DeadlinePressure);
        }
    }
}

fn role_rank(role: WithdrawalRole) -> u8 {
    match role {
        WithdrawalRole::Protected => 0,
        WithdrawalRole::Escort => 1,
        WithdrawalRole::Support => 2,
        WithdrawalRole::Screen => 3,
    }
}

#[allow(clippy::too_many_arguments)]
fn station(
    desired: Point2,
    center: Point2,
    anchor: Point2,
    unit: &OwnUnit,
    radius: f32,
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    arrival: Option<Region>,
    spacing: f32,
    reserved: &[(Point2, f32)],
) -> Option<Point2> {
    // Search alternatives also covers map/authorization edges and narrow goal
    // regions. Native terrain remains authoritative; a stall requests parent help.
    let candidates = std::iter::once(desired).chain((0..48).map(|i| {
        let angle = std::f32::consts::TAU * (i % 16) as f32 / 16.0;
        let distance = spacing + 0.02 + (i / 16) as f32 * 40.0;
        Point2::new(
            center.x + angle.cos() * distance,
            center.z + angle.sin() * distance,
        )
    }));
    candidates
        .filter_map(|point| {
            let margin = radius.max(32.0);
            if snapshot.map_size.x < 2.0 * margin || snapshot.map_size.z < 2.0 * margin {
                return None;
            }
            let mut point = order.region.constrain(point);
            point = Point2::new(
                point.x.clamp(margin, snapshot.map_size.x - margin),
                point.z.clamp(margin, snapshot.map_size.z - margin),
            );
            if let Some(region) = arrival {
                point = region.constrain(point);
            }
            if !order.region.contains(point)
                // Region::constrain uses f32 projection and may round a few
                // microunits outside the declared final-settlement inset.
                // Keep that boundary strict, as with downstream pair checks.
                || arrival.is_some_and(|region| {
                    (f64::from(point.x) - f64::from(region.center.x))
                        .hypot(f64::from(point.z) - f64::from(region.center.z))
                        > f64::from(region.radius)
                })
                || point.x < margin
                || point.z < margin
                || point.x > snapshot.map_size.x - margin
                || point.z > snapshot.map_size.z - margin
                || point.distance(anchor) > ENVELOPE
                || reserved.iter().any(|(other, r)| {
                    (f64::from(point.x) - f64::from(other.x))
                        .hypot(f64::from(point.z) - f64::from(other.z))
                        < f64::from(spacing.max(radius + r + 8.0))
                })
                || !route_not_worse(unit.position, point, snapshot)
            {
                return None;
            }
            Some(point)
        })
        .next()
}

fn route_not_worse(start: Point2, end: Point2, snapshot: &ActorSnapshot) -> bool {
    snapshot.current_contacts().all(|contact| {
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            return true;
        };
        let delta = (end.x - start.x, end.z - start.z);
        let length2 = delta.0 * delta.0 + delta.1 * delta.1;
        let t = if length2 <= 0.001 {
            0.0
        } else {
            (((contact.position.x - start.x) * delta.0 + (contact.position.z - start.z) * delta.1)
                / length2)
                .clamp(0.0, 1.0)
        };
        let closest = Point2::new(start.x + delta.0 * t, start.z + delta.1 * t);
        let envelope = profile.range + contact.position_error + 36.0;
        let limit = envelope.min(start.distance(contact.position));
        closest.distance(contact.position) + 1.0 >= limit
    })
}
