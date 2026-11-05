include!("capability_supply.rs");
#[test]
fn prepared_supply_retains_real_whole_candidates_behind_money_refusal() {
    let mut f = Fixture::new();
    f.category = Some(ResourceAmount::new(43.5, 10000.));
    assert!(f.run().decisions[0].offers.is_empty());
    let prepared = prepare_supply(&f.context(), &f.demands);
    assert!(
        prepared.decisions[0]
            .offers
            .iter()
            .any(|o| o.key.definition == "pawn" && o.key.count == 1 && o.cost.metal == 54.)
    );
    assert!(prepared.decisions[0].recommended.is_none());
    let money = finish_supply_money(&prepared, f.auth.limit, &f.cash, |o| {
        Some(ResourceAmount::new(
            if o.key.definition == "pawn" && o.key.count == 1 {
                54.
            } else {
                43.5
            },
            10000.,
        ))
    });
    assert_eq!(money.decisions[0].recommended.as_ref().unwrap().count, 1);
    assert!(
        money.decisions[0]
            .offers
            .iter()
            .all(|o| o.key.definition == "pawn" && o.key.count == 1)
    );
}
#[test]
fn prepared_supply_preserves_unknown_and_capability_failures_before_money() {
    let mut f = Fixture::new();
    f.demands[0].capabilities = vec![Capability::Artillery];
    let prepared = prepare_supply(&f.context(), &f.demands);
    assert!(
        prepared.decisions[0]
            .offers
            .iter()
            .all(|o| o.key.definition == "rocket")
    );
    f.products[1].capabilities = None;
    let unknown = prepare_supply(&f.context(), &f.demands);
    assert_eq!(unknown.decisions[0].outcome, SupplyOutcome::Unknown);
    assert!(unknown.decisions[0].offers.is_empty());
}
#[test]
fn cached_supply_money_pass_matches_original_affordable_offers_and_order() {
    let f = Fixture::new();
    let original = f.run();
    let prepared = prepare_supply(&f.context(), &f.demands);
    let finished = finish_supply_money(&prepared, f.auth.limit, &f.cash, |_| f.category);
    assert_eq!(finished, original);
}
