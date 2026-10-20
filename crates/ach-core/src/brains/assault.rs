use crate::navigation::{ExecutionIntent, NavigationRedirect, NavigationRedirectReason};
use crate::*;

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

struct RouteCandidate {
    point: Point2,
    threat: UnitId,
    threat_range: f32,
}

fn lateral_waypoint(
    goal: Point2,
    from: Point2,
    snapshot: &ActorSnapshot,
    ordered_target: UnitId,
    own_cap: f32,
) -> Option<RouteCandidate> {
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
    Some(RouteCandidate {
        point: if from.distance(left) + left.distance(goal)
            <= from.distance(right) + right.distance(goal)
        {
            left
        } else {
            right
        },
        threat,
        threat_range,
    })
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
