// Included in adaptive_runner::tests to reuse its actual immutable-map Host fixture.
fn reposition_wake_fixture(tick: u64) -> (OpeningHost, ActorSnapshot, OpeningBuildStep) {
    let mut h = host();
    h.operations = None;
    h.macro_planner = None;
    h.builder_work = false;
    h.economic = Some(Default::default());
    h.home = Point2::new(640., 768.);
    let mut s = ActorSnapshot::empty(
        0,
        Tick(tick),
        Point2::new(h.siting.map.width, h.siting.map.depth),
    );
    s.resources = ResourceAmount::new(10000., 100000.);
    for d in h.siting.catalog.definitions() {
        let profile = crate::observation::profile(d);
        s.profiles.insert(profile.name.clone(), profile);
    }
    let d = h.siting.catalog.get_by_name("armcom").unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armcom".into(),
        position: Point2::new(640., 768.),
        health: d.health,
        max_health: d.health,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed: d.movement.max_speed,
    });
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
    s.own_movement_classes
        .insert(UnitId(1), d.strategic.movement_class.clone().unwrap());
    s.known_static_blockers = Some(crate::terrain_knowledge::static_blocker_inventory(
        &h.siting.map,
    ));
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap());
    let step = OpeningBuildStep {
        kind: OpeningStepKind::Build,
        definition: "armsolar".into(),
        position: s.units[0].position,
        facing: BuildFacing::East,
        deadline_ticks: 900,
        producer_definition: Some("armcom".into()),
        require_previous_productive: false,
        after: Some(vec![]),
        siting: None,
        not_before_tick: None,
    };
    h.plans = vec![step.clone()];
    h.submitted.clear();
    h.initial_plan_len = 1;
    (h, s, step)
}
fn reposition_wake_observation(tick: u64) -> StrategyObservation {
    StrategyObservation {
        tick,
        side: 0,
        map_size: Vec2::new(4096., 4096.),
        metal: Default::default(),
        energy: Default::default(),
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    }
}
fn reposition_wake_poll(
    controller: &mut StrategyController<OpeningHost>,
    s: ActorSnapshot,
) -> Vec<minibar::strategy::QueuedAction> {
    let tick = s.tick.0;
    controller.strategy_mut().snapshot = Some(s);
    controller.poll(&reposition_wake_observation(tick))
}
fn reposition_wake_moves(actions: &[minibar::strategy::QueuedAction]) -> usize {
    actions
        .iter()
        .filter(|a| matches!(a.action, minibar::strategy::StrategyAction::Move { .. }))
        .count()
}
#[test]
fn reposition_wake_actual_host_moves_on_first_off_cadence_status() {
    let (h, s, _) = reposition_wake_fixture(16);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        c.strategy().last_site_status.get(&0),
        Some(&super::super::super::ConstructionSiteStatus::NeedsReposition)
    );
    assert_eq!(reposition_wake_moves(&actions), 1);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a.action, minibar::strategy::StrategyAction::Build { .. }))
    );
    assert!(c.strategy().bridge.jobs().next().is_none());
    assert_eq!(
        c.strategy().ledger.used(AuthorizationId(1)),
        ResourceAmount::default()
    );
}
#[test]
fn reposition_wake_duplicate_status_does_not_emit_again_until_periodic_fallback() {
    let (h, mut s, _) = reposition_wake_fixture(16);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert_eq!(
        reposition_wake_moves(&reposition_wake_poll(&mut c, s.clone())),
        1
    );
    s.tick = Tick(17);
    assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    s.tick = Tick(30);
    assert_eq!(reposition_wake_moves(&reposition_wake_poll(&mut c, s)), 1);
    assert!(c.strategy().error.is_none());
}
#[test]
fn reposition_wake_stale_host_snapshot_is_rejected_before_emission() {
    let (h, s, _) = reposition_wake_fixture(16);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    reposition_wake_poll(&mut c, s.clone());
    let mut stale = s;
    stale.tick = Tick(15);
    c.strategy_mut().snapshot = Some(stale);
    assert!(c.poll(&reposition_wake_observation(17)).is_empty());
    assert!(c.strategy().error.is_some());
}
#[test]
fn reposition_wake_cancels_retained_utility_before_safe_move_once() {
    let (mut h, s, _) = reposition_wake_fixture(16);
    h.utility.insert(
        UnitId(1),
        (
            super::super::super::BuilderWorkChoice {
                work: BuilderWorkKind::Assist { target: UnitId(77) },
                destination: None,
                reason: "retained utility fixture".into(),
            },
            Tick(15),
        ),
    );
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(!c.strategy().utility.contains_key(&UnitId(1)));
    assert!(matches!(
        actions.first().map(|a| &a.action),
        Some(minibar::strategy::StrategyAction::Cancel {
            target: minibar::strategy::CancelTarget::Orders { .. }
        })
    ));
    assert_eq!(reposition_wake_moves(&actions), 1);
}
#[test]
fn reposition_wake_no_legal_placement_does_not_emit_move_or_build() {
    let (h, mut s, _) = reposition_wake_fixture(16);
    let d = h.siting.catalog.get_by_name("armsolar").unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "armsolar".into(),
        position: s.units[0].position,
        health: d.health,
        max_health: d.health,
        active: true,
        role: UnitRole::Structure,
        range: 0.,
        speed: 0.,
    });
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none());
    assert_eq!(reposition_wake_moves(&actions), 0);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a.action, minibar::strategy::StrategyAction::Build { .. }))
    );
}
#[test]
fn reposition_wake_cannot_bypass_source_lifetime_budget_or_cash_admission() {
    let (mut h, mut s, _) = reposition_wake_fixture(16);
    h.ledger_limit = ResourceAmount::default();
    s.resources = ResourceAmount::default();
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none());
    assert_eq!(reposition_wake_moves(&actions), 0);
    assert!(c.strategy().bridge.jobs().next().is_none());
    assert_eq!(
        c.strategy().ledger.used(AuthorizationId(1)),
        ResourceAmount::default()
    );
}
#[test]
fn reposition_wake_home_clear_but_cash_starved_still_cannot_issue_build() {
    let (h, mut s, _) = reposition_wake_fixture(16);
    s.resources = ResourceAmount::default();
    s.units[0].position = Point2::new(540., 768.);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        c.strategy().last_site_status.get(&0),
        Some(&super::super::super::ConstructionSiteStatus::HomeClear)
    );
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a.action, minibar::strategy::StrategyAction::Build { .. }))
    );
    assert!(c.strategy().bridge.jobs().next().is_none());
    assert_eq!(
        c.strategy().ledger.used(AuthorizationId(1)),
        ResourceAmount::default()
    );
}
#[test]
fn reposition_wake_missing_current_route_class_remains_unknown_and_emits_nothing() {
    let (h, mut s, _) = reposition_wake_fixture(16);
    s.own_movement_classes.clear();
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_some());
    assert!(actions.is_empty());
    assert!(c.strategy().bridge.jobs().next().is_none());
}
