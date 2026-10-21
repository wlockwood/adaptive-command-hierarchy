use ach_core::{MissionKind, Point2, Tick};
use ach_minibar::{EpisodeConfig, PreparedEpisode, run_episode};

fn protection_fixture() -> EpisodeConfig {
    let mut config = EpisodeConfig {
        name: "compact-protection".into(),
        max_ticks: 36,
        mission_targets: [Some("asset".into()), None],
        ..EpisodeConfig::default()
    };
    config.spawns.push(ach_minibar::SpawnConfig {
        name: Some("asset".into()),
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(120.0, 350.0),
        health_fraction: 1.0,
    });
    config.bots[0].mission = MissionKind::Defend;
    for bot in &mut config.bots {
        bot.deadline = Tick(36);
        bot.expires = Tick(46);
        bot.region.radius = 2000.0;
    }
    config.sensors[0].sight = 1000.0;
    config.sensors[1].sight = 1000.0;
    config
}

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn compact_matches_full_across_missions_and_seeds() {
    let mut protect_and_produce = protection_fixture();
    protect_and_produce.bots[0].request_reinforcement = true;
    let mut raid = EpisodeConfig {
        name: "compact-raid".into(),
        seed: 19,
        max_ticks: 72,
        ..EpisodeConfig::default()
    };
    raid.bots[0].mission = MissionKind::Raid;
    let assault = EpisodeConfig {
        name: "compact-assault".into(),
        seed: 101,
        max_ticks: 64,
        ..EpisodeConfig::default()
    };

    for config in [protect_and_produce, raid, assault] {
        let prepared = PreparedEpisode::new(&config).unwrap();
        for seed in [config.seed, config.seed.wrapping_add(1)] {
            let mut input = config.clone();
            input.seed = seed;
            let full = prepared.run(&input).unwrap();
            let compact = prepared.run_metrics(&input).unwrap();
            assert_eq!(compact.summary, full.summary, "{} seed {seed}", input.name);
            assert_eq!(
                compact.objective_success_ticks,
                full.objective_success_ticks
            );
            assert_eq!(
                compact.final_state_hash,
                full.state_hashes.last().unwrap().1
            );
        }
    }
}

#[test]
fn prepared_episode_preserves_replay_and_rejects_changed_frozen_inputs() {
    let config = EpisodeConfig::default();
    let prepared = PreparedEpisode::new(&config).unwrap();
    let run = prepared.run(&config).unwrap();
    let unprepared = run_episode(&config).unwrap();
    assert_eq!(run.summary, unprepared.summary);
    assert_eq!(
        run.objective_success_ticks,
        unprepared.objective_success_ticks
    );
    assert_eq!(run.decisions, unprepared.decisions);
    assert_eq!(run.state_hashes, unprepared.state_hashes);
    assert_eq!(run.actions, unprepared.actions);

    let mut changed = config.clone();
    changed.sensors[0].sight += 1.0;
    assert!(prepared.run_metrics(&changed).is_err());
    let mut changed = config.clone();
    changed.map_size.x += 1.0;
    assert!(prepared.run_metrics(&changed).is_err());
    let mut changed = config.clone();
    changed.map_path = Some("different-map.json".into());
    assert!(prepared.run_metrics(&changed).is_err());
    let mut changed = config.clone();
    changed.catalog_path = Some("different-catalog.json".into());
    assert!(prepared.run_metrics(&changed).is_err());

    let mut varied = config.clone();
    varied.seed += 1;
    varied.spawns[0].position.x += 5.0;
    assert!(prepared.run_metrics(&varied).is_ok());
}

#[test]
fn prepared_episode_is_send_and_sync_and_metrics_convenience_matches() {
    assert_send_sync::<PreparedEpisode>();
    let config = EpisodeConfig::default();
    let prepared = PreparedEpisode::new(&config).unwrap();
    let prepared_metrics = prepared.run_metrics(&config).unwrap();
    let one_shot_metrics = ach_minibar::run_episode_metrics(&config).unwrap();
    assert_eq!(prepared_metrics.summary, one_shot_metrics.summary);
    assert_eq!(
        prepared_metrics.objective_success_ticks,
        one_shot_metrics.objective_success_ticks
    );
    assert_eq!(
        prepared_metrics.final_state_hash,
        one_shot_metrics.final_state_hash
    );
}

#[test]
fn prepared_initial_combat_count_uses_the_episode_combat_role() {
    let config = EpisodeConfig::default();
    let prepared = PreparedEpisode::new(&config).unwrap();
    assert_eq!(prepared.initial_combat_count(&config, 0).unwrap(), 2);
    assert_eq!(prepared.initial_combat_count(&config, 1).unwrap(), 2);
    assert!(prepared.initial_combat_count(&config, 2).is_err());
}
