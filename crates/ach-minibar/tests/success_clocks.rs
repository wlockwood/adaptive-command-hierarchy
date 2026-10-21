use ach_core::{Doctrine, MissionKind, Point2, Tick};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SpawnConfig, replay_actions};

fn separated_fixture() -> EpisodeConfig {
    let mut c = EpisodeConfig {
        max_ticks: 24,
        ..EpisodeConfig::default()
    };
    for (side, bot) in c.bots.iter_mut().enumerate() {
        bot.deadline = Tick(24);
        bot.expires = Tick(36);
        bot.region.center = Point2::new(if side == 0 { 200.0 } else { 650.0 }, 220.0);
        bot.region.radius = 90.0;
        bot.rally = bot.region.center;
    }
    c
}

#[test]
fn first_referee_success_precedes_opposition_and_matches_all_native_paths() {
    let mut c = separated_fixture();
    c.bots[0].mission = MissionKind::Withdraw;
    c.bots[0].rally = Point2::new(200.0, 220.0);
    c.bots[0].arrival_radius = 80.0;
    let prepared = PreparedEpisode::new(&c).unwrap();
    let full = prepared.run(&c).unwrap();
    let compact = prepared.run_metrics(&c).unwrap();
    let policy = prepared.run_policy_episode(&c).unwrap();

    // Already reached at actor poll tick 0, first referee evaluation is tick 1.
    assert_eq!(full.objective_success_ticks, [Some(1), Some(24)]);
    assert!(full.summary.outcomes.iter().all(|o| o.success));
    assert_eq!(full.summary.ticks, 24);
    assert_eq!(
        compact.objective_success_ticks,
        full.objective_success_ticks
    );
    assert_eq!(policy.objective_success_ticks, full.objective_success_ticks);
    assert_eq!(compact.summary, full.summary);
    assert_eq!(policy.summary, full.summary);
    assert_eq!(
        compact.final_state_hash,
        full.state_hashes.last().unwrap().1
    );
    assert_eq!(policy.final_state_hash, compact.final_state_hash);
    assert_eq!(
        replay_actions(&c, &full.actions, full.summary.ticks).unwrap(),
        full.state_hashes
    );
    let repeated = prepared.run(&c).unwrap();
    assert_eq!(repeated.actions, full.actions);
    assert_eq!(repeated.summary, full.summary);
    assert_eq!(repeated.state_hashes, full.state_hashes);
    assert!(
        !serde_json::to_string(&full.summary)
            .unwrap()
            .contains("objective_success_ticks")
    );
}

#[test]
fn duration_objective_clock_waits_for_requested_tick() {
    for mission in [MissionKind::Hold, MissionKind::Defend, MissionKind::Delay] {
        let mut c = separated_fixture();
        c.bots[0].mission = mission;
        c.bots[0].deadline = Tick(12);
        if mission == MissionKind::Delay {
            c.bots[0].doctrine = Doctrine::Sacrifice;
        }
        if mission == MissionKind::Defend {
            c.mission_targets[0] = Some("asset".into());
            c.spawns.push(SpawnConfig {
                side: 0,
                definition: "fixture-factory".into(),
                position: Point2::new(120.0, 220.0),
                name: Some("asset".into()),
                health_fraction: 1.0,
            });
        }
        let full = PreparedEpisode::new(&c).unwrap().run(&c).unwrap();
        assert_eq!(
            full.objective_success_ticks,
            [Some(12), Some(24)],
            "{mission:?}"
        );
        assert!(full.summary.outcomes.iter().all(|o| o.success));
    }
}

#[test]
fn unsuccessful_truncated_objectives_have_no_clock() {
    let mut c = separated_fixture();
    c.max_ticks = 6;
    let prepared = PreparedEpisode::new(&c).unwrap();
    let full = prepared.run(&c).unwrap();
    let compact = prepared.run_metrics(&c).unwrap();
    let policy = prepared.run_policy_episode(&c).unwrap();
    assert!(full.summary.truncated);
    assert!(full.summary.outcomes.iter().all(|o| !o.success));
    assert_eq!(full.objective_success_ticks, [None, None]);
    assert_eq!(compact.objective_success_ticks, [None, None]);
    assert_eq!(policy.objective_success_ticks, [None, None]);
}
