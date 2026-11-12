// Real Host economic append with a source-priced Solar; no World or invented unit stats.
fn duration_host_fixture(enabled: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = whole_job_actual_llt_fixture_variant(true);
    h.macro_planner = None;
    // The inherited whole-job transfer fixture has only125M lifetime authority,
    // which correctly refuses the real150M Solar. Grant a finite500M budget;
    // actual current stocks stay at1M, preserving the streamed-income case.
    h.ledger_limit = ResourceAmount::new(500., 10000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    h.wind_allowed = false;
    let cfg = h.economic.as_mut().unwrap();
    cfg.streaming_construction_deadlines = enabled;
    cfg.max_defenses = 0;
    cfg.max_expansions = 0;
    s.tick = Tick(270);
    s.resources = ResourceAmount::new(1., 20.);
    h.income = ResourceAmount::new(1., 0.);
    h.upkeep = ResourceAmount::new(0., 40.);
    // Declared known rate capture for this source fixture, not a native trajectory.
    h.physical_tick = s.tick.0;
    h.duration_rates_known = true;
    (h, s)
}
#[test]
fn duration_host_off_control_really_appends_a_source_priced_solar() {
    let (mut h, s) = duration_host_fixture(false);
    let before = h.plans.len();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.plans.len(),
        before + 1,
        "positive fixture must produce actual work"
    );
    assert_eq!(h.plans.last().unwrap().definition, "armsolar");
    assert!(h.construction_duration_estimates.is_empty());
}
#[test]
fn duration_host_contended_chosen_offer_gets_a_longer_new_plan_deadline() {
    let (mut control, control_snapshot) = duration_host_fixture(false);
    control
        .append_economic_work(&control_snapshot, false)
        .unwrap();
    assert_eq!(control.plans.last().unwrap().definition, "armsolar");
    let nominal = control.plans.last().unwrap().deadline_ticks;
    let (mut h, s) = duration_host_fixture(true);
    let before = h.plans.len();
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), before + 1);
    assert!(
        h.plans.last().unwrap().deadline_ticks > nominal,
        "actual resource-starved offer must use the streamed estimate"
    );
    let record = h
        .construction_duration_estimates
        .last()
        .expect("actual chosen offer receipt");
    assert_eq!(record.tick, s.tick);
    assert_eq!(record.basis, DurationBasis::ConstantObservedRates);
    let inputs = record
        .inputs
        .as_ref()
        .expect("exact cached planning input receipt");
    assert_eq!(inputs.observed_at, s.tick);
    assert_eq!(inputs.stocks, s.resources);
    assert_eq!(inputs.income, h.income);
    assert_eq!(inputs.upkeep, h.upkeep);
    assert_eq!(inputs.source_cost, s.profiles["armsolar"].cost);
    assert_eq!(
        record.applied_deadline_ticks,
        h.plans.last().unwrap().deadline_ticks
    );
    eprintln!(
        "ACTUAL_HOST_PLAN_TIME nominal={} revised={} inputs={:?}",
        record.nominal_deadline_ticks, record.applied_deadline_ticks, inputs
    );
}

#[test]
fn duration_host_ample_stocks_preserve_the_original_duration() {
    let (mut control, mut a) = duration_host_fixture(false);
    let (mut candidate, mut b) = duration_host_fixture(true);
    a.resources.metal = 1000.;
    b.resources.metal = 1000.;
    control.append_economic_work(&a, false).unwrap();
    candidate.append_economic_work(&b, false).unwrap();
    assert_eq!(control.plans.len(), 1);
    assert_eq!(candidate.plans.len(), 1);
    assert_eq!(
        control.plans[0].deadline_ticks,
        candidate.plans[0].deadline_ticks
    );
    let record = &candidate.construction_duration_estimates[0];
    assert_eq!(record.basis, DurationBasis::ConstantObservedRates);
    assert_eq!(
        record.revised_deadline_ticks,
        Some(record.nominal_deadline_ticks)
    );
    assert!(!record.cap_limited);
}

#[test]
fn duration_host_missing_or_stale_rate_capture_is_an_explicit_legacy_fallback() {
    for stale in [false, true] {
        let (mut h, s) = duration_host_fixture(true);
        if stale {
            h.physical_tick = s.tick.0 - 1;
        } else {
            h.duration_rates_known = false;
        }
        h.append_economic_work(&s, false).unwrap();
        assert_eq!(
            h.plans.len(),
            1,
            "missing model facts must not add an actor eligibility gate"
        );
        let record = &h.construction_duration_estimates[0];
        assert_eq!(record.basis, DurationBasis::MissingForecastFacts);
        assert_eq!(record.revised_deadline_ticks, None);
        assert_eq!(record.applied_deadline_ticks, record.nominal_deadline_ticks);
    }
}

#[test]
fn duration_host_known_zero_flow_is_not_missing_facts_or_fake_income() {
    let (mut h, s) = duration_host_fixture(true);
    h.income.metal = 0.;
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.plans.len(),
        1,
        "existing positive-stock eligibility remains authoritative"
    );
    let record = &h.construction_duration_estimates[0];
    assert_eq!(record.basis, DurationBasis::UnavailableMetalThroughput);
    assert_eq!(record.revised_deadline_ticks, None);
    assert_eq!(record.applied_deadline_ticks, record.nominal_deadline_ticks);
}

#[test]
fn duration_host_finite_ceiling_clipping_is_exposed_without_renewing_authority() {
    let (mut h, s) = duration_host_fixture(true);
    h.income.metal = 0.1;
    let ledger_before = h.ledger.used(AuthorizationId(1));
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1);
    let record = &h.construction_duration_estimates[0];
    assert!(record.cap_limited);
    assert_eq!(record.revised_deadline_ticks, Some(9000));
    assert_eq!(record.applied_deadline_ticks, 9000);
    assert!(record.estimated_work_seconds.unwrap() > 300.);
    assert_eq!(
        h.ledger.used(AuthorizationId(1)),
        ledger_before,
        "a plan-time estimate grants and spends nothing"
    );
}

#[test]
fn duration_host_actor_and_original_source_census_match_with_estimation_enabled() {
    fn observed_fixture(enabled: bool) -> (OpeningHost, ActorSnapshot) {
        let (mut h, s) = duration_host_fixture(enabled);
        h.investment = investment_runner::InvestmentRuntime::new(
            Some(crate::opening::OpeningInvestmentConfig {
                behavior: ach_core::platoon_policy::PolicyBehavior::Sampled,
                seed: 42,
                model: None,
            }),
            h.side,
            "armcom",
        )
        .unwrap()
        .with_census(true);
        (h, s)
    }
    let (mut control, a) = observed_fixture(false);
    let (mut candidate, b) = observed_fixture(true);
    control.append_economic_work(&a, false).unwrap();
    candidate.append_economic_work(&b, false).unwrap();
    assert_eq!(
        control.investment.decisions.len(),
        1,
        "actual sampled actor must run"
    );
    assert_eq!(
        serde_json::to_value(&control.investment.decisions).unwrap(),
        serde_json::to_value(&candidate.investment.decisions).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&control.investment.census).unwrap(),
        serde_json::to_value(&candidate.investment.census).unwrap(),
        "same original source pass, no diagnostic reranking"
    );
    assert_eq!(
        control.economic_decisions.len(),
        candidate.economic_decisions.len()
    );
    assert_eq!(
        control.bridge.jobs().count(),
        candidate.bridge.jobs().count()
    );
}

#[test]
fn duration_host_diagnostic_overflow_is_bounded_and_does_not_change_eligibility() {
    let (mut first, a) = duration_host_fixture(true);
    first.append_economic_work(&a, false).unwrap();
    let record = first.construction_duration_estimates[0].clone();
    let (mut h, s) = duration_host_fixture(true);
    h.construction_duration_estimates = vec![record; 64];
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1);
    assert_eq!(h.construction_duration_estimates.len(), 64);
    assert_eq!(h.construction_duration_estimates_omitted, 1);
}

#[test]
fn duration_host_default_off_config_and_empty_records_keep_the_old_wire() {
    let off = serde_json::to_value(crate::opening::AdaptiveEconomyConfig::default()).unwrap();
    assert!(off.get("streaming_construction_deadlines").is_none());
    let enabled = crate::opening::AdaptiveEconomyConfig {
        streaming_construction_deadlines: true,
        ..Default::default()
    };
    let on = serde_json::to_value(enabled).unwrap();
    assert_eq!(on["streaming_construction_deadlines"], true);
}

fn duration_register_existing_factory_job(h: &mut OpeningHost, s: &ActorSnapshot) {
    // A real registered bridge lifecycle and source-priced reservation. No
    // native ACK, frame, production or completion is invented by this fixture.
    let cost = s.profiles["armrock"].cost;
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(999),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            s.tick,
        )
        .unwrap();
    h.ledger.commit(ReservationId(999), s.tick).unwrap();
    h.bridge
        .register(ConstructionSubmission {
            job: JobId(999),
            builder: UnitId(4),
            definition: "armrock".into(),
            deadline: Tick(900),
            proposal: ProposalId(999),
            sequence: 999,
            tick: s.tick,
        })
        .unwrap();
}

#[test]
fn duration_host_existing_registered_job_and_deadline_are_never_renewed() {
    let (mut h, s) = duration_host_fixture(true);
    duration_register_existing_factory_job(&mut h, &s);
    let old = h.bridge.job(JobId(999)).unwrap().clone();
    let held = h.ledger.used(AuthorizationId(1));
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1);
    assert_eq!(*h.bridge.job(JobId(999)).unwrap(), old);
    assert_eq!(h.bridge.job(JobId(999)).unwrap().deadline(), Tick(900));
    assert_eq!(
        h.bridge.jobs().count(),
        1,
        "the estimate appends only a new plan, not another live job"
    );
    assert_eq!(h.ledger.used(AuthorizationId(1)), held);
}

#[test]
fn duration_host_missing_committed_product_is_unknown_in_the_original_traversal() {
    let (mut h, mut s) = duration_host_fixture(true);
    duration_register_existing_factory_job(&mut h, &s);
    assert!(s.profiles.remove("armrock").is_some());
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(
        h.plans.len(),
        1,
        "ordinary Solar eligibility must remain unchanged"
    );
    let record = &h.construction_duration_estimates[0];
    assert_eq!(record.basis, DurationBasis::MissingForecastFacts);
    assert_eq!(
        record.revised_deadline_ticks, None,
        "a skipped commitment cannot become known zero"
    );
    assert_eq!(record.applied_deadline_ticks, record.nominal_deadline_ticks);
}

#[test]
fn duration_host_unpriced_active_repair_is_explicitly_unknown() {
    let (mut h, s) = duration_host_fixture(true);
    h.utility.insert(
        UnitId(2),
        (
            crate::opening::BuilderWorkChoice {
                work: BuilderWorkKind::Repair { target: UnitId(3) },
                destination: None,
                reason: "declared current repair in source-only fixture".into(),
            },
            s.tick,
        ),
    );
    h.append_economic_work(&s, false).unwrap();
    assert_eq!(h.plans.len(), 1);
    assert_eq!(
        h.construction_duration_estimates[0].basis,
        DurationBasis::MissingForecastFacts
    );
}
