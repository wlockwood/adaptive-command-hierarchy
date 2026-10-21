//! New declared arrival areas are separate objectives, not retroactive wins
//! on the old radius-24 withdrawal fixtures.
use ach_core::{CombatExecution, SuccessCondition, UnitRole};
use ach_minibar::{EpisodeConfig, replay::capture_replay, run_episode};
use std::path::Path;

fn clear_probe(radius: f32) -> EpisodeConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/rally-probes/clear-six-unit-control.json");
    let mut config: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for input in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        *input = path.parent().unwrap().join(&*input);
    }
    config.bots[0].arrival_radius = radius;
    config
}

#[test]
fn declared_six_unit_arrival_matches_actor_and_referee_without_relaxing_old_objective() {
    for (radius, execution, success) in [
        (24.0, CombatExecution::Coordinated, false),
        (64.0, CombatExecution::Coordinated, false),
        (128.0, CombatExecution::Coordinated, true),
        (64.0, CombatExecution::Historical, true),
    ] {
        let mut c = clear_probe(radius);
        c.bots[0].combat_execution = execution;
        // Keep this isolated motion control alive after Reach, so the test
        // observes physical settling/waiting rather than ending on first entry.
        c.bots[1].mission = ach_core::MissionKind::Hold;
        let run = run_episode(&c).unwrap();
        assert_eq!(run.summary.rejected, 0);
        assert_eq!(run.summary.outcomes[0].losses, 0);
        assert_eq!(run.summary.outcomes[0].surviving_units, 6);
        assert_eq!(
            run.summary.outcomes[0].success, success,
            "separate declared radius={radius}"
        );
        assert_eq!(run.summary.outcomes[0].actor_completed, success);
        let order = run
            .decisions
            .iter()
            .find(|d| d.side == 0)
            .unwrap()
            .mission
            .as_ref()
            .unwrap();
        let SuccessCondition::Reach { region } = order.success else {
            panic!("actual Reach objective")
        };
        assert_eq!(region.radius, radius);
        if success {
            let replay = capture_replay(&c, &run.actions, &run.state_hashes).unwrap();
            assert!(
                replay.frames.iter().any(|frame| {
                    let units: Vec<_> = frame.actors[0]
                        .units
                        .iter()
                        .filter(|u| u.role == UnitRole::Combat)
                        .collect();
                    units.len() == 6
                        && units.iter().all(|u| region.contains(u.position))
                        && (execution == CombatExecution::Historical
                            || units.iter().enumerate().all(|(i, u)| {
                                units[i + 1..]
                                    .iter()
                                    .all(|v| u.position.distance(v.position) >= 80.0)
                            }))
                }),
                "six native unit centers must actually occupy the requested area; current formations must retain physical spacing"
            );
        }
    }
}
