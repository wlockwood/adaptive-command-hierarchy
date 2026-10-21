//! Collision-free ground forecast from legal own pose and catalog movement facts.
//! Terrain, pathfinding and collision impulses remain outside this local model.
use crate::Point2;

pub(crate) const HORIZON: f32 = 1.25;
pub(crate) const STEP: f32 = 1.0 / 30.0;
pub(crate) const STEPS: usize = 38;
pub(crate) const SAMPLES: usize = STEPS + 1;

#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub(crate) struct GroundMotion {
    pub heading: f32,
    pub velocity: Point2,
    pub acceleration: f32,
    pub braking: f32,
    pub turn_rate_degrees: f32,
    pub reverse_speed: f32,
    pub turn_in_place: bool,
    pub turn_in_place_angle_limit: f32,
}

impl GroundMotion {
    pub fn valid(self, max_speed: f32) -> bool {
        max_speed.is_finite()
            && max_speed >= 0.0
            && self.heading.is_finite()
            && self.velocity.finite()
            && [self.acceleration, self.braking, self.turn_rate_degrees]
                .iter()
                .all(|v| v.is_finite() && *v > 0.0)
            && [self.reverse_speed, self.turn_in_place_angle_limit]
                .iter()
                .all(|v| v.is_finite() && *v >= 0.0)
    }
}

pub(crate) fn forecast(
    start: Point2,
    max_speed: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
) -> Option<[Point2; SAMPLES]> {
    if goal.is_some_and(|p| !p.finite()) {
        return None;
    }
    let mut state = GroundState::new(start, max_speed, motion)?;
    let mut points = [start; SAMPLES];
    for step in 0..STEPS {
        let dt = STEP.min((HORIZON - step as f32 * STEP).max(0.0));
        if !state.advance(max_speed, goal, motion, dt) {
            return None;
        }
        points[step + 1] = state.position;
    }
    Some(points)
}

/// Yield decisions must see the existing lookahead plus their next blind
/// execution interval. Reject a cadence longer than the local model's original
/// window rather than allocating an unbounded or falsely confident forecast.
/// Ordinary travel forecasts retain the original fixed horizon and samples.
pub(crate) fn forecast_reaction(
    start: Point2,
    max_speed: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    reaction_seconds: f32,
) -> Option<Vec<Point2>> {
    if !reaction_seconds.is_finite()
        || !(0.0..=HORIZON).contains(&reaction_seconds)
        || goal.is_some_and(|p| !p.finite())
    {
        return None;
    }
    let mut state = GroundState::new(start, max_speed, motion)?;
    let horizon = HORIZON + reaction_seconds;
    let steps = (horizon / STEP).ceil() as usize;
    let mut points = Vec::with_capacity(steps + 1);
    points.push(start);
    for step in 0..steps {
        let dt = STEP.min((horizon - step as f32 * STEP).max(0.0));
        if !state.advance(max_speed, goal, motion, dt) {
            return None;
        }
        points.push(state.position);
    }
    Some(points)
}

struct GroundState {
    position: Point2,
    heading: f32,
    speed: f32,
}
impl GroundState {
    fn new(start: Point2, max_speed: f32, motion: GroundMotion) -> Option<Self> {
        if !start.finite() || !motion.valid(max_speed) {
            return None;
        }
        let speed = (motion.velocity.x * motion.heading.cos()
            + motion.velocity.z * motion.heading.sin())
        .clamp(-motion.reverse_speed, max_speed);
        Some(Self {
            position: start,
            heading: motion.heading,
            speed,
        })
    }
    fn advance(
        &mut self,
        max_speed: f32,
        goal: Option<Point2>,
        motion: GroundMotion,
        dt: f32,
    ) -> bool {
        let mut position = self.position;
        let mut heading = self.heading;
        let mut speed = self.speed;
        let omega = motion.turn_rate_degrees.to_radians();
        let destination = goal.filter(|p| position.distance(*p) >= 0.5);
        if let Some(destination) = destination {
            let dx = destination.x - position.x;
            let dz = destination.z - position.z;
            let distance = dx.hypot(dz);
            let bearing = dz.atan2(dx);
            let reversing = motion.reverse_speed > 0.0
                && angle_delta(heading, bearing).abs() > std::f32::consts::FRAC_PI_2;
            let desired_heading = bearing + if reversing { std::f32::consts::PI } else { 0.0 };
            let residual = angle_delta(heading, desired_heading);
            heading += residual.clamp(-omega * dt, omega * dt);
            let turning = motion.turn_in_place
                && residual.abs().to_degrees() > motion.turn_in_place_angle_limit;
            let mut desired_speed = if turning {
                0.0
            } else if reversing {
                -motion.reverse_speed
            } else {
                max_speed
            };
            let step_braking = motion.braking * dt;
            let stopping_speed = (step_braking * step_braking
                + 2.0 * motion.braking * (distance - 0.25).max(0.0))
            .sqrt()
                - step_braking;
            let turning_speed = if residual.abs() > 1e-6 {
                distance * omega * 0.5
            } else {
                f32::INFINITY
            };
            desired_speed =
                desired_speed.signum() * desired_speed.abs().min(stopping_speed).min(turning_speed);
            let changing_direction = desired_speed.signum() != speed.signum()
                && desired_speed.abs() > 1e-6
                && speed.abs() > 1e-6;
            let target = if changing_direction {
                0.0
            } else {
                desired_speed
            };
            let rate = if !changing_direction && desired_speed.abs() > speed.abs() {
                motion.acceleration
            } else {
                motion.braking
            };
            speed = approach(speed, target, rate * dt);
        } else {
            speed = approach(speed, 0.0, motion.braking * dt);
        }
        position.x += heading.cos() * speed * dt;
        position.z += heading.sin() * speed * dt;
        if !position.finite() {
            return false;
        }

        self.position = position;
        self.heading = heading;
        self.speed = speed;
        true
    }
}

fn angle_delta(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}
fn approach(value: f32, target: f32, amount: f32) -> f32 {
    value + (target - value).clamp(-amount, amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artillery(heading: f32, velocity: Point2) -> GroundMotion {
        GroundMotion {
            heading,
            velocity,
            acceleration: 24.543,
            braking: 90.0,
            turn_rate_degrees: 64.9,
            reverse_speed: 0.0,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.0,
        }
    }
    #[test]
    fn ninety_degree_order_retains_physical_turn_transient() {
        let path = forecast(
            Point2::new(0.0, 0.0),
            54.0,
            Some(Point2::new(1000.0, 0.0)),
            artillery(std::f32::consts::FRAC_PI_2, Point2::new(0.0, 54.0)),
        )
        .unwrap();
        assert!(
            path[1].x < 0.1 && path[1].z > 1.7,
            "first step {:?}",
            path[1]
        );
        assert!(path[STEPS].z > 25.0 && path[STEPS].x < 60.0);
    }
    #[test]
    fn acceleration_and_cancel_coasting_obey_physical_rates() {
        let start = Point2::new(0.0, 0.0);
        let path = forecast(
            start,
            54.0,
            Some(Point2::new(1000.0, 0.0)),
            artillery(0.0, start),
        )
        .unwrap();
        assert!((path[1].x - 24.543 * STEP * STEP).abs() < 1e-5);
        assert!(path[STEPS].x > 18.0 && path[STEPS].x < 21.0);
        let coast = forecast(start, 54.0, None, artillery(0.0, Point2::new(54.0, 0.0))).unwrap();
        assert!((coast[1].x - 1.7).abs() < 1e-5);
        assert!((coast[STEPS].x - 15.3).abs() < 1e-3);
    }
    #[test]
    fn reversing_keeps_body_orientation_and_accelerates_backwards() {
        let mut motion = artillery(0.0, Point2::new(0.0, 0.0));
        motion.reverse_speed = 20.0;
        let path = forecast(
            Point2::new(0.0, 0.0),
            54.0,
            Some(Point2::new(-1000.0, 0.0)),
            motion,
        )
        .unwrap();
        assert!(path[1].x < 0.0 && path[STEPS].x < -10.0);
        assert!(path.iter().all(|p| p.z.abs() < 1e-4));
    }
    #[test]
    fn turn_in_place_gate_uses_residual_before_turning() {
        let path = forecast(
            Point2::new(0.0, 0.0),
            54.0,
            Some(Point2::new(1000.0, 0.0)),
            artillery(91_f32.to_radians(), Point2::new(0.0, 0.0)),
        )
        .unwrap();
        assert_eq!(path[1], Point2::new(0.0, 0.0));
        assert!(path[2].x > 0.0 && path[2].z > 0.0);
    }
    #[test]
    fn final_goal_brakes_without_teleport_or_short_goal_circle() {
        let path = forecast(
            Point2::new(0.0, 0.0),
            54.0,
            Some(Point2::new(20.0, 0.0)),
            artillery(0.0, Point2::new(54.0, 0.0)),
        )
        .unwrap();
        assert!((path[STEPS].x - 20.0).abs() <= 0.5);
        assert!(
            path.windows(2)
                .all(|p| p[1].x - p[0].x <= 54.0 * STEP + 1e-4)
        );
        assert!(path.iter().all(|p| p.z.abs() < 1e-4));
    }
    #[test]
    fn reaction_window_uses_actual_cadence_and_rejects_unsupported_intervals() {
        let start = Point2::new(0., 0.);
        let goal = Some(Point2::new(1000., 0.));
        let motion = artillery(0., Point2::new(54., 0.));
        let original = forecast(start, 54., goal, motion).unwrap();
        assert_eq!(
            forecast_reaction(start, 54., goal, motion, 0.).unwrap(),
            original
        );
        for frames in [1, 6, 15, 30] {
            let reaction = frames as f32 * STEP;
            let curve = forecast_reaction(start, 54., goal, motion, reaction).unwrap();
            assert_eq!(
                curve.len(),
                ((HORIZON + reaction) / STEP).ceil() as usize + 1
            );
            assert!((curve.last().unwrap().x - 54. * (HORIZON + reaction)).abs() < 0.001);
        }
        for interval in [f32::NAN, f32::INFINITY, -STEP, HORIZON + STEP] {
            assert!(forecast_reaction(start, 54., goal, motion, interval).is_none());
        }
    }
}
