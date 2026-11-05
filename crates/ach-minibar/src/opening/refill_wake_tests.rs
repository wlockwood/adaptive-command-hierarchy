// Actual host/controller checks, using the immutable-map fixture in this module.
fn refill_host(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s, _) = reposition_wake_fixture(16);
    h.plans.clear();
    h.initial_plan_len = 0;
    h.economic = None;
    h.builder_work = true;
    h.scheduling = serde_json::from_value(serde_json::json!({
        "event_driven_refill": enabled, "record_diagnostics":true
    }))
    .unwrap();
    let d = h.siting.catalog.get_by_name("armsolar").unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: "armsolar".into(),
        position: Point2::new(736., 768.),
        health: d.health * 0.5,
        max_health: d.health,
        active: true,
        role: UnitRole::Structure,
        range: 0.,
        speed: 0.,
    });
    h.pending.set_builder_work_capabilities(BTreeMap::from([(
        UnitId(1),
        minibar::strategy::ActionCapabilities {
            repair: true,
            assist: true,
            cancel: true,
            ..Default::default()
        },
    )]));
    (h, s)
}
fn refill_repairs(actions: &[minibar::strategy::QueuedAction]) -> usize {
    actions
        .iter()
        .filter(|a| matches!(a.action, minibar::strategy::StrategyAction::Repair { .. }))
        .count()
}
#[test]
fn refill_wake_new_active_builder_gets_useful_work_off_cadence() {
    let (h, s) = refill_host(true);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        refill_repairs(&actions),
        1,
        "idle builder should repair now"
    );
    assert!(c.strategy().bridge.jobs().next().is_none());
    assert_eq!(
        c.strategy().ledger.used(AuthorizationId(1)),
        ResourceAmount::default()
    );
}
#[test]
fn refill_wake_disabled_preserves_periodic_dispatch() {
    let (h, mut s) = refill_host(false);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    s.tick = Tick(30);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(
        refill_repairs(&actions),
        1,
        "{:?}",
        c.strategy().assignments
    );
}
#[test]
fn refill_wake_retained_useful_task_is_not_replaced_on_every_tick() {
    let (h, mut s) = refill_host(true);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert_eq!(refill_repairs(&reposition_wake_poll(&mut c, s.clone())), 1);
    let assignments = c.strategy().assignments.len();
    for tick in 17..32 {
        s.tick = Tick(tick);
        assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    }
    assert_eq!(c.strategy().assignments.len(), assignments);
    assert!(c.strategy().error.is_none());
}
#[test]
fn refill_wake_never_assigns_a_retreating_builder() {
    let (mut h, s) = refill_host(true);
    h.retreating.insert(UnitId(1));
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert!(reposition_wake_poll(&mut c, s).is_empty());
    assert!(c.strategy().utility.is_empty());
}
#[test]
fn refill_wake_false_is_omitted_from_existing_scheduling_contract() {
    let cfg: super::super::super::BuilderScheduling =
        serde_json::from_value(serde_json::json!({"record_diagnostics":true})).unwrap();
    assert!(
        serde_json::to_value(cfg)
            .unwrap()
            .get("event_driven_refill")
            .is_none()
    );
}

fn refill_bridge_job(h: &mut OpeningHost, tick: u64) {
    h.bridge
        .register(ConstructionSubmission {
            job: JobId(42),
            builder: UnitId(1),
            definition: "armsolar".into(),
            deadline: Tick(900),
            proposal: ProposalId(42),
            sequence: 42,
            tick: Tick(tick),
        })
        .unwrap();
    h.bridge
        .record(
            JobId(42),
            Tick(tick),
            E::Ordered {
                project: ach_core::opening::ConstructionId(42),
            },
        )
        .unwrap();
}
#[test]
fn refill_wake_completion_waits_for_activation_and_income_does_not_repeat() {
    let (mut h, mut s) = refill_host(true);
    assert!(
        h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    ); // Initial owned builder.
    refill_bridge_job(&mut h, 16);
    s.tick = Tick(17);
    h.bridge
        .record(
            JobId(42),
            s.tick,
            E::Completed {
                project: ach_core::opening::ConstructionId(42),
                frame: UnitId(42),
            },
        )
        .unwrap();
    assert!(
        !h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    s.tick = Tick(18);
    h.bridge
        .record(JobId(42), s.tick, E::Activated { frame: UnitId(42) })
        .unwrap();
    assert!(
        h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    assert!(
        !h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    for tick in 19..23 {
        s.tick = Tick(tick);
        h.bridge
            .record(
                JobId(42),
                s.tick,
                E::Income {
                    frame: UnitId(42),
                    metal: 0.,
                    energy: 1.,
                },
            )
            .unwrap();
        assert!(
            !h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
    }
    s.tick = Tick(23);
    h.bridge
        .record(
            JobId(42),
            s.tick,
            E::Lost {
                project: Some(ach_core::opening::ConstructionId(42)),
                spent: ResourceAmount::default(),
            },
        )
        .unwrap();
    assert!(
        h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits),
        "a later real loss is a distinct transition"
    );
}
#[test]
fn refill_wake_canceled_rejected_and_lost_jobs_wake_once() {
    for kind in [
        E::Canceled {
            project: ach_core::opening::ConstructionId(42),
            spent: ResourceAmount::default(),
        },
        E::Lost {
            project: Some(ach_core::opening::ConstructionId(42)),
            spent: ResourceAmount::default(),
        },
        E::Rejected,
    ] {
        let (mut h, mut s) = refill_host(true);
        assert!(
            h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
        if matches!(kind, E::Rejected) {
            h.bridge
                .register(ConstructionSubmission {
                    job: JobId(42),
                    builder: UnitId(1),
                    definition: "armsolar".into(),
                    deadline: Tick(900),
                    proposal: ProposalId(42),
                    sequence: 42,
                    tick: Tick(16),
                })
                .unwrap();
        } else {
            refill_bridge_job(&mut h, 16);
        }
        s.tick = Tick(17);
        h.bridge.record(JobId(42), s.tick, kind).unwrap();
        assert!(
            h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
        s.tick = Tick(18);
        assert!(
            !h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
    }
}
#[test]
fn refill_wake_progress_is_not_readiness_and_inactive_or_dead_builders_do_not_wake() {
    let (mut h, mut s) = refill_host(true);
    s.units[0].active = false;
    assert!(
        !h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    s.tick = Tick(17);
    s.units[0].active = true;
    s.units[0].health = 0.;
    assert!(
        !h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    s.tick = Tick(18);
    s.units[0].health = s.units[0].max_health;
    assert!(
        h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    refill_bridge_job(&mut h, 18);
    h.bridge
        .record(
            JobId(42),
            Tick(18),
            E::Placed {
                project: ach_core::opening::ConstructionId(42),
                frame: UnitId(42),
            },
        )
        .unwrap();
    s.tick = Tick(19);
    h.bridge
        .record(
            JobId(42),
            s.tick,
            E::Progress {
                project: ach_core::opening::ConstructionId(42),
                progress: 0.5,
                spent: ResourceAmount::new(10., 0.),
            },
        )
        .unwrap();
    assert!(
        !h.refill_wake
            .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
    );
    let mut old = s.clone();
    old.tick = Tick(18);
    assert!(
        !h.refill_wake
            .observe(&old, &h.bridge, &h.retreating, &h.clearing_exits)
    );
}
#[test]
fn refill_wake_primary_reposition_is_not_overwritten_by_repair() {
    let (mut h, s) = refill_host(true);
    let (_, _, step) = reposition_wake_fixture(16);
    h.plans = vec![step];
    h.initial_plan_len = 1;
    h.economic = Some(Default::default());
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert_eq!(reposition_wake_moves(&actions), 1);
    assert_eq!(refill_repairs(&actions), 0);
    assert!(c.strategy().utility.is_empty());
    assert!(c.strategy().bridge.jobs().next().is_none());
}
fn refill_economic_host(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = refill_host(enabled);
    h.economic = Some(super::super::super::AdaptiveEconomyConfig {
        max_expansions: 0,
        max_defenses: 0,
        max_power_topups: 2,
        ..Default::default()
    });
    h.upkeep.energy = 20.;
    s.resources = ResourceAmount::new(1000., 100.);
    let d = h.siting.catalog.get_by_name("armck").unwrap().1;
    s.units[0].definition = "armck".into();
    s.units[0].health = d.health;
    s.units[0].max_health = d.health;
    s.units[0].speed = d.movement.max_speed;
    s.own_movement_classes
        .insert(UnitId(1), d.strategic.movement_class.clone().unwrap());
    h.capabilities = Arc::new(
        h.siting
            .catalog
            .definitions()
            .iter()
            .map(|d| {
                (
                    d.name.clone(),
                    ach_core::opening::ConstructionCapability {
                        build_distance: d.strategic.build_distance,
                        footprint: [
                            d.strategic.footprint[0] as u32,
                            d.strategic.footprint[1] as u32,
                        ],
                        extracts_metal: d.strategic.extracts_metal,
                        extract_range: d.strategic.extract_range,
                        upkeep: ResourceAmount::default(),
                    },
                )
            })
            .collect(),
    );
    (h, s)
}
#[test]
fn refill_wake_actual_economy_offers_power_before_periodic_boundary() {
    for (enabled, expected) in [(false, 0), (true, 1)] {
        let (h, s) = refill_economic_host(enabled);
        let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
        reposition_wake_poll(&mut c, s);
        assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
        assert_eq!(c.strategy().economic_steps.len(), expected);
        if enabled {
            assert!(
                c.strategy()
                    .economic_decisions
                    .iter()
                    .any(|r| r.tick == Tick(16) && r.decision.starts_with("offered:"))
            );
        }
    }
}
#[test]
fn refill_wake_exhausted_authorization_creates_no_economic_offer_or_build() {
    let (mut h, s) = refill_economic_host(true);
    h.ledger_limit = ResourceAmount::default();
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    let actions = reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(c.strategy().economic_steps.is_empty());
    assert!(c.strategy().bridge.jobs().next().is_none());
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a.action, minibar::strategy::StrategyAction::Build { .. }))
    );
}

#[test]
fn refill_wake_actual_completed_job_dispatches_utility_on_activation() {
    let (mut h, mut s) = refill_host(true);
    refill_bridge_job(&mut h, 16);
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert!(reposition_wake_poll(&mut c, s.clone()).is_empty());
    s.tick = Tick(17);
    c.strategy_mut()
        .bridge
        .record(
            JobId(42),
            s.tick,
            E::Completed {
                project: ach_core::opening::ConstructionId(42),
                frame: UnitId(42),
            },
        )
        .unwrap();
    assert!(
        reposition_wake_poll(&mut c, s.clone()).is_empty(),
        "wait for activation"
    );
    s.tick = Tick(18);
    c.strategy_mut()
        .bridge
        .record(JobId(42), s.tick, E::Activated { frame: UnitId(42) })
        .unwrap();
    assert_eq!(refill_repairs(&reposition_wake_poll(&mut c, s.clone())), 1);
    s.tick = Tick(19);
    assert!(reposition_wake_poll(&mut c, s).is_empty());
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
}
#[test]
fn refill_wake_builder_becomes_available_after_exit_or_retreat_clearance() {
    for retreat in [true, false] {
        let (mut h, mut s) = refill_host(true);
        if retreat {
            h.retreating.insert(UnitId(1));
        } else {
            h.clearing_exits.insert(UnitId(1));
        }
        assert!(
            !h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
        s.tick = Tick(17);
        h.retreating.clear();
        h.clearing_exits.clear();
        assert!(
            h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
        s.tick = Tick(18);
        assert!(
            !h.refill_wake
                .observe(&s, &h.bridge, &h.retreating, &h.clearing_exits)
        );
    }
}
#[test]
fn refill_wake_config_preserves_builder_and_learned_decision_budget_gates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut cfg: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-protected.json")).unwrap()).unwrap();
    cfg.builder_scheduling.event_driven_refill = true;
    assert!(cfg.validate().is_ok());
    cfg.builder_work = false;
    assert!(cfg.validate().is_err());
    cfg.builder_work = true;
    cfg.investment_policy = Some(OpeningInvestmentConfig {
        behavior: ach_core::platoon_policy::PolicyBehavior::Greedy,
        seed: 1,
        model: None,
    });
    assert!(
        cfg.validate()
            .unwrap_err()
            .to_string()
            .contains("separate decision budget")
    );
}

#[test]
fn refill_wake_later_unrelated_builder_cannot_replace_a_retained_primary_approach() {
    let (mut h, mut s) = refill_host(true);
    let (_, _, step) = reposition_wake_fixture(16);
    h.plans = vec![step];
    h.initial_plan_len = 1;
    h.economic = Some(super::super::super::AdaptiveEconomyConfig {
        max_expansions: 0,
        max_defenses: 0,
        max_power_topups: 0,
        ..Default::default()
    });
    let mut c = StrategyController::new(0, StrategyCadence::EVERY_TICK, h);
    assert_eq!(
        reposition_wake_moves(&reposition_wake_poll(&mut c, s.clone())),
        1
    );
    assert!(!c.strategy().utility.contains_key(&UnitId(1)));
    s.tick = Tick(17);
    let d = c.strategy().siting.catalog.get_by_name("armck").unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(4),
        definition: "armck".into(),
        position: Point2::new(640., 1056.),
        health: d.health,
        max_health: d.health,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed: d.movement.max_speed,
    });
    s.own_movement_classes
        .insert(UnitId(4), d.strategic.movement_class.clone().unwrap());
    reposition_wake_poll(&mut c, s);
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
    assert!(
        !c.strategy().utility.contains_key(&UnitId(1)),
        "continuing primary approach must retain the commander"
    );
}
