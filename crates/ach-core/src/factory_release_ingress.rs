//! Fresh, owner-preserving ingress from an own-factory lane to a legal final
//! defense station. This does not widen the final asset leash or grant orders.
use crate::{
    factory_release_lanes::{FactoryReleaseLanes, QuietStationGuard},
    factory_release_witness::{EdgeRefusals, EligibilityRefusal, IngressRefusal, RouteFacts},
    terrain_route_guards::PrequalifiedTransit,
    *,
};

#[cfg(test)]
#[path = "actual_factory_ingress_budget_tests.rs"]
mod actual_factory_ingress_budget_tests;

#[cfg(test)]
#[path = "factory_release_connector_tests.rs"]
mod factory_release_connector_tests;

// Engineering bound for this already-authorized ingress only. The reproduced
// factory jam has a fully guarded 1754-unit route; parent authority/ETA and
// the independent 128-waypoint/8192-expansion bounds remain mandatory.
const MAX_INGRESS_LENGTH: f64 = 2048.;
const MAX_INGRESS_WAYPOINTS: usize = 128;
const MAX_INGRESS_EXPANDED: usize = 8192;

pub(crate) struct ReleaseIngress {
    pub final_station: Point2,
    pub first_waypoint: Point2,
    pub path: Vec<Point2>,
    pub proof: PrequalifiedTransit,
    pub cohort: IngressCohort,
}

/// Ownership/phase witness only. No geometry, path or proof is reused. A failed
/// new final-goal attempt clears final_goal while retaining the pending ingress
/// obligation, so a later cadence cannot fall back to an unchecked chord.
#[derive(Clone)]
pub(crate) struct IngressCohort {
    pub unit: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub mission: MissionKey,
    pub factory: UnitId,
    pub target: UnitId,
    pub final_goal: Option<Point2>,
    pub expires: Tick,
    /// A local lane exit must finish its selected guarded station approach,
    /// rather than retiring immediately because it began inside the leash.
    local_clearance: bool,
    class: String,
    radius: f32,
}

impl IngressCohort {
    pub(crate) fn matches(
        &self,
        snapshot: &ActorSnapshot,
        order: &MissionOrder,
        proposal: &CommandProposal,
    ) -> bool {
        let Some(own) = snapshot.own(self.unit) else {
            return false;
        };
        let Some(profile) = snapshot.profiles.get(&own.definition) else {
            return false;
        };
        proposal.command.unit() == self.unit
            && proposal.owner == self.owner
            && proposal.epoch == self.epoch
            && proposal.mission == Some(self.mission)
            && order.key() == self.mission
            && order.kind == MissionKind::Defend
            && order.target == Some(self.target)
            && snapshot.tick < self.expires
            && snapshot.tick < order.deadline.min(order.expires).min(proposal.valid_until)
            && own.active
            && own.health > 0.
            && own.role == UnitRole::Combat
            && own.speed > 0.
            && profile.combat.ground_movement
            && order.deviations.contains(&PermittedDeviation::Reposition)
            && order
                .deviations
                .contains(&PermittedDeviation::ChangeFormation)
            && matches!(
                proposal.command,
                CoreCommand::CombatIntent {
                    target: None,
                    pursuit: false,
                    ..
                }
            )
            && profile.combat.radius == self.radius
            && snapshot.own_movement_classes.get(&self.unit) == Some(&self.class)
            && snapshot
                .own(self.factory)
                .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Factory)
            && snapshot.own(self.target).is_some_and(|u| {
                u.active
                    && u.health > 0.
                    && (!Region {
                        center: u.position,
                        radius: 256.,
                    }
                    .contains(own.position)
                        || (self.local_clearance
                            && self
                                .final_goal
                                .is_none_or(|goal| own.position.distance(goal) > 1.)))
            })
    }
}

/// A normal Defend asset's 256-unit final station leash is distinct from the
/// parent MissionOrder's movement authority. Explicit narrower assignments are
/// excluded by the caller; this helper never relaxes a StayWithin constraint.
pub(crate) fn eligible(
    snapshot: &ActorSnapshot,
    lanes: &FactoryReleaseLanes,
    order: &MissionOrder,
    proposal: &CommandProposal,
) -> Option<Region> {
    eligible_checked(snapshot, lanes, order, proposal).ok()
}

/// `eligible` with the first failing predicate named, in evaluation order.
pub(crate) fn eligible_checked(
    snapshot: &ActorSnapshot,
    lanes: &FactoryReleaseLanes,
    order: &MissionOrder,
    proposal: &CommandProposal,
) -> Result<Region, EligibilityRefusal> {
    use EligibilityRefusal as R;
    if order.kind != MissionKind::Defend {
        return Err(R::MissionNotDefend);
    }
    if snapshot.tick >= order.deadline.min(order.expires).min(proposal.valid_until) {
        return Err(R::OrderOrProposalExpired);
    }
    if proposal.mission != Some(order.key()) {
        return Err(R::ProposalMissionMismatch);
    }
    if !order.deviations.contains(&PermittedDeviation::Reposition) {
        return Err(R::RepositionNotPermitted);
    }
    if !order
        .deviations
        .contains(&PermittedDeviation::ChangeFormation)
    {
        return Err(R::ChangeFormationNotPermitted);
    }
    if lanes.tick != snapshot.tick {
        return Err(R::LanesStale);
    }
    if lanes.lanes.is_empty() {
        return Err(R::NoLanes);
    }
    let CoreCommand::CombatIntent {
        unit,
        destination: Some(_),
        target: None,
        pursuit: false,
    } = proposal.command
    else {
        return Err(R::NotQuietDestinationIntent);
    };
    let own = snapshot
        .own(unit)
        .filter(|u| u.active && u.health > 0. && u.role == UnitRole::Combat && u.speed > 0.)
        .ok_or(R::UnitNotActiveCombatMover)?;
    let profile = snapshot
        .profiles
        .get(&own.definition)
        .ok_or(R::UnitProfileMissing)?;
    if !profile.combat.ground_movement
        || profile.combat.radius <= 0.
        || !profile.combat.radius.is_finite()
    {
        return Err(R::UnitNotGroundMovable);
    }
    let asset = snapshot
        .own(order.target.ok_or(R::AssetMissing)?)
        .ok_or(R::AssetMissing)?;
    if !(asset.active
        && asset.health > 0.
        && matches!(asset.role, UnitRole::Factory | UnitRole::Structure))
    {
        return Err(R::AssetNotActiveStructure);
    }
    let final_leash = Region {
        center: asset.position,
        radius: 256.,
    };
    // Being near the defended asset is not permission to park in a factory
    // release capsule. Local lane occupants need the same guarded route as
    // distant arrivals; already quiet local stations remain undisturbed.
    if final_leash.contains(own.position)
        && lanes.allows_station(own.position, profile.combat.radius)
    {
        return Err(R::InsideFinalLeash);
    }
    if lanes.allows_station(own.position, profile.combat.radius) {
        return Err(R::InsideQuietStation);
    }
    Ok(final_leash)
}

/// The factory whose release lane this body is within a station margin of.
pub(crate) fn source_lane(
    lanes: &FactoryReleaseLanes,
    position: Point2,
    radius: f32,
) -> Option<UnitId> {
    lanes
        .lanes
        .iter()
        .find(|lane| {
            crate::formation_slots::segment_distance(lane.start, lane.end, position)
                <= f64::from(lane.product_radius)
                    + f64::from(radius)
                    + f64::from(crate::factory_release_lanes::STOP_MARGIN)
        })
        .map(|lane| lane.factory)
}

fn legal_point(order: &MissionOrder, point: Point2) -> bool {
    point.finite()
        && order.region.contains(point)
        && order.constraints.iter().all(|constraint| match constraint {
            HardConstraint::StayWithin { region } => region.contains(point),
            // No new resource/command authorization is invented by this planner.
            HardConstraint::WithinAuthorization { .. } => false,
            HardConstraint::Preserve { .. } | HardConstraint::NoPursuit => true,
        })
}

/// Bounded nominations only: the route service evaluates these iff its
/// original start-grid connectors are all refused. The current full edge
/// predicate, not the lane direction, decides whether each prefix is legal.
fn start_connectors(
    lanes: &FactoryReleaseLanes,
    origin: Point2,
    radius: f32,
    continuation: Option<&IngressCohort>,
) -> Vec<Point2> {
    let factory = continuation.map(|cohort| cohort.factory)
        .or_else(|| source_lane(lanes, origin, radius));
    let Some(lane) = lanes.lanes.iter().find(|lane| Some(lane.factory) == factory) else {
        return vec![];
    };
    let dx = lane.end.x - lane.start.x;
    let dz = lane.end.z - lane.start.z;
    let length = dx.hypot(dz);
    if !length.is_finite() || length <= 0. {
        return vec![];
    }
    [16., 32., 64., 128.].into_iter().map(|span| Point2::new(
        origin.x + dx / length * span,
        origin.z + dz / length * span,
    )).collect()
}

/// The same bounded lane-relative spans, rotated onto both lane normals.
/// These remain FIRST vertices checked from the actual pose. The route service
/// never consults them while an original or primary grid connector exists.
fn secondary_start_connectors(origin: Point2, primary: &[Point2]) -> Vec<Point2> {
    if primary.len() > 4 { return vec![]; }
    primary.iter().flat_map(|point| {
        let dx = point.x - origin.x;
        let dz = point.z - origin.z;
        [Point2::new(origin.x - dz, origin.z + dx),
            Point2::new(origin.x + dz, origin.z - dx)]
    }).collect()
}

/// Exactly one route query for an already-selected legal final station. Every
/// actual edge is checked against current bodies, public rectangles and threats;
/// the caller must not issue an unchecked chord to a later route vertex. The
/// refusal is typed and `facts` records the single query; the counters only
/// observe the existing edge predicate and never add a route query.
pub(crate) fn plan(
    snapshot: &ActorSnapshot,
    lanes: &FactoryReleaseLanes,
    order: &MissionOrder,
    proposal: &CommandProposal,
    final_station: Point2,
    continuation: Option<&IngressCohort>,
    facts: &mut RouteFacts,
) -> Result<ReleaseIngress, IngressRefusal> {
    use IngressRefusal as R;
    facts.length_cap = MAX_INGRESS_LENGTH;
    facts.waypoint_cap = MAX_INGRESS_WAYPOINTS;
    facts.expansion_cap = MAX_INGRESS_EXPANDED;
    facts.final_station = Some(final_station);
    let continued = continuation.filter(|c| c.matches(snapshot, order, proposal));
    let final_leash = if continued.is_some() {
        if lanes.tick != snapshot.tick
            || !lanes
                .lanes
                .iter()
                .any(|lane| Some(lane.factory) == continued.map(|c| c.factory))
        {
            return Err(R::ContinuationLaneGone);
        }
        Region {
            center: snapshot
                .own(order.target.ok_or(R::MissionTargetMissing)?)
                .ok_or(R::MissionTargetMissing)?
                .position,
            radius: 256.,
        }
    } else {
        eligible_checked(snapshot, lanes, order, proposal).map_err(R::NotEligible)?
    };
    let unit = proposal.command.unit();
    let own = snapshot.own(unit).ok_or(R::UnitMissing)?;
    let radius = snapshot
        .profiles
        .get(&own.definition)
        .ok_or(R::UnitProfileMissing)?
        .combat
        .radius;
    facts.from = Some(own.position);
    facts.straight_distance = Some(f64::from(own.position.distance(final_station)));
    if !final_leash.contains(final_station) {
        return Err(R::StationOutsideFinalLeash);
    }
    if !lanes.allows_station(final_station, radius) {
        return Err(R::StationInsideQuietLane);
    }
    if !legal_point(order, own.position) {
        return Err(R::UnitPositionIllegalForMission);
    }
    if !legal_point(order, final_station) {
        return Err(R::StationIllegalForMission);
    }
    let terrain = snapshot
        .known_terrain
        .as_ref()
        .ok_or(R::TerrainKnowledgeMissing)?;
    let service = terrain
        .service()
        .map_err(|_| R::TerrainServiceUnavailable)?;
    let class = snapshot
        .own_movement_classes
        .get(&unit)
        .ok_or(R::MovementClassUnknown)?;
    let guard = QuietStationGuard::new(snapshot, lanes);
    let edges = std::cell::Cell::new(EdgeRefusals::default());
    let allows = |from: Point2, to: Point2| {
        let mut e = edges.get();
        e.calls = e.calls.saturating_add(1);
        let ok = if !(legal_point(order, from) && legal_point(order, to)) {
            e.illegal_for_mission = e.illegal_for_mission.saturating_add(1);
            false
        } else if !(f64::from(own.position.distance(from)) <= MAX_INGRESS_LENGTH
            && f64::from(own.position.distance(to)) <= MAX_INGRESS_LENGTH)
        {
            e.displacement_over_cap = e.displacement_over_cap.saturating_add(1);
            false
        } else if !lanes.allows_transit_segment(own.position, from, to, radius) {
            e.lane_transit = e.lane_transit.saturating_add(1);
            false
        } else {
            // Inspect the same predicate once; classifications never rerun it.
            let (allowed, refusal) = guard.inspect_segment(unit, from, to);
            if !allowed {
                e.body_guard = e.body_guard.saturating_add(1);
                use crate::factory_release_lanes::QuietGuardRefusal;
                match refusal {
                    Some(QuietGuardRefusal::UnknownContact(id)) => {
                        e.unknown_contact = e.unknown_contact.saturating_add(1);
                        e.first_unknown_contact.get_or_insert(id);
                    }
                    Some(QuietGuardRefusal::HeightDependentContact(id)) => {
                        e.height_dependent_contact = e.height_dependent_contact.saturating_add(1);
                        e.first_height_dependent_contact.get_or_insert(id);
                    }
                    None => {}
                }
            }
            allowed
        };
        edges.set(e);
        ok
    };
    // Dynamic circles are checked by the edge guard, preserving legal native
    // tangency at the original pose. TerrainService's obstacle API deliberately
    // rejects tangency even at the query origin, which cannot prove this exit.
    facts.query_issued = true;
    let connectors = start_connectors(lanes, own.position, radius, continued);
    let secondary = secondary_start_connectors(own.position, &connectors);
    let route = service.route_with_constraints_and_start_connector_fallbacks(
        class,
        own.position,
        final_station,
        radius,
        &[],
        &[],
        &connectors,
        &secondary,
        allows,
    );
    // Search-time counts only; the later re-checks below do not count.
    facts.refused_edges = edges.get();
    let route = route.map_err(|error| {
        facts.error = Some(error.into());
        R::RouteQueryFailed(error.into())
    })?;
    facts.expanded = Some(route.expanded);
    facts.waypoints = Some(route.waypoints.len());
    facts.measured_length = Some(route.length);
    if route.expanded > MAX_INGRESS_EXPANDED {
        return Err(R::RouteExpansionBound);
    }
    if route.waypoints.len() > MAX_INGRESS_WAYPOINTS {
        return Err(R::RouteWaypointBound);
    }
    if !route.length.is_finite() {
        return Err(R::RouteLengthNotFinite);
    }
    if route.length > MAX_INGRESS_LENGTH {
        return Err(R::RouteLengthOverCap);
    }
    if route.waypoints.first() != Some(&own.position)
        || route.waypoints.last() != Some(&final_station)
    {
        return Err(R::RouteEndpointMismatch);
    }
    if !route
        .waypoints
        .windows(2)
        .all(|edge| allows(edge[0], edge[1]))
    {
        return Err(R::RouteEdgeRecheckFailed);
    }
    let remaining = order
        .deadline
        .min(order.expires)
        .min(proposal.valid_until)
        .0
        .saturating_sub(snapshot.tick.0) as f64
        / 30.;
    if route.length / f64::from(own.speed) > remaining {
        return Err(R::TravelTimeExceedsAuthority);
    }
    let first = *route
        .waypoints
        .iter()
        .skip(1)
        .find(|&&point| point != own.position)
        .ok_or(R::NoFirstWaypoint)?;
    // Duplicated origin vertices are harmless; no other shortcut is allowed.
    if !allows(own.position, first) {
        return Err(R::FirstEdgeRefused);
    }
    let proof = PrequalifiedTransit::new(snapshot, proposal, order.key(), own.position, first)
        .ok_or(R::TransitProofUnavailable)?;
    let factory = if let Some(c) = continued {
        c.factory
    } else {
        source_lane(lanes, own.position, radius).ok_or(R::SourceLaneNotFound)?
    };
    let cohort = IngressCohort {
        unit,
        owner: proposal.owner,
        epoch: proposal.epoch,
        mission: order.key(),
        factory,
        target: order.target.ok_or(R::MissionTargetMissing)?,
        final_goal: Some(final_station),
        expires: order.expires.min(order.deadline).min(proposal.valid_until),
        local_clearance: continued.map_or_else(
            || final_leash.contains(own.position),
            |cohort| cohort.local_clearance,
        ),
        class: class.clone(),
        radius,
    };
    facts.accepted = true;
    Ok(ReleaseIngress {
        final_station,
        first_waypoint: first,
        path: route.waypoints,
        proof,
        cohort,
    })
}
