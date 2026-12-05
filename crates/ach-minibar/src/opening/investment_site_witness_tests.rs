//! Passive witness configuration and actual Host tests; no World construction.
use super::*;

#[test]
fn investment_site_witness_configuration_is_optional_and_omitted_off() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extractor_node_sites/opening.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let original: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    let original_bytes = serde_json::to_vec(&original).unwrap();
    value["capture_investment_site_witnesses"] = serde_json::json!(true);
    let enabled = serde_json::from_value::<OpeningConfig>(value.clone());
    assert!(
        enabled.is_ok(),
        "optional passive witness capture must be accepted: {enabled:?}"
    );
    value["capture_investment_site_witnesses"] = serde_json::json!(false);
    let off: OpeningConfig = serde_json::from_value(value).unwrap();
    assert_eq!(serde_json::to_vec(&off).unwrap(), original_bytes);
}

fn host(node_bound: bool, capture: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, s) = investment_colegality_readiness_tests::fixture_prefix(
        node_bound, true, false, false, true, false,
    );
    h.investment = h.investment.with_census(true).with_site_witnesses(capture);
    (h, s)
}
fn acting_receipt(h: &OpeningHost) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "decisions":h.investment.decisions,"census":h.investment.census,
        "economic":h.economic_decisions,"plans":h.plans,"offers":h.economic_steps,
        "strategy":h.macro_planner.as_ref().map(|p|p.report()),
        "assignments":h.assignments,
    }))
    .unwrap()
}
#[test]
fn investment_site_witness_actual_host_capture_has_paid_observer_and_actual_llt_trigger() {
    for node_bound in [false, true] {
        let (mut h, s) = host(node_bound, true);
        h.append_economic_work(&s, false).unwrap();
        export_source_fixture(
            if node_bound {
                "mex_llt_node_bound"
            } else {
                "mex_llt"
            },
            &h,
            &s,
        );
        let capture = h.investment.site_witnesses.as_ref().unwrap();
        assert_eq!(capture.rows.len(), 1);
        assert!(!capture.truncated);
        let row = &capture.rows[0];
        assert_eq!(row.tick, s.tick);
        assert_eq!(h.investment.decisions[0].mask, [true, true, false, true]);
        let mex = row
            .offers
            .iter()
            .find(|o| o.definition == "armmex")
            .unwrap();
        assert_eq!(mex.source_cost, s.profiles["armmex"].cost);
        let site = mex.ranked_site.as_ref().unwrap();
        let node = row
            .nodes
            .iter()
            .find(|n| Some(n.node as usize) == site.node)
            .unwrap();
        assert_eq!(node.knowledge, "observed_vacant");
        let los = node.ground_los.as_ref().unwrap();
        assert_eq!(los.tick, s.tick);
        assert_eq!(los.observer, Some(UnitId(18)));
        assert_eq!(
            los.observer_position,
            Some(s.own(UnitId(18)).unwrap().position)
        );
        assert_eq!(
            los.observer_range,
            s.own_sight_ranges.get(&UnitId(18)).copied()
        );
        let llt = row
            .offers
            .iter()
            .find(|o| o.definition == "armllt")
            .unwrap();
        let asset = llt.ranked_site.as_ref().unwrap().pressure_asset.unwrap();
        let trigger = row
            .llt_triggers
            .iter()
            .find(|t| t.asset == asset && t.builder == llt.builder)
            .unwrap();
        assert_eq!(trigger.asset, UnitId(13));
        assert_eq!(trigger.asset_definition.as_deref(), Some("armlab"));
        assert_eq!(trigger.trigger.contact.id, UnitId(1000));
        assert_eq!(trigger.trigger.contact.identity.as_deref(), Some("armpw"));
        assert_eq!(
            trigger.trigger.source_range,
            Some(s.profiles["armpw"].range)
        );
        assert_eq!(
            trigger.trigger.source_nominal_dps,
            Some(s.profiles["armpw"].combat.nominal_dps)
        );
        assert!(
            trigger
                .asset_position
                .distance(trigger.trigger.contact.position)
                <= trigger.trigger.source_range.unwrap()
        );
    }
}
#[test]
fn investment_site_witness_on_off_nonempty_actor_census_and_cadence_are_byte_exact() {
    for node_bound in [false, true] {
        let (mut off, mut s_off) = host(node_bound, false);
        let (mut on, mut s_on) = host(node_bound, true);
        off.append_economic_work(&s_off, false).unwrap();
        on.append_economic_work(&s_on, false).unwrap();
        assert!(!off.investment.decisions.is_empty());
        assert!(
            !off.investment.census.as_ref().unwrap().rows[0]
                .stages
                .is_empty()
        );
        assert_eq!(acting_receipt(&off), acting_receipt(&on));
        s_off.tick = Tick(4501);
        s_on.tick = Tick(4501);
        off.append_economic_work(&s_off, false).unwrap();
        on.append_economic_work(&s_on, false).unwrap();
        assert_eq!(acting_receipt(&off), acting_receipt(&on));
        assert_eq!(on.investment.decisions.len(), 1);
        assert_eq!(on.investment.site_witnesses.as_ref().unwrap().rows.len(), 1);
        assert_eq!(
            on.investment
                .site_witnesses
                .as_ref()
                .unwrap()
                .pass_status_counts["off_cadence"],
            1
        );
        assert!(off.investment.site_witnesses.is_none());
    }
}
#[test]
fn investment_site_witness_missing_los_retains_actual_unknown_and_never_invents_observer() {
    let (mut h, mut s) = host(true, true);
    s.own_sight_ranges.clear();
    h.append_economic_work(&s, false).unwrap();
    let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
    assert!(!h.investment.decisions[0].mask[1]);
    assert!(!row.offers.iter().any(|o| o.definition == "armmex"));
    assert!(
        row.nodes
            .iter()
            .filter_map(|n| n.ground_los.as_ref())
            .all(|w| w.observer.is_none())
    );
    assert!(row.nodes.iter().any(|n| n.knowledge == "unknown"));
}
#[test]
fn investment_site_witness_unarmed_and_anonymous_pressure_are_honest_source_facts() {
    for identity in [Some("armrad"), None] {
        let (mut h, mut s) = host(false, true);
        s.contacts[0].identity = identity.map(str::to_string);
        h.append_economic_work(&s, false).unwrap();
        let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
        // Original pressure nomination is broader than downstream LLT legality.
        assert!(!row.llt_triggers.is_empty());
        let trigger = &row.llt_triggers[0].trigger;
        assert_eq!(trigger.contact.identity.as_deref(), identity);
        if identity.is_some() {
            assert_eq!(trigger.source_nominal_dps, Some(0.));
        } else {
            assert_eq!(trigger.source_status, "anonymous");
            assert_eq!(trigger.source_nominal_dps, None);
            assert!(row.unknown_facts > 0);
        }
    }
}
#[test]
fn investment_site_witness_contact_and_row_caps_count_omissions_without_changing_actor() {
    let (mut off, mut s_off) = host(false, false);
    let (mut on, mut s_on) = host(false, true);
    for index in 0..20 {
        let mut c = s_off.contacts[0].clone();
        c.id = UnitId(2000 + index);
        s_off.contacts.push(c.clone());
        s_on.contacts.push(c);
    }
    off.append_economic_work(&s_off, false).unwrap();
    on.append_economic_work(&s_on, false).unwrap();
    assert_eq!(acting_receipt(&off), acting_receipt(&on));
    let capture = on.investment.site_witnesses.as_mut().unwrap();
    assert!(capture.truncated);
    assert_eq!(capture.rows[0].contacts_omitted, 5);
    assert_eq!(capture.rows[0].current_contacts.len(), 16);
    let row = capture.rows[0].clone();
    while capture.rows.len() < investment_site_witness::MAX_ROWS {
        capture.retain(row.clone());
    }
    capture.retain(row.clone());
    assert_eq!(capture.rows.len(), 256);
    assert_eq!(capture.dropped_rows, 1);
    assert!(capture.charged_row_bytes <= 256 * investment_site_witness::MAX_ROW_BYTES);
    let mut oversized = row;
    oversized.offers[0].definition = "x".repeat(investment_site_witness::MAX_ROW_BYTES);
    let mut fresh = InvestmentSiteWitnesses::default();
    fresh.retain(oversized);
    assert!(fresh.rows.is_empty());
    assert_eq!(fresh.dropped_rows, 1);
    assert!(fresh.truncated);
}

#[test]
fn investment_site_witness_final_occupied_ledger_wins_over_successful_los() {
    let (mut h, mut s) = host(false, true);
    s.contacts[0].position = Point2::new(1920., 768.);
    s.contacts[0].identity = Some("armmex".into());
    h.append_economic_work(&s, false).unwrap();
    let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
    let node = row
        .nodes
        .iter()
        .find(|n| {
            n.ground_los
                .as_ref()
                .is_some_and(|w| w.plot == s.contacts[0].position)
        })
        .unwrap();
    assert!(node.ground_los.as_ref().unwrap().observer.is_some());
    assert_eq!(node.knowledge, "observed_occupied");
    assert!(!h.investment.decisions[0].mask[1]);
}
#[test]
fn investment_site_witness_old_receipt_keeps_original_tick_on_skipped_observation() {
    let (mut h, mut s) = host(false, true);
    h.observe_expansion_sites(&s).unwrap();
    s.tick = Tick(4501);
    h.observe_expansion_sites(&s).unwrap();
    let forecast = crate::opening::EconomicForecast {
        stocks: s.resources,
        capacity: h.capacity,
        income: h.income,
        upkeep: h.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(360., 10000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    // Exercise the actual actor projection with a skipped-observation frame.
    // This test call creates no runtime wake or geometry query.
    h.choose_investment_offer(&s, &forecast, &[], &BTreeSet::new())
        .unwrap();
    let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
    let node = row
        .nodes
        .iter()
        .find(|n| n.knowledge == "observed_vacant")
        .unwrap();
    assert_eq!(node.ledger_tick, Tick(4501));
    assert_eq!(node.observed, Some(Tick(4500)));
    assert_eq!(node.ground_los.as_ref().unwrap().tick, Tick(4500));
}
#[test]
fn investment_site_witness_all_pass_caps_are_finite_and_fail_closed() {
    let (mut h, s) = host(false, true);
    h.append_economic_work(&s, false).unwrap();
    let row = h.investment.site_witnesses.as_ref().unwrap().rows[0].clone();
    let candidate = row.offers[0].ranked_site.as_ref().unwrap().clone();
    let mut pass = investment_site_witness::PassSiteWitness::default();
    for _ in 0..=investment_site_witness::MAX_CANDIDATES {
        pass.candidate(candidate.clone());
    }
    assert_eq!(pass.candidates.len(), 64);
    assert_eq!(pass.candidates_omitted, 1);
    for _ in 0..=investment_site_witness::MAX_TRIGGERS {
        pass.trigger(&s, UnitId(1), s.own(UnitId(13)).unwrap(), &s.contacts[0]);
    }
    assert_eq!(pass.triggers.len(), 8);
    assert_eq!(pass.triggers_omitted, 1);
    let mut capture = InvestmentSiteWitnesses::default();
    for node in 0..=investment_site_witness::MAX_NODES {
        capture.ledger(node as u16, s.tick, crate::opening::SiteKnowledge::Unknown);
    }
    assert_eq!(capture.dropped_nodes, 1);
    assert!(capture.truncated);
    for index in 0..33 {
        capture.status(&format!("test_status_{index}"));
    }
    assert_eq!(capture.pass_status_counts.len(), 32);
    assert_eq!(capture.dropped_statuses, 1);
    capture.decision(&s, 0, &[], &[], Some(pass));
    // A capped row may itself exceed the byte allowance; either receipt is explicit.
    assert!(capture.truncated);
    assert!(
        capture
            .rows
            .first()
            .is_some_and(|r| r.ranked_candidates_omitted == 1 && r.llt_triggers_omitted == 1)
            || capture.dropped_rows == 1
    );
}

#[test]
fn investment_site_witness_constructor_flag_and_capture_do_not_require_census() {
    let (baseline, _) = host(false, false);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extractor_node_sites/opening.json");
    let mut cfg: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg.resolve_paths(path.parent().unwrap());
    cfg.capture_investment_site_witnesses = true;
    cfg.capture_investment_offer_census = false;
    let wired =
        OpeningHost::new(0, &cfg, Arc::new(BTreeMap::new()), baseline.siting.clone()).unwrap();
    assert!(wired.investment.site_witnesses.is_some());
    assert!(wired.investment.census.is_none());
    let (mut h, s) = host(false, true);
    h.investment.census = None;
    h.append_economic_work(&s, false).unwrap();
    assert!(h.investment.census.is_none());
    assert_eq!(h.investment.site_witnesses.as_ref().unwrap().rows.len(), 1);
    assert_eq!(h.investment.decisions[0].mask, [true, true, false, true]);
}
fn portable_result() -> OpeningResult {
    let temporal = ach_core::opening_temporal::TemporalOpening::new(30)
        .unwrap()
        .result();
    let side:OpeningSideResult=serde_json::from_value(serde_json::json!({
        "side":0,"initial_resources":ResourceAmount::new(1000.,1000.),
        "initial_storage":ResourceAmount::new(1000.,1000.),
        "economy":{"metal_generated":0.,"energy_generated":0.,"metal_spent":0.,"energy_spent":0.,
            "metal_overflow":0.,"energy_overflow":0.,"metal_stored":1000.,"energy_stored":1000.,
            "idle_builder_seconds":0.,"stalled_build_power_seconds":0.},
        "generation":[],"jobs":[],"rejected":0,"unresolved":0,"plan_completed":false,
        "units":[],"objectives":[],"mission_closures":[],"temporal":temporal,
        "commander_travel":0.,"builder_utilization":BuilderUtilization::default(),"builder_assignments":[]
    })).unwrap();
    OpeningResult {
        schema_version: 1,
        name: "portable-passive-wire".into(),
        seed: 1,
        ticks: 4500,
        sides: vec![side.clone(), side],
        events: vec![],
        issued_actions: 0,
        rejected_actions: 0,
        replay: None,
        samples: vec![],
        decisions: vec![],
        referee: OpeningReferee::default(),
        construction_trace: None,
        release_trace: None,
        strategy_diagnostic: None,
    }
}
#[test]
fn investment_site_witness_real_result_wire_omits_off_and_fits_fixed_cli_budget() {
    let (mut h, s) = host(false, true);
    h.append_economic_work(&s, false).unwrap();
    let mut result = portable_result();
    for side in &mut result.sides {
        side.investment_decisions = h.investment.decisions.clone();
        side.investment_offer_census = h.investment.census.clone();
    }
    let off = serde_json::to_vec_pretty(&result).unwrap();
    assert!(
        serde_json::to_value(&result).unwrap()["sides"][0]
            .get("investment_site_witnesses")
            .is_none()
    );
    let mut capture = InvestmentSiteWitnesses::default();
    let mut row = h.investment.site_witnesses.as_ref().unwrap().rows[0].clone();
    // Fill close to the byte boundary, independently of ordinary tiny fixtures.
    loop {
        let mut next = row.clone();
        next.offers[0].definition.push_str(&"x".repeat(1024));
        let mut probe = InvestmentSiteWitnesses::default();
        probe.retain(next.clone());
        if probe.rows.is_empty() {
            break;
        }
        row = next;
    }
    for _ in 0..investment_site_witness::MAX_ROWS {
        capture.retain(row.clone());
    }
    assert_eq!(capture.rows.len(), 256);
    for side in &mut result.sides {
        side.investment_site_witnesses = Some(capture.clone());
    }
    let on = serde_json::to_vec_pretty(&result).unwrap();
    let added = on.len() - off.len();
    assert!(added <= 2 * (capture.charged_row_bytes + 8192));
    assert!(added < 32 * 1024 * 1024);
    for side in &mut result.sides {
        side.investment_site_witnesses = None;
    }
    assert_eq!(serde_json::to_vec_pretty(&result).unwrap(), off);
}
#[test]
fn investment_site_witness_actual_offset_binds_original_observer_builder_and_node() {
    let (mut h, mut s) = host(true, true);
    // A supplied current commander-only construction frame. No input files or
    // source geometry are changed; original source home constraint nominates offset.
    h.home = Point2::new(1100., 768.);
    s.units
        .iter_mut()
        .find(|u| u.definition == "armck")
        .unwrap()
        .active = false;
    h.append_economic_work(&s, false).unwrap();
    let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
    let mex = row
        .offers
        .iter()
        .find(|o| o.definition == "armmex")
        .expect("actual offset MEX must survive original gates");
    let binding = mex.node_binding.as_ref().expect("actual offset binding");
    let site = mex.ranked_site.as_ref().unwrap();
    assert_eq!(site.builder_position, s.own(mex.builder).unwrap().position);
    assert_eq!(site.node, Some(binding.node as usize));
    assert_eq!(site.position, binding.position);
    let los = site.offset_ground_los.as_ref().unwrap();
    assert_eq!(los.tick, s.tick);
    assert_eq!(los.plot, mex.position);
    assert!(los.observer.is_some());
}

#[test]
fn investment_site_witness_aliasing_sites_bind_actual_ranked_offer_not_earlier_nomination() {
    let (mut h, s) = host(false, true);
    let mut map = (*h.siting.map).clone();
    let mut low = map.metal_nodes[2];
    low.yield_value = 2000.;
    let mut high = low;
    high.yield_value = 4000.;
    map.metal_nodes = vec![low, high];
    let forecast = crate::opening::EconomicForecast {
        stocks: s.resources,
        capacity: h.capacity,
        income: h.income,
        upkeep: h.upkeep,
        committed: ResourceAmount::default(),
        remaining_authorization: ResourceAmount::new(360., 10000.),
        expected_wind: 0.,
        wind_allowed: false,
    };
    let mut pass = investment_site_witness::PassSiteWitness::default();
    let mut offers = crate::opening::economy::economic_construction_for_host_with_site_witness(
        &s,
        &map,
        &h.siting.catalog,
        h.economic.as_ref().unwrap(),
        &forecast,
        h.home,
        9000,
        &BTreeSet::new(),
        &[],
        &[],
        &h.reservations_for(None),
        Some(&BTreeSet::from([0, 1])),
        None,
        false,
        None,
        None,
        &mut vec![],
        Some(&mut pass),
    )
    .unwrap();
    offers.retain(|o| o.definition == "armmex");
    assert_eq!(
        offers.len(),
        2,
        "both original source nominations must survive"
    );
    assert_eq!(offers[0].position, offers[1].position);
    assert!(
        offers[0].expected_return > offers[1].expected_return,
        "actual ranker must reorder high yield first"
    );
    assert_eq!(
        pass.candidates
            .iter()
            .find(|p| p.definition == "armmex")
            .unwrap()
            .node,
        Some(0)
    );
    h.investment.pending_site_witness = Some(pass);
    h.choose_investment_offer(&s, &forecast, &offers, &BTreeSet::new())
        .unwrap();
    let actual = &h.investment.site_witnesses.as_ref().unwrap().rows[0].offers[0];
    assert_eq!(
        actual.ranked_site.as_ref().unwrap().node,
        Some(1),
        "same builder/site/facing is insufficient provenance when original ranker changes order"
    );
}

#[test]
fn investment_site_witness_actual_host_nearby_alias_retains_higher_return_node() {
    let (mut h, mut s) = host(false, true);
    let mut map = (*h.siting.map).clone();
    let mut alias = map.metal_nodes[2];
    alias.x += 1.;
    alias.yield_value *= 2.;
    let alias_index = map.metal_nodes.len();
    map.metal_nodes.push(alias);
    let map = Arc::new(map);
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&map).unwrap());
    h.expansion = expansion_runner::ExpansionRuntime::new(true, &map).unwrap();
    h.siting = Arc::new(crate::opening::DefenseSiting::new(
        map,
        h.siting.catalog.clone(),
    ));
    h.append_economic_work(&s, false).unwrap();
    let row = &h.investment.site_witnesses.as_ref().unwrap().rows[0];
    let mex = row
        .offers
        .iter()
        .find(|o| o.definition == "armmex")
        .unwrap();
    assert_eq!(mex.position, Point2::new(1920., 768.));
    assert_eq!(mex.ranked_site.as_ref().unwrap().node, Some(alias_index));
    assert_eq!(h.investment.decisions[0].mask, [true, true, false, true]);
}

/// Optional bounded source export for an independently pinned test harness.
/// Supplied paid/current fixture premises are not a measured native history.
pub(super) fn export_source_fixture(pair: &str, h: &OpeningHost, s: &ActorSnapshot) {
    if std::env::var_os("ACH_INVESTMENT_SOURCE_EXPORT").is_none() {
        return;
    }
    let value = serde_json::json!({
        "source_status":"SOURCE_CONDITIONAL","pair":pair,"side":s.side,"tick":s.tick,
        "investment_decisions":h.investment.decisions,
        "investment_site_witnesses":h.investment.site_witnesses,
        "own_units":s.units,"own_sight_ranges":s.own_sight_ranges,
        "jobs":h.job_results(),"source_profiles":s.profiles,
        "resource_coupled_power_forecasts":h.resource_coupled_power_forecasts,
        "casualties":[],"construction_damage":[]
    });
    let bytes = serde_json::to_string(&value).unwrap();
    assert!(
        bytes.len() < 1024 * 1024,
        "source-conditional fixture export bound"
    );
    eprintln!("SOURCE_WITNESS_JSON={bytes}");
}
