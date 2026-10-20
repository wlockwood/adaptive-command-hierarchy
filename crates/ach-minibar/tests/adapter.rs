use ach_minibar::*;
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
