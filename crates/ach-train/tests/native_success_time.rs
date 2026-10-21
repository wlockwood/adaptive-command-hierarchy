//! End-to-end qualification of native referee clocks through reward scoring.
use ach_core::{DestructionEvidence, MissionKind, MissionStatus, Point2, Tick, UnitRole};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SpawnConfig};
use ach_train::{
    RewardProfile, SuccessClock, TimeBonusStatus,
    reward::{ISSUE_TICK, score_components, time_budget},
};

// The small witnessed-named-raid control from ach-minibar: side one attacks an
// explicitly disclosed side-zero factory, with hostile combat units far away.
fn named_raid(evidence: DestructionEvidence) -> EpisodeConfig {
    let mut c = EpisodeConfig {
        name: "native-time-named-raid".into(),
        max_ticks: 120,
        mission_targets: [None, Some("target".into())],
        ..Default::default()
    };
    c.bots[1].mission = MissionKind::Raid;
    c.bots[1].destruction_evidence = evidence;
    for bot in &mut c.bots {
        bot.deadline = Tick(120);
        bot.expires = Tick(130);
        bot.region.radius = 2000.0;
    }
    for sensor in &mut c.sensors {
        sensor.sight = 1000.0;
    }
    for (spawn, position) in c.spawns.iter_mut().zip([
        Point2::new(800.0, 100.0),
        Point2::new(800.0, 150.0),
        Point2::new(135.0, 350.0),
        Point2::new(140.0, 370.0),
    ]) {
        spawn.position = position;
    }
    c.spawns.push(SpawnConfig {
        name: Some("target".into()),
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(120.0, 350.0),
        health_fraction: 0.04,
    });
    c
}

#[test]
fn native_raid_first_success_pays_only_with_actor_and_referee_agreement() {
    let mut clocks = Vec::new();
    for evidence in [DestructionEvidence::Witnessed, DestructionEvidence::Off] {
        let c = named_raid(evidence);
        let prepared = PreparedEpisode::new(&c).unwrap();
        let initial_combat = prepared.initial_combat_count(&c, 1).unwrap();
        let full = prepared.run(&c).unwrap();
        let metrics = prepared.run_metrics(&c).unwrap();
        let policy = prepared.run_policy_episode(&c).unwrap();
        assert_eq!(full.summary, metrics.summary);
        assert_eq!(full.summary, policy.summary);
        assert_eq!(
            full.objective_success_ticks,
            metrics.objective_success_ticks
        );
        assert_eq!(full.objective_success_ticks, policy.objective_success_ticks);
        assert_eq!(
            full.state_hashes.last().unwrap().1,
            metrics.final_state_hash
        );
        assert_eq!(metrics.final_state_hash, policy.final_state_hash);
        assert_eq!(full.summary.rejected, 0);

        let outcome = full.summary.outcomes.iter().find(|o| o.side == 1).unwrap();
        let first_success = full.objective_success_ticks[1].unwrap();
        assert!(outcome.success, "the referee sees the actual factory kill");
        assert!(first_success < full.summary.ticks);
        assert_eq!(
            full.summary.ticks, 120,
            "the opposition continues to its deadline"
        );
        clocks.push(first_success);
        let clock = SuccessClock {
            success_tick: Some(first_success),
            issue_tick: ISSUE_TICK,
            deadline: c.bots[1].deadline.0,
            expires: c.bots[1].expires.0,
            episode_ticks: full.summary.ticks,
        };
        let reward = score_components(
            RewardProfile::SuccessTimeV1,
            outcome,
            c.bots[1].mission,
            initial_combat,
            full.summary.issued_actions,
            Some(&clock),
        );
        for (summary, success_ticks) in [
            (&metrics.summary, metrics.objective_success_ticks),
            (&policy.summary, policy.objective_success_ticks),
        ] {
            let compact_clock = SuccessClock {
                success_tick: success_ticks[1],
                episode_ticks: summary.ticks,
                ..clock
            };
            let compact_reward = score_components(
                RewardProfile::SuccessTimeV1,
                summary.outcomes.iter().find(|o| o.side == 1).unwrap(),
                c.bots[1].mission,
                initial_combat,
                summary.issued_actions,
                Some(&compact_clock),
            );
            assert_eq!(compact_reward, reward);
        }
        assert_eq!(reward.primary, 1000.0);
        if evidence == DestructionEvidence::Witnessed {
            assert!(outcome.actor_completed);
            assert_eq!(outcome.actor_status, MissionStatus::Completed);
            let witnessed_kill_tick = full
                .decisions
                .iter()
                .filter(|d| d.side == 1)
                .flat_map(|d| &d.feedback.destructions)
                .find(|event| event.role == UnitRole::Factory)
                .unwrap()
                .tick
                .0;
            assert_eq!(first_success, witnessed_kill_tick);
            assert_eq!(reward.time_status, TimeBonusStatus::Awarded);
            assert!(reward.time_bonus > 0.0);
            let fraction = first_success as f64 / c.bots[1].deadline.0 as f64;
            assert_eq!(reward.time_fraction, Some(fraction));
            assert_eq!(
                reward.time_bonus,
                time_budget(initial_combat) * (1.0 - fraction)
            );
        } else {
            assert!(!outcome.actor_completed);
            assert_ne!(outcome.actor_status, MissionStatus::Completed);
            assert_eq!(
                reward.time_status,
                TimeBonusStatus::ActorRefereeDisagreement
            );
            assert_eq!(reward.time_bonus, 0.0);
            assert_eq!(reward.time_fraction, None);
        }
        assert_eq!(
            reward.total,
            reward.primary
                + reward.survival
                + reward.protected_asset
                + reward.raid_progress
                + reward.time_bonus
                - reward.action_penalty
        );
    }
    assert_eq!(
        clocks[0], clocks[1],
        "legal evidence does not replace referee timing"
    );
}

#[test]
fn native_hold_waits_for_requested_duration_and_earns_no_time_bonus() {
    let mut c = EpisodeConfig {
        max_ticks: 12,
        ..Default::default()
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(12);
        bot.expires = Tick(20);
    }
    let prepared = PreparedEpisode::new(&c).unwrap();
    let metrics = prepared.run_metrics(&c).unwrap();
    let outcome = metrics
        .summary
        .outcomes
        .iter()
        .find(|o| o.side == 0)
        .unwrap();
    assert!(outcome.success);
    assert_eq!(outcome.mission, MissionKind::Hold);
    assert_eq!(metrics.objective_success_ticks[0], Some(12));
    let clock = SuccessClock {
        success_tick: metrics.objective_success_ticks[0],
        issue_tick: ISSUE_TICK,
        deadline: c.bots[0].deadline.0,
        expires: c.bots[0].expires.0,
        episode_ticks: metrics.summary.ticks,
    };
    let reward = score_components(
        RewardProfile::SuccessTimeV1,
        outcome,
        c.bots[0].mission,
        prepared.initial_combat_count(&c, 0).unwrap(),
        metrics.summary.issued_actions,
        Some(&clock),
    );
    assert_eq!(reward.primary, 1000.0);
    assert_eq!(reward.time_status, TimeBonusStatus::MissionIneligible);
    assert_eq!(reward.time_bonus, 0.0);
}
