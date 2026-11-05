// Included in strategic_runner::tests to reuse its source-backed prepared Host.
fn whole_job_ready_host() -> (OpeningHost, ActorSnapshot, usize) {
    let (mut h, s) = whole_job_source_fixture();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let index = *h
        .economic_steps
        .keys()
        .next()
        .expect("actual safe power quote must reach actor");
    assert!(h.whole_job_selected_transfer(&s, index));
    (h, s, index)
}
fn whole_job_source_fixture() -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = host(true);
    h.plans.clear();
    h.initial_plan_len = 0;
    h.ledger_limit = ResourceAmount::new(125., 10000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    let profile = s.profiles["armck"].clone();
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "armck".into(),
        position: h.home,
        health: profile.health,
        max_health: profile.health,
        active: true,
        role: UnitRole::Builder,
        range: profile.range,
        speed: profile.speed,
    });
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap());
    for unit in &s.units {
        let definition = h.siting.catalog.get_by_name(&unit.definition).unwrap().1;
        if let Some(class) = &definition.strategic.movement_class {
            s.own_movement_classes.insert(unit.id, class.clone());
        }
    }
    s.tick = Tick(90);
    s.resources = ResourceAmount::new(1000., 20.);
    h.income = ResourceAmount::new(20., 50.);
    h.upkeep = ResourceAmount::new(0., 52.);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        assignment: macro_core::StrategicAssignment::MilitaryFirst,
        whole_job_allocation: true,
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
            net_energy_flow: h.income.energy - h.upkeep.energy,
            lifetime_limit: h.ledger_limit,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(0.),
            raid_shortfall: Some(0.),
            visible_opportunity: true,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    h.macro_planner = Some(runtime);
    h.capability_supply = Some(capability_runner::CapabilitySupplyRuntime::new(
        crate::opening::source_capability_products(&h.siting.catalog),
        1,
    ));
    (h, s)
}
#[test]
fn whole_job_actual_economic_producer_keeps_original_site_and_source_price() {
    let (h, s, index) = whole_job_ready_host();
    let offer = &h.economic_steps[&index];
    assert_eq!(offer.definition, "armwin");
    assert_eq!(offer.source_cost, s.profiles["armwin"].cost);
    assert!(offer.site.dispatchable());
    assert_eq!(h.plans[index].position, offer.position);
    assert_eq!(h.plans[index].facing, offer.facing);
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[1].complete,
        "actual complete no-factory scan is known no qualified work"
    );
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .current_charges(),
        Default::default()
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
struct WholeJobDispatchHarness {
    host: OpeningHost,
    snapshot: ActorSnapshot,
    index: usize,
    result: Option<Result<(), AdapterError>>,
}
impl Strategy for WholeJobDispatchHarness {
    fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
        // Existing earlier poll actions and their sequence must survive cloned staging.
        emitter.emit(minibar::StrategyAction::Cancel {
            target: minibar::strategy::CancelTarget::Orders {
                entity: minibar::EntityId::from_raw(1),
            },
        });
        let step = self.host.plans[self.index].clone();
        let builder = self.host.economic_steps[&self.index].builder;
        self.result = Some(self.host.dispatch_whole_job(
            &self.snapshot,
            self.index,
            builder,
            &step,
            None,
            emitter,
            &mut vec![],
        ));
    }
}
fn whole_job_observation() -> StrategyObservation {
    let resource = minibar::ResourceObservation {
        stored: 0.,
        capacity: 0.,
        income_per_second: 0.,
        expense_per_second: 0.,
    };
    StrategyObservation {
        tick: 90,
        side: 0,
        map_size: Vec2::new(4096., 4096.),
        metal: resource,
        energy: resource,
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    }
}
fn next_prepared_id(h: &mut OpeningHost, builder: UnitId) -> ProposalId {
    let epoch = h.team.roster().token(builder).unwrap().epoch;
    let batch = h
        .team
        .prepare_quartermaster_batch(vec![(
            CoreCommand::CancelOrders { unit: builder },
            epoch,
            h.limit,
        )])
        .unwrap();
    batch.proposals()[0].id
}
#[test]
fn whole_job_actual_host_failure_at_every_phase_preserves_all_live_state_and_ids() {
    for phase in 1..=6 {
        let (mut h, s, index) = whole_job_ready_host();
        h.whole_job.fail_phase = Some(phase);
        let before_intent = h
            .macro_planner
            .as_ref()
            .unwrap()
            .controller
            .intent()
            .unwrap()
            .clone();
        let builder = h.economic_steps[&index].builder;
        let next = next_prepared_id(&mut h, builder);
        let harness = WholeJobDispatchHarness {
            host: h,
            snapshot: s,
            index,
            result: None,
        };
        let mut controller =
            StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
        let actions = controller.poll(&whole_job_observation());
        assert_eq!(actions.len(), 1, "phase {phase}: staged command leaked");
        let harness = controller.strategy_mut();
        assert!(harness.result.as_ref().unwrap().is_err());
        let h = &mut harness.host;
        assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
        assert!(h.bridge.jobs().next().is_none());
        assert!(!h.submitted.contains(&index));
        assert_eq!(
            h.macro_planner.as_ref().unwrap().controller.intent(),
            Some(&before_intent)
        );
        assert_eq!(
            h.macro_planner
                .as_ref()
                .unwrap()
                .controller
                .current_charges(),
            Default::default()
        );
        assert_eq!(
            next_prepared_id(h, builder),
            next,
            "phase {phase}: live IDs advanced"
        );
        assert!(h.pending.sequence_for_proposal(next).is_none());
    }
}
#[test]
fn whole_job_actual_host_commit_installs_exact_job_and_original_emitter_prefix() {
    let (h, s, index) = whole_job_ready_host();
    let cost = h.economic_steps[&index].source_cost;
    let before = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .intent()
        .unwrap()
        .clone();
    let job = JobId(1 + index as u64);
    let harness = WholeJobDispatchHarness {
        host: h,
        snapshot: s,
        index,
        result: None,
    };
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    let actions = controller.poll(&whole_job_observation());
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].sequence, 1);
    assert_eq!(actions[1].sequence, 2);
    let harness = controller.strategy_mut();
    harness.result.take().unwrap().unwrap();
    let h = &harness.host;
    assert_eq!(
        h.ledger.reservation_charge(ReservationId(job.0)),
        Some(cost)
    );
    assert_eq!(h.bridge.job(job).unwrap().state(), S::Dispatched);
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .current_charges()
            .economy,
        cost
    );
    let after = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .intent()
        .unwrap();
    assert_eq!(
        (
            before.epoch,
            before.revision,
            before.valid_until,
            before.posture
        ),
        (
            after.epoch,
            after.revision,
            after.valid_until,
            after.posture
        )
    );
    assert!(after.caps.economy.covers(cost));
    assert!(h.submitted.contains(&index));
    assert!(h.whole_job.input.is_none());
}

#[test]
fn whole_job_class_demand_urgency_is_order_independent_and_sites_stay_distinct() {
    for reverse in [false, true] {
        let (mut h, s, index) = whole_job_ready_host();
        let mut first = h.economic_steps[&index].clone();
        first.urgency = 2;
        let mut second = first.clone();
        second.urgency = 7;
        second.position.x += 32.;
        let mut offers = vec![first, second];
        if reverse {
            offers.reverse();
        }
        h.begin_whole_job_frame(&s).unwrap();
        h.whole_job_economic_pool(&s, &offers, [true; 2], &h.prepare_economic_categories(&s))
            .unwrap();
        let input = h.whole_job.input.as_ref().unwrap();
        let econ = input
            .demands
            .iter()
            .filter(|d| d.category == macro_core::MacroCategory::Economy)
            .collect::<Vec<_>>();
        assert_eq!(econ.len(), 1);
        assert_eq!(econ[0].priority, 7);
        assert_eq!(input.feedback[0].quotes.len(), 2);
        assert_eq!(
            input.feedback[0].quotes[0].key.demand,
            input.feedback[0].quotes[1].key.demand
        );
        assert_ne!(
            input.feedback[0].quotes[0].key.candidate,
            input.feedback[0].quotes[1].key.candidate
        );
    }
}
#[test]
fn whole_job_skipped_unknown_factory_cannot_become_known_empty_donor() {
    let (mut h, mut s, _) = whole_job_ready_host();
    let p = s.profiles["armlab"].clone();
    s.units.push(OwnUnit {
        id: UnitId(99),
        definition: "armlab".into(),
        position: Point2::new(1400., 1400.),
        health: p.health,
        max_health: p.health,
        active: true,
        role: UnitRole::Factory,
        range: p.range,
        speed: p.speed,
    });
    // No ownership token exists for this newly observed producer. The original
    // filter skips it, but the typed completeness receipt must retain the unknown.
    h.begin_whole_job_frame(&s).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(!input.feedback[1].complete);
    let d = ach_core::whole_job_allocation::allocate(input).unwrap();
    assert_eq!(
        d.feedback[1].knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
}
#[test]
fn whole_job_diagnostic_labels_cannot_change_typed_donor_permission_or_wire() {
    let (mut h, s, _) = whole_job_ready_host();
    h.begin_whole_job_frame(&s).unwrap();
    let mut row = crate::opening::EconomicOfferCensusRow::new(s.tick);
    row.mark_quote_unknown(crate::opening::EconomicScanUnknown::UntypedEgress);
    row.count("armwin", "everything_looks_allowed");
    let serialized = serde_json::to_value(&row).unwrap();
    assert_eq!(
        serialized.as_object().unwrap().len(),
        3,
        "private completeness must not change census wire"
    );
    h.whole_job_economic_pool(
        &s,
        &[],
        [row.quote_scan_complete(); 2],
        &h.prepare_economic_categories(&s),
    )
    .unwrap();
    assert_eq!(
        ach_core::whole_job_allocation::allocate(h.whole_job.input.as_ref().unwrap())
            .unwrap()
            .feedback[0]
            .knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
    row.stages.clear();
    row.count("all", "renamed_display_label");
    assert!(!row.quote_scan_complete());
    let mut known = crate::opening::EconomicOfferCensusRow::new(s.tick);
    known.count("all", "unknown_is_only_display_text");
    assert!(known.quote_scan_complete());
}
#[test]
fn whole_job_stale_controller_frame_cannot_commit_or_fall_back_to_a_route_replay() {
    let (mut h, s, index) = whole_job_ready_host();
    let old = h.whole_job.input.as_ref().unwrap().clone();
    // Any accounting revision invalidates the exact prepared frame, even when
    // monetary values remain equal and the physical tick did not advance.
    let runtime = h.macro_planner.as_mut().unwrap();
    let current = runtime.controller.records().last().unwrap().input.clone();
    runtime.controller.decide(current).unwrap();
    assert!(!h.whole_job_selected_transfer(&s, index));
    let offer = &h.economic_steps[&index];
    assert!(!h.whole_job_cached_selected(&s, index, offer.builder, &h.plans[index]));
    assert_ne!(runtime_revision(&h, s.tick), old.frame.charge_version);
}
fn runtime_revision(h: &OpeningHost, tick: Tick) -> u64 {
    h.macro_planner
        .as_ref()
        .unwrap()
        .controller
        .whole_job_frame(
            tick,
            999,
            1,
            [1; 32],
            h.ledger.authorization(AuthorizationId(1)).unwrap(),
        )
        .unwrap()
        .charge_version
}

#[test]
fn whole_job_unused_second_source_preparation_retires_after_first_commit_clears_book() {
    let (mut h, s, index) = whole_job_ready_host();
    let chosen = h.economic_steps[&index].clone();
    let second = h
        .whole_job
        .economic
        .iter()
        .map(|(o, _)| o)
        .find(|o| {
            o.definition == chosen.definition
                && o.position != chosen.position
                && o.site.dispatchable()
        })
        .expect("actual source pool must contain another safe exact site")
        .clone();
    let second_index = h.plans.len();
    let mut step = h.plans[index].clone();
    step.position = second.position;
    step.facing = second.facing;
    h.plans.push(step);
    h.economic_steps.insert(second_index, second.clone());
    h.bind_whole_job_economic(second_index, &second);
    assert!(h.whole_job_selected_transfer(&s, second_index));
    let harness = WholeJobDispatchHarness {
        host: h,
        snapshot: s,
        index,
        result: None,
    };
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    let actions = controller.poll(&whole_job_observation());
    assert_eq!(actions.len(), 2);
    let harness = controller.strategy_mut();
    harness.result.take().unwrap().unwrap();
    assert!(harness.host.whole_job.input.is_none());
    harness.host.finish_whole_job_frame(&harness.snapshot);
    assert!(
        harness.host.submitted.contains(&second_index),
        "unused transfer-dependent source plan leaked past book invalidation"
    );
    assert!(harness.host.retired_offers.contains(&second_index));
    assert_eq!(harness.host.bridge.jobs().count(), 1);
    assert_eq!(
        harness.host.ledger.used(AuthorizationId(1)),
        chosen.source_cost
    );
}

#[test]
fn whole_job_real_economic_executor_commits_source_power_with_no_second_site_pass() {
    let (mut h, mut s) = whole_job_source_fixture();
    s.tick = Tick(180);
    h.snapshot = Some(s.clone());
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), h);
    let mut observation = whole_job_observation();
    observation.tick = s.tick.0;
    let actions = controller.poll(&observation);
    let h = controller.strategy();
    assert!(h.error.is_none(), "{:?}", h.error);
    let report = h.macro_planner.as_ref().unwrap().report();
    assert_eq!(report.whole_job_allocations.len(), 1);
    let transfer = report.whole_job_allocations[0]
        .decision
        .transfer
        .as_ref()
        .unwrap();
    assert_eq!(transfer.quote.key.definition, "armwin");
    assert_eq!(h.ledger.used(AuthorizationId(1)), s.profiles["armwin"].cost);
    assert_eq!(h.bridge.jobs().count(), 1);
    assert!(!actions.is_empty());
}
#[test]
fn whole_job_omitted_receipt_is_counted_and_zero_does_not_change_off_wire() {
    let (mut h, s, index) = whole_job_ready_host();
    let report = h.macro_planner.as_ref().unwrap().report();
    let value = serde_json::to_value(&report).unwrap();
    assert!(value.get("whole_job_allocations_omitted").is_none());
    assert!(value.get("whole_job_quotes_omitted").is_none());
    let runtime = h.macro_planner.as_mut().unwrap();
    runtime.config.max_records = 1;
    // Saturate diagnostics with an existing valid receipt without changing money.
    let input = h.whole_job.input.as_ref().unwrap();
    runtime.whole_job_allocations.push(WholeJobAdmissionRecord {
        job: JobId(9999),
        decision: ach_core::whole_job_allocation::allocate(input).unwrap(),
    });
    let harness = WholeJobDispatchHarness {
        host: h,
        snapshot: s,
        index,
        result: None,
    };
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    controller.poll(&whole_job_observation());
    let harness = controller.strategy_mut();
    harness.result.take().unwrap().unwrap();
    let report = harness.host.macro_planner.as_ref().unwrap().report();
    assert_eq!(report.whole_job_allocations.len(), 1);
    assert_eq!(report.whole_job_allocations_omitted, 1);
    assert_eq!(
        serde_json::to_value(report).unwrap()["whole_job_allocations_omitted"],
        1
    );
}
#[test]
fn whole_job_absent_capability_feedback_stays_unknown_even_with_legacy_production() {
    let (mut h, s, _) = whole_job_ready_host();
    h.capability_supply = None;
    h.begin_whole_job_frame(&s).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    let d = ach_core::whole_job_allocation::allocate(input).unwrap();
    assert_eq!(
        d.feedback[1].knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
    assert!(d.transfer.is_none());
}

#[test]
fn whole_job_bounded_eight_site_scan_cannot_donate_when_ninth_site_is_viable() {
    let (mut h, mut s) = whole_job_source_fixture();
    s.units.retain(|u| u.id == UnitId(2));
    s.own_movement_classes.retain(|id, _| *id == UnitId(2));
    s.resources.energy = 200.;
    h.upkeep.energy = 70.;
    let runtime = h.macro_planner.as_mut().unwrap();
    let mut strategy = runtime.controller.records().last().unwrap().input.clone();
    strategy.stocks = s.resources;
    strategy.net_energy_flow = h.income.energy - h.upkeep.energy;
    runtime.controller.decide(strategy).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    let builder = s.own(UnitId(2)).unwrap();
    let mut positions = vec![];
    for x in [-192., -96., 0., 96., 192.] {
        for z in [-192., -96., 96., 192.] {
            positions.push(Point2::new(h.home.x + x, h.home.z + z));
        }
    }
    positions.sort_by(|a, b| {
        builder
            .position
            .distance(*a)
            .total_cmp(&builder.position.distance(*b))
    });
    let target = h.siting.catalog.get_by_name("armwin").unwrap().1;
    let snapped = |p: Point2| {
        let n = minibar::placement::snap_position(
            Vec2::new(p.x, p.z),
            target.strategic.footprint,
            minibar::BuildFacing::East,
        );
        Point2::new(n.x, n.z)
    };
    let reserved = positions
        .iter()
        .take(8)
        .map(|p| crate::opening::ProposedFootprint {
            definition: "armwin".into(),
            position: snapped(*p),
            facing: BuildFacing::East,
        })
        .collect::<Vec<_>>();
    let cfg = h.economic.clone().unwrap();
    let forecast = crate::opening::EconomicForecast {
        stocks: s.resources,
        capacity: h.capacity,
        income: h.income,
        upkeep: h.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: h.ledger_limit,
        expected_wind: h.expected_wind,
        wind_allowed: h.wind_allowed,
    };
    let mut row = crate::opening::EconomicOfferCensusRow::new(s.tick);
    let offers = crate::opening::prepare_economic_construction_with_census(
        &s,
        &h.siting.map,
        &h.siting.catalog,
        &cfg,
        &forecast,
        h.home,
        h.limit.0,
        &BTreeSet::new(),
        &[],
        &[],
        &reserved,
        None,
        Some(&mut row),
    )
    .unwrap();
    let assessed = row
        .stages
        .iter()
        .filter(|(key, _)| key.starts_with("armwin/site_") && *key != "armwin/site_rejected")
        .map(|(_, n)| *n)
        .sum::<u32>();
    assert_eq!(assessed, 8, "actual scan must never query the ninth site");
    assert!(
        offers.is_empty(),
        "all eight bounded candidates are reserved"
    );
    // Separate fixture verification, OUTSIDE the actual offer scan: the omitted
    // ninth site has a valid original source route/placement and productive horizon.
    let ninth = crate::opening::assess_construction_site(
        &s,
        &h.siting.map,
        &h.siting.catalog,
        UnitId(2),
        "armwin",
        snapped(positions[8]),
        BuildFacing::East,
        h.home,
        &cfg.safety,
        &[],
        &reserved,
    )
    .unwrap();
    assert!(matches!(
        ninth.status,
        crate::opening::ConstructionSiteStatus::HomeClear
            | crate::opening::ConstructionSiteStatus::NeedsReposition
    ));
    assert!(
        !row.quote_scan_complete(),
        "eight blocked candidates cannot certify an unexamined feasible ninth"
    );
    assert_eq!(row.quote_positions_omitted(), 12);
    h.whole_job_economic_pool(
        &s,
        &offers,
        [row.quote_scan_complete(); 2],
        &h.prepare_economic_categories(&s),
    )
    .unwrap();
    let decision =
        ach_core::whole_job_allocation::allocate(h.whole_job.input.as_ref().unwrap()).unwrap();
    assert_eq!(
        decision.feedback[0].knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
    assert!(decision.transfer.is_none());
}

#[test]
fn whole_job_real_from_prepared_grant_survives_horizon_without_changing_intent_clock() {
    let (mut h, s) = host(true);
    let grant = h.ledger.authorization(AuthorizationId(1)).unwrap().clone();
    assert_eq!(grant.expires, Tick(h.limit.0 + 1));
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        whole_job_allocation: true,
        ..Default::default()
    })
    .unwrap();
    runtime
        .controller
        .decide(macro_core::StrategicInput {
            tick: s.tick,
            horizon: h.limit,
            stocks: s.resources,
            net_energy_flow: 0.,
            lifetime_limit: h.ledger_limit,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(0.),
            raid_shortfall: Some(0.),
            visible_opportunity: false,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    let intent = runtime.controller.intent().unwrap().clone();
    h.macro_planner = Some(runtime);
    h.begin_whole_job_frame(&s).unwrap();
    let frame = h
        .whole_job
        .input
        .as_ref()
        .expect("real ledger9001 must cover Strategy9000")
        .frame;
    assert_eq!(frame.expires, grant.expires);
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.intent(),
        Some(&intent)
    );
    assert_eq!(
        h.ledger.authorization(AuthorizationId(1)).unwrap().expires,
        grant.expires
    );
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .whole_job_frame(h.limit, 2, 1, [1; 32], &grant)
            .is_err()
    );
}

fn whole_job_actual_llt_fixture() -> (OpeningHost, ActorSnapshot) {
    whole_job_actual_llt_fixture_variant(false)
}
fn whole_job_actual_llt_fixture_variant(extractor_asset: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = whole_job_source_fixture();
    s.units.retain(|u| u.id == UnitId(2));
    s.own_movement_classes.retain(|id, _| *id == UnitId(2));
    s.units[0].position = Point2::new(h.home.x + 160., h.home.z + 32.);
    let asset = if extractor_asset { "armmex" } else { "armlab" };
    let p = &s.profiles[asset];
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: asset.into(),
        position: if extractor_asset {
            Point2::new(768., 768.)
        } else {
            Point2::new(h.home.x + 320., h.home.z + 160.)
        },
        health: p.health,
        max_health: p.health,
        active: true,
        role: p.role,
        range: p.range,
        speed: 0.,
    });
    if extractor_asset {
        // Real source factory supply remains present, outside the pressured
        // extractor's construction neighborhood. No factory apron blocks this
        // fixture's LLT search; all original egress checks still run.
        s.units[0].position = Point2::new(608., 800.);
        let p = &s.profiles["armlab"];
        s.units.push(OwnUnit {
            id: UnitId(4),
            definition: "armlab".into(),
            position: Point2::new(3040., 768.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
    }
    s.contacts.push(Contact {
        id: UnitId(900),
        identity: Some("armpw".into()),
        position: Point2::new(h.home.x + 800., h.home.z + 160.),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s.tick = Tick(180);
    s.resources.energy = 1000.;
    h.upkeep.energy = 40.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        assignment: macro_core::StrategicAssignment::EconomyFirst,
        whole_job_allocation: true,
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
            net_energy_flow: 10.,
            lifetime_limit: h.ledger_limit,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(0.),
            raid_shortfall: Some(0.),
            visible_opportunity: false,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    h.macro_planner = Some(runtime);
    (h, s)
}
#[test]
fn whole_job_actual_llt_quote_keeps_original_military_category() {
    let (mut h, s) = whole_job_actual_llt_fixture();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    let product = input
        .products
        .iter()
        .find(|p| p.definition == "armllt")
        .expect("actual source must qualify LLT placement/egress");
    assert_eq!(
        category(&s.profiles["armllt"]),
        macro_core::MacroCategory::Military
    );
    assert_eq!(
        product.category,
        macro_core::MacroCategory::Military,
        "economic actor must not rewrite original category"
    );
}

fn whole_job_category_context(
    mut h: OpeningHost,
    mut s: ActorSnapshot,
    military: bool,
    power: bool,
    second_factory: bool,
) -> (OpeningHost, ActorSnapshot) {
    if second_factory {
        let p = &s.profiles["armlab"];
        s.units.push(OwnUnit {
            id: UnitId(4),
            definition: "armlab".into(),
            position: Point2::new(h.home.x + 600., h.home.z + 160.),
            health: p.health,
            max_health: p.health,
            active: true,
            role: UnitRole::Factory,
            range: p.range,
            speed: 0.,
        });
    }
    s.tick = Tick(s.tick.0 + 90);
    s.resources.energy = if power { 20. } else { 1000. };
    h.upkeep.energy = if power { 52. } else { 40. };
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        assignment: if military {
            macro_core::StrategicAssignment::MilitaryFirst
        } else {
            macro_core::StrategicAssignment::EconomyFirst
        },
        whole_job_allocation: true,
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
            net_energy_flow: h.income.energy - h.upkeep.energy,
            lifetime_limit: h.ledger_limit,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: true,
            bootstrap_economy: None,
            defense_shortfall: Some(0.),
            raid_shortfall: Some(0.),
            visible_opportunity: military,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    h.macro_planner = Some(runtime);
    h.investment = investment_runner::InvestmentRuntime::new(None, h.side, "armcom")
        .unwrap()
        .with_census(true);
    (h, s)
}
#[test]
fn whole_job_actual_llt_uses_original_military_baseline_allowance() {
    let (h, s) = whole_job_actual_llt_fixture();
    let (mut h, s) = whole_job_category_context(h, s, true, false, false);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let index = *h
        .economic_steps
        .keys()
        .next()
        .expect("funded actual Military LLT must stay visible");
    assert_eq!(h.plans[index].definition, "armllt");
    assert!(!h.whole_job_selected_transfer(&s, index));
}
#[test]
fn whole_job_actual_llt_selected_transfer_charges_only_military() {
    let (mut h, s) = whole_job_actual_llt_fixture();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let index = *h
        .economic_steps
        .keys()
        .next()
        .expect("actual LLT should be selected");
    assert_eq!(h.plans[index].definition, "armllt");
    assert!(h.whole_job_selected_transfer(&s, index));
    let cost = s.profiles["armllt"].cost;
    let mut observation = whole_job_observation();
    observation.tick = s.tick.0;
    let harness = WholeJobDispatchHarness {
        host: h,
        snapshot: s,
        index,
        result: None,
    };
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    let actions = controller.poll(&observation);
    assert_eq!(actions.len(), 2);
    let harness = controller.strategy_mut();
    harness.result.take().unwrap().unwrap();
    let runtime = harness.host.macro_planner.as_ref().unwrap();
    assert_eq!(runtime.controller.current_charges().military, cost);
    assert_eq!(
        runtime.controller.current_charges().economy,
        ResourceAmount::default()
    );
    assert_eq!(
        runtime.jobs.values().next().unwrap().category,
        macro_core::MacroCategory::Military
    );
    assert_eq!(
        runtime.whole_job_allocations[0]
            .decision
            .transfer
            .as_ref()
            .unwrap()
            .receiver,
        macro_core::MacroCategory::Military
    );
}
#[test]
fn whole_job_actual_bounded_power_does_not_contaminate_military_supply() {
    let (h, s) = whole_job_source_fixture();
    let (mut h, s) = whole_job_category_context(h, s, true, true, false);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let categories = h.prepare_economic_categories(&s);
    let row = h.investment.census.as_ref().unwrap().rows.last().unwrap();
    assert!(!row.quote_scan_complete_for(macro_core::MacroCategory::Economy, &categories));
    assert!(row.quote_scan_complete_for(macro_core::MacroCategory::Military, &categories));
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(!input.feedback[0].complete);
    assert!(input.feedback[1].complete);
    assert_eq!(
        input
            .products
            .iter()
            .find(|p| p.definition == "armwin")
            .unwrap()
            .category,
        macro_core::MacroCategory::Economy
    );
    let index = *h.economic_steps.keys().next().unwrap();
    assert!(h.whole_job_selected_transfer(&s, index));
}
#[test]
fn whole_job_actual_bounded_llt_blocks_military_donation_despite_known_factory_pool() {
    let (h, s) = whole_job_actual_llt_fixture();
    let (mut h, s) = whole_job_category_context(h, s, true, true, true);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let categories = h.prepare_economic_categories(&s);
    let row = h.investment.census.as_ref().unwrap().rows.last().unwrap();
    assert!(!row.quote_scan_complete_for(macro_core::MacroCategory::Military, &categories));
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw"),
        "real factory quote must be retained"
    );
    assert!(
        input.feedback[0]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armwin"),
        "individually qualified real Power receiver must remain"
    );
    assert!(!input.feedback[1].complete);
    let book = ach_core::whole_job_allocation::prepare_quote_book(input).unwrap();
    for q in input.feedback[0]
        .quotes
        .iter()
        .filter(|q| q.key.definition == "armwin")
    {
        let p = book.preview_exact(&q.key).unwrap();
        assert!(p.transfer.is_none());
        assert_eq!(
            p.feedback[1].knowledge,
            ach_core::whole_job_allocation::Knowledge::Unknown
        );
    }
}
#[test]
fn whole_job_actual_factory_and_llt_share_priority_protected_military_book() {
    let (h, s) = whole_job_actual_llt_fixture_variant(true);
    let (mut h, s) = whole_job_category_context(h, s, true, true, false);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[1].complete,
        "one actual LLT source search and factory pool are complete"
    );
    let tower = input.feedback[1]
        .quotes
        .iter()
        .find(|q| q.key.definition == "armllt")
        .unwrap();
    let pawn = input.feedback[1]
        .quotes
        .iter()
        .find(|q| q.key.definition == "armpw")
        .unwrap();
    let priority = |q: &ach_core::whole_job_allocation::WholeJobQuote| {
        input
            .demands
            .iter()
            .find(|d| d.id == q.key.demand)
            .unwrap()
            .priority
    };
    assert!(priority(pawn) > priority(tower));
    let d = ach_core::whole_job_allocation::allocate(input).unwrap();
    let t = d.transfer.unwrap();
    assert_eq!(t.receiver, macro_core::MacroCategory::Economy);
    let protected = t.protected_donor.unwrap();
    assert!(priority(&protected) >= priority(pawn));
    assert_eq!(protected.key.definition, "armpw");
    assert!(
        d.after
            .military
            .covers(input.charges.military.plus(protected.cost))
    );
}

#[test]
fn whole_job_bootstrap_ordinary_economy_keeps_original_military_gate() {
    let (mut h, s) = whole_job_source_fixture();
    let pending = ResourceAmount::new(54., 900.);
    let early = macro_core::BootstrapEconomyInput {
        construction_ready: true,
        unreserved_cost: pending,
    };
    let mut runtime = OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
        assignment: macro_core::StrategicAssignment::MilitaryFirst,
        whole_job_allocation: true,
        feasible_supply: true,
        bootstrap_economy: true,
        ..Default::default()
    })
    .unwrap();
    runtime.bootstrap_ready = false;
    runtime.bootstrap_economy = Some(early.clone());
    runtime
        .controller
        .decide(macro_core::StrategicInput {
            tick: s.tick,
            horizon: h.limit,
            stocks: s.resources,
            net_energy_flow: h.income.energy - h.upkeep.energy,
            lifetime_limit: h.ledger_limit,
            lifetime_used: ResourceAmount::default(),
            baseline_charge: Some(ResourceAmount::default()),
            category_charges: Some(Default::default()),
            bootstrap_ready: false,
            bootstrap_economy: Some(early),
            defense_shortfall: Some(70.),
            raid_shortfall: Some(0.),
            visible_opportunity: false,
            urgent_defense: false,
            anonymous_contacts: 0,
        })
        .unwrap();
    assert!(
        runtime
            .controller
            .available_new_allowance(macro_core::MacroCategory::Economy, s.tick)
            .unwrap()
            .covers(s.profiles["armwin"].cost)
    );
    assert!(
        runtime
            .controller
            .available_new_allowance(macro_core::MacroCategory::Military, s.tick)
            .is_none()
    );
    h.macro_planner = Some(runtime);
    h.begin_whole_job_frame(&s).unwrap();
    assert!(
        h.whole_job.capability.is_none(),
        "original Military gate stops preparation before any mixed demand book can exist"
    );
    assert!(
        h.whole_job.input.is_some(),
        "early Economy alone may have an allocation view with unknown Military knowledge"
    );
    h.append_economic_work(&s, false).unwrap();
    let index = *h.economic_steps.keys().next().expect(
        "already-authorized ordinary economy offer must survive unavailable allocation knowledge",
    );
    let offer = &h.economic_steps[&index];
    assert_eq!(offer.definition, "armwin");
    assert!(
        !h.whole_job_selected_transfer(&s, index),
        "ordinary eligibility is never transfer authority"
    );
    let step = h.plans[index].clone();
    assert!(h.strategic_job_allowed(&s, index, &step).unwrap());
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .available_new_allowance(macro_core::MacroCategory::Military, s.tick)
            .is_none()
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .whole_job_allocations
            .is_empty()
    );
}

#[test]
fn whole_job_evaluation_receipt_reports_actual_unknown_donor_without_query_replay() {
    use super::super::whole_job_diagnostics::EvaluationStage;
    let (mut h, s) = whole_job_source_fixture();
    h.capability_supply = None;
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.economic_steps.is_empty(),
        "incomplete donor cannot fund the real source power quote"
    );
    let rows = &h.macro_planner.as_ref().unwrap().whole_job_evaluations;
    let row = rows
        .iter()
        .find(|r| r.stage == EvaluationStage::Book)
        .expect("actual original book evaluation needs a receipt");
    assert_eq!(
        row.feedback.as_ref().unwrap()[1].knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
    assert!(row.candidates.iter().any(|q| {
        q.definition == "armwin"
            && q.refusals
                .contains(&ach_core::whole_job_allocation::Refusal::DonorUnknown)
    }));
    assert_eq!(row.source_complete.unwrap()[1], false);
    assert!(row.headroom.unwrap().economy.metal < s.profiles["armwin"].cost.metal);
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .whole_job_allocations
            .is_empty()
    );
}

#[test]
fn whole_job_evaluation_retention_changes_no_actor_choice_preparation_or_authority() {
    let mut results = vec![];
    for retain in [true, false] {
        let (mut h, s) = whole_job_source_fixture();
        h.macro_planner.as_mut().unwrap().whole_job_evaluation_limit = if retain {
            super::super::whole_job_diagnostics::MAX_EVALUATIONS
        } else {
            0
        };
        h.investment = investment_runner::InvestmentRuntime::new(
            Some(investment_runner::OpeningInvestmentConfig {
                behavior: ach_core::platoon_policy::PolicyBehavior::Sampled,
                seed: 1241,
                model: None,
            }),
            h.side,
            "armcom",
        )
        .unwrap();
        h.begin_whole_job_frame(&s).unwrap();
        h.append_economic_work(&s, false).unwrap();
        // Reuse the actual cached offer pool to take more sampled policy decisions;
        // no receipt collector can consume or replace the actor RNG.
        let offers = h
            .whole_job
            .economic
            .iter()
            .map(|(o, _)| o.clone())
            .collect::<Vec<_>>();
        let forecast = crate::opening::EconomicForecast {
            stocks: s.resources,
            capacity: h.capacity,
            income: h.income,
            upkeep: h.upkeep,
            committed: ResourceAmount::default(),
            remaining_authorization: h.ledger_limit.minus(h.ledger.used(AuthorizationId(1))),
            expected_wind: h.expected_wind,
            wind_allowed: h.wind_allowed,
        };
        for _ in 0..16 {
            h.choose_investment_offer(&s, &forecast, &offers, &Default::default())
                .unwrap();
        }
        let r = h.macro_planner.as_ref().unwrap();
        assert_eq!(r.whole_job_evaluations.is_empty(), !retain);
        assert_eq!(r.whole_job_evaluations_omitted == 0, retain);
        results.push(serde_json::json!({"plans":h.plans,"actor":h.investment.decisions,"input":h.whole_job.input,"ledger":h.ledger.used(AuthorizationId(1)),"intent":r.controller.intent(),"charges":r.controller.current_charges(),"allocations":r.whole_job_allocations}));
    }
    assert_eq!(
        results[0], results[1],
        "retention and explicit truncation are passive across actual sampled actor/RNG, site-preparation and authority state"
    );
}
#[test]
fn whole_job_evaluation_preserves_exact_actual_expired_frame_error() {
    use super::super::whole_job_diagnostics::EvaluationStage;
    let (mut h, mut s) = whole_job_source_fixture();
    s.tick = h.limit;
    h.begin_whole_job_frame(&s).unwrap();
    assert!(h.whole_job.input.is_none());
    let r = h.macro_planner.as_ref().unwrap();
    let row = r.whole_job_evaluations.last().unwrap();
    assert_eq!(row.stage, EvaluationStage::Frame);
    assert!(row.source_quote_counts.is_none());
    assert!(row.source_complete.is_none());
    assert!(row.demand_count.is_none());
    assert_eq!(row.error, Some(CoreError::InvalidInput));
    assert!(r.whole_job_allocations.is_empty());
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
#[test]
fn whole_job_evaluation_captures_actual_stale_admission_without_replaying_site() {
    use super::super::whole_job_diagnostics::{CurrentRefusal, EconomicResult};
    let (mut h, s, index) = whole_job_ready_host();
    let offer = h.economic_steps[&index].clone();
    let runtime = h.macro_planner.as_mut().unwrap();
    let input = runtime.controller.records().last().unwrap().input.clone();
    runtime.controller.decide(input).unwrap();
    assert!(!h.whole_job_economic_allowed(&s, &offer));
    let r = h.macro_planner.as_ref().unwrap();
    let row = r.whole_job_evaluations.last().unwrap();
    assert_eq!(
        row.economic.as_ref().unwrap().reason,
        EconomicResult::Current(CurrentRefusal::Core(CoreError::StaleRevision))
    );
    assert!(!row.economic.as_ref().unwrap().allowed);
    assert!(r.whole_job_allocations.is_empty());
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
#[test]
fn whole_job_evaluation_default_off_report_has_identical_omitted_fields() {
    let runtime =
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig::default()).unwrap();
    let report = serde_json::to_value(runtime.report()).unwrap();
    assert!(report.get("whole_job_evaluations").is_none());
    assert!(report.get("whole_job_evaluations_omitted").is_none());
}

#[test]
fn whole_job_evaluation_typed_bounded_facts_keep_receiver_eligible_and_banks_separate() {
    use super::super::whole_job_diagnostics::EvaluationStage;
    let (h, _, _) = whole_job_ready_host();
    let row = h
        .macro_planner
        .as_ref()
        .unwrap()
        .whole_job_evaluations
        .iter()
        .find(|r| r.stage == EvaluationStage::Book)
        .unwrap();
    let facts = row
        .economic_unknown
        .as_ref()
        .expect("original typed source scan is captured");
    assert!(facts[0].contains(&crate::opening::EconomicScanUnknown::BoundedCandidates));
    assert!(!facts[1].contains(&crate::opening::EconomicScanUnknown::BoundedCandidates));
    assert_eq!(
        row.feedback.as_ref().unwrap()[0].knowledge,
        ach_core::whole_job_allocation::Knowledge::Unknown
    );
    assert!(row.candidates.iter().any(|q| q.definition == "armwin"
        && q.outcome == ach_core::whole_job_allocation::Outcome::Reallocated
        && q.cost == Some(ResourceAmount::new(40., 175.))));
}

#[test]
fn whole_job_evaluation_pretty_json_size_envelope_covers_full_bounded_summaries() {
    use super::super::whole_job_diagnostics::{
        CandidateEvaluation, EconomicEvaluation, EconomicResult,
    };
    use ach_core::whole_job_allocation as a;
    let (mut h, s) = whole_job_source_fixture();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let source = h
        .macro_planner
        .as_ref()
        .unwrap()
        .whole_job_evaluations
        .iter()
        .find(|r| !r.candidates.is_empty())
        .unwrap()
        .clone();
    for name in ["A".repeat(14), "\0".repeat(96)] {
        let mut row = source.clone();
        row.tick = Tick(u64::MAX);
        row.pass_revision = u64::MAX;
        row.observed_builders = usize::MAX;
        row.demand_count = Some(usize::MAX);
        row.source_quote_counts = Some([usize::MAX; 2]);
        let amount = ResourceAmount::new(f64::MIN_POSITIVE * 1.23456789012345, f64::MAX);
        let bank = macro_core::CategoryAmounts {
            economy: amount,
            military: amount,
        };
        row.caps = Some(bank);
        row.charges = bank;
        row.headroom = Some(bank);
        row.pending_mandatory = Some(amount);
        row.protected_baseline = Some(amount);
        if let Some(f) = &mut row.frame {
            f.tick = Tick(u64::MAX);
            f.snapshot_revision = u64::MAX;
            f.charge_version = u64::MAX;
            f.intent_epoch = u64::MAX;
            f.intent_revision = u64::MAX;
            f.catalog_revision = u64::MAX;
            f.catalog_hash = [255; 32];
            f.authorization = AuthorizationId(u64::MAX);
            f.expires = Tick(u64::MAX);
        }
        row.error = Some(CoreError::MissingPrerequisite);
        row.economic = Some(EconomicEvaluation {
            candidate: Some(u64::MAX),
            builder: UnitId(u64::MAX),
            definition: name.clone(),
            position: Point2::new(f32::MAX, f32::MIN_POSITIVE),
            cost: amount,
            allowed: false,
            reason: EconomicResult::MissingCachedQuote,
        });
        row.candidates.clear();
        row.rejected.clear();
        let padded_len = |r: &super::super::whole_job_diagnostics::WholeJobEvaluation| {
            let mut v = serde_json::to_value(r).unwrap();
            for _ in 0..16 {
                v = serde_json::json!({"padding":v});
            }
            serde_json::to_vec_pretty(&v).unwrap().len()
        };
        assert!(
            padded_len(&row) <= 8192,
            "source context envelope includes32spaces of outer JSON indentation"
        );
        for candidate in 0..64 {
            if candidate % 2 == 0 {
                row.candidates.push(CandidateEvaluation {
                    candidate: u64::MAX,
                    demand: u64::MAX,
                    definition: name.clone(),
                    cost: Some(amount),
                    outcome: a::Outcome::Reallocated,
                    refusals: vec![
                        a::Refusal::CeilingBelowQuote,
                        a::Refusal::DonorUnknown,
                        a::Refusal::DonorProtected,
                        a::Refusal::NumericalConservation,
                        a::Refusal::HigherPriorityReceiver,
                    ],
                });
            } else {
                row.rejected.push(a::RejectedQuote {
                    category: macro_core::MacroCategory::Military,
                    key: a::QuoteKey {
                        candidate: u64::MAX,
                        demand: u64::MAX,
                        revision: u32::MAX,
                        producer: UnitId(u64::MAX),
                        owner: ControllerId(u64::MAX),
                        epoch: u64::MAX,
                        definition: name.clone(),
                        count: u8::MAX,
                    },
                    reason: a::QuoteProblem::NonMoneyQualification,
                });
            }
        }
        let name_bytes = serde_json::to_vec(&name).unwrap().len();
        let bound = 8192 + 64 * (1280 + 2 * name_bytes);
        assert!(
            padded_len(&row) <= bound,
            "valid+rejected quotes share original total64 bound; encoded name bytes, not nominal chars"
        );
    }
}
