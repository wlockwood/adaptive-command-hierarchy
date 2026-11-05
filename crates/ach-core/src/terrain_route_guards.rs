//! Per-unit movement constraints retained across terrain route replacement.
use crate::{
    ActorSnapshot, CommandProposal, ControllerId, MissionKey, Point2, Tick, UnitId,
    formation_slots::segment_distance,
};
use serde::Serialize;

/// Ephemeral owner proof of one exact segment in a fully qualified ingress.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PrequalifiedTransit {
    pub tick: Tick,
    pub unit: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub mission: MissionKey,
    pub from: Point2,
    pub to: Point2,
    snapshot_fingerprint: u64,
}
impl PrequalifiedTransit {
    pub fn new(
        s: &ActorSnapshot,
        p: &CommandProposal,
        mission: MissionKey,
        from: Point2,
        to: Point2,
    ) -> Option<Self> {
        s.validate().ok()?;
        if !from.finite() || !to.finite() {
            return None;
        }
        Some(Self {
            tick: s.tick,
            unit: p.command.unit(),
            owner: p.owner,
            epoch: p.epoch,
            mission,
            from,
            to,
            snapshot_fingerprint: transit_fingerprint(s)?,
        })
    }
    pub(crate) fn matches(
        &self,
        s: &ActorSnapshot,
        p: &CommandProposal,
        mission: MissionKey,
        from: Point2,
        to: Point2,
    ) -> bool {
        self.tick == s.tick
            && self.unit == p.command.unit()
            && self.owner == p.owner
            && self.epoch == p.epoch
            && self.mission == mission
            && p.mission == Some(mission)
            && self.from == from
            && self.to == to
            && s.validate().is_ok()
            && transit_fingerprint(s) == Some(self.snapshot_fingerprint)
    }
}
fn transit_fingerprint(s: &ActorSnapshot) -> Option<u64> {
    // Covers every current legal body/contact/profile/class/terrain/pose fact;
    // no borrowed referee state and no RNG. Only opt-in ingress pays this cost.
    let bytes = serde_json::to_vec(s).ok()?;
    Some(bytes.iter().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    }))
}

/// Hard movement limits from the final combat station request.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RouteMovementGuard {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prequalified_transit: Option<PrequalifiedTransit>,
    pub fixed: bool,
    pub movement_limit: Option<(Point2, f32)>,
    pub forward_limit: Option<(Point2, Point2)>,
    pub maximum_distance: Option<(Point2, f32)>,
    pub minimum_ranges: Vec<(Point2, f32)>,
    /// Scalar route guards cannot prove a height-dependent engagement band.
    /// Keep the allocator's final command until route search supports it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub height_dependent_station: bool,
}

impl RouteMovementGuard {
    pub(crate) fn from_slot_request(
        request: &crate::formation_slots::SlotRequest,
        snapshot: &ActorSnapshot,
    ) -> Self {
        let mut minimum_ranges = request.exclusion_zones.clone();
        if let Some((target, _)) = request.firing_limit {
            minimum_ranges.push((target, request.minimum_firing_distance));
        }
        Self {
            prequalified_transit: None,
            fixed: request.fixed,
            movement_limit: request.movement_limit,
            forward_limit: request.forward_limit,
            maximum_distance: request.firing_limit,
            minimum_ranges,
            height_dependent_station: request.firing_limit.is_some()
                && snapshot
                    .own(request.unit)
                    .and_then(|own| snapshot.profiles.get(&own.definition))
                    .is_some_and(|p| p.combat.range_envelope.is_some()),
        }
    }

    /// Check the complete polyline, preserving recovery allowances relative to
    /// its original origin rather than granting new slack at every waypoint.
    pub fn allows_path(&self, origin: Point2, points: &[Point2]) -> bool {
        self.allows_from(origin, origin, points)
    }

    /// Validate one search edge with recovery caps anchored to the unit's
    /// original position, without inventing a straight origin-to-edge chord.
    pub fn allows_segment(&self, origin: Point2, from: Point2, to: Point2) -> bool {
        self.allows_from(origin, from, &[from, to])
    }

    fn allows_from(&self, origin: Point2, from: Point2, points: &[Point2]) -> bool {
        let valid_ring = |(center, radius): &(Point2, f32)| {
            center.finite() && radius.is_finite() && *radius >= 0.0
        };
        if !origin.finite()
            || points.iter().any(|point| !point.finite())
            || self
                .movement_limit
                .as_ref()
                .is_some_and(|ring| !valid_ring(ring))
            || self
                .maximum_distance
                .as_ref()
                .is_some_and(|ring| !valid_ring(ring))
            || self.minimum_ranges.iter().any(|ring| !valid_ring(ring))
            || self
                .forward_limit
                .is_some_and(|(a, b)| !a.finite() || !b.finite())
        {
            return false;
        }
        // Use f64 for derived geometry so finite f32 coordinates cannot
        // overflow a squared distance or projection and silently pass a cap.
        let distance = |a: Point2, b: Point2| {
            (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.z) - f64::from(b.z))
        };
        let mut previous = from;
        for &point in points {
            if self.fixed && point != origin {
                return false;
            }
            // A disk and a half-plane are convex: checking each vertex also
            // bounds every intervening segment.
            for &(center, radius) in self
                .movement_limit
                .iter()
                .chain(self.maximum_distance.iter())
            {
                if distance(point, center) > f64::from(radius).max(distance(origin, center)) {
                    return false;
                }
            }
            if let Some((a, b)) = self.forward_limit {
                let projection = |p: Point2| {
                    (f64::from(p.x) - f64::from(a.x)) * (f64::from(b.x) - f64::from(a.x))
                        + (f64::from(p.z) - f64::from(a.z)) * (f64::from(b.z) - f64::from(a.z))
                };
                if projection(point) > projection(origin).max(0.0) + 0.001 {
                    return false;
                }
            }
            for &(center, radius) in &self.minimum_ranges {
                if segment_distance(previous, point, center) + 0.001
                    < f64::from(radius).min(distance(origin, center))
                {
                    return false;
                }
            }
            previous = point;
        }
        true
    }
}
