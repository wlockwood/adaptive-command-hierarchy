use ach_core::{MissionKind, Point2, Tick};
use ach_minibar::{EpisodeConfig, SpawnConfig, run_episode};

fn named_raid(ticks: u64) -> EpisodeConfig {
    let mut config = EpisodeConfig {
        name: "named-raid-progress".into(),
        max_ticks: ticks,
        mission_targets: [None, Some("target".into())],
        ..EpisodeConfig::default()
    };
    config.bots[1].mission = MissionKind::Raid;
    for bot in &mut config.bots {
        bot.deadline = Tick(ticks);
        bot.expires = Tick(ticks + 10);
        bot.region.radius = 2000.0;
    }
    for sensor in &mut config.sensors {
        sensor.sight = 1000.0;
    }
    config.spawns.push(SpawnConfig {
        name: Some("target".into()),
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(120.0, 350.0),
        health_fraction: 0.5,
    });
    config
}

#[test]
fn named_raid_reports_fractional_damage_to_its_exact_target() {
    let mut config = named_raid(24);
    // Put a lower-ID, same-definition decoy at the same location. It can be
    // attacked first, but its damage must not be attributed to the named target.
    config.spawns.insert(
        4,
        SpawnConfig {
            name: Some("decoy".into()),
            side: 0,
            definition: "fixture-factory".into(),
            position: Point2::new(120.0, 410.0),
            health_fraction: 0.01,
        },
    );
    config.spawns[0].position = Point2::new(800.0, 100.0);
    config.spawns[1].position = Point2::new(800.0, 150.0);
    config.spawns[2].position = Point2::new(135.0, 350.0);
    config.spawns[3].position = Point2::new(140.0, 370.0);

    let outcome = run_episode(&config)
        .unwrap()
        .summary
        .outcomes
        .into_iter()
        .find(|outcome| outcome.side == 1)
        .unwrap();

    let damage = outcome.raid_target_damage_fraction.unwrap();
    assert!((0.0..=1.0).contains(&damage));
    assert!(damage > 0.0, "named target should take some damage");
    assert!(damage < 1.0, "named target should remain partially damaged");

    let mut full_health = config;
    full_health
        .spawns
        .iter_mut()
        .find(|spawn| spawn.name.as_deref() == Some("target"))
        .unwrap()
        .health_fraction = 1.0;
    let full_health_damage = run_episode(&full_health)
        .unwrap()
        .summary
        .outcomes
        .into_iter()
        .find(|outcome| outcome.side == 1)
        .unwrap()
        .raid_target_damage_fraction
        .unwrap();
    assert!(damage > full_health_damage);
}

#[test]
fn exact_named_target_destruction_reports_full_progress() {
    let mut config = named_raid(120);
    config.spawns.last_mut().unwrap().health_fraction = 0.04;
    config.spawns[0].position = Point2::new(800.0, 100.0);
    config.spawns[1].position = Point2::new(800.0, 150.0);
    config.spawns[2].position = Point2::new(135.0, 350.0);
    config.spawns[3].position = Point2::new(140.0, 370.0);

    let outcome = run_episode(&config)
        .unwrap()
        .summary
        .outcomes
        .into_iter()
        .find(|outcome| outcome.side == 1)
        .unwrap();

    assert!(outcome.success, "{outcome:?}");
    assert_eq!(outcome.raid_target_damage_fraction, Some(1.0));
}

#[test]
fn raid_progress_is_absent_without_a_named_raid_target() {
    let mut untargeted_raid = EpisodeConfig {
        max_ticks: 1,
        ..EpisodeConfig::default()
    };
    untargeted_raid.bots[0].mission = MissionKind::Raid;
    untargeted_raid.bots[0].deadline = Tick(1);
    let raid = run_episode(&untargeted_raid).unwrap();
    assert_eq!(raid.summary.outcomes[0].raid_target_damage_fraction, None);

    let mut defend = EpisodeConfig {
        max_ticks: 1,
        mission_targets: [Some("asset".into()), None],
        ..EpisodeConfig::default()
    };
    defend.bots[0].mission = MissionKind::Defend;
    defend.bots[0].deadline = Tick(1);
    defend.spawns.push(SpawnConfig {
        name: Some("asset".into()),
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(120.0, 350.0),
        health_fraction: 1.0,
    });
    let defense = run_episode(&defend).unwrap();
    assert_eq!(
        defense.summary.outcomes[0].raid_target_damage_fraction,
        None
    );
    let serialized = serde_json::to_value(&defense.summary).unwrap();
    assert!(
        serialized["outcomes"][0]
            .get("raid_target_damage_fraction")
            .is_none()
    );
    let legacy: ach_minibar::EpisodeSummary = serde_json::from_value(serialized).unwrap();
    assert_eq!(legacy, defense.summary);
}
