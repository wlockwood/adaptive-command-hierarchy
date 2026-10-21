use crate::{
    ActorSnapshot, Contact, MissionKind, MissionOrder, PermittedDeviation, Point2, UnitId, UnitRole,
};
use std::collections::BTreeSet;

/// Select the CombatPositioner focus from legal current observations without
/// requiring destination-bearing proposals or mutating positioner state.
pub(crate) fn select_focus(
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    engagement: &BTreeSet<UnitId>,
    prior: Option<UnitId>,
) -> Option<UnitId> {
    if !matches!(
        order.kind,
        MissionKind::Raid | MissionKind::Defend | MissionKind::Hold | MissionKind::Delay
    ) || !order.deviations.contains(&PermittedDeviation::Reposition)
        || !order
            .deviations
            .contains(&PermittedDeviation::ChangeFormation)
        || snapshot.tick >= order.deadline.min(order.expires)
    {
        return None;
    }

    let mut members: Vec<_> = snapshot
        .units
        .iter()
        .filter(|unit| {
            engagement.contains(&unit.id)
                && unit.active
                && unit.health > 0.0
                && unit.role == UnitRole::Combat
        })
        .collect();
    if members.is_empty() {
        return None;
    }
    let mut xs: Vec<_> = members.iter().map(|unit| unit.position.x).collect();
    let mut zs: Vec<_> = members.iter().map(|unit| unit.position.z).collect();
    xs.sort_by(f32::total_cmp);
    zs.sort_by(f32::total_cmp);
    let center = Point2::new(xs[xs.len() / 2], zs[zs.len() / 2]);
    let longest = members
        .iter()
        .map(|unit| unit.range)
        .fold(0.0_f32, f32::max);
    members.retain(|unit| unit.position.distance(center) <= longest.max(320.0));
    if members.is_empty() {
        return None;
    }

    let eligible = |contact: &&Contact| {
        contact.position_error <= 64.0
            && order.region.contains(contact.position)
            && snapshot
                .profile_for_contact(contact)
                .is_some_and(|profile| {
                    profile.role == UnitRole::Combat
                        && profile.range.is_finite()
                        && profile.range > 0.0
                        && profile.damage.is_finite()
                        && profile.damage > 0.0
                })
    };
    let exchanging = |contact: &&Contact| {
        let target_range = snapshot
            .profile_for_contact(contact)
            .map_or(0.0, |profile| profile.range);
        members.iter().any(|unit| {
            unit.position.distance(contact.position) <= unit.range.max(target_range) + 48.0
        })
    };
    let current_contact = |id| snapshot.current_contacts().find(|contact| contact.id == id);

    prior
        .and_then(current_contact)
        .filter(|contact| eligible(contact) && exchanging(contact))
        .or_else(|| {
            snapshot
                .current_contacts()
                .filter(eligible)
                .filter(exchanging)
                .min_by(|a, b| {
                    a.position
                        .distance(center)
                        .total_cmp(&b.position.distance(center))
                        .then_with(|| a.id.cmp(&b.id))
                })
        })
        .or_else(|| {
            order.target.and_then(|id| {
                snapshot.current_contacts().find(|contact| {
                    contact.id == id
                        && contact.position_error <= 64.0
                        && order.region.contains(contact.position)
                        && exchanging(contact)
                })
            })
        })
        .map(|contact| contact.id)
}

/// Return eligible current own shooters for a selected focus. Authority is
/// deliberately checked by the runtime caller, which owns the roster.
pub(crate) fn eligible_shooters(
    snapshot: &ActorSnapshot,
    engagement: &BTreeSet<UnitId>,
    approach_held: &BTreeSet<UnitId>,
    focus: UnitId,
) -> BTreeSet<UnitId> {
    let Some(contact) = snapshot
        .current_contacts()
        .find(|contact| contact.id == focus && contact.position_error <= 64.0)
    else {
        return BTreeSet::new();
    };

    snapshot
        .units
        .iter()
        .filter(|unit| {
            engagement.contains(&unit.id)
                && !approach_held.contains(&unit.id)
                && unit.active
                && unit.health > 0.0
                && unit.role == UnitRole::Combat
                && unit.range.is_finite()
                && unit.range > 0.0
                && unit.position.distance(contact.position) + contact.position_error <= unit.range
                && snapshot
                    .profiles
                    .get(&unit.definition)
                    .is_some_and(|profile| {
                        profile.role == UnitRole::Combat
                            && profile.range.is_finite()
                            && profile.range > 0.0
                            && profile.damage.is_finite()
                            && profile.damage > 0.0
                            && !profile.combat.front_limited
                    })
        })
        .map(|unit| unit.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CombatProfile, Doctrine, MissionId, OwnUnit, Region, ResourceAmount, Tick, UnitProfile,
        Visibility,
    };

    fn order() -> MissionOrder {
        let region = Region {
            center: Point2::new(500.0, 500.0),
            radius: 500.0,
        };
        let mut order = MissionOrder::new(
            MissionId(7),
            1,
            MissionKind::Raid,
            Tick(0),
            Tick(100),
            region,
        );
        order.deadline = Tick(90);
        order.expires = Tick(100);
        order.intent = Doctrine::Raid;
        order.deviations = vec![
            PermittedDeviation::Reposition,
            PermittedDeviation::ChangeFormation,
        ];
        order
    }

    fn own(id: u64, position: Point2, range: f32) -> OwnUnit {
        OwnUnit {
            id: UnitId(id),
            definition: "friendly".into(),
            position,
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range,
            speed: 10.0,
        }
    }

    fn profile(role: UnitRole, range: f32, damage: f32, front_limited: bool) -> UnitProfile {
        UnitProfile {
            name: "test".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 10.0,
            range,
            damage,
            role,
            build_options: vec![],
            combat: CombatProfile {
                front_limited,
                ..CombatProfile::default()
            },
        }
    }

    fn snapshot(tick: u64) -> ActorSnapshot {
        let mut snapshot = ActorSnapshot::empty(0, Tick(tick), Point2::new(1000.0, 1000.0));
        snapshot.profiles.insert(
            "friendly".into(),
            profile(UnitRole::Combat, 300.0, 10.0, false),
        );
        snapshot.profiles.insert(
            "enemy".into(),
            profile(UnitRole::Combat, 180.0, 10.0, false),
        );
        snapshot
    }

    fn contact(
        id: u64,
        position: Point2,
        identity: Option<&str>,
        visibility: Visibility,
        error: f32,
    ) -> Contact {
        Contact {
            id: UnitId(id),
            position,
            identity: identity.map(str::to_owned),
            health_fraction: Some(1.0),
            visibility,
            age_seconds: 0.0,
            position_error: error,
        }
    }

    #[test]
    fn selects_current_identified_focus_but_drops_it_on_loss_and_reacquires() {
        let order = order();
        let engagement = BTreeSet::from([UnitId(1)]);
        let mut snapshot = snapshot(10);
        snapshot
            .units
            .push(own(1, Point2::new(300.0, 500.0), 300.0));
        snapshot.contacts.push(contact(
            50,
            Point2::new(420.0, 500.0),
            Some("enemy"),
            Visibility::LineOfSight,
            0.0,
        ));
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, None),
            Some(UnitId(50))
        );

        snapshot.contacts[0].visibility = Visibility::Ghost;
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, Some(UnitId(50))),
            None
        );
        snapshot.contacts[0].visibility = Visibility::Radar;
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, Some(UnitId(50))),
            Some(UnitId(50))
        );
    }

    #[test]
    fn stationary_mixed_cohort_uses_stable_prior_focus_and_unit_id_ties() {
        let order = order();
        let engagement = BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]);
        let mut snapshot = snapshot(10);
        snapshot.units.extend([
            own(1, Point2::new(300.0, 500.0), 220.0),
            own(2, Point2::new(500.0, 500.0), 220.0),
            own(3, Point2::new(900.0, 900.0), 220.0),
        ]);
        snapshot.contacts.extend([
            contact(
                40,
                Point2::new(390.0, 500.0),
                Some("enemy"),
                Visibility::Radar,
                0.0,
            ),
            contact(
                30,
                Point2::new(410.0, 500.0),
                Some("enemy"),
                Visibility::Sonar,
                0.0,
            ),
        ]);

        assert_eq!(
            select_focus(&order, &snapshot, &engagement, None),
            Some(UnitId(30))
        );
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, Some(UnitId(40))),
            Some(UnitId(40)),
            "a still-valid prior focus remains stable"
        );
        snapshot.contacts[0].position = Point2::new(400.0, 500.0);
        snapshot.contacts[1].position = Point2::new(400.0, 500.0);
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, None),
            Some(UnitId(30)),
            "equal-distance contacts use UnitId as the deterministic tie-break"
        );
    }

    #[test]
    fn uses_current_unidentified_order_target_fallback_without_hidden_leakage() {
        let mut order = order();
        order.target = Some(UnitId(77));
        let engagement = BTreeSet::from([UnitId(1)]);
        let mut snapshot = snapshot(10);
        snapshot
            .units
            .push(own(1, Point2::new(300.0, 500.0), 300.0));
        snapshot.contacts.push(contact(
            77,
            Point2::new(550.0, 500.0),
            None,
            Visibility::Radar,
            16.0,
        ));
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, None),
            Some(UnitId(77)),
            "the legal observed mission target can be the fallback without an identity profile"
        );

        snapshot.contacts[0].visibility = Visibility::Remembered;
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
    }

    #[test]
    fn rejects_targets_outside_contact_error_region_exchange_or_time_limits() {
        let mut order = order();
        let engagement = BTreeSet::from([UnitId(1)]);
        let mut snapshot = snapshot(10);
        snapshot
            .units
            .push(own(1, Point2::new(300.0, 500.0), 100.0));
        snapshot.contacts.push(contact(
            50,
            Point2::new(550.0, 500.0),
            Some("enemy"),
            Visibility::LineOfSight,
            0.0,
        ));
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);

        snapshot.units[0].range = 300.0;
        snapshot.contacts[0].position_error = 64.01;
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
        snapshot.contacts[0].position_error = 0.0;
        snapshot.contacts[0].position.x = 1000.0;
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);

        snapshot.contacts[0].position = Point2::new(450.0, 500.0);
        snapshot.tick = order.deadline;
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
        snapshot.tick = Tick(10);
        order.expires = Tick(10);
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
    }

    #[test]
    fn requires_allowed_mission_kind_and_both_positioning_deviations() {
        let mut order = order();
        let engagement = BTreeSet::from([UnitId(1)]);
        let mut snapshot = snapshot(10);
        snapshot
            .units
            .push(own(1, Point2::new(300.0, 500.0), 300.0));
        snapshot.contacts.push(contact(
            50,
            Point2::new(420.0, 500.0),
            Some("enemy"),
            Visibility::LineOfSight,
            0.0,
        ));
        assert_eq!(
            select_focus(&order, &snapshot, &engagement, None),
            Some(UnitId(50))
        );

        order.kind = MissionKind::Withdraw;
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
        order.kind = MissionKind::Raid;
        order
            .deviations
            .retain(|deviation| *deviation != PermittedDeviation::Reposition);
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
        order.deviations.push(PermittedDeviation::Reposition);
        order
            .deviations
            .retain(|deviation| *deviation != PermittedDeviation::ChangeFormation);
        assert_eq!(select_focus(&order, &snapshot, &engagement, None), None);
    }

    #[test]
    fn shooter_eligibility_is_per_unit_range_profile_and_pacer_only() {
        let mut snapshot = snapshot(10);
        snapshot.units.extend([
            own(1, Point2::new(300.0, 500.0), 200.0),
            own(2, Point2::new(300.0, 500.0), 80.0),
            own(3, Point2::new(300.0, 500.0), 200.0),
            own(4, Point2::new(300.0, 500.0), 200.0),
            own(5, Point2::new(300.0, 500.0), 200.0),
            own(6, Point2::new(300.0, 500.0), 200.0),
            own(7, Point2::new(300.0, 500.0), 200.0),
            own(8, Point2::new(300.0, 500.0), 200.0),
        ]);
        snapshot.units[2].definition = "front".into();
        snapshot.units[3].definition = "missing".into();
        snapshot.units[4].active = false;
        snapshot.units[5].role = UnitRole::Factory;
        snapshot
            .profiles
            .insert("front".into(), profile(UnitRole::Combat, 200.0, 10.0, true));
        snapshot.contacts.push(contact(
            50,
            Point2::new(450.0, 500.0),
            Some("enemy"),
            Visibility::LineOfSight,
            20.0,
        ));
        let engagement: BTreeSet<_> = (1..=7).map(UnitId).collect();
        let approach_held = BTreeSet::from([UnitId(1)]);
        assert_eq!(
            eligible_shooters(&snapshot, &engagement, &approach_held, UnitId(50)),
            BTreeSet::from([UnitId(7)]),
            "other in-range members are filtered by distance, front limitation, profile, activity and role"
        );

        snapshot.contacts[0].position_error = 64.01;
        assert!(eligible_shooters(&snapshot, &engagement, &BTreeSet::new(), UnitId(50)).is_empty());
        snapshot.contacts[0].visibility = Visibility::Ghost;
        assert!(eligible_shooters(&snapshot, &engagement, &BTreeSet::new(), UnitId(50)).is_empty());
    }
}
