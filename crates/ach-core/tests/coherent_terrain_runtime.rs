//! Actual HierarchyBot decision integration; synthetic actor snapshots, no World.
use ach_core::{terrain::*, *};
use serde_json::{Value, json};
use std::sync::Arc;
fn scene() -> (BotConfig, ActorSnapshot) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(0), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        size,
        vec![],
    )));
    let profile = UnitProfile {
        name: "fighter".into(),
        health: 100.,
        cost: ResourceAmount::new(100., 100.),
        build_time: 1.,
        build_power: 0.,
        speed: 60.,
        range: 80.,
        damage: 10.,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius: 12.,
            ground_movement: true,
            acceleration: 60.,
            braking: 90.,
            turn_rate_degrees: 180.,
            nominal_dps: 10.,
            ..Default::default()
        },
    };
    s.profiles.insert(profile.name.clone(), profile);
    for id in 1..=3 {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fighter".into(),
            position: Point2::new(160., 280. + id as f32 * 56.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 80.,
            speed: 60.,
        });
        s.own_movement_classes.insert(UnitId(id), "BOT".into());
    }
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(900., 384.),
        identity: Some("fighter".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let mut config = BotConfig {
        mission: MissionKind::Raid,
        target: Some(UnitId(90)),
        platoon_policy: PlatoonPolicy::Direct,
        region: Region {
            center: Point2::new(512., 384.),
            radius: 700.,
        },
        rally: Point2::new(160., 384.),
        terrain_navigation: TerrainNavigation::Safer,
        deadline: Tick(2800),
        expires: Tick(3000),
        ..Default::default()
    };
    config.cadences.execution = 1;
    // Separate source-fixture gate: real MissionBook and ordinary movement must
    // be active BEFORE any new candidate/event assertion.
    fixture_precondition(&config, &s);
    (config, s)
}
fn fixture_precondition(config: &BotConfig, s: &ActorSnapshot) {
    let mut ordinary = config.clone();
    ordinary.coherent_terrain_execution = None;
    let step = HierarchyBot::new(ordinary)
        .unwrap()
        .step(s, &Default::default())
        .unwrap();
    assert!(
        step.decision
            .order_acks
            .iter()
            .any(|a| a.result == AckResult::Accepted),
        "fixture must pass real MissionBook gate"
    );
    assert_eq!(
        step.decision.mission.as_ref().map(|m| (m.kind, m.target)),
        Some((MissionKind::Raid, Some(UnitId(90))))
    );
    let movers = step
        .commands
        .iter()
        .filter_map(|p| {
            if let CoreCommand::CombatIntent {
                unit,
                destination: Some(_),
                ..
            } = p.command
            {
                Some(unit)
            } else {
                None
            }
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        movers,
        std::collections::BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]),
        "ordinary Default must emit full named movement group"
    );
}
fn enabled(config: &BotConfig, choice: &str) -> BotConfig {
    let mut v = serde_json::to_value(config).unwrap();
    v["coherent_terrain_execution"] = json!({"choice":choice});
    serde_json::from_value(v).unwrap()
}
fn row(step: &BotStep) -> Value {
    let event=step.decision.events.iter().find(|e|e.event=="coherent_terrain_execution").unwrap_or_else(||panic!("actual runtime must consume complete coherent transaction: events={:?},commands={:?},mission={:?}",step.decision.events,step.commands,step.decision.mission));
    serde_json::from_str(&event.detail).unwrap()
}
#[test]
fn runtime_prepares_one_complete_three_member_choice_and_masks_refusal() {
    let (config, s) = scene();
    let mut bot = HierarchyBot::new(enabled(&config, "shortest")).unwrap();
    let step = bot.step(&s, &Default::default()).unwrap();
    let r = row(&step);
    assert_eq!(r["schema"], "ach-coherent-terrain-execution-v1");
    assert_eq!(r["members"], json!([1, 2, 3]));
    assert_eq!(r["inputs"].as_array().unwrap().len(), 92);
    assert_eq!(r["mask"][4], false);
    assert_eq!(
        numeric_ids(r["original_order"].clone()),
        serde_json::to_value(step.decision.mission.as_ref().unwrap()).unwrap()
    );
    assert_eq!(r["requested"], "shortest");
    assert!(r["prepared"].as_array().unwrap().len() >= 1);
}
#[test]
fn matched_route_choices_share_search_and_refresh_schedule_on_second_frame() {
    let (config, mut s) = scene();
    let mut a = HierarchyBot::new(enabled(&config, "shortest")).unwrap();
    let mut b = HierarchyBot::new(enabled(&config, "safer")).unwrap();
    for tick in [0, 1, 90, 91] {
        s.tick = Tick(tick);
        if tick == 1 {
            s.contacts[0].position.z += 32.;
        }
        let x = a.step(&s, &Default::default()).unwrap();
        let y = b.step(&s, &Default::default()).unwrap();
        let x = row(&x);
        let y = row(&y);
        if tick == 0 {
            assert!(
                x["paired_searches"].as_u64().unwrap() > 0,
                "must exercise real shared searches"
            );
            assert_eq!(x["mask"][1], true);
            assert_eq!(x["mask"][2], true);
            assert_eq!(x["paired_hashes"].as_array().unwrap().len(), 3);
        }
        assert_eq!(x["paired_searches"], y["paired_searches"]);
        assert_eq!(x["paired_refresh"], y["paired_refresh"]);
        assert_eq!(x["members"], y["members"]);
        assert_eq!(x["paired_hashes"], y["paired_hashes"]);
    }
}
#[test]
fn explicit_default_preserves_actual_pipeline_commands_quality_focus_and_witnesses() {
    let (config, mut s) = scene();
    let mut a = HierarchyBot::new(config.clone()).unwrap();
    let mut b = HierarchyBot::new(enabled(&config, "default")).unwrap();
    for tick in [0, 1, 90, 91] {
        s.tick = Tick(tick);
        let x = a.step(&s, &Default::default()).unwrap();
        let mut y = b.step(&s, &Default::default()).unwrap();
        assert_eq!(row(&y)["selected"], "default");
        y.decision
            .events
            .retain(|e| e.event != "coherent_terrain_execution");
        assert_eq!(
            x, y,
            "diagnostic Default must retain actual configured pipeline"
        );
    }
}
#[test]
fn omitted_and_null_choice_are_byte_identical_and_conflicting_old_settings_are_refused() {
    let (config, s) = scene();
    let mut wire = serde_json::to_value(&config).unwrap();
    wire["coherent_terrain_execution"] = Value::Null;
    let null: BotConfig = serde_json::from_value(wire).unwrap();
    assert_eq!(
        serde_json::to_string(&config).unwrap(),
        serde_json::to_string(&null).unwrap()
    );
    let a = HierarchyBot::new(config.clone())
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let b = HierarchyBot::new(null)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    assert_eq!(a, b);
    let mut c = enabled(&config, "shortest");
    c.terrain_route_pin = terrain_navigation::TerrainRoutePin::Safer;
    assert!(
        HierarchyBot::new(c).is_err(),
        "single-unit pin must not compose into group choice"
    );
    let mut c = enabled(&config, "station");
    c.terrain_station_choice = terrain_station_capture::TerrainStationChoice::Station;
    assert!(
        HierarchyBot::new(c).is_err(),
        "old independent station force conflicts with complete choice"
    );
}

#[test]
fn identical_prepared_whole_group_commands_never_earn_an_effective_choice() {
    let (config, mut s) = scene();
    let mut unarmed = s.profiles["fighter"].clone();
    unarmed.name = "unarmed".into();
    unarmed.range = 0.;
    unarmed.damage = 0.;
    unarmed.combat.nominal_dps = 0.;
    s.profiles.insert("unarmed".into(), unarmed);
    s.contacts[0].identity = Some("unarmed".into());
    let mut bot = HierarchyBot::new(enabled(&config, "safer")).unwrap();
    let step = bot.step(&s, &Default::default()).unwrap();
    let r = row(&step);
    assert_eq!(
        r["effective_choice"], false,
        "relabeling identical full-group commands is not an execution choice"
    );
    let actual: Vec<_> = step
        .commands
        .iter()
        .filter(|p| [UnitId(1), UnitId(2), UnitId(3)].contains(&p.command.unit()))
        .cloned()
        .collect();
    assert_eq!(
        numeric_ids(r["finally_issued"].clone()),
        serde_json::to_value(actual).unwrap()
    );
}
#[test]
fn default_preparation_does_not_install_unselected_state_when_option_is_removed() {
    let (config, mut s) = scene();
    let mut a = HierarchyBot::new(config.clone()).unwrap();
    let mut b = HierarchyBot::new(enabled(&config, "default")).unwrap();
    let x = a.step(&s, &Default::default()).unwrap();
    let mut y = b.step(&s, &Default::default()).unwrap();
    row(&y);
    y.decision
        .events
        .retain(|e| e.event != "coherent_terrain_execution");
    assert_eq!(x, y);
    b.config = config;
    for tick in [1, 90, 91] {
        s.tick = Tick(tick);
        assert_eq!(
            a.step(&s, &Default::default()).unwrap(),
            b.step(&s, &Default::default()).unwrap(),
            "unselected executor state escaped preparation"
        );
    }
}

fn numeric_ids(mut value: Value) -> Value {
    fn visit(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for (key, value) in fields {
                    if ["id", "squad", "target", "proposal_id", "unit", "threat"]
                        .contains(&key.as_str())
                    {
                        if let Some(id) = value.as_str().and_then(|s| s.parse::<u64>().ok()) {
                            *value = json!(id);
                            continue;
                        }
                    }
                    visit(value)
                }
            }
            Value::Array(items) => items.iter_mut().for_each(visit),
            _ => {}
        }
    }
    visit(&mut value);
    value
}

#[test]
fn unknown_class_or_public_inventory_masks_whole_alternatives_without_faking_refusal() {
    for missing_class in [true, false] {
        let (config, mut s) = scene();
        if missing_class {
            s.own_movement_classes.remove(&UnitId(2));
        } else {
            s.known_static_blockers = None;
        }
        let baseline = HierarchyBot::new(config.clone())
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        let mut on = HierarchyBot::new(enabled(&config, "shortest"))
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        let r = row(&on);
        assert_eq!(
            r["mask"].as_array().unwrap()[1..],
            json!([false, false, false, false]).as_array().unwrap()[..]
        );
        assert_eq!(r["selected"], "default");
        assert_eq!(r["effective_choice"], false);
        on.decision
            .events
            .retain(|e| e.event != "coherent_terrain_execution");
        assert_eq!(
            baseline, on,
            "unknown diagnostic geometry must retain actual Default control"
        );
    }
}
#[test]
fn runtime_rechecks_conflicting_old_pin_after_public_config_mutation() {
    let (config, s) = scene();
    let mut bot = HierarchyBot::new(enabled(&config, "shortest")).unwrap();
    bot.config.terrain_route_pin = terrain_navigation::TerrainRoutePin::Safer;
    assert!(
        bot.step(&s, &Default::default()).is_err(),
        "a later single-unit forced pin must not bypass group validation"
    );
}

#[test]
fn explicit_default_keeps_each_actual_configured_navigation_mode() {
    for mode in [
        TerrainNavigation::Off,
        TerrainNavigation::Shortest,
        TerrainNavigation::Safer,
    ] {
        let (mut config, mut s) = scene();
        config.terrain_navigation = mode;
        let mut a = HierarchyBot::new(config.clone()).unwrap();
        let mut b = HierarchyBot::new(enabled(&config, "default")).unwrap();
        for tick in [0, 1, 91] {
            s.tick = Tick(tick);
            let x = a.step(&s, &Default::default()).unwrap();
            let mut y = b.step(&s, &Default::default()).unwrap();
            assert_eq!(row(&y)["selected"], "default");
            y.decision
                .events
                .retain(|e| e.event != "coherent_terrain_execution");
            assert_eq!(x, y, "actual configured navigation mode {mode:?} changed");
        }
    }
}

#[test]
fn persisted_refusal_state_cannot_be_hidden_by_clearing_public_config() {
    let (config, s) = scene();
    let first = HierarchyBot::new(config.clone())
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let mission = first.decision.mission.as_ref().unwrap();
    let token = first
        .decision
        .ownership
        .iter()
        .find(|r| r.unit == UnitId(1))
        .unwrap();
    let mut wire = serde_json::to_value(&config).unwrap();
    wire["terrain_refusal"] = json!({"unit":1,"mission":mission.key(),"parent":mission.parent,"owner":token.owner,"epoch":token.epoch,"starts":1,"until":20});
    let configured: BotConfig = serde_json::from_value(wire).unwrap();
    let mut bot = HierarchyBot::new(configured).unwrap();
    bot.config = enabled(&config, "shortest");
    assert!(
        bot.step(&s, &Default::default()).is_err(),
        "the persisted finite refusal lifecycle must remain excluded even after its public config is cleared"
    );
}
