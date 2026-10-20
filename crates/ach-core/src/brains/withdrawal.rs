//! Bounded, observation-legal local navigation for an authorized withdrawal.
//!
//! The navigator leaves the mission's rally unchanged. Before arrival it may
//! insert one stable waypoint around a currently identified line-of-sight
//! threat that intersects the route. After the parent reports Reach complete,
//! it may send threatened combat units a bounded distance away from known
//! pursuers and then cancel their movement once safe.
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const ROUTE_MARGIN: f32 = 36.0;
const WAYPOINT_ARRIVAL: f32 = 24.0;
const ESCAPE_DISTANCE: f32 = 160.0;
const ESCAPE_SAMPLES: usize = 16;

/// Pre-arrival route choice used by the withdrawal navigator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithdrawalApproach {
    #[default]
    ThreatAware,
    Direct,
}

impl WithdrawalApproach {
    pub fn is_threat_aware(&self) -> bool {
        *self == Self::ThreatAware
    }
}

#[derive(Clone, Copy)]
struct Threat {
    position: Point2,
    range: f32,
}

/// Stateful local waypoint smoothing for one active withdrawal revision.
#[derive(Default)]
pub struct WithdrawalNavigator {
    mission: Option<MissionKey>,
    waypoints: BTreeMap<UnitId, (Point2, Point2)>,
    escaped: BTreeSet<UnitId>,
}

impl WithdrawalNavigator {
    /// Returns the active intermediate or post-completion escape waypoint for
    /// a unit, if the most recent command was redirected.
    pub fn last_waypoint(&self, unit: UnitId) -> Option<Point2> {
        self.waypoints.get(&unit).map(|(_, waypoint)| *waypoint)
    }

    /// Redirects only authorized withdrawal movement. Proposal identity and
    /// lease metadata are preserved. Current threat data is restricted to
    /// identified line-of-sight contacts with a supplied finite profile.
    pub fn redirect(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        completed: bool,
        commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        self.redirect_with_approach(
            order,
            snapshot,
            completed,
            WithdrawalApproach::ThreatAware,
            commands,
        )
    }

    /// Redirects authorized withdrawal movement with a selectable pre-arrival
    /// route choice. Direct mode retains the same post-Reach escape behavior.
    pub fn redirect_with_approach(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        completed: bool,
        approach: WithdrawalApproach,
        commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        let key = order.key();
        if self.mission != Some(key) {
            self.mission = Some(key);
            self.waypoints.clear();
            self.escaped.clear();
        }
        if order.kind != MissionKind::Withdraw
            || !order.deviations.contains(&PermittedDeviation::Reposition)
            || snapshot.validate().is_err()
            || order.validate(snapshot.tick).is_err()
        {
            return commands;
        }

        self.waypoints
            .retain(|unit, _| snapshot.own(*unit).is_some_and(|u| u.active));
        self.escaped
            .retain(|unit| snapshot.own(*unit).is_some_and(|u| u.active));
        let threats = legal_threats(snapshot);
        commands
            .into_iter()
            .map(|mut proposal| {
                let unit_id = proposal.command.unit();
                let Some(unit) = snapshot
                    .own(unit_id)
                    .filter(|u| u.active && u.health > 0.0 && u.role == UnitRole::Combat)
                else {
                    return proposal;
                };

                if completed {
                    if self.escaped.contains(&unit_id) {
                        if let Some((_, waypoint)) = self.waypoints.get(&unit_id).copied()
                            && unit.position.distance(waypoint) > WAYPOINT_ARRIVAL
                        {
                            proposal.command = movement(unit_id, waypoint);
                            return proposal;
                        }
                        self.waypoints.remove(&unit_id);
                        if threatened(unit.position, &threats)
                            && let Some(escape) = escape_point(
                                unit.position,
                                order.region,
                                snapshot.map_size,
                                &threats,
                            )
                        {
                            self.waypoints.insert(unit_id, (order.rally, escape));
                            proposal.command = movement(unit_id, escape);
                            return proposal;
                        }
                        // Keep the post-Reach escape latched: the unit has
                        // already withdrawn, so a later executor proposal
                        // toward the original rally must not send it back.
                        proposal.command = CoreCommand::CancelOrders { unit: unit_id };
                        return proposal;
                    }
                    if threatened(unit.position, &threats)
                        && let Some(escape) =
                            escape_point(unit.position, order.region, snapshot.map_size, &threats)
                    {
                        self.escaped.insert(unit_id);
                        self.waypoints.insert(unit_id, (order.rally, escape));
                        proposal.command = movement(unit_id, escape);
                    }
                    return proposal;
                }

                if approach == WithdrawalApproach::Direct {
                    // This unit's route choice changed. Drop only its stale
                    // threat-aware waypoint; keep other squad units intact.
                    self.waypoints.remove(&unit_id);
                    return proposal;
                }

                match proposal.command.clone() {
                    CoreCommand::CombatIntent {
                        destination: Some(goal),
                        ..
                    } => {
                        if goal.distance(order.rally) > WAYPOINT_ARRIVAL {
                            self.waypoints.remove(&unit_id);
                            return proposal;
                        }
                        if let Some((old_goal, waypoint)) = self.waypoints.get(&unit_id).copied() {
                            if old_goal.distance(goal) <= 4.0
                                && unit.position.distance(waypoint) > WAYPOINT_ARRIVAL
                                && route_clear(unit.position, waypoint, &threats)
                                && route_clear(waypoint, goal, &threats)
                            {
                                proposal.command = movement(unit_id, waypoint);
                                return proposal;
                            }
                            self.waypoints.remove(&unit_id);
                        }
                        if route_clear(unit.position, goal, &threats) {
                            return proposal;
                        }
                        if let Some(waypoint) = detour(
                            unit.position,
                            goal,
                            order.region,
                            snapshot.map_size,
                            &threats,
                        ) {
                            self.waypoints.insert(unit_id, (goal, waypoint));
                            proposal.command = movement(unit_id, waypoint);
                        }
                        proposal
                    }
                    CoreCommand::CancelOrders { unit: id } => {
                        if threatened(unit.position, &threats)
                            && let Some(rally) =
                                bounded(order.rally, order.region, snapshot.map_size)
                        {
                            proposal.command = movement(id, rally);
                        }
                        proposal
                    }
                    _ => proposal,
                }
            })
            .collect()
    }
}

fn movement(unit: UnitId, destination: Point2) -> CoreCommand {
    CoreCommand::CombatIntent {
        unit,
        destination: Some(destination),
        target: None,
        pursuit: false,
    }
}

fn legal_threats(snapshot: &ActorSnapshot) -> Vec<Threat> {
    let mut threats: Vec<_> = snapshot
        .current_contacts()
        .filter(|contact| contact.visibility == Visibility::LineOfSight)
        .filter_map(|contact| {
            let profile = snapshot.profile_for_contact(contact)?;
            (profile.range.is_finite() && profile.range > 0.0).then_some(Threat {
                position: contact.position,
                range: profile.range,
            })
        })
        .collect();
    threats.sort_by(|a, b| {
        a.position
            .x
            .total_cmp(&b.position.x)
            .then(a.position.z.total_cmp(&b.position.z))
            .then(a.range.total_cmp(&b.range))
    });
    threats
}

fn danger_radius(threat: Threat) -> f32 {
    threat.range + ROUTE_MARGIN
}

fn threatened(point: Point2, threats: &[Threat]) -> bool {
    threats
        .iter()
        .any(|threat| point.distance(threat.position) <= danger_radius(*threat))
}

fn closest_on_segment(point: Point2, start: Point2, end: Point2) -> (Point2, f32) {
    let dx = end.x - start.x;
    let dz = end.z - start.z;
    let length2 = dx * dx + dz * dz;
    let t = if length2 <= 0.001 {
        0.0
    } else {
        (((point.x - start.x) * dx + (point.z - start.z) * dz) / length2).clamp(0.0, 1.0)
    };
    (Point2::new(start.x + dx * t, start.z + dz * t), t)
}

fn segment_distance(point: Point2, start: Point2, end: Point2) -> f32 {
    closest_on_segment(point, start, end).0.distance(point)
}

fn route_clear(start: Point2, end: Point2, threats: &[Threat]) -> bool {
    threats.iter().all(|threat| {
        let radius = danger_radius(*threat);
        let start_distance = start.distance(threat.position);
        let end_distance = end.distance(threat.position);
        // If a unit starts or finishes inside a threat envelope, allow the
        // endpoint's existing exposure but reject routes that pass closer.
        let limit = radius.min(start_distance).min(end_distance);
        segment_distance(threat.position, start, end) + 1.0 >= limit
    })
}

fn bounded(point: Point2, region: Region, map_size: Point2) -> Option<Point2> {
    if !point.finite()
        || !region.valid()
        || !map_size.finite()
        || map_size.x <= 0.0
        || map_size.z <= 0.0
    {
        return None;
    }
    let inset = 32.0_f32.min(map_size.x.min(map_size.z) * 0.25);
    let map_min = Point2::new(inset, inset);
    let map_max = Point2::new(map_size.x - inset, map_size.z - inset);
    let mut candidate = point;
    for _ in 0..4 {
        candidate = region.constrain(candidate);
        candidate = Point2::new(
            candidate.x.clamp(map_min.x, map_max.x),
            candidate.z.clamp(map_min.z, map_max.z),
        );
        if region.contains(candidate) {
            return Some(candidate);
        }
    }
    None
}

fn detour(
    start: Point2,
    goal: Point2,
    region: Region,
    map_size: Point2,
    threats: &[Threat],
) -> Option<Point2> {
    let (blocker, projection, _t) = threats
        .iter()
        .copied()
        .filter_map(|threat| {
            let (closest, t) = closest_on_segment(threat.position, start, goal);
            (closest.distance(threat.position) < danger_radius(threat))
                .then_some((threat, closest, t))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2))?;
    let dx = goal.x - start.x;
    let dz = goal.z - start.z;
    let length = dx.hypot(dz);
    if length <= 0.001 {
        return None;
    }
    let normal = (-dz / length, dx / length);
    let offset = danger_radius(blocker) + 40.0;
    // The projected center gives the conventional perpendicular bypass.
    // The threat center also matters near a segment endpoint: centering the
    // waypoint there can avoid a long backtrack around a threat ahead of the
    // withdrawing unit. Both candidates still pass the same geometry checks.
    [projection, blocker.position]
        .into_iter()
        .flat_map(|center| {
            [1.0_f32, -1.0].into_iter().filter_map(move |side| {
                let raw = Point2::new(
                    center.x + normal.0 * offset * side,
                    center.z + normal.1 * offset * side,
                );
                let waypoint = bounded(raw, region, map_size)?;
                (waypoint.distance(start) > WAYPOINT_ARRIVAL
                    && waypoint.distance(goal) > WAYPOINT_ARRIVAL
                    && route_clear(start, waypoint, threats)
                    && route_clear(waypoint, goal, threats))
                .then_some(waypoint)
            })
        })
        .min_by(|a, b| {
            (start.distance(*a) + a.distance(goal))
                .total_cmp(&(start.distance(*b) + b.distance(goal)))
                .then(a.x.total_cmp(&b.x))
                .then(a.z.total_cmp(&b.z))
        })
}

fn escape_point(
    start: Point2,
    region: Region,
    map_size: Point2,
    threats: &[Threat],
) -> Option<Point2> {
    if threats.is_empty() {
        return None;
    }
    let mut directions = Vec::with_capacity(ESCAPE_SAMPLES + 1);
    let away = threats.iter().fold((0.0_f32, 0.0_f32), |sum, threat| {
        let dx = start.x - threat.position.x;
        let dz = start.z - threat.position.z;
        let length = dx.hypot(dz);
        if length > 0.001 {
            (sum.0 + dx / length, sum.1 + dz / length)
        } else {
            sum
        }
    });
    let away_length = away.0.hypot(away.1);
    if away_length > 0.001 {
        directions.push((away.0 / away_length, away.1 / away_length));
    }
    for index in 0..ESCAPE_SAMPLES {
        let angle = std::f32::consts::TAU * index as f32 / ESCAPE_SAMPLES as f32;
        directions.push((angle.cos(), angle.sin()));
    }
    directions
        .into_iter()
        .filter_map(|direction| {
            let candidate = bounded(
                Point2::new(
                    start.x + direction.0 * ESCAPE_DISTANCE,
                    start.z + direction.1 * ESCAPE_DISTANCE,
                ),
                region,
                map_size,
            )?;
            (candidate.distance(start) > WAYPOINT_ARRIVAL).then_some((candidate, direction))
        })
        .max_by(|(a, da), (b, db)| {
            let clearance = |point: Point2| {
                threats
                    .iter()
                    .map(|threat| point.distance(threat.position) - danger_radius(*threat))
                    .fold(f32::INFINITY, f32::min)
            };
            clearance(*a)
                .total_cmp(&clearance(*b))
                .then((da.0 * away.0 + da.1 * away.1).total_cmp(&(db.0 * away.0 + db.1 * away.1)))
                .then_with(|| b.x.total_cmp(&a.x))
                .then_with(|| b.z.total_cmp(&a.z))
        })
        .map(|(point, _)| point)
}
