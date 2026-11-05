//! Conservative native-f32 interval arithmetic. Branch samples partition
//! control choices; they are never treated as extrema of an interval.
fn control(speed: f32, desired: f32, a: f32, b: f32) -> (f32, f32) {
    let changing = desired.signum() != speed.signum() && desired.abs() > 1e-6 && speed.abs() > 1e-6;
    (
        if changing { 0. } else { desired },
        if !changing && desired.abs() > speed.abs() {
            a
        } else {
            b
        },
    )
}
fn approach(speed: f32, target: f32, step: f32) -> f32 {
    speed + (target - speed).clamp(-step, step)
}
pub(super) fn enclose(lower: f32, upper: f32, desired: f32, a: f32, b: f32) -> Option<(f32, f32)> {
    if [lower, upper, desired, a, b].iter().any(|v| !v.is_finite())
        || lower > upper
        || a < 0.
        || b < 0.
    {
        return None;
    }
    let mut keys = vec![lower, upper];
    for c in [
        -desired.abs(),
        desired.abs(),
        -1e-6,
        0.,
        1e-6,
        desired - a,
        desired + a,
        desired - b,
        desired + b,
        -b,
        b,
    ] {
        for speed in [c.next_down(), c, c.next_up()] {
            if speed.is_finite() && speed >= lower && speed <= upper {
                keys.push(speed);
            }
        }
    }
    keys.sort_by(f32::total_cmp);
    keys.dedup_by(|a, b| *a == *b);
    let mut minimum = f32::INFINITY;
    let mut maximum = f32::NEG_INFINITY;
    for &speed in &keys {
        let (target, step) = control(speed, desired, a, b);
        let value = approach(speed, target, step);
        minimum = minimum.min(value);
        maximum = maximum.max(value);
    }
    for pair in keys.windows(2) {
        let lo = pair[0].next_up();
        let hi = pair[1].next_down();
        if lo > hi {
            continue;
        }
        // All speed-dependent predicates change only at the partition keys.
        let midpoint = ((f64::from(lo) + f64::from(hi)) * 0.5) as f32;
        let (target, step) = control(midpoint, desired, a, b);
        let delta_lo = target - hi;
        let delta_hi = target - lo;
        let (out_lo, out_hi) = if target == 0. && delta_lo >= -step && delta_hi <= step {
            // Native s + (0-s) is exactly zero, including signed zero.
            (0., 0.)
        } else {
            // Subtraction, clamp and addition are monotone IEEE operations.
            // Deliberately lose the dependency between s and target-s. This
            // encloses cancellation roundoff and nonmonotone interiors.
            (
                lo + delta_lo.clamp(-step, step),
                hi + delta_hi.clamp(-step, step),
            )
        };
        minimum = minimum.min(out_lo);
        maximum = maximum.max(out_hi);
    }
    (minimum.is_finite() && maximum.is_finite() && minimum <= maximum).then_some((minimum, maximum))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_epsilon_rate_switch_interiors_are_enclosed() {
        for (lo, hi, d, a, b) in [
            (-6e-7, -1e-7, 5e-7, 1e-8 / 30., 1. / 30.),
            (
                -5.3495444e-7,
                8.6785184e-7,
                -2.3160638e-7,
                61.807693,
                0.008261889,
            ),
        ] {
            let (min, max) = enclose(lo, hi, d, a, b).unwrap();
            for i in 0..=10000 {
                let s = (lo + (hi - lo) * i as f32 / 10000.).clamp(lo, hi);
                let (target, step) = control(s, d, a, b);
                let value = approach(s, target, step);
                assert!(
                    value >= min && value <= max,
                    "{s}: {value} not [{min},{max}]"
                );
            }
        }
    }
}
