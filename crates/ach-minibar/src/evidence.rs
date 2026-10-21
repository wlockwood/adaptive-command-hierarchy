//! Translation of the engine's side-scoped, event-time LOS observations.
//! Referee events and the LossLedger are never inputs to this channel.
use ach_core::{
    ActorSnapshot, DestructionEvidence, Point2, Tick, UnitId, Visibility, WitnessedDestruction,
};
use minibar::World;
use std::collections::BTreeMap;

/// Only actor-disclosed positions may establish regional membership before a
/// death step. No authoritative lookup fills a missing/radar/stale contact.
pub(crate) struct LegalContactFrame {
    side: u8,
    tick: Tick,
    positions: BTreeMap<UnitId, Point2>,
}
impl LegalContactFrame {
    pub(crate) fn from_snapshot(s: &ActorSnapshot) -> Self {
        Self {
            side: s.side,
            tick: s.tick,
            positions: s
                .current_contacts()
                .filter(|c| {
                    c.visibility == Visibility::LineOfSight
                        && c.position_error == 0.0
                        && c.age_seconds == 0.0
                })
                .map(|c| (c.id, c.position))
                .collect(),
        }
    }
    fn position(&self, side: u8, event_tick: u64, victim: UnitId) -> Option<Point2> {
        (self.side == side && self.tick.0.checked_add(1) == Some(event_tick))
            .then(|| self.positions.get(&victim).copied())
            .flatten()
    }
}

pub(crate) fn destruction_feedback(
    world: &mut World,
    side: u8,
    policy: DestructionEvidence,
    pre_step: Option<&LegalContactFrame>,
) -> Vec<WitnessedDestruction> {
    let observed = world.take_witnessed_destructions(side);
    if policy == DestructionEvidence::Off {
        return Vec::new();
    }
    observed
        .into_iter()
        .filter_map(|event| {
            let (_, definition) = world.catalog.get_by_name(&event.definition)?;
            Some(WitnessedDestruction {
                victim: UnitId(event.victim.to_raw()),
                tick: Tick(event.tick),
                position: Point2::new(event.position.x, event.position.z),
                pre_step_position: pre_step.and_then(|frame| {
                    frame.position(side, event.tick, UnitId(event.victim.to_raw()))
                }),
                role: crate::observation::role(definition),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::Contact;

    #[test]
    fn prior_region_position_requires_exact_previous_tick_los_for_this_side() {
        let mut s = ActorSnapshot::empty(0, Tick(7), Point2::new(100.0, 100.0));
        s.contacts.push(Contact {
            id: UnitId(9),
            position: Point2::new(20.0, 20.0),
            identity: Some("enemy".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        let frame = LegalContactFrame::from_snapshot(&s);
        assert_eq!(
            frame.position(0, 8, UnitId(9)),
            Some(Point2::new(20.0, 20.0))
        );
        for tick in [7, 9] {
            assert!(frame.position(0, tick, UnitId(9)).is_none());
        }
        assert!(frame.position(1, 8, UnitId(9)).is_none());
        assert!(frame.position(0, 8, UnitId(10)).is_none());
        for visibility in [
            Visibility::Radar,
            Visibility::Sonar,
            Visibility::Remembered,
            Visibility::Ghost,
        ] {
            s.contacts[0].visibility = visibility;
            assert!(
                LegalContactFrame::from_snapshot(&s)
                    .position(0, 8, UnitId(9))
                    .is_none()
            );
        }
        s.contacts[0].visibility = Visibility::LineOfSight;
        s.contacts[0].position_error = 1.0;
        assert!(
            LegalContactFrame::from_snapshot(&s)
                .position(0, 8, UnitId(9))
                .is_none()
        );
        s.contacts[0].position_error = 0.0;
        s.contacts[0].age_seconds = 0.1;
        assert!(
            LegalContactFrame::from_snapshot(&s)
                .position(0, 8, UnitId(9))
                .is_none()
        );
    }

    #[test]
    fn translation_keeps_actual_death_and_prior_legal_positions_distinct() {
        let mut config = crate::EpisodeConfig::default();
        config.bots[0].destruction_evidence = DestructionEvidence::Witnessed;
        let mut world = crate::build_world(&config).unwrap();
        let snapshot = crate::observation::actor_snapshot(&world, 0).unwrap();
        let contact = snapshot.current_contacts().next().unwrap().clone();
        let before = LegalContactFrame::from_snapshot(&snapshot);
        let id = minibar::EntityId::from_raw(contact.id.0);
        let death = Point2::new(contact.position.x - 1.0, contact.position.z);
        world.entities.get_mut(id).unwrap().position = minibar::Vec2::new(death.x, death.z);
        world.tick = 1;
        assert!(world.destroy_entity(id));
        let events =
            destruction_feedback(&mut world, 0, DestructionEvidence::Witnessed, Some(&before));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].position, death);
        assert_eq!(events[0].pre_step_position, Some(contact.position));
    }
}
