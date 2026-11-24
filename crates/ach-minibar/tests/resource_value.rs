use ach_core::Tick;
use ach_minibar::{EpisodeConfig, PreparedEpisode, ResourceTotals};

#[test]
fn native_paths_report_exact_separate_initial_source_costs() {
    let mut c = EpisodeConfig {
        max_ticks: 1,
        ..EpisodeConfig::default()
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(1);
        bot.expires = Tick(2);
    }
    let prepared = PreparedEpisode::new(&c).unwrap();
    let metrics = prepared.run_metrics(&c).unwrap();
    let policy = prepared.run_policy_episode(&c).unwrap();
    assert_eq!(metrics.summary, policy.summary);
    let value = metrics.summary.outcomes[0].combat_value.unwrap();
    assert_eq!(
        value.initial,
        ResourceTotals {
            metal: 80.0,
            energy: 40.0
        }
    );
    assert_eq!(value.lost, ResourceTotals::default());
    assert_eq!(value.surviving, value.initial);
    assert_eq!(value.minimum_initial_unit_value, 40.0 + 20.0 / 60.0);
    let readiness = metrics.summary.outcomes[0].combat_readiness.unwrap();
    assert_eq!(readiness.health_weighted_surviving, Some(value.initial));
    assert_eq!(readiness.initial_combat_health_weighted_surviving, Some(value.initial));
    assert_eq!(readiness.noncombat_lost, ResourceTotals::default());
    assert_eq!(readiness.noncombat_losses, 0);
    let mut json = serde_json::to_value(&metrics.summary.outcomes[0]).unwrap();
    json["combat_readiness"].as_object_mut().unwrap().remove("initial_combat_health_weighted_surviving");
    let old_readiness: ach_minibar::SideOutcome = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(old_readiness.combat_readiness.unwrap().initial_combat_health_weighted_surviving, None);
    json.as_object_mut().unwrap().remove("combat_value");
    json.as_object_mut().unwrap().remove("combat_readiness");
    let old: ach_minibar::SideOutcome = serde_json::from_value(json).unwrap();
    assert!(old.combat_value.is_none());
    assert!(old.combat_readiness.is_none());
    assert!(
        serde_json::to_value(old)
            .unwrap()
            .get("combat_value")
            .is_none()
    );
}
