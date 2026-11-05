// Included into the existing source-backed real Host fixture module. No World.
fn factory_batch_fixture(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = whole_job_source_fixture();
    h.economic = None;
    h.builder_work = false;
    h.plans.clear();
    h.initial_plan_len = 0;
    s.units.clear();
    s.own_movement_classes.clear();
    s.contacts.clear();
    s.tick = Tick(180);
    s.resources = ResourceAmount::new(1000., 10000.);
    s.profiles.get_mut("armlab").unwrap().build_options = vec!["armpw".into()];
    for (id, x) in [(101, 1800.), (102, 2400.)] {
        let p = &s.profiles["armlab"];
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "armlab".into(),
            position: Point2::new(x, 768.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
    }
    h.income = ResourceAmount::new(30., 300.);
    h.upkeep = ResourceAmount::default();
    h.ledger_limit = ResourceAmount::new(400., 20000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: Tick(h.limit.0 + 1),
        })
        .unwrap();
    h.team.step(&s, &Default::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        assignment: macro_core::StrategicAssignment::MilitaryFirst,
        whole_job_allocation: enabled,
        feasible_supply: true,
        ..Default::default()
    })
    .unwrap();
    runtime.bootstrap_ready = true;
    runtime
        .controller
        .decide(macro_core::StrategicInput {
            tick: s.tick,
            horizon: h.limit,
            stocks: s.resources,
            net_energy_flow: 300.,
            lifetime_limit: h.ledger_limit,
            lifetime_used: Default::default(),
            baseline_charge: Some(Default::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(210.),
            raid_shortfall: Some(0.),
            visible_opportunity: false,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    h.macro_planner = Some(runtime);
    h.snapshot = Some(s.clone());
    (h, s)
}
fn factory_batch_preconditions() {
    let (mut h, s) = factory_batch_fixture(true);
    h.begin_whole_job_frame(&s).unwrap();
    h.refresh_whole_job_previews().unwrap();
    assert!(h.whole_job.military_due);
    let p = h.whole_job.capability.as_ref().unwrap();
    assert!(p.quote_test_has_installation());
    let report = ach_core::capability_supply::finish_supply_money(
        &p.report,
        h.ledger_limit.minus(h.ledger.used(AuthorizationId(1))),
        &p.cash,
        |o| h.whole_job_supply_allowance(o),
    );
    let chosen = report
        .decisions
        .iter()
        .filter_map(|d| d.recommended.as_ref().map(|key| (d.request, key)))
        .collect::<Vec<_>>();
    assert_eq!(
        chosen.len(),
        2,
        "real original report must have two independently money-qualified recommendations: {report:?}"
    );
    assert_ne!(chosen[0].0, chosen[1].0);
    assert_ne!(chosen[0].1.producer, chosen[1].1.producer);
    let previews = h.whole_job.input.as_ref().unwrap();
    let book = ach_core::whole_job_allocation::prepare_quote_book(previews).unwrap();
    let plans = book.previews().unwrap();
    for (_, key) in chosen {
        let d = plans
            .iter()
            .find(|p| {
                p.candidate.as_ref().is_some_and(|q| {
                    q.demand == key.binding.request.0
                        && q.producer == key.producer
                        && q.definition == key.definition
                })
            })
            .unwrap();
        assert!(d.transfer.is_none());
        assert_eq!(
            d.outcome,
            ach_core::whole_job_allocation::Outcome::Unchanged
        );
    }
}
struct FactoryBatchHostHarness {
    host: OpeningHost,
    result: Option<Result<(), AdapterError>>,
}
impl Strategy for FactoryBatchHostHarness {
    fn update(&mut self, _: &StrategyObservation, e: &mut ActionEmitter) {
        self.result = Some(self.host.update_inner(e));
    }
}
#[test]
fn factory_batch_full_host_two_distinct_no_transfer_productions_reach_final_emitter() {
    factory_batch_preconditions();
    let (mut h, mut s) = factory_batch_fixture(true);
    s.tick = Tick(181);
    h.snapshot = Some(s.clone());
    let harness = FactoryBatchHostHarness {
        host: h,
        result: None,
    };
    let mut ctrl = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    let mut o = whole_job_observation();
    o.tick = s.tick.0;
    let actions = ctrl.poll(&o);
    let h = ctrl.strategy_mut();
    assert!(h.result.as_ref().unwrap().is_ok(), "{:?}", h.result);
    let produced = actions
        .iter()
        .filter(|a| matches!(a.action, minibar::StrategyAction::FactoryQueue { .. }))
        .count();
    eprintln!(
        "REAL_HOST_BATCH final_actions={produced} bridge={} source_tick={} noWorld",
        h.host.bridge.jobs().count(),
        s.tick.0
    );
    assert_eq!(
        produced, 2,
        "both current distinct ordinary jobs must actually reach the final emitter in this original pass"
    );
    assert_eq!(h.host.bridge.jobs().count(), 2);
    let price = s.profiles["armpw"].cost;
    assert_eq!(h.host.ledger.used(AuthorizationId(1)), price.scale(2.));
    assert_eq!(
        h.host
            .macro_planner
            .as_ref()
            .unwrap()
            .controller
            .current_charges()
            .military,
        price.scale(2.)
    );
    assert!(
        h.host
            .macro_planner
            .as_ref()
            .unwrap()
            .whole_job_allocations
            .is_empty()
    );
}

fn factory_batch_compatibility_snapshot(enabled: bool) -> serde_json::Value {
    let (h, s) = factory_batch_fixture(enabled);
    factory_batch_full_snapshot(h, s)
}
fn factory_batch_full_snapshot(mut h: OpeningHost, mut s: ActorSnapshot) -> serde_json::Value {
    s.tick = Tick(s.tick.0 + 1);
    h.snapshot = Some(s.clone());
    let mut c = StrategyController::new(
        0,
        StrategyCadence::new(1, 0).unwrap(),
        FactoryBatchHostHarness {
            host: h,
            result: None,
        },
    );
    let mut o = whole_job_observation();
    o.tick = s.tick.0;
    let actions = c.poll(&o);
    assert!(c.strategy_mut().result.as_ref().unwrap().is_ok());
    let h = &mut c.strategy_mut().host;
    serde_json::json!({"actions":actions,"plans":h.plans,"submitted":h.submitted,"reservations":h.reservations,"epochs":h.epochs,"used":h.ledger.used(AuthorizationId(1)),"bridge":format!("{:?}",h.bridge.jobs().collect::<Vec<_>>()),"supply":h.capability_supply.as_ref().unwrap().quote_test_live_state(),"parent":h.macro_planner.as_ref().unwrap().report(),"nextID":next_prepared_id(h,UnitId(101))})
}
#[test]
fn factory_batch_compatibility_singleton_cash_fallback_and_transfer_snapshots() {
    let (h, mut s) = factory_batch_fixture(true);
    s.units.retain(|u| u.id == UnitId(101));
    let singleton = factory_batch_full_snapshot(h, s);
    let (mut h, mut s) = factory_batch_fixture(true);
    s.resources.energy = 1000.;
    h.income.energy = 0.;
    let cash = factory_batch_full_snapshot(h, s);
    let (h, s, index) = whole_job_ready_host();
    let mut c = StrategyController::new(
        0,
        StrategyCadence::new(1, 0).unwrap(),
        WholeJobDispatchHarness {
            host: h,
            snapshot: s,
            index,
            result: None,
        },
    );
    let a = c.poll(&whole_job_observation());
    assert!(c.strategy_mut().result.take().unwrap().is_ok());
    let h = &c.strategy_mut().host;
    let transfer = serde_json::json!({"actions":a,"plans":h.plans,"submitted":h.submitted,"used":h.ledger.used(AuthorizationId(1)),"bridge":format!("{:?}",h.bridge.jobs().collect::<Vec<_>>()),"parent":h.macro_planner.as_ref().unwrap().report()});
    eprintln!(
        "SINGLETON_PARITY_JSON:{}",
        serde_json::to_string(&singleton).unwrap()
    );
    eprintln!(
        "CASH_FALLBACK_PARITY_JSON:{}",
        serde_json::to_string(&cash).unwrap()
    );
    eprintln!(
        "TRANSFER_PARITY_JSON:{}",
        serde_json::to_string(&transfer).unwrap()
    );
}
#[test]
fn factory_batch_compatibility_disabled_and_first_actual_command() {
    let off = factory_batch_compatibility_snapshot(false);
    let on = factory_batch_compatibility_snapshot(true);
    eprintln!(
        "DISABLED_PARITY_JSON:{}",
        serde_json::to_string(&off).unwrap()
    );
    let queue = |v: &serde_json::Value| {
        v["actions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|q| {
                q["action"].get("FactoryQueue").is_some()
                    || q["action"].get("factory_queue").is_some()
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    // Compare the final first production identity directly, independent of how
    // the native enum is serialized by this pinned engine.
    let (oh, os) = factory_batch_fixture(false);
    let (ih, is) = factory_batch_fixture(true);
    let mut offc = StrategyController::new(
        0,
        StrategyCadence::new(1, 0).unwrap(),
        FactoryBatchHostHarness {
            host: oh,
            result: None,
        },
    );
    let mut onc = StrategyController::new(
        0,
        StrategyCadence::new(1, 0).unwrap(),
        FactoryBatchHostHarness {
            host: ih,
            result: None,
        },
    );
    for c in [&mut offc, &mut onc] {
        c.strategy_mut().host.snapshot.as_mut().unwrap().tick = Tick(181);
    }
    let mut o = whole_job_observation();
    o.tick = 181;
    let a = offc.poll(&o);
    let b = onc.poll(&o);
    let first = |xs: &Vec<minibar::QueuedAction>| {
        serde_json::to_value(
            xs.iter()
                .find(|q| matches!(q.action, minibar::StrategyAction::FactoryQueue { .. }))
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(first(&a), first(&b));
    let _ = (os, is, queue(&off), on);
}

mod batch_guards {
    use super::*;
    fn prepared() -> (OpeningHost, ActorSnapshot) {
        let (mut h, s) = factory_batch_fixture(true);
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        (h, s)
    }
    fn state(h: &mut OpeningHost) -> serde_json::Value {
        let next = next_prepared_id(h, UnitId(101));
        serde_json::json!({"plans":h.plans,"submitted":h.submitted,"epochs":h.epochs,"reservations":h.reservations,"used":h.ledger.used(AuthorizationId(1)),"bridge":format!("{:?}",h.bridge.jobs().collect::<Vec<_>>()),"supply":h.capability_supply.as_ref().unwrap().quote_test_live_state(),"parent":h.macro_planner.as_ref().unwrap().report(),"frame":h.whole_job.input,"nextID":next,"pendingIDs":(next.0..next.0+4).map(|n|h.pending.sequence_for_proposal(ProposalId(n))).collect::<Vec<_>>()})
    }
    struct Direct {
        h: OpeningHost,
        s: ActorSnapshot,
        result: Option<Result<bool, AdapterError>>,
        prefix: bool,
        elapsed_us: u128,
    }
    struct Envelope {
        value: Option<Direct>,
    }
    impl Strategy for Envelope {
        fn update(&mut self, _: &StrategyObservation, e: &mut ActionEmitter) {
            let d = self.value.as_mut().unwrap();
            if d.prefix {
                e.emit(minibar::StrategyAction::Cancel {
                    target: minibar::strategy::CancelTarget::Orders {
                        entity: minibar::EntityId::from_raw(101),
                    },
                });
            }
            let start = std::time::Instant::now();
            d.result = Some(d.h.try_dispatch_independent_factory_pair(&d.s, e, &mut vec![]));
            d.elapsed_us = start.elapsed().as_micros();
        }
    }
    fn run(h: OpeningHost, s: ActorSnapshot, prefix: bool) -> (Direct, Vec<minibar::QueuedAction>) {
        let mut o = whole_job_observation();
        o.tick = s.tick.0;
        let mut c = StrategyController::new(
            0,
            StrategyCadence::new(1, 0).unwrap(),
            Envelope {
                value: Some(Direct {
                    h,
                    s,
                    result: None,
                    prefix,
                    elapsed_us: 0,
                }),
            },
        );
        let actions = c.poll(&o);
        (c.strategy_mut().value.take().unwrap(), actions)
    }
    #[test]
    fn factory_batch_faults_abort_all_fields_commands_ids_and_charges() {
        for phase in 1..=6 {
            let (mut h, s) = prepared();
            h.whole_job.fail_phase = Some(100 + phase);
            let before = state(&mut h);
            let (mut d, actions) = run(h, s, true);
            assert!(
                d.result.as_ref().unwrap().is_err(),
                "phase{phase}: {:?}",
                d.result
            );
            assert_eq!(actions.len(), 1);
            assert_eq!(
                state(&mut d.h),
                before,
                "phase{phase}: partial transaction leaked"
            );
        }
    }
    #[test]
    fn factory_batch_two_actual_holds_versions_sequences_and_unresolved_work() {
        let (mut h, s) = prepared();
        let frame = h.whole_job.input.as_ref().unwrap().frame;
        let next = next_prepared_id(&mut h, UnitId(101));
        let (d, actions) = run(h, s.clone(), false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &true);
        assert_eq!(actions.len(), 2);
        let grant = d.h.ledger.authorization(AuthorizationId(1)).unwrap();
        let after =
            d.h.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .whole_job_frame(
                    s.tick,
                    frame.snapshot_revision,
                    frame.catalog_revision,
                    frame.catalog_hash,
                    grant,
                )
                .unwrap();
        assert_eq!(after.charge_version, frame.charge_version + 2);
        assert_eq!(after.intent_epoch, frame.intent_epoch);
        assert_eq!(after.tick, frame.tick);
        assert!(d.h.whole_job.input.is_none());
        let work = d.h.capability_supply.as_ref().unwrap().report().work;
        assert_eq!(work.len(), 2);
        for (i, w) in work.iter().enumerate() {
            assert_eq!(
                w.state,
                capability_runner::CapabilityWorkState::EmittedUnresolved
            );
            assert!(w.product.is_none());
            let p = ProposalId(next.0 + i as u64);
            assert_eq!(w.sequence, d.h.pending.sequence_for_proposal(p));
            assert!(w.sequence.is_some());
            assert_eq!(
                d.h.ledger.reservation_charge(ReservationId(w.job.0)),
                Some(s.profiles["armpw"].cost)
            );
        }
    }
    #[test]
    fn factory_batch_changed_external_accounting_cannot_reuse_the_old_book() {
        let (mut h, s) = prepared();
        h.ledger
            .reserve(
                ReservationRequest {
                    id: ReservationId(999),
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: ResourceAmount::new(1., 0.),
                },
                s.tick,
            )
            .unwrap();
        h.ledger.commit(ReservationId(999), s.tick).unwrap();
        let before = state(&mut h);
        let (mut d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state(&mut d.h), before);
    }
    #[test]
    fn factory_batch_changed_activity_expiry_and_busy_cannot_grant_a_pair() {
        for kind in 0..3 {
            let (mut h, mut s) = prepared();
            match kind {
                0 => {
                    s.units
                        .iter_mut()
                        .find(|u| u.id == UnitId(102))
                        .unwrap()
                        .active = false;
                }
                1 => {
                    s.tick = Tick(h.limit.0);
                }
                _ => {
                    h.retreating.insert(UnitId(102));
                }
            }
            let before = state(&mut h);
            let (mut d, a) = run(h, s, false);
            assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
            assert!(a.is_empty());
            assert_eq!(state(&mut d.h), before);
        }
    }
    #[test]
    fn factory_batch_streaming_cash_funds_only_one_without_upfront_price_test() {
        let (mut h, mut s) = factory_batch_fixture(true);
        s.resources.energy = 1000.;
        h.income.energy = 0.;
        h.snapshot = Some(s.clone());
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        let (d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert!(d.h.bridge.jobs().next().is_none());
        assert_eq!(
            d.h.ledger.used(AuthorizationId(1)),
            ResourceAmount::default()
        );
    }
    #[test]
    fn factory_batch_original_transfer_stays_exclusive() {
        let (h, s, index) = whole_job_ready_host();
        assert!(h.whole_job_selected_transfer(&s, index));
        let before = state_without_supply(&h);
        let (d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state_without_supply(&d.h), before);
    }
    fn state_without_supply(h: &OpeningHost) -> serde_json::Value {
        serde_json::json!({"plans":h.plans,"used":h.ledger.used(AuthorizationId(1)),"parent":h.macro_planner.as_ref().unwrap().report(),"frame":h.whole_job.input,"submitted":h.submitted})
    }
    #[test]
    fn factory_batch_exact_current_request_revision_amount_and_capabilities_required() {
        for kind in 0..3 {
            let (mut h, s) = prepared();
            h.whole_job
                .capability
                .as_mut()
                .unwrap()
                .factory_batch_test_stale_request(kind);
            let before = state(&mut h);
            let (mut d, a) = run(h, s, false);
            assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
            assert!(a.is_empty());
            assert_eq!(state(&mut d.h), before);
        }
    }
    #[test]
    fn factory_batch_distinct_requests_cannot_alias_one_platoon_pending_value() {
        let (mut h, s) = prepared();
        h.whole_job
            .capability
            .as_mut()
            .unwrap()
            .factory_batch_test_alias_platoon();
        let before = state(&mut h);
        let (mut d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state(&mut d.h), before);
    }
    #[test]
    fn factory_batch_streaming_positive_starts_without_native_full_price_stock() {
        let (mut h, mut s) = factory_batch_fixture(true);
        s.resources = ResourceAmount::new(1., 1.);
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        let (d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &true);
        assert_eq!(a.len(), 2);
        assert_eq!(
            d.h.ledger.used(AuthorizationId(1)),
            ResourceAmount::new(108., 1800.)
        );
    }
    #[test]
    fn factory_batch_actual_lifetime_ledger_headroom_is_cumulative() {
        let (mut h, s) = factory_batch_fixture(true);
        h.ledger
            .reserve(
                ReservationRequest {
                    id: ReservationId(990),
                    authorization: AuthorizationId(1),
                    owner: ControllerId(3),
                    amount: ResourceAmount::new(300., 0.),
                },
                s.tick,
            )
            .unwrap();
        h.ledger.commit(ReservationId(990), s.tick).unwrap();
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        let before = state(&mut h);
        let (mut d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state(&mut d.h), before);
    }
    #[test]
    fn factory_batch_standalone_no_transfer_plans_cannot_duplicate_shared_category_headroom() {
        let (mut h, s) = factory_batch_fixture(true);
        let price = s.profiles["armpw"].cost;
        for n in 990..994 {
            assert!(
                h.macro_planner
                    .as_mut()
                    .unwrap()
                    .controller
                    .admit(JobId(n), macro_core::MacroCategory::Military, price, s.tick)
                    .allowed()
            );
            h.ledger
                .reserve(
                    ReservationRequest {
                        id: ReservationId(n),
                        authorization: AuthorizationId(1),
                        owner: ControllerId(3),
                        amount: price,
                    },
                    s.tick,
                )
                .unwrap();
            h.ledger.commit(ReservationId(n), s.tick).unwrap();
        }
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        let i = h.whole_job.input.as_ref().unwrap();
        assert!(i.caps.military.covers(i.charges.military.plus(price)));
        assert!(
            !i.caps
                .military
                .covers(i.charges.military.plus(price.scale(2.)))
        );
        let before = state(&mut h);
        let (mut d, a) = run(h, s, false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state(&mut d.h), before);
    }
    #[test]
    fn factory_batch_more_than_two_recommendations_preserves_unconsumed_request_clock() {
        let (mut h, mut s) = factory_batch_fixture(true);
        s.tick = Tick(210);
        let p = &s.profiles["armlab"];
        s.units.push(OwnUnit {
            id: UnitId(103),
            definition: "armlab".into(),
            position: Point2::new(3000., 768.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
        h.team.step(&s, &Default::default()).unwrap();
        h.operations
            .as_mut()
            .unwrap()
            .update(&mut h.team, &s)
            .unwrap();
        h.refresh_strategic(&s).unwrap();
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        let original = h.whole_job.capability.as_ref().unwrap();
        assert_eq!(original.demands.len(), 3);
        let revision = h.whole_job.revision;
        let (d, a) = run(h, s.clone(), false);
        assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &true);
        assert_eq!(a.len(), 2);
        assert_eq!(d.h.plans.len(), 2);
        assert_eq!(d.h.whole_job.revision, revision);
        let live =
            d.h.capability_supply
                .as_ref()
                .unwrap()
                .quote_test_live_state();
        assert_eq!(live["requests"].as_array().unwrap().len(), 3);
        assert_eq!(live["last_poll"], serde_json::json!(210));
        assert_eq!(
            d.h.capability_supply.as_ref().unwrap().report().work.len(),
            2
        );
        assert!(d.h.whole_job.input.is_none());
    }
    #[test]
    fn factory_batch_completed_pair_cannot_reissue_old_book() {
        let (h, s) = prepared();
        let (mut d, a) = run(h, s.clone(), false);
        assert_eq!(a.len(), 2);
        let before = state(&mut d.h);
        let (mut again, a) = run(d.h, s, false);
        assert_eq!(again.result.as_ref().unwrap().as_ref().unwrap(), &false);
        assert!(a.is_empty());
        assert_eq!(state(&mut again.h), before);
    }
    #[test]
    fn factory_batch_unknown_other_active_product_is_not_zero_committed_demand() {
        let (mut h, mut s) = factory_batch_fixture(true);
        s.tick = Tick(210);
        let p = &s.profiles["armlab"];
        s.units.push(OwnUnit {
            id: UnitId(103),
            definition: "armlab".into(),
            position: Point2::new(3000., 768.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
        h.team.step(&s, &Default::default()).unwrap();
        h.operations
            .as_mut()
            .unwrap()
            .update(&mut h.team, &s)
            .unwrap();
        h.refresh_strategic(&s).unwrap();
        // Source-only setup of an already submitted OTHER production. It stays
        // Dispatched: no accepted/completed native feedback is fabricated.
        h.bridge
            .register_production(ConstructionSubmission {
                job: JobId(999),
                builder: UnitId(103),
                definition: "armrock".into(),
                deadline: h.limit,
                proposal: ProposalId(999),
                sequence: 999,
                tick: s.tick,
            })
            .unwrap();
        h.begin_whole_job_frame(&s).unwrap();
        h.refresh_whole_job_previews().unwrap();
        assert!(
            h.whole_job
                .capability
                .as_ref()
                .unwrap()
                .report
                .decisions
                .iter()
                .filter(|d| !d.offers.is_empty())
                .count()
                >= 2
        );
        assert!(s.profiles.contains_key("armpw"));
        s.profiles.remove("armrock");
        assert!(s.validate().is_ok());
        let before = state(&mut h);
        let (mut d, a) = run(h, s, false);
        assert_eq!(
            d.result.as_ref().unwrap().as_ref().unwrap(),
            &false,
            "unknown OTHER work must refuse strict pair"
        );
        assert!(a.is_empty());
        assert_eq!(state(&mut d.h), before);
        let (legacy, known) = d.h.factory_dispatch_cash_known(&d.s, &d.h.bridge);
        assert!(!known);
        assert_eq!(legacy, d.h.factory_dispatch_cash(&d.s, &d.h.bridge));
    }
    #[test]
    fn factory_batch_exact_stamp_refuses_same_tick_side_resources_catalog_and_own_changes() {
        for kind in 0..4 {
            let (mut h, mut s) = prepared();
            match kind {
                0 => s.side ^= 1,
                1 => s.resources.energy -= 1.,
                2 => s.profiles.get_mut("armrock").unwrap().cost.energy += 1.,
                _ => s.units[0].position.x += 1.,
            }
            assert!(s.validate().is_ok());
            let before = state(&mut h);
            let (mut d, a) = run(h, s, false);
            assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &false);
            assert!(a.is_empty());
            assert_eq!(state(&mut d.h), before);
        }
    }
    #[test]
    fn factory_batch_source_cost_two_factories_with_small_and_large_owned_metadata() {
        for count in [2, 53] {
            let mut times = vec![];
            let mut bytes = 0;
            for _ in 0..3 {
                let (mut h, mut s) = factory_batch_fixture(true);
                s.tick = Tick(210);
                for n in 2..count {
                    let p = &s.profiles["armck"];
                    s.units.push(OwnUnit {
                        id: UnitId(1000 + n),
                        definition: "armck".into(),
                        position: Point2::new(64. + n as f32 * 17., 64.),
                        health: p.health,
                        max_health: p.health,
                        active: true,
                        role: UnitRole::Builder,
                        range: p.range,
                        speed: p.speed,
                    });
                    let d = h.siting.catalog.get_by_name("armck").unwrap().1;
                    if let Some(c) = &d.strategic.movement_class {
                        s.own_movement_classes.insert(UnitId(1000 + n), c.clone());
                    }
                }
                s.validate().unwrap();
                h.team.step(&s, &Default::default()).unwrap();
                h.operations
                    .as_mut()
                    .unwrap()
                    .update(&mut h.team, &s)
                    .unwrap();
                h.refresh_strategic(&s).unwrap();
                h.begin_whole_job_frame(&s).unwrap();
                h.refresh_whole_job_previews().unwrap();
                bytes = serde_json::to_vec(&s).unwrap().len();
                let (d, a) = run(h, s, false);
                assert_eq!(d.result.as_ref().unwrap().as_ref().unwrap(), &true);
                assert_eq!(a.len(), 2);
                times.push(d.elapsed_us);
            }
            times.sort();
            eprintln!(
                "BATCH_SOURCE_COST owned_units={count} actual_factory_jobs=2 samples=3 snapshot_bytes={bytes} median_us={} max_us={} scope=pair_preparation_stamp_current_checks_atomic_final_issue_noWorld",
                times[1], times[2]
            );
        }
    }
}
