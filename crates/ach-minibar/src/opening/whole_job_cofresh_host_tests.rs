// Source-only future contract: publication must not consume actor/work cadence.
// Positive fixture control and intended RED use disjoint real Hosts. No route or
// site predicate is repeated within either actual pass.
include!("whole_job_factory_batch_host_tests.rs");
fn cofresh_publication_fixture(off_phase: bool) -> (OpeningHost, ActorSnapshot) {
    let (h, s) = whole_job_actual_llt_fixture_variant(true);
    let (h, mut s) = whole_job_category_context(h, s, true, true, false);
    let mut h = h;
    if off_phase {
        s.tick = Tick(s.tick.0 + 15);
        h.team.step(&s, &AdapterFeedback::default()).unwrap();
        h.operations
            .as_mut()
            .unwrap()
            .update(&mut h.team, &s)
            .unwrap();
    }
    (h, s)
}
#[test]
fn whole_job_cofresh_natural_economic_fixture_really_has_power_and_factory_quotes() {
    let (mut h, s) = cofresh_publication_fixture(false);
    assert_eq!(s.tick, Tick(270));
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[0]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armwin")
    );
    assert!(
        input.feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw")
    );
    assert!(
        !input.feedback[0].complete,
        "bounded power remains Unknown, never donating KnownNone"
    );
    let row = h.investment.census.as_ref().unwrap().rows.last().unwrap();
    assert!(
        row.quote_positions_omitted() > 0,
        "fixture must retain the original take8 omission"
    );
}
#[test]
fn whole_job_cofresh_military_due_pass_publishes_current_power_without_economic_actor_poll() {
    let (mut h, s) = cofresh_publication_fixture(true);
    assert_eq!(s.tick, Tick(285));
    assert!(
        !s.tick
            .0
            .is_multiple_of(h.economic.as_ref().unwrap().interval_ticks)
    );
    let work_before = serde_json::to_value(h.capability_supply.as_ref().unwrap().report()).unwrap();
    let plans_before = serde_json::to_value(&h.plans).unwrap();
    let actor_before = h.investment.decisions.len();
    let charges_before = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .current_charges();
    let intent_before = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .intent()
        .cloned();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.investment.decisions.len(),
        actor_before,
        "quote publication must not call economic actor off cadence"
    );
    assert_eq!(
        serde_json::to_value(&h.plans).unwrap(),
        plans_before,
        "no off-cadence work preparation"
    );
    assert_eq!(
        serde_json::to_value(h.capability_supply.as_ref().unwrap().report()).unwrap(),
        work_before,
        "publication must not install supply work/poll state"
    );
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .current_charges(),
        charges_before
    );
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.intent(),
        intent_before.as_ref()
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
    assert!(h.bridge.jobs().next().is_none());
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw"),
        "actual factory poll must qualify current Pawn source offer"
    );
    assert!(
        !input.feedback[0].complete,
        "diagnostic Power scan must preserve bounded Unknown"
    );
    assert!(
        input.feedback[0]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armwin"),
        "MISSING COFRESH SOURCE POOL: actual same-pass Power alternative absent solely behind economic actor cadence; it must be published without actor/work installation"
    );
}

#[test]
fn whole_job_cofresh_offdue_power_quote_cannot_bind_or_stage_receiver_transfer() {
    let (mut h, s) = cofresh_publication_fixture(true);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let (offer, key) = h
        .whole_job
        .economic
        .iter()
        .find(|(o, _)| o.definition == "armwin")
        .unwrap()
        .clone();
    assert!(!h.whole_job.economic_due);
    // The actual pure book has an independently fundable transfer alternative;
    // no altered price/cap or fabricated decision is used for this negative.
    let preview = h.whole_job_test_cached_preview(&key).unwrap();
    assert!(
        preview.transfer.is_some(),
        "fixture must reach a real exact conserving arithmetic transfer"
    );
    let before_intent = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .intent()
        .cloned();
    let before_ledger = h.ledger.used(AuthorizationId(1));
    let before_plans = serde_json::to_value(&h.plans).unwrap();
    let before_ids = next_prepared_id(&mut h, offer.builder);
    let index = h.plans.len();
    h.bind_whole_job_economic(index, &offer);
    assert!(
        !h.whole_job_has_selected(index),
        "donor-only quote must not bind selected work"
    );
    // Even a corrupted caller inserting the private selected map cannot turn
    // a DonorOnly source key into executable authority.
    h.whole_job_test_force_selected_only(index, key);
    let step = OpeningBuildStep {
        kind: offer.kind,
        definition: offer.definition.clone(),
        position: offer.position,
        facing: offer.facing,
        deadline_ticks: 900,
        producer_definition: Some(s.own(offer.builder).unwrap().definition.clone()),
        require_previous_productive: false,
        after: Some(vec![]),
        siting: None,
        not_before_tick: None,
    };
    assert!(!h.whole_job_cached_selected(&s, index, offer.builder, &step));
    assert!(!h.whole_job_selected_transfer(&s, index));
    assert_eq!(h.ledger.used(AuthorizationId(1)), before_ledger);
    assert_eq!(serde_json::to_value(&h.plans).unwrap(), before_plans);
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.intent(),
        before_intent.as_ref()
    );
    assert_eq!(next_prepared_id(&mut h, offer.builder), before_ids);
    assert!(h.bridge.jobs().next().is_none());
    let harness = CofreshRejectedDispatchHarness {
        host: h,
        snapshot: s,
        index,
        builder: offer.builder,
        step,
        result: None,
    };
    let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), harness);
    let actions = controller.poll(&whole_job_observation());
    assert_eq!(
        actions.len(),
        1,
        "offdue transaction must preserve only original emitter prefix"
    );
    assert_eq!(actions[0].sequence, 1);
    let harness = controller.strategy_mut();
    assert!(harness.result.as_ref().unwrap().is_err());
    assert_eq!(harness.host.ledger.used(AuthorizationId(1)), before_ledger);
    assert_eq!(
        next_prepared_id(&mut harness.host, offer.builder),
        before_ids
    );
    assert!(harness.host.bridge.jobs().next().is_none());
}
struct CofreshRejectedDispatchHarness {
    host: OpeningHost,
    snapshot: ActorSnapshot,
    index: usize,
    builder: UnitId,
    step: OpeningBuildStep,
    result: Option<Result<(), AdapterError>>,
}
impl Strategy for CofreshRejectedDispatchHarness {
    fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
        emitter.emit(minibar::StrategyAction::Cancel {
            target: minibar::strategy::CancelTarget::Orders {
                entity: minibar::EntityId::from_raw(1),
            },
        });
        let mut issued = vec![];
        self.result = Some(self.host.dispatch_whole_job(
            &self.snapshot,
            self.index,
            self.builder,
            &self.step,
            None,
            emitter,
            &mut issued,
        ));
        assert!(issued.is_empty());
    }
}
#[test]
fn whole_job_cofresh_power_scan_preserves_exact_original_eight_candidate_bound() {
    let (mut h, s) = cofresh_publication_fixture(true);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let row = h.investment.census.as_ref().unwrap().rows.last().unwrap();
    assert_eq!(row.host_status, "quote_only_pass_evaluated");
    let assessments = row
        .stages
        .iter()
        .filter(|(key, _)| key.starts_with("armwin/site_") && *key != "armwin/site_rejected")
        .map(|(_, count)| *count)
        .sum::<u32>();
    assert_eq!(
        assessments, 8,
        "same-pass publication must not rerun eight source site assessments"
    );
    assert_eq!(
        row.quote_positions_omitted(),
        24,
        "Wind and Solar each omit twelve of twenty generated sites"
    );
    assert!(!h.whole_job.input.as_ref().unwrap().feedback[0].complete);
    assert!(h.investment.decisions.is_empty());
}
#[test]
fn whole_job_cofresh_economic_prefix_retirement_precedes_current_frame_once() {
    let (h, s) = whole_job_source_fixture();
    let (mut h, mut s) = whole_job_category_context(h, s, false, true, false);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let index = *h.economic_steps.keys().next().unwrap();
    assert!(
        !h.whole_job_selected_transfer(&s, index),
        "test needs an ordinary unsubmitted offer, not transfer cleanup"
    );
    let offered = s.tick.0;
    let ttl = (h.economic.as_ref().unwrap().max_one_way_seconds * 30.).ceil() as u64 + 300;
    s.tick = Tick(offered + ttl + 1);
    if s.tick
        .0
        .is_multiple_of(h.economic.as_ref().unwrap().interval_ticks)
    {
        s.tick.0 += 1;
    }
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.refresh_strategic(&s).unwrap();
    let before = h
        .economic_decisions
        .iter()
        .filter(|r| {
            r.job == Some(JobId(index as u64 + 1)) && r.decision.contains("expired before dispatch")
        })
        .count();
    h.begin_whole_job_frame(&s).unwrap();
    assert!(h.submitted.contains(&index));
    assert!(h.retired_offers.contains(&index));
    assert!(
        h.whole_job_current(&s),
        "frame must bind submitted count AFTER actual retirement"
    );
    h.append_economic_work(&s, false).unwrap();
    let after = h
        .economic_decisions
        .iter()
        .filter(|r| {
            r.job == Some(JobId(index as u64 + 1)) && r.decision.contains("expired before dispatch")
        })
        .count();
    assert_eq!(
        after,
        before + 1,
        "prefix cannot run twice or retire the same offer twice"
    );
}

#[test]
fn whole_job_cofresh_uninstalled_original_poll_cannot_repeat_counterpart_query_each_tick() {
    let (mut h, mut s) = cofresh_publication_fixture(true);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.whole_job.input.as_ref().unwrap().feedback[0]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armwin")
    );
    // Intentionally abandon before append_capability_work, just like a real
    // accounting/submission invalidation: no original poll runtime installed.
    s.tick = Tick(286);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.whole_job.input.as_ref().unwrap().feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw"),
        "original Military attempt must remain eligible"
    );
    assert!(
        h.whole_job.input.as_ref().unwrap().feedback[0]
            .quotes
            .is_empty(),
        "MISSING COUNTERPART QUERY BOUND: uninstalled work poll repeats nexttick; do not rescan Economy until independent read-only30tick budget permits it"
    );
    assert!(
        !h.whole_job.input.as_ref().unwrap().feedback[0].complete,
        "withheld bank is Unknown, never cached or known-empty"
    );
}

#[test]
fn whole_job_cofresh_failed_collector_is_charged_without_work_or_bank_reuse() {
    let (mut h, mut s) = cofresh_publication_fixture(true);
    let cfg = h.economic.as_ref().unwrap().clone();
    h.economic.as_mut().unwrap().max_one_way_seconds = f64::NAN;
    h.begin_whole_job_frame(&s).unwrap();
    let error = h.append_economic_work(&s, false).unwrap_err();
    assert!(format!("{error:?}").contains("InvalidInput"));
    assert_eq!(
        h.counterpart_economic_budget_facts(),
        (Some(Tick(285)), 1, 0)
    );
    h.economic = Some(cfg);
    s.tick = Tick(286);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.counterpart_economic_budget_facts(),
        (Some(Tick(285)), 1, 1)
    );
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(input.feedback[0].quotes.is_empty());
    assert!(!input.feedback[0].complete);
    assert!(h.investment.decisions.is_empty());
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
#[test]
fn whole_job_cofresh_counterpart_attempt_budget_never_rewinds_or_renews_on_read() {
    let (mut h, _) = cofresh_publication_fixture(true);
    assert_eq!(h.counterpart_economic_budget_facts(), (None, 0, 0));
    assert!(h.try_counterpart_economic_query(Tick(285)));
    for now in [285, 284, 0, 286, 314] {
        assert!(!h.try_counterpart_economic_query(Tick(now)));
    }
    assert_eq!(
        h.counterpart_economic_budget_facts(),
        (Some(Tick(285)), 1, 5)
    );
    assert!(h.try_counterpart_economic_query(Tick(315)));
    assert_eq!(
        h.counterpart_economic_budget_facts(),
        (Some(Tick(315)), 2, 5)
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}
#[test]
fn whole_job_cofresh_original_economic_due_never_consumes_counterpart_query_budget() {
    let (mut h, mut s) = cofresh_publication_fixture(false);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.counterpart_economic_budget_facts(), (None, 0, 0));
    s.tick = Tick(285);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.counterpart_economic_budget_facts(),
        (Some(Tick(285)), 1, 0)
    );
}

fn cofresh_existing_live_request_fixture() -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = whole_job_actual_llt_fixture_variant(true);
    s.tick = Tick(255);
    s.resources.energy = 20.;
    h.upkeep.energy = 52.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let frame = h.whole_job.capability.as_ref().unwrap();
    assert!(frame.quote_test_has_installation());
    let appended = h.append_capability_work(&s).unwrap();
    assert!(
        appended.is_empty(),
        "actual due poll must retain request but create no unfunded work"
    );
    let state = h
        .capability_supply
        .as_ref()
        .unwrap()
        .quote_test_live_state();
    assert_eq!(state["last_poll"], serde_json::json!(255));
    assert!(!state["requests"].as_array().unwrap().is_empty());
    (h, s)
}
#[test]
fn whole_job_cofresh_economic_due_uses_existing_factory_request_without_poll_installation() {
    let (mut h, mut s) = cofresh_existing_live_request_fixture();
    s.tick = Tick(270);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let state = h
        .capability_supply
        .as_ref()
        .unwrap()
        .quote_test_live_state();
    h.begin_whole_job_frame(&s).unwrap();
    assert!(!h.whole_job.military_due);
    assert!(
        !h.whole_job
            .capability
            .as_ref()
            .unwrap()
            .quote_test_has_installation()
    );
    h.append_economic_work(&s, false).unwrap();
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(
        input.feedback[0]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armwin")
    );
    assert!(
        input.feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw")
    );
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .quote_test_live_state(),
        state,
        "diagnostic counterpart must preserve request ID/epoch/revision/expiry/nextID and original last_poll/work/records"
    );
    let before_plans = h.plans.len();
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert_eq!(h.plans.len(), before_plans);
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .quote_test_live_state(),
        state
    );
}
#[test]
fn whole_job_cofresh_changed_current_operations_demand_cannot_revise_offdue_request() {
    let (mut h, mut s) = cofresh_existing_live_request_fixture();
    s.tick = Tick(270);
    s.contacts[0].position = Point2::new(h.home.x + 100., h.home.z);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.refresh_strategic(&s).unwrap(); // Real current urgent-defense priorities.
    let state = h
        .capability_supply
        .as_ref()
        .unwrap()
        .quote_test_live_state();
    h.begin_whole_job_frame(&s).unwrap();
    assert!(!h.whole_job.military_due);
    assert!(
        h.whole_job.capability.is_none(),
        "changed/missing exact source request must remain Unknown until original poll"
    );
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .quote_test_live_state(),
        state
    );
    let input = h.whole_job.input.as_ref().unwrap();
    assert!(!input.feedback[1].complete);
    assert!(input.feedback[1].quotes.is_empty());
}

#[test]
fn whole_job_cofresh_fixed_nine_k_extra_query_budget_is_at_most_three_hundred_one() {
    let (mut h, _) = cofresh_publication_fixture(true);
    let mut original_economic_passes = 0;
    let mut counterpart_attempts = 0;
    for tick in 0..=9000 {
        if tick % 90 == 0 {
            original_economic_passes += 1;
            // Actual Economic due work does not consume the counterpart budget.
        } else if h.try_counterpart_economic_query(Tick(tick)) {
            counterpart_attempts += 1;
        }
    }
    assert_eq!(original_economic_passes, 101);
    assert!(counterpart_attempts <= 301);
    assert!(original_economic_passes + counterpart_attempts <= 402);
    assert_eq!(
        h.counterpart_economic_budget_facts().1,
        counterpart_attempts
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), ResourceAmount::default());
}

#[test]
fn whole_job_cofresh_offdue_current_factory_quote_protects_real_due_power_transfer() {
    let (h, s) = whole_job_actual_llt_fixture_variant(true);
    let (mut h, mut s) = whole_job_category_context(h, s, true, true, false);
    // The original due poll has a qualified, category-funded Pawn but cannot
    // stream metal. This is a source cash-gate unit fixture, not a new native
    // initial-stock input or an assertion about resource generation over15ticks.
    s.tick = Tick(345);
    s.resources = ResourceAmount::new(0., 1000.);
    h.income.metal = 0.;
    h.upkeep.energy = 40.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    assert!(
        h.whole_job.input.as_ref().unwrap().feedback[1]
            .quotes
            .iter()
            .any(|q| q.key.definition == "armpw")
    );
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .report()
            .records
            .iter()
            .any(|r| r
                .reasons
                .contains(&ach_core::capability_supply::SupplyReason::StreamMetal)),
        "original metal-stream gate must explain the no-work poll"
    );
    let state = h
        .capability_supply
        .as_ref()
        .unwrap()
        .quote_test_live_state();
    assert_eq!(state["last_poll"], serde_json::json!(345));
    assert!(!state["requests"].as_array().unwrap().is_empty());
    s.tick = Tick(360);
    s.resources = ResourceAmount::new(1000., 20.);
    h.income.metal = 20.;
    h.upkeep.energy = 52.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    assert!(!h.whole_job.military_due);
    assert!(
        !h.whole_job
            .capability
            .as_ref()
            .unwrap()
            .quote_test_has_installation()
    );
    h.append_economic_work(&s, false).unwrap();
    let (offer, key) = h
        .whole_job
        .economic
        .iter()
        .find(|(o, _)| o.definition == "armwin")
        .unwrap();
    let decision = h.whole_job_test_cached_preview(key).unwrap();
    let transfer = decision
        .transfer
        .as_ref()
        .expect("real due Power must have exact current transfer plan");
    let protected = transfer
        .protected_donor
        .as_ref()
        .expect("offdue qualified factory demand must be protected");
    assert_eq!(protected.key.definition, "armpw");
    assert!(
        decision
            .after
            .military
            .covers(decision.charges.military.plus(protected.cost))
    );
    assert_eq!(transfer.quote.cost, offer.source_cost);
    let prepared = h.whole_job.capability.as_ref().unwrap();
    let pawn = prepared
        .report
        .decisions
        .iter()
        .flat_map(|d| &d.offers)
        .find(|o| o.key.definition == "armpw")
        .unwrap()
        .clone();
    assert!(
        decision
            .before
            .military
            .covers(decision.charges.military.plus(pawn.cost)),
        "receiver negative must not rely on insufficient cash headroom"
    );
    assert!(
        h.whole_job_supply_allowance(&pawn).is_none(),
        "donor-only current factory quote cannot obtain executable receiver allowance"
    );
    let index = h.plans.len();
    h.bind_whole_job_supply(index, &pawn);
    assert!(!h.whole_job_has_selected(index));
    let before_plans = h.plans.len();
    assert!(h.append_capability_work(&s).unwrap().is_empty());
    assert_eq!(h.plans.len(), before_plans);
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .quote_test_live_state(),
        state
    );
}
