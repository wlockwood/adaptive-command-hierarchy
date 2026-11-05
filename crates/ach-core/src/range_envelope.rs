//! Height-aware horizontal reach for a unit's primary mount (ACH-1073 boundary).
//!
//! `ach-core` is simulator-independent, so this is a deliberate, independent
//! copy of MiniBAR's `range_envelope` math (itself modeled on Recoil's
//! `CWeapon::TestRange`, `CCannon::GetStaticRange2D` and the per-type `heightmod`
//! defaults). The parity test in `crates/ach-minibar/tests/range_envelope_parity.rs`
//! compares the two over a dense grid, so the copies cannot drift apart silently.
//!
//! The facts are public catalog facts for the strongest damaging mount, never
//! enemy state. A profile carries them only when that mount uses the
//! height-aware model, so every historical catalog, recording and model is
//! untouched, and an older reader rejects the unknown block instead of ignoring
//! it. The query is pure, finite and deterministic: callers pass the two heights
//! they already know from public terrain and an own or disclosed target.
use serde::{Deserialize, Serialize};

/// Version of the primary-mount block. Bump it for any change to the math.
pub const RANGE_ENVELOPE_VERSION: u32 = 1;
/// Upper bound Recoil clamps `cylinderTargeting` to.
pub const MAX_CYLINDER_TARGETING: f32 = 128.0;
/// Downhill height below which the ballistic bonus applies in full.
const DOWNHILL_SMOOTH_HEIGHT: f32 = 100.0;
/// `sin(pi/4)`; Recoil writes the literal 0.7071067f.
const SPEED_FACTOR: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// What a weapon is aimed at. Recoil treats ground-point fire differently from
/// unit fire when cylinder targeting is configured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Unit,
    Position,
}

/// Resolved height-aware reach facts for one mount. Values are already resolved
/// to Recoil's per-weapon-type defaults by the projection, so the query needs no
/// weapon-type knowledge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryRangeEnvelope {
    /// Must equal [`RANGE_ENVELOPE_VERSION`].
    pub version: u32,
    /// True for a gravity-affected cannon with positive speed and gravity;
    /// false uses the spherical test.
    pub ballistic: bool,
    pub nominal_range: f32,
    /// Height of the firing origin above the ground under the unit: the
    /// catalog firing origin's vertical offset, or the collision mid-height
    /// when none is exported. Add it to the public ground height at the unit's
    /// position to form `source_y`. The target's own aim offset is not
    /// included; callers that only know public ground height use that.
    pub mount_height: f32,
    /// Resolved `heightmod`: multiplies the height difference.
    pub height_mod: f32,
    /// Resolved `cylinderTargeting`, 0 when absent.
    pub cylinder_targeting: f32,
    /// Cannon only; 0 otherwise.
    pub projectile_speed: f32,
    /// Positive downward acceleration, cannon only; 0 otherwise.
    pub projectile_gravity: f32,
    /// Resolved `heightBoostFactor`; a negative value means "derive it".
    pub height_boost_factor: f32,
}

impl PrimaryRangeEnvelope {
    /// Structural validity. A block that fails is rejected by snapshot validation.
    pub fn valid(&self) -> bool {
        self.version == RANGE_ENVELOPE_VERSION
            && [
                self.nominal_range,
                self.mount_height,
                self.height_mod,
                self.cylinder_targeting,
                self.projectile_speed,
                self.projectile_gravity,
            ]
            .into_iter()
            .all(|v| v.is_finite() && v >= 0.0)
            && self.nominal_range > 0.0
            && self.cylinder_targeting <= MAX_CYLINDER_TARGETING
            && self.height_boost_factor.is_finite()
            && (!self.ballistic || (self.projectile_speed > 0.0 && self.projectile_gravity > 0.0))
    }

    fn reach_at(&self, modified_height_difference: f32) -> f32 {
        if self.ballistic {
            let configured = (self.height_boost_factor.is_finite()
                && self.height_boost_factor >= 0.0)
                .then_some(self.height_boost_factor);
            if let Some(envelope) = CannonEnvelope::new(
                self.nominal_range,
                self.projectile_speed,
                self.projectile_gravity,
                configured,
            ) {
                return envelope.reach(modified_height_difference);
            }
        }
        spherical_reach(self.nominal_range, modified_height_difference)
    }

    /// Maximum horizontal distance at which the mount may engage a target whose
    /// aim height is `target_y` from a firing origin at `source_y`. Equal heights
    /// give the flat reach. Non-finite input gives 0.
    pub fn horizontal_reach(&self, source_y: f32, target_y: f32, kind: TargetKind) -> f32 {
        let height_difference = target_y - source_y;
        if !height_difference.is_finite()
            || !self.nominal_range.is_finite()
            || self.nominal_range <= 0.0
        {
            return 0.0;
        }
        let cylinder = self.cylinder_targeting.clamp(0.0, MAX_CYLINDER_TARGETING);
        if kind == TargetKind::Position || cylinder < 0.01 {
            self.reach_at(height_difference * self.height_mod)
        } else if cylinder * self.nominal_range > height_difference.abs() * self.height_mod {
            self.reach_at(0.0)
        } else {
            0.0
        }
    }

    /// True when a target at squared horizontal distance `distance_squared` is
    /// inside the envelope. Equality is inside, matching the historical gate.
    pub fn within_reach(
        &self,
        distance_squared: f32,
        source_y: f32,
        target_y: f32,
        kind: TargetKind,
    ) -> bool {
        let reach = self.horizontal_reach(source_y, target_y, kind);
        distance_squared <= reach * reach
    }
}

/// Resolved Recoil cannon factors for one weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CannonEnvelope {
    /// Scales the physical flat envelope down to the nominal range.
    pub range_boost: f32,
    /// Downhill gain; derived from `range_boost` when not configured.
    pub height_boost: f32,
    speed_2d: f32,
    gravity: f32,
}

impl CannonEnvelope {
    /// `gravity` is a positive downward acceleration. Returns `None` when there
    /// is no finite ballistic envelope (non-finite input, zero speed or gravity).
    pub fn new(
        nominal_range: f32,
        speed: f32,
        gravity: f32,
        configured_height_boost: Option<f32>,
    ) -> Option<Self> {
        if !(nominal_range.is_finite()
            && speed.is_finite()
            && gravity.is_finite()
            && speed > 0.0
            && gravity > 0.0)
        {
            return None;
        }
        let speed_2d = speed * SPEED_FACTOR;
        let flat_maximum = 2.0 * speed_2d * speed_2d / gravity;
        // An underpowered projectile gains no reach it cannot physically attain.
        let range_boost = (nominal_range.max(0.0) / flat_maximum).clamp(0.0, 1.0);
        let height_boost = match configured_height_boost {
            Some(value) if value.is_finite() && value >= 0.0 => value,
            _ if range_boost > 0.0 => (2.0 - range_boost) / range_boost.sqrt(),
            _ => 1.0,
        };
        Some(Self {
            range_boost,
            height_boost,
            speed_2d,
            gravity,
        })
    }

    /// Horizontal reach for a modified height difference (target minus source
    /// times `heightmod`; negative is downhill).
    pub fn reach(&self, modified_height_difference: f32) -> f32 {
        if self.range_boost <= 0.0 || !modified_height_difference.is_finite() {
            return 0.0;
        }
        let mut height = modified_height_difference;
        if height < -DOWNHILL_SMOOTH_HEIGHT {
            height *= self.height_boost;
        } else if height < 0.0 {
            height *= 1.0 + (self.height_boost - 1.0) * -height / DOWNHILL_SMOOTH_HEIGHT;
        }
        let squared_speed = self.speed_2d * self.speed_2d;
        let root = squared_speed - 2.0 * self.gravity * height;
        if root < 0.0 {
            return 0.0;
        }
        let reach = self.range_boost * (squared_speed + self.speed_2d * root.sqrt()) / self.gravity;
        if reach.is_finite() {
            reach.max(0.0)
        } else {
            0.0
        }
    }
}

/// Recoil's default spherical reach: the horizontal leg of a sphere of radius
/// `range` cut at the modified height difference.
pub fn spherical_reach(range: f32, modified_height_difference: f32) -> f32 {
    if !(range.is_finite() && modified_height_difference.is_finite()) {
        return 0.0;
    }
    (range * range - modified_height_difference * modified_height_difference)
        .max(0.0)
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cannon() -> PrimaryRangeEnvelope {
        PrimaryRangeEnvelope {
            version: RANGE_ENVELOPE_VERSION,
            ballistic: true,
            nominal_range: 100.0,
            mount_height: 6.0,
            height_mod: 0.8,
            cylinder_targeting: 0.0,
            projectile_speed: 150.0,
            projectile_gravity: 100.0,
            height_boost_factor: -1.0,
        }
    }

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    #[test]
    fn analytic_fixture_matches_the_recoil_envelope() {
        let envelope = CannonEnvelope::new(100.0, 150.0, 100.0, None).unwrap();
        close(envelope.range_boost, 4.0 / 9.0);
        close(envelope.height_boost, 7.0 / 3.0);
        let block = cannon();
        assert!(block.valid());
        close(block.horizontal_reach(0.0, 40.0, TargetKind::Unit), 82.8295);
        close(block.horizontal_reach(0.0, 0.0, TargetKind::Unit), 100.0);
        close(
            block.horizontal_reach(0.0, -40.0, TargetKind::Unit),
            117.2981,
        );
        assert!(block.within_reach(110.0 * 110.0, 0.0, -40.0, TargetKind::Unit));
        assert!(!block.within_reach(90.0 * 90.0, 0.0, 40.0, TargetKind::Unit));
        assert!(block.within_reach(99.0 * 99.0, 0.0, 0.0, TargetKind::Unit));
        assert!(!block.within_reach(101.0 * 101.0, 0.0, 0.0, TargetKind::Unit));
    }

    #[test]
    fn explicit_height_boost_replaces_the_derived_one() {
        let mut explicit = cannon();
        explicit.height_boost_factor = 1.0;
        assert!(
            explicit.horizontal_reach(0.0, -250.0, TargetKind::Unit)
                < cannon().horizontal_reach(0.0, -250.0, TargetKind::Unit)
        );
    }

    #[test]
    fn spherical_blocks_never_gain_reach_downhill() {
        let beam = PrimaryRangeEnvelope {
            version: RANGE_ENVELOPE_VERSION,
            ballistic: false,
            nominal_range: 200.0,
            mount_height: 6.0,
            height_mod: 1.0,
            cylinder_targeting: 0.0,
            projectile_speed: 0.0,
            projectile_gravity: 0.0,
            height_boost_factor: -1.0,
        };
        assert!(beam.valid());
        close(
            beam.horizontal_reach(0.0, 60.0, TargetKind::Unit),
            beam.horizontal_reach(0.0, -60.0, TargetKind::Unit),
        );
        assert!(beam.horizontal_reach(0.0, -60.0, TargetKind::Unit) <= 200.0 + 1e-4);
    }

    #[test]
    fn cylinder_targeting_applies_to_units_not_positions() {
        let mut block = cannon();
        block.cylinder_targeting = 0.5;
        close(block.horizontal_reach(0.0, -40.0, TargetKind::Unit), 100.0);
        assert_eq!(block.horizontal_reach(0.0, 80.0, TargetKind::Unit), 0.0);
        close(
            block.horizontal_reach(0.0, -40.0, TargetKind::Position),
            117.2981,
        );
    }

    #[test]
    fn invalid_blocks_are_rejected_and_degenerate_input_stays_finite() {
        let mut block = cannon();
        block.version = 2;
        assert!(!block.valid());
        let mut block = cannon();
        block.projectile_gravity = 0.0;
        assert!(
            !block.valid(),
            "a ballistic block needs positive speed and gravity"
        );
        let mut block = cannon();
        block.cylinder_targeting = 500.0;
        assert!(!block.valid());
        let mut block = cannon();
        block.height_mod = f32::NAN;
        assert!(!block.valid());
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(cannon().horizontal_reach(bad, 0.0, TargetKind::Unit), 0.0);
            assert_eq!(cannon().horizontal_reach(0.0, bad, TargetKind::Unit), 0.0);
        }
        assert!(CannonEnvelope::new(100.0, 0.0, 100.0, None).is_none());
        assert!(CannonEnvelope::new(f32::NAN, 150.0, 100.0, None).is_none());
        // An underpowered projectile does not gain impossible reach.
        let mut weak = cannon();
        weak.nominal_range = 1_000.0;
        close(weak.horizontal_reach(0.0, 0.0, TargetKind::Unit), 225.0);
    }
}
