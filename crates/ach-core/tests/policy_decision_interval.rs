use ach_core::{platoon_policy::*, *};

fn raid_region() -> Region {
    Region {
        center: Point2::new(600.0, 250.0),
        radius: 800.0,
    }
}

fn pincer_or_alternating_model(pincer_bias: f32) -> policy::DensePolicy {
    let mut model = new_model(0).unwrap();
    let stride = INPUT_NAMES.len() + 1;
    // Output row 2 is Pincer, row 0 is Direct; bias index = row * stride.
    model.parameters[0] = 1.0;
    model.parameters[2 * stride] = pincer_bias;
    model
}

fn snapshot(tick: u64, alive_units: usize, own_x: f32) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1200.0, 600.0));
    for i in 0..alive_units {
        s.units.push(OwnUnit {
            id: UnitId(i as u64 + 1),
            definition: "own".into(),
            position: Point2::new(own_x + i as f32 * 40.0, 250.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 200.0,
            speed: 50.0,
        });
    }
    s.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(700.0, 250.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 32.0,
    });
    s
}

#[test]
fn default_config_omits_interval_and_zero_interval_is_rejected() {
    let cfg = BotConfig::default();
    assert_eq!(cfg.policy_decision_interval, None);
    let json = serde_json::to_string(&cfg).unwrap();
    assert!(!json.contains("policy_decision_interval"));
    let decoded: BotConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.policy_decision_interval, None);

    let mut invalid = BotConfig {
        platoon_policy: PlatoonPolicy::Learned,
        platoon_model: Some(new_model(0).unwrap()),
        policy_decision_interval: Some(0),
        ..Default::default()
    };
    assert_eq!(
        HierarchyBot::new(invalid.clone()).err(),
        Some(CoreError::InvalidInput)
    );
    invalid.platoon_policy = PlatoonPolicy::Coordinated;
    invalid.platoon_model = None;
    assert_eq!(
        HierarchyBot::new(invalid).err(),
        Some(CoreError::InvalidInput)
    );
}

#[test]
fn policy_decision_interval_spaces_queries_holds_plan_and_requeries_when_masked() {
    let base = BotConfig {
        mission: MissionKind::Raid,
        doctrine: Doctrine::Raid,
        region: raid_region(),
        deadline: Tick(600),
        expires: Tick(700),
        initial_squad_size: 1,
        platoon_policy: PlatoonPolicy::Learned,
        platoon_model: Some(pincer_or_alternating_model(0.8)),
        policy_sampling: Some(PolicySamplingConfig { seed: 42 }),
        policy_trace: true,
        raid_plan_mask: RaidPlanMask::AssaultOnly,
        ..Default::default()
    };

    let mut direct_base = base.clone();
    direct_base.platoon_model = Some(pincer_or_alternating_model(-0.8));

    let mut dense_bot = HierarchyBot::new(direct_base.clone()).unwrap();
    let mut dense_ticks = Vec::new();
    for tick in 0..=240 {
        let step = dense_bot
            .step(&snapshot(tick, 2, 120.0), &Default::default())
            .unwrap();
        if let Some(dec) = step.policy_decision {
            dense_ticks.push(dec.tick.0);
        }
    }
    assert_eq!(dense_ticks.len(), 41);

    let mut spaced_cfg = direct_base;
    spaced_cfg.policy_decision_interval = Some(90);
    let mut spaced_bot = HierarchyBot::new(spaced_cfg).unwrap();
    let mut spaced_decisions = Vec::new();
    let mut plan_events = Vec::new();
    for tick in 0..=240 {
        // Move close to contact after tick 12 so planner stage progresses before tick 90.
        let own_x = if tick >= 12 { 650.0 } else { 120.0 };
        let step = spaced_bot
            .step(&snapshot(tick, 2, own_x), &Default::default())
            .unwrap();
        if let Some(dec) = step.policy_decision {
            spaced_decisions.push(dec);
        }
        for ev in &step.decision.events {
            if ev.event == "platoon_plan" {
                plan_events.push((tick, ev.detail.clone()));
            }
        }
    }
    let spaced_ticks: Vec<u64> = spaced_decisions.iter().map(|d| d.tick.0).collect();
    assert_eq!(spaced_ticks, vec![0, 90, 180]);
    assert!(
        plan_events
            .iter()
            .any(|(t, detail)| *t > 0 && *t < 90 && detail.contains("\"stage\"")),
        "planner stage progression should continue between macro queries: {plan_events:?}"
    );
    // Between tick 0 and tick 90, held plan never reverted to Coordinated/Screen.
    let first_action = ACTION_NAMES[spaced_decisions[0].action];
    assert!(
        plan_events
            .iter()
            .filter(|(t, _)| *t < 90)
            .all(|(_, detail)| detail.contains(&format!("\"plan\":\"{first_action}\""))),
        "held plan must persist between queries: {plan_events:?}"
    );

    // Force Pincer (2 squads) and drop to 1 live squad at tick 96: must re-query early!
    let mut masked_cfg = base;
    masked_cfg.platoon_model = Some(pincer_or_alternating_model(8.0));
    masked_cfg.policy_sampling = None;
    masked_cfg.policy_decision_interval = Some(90);
    let mut bot = HierarchyBot::new(masked_cfg).unwrap();
    let mut query_ticks = Vec::new();
    for tick in 0..=102 {
        let alive = if tick >= 96 { 1 } else { 2 };
        let step = bot
            .step(&snapshot(tick, alive, 120.0), &Default::default())
            .unwrap();
        if let Some(dec) = step.policy_decision {
            if tick == 96 {
                assert!(!dec.mask[2], "Pincer should be masked with 1 squad");
                assert_ne!(dec.action, 2);
            }
            query_ticks.push(dec.tick.0);
        }
    }
    assert_eq!(query_ticks, vec![0, 90, 96]);
}
