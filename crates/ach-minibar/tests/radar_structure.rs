//! ACH-1038: a friendly radar tower is a stationary noncombat structure. It is
//! not a platoon member or a combat unit, its radar contacts stay unidentified,
//! and losing it removes the radar intervals. Uses the frozen
//! `examples/bar-radar-defense` bundle (Defend case plus an armrad spawn).
use ach_core::{UnitRole, Visibility};
use ach_minibar::*;
use std::path::PathBuf;

fn bundle() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-radar-defense")
}

fn scenario(name: &str) -> EpisodeConfig {
    let root = bundle();
    let text = std::fs::read_to_string(root.join("development").join(name)).unwrap();
    let mut c: EpisodeConfig = serde_json::from_str(&text).unwrap();
    c.catalog_path = Some(root.join("inputs/catalog.json"));
    c.map_path = Some(root.join("inputs/map.json"));
    c
}

fn radar_entity(w: &minibar::World) -> minibar::EntityId {
    w.entities
        .iter()
        .find(|(_, e)| {
            w.catalog
                .get(e.definition)
                .is_some_and(|d| d.name == "armrad")
        })
        .map(|(id, _)| id)
        .expect("armrad spawn")
}

#[test]
fn radar_tower_is_a_structure_and_not_a_combat_roster_member() {
    let c = scenario("defend-offset-yard-radar.json");
    let control = scenario("defend-offset-yard-radar-control.json");
    let w = build_world(&c).unwrap();
    let s = actor_snapshot(&w, 0).unwrap();
    let tower = s.units.iter().find(|u| u.definition == "armrad").unwrap();
    assert_eq!(tower.role, UnitRole::Structure);
    assert_eq!(tower.range, 0.0);
    assert_eq!(tower.speed, 0.0);
    assert_eq!(
        s.units
            .iter()
            .filter(|u| u.role == UnitRole::Combat)
            .count(),
        5,
        "the five mobile defenders remain the only combat units"
    );
    // The arrival/loss obligation counts the same mobile roster with or
    // without the tower.
    let with = PreparedEpisode::new(&c).unwrap();
    let without = PreparedEpisode::new(&control).unwrap();
    assert_eq!(
        with.initial_combat_count(&c, 0).unwrap(),
        without.initial_combat_count(&control, 0).unwrap()
    );
}

#[test]
fn tower_issues_no_orders_and_causes_no_rejections() {
    // The original bug: the tower joined a squad and was ordered to move, which
    // the native engine rejected for every control cycle.
    let mut c = scenario("defend-offset-yard-radar.json");
    c.max_ticks = 300;
    let metrics = run_episode_metrics(&c).unwrap();
    assert_eq!(metrics.summary.rejected, 0);
    assert_eq!(metrics.summary.completion_disagreements, 0);
    assert_eq!(metrics.summary.outcomes[0].losses, 0);
}

#[test]
fn radar_blips_are_unidentified_and_vanish_with_the_source() {
    let c = scenario("defend-offset-yard-radar.json");
    let control = scenario("defend-offset-yard-radar-control.json");
    let mut w = build_world(&c).unwrap();
    let s = actor_snapshot(&w, 0).unwrap();
    let radar: Vec<_> = s
        .contacts
        .iter()
        .filter(|c| c.visibility == Visibility::Radar)
        .collect();
    assert!(
        radar.len() >= 5,
        "the five distant enemy units are radar-only"
    );
    for contact in &radar {
        assert_eq!(contact.identity, None);
        assert_eq!(contact.health_fraction, None);
        assert!(s.profile_for_contact(contact).is_none());
        assert!(contact.position_error > 0.0, "radar position is not exact");
    }
    // No radar source, no radar intervals.
    let none = actor_snapshot(&build_world(&control).unwrap(), 0).unwrap();
    assert!(
        none.contacts
            .iter()
            .all(|c| c.visibility != Visibility::Radar)
    );
    // Source loss: the same world after the tower dies has no live radar contact.
    let tower = radar_entity(&w);
    assert!(w.destroy_entity(tower));
    let after = actor_snapshot(&w, 0).unwrap();
    assert!(
        after
            .contacts
            .iter()
            .all(|c| c.visibility != Visibility::Radar)
    );
    assert!(after.units.iter().all(|u| u.definition != "armrad"));
}
