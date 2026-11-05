//! Collision-free ground forecast from legal own pose and catalog movement facts.
//! Terrain, pathfinding and collision impulses remain outside this local model.
use crate::Point2;

pub(crate) const HORIZON: f32 = 1.25;
pub(crate) const STEP: f32 = 1.0 / 30.0;
pub(crate) const STEPS: usize = 38;
pub(crate) const SAMPLES: usize = STEPS + 1;

fn native_approach(value: f32, target: f32, step: f32) -> f32 {
    if value < target {
        (value + step).min(target)
    } else {
        (value - step).max(target)
    }
}
/// Native approach is monotone for every fixed target/rate. Partition every
/// speed-dependent target/rate predicate, including neighboring f32 values at
/// strict epsilon boundaries. This is not the legacy cancellation formula.
pub(crate) fn native_interval(
    lower: f32,
    upper: f32,
    desired: f32,
    acceleration: f32,
    braking: f32,
) -> Option<(f32, f32)> {
    if [lower, upper, desired, acceleration, braking]
        .iter()
        .any(|v| !v.is_finite())
        || lower > upper
        || acceleration < 0.
        || braking < 0.
    {
        return None;
    }
    let mut keys = vec![lower, upper];
    for value in [-desired.abs(), desired.abs(), -1e-6, 0., 1e-6] {
        for speed in [value.next_down(), value, value.next_up()] {
            if speed.is_finite() && speed >= lower && speed <= upper {
                keys.push(speed);
            }
        }
    }
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
    for speed in keys {
        let changing =
            desired.signum() != speed.signum() && desired.abs() > 1e-6 && speed.abs() > 1e-6;
        let target = if changing { 0. } else { desired };
        let step = if !changing && desired.abs() > speed.abs() {
            acceleration
        } else {
            braking
        };
        let value = native_approach(speed, target, step);
        lo = lo.min(value);
        hi = hi.max(value);
    }
    Some((lo, hi))
}

/// Exact native f32 control operations for the opt-in certified recovery.
/// Keep established velocity forecasts unchanged; native Vec2 length uses
/// squared-distance + sqrt, rather than hypot's different rounding.
pub(crate) fn native_first_control(
    start: Point2,
    maximum: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
) -> Option<(f32, f32)> {
    if !start.finite() || !motion.valid(maximum) || goal.is_some_and(|p| !p.finite()) {
        return None;
    }
    let Some(goal) = goal else {
        return Some((0., motion.heading));
    };
    let dx = goal.x - start.x;
    let dz = goal.z - start.z;
    let squared = dx * dx + dz * dz;
    if !squared.is_finite() {
        return None;
    }
    if squared < 0.25 {
        return Some((0., motion.heading));
    }
    let distance = squared.sqrt();
    let bearing = dz.atan2(dx);
    let reversing = motion.reverse_speed > 0.
        && angle_delta(motion.heading, bearing).abs() > std::f32::consts::FRAC_PI_2;
    let desired_heading = bearing + if reversing { std::f32::consts::PI } else { 0. };
    let turn = angle_delta(motion.heading, desired_heading).abs();
    let omega = motion.turn_rate_degrees.to_radians();
    let heading = motion.heading
        + angle_delta(motion.heading, desired_heading).clamp(-omega * STEP, omega * STEP);
    let desired = if motion.turn_in_place && turn.to_degrees() > motion.turn_in_place_angle_limit {
        0.
    } else if reversing {
        -motion.reverse_speed
    } else {
        maximum
    };
    let step_braking = motion.braking * STEP;
    let stopping = (step_braking * step_braking + 2. * motion.braking * (distance - 0.25).max(0.))
        .sqrt()
        - step_braking;
    let turning = if turn > 1e-6 {
        distance * omega * 0.5
    } else {
        f32::INFINITY
    };
    Some((
        desired.signum() * desired.abs().min(stopping).min(turning),
        heading,
    ))
}
pub(crate) fn native_drive_step(
    start: Point2,
    maximum: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    speed: f32,
) -> Option<(Point2, f32, f32)> {
    if !speed.is_finite() || speed < -motion.reverse_speed || speed > maximum {
        return None;
    }
    let (desired, heading) = native_first_control(start, maximum, goal, motion)?;
    let changing = desired.signum() != speed.signum() && desired.abs() > 1e-6 && speed.abs() > 1e-6;
    let target = if changing { 0. } else { desired };
    let rate = if !changing && desired.abs() > speed.abs() {
        motion.acceleration
    } else {
        motion.braking
    };
    let speed = native_approach(speed, target, rate * STEP);
    let position = Point2::new(
        start.x + heading.cos() * speed * STEP,
        start.z + heading.sin() * speed * STEP,
    );
    position.finite().then_some((position, heading, speed))
}

/// Full possible native drive-control branches for one alive ground update.
/// Disabled/powered-off/builder control becomes no command (braking); STUN
/// explicitly sets speed zero in the source kernel. If updater execution is
/// unknown, retain the entire old interval too. No endpoint-extrema shortcut.
pub(crate) fn next_control_interval(
    start: Point2,
    maximum: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    lower: f32,
    upper: f32,
    updater_certified: bool,
) -> Option<(f32, f32)> {
    if !start.finite()
        || !motion.valid(maximum)
        || !lower.is_finite()
        || !upper.is_finite()
        || lower > upper
        || lower < -motion.reverse_speed
        || upper > maximum
    {
        return None;
    }
    let brake = native_interval(
        lower,
        upper,
        0.,
        motion.acceleration * STEP,
        motion.braking * STEP,
    )?;
    let moved = if let Some(goal) = goal {
        let (desired, _) = native_first_control(start, maximum, Some(goal), motion)?;
        native_interval(
            lower,
            upper,
            desired,
            motion.acceleration * STEP,
            motion.braking * STEP,
        )?
    } else {
        brake
    };
    let mut bound = (brake.0.min(moved.0).min(0.), brake.1.max(moved.1).max(0.));
    if !updater_certified {
        bound.0 = bound.0.min(lower);
        bound.1 = bound.1.max(upper);
    }
    Some(bound)
}

/// Current-frame safety envelope: at most one update under the current Move,
/// then a synchronous Cancel and every remaining braking update. Boxes enclose
/// native f32 operations, including interior signed-drive values. No realized
/// displacement or old trajectory is substituted for the current drive bound.
pub(crate) fn stop_envelope(
    start: Point2,
    maximum: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    lower: f32,
    upper: f32,
) -> Option<Vec<(Point2, Point2)>> {
    if !start.finite()
        || !motion.valid(maximum)
        || !lower.is_finite()
        || !upper.is_finite()
        || lower > upper
        || lower < -motion.reverse_speed
        || upper > maximum
        || goal.is_some_and(|p| !p.finite())
    {
        return None;
    }
    let (desired, heading) = match goal {
        Some(goal) => native_first_control(start, maximum, Some(goal), motion)?,
        None => (0., motion.heading),
    };
    let mut boxes = vec![(start, start)];
    let (mut lo, mut hi) = (lower, upper);
    let (mut minimum, mut maximum_position) = (start, start);
    for tick in 0..120 {
        let (next_lo, next_hi) = native_interval(
            lo,
            hi,
            if tick == 0 { desired } else { 0. },
            motion.acceleration * STEP,
            motion.braking * STEP,
        )?;
        let delta =
            |speed: f32| Point2::new(heading.cos() * speed * STEP, heading.sin() * speed * STEP);
        let (a, b) = (delta(next_lo), delta(next_hi));
        minimum = Point2::new(minimum.x + a.x.min(b.x), minimum.z + a.z.min(b.z));
        maximum_position = Point2::new(
            maximum_position.x + a.x.max(b.x),
            maximum_position.z + a.z.max(b.z),
        );
        if !minimum.finite() || !maximum_position.finite() {
            return None;
        }
        boxes.push((minimum, maximum_position));
        if next_lo == 0. && next_hi == 0. {
            return Some(boxes);
        }
        (lo, hi) = (next_lo, next_hi);
    }
    None // Unsupported braking duration never truncates the tail.
}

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
    let state = GroundState::new(start, max_speed, motion)?;
    forecast_state(state, max_speed, goal, motion)
}

/// Native signed drive scalar supplied independently of realized displacement.
/// Existing velocity-based callers retain their original projection semantics.
pub(crate) fn forecast_drive(
    start: Point2,
    max_speed: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    speed: f32,
) -> Option<[Point2; SAMPLES]> {
    if !start.finite()
        || !motion.valid(max_speed)
        || !speed.is_finite()
        || speed < -motion.reverse_speed
        || speed > max_speed
        || goal.is_some_and(|p| !p.finite())
    {
        return None;
    }
    forecast_state(
        GroundState {
            position: start,
            heading: motion.heading,
            speed,
        },
        max_speed,
        goal,
        motion,
    )
}
/// Bounded known-drive startup curve. Uses the identical native-compatible
/// update as the established forecast; no observed displacement becomes speed.
pub(crate) fn forecast_drive_ticks(
    start: Point2,
    max_speed: f32,
    goal: Point2,
    motion: GroundMotion,
    speed: f32,
    ticks: usize,
) -> Option<Vec<Point2>> {
    if !(1..=120).contains(&ticks)
        || !start.finite()
        || !goal.finite()
        || !motion.valid(max_speed)
        || !speed.is_finite()
        || speed < -motion.reverse_speed
        || speed > max_speed
    {
        return None;
    }
    let mut state = GroundState {
        position: start,
        heading: motion.heading,
        speed,
    };
    let mut points = Vec::with_capacity(ticks + 1);
    points.push(start);
    let mut routed_goal = Some(goal);
    for _ in 0..ticks {
        let current = GroundMotion {
            heading: state.heading,
            ..motion
        };
        let (position, heading, speed) =
            native_drive_step(state.position, max_speed, routed_goal, current, state.speed)?;
        state = GroundState {
            position,
            heading,
            speed,
        };
        let dx = goal.x - position.x;
        let dz = goal.z - position.z;
        if dx * dx + dz * dz < 0.25 {
            routed_goal = None;
        }
        points.push(state.position);
    }
    Some(points)
}
#[cfg(test)]
pub(crate) fn test_drive_step(
    start: Point2,
    max_speed: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
    speed: f32,
) -> Option<(Point2, f32, f32)> {
    if !motion.valid(max_speed) || !start.finite() || !speed.is_finite() {
        return None;
    }
    native_drive_step(start, max_speed, goal, motion, speed)
}
/// Desired speed of the first drive update, before any old-speed-dependent
/// acceleration/braking branch. Used to partition a signed drive interval.
pub(crate) fn first_step_control(
    start: Point2,
    max_speed: f32,
    goal: Point2,
    motion: GroundMotion,
) -> Option<(f32, f32)> {
    if !start.finite() || !goal.finite() || !motion.valid(max_speed) {
        return None;
    }
    let mut state = GroundState {
        position: start,
        heading: motion.heading,
        speed: 0.,
    };
    let desired = state.advance_desired(max_speed, Some(goal), motion, STEP)?;
    Some((desired, state.heading))
}
pub(crate) fn first_step_drive(
    start: Point2,
    max_speed: f32,
    goal: Point2,
    motion: GroundMotion,
    speed: f32,
) -> Option<Point2> {
    if !start.finite()
        || !goal.finite()
        || !motion.valid(max_speed)
        || !speed.is_finite()
        || speed < -motion.reverse_speed
        || speed > max_speed
    {
        return None;
    }
    let mut state = GroundState {
        position: start,
        heading: motion.heading,
        speed,
    };
    state.advance_desired(max_speed, Some(goal), motion, STEP)?;
    Some(state.position)
}
fn forecast_state(
    mut state: GroundState,
    max_speed: f32,
    goal: Option<Point2>,
    motion: GroundMotion,
) -> Option<[Point2; SAMPLES]> {
    let start = state.position;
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
        self.advance_desired(max_speed, goal, motion, dt).is_some()
    }
    fn advance_desired(
        &mut self,
        max_speed: f32,
        goal: Option<Point2>,
        motion: GroundMotion,
        dt: f32,
    ) -> Option<f32> {
        let mut position = self.position;
        let mut heading = self.heading;
        let mut speed = self.speed;
        let commanded_speed;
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
            commanded_speed = desired_speed;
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
            commanded_speed = 0.;
            speed = approach(speed, 0.0, motion.braking * dt);
        }
        position.x += heading.cos() * speed * dt;
        position.z += heading.sin() * speed * dt;
        if !position.finite() {
            return None;
        }

        self.position = position;
        self.heading = heading;
        self.speed = speed;
        Some(commanded_speed)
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

    #[test]
    fn move_then_full_cancel_tail_encloses_signed_drive_interiors() {
        let start = Point2::new(1432.2292, 825.13934);
        for heading in [0., -70_f32.to_radians(), 2.5] {
            let mut motion = artillery(heading, Point2::new(0., 0.));
            motion.reverse_speed = 20.;
            let goal = Point2::new(1460., 850.);
            let boxes = stop_envelope(start, 54., Some(goal), motion, -20., 54.).unwrap();
            for i in 0..=4096 {
                let speed = -20. + 74. * i as f32 / 4096.;
                let mut state = GroundState {
                    position: start,
                    heading,
                    speed,
                };
                for (tick, (lo, hi)) in boxes.iter().enumerate().skip(1) {
                    assert!(state.advance(54., (tick == 1).then_some(goal), motion, STEP));
                    assert!(
                        state.position.x >= lo.x
                            && state.position.x <= hi.x
                            && state.position.z >= lo.z
                            && state.position.z <= hi.z,
                        "tick{tick} speed{speed}: {:?} outside {lo:?}..{hi:?}",
                        state.position
                    );
                }
                assert_eq!(state.speed, 0., "the envelope must include the whole stop");
            }
        }
    }
    #[test]
    fn unsupported_braking_duration_is_unknown_instead_of_truncated() {
        let mut motion = artillery(0., Point2::new(0., 0.));
        motion.braking = 0.01;
        assert!(stop_envelope(Point2::new(100., 100.), 54., None, motion, 54., 54.).is_none());
        assert!(stop_envelope(Point2::new(100., 100.), 54., None, motion, f32::NAN, 54.).is_none());
    }
}
