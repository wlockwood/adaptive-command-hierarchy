use ach_core::{platoon_policy::*, *};
use std::collections::BTreeMap;

fn v2_value(model: &ach_core::policy::DensePolicy, inputs: &[f32], name: &str) -> f32 {
    inputs[model.input_names.iter().position(|n| n == name).unwrap()]
}

fn physical_profile(name: &str, role: UnitRole, health: f32, dps: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health,
        cost: Default::default(),
        build_time: 0.0,
        build_power: 0.0,
        speed: 50.0,
        range: 200.0,
        damage: dps,
        role,
        build_options: vec![],
        combat: CombatProfile {
            radius: 10.0,
            nominal_dps: dps,
            ..Default::default()
        },
    }
}

#[test]
fn v2_strength_does_not_invent_radar_health_or_count_factories_and_catalog_only_units() {
    let (mut order, mut s, members) = state();
    let model = new_model_v2(0).unwrap();
    order.target = Some(UnitId(50));
    s.profiles.insert(
        "own".into(),
        physical_profile("own", UnitRole::Combat, 100.0, 20.0),
    );
    s.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(300.0, 200.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 20.0,
    });
    let unknown = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    s.profiles.insert(
        "enemy".into(),
        physical_profile("enemy", UnitRole::Combat, 200.0, 30.0),
    );
    assert_eq!(
        unknown,
        model_features(&model, &order, &s, &members, Default::default()).unwrap()
    );
    s.contacts[0].identity = Some("enemy".into());
    let identified = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(
        v2_value(&model, &identified, "local_known_enemy_health_share"),
        0.0
    );
    assert!((v2_value(&model, &identified, "local_known_enemy_dps_share") - 0.6).abs() < 1e-6);
    s.contacts[0].health_fraction = Some(0.5);
    s.contacts[0].visibility = Visibility::LineOfSight;
    let observed = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert!(
        (v2_value(&model, &observed, "local_known_enemy_health_share") - 100.0 / 175.0).abs()
            < 1e-6
    );
    s.profiles.get_mut("enemy").unwrap().role = UnitRole::Factory;
    let factory = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(
        v2_value(&model, &factory, "local_known_enemy_health_share"),
        0.0
    );
    assert_eq!(
        v2_value(&model, &factory, "local_known_enemy_dps_share"),
        0.0
    );
}

#[test]
fn v2_upgrade_preserves_linear_and_hidden_logits_and_exact_legacy_prefix() {
    let (order, s, members) = state();
    for hidden in [0, 8] {
        let mut old = new_model(hidden).unwrap();
        for (i, p) in old.parameters.iter_mut().enumerate() {
            *p = ((i % 19) as f32 - 9.0) * 0.017;
        }
        let upgraded = upgrade_model_v2(&old).unwrap();
        assert_eq!(upgraded.input_names.len(), 64);
        let old_x = features(&order, &s, &members, Default::default());
        let new_x = model_features(&upgraded, &order, &s, &members, Default::default()).unwrap();
        assert_eq!(&new_x[..43], &old_x);
        assert_eq!(
            old.logits(&old_x).unwrap(),
            upgraded.logits(&new_x).unwrap()
        );
        assert_eq!(
            old.choose(&old_x, &[true; 4]),
            upgraded.choose(&new_x, &[true; 4])
        );
        assert_eq!(
            model_features(&old, &order, &s, &members, Default::default()).unwrap(),
            old_x
        );
        for scale in [-1.0, 0.0, 0.2, 1.0] {
            let mut inputs = new_x.clone();
            inputs.iter_mut().skip(43).for_each(|v| *v = scale);
            assert_eq!(
                old.logits(&old_x).unwrap(),
                upgraded.logits(&inputs).unwrap()
            );
        }
        let mut changed = upgraded.clone();
        changed.input_names.swap(43, 44);
        assert_eq!(validate_model(&changed), Err(CoreError::UnsupportedSchema));
        assert!(model_features(&changed, &order, &s, &members, Default::default()).is_err());
    }
}

#[test]
fn v2_target_geometry_and_health_follow_only_disclosed_facts() {
    let (mut order, mut s, members) = state();
    let model = new_model_v2(0).unwrap();
    order.target = Some(UnitId(50));
    let absent = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(v2_value(&model, &absent, "target_position_known"), 0.0);
    s.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(500.0, 250.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 32.0,
    });
    let radar = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(v2_value(&model, &radar, "target_position_known"), 1.0);
    assert_eq!(v2_value(&model, &radar, "target_current_los"), 0.0);
    assert_eq!(v2_value(&model, &radar, "target_health_known"), 0.0);
    assert_eq!(
        v2_value(&model, &radar, "local_known_enemy_health_share"),
        0.0
    );
    assert_eq!(v2_value(&model, &radar, "local_known_enemy_dps_share"), 0.0);
    s.contacts[0].position.x += 200.0;
    let moved = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert!(
        v2_value(&model, &moved, "target_dx_map_fraction")
            > v2_value(&model, &radar, "target_dx_map_fraction")
    );
    s.contacts[0].visibility = Visibility::Remembered;
    s.contacts[0].health_fraction = Some(0.5);
    let remembered = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(v2_value(&model, &remembered, "target_health_known"), 0.0);
    assert_eq!(
        v2_value(&model, &remembered, "remembered_contact_fraction"),
        1.0
    );
}

#[test]
fn v2_measures_effective_sight_lag_and_physical_spacing() {
    let (mut order, mut s, mut members) = state();
    let model = new_model_v2(0).unwrap();
    order.target = Some(UnitId(50));
    s.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(500.0, 200.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let mut slow = s.units[0].clone();
    slow.id = UnitId(2);
    slow.speed = 5.0;
    slow.position.x = 110.0;
    s.units.push(slow);
    members.get_mut(&SquadId(1)).unwrap().push(UnitId(2));
    s.own_sight_ranges.insert(UnitId(1), 450.0);
    s.own_sight_ranges.insert(UnitId(2), 50.0);
    let x = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(v2_value(&model, &x, "own_sight_known_fraction"), 1.0);
    assert_eq!(v2_value(&model, &x, "own_geometric_witness_fraction"), 0.5);
    assert!(v2_value(&model, &x, "best_geometric_witness_slack_512") > 0.0);
    assert!(v2_value(&model, &x, "arrival_eta_spread_60_seconds") > 0.5);
    assert_eq!(v2_value(&model, &x, "arrival_lag_fraction"), 0.5);
    // Unknown physical radii do not fabricate a surface-clearance measurement.
    assert_eq!(v2_value(&model, &x, "min_pair_surface_clearance_256"), 0.0);
    assert_eq!(v2_value(&model, &x, "close_pair_surface_fraction"), 0.0);
    s.profiles.insert(
        "own".into(),
        physical_profile("own", UnitRole::Combat, 100.0, 20.0),
    );
    let physical = model_features(&model, &order, &s, &members, Default::default()).unwrap();
    assert_eq!(
        v2_value(&model, &physical, "min_pair_surface_clearance_256"),
        -10.0 / 256.0
    );
    assert_eq!(
        v2_value(&model, &physical, "close_pair_surface_fraction"),
        1.0
    );
}

fn state() -> (MissionOrder, ActorSnapshot, BTreeMap<SquadId, Vec<UnitId>>) {
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(600),
        Region {
            center: Point2::new(600.0, 250.0),
            radius: 700.0,
        },
    );
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000.0, 500.0));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(100.0, 200.0),
        health: 75.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 200.0,
        speed: 50.0,
    });
    (order, s, BTreeMap::from([(SquadId(1), vec![UnitId(1)])]))
}

#[test]
fn features_are_named_bounded_goal_conditioned_and_never_enrich_unknown_contacts() {
    let (mut order, mut s, members) = state();
    s.contacts.push(Contact {
        id: UnitId(50),
        position: Point2::new(500.0, 250.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 32.0,
    });
    let before = features(&order, &s, &members, Default::default());
    assert_eq!(before.len(), INPUT_NAMES.len());
    assert!(
        before
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    );
    assert_eq!(before[10], 1.0);
    assert_eq!(before[11], 0.75);
    assert_eq!(before[14], 0.0);
    assert_eq!(before[15], 0.0);
    // Adding a public catalog entry cannot identify an anonymous radar blip.
    s.profiles.insert(
        "hidden-long-range".into(),
        UnitProfile {
            name: "hidden-long-range".into(),
            health: 9000.0,
            cost: Default::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 999.0,
            range: 900.0,
            damage: 1000.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    assert_eq!(before, features(&order, &s, &members, Default::default()));
    s.contacts[0].visibility = Visibility::Remembered;
    assert_eq!(features(&order, &s, &members, Default::default())[9], 0.0);
    order.kind = MissionKind::Withdraw;
    let withdrawal = features(&order, &s, &members, Default::default());
    assert_eq!(withdrawal[1], 1.0);
    assert_eq!(withdrawal[4], 0.0);
}

#[test]
fn masks_expose_dwell_and_withdrawal_and_model_schema_is_exact() {
    let (mut order, mut s, _) = state();
    let context = PlatoonPolicyContext {
        plan: Some(2),
        plan_started: Tick(10),
        ..Default::default()
    };
    s.tick = Tick(69);
    assert_eq!(
        action_mask(&order, &s, context),
        [false, false, true, false]
    );
    s.tick = Tick(70);
    assert_eq!(action_mask(&order, &s, context), [true; 4]);
    order.kind = MissionKind::Withdraw;
    assert_eq!(
        action_mask(&order, &s, context),
        [false, false, false, true]
    );
    let mut model = new_model(0).unwrap();
    validate_model(&model).unwrap();
    model.input_names.swap(0, 1);
    assert_eq!(validate_model(&model), Err(CoreError::UnsupportedSchema));
}

#[test]
fn lifecycle_overrides_force_regroup_even_during_another_plans_dwell() {
    let (mut order, mut s, _) = state();
    let context = PlatoonPolicyContext {
        plan: Some(0),
        ..Default::default()
    };
    s.tick = order.deadline;
    assert_eq!(
        action_mask(&order, &s, context),
        [false, false, false, true]
    );
    s.tick = Tick(0);
    order.kind = MissionKind::Defend;
    order.target = Some(UnitId(99));
    assert_eq!(
        action_mask(&order, &s, context),
        [false, false, false, true]
    );
    let mut asset = s.units[0].clone();
    asset.id = UnitId(99);
    s.units.push(asset);
    assert_eq!(
        action_mask(&order, &s, context),
        [true, false, false, false]
    );
    s.units[1].active = false;
    assert_eq!(
        action_mask(&order, &s, context),
        [false, false, false, true]
    );
}

#[test]
fn learned_configuration_requires_a_compatible_model_before_runtime_starts() {
    let config: BotConfig =
        serde_json::from_value(serde_json::json!({"platoon_policy":"learned"})).unwrap();
    assert!(HierarchyBot::new(config).is_err());
    let config: BotConfig = serde_json::from_value(
        serde_json::json!({"platoon_policy":"learned","platoon_model":new_model(0).unwrap()}),
    )
    .unwrap();
    assert!(HierarchyBot::new(config).is_ok());
}

#[test]
fn an_authorized_mission_revision_does_not_inherit_the_previous_plan_dwell_mask() {
    let (mut order, mut s, _) = state();
    order.kind = MissionKind::Hold;
    let mut model = new_model(0).unwrap();
    let stride = INPUT_NAMES.len() + 1;
    model.parameters[0] = 1.0; // Direct under the original HOLD.
    model.parameters[stride + 1 + 2] = 10.0; // Screen once the goal becomes DELAY.
    let mut bot = HierarchyBot::new(BotConfig {
        mission: MissionKind::Hold,
        doctrine: Doctrine::Sacrifice,
        region: order.region,
        platoon_policy: PlatoonPolicy::Learned,
        platoon_model: Some(model),
        ..Default::default()
    })
    .unwrap();
    s.units[0].health = 20.0;
    s.contacts.push(Contact {
        id: UnitId(20),
        position: Point2::new(450.0, 250.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 32.0,
    });
    let first = bot.step(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .events
            .iter()
            .filter(|e| e.event == "platoon_plan")
            .any(
                |e| serde_json::from_str::<serde_json::Value>(&e.detail).unwrap()["plan"]
                    == "direct"
            )
    );
    s.tick = Tick(30);
    let revised = bot.step(&s, &Default::default()).unwrap();
    assert_eq!(
        revised.decision.mission.as_ref().unwrap().kind,
        MissionKind::Delay
    );
    assert!(
        revised
            .decision
            .events
            .iter()
            .filter(|e| e.event == "platoon_plan")
            .any(
                |e| serde_json::from_str::<serde_json::Value>(&e.detail).unwrap()["plan"]
                    == "screen"
            ),
        "old plan dwell must not constrain a new mission revision"
    );
}
