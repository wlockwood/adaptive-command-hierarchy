use ach_minibar::*;
#[test]
fn own_sight_supplement_uses_effective_native_ranges_including_catalog_overrides() {
    use minibar::{BuildFacing, ObservationPolicy, Vec2, World, WorldCatalog, WorldConfig};
    let mut explicit = fixtures::synthetic_unit("explicit-sight", 700.0);
    explicit.strategic.sight_distance = Some(123.0);
    let mut fallback = fixtures::synthetic_unit("fallback-sight", 700.0);
    fallback.strategic.sight_distance = None;
    let catalog = std::sync::Arc::new(WorldCatalog::new(vec![explicit, fallback]).unwrap());
    let mut w = World::new(
        fixtures::flat_map(1024.0, 512.0),
        catalog.clone(),
        WorldConfig {
            observation_policy: ObservationPolicy::Filtered {
                line_of_sight_range: 321.0,
                radar_range: 0.0,
                radar_position_resolution: 0.0,
                remember_last_seen: false,
            },
            ..Default::default()
        },
    )
    .unwrap();
    let explicit_id = w
        .spawn_active(
            0,
            catalog.id("explicit-sight").unwrap(),
            Vec2::new(100.0, 100.0),
            BuildFacing::South,
        )
        .unwrap();
    let fallback_id = w
        .spawn_active(
            0,
            catalog.id("fallback-sight").unwrap(),
            Vec2::new(150.0, 100.0),
            BuildFacing::South,
        )
        .unwrap();
    let s = actor_snapshot(&w, 0).unwrap();
    assert_eq!(
        s.own_sight_ranges[&ach_core::UnitId(explicit_id.to_raw())],
        123.0
    );
    assert_eq!(
        s.own_sight_ranges[&ach_core::UnitId(fallback_id.to_raw())],
        321.0
    );
    assert_eq!(s.own_sight_ranges.len(), s.units.len());
    for u in &s.units {
        let id = minibar::EntityId::from_raw(u.id.0);
        let native = w.entities.get(id).unwrap();
        assert_eq!(
            s.own_sight_ranges[&u.id],
            w.entity_sensor_ranges(id, native).0
        );
    }
}
#[test]
fn radar_identity_and_health_are_not_filled_from_catalog() {
    let mut c = EpisodeConfig::default();
    c.sensors[0] = SensorConfig {
        sight: 30.0,
        radar: 700.0,
        error: 32.0,
    };
    let w = build_world(&c).unwrap();
    let s = actor_snapshot(&w, 0).unwrap();
    assert!(!s.contacts.is_empty());
    for contact in &s.contacts {
        assert_eq!(contact.identity, None);
        assert_eq!(contact.health_fraction, None);
        assert!(s.profile_for_contact(contact).is_none());
    }
    for u in &s.units {
        let id = minibar::EntityId::from_raw(u.id.0);
        assert_eq!(id.generation(), 1);
        assert!(w.entities.contains(id));
    }
}
#[test]
fn hidden_world_twins_and_hidden_death_have_equal_actor_facts() {
    let mut a = EpisodeConfig::default();
    a.sensors[0].sight = 30.0;
    a.sensors[0].radar = 0.0;
    let mut b = a.clone();
    b.spawns[2].position.x = 900.0;
    let w1 = build_world(&a).unwrap();
    let mut w2 = build_world(&b).unwrap();
    let enemy = w2
        .entities
        .iter()
        .find(|(_, e)| e.owner == 1)
        .map(|(id, _)| id)
        .unwrap();
    w2.destroy_entity(enemy);
    assert_eq!(
        actor_snapshot(&w1, 0).unwrap(),
        actor_snapshot(&w2, 0).unwrap()
    );
}
#[test]
fn hostile_target_rejections_do_not_reveal_hidden_liveness() {
    assert_eq!(
        commands::redacted_rejection(minibar::ActionRejection::InvalidTarget),
        commands::redacted_rejection(minibar::ActionRejection::TargetNotObserved)
    );
}
