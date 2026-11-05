//! Collision-free native ground motion. Drive uncertainty is separate from
//! realized displacement: a blocked mover may retain nonzero internal speed.
use crate::ground_forecast::{self, GroundMotion};
use crate::team::reserve_delivery_types::{DeliveryError, DeliveryReason};
use crate::{ActorSnapshot, Point2, UnitId};

fn unknown() -> DeliveryError {
    DeliveryError(DeliveryReason::MovementFactsUnknown)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiny_desired_speed_rate_switch_interior_is_included() {
        let m = Motion {
            from: Point2::new(0., 0.),
            maximum_speed: 5e-7,
            lower: -6e-7,
            upper: -1e-7,
            facts: GroundMotion {
                heading: 0.,
                velocity: Point2::new(0., 0.),
                acceleration: 1e-8,
                braking: 1.,
                turn_rate_degrees: 360.,
                reverse_speed: 1.,
                turn_in_place: true,
                turn_in_place_angle_limit: 90.,
            },
        };
        let goal = Point2::new(1., 0.);
        let (a, b) = m.next_bounds(goal).unwrap();
        let interior = m.forecast(goal, -4.99e-7).unwrap()[1];
        assert!(
            interior.x >= a.x.min(b.x) && interior.x <= a.x.max(b.x),
            "interior {interior:?} outside endpoint segment {a:?}..{b:?}"
        );
    }
}

pub(super) struct Motion {
    pub from: Point2,
    pub maximum_speed: f32,
    pub lower: f32,
    pub upper: f32,
    pub facts: GroundMotion,
}
impl Motion {
    pub fn from_snapshot(s: &ActorSnapshot, id: UnitId) -> Result<Self, DeliveryError> {
        let own = s.own(id).ok_or_else(unknown)?;
        let profile = &s.profiles.get(&own.definition).ok_or_else(unknown)?.combat;
        let pose = s.own_kinematics.get(&id).ok_or_else(unknown)?;
        let bounds = s.own_ground_motion.get(&id).and_then(|m| m.drive_speed);
        let (lower, upper) = bounds
            .map(|b| (b.lower, b.upper))
            .unwrap_or((-profile.reverse_speed, own.speed));
        let facts = GroundMotion {
            heading: pose.heading,
            velocity: Point2::new(0., 0.),
            acceleration: profile.acceleration,
            braking: profile.braking,
            turn_rate_degrees: profile.turn_rate_degrees,
            reverse_speed: profile.reverse_speed,
            turn_in_place: profile.turn_in_place,
            turn_in_place_angle_limit: profile.turn_in_place_angle_limit,
        };
        if !profile.ground_movement
            || !facts.valid(own.speed)
            || !lower.is_finite()
            || !upper.is_finite()
            || lower > upper
            || lower < -profile.reverse_speed
            || upper > own.speed
        {
            return Err(unknown());
        }
        Ok(Self {
            from: own.position,
            maximum_speed: own.speed,
            lower,
            upper,
            facts,
        })
    }
    fn forecast(
        &self,
        goal: Point2,
        speed: f32,
    ) -> Result<[Point2; ground_forecast::SAMPLES], DeliveryError> {
        // This certificate retains 38 COMPLETE native updates (1.2667 s).
        // Legacy forecast callers keep their historical partial final sample.
        ground_forecast::forecast_drive_ticks(
            self.from,
            self.maximum_speed,
            goal,
            self.facts,
            speed,
            ground_forecast::STEPS,
        )
        .and_then(|points| points.try_into().ok())
        .ok_or_else(unknown)
    }
    /// Coordinate box for ONE collision-free, alive native Move update.
    /// Exact source control predicates partition the signed speed interval;
    /// branchwise native approach is monotone within each partition.
    pub fn next_bounds(&self, goal: Point2) -> Result<(Point2, Point2), DeliveryError> {
        if self.lower == self.upper {
            let (point, _, _) = ground_forecast::native_drive_step(
                self.from,
                self.maximum_speed,
                Some(goal),
                self.facts,
                self.lower,
            )
            .ok_or_else(unknown)?;
            return Ok((point, point));
        }
        let (desired, heading) = ground_forecast::native_first_control(
            self.from,
            self.maximum_speed,
            Some(goal),
            self.facts,
        )
        .ok_or_else(unknown)?;
        let (lo, hi) = ground_forecast::native_interval(
            self.lower,
            self.upper,
            desired,
            self.facts.acceleration * ground_forecast::STEP,
            self.facts.braking * ground_forecast::STEP,
        )
        .ok_or_else(unknown)?;
        let position = |speed: f32| {
            Point2::new(
                self.from.x + heading.cos() * speed * ground_forecast::STEP,
                self.from.z + heading.sin() * speed * ground_forecast::STEP,
            )
        };
        let low = position(lo);
        let high = position(hi);
        if !low.finite() || !high.finite() {
            return Err(unknown());
        }
        Ok((
            Point2::new(low.x.min(high.x), low.z.min(high.z)),
            Point2::new(low.x.max(high.x), low.z.max(high.z)),
        ))
    }
    /// Known-drive startup curve under the same direct Move, native final-goal
    /// pop and collision-free alive ground updater. It certifies these local
    /// control assumptions, not later status changes, collisions or commands.
    /// Unknown drive never becomes observed zero here.
    pub fn known_curve(
        &self,
        goal: Point2,
    ) -> Result<Option<[Point2; ground_forecast::SAMPLES]>, DeliveryError> {
        if self.lower == self.upper {
            self.forecast(goal, self.lower).map(Some)
        } else {
            Ok(None)
        }
    }
}
