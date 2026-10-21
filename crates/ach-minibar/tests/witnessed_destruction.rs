use ach_core::*;
use ach_minibar::*;

fn raid(enabled: bool) -> EpisodeConfig {
    let mut c = EpisodeConfig {
        name: "witnessed-named-raid".into(),
        max_ticks: 120,
        mission_targets: [None, Some("target".into())],
        ..Default::default()
    };
    c.bots[1].mission = MissionKind::Raid;
    c.bots[1].destruction_evidence = if enabled {
        DestructionEvidence::Witnessed
    } else {
        DestructionEvidence::Off
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(120);
        bot.expires = Tick(130);
        bot.region.radius = 2000.0;
    }
    for sensor in &mut c.sensors {
        sensor.sight = 1000.0;
    }
    for (spawn, p) in c.spawns.iter_mut().zip([
        Point2::new(800.0, 100.0),
        Point2::new(800.0, 150.0),
        Point2::new(135.0, 350.0),
        Point2::new(140.0, 370.0),
    ]) {
        spawn.position = p;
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
fn witnessed_named_raid_completes_without_using_the_referee_as_actor_input() {
    for enabled in [false, true] {
        let c = raid(enabled);
        let run = run_episode(&c).unwrap();
        let outcome = &run.summary.outcomes[1];
        assert!(
            outcome.success,
            "the referee sees the actual kill in both controls"
        );
        assert_eq!(outcome.actor_completed, enabled, "{outcome:?}");
        assert_eq!(run.summary.rejected, 0);
        let events: Vec<_> = run
            .decisions
            .iter()
            .filter(|d| d.side == 1)
            .flat_map(|d| &d.feedback.destructions)
            .collect();
        assert_eq!(!events.is_empty(), enabled);
        if enabled {
            assert_eq!(outcome.actor_reason, Some(TerminalReason::ObjectiveMet));
            assert!(events.iter().any(|e| e.role == UnitRole::Factory));
        }
        assert!(
            run.decisions
                .iter()
                .filter(|d| d.side == 0)
                .all(|d| d.feedback.destructions.is_empty()),
            "the other host opted out, even though the world queue is enabled"
        );
        let compact = run_episode_metrics(&c).unwrap();
        assert_eq!(compact.summary, run.summary);
        assert_eq!(compact.final_state_hash, run.state_hashes.last().unwrap().1);
    }
}

#[test]
fn native_queue_cannot_promote_radar_or_unseen_removal_to_witnessed_death() {
    for (sight, radar, witnessed) in [(700.0, 0.0, true), (0.0, 700.0, false), (0.0, 0.0, false)] {
        let mut c = EpisodeConfig::default();
        for bot in &mut c.bots {
            bot.destruction_evidence = DestructionEvidence::Witnessed;
        }
        c.sensors[0].sight = sight;
        c.sensors[0].radar = radar;
        let mut world = build_world(&c).unwrap();
        world.observation(0).unwrap();
        let victim = world.entities.iter().find(|(_, u)| u.owner == 1).unwrap().0;
        assert!(world.destroy_entity(victim));
        let events = world.take_witnessed_destructions(0);
        assert_eq!(!events.is_empty(), witnessed);
        assert!(
            world.take_witnessed_destructions(1).is_empty(),
            "own deaths are not hostile evidence"
        );
        assert!(
            world.take_witnessed_destructions(0).is_empty(),
            "drain is exactly once"
        );
    }
}

#[test]
fn native_kill_on_the_final_deadline_tick_reaches_the_actor() {
    let mut c = raid(true);
    let preliminary = run_episode(&c).unwrap();
    let kill_tick = preliminary
        .decisions
        .iter()
        .filter(|d| d.side == 1)
        .flat_map(|d| &d.feedback.destructions)
        .find(|e| e.role == UnitRole::Factory)
        .unwrap()
        .tick;
    c.max_ticks = kill_tick.0;
    for bot in &mut c.bots {
        bot.deadline = kill_tick;
        bot.expires = Tick(kill_tick.0 + 10);
    }
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.ticks, kill_tick.0);
    assert!(run.summary.outcomes[1].success);
    assert!(run.summary.outcomes[1].actor_completed);
    let final_decision = run.decisions.iter().rev().find(|d| d.side == 1).unwrap();
    assert_eq!(final_decision.tick, kill_tick);
    assert!(
        final_decision
            .feedback
            .destructions
            .iter()
            .any(|e| e.role == UnitRole::Factory && e.tick == kill_tick)
    );
    assert!(final_decision.issued.is_empty());
}

#[test]
fn moving_victims_crossing_the_region_edge_match_the_retained_referee_goal() {
    let c: EpisodeConfig =
        serde_json::from_str(include_str!("fixtures/witnessed-attrition-edge.json")).unwrap();
    let run = run_episode(&c).unwrap();
    assert!(run.summary.outcomes[0].success);
    assert!(
        run.summary.outcomes[0].actor_completed,
        "{:#?}",
        run.summary.outcomes[0]
    );
    assert_eq!(run.summary.completion_disagreements, 0);
}
