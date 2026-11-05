use super::operations::{ReserveCandidate, ReserveRequest};
use super::{TeamAssignments, TeamConfig};
use crate::terrain::{MAX_TERRAIN_OBSTACLES, TerrainObstacle};
use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Legal observations and conservative route estimates available to Operations.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Qualification {
    pub requests: Vec<ReserveRequest>,
    pub candidates: Vec<ReserveCandidate>,
    pub blockers: Vec<(PlatoonId, UnitId, String)>,
}

/// Qualify explicit reserve members without changing membership or consulting referee facts.
/// ETA prices the public body-clear route at disclosed speed plus one handoff tick.
/// It is an estimate; native reset acknowledgments and actual arrival remain separate.
pub fn qualify_reserves(
    config: &TeamConfig,
    assignments: &TeamAssignments,
    snapshot: &ActorSnapshot,
    missions: &[(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )],
) -> Result<Qualification, CoreError> {
    config.validate()?;
    qualify_validated_reserves(config, assignments, snapshot, missions, None)
}

pub(crate) fn qualify_opening_reserves(
    config: &TeamConfig,
    assignments: &TeamAssignments,
    snapshot: &ActorSnapshot,
    missions: &[(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )],
    allocation_priorities: &BTreeMap<PlatoonId, u8>,
) -> Result<Qualification, CoreError> {
    config.validate_opening()?;
    qualify_validated_reserves(
        config,
        assignments,
        snapshot,
        missions,
        Some(allocation_priorities),
    )
}

fn qualify_validated_reserves(
    config: &TeamConfig,
    assignments: &TeamAssignments,
    snapshot: &ActorSnapshot,
    missions: &[(
        PlatoonId,
        MissionOrder,
        MissionStatus,
        Option<TerminalReason>,
    )],
    allocation_priorities: Option<&BTreeMap<PlatoonId, u8>>,
) -> Result<Qualification, CoreError> {
    snapshot.validate()?;
    let specs: BTreeMap<_, _> = config.platoons.iter().map(|p| (p.id, p)).collect();
    let mut active = BTreeMap::new();
    for (platoon, order, status, _) in missions {
        if !specs.contains_key(platoon) {
            return Err(CoreError::Missing);
        }
        if active.insert(*platoon, (order, status)).is_some() {
            return Err(CoreError::Duplicate);
        }
    }
    let mut result = Qualification {
        requests: vec![],
        candidates: vec![],
        blockers: vec![],
    };
    let terrain = snapshot
        .known_terrain
        .as_ref()
        .ok_or_else(|| "terrain_unknown".to_owned())
        .and_then(|map| map.service().map_err(|e| format!("terrain_invalid: {e}")));
    let obstacles = static_bodies(snapshot);

    for (platoon, (order, status)) in active {
        if status.terminal()
            || order.issued > snapshot.tick
            || snapshot.tick >= order.deadline.min(order.expires)
        {
            continue;
        }
        order.validate(snapshot.tick)?;
        if !matches!(
            order.kind,
            MissionKind::Raid | MissionKind::Defend | MissionKind::Hold
        ) {
            return Err(CoreError::UnsupportedConstraint);
        }
        let spec = specs[&platoon];
        let mut assigned_value = 0.;
        let mut unknown_value = false;
        for unit in assignments.members(Some(platoon)) {
            let Some(own) = snapshot
                .own(unit)
                .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Combat)
            else {
                continue;
            };
            match source_value(own, snapshot) {
                Ok(value) => assigned_value += value,
                Err(why) => {
                    unknown_value = true;
                    result.blockers.push((platoon, unit, why));
                }
            }
        }
        if unknown_value {
            continue;
        }
        if !assigned_value.is_finite() {
            return Err(CoreError::InvalidInput);
        }
        let shortfall = spec.desired_combat_value - assigned_value;
        // Source-backed scenario writers round desired values to six decimals.
        // Do not allocate an indivisible unit for serialization/summation dust.
        let value_tolerance =
            1e-6 + 1e-9 * spec.desired_combat_value.abs().max(assigned_value.abs());
        if shortfall <= value_tolerance {
            continue;
        }
        result.requests.push(ReserveRequest {
            platoon,
            mission: order.key(),
            priority: allocation_priorities
                .and_then(|priorities| priorities.get(&platoon))
                .copied()
                .unwrap_or(order.priority),
            issued: order.issued,
            shortfall,
        });
        for unit in assignments.members(None) {
            let candidate = (|| {
                let own = snapshot
                    .own(unit)
                    .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Combat)
                    .ok_or_else(|| "reserve_not_active_combat".to_owned())?;
                let profile = snapshot
                    .profiles
                    .get(&own.definition)
                    .ok_or_else(|| "profile_unknown".to_owned())?;
                if profile.role != UnitRole::Combat
                    || profile.range <= 0.
                    || (profile.damage <= 0. && profile.combat.nominal_dps <= 0.)
                {
                    return Err("reserve_not_armed".to_owned());
                }
                let value = source_value(own, snapshot)?;
                if value <= 0. {
                    return Err("source_value_nonpositive".to_owned());
                }
                let speed = own.speed.min(profile.speed);
                if speed <= 0. {
                    return Err("movement_speed_unknown_or_stationary".to_owned());
                }
                let radius = profile.combat.radius;
                if radius <= 0. {
                    return Err("body_radius_unknown".to_owned());
                }
                let class = snapshot
                    .own_movement_classes
                    .get(&unit)
                    .ok_or_else(|| "movement_class_unknown".to_owned())?;
                let service = terrain.as_ref().map_err(Clone::clone)?;
                let bodies = obstacles.as_ref().map_err(Clone::clone)?;
                let assembly = spec.assembly_region;
                // Both goals lie within assembly. Failure of these conservative
                // probes is an unavailable qualified route, not proof that every
                // point in the region is physically unreachable.
                let nearest = if assembly.contains(own.position) {
                    own.position
                } else {
                    assembly.center.toward(own.position, assembly.radius)
                };
                let allows = |a: Point2, b: Point2| {
                    order.region.contains(a)
                        && order.region.contains(b)
                        && spec.settings.region.contains(a)
                        && spec.settings.region.contains(b)
                        && order.constraints.iter().all(|constraint| match constraint {
                            HardConstraint::StayWithin { region } => {
                                region.contains(a) && region.contains(b)
                            }
                            _ => true,
                        })
                };
                let mut shortest: Option<f64> = None;
                let mut route_error = "no_qualified_assembly_route".to_owned();
                for goal in [nearest, assembly.center] {
                    match service.route_with_constraints(
                        class,
                        own.position,
                        goal,
                        radius,
                        &[],
                        bodies,
                        allows,
                    ) {
                        Ok(route) => {
                            shortest = Some(shortest.map_or(route.length, |d| d.min(route.length)));
                        }
                        Err(error) => route_error = format!("no_qualified_assembly_route: {error}"),
                    }
                }
                let length = shortest.ok_or(route_error)?;
                let eta_seconds = length / f64::from(speed) + 1. / 30.;
                let available =
                    (order.deadline.min(order.expires).0 - snapshot.tick.0) as f64 / 30.;
                if !eta_seconds.is_finite() || eta_seconds >= available {
                    return Err("estimated_arrival_too_late".to_owned());
                }
                Ok(ReserveCandidate {
                    unit,
                    platoon,
                    value,
                    eta_seconds,
                })
            })();
            match candidate {
                Ok(candidate) => result.candidates.push(candidate),
                Err(why) => result.blockers.push((platoon, unit, why)),
            }
        }
    }
    result.blockers.sort();
    Ok(result)
}

fn source_value(own: &OwnUnit, snapshot: &ActorSnapshot) -> Result<f64, String> {
    let profile = snapshot
        .profiles
        .get(&own.definition)
        .filter(|p| p.role == UnitRole::Combat)
        .ok_or_else(|| "source_profile_unknown".to_owned())?;
    let value = (profile.cost.metal + profile.cost.energy / 60.)
        * f64::from((own.health / own.max_health).clamp(0., 1.));
    if value.is_finite() {
        Ok(value)
    } else {
        Err("source_value_invalid".to_owned())
    }
}

fn static_bodies(snapshot: &ActorSnapshot) -> Result<Vec<TerrainObstacle>, String> {
    let mut bodies = vec![];
    for own in snapshot
        .units
        .iter()
        .filter(|u| u.health > 0. && matches!(u.role, UnitRole::Structure | UnitRole::Factory))
    {
        let profile = snapshot
            .profiles
            .get(&own.definition)
            .filter(|p| p.combat.radius > 0.)
            .ok_or_else(|| format!("own_static_body_unknown: {}", own.id.0))?;
        bodies.push(TerrainObstacle {
            center: own.position,
            radius: profile.combat.radius,
        });
    }
    for contact in snapshot.current_contacts() {
        let Some(profile) = snapshot
            .profile_for_contact(contact)
            .filter(|p| p.speed == 0. && matches!(p.role, UnitRole::Structure | UnitRole::Factory))
        else {
            continue;
        };
        if profile.combat.radius <= 0. {
            return Err(format!("hostile_static_body_unknown: {}", contact.id.0));
        }
        bodies.push(TerrainObstacle {
            center: contact.position,
            radius: profile.combat.radius + contact.position_error,
        });
    }
    if bodies.len() > MAX_TERRAIN_OBSTACLES {
        return Err("static_body_budget".to_owned());
    }
    Ok(bodies)
}
