use ach_minibar::*;
#[test]
fn episode_records_action_counts_for_each_controller() {
    let c = EpisodeConfig { max_ticks: 20, ..EpisodeConfig::default() };
    let run = run_episode(&c).unwrap();
    let counts = run.summary.issued_actions_by_side.unwrap();
    for side in 0..2 {
        assert_eq!(counts[side], run.actions.iter().filter(|a| a.side as usize == side).count());
    }
    assert_eq!(counts.iter().sum::<usize>(), run.summary.issued_actions);
    assert_eq!(run.summary.actions_for_reward(0, true), Some(counts[0]));
    assert_eq!(run.summary.actions_for_reward(1, true), Some(counts[1]));
    assert_eq!(run.summary.actions_for_reward(0, false), Some(run.summary.issued_actions));
    assert_eq!(run.summary.actions_for_reward(2, true), None);
    let mut more_enemy_actions = run.summary.clone();
    more_enemy_actions.issued_actions_by_side.as_mut().unwrap()[1] += 500;
    more_enemy_actions.issued_actions += 500;
    assert_eq!(more_enemy_actions.actions_for_reward(0, true), run.summary.actions_for_reward(0, true));
    assert_ne!(more_enemy_actions.actions_for_reward(0, false), run.summary.actions_for_reward(0, false));
    let mut json = serde_json::to_value(&run.summary).unwrap();
    json.as_object_mut().unwrap().remove("issued_actions_by_side");
    let old: EpisodeSummary = serde_json::from_value(json).unwrap();
    assert_eq!(old.actions_for_reward(0, true), None);
    assert_eq!(old.actions_for_reward(0, false), Some(old.issued_actions));
}
#[test]
fn native_ticks_timeout_and_deterministic_traces() {
    let c = EpisodeConfig {
        max_ticks: 20,
        ..EpisodeConfig::default()
    };
    let a = run_episode(&c).unwrap();
    let b = run_episode(&c).unwrap();
    assert_eq!(a.summary.ticks, 20);
    assert!(a.summary.truncated);
    assert!(!a.summary.terminated);
    assert_eq!(a.decisions, b.decisions);
    assert_eq!(a.state_hashes, b.state_hashes);
    assert_eq!(a.decisions.len(), 42);
    assert_eq!(a.decisions.last().unwrap().tick, ach_core::Tick(20));
    assert!(
        a.decisions
            .iter()
            .filter(|d| d.tick.0 == 20)
            .all(|d| d.issued.is_empty())
    );
    assert!(a.summary.tiers.len() == 6);
    assert!(a.summary.issued_actions > 0);
}

#[test]
fn loaded_maps_require_whole_map_authority_until_constrained_routes_are_supported() {
    let c = EpisodeConfig {
        map_path: Some("not-read-before-authority-validation.json".into()),
        ..Default::default()
    };
    let error = c.validate().unwrap_err().to_string();
    assert!(error.contains("whole map"), "{error}");
    let mut catalog = EpisodeConfig {
        catalog_path: Some("custom-mover.json".into()),
        ..Default::default()
    };
    assert!(
        catalog
            .validate()
            .unwrap_err()
            .to_string()
            .contains("whole map")
    );
    for bot in &mut catalog.bots {
        bot.region.radius = 2000.0;
    }
    catalog.validate().unwrap();
}

#[test]
fn rally_must_be_on_the_map_even_if_the_authority_circle_contains_it() {
    let mut c = EpisodeConfig::default();
    c.bots[0].region.radius = 2000.0;
    c.bots[0].rally = ach_core::Point2::new(-10.0, 200.0);
    assert!(c.validate().unwrap_err().to_string().contains("rally"));
}

#[test]
fn logged_engine_actions_replay_without_controllers() {
    let c = EpisodeConfig {
        max_ticks: 50,
        ..Default::default()
    };
    let run = run_episode(&c).unwrap();
    assert_eq!(
        run.state_hashes,
        replay_actions(&c, &run.actions, run.summary.ticks).unwrap()
    );
}

#[test]
fn reachable_raid_has_a_real_objective_effect() {
    let mut c = EpisodeConfig {
        max_ticks: 600,
        ..Default::default()
    };
    c.bots[0].mission = ach_core::MissionKind::Raid;
    c.bots[0].region = ach_core::Region {
        center: ach_core::Point2::new(450.0, 230.0),
        radius: 450.0,
    };
    for b in &mut c.bots {
        b.deadline = ach_core::Tick(480);
        b.expires = ach_core::Tick(600);
    }
    let result = run_episode(&c).unwrap();
    assert!(result.summary.outcomes[0].success);
    assert!(result.summary.outcomes[1].losses > 0);
}

#[test]
fn hold_stays_inside_authority_during_real_engine_movement() {
    let c = EpisodeConfig::default();
    let run = run_episode(&c).unwrap();
    let mut world = build_world(&c).unwrap();
    let mut action = 0;
    for _ in 0..run.summary.ticks {
        world.observation(0).unwrap();
        world.observation(1).unwrap();
        while action < run.actions.len() && run.actions[action].apply_at_tick <= world.tick {
            world.enqueue_action(run.actions[action].clone());
            action += 1;
        }
        world.step();
        for (_, u) in world.entities.iter().filter(|(_, u)| u.owner == 0) {
            let p = ach_core::Point2::new(u.position.x, u.position.z);
            assert!(
                c.bots[0].region.contains(p),
                "authority boundary crossed at tick {}: {:?}",
                world.tick,
                p
            );
        }
    }
    assert!(run.summary.outcomes[0].success);
    assert_eq!(
        run.summary.outcomes[0].actor_status,
        ach_core::MissionStatus::Completed
    );
    assert_eq!(
        run.summary.outcomes[0].actor_reason,
        Some(ach_core::TerminalReason::ObjectiveMet)
    );
}

#[test]
fn late_reinforcement_is_not_counted_as_on_time_delivery() {
    // Fixed production-timing fixture, independent of contested example tuning.
    let mut c = EpisodeConfig::default();
    c.bots[0].request_reinforcement = true;
    c.spawns.push(SpawnConfig {
        name: None,
        side: 0,
        definition: "fixture-factory".into(),
        position: ach_core::Point2::new(100.0, 350.0),
        health_fraction: 1.0,
    });
    c.bots[0].delivery_deadline = Some(ach_core::Tick(124));
    let run = run_episode(&c).unwrap();
    assert!(run.jobs[0].as_ref().unwrap().late);
    assert!(run.summary.outcomes[0].delivered);
    let summary = serde_json::to_value(&run.summary).unwrap();
    assert_eq!(
        summary["outcomes"][0]["delivered_on_time"],
        serde_json::json!(false)
    );
}

#[test]
fn final_feedback_accounts_for_construction_through_the_exact_horizon() {
    use ach_core::*;
    let mut config = EpisodeConfig {
        max_ticks: 5,
        ..Default::default()
    };
    config.bots[0].request_reinforcement = true;
    config.spawns.push(SpawnConfig {
        name: None,
        side: 0,
        definition: "fixture-factory".into(),
        position: Point2::new(100.0, 350.0),
        health_fraction: 1.0,
    });
    let run = run_episode(&config).unwrap();
    let job = run.jobs[0].as_ref().unwrap();
    let final_decision = run
        .decisions
        .iter()
        .find(|d| d.side == 0 && d.tick.0 == 5)
        .unwrap();
    let final_spent = final_decision
        .feedback
        .production
        .iter()
        .find_map(|e| {
            if let ProductionEvent::Progress { spent, .. } = e {
                Some(*spent)
            } else {
                None
            }
        })
        .unwrap();
    assert!(final_spent.metal > 0.0);
    assert_eq!(job.spent, final_spent);
    assert!(final_decision.issued.is_empty());
}
