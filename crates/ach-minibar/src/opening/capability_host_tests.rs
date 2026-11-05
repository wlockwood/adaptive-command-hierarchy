//! Real host/ledger/advisor/bridge types with legal snapshots. No World.
use super::*;
#[path = "capability_allowance_host_tests.rs"]
mod capability_allowance_host_tests;

fn fixture() -> (OpeningHost, ActorSnapshot) {
    fixture_config(|_| {}, |_| {})
}
fn fixture_config(
    configure: impl FnOnce(&mut OpeningConfig),
    configure_host: impl FnOnce(&mut OpeningHost),
) -> (OpeningHost, ActorSnapshot) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config.macro_strategy_per_side = Some([Some(Default::default()), None]);
    configure(&mut config);
    let prepared = crate::opening::prepare_opening(&config).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    let caps = Arc::new(
        prepared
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
    let mut host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        caps,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    host.initial_plan_len = 0;
    configure_host(&mut host);
    let mut s = ActorSnapshot::empty(
        0,
        Tick(1),
        Point2::new(prepared.map.width, prepared.map.depth),
    );
    s.resources = ResourceAmount::new(1000., 1000.);
    for d in prepared.catalog.definitions() {
        s.profiles
            .insert(d.name.clone(), crate::observation::profile(d));
    }
    // Restrict only the exact observed factory menu for a deterministic product.
    s.profiles.get_mut("armlab").unwrap().build_options = vec!["armpw".into()];
    for (id, definition, offset) in [(1, "armlab", 0.), (2, "armlab", 150.)] {
        let p = &s.profiles[definition];
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: definition.into(),
            position: Point2::new(
                config.starts[0].position.x + offset,
                config.starts[0].position.z,
            ),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
    }
    host.team.step(&s, &AdapterFeedback::default()).unwrap();
    host.operations
        .as_mut()
        .unwrap()
        .update(&mut host.team, &s)
        .unwrap();
    host.refresh_strategic(&s).unwrap();
    host.capability_supply = Some(CapabilitySupplyRuntime::new(
        vec![supply::ProductRequirements {
            definition: "armpw".into(),
            capabilities: Some(vec![supply::Capability::GroundCombat]),
            capability_ranges: vec![(supply::Capability::GroundCombat, s.profiles["armpw"].range)],
            required_active_definitions: Some(vec![]),
        }],
        1,
    ));
    (host, s)
}
fn one(host: &mut OpeningHost, s: &ActorSnapshot) -> usize {
    let indices = host.append_capability_work(s).unwrap();
    assert!(
        !indices.is_empty(),
        "{:?}",
        host.capability_supply.as_ref().unwrap().report()
    );
    indices[0]
}
fn hold(host: &mut OpeningHost, s: &ActorSnapshot, index: usize) {
    let w = &host.capability_supply.as_ref().unwrap().work[&index];
    host.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(w.row.job.0),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: w.row.offer.cost,
            },
            s.tick,
        )
        .unwrap();
    host.ledger
        .commit(ReservationId(w.row.job.0), s.tick)
        .unwrap();
}

#[test]
fn actual_objective_advice_appends_unique_indices_without_mutating_authored_jobs() {
    let (mut h, s) = fixture();
    let before = serde_json::to_value(&h.plans).unwrap();
    let len = h.plans.len();
    let indices = h.append_capability_work(&s).unwrap();
    assert!(!indices.is_empty());
    assert_eq!(serde_json::to_value(&h.plans[..len]).unwrap(), before);
    assert!(
        indices
            .iter()
            .all(|i| *i >= len && h.plans[*i].after == Some(vec![]))
    );
    let work = &h.capability_supply.as_ref().unwrap().work;
    let factories: BTreeSet<_> = work.values().map(|w| w.row.offer.key.producer).collect();
    assert_eq!(factories.len(), work.len());
    assert!(work.values().all(|w| w.original.max_units == 1
        && w.original.capabilities == vec![supply::Capability::GroundCombat]));
}
#[test]
fn exact_factory_binding_refuses_same_type_substitution_and_epoch_change() {
    let (mut h, s) = fixture();
    let index = one(&mut h, &s);
    let producer = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .offer
        .key
        .producer;
    let other = if producer == UnitId(1) {
        UnitId(2)
    } else {
        UnitId(1)
    };
    assert!(h.capability_bound_producer(index, producer));
    assert!(!h.capability_bound_producer(index, other));
    assert!(!h.capability_job_allowed(&s, index, other).unwrap());
    h.capability_supply
        .as_mut()
        .unwrap()
        .work
        .get_mut(&index)
        .unwrap()
        .row
        .offer
        .key
        .producer_epoch += 1;
    assert!(!h.capability_job_allowed(&s, index, producer).unwrap());
}
#[test]
fn actual_full_refresh_catches_same_tick_lifetime_and_cash_changes() {
    let (mut h, mut s) = fixture();
    let index = one(&mut h, &s);
    let producer = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .offer
        .key
        .producer;
    assert!(h.capability_job_allowed(&s, index, producer).unwrap());
    s.resources = ResourceAmount::default();
    assert!(!h.capability_job_allowed(&s, index, producer).unwrap());
    s.resources = ResourceAmount::new(1000., 1000.);
    let free = h.ledger_limit.minus(h.ledger.used(AuthorizationId(1)));
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(99000),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: free,
            },
            s.tick,
        )
        .unwrap();
    h.ledger.commit(ReservationId(99000), s.tick).unwrap();
    assert!(!h.capability_job_allowed(&s, index, producer).unwrap());
}
#[test]
fn pre_emit_proves_own_hold_without_subtracting_it_twice() {
    let (mut h, s) = fixture();
    let index = one(&mut h, &s);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: row.offer.cost,
            expires: h.limit,
        })
        .unwrap();
    assert!(
        h.capability_before_emit(&s, index, row.offer.key.producer, row.job)
            .is_err()
    );
    hold(&mut h, &s, index);
    assert_eq!(h.ledger.used(AuthorizationId(1)), row.offer.cost);
    assert!(
        h.capability_before_emit(&s, index, row.offer.key.producer, row.job)
            .is_ok()
    );
    assert!(
        h.capability_before_emit(&s, index, UnitId(99), row.job)
            .is_err()
    );
}
#[test]
fn emit_then_missing_bridge_or_sequence_never_takes_zero_spend_retirement() {
    let (mut h, s) = fixture();
    let index = one(&mut h, &s);
    hold(&mut h, &s, index);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    // The immediate marker is deliberately robust even to missing sequence
    // bookkeeping. Native emission is caller-established before this hook.
    let proposal = CommandProposal {
        id: ProposalId(77),
        owner: ControllerId(3),
        epoch: row.offer.key.producer_epoch,
        mission: None,
        valid_until: row.offer.expires,
        command: CoreCommand::QueueProduction {
            factory: row.offer.key.producer,
            definition: row.offer.key.definition.clone(),
            job: row.job,
        },
    };
    h.record_capability_emitted(&s, index, &proposal);
    let charged = h.ledger.used(AuthorizationId(1));
    h.retire_capability_unsubmitted(&s).unwrap();
    assert_eq!(h.ledger.used(AuthorizationId(1)), charged);
    assert_eq!(
        h.capability_supply.as_ref().unwrap().work[&index].row.state,
        CapabilityWorkState::EmittedUnresolved
    );
    assert!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .quarantined_producer(row.offer.key.producer, None)
    );
}
#[test]
fn no_emit_retirement_releases_only_its_own_hold_and_keeps_tombstone() {
    let (mut h, s) = fixture();
    let index = one(&mut h, &s);
    hold(&mut h, &s, index);
    let job = h.capability_supply.as_ref().unwrap().work[&index].row.job;
    h.retire_capability_unsubmitted(&s).unwrap();
    assert_eq!(
        h.ledger.reservation_charge(ReservationId(job.0)),
        Some(ResourceAmount::default())
    );
    assert_eq!(
        h.capability_supply.as_ref().unwrap().work[&index].row.state,
        CapabilityWorkState::RetiredUnsubmitted
    );
    assert!(!h.capability_bound_producer(index, UnitId(1)));
    assert!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .work
            .contains_key(&index)
    );
}
#[test]
fn known_pending_suppresses_scheduling_but_never_changes_operations_ready_gap() {
    let (mut h, s) = fixture();
    let before = h.capability_views(&s).unwrap();
    let _ = one(&mut h, &s);
    let after = h.capability_views(&s).unwrap();
    assert_eq!(
        before.iter().map(|v| v.ready_shortfall).collect::<Vec<_>>(),
        after.iter().map(|v| v.ready_shortfall).collect::<Vec<_>>()
    );
    assert!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .work
            .values()
            .all(|w| h
                .capability_supply
                .as_ref()
                .unwrap()
                .pending_value(w.row.platoon)
                > 0.)
    );
    assert!(h.append_capability_work(&s).unwrap().is_empty());
}
#[test]
fn stable_request_id_revision_and_nonrenewing_expiry() {
    let (h, s) = fixture();
    let mut views = h.capability_views(&s).unwrap();
    assert!(!views.is_empty());
    let authorization = h.ledger.authorization(AuthorizationId(1)).unwrap();
    let mut r = CapabilitySupplyRuntime::new(vec![], 1);
    r.sync_requests(0, s.tick, authorization, &views);
    let key = (views[0].platoon, views[0].mission);
    let old = r.requests[&key].demand.binding.clone();
    views[0].expires = Tick(views[0].expires.0 + 1000);
    views[0].ready_shortfall = views[0].ready_shortfall.map(|v| v + 1.);
    r.sync_requests(0, Tick(s.tick.0 + 30), authorization, &views);
    let new = &r.requests[&key].demand.binding;
    assert_eq!(new.request, old.request);
    assert_eq!(new.issued, old.issued);
    assert_eq!(new.expires, old.expires);
    assert_eq!(new.revision, old.revision + 1);
    assert_eq!(new.epoch, old.epoch);
}
#[test]
fn repeated_ordinary_defers_consume_no_job_slots_and_report_history_is_bounded() {
    let (mut h, mut s) = fixture();
    s.resources = ResourceAmount::default();
    let len = h.plans.len();
    for tick in 1..400 {
        s.tick = Tick(tick * 30);
        if s.tick >= h.limit {
            break;
        }
        // Refresh real observation authority; no World stepping occurs.
        h.team.step(&s, &AdapterFeedback::default()).unwrap();
        h.operations
            .as_mut()
            .unwrap()
            .update(&mut h.team, &s)
            .unwrap();
        h.refresh_strategic(&s).unwrap();
        assert!(h.append_capability_work(&s).unwrap().is_empty());
    }
    assert_eq!(h.plans.len(), len);
    assert!(h.capability_supply.as_ref().unwrap().work.is_empty());
    assert!(h.capability_supply.as_ref().unwrap().records.len() <= MAX_RECORDS);
}
#[test]
fn omitted_mode_does_not_query_or_modify_host_program() {
    let (mut h, s) = fixture();
    h.capability_supply = None;
    let before = serde_json::to_value(&h.plans).unwrap();
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert_eq!(serde_json::to_value(&h.plans).unwrap(), before);
}

#[test]
fn full_catalog_is_filtered_by_exact_current_menu_and_relevant_overflow_refuses() {
    let (mut h, mut s) = fixture();
    let runtime = h.capability_supply.as_mut().unwrap();
    let source = runtime.products[0].clone();
    for index in 0..200 {
        let mut extra = source.clone();
        extra.definition = format!("unavailable-{index}");
        runtime.products.push(extra);
    }
    let producers = h.capability_producers(&s);
    let products = h
        .capability_supply
        .as_ref()
        .unwrap()
        .relevant_products(&s, &producers)
        .unwrap();
    assert_eq!(products.len(), 1);
    assert_eq!(products[0].definition, "armpw");
    s.profiles.get_mut("armlab").unwrap().build_options =
        (0..129).map(|i| format!("relevant-{i}")).collect();
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .relevant_products(&s, &producers)
            .unwrap_err(),
        supply::SupplyReason::BoundsExceeded
    );
}

#[test]
fn actual_intent_expiry_prevents_new_requests_without_renewing_any_epoch() {
    let (mut h, mut s) = fixture();
    let intent = h
        .macro_planner
        .as_ref()
        .unwrap()
        .report()
        .current_intent
        .unwrap();
    s.tick = intent.valid_until;
    assert!(h.capability_military_remaining(s.tick).is_none());
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert!(h.capability_supply.as_ref().unwrap().requests.is_empty());
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .report()
            .current_intent
            .unwrap(),
        intent
    );
}

fn executor_fixture(original: &str) -> (StrategyController<OpeningHost>, ActorSnapshot) {
    let (mut h, mut s) = fixture_config(
        |config| {
            config.macro_strategy_per_side = Some([
                Some(ach_core::strategic_opening::StrategicOpeningConfig {
                    assignment: ach_core::strategic_opening::StrategicAssignment::MilitaryFirst,
                    ..Default::default()
                }),
                None,
            ]);
        },
        |host| {
            host.ledger_limit = ResourceAmount::new(100., 3000.);
            host.ledger = BudgetLedger::default();
            host.ledger
                .grant(Authorization {
                    id: AuthorizationId(1),
                    limit: host.ledger_limit,
                    expires: host.limit,
                })
                .unwrap();
        },
    );
    s.profiles.get_mut("armlab").unwrap().build_options = vec!["armpw".into(), "armrock".into()];
    let mut step = h.plans[0].clone();
    step.kind = OpeningStepKind::Produce;
    step.definition = original.into();
    step.producer_definition = Some("armlab".into());
    step.after = Some(vec![]);
    step.siting = None;
    step.not_before_tick = None;
    h.plans = vec![step];
    h.initial_plan_len = 0;
    h.ledger_limit = ResourceAmount::new(100., 3000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    // The fixture already stepped the real team at tick1. A host poll is a new
    // observation and must obey the same strict increasing clock as native use.
    s.tick = Tick(2);
    h.snapshot = Some(s.clone());
    (
        StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), h),
        s,
    )
}
fn executor_poll(
    controller: &mut StrategyController<OpeningHost>,
    s: &ActorSnapshot,
) -> Vec<minibar::QueuedAction> {
    let resource = |value: f64| minibar::ResourceObservation {
        stored: value,
        capacity: 10000.,
        income_per_second: 0.,
        expense_per_second: 0.,
    };
    controller.strategy_mut().snapshot = Some(s.clone());
    let actions = controller.poll(&StrategyObservation {
        tick: s.tick.0,
        side: 0,
        map_size: Vec2::new(s.map_size.x, s.map_size.z),
        metal: resource(s.resources.metal),
        energy: resource(s.resources.energy),
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    });
    assert!(
        controller.strategy().error.is_none(),
        "{:?}",
        controller.strategy().error
    );
    actions
}
#[test]
fn real_executor_bypasses_unaffordable_authored_rocket_without_rewriting_it() {
    let (mut controller, s) = executor_fixture("armrock");
    let before = serde_json::to_value(&controller.strategy().plans[0]).unwrap();
    let actions = executor_poll(&mut controller, &s);
    let h = controller.strategy();
    assert_eq!(serde_json::to_value(&h.plans[0]).unwrap(), before);
    assert!(!h.submitted.contains(&0));
    assert_eq!(h.bridge.jobs().count(), 1);
    let job = h.bridge.jobs().next().unwrap();
    assert_eq!(job.definition(), "armpw");
    assert_eq!(job.state(), S::Dispatched);
    let work = h
        .capability_supply
        .as_ref()
        .unwrap()
        .work
        .values()
        .next()
        .unwrap();
    assert_eq!(work.row.job, job.job());
    assert_eq!(work.row.sequence, Some(actions[0].sequence));
    assert_eq!(actions.len(), 1);
    assert!(matches!(
        actions[0].action,
        minibar::StrategyAction::FactoryQueue { .. }
    ));
    assert_eq!(
        h.ledger.reservation_charge(ReservationId(job.job().0)),
        Some(s.profiles["armpw"].cost)
    );
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .report()
            .admissions
            .iter()
            .any(|a| a.job == job.job() && a.phase == "dispatched")
    );
}
#[test]
fn real_executor_original_dispatch_consumes_funding_before_supply_poll() {
    let (mut controller, s) = executor_fixture("armpw");
    let actions = executor_poll(&mut controller, &s);
    let h = controller.strategy();
    assert_eq!(actions.len(), 1);
    assert!(h.submitted.contains(&0));
    assert_eq!(h.bridge.jobs().count(), 1);
    assert_eq!(h.plans.len(), 1);
    assert!(h.capability_supply.as_ref().unwrap().work.is_empty());
    assert_eq!(h.ledger.used(AuthorizationId(1)), s.profiles["armpw"].cost);
}

fn observe(h: &mut OpeningHost, s: &ActorSnapshot, index: usize) -> CapabilityWorkState {
    let mut runtime = h.capability_supply.take().unwrap();
    runtime.observe(h, s);
    let state = runtime.work[&index].row.state;
    h.capability_supply = Some(runtime);
    state
}

#[test]
fn full_work_release_enrollment_reset_and_explicit_loss_are_distinct() {
    let (mut h, mut s) = fixture();
    let index = one(&mut h, &s);
    hold(&mut h, &s, index);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    h.capability_supply
        .as_mut()
        .unwrap()
        .work
        .get_mut(&index)
        .unwrap()
        .row
        .state = CapabilityWorkState::EmittedUnresolved;
    h.bridge
        .register_production(ConstructionSubmission {
            job: row.job,
            builder: row.offer.key.producer,
            definition: row.offer.key.definition.clone(),
            deadline: row.offer.expires,
            proposal: ProposalId(789),
            sequence: 789,
            tick: s.tick,
        })
        .unwrap();
    let project = ach_core::opening::ConstructionId(900);
    let unit = UnitId(99);
    for event in [
        E::Accepted,
        E::Ordered { project },
        E::Placed {
            project,
            frame: unit,
        },
        E::Progress {
            project,
            progress: 1.,
            spent: row.offer.cost,
        },
    ] {
        h.bridge.record(row.job, s.tick, event).unwrap();
    }
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::FullWorkUnreleased
    );
    h.bridge
        .record(
            row.job,
            s.tick,
            E::Completed {
                project,
                frame: unit,
            },
        )
        .unwrap();
    // Exact release with no current own product does not prove loss/readiness.
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::EmittedUnresolved
    );
    let p = &s.profiles[&row.offer.key.definition];
    s.units.push(OwnUnit {
        id: unit,
        definition: row.offer.key.definition.clone(),
        position: s.units[0].position,
        health: p.health,
        max_health: p.health,
        active: true,
        role: UnitRole::Combat,
        range: p.range,
        speed: p.speed,
    });
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::ReleasedUnenrolled
    );
    s.tick = Tick(2);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::ReleasedReserve
    );
    h.team.transfer_reserve(unit, row.platoon, s.tick).unwrap();
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::ResetPending
    );
    s.tick = Tick(3);
    let reset = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let acknowledgments = reset
        .commands
        .iter()
        .filter(|p| {
            p.command.unit() == unit
                && matches!(
                    p.command,
                    CoreCommand::CancelOrders { .. }
                        | CoreCommand::SetFireTarget { target: None, .. }
                )
        })
        .map(|p| CommandResult {
            proposal: p.id,
            accepted: true,
            reason: None,
        })
        .collect::<Vec<_>>();
    assert_eq!(acknowledgments.len(), 2);
    s.tick = Tick(4);
    h.team
        .step(
            &s,
            &AdapterFeedback {
                commands: acknowledgments,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::ReadyForRequest
    );
    s.units.retain(|u| u.id != unit);
    s.tick = Tick(5);
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::EmittedUnresolved
    );
    h.observe_capability_feedback(
        &s,
        &AdapterFeedback {
            own_lifecycle: vec![OwnLifecycleEvent {
                unit,
                side: 0,
                tick: s.tick,
                kind: OwnLifecycleKind::Reclaimed,
            }],
            ..Default::default()
        },
    );
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::EmittedUnresolved
    );
    // Alternative valid event stream: destruction proves loss. This uses a
    // fresh ledger; it does not overwrite the prior reclaim with destruction.
    let mut losses = ach_core::own_lifecycle::OwnLossLedger::default();
    losses.ingest(
        &s,
        &[OwnLifecycleEvent {
            unit,
            side: 0,
            tick: s.tick,
            kind: OwnLifecycleKind::Destroyed,
        }],
    );
    h.capability_supply.as_mut().unwrap().losses = losses;
    assert_eq!(observe(&mut h, &s, index), CapabilityWorkState::Lost);
}

#[path = "whole_job_capability_host_tests.rs"]
mod whole_job_capability_host_tests;
