use ach_core::whole_job_allocation::*;
use ach_core::{
    capability_supply::Capability,
    strategic_opening::{CategoryAmounts, MacroCategory},
    *,
};
fn amount(m: f64, e: f64) -> ResourceAmount {
    ResourceAmount::new(m, e)
}
fn input(free: ResourceAmount, economy_share: f64) -> AllocationInput {
    let frame = QuoteFrame {
        tick: Tick(6000),
        snapshot_revision: 4,
        charge_version: 7,
        intent_epoch: 2,
        intent_revision: 1,
        catalog_revision: 2,
        catalog_hash: [3; 32],
        authorization: AuthorizationId(1),
        expires: Tick(9001),
    };
    AllocationInput {
        enabled: true,
        frame,
        limit: amount(2200., 100000.),
        baseline: amount(2200. - free.metal, 100000. - free.energy),
        pending_mandatory: amount(0., 0.),
        charges: CategoryAmounts::default(),
        caps: CategoryAmounts {
            economy: free.scale(economy_share),
            military: free.scale(1. - economy_share),
        },
        priorities: [1, 2],
        catalog_revision: 2,
        catalog_hash: [3; 32],
        products: vec![],
        demands: vec![],
        feedback: [
            QuoteFeedback::known(frame, vec![]),
            QuoteFeedback::known(frame, vec![]),
        ],
    }
}
fn quote(
    i: &mut AllocationInput,
    category: MacroCategory,
    name: &str,
    m: f64,
    e: f64,
    capability: Option<Capability>,
) -> WholeJobQuote {
    let id = i.demands.len() as u64 + 1;
    let caps: Vec<_> = capability.into_iter().collect();
    i.products.push(SourceProduct {
        definition: name.into(),
        category,
        unit_cost: amount(m, e),
        capabilities: Some(caps.clone()),
    });
    i.demands.push(Demand {
        id,
        revision: 1,
        category,
        priority: 100,
        expires: Tick(9000),
        capabilities: caps,
    });
    let q = WholeJobQuote {
        key: QuoteKey {
            candidate: id,
            demand: id,
            revision: 1,
            producer: UnitId(id + 10),
            owner: ControllerId(3),
            epoch: 1,
            definition: name.into(),
            count: 1,
        },
        frame: i.frame,
        expires: Tick(9000),
        cost: amount(m, e),
        non_money_qualified: true,
    };
    i.feedback[index(category)].quotes.push(q.clone());
    q
}
#[test]
fn stress58_funds_real54_frontline_without_a_new_ceiling() {
    let mut i = input(amount(58., 2000.), 0.25);
    quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let t = d.transfer.unwrap();
    assert_eq!(t.receiver, MacroCategory::Military);
    assert_eq!(t.quote, q);
    assert_eq!(t.amount, amount(10.5, 0.));
    assert_eq!(d.after.military, amount(54., 1500.));
    assert_eq!(d.after.total(), i.caps.total());
    assert_eq!(d.charges, i.charges);
}
#[test]
fn ceiling31_cannot_fund54_and_never_substitutes_a_scout() {
    let mut i = input(amount(31., 3000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.after, i.caps);
    assert!(
        d.refusals
            .iter()
            .any(|r| r.reason == Refusal::CeilingBelowQuote)
    );
}
#[test]
fn actual_wind40_buys_only_the_missing_metal_not_all_donor_headroom() {
    let mut i = input(amount(125.7789721027757, 87957.78972102776), 0.25);
    i.priorities = [2, 1];
    let q = quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let t = d.transfer.as_ref().unwrap();
    assert_eq!(t.quote, q);
    assert!((t.amount.metal - 8.5552569743061).abs() < 1e-9);
    assert_eq!(t.amount.energy, 0.);
    assert_eq!(d.after.economy.metal, 40.);
    assert!(d.after.military.covers(amount(54., 900.)));
}
#[test]
fn independent_energy_shortfall_is_real_not_metal_only() {
    let mut i = input(amount(1000., 100.), 0.25);
    quote(&mut i, MacroCategory::Economy, "zero_metal", 0., 80., None);
    let d = allocate(&i).unwrap();
    assert_eq!(d.transfer.unwrap().amount, amount(0., 55.));
    i.feedback[1] = QuoteFeedback::unknown();
    assert!(allocate(&i).unwrap().transfer.is_none());
}
#[test]
fn unknown_missing_partial_and_stale_donors_cannot_donate() {
    let mut i = input(amount(58., 2000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    for donor in [
        QuoteFeedback::unknown(),
        QuoteFeedback {
            frame: Some(i.frame),
            complete: false,
            quotes: vec![],
        },
        QuoteFeedback::known(
            QuoteFrame {
                snapshot_revision: 3,
                ..i.frame
            },
            vec![],
        ),
    ] {
        i.feedback[0] = donor;
        let d = allocate(&i).unwrap();
        assert_eq!(d.after, i.caps);
        assert!(d.transfer.is_none());
    }
}
#[test]
fn current_known_no_demand_can_donate_but_is_not_unknown() {
    let mut i = input(amount(58., 2000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_some());
    assert_eq!(d.feedback[0].knowledge, Knowledge::KnownNoDemand);
    i.feedback[0] = QuoteFeedback::unknown();
    assert_eq!(
        allocate(&i).unwrap().feedback[0].knowledge,
        Knowledge::Unknown
    );
}
#[test]
fn donor_keeps_an_actual_fundable_whole_quote() {
    let mut i = input(amount(100., 2000.), 0.5);
    quote(&mut i, MacroCategory::Economy, "economic", 45., 500., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "frontline",
        60.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.after, i.caps);
    assert!(
        d.refusals
            .iter()
            .any(|r| r.reason == Refusal::DonorProtected)
    );
}
#[test]
fn incomparable_whole_quotes_never_make_a_frankenstein_minimum() {
    let mut i = input(amount(20., 20.), 0.5);
    quote(
        &mut i,
        MacroCategory::Military,
        "metal_light",
        4.,
        40.,
        Some(Capability::GroundCombat),
    );
    quote(
        &mut i,
        MacroCategory::Military,
        "energy_light",
        40.,
        4.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.after, i.caps);
}
#[test]
fn a_fundable_incomparable_quote_prevents_unnecessary_same_demand_transfer() {
    let mut i = input(amount(100., 100.), 0.5);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "metal_light",
        4.,
        80.,
        Some(Capability::GroundCombat),
    );
    let mut other = quote(
        &mut i,
        MacroCategory::Military,
        "balanced",
        40.,
        40.,
        Some(Capability::GroundCombat),
    );
    i.demands.pop();
    other.key.demand = q.key.demand;
    i.feedback[1].quotes[1] = other;
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.after, i.caps);
}
#[test]
fn donor_can_protect_a_different_actual_quote_when_that_allows_transfer() {
    let mut i = input(amount(100., 100.), 0.5);
    i.priorities = [2, 1];
    quote(&mut i, MacroCategory::Economy, "receiver", 0., 90., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "metal_light",
        1.,
        50.,
        Some(Capability::GroundCombat),
    );
    quote(
        &mut i,
        MacroCategory::Military,
        "energy_light",
        45.,
        1.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let t = d.transfer.unwrap();
    assert_eq!(t.protected_donor.unwrap().key.definition, "energy_light");
    assert!(d.after.military.covers(amount(45., 1.)));
}
#[test]
fn wrong_price_catalog_capability_binding_and_owner_make_feedback_unknown() {
    for change in 0..7 {
        let mut i = input(amount(58., 2000.), 0.25);
        quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
        quote(
            &mut i,
            MacroCategory::Military,
            "armpw",
            54.,
            900.,
            Some(Capability::GroundCombat),
        );
        match change {
            0 => i.feedback[0].quotes[0].cost.metal = 39.,
            1 => i.feedback[0].quotes[0].frame.catalog_revision = 1,
            2 => i.feedback[0].quotes[0].frame.catalog_hash = [9; 32],
            3 => i.feedback[0].quotes[0].key.revision = 2,
            4 => i.feedback[0].quotes[0].key.epoch = 0,
            5 => i.feedback[0].quotes[0].non_money_qualified = false,
            _ => i.feedback[0].quotes[0].expires = Tick(6000),
        }
        let d = allocate(&i).unwrap();
        assert!(d.transfer.is_none(), "change{change}");
        assert_eq!(d.feedback[0].knowledge, Knowledge::Unknown);
        assert!(!d.rejected.is_empty());
    }
    let mut i = input(amount(58., 2000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armflea",
        21.,
        300.,
        Some(Capability::GroundCombat),
    );
    i.products[0].capabilities = Some(vec![Capability::Recon]);
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.rejected[0].reason, QuoteProblem::Capability);
}
#[test]
fn disabled_is_bit_exact_even_with_bad_quote_feedback() {
    let mut i = input(amount(58., 2000.), 0.25);
    i.enabled = false;
    i.feedback[0] = QuoteFeedback::unknown();
    i.catalog_hash = [0; 32];
    let d = allocate(&i).unwrap();
    assert_eq!(d.after, i.caps);
    assert_eq!(d.outcome, Outcome::Disabled);
    assert!(d.transfer.is_none());
    assert!(d.rejected.is_empty());
}
#[test]
fn order_invariance_and_current_priority_ties() {
    let mut i = input(amount(100., 2000.), 0.5);
    i.priorities = [3, 3];
    quote(&mut i, MacroCategory::Economy, "economy", 60., 900., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "military",
        60.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert_eq!(
        d.transfer.as_ref().unwrap().receiver,
        MacroCategory::Economy
    );
    i.products.reverse();
    i.demands.reverse();
    for f in &mut i.feedback {
        f.quotes.reverse();
    }
    assert_eq!(allocate(&i).unwrap(), d);
    i.priorities = [1, 2];
    assert_eq!(
        allocate(&i).unwrap().transfer.unwrap().receiver,
        MacroCategory::Military
    );
}
#[test]
fn paid_held_pending_ceiling_and_caps_are_never_rewritten() {
    let mut i = input(amount(58., 2000.), 0.25);
    i.pending_mandatory = amount(200., 3000.);
    i.baseline = i.baseline.minus(i.pending_mandatory);
    i.charges = CategoryAmounts {
        economy: amount(355., 1000.),
        military: amount(108., 2000.),
    };
    i.baseline = i.baseline.minus(i.charges.total());
    i.caps.economy = i.caps.economy.plus(i.charges.economy);
    i.caps.military = i.caps.military.plus(i.charges.military);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_some());
    assert_eq!(d.charges, i.charges);
    assert!(
        i.limit
            .covers(d.after.total().plus(i.baseline).plus(i.pending_mandatory))
    );
    assert_eq!(d.after.total(), i.caps.total());
}
#[test]
fn count_vectors_and_unsupported_bounds_are_checked() {
    let mut i = input(amount(58., 2000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    i.feedback[1].quotes[0].key.count = 2;
    i.feedback[1].quotes[0].cost = amount(108., 1800.);
    assert!(allocate(&i).unwrap().transfer.is_none());
    i.feedback[0].quotes = vec![i.feedback[1].quotes[0].clone(); MAX_QUOTES_PER_CATEGORY + 1];
    assert!(allocate(&i).is_err());
}
#[test]
fn atomic_admission_commits_caps_and_exact_quote_charge_without_clock_renewal() {
    let mut i = input(amount(58., 2000.), 0.25);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let mut state = AdmissionSnapshot::from_input(&i);
    let delta = prepare_admission(&i, &d, &state, JobId(88), &q.key).unwrap();
    let prepared = prepare_commit(&mut state, delta).unwrap();
    prepared.commit();
    assert_eq!(state.caps, d.after);
    assert_eq!(state.charges.military, q.cost);
    assert!(state.caps.military.covers(state.charges.military));
    assert_eq!(state.frame.expires, i.frame.expires);
    assert_eq!(state.frame.tick, i.frame.tick);
    assert_eq!(state.frame.charge_version, i.frame.charge_version + 1);
    assert!(state.jobs.contains(&JobId(88)));
    assert!(prepare_admission(&i, &d, &state, JobId(89), &q.key).is_err());
}
#[test]
fn unused_plan_and_stale_or_conflicting_prepared_admissions_change_nothing() {
    let mut i = input(amount(58., 2000.), 0.25);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let mut state = AdmissionSnapshot::from_input(&i);
    let before = state.clone();
    let delta = prepare_admission(&i, &d, &state, JobId(88), &q.key).unwrap();
    {
        let _unused = prepare_commit(&mut state, delta.clone()).unwrap();
    }
    assert_eq!(state, before);
    state.frame.charge_version += 1;
    let changed = state.clone();
    assert!(prepare_commit(&mut state, delta).is_err());
    assert_eq!(state, changed);
    state = before;
    state.jobs.insert(JobId(88));
    assert!(prepare_admission(&i, &d, &state, JobId(88), &q.key).is_err());
}
#[test]
fn duplicate_identity_with_different_expiry_is_order_invariant() {
    let mut i = input(amount(58., 2000.), 0.25);
    let mut q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    q.expires = Tick(8500);
    i.feedback[1].quotes.push(q);
    let a = allocate(&i).unwrap();
    i.feedback[1].quotes.reverse();
    assert_eq!(allocate(&i).unwrap(), a);
}
#[test]
fn prepared_receipt_cannot_enlarge_unquoted_headroom_or_erase_donor_floor() {
    let mut i = input(amount(100., 2000.), 0.5);
    quote(&mut i, MacroCategory::Economy, "economic", 20., 100., None);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "frontline",
        58.,
        900.,
        Some(Capability::GroundCombat),
    );
    let mut d = allocate(&i).unwrap();
    let current = AdmissionSnapshot::from_input(&i);
    d.after.economy.metal = 30.;
    d.after.military.metal = 70.;
    assert!(prepare_admission(&i, &d, &current, JobId(88), &q.key).is_err());
    d.after.economy.metal = 0.;
    d.after.military.metal = 100.;
    assert!(prepare_admission(&i, &d, &current, JobId(88), &q.key).is_err());
}
#[test]
fn a_fundable_recon_request_does_not_substitute_for_unfunded_frontline_request() {
    let mut i = input(amount(100., 2000.), 0.7);
    quote(
        &mut i,
        MacroCategory::Military,
        "scout",
        21.,
        300.,
        Some(Capability::Recon),
    );
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "frontline",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    i.demands[1].priority = 200;
    let d = allocate(&i).unwrap();
    assert_eq!(d.transfer.unwrap().quote, q);
}
#[test]
fn current_partial_receiver_can_receive_but_cannot_become_a_donor() {
    let mut i = input(amount(58., 2000.), 0.25);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    i.feedback[1].complete = false;
    let d = allocate(&i).unwrap();
    assert!(d.transfer.is_some());
    assert_eq!(d.feedback[1].knowledge, Knowledge::Unknown);
}
#[test]
fn charge_version_overflow_is_preparation_failure_not_partial_commit() {
    let mut i = input(amount(58., 2000.), 0.25);
    i.frame.charge_version = u64::MAX;
    for f in &mut i.feedback {
        f.frame = Some(i.frame);
    }
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let current = AdmissionSnapshot::from_input(&i);
    assert!(prepare_admission(&i, &d, &current, JobId(88), &q.key).is_err());
}
#[test]
fn bounded_resource_grid_preserves_both_dimensions_and_real_donor_work() {
    for m in [31., 58., 99.3, 125.7789721027757, 500.] {
        for e in [175., 900., 2000., 87957.78972102776] {
            for share in [0.25, 0.5, 0.75] {
                let mut i = input(amount(m, e), share);
                quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
                quote(
                    &mut i,
                    MacroCategory::Military,
                    "armpw",
                    54.,
                    900.,
                    Some(Capability::GroundCombat),
                );
                let d = allocate(&i).unwrap();
                assert_eq!(d.charges, i.charges);
                assert!(d.examined_pairs <= MAX_PAIRS);
                if let Some(t) = d.transfer {
                    assert!(d.after.total().metal <= i.caps.total().metal);
                    assert!(d.after.total().energy <= i.caps.total().energy);
                    assert!(
                        d.after
                            .get(t.receiver)
                            .covers(i.charges.get(t.receiver).plus(t.quote.cost))
                    );
                    if let Some(p) = t.protected_donor {
                        assert!(
                            d.after
                                .get(t.donor)
                                .covers(i.charges.get(t.donor).plus(p.cost))
                        );
                    }
                } else {
                    assert_eq!(d.after, i.caps);
                }
            }
        }
    }
}
#[test]
fn all44_actual_wind_quotes_remain_conditional_on_fresh_donor_feedback() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("energy-quotes.json")).unwrap();
    let mut count = 0;
    for row in fixture["rows"].as_array().unwrap() {
        let mut i = input(amount(100., 1000.), 0.25);
        i.limit = serde_json::from_value(row["limit"].clone()).unwrap();
        i.baseline = serde_json::from_value(row["baseline"].clone()).unwrap();
        i.charges = serde_json::from_value(row["charges"].clone()).unwrap();
        i.caps = serde_json::from_value(row["caps"].clone()).unwrap();
        i.frame.tick = Tick(row["tick"].as_u64().unwrap());
        for f in &mut i.feedback {
            f.frame = Some(i.frame);
        }
        let q = quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
        i.feedback[1] = QuoteFeedback::unknown();
        assert!(allocate(&i).unwrap().transfer.is_none());
        // No claim that the historical donor had this knowledge: this is the
        // precise conditional calculation that a real Host producer must earn.
        i.feedback[1] = QuoteFeedback::known(i.frame, vec![]);
        let d = allocate(&i).unwrap();
        let t = d.transfer.unwrap();
        assert_eq!(t.quote, q);
        assert_eq!(d.after.economy.metal, i.charges.economy.metal + 40.);
        assert_eq!(t.amount.energy, 0.);
        count += row["observations"].as_u64().unwrap();
    }
    assert_eq!(count, 44);
}

#[test]
fn same_tick_posture_change_invalidates_the_prepared_transfer() {
    let mut i = input(amount(58., 2000.), 0.25);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = allocate(&i).unwrap();
    let mut state = AdmissionSnapshot::from_input(&i);
    let delta = prepare_admission(&i, &d, &state, JobId(88), &q.key).unwrap();
    state.frame.intent_epoch += 1;
    assert!(prepare_commit(&mut state, delta).is_err());
}
#[test]
fn exact_pareto_previews_do_not_force_the_recommended_floor_offer() {
    let mut i = input(amount(200., 1000.), 0.1);
    let wind = quote(&mut i, MacroCategory::Economy, "armwin", 40., 175., None);
    let mut solar = quote(&mut i, MacroCategory::Economy, "armsolar", 155., 0., None);
    i.demands.pop();
    solar.key.demand = wind.key.demand;
    i.feedback[0].quotes[1] = solar.clone();
    let book = prepare_quote_book(&i).unwrap();
    assert_eq!(
        book.recommend().unwrap().transfer.unwrap().quote.key,
        wind.key
    );
    let previews = book.previews().unwrap();
    assert_eq!(previews.len(), 2);
    let solar_plan = book.preview_exact(&solar.key).unwrap();
    assert_eq!(solar_plan.transfer.as_ref().unwrap().quote, solar);
    assert_eq!(
        solar_plan.transfer.as_ref().unwrap().amount,
        amount(135., 0.)
    );
    let wind_plan = book.preview_exact(&wind.key).unwrap();
    assert_eq!(
        wind_plan.transfer.as_ref().unwrap().amount,
        amount(20., 75.)
    );
    let mut current = AdmissionSnapshot::from_input(&i);
    let delta = prepare_admission(&i, &solar_plan, &current, JobId(88), &solar.key).unwrap();
    prepare_commit(&mut current, delta).unwrap().commit();
    assert_eq!(current.charges.economy, solar.cost);
    assert!(prepare_admission(&i, &wind_plan, &current, JobId(89), &wind.key).is_err());
}
#[test]
fn source_identical_sites_have_distinct_exact_candidate_bindings() {
    let mut i = input(amount(58., 2000.), 0.25);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let mut second = q.clone();
    second.key.candidate = 99;
    i.feedback[1].quotes.push(second.clone());
    let book = prepare_quote_book(&i).unwrap();
    let d = book.preview_exact(&second.key).unwrap();
    assert_eq!(d.transfer.as_ref().unwrap().quote.key, second.key);
    assert!(
        prepare_admission(
            &i,
            &d,
            &AdmissionSnapshot::from_input(&i),
            JobId(88),
            &q.key
        )
        .is_err()
    );
}
#[test]
fn exact_previews_do_not_override_higher_priority_category_receivers() {
    let mut i = input(amount(100., 2000.), 0.5);
    i.priorities = [1, 2];
    let low = quote(&mut i, MacroCategory::Economy, "economic", 60., 100., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "frontline",
        60.,
        900.,
        Some(Capability::GroundCombat),
    );
    let d = prepare_quote_book(&i)
        .unwrap()
        .preview_exact(&low.key)
        .unwrap();
    assert!(d.transfer.is_none());
    assert_eq!(d.refusals[0].reason, Refusal::HigherPriorityReceiver);
}

#[test]
fn donor_retains_highest_priority_currently_fundable_request_not_cheaper_recon() {
    let mut i = input(amount(100., 2000.), 0.4);
    i.priorities = [2, 1];
    let receiver = quote(&mut i, MacroCategory::Economy, "armmex", 50., 500., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    quote(
        &mut i,
        MacroCategory::Military,
        "armflea",
        21.,
        300.,
        Some(Capability::Recon),
    );
    i.demands[1].priority = 200;
    i.demands[2].priority = 10;
    let d = prepare_quote_book(&i)
        .unwrap()
        .preview_exact(&receiver.key)
        .unwrap();
    assert!(
        d.transfer.is_none(),
        "cheap Recon must not strand the funded frontline request"
    );
    assert_eq!(d.after, i.caps);
}

#[test]
fn currently_unfundable_higher_donor_demand_does_not_displace_fundable_floor() {
    let mut i = input(amount(100., 2000.), 0.4);
    i.priorities = [2, 1];
    let receiver = quote(&mut i, MacroCategory::Economy, "armmex", 50., 500., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "heavy",
        80.,
        900.,
        Some(Capability::GroundCombat),
    );
    let scout = quote(
        &mut i,
        MacroCategory::Military,
        "armflea",
        21.,
        300.,
        Some(Capability::Recon),
    );
    i.demands[1].priority = 200;
    i.demands[2].priority = 10;
    let d = prepare_quote_book(&i)
        .unwrap()
        .preview_exact(&receiver.key)
        .unwrap();
    assert_eq!(d.transfer.unwrap().protected_donor, Some(scout));
}

#[test]
fn prepared_receipt_cannot_keep_a_lower_priority_donor_instead_of_funded_frontline() {
    let mut i = input(amount(100., 2000.), 0.4);
    i.priorities = [2, 1];
    let receiver = quote(&mut i, MacroCategory::Economy, "armmex", 50., 500., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    quote(
        &mut i,
        MacroCategory::Military,
        "armflea",
        21.,
        300.,
        Some(Capability::Recon),
    );
    i.demands[1].priority = 10;
    i.demands[2].priority = 200;
    let wrong = prepare_quote_book(&i)
        .unwrap()
        .preview_exact(&receiver.key)
        .unwrap();
    assert!(wrong.transfer.is_some());
    i.demands[1].priority = 200;
    i.demands[2].priority = 10;
    let current = AdmissionSnapshot::from_input(&i);
    assert!(prepare_admission(&i, &wrong, &current, JobId(99), &receiver.key).is_err());
}

#[test]
fn forged_conserving_lower_priority_receiver_receipt_cannot_commit() {
    let mut i = input(amount(100., 2000.), 0.5);
    i.priorities = [2, 1];
    let low = quote(&mut i, MacroCategory::Economy, "economic", 60., 100., None);
    quote(
        &mut i,
        MacroCategory::Military,
        "frontline",
        60.,
        900.,
        Some(Capability::GroundCombat),
    );
    let forged = prepare_quote_book(&i)
        .unwrap()
        .preview_exact(&low.key)
        .unwrap();
    assert!(forged.transfer.is_some());
    i.priorities = [1, 2];
    let book = prepare_quote_book(&i).unwrap();
    assert!(book.preview_exact(&low.key).unwrap().transfer.is_none());
    assert!(
        prepare_admission(
            &i,
            &forged,
            &AdmissionSnapshot::from_input(&i),
            JobId(88),
            &low.key
        )
        .is_err()
    );
}

#[test]
fn opaque_book_plan_prepares_exact_selected_admission_and_rejects_stale_state() {
    let mut i = input(amount(58., 2000.), 0.25);
    let q = quote(
        &mut i,
        MacroCategory::Military,
        "armpw",
        54.,
        900.,
        Some(Capability::GroundCombat),
    );
    let book = prepare_quote_book(&i).unwrap();
    let plan = book.executable_exact(&q.key).unwrap();
    assert_eq!(plan.receipt().transfer.as_ref().unwrap().quote, q);
    let mut current = AdmissionSnapshot::from_input(&i);
    let delta = plan.prepare_admission(&current, JobId(88)).unwrap();
    prepare_commit(&mut current, delta).unwrap().commit();
    assert!(
        book.executable_exact(&q.key)
            .unwrap()
            .prepare_admission(&current, JobId(89))
            .is_err()
    );
}
