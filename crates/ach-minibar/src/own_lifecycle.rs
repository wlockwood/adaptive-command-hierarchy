//! Translation of the engine's native own-unit removal events (ACH-1222).
//!
//! The engine states only `EntityDestroyed { entity }` (no side, no cause) and `Reclaimed { entity, side }`. An
//! `EntityDestroyed` does not say who owned the unit and the entity is already gone from the world when it is read,
//! so ownership is taken from the caller's own legal pre-step roster, never from the world. A removal of an id that
//! was not in that roster, a gap in ticks, or no event at all certifies nothing. Referee state, the loss ledger and
//! enemy rosters are never consulted.
use ach_core::{ActorSnapshot, OwnLifecycleEvent, OwnLifecycleKind, Tick, UnitId};
use minibar::{World, world::WorldEvent};
use std::collections::BTreeSet;

/// The own roster the observing side legally knew at the START of a native step: every own unit with positive
/// health, including units that are still under construction (a live inactive product is own).
pub(crate) struct OwnRosterFrame {
    side: u8,
    tick: Tick,
    ids: BTreeSet<UnitId>,
}
impl OwnRosterFrame {
    pub(crate) fn from_snapshot(s: &ActorSnapshot) -> Self {
        Self {
            side: s.side,
            tick: s.tick,
            ids: s
                .units
                .iter()
                .filter(|u| u.health > 0.0)
                .map(|u| u.id)
                .collect(),
        }
    }
}

/// Own lifecycle events produced by the native step that just ran. `world.tick` is the engine tick after the step;
/// the frame must be the snapshot of exactly the previous tick for this side, otherwise nothing is certified.
pub(crate) fn own_lifecycle_feedback(
    frame: Option<&OwnRosterFrame>,
    world: &World,
    side: u8,
) -> Vec<OwnLifecycleEvent> {
    let Some(frame) = frame else {
        return Vec::new();
    };
    if frame.side != side || frame.tick.0.checked_add(1) != Some(world.tick) {
        return Vec::new();
    }
    world
        .events
        .iter()
        .filter_map(|event| {
            let (entity, kind) = match event {
                WorldEvent::EntityDestroyed { entity } => (*entity, OwnLifecycleKind::Destroyed),
                WorldEvent::Reclaimed { entity, .. } => (*entity, OwnLifecycleKind::Reclaimed),
                _ => return None,
            };
            let unit = UnitId(entity.to_raw());
            frame.ids.contains(&unit).then_some(OwnLifecycleEvent {
                unit,
                side,
                tick: Tick(world.tick),
                kind,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_with_roster() -> (World, ActorSnapshot, minibar::EntityId) {
        let config = crate::EpisodeConfig::default();
        let mut world = crate::build_world(&config).unwrap();
        // One native step so a previous-tick frame exists and `world.events` is the step's own.
        world.step();
        let snapshot = crate::observation::actor_snapshot(&world, 0).unwrap();
        let victim = snapshot.units.first().expect("an own unit").id;
        (world, snapshot, minibar::EntityId::from_raw(victim.0))
    }

    /// The frame is the pre-step snapshot; the destruction happens in the step that follows.
    fn destroy_in_next_step(world: &mut World, victim: minibar::EntityId) -> (OwnRosterFrame, u64) {
        let frame =
            OwnRosterFrame::from_snapshot(&crate::observation::actor_snapshot(world, 0).unwrap());
        let before = world.tick;
        world.step();
        assert_eq!(world.tick, before + 1);
        assert!(world.destroy_entity(victim));
        (frame, world.tick)
    }

    #[test]
    fn an_explicit_native_destruction_of_an_own_roster_unit_is_certified_with_the_event_tick() {
        let (mut world, _, victim) = world_with_roster();
        let (frame, tick) = destroy_in_next_step(&mut world, victim);
        let events = own_lifecycle_feedback(Some(&frame), &world, 0);
        assert_eq!(
            events,
            vec![OwnLifecycleEvent {
                unit: UnitId(victim.to_raw()),
                side: 0,
                tick: Tick(tick),
                kind: OwnLifecycleKind::Destroyed,
            }]
        );
    }

    #[test]
    fn wrong_side_missing_or_gapped_frames_certify_nothing() {
        let (mut world, _, victim) = world_with_roster();
        let (frame, _) = destroy_in_next_step(&mut world, victim);
        // The other side's host never certifies this side's unit.
        assert!(own_lifecycle_feedback(Some(&frame), &world, 1).is_empty());
        // No frame at all.
        assert!(own_lifecycle_feedback(None, &world, 0).is_empty());
        // A frame that is not exactly the previous tick (a delayed or missing poll).
        let stale = OwnRosterFrame {
            side: 0,
            tick: Tick(world.tick.saturating_sub(2)),
            ids: frame.ids.clone(),
        };
        assert!(own_lifecycle_feedback(Some(&stale), &world, 0).is_empty());
        let future = OwnRosterFrame {
            side: 0,
            tick: Tick(world.tick),
            ids: frame.ids.clone(),
        };
        assert!(own_lifecycle_feedback(Some(&future), &world, 0).is_empty());
    }

    #[test]
    fn a_destroyed_unit_outside_the_own_roster_is_never_reported_as_own() {
        let (mut world, snapshot, victim) = world_with_roster();
        let (frame, _) = destroy_in_next_step(&mut world, victim);
        // Remove the victim from the roster the host knew: the engine event alone certifies nothing.
        let mut without = OwnRosterFrame {
            side: frame.side,
            tick: frame.tick,
            ids: frame.ids.clone(),
        };
        without.ids.remove(&UnitId(victim.to_raw()));
        assert!(own_lifecycle_feedback(Some(&without), &world, 0).is_empty());
        // An enemy unit destroyed in the same step is not in the own roster either.
        let enemy_view = crate::observation::actor_snapshot(&world, 1).unwrap();
        let enemy = enemy_view.units.first().expect("an enemy-side unit").id;
        assert!(!snapshot.units.iter().any(|u| u.id == enemy));
        let enemy_id = minibar::EntityId::from_raw(enemy.0);
        assert!(world.destroy_entity(enemy_id));
        let events = own_lifecycle_feedback(Some(&frame), &world, 0);
        assert!(events.iter().all(|e| e.unit != enemy));
    }

    #[test]
    fn absence_without_a_native_event_is_not_a_loss() {
        let (mut world, _, _) = world_with_roster();
        let frame =
            OwnRosterFrame::from_snapshot(&crate::observation::actor_snapshot(&world, 0).unwrap());
        world.step();
        // No destruction happened: even a snapshot that omits a unit would produce no event here.
        assert!(own_lifecycle_feedback(Some(&frame), &world, 0).is_empty());
    }

    #[test]
    fn a_new_generation_of_a_reused_index_is_a_different_unit() {
        let (mut world, snapshot, victim) = world_with_roster();
        let (frame, _) = destroy_in_next_step(&mut world, victim);
        let raw = victim.to_raw();
        // Same low bits, different generation: not in the roster, so never certified.
        let reused = UnitId(raw ^ (1_u64 << 40));
        assert!(!frame.ids.contains(&reused));
        assert!(snapshot.units.iter().all(|u| u.id != reused));
        let events = own_lifecycle_feedback(Some(&frame), &world, 0);
        assert!(events.iter().all(|e| e.unit != reused));
    }

    #[test]
    fn a_live_inactive_product_is_part_of_the_own_roster() {
        let mut snapshot = crate::observation::actor_snapshot(
            &crate::build_world(&crate::EpisodeConfig::default()).unwrap(),
            0,
        )
        .unwrap();
        let id = snapshot.units[0].id;
        snapshot.units[0].active = false;
        assert!(OwnRosterFrame::from_snapshot(&snapshot).ids.contains(&id));
        snapshot.units[0].health = 0.0;
        assert!(!OwnRosterFrame::from_snapshot(&snapshot).ids.contains(&id));
    }

    fn spawn(world: &mut World, side: u8, x: f32) -> minibar::EntityId {
        let definition = world.catalog.id("fixture-ranger").unwrap();
        world
            .spawn_active(
                side,
                definition,
                minibar::Vec2::new(x, 200.0),
                minibar::placement::BuildFacing::East,
            )
            .unwrap()
    }

    #[test]
    fn the_legacy_host_certifies_its_own_roster_only_and_keeps_events_across_delayed_polls() {
        let mut world = crate::fixtures::test_world();
        let own = spawn(&mut world, 0, 200.0);
        let enemy = spawn(&mut world, 1, 600.0);
        let mut host = crate::MiniBarStrategy::new(
            ach_core::HierarchyBot::new(ach_core::BotConfig::default()).unwrap(),
        );
        host.supply_snapshot(crate::observation::actor_snapshot(&world, 0).unwrap());
        world.step();
        assert!(world.destroy_entity(own));
        assert!(world.destroy_entity(enemy));
        let events = host.own_lifecycle_feedback(&world, 0);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].unit, UnitId(own.to_raw()));
        assert_eq!(events[0].kind, OwnLifecycleKind::Destroyed);
        // The enemy host never sees the other side's loss as its own.
        assert!(host.own_lifecycle_feedback(&world, 1).is_empty());
        // Delayed poll: the fact survives a later feedback delivery that carries nothing new.
        host.supply_feedback(ach_core::AdapterFeedback {
            own_lifecycle: events.clone(),
            ..Default::default()
        });
        host.supply_feedback(ach_core::AdapterFeedback::default());
        assert_eq!(host.feedback.own_lifecycle, events);
    }

    #[test]
    fn pending_own_lifecycle_events_stay_bounded_and_an_invalid_snapshot_clears_the_roster() {
        let mut host = crate::MiniBarStrategy::new(
            ach_core::HierarchyBot::new(ach_core::BotConfig::default()).unwrap(),
        );
        for unit in 1..=1040_u64 {
            host.supply_feedback(ach_core::AdapterFeedback {
                own_lifecycle: vec![OwnLifecycleEvent {
                    unit: UnitId(unit),
                    side: 0,
                    tick: Tick(unit),
                    kind: OwnLifecycleKind::Destroyed,
                }],
                ..Default::default()
            });
        }
        host.supply_feedback(ach_core::AdapterFeedback::default());
        assert_eq!(host.feedback.own_lifecycle.len(), 1024);
        assert_eq!(
            host.feedback.own_lifecycle.first().unwrap().unit,
            UnitId(17)
        );
        // A snapshot that fails validation must not become the legal pre-step roster.
        let mut world = crate::fixtures::test_world();
        spawn(&mut world, 0, 200.0);
        host.supply_snapshot(crate::observation::actor_snapshot(&world, 0).unwrap());
        assert!(host.own_roster.is_some());
        let mut invalid = crate::observation::actor_snapshot(&world, 0).unwrap();
        invalid.schema_version = 99;
        host.supply_snapshot(invalid);
        assert!(host.own_roster.is_none());
    }

    #[test]
    fn a_native_reclaim_is_reported_as_a_reclaim_never_a_destruction() {
        let (mut world, _, victim) = world_with_roster();
        let frame =
            OwnRosterFrame::from_snapshot(&crate::observation::actor_snapshot(&world, 0).unwrap());
        world.step();
        // `world.events` is public engine output; inject the engine's own reclaim event for an own roster id.
        world.events.push(minibar::world::WorldEvent::Reclaimed {
            entity: victim,
            side: 0,
        });
        let events = own_lifecycle_feedback(Some(&frame), &world, 0);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0].kind, OwnLifecycleKind::Reclaimed);
        assert_eq!(events[0].unit, UnitId(victim.to_raw()));
    }
}
