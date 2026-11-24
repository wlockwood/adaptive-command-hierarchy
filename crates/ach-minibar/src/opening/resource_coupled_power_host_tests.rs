fn power_base_host(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    if enabled {
        config.macro_strategy_per_side =
            Some([Some(macro_core::StrategicOpeningConfig::default()), None]);
    }
    config.catalog_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/duration-native-capture-catalog.json");
    let prepared = crate::opening::prepare_opening(&config).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    let mut host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        Arc::new(
            prepared
                .catalog
                .definitions()
                .iter()
                .map(|definition| {
                    (
                        definition.name.clone(),
                        ach_core::opening::ConstructionCapability {
                            build_distance: definition.strategic.build_distance,
                            footprint: [
                                definition.strategic.footprint[0] as u32,
                                definition.strategic.footprint[1] as u32,
                            ],
                            extracts_metal: definition.strategic.extracts_metal,
                            extract_range: definition.strategic.extract_range,
                            upkeep: ResourceAmount::new(
                                definition.strategic.metal_upkeep as f64,
                                definition.strategic.energy_upkeep as f64,
                            ),
                        },
                    )
                })
                .collect(),
        ),
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    let mut snapshot = ActorSnapshot::empty(
        0,
        Tick(0),
        Point2::new(prepared.map.width, prepared.map.depth),
    );
    snapshot.resources = ResourceAmount::new(1000., 1000.);
    for definition in prepared.catalog.definitions() {
        snapshot.profiles.insert(
            definition.name.clone(),
            crate::observation::profile(definition),
        );
    }
    let commander = &snapshot.profiles["armcom"];
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armcom".into(),
        position: config.starts[0].position,
        health: commander.health,
        max_health: commander.health,
        active: true,
        role: UnitRole::Builder,
        range: commander.range,
        speed: commander.speed,
    });
    host.team
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    (host, snapshot)
}

// SourceFixtureScopeNoWorld: declared observed-rate/current-consumer premises,
// real source profiles and bridge jobs, not an unexported native-state replay.
fn power_host_fixture(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = power_base_host(false);
    h.plans.clear();
    h.initial_plan_len = 0;
    h.macro_planner = None;
    h.wind_allowed = false;
    h.limit = Tick(9000);
    h.ledger_limit = ResourceAmount::new(5000., 100000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    let cfg = h.economic.as_mut().unwrap();
    cfg.max_expansions = 0;
    cfg.max_defenses = 0;
    cfg.resource_coupled_power = enabled;
    s.tick = Tick(6480);
    s.resources = ResourceAmount::new(35.206123279965944, 1332.3727211379967);
    s.contacts.clear();
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap());
    h.income = ResourceAmount::new(4.000000094994903, 117.);
    h.upkeep = ResourceAmount::new(0., 3.);
    h.physical_tick = s.tick.0;
    h.duration_rates_known = true;
    h.capacity = ResourceAmount::new(1000., 10000.);
    for (id, name, x) in [
        (101, "armlab", 2400.),
        (102, "armlab", 3000.),
        (103, "armck", 2400.),
    ] {
        let p = &s.profiles[name];
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position: Point2::new(x, 768.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: p.role,
            range: p.range,
            speed: p.speed,
        });
    }
    for (j, b) in [(1001, 101), (1002, 102)] {
        h.bridge
            .register(ConstructionSubmission {
                job: JobId(j),
                builder: UnitId(b),
                definition: "armpw".into(),
                deadline: Tick(8999),
                proposal: ProposalId(j),
                sequence: j,
                tick: Tick(6470),
            })
            .unwrap();
        let project = ach_core::opening::ConstructionId(j);
        h.bridge.record(JobId(j), Tick(6471), E::Accepted).unwrap();
        h.bridge
            .record(JobId(j), Tick(6472), E::Ordered { project })
            .unwrap();
        h.bridge
            .record(
                JobId(j),
                Tick(6473),
                E::Placed {
                    project,
                    frame: UnitId(j),
                },
            )
            .unwrap();
    }
    h.utility.insert(
        UnitId(103),
        (
            crate::opening::BuilderWorkChoice {
                work: BuilderWorkKind::Assist {
                    target: UnitId(1001),
                },
                destination: None,
                reason: "current arrived source fixture assist".into(),
            },
            s.tick,
        ),
    );
    for u in &s.units {
        if let Some(c) = &h
            .siting
            .catalog
            .get_by_name(&u.definition)
            .unwrap()
            .1
            .strategic
            .movement_class
        {
            s.own_movement_classes.insert(u.id, c.clone());
        }
    }
    h.team.step(&s, &Default::default()).unwrap();
    assert_eq!(s.profiles["armpw"].cost, ResourceAmount::new(54., 900.));
    assert_eq!(s.profiles["armlab"].build_power, 150.);
    // Declared source-only currentownstate premises, not an actual World capture.
    h.current_own_power_consumers = Some(resource_coupled_power::CurrentOwnPowerConsumers {
        tick: s.tick.0,
        known: true,
        units: s
            .units
            .iter()
            .map(|u| {
                (
                    u.id.0,
                    resource_coupled_power::OwnPowerConsumer {
                        unit: u.id.0,
                        definition: h.siting.catalog.get_by_name(&u.definition).unwrap().0.0,
                        paid_cloak_active: false,
                        work:Some(resource_coupled_power::OwnWorkExpenseFacts {
                            tick:s.tick.0,side:h.side,unit:u.id.0,
                            definition:h.siting.catalog.get_by_name(&u.definition).unwrap().0.0,
                            construction_project:match u.id.0 {103=>Some(1001),_=>None},
                            repair_target:None,reclaim_target:None,unsupported_reclaim:false,
                        }),
                    },
                )
            })
            .collect(),
    });
    (h, s)
}
#[test]
fn power_host_6480_legacy_really_appends_solar() {
    let (mut h, s) = power_host_fixture(false);
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1, "real Host/ranker positive control");
    assert_eq!(h.plans[0].definition, "armsolar");
    assert_eq!(
        h.economic_steps[&0].source_cost,
        ResourceAmount::new(155., 0.)
    );
}
#[test]
fn power_host_6480_coupled_current_rate_suppresses_nominal_solar() {
    let (mut h, s) = power_host_fixture(true);
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.plans.is_empty(),
        "coupled current Pawn recipes should suppress the real nominal Solar offer"
    );
    let row = h.resource_coupled_power_forecasts.last().unwrap();
    assert_eq!(row.recipes.len(), 2);
    assert!(row.legacy_power_needed);
    assert_eq!(
        row.outcome,
        resource_coupled_power::PowerForecastOutcome::EstimatedNotEnergyLimited
    );
    assert!(
        (row.recipes
            .iter()
            .map(|j| j.cost.energy * j.fraction_per_second)
            .sum::<f64>()
            - 207.27272727272725)
            .abs()
            < 1e-9
    );
    assert_eq!(
        h.bridge.jobs().count(),
        2,
        "forecast must not install/cancel/dispatch work"
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}

#[test]
fn power_host_current_recipe_repair_and_stale_rate_unknown_retain_legacy_choice() {
    for variant in 0..4 {
        let (mut h, mut s) = power_host_fixture(true);
        match variant {
            0 => {
                s.profiles.remove("armpw");
            }
            1 => {
                h.utility.insert(
                    UnitId(103),
                    (
                        crate::opening::BuilderWorkChoice {
                            work: BuilderWorkKind::Repair {
                                target: UnitId(101),
                            },
                            destination: None,
                            reason: "declared current unknown repair".into(),
                        },
                        s.tick,
                    ),
                );
            }
            2 => h.physical_tick -= 1,
            _ => h.duration_rates_known = false,
        }
        h.append_economic_work(&s, false).unwrap();
        assert_eq!(
            h.plans.len(),
            if variant < 2 { 0 } else { 1 },
            "fallback must match the legacy predicate with the SAME missing/changed facts"
        );
        assert_eq!(
            h.resource_coupled_power_forecasts[0].outcome,
            resource_coupled_power::PowerForecastOutcome::Unavailable
        );
        assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
    }
}

#[test]
fn power_host_energy_limited_work_and_storage_decline_retain_solar() {
    for storage in [false, true] {
        let (mut h, mut s) = power_host_fixture(true);
        if storage {
            h.capacity.energy = s.resources.energy - 1.;
        } else {
            s.resources.energy = 1.;
            h.income.energy = 3.;
        }
        h.append_economic_work(&s, false).unwrap();
        assert_eq!(h.plans[0].definition, "armsolar");
        assert!(!h.resource_coupled_power_forecasts[0].suppresses_power());
    }
}

#[test]
fn power_host_current_resource_weapon_and_reclaim_are_unavailable_not_zero() {
    for weapon in [false, true] {
        let (mut h, s) = power_host_fixture(true);
        if weapon {
            let mut definitions = h.siting.catalog.definitions().to_vec();
            let commander = definitions.iter_mut().find(|d| d.name == "armcom").unwrap();
            assert!(!commander.weapons.is_empty());
            commander.weapons[0].energy_cost = 1.;
            h.siting = Arc::new(crate::opening::DefenseSiting::new(
                h.siting.map.clone(),
                Arc::new(WorldCatalog::new(definitions).unwrap()),
            ));
        } else {
            h.utility.insert(
                UnitId(103),
                (
                    crate::opening::BuilderWorkChoice {
                        work: BuilderWorkKind::Reclaim {
                            target: UnitId(999),
                        },
                        destination: None,
                        reason: "declared current reclaim with unknown deposit timing".into(),
                    },
                    s.tick,
                ),
            );
        }
        h.append_economic_work(&s, false).unwrap();
        let row = &h.resource_coupled_power_forecasts[0];
        assert_eq!(
            row.outcome,
            resource_coupled_power::PowerForecastOutcome::Unavailable
        );
        assert!(!row.current_consumer_facts_known);
        assert!(!row.suppresses_power());
    }
}

#[test]
fn power_host_pending_jobs_and_remaining_work_come_from_actual_bridge() {
    let (mut h, s) = power_host_fixture(true);
    h.bridge = OpeningBridge::new(0).unwrap();
    h.utility.clear();
    for (j, b) in [(1001, 101), (1002, 102)] {
        h.bridge
            .register(ConstructionSubmission {
                job: JobId(j),
                builder: UnitId(b),
                definition: "armpw".into(),
                deadline: Tick(8999),
                proposal: ProposalId(j),
                sequence: j,
                tick: Tick(6470),
            })
            .unwrap();
    }
    h.append_economic_work(&s, false).unwrap();
    let row = &h.resource_coupled_power_forecasts[0];
    assert_eq!(row.recipes.len(), 2);
    assert!(row.recipes.iter().all(|r| r.remaining == 1.));
    assert!((row.recipes[0].fraction_per_second - 150. / 1650.).abs() < 1e-12);
    let (mut h, s) = power_host_fixture(true);
    let cost = s.profiles["armpw"].cost;
    h.bridge
        .record(
            JobId(1001),
            Tick(6474),
            E::Progress {
                project: ach_core::opening::ConstructionId(1001),
                progress: 0.99,
                spent: cost.scale(0.99),
            },
        )
        .unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert!((h.resource_coupled_power_forecasts[0].recipes[0].remaining - 0.01).abs() < 1e-12);
}

#[test]
fn power_host_traveling_commander_does_not_add_arrived_assist_power() {
    let (mut h, s) = power_host_fixture(true);
    h.utility.insert(
        UnitId(1),
        (
            crate::opening::BuilderWorkChoice {
                work: BuilderWorkKind::Assist {
                    target: UnitId(1002),
                },
                destination: Some(h.home),
                reason: "current source fixture commander is traveling, not arrived".into(),
            },
            s.tick,
        ),
    );
    h.append_economic_work(&s, false).unwrap();
    let row = &h.resource_coupled_power_forecasts[0];
    assert!(
        (row.recipes
            .iter()
            .map(|r| r.cost.energy * r.fraction_per_second)
            .sum::<f64>()
            - 207.27272727272725)
            .abs()
            < 1e-9
    );
    assert_eq!(
        row.recipes.iter().map(|r| r.producer).collect::<Vec<_>>(),
        vec![101, 102]
    );
    assert_eq!(
        row.recipes.iter().map(|r| r.job).collect::<Vec<_>>(),
        vec![1001, 1002]
    );
}

#[test]
fn power_host_capture_is_finite_bounded_and_default_off_absent() {
    let (mut h, s) = power_host_fixture(true);
    h.resource_coupled_power_forecasts =
        vec![
            resource_coupled_power::forecast(resource_coupled_power::PowerForecastRecord {
                tick: s.tick,
                physical_tick: s.tick.0,
                basis: resource_coupled_power::PowerForecastBasis::ConstantObservedRates,
                energy_demand_basis:resource_coupled_power::PowerEnergyDemandBasis::default(),workset_condition:None,
                outcome: resource_coupled_power::PowerForecastOutcome::Unavailable,
                reason: resource_coupled_power::PowerForecastReason::None,
                legacy_power_needed: true,
                horizon_seconds: 15.,
                stocks: s.resources,
                income: h.income,
                upkeep: h.upkeep,
                capacity: h.capacity,
                current_recipe_facts_known: true,
                current_rate_facts_known: true,
                current_consumer_facts_known: true,
                current_consumer_capture_tick: Some(s.tick.0),
                current_own_consumers: vec![],
                storage_basis: None,
                metal_budget_intercept: None,
                metal_budget_slope: None,
                starting_energy_floor: None,
                minimum_margin: None,
                minimum_at_seconds: None,
                numerical_allowance: None,
                endpoints: 0,
                operations: 0,
                recipes: vec![],
            });
            resource_coupled_power::MAX_RECORDS
        ];
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.resource_coupled_power_forecasts.len(), 1024);
    assert_eq!(h.resource_coupled_power_forecasts_omitted, 1);
    let (mut off, s) = power_host_fixture(false);
    off.append_economic_work(&s, false).unwrap();
    assert!(off.resource_coupled_power_forecasts.is_empty());
    assert_eq!(off.resource_coupled_power_forecasts_omitted, 0);
    assert!(
        serde_json::to_value(off.economic.unwrap())
            .unwrap()
            .get("resource_coupled_power")
            .is_none()
    );
}

// This complete nonempty source output is also compiled against untouched V21.
// No custom env, runs path or native World is read by the test.
#[test]
fn power_host_default_off_complete_nonempty_parity_receipt() {
    let (mut h, s) = power_host_fixture(false);
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1);
    assert_eq!(h.bridge.jobs().count(), 2);
    let output = serde_json::json!({"config":h.economic,"snapshot":s,"plans":h.plans,
        "offers":h.economic_steps,"economic_decisions":h.economic_decisions,
        "actor_decisions":h.investment.decisions,"census":h.investment.census,
        "jobs":h.bridge.jobs().map(|job|format!("{job:?}")).collect::<Vec<_>>(),"used":h.ledger.used(AuthorizationId(1)),
        "submitted":h.submitted,"retired":h.retired_offers,"assignments":h.assignments,
        "duration":h.construction_duration_estimates});
    println!(
        "POWER_OFF_PARITY_JSON={}",
        serde_json::to_string(&output).unwrap()
    );
}

// Controlled1450E capacity, exact retained6480 rates, source-only current
// consumer premises. This is not a replay of unexported historical state.
#[test]
fn power_storage_real_host_unknown_current_fallback_control() {
    let (mut h, s) = power_host_fixture(true);
    h.capacity.energy = 1450.;
    h.current_own_power_consumers = None;
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans[0].definition, "armsolar");
    assert_eq!(
        h.resource_coupled_power_forecasts[0].reason,
        resource_coupled_power::PowerForecastReason::CurrentConsumerFacts
    );
}
#[test]
fn power_storage_1450_real_host_interval_bound_suppresses_solar() {
    let (mut h, s) = power_host_fixture(true);
    h.capacity.energy = 1450.;
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.plans.is_empty(),
        "finite-storage interval deficit should suppress the actual Host/ranker Solar under declaredcurrentrates"
    );
}

// Root source-unit allowance: RED once and GREEN once; each execution is ONE
// World and at most30ticks. This is not a paid opening/qualification episode.
#[test]
fn power_source_world_current_paid_cloak_capture_regression() {
    let (mut h, _) = power_base_host(false);
    h.plans.clear();
    h.initial_plan_len = 0;
    h.macro_planner = None;
    let cfg = h.economic.as_mut().unwrap();
    cfg.resource_coupled_power = true;
    cfg.interval_ticks = 1;
    cfg.max_expansions = 0;
    cfg.max_defenses = 0;
    let commander = h.siting.catalog.get_by_name("armcom").unwrap();
    assert!(commander.1.strategic.can_cloak && !commander.1.strategic.start_cloaked);
    assert!(commander.1.strategic.cloak_cost > 0.);
    let mut w = World::new(
        h.siting.map.clone(),
        h.siting.catalog.clone(),
        WorldConfig {
            starting_resources: minibar::economy::Resources::new(10000., 10000.),
            ..Default::default()
        },
    )
    .unwrap();
    eprintln!("POWER_SOURCE_WORLD_CONSTRUCTION count=1 ticks=0 qualification_episodes=0");
    let id = w
        .spawn_active(
            0,
            commander.0,
            Vec2::new(h.home.x, h.home.z),
            minibar::placement::BuildFacing::East,
        )
        .unwrap();
    let constructor = h.siting.catalog.get_by_name("armck").unwrap().0;
    w.spawn_active(
        0,
        constructor,
        Vec2::new(h.home.x + 64., h.home.z + 64.),
        minibar::placement::BuildFacing::East,
    )
    .unwrap();
    let mut ticks = 0;
    w.step();
    ticks += 1;
    eprintln!("POWER_SOURCE_WORLD_TICK cumulative={ticks}");
    assert!(!w.entity_is_cloaked(id));
    h.capture(&w).unwrap();
    let observation = w.observation(0).unwrap();
    let snapshot = crate::from_observation_with_terrain(
        &w,
        &observation,
        crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap(),
    )
    .unwrap();
    assert!(
        snapshot
            .units
            .iter()
            .any(|u| u.active && u.definition == "armcom")
    );
    assert!(
        snapshot
            .units
            .iter()
            .any(|u| u.active && u.definition == "armck")
    );
    h.team.step(&snapshot, &Default::default()).unwrap();
    h.append_economic_work(&snapshot, false).unwrap();
    assert!(
        h.resource_coupled_power_forecasts
            .last()
            .unwrap()
            .current_consumer_facts_known,
        "real own currentfalse capture is required; no manualknownness installation"
    );
    w.set_cloak(id, true).unwrap();
    // set_cloak may admit immediately; the next actor step still needs a new tick.
    w.step();
    ticks += 1;
    eprintln!("POWER_SOURCE_WORLD_TICK cumulative={ticks}");
    while !w.entity_is_cloaked(id) && ticks < 30 {
        w.step();
        ticks += 1;
        eprintln!("POWER_SOURCE_WORLD_TICK cumulative={ticks}");
    }
    assert!(
        w.entity_is_cloaked(id),
        "ordinary own paidcloak admission must fit declared30tick bound"
    );
    h.capture(&w).unwrap();
    let observation = w.observation(0).unwrap();
    let snapshot = crate::from_observation_with_terrain(
        &w,
        &observation,
        crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap(),
    )
    .unwrap();
    assert!(
        snapshot
            .units
            .iter()
            .any(|u| u.active && u.definition == "armcom")
    );
    assert!(
        snapshot
            .units
            .iter()
            .any(|u| u.active && u.definition == "armck")
    );
    h.team.step(&snapshot, &Default::default()).unwrap();
    h.append_economic_work(&snapshot, false).unwrap();
    let row = h.resource_coupled_power_forecasts.last().unwrap();
    eprintln!("POWER_SOURCE_WORLD_FINISHED constructions=1 ticks={ticks} actual_paid_cloak=true");
    assert!(
        !row.current_consumer_facts_known,
        "actual currentpaidcloak afterset_cloak must be unavailable despite staticstartfalse"
    );
    assert_eq!(
        row.outcome,
        resource_coupled_power::PowerForecastOutcome::Unavailable
    );
}

// V1 has no owncurrentcloak capture binding. Rates alone/staticstartfalse do
// not supply that missing CURRENT fact; this is a pure actualHost RED.
#[test]
fn power_current_consumer_missing_cloak_provenance_real_host_unavailable() {
    let (mut h, s) = power_host_fixture(true);
    h.current_own_power_consumers = None;
    h.append_economic_work(&s, false).unwrap();
    assert!(
        !h.resource_coupled_power_forecasts[0].current_consumer_facts_known,
        "currentratecapture without ownactualcloak provenance is not currentconsumercoverage"
    );
}

#[test]
fn power_current_consumer_paid_cloak_stale_and_wrong_owner_bindings_fall_back() {
    for variant in 0..4 {
        let (mut h, s) = power_host_fixture(true);
        let c = h.current_own_power_consumers.as_mut().unwrap();
        match variant {
            0 => c.units.get_mut(&1).unwrap().paid_cloak_active = true,
            1 => c.tick -= 1,
            2 => c.known = false,
            _ => c.units.get_mut(&1).unwrap().definition = u32::MAX,
        }
        h.append_economic_work(&s, false).unwrap();
        assert_eq!(h.plans[0].definition, "armsolar");
        let row = &h.resource_coupled_power_forecasts[0];
        assert!(row.current_rate_facts_known && row.current_recipe_facts_known);
        assert!(!row.current_consumer_facts_known);
        assert_eq!(
            row.outcome,
            resource_coupled_power::PowerForecastOutcome::Unavailable
        );
    }
}

fn utility_current_work_fact(h:&OpeningHost,s:&ActorSnapshot,id:u64)->resource_coupled_power::OwnWorkExpenseFacts {
    resource_coupled_power::OwnWorkExpenseFacts{tick:s.tick.0,side:h.side,unit:id,
        definition:h.current_own_power_consumers.as_ref().unwrap().units[&id].definition,
        construction_project:None,repair_target:None,reclaim_target:Some(999),unsupported_reclaim:false}
}

#[test]
fn utility_reclaim_confirmed_native_current_work_selects_nominal_envelope() {
    let(mut h,s)=power_host_fixture(true);
    h.utility.insert(UnitId(103),(crate::opening::BuilderWorkChoice{
        work:BuilderWorkKind::Reclaim{target:UnitId(999)},destination:None,reason:"synthetic current applied own order fixture".into()},s.tick));
    let fact=utility_current_work_fact(&h,&s,103);
    h.current_own_power_consumers.as_mut().unwrap().units.get_mut(&103).unwrap().work=Some(fact);
    h.append_economic_work(&s,false).unwrap();
    let row=h.resource_coupled_power_forecasts.last().unwrap();
    assert!(row.current_consumer_facts_known);
    assert_eq!(row.energy_demand_basis,resource_coupled_power::PowerEnergyDemandBasis::NominalCurrentRecipes);
    assert_eq!(row.workset_condition,Some(resource_coupled_power::PowerWorksetCondition::CurrentRecipesHeldConstant));
    assert_eq!(row.metal_budget_intercept,None);assert_eq!(row.metal_budget_slope,None);
    assert_ne!(row.outcome,resource_coupled_power::PowerForecastOutcome::Unavailable);
}

#[test]
fn utility_reclaim_missing_stale_conflicting_pending_and_mismatched_work_remain_unknown() {
    for variant in 0..11 {
        let(mut h,s)=power_host_fixture(true);
        h.utility.insert(UnitId(103),(crate::opening::BuilderWorkChoice{
            work:BuilderWorkKind::Reclaim{target:UnitId(999)},destination:None,reason:"synthetic negative current-order fixture".into()},s.tick));
        let mut fact=utility_current_work_fact(&h,&s,103);
        match variant {0=>fact.tick-=1,1=>fact.side=1,2=>fact.unit+=1,3=>fact.definition+=1,
            4=>fact.construction_project=Some(77),5=>fact.repair_target=Some(77),6=>fact.reclaim_target=Some(998),
            7=>fact.unsupported_reclaim=true,8=>fact.reclaim_target=None,_=>()}
        h.current_own_power_consumers.as_mut().unwrap().units.get_mut(&103).unwrap().work=if variant==9{None}else{Some(fact)};
        if variant==10 {h.pending.reject(ProposalId(9999),"synthetic unconsumed rejection".into());}
        h.append_economic_work(&s,false).unwrap();
        let row=h.resource_coupled_power_forecasts.last().unwrap();
        assert!(!row.current_consumer_facts_known,"variant {variant}");
        assert_eq!(row.outcome,resource_coupled_power::PowerForecastOutcome::Unavailable,"variant {variant}");
    }
}

#[test]
fn utility_reclaim_untracked_native_repair_and_construction_are_not_zero() {
    for repair in [false,true] {
        let(mut h,s)=power_host_fixture(true);
        let mut fact=utility_current_work_fact(&h,&s,103);fact.reclaim_target=None;
        if repair{fact.repair_target=Some(999);}else{fact.construction_project=Some(999);}
        h.current_own_power_consumers.as_mut().unwrap().units.get_mut(&103).unwrap().work=Some(fact);
        h.append_economic_work(&s,false).unwrap();
        assert!(!h.resource_coupled_power_forecasts.last().unwrap().current_consumer_facts_known);
    }
}
