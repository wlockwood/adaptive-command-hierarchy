use ach_core::{MissionKind, Visibility};
use ach_minibar::{EpisodeConfig, replay::capture_replay, run_episode};

#[test]
fn reconstruction_verifies_hashes_and_retains_initial_and_terminal_frames() {
    let config = EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    let run = run_episode(&config).unwrap();
    let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert_eq!(replay.verified_ticks, 12);
    assert_eq!(replay.sample_stride, 1);
    assert_eq!(replay.frames.len(), 13);
    assert_eq!(replay.frames.first().unwrap().tick, 0);
    assert_eq!(replay.frames.last().unwrap().tick, 12);
    let first = &replay.frames[0];
    assert_eq!(first.actors[0].units.len(), 2);
    assert_eq!(first.referee.units.len(), 4);
    let own = &first.actors[0].units[0];
    assert!(own.id.parse::<u64>().unwrap() >= 1u64 << 32);
    assert!(own.heading.unwrap().abs() < 0.01);
}

#[test]
fn changed_orders_and_missing_or_nonconsecutive_hashes_are_refused() {
    let config = EpisodeConfig {
        max_ticks: 6,
        ..Default::default()
    };
    let run = run_episode(&config).unwrap();
    let mut hashes = run.state_hashes.clone();
    hashes[2].1 ^= 1;
    let failure = capture_replay(&config, &run.actions, &hashes)
        .unwrap_err()
        .to_string();
    assert!(
        failure.contains("hash") && failure.contains('3'),
        "{failure}"
    );
    assert!(capture_replay(&config, &run.actions, &[]).is_err());
    hashes.remove(2);
    assert!(capture_replay(&config, &run.actions, &hashes).is_err());
    assert!(capture_replay(&config, &[], &run.state_hashes).is_err());
}

#[test]
fn radar_and_hidden_twins_never_fill_enemy_identity_health_or_direction() {
    let mut config = EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    config.sensors[0].sight = 0.0;
    config.sensors[0].radar = 700.0;
    let run = run_episode(&config).unwrap();
    let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    let contacts = &replay.frames[0].actors[0].contacts;
    assert_eq!(contacts.len(), 2);
    assert!(contacts.iter().all(|c| c.visibility == Visibility::Radar
        && c.identity.is_none()
        && c.health_fraction.is_none()));
    let json = serde_json::to_value(contacts).unwrap();
    assert!(json[0].get("heading").is_none());
    config.sensors[0].radar = 0.0;
    let a = run_episode(&config).unwrap();
    let a = capture_replay(&config, &a.actions, &a.state_hashes).unwrap();
    config.spawns[2].health_fraction = 0.5;
    let b = run_episode(&config).unwrap();
    let b = capture_replay(&config, &b.actions, &b.state_hashes).unwrap();
    for (a, b) in a.frames.iter().zip(&b.frames) {
        assert_eq!(a.actors[0], b.actors[0]);
    }
    assert_ne!(a.frames[0].referee, b.frames[0].referee);
}

#[test]
fn remembered_contacts_keep_their_recorded_age_and_visibility() {
    let mut config = EpisodeConfig::default();
    config.bots[0].mission = MissionKind::Withdraw;
    config.bots[1].mission = MissionKind::Withdraw;
    config.sensors[0].sight = 470.0;
    let run = run_episode(&config).unwrap();
    let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert!(
        replay.frames[0].actors[0]
            .contacts
            .iter()
            .any(|c| c.visibility == Visibility::LineOfSight)
    );
    assert!(replay.frames.iter().any(|f| {
        f.actors[0]
            .contacts
            .iter()
            .any(|c| c.visibility == Visibility::Remembered && c.age_seconds > 0.0)
    }));
}

#[test]
fn long_reconstructions_sample_display_only_and_keep_the_final_tick() {
    let mut config = EpisodeConfig {
        max_ticks: 2_101,
        ..Default::default()
    };
    for bot in &mut config.bots {
        bot.deadline = ach_core::Tick(2_101);
        bot.expires = ach_core::Tick(2_200);
    }
    let run = run_episode(&config).unwrap();
    let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert_eq!(replay.verified_ticks, 2_101);
    assert_eq!(replay.sample_stride, 2);
    assert!(replay.frames.len() <= 2_001);
    assert_eq!(replay.frames.last().unwrap().tick, 2_101);
}
