use ach_core::{capability_supply::*, *};
use ach_core::opening_policy::CashFlow;

#[test]
fn preferred_factory_product_respects_legal_and_affordable_offers() {
    let mut fixture = Fixture::new();
    fixture.category = Some(ResourceAmount::new(151., 10000.));
    let report = enumerate_supply_preferred(&fixture.context(), &fixture.demands, &["rocket", "pawn"]);
    assert_eq!(report.decisions[0].recommended.as_ref().unwrap().definition, "rocket");
    fixture.category = Some(ResourceAmount::new(60., 10000.));
    let report = enumerate_supply_preferred(&fixture.context(), &fixture.demands, &["rocket", "pawn"]);
    assert_eq!(report.decisions[0].recommended.as_ref().unwrap().definition, "pawn");
}

struct Fixture {
    s: ActorSnapshot,
    roster: Roster,
    ledger: BudgetLedger,
    auth: Authorization,
    cash: CashFlow,
    products: Vec<ProductRequirements>,
    producers: Vec<ProducerFacts>,
    bindings: Vec<DemandBinding>,
    demands: Vec<SupplyDemand>,
    category: Option<ResourceAmount>,
}
fn profile(name: &str, metal: f64, range: f32, role: UnitRole) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.,
        cost: ResourceAmount::new(metal, 600.),
        build_time: 100.,
        build_power: if role == UnitRole::Factory { 10. } else { 0. },
        speed: if role == UnitRole::Combat { 60. } else { 0. },
        range,
        damage: 10.,
        role,
        build_options: vec![],
        combat: Default::default(),
    }
}
impl Fixture {
    fn new() -> Self {
        let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
        let mut factory = profile("factory", 500., 0., UnitRole::Factory);
        factory.build_options = vec!["pawn".into(), "rocket".into()];
        s.profiles.insert("factory".into(), factory);
        s.profiles
            .insert("pawn".into(), profile("pawn", 54., 100., UnitRole::Combat));
        s.profiles.insert(
            "rocket".into(),
            profile("rocket", 120., 500., UnitRole::Combat),
        );
        s.units.push(OwnUnit {
            id: UnitId(1),
            definition: "factory".into(),
            position: Point2::new(100., 100.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Factory,
            range: 0.,
            speed: 0.,
        });
        let mut roster = Roster::default();
        roster
            .insert(UnitId(1), ControllerId(3), UnitRole::Factory)
            .unwrap();
        let auth = Authorization {
            id: AuthorizationId(1),
            limit: ResourceAmount::new(151., 10000.),
            expires: Tick(1000),
        };
        let mut ledger = BudgetLedger::default();
        ledger.grant(auth.clone()).unwrap();
        let binding = DemandBinding {
            request: RequestId(10),
            revision: 1,
            mission: MissionKey {
                id: MissionId(5),
                revision: 1,
            },
            requester: ControllerId(42),
            epoch: 1,
            issued: Tick(0),
            expires: Tick(900),
            authorization: auth.id,
        };
        let demand = SupplyDemand {
            binding: binding.clone(),
            canceled: false,
            priority: 100,
            unmet_source_value: 100.,
            role: UnitRole::Combat,
            min_design_health: 50.,
            min_firing_range: 0.,
            min_speed: 1.,
            capabilities: vec![],
            max_units: 4,
        };
        Self {
            s,
            roster,
            ledger,
            auth,
            cash: CashFlow {
                stocks: ResourceAmount::new(1000., 10000.),
                income_per_second: ResourceAmount::default(),
                upkeep_per_second: ResourceAmount::default(),
                committed_per_second: ResourceAmount::default(),
            },
            products: vec![
                ProductRequirements {
                    definition: "pawn".into(),
                    capabilities: Some(vec![Capability::GroundCombat]),
                    capability_ranges: vec![],
                    required_active_definitions: Some(vec![]),
                },
                ProductRequirements {
                    definition: "rocket".into(),
                    capabilities: Some(vec![Capability::Artillery]),
                    capability_ranges: vec![],
                    required_active_definitions: Some(vec![]),
                },
            ],
            producers: vec![ProducerFacts {
                unit: UnitId(1),
                token: OwnershipToken {
                    owner: ControllerId(3),
                    epoch: 1,
                },
                idle: Some(true),
            }],
            bindings: vec![binding],
            demands: vec![demand],
            category: Some(ResourceAmount::new(113.25, 10000.)),
        }
    }
    fn context(&self) -> SupplyContext<'_> {
        SupplyContext {
            snapshot: &self.s,
            roster: &self.roster,
            producers: &self.producers,
            products: &self.products,
            current_bindings: &self.bindings,
            authorization: &self.auth,
            ledger: &self.ledger,
            category_remaining: self.category,
            cash: &self.cash,
            observed_at: self.s.tick,
            catalog_revision: 1,
        }
    }
    fn run(&self) -> SupplyReport {
        enumerate_supply(&self.context(), &self.demands)
    }
    fn reset_authorization(&mut self) {
        self.ledger = BudgetLedger::default();
        self.ledger.grant(self.auth.clone()).unwrap();
    }
}

#[test]
fn indivisible_rocket_refuses_but_real_menu_offers_two_affordable_pawns() {
    let f = Fixture::new();
    let r = f.run();
    assert_eq!(r.decisions.len(), 1);
    let d = &r.decisions[0];
    assert_eq!(d.outcome, SupplyOutcome::Alternatives);
    assert!(d.offers.iter().all(|o| o.key.definition != "rocket"));
    let best = d.recommended.as_ref().unwrap();
    assert_eq!((&*best.definition, best.count), ("pawn", 2));
    let o = d.offers.iter().find(|o| o.key == *best).unwrap();
    assert_eq!(o.cost.metal, 108.);
    assert_eq!(
        (o.release_at, o.assembled_at, o.ready_at, o.delivered_at),
        (None, None, None, None)
    );
    assert_eq!(f.ledger.used(f.auth.id), ResourceAmount::default());
}

#[test]
fn artillery_and_stat_constraints_cannot_be_satisfied_by_an_affordable_pawn() {
    let mut f = Fixture::new();
    f.demands[0].capabilities = vec![Capability::Artillery];
    assert!(f.run().decisions[0].offers.is_empty());
    f.category = Some(f.auth.limit);
    assert!(
        f.run().decisions[0]
            .offers
            .iter()
            .all(|o| o.key.definition == "rocket")
    );
    f.demands[0].capabilities.clear();
    f.demands[0].min_firing_range = 300.;
    assert!(
        f.run().decisions[0]
            .offers
            .iter()
            .all(|o| o.key.definition == "rocket")
    );
    for (health, speed, role) in [
        (200., 1., UnitRole::Combat),
        (50., 100., UnitRole::Combat),
        (50., 1., UnitRole::Builder),
    ] {
        f.demands[0].min_design_health = health;
        f.demands[0].min_speed = speed;
        f.demands[0].role = role;
        let r = f.run();
        assert!(r.decisions[0].offers.is_empty());
        assert!(
            r.decisions[0]
                .reasons
                .contains(&SupplyReason::WrongCapability)
        );
    }
}

#[test]
fn metal_energy_authority_and_streaming_shortages_stay_distinct() {
    for (limit, cash, expected) in [
        (
            ResourceAmount::new(10., 10000.),
            ResourceAmount::new(1000., 10000.),
            SupplyReason::LifetimeMetal,
        ),
        (
            ResourceAmount::new(151., 100.),
            ResourceAmount::new(1000., 10000.),
            SupplyReason::LifetimeEnergy,
        ),
        (
            ResourceAmount::new(151., 10000.),
            ResourceAmount::new(0., 10000.),
            SupplyReason::StreamMetal,
        ),
        (
            ResourceAmount::new(151., 10000.),
            ResourceAmount::new(1000., 0.),
            SupplyReason::StreamEnergy,
        ),
    ] {
        let mut f = Fixture::new();
        f.auth.limit = limit;
        f.reset_authorization();
        f.cash.stocks = cash;
        let r = f.run();
        assert!(r.decisions[0].offers.is_empty());
        assert!(r.decisions[0].reasons.contains(&expected), "{:?}", r);
    }
    let mut f = Fixture::new();
    f.category = Some(ResourceAmount::new(151., 0.));
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::CategoryEnergy)
    );
    f.category = Some(ResourceAmount::new(0., 10000.));
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::CategoryMetal)
    );
}

#[test]
fn stream_income_can_fund_cost_larger_than_stocks_but_committed_demand_is_charged() {
    let mut f = Fixture::new();
    f.cash.stocks = ResourceAmount::default();
    f.cash.income_per_second = ResourceAmount::new(6., 61.);
    assert!(f.run().decisions[0].recommended.is_some());
    f.cash.committed_per_second = ResourceAmount::new(5., 60.);
    let r = f.run();
    assert!(r.decisions[0].offers.is_empty());
    assert!(r.decisions[0].reasons.contains(&SupplyReason::StreamMetal));
}

#[test]
fn unavailable_menu_and_missing_or_unknown_prerequisites_are_explicit() {
    let mut f = Fixture::new();
    f.s.profiles.get_mut("factory").unwrap().build_options = vec![];
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::MenuUnavailable)
    );
    f.s.profiles.get_mut("factory").unwrap().build_options = vec!["pawn".into()];
    f.products[0].required_active_definitions = None;
    assert_eq!(f.run().decisions[0].outcome, SupplyOutcome::Unknown);
    f.products[0].required_active_definitions = Some(vec!["advanced_lab".into()]);
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::MissingPrerequisite)
    );
    f.products[0].required_active_definitions = Some(vec![]);
    f.products[0].capabilities = None;
    f.demands[0].capabilities = vec![Capability::AntiAir];
    assert_eq!(f.run().decisions[0].outcome, SupplyOutcome::Unknown);
}

#[test]
fn busy_lost_and_unknown_producers_do_not_become_supply() {
    let mut f = Fixture::new();
    f.producers[0].idle = Some(false);
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::ProducerBusy)
    );
    f.producers[0].idle = None;
    assert_eq!(f.run().decisions[0].outcome, SupplyOutcome::Unknown);
    f.producers[0].idle = Some(true);
    f.s.units.clear();
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::ProducerLost)
    );
}

#[test]
fn stale_request_mission_and_producer_authority_are_rejected() {
    let mut f = Fixture::new();
    f.bindings[0].mission.revision += 1;
    assert_eq!(
        f.run().decisions[0].reasons,
        vec![SupplyReason::StaleRequest]
    );
    f.bindings[0] = f.demands[0].binding.clone();
    f.producers[0].token.epoch += 1;
    assert!(
        f.run().decisions[0]
            .reasons
            .contains(&SupplyReason::StaleAuthority)
    );
    f.producers[0].token.epoch = 1;
    f.demands[0].binding.authorization = AuthorizationId(2);
    assert_eq!(
        f.run().decisions[0].reasons,
        vec![SupplyReason::StaleAuthority]
    );
}

#[test]
fn competing_requests_have_one_joint_producer_recommendation_and_stable_priority_order() {
    let mut f = Fixture::new();
    let mut urgent = f.demands[0].clone();
    urgent.binding.request = RequestId(20);
    urgent.priority = 200;
    f.bindings.push(urgent.binding.clone());
    f.demands.push(urgent);
    let r = f.run();
    assert_eq!(r.decisions[0].request, RequestId(20));
    assert!(r.decisions[0].recommended.is_some());
    assert!(r.decisions[1].recommended.is_none());
    assert!(!r.decisions[1].offers.is_empty());
    assert!(
        r.decisions[1]
            .reasons
            .contains(&SupplyReason::CompetingRequest)
    );
    f.demands.reverse();
    assert_eq!(r, f.run());
}

#[test]
fn refresh_cancellation_expiry_and_revision_do_not_renew_or_execute_offers() {
    let mut f = Fixture::new();
    let original = f.demands[0].clone();
    let r = f.run();
    let key = r.decisions[0].recommended.clone().unwrap();
    let first = refresh_selection(&f.context(), &f.demands[0], &original, &key).unwrap();
    f.s.tick = Tick(20);
    let later = refresh_selection(&f.context(), &f.demands[0], &original, &key).unwrap();
    assert_eq!(first.key, later.key);
    assert_eq!(first.expires, later.expires);
    assert_eq!(first.nominal_completion.0 + 10, later.nominal_completion.0);
    f.demands[0].canceled = true;
    assert_eq!(
        refresh_selection(&f.context(), &f.demands[0], &original, &key),
        Err(SupplyReason::Canceled)
    );
    f.demands[0] = original.clone();
    f.s.tick = original.binding.expires;
    assert_eq!(
        refresh_selection(&f.context(), &f.demands[0], &original, &key),
        Err(SupplyReason::Expired)
    );
    f.s.tick = Tick(20);
    f.demands[0].binding.revision += 1;
    assert_eq!(
        refresh_selection(&f.context(), &f.demands[0], &original, &key),
        Err(SupplyReason::StaleRequest)
    );
}

#[test]
fn existing_shared_ledger_keeps_real_spend_and_releases_unspent_authority_once() {
    let mut f = Fixture::new();
    let offer = f.run().decisions.remove(0).offers.remove(0);
    let reservation = ReservationId(44);
    f.ledger
        .reserve(
            ReservationRequest {
                id: reservation,
                authorization: f.auth.id,
                owner: ControllerId(3),
                amount: offer.cost,
            },
            f.s.tick,
        )
        .unwrap();
    f.ledger.commit(reservation, f.s.tick).unwrap();
    let spent = ResourceAmount::new(20., 100.);
    f.ledger.record_spend(reservation, spent).unwrap();
    assert_eq!(f.ledger.used(f.auth.id), offer.cost);
    f.run();
    assert_eq!(
        f.ledger.used(f.auth.id),
        offer.cost,
        "quotes cannot release actual jobs"
    );
    assert_eq!(
        f.ledger.cancel(reservation).unwrap(),
        offer.cost.minus(spent)
    );
    assert_eq!(
        f.ledger.cancel(reservation).unwrap(),
        ResourceAmount::default()
    );
    assert_eq!(f.ledger.used(f.auth.id), spent);
}

#[test]
fn invalid_unknown_or_unbounded_inputs_fail_closed() {
    let mut f = Fixture::new();
    f.category = None;
    assert_eq!(f.run().error, Some(SupplyReason::UnknownFunding));
    f.category = Some(f.auth.limit);
    f.s.profiles.get_mut("pawn").unwrap().cost.metal = f64::NAN;
    f.s.profiles.get_mut("factory").unwrap().build_options = vec!["pawn".into()];
    assert_eq!(f.run().error, Some(SupplyReason::InvalidInput));
    f.demands = vec![f.demands[0].clone(); MAX_REQUESTS + 1];
    assert_eq!(f.run().error, Some(SupplyReason::BoundsExceeded));
}

#[test]
fn two_factories_still_compete_for_the_same_lifetime_and_category_allowance() {
    let mut f = Fixture::new();
    let mut second = f.s.units[0].clone();
    second.id = UnitId(2);
    f.s.units.push(second);
    f.roster
        .insert(UnitId(2), ControllerId(3), UnitRole::Factory)
        .unwrap();
    let mut producer = f.producers[0];
    producer.unit = UnitId(2);
    f.producers.push(producer);
    let mut request = f.demands[0].clone();
    request.binding.request = RequestId(20);
    f.bindings.push(request.binding.clone());
    f.demands.push(request);
    let r = f.run();
    assert_eq!(
        r.decisions
            .iter()
            .filter(|d| d.recommended.is_some())
            .count(),
        1
    );
    assert!(r.decisions.iter().all(|d| !d.offers.is_empty()));
    assert_eq!(f.ledger.used(f.auth.id), ResourceAmount::default());
}

#[test]
fn completion_at_request_expiry_is_not_an_admissible_new_supply_promise() {
    let mut f = Fixture::new();
    f.demands[0].binding.expires = Tick(310);
    f.bindings[0] = f.demands[0].binding.clone();
    let r = f.run();
    assert!(r.decisions[0].offers.is_empty());
    assert!(
        r.decisions[0]
            .reasons
            .contains(&SupplyReason::CompletionTooLate)
    );
}

#[test]
fn too_many_feasible_quotes_fail_closed_without_recommending_a_truncated_menu() {
    let mut f = Fixture::new();
    f.auth.expires = Tick(3000);
    f.reset_authorization();
    f.demands[0].binding.expires = Tick(2000);
    f.bindings[0] = f.demands[0].binding.clone();
    f.products.clear();
    let mut menu = vec![];
    for i in 0..MAX_PRODUCTS {
        let name = format!("unit{i}");
        f.s.profiles
            .insert(name.clone(), profile(&name, 1., 100., UnitRole::Combat));
        f.products.push(ProductRequirements {
            definition: name.clone(),
            capabilities: Some(vec![]),
            capability_ranges: vec![],
            required_active_definitions: Some(vec![]),
        });
        menu.push(name);
    }
    f.s.profiles.get_mut("factory").unwrap().build_options = menu;
    let r = f.run();
    assert!(r.decisions[0].offers.is_empty());
    assert_eq!(r.decisions[0].reasons, vec![SupplyReason::BoundsExceeded]);
    assert!(r.decisions[0].recommended.is_none());
}

#[test]
fn missing_or_modified_original_grants_cannot_create_feasible_quotes() {
    let mut f = Fixture::new();
    f.ledger = BudgetLedger::default();
    assert_eq!(f.run().error, Some(SupplyReason::StaleAuthority));
    f.reset_authorization();
    f.auth.limit.metal += 1000.;
    assert_eq!(f.run().error, Some(SupplyReason::StaleAuthority));
    f.auth.limit.metal -= 1000.;
    f.auth.expires = Tick(2000);
    assert_eq!(f.run().error, Some(SupplyReason::StaleAuthority));
}

#[test]
fn another_real_reservation_invalidates_an_uncommitted_selected_offer() {
    let mut f = Fixture::new();
    let original = f.demands[0].clone();
    let key = f.run().decisions[0].recommended.clone().unwrap();
    f.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(900),
                authorization: f.auth.id,
                owner: ControllerId(3),
                amount: ResourceAmount::new(100., 1000.),
            },
            f.s.tick,
        )
        .unwrap();
    assert_eq!(
        refresh_selection(&f.context(), &f.demands[0], &original, &key),
        Err(SupplyReason::LifetimeMetal)
    );
    assert_eq!(f.ledger.used(f.auth.id), ResourceAmount::new(100., 1000.));
}

#[test]
fn an_aas_long_ground_gun_cannot_satisfy_an_antiair_range_requirement() {
    let mut f = Fixture::new();
    f.category = Some(f.auth.limit);
    f.demands[0].capabilities = vec![Capability::AntiAir];
    f.demands[0].min_firing_range = 300.;
    f.products[1].capabilities = Some(vec![Capability::AntiAir]);
    assert_eq!(f.run().decisions[0].outcome, SupplyOutcome::Unknown);
    f.products[1].capability_ranges = vec![(Capability::AntiAir, 100.)];
    assert!(f.run().decisions[0].offers.is_empty());
    f.products[1].capability_ranges = vec![(Capability::AntiAir, 400.)];
    assert!(f.run().decisions[0].recommended.is_some());
}

#[test]
fn zero_mission_requester_and_malformed_catalog_facts_cannot_be_positive_offers() {
    for field in 0..3 {
        let mut f = Fixture::new();
        match field {
            0 => f.demands[0].binding.mission.id = MissionId(0),
            1 => f.demands[0].binding.mission.revision = 0,
            _ => f.demands[0].binding.requester = ControllerId(0),
        }
        f.bindings[0] = f.demands[0].binding.clone();
        let r = f.run();
        assert!(r.decisions[0].offers.is_empty());
        assert_eq!(r.decisions[0].reasons, vec![SupplyReason::InvalidInput]);
    }
    let mut f = Fixture::new();
    f.s.profiles.get_mut("rocket").unwrap().health = f32::NAN;
    assert_eq!(f.run().error, Some(SupplyReason::InvalidInput));
}
