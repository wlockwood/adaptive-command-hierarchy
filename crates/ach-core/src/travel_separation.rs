//! Bounded local travel steering. Terminal stations remain owned by the caller.
//!
//! Complete motion facts use a bounded turn/acceleration forecast; older
//! snapshots retain the nominal straight-line estimate. Terrain, routing and
//! collision impulses remain unmodeled. Terminal stations stay with the caller.
use crate::ground_forecast::{GroundMotion, HORIZON, SAMPLES, STEP, STEPS, forecast};
use crate::{OwnUnit, Point2, Region, UnitId};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub(crate) struct TravelRequest<'a> {
    pub unit: &'a OwnUnit,
    pub goal: Option<Point2>,
    pub radius: f32,
    /// An actual hold/cancel, not merely a unit protected from steering.
    pub fixed: bool,
    /// Moving protected units reserve their real outgoing goal without detours.
    pub may_steer: bool,
    /// Opt-in transit only: stop an avoidance bearing at its closest station projection.
    pub station_progress: bool,
    /// Legal-observation threat circles; detours cannot cut closer through one.
    pub exclusion_zones: &'a [(Point2, f32)],
    pub motion: Option<GroundMotion>,
    pub movement_limit: Option<(Point2, f32)>,
    pub forward_limit: Option<(Point2, Point2)>,
}

pub(crate) fn steer_travel(
    requests: &[TravelRequest<'_>],
    authority: Region,
    map_size: Point2,
    minimum_separation: f32,
) -> BTreeMap<UnitId, Point2> {
    let _profile = crate::stage_profile::scope(crate::stage_profile::Stage::SteerTravel);
    let mut result = BTreeMap::new();
    if !authority.valid()
        || !map_size.finite()
        || map_size.x <= 0.
        || map_size.z <= 0.
        || !minimum_separation.is_finite()
        || minimum_separation < 0.
    {
        return result;
    }
    let mut counts = BTreeMap::new();
    for r in requests {
        *counts.entry(r.unit.id).or_insert(0) += 1;
    }
    let ordered: BTreeMap<_, _> = requests
        .iter()
        .filter(|r| {
            counts[&r.unit.id] == 1
                && r.unit.active
                && r.unit.health > 0.
                && r.unit.position.finite()
                && r.radius.is_finite()
                && r.radius >= 0.
        })
        .map(|r| (r.unit.id, r))
        .collect();
    let mut paths: BTreeMap<_, _> = ordered
        .iter()
        .map(|(id, r)| (*id, trajectory(r, r.goal)))
        .collect();
    for (&id, r) in &ordered {
        let Some(goal) = r.goal.filter(|p| p.finite()) else {
            continue;
        };
        let distance = r.unit.position.distance(goal);
        if r.fixed
            || !r.may_steer
            || !r.unit.speed.is_finite()
            || r.unit.speed <= 0.
            || distance < 1.
            || !r
                .exclusion_zones
                .iter()
                .all(|(p, d)| p.finite() && d.is_finite() && *d >= 0.)
        {
            continue;
        }
        let nominal = paths[&id];
        let baseline = score(id, nominal, r.radius, &paths, &ordered, minimum_separation);
        if baseline.minimum >= 1. - 0.001 {
            continue;
        }
        // Score the actual extended waypoint when forecasting physical motion,
        // rather than predicting braking at a short goal that is never issued.
        let reach = if r.motion.is_some_and(|m| m.valid(r.unit.speed)) {
            (r.unit.speed * 3.0 + minimum_separation).min(distance)
        } else {
            (r.unit.speed * HORIZON).min(distance)
        };
        if !reach.is_finite() || reach < 1. {
            continue;
        }
        let dx = (goal.x - r.unit.position.x) / distance;
        let dz = (goal.z - r.unit.position.z) / distance;
        let mut best = baseline;
        let mut selected = None;
        // The same right-of-travel preference gives opposite world sides to
        // head-on pairs. Sorted UnitIds reserve earlier accepted paths; there
        // is no random side reselection or dependency on input vector order.
        for degrees in [15_f32, -15., 30., -30., 45., -45., 60., -60., 75., -75.] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let mut p = Point2::new(
                r.unit.position.x + reach * (dx * cos - dz * sin),
                r.unit.position.z + reach * (dz * cos + dx * sin),
            );
            if r.station_progress {
                p = station_progress_point(r.unit.position, goal, p);
            }
            if !legal(r, p, authority, map_size) {
                continue;
            }
            let path = trajectory(r, Some(p));
            let candidate = score(id, path, r.radius, &paths, &ordered, minimum_separation);
            if candidate.better_than(best) {
                best = candidate;
                selected = Some((p, path));
            }
        }
        if let Some((p, path)) = selected {
            result.insert(id, p);
            paths.insert(id, path);
        }
    }
    result
}

/// Choose individual firing yields against the actual outgoing station commands.
/// A hold needs known legal kinematics for every moving reservation; missing
/// motion is never evidence of instantaneous stopping. Nominal detour scoring
/// remains separate so this does not enable global physical travel prediction.
#[cfg(test)]
pub(crate) fn firing_yields(
    requests: &[TravelRequest<'_>],
    firing_limits: &BTreeMap<UnitId, (Point2, f32)>,
    motions: &BTreeMap<UnitId, GroundMotion>,
    authority: Region,
    map: Point2,
    spacing: f32,
) -> (BTreeSet<UnitId>, BTreeSet<UnitId>) {
    firing_yields_reaction(
        requests,
        firing_limits,
        motions,
        authority,
        map,
        spacing,
        0.0,
    )
}

pub(crate) fn firing_yields_reaction(
    requests: &[TravelRequest<'_>],
    firing_limits: &BTreeMap<UnitId, (Point2, f32)>,
    motions: &BTreeMap<UnitId, GroundMotion>,
    authority: Region,
    map: Point2,
    spacing: f32,
    reaction_seconds: f32,
) -> (BTreeSet<UnitId>, BTreeSet<UnitId>) {
    let _profile = crate::stage_profile::scope(crate::stage_profile::Stage::FiringYields);
    let mut ordered = BTreeMap::new();
    for r in requests {
        if ordered.insert(r.unit.id, r).is_some() {
            return (BTreeSet::new(), BTreeSet::new());
        }
    }
    if !reaction_seconds.is_finite() || !(0.0..=HORIZON).contains(&reaction_seconds) {
        return (BTreeSet::new(), BTreeSet::new());
    }
    let mut paths: BTreeMap<_, Vec<Point2>> = BTreeMap::new();
    for (&id, r) in &ordered {
        if let Some(&motion) = motions.get(&id).filter(|m| m.valid(r.unit.speed)) {
            let Some(curve) = crate::ground_forecast::forecast_reaction(
                r.unit.position,
                r.unit.speed,
                if r.fixed { None } else { r.goal },
                motion,
                reaction_seconds,
            ) else {
                return (BTreeSet::new(), BTreeSet::new());
            };
            paths.insert(id, curve);
        } else if r.fixed || r.unit.speed <= 0. {
            let steps = ((HORIZON + reaction_seconds) / STEP).ceil() as usize;
            paths.insert(id, vec![r.unit.position; steps + 1]);
        } else {
            return (BTreeSet::new(), BTreeSet::new());
        }
    }
    let conflicts: BTreeSet<_> = ordered
        .iter()
        .filter_map(|(&id, r)| {
            (reaction_score(id, &paths[&id], r.radius, &paths, &ordered, spacing) < 1. - 0.001)
                .then_some(id)
        })
        .collect();
    let mut holds = BTreeSet::new();
    if !authority.valid()
        || !map.finite()
        || !spacing.is_finite()
        || ordered.values().any(|r| {
            !r.fixed
                && r.goal.is_some()
                && r.unit.speed > 0.
                && !motions
                    .get(&r.unit.id)
                    .is_some_and(|m| m.valid(r.unit.speed))
        })
    {
        return (holds, conflicts);
    }
    for (&id, &(focus, range)) in firing_limits {
        let Some(r) = ordered.get(&id) else { continue };
        let Some(&motion) = motions.get(&id).filter(|m| m.valid(r.unit.speed)) else {
            continue;
        };
        if r.fixed
            || !conflicts.contains(&id)
            || !range.is_finite()
            || range <= 0.
            || !focus.finite()
        {
            continue;
        }
        // An earlier individual yield may already have cleared this crossing.
        // Do not stop the passing member as well.
        if reaction_score(id, &paths[&id], r.radius, &paths, &ordered, spacing) >= 1. - 0.001 {
            continue;
        }
        // This yields to a passing command, never to a second stopped unit.
        // Recheck from fresh motion each decision instead of blindly resuming
        // an unsafe station chord when a wall-clock timeout expires.
        if !ordered.iter().any(|(&other, request)| {
            other != id
                && !request.fixed
                && !holds.contains(&other)
                && request.goal.is_some_and(|goal| {
                    paths[&other].last().unwrap().distance(goal) + 0.001
                        < request.unit.position.distance(goal)
                })
                && closest_curves(&paths[&id], &paths[&other])
                    < spacing.max(r.radius + request.radius + 8.) - 0.001
        }) {
            continue;
        }
        let Some(points) = crate::ground_forecast::forecast_reaction(
            r.unit.position,
            r.unit.speed,
            None,
            motion,
            reaction_seconds,
        ) else {
            continue;
        };
        if points[points.len() - 1].distance(points[points.len() - 2]) > 0.001
            || !points.iter().all(|p| {
                authority.contains(*p)
                    && p.x >= r.radius
                    && p.z >= r.radius
                    && p.x <= map.x - r.radius
                    && p.z <= map.z - r.radius
                    && p.distance(focus) <= range
                    && r.movement_limit.is_none_or(|(c, d)| p.distance(c) <= d)
                    && r.forward_limit.is_none_or(|(a, b)| {
                        (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z) <= 0.001
                    })
            })
            || !points.windows(2).all(|pair| {
                r.exclusion_zones.iter().all(|(c, d)| {
                    segment_distance(pair[0], pair[1], *c) + 0.001
                        >= d.min(r.unit.position.distance(*c))
                })
            })
        {
            continue;
        }
        if reaction_score(id, &points, r.radius, &paths, &ordered, spacing) >= 1. - 0.001 {
            paths.insert(id, points);
            holds.insert(id);
        }
    }
    (holds, conflicts)
}

fn closest_curves(a: &[Point2], b: &[Point2]) -> f32 {
    a.windows(2)
        .zip(b.windows(2))
        .map(|(a, b)| {
            segment_distance(
                Point2::new(a[0].x - b[0].x, a[0].z - b[0].z),
                Point2::new(a[1].x - b[1].x, a[1].z - b[1].z),
                Point2::new(0., 0.),
            )
        })
        .fold(f32::INFINITY, f32::min)
}
fn reaction_score(
    id: UnitId,
    path: &[Point2],
    radius: f32,
    paths: &BTreeMap<UnitId, Vec<Point2>>,
    requests: &BTreeMap<UnitId, &TravelRequest<'_>>,
    spacing: f32,
) -> f32 {
    paths
        .iter()
        .filter(|(other, _)| **other != id)
        .map(|(other, other_path)| {
            closest_curves(path, other_path)
                / spacing.max(radius + requests[other].radius + 8.).max(1.)
        })
        .fold(1., f32::min)
}

/// A factory focus alone is insufficient authority for broad combat detours.
/// This narrower exception routes only a physically predicted crossing with
/// an already useful firing ally; no station or firing reservation is moved.
pub(crate) fn useful_peer_crossing(
    r: &TravelRequest<'_>,
    requests: &[TravelRequest<'_>],
    useful: &BTreeMap<UnitId, (Point2, f32)>,
    motions: &BTreeMap<UnitId, GroundMotion>,
    spacing: f32,
    reaction_seconds: f32,
) -> bool {
    let Some(&motion) = motions.get(&r.unit.id).filter(|m| m.valid(r.unit.speed)) else {
        return false;
    };
    let Some(path) = crate::ground_forecast::forecast_reaction(
        r.unit.position,
        r.unit.speed,
        r.goal,
        motion,
        reaction_seconds,
    ) else {
        return false;
    };
    requests
        .iter()
        .filter(|other| other.unit.id != r.unit.id && useful.contains_key(&other.unit.id))
        .any(|other| {
            let Some(&motion) = motions
                .get(&other.unit.id)
                .filter(|m| m.valid(other.unit.speed))
            else {
                return false;
            };
            let Some(peer) = crate::ground_forecast::forecast_reaction(
                other.unit.position,
                other.unit.speed,
                if other.fixed { None } else { other.goal },
                motion,
                reaction_seconds,
            ) else {
                return false;
            };
            closest_curves(&path, &peer) < spacing.max(r.radius + other.radius + 8.) - 0.001
        })
}

#[derive(Clone, Copy)]
struct Trajectory {
    start: Point2,
    end: Point2,
    arrival: f32,
    curve: Option<[Point2; SAMPLES]>,
    /// `[min_x, max_x, min_z, max_z]` of every position `at` can return;
    /// `None` when any defining point is non-finite (disables pruning).
    bounds: Option<[f32; 4]>,
}
impl Trajectory {
    fn at(&self, t: f32) -> Point2 {
        if let Some(points) = &self.curve {
            let t = t.clamp(0.0, HORIZON);
            let index = ((t / STEP).floor() as usize).min(STEPS - 1);
            let begin = index as f32 * STEP;
            let finish = ((index + 1) as f32 * STEP).min(HORIZON);
            let f = ((t - begin) / (finish - begin)).clamp(0.0, 1.0);
            return Point2::new(
                points[index].x + (points[index + 1].x - points[index].x) * f,
                points[index].z + (points[index + 1].z - points[index].z) * f,
            );
        }
        let f = if self.arrival > 0. {
            (t / self.arrival).clamp(0., 1.)
        } else {
            0.
        };
        Point2::new(
            self.start.x + (self.end.x - self.start.x) * f,
            self.start.z + (self.end.z - self.start.z) * f,
        )
    }
}
fn trajectory(r: &TravelRequest<'_>, goal: Option<Point2>) -> Trajectory {
    let start = r.unit.position;
    if let Some(motion) = r.motion
        && let Some(curve) = forecast(
            start,
            r.unit.speed,
            if r.fixed { None } else { goal },
            motion,
        )
    {
        return Trajectory {
            start,
            end: curve[STEPS],
            arrival: HORIZON,
            curve: Some(curve),
            bounds: bounds_of(curve.iter().copied()),
        };
    }
    if r.fixed || !r.unit.speed.is_finite() || r.unit.speed <= 0. {
        return Trajectory {
            start,
            end: start,
            arrival: 0.,
            curve: None,
            bounds: bounds_of([start].into_iter()),
        };
    }
    let end = goal.filter(|p| p.finite()).unwrap_or(start);
    Trajectory {
        start,
        end,
        arrival: start.distance(end) / r.unit.speed,
        curve: None,
        bounds: bounds_of([start, end].into_iter()),
    }
}

#[derive(Clone, Copy)]
struct Score {
    minimum: f32,
    exposure: f32,
}
impl Score {
    fn better_than(self, other: Self) -> bool {
        self.minimum > other.minimum + 0.001
            || ((self.minimum - other.minimum).abs() <= 0.001
                && self.exposure < other.exposure - 0.001)
    }
}
fn score(
    id: UnitId,
    path: Trajectory,
    radius: f32,
    paths: &BTreeMap<UnitId, Trajectory>,
    requests: &BTreeMap<UnitId, &TravelRequest<'_>>,
    minimum_separation: f32,
) -> Score {
    let mut result = Score {
        minimum: 1.,
        exposure: 0.,
    };
    for (&other, other_path) in paths {
        if id == other {
            continue;
        }
        let clearance = minimum_separation
            .max(radius + requests[&other].radius + 8.)
            .max(1.);
        // Skipping a provably clear pair cannot change `minimum` (it only ever
        // takes values below 1); exposure below does not use the closest approach.
        if !provably_clear(&path, other_path, clearance) {
            result.minimum = result
                .minimum
                .min(closest_approach(path, *other_path) / clearance);
        }
        // Current overlap cannot be undone at t=0. Future deficit breaks that
        // tie, preferring paths that spread the group sooner over waiting.
        for t in [0.25, 0.5, 0.75, 1., HORIZON] {
            let deficit = (1. - path.at(t).distance(other_path.at(t)) / clearance).max(0.);
            result.exposure += deficit * deficit;
        }
    }
    result
}

fn closest_approach(a: Trajectory, b: Trajectory) -> f32 {
    crate::stage_profile::count(crate::stage_profile::Counter::ClosestApproach, 1);
    // Four fixed sample times plus the interior curve samples; a stack array
    // avoids a heap allocation per call on this very hot path.
    let mut times = [0.0_f32; 4 + STEPS - 1];
    times[0] = 0.;
    times[1] = a.arrival.clamp(0., HORIZON);
    times[2] = b.arrival.clamp(0., HORIZON);
    times[3] = HORIZON;
    let mut len = 4;
    if a.curve.is_some() || b.curve.is_some() {
        for i in 1..STEPS {
            times[len] = i as f32 * STEP;
            len += 1;
        }
    }
    times[..len].sort_by(f32::total_cmp);
    // Same semantics as `Vec::dedup`: drop values equal to the last one kept.
    let mut unique = 0;
    for i in 0..len {
        if unique == 0 || times[i] != times[unique - 1] {
            times[unique] = times[i];
            unique += 1;
        }
    }
    let relative = |t| {
        let p = a.at(t);
        let q = b.at(t);
        Point2::new(p.x - q.x, p.z - q.z)
    };
    // Evaluate each sample time once and carry it into the next window.
    let mut previous = relative(times[0]);
    let mut best = f32::INFINITY;
    for &t in &times[1..unique] {
        let next = relative(t);
        best = best.min(segment_distance(previous, next, Point2::new(0., 0.)));
        previous = next;
    }
    best
}

/// Slack that dominates any f32 rounding in `Trajectory::at` and
/// `segment_distance`, so a pair is only skipped when it is unambiguously clear.
const PRUNE_MARGIN: f32 = 1.0;

/// True only when the trajectories provably stay farther apart than
/// `clearance`, i.e. `closest_approach(a, b) / clearance` could not lower a
/// score that starts at 1. Every sampled position lies in its trajectory's
/// bounding box, so box separation is a lower bound on the closest approach.
fn provably_clear(a: &Trajectory, b: &Trajectory, clearance: f32) -> bool {
    let (Some(a), Some(b)) = (a.bounds, b.bounds) else {
        return false;
    };
    let gap_x = (a[0] - b[1]).max(b[0] - a[1]).max(0.);
    let gap_z = (a[2] - b[3]).max(b[2] - a[3]).max(0.);
    let limit = clearance + PRUNE_MARGIN;
    gap_x * gap_x + gap_z * gap_z > limit * limit
}

fn bounds_of(points: impl Iterator<Item = Point2>) -> Option<[f32; 4]> {
    let mut bounds = [f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY];
    for p in points {
        if !p.finite() {
            return None;
        }
        bounds[0] = bounds[0].min(p.x);
        bounds[1] = bounds[1].max(p.x);
        bounds[2] = bounds[2].min(p.z);
        bounds[3] = bounds[3].max(p.z);
    }
    Some(bounds)
}

fn legal(r: &TravelRequest<'_>, p: Point2, authority: Region, map: Point2) -> bool {
    p.finite()
        && authority.contains(p)
        && p.x >= r.radius
        && p.z >= r.radius
        && p.x < map.x
        && p.z < map.z
        && p.x <= map.x - r.radius
        && p.z <= map.z - r.radius
        && (!r.station_progress
            || r.goal
                .is_some_and(|goal| p.distance(goal) < r.unit.position.distance(goal)))
        && r.movement_limit.is_none_or(|(c, d)| p.distance(c) <= d)
        && r.forward_limit
            .is_none_or(|(a, b)| (p.x - a.x) * (b.x - a.x) + (p.z - a.z) * (b.z - a.z) <= 0.001)
        && r.exclusion_zones.iter().all(|(center, clearance)| {
            p.distance(*center) >= *clearance
                && segment_distance(r.unit.position, p, *center) + 0.001
                    >= clearance.min(r.unit.position.distance(*center))
        })
        && curve_legal(r, p, authority, map)
}

fn curve_legal(r: &TravelRequest<'_>, p: Point2, authority: Region, map: Point2) -> bool {
    let Some(motion) = r.motion.filter(|m| m.valid(r.unit.speed)) else {
        return true;
    };
    let Some(points) = forecast(r.unit.position, r.unit.speed, Some(p), motion) else {
        return false;
    };
    let start = r.unit.position;
    let region_bound = authority.radius.max(start.distance(authority.center)) + 0.001;
    points.iter().all(|q| {
        q.distance(authority.center) <= region_bound
            && q.x >= r.radius.min(start.x) - 0.001
            && q.z >= r.radius.min(start.z) - 0.001
            && q.x <= (map.x - r.radius).max(start.x) + 0.001
            && q.z <= (map.z - r.radius).max(start.z) + 0.001
            && r.movement_limit
                .is_none_or(|(c, d)| q.distance(c) <= d.max(start.distance(c)) + 0.001)
            && r.forward_limit.is_none_or(|(a, b)| {
                (q.x - a.x) * (b.x - a.x) + (q.z - a.z) * (b.z - a.z)
                    <= ((start.x - a.x) * (b.x - a.x) + (start.z - a.z) * (b.z - a.z)).max(0.0)
                        + 0.001
            })
    }) && points.windows(2).all(|pair| {
        r.exclusion_zones.iter().all(|(c, d)| {
            segment_distance(pair[0], pair[1], *c) + 0.001 >= d.min(start.distance(*c))
        })
    })
}

fn segment_distance(a: Point2, b: Point2, p: Point2) -> f32 {
    let dx = b.x - a.x;
    let dz = b.z - a.z;
    let d = dx * dx + dz * dz;
    let t = if d > 0. {
        ((p.x - a.x) * dx + (p.z - a.z) * dz) / d
    } else {
        0.
    }
    .clamp(0., 1.);
    p.distance(Point2::new(a.x + dx * t, a.z + dz * t))
}

/// End an avoidance bearing before it starts increasing station distance.
pub(crate) fn station_progress_point(start: Point2, goal: Point2, point: Point2) -> Point2 {
    let length = start.distance(point);
    if !length.is_finite() || length <= 0. {
        return start;
    }
    let dx = (point.x - start.x) / length;
    let dz = (point.z - start.z) / length;
    let projection = ((goal.x - start.x) * dx + (goal.z - start.z) * dz).max(0.);
    let reach = length.min(projection);
    Point2::new(start.x + dx * reach, start.z + dz * reach)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn unit(id: u64, x: f32, z: f32, speed: f32) -> OwnUnit {
        OwnUnit {
            id: UnitId(id),
            definition: "test".into(),
            position: Point2::new(x, z),
            health: 100.,
            max_health: 100.,
            active: true,
            role: crate::UnitRole::Combat,
            range: 100.,
            speed,
        }
    }
    fn request(unit: &OwnUnit, x: f32, z: f32) -> TravelRequest<'_> {
        TravelRequest {
            unit,
            goal: Some(Point2::new(x, z)),
            radius: 8.,
            fixed: false,
            may_steer: true,
            station_progress: false,
            exclusion_zones: &[],
            motion: None,
            movement_limit: None,
            forward_limit: None,
        }
    }
    fn steer(requests: &[TravelRequest<'_>]) -> BTreeMap<UnitId, Point2> {
        steer_travel(
            requests,
            Region {
                center: Point2::new(500., 500.),
                radius: 700.,
            },
            Point2::new(1000., 1000.),
            80.,
        )
    }
    #[test]
    fn head_on_and_crossing_paths_are_diverted_with_forward_progress() {
        for (other, goal) in [
            (unit(2, 600., 500., 100.), Point2::new(200., 500.)),
            (unit(2, 500., 400., 100.), Point2::new(500., 800.)),
        ] {
            let own = unit(1, 400., 500., 100.);
            let a = request(&own, 800., 500.);
            let b = request(&other, goal.x, goal.z);
            let output = steer(&[a, b]);
            assert!(!output.is_empty(), "intersecting travel needs an override");
            let p = output[&own.id];
            assert!(
                p.x > own.position.x,
                "steering must retain forward progress"
            );
            assert!((p.z - own.position.z).abs() > 1.);
            let a = request(&own, 800., 500.);
            let b = request(&other, goal.x, goal.z);
            let before = closest_approach(trajectory(&a, a.goal), trajectory(&b, b.goal));
            let after = closest_approach(
                trajectory(&a, output.get(&own.id).copied().or(a.goal)),
                trajectory(&b, output.get(&other.id).copied().or(b.goal)),
            );
            assert!(
                after >= 79. && after > before + 10.,
                "measured approach {before} -> {after}"
            );
        }
    }
    #[test]
    fn observed_northbound_motion_cannot_instantly_clear_a_parked_blocker_to_the_east() {
        let own = unit(1, 400.0, 500.0, 54.0);
        let parked = unit(2, 400.0, 580.0, 0.0);
        let mut moving = request(&own, 800.0, 500.0);
        let mut blocker = request(&parked, 400.0, 580.0);
        blocker.fixed = true;
        assert!(
            steer(&[request(&own, 800.0, 500.0), blocker]).is_empty(),
            "legacy nominal estimate incorrectly sees immediate eastward motion as safe"
        );
        moving.motion = Some(GroundMotion {
            heading: std::f32::consts::FRAC_PI_2,
            velocity: Point2::new(0.0, 54.0),
            acceleration: 24.543,
            braking: 90.0,
            turn_rate_degrees: 64.9,
            reverse_speed: 0.0,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.0,
        });
        let mut blocker = request(&parked, 400.0, 580.0);
        blocker.fixed = true;
        let output = steer(&[moving, blocker]);
        assert!(
            output[&own.id].z < own.position.z,
            "physical northward transient needs an early braking turn away from the blocker"
        );
    }
    #[test]
    fn legal_endpoint_and_straight_chord_do_not_authorize_a_curved_threat_cut() {
        let own = unit(1, 400.0, 500.0, 54.0);
        let zones = [(Point2::new(400.0, 540.0), 32.0)];
        let mut moving = request(&own, 800.0, 500.0);
        moving.exclusion_zones = &zones;
        let authority = Region {
            center: Point2::new(500.0, 500.0),
            radius: 700.0,
        };
        assert!(legal(
            &moving,
            Point2::new(800.0, 500.0),
            authority,
            Point2::new(1000.0, 1000.0)
        ));
        moving.motion = Some(GroundMotion {
            heading: std::f32::consts::FRAC_PI_2,
            velocity: Point2::new(0.0, 54.0),
            acceleration: 24.543,
            braking: 90.0,
            turn_rate_degrees: 64.9,
            reverse_speed: 0.0,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.0,
        });
        assert!(
            !legal(
                &moving,
                Point2::new(800.0, 500.0),
                authority,
                Point2::new(1000.0, 1000.0)
            ),
            "the initial northward turn passes deeper through the excluded disk"
        );
    }
    #[test]
    fn close_rear_following_spreads_but_separated_parallel_paths_are_inert() {
        let a = unit(1, 400., 500., 100.);
        let b = unit(2, 370., 500., 100.);
        assert!(!steer(&[request(&a, 900., 500.), request(&b, 900., 500.)]).is_empty());
        let b = unit(2, 400., 600., 100.);
        assert!(steer(&[request(&a, 900., 500.), request(&b, 900., 600.)]).is_empty());
    }
    #[test]
    fn stationary_and_unplaced_reservations_never_receive_overrides() {
        let a = unit(1, 450., 500., 100.);
        let b = unit(2, 500., 500., 100.);
        let mut fixed = request(&b, 800., 500.);
        fixed.fixed = true;
        let output = steer(&[request(&a, 900., 500.), fixed]);
        assert!(output.contains_key(&a.id));
        assert!(!output.contains_key(&b.id));
        let output = steer(&[TravelRequest {
            goal: None,
            ..request(&b, 800., 500.)
        }]);
        assert!(output.is_empty());
    }
    #[test]
    fn ordering_and_casualty_changes_are_deterministic() {
        let a = unit(1, 400., 500., 100.);
        let b = unit(2, 600., 500., 100.);
        assert_eq!(
            steer(&[request(&a, 800., 500.), request(&b, 200., 500.)]),
            steer(&[request(&b, 200., 500.), request(&a, 800., 500.)])
        );
        let mut dead = b.clone();
        dead.health = 0.;
        assert!(steer(&[request(&a, 800., 500.), request(&dead, 200., 500.)]).is_empty());
    }
    #[test]
    fn map_edges_and_exclusions_keep_finite_legal_segments() {
        let a = unit(1, 400., 10., 100.);
        let b = unit(2, 600., 10., 100.);
        let zones = [(Point2::new(500., 60.), 30.)];
        let output = steer(&[
            TravelRequest {
                exclusion_zones: &zones,
                ..request(&a, 800., 10.)
            },
            request(&b, 200., 10.),
        ]);
        assert!(!output.is_empty());
        for p in output.values() {
            assert!(p.finite() && p.x >= 8. && p.z >= 8. && p.x <= 992. && p.z <= 992.);
        }
        if let Some(p) = output.get(&a.id) {
            assert!(segment_distance(a.position, *p, zones[0].0) >= 30. - 0.001);
        }
    }
    #[test]
    fn repeated_head_on_replanning_keeps_progress_and_passes() {
        let mut a = unit(1, 400., 500., 100.);
        let mut b = unit(2, 600., 500., 100.);
        let mut minimum = a.position.distance(b.position);
        for _ in 0..100 {
            let ra = request(&a, 800., 500.);
            let rb = request(&b, 200., 500.);
            let output = steer(&[ra, rb]);
            for (unit, goal) in [
                (&mut a, Point2::new(800., 500.)),
                (&mut b, Point2::new(200., 500.)),
            ] {
                let target = output.get(&unit.id).copied().unwrap_or(goal);
                let distance = unit.position.distance(target);
                if distance > 0. {
                    let scale = (unit.speed * 0.1 / distance).min(1.);
                    unit.position.x += (target.x - unit.position.x) * scale;
                    unit.position.z += (target.z - unit.position.z) * scale;
                }
            }
            minimum = minimum.min(a.position.distance(b.position));
        }
        assert!(a.position.distance(Point2::new(800., 500.)) < 1.);
        assert!(b.position.distance(Point2::new(200., 500.)) < 1.);
        assert!(minimum >= 75., "replanning minimum approach: {minimum}");
    }

    #[test]
    fn illegal_only_detours_and_invalid_inputs_produce_no_override() {
        let a = unit(1, 400., 500., 100.);
        let b = unit(2, 600., 500., 100.);
        let all_blocked = [(a.position, 200.)];
        let output = steer(&[
            TravelRequest {
                exclusion_zones: &all_blocked,
                ..request(&a, 800., 500.)
            },
            request(&b, 200., 500.),
        ]);
        assert!(!output.contains_key(&a.id));
        assert!(
            steer_travel(
                &[request(&a, 800., 500.)],
                Region {
                    center: a.position,
                    radius: f32::NAN
                },
                Point2::new(1000., 1000.),
                80.
            )
            .is_empty()
        );
        assert!(steer(&[request(&a, 800., 500.), request(&a, 800., 500.)]).is_empty());
    }
    #[test]
    fn blind_960_resume_is_unsafe_but_renewed_single_hold_clears_the_crossing() {
        let mut a = unit(1, 2320.417, 613.62994, 87.);
        let b = unit(2, 2350.28, 718.05, 87.);
        let motion = GroundMotion {
            heading: 2.5169294,
            velocity: Point2::new(-70.56885, 50.879517),
            acceleration: 372.6,
            braking: 621.,
            turn_rate_degrees: 200.13,
            reverse_speed: 0.,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.,
        };
        a.position = forecast(a.position, a.speed, None, motion).unwrap()[STEPS];
        let stop = GroundMotion {
            velocity: Point2::new(0., 0.),
            ..motion
        };
        let passing = GroundMotion {
            heading: 2.8137789,
            velocity: Point2::new(-82.785645, 26.8396),
            ..motion
        };
        let mut ra = request(&a, 2305.6216, 901.77106);
        ra.motion = Some(stop);
        let mut rb = request(&b, 2199.0876, 769.5119);
        rb.motion = Some(passing);
        let minimum = closest_approach(trajectory(&ra, ra.goal), trajectory(&rb, rb.goal));
        println!("negative-control blind resume at recorded960 clearance={minimum}");
        assert!(
            minimum < 75.,
            "negative control must reproduce unsafe blind resume: {minimum}"
        );
        ra.may_steer = false;
        rb.may_steer = false;
        let motions = BTreeMap::from([(a.id, stop), (b.id, passing)]);
        let limits = BTreeMap::from([
            (a.id, (Point2::new(2368., 768.), 180. * 0.98)),
            (b.id, (Point2::new(2368., 768.), 180. * 0.98)),
        ]);
        let (holds, _) = firing_yields(
            &[ra, rb],
            &limits,
            &motions,
            Region {
                center: Point2::new(1536., 768.),
                radius: 2100.,
            },
            Point2::new(3072., 1536.),
            96.,
        );
        assert_eq!(
            holds,
            BTreeSet::from([a.id]),
            "renew one safe useful hold, never blindly resume or stop the passing member"
        );
    }

    #[test]
    fn moving_protected_reservation_keeps_its_goal_without_being_steered() {
        let a = unit(1, 400., 500., 100.);
        let b = unit(2, 600., 500., 100.);
        let mut protected = request(&b, 200., 500.);
        protected.may_steer = false;
        assert!(trajectory(&protected, protected.goal).at(HORIZON).x < b.position.x - 100.);
        let result = steer(&[request(&a, 800., 500.), protected]);
        assert!(result.contains_key(&a.id));
        assert!(!result.contains_key(&b.id));
    }
    #[test]
    fn firing_yield_uses_actual_stop_and_rejects_unknown_unsafe_or_out_of_range_motion() {
        let a = unit(1, 400., 500., 100.);
        let b = unit(2, 600., 500., 100.);
        let mut ra = request(&a, 800., 500.);
        ra.may_steer = false;
        let mut rb = request(&b, 200., 500.);
        rb.may_steer = false;
        let motion = GroundMotion {
            heading: 0.,
            velocity: Point2::new(100., 0.),
            acceleration: 100.,
            braking: 1000.,
            turn_rate_degrees: 180.,
            reverse_speed: 0.,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.,
        };
        let motions = BTreeMap::from([
            (a.id, motion),
            (
                b.id,
                GroundMotion {
                    heading: std::f32::consts::PI,
                    velocity: Point2::new(-100., 0.),
                    ..motion
                },
            ),
        ]);
        let focus = Point2::new(400., 550.);
        let authority = Region {
            center: Point2::new(500., 500.),
            radius: 700.,
        };
        // At rest near400, the other finishes the horizon at475: a stop cannot
        // maintain80spacing here, so even a valid braking model is rejected.
        let limits = BTreeMap::from([(a.id, (focus, 100.))]);
        let choose = |motions: &BTreeMap<_, _>, limits: &BTreeMap<_, _>| {
            firing_yields(
                &[ra.clone(), rb.clone()],
                limits,
                motions,
                authority,
                Point2::new(1000., 1000.),
                80.,
            )
            .0
        };
        assert!(choose(&BTreeMap::new(), &limits).is_empty());
        assert!(choose(&motions, &limits).is_empty());
        let far = BTreeMap::from([(a.id, (Point2::new(900., 900.), 100.))]);
        assert!(choose(&motions, &far).is_empty());
        let mut slow = motions.clone();
        slow.get_mut(&a.id).unwrap().braking = 1.;
        assert!(choose(&slow, &limits).is_empty());
    }

    #[derive(serde::Deserialize)]
    struct CapturedCase {
        name: String,
        authority: Region,
        map: Point2,
        spacing: f32,
        focus: Point2,
        reaction_frames: u64,
        requests: Vec<CapturedRow>,
    }
    #[derive(serde::Deserialize)]
    struct CapturedRow {
        unit: OwnUnit,
        goal: Point2,
        radius: f32,
        fixed: bool,
        motion: GroundMotion,
        may_yield: bool,
        effective_range: f32,
        native_shots_before_hold: Vec<u64>,
    }
    impl CapturedCase {
        fn requests(&self) -> Vec<TravelRequest<'_>> {
            self.requests
                .iter()
                .map(|r| TravelRequest {
                    unit: &r.unit,
                    goal: Some(r.goal),
                    radius: r.radius,
                    fixed: r.fixed,
                    may_steer: false,
                    station_progress: true,
                    exclusion_zones: &[],
                    motion: Some(r.motion),
                    movement_limit: None,
                    forward_limit: None,
                })
                .collect()
        }
        fn motions(&self) -> BTreeMap<UnitId, GroundMotion> {
            self.requests
                .iter()
                .map(|r| (r.unit.id, r.motion))
                .collect()
        }
        fn useful(&self) -> BTreeMap<UnitId, (Point2, f32)> {
            self.requests
                .iter()
                .filter(|r| r.may_yield)
                .map(|r| {
                    assert!(
                        r.native_shots_before_hold.iter().sum::<u64>() > 0,
                        "captured actor was already participating"
                    );
                    (r.unit.id, (self.focus, r.effective_range))
                })
                .collect()
        }
    }
    fn captured(key: &str) -> Vec<CapturedCase> {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/ach895-yield.json")).unwrap();
        serde_json::from_value(fixture[key].clone()).unwrap()
    }
    #[test]
    fn actual_895_safe_firing_yield_is_detected_before_the_next_decision_blind_interval() {
        for case in captured("cases") {
            let requests = case.requests();
            let limits = case.useful();
            let motions = case.motions();
            assert!(
                firing_yields_reaction(
                    &requests,
                    &limits,
                    &motions,
                    case.authority,
                    case.map,
                    case.spacing,
                    0.
                )
                .0
                .is_empty(),
                "frozen shorter lookahead is the negative control"
            );
            let (holds, _) = firing_yields_reaction(
                &requests,
                &limits,
                &motions,
                case.authority,
                case.map,
                case.spacing,
                case.reaction_frames as f32 * STEP,
            );
            assert_eq!(
                holds,
                BTreeSet::from([UnitId(4_294_967_297)]),
                "{}: earlier safe useful hold",
                case.name
            );
            assert!(
                firing_yields_reaction(
                    &requests,
                    &limits,
                    &motions,
                    case.authority,
                    case.map,
                    case.spacing,
                    HORIZON + STEP
                )
                .0
                .is_empty(),
                "unsupported cadence fails safe, never silently clamped"
            );
        }
    }
    #[test]
    fn actual_895_factory_peer_route_requires_a_useful_firing_ally_and_preserves_progress() {
        for case in captured("passing_cases") {
            let mut requests = case.requests();
            let useful = case.useful();
            let motions = case.motions();
            let reaction = case.reaction_frames as f32 * STEP;
            let passing: BTreeSet<_> = requests
                .iter()
                .filter(|r| {
                    r.unit.position.distance(case.focus) > r.unit.range * 0.98
                        && useful_peer_crossing(
                            r,
                            &requests,
                            &useful,
                            &motions,
                            case.spacing,
                            reaction,
                        )
                })
                .map(|r| r.unit.id)
                .collect();
            assert_eq!(passing, BTreeSet::from([UnitId(4_294_967_296)]));
            for r in &mut requests {
                r.may_steer = passing.contains(&r.unit.id);
            }
            let output = steer_travel(&requests, case.authority, case.map, case.spacing);
            let own = &requests[0];
            let waypoint = output[&own.unit.id];
            assert!(
                waypoint.distance(own.goal.unwrap())
                    < own.unit.position.distance(own.goal.unwrap())
            );
            let path = trajectory(own, Some(waypoint));
            let ordered: BTreeMap<_, _> = requests.iter().map(|r| (r.unit.id, r)).collect();
            let paths: BTreeMap<_, _> = requests
                .iter()
                .map(|r| (r.unit.id, trajectory(r, r.goal)))
                .collect();
            assert!(
                score(
                    own.unit.id,
                    path,
                    own.radius,
                    &paths,
                    &ordered,
                    case.spacing
                )
                .minimum
                    >= 1. - 0.001,
                "actual physical route must restore original spacing"
            );
            assert!(
                !useful_peer_crossing(
                    own,
                    &requests,
                    &BTreeMap::new(),
                    &motions,
                    case.spacing,
                    reaction
                ),
                "unarmed factory alone remains insufficient"
            );
            assert!(
                !output.contains_key(&UnitId(4_294_967_297)),
                "the useful shooter is not detoured"
            );
        }
    }
    #[test]
    fn actual_895_1080_centurion_extension_must_make_station_progress() {
        // Actual v2 C1 ringed43; the issued extended waypoint receded from the
        // allocated station while the Centurion had fired zero launches.
        let start = Point2::new(2006.5085, 983.3798);
        let station = Point2::new(2320.9233, 1126.0326);
        let issued = Point2::new(1966.3125, 1226.0736);
        assert!(
            issued.distance(station) > start.distance(station),
            "negative native control"
        );
        let bounded = station_progress_point(start, station, issued);
        assert!(
            bounded.distance(station) < start.distance(station),
            "accepted avoidance bearing must not extend beyond its closest approach to the station"
        );
        assert!(bounded.distance(start) > 0.);
    }

    /// The original allocation-based implementation, kept as the oracle.
    fn closest_approach_reference(a: Trajectory, b: Trajectory) -> f32 {
        let mut times = vec![
            0.,
            a.arrival.clamp(0., HORIZON),
            b.arrival.clamp(0., HORIZON),
            HORIZON,
        ];
        if a.curve.is_some() || b.curve.is_some() {
            times.extend((1..STEPS).map(|i| i as f32 * STEP));
        }
        times.sort_by(f32::total_cmp);
        times.dedup();
        let relative = |t| {
            let p = a.at(t);
            let q = b.at(t);
            Point2::new(p.x - q.x, p.z - q.z)
        };
        times
            .windows(2)
            .map(|t| segment_distance(relative(t[0]), relative(t[1]), Point2::new(0., 0.)))
            .fold(f32::INFINITY, f32::min)
    }

    fn random_trajectory(seed: &mut u64) -> Trajectory {
        let mut next = move |scale: f32| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            ((*seed >> 40) as f32 / (1u32 << 24) as f32) * scale
        };
        let start = Point2::new(next(600.), next(600.));
        if next(1.) < 0.5 {
            let mut curve = [start; SAMPLES];
            let (mut x, mut z) = (start.x, start.z);
            for point in curve.iter_mut().skip(1) {
                x += next(8.) - 3.;
                z += next(8.) - 3.;
                *point = Point2::new(x, z);
            }
            Trajectory {
                start,
                end: curve[STEPS],
                arrival: HORIZON,
                curve: Some(curve),
                bounds: bounds_of(curve.iter().copied()),
            }
        } else {
            let end = Point2::new(start.x + next(120.) - 60., start.z + next(120.) - 60.);
            let arrival = if next(1.) < 0.1 { 0. } else { start.distance(end) / (1. + next(60.)) };
            Trajectory {
                start,
                end,
                arrival,
                curve: None,
                bounds: bounds_of([start, end].into_iter()),
            }
        }
    }

    #[test]
    fn optimized_closest_approach_and_pruned_score_match_the_original_bit_for_bit() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut pruned = 0;
        for _ in 0..4000 {
            let (a, b) = (random_trajectory(&mut seed), random_trajectory(&mut seed));
            assert_eq!(
                closest_approach(a, b).to_bits(),
                closest_approach_reference(a, b).to_bits()
            );
            for clearance in [1., 12., 30., 96.] {
                let exact = closest_approach_reference(a, b) / clearance;
                let skipped = provably_clear(&a, &b, clearance);
                pruned += usize::from(skipped);
                // A skipped pair must not be able to lower a score that starts at 1.
                assert!(!skipped || exact >= 1., "unsound prune: {exact} at {clearance}");
            }
        }
        assert!(pruned > 1000, "the prune should actually fire ({pruned})");
    }
}
