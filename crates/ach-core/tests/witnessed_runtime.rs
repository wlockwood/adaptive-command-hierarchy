use ach_core::*;

fn configured(enabled: bool) -> BotConfig {
    let mut value = serde_json::to_value(BotConfig::default()).unwrap();
    value["destruction_evidence"] = serde_json::json!(if enabled { "witnessed" } else { "off" });
    let mut config: BotConfig = serde_json::from_value(value).unwrap();
    config.mission = MissionKind::Raid;
    config.target = Some(UnitId(99));
    config.deadline = Tick(8);
    config.expires = Tick(12);
    config
}

fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024.0, 512.0));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(200.0, 200.0),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 180.0,
        speed: 50.0,
    });
    if tick == 0 {
        s.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(250.0, 200.0),
            identity: Some("enemy".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    s
}

fn destruction(tick: u64) -> AdapterFeedback {
    serde_json::from_value(serde_json::json!({
        "commands": [], "production": [],
        "destructions": [{"victim":99,"tick":tick,"position":{"x":250.0,"z":200.0},"role":"factory"}]
    })).unwrap()
}

#[test]
fn witnessed_feedback_is_opt_in_and_retained_between_platoon_reports() {
    assert!(
        serde_json::to_value(BotConfig::default())
            .unwrap()
            .get("destruction_evidence")
            .is_none()
    );
    for enabled in [false, true] {
        let mut bot = HierarchyBot::new(configured(enabled)).unwrap();
        bot.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
        bot.step(&snapshot(1), &destruction(1)).unwrap();
        assert!(
            !bot.status().terminal(),
            "wait for the ordinary platoon report"
        );
        bot.step(&snapshot(6), &AdapterFeedback::default()).unwrap();
        assert_eq!(bot.status() == MissionStatus::Completed, enabled);
        if enabled {
            assert_eq!(bot.status_reason(), Some(TerminalReason::ObjectiveMet));
        }
    }
}

#[test]
fn last_tick_witness_is_consumed_by_final_observation() {
    let mut bot = HierarchyBot::new(configured(true)).unwrap();
    bot.step(&snapshot(0), &AdapterFeedback::default()).unwrap();
    let final_record = bot.observe_final(&snapshot(8), &destruction(8)).unwrap();
    assert_eq!(bot.status(), MissionStatus::Completed);
    assert!(
        final_record
            .reports
            .iter()
            .any(|r| r.terminal_reason == Some(TerminalReason::ObjectiveMet))
    );
    assert!(final_record.issued.is_empty());
    assert!(
        final_record
            .reports
            .iter()
            .any(|r| r.status == MissionStatus::Completed && r.basis == Basis::Rule),
        "witnessed objective proof must not be labeled a heuristic estimate"
    );
}
