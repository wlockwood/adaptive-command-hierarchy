//! Pure actor-only delivery geometry. No navigation cache or controller is read.
use super::reserve_delivery_types::*;
use crate::formation_slots::segment_distance;
use crate::terrain::{TerrainObstacle, TerrainService};
use crate::{ActorSnapshot, OwnershipToken, Point2, UnitId, UnitRole};
#[path = "reserve_delivery_motion.rs"]
mod motion;

pub struct GeometryInput<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub authority: &'a DeliveryAuthority,
    pub source_token: OwnershipToken,
    pub eligible_members: &'a [UnitId],
    /// Exact live Defend target supplied by the mission adapter, not inferred.
    pub protected_asset: Option<UnitId>,
}
pub struct CurrentStepInput<'a> {
    pub snapshot: &'a ActorSnapshot,
    pub authority: &'a DeliveryAuthority,
    pub expected_token: OwnershipToken,
    pub destination: Point2,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StepQualification {
    pub authority: DeliveryAuthority,
    pub from: Point2,
    pub destination: Point2,
    pub exposure: Fact<bool>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryQualification {
    pub candidate: QualifiedCandidate,
}
fn err(reason: DeliveryReason) -> DeliveryError {
    DeliveryError(reason)
}
/// A backend-certified immutable empty weapon list removes only incoming
/// weapon uncertainty. Initially only Factory Ghosts qualify: native factories
/// report their actual snapped placement anchor, unlike general static spawns.
/// Ghost identity/pose comes from its pinned static memory;
/// physical circle/footprint checks below remain mandatory and independent.
pub(crate) fn known_unarmed_static_ghost(contact: &crate::Contact, p: &crate::UnitProfile) -> bool {
    contact.visibility == crate::Visibility::Ghost
        && contact.identity.as_deref() == Some(p.name.as_str())
        && p.combat.immutable_unarmed_static
        && p.role == UnitRole::Factory
        && p.speed == 0.
        && p.range == 0.
        && p.damage == 0.
        && p.combat.nominal_dps == 0.
}
fn body_obstacles(
    snapshot: &ActorSnapshot,
    source: UnitId,
) -> Result<Vec<TerrainObstacle>, DeliveryError> {
    let mut bodies = vec![];
    for own in &snapshot.units {
        if own.id == source || own.health <= 0.0 {
            continue;
        }
        if matches!(own.role, UnitRole::Structure | UnitRole::Factory)
            || !own.active
            || (own.role == UnitRole::Builder && own.speed == 0.0)
        {
            let radius = snapshot
                .profiles
                .get(&own.definition)
                .map(|p| p.combat.radius)
                .filter(|r| r.is_finite() && *r > 0.0)
                .ok_or(err(DeliveryReason::MovementFactsUnknown))?;
            bodies.push(TerrainObstacle {
                center: own.position,
                radius,
            });
        }
    }
    for contact in &snapshot.contacts {
        let Some(profile) = snapshot.profile_for_contact(contact) else {
            continue;
        };
        if !contact.current() && !known_unarmed_static_ghost(contact, profile) {
            continue;
        }
        if !matches!(profile.role, UnitRole::Structure | UnitRole::Factory) {
            continue;
        }
        if !profile.combat.radius.is_finite()
            || profile.combat.radius <= 0.0
            || !contact.position.finite()
            || !contact.position_error.is_finite()
            || contact.position_error < 0.0
        {
            return Err(err(DeliveryReason::MovementFactsUnknown));
        }
        let radius = profile.combat.radius + contact.position_error;
        if !radius.is_finite() {
            return Err(err(DeliveryReason::MovementFactsUnknown));
        }
        bodies.push(TerrainObstacle {
            center: contact.position,
            radius,
        });
    }
    Ok(bodies)
}
fn contacts(snapshot: &ActorSnapshot) -> Vec<ObservedContact> {
    let mut result: Vec<_> = snapshot
        .contacts
        .iter()
        .map(|contact| {
            let profile = snapshot.profile_for_contact(contact);
            let potential = match profile {
                Some(p)
                    if matches!(
                        p.role,
                        UnitRole::Combat | UnitRole::Structure | UnitRole::Factory
                    ) && p.damage.is_finite()
                        && p.combat.nominal_dps.is_finite() =>
                {
                    Fact::Known(p.damage > 0.0 || p.combat.nominal_dps > 0.0)
                }
                _ => Fact::unknown(vec![DeliveryReason::RouteThreatUnknown]),
            };
            let disk = match (profile, &potential) {
                (Some(p), Fact::Known(true))
                    if p.combat.range_envelope.is_none()
                        && !p.combat.primary_ballistic
                        && p.range.is_finite()
                        && p.range >= 0.0
                        && p.combat.splash_radius.is_finite()
                        && p.combat.splash_radius >= 0.0 =>
                {
                    let radius = p.range + p.combat.splash_radius + contact.position_error;
                    if radius.is_finite() {
                        Fact::Known(crate::Region {
                            center: contact.position,
                            radius,
                        })
                    } else {
                        Fact::unknown(vec![DeliveryReason::RouteThreatUnknown])
                    }
                }
                _ => Fact::unknown(vec![DeliveryReason::RouteThreatUnknown]),
            };
            ObservedContact {
                contact: contact.clone(),
                profile: profile
                    .cloned()
                    .map(Fact::Known)
                    .unwrap_or_else(|| Fact::unknown(vec![DeliveryReason::RouteThreatUnknown])),
                potential_damage: potential,
                nominal_threat_disk: disk,
            }
        })
        .collect();
    result.sort_by_key(|c| c.contact.id);
    result
}
fn threat_segment(
    facts: &[ObservedContact],
    from: Point2,
    to: Point2,
    radius: f32,
) -> Result<Fact<bool>, DeliveryError> {
    let mut unknown = false;
    for fact in facts {
        let contact = &fact.contact;
        if !contact.position.finite()
            || !contact.position_error.is_finite()
            || contact.position_error < 0.0
        {
            return Err(err(DeliveryReason::RouteThreatUnknown));
        }
        if fact.potential_damage == Fact::Known(false)
            && (contact.current()
                || matches!(&fact.profile,Fact::Known(p) if known_unarmed_static_ghost(contact,p)))
        {
            continue;
        }
        if !contact.current() {
            unknown = true;
            continue;
        }
        if let Fact::Known(disk) = fact.nominal_threat_disk {
            if segment_distance(from, to, disk.center) <= f64::from(disk.radius) + f64::from(radius)
            {
                return Err(err(DeliveryReason::KnownThreatIntersection));
            }
        } else {
            unknown = true;
            if segment_distance(from, to, contact.position)
                <= f64::from(contact.position_error) + 128.0 + f64::from(radius)
            {
                return Err(err(DeliveryReason::RouteThreatUnknown));
            }
        }
    }
    Ok(if unknown {
        Fact::unknown(vec![DeliveryReason::RouteThreatUnknown])
    } else {
        Fact::Known(false)
    })
}
fn check_authority(
    snapshot: &ActorSnapshot,
    authority: &DeliveryAuthority,
    token: OwnershipToken,
) -> Result<(), DeliveryError> {
    authority.binding.validate()?;
    if snapshot.tick != authority.observed_at
        || snapshot.tick != authority.binding.observed_at
        || snapshot.side != authority.binding.side
        || authority.token != token
        || token.owner.0 == 0
        || token.epoch == 0
        || !authority.binding.live()
    {
        return Err(err(DeliveryReason::StalePlan));
    }
    if authority.guard.height_dependent_station {
        return Err(err(DeliveryReason::GuardUnknown));
    }
    if !authority.guard_origin.finite()
        || !authority.mission_region.valid()
        || !authority.config_region.valid()
    {
        return Err(err(DeliveryReason::AuthorityInvalid));
    }
    if authority.constraints_validated.validated != Fact::Known(true)
        || authority.constraints_validated.provenance.is_empty()
    {
        return Err(err(DeliveryReason::ConstraintUnknown));
    }
    Ok(())
}
fn allowed(authority: &DeliveryAuthority, from: Point2, to: Point2) -> bool {
    // Regions are convex disks: endpoint containment proves the whole chord.
    authority.mission_region.contains(from)
        && authority.mission_region.contains(to)
        && authority.config_region.contains(from)
        && authority.config_region.contains(to)
        && authority
            .guard
            .allows_segment(authority.guard_origin, from, to)
}
/// V1 requires an explicit complete INITIAL public-feature inventory. Legacy
/// snapshots without it cannot certify a physically usable delivery chord.
/// The shared shape evaluator also checks source-backed building rectangles,
/// cardinal-orientation uncertainty and disclosed contact position error.
fn physical_segment(
    snapshot: &ActorSnapshot,
    unit: UnitId,
    radius: f32,
    from: Point2,
    to: Point2,
) -> Result<(), DeliveryError> {
    let inventory = snapshot
        .known_static_blockers
        .as_deref()
        .ok_or(err(DeliveryReason::TerrainUnknown))?;
    if inventory.map_size != snapshot.map_size || inventory.validate().is_err() {
        return Err(err(DeliveryReason::TerrainInvalid));
    }
    let facts =
        crate::terrain_choice_facts::measure_path_shapes(snapshot, unit, radius, &[from, to]);
    let current = match facts.admission_clear() {
        Some(true) => Ok(()),
        Some(false) => Err(err(DeliveryReason::TerrainInvalid)),
        None if facts
            .public_blockers
            .as_ref()
            .is_none_or(|p| p.blocked.is_none()) =>
        {
            Err(err(DeliveryReason::TerrainUnknown))
        }
        None => Err(err(DeliveryReason::MovementFactsUnknown)),
    };
    current?;
    // The shared current-contact query intentionally ignores old sightings.
    // Retain certified static Ghost geometry explicitly, without forging LOS.
    for contact in &snapshot.contacts {
        let Some(p) = snapshot.profile_for_contact(contact) else {
            continue;
        };
        if !known_unarmed_static_ghost(contact, p) {
            continue;
        }
        let rect = p
            .combat
            .static_footprint
            .and_then(|f| {
                crate::static_footprint::body_rect(
                    contact.position,
                    f,
                    crate::static_footprint::Orientation::UnionOfCardinals,
                    contact.position_error,
                )
            })
            .ok_or(err(DeliveryReason::MovementFactsUnknown))?;
        if crate::static_footprint::segment_rect_distance(from, to, &rect) <= f64::from(radius) {
            return Err(err(DeliveryReason::TerrainInvalid));
        }
    }
    Ok(())
}
#[expect(clippy::too_many_arguments, reason = "The certificate checks independent physical, mission, terrain, and threat facts for one segment.")]
fn segment(
    snapshot: &ActorSnapshot,
    service: &TerrainService<'_>,
    class: &str,
    radius: f32,
    bodies: &[TerrainObstacle],
    authority: &DeliveryAuthority,
    facts: &[ObservedContact],
    from: Point2,
    to: Point2,
) -> Result<Fact<bool>, DeliveryError> {
    if !allowed(authority, from, to) {
        return Err(err(DeliveryReason::AuthorityInvalid));
    }
    physical_segment(snapshot, authority.unit, radius, from, to)?;
    match service.segment_with_obstacles_passable(class, from, to, radius, bodies) {
        Ok(Some(true)) => (),
        Ok(Some(false)) => return Err(err(DeliveryReason::TerrainInvalid)),
        Ok(None) => return Err(err(DeliveryReason::TerrainUnknown)),
        Err(_) => return Err(err(DeliveryReason::TerrainInvalid)),
    }
    threat_segment(facts, from, to, radius)
}
fn movement(snapshot: &ActorSnapshot, unit: UnitId) -> Result<(&str, f32, f32), DeliveryError> {
    let own = snapshot
        .own(unit)
        .ok_or(err(DeliveryReason::OwnObservationUnavailable))?;
    if own.health <= 0.0 || !own.active || own.role != UnitRole::Combat {
        return Err(err(DeliveryReason::LiveInactive));
    }
    let radius = snapshot
        .profiles
        .get(&own.definition)
        .map(|p| p.combat.radius)
        .filter(|r| r.is_finite() && *r > 0.0)
        .ok_or(err(DeliveryReason::MovementFactsUnknown))?;
    let class = snapshot
        .own_movement_classes
        .get(&unit)
        .filter(|c| !c.is_empty())
        .ok_or(err(DeliveryReason::MovementFactsUnknown))?;
    if !own.speed.is_finite() || own.speed <= 0.0 {
        return Err(err(DeliveryReason::MovementFactsUnknown));
    }
    Ok((class, own.speed, radius))
}
#[expect(clippy::too_many_arguments, reason = "The certificate checks independent physical, mission, terrain, and threat facts for native motion.")]
fn motion_check(
    snapshot: &ActorSnapshot,
    service: &TerrainService<'_>,
    class: &str,
    radius: f32,
    bodies: &[TerrainObstacle],
    authority: &DeliveryAuthority,
    facts: &[ObservedContact],
    destination: Point2,
    startup: bool,
) -> Result<(), DeliveryError> {
    let motion = motion::Motion::from_snapshot(snapshot, authority.unit)?;
    let (lower, upper) = motion.next_bounds(destination)?;
    let corners = [
        lower,
        Point2::new(lower.x, upper.z),
        upper,
        Point2::new(upper.x, lower.z),
    ];
    // Disks and half-planes are convex. Check all rounded coordinate extrema,
    // then conservatively cover the filled box for physical/threat geometry.
    if corners.iter().any(|p| !allowed(authority, motion.from, *p)) {
        return Err(err(DeliveryReason::MotionEnvelopeUnsafe));
    }
    let center = Point2::new(
        ((f64::from(lower.x) + f64::from(upper.x)) * 0.5) as f32,
        ((f64::from(lower.z) + f64::from(upper.z)) * 0.5) as f32,
    );
    let spread = corners
        .iter()
        .map(|p| (f64::from(p.x) - f64::from(center.x)).hypot(f64::from(p.z) - f64::from(center.z)))
        .fold(0., f64::max);
    for &(point, minimum) in &authority.guard.minimum_ranges {
        let recovery = f64::from(minimum).min(
            (f64::from(authority.guard_origin.x) - f64::from(point.x))
                .hypot(f64::from(authority.guard_origin.z) - f64::from(point.z)),
        );
        if segment_distance(motion.from, center, point) - spread < recovery {
            return Err(err(DeliveryReason::MotionEnvelopeUnsafe));
        }
    }
    let expanded = f64::from(radius) + spread;
    let mut envelope_radius = expanded as f32;
    if f64::from(envelope_radius) < expanded {
        envelope_radius = envelope_radius.next_up();
    }
    if !envelope_radius.is_finite() {
        return Err(err(DeliveryReason::MovementFactsUnknown));
    }
    segment(
        snapshot,
        service,
        class,
        envelope_radius,
        bodies,
        authority,
        facts,
        motion.from,
        center,
    )
    .map_err(|_| err(DeliveryReason::MotionEnvelopeUnsafe))?;
    if startup {
        let curve = motion
            .known_curve(destination)?
            .ok_or(err(DeliveryReason::MovementFactsUnknown))?;
        for edge in curve.windows(2) {
            segment(
                snapshot, service, class, radius, bodies, authority, facts, edge[0], edge[1],
            )?;
        }
    }
    Ok(())
}
fn radial_recovery(authority: &DeliveryAuthority, from: Point2, radius: f32) -> Option<Point2> {
    let (center, limit) = authority.guard.maximum_distance?;
    let distance = from.distance(center);
    if !distance.is_finite() || distance <= limit || distance <= 8. {
        return None;
    }
    // Recover along the actual inward radial before asking a grid route to
    // choose its first lateral chord. This changes the real Move destination,
    // never the guardian's original recovery cap.
    let step = (radius * 4.).clamp(32., 64.).min(distance * 0.5);
    Some(Point2::new(
        from.x + (center.x - from.x) * step / distance,
        from.z + (center.z - from.z) * step / distance,
    ))
}
/// A full startup curve needs an actual signed drive scalar. A zero realized
/// displacement never satisfies this prerequisite by itself.
pub fn startup_motion_known(s: &ActorSnapshot, id: UnitId) -> bool {
    motion::Motion::from_snapshot(s, id).is_ok_and(|m| m.lower == m.upper)
}
pub fn validate_step(input: &CurrentStepInput<'_>) -> Result<StepQualification, DeliveryError> {
    check_authority(input.snapshot, input.authority, input.expected_token)?;
    let (class, _, radius) = movement(input.snapshot, input.authority.unit)?;
    let from = input
        .snapshot
        .own(input.authority.unit)
        .ok_or(err(DeliveryReason::OwnObservationUnavailable))?
        .position;
    let terrain = input
        .snapshot
        .known_terrain
        .as_ref()
        .ok_or(err(DeliveryReason::TerrainUnknown))?;
    let service = terrain
        .service()
        .map_err(|_| err(DeliveryReason::TerrainInvalid))?;
    let bodies = body_obstacles(input.snapshot, input.authority.unit)?;
    let exposure = segment(
        input.snapshot,
        &service,
        class,
        radius,
        &bodies,
        input.authority,
        &contacts(input.snapshot),
        from,
        input.destination,
    )?;
    motion_check(
        input.snapshot,
        &service,
        class,
        radius,
        &bodies,
        input.authority,
        &contacts(input.snapshot),
        input.destination,
        false,
    )?;
    if let Some(native) = input
        .snapshot
        .own_ground_motion
        .get(&input.authority.unit)
        .and_then(|m| m.route_destination)
        .filter(|p| *p != input.destination)
    {
        motion_check(
            input.snapshot,
            &service,
            class,
            radius,
            &bodies,
            input.authority,
            &contacts(input.snapshot),
            native,
            false,
        )?;
    }
    Ok(StepQualification {
        authority: input.authority.clone(),
        from,
        destination: input.destination,
        exposure,
    })
}
pub(crate) const MAX_SPATIAL_MEMBERS: usize = 512;

/// A current ground-combat member neighborhood. This selects a geometric
/// anchor only; it grants neither movement nor transfer authority.
pub(crate) fn nearest_current_member(
    snapshot: &ActorSnapshot,
    eligible: &[UnitId],
    source: UnitId,
    from: Point2,
) -> Result<(UnitId, Point2), DeliveryError> {
    if eligible.len()>MAX_SPATIAL_MEMBERS {return Err(err(DeliveryReason::CapacityExceeded));}
    if !from.finite() || eligible.windows(2).any(|w|w[0]>=w[1]) || eligible.contains(&source) {
        return Err(err(DeliveryReason::AuthorityInvalid));
    }
    let mut best: Option<(f64,UnitId,Point2)>=None;
    for id in eligible {
        let member=snapshot.own(*id).ok_or(err(DeliveryReason::NoObservableAnchor))?;
        if !member.active || member.health<=0. || member.role!=UnitRole::Combat {continue;}
        if !member.position.finite() {return Err(err(DeliveryReason::NoObservableAnchor));}
        let p=snapshot.profiles.get(&member.definition).ok_or(err(DeliveryReason::MovementFactsUnknown))?;
        if p.role!=UnitRole::Combat || !p.combat.radius.is_finite() || p.combat.radius<=0.
            || !p.damage.is_finite() || !p.combat.nominal_dps.is_finite() {
            return Err(err(DeliveryReason::MovementFactsUnknown));
        }
        if !p.combat.ground_movement || (p.damage<=0. && p.combat.nominal_dps<=0.) {continue;}
        let dx=f64::from(member.position.x)-f64::from(from.x);
        let dz=f64::from(member.position.z)-f64::from(from.z);
        let distance=dx*dx+dz*dz;
        if best.is_none_or(|(old,old_id,_)|distance.total_cmp(&old).then(id.cmp(&old_id)).is_lt()) {
            best=Some((distance,*id,member.position));
        }
    }
    best.map(|(_, id, position)| (id, position))
        .ok_or(err(DeliveryReason::NoObservableAnchor))
}

pub fn qualify(input: &GeometryInput<'_>) -> Result<GeometryQualification, DeliveryError> {
    qualify_with_anchor(input,false)
}

/// Opt-in spatial V2 uses the same original guards, route queries and prices.
pub fn qualify_spatial(input: &GeometryInput<'_>) -> Result<GeometryQualification, DeliveryError> {
    qualify_with_anchor(input,true)
}

fn qualify_with_anchor(input: &GeometryInput<'_>, spatial: bool) -> Result<GeometryQualification, DeliveryError> {
    let snapshot = input.snapshot;
    let authority = input.authority;
    check_authority(snapshot, authority, input.source_token)?;
    if input.eligible_members.windows(2).any(|w| w[0] >= w[1])
        || input.eligible_members.contains(&authority.unit)
        || input
            .eligible_members
            .iter()
            .any(|id| !authority.binding.assigned.contains(id))
    {
        return Err(err(DeliveryReason::AuthorityInvalid));
    }
    let (class, speed, radius) = movement(snapshot, authority.unit)?;
    if !startup_motion_known(snapshot, authority.unit) {
        return Err(err(DeliveryReason::MovementFactsUnknown));
    }
    let own = snapshot
        .own(authority.unit)
        .ok_or(err(DeliveryReason::OwnObservationUnavailable))?;
    let (anchor_member, anchor) = if spatial {
        let (id, position) =
            nearest_current_member(snapshot, input.eligible_members, authority.unit, own.position)?;
        (Some(id), position)
    } else {
        (None, centroid_or_defend_anchor(input)?)
    };
    if !anchor.finite() {
        return Err(err(DeliveryReason::NoObservableAnchor));
    }
    let mut endpoints = vec![];
    if own.position.distance(anchor) <= 128.0 {
        endpoints.push(own.position);
    }
    endpoints.push(anchor);
    for r in [64.0_f32, 112.0] {
        for i in 0..8 {
            let bearing = i as f32 * std::f32::consts::FRAC_PI_4;
            let point = Point2 {
                x: anchor.x + r * bearing.cos(),
                z: anchor.z + r * bearing.sin(),
            };
            if !endpoints.contains(&point) {
                endpoints.push(point);
            }
        }
    }
    let terrain = snapshot
        .known_terrain
        .as_ref()
        .ok_or(err(DeliveryReason::TerrainUnknown))?;
    let service = terrain
        .service()
        .map_err(|_| err(DeliveryReason::TerrainInvalid))?;
    let bodies = body_obstacles(snapshot, authority.unit)?;
    physical_segment(snapshot, authority.unit, radius, own.position, own.position)?;
    let contact_facts = contacts(snapshot);
    let ingress = radial_recovery(authority, own.position, radius);
    if let Some(point) = ingress {
        segment(
            snapshot,
            &service,
            class,
            radius,
            &bodies,
            authority,
            &contact_facts,
            own.position,
            point,
        )?;
        motion_check(
            snapshot,
            &service,
            class,
            radius,
            &bodies,
            authority,
            &contact_facts,
            point,
            true,
        )?;
    }
    let profile = snapshot
        .profiles
        .get(&own.definition)
        .ok_or(err(DeliveryReason::SourceValueUnknown))?;
    if !profile.cost.valid()
        || !own.health.is_finite()
        || !own.max_health.is_finite()
        || own.health <= 0.0
        || own.max_health <= 0.0
        || own.health > own.max_health + 0.01
    {
        return Err(err(DeliveryReason::SourceValueInvalid));
    }
    let value =
        (profile.cost.metal + profile.cost.energy / 60.0) * f64::from(own.health / own.max_health);
    if !value.is_finite() || value <= 0.0 {
        return Err(err(DeliveryReason::SourceValueInvalid));
    }
    for endpoint in endpoints {
        if !endpoint.finite() || endpoint.distance(anchor) > 128.0 {
            continue;
        }
        let route = service.route_with_constraints(
            class,
            ingress.unwrap_or(own.position),
            endpoint,
            radius,
            &[],
            &bodies,
            |from, to| {
                allowed(authority, from, to)
                    && physical_segment(snapshot, authority.unit, radius, from, to).is_ok()
                    && threat_segment(&contact_facts, from, to, radius).is_ok()
            },
        );
        let Ok(mut route) = route else {
            continue;
        };
        if let Some(point) = ingress {
            route.length += f64::from(own.position.distance(point));
            route.waypoints.insert(0, point);
        }
        let Some(first) = route
            .waypoints
            .iter()
            .find(|p| p.distance(own.position) > 8.)
            .copied()
            .or_else(|| route.waypoints.first().copied())
        else {
            continue;
        };
        if motion_check(
            snapshot,
            &service,
            class,
            radius,
            &bodies,
            authority,
            &contact_facts,
            first,
            true,
        )
        .is_err()
        {
            continue;
        }
        let mut previous = own.position;
        let mut exposure = Fact::Known(false);
        let mut valid = true;
        for point in &route.waypoints {
            match segment(
                snapshot,
                &service,
                class,
                radius,
                &bodies,
                authority,
                &contact_facts,
                previous,
                *point,
            ) {
                Ok(Fact::Unknown(reasons)) => exposure = Fact::unknown(reasons),
                Ok(_) => (),
                Err(_) => {
                    valid = false;
                    break;
                }
            }
            previous = *point;
        }
        if !valid || route.waypoints.last() != Some(&endpoint) {
            continue;
        }
        let eta = (route.length / f64::from(speed) * 30.0).ceil();
        if !eta.is_finite() || eta < 0.0 || eta >= u64::MAX as f64 {
            return Err(err(DeliveryReason::CounterOverflow));
        }
        let candidate = QualifiedCandidate {
            unit: own.id,
            source_token: input.source_token,
            recipient: authority.binding.clone(),
            value,
            eta_ticks: eta as u64,
            movement_class: class.into(),
            speed,
            body_radius: radius,
            anchor,
            anchor_member,
            rendezvous: endpoint,
            waypoints: route.waypoints,
            authority: authority.clone(),
            facts: QualificationFacts {
                observed_at: snapshot.tick,
                contacts: contact_facts.clone(),
                terrain_revision: Fact::unknown(vec![DeliveryReason::TerrainUnknown]),
                exposure,
            },
        };
        if candidate.validate().is_err() {
            continue;
        }
        return Ok(GeometryQualification { candidate });
    }
    Err(err(DeliveryReason::NoQualifiedRendezvous))
}

fn centroid_or_defend_anchor(input: &GeometryInput<'_>) -> Result<Point2, DeliveryError> {
    let mut sum = (0.0_f64, 0.0_f64, 0_u64);
    for id in input.eligible_members {
        if let Some(member) = input
            .snapshot
            .own(*id)
            .filter(|u| u.active && u.health > 0.0 && u.role == UnitRole::Combat)
        {
            sum.0 += f64::from(member.position.x);
            sum.1 += f64::from(member.position.z);
            sum.2 += 1;
        }
    }
    if sum.2 > 0 {
        return Ok(Point2 {
            x: (sum.0 / sum.2 as f64) as f32,
            z: (sum.1 / sum.2 as f64) as f32,
        });
    }
    (input.authority.binding.kind == RecipientKind::Defend)
        .then_some(input.protected_asset)
        .flatten()
        .and_then(|id| input.snapshot.own(id))
        .filter(|u| u.health > 0.0 && u.active)
        .map(|u| u.position)
        .ok_or(err(DeliveryReason::NoObservableAnchor))
}

/// Actor-legal protected bases for D1. The objective disk comes from the exact
/// current Defend order; no enemy/referee objective inference occurs here.
#[derive(Clone, Debug, PartialEq)]
pub struct ProtectedDefense {
    pub binding: MissionBinding,
    pub objective: crate::Region,
}
pub fn holdback_view(
    snapshot: &ActorSnapshot,
    defenses: &[ProtectedDefense],
    free_reserve: &[UnitId],
) -> Result<HoldbackView, DeliveryError> {
    if free_reserve.windows(2).any(|w| w[0] >= w[1]) {
        return Err(err(DeliveryReason::ConfigurationInvalid));
    }
    let facts = contacts(snapshot);
    let mut bases = vec![];
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0.0_f64;
    let mut unknown = false;
    for defense in defenses {
        defense.binding.validate()?;
        if defense.binding.kind != RecipientKind::Defend
            || !defense.binding.live()
            || defense.binding.side != snapshot.side
            || defense.binding.observed_at != snapshot.tick
            || !defense.objective.valid()
            || !seen.insert((defense.binding.recipient, defense.binding.mission))
        {
            return Err(err(DeliveryReason::StalePlan));
        }
        let mut threat = 0.0_f64;
        let mut base_unknown = false;
        for fact in &facts {
            let contact = &fact.contact;
            if !contact.current() {
                continue;
            }
            if !contact.position.finite()
                || !contact.position_error.is_finite()
                || contact.position_error < 0.0
            {
                base_unknown = true;
                continue;
            }
            if f64::from(contact.position.distance(defense.objective.center))
                > f64::from(defense.objective.radius) + 1024.0 + f64::from(contact.position_error)
            {
                continue;
            }
            if fact.potential_damage == Fact::Known(false) {
                continue;
            }
            let (Fact::Known(profile), Fact::Known(true), Fact::Known(_)) = (
                &fact.profile,
                &fact.potential_damage,
                &fact.nominal_threat_disk,
            ) else {
                base_unknown = true;
                continue;
            };
            if !profile.cost.valid() {
                base_unknown = true;
                continue;
            }
            let fraction = match contact.health_fraction {
                Some(h) if h.is_finite() && (0.0..=1.0).contains(&h) => f64::from(h),
                None => 1.0,
                _ => {
                    base_unknown = true;
                    continue;
                }
            };
            let value = (profile.cost.metal + profile.cost.energy / 60.0) * fraction;
            if !value.is_finite() || value <= 0.0 {
                base_unknown = true;
                continue;
            }
            threat += value;
            if !threat.is_finite() {
                return Err(err(DeliveryReason::CounterOverflow));
            }
        }
        let base = if base_unknown {
            unknown = true;
            Fact::unknown(vec![DeliveryReason::ProtectedThreatUnknown])
        } else {
            let value = (0.25 * defense.binding.desired_value).max(threat);
            total += value;
            if !total.is_finite() {
                return Err(err(DeliveryReason::CounterOverflow));
            }
            Fact::Known(value)
        };
        bases.push(DefendHoldback {
            binding: defense.binding.clone(),
            base,
        });
    }
    bases.sort_by_key(|d| (d.binding.recipient, d.binding.mission));
    let values = free_reserve
        .iter()
        .map(|unit| {
            let value = snapshot
                .own(*unit)
                .and_then(|own| {
                    let profile = snapshot.profiles.get(&own.definition)?;
                    if !profile.cost.valid()
                        || !own.health.is_finite()
                        || !own.max_health.is_finite()
                        || own.health <= 0.0
                        || own.max_health <= 0.0
                        || own.health > own.max_health + 0.01
                    {
                        return None;
                    }
                    let value = (profile.cost.metal + profile.cost.energy / 60.0)
                        * f64::from(own.health / own.max_health);
                    (value.is_finite() && value > 0.0).then_some(value)
                })
                .map(Fact::Known)
                .unwrap_or_else(|| Fact::unknown(vec![DeliveryReason::SourceValueUnknown]));
            ReserveValue { unit: *unit, value }
        })
        .collect();
    Ok(HoldbackView {
        observed_at: snapshot.tick,
        side: snapshot.side,
        protected_value: if unknown {
            Fact::unknown(vec![DeliveryReason::ProtectedThreatUnknown])
        } else {
            Fact::Known(total)
        },
        defenses: bases,
        free_reserve: values,
    })
}
