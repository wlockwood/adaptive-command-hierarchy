//! Bounded local travel steering. Terminal stations remain owned by the caller.
//!
//! Predictions use nominal maximum speed toward the supplied goal, rather than
//! measured velocity or native acceleration/turning. This module knows no
//! terrain and provides no global routing guarantee. Callers must retain the
//! terminal station and revalidate any additional firing, leash or forward
//! constraints before issuing the temporary waypoint.
use crate::{OwnUnit, Point2, Region, UnitId};
use std::collections::BTreeMap;

pub(crate) struct TravelRequest<'a> {
    pub unit: &'a OwnUnit,
    pub goal: Option<Point2>,
    pub radius: f32,
    /// Useful firing units and units without legal stations reserve their position.
    pub fixed: bool,
    /// Legal-observation threat circles; detours cannot cut closer through one.
    pub exclusion_zones: &'a [(Point2, f32)],
}

pub(crate) fn steer_travel(
    requests: &[TravelRequest<'_>],
    authority: Region,
    map_size: Point2,
    minimum_separation: f32,
) -> BTreeMap<UnitId, Point2> {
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
        let reach = (r.unit.speed * HORIZON).min(distance);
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
            let p = Point2::new(
                r.unit.position.x + reach * (dx * cos - dz * sin),
                r.unit.position.z + reach * (dz * cos + dx * sin),
            );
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

const HORIZON: f32 = 1.25;

#[derive(Clone, Copy)]
struct Trajectory {
    start: Point2,
    end: Point2,
    arrival: f32,
}
impl Trajectory {
    fn at(self, t: f32) -> Point2 {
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
    if r.fixed || !r.unit.speed.is_finite() || r.unit.speed <= 0. {
        return Trajectory {
            start,
            end: start,
            arrival: 0.,
        };
    }
    let end = goal.filter(|p| p.finite()).unwrap_or(start);
    Trajectory {
        start,
        end,
        arrival: start.distance(end) / r.unit.speed,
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
        result.minimum = result
            .minimum
            .min(closest_approach(path, *other_path) / clearance);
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
    let mut times = [
        0.,
        a.arrival.clamp(0., HORIZON),
        b.arrival.clamp(0., HORIZON),
        HORIZON,
    ];
    times.sort_by(f32::total_cmp);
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

fn legal(r: &TravelRequest<'_>, p: Point2, authority: Region, map: Point2) -> bool {
    p.finite()
        && authority.contains(p)
        && p.x >= r.radius
        && p.z >= r.radius
        && p.x < map.x
        && p.z < map.z
        && p.x <= map.x - r.radius
        && p.z <= map.z - r.radius
        && r.exclusion_zones.iter().all(|(center, clearance)| {
            p.distance(*center) >= *clearance
                && segment_distance(r.unit.position, p, *center) + 0.001
                    >= clearance.min(r.unit.position.distance(*center))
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
            exclusion_zones: &[],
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
}
