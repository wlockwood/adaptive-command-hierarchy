use ach_core::PlatoonPolicy;
use ach_minibar::{EpisodeConfig, PreparedEpisode, run_episode};
use std::path::Path;

fn fixture(partition: &str, name: &str) -> EpisodeConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/platoon-curriculum")
        .join(partition)
        .join(format!("{name}.json"));
    let mut config: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for external in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        *external = path.parent().unwrap().join(&*external);
    }
    config
}

#[test]
fn costly_withdrawal_is_not_qualified_by_rally_arrival_alone() {
    // An intermediate bundle once retained five units on seed31. That result
    // did not survive the corrected boundary/routing bundle. Keep both exposed
    // development failures explicit; raw Reach is not a preservation pass.
    for seed in [31, 43] {
        let mut config = fixture("development", "withdraw-southwest-column");
        config.seed = seed;
        config.bots[0].platoon_policy = PlatoonPolicy::Coordinated;
        // This retained-goal/evaluator control uses the pre-spacing executor.
        for bot in &mut config.bots {
            bot.combat_execution = ach_core::CombatExecution::Historical;
        }
        let run = run_episode(&config).unwrap();
        let outcome = &run.summary.outcomes[0];
        let initial = config.spawns.iter().filter(|spawn| spawn.side == 0).count();
        assert!(outcome.success && outcome.actor_completed);
        assert_eq!(
            outcome.surviving_units, 4,
            "known costly withdrawal on seed {seed}"
        );
        assert!(outcome.surviving_units * 4 < initial * 3);
        assert!(
            run.decisions
                .iter()
                .filter(|d| d.side == 0)
                .flat_map(|d| &d.events)
                .any(|e| e.event == "withdrawal_navigation")
        );
        assert_eq!(run.summary.rejected, 0);
    }
}

#[test]
fn fast_mixed_withdrawal_settles_at_the_rally_without_chasing() {
    let mut config = fixture("assessment", "withdraw-double-pursuit");
    config.seed = 53;
    // Keep the original compact-arrival executor explicit; v6 formation
    // spacing and the original radius24 objective are incompatible.
    for bot in &mut config.bots {
        bot.combat_execution = ach_core::CombatExecution::Historical;
    }
    let prepared = PreparedEpisode::new(&config).unwrap();
    let initial = prepared.initial_combat_count(&config, 0).unwrap();
    let coordinated = prepared.run(&config).unwrap();
    let outcome = &coordinated.summary.outcomes[0];
    assert!(outcome.success && outcome.actor_completed);
    assert!(outcome.surviving_units * 4 >= initial * 3);
    assert_eq!(coordinated.summary.rejected, 0);
    assert!(
        coordinated
            .decisions
            .iter()
            .filter(|d| d.side == 0)
            .flat_map(|d| &d.issued)
            .any(|p| matches!(p.command, ach_core::CoreCommand::CancelOrders { .. }))
    );

    // Historical is the executor choice, not old native physics. The ground
    // arrival repair now also lets this legacy executor reach the compact goal.
    config.bots[0].platoon_policy = PlatoonPolicy::Legacy;
    let legacy = prepared.run_metrics(&config).unwrap();
    assert!(legacy.summary.outcomes[0].success);
    assert_eq!(legacy.summary.rejected, 0);
}

#[test]
fn historical_named_raid_standoffs_destroy_the_ordered_asset_before_its_deadline() {
    for seed in [53, 67, 79, 97] {
        let mut config = fixture("assessment", "raid-narrow-center");
        // Preserve the original avoidance qualification as an explicit control.
        // Coordinated combat is qualified separately by engagement evidence;
        // forcing a fight changes the task's casualty/time tradeoff.
        for bot in &mut config.bots {
            bot.combat_execution = ach_core::CombatExecution::Historical;
        }
        config.seed = seed;
        let run = run_episode(&config).unwrap();
        let outcome = &run.summary.outcomes[0];
        assert_eq!(outcome.mission, ach_core::MissionKind::Raid);
        assert!(
            outcome.success,
            "retained named RAID must succeed on seed {seed}"
        );
        assert_eq!(outcome.raid_target_damage_fraction, Some(1.0));
        assert_eq!(run.summary.rejected, 0);
        assert!(
            run.decisions
                .iter()
                .filter(|decision| decision.side == 0)
                .flat_map(|decision| &decision.events)
                .any(|event| event.event == "assault_navigation")
        );
        for proposal in run
            .decisions
            .iter()
            .filter(|decision| decision.side == 0)
            .flat_map(|decision| &decision.issued)
        {
            if let ach_core::CoreCommand::CombatIntent {
                destination: Some(point),
                ..
            } = proposal.command
            {
                assert!(config.bots[0].region.contains(point));
                assert!(point.x >= 32.0 && point.x <= config.map_size.x - 32.0);
                assert!(point.z >= 32.0 && point.z <= config.map_size.z - 32.0);
            }
        }
    }
}
