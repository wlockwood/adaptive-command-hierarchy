use crate::navigation::{ExecutionIntent, NavigationRedirect, NavigationRedirectReason};
use crate::*;
use std::f32;

/// Stateless route assistance for named RAID/Destroy orders.
///
/// This implements the tested ACH-508 H1 lane check: an identified LOS
/// combat contact that outranges neither the active friendly combat force nor
/// its global maximum causes a lateral waypoint when the direct segment comes
/// within `contact range + 20`. The 20-unit margin and 32-unit map/authority
/// inset are qualified only for the synthetic MiniBAR mover used by that
/// probe; they do not guarantee braking or safe routing for other movers/maps.
pub struct AssaultNavigator;

impl AssaultNavigator {
    /// Redirect only matching combat-intent proposals for an active, valid,
    /// named RAID/Destroy order that explicitly permits repositioning.
    pub fn redirect(
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        Self::redirect_with_intent(order, snapshot, ExecutionIntent::Assault, commands)
    }

    /// Redirects only commands issued with assault intent. Regroup, withdrawal,
    /// hold, and support movement keep their original destinations.
    pub fn redirect_with_intent(
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        intent: ExecutionIntent,
        commands: Vec<CommandProposal>,
    ) -> Vec<CommandProposal> {
        Self::redirect_reported(order, snapshot, intent, commands).0
    }

    /// Redirects assault commands and returns a record for every changed
    /// destination, including the contact and range that caused the detour.
    pub fn redirect_reported(
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        intent: ExecutionIntent,
        commands: Vec<CommandProposal>,
    ) -> (Vec<CommandProposal>, Vec<NavigationRedirect>) {
        if intent != ExecutionIntent::Assault {
            return (commands, Vec::new());
        }
        if snapshot.validate().is_err()
            || order.validate(snapshot.tick).is_err()
            || order.kind != MissionKind::Raid
            || !order.deviations.contains(&PermittedDeviation::Reposition)
        {
            return (commands, Vec::new());
        }
        let Some(target) = order.target else {
            return (commands, Vec::new());
        };
        if !matches!(order.success, SuccessCondition::Destroy { target: success_target } if success_target == target)
        {
            return (commands, Vec::new());
        }

        let cap = snapshot
            .units
            .iter()
            .filter(|unit| unit.active && unit.role == UnitRole::Combat)
            .map(|unit| unit.range)
            .fold(0.0_f32, f32::max);
        if !cap.is_finite() || cap <= 0.0 {
            return (commands, Vec::new());
        }

        let inset = 32.0_f32.min(snapshot.map_size.x.min(snapshot.map_size.z) * 0.25);
        let map_min = Point2::new(inset, inset);
        let map_max = Point2::new(snapshot.map_size.x - inset, snapshot.map_size.z - inset);
        let guarded_region = Region {
            center: order.region.center,
            radius: order.region.radius - 32.0,
        };
        if guarded_region.radius < 0.0 || map_min.x > map_max.x || map_min.z > map_max.z {
            return (commands, Vec::new());
        }

        let mut redirects = Vec::new();
        let commands = commands
            .into_iter()
            .map(|mut proposal| {
                if proposal.mission != Some(order.key()) {
                    return proposal;
                }
                let CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } = &mut proposal.command
                else {
                    return proposal;
                };
                let Some(own) = snapshot
                    .own(*unit)
                    .filter(|own| own.active && own.role == UnitRole::Combat)
                else {
                    return proposal;
                };
                let original_destination = *goal;
                let Some(candidate) = lateral_waypoint(*goal, own.position, snapshot, target, cap)
                    .and_then(|candidate| {
                        legal_waypoint(candidate.point, guarded_region, map_min, map_max)
                            .map(|point| (candidate, point))
                    })
                else {
                    return proposal;
                };
                let (candidate, redirected) = candidate;
                *goal = redirected;
                redirects.push(NavigationRedirect {
                    proposal_id: proposal.id,
                    unit: own.id,
                    intent,
                    threat: candidate.threat,
                    threat_range: candidate.threat_range,
                    original_destination,
                    actual_destination: redirected,
                    reason: NavigationRedirectReason::AvoidEnemyWeaponRange,
                });
                proposal
            })
            .collect();
        (commands, redirects)
    }
}

/// Stateful lateral-side preference layered on top of the stateless assault
/// redirector. Geometry and legality are still recomputed for every snapshot;
/// this only stabilizes near-tie choices around the same threat and goal.
#[derive(Default)]
pub struct PersistentAssaultNavigator {
    preferences: Vec<DetourPreference>,
}

struct DetourPreference {
    unit: UnitId,
    owner: ControllerId,
    epoch: u64,
    mission: MissionKey,
    target: UnitId,
    threat: UnitId,
    goal: Point2,
    waypoint: Point2,
    expires: Tick,
}

impl PersistentAssaultNavigator {
    /// Revoke a squad's prior detour when its plan changes, including ticks
    /// where no unit proposal is due. Other squads keep their preferences.
    pub fn set_intent(&mut self, units: &[UnitId], intent: ExecutionIntent) {
        if intent != ExecutionIntent::Assault {
            self.preferences
                .retain(|preference| !units.contains(&preference.unit));
        }
    }
    /// Redirect assault commands while retaining a per-unit lateral preference
    /// for the same mission authority, target, threat, and nearby goal.
    pub fn redirect_reported(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        intent: ExecutionIntent,
        commands: Vec<CommandProposal>,
    ) -> (Vec<CommandProposal>, Vec<NavigationRedirect>) {
        if intent != ExecutionIntent::Assault {
            for proposal in &commands {
                self.preferences
                    .retain(|preference| preference.unit != proposal.command.unit());
            }
            return (commands, Vec::new());
        }
        if snapshot.validate().is_err() || order.validate(snapshot.tick).is_err() {
            self.preferences.clear();
            return (commands, Vec::new());
        }
        let Some(target) = order.target else {
            self.preferences.clear();
            return (commands, Vec::new());
        };
        if order.kind != MissionKind::Raid
            || !order.deviations.contains(&PermittedDeviation::Reposition)
            || !matches!(order.success, SuccessCondition::Destroy { target: success_target } if success_target == target)
        {
            self.preferences.clear();
            return (commands, Vec::new());
        }

        let cap = snapshot
            .units
            .iter()
            .filter(|unit| unit.active && unit.role == UnitRole::Combat)
            .map(|unit| unit.range)
            .fold(0.0_f32, f32::max);
        if !cap.is_finite() || cap <= 0.0 {
            self.preferences.clear();
            return (commands, Vec::new());
        }
        let inset = 32.0_f32.min(snapshot.map_size.x.min(snapshot.map_size.z) * 0.25);
        let map_min = Point2::new(inset, inset);
        let map_max = Point2::new(snapshot.map_size.x - inset, snapshot.map_size.z - inset);
        let guarded_region = Region {
            center: order.region.center,
            radius: order.region.radius - 32.0,
        };
        if guarded_region.radius < 0.0 || map_min.x > map_max.x || map_min.z > map_max.z {
            self.preferences.clear();
            return (commands, Vec::new());
        }

        self.preferences.retain(|preference| {
            preference.expires > snapshot.tick
                && snapshot
                    .own(preference.unit)
                    .is_some_and(|unit| unit.active)
        });

        let mut redirects = Vec::new();
        let commands = commands
            .into_iter()
            .map(|mut proposal| {
                if proposal.mission != Some(order.key()) {
                    return proposal;
                }
                let CoreCommand::CombatIntent {
                    unit,
                    destination: Some(goal),
                    ..
                } = &mut proposal.command
                else {
                    return proposal;
                };
                let unit_id = *unit;
                let Some(own) = snapshot
                    .own(unit_id)
                    .filter(|own| own.active && own.role == UnitRole::Combat)
                else {
                    self.preferences.retain(|p| p.unit != unit_id);
                    return proposal;
                };
                let original_destination = *goal;
                let Some(candidates) =
                    lateral_candidates(*goal, own.position, snapshot, target, cap)
                else {
                    self.preferences.retain(|p| p.unit != unit_id);
                    return proposal;
                };
                let legal = [candidates.0, candidates.1]
                    .into_iter()
                    .filter_map(|candidate| {
                        legal_waypoint(candidate.point, guarded_region, map_min, map_max)
                            .map(|point| (candidate, point))
                    })
                    // Projection into map/authority bounds must not erase the
                    // qualified 10% clearance beyond the threat envelope.
                    .filter(|(candidate, point)| {
                        point.distance(candidate.threat_position) + 0.01
                            >= (candidate.threat_range + 20.0) * 1.1
                    })
                    .collect::<Vec<_>>();
                if legal.is_empty() {
                    self.preferences.retain(|p| p.unit != unit_id);
                    return proposal;
                }

                let owner = proposal.owner;
                let epoch = proposal.epoch;
                self.preferences.retain(|p| {
                    p.unit != unit_id
                        || (p.owner == owner
                            && p.epoch == epoch
                            && p.mission == order.key()
                            && p.target == target)
                });
                let previous = self.preferences.iter().position(|p| {
                    p.unit == unit_id
                        && p.owner == owner
                        && p.epoch == epoch
                        && p.mission == order.key()
                        && p.target == target
                        && p.threat == candidates.0.threat
                        && p.goal.distance(original_destination) <= 64.0
                });

                // Pick the shortest currently legal candidate as the default.
                // If a matching preference exists, retain its nearest current
                // candidate unless the opposite route saves more than 64 units.
                let mut chosen_idx = if route_cost(own.position, legal[0].1, *goal)
                    <= route_cost(own.position, legal.last().unwrap().1, *goal)
                {
                    0
                } else {
                    legal.len() - 1
                };
                if let Some(index) = previous {
                    let pref = &self.preferences[index];
                    if pref.threat == candidates.0.threat {
                        let nearest = legal
                            .iter()
                            .enumerate()
                            .min_by(|(_, a), (_, b)| {
                                a.1.distance(pref.waypoint)
                                    .total_cmp(&b.1.distance(pref.waypoint))
                            })
                            .map(|(i, _)| i)
                            .unwrap_or(chosen_idx);
                        let alternative = if legal.len() > 1 {
                            if nearest == 0 { legal.len() - 1 } else { 0 }
                        } else {
                            nearest
                        };
                        if alternative != nearest
                            && route_cost(own.position, legal[alternative].1, *goal) + 64.0
                                < route_cost(own.position, legal[nearest].1, *goal)
                        {
                            chosen_idx = alternative;
                        } else {
                            chosen_idx = nearest;
                        }
                    }
                }

                let (candidate, redirected) = legal[chosen_idx];
                self.preferences.retain(|p| p.unit != unit_id);
                self.preferences.push(DetourPreference {
                    unit: unit_id,
                    owner,
                    epoch,
                    mission: order.key(),
                    target,
                    threat: candidate.threat,
                    goal: original_destination,
                    waypoint: redirected,
                    expires: Tick(order.expires.0.min(proposal.valid_until.0)),
                });
                *goal = redirected;
                redirects.push(NavigationRedirect {
                    proposal_id: proposal.id,
                    unit: own.id,
                    intent,
                    threat: candidate.threat,
                    threat_range: candidate.threat_range,
                    original_destination,
                    actual_destination: redirected,
                    reason: NavigationRedirectReason::AvoidEnemyWeaponRange,
                });
                proposal
            })
            .collect();
        self.preferences.retain(|preference| {
            preference.expires > snapshot.tick
                && snapshot
                    .own(preference.unit)
                    .is_some_and(|unit| unit.active)
        });
        (commands, redirects)
    }
}

fn route_cost(from: Point2, waypoint: Point2, goal: Point2) -> f32 {
    from.distance(waypoint) + waypoint.distance(goal)
}

#[derive(Clone, Copy)]
struct RouteCandidate {
    point: Point2,
    threat: UnitId,
    threat_range: f32,
    threat_position: Point2,
}

fn lateral_waypoint(
    goal: Point2,
    from: Point2,
    snapshot: &ActorSnapshot,
    ordered_target: UnitId,
    own_cap: f32,
) -> Option<RouteCandidate> {
    let (left, right) = lateral_candidates(goal, from, snapshot, ordered_target, own_cap)?;
    Some(
        if route_cost(from, left.point, goal) <= route_cost(from, right.point, goal) {
            left
        } else {
            right
        },
    )
}

fn lateral_candidates(
    goal: Point2,
    from: Point2,
    snapshot: &ActorSnapshot,
    ordered_target: UnitId,
    own_cap: f32,
) -> Option<(RouteCandidate, RouteCandidate)> {
    if !goal.finite() || !from.finite() {
        return None;
    }
    let dx = goal.x - from.x;
    let dz = goal.z - from.z;
    let len = dx.hypot(dz);
    if !len.is_finite() || len < 1.0 {
        return None;
    }
    let (ux, uz) = (dx / len, dz / len);
    let mut closest: Option<(f32, UnitId, Point2, f32)> = None;
    for contact in &snapshot.contacts {
        if contact.id == ordered_target || contact.visibility != Visibility::LineOfSight {
            continue;
        }
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            continue;
        };
        if profile.role != UnitRole::Combat
            || !profile.range.is_finite()
            || profile.range <= 0.0
            || profile.range > own_cap
        {
            continue;
        }
        let radius = profile.range + 20.0;
        let t = (contact.position.x - from.x) * ux + (contact.position.z - from.z) * uz;
        if t <= 0.0 || t > len + radius {
            continue;
        }
        let projection_t = t.min(len);
        let projection = Point2::new(from.x + ux * projection_t, from.z + uz * projection_t);
        if contact.position.distance(projection) < radius
            && closest.is_none_or(|(earlier_t, _, _, _)| t < earlier_t)
        {
            closest = Some((t, contact.id, contact.position, profile.range));
        }
    }
    let (_, threat, contact, threat_range) = closest?;
    let radius = threat_range + 20.0;
    let offset = radius * 1.1;
    let (nx, nz) = (-uz, ux);
    let left = Point2::new(contact.x + nx * offset, contact.z + nz * offset);
    let right = Point2::new(contact.x - nx * offset, contact.z - nz * offset);
    Some((
        RouteCandidate {
            point: left,
            threat,
            threat_range,
            threat_position: contact,
        },
        RouteCandidate {
            point: right,
            threat,
            threat_range,
            threat_position: contact,
        },
    ))
}

fn legal_waypoint(
    point: Point2,
    region: Region,
    map_min: Point2,
    map_max: Point2,
) -> Option<Point2> {
    if !point.finite() {
        return None;
    }
    // Clamp into the map inset first, then project into the inset authority
    // circle. Reject a projection that would leave the map inset; never fall
    // back to an unauthorized point.
    let map_clamped = Point2::new(
        point.x.clamp(map_min.x, map_max.x),
        point.z.clamp(map_min.z, map_max.z),
    );
    let bounded = region.constrain(map_clamped);
    (bounded.x >= map_min.x
        && bounded.x <= map_max.x
        && bounded.z >= map_min.z
        && bounded.z <= map_max.z
        && region.contains(bounded))
    .then_some(bounded)
}
