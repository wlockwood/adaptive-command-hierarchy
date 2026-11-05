// Actual sampled Off-mode actor/prefix behavior, compared with frozen baseline.
#[test]
fn whole_job_cofresh_off_mode_source_behavior_receipt() {
    let (mut h, mut s) = whole_job_source_fixture();
    h.macro_planner = None;
    h.investment = investment_runner::InvestmentRuntime::new(
        Some(investment_runner::OpeningInvestmentConfig {
            behavior: ach_core::platoon_policy::PolicyBehavior::Sampled,
            seed: 124106,
            model: None,
        }),
        h.side,
        "armcom",
    )
    .unwrap()
    .with_census(true);
    let mut receipts = vec![];
    for (now, refill) in [
        (90, false),
        (91, false),
        (180, false),
        (2081, false),
        (2160, false),
        (2161, true),
        (4001, true),
    ] {
        if now != s.tick.0 {
            s.tick = Tick(now);
            h.team.step(&s, &AdapterFeedback::default()).unwrap();
            h.operations
                .as_mut()
                .unwrap()
                .update(&mut h.team, &s)
                .unwrap();
        }
        h.begin_whole_job_frame(&s).unwrap();
        h.append_economic_work(&s, refill).unwrap();
        receipts.push(serde_json::json!({"tick":now,"refill":refill,
            "plans":h.plans,"submitted":h.submitted,"retired":h.retired_offers,
            "economic":h.economic_decisions,"actor":h.investment.decisions,
            "census":h.investment.census,"used":h.ledger.used(AuthorizationId(1)),
            "proposal_id":next_prepared_id(&mut h, UnitId(2)),
            "bridge_jobs":h.bridge.jobs().count(),
        }));
    }
    assert!(
        !h.investment.decisions.is_empty(),
        "parity must include real sampled actor calls"
    );
    assert!(
        !h.retired_offers.is_empty(),
        "parity must include actual legacy offer retirement"
    );
    println!(
        "OFF_PARITY_JSON={}",
        serde_json::to_string(&receipts).unwrap()
    );
}
