//! Ordinary firing geometry and supported recovery eligibility.
use super::*;

/// Shared unchanged ordinary firing geometry. No route queries or actor work.
#[expect(
    clippy::too_many_arguments,
    reason = "Firing geometry combines observed bodies, range bounds, and retained formation choices"
)]
pub(super) fn firing_geometry(
    u: &OwnUnit,
    f: &Contact,
    axis: (f32, f32),
    range: f32,
    radius: f32,
    front: bool,
    old: Option<Point2>,
    flank: (f32, usize),
) -> Option<(Point2, f32, (Point2, f32))> {
    let distance = u.position.distance(f.position);
    if front && distance >= range * 0.55 && distance <= range * 0.94 {
        return Some((
            old.filter(|p| p.distance(u.position) <= 24.)
                .unwrap_or(u.position),
            0.,
            (f.position, range * 0.98),
        ));
    }
    if range <= 0. {
        return None;
    }
    let (side, ordinal) = flank;
    let angle = if front {
        side * (10. + ordinal as f32 * 12.).min(35.)
    } else {
        side * (35. + ordinal as f32 * 30.).min(110.)
    }
    .to_radians();
    let (sin, cos) = angle.sin_cos();
    let radius = (range * 0.82).max(radius + 24.);
    Some((
        Point2::new(
            f.position.x + (axis.0 * cos - axis.1 * sin) * radius,
            f.position.z + (axis.0 * sin + axis.1 * cos) * radius,
        ),
        range * 0.75,
        (f.position, range * 0.98),
    ))
}
pub(super) fn supported_annulus_recovery(
    unit: UnitId,
    focus: Option<UnitId>,
    snapshot: &ActorSnapshot,
    engagement: &BTreeSet<UnitId>,
    held: &BTreeSet<UnitId>,
    authorized: &BTreeSet<UnitId>,
) -> bool {
    if !engagement.contains(&unit) || held.contains(&unit) || !authorized.contains(&unit) {
        return false;
    }
    let Some(contact) = focus.and_then(|id| {
        snapshot
            .current_contacts()
            .find(|contact| contact.id == id && contact.position_error <= 64.0)
    }) else {
        return false;
    };
    crate::shared_fire_target::eligible_shooters(snapshot, engagement, held, contact.id)
        .into_iter()
        .any(|peer| {
            peer != unit
                && authorized.contains(&peer)
                && snapshot.own(peer).is_some_and(|own| {
                    own.position.distance(contact.position) + contact.position_error
                        <= own.range * 0.98
                })
        })
}

pub(super) fn direction(from: Point2, to: Point2) -> (f32, f32) {
    let d = from.distance(to);
    if d > 0.01 {
        ((to.x - from.x) / d, (to.z - from.z) / d)
    } else {
        (-1.0, 0.0)
    }
}
