use ach_core::{MissionKind, Point2};
use ach_minibar::{EpisodeConfig, replay::capture_replay, run_episode};

const SCENARIOS: &[&str] = &[
    "hold",
    "defend",
    "delay",
    "raid",
    "withdraw",
    "reinforcement",
    "missing-capability",
    "crossing",
    "overtaking",
    "one-aware",
    "neither-aware",
    "radar-contact",
    "developed-base",
];

fn fixture(name: &str) -> (EpisodeConfig, serde_json::Value) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(format!("{name}.json"));
    let json = std::fs::read_to_string(path).unwrap();
    (
        serde_json::from_str(&json).unwrap(),
        serde_json::from_str(&json).unwrap(),
    )
}

#[test]
fn every_shipped_fixture_has_an_attacker_that_closes_and_contests() {
    for name in SCENARIOS {
        for seed in [7, 19] {
            let (mut config, _) = fixture(name);
            config.seed = seed;
            let attacker = config
                .bots
                .iter()
                .position(|b| b.mission == MissionKind::Raid)
                .unwrap_or_else(|| {
                    panic!("{name}: two passive objectives are not a contested episode")
                });
            let objective = config.bots[attacker].region.center;
            let run = run_episode(&config).unwrap_or_else(|e| panic!("{name}: {e}"));
            let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
            let initial = &replay.frames[0].referee.units;
            let distance = |point: Point2| {
                ((point.x - objective.x).powi(2) + (point.z - objective.z).powi(2)).sqrt()
            };
            let start = initial
                .iter()
                .filter(|u| u.side as usize == attacker && u.range > 0.0)
                .map(|u| distance(u.position))
                .fold(f32::INFINITY, f32::min);
            let mut nearest = start;
            let mut contested = false;
            let mut closest_opponent = f32::INFINITY;
            for frame in &replay.frames {
                for a in frame
                    .referee
                    .units
                    .iter()
                    .filter(|u| u.side as usize == attacker && u.range > 0.0)
                {
                    nearest = nearest.min(distance(a.position));
                    for b in frame.referee.units.iter().filter(|u| u.side != a.side) {
                        let separation = ((a.position.x - b.position.x).powi(2)
                            + (a.position.z - b.position.z).powi(2))
                        .sqrt();
                        closest_opponent = closest_opponent.min(separation);
                        contested |= separation <= a.range.max(b.range) + 20.0;
                    }
                }
                contested |= frame.referee.units.iter().any(|u| {
                    initial
                        .iter()
                        .any(|old| old.id == u.id && u.health < old.health)
                });
            }
            assert!(
                nearest + 40.0 < start,
                "{name}: attacker did not advance: {start} -> {nearest}"
            );
            assert!(
                contested,
                "{name}: attacker never reached an opponent's weapon range or caused damage; closest separation {closest_opponent}"
            );
            assert_eq!(
                run.summary.rejected, 0,
                "{name} seed {seed}: engine rejected an order"
            );
            eprintln!(
                "{name} seed {seed}: advance={:.1}, closest={closest_opponent:.1}, outcomes={:?}",
                start - nearest,
                run.summary
                    .outcomes
                    .iter()
                    .map(|o| (o.success, o.losses, o.delivered_on_time))
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn protected_asset_fixtures_have_complementary_objectives_for_the_same_factory() {
    for name in ["defend", "reinforcement", "developed-base"] {
        let (config, json) = fixture(name);
        assert_eq!(config.bots[0].mission, MissionKind::Defend, "{name}");
        assert_eq!(config.bots[1].mission, MissionKind::Raid, "{name}");
        let targets = json["mission_targets"]
            .as_array()
            .expect("named shared target");
        assert_eq!(targets[0], targets[1], "{name}");
        let target = targets[0].as_str().expect("target name");
        let factory = json["spawns"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"].as_str() == Some(target))
            .unwrap();
        assert_eq!(factory["side"], 0);
        assert_eq!(factory["definition"], "fixture-factory");
        assert_eq!(config.bots[0].deadline, config.bots[1].deadline);
        let run = run_episode(&config).unwrap();
        let replay = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
        let original = replay.frames[0]
            .referee
            .units
            .iter()
            .find(|u| u.side == 0 && u.definition == "fixture-factory")
            .unwrap();
        let at_deadline = replay
            .frames
            .iter()
            .find(|frame| frame.tick == config.bots[0].deadline.0)
            .unwrap_or_else(|| {
                // A decisive early factory loss can end this encounter before
                // the deadline. That is a protection failure, never an early
                // survival success; verify the exact asset is actually gone.
                let final_frame = replay.frames.last().unwrap();
                assert!(final_frame.tick < config.bots[0].deadline.0);
                assert!(run.summary.terminated && !run.summary.truncated);
                assert!(
                    !final_frame
                        .referee
                        .units
                        .iter()
                        .any(|u| u.id == original.id)
                );
                assert!(!run.summary.outcomes[0].success);
                final_frame
            });
        let alive = at_deadline
            .referee
            .units
            .iter()
            .any(|u| u.id == original.id && u.side == 0 && u.health > 0.0);
        assert_eq!(
            run.summary.outcomes[0].success, alive,
            "{name}: protection result must follow the named asset"
        );
        assert_eq!(
            run.summary.outcomes[1].success, !alive,
            "{name}: attacking the same asset must have the opposite result"
        );
        assert_ne!(
            run.summary.outcomes[0].success, run.summary.outcomes[1].success,
            "{name}: protection and destruction of one asset cannot both win or both lose at deadline"
        );
        if name != "defend" {
            assert!(
                run.summary.outcomes[0].delivered_on_time,
                "{name}: reinforcement must still arrive under attack"
            );
        }
    }
}
