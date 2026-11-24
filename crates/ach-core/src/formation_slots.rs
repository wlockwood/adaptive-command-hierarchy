//! Pure bounded slot search. Unplaced units need an explicit caller fallback.
use crate::{Point2, Region, UnitId};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(crate) struct SlotRequest {
    pub unit: UnitId,
    pub preferred: Point2,
    pub radius: f32,
    pub boundary_margin: f32,
    pub firing_limit: Option<(Point2, f32)>,
    pub minimum_firing_distance: f32,
    pub exclusion_zones: Vec<(Point2, f32)>,
    pub movement_limit: Option<(Point2, f32)>,
    pub path_start: Option<Point2>,
    pub fixed: bool,
    pub forward_limit: Option<(Point2, Point2)>,
    pub allow_annulus_recovery: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) struct SlotAllocation {
    pub positions: BTreeMap<UnitId, Point2>,
    pub unplaced: Vec<UnitId>,
}

pub(crate) fn allocate_slots(
    requests: &[SlotRequest],
    region: Region,
    map_size: Point2,
    minimum_separation: f32,
) -> SlotAllocation {
    allocate_slots_with_predicate(
        requests,
        region,
        map_size,
        minimum_separation,
        false,
        |_, _| true,
    )
}

pub(crate) fn allocate_slots_approach(
    requests: &[SlotRequest],
    region: Region,
    map_size: Point2,
    minimum_separation: f32,
) -> SlotAllocation {
    allocate_slots_with_predicate(
        requests,
        region,
        map_size,
        minimum_separation,
        true,
        |_, _| true,
    )
}

/// Every ordinary constraint and spacing test still applies before this
/// additional candidate predicate. It can only remove admissible stations.
pub(crate) fn allocate_slots_with_predicate<F>(
    requests: &[SlotRequest],
    region: Region,
    map_size: Point2,
    minimum_separation: f32,
    approach: bool,
    candidate_allowed: F,
) -> SlotAllocation
where
    F: Fn(&SlotRequest, Point2) -> bool,
{
    allocate_slots_with_recovery(
        requests,
        region,
        map_size,
        minimum_separation,
        approach,
        candidate_allowed,
        &std::collections::BTreeSet::new(),
    )
}

/// An explicit factory-ingress recovery set permits a bounded search of its
/// existing movement leash. Original placements and all hard gates stay intact.
pub(crate) fn allocate_slots_with_recovery<F>(
    requests: &[SlotRequest],
    region: Region,
    map_size: Point2,
    minimum_separation: f32,
    approach: bool,
    candidate_allowed: F,
    recovery_units: &std::collections::BTreeSet<UnitId>,
) -> SlotAllocation
where
    F: Fn(&SlotRequest, Point2) -> bool,
{
    let _profile = crate::stage_profile::scope(crate::stage_profile::Stage::AllocateSlots);
    crate::stage_profile::count(
        crate::stage_profile::Counter::AllocationRequests,
        requests.len() as u64,
    );
    let mut ordered = BTreeMap::new();
    let mut counts = BTreeMap::<UnitId, usize>::new();
    for r in requests {
        ordered.insert(r.unit, r);
        *counts.entry(r.unit).or_default() += 1;
    }
    let mut result = SlotAllocation {
        positions: BTreeMap::new(),
        unplaced: vec![],
    };
    if !region.valid()
        || !map_size.finite()
        || map_size.x <= 0.0
        || map_size.z <= 0.0
        || !minimum_separation.is_finite()
        || minimum_separation < 0.0
    {
        result.unplaced.extend(ordered.keys().copied());
        return result;
    }
    let valid: Vec<_> = ordered
        .values()
        .copied()
        .filter(|r| {
            counts[&r.unit] == 1
                && r.preferred.finite()
                && r.radius.is_finite()
                && r.radius >= 0.0
                && r.boundary_margin.is_finite()
                && r.boundary_margin >= r.radius
                && r.boundary_margin <= (map_size.x - r.boundary_margin).min(map_size.x.next_down())
                && r.boundary_margin <= (map_size.z - r.boundary_margin).min(map_size.z.next_down())
                && r.exclusion_zones
                    .iter()
                    .all(|(p, d)| p.finite() && d.is_finite() && *d >= 0.0)
                && r.forward_limit
                    .is_none_or(|(a, b)| a.finite() && b.finite())
                && r.path_start.is_none_or(Point2::finite)
                && r.movement_limit
                    .is_none_or(|(p, d)| p.finite() && d.is_finite() && d >= 0.0)
                && r.minimum_firing_distance.is_finite()
                && r.minimum_firing_distance >= 0.0
                && r.firing_limit
                    .is_none_or(|(p, d)| p.finite() && d.is_finite() && d >= 0.0)
        })
        .collect();
    let max_radius = valid.iter().map(|r| r.radius).fold(0.0, f32::max);
    let mut placed_radii = BTreeMap::new();
    // The fixed requests never change during the search; collect them once, in
    // the same order `ordered.values()` yields them, instead of re-scanning
    // every request for each candidate point.
    let fixed_requests: Vec<&SlotRequest> = ordered.values().copied().filter(|o| o.fixed).collect();
    let mut ring_directions: [Option<Vec<(f64, f64)>>; 12] = Default::default();
    let legal = |r: &SlotRequest, p: Point2| {
        p.finite()
            && candidate_allowed(r, p)
            && r.forward_limit.is_none_or(|(origin, toward)| {
                (p.x - origin.x) * (toward.x - origin.x) + (p.z - origin.z) * (toward.z - origin.z)
                    <= 0.001
            })
            && (r.fixed
                || fixed_requests
                    .iter()
                    .filter(|other| other.unit != r.unit)
                    .all(|other| {
                        distance(p, other.preferred)
                            >= f64::from(minimum_separation.max(r.radius + other.radius + 8.0))
                    }))
            && r.exclusion_zones.iter().all(|(center, clearance)| {
                distance(p, *center) >= f64::from(*clearance)
                    && r.path_start.is_none_or(|start| {
                        segment_distance(start, p, *center) + 0.001
                            >= f64::from(*clearance).min(distance(start, *center))
                    })
            })
            && r.movement_limit
                .is_none_or(|(center, reach)| distance(p, center) <= f64::from(reach))
            && p.x >= r.boundary_margin
            && p.z >= r.boundary_margin
            && p.x < map_size.x
            && p.z < map_size.z
            && p.x <= map_size.x - r.boundary_margin
            && p.z <= map_size.z - r.boundary_margin
            && distance(p, region.center) <= f64::from(region.radius)
            && r.firing_limit.is_none_or(|(target, reach)| {
                distance(p, target) <= f64::from(reach)
                    && distance(p, target) >= f64::from(r.minimum_firing_distance)
            })
    };
    // Reserve legal existing preferences before a displaced unit can steal one.
    // Within conflicts the lower stable UnitId keeps its preferred point.
    for r in &valid {
        if legal(r, r.preferred)
            && separated(
                r,
                r.preferred,
                &result.positions,
                &placed_radii,
                minimum_separation,
            )
        {
            result.positions.insert(r.unit, r.preferred);
            placed_radii.insert(r.unit, r.radius);
        }
    }
    for r in &valid {
        if r.fixed || result.positions.contains_key(&r.unit) {
            continue;
        }
        // Project the search origin into the intersecting constraints, rather
        // than clamping every proposed candidate onto the same boundary.
        let mut anchor = r.preferred;
        for _ in 0..8 {
            anchor = project_circle(anchor, region.center, region.radius);
            if let Some((center, reach)) = r.movement_limit {
                anchor = project_circle(anchor, center, reach);
            }
            if let Some((target, reach)) = r.firing_limit {
                anchor = project_circle(anchor, target, reach);
            }
            anchor.x = anchor.x.clamp(
                r.boundary_margin,
                (map_size.x - r.boundary_margin).min(map_size.x.next_down()),
            );
            anchor.z = anchor.z.clamp(
                r.boundary_margin,
                (map_size.z - r.boundary_margin).min(map_size.z.next_down()),
            );
        }
        // 1 anchor + 468 radial candidates: fixed bounded work per unit.
        let step =
            f64::from(minimum_separation).max(f64::from(r.radius) + f64::from(max_radius) + 8.0);
        // Rounded f32 radial coordinates must still satisfy strict f64 clearance.
        // Bias candidates outward; never relax the required pair separation.
        let step =
            step * 1.0001 + f64::from(map_size.x.max(map_size.z)) * f64::from(f32::EPSILON) * 4.0;
        let mut selected = None;
        if legal(r, anchor)
            && separated(
                r,
                anchor,
                &result.positions,
                &placed_radii,
                minimum_separation,
            )
        {
            selected = Some(anchor);
        }
        'rings: for ring in 1..=12 {
            if selected.is_some() {
                break;
            }
            // The unit-circle directions depend only on the ring, not on the
            // unit, so compute each ring's cosines and sines once per call.
            let directions = ring_directions[ring as usize - 1].get_or_insert_with(|| {
                (0..6 * ring)
                    .map(|spoke| {
                        let angle =
                            std::f64::consts::TAU * f64::from(spoke) / f64::from(6 * ring);
                        (angle.cos(), angle.sin())
                    })
                    .collect::<Vec<_>>()
            });
            let mut candidates: Vec<_> = directions
                .iter()
                .enumerate()
                .map(|(spoke, &(cos, sin))| {
                    (
                        spoke as i32,
                        Point2::new(
                            (f64::from(anchor.x) + cos * f64::from(ring) * step) as f32,
                            (f64::from(anchor.z) + sin * f64::from(ring) * step) as f32,
                        ),
                    )
                })
                .collect();
            // Reorder the same lattice points, never rotate the lattice or
            // add capacity. A displaced mover prefers its approach side over
            // a globally east-first endpoint across an occupied station.
            if let Some(start) = r.path_start.filter(|_| approach) {
                candidates.sort_by(|(a_index, a), (b_index, b)| {
                    distance(start, *a)
                        .total_cmp(&distance(start, *b))
                        .then_with(|| a_index.cmp(b_index))
                });
            }
            for (_, p) in candidates {
                if legal(r, p)
                    && separated(r, p, &result.positions, &placed_radii, minimum_separation)
                {
                    selected = Some(p);
                    break 'rings;
                }
            }
        }
        // A narrow overlap can fall between every radial spoke, even when a
        // protected asset and a firing circle have a legal shared interior.
        // Try at most three interior witnesses after the existing search;
        // every candidate still passes all unchanged hard constraints.
        if selected.is_none() {
            let circles: Vec<_> = std::iter::once((region.center, region.radius))
                .chain(r.movement_limit)
                .chain(r.firing_limit)
                .collect();
            'overlaps: for (i, a) in circles.iter().enumerate() {
                for b in &circles[i + 1..] {
                    if let Some(p) = overlap_interior(*a, *b)
                        && legal(r, p)
                        && separated(r, p, &result.positions, &placed_radii, minimum_separation)
                    {
                        selected = Some(p);
                        break 'overlaps;
                    }
                }
            }
        }
        if let Some(p) = selected {
            result.positions.insert(r.unit, p);
            placed_radii.insert(r.unit, r.radius);
        }
    }
    // Complete the original allocator first so newly recovered stations
    // cannot displace a later unit that the original search already placed.
    for r in &valid {
        if r.fixed || result.positions.contains_key(&r.unit) {
            continue;
        }
        // A sparse lattice can miss an otherwise roomy firing annulus.
        // Only after every existing search fails, try 108 interior probes;
        // legality and strict pair clearance remain unchanged.
        if let Some((target, reach)) = r.firing_limit
            && r.allow_annulus_recovery
            && r.minimum_firing_distance > 0.0
            && reach > r.minimum_firing_distance
        {
            let bearing = (f64::from(r.preferred.z) - f64::from(target.z))
                .atan2(f64::from(r.preferred.x) - f64::from(target.x));
            let mut probes = Vec::with_capacity(108);
            for offset in 0..36 {
                // Preferred bearing, then alternating nearby bearings.
                let spoke = if offset % 2 == 0 {
                    -offset / 2
                } else {
                    (offset + 1) / 2
                };
                let angle = bearing + std::f64::consts::TAU * f64::from(spoke) / 36.0;
                for fraction in [0.25, 0.5, 0.75] {
                    let radius = f64::from(r.minimum_firing_distance)
                        + f64::from(reach - r.minimum_firing_distance) * fraction;
                    probes.push(Point2::new(
                        (f64::from(target.x) + angle.cos() * radius) as f32,
                        (f64::from(target.z) + angle.sin() * radius) as f32,
                    ));
                }
            }
            if let Some(start) = r.path_start {
                // Stable sorting preserves bearing/radius order for ties.
                probes.sort_by(|a, b| distance(start, *a).total_cmp(&distance(start, *b)));
            }
            let selected = probes.into_iter().find(|&p| {
                legal(r, p) && separated(r, p, &result.positions, &placed_radii, minimum_separation)
            });
            if let Some(p) = selected {
                result.positions.insert(r.unit, p);
                placed_radii.insert(r.unit, r.radius);
            }
        }
    }
    // Run only after all legacy searches, including annulus recovery. A new
    // factory station cannot take space already allocated to another member.
    for r in &valid {
        if r.fixed || result.positions.contains_key(&r.unit) || !recovery_units.contains(&r.unit) {
            continue;
        }
        let Some((center, reach)) = r.movement_limit else {
            continue;
        };
        let margin = f64::from(r.boundary_margin);
        let low_x = (f64::from(center.x) - f64::from(reach))
            .max(margin)
            .max(f64::from(region.center.x) - f64::from(region.radius));
        let low_z = (f64::from(center.z) - f64::from(reach))
            .max(margin)
            .max(f64::from(region.center.z) - f64::from(region.radius));
        let high_x = (f64::from(center.x) + f64::from(reach))
            .min(f64::from(map_size.x) - margin)
            .min(f64::from(region.center.x) + f64::from(region.radius));
        let high_z = (f64::from(center.z) + f64::from(reach))
            .min(f64::from(map_size.z) - margin)
            .min(f64::from(region.center.z) + f64::from(region.radius));
        if low_x > high_x || low_z > high_z {
            continue;
        }
        let mut probes = Vec::with_capacity(289);
        for x in 0..=16 {
            for z in 0..=16 {
                probes.push(Point2::new(
                    (low_x + (high_x - low_x) * f64::from(x) / 16.) as f32,
                    (low_z + (high_z - low_z) * f64::from(z) / 16.) as f32,
                ));
            }
        }
        let start = r.path_start.unwrap_or(r.preferred);
        probes.sort_by(|a, b| distance(start, *a).total_cmp(&distance(start, *b)));
        if let Some(point) = probes.into_iter().find(|&p| {
            legal(r, p) && separated(r, p, &result.positions, &placed_radii, minimum_separation)
        }) {
            result.positions.insert(r.unit, point);
            placed_radii.insert(r.unit, r.radius);
        }
    }
    result.unplaced.extend(
        ordered
            .keys()
            .filter(|id| !result.positions.contains_key(id))
            .copied(),
    );
    result
}

fn overlap_interior(a: (Point2, f32), b: (Point2, f32)) -> Option<Point2> {
    let d = distance(a.0, b.0);
    if d == 0.0 {
        return Some(a.0);
    }
    let low = (-f64::from(a.1)).max(d - f64::from(b.1));
    let high = f64::from(a.1).min(d + f64::from(b.1));
    if low > high {
        return None;
    }
    let fraction = (low + high) * 0.5 / d;
    Some(Point2::new(
        (f64::from(a.0.x) + (f64::from(b.0.x) - f64::from(a.0.x)) * fraction) as f32,
        (f64::from(a.0.z) + (f64::from(b.0.z) - f64::from(a.0.z)) * fraction) as f32,
    ))
}

fn distance(a: Point2, b: Point2) -> f64 {
    (f64::from(a.x) - f64::from(b.x)).hypot(f64::from(a.z) - f64::from(b.z))
}

// Closest approach of the proposed straight local move. If already exposed,
// escape may keep the initial exposure but may never take a deeper route.
pub(crate) fn segment_distance(a: Point2, b: Point2, c: Point2) -> f64 {
    let dx = f64::from(b.x) - f64::from(a.x);
    let dz = f64::from(b.z) - f64::from(a.z);
    let length2 = dx * dx + dz * dz;
    let t = if length2 > 0.0 {
        (((f64::from(c.x) - f64::from(a.x)) * dx + (f64::from(c.z) - f64::from(a.z)) * dz)
            / length2)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    (f64::from(a.x) + dx * t - f64::from(c.x)).hypot(f64::from(a.z) + dz * t - f64::from(c.z))
}

fn separated(
    r: &SlotRequest,
    p: Point2,
    positions: &BTreeMap<UnitId, Point2>,
    radii: &BTreeMap<UnitId, f32>,
    minimum: f32,
) -> bool {
    // `positions` and `radii` are always inserted together, so their sorted
    // keys line up; walking them in step avoids a map lookup per placed unit.
    debug_assert_eq!(positions.len(), radii.len());
    let minimum = f64::from(minimum);
    positions
        .iter()
        .zip(radii.iter())
        .all(|((id, other), (radius_id, radius))| {
            debug_assert_eq!(id, radius_id);
            distance(p, *other) >= minimum.max(f64::from(r.radius) + f64::from(*radius) + 8.0)
        })
}

fn project_circle(p: Point2, center: Point2, radius: f32) -> Point2 {
    let d = distance(p, center);
    if d <= f64::from(radius) {
        return p;
    }
    let scale = f64::from(radius) / d;
    Point2::new(
        (f64::from(center.x) + (f64::from(p.x) - f64::from(center.x)) * scale) as f32,
        (f64::from(center.z) + (f64::from(p.z) - f64::from(center.z)) * scale) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn annulus_998() -> (Vec<SlotRequest>, Region, Point2) {
        let mut fixed = request(4294967296, 2357.6326, 1009.4319, 11.0);
        fixed.fixed = true;
        fixed.boundary_margin = 32.0;
        let mut pawn = request(4294967300, 2301.7456, 957.3346, 11.0);
        pawn.boundary_margin = 32.0;
        pawn.firing_limit = Some((Point2::new(2426.904, 879.0968), 176.4));
        pawn.minimum_firing_distance = 135.0;
        pawn.allow_annulus_recovery = true;
        pawn.path_start = Some(Point2::new(2082.1272, 911.34125));
        (
            vec![fixed, pawn],
            Region {
                center: Point2::new(1536.0, 768.0),
                radius: 2100.0,
            },
            Point2::new(3072.0, 1536.0),
        )
    }

    #[test]
    fn candidate_legality_is_rechecked_after_every_slot_displacement() {
        let requests = [request(1, 100., 100., 8.), request(2, 100., 100., 8.)];
        let size = Point2::new(400., 400.);
        let ordinary = allocate_slots(&requests, region(), size, 96.);
        let passthrough =
            allocate_slots_with_predicate(&requests, region(), size, 96., false, |_, _| true);
        assert_eq!(ordinary, passthrough);
        let checked =
            allocate_slots_with_predicate(&requests, region(), size, 96., false, |_, point| {
                point.x <= 100.
            });
        assert_eq!(checked.positions.len(), 2);
        assert!(checked.positions.values().all(|p| p.x <= 100.));
        let none =
            allocate_slots_with_predicate(&requests, region(), size, 96., false, |_, _| false);
        assert!(none.positions.is_empty());
        assert_eq!(none.unplaced, vec![UnitId(1), UnitId(2)]);
    }

    #[test]
    fn unsupported_annulus_keeps_original_blocker() {
        let (mut requests, authority, size) = annulus_998();
        requests[1].allow_annulus_recovery = false;
        let result = allocate_slots(&requests, authority, size, 111.0);
        assert_eq!(result.unplaced, vec![UnitId(4294967300)]);
    }

    #[test]
    fn annulus_recovery_keeps_zero_minimum_disk_behavior_unchanged() {
        let mut fixed = request(1, 170.0, 100.0, 11.0);
        fixed.fixed = true;
        let mut disk = request(2, 100.0, 100.0, 11.0);
        disk.firing_limit = Some((Point2::new(100.0, 100.0), 80.0));
        disk.allow_annulus_recovery = true;
        // (40,100) is feasible, but original111-step lattice misses this disk.
        // Recovery is deliberately scoped to positive inner-radius annuli.
        let result = allocate_slots(&[fixed, disk], region(), Point2::new(400.0, 400.0), 111.0);
        assert_eq!(result.unplaced, vec![UnitId(2)]);
        assert_eq!(result.positions[&UnitId(1)], Point2::new(170.0, 100.0));
    }

    #[test]
    fn annulus_existing_lattice_success_keeps_exact_station() {
        let mut fixed = request(1, 100.0, 100.0, 8.0);
        fixed.fixed = true;
        let mut mover = request(2, 100.0, 100.0, 8.0);
        mover.firing_limit = Some((Point2::new(100.0, 100.0), 100.0));
        mover.minimum_firing_distance = 10.0;
        mover.allow_annulus_recovery = true;
        let result = allocate(&[fixed, mover]);
        assert!(result.unplaced.is_empty());
        // Original east-first first ring: strict outward-biased spacing24.
        assert_eq!(
            result.positions[&UnitId(2)],
            Point2::new(124.002_594, 100.0)
        );
    }

    #[test]
    fn annulus_998_captured_pair_finds_same_side_station() {
        let (requests, authority, size) = annulus_998();
        let result = allocate_slots(&requests, authority, size, 111.0);
        assert!(
            result.unplaced.is_empty(),
            "legal captured annulus must be searched: {result:?}"
        );
        let point = result.positions[&UnitId(4294967300)];
        assert!(point.x < 2426.904, "prefer the nearby approach side");
        assert!((135.0..=176.4).contains(&distance(point, Point2::new(2426.904, 879.0968))));
        assert!(distance(point, requests[0].preferred) >= 111.0);
        assert_eq!(result.positions[&requests[0].unit], requests[0].preferred);
    }

    #[test]
    fn annulus_998_captured_reservations_and_input_order_are_preserved() {
        let (mut requests, authority, size) = annulus_998();
        for (id, x, z, radius) in [
            (4294967297, 2310.578, 788.2453, 15.5),
            (4294967298, 2481.0452, 493.37802, 12.0),
            (4294967299, 2327.0286, 632.01965, 15.0),
            (4294967301, 1893.383, 642.6486, 17.5),
        ] {
            let mut reserved = request(id, x, z, radius);
            reserved.fixed = true;
            requests.push(reserved);
        }
        let result = allocate_slots(&requests, authority, size, 111.0);
        assert!(result.unplaced.is_empty());
        let point = result.positions[&UnitId(4294967300)];
        assert!(point.x < 2426.904);
        for r in requests.iter().filter(|r| r.fixed) {
            assert_eq!(result.positions[&r.unit], r.preferred);
            assert!(distance(point, r.preferred) >= 111.0);
        }
        requests.reverse();
        assert_eq!(allocate_slots(&requests, authority, size, 111.0), result);
        assert_eq!(
            allocate_slots_approach(&requests, authority, size, 111.0),
            result
        );
    }

    #[test]
    fn annulus_998_probes_respect_every_guard_and_fixed_requests() {
        let (requests, authority, size) = annulus_998();
        let pawn = &requests[1];
        let target = pawn.firing_limit.unwrap().0;
        let mut variants = Vec::new();
        let mut r = pawn.clone();
        r.exclusion_zones = vec![(target, 180.0)];
        variants.push(("exclusion", r, authority, size));
        let mut r = pawn.clone();
        r.exclusion_zones = vec![(Point2::new(2160.0, 911.0), 50.0)];
        r.movement_limit = Some((Point2::new(2260.0, 895.0), 25.0));
        variants.push(("path clearance", r, authority, size));
        let mut r = pawn.clone();
        r.movement_limit = Some((pawn.path_start.unwrap(), 30.0));
        variants.push(("movement", r, authority, size));
        let mut r = pawn.clone();
        r.forward_limit = Some((Point2::new(2100.0, 900.0), Point2::new(2400.0, 900.0)));
        variants.push(("forward", r, authority, size));
        variants.push((
            "authority",
            pawn.clone(),
            Region {
                center: target,
                radius: 100.0,
            },
            size,
        ));
        variants.push(("map", pawn.clone(), authority, Point2::new(2200.0, 1536.0)));
        let mut r = pawn.clone();
        r.fixed = true;
        variants.push(("fixed", r, authority, size));
        let mut r = pawn.clone();
        r.minimum_firing_distance = 177.0;
        variants.push(("empty annulus", r, authority, size));
        for (name, r, region, map) in variants {
            let result = allocate_slots(&[requests[0].clone(), r], region, map, 111.0);
            assert!(result.unplaced.contains(&pawn.unit), "{name}: {result:?}");
        }
        let mut central = request(1, target.x, target.z, 11.0);
        central.fixed = true;
        let packed = allocate_slots(&[central, pawn.clone()], authority, size, 200.0);
        assert_eq!(packed.unplaced, vec![pawn.unit]);
    }
    fn request(id: u64, x: f32, z: f32, radius: f32) -> SlotRequest {
        SlotRequest {
            unit: UnitId(id),
            preferred: Point2::new(x, z),
            radius,
            boundary_margin: radius,
            firing_limit: None,
            minimum_firing_distance: 0.0,
            exclusion_zones: vec![],
            movement_limit: None,
            path_start: None,
            fixed: false,
            forward_limit: None,
            allow_annulus_recovery: false,
        }
    }
    fn region() -> Region {
        Region {
            center: Point2::new(200.0, 200.0),
            radius: 190.0,
        }
    }
    fn allocate(requests: &[SlotRequest]) -> SlotAllocation {
        allocate_slots(requests, region(), Point2::new(400.0, 400.0), 24.0)
    }
    fn check_slots(
        requests: &[SlotRequest],
        result: &SlotAllocation,
        authority: Region,
        size: Point2,
        minimum: f32,
    ) {
        for (id, p) in &result.positions {
            let r = requests.iter().find(|r| r.unit == *id).unwrap();
            assert!(p.finite() && authority.contains(*p));
            assert!(
                r.exclusion_zones
                    .iter()
                    .all(|(c, d)| p.distance(*c) + 0.001 >= *d)
            );
            assert!(p.x >= r.radius && p.z >= r.radius && p.x < size.x && p.z < size.z);
            assert!(p.x <= size.x - r.radius && p.z <= size.z - r.radius);
            if let Some((target, reach)) = r.firing_limit {
                assert!(p.distance(target) <= reach + 0.001);
                assert!(p.distance(target) + 0.001 >= r.minimum_firing_distance);
            }
            for (other_id, q) in &result.positions {
                if id >= other_id {
                    continue;
                }
                let other = requests.iter().find(|r| r.unit == *other_id).unwrap();
                assert!(p.distance(*q) + 0.001 >= minimum.max(r.radius + other.radius + 8.0));
            }
        }
    }
    #[test]
    fn displaced_station_uses_approach_side_without_crossing_a_fixed_anchor() {
        let start = Point2::new(300.0, 620.0);
        let center = Point2::new(500.0, 500.0);
        let mut mover = request(1, center.x, center.z, 16.0);
        mover.path_start = Some(start);
        let mut fixed = request(90, center.x, center.z, 16.0);
        fixed.fixed = true;
        let requests = [mover, fixed];
        let authority = Region {
            center,
            radius: 450.0,
        };
        let size = Point2::new(1000.0, 1000.0);
        let stable = allocate_slots(&requests, authority, size, 96.0);
        assert!(stable.positions[&UnitId(1)].x > 590.0);
        let allocation = allocate_slots_approach(&requests, authority, size, 96.0);
        assert!(allocation.unplaced.is_empty());
        let at = allocation.positions[&UnitId(1)];
        assert!(
            at.x < center.x,
            "rear approach must not select east-first station {at:?}"
        );
        assert!(
            segment_distance(start, at, center) >= 96.0,
            "station approach must clear the fixed anchor: {at:?}"
        );
        check_slots(&requests, &allocation, authority, size, 96.0);
    }

    #[test]
    fn missing_approach_pose_retains_east_first_order_and_legal_preference_priority() {
        let center = Point2::new(500.0, 500.0);
        let mover = request(1, center.x, center.z, 16.0);
        let mut fixed = request(90, center.x, center.z, 16.0);
        fixed.fixed = true;
        let authority = Region {
            center,
            radius: 450.0,
        };
        let size = Point2::new(1000.0, 1000.0);
        let allocation =
            allocate_slots_approach(&[mover.clone(), fixed.clone()], authority, size, 96.0);
        let at = allocation.positions[&UnitId(1)];
        assert!(at.x > center.x);
        assert_eq!(
            at.z, center.z,
            "no approach pose must retain the old east-first spoke"
        );
        let mut displaced = mover;
        displaced.path_start = Some(Point2::new(300.0, 620.0));
        let allocation =
            allocate_slots_approach(&[displaced.clone(), fixed.clone()], authority, size, 96.0);
        let near = allocation.positions[&UnitId(1)];
        assert!(
            (distance(near, center) - distance(at, center)).abs() < 0.0001,
            "sorting must preserve ring radius rather than adding capacity"
        );
        displaced.preferred = at;
        let unchanged = allocate_slots_approach(&[displaced, fixed], authority, size, 96.0);
        assert_eq!(
            unchanged.positions[&UnitId(1)],
            at,
            "a legal preferred station keeps priority over approach-side search"
        );
    }

    #[test]
    fn narrow_firing_and_asset_leash_overlap_has_a_legal_station() {
        let mut support = request(3, -376.91034, 733.9362, 16.0);
        support.boundary_margin = 32.0;
        support.firing_limit = Some((Point2::new(100.0, 400.0), 695.8));
        support.minimum_firing_distance = 532.5;
        support.movement_limit = Some((Point2::new(1000.0, 400.0), 256.0));
        support.path_start = Some(Point2::new(200.0, 400.0));
        let mut asset = request(90, 1000.0, 400.0, 16.0);
        asset.fixed = true;
        let requests = [support.clone(), asset];
        let authority = Region {
            center: Point2::new(600.0, 400.0),
            radius: 700.0,
        };
        let size = Point2::new(1400.0, 800.0);
        let allocation = allocate_slots(&requests, authority, size, 96.0);
        let station = allocation
            .positions
            .get(&UnitId(3))
            .expect("nonempty narrow lens is reachable");
        assert!(distance(*station, Point2::new(100.0, 400.0)) <= f64::from(695.8_f32));
        assert!(distance(*station, Point2::new(1000.0, 400.0)) <= 256.0);
        check_slots(&requests, &allocation, authority, size, 96.0);
        // The fallback must not invent a station when the circles are disjoint.
        support.firing_limit = Some((Point2::new(100.0, 400.0), 600.0));
        let impossible = allocate_slots(&[support], authority, size, 96.0);
        assert!(impossible.positions.is_empty());
        assert_eq!(impossible.unplaced, [UnitId(3)]);
    }
    #[test]
    fn six_identical_goals_get_separated_slots() {
        let requests: Vec<_> = (0..6).map(|id| request(id, 200.0, 200.0, 8.0)).collect();
        let result = allocate(&requests);
        assert_eq!(result.positions.len(), 6);
        assert!(result.unplaced.is_empty());
        check_slots(
            &requests,
            &result,
            region(),
            Point2::new(400.0, 400.0),
            24.0,
        );
    }
    #[test]
    fn actual_corner_and_different_radii_stay_inside_map() {
        let requests = [
            request(1, 400.0, 400.0, 0.0),
            request(2, 399.0, 399.0, 14.0),
            request(3, 399.0, 399.0, 25.0),
            request(4, 399.0, 399.0, 5.0),
        ];
        let authority = Region {
            center: Point2::new(390.0, 390.0),
            radius: 100.0,
        };
        let result = allocate_slots(&requests, authority, Point2::new(400.0, 400.0), 10.0);
        assert_eq!(result.positions.len(), 4);
        check_slots(
            &requests,
            &result,
            authority,
            Point2::new(400.0, 400.0),
            10.0,
        );
    }
    #[test]
    fn firing_circles_are_hard_limits() {
        let requests: Vec<_> = (0..6)
            .map(|id| SlotRequest {
                firing_limit: Some((Point2::new(230.0, 200.0), 75.0)),
                ..request(id, 100.0, 200.0, 8.0)
            })
            .collect();
        let result = allocate(&requests);
        assert_eq!(result.positions.len(), 6);
        check_slots(
            &requests,
            &result,
            region(),
            Point2::new(400.0, 400.0),
            24.0,
        );
    }
    #[test]
    fn map_projection_preserves_artillery_minimum_standoff() {
        let requests = [SlotRequest {
            firing_limit: Some((Point2::new(650.0, 400.0), 695.8)),
            minimum_firing_distance: 532.5,
            ..request(3, 404.0, -127.0, 16.0)
        }];
        let authority = Region {
            center: Point2::new(600.0, 400.0),
            radius: 700.0,
        };
        let size = Point2::new(1400.0, 800.0);
        let result = allocate_slots(&requests, authority, size, 80.0);
        assert_eq!(result.positions.len(), 1);
        check_slots(&requests, &result, authority, size, 80.0);
    }
    #[test]
    fn superior_wall_clearance_survives_map_projection_or_returns_unplaced() {
        let requests = [SlotRequest {
            exclusion_zones: vec![(Point2::new(200.0, 200.0), 250.0)],
            ..request(1, -200.0, 200.0, 16.0)
        }];
        let authority = Region {
            center: Point2::new(200.0, 200.0),
            radius: 100.0,
        };
        let result = allocate_slots(&requests, authority, Point2::new(400.0, 400.0), 80.0);
        assert!(result.positions.is_empty());
        assert_eq!(result.unplaced, vec![UnitId(1)]);
    }
    #[test]
    fn safe_endpoints_cannot_route_through_superior_wall() {
        let requests = [SlotRequest {
            exclusion_zones: vec![(Point2::new(200.0, 200.0), 90.0)],
            path_start: Some(Point2::new(60.0, 200.0)),
            ..request(1, 340.0, 200.0, 8.0)
        }];
        let result = allocate(&requests);
        let point = result.positions[&UnitId(1)];
        assert!(
            segment_distance(Point2::new(60.0, 200.0), point, Point2::new(200.0, 200.0)) >= 89.999
        );
    }
    #[test]
    fn six_withdrawal_units_fit_radius128_without_roundoff_rejecting_south_slots() {
        let requests: Vec<_> = (1..=6).map(|id| request(id, 300.0, 300.0, 16.0)).collect();
        let authority = Region {
            center: Point2::new(300.0, 300.0),
            radius: 128.0,
        };
        for spacing in [80.0, 111.0] {
            let result = allocate_slots(&requests, authority, Point2::new(3072.0, 1536.0), spacing);
            assert_eq!(result.positions.len(), 6, "{result:?}");
            assert!(result.unplaced.is_empty());
            check_slots(
                &requests,
                &result,
                authority,
                Point2::new(3072.0, 1536.0),
                spacing,
            );
        }
    }
    #[test]
    fn impossible_small_region_returns_unplaced_without_collocation() {
        let requests: Vec<_> = (0..6).map(|id| request(id, 200.0, 200.0, 8.0)).collect();
        let authority = Region {
            center: Point2::new(200.0, 200.0),
            radius: 1.0,
        };
        let result = allocate_slots(&requests, authority, Point2::new(400.0, 400.0), 24.0);
        assert_eq!(result.positions.len(), 1);
        assert_eq!(result.unplaced.len(), 5);
    }
    #[test]
    fn request_order_cannot_change_allocations() {
        let mut requests: Vec<_> = (0..12).map(|id| request(id, 200.0, 200.0, 8.0)).collect();
        let result = allocate(&requests);
        requests.reverse();
        assert_eq!(allocate(&requests), result);
        requests.rotate_left(5);
        assert_eq!(allocate(&requests), result);
    }
    #[test]
    fn already_separated_preferences_survive_and_keep_priority_over_displaced_units() {
        let requests = [
            request(1, 200.0, 200.0, 8.0),
            request(2, 200.0, 200.0, 8.0),
            request(3, 224.0, 200.0, 8.0),
            request(9, 248.0, 200.0, 8.0),
        ];
        let result = allocate(&requests);
        for index in [0, 2, 3] {
            assert_eq!(
                result.positions[&requests[index].unit],
                requests[index].preferred
            );
        }
        assert_eq!(result.positions.len(), 4);
    }
    #[test]
    fn malformed_requests_and_configuration_are_unplaced() {
        let requests = [
            request(1, f32::NAN, 20.0, 5.0),
            request(2, 20.0, 20.0, -1.0),
            SlotRequest {
                firing_limit: Some((Point2::new(0.0, 0.0), f32::INFINITY)),
                ..request(3, 20.0, 20.0, 5.0)
            },
        ];
        assert_eq!(
            allocate(&requests).unplaced,
            vec![UnitId(1), UnitId(2), UnitId(3)]
        );
        for bad in [-1.0, f32::NAN, f32::INFINITY] {
            let result = allocate_slots(
                &[request(1, 200.0, 200.0, 8.0)],
                region(),
                Point2::new(400.0, 400.0),
                bad,
            );
            assert!(result.positions.is_empty());
            assert_eq!(result.unplaced, vec![UnitId(1)]);
        }
        for size in [Point2::new(0.0, 400.0), Point2::new(f32::NAN, 400.0)] {
            assert!(
                allocate_slots(&[request(1, 20.0, 20.0, 5.0)], region(), size, 24.0)
                    .positions
                    .is_empty()
            );
        }
        let duplicates = [request(1, 200.0, 200.0, 5.0), request(1, 100.0, 100.0, 5.0)];
        assert_eq!(allocate(&duplicates).unplaced, vec![UnitId(1)]);
        assert!(allocate(&duplicates).positions.is_empty());
    }

    #[test]
    fn sixty_four_units_fit_and_removing_a_member_keeps_survivors_preferred_slots() {
        let requests: Vec<_> = (0..64).map(|id| request(id, 200.0, 200.0, 8.0)).collect();
        let result = allocate(&requests);
        assert_eq!(result.positions.len(), 64);
        check_slots(
            &requests,
            &result,
            region(),
            Point2::new(400.0, 400.0),
            24.0,
        );
        let survivors: Vec<_> = requests
            .iter()
            .filter(|r| r.unit != UnitId(3))
            .map(|r| SlotRequest {
                preferred: result.positions[&r.unit],
                ..r.clone()
            })
            .collect();
        let survivor_result = allocate(&survivors);
        assert!(survivor_result.unplaced.is_empty());
        for r in survivors {
            assert_eq!(survivor_result.positions[&r.unit], r.preferred);
        }
    }

    #[test]
    fn own_radius_can_exactly_fit_the_map_and_impossible_firing_intersection_is_unplaced() {
        let one = [request(1, 200.0, 200.0, 200.0)];
        assert_eq!(
            allocate(&one).positions[&UnitId(1)],
            Point2::new(200.0, 200.0)
        );
        let impossible = [SlotRequest {
            firing_limit: Some((Point2::new(1000.0, 1000.0), 1.0)),
            ..request(1, 200.0, 200.0, 8.0)
        }];
        let result = allocate(&impossible);
        assert!(result.positions.is_empty());
        assert_eq!(result.unplaced, vec![UnitId(1)]);
    }
}

#[cfg(test)]
#[path = "factory_slot_recovery_tests.rs"]
mod factory_slot_recovery_tests;
