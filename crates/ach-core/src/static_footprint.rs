//! Physical static-body shapes for generic route and station facts (ACH-1215).
//!
//! The catalog disclosure for a unit is a movement/collision CIRCLE (`CombatProfile::radius`). A building is a
//! RECTANGLE: armlab's circle (radius 42) does not enclose its 6x6 footprint (half-extents 48, corner distance about
//! 67.9). Generic facts that treat a structure as that circle can therefore call a path clear when it is not.
//! This module adds the missing, source-backed shape and keeps the two kinds of body apart:
//! * a static building is a rectangle from its catalog footprint (cells x 8 per half-extent, the same convention the
//!   opening release-lane adapter already uses), expanded by any legal position uncertainty;
//! * a mobile body (including an inactive product frame) stays a circle.
//! A body whose footprint is not disclosed is `unknown`, never clear. Orientation is never invented: unless the
//! caller proves a cardinal facing, the conservative union of both orientations is used. Nothing here reveals a hidden
//! unit or infers a footprint from a radius.
use crate::Point2;
use crate::static_blockers::{InventoryKind, PUBLIC_BLOCKER_SCOPE, StaticBlockerInventory};
use serde::{Deserialize, Serialize};

/// One footprint cell contributes this many world units to each half-extent.
pub const HALF_EXTENT_PER_CELL: f32 = 8.0;
pub const MAX_FOOTPRINT_CELLS: u32 = 64;
pub const MAX_BODIES: usize = 4096;

/// The catalog footprint in cells, exactly as disclosed (`strategic.footprint`). Present only for non-mobile
/// buildings with a stated nonzero footprint; absence means unknown, never "no footprint".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticFootprint {
    pub cells_x: u8,
    pub cells_z: u8,
}
impl StaticFootprint {
    pub fn from_catalog_cells(x: u32, z: u32) -> Option<Self> {
        if (1..=MAX_FOOTPRINT_CELLS).contains(&x) && (1..=MAX_FOOTPRINT_CELLS).contains(&z) {
            Some(Self {
                cells_x: x as u8,
                cells_z: z as u8,
            })
        } else {
            None
        }
    }
    /// Deserialization does not go through `from_catalog_cells`, so a profile validator must re-check the range.
    pub fn valid(self) -> bool {
        [self.cells_x, self.cells_z]
            .into_iter()
            .all(|cells| (1..=MAX_FOOTPRINT_CELLS).contains(&u32::from(cells)))
    }
    /// Half-extents (x, z) in world units for an orientation.
    pub fn half_extents(self, orientation: Orientation) -> (f32, f32) {
        let (x, z) = (f32::from(self.cells_x), f32::from(self.cells_z));
        let (hx, hz) = match orientation {
            Orientation::Known(Cardinal::North | Cardinal::South) => (x, z),
            Orientation::Known(Cardinal::East | Cardinal::West) => (z, x),
            Orientation::UnionOfCardinals => {
                let m = x.max(z);
                (m, m)
            }
        };
        (hx * HALF_EXTENT_PER_CELL, hz * HALF_EXTENT_PER_CELL)
    }
    /// Distance from the center to the farthest corner, for the most conservative orientation.
    pub fn conservative_corner_radius(self) -> f32 {
        let (hx, hz) = self.half_extents(Orientation::UnionOfCardinals);
        hx.hypot(hz)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cardinal {
    East,
    South,
    West,
    North,
}

/// `Known` only when the caller PROVES a cardinal facing; otherwise the union of both orientations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Known(Cardinal),
    UnionOfCardinals,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: Point2,
    pub max: Point2,
}

/// The rectangle of a static body, expanded by `position_error` (legal uncertainty of an identified contact).
pub fn body_rect(
    center: Point2,
    footprint: StaticFootprint,
    orientation: Orientation,
    position_error: f32,
) -> Option<Rect> {
    if !footprint.valid()
        || !center.x.is_finite()
        || !center.z.is_finite()
        || !position_error.is_finite()
        || position_error < 0.0
    {
        return None;
    }
    let (hx, hz) = footprint.half_extents(orientation);
    let rect = Rect {
        min: Point2 {
            x: center.x - hx - position_error,
            z: center.z - hz - position_error,
        },
        max: Point2 {
            x: center.x + hx + position_error,
            z: center.z + hz + position_error,
        },
    };
    (rect.min.finite() && rect.max.finite()).then_some(rect)
}

fn point_rect_distance(x: f64, z: f64, r: &Rect) -> f64 {
    let dx = (f64::from(r.min.x) - x)
        .max(0.0)
        .max(x - f64::from(r.max.x));
    let dz = (f64::from(r.min.z) - z)
        .max(0.0)
        .max(z - f64::from(r.max.z));
    dx.hypot(dz)
}

fn point_segment_distance(px: f64, pz: f64, a: Point2, b: Point2) -> f64 {
    let (ax, az, bx, bz) = (
        f64::from(a.x),
        f64::from(a.z),
        f64::from(b.x),
        f64::from(b.z),
    );
    let (dx, dz) = (bx - ax, bz - az);
    let length2 = dx * dx + dz * dz;
    let t = if length2 > 0.0 {
        (((px - ax) * dx + (pz - az) * dz) / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ax + dx * t - px).hypot(az + dz * t - pz)
}

/// Liang-Barsky: does the closed segment touch the closed rectangle?
fn segment_touches_rect(a: Point2, b: Point2, r: &Rect) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let (ax, az) = (f64::from(a.x), f64::from(a.z));
    let (dx, dz) = (f64::from(b.x) - ax, f64::from(b.z) - az);
    for (p, q) in [
        (-dx, ax - f64::from(r.min.x)),
        (dx, f64::from(r.max.x) - ax),
        (-dz, az - f64::from(r.min.z)),
        (dz, f64::from(r.max.z) - az),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Exact distance between a segment and a rectangle (0 when they touch). The minimum between two disjoint convex
/// shapes is attained at a segment endpoint or a rectangle corner, so those candidates are exhaustive.
pub fn segment_rect_distance(a: Point2, b: Point2, r: &Rect) -> f64 {
    if segment_touches_rect(a, b, r) {
        return 0.0;
    }
    let mut best = point_rect_distance(f64::from(a.x), f64::from(a.z), r).min(point_rect_distance(
        f64::from(b.x),
        f64::from(b.z),
        r,
    ));
    for (cx, cz) in [
        (r.min.x, r.min.z),
        (r.min.x, r.max.z),
        (r.max.x, r.min.z),
        (r.max.x, r.max.z),
    ] {
        best = best.min(point_segment_distance(f64::from(cx), f64::from(cz), a, b));
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CircleBody {
    pub center: Point2,
    pub radius: f32,
}

/// The whole-path physical result. `clear` is `Some(false)` as soon as any KNOWN shape blocks, `Some(true)` only when
/// every body's shape is known and clear, and `None` while any structure's shape is unknown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PhysicalShapeFacts {
    pub rectangle_bodies: usize,
    pub circle_bodies: usize,
    /// Structures whose footprint is not disclosed. Any of them makes a positive answer impossible.
    pub unknown_shape_bodies: usize,
    pub union_orientation_bodies: usize,
    pub clear: Option<bool>,
    /// Smallest (segment distance - mover radius) over all known bodies; negative means overlap.
    pub min_margin: Option<f32>,
    /// What the old circle-only model said for the same bodies, when every radius was known.
    pub circle_model_clear: Option<bool>,
    /// The rectangles block a path the circle model called clear (the armlab-style understatement).
    pub circle_model_understates: bool,
    pub provenance: Vec<String>,
    pub unavailable: Vec<String>,
    /// Public map blockers (ACH-1219). `None` is a legacy snapshot that carried no inventory: the old "unavailable"
    /// statement stands and `clear` keeps its known-body meaning.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_blockers: Option<PublicBlockerFacts>,
}

impl PhysicalShapeFacts {
    /// What a consumer may treat as a positive physical answer. A legacy snapshot (no inventory supplied) keeps the
    /// old known-body meaning. When an inventory WAS supplied, a positive answer also needs that inventory to be
    /// complete and to leave the path clear; an unknown inventory (for example overflow) can never be positive.
    pub fn admission_clear(&self) -> Option<bool> {
        match (self.clear, &self.public_blockers) {
            (Some(false), _) => Some(false),
            (clear, None) => clear,
            (Some(true), Some(public)) => public.blocked.map(|blocked| !blocked),
            (None, Some(public)) => (public.blocked == Some(true)).then_some(false),
        }
    }
}

/// The public map inventory and whether the movement class is a known ground class, as the evaluator receives them.
#[derive(Clone, Copy, Debug)]
pub struct PublicBlockerInput<'a> {
    pub inventory: &'a StaticBlockerInventory,
    pub class_known: bool,
}

/// Whole-path result against the public map blockers. Every field states what was and was not checked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublicBlockerFacts {
    pub kind: InventoryKind,
    pub inventory_count: usize,
    pub inventory_hash: Option<u64>,
    pub class_known: bool,
    /// Movement blockers actually tested against every segment.
    pub movement_blockers_checked: usize,
    /// Crushable movement blockers, treated as blocking because the mover's crush strength is not disclosed.
    pub crushable_treated_blocking: usize,
    /// Carried features that do not block movement (fire-only), skipped.
    pub nonblocking_ignored: usize,
    /// `Some(true)` as soon as any known movement blocker touches the swept path; `Some(false)` only for a known
    /// complete inventory, a known ground class and a valid complete polyline; otherwise `None`.
    pub blocked: Option<bool>,
    /// Smallest (segment distance - mover radius) over the movement blockers; negative means overlap.
    pub min_margin: Option<f32>,
    pub scope: String,
    pub reason: Option<String>,
}

/// Evaluate a COMPLETE polyline for a mover of `radius` against the supplied bodies. Pure geometry.
/// `structure_circles` are the circle-model equivalents of the rectangle bodies (same order), when known.
pub fn evaluate_path(
    path: &[Point2],
    radius: f32,
    rectangles: &[Rect],
    circles: &[CircleBody],
    structure_circles: Option<&[CircleBody]>,
    unknown_shape_bodies: usize,
    union_orientation_bodies: usize,
) -> PhysicalShapeFacts {
    evaluate_path_with_blockers(
        path,
        radius,
        rectangles,
        circles,
        structure_circles,
        unknown_shape_bodies,
        union_orientation_bodies,
        None,
    )
}

/// `evaluate_path` plus the immutable public map blockers. With `None` it is byte-identical to the legacy result.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_path_with_blockers(
    path: &[Point2],
    radius: f32,
    rectangles: &[Rect],
    circles: &[CircleBody],
    structure_circles: Option<&[CircleBody]>,
    unknown_shape_bodies: usize,
    union_orientation_bodies: usize,
    public: Option<PublicBlockerInput<'_>>,
) -> PhysicalShapeFacts {
    let mut facts = PhysicalShapeFacts {
        rectangle_bodies: rectangles.len(),
        circle_bodies: circles.len(),
        unknown_shape_bodies,
        union_orientation_bodies,
        clear: None,
        min_margin: None,
        circle_model_clear: None,
        circle_model_understates: false,
        provenance: vec!["structures: catalog footprint cells x 8 per half-extent; mobile bodies: profile radius".into()],
        unavailable: if public.is_none() {
            vec!["immutable public map blockers are not part of the actor snapshot".into()]
        } else {
            vec![]
        },
        public_blockers: None,
    };
    if union_orientation_bodies > 0 {
        facts
            .provenance
            .push("orientation not proven: union of both cardinal orientations used".into());
    }
    let valid = path.len() >= 2
        && path.len() <= 129
        && path.iter().all(|p| p.x.is_finite() && p.z.is_finite())
        && radius.is_finite()
        && radius > 0.0
        && rectangles.len() + circles.len() <= MAX_BODIES
        && rectangles.iter().all(|r| r.min.finite() && r.max.finite()
            && r.min.x < r.max.x && r.min.z < r.max.z)
        && circles.iter().all(|c| c.center.finite() && c.radius.is_finite() && c.radius > 0.);
    if !valid {
        facts
            .unavailable
            .push("invalid or unsupported complete polyline, radius or body count".into());
        if let Some(input) = public {
            facts.public_blockers = Some(public_blocker_facts(&[], radius, input, false));
        }
        return facts;
    }
    let mut margin = f64::INFINITY;
    let mut blocked = false;
    for segment in path.windows(2) {
        for rect in rectangles {
            let d = segment_rect_distance(segment[0], segment[1], rect) - f64::from(radius);
            margin = margin.min(d);
            blocked |= d <= 0.0;
        }
        for circle in circles {
            let d = point_segment_distance(
                f64::from(circle.center.x),
                f64::from(circle.center.z),
                segment[0],
                segment[1],
            ) - f64::from(circle.radius)
                - f64::from(radius);
            margin = margin.min(d);
            blocked |= d <= 0.0;
        }
    }
    if let Some(input) = public {
        let public_facts = public_blocker_facts(path, radius, input, true);
        if let Some(public_margin) = public_facts.min_margin {
            margin = margin.min(f64::from(public_margin));
        }
        blocked |= public_facts.blocked == Some(true);
        facts.public_blockers = Some(public_facts);
    }
    if margin.is_finite() {
        facts.min_margin = Some(margin as f32);
    }
    facts.clear = if blocked {
        Some(false)
    } else if unknown_shape_bodies > 0 {
        facts
            .unavailable
            .push("structure footprint not disclosed for at least one body".into());
        None
    } else {
        Some(true)
    };
    if let Some(circle_equivalents) = structure_circles {
        if circle_equivalents.len() == rectangles.len()
            && circle_equivalents.iter().all(|c| c.center.finite() && c.radius.is_finite() && c.radius > 0.) {
            let circle_clear = path.windows(2).all(|segment| {
                circle_equivalents.iter().chain(circles).all(|c| {
                    point_segment_distance(
                        f64::from(c.center.x),
                        f64::from(c.center.z),
                        segment[0],
                        segment[1],
                    ) > f64::from(c.radius) + f64::from(radius)
                })
            });
            facts.circle_model_clear = Some(circle_clear);
            facts.circle_model_understates = circle_clear && facts.clear == Some(false);
        }
    }
    facts
}

/// The mover is a circle of `radius` swept along the closed polyline; a blocker blocks when the closed rectangle
/// comes within that radius (closed tangency blocks). Pure geometry over the supplied inventory.
fn public_blocker_facts(
    path: &[Point2],
    radius: f32,
    input: PublicBlockerInput<'_>,
    path_valid: bool,
) -> PublicBlockerFacts {
    let inventory = input.inventory;
    let inventory_valid = inventory.validate().is_ok();
    let kind = if inventory_valid { inventory.kind() } else { InventoryKind::Unknown };
    let mut facts = PublicBlockerFacts {
        kind,
        inventory_count: inventory.blockers().len(),
        inventory_hash: (kind != InventoryKind::Unknown).then(|| inventory.content_hash()),
        class_known: input.class_known,
        movement_blockers_checked: 0,
        crushable_treated_blocking: 0,
        nonblocking_ignored: 0,
        blocked: None,
        min_margin: None,
        scope: PUBLIC_BLOCKER_SCOPE.into(),
        reason: None,
    };
    if !inventory_valid {
        facts.reason = Some("invalid or unbounded public blocker inventory".into());
        return facts;
    }
    if let crate::static_blockers::BlockerInventory::Unknown { reason } = &inventory.inventory {
        facts.reason = Some(format!("inventory unknown: {reason}"));
        return facts;
    }
    if !input.class_known {
        facts.reason = Some("movement class is not a known ground class: blockers cannot be applied".into());
        return facts;
    }
    if !path_valid {
        facts.reason = Some("invalid or unsupported complete polyline or radius".into());
        return facts;
    }
    let mut margin = f64::INFINITY;
    let mut blocked = false;
    for blocker in inventory.blockers() {
        if !blocker.blocks_movement {
            facts.nonblocking_ignored += 1;
            continue;
        }
        facts.movement_blockers_checked += 1;
        if blocker.crushable {
            facts.crushable_treated_blocking += 1;
        }
        let rect = Rect {
            min: blocker.min,
            max: blocker.max,
        };
        for segment in path.windows(2) {
            let d = segment_rect_distance(segment[0], segment[1], &rect) - f64::from(radius);
            margin = margin.min(d);
            blocked |= d <= 0.0;
        }
    }
    if margin.is_finite() {
        facts.min_margin = Some(margin as f32);
    }
    facts.blocked = Some(blocked);
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, z: f32) -> Point2 {
        Point2 { x, z }
    }
    fn armlab() -> StaticFootprint {
        StaticFootprint::from_catalog_cells(6, 6).unwrap()
    }
    fn lab_rect() -> Rect {
        body_rect(p(0.0, 0.0), armlab(), Orientation::UnionOfCardinals, 0.0).unwrap()
    }
    fn lab_circle() -> CircleBody {
        CircleBody {
            center: p(0.0, 0.0),
            radius: 42.0,
        }
    }
    fn evaluate(
        path: &[Point2],
        radius: f32,
        rects: &[Rect],
        circles: &[CircleBody],
        unknown: usize,
    ) -> PhysicalShapeFacts {
        let structure_circles: Vec<CircleBody> = rects.iter().map(|_| lab_circle()).collect();
        evaluate_path(
            path,
            radius,
            rects,
            circles,
            Some(&structure_circles),
            unknown,
            rects.len(),
        )
    }

    #[test]
    fn catalog_cells_are_validated_and_the_armlab_geometry_matches_the_documented_numbers() {
        assert_eq!(StaticFootprint::from_catalog_cells(0, 6), None);
        assert_eq!(StaticFootprint::from_catalog_cells(6, 0), None);
        assert_eq!(StaticFootprint::from_catalog_cells(65, 6), None);
        assert_eq!(
            armlab().half_extents(Orientation::UnionOfCardinals),
            (48.0, 48.0)
        );
        assert!((armlab().conservative_corner_radius() - 67.882_25).abs() < 1e-3);
        assert!(
            armlab().conservative_corner_radius() > 42.0,
            "the catalog circle does not enclose the footprint"
        );
    }

    #[test]
    fn orientation_swaps_axes_only_when_proven_and_the_union_is_the_conservative_square() {
        let fp = StaticFootprint::from_catalog_cells(2, 6).unwrap();
        assert_eq!(
            fp.half_extents(Orientation::Known(Cardinal::North)),
            (16.0, 48.0)
        );
        assert_eq!(
            fp.half_extents(Orientation::Known(Cardinal::South)),
            (16.0, 48.0)
        );
        assert_eq!(
            fp.half_extents(Orientation::Known(Cardinal::East)),
            (48.0, 16.0)
        );
        assert_eq!(
            fp.half_extents(Orientation::Known(Cardinal::West)),
            (48.0, 16.0)
        );
        let (ux, uz) = fp.half_extents(Orientation::UnionOfCardinals);
        assert_eq!((ux, uz), (48.0, 48.0));
        for o in [Cardinal::North, Cardinal::East] {
            let (kx, kz) = fp.half_extents(Orientation::Known(o));
            assert!(
                kx <= ux && kz <= uz,
                "the union contains every known orientation"
            );
        }
    }

    #[test]
    fn position_error_expands_the_rectangle_and_invalid_inputs_are_refused() {
        let plain = body_rect(
            p(100.0, 100.0),
            armlab(),
            Orientation::UnionOfCardinals,
            0.0,
        )
        .unwrap();
        let widened = body_rect(
            p(100.0, 100.0),
            armlab(),
            Orientation::UnionOfCardinals,
            12.0,
        )
        .unwrap();
        assert_eq!(
            (widened.min.x, widened.max.z),
            (plain.min.x - 12.0, plain.max.z + 12.0)
        );
        assert!(
            body_rect(
                p(f32::NAN, 0.0),
                armlab(),
                Orientation::UnionOfCardinals,
                0.0
            )
            .is_none()
        );
        assert!(body_rect(p(0.0, 0.0), armlab(), Orientation::UnionOfCardinals, -1.0).is_none());
        assert!(
            body_rect(
                p(0.0, 0.0),
                armlab(),
                Orientation::UnionOfCardinals,
                f32::INFINITY
            )
            .is_none()
        );
    }

    #[test]
    fn segment_rectangle_distance_is_exact_against_dense_sampling() {
        let rect = lab_rect();
        let cases = [
            (p(-200.0, 55.0), p(200.0, 55.0)),
            (p(-200.0, 100.0), p(200.0, -100.0)),
            (p(60.0, 60.0), p(200.0, 200.0)),
            (p(-10.0, -10.0), p(10.0, 10.0)),
            (p(70.0, -300.0), p(70.0, 300.0)),
            (p(-300.0, -300.0), p(-100.0, -60.0)),
        ];
        for (a, b) in cases {
            let exact = segment_rect_distance(a, b, &rect);
            let mut sampled = f64::INFINITY;
            for i in 0..=20_000 {
                let t = f64::from(i) / 20_000.0;
                let x = f64::from(a.x) + (f64::from(b.x) - f64::from(a.x)) * t;
                let z = f64::from(a.z) + (f64::from(b.z) - f64::from(a.z)) * t;
                sampled = sampled.min(point_rect_distance(x, z, &rect));
            }
            assert!(
                (exact - sampled).abs() < 0.05,
                "{a:?}->{b:?}: exact {exact}, sampled {sampled}"
            );
            assert!(
                exact <= sampled + 1e-9,
                "the exact minimum can never exceed a sampled one"
            );
        }
        assert_eq!(
            segment_rect_distance(p(-10.0, -10.0), p(10.0, 10.0), &rect),
            0.0,
            "a segment inside touches"
        );
        assert_eq!(
            segment_rect_distance(p(-100.0, 0.0), p(100.0, 0.0), &rect),
            0.0,
            "a crossing segment touches"
        );
    }

    #[test]
    fn the_circle_model_understates_a_rectangle_so_a_path_it_calls_clear_is_blocked() {
        // Mover radius 11 passing 55 units from an armlab center: the circle (42 + 11 = 53) says clear; the
        // footprint edge is only 55 - 48 = 7 units away, which is inside the mover radius.
        let path = [p(-300.0, 55.0), p(300.0, 55.0)];
        let facts = evaluate(&path, 11.0, &[lab_rect()], &[], 0);
        assert_eq!(facts.circle_model_clear, Some(true));
        assert_eq!(facts.clear, Some(false));
        assert!(facts.circle_model_understates);
        assert!(facts.min_margin.unwrap() < 0.0);
        // A genuinely clear path is clear in both models.
        let wide = [p(-300.0, 120.0), p(300.0, 120.0)];
        let ok = evaluate(&wide, 11.0, &[lab_rect()], &[], 0);
        assert_eq!(
            (ok.clear, ok.circle_model_clear, ok.circle_model_understates),
            (Some(true), Some(true), false)
        );
        assert!((ok.min_margin.unwrap() - (120.0 - 48.0 - 11.0)).abs() < 1e-3);
    }

    #[test]
    fn a_diagonal_corner_approach_is_caught_by_the_corner_not_the_circle() {
        // Passing diagonally near the corner (48, 48): the corner is 67.9 from the center, outside the 42 circle.
        let path = [p(100.0, 0.0), p(0.0, 100.0)];
        let facts = evaluate(&path, 11.0, &[lab_rect()], &[], 0);
        assert_eq!(facts.circle_model_clear, Some(true));
        assert_eq!(facts.clear, Some(false));
    }

    #[test]
    fn an_unknown_footprint_can_never_make_a_path_clear_but_a_known_block_still_blocks() {
        let clear_path = [p(-300.0, 200.0), p(300.0, 200.0)];
        let unknown = evaluate_path(&clear_path, 11.0, &[], &[], None, 1, 0);
        assert_eq!(unknown.clear, None);
        assert!(
            unknown
                .unavailable
                .iter()
                .any(|u| u.contains("not disclosed"))
        );
        let blocked_path = [p(-300.0, 0.0), p(300.0, 0.0)];
        let blocked = evaluate_path(&blocked_path, 11.0, &[lab_rect()], &[], None, 1, 1);
        assert_eq!(
            blocked.clear,
            Some(false),
            "a known blocking shape is definite even with another unknown body"
        );
        let known_clear = evaluate_path(&clear_path, 11.0, &[lab_rect()], &[], None, 0, 1);
        assert_eq!(known_clear.clear, Some(true));
    }

    #[test]
    fn mobile_circle_bodies_stay_circles_and_block_by_their_radius() {
        let path = [p(-300.0, 0.0), p(300.0, 0.0)];
        let product = CircleBody {
            center: p(0.0, 20.0),
            radius: 11.0,
        };
        let facts = evaluate_path(&path, 11.0, &[], &[product], None, 0, 0);
        assert_eq!(facts.clear, Some(false));
        let far = CircleBody {
            center: p(0.0, 30.0),
            radius: 11.0,
        };
        assert_eq!(
            evaluate_path(&path, 11.0, &[], &[far], None, 0, 0).clear,
            Some(true),
            "30 > 11 + 11, tangent excluded"
        );
        let tangent = CircleBody {
            center: p(0.0, 22.0),
            radius: 11.0,
        };
        assert_eq!(
            evaluate_path(&path, 11.0, &[], &[tangent], None, 0, 0).clear,
            Some(false),
            "exact tangency is not clearance"
        );
    }

    #[test]
    fn invalid_paths_and_radii_are_unavailable_not_clear() {
        let rect = [lab_rect()];
        for (path, radius) in [
            (vec![p(0.0, 0.0)], 11.0),
            (vec![p(0.0, 0.0), p(f32::NAN, 1.0)], 11.0),
            (vec![p(0.0, 0.0), p(1.0, 1.0)], 0.0),
            (vec![p(0.0, 0.0), p(1.0, 1.0)], f32::NAN),
            ((0..130).map(|i| p(i as f32, 0.0)).collect(), 11.0),
        ] {
            let facts = evaluate_path(&path, radius, &rect, &[], None, 0, 0);
            assert_eq!(facts.clear, None);
            assert!(facts.unavailable.iter().any(|u| u.contains("invalid")));
        }
    }

    #[test]
    fn provenance_and_the_missing_public_blockers_are_always_stated() {
        let facts = evaluate_path(
            &[p(0.0, 200.0), p(10.0, 200.0)],
            11.0,
            &[lab_rect()],
            &[],
            None,
            0,
            1,
        );
        assert!(
            facts
                .provenance
                .iter()
                .any(|s| s.contains("catalog footprint"))
        );
        assert!(facts.provenance.iter().any(|s| s.contains("union")));
        assert!(
            facts
                .unavailable
                .iter()
                .any(|s| s.contains("public map blockers"))
        );
        let text = serde_json::to_string(&facts).unwrap();
        assert_eq!(
            serde_json::from_str::<PhysicalShapeFacts>(&text).unwrap(),
            facts
        );
        assert_eq!(
            serde_json::to_string(&armlab()).unwrap(),
            "{\"cells_x\":6,\"cells_z\":6}"
        );
        assert!(
            serde_json::from_str::<StaticFootprint>("{\"cells_x\":6,\"cells_z\":6,\"x\":1}")
                .is_err()
        );
    }

    #[test]
    fn exact_tangency_to_a_rectangle_is_not_clearance() {
        // Edge at z = 48; a radius-11 mover on z = 59 is exactly tangent.
        let tangent = [p(-300.0, 59.0), p(300.0, 59.0)];
        assert_eq!(
            evaluate(&tangent, 11.0, &[lab_rect()], &[], 0).clear,
            Some(false)
        );
        let beyond = [p(-300.0, 59.5), p(300.0, 59.5)];
        assert_eq!(
            evaluate(&beyond, 11.0, &[lab_rect()], &[], 0).clear,
            Some(true)
        );
    }

    #[test]
    fn a_deserialized_footprint_outside_the_catalog_range_is_not_valid() {
        let zero: StaticFootprint = serde_json::from_str("{\"cells_x\":0,\"cells_z\":6}").unwrap();
        let huge: StaticFootprint =
            serde_json::from_str("{\"cells_x\":6,\"cells_z\":200}").unwrap();
        assert!(!zero.valid() && !huge.valid());
        assert!(armlab().valid());
    }

    #[test]
    fn many_bodies_are_bounded() {
        let rects: Vec<Rect> = (0..MAX_BODIES + 1).map(|_| lab_rect()).collect();
        let facts = evaluate_path(
            &[p(0.0, 500.0), p(1.0, 500.0)],
            11.0,
            &rects,
            &[],
            None,
            0,
            0,
        );
        assert_eq!(facts.clear, None);
    }
}
