use ach_core::{MissionKind, MissionStatus, Point2, Tick};
use ach_minibar::{EpisodeConfig, build_world, replay_actions, run_episode};

fn protection_fixture(ticks: u64) -> EpisodeConfig {
    let mut json = serde_json::to_value(EpisodeConfig::default()).unwrap();
    json["max_ticks"] = ticks.into();
    json["mission_targets"] = serde_json::json!(["asset", "asset"]);
    json["spawns"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "name": "asset", "side": 0, "definition": "fixture-factory",
            "position": {"x": 120.0, "z": 350.0}
        }));
    let mut c: EpisodeConfig = serde_json::from_value(json).unwrap();
    c.bots[0].mission = MissionKind::Defend;
    c.bots[1].mission = MissionKind::Raid;
    for bot in &mut c.bots {
        bot.deadline = Tick(ticks);
        bot.expires = Tick(ticks + 10);
        bot.region.radius = 2000.0;
    }
    for sensor in &mut c.sensors {
        sensor.sight = 1000.0;
    }
    c
}

#[test]
fn protection_survives_intrusion_without_early_success() {
    let c = protection_fixture(12);
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.ticks, 12);
    assert!(run.summary.outcomes[0].success);
    assert!(!run.summary.outcomes[1].success);
    assert_eq!(
        run.summary.outcomes[0].actor_status,
        MissionStatus::Completed
    );
    assert!(
        run.decisions
            .iter()
            .filter(|d| d.side == 0 && d.tick.0 < 12)
            .all(|d| d
                .reports
                .iter()
                .all(|r| r.status != MissionStatus::Completed))
    );
    assert_eq!(
        run.state_hashes,
        replay_actions(&c, &run.actions, 12).unwrap()
    );
}

#[test]
fn asset_destruction_fails_protection_and_satisfies_named_raid() {
    let mut c = protection_fixture(120);
    c.spawns.last_mut().unwrap().health_fraction = 0.04;
    c.spawns[2].position = Point2::new(135.0, 350.0);
    c.spawns[3].position = Point2::new(140.0, 370.0);
    c.spawns[0].position = Point2::new(800.0, 100.0);
    c.spawns[1].position = Point2::new(800.0, 150.0);
    let run = run_episode(&c).unwrap();
    assert!(!run.summary.outcomes[0].success);
    assert!(run.summary.outcomes[1].success);
    assert_eq!(
        run.summary.outcomes[0].actor_reason,
        Some(ach_core::TerminalReason::TargetLost)
    );
    assert_eq!(
        run.summary.outcomes[0].protected_target_health_fraction,
        Some(0.0)
    );
    assert_eq!(
        run.summary.outcomes[0].protected_target_health_deficit,
        Some(0.04)
    );
    assert_eq!(
        run.summary.outcomes[0].losses, 0,
        "asset loss is not a combat casualty"
    );
}

#[test]
fn legacy_unnamed_defend_can_replay_but_cannot_start_new_episode() {
    let mut c = EpisodeConfig::default();
    c.bots[0].mission = MissionKind::Defend;
    build_world(&c).unwrap();
    replay_actions(&c, &[], 1).unwrap();
    assert!(
        run_episode(&c)
            .err()
            .unwrap()
            .to_string()
            .contains("target")
    );
}

#[test]
fn named_targets_reject_duplicate_missing_wrong_side_and_mobile_assets() {
    let mut json = serde_json::to_value(EpisodeConfig::default()).unwrap();
    json["mission_targets"] = serde_json::json!(["missing", null]);
    let c: EpisodeConfig = serde_json::from_value(json.clone()).unwrap();
    assert!(build_world(&c).is_err());
    json["spawns"][0]["name"] = "same".into();
    json["spawns"][1]["name"] = "same".into();
    let c: EpisodeConfig = serde_json::from_value(json).unwrap();
    assert!(build_world(&c).is_err());

    let mut c = protection_fixture(12);
    c.spawns.last_mut().unwrap().side = 1;
    assert!(build_world(&c).is_err());
    let mut c = protection_fixture(12);
    c.spawns.last_mut().unwrap().definition = "fixture-ranger".into();
    assert!(build_world(&c).is_err());
}

#[test]
fn side_one_later_deadline_is_not_cut_short_by_side_zero() {
    let mut c = protection_fixture(40);
    c.bots[0].deadline = Tick(30);
    c.bots[1].deadline = Tick(40);
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.ticks, 40);
}

#[test]
fn protection_result_is_fixed_at_its_deadline_while_later_raid_continues() {
    let mut c = protection_fixture(180);
    c.bots[0].deadline = Tick(12);
    c.spawns.last_mut().unwrap().health_fraction = 0.04;
    c.spawns[2].position = Point2::new(300.0, 350.0);
    c.spawns[3].position = Point2::new(300.0, 370.0);
    c.spawns[0].position = Point2::new(800.0, 100.0);
    c.spawns[1].position = Point2::new(800.0, 150.0);
    let run = run_episode(&c).unwrap();
    assert!(
        run.summary.outcomes[0].success,
        "asset survived its earlier protection deadline"
    );
    assert!(
        run.summary.outcomes[1].success,
        "later raid can still destroy the asset"
    );
}

#[test]
fn absent_optional_target_fields_preserve_legacy_serialization() {
    let value = serde_json::to_value(EpisodeConfig::default()).unwrap();
    assert!(value.get("mission_targets").is_none());
    assert!(value["spawns"][0].get("name").is_none());
}

#[test]
fn named_raid_reports_an_actionable_error_if_target_has_no_initial_legal_contact() {
    let mut c = protection_fixture(12);
    c.sensors[1].sight = 50.0;
    let error = run_episode(&c).err().unwrap().to_string();
    assert!(
        error.contains("named RAID target must be disclosed"),
        "{error}"
    );
}

#[test]
fn losing_all_defenders_does_not_end_survival_of_the_protected_asset() {
    let mut c = protection_fixture(12);
    c.spawns[0].health_fraction = 0.01;
    c.spawns[1].health_fraction = 0.01;
    c.spawns[0].position = Point2::new(400.0, 200.0);
    c.spawns[1].position = Point2::new(400.0, 230.0);
    c.spawns[2].position = Point2::new(420.0, 200.0);
    c.spawns[3].position = Point2::new(420.0, 230.0);
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.ticks, 12);
    assert_eq!(run.summary.outcomes[0].surviving_units, 0);
    assert!(run.summary.outcomes[0].success);
    assert_eq!(
        run.summary.outcomes[0].actor_status,
        MissionStatus::Completed
    );
}
