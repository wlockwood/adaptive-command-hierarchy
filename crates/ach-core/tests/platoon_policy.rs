use ach_core::{platoon_policy::*, *};
use std::collections::BTreeMap;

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
