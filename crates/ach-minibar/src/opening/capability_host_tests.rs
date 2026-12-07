//! Real host/ledger/advisor/bridge types with legal snapshots. No World.
use super::*;
#[path = "capability_allowance_host_tests.rs"]
mod capability_allowance_host_tests;

fn fixture() -> (OpeningHost, ActorSnapshot) {
    fixture_config(|_| {}, |_| {})
}

#[test]
fn released_surplus_becomes_free_reserve_only_after_confirmed_zero_shortfall() {
    check_surplus_reserve_handoff(false);
}

#[test]
fn surplus_release_wakes_operations_before_allocation_and_keeps_regular_cadence() {
    check_surplus_reserve_handoff(true);
}

fn check_surplus_reserve_handoff(poll_on_surplus: bool) {
    let (mut h, mut s) = fixture();
    h.capability_supply = h.capability_supply.take().map(|r| {
        r.with_observed_delivery(true)
            .with_surplus_reuse(true)
            .with_surplus_operations_poll(poll_on_surplus)
    });
    let operations = h.operations.as_mut().unwrap();
    operations
        .set_learned_policy(ach_core::operations_policy::identity_model().unwrap())
        .unwrap();
    operations.update(&mut h.team, &s).unwrap();
    let index = one(&mut h, &s);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    hold(&mut h, &s, index);
    let work = h
        .capability_supply
        .as_mut()
        .unwrap()
        .work
        .get_mut(&index)
        .unwrap();
    work.row.sequence = Some(789);
    work.row.state = CapabilityWorkState::EmittedUnresolved;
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
    let unit = UnitId(199);
    let project = ach_core::opening::ConstructionId(900);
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
        E::Completed {
            project,
            frame: unit,
        },
    ] {
        h.bridge.record(row.job, s.tick, event).unwrap();
    }
    let station = h.team.opening_assembly_region(row.platoon).unwrap().center;
    let add = |s: &mut ActorSnapshot, id, definition: &str| {
        let profile = &s.profiles[definition];
        s.units.push(OwnUnit {
            id,
            definition: definition.into(),
            position: station,
            health: profile.health,
            max_health: profile.health,
            active: true,
            role: UnitRole::Combat,
            range: profile.range,
            speed: profile.speed,
        });
    };
    add(&mut s, unit, &row.offer.key.definition);
    let support = [UnitId(200), UnitId(201)];
    for id in support {
        add(&mut s, id, "armpw");
    }
    s.tick = Tick(2);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    let reserve = |h: &OpeningHost, s: &ActorSnapshot| {
        h.operations
            .as_ref()
            .unwrap()
            .project_candidates(&h.team, s)
            .unwrap()
            .ranking_input
            .available_force_value
    };
    let with_support = reserve(&h, &s);
    assert!(with_support > 0.);
    for id in support {
        h.team.transfer_reserve(id, row.platoon, s.tick).unwrap();
    }
    s.tick = Tick(3);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let feedback = AdapterFeedback {
        commands: step
            .commands
            .iter()
            .filter(|p| support.contains(&p.command.unit()))
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(4);
    let step = h.team.step(&s, &feedback).unwrap();
    h.observe_purchased_delivery(&s, &feedback, &step.decision, &step.commands)
        .unwrap();
    assert_eq!(reserve(&h, &s), 0., "live request still owns the paid unit");
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let views = h.capability_views(&s).unwrap();
    let view = views
        .iter()
        .find(|v| v.mission == row.binding.mission)
        .unwrap();
    assert_eq!(view.ready_shortfall, Some(0.));
    let auth = h.ledger.authorization(AuthorizationId(1)).unwrap().clone();
    h.capability_supply
        .as_mut()
        .unwrap()
        .sync_requests(0, s.tick, &auth, &views);

    for u in s.units.iter_mut().filter(|u| support.contains(&u.id)) {
        u.health = u.max_health * 0.25;
    }
    s.tick = Tick(5);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    assert_eq!(
        reserve(&h, &s),
        0.,
        "a stale zero shortfall cannot release the unit"
    );

    for u in s.units.iter_mut().filter(|u| support.contains(&u.id)) {
        u.health = u.max_health;
    }
    s.tick = Tick(6);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    assert!(
        reserve(&h, &s) > 0.,
        "closed, satisfied defense should release its paid reserve"
    );
    assert_eq!(
        h.operations.as_ref().unwrap().learned_poll_due(s.tick),
        poll_on_surplus
    );
    h.refresh_operations_policy_supply(&s);
    let operations = h.operations.as_mut().unwrap();
    let events = operations.update(&mut h.team, &s).unwrap();
    let polls: Vec<_> = events
        .iter()
        .filter(|event| event.event == "opening_learned_operations")
        .collect();
    assert_eq!(polls.len(), usize::from(poll_on_surplus));
    if let Some(event) = polls.first() {
        let poll: ach_core::operations_policy::OperationsPolicyDecision =
            serde_json::from_str(&event.detail).unwrap();
        assert_eq!(poll.tick, s.tick);
        let feature = ach_core::operations_policy::INPUT_NAMES
            .iter()
            .position(|&name| name == "available_force_scale")
            .unwrap();
        assert!(poll.inputs[feature] > 0.);
        assert_eq!(poll.action, poll.teacher_action);
    }
    assert!(!operations.learned_poll_due(s.tick));
    assert!(!operations.learned_poll_due(Tick(30)));
    assert!(operations.learned_poll_due(Tick(31)));
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::SurplusReserve
    );
    assert_eq!(
        h.capability_supply
            .as_ref()
            .unwrap()
            .pending_value(row.platoon),
        0.
    );
    let delivery = h
        .capability_supply
        .as_ref()
        .unwrap()
        .report()
        .observed_delivery
        .unwrap();
    assert_eq!(delivery.surplus_reserve.len(), 1);
    assert_eq!(delivery.surplus_reserve[0].unit, unit);
    assert!(
        delivery
            .deliveries
            .iter()
            .filter(|fact| fact.job == row.job)
            .all(|fact| !fact.ready_for_request)
    );

    for u in s.units.iter_mut().filter(|u| support.contains(&u.id)) {
        u.health = u.max_health * 0.25;
    }
    s.tick = Tick(7);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    h.operations
        .as_mut()
        .unwrap()
        .update(&mut h.team, &s)
        .unwrap();
    let views = h.capability_views(&s).unwrap();
    h.capability_supply
        .as_mut()
        .unwrap()
        .sync_requests(0, s.tick, &auth, &views);
    s.tick = Tick(8);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    assert!(
        reserve(&h, &s) > 0.,
        "a renewed request cannot reclaim past surplus"
    );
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

fn doctrine_fixture(action: usize) -> (OpeningHost, ActorSnapshot) {
    use ach_core::strategic_opening::{StrategicInput, StrategicOpeningConfig, CategoryAmounts};
    use ach_core::strategy_policy::StrategyActorObservationsV2;
    use ach_core::strategy_policy_v3::StrategyActorObservationsV3;
    let (mut host, mut snapshot) = fixture();
    snapshot.profiles.get_mut("armlab").unwrap().build_options = vec!["armpw".into(), "armrock".into(), "armwar".into()];
    for name in ["armrock", "armwar"] {
        host.capability_supply.as_mut().unwrap().products.push(supply::ProductRequirements {
            definition: name.into(), capabilities: Some(vec![supply::Capability::GroundCombat]),
            capability_ranges: vec![(supply::Capability::GroundCombat, snapshot.profiles[name].range)],
            required_active_definitions: Some(vec![]),
        });
    }
    let mut model = ach_core::strategy_policy_v3::identity_model().unwrap();
    model.parameters[action * (ach_core::strategy_policy_v3::INPUT_NAMES.len() + 1)] = 64.;
    let mut parent = super::super::strategic_runner::OpeningStrategicRuntime::new(StrategicOpeningConfig {
        doctrine_actuation: true, posture_policy: Some(model), ..Default::default()
    }).unwrap();
    parent.controller.set_actor_observations_v3(snapshot.tick, StrategyActorObservationsV3 {
        v2: StrategyActorObservationsV2 { net_metal_flow: 1., friendly_economy_count: 1,
            friendly_combat_value: 0., visible_hostile_combat_count: 1, visible_hostile_economy_count: 0,
            first_contact_tick: Some(snapshot.tick), recent_casualty_metal: 0. },
        turrets: 1, mobile_combat: 0, commander_seen: false,
    }).unwrap();
    let used = host.ledger.used(AuthorizationId(1));
    parent.controller.decide(StrategicInput {
        tick: snapshot.tick, horizon: host.limit, stocks: snapshot.resources, net_energy_flow: 10.,
        lifetime_limit: host.ledger_limit, lifetime_used: used, baseline_charge: Some(used),
        category_charges: Some(CategoryAmounts::default()), bootstrap_ready: true, bootstrap_economy: None,
        defense_shortfall: Some(0.), raid_shortfall: Some(0.), visible_opportunity: true,
        urgent_defense: false, anonymous_contacts: 0,
    }).unwrap();
    assert_eq!(parent.controller.active_doctrine(), Some(action));
    parent.bootstrap_ready = true;
    host.macro_planner = Some(parent);
    (host, snapshot)
}

#[test]
fn active_siege_doctrine_selects_a_real_rocket_factory_offer() {
    let (mut host, snapshot) = doctrine_fixture(3);
    let index = one(&mut host, &snapshot);
    assert_eq!(host.plans[index].definition, "armrock");
}

#[test]
fn five_doctrines_produce_distinct_operations_factory_and_quartermaster_traces() {
    let mut traces = BTreeSet::new();
    for action in 0..5 {
        let (mut host, snapshot) = doctrine_fixture(action);
        let parent = host.macro_planner.as_ref().unwrap();
        let intent = parent.controller.intent().unwrap();
        let priorities = (intent.defense_priority, intent.raid_priority);
        let index = one(&mut host, &snapshot);
        let product = host.plans[index].definition.clone();
        if action == 2 { assert_eq!(product, "armpw"); }
        if action == 3 { assert_eq!(product, "armrock"); }
        if action == 1 { assert!(product == "armwar" || product == "armpw"); }
        let offers: Vec<_> = ["armllt", "armmex", "armsolar"].into_iter().map(|definition|
            crate::opening::EconomicConstructionOffer {
                builder: UnitId(1), definition: definition.into(), kind: OpeningStepKind::Build,
                position: Point2::new(800., 800.), facing: BuildFacing::South,
                source_cost: ResourceAmount::new(50., 200.), urgency: 1, expected_return: 1.,
                travel_seconds: 1., reason: "test".into(), node_binding: None,
                site: crate::opening::ConstructionSiteAssessment {
                    status: crate::opening::ConstructionSiteStatus::HomeClear,
                    route: vec![Point2::new(800., 800.)], travel_seconds: 1., escort_value: 0.,
                },
            }).collect();
        let forecast = crate::opening::EconomicForecast {
            stocks: snapshot.resources, capacity: ResourceAmount::new(10000., 10000.),
            income: ResourceAmount::new(2., 50.), upkeep: ResourceAmount::default(),
            committed: ResourceAmount::default(), remaining_authorization: host.ledger_limit,
            expected_wind: 0., wind_allowed: false,
        };
        let choice = host.choose_investment_offer(&snapshot, &forecast, &offers, &BTreeSet::new()).unwrap().unwrap();
        let construction = offers[choice].definition.clone();
        assert_eq!(construction, ["armmex", "armllt", "armmex", "armmex", "armsolar"][action]);
        traces.insert((priorities, product, construction));
    }
    assert_eq!(traces.len(), 5);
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
fn schema2_pending_work_tracks_live_request_before_release() {
    let (mut host, snapshot) = fixture();
    host.capability_supply = host.capability_supply.take().map(|r| r.with_observed_delivery(true).with_multiwave_delivery(true));
    let index = one(&mut host, &snapshot);
    let runtime = host.capability_supply.as_mut().unwrap();
    let row = runtime.work[&index].row.clone();
    assert!(runtime.pending_value(row.platoon) > 0.);
    let request = runtime.requests.get_mut(&(row.platoon, row.binding.mission)).unwrap();
    request.demand.binding.revision += 1;
    assert!(runtime.pending_value(row.platoon) > 0.);
    runtime.requests.get_mut(&(row.platoon, row.binding.mission)).unwrap().demand.canceled = true;
    assert_eq!(runtime.pending_value(row.platoon), 0.);
    let request = runtime.requests.get_mut(&(row.platoon, row.binding.mission)).unwrap();
    request.demand.canceled = false;
    request.demand.unmet_source_value = 0.;
    assert_eq!(runtime.pending_value(row.platoon), 0.);
}

#[test]
fn schema2_new_admission_uses_changed_strategy_preference() {
    let (mut host, mut snapshot) = fixture();
    host.income = ResourceAmount::new(1000., 1000.);
    host.capability_supply = host.capability_supply.take().map(|r| r.with_observed_delivery(true).with_multiwave_delivery(true));
    snapshot.contacts.push(Contact {
        id: UnitId(250), position: snapshot.own(UnitId(1)).unwrap().position,
        identity: Some("armlab".into()), health_fraction: Some(1.),
        visibility: Visibility::LineOfSight, age_seconds: 0., position_error: 0.,
    });
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    let mut intent = host.macro_planner.as_ref().unwrap().controller.intent().unwrap().clone();
    intent.epoch += 1;
    intent.revision += 1;
    intent.defense_priority = 219;
    intent.raid_priority = 1;
    host.operations.as_mut().unwrap().set_strategic_intent(&mut host.team, &snapshot, &intent).unwrap();
    snapshot.units.iter_mut().find(|unit| unit.id == UnitId(2)).unwrap().active = false;
    let first = one(&mut host, &snapshot);
    let row = host.capability_supply.as_ref().unwrap().work[&first].row.clone();
    assert!(host.team.missions().iter().any(|(platoon, order, ..)| *platoon == row.platoon && order.kind == ach_core::MissionKind::Defend));
    hold(&mut host, &snapshot, first);
    host.bridge.register_production(ConstructionSubmission {
        job: row.job, builder: row.offer.key.producer, definition: row.offer.key.definition.clone(),
        deadline: row.offer.expires, proposal: ProposalId(789), sequence: 789, tick: snapshot.tick,
    }).unwrap();
    host.bridge.record(row.job, snapshot.tick, E::Accepted).unwrap();
    {
        let work = &mut host.capability_supply.as_mut().unwrap().work.get_mut(&first).unwrap().row;
        work.sequence = Some(789);
        work.state = CapabilityWorkState::NativeAccepted;
    }
    snapshot.tick = Tick(31);
    snapshot.units.iter_mut().find(|unit| unit.id == UnitId(2)).unwrap().active = true;
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    intent.epoch += 1;
    intent.revision += 1;
    intent.defense_priority = 1;
    intent.raid_priority = 219;
    host.operations.as_mut().unwrap().set_strategic_intent(&mut host.team, &snapshot, &intent).unwrap();
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    let next = host.append_capability_work(&snapshot).unwrap();
    assert!(!next.is_empty(), "new preference must admit another job: {:?}", host.capability_supply.as_ref().unwrap().report());
    let runtime = host.capability_supply.as_ref().unwrap();
    assert_eq!(runtime.work[&first].row.binding, row.binding);
    assert!(runtime.pending_value(row.platoon) > 0.);
    let later = &runtime.work[&next[0]].row;
    assert_ne!(later.binding.mission, row.binding.mission);
    assert!(host.team.missions().iter().any(|(platoon, order, ..)| *platoon == later.platoon && order.kind == ach_core::MissionKind::Raid));
    assert_eq!(later.binding, runtime.requests[&(later.platoon, later.binding.mission)].demand.binding);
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

#[test]
fn observed_delivery_keeps_purchased_force_pending_until_assembly() {
    observed_delivery_timeline(false, false, false);
}

#[test]
fn learned_operations_prioritizes_only_legal_new_raid_work() {
    use ach_core::operations_policy::{ACTION_DEFER, ACTION_RAID_PRIMARY, FEATURE_COUNT, zeroed_model};
    let mut exercised_override = false;
    for choice in [ACTION_DEFER, ACTION_RAID_PRIMARY] {
        let (mut host, mut snapshot) = fixture();
        let mut policy = zeroed_model(0).unwrap();
        policy.parameters[choice * (FEATURE_COUNT + 1)] = 20.;
        host.operations.as_mut().unwrap().set_learned_policy(policy).unwrap();
        snapshot.contacts.push(Contact {
            id: UnitId(250),
            position: snapshot.units[0].position,
            identity: Some("armmex".into()),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        host.refresh_operations_policy_supply(&snapshot);
        let rows = host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
        let row = rows.iter().find(|row| row.event == "opening_learned_operations").unwrap();
        let decision: ach_core::operations_policy::OperationsPolicyDecision = serde_json::from_str(&row.detail).unwrap();
        assert_eq!(decision.action, choice);
        let missions = host.team.missions();
        assert_eq!(missions.iter().filter(|(_, order, ..)| order.kind == MissionKind::Defend).count(), 2);
        let scopes = host.learned_supply_scope(&snapshot);
        if decision.action == decision.teacher_action {
            assert!(scopes.is_none());
            continue;
        }
        exercised_override = true;
        let scopes = scopes.unwrap();
        if choice == ACTION_RAID_PRIMARY {
            let raid = &missions.iter().find(|(_, order, ..)| order.kind == MissionKind::Raid).unwrap().1;
            assert_eq!(raid.target, Some(UnitId(250)));
            assert_eq!(scopes, BTreeSet::from([raid.key()]));
            snapshot.contacts[0].identity = None;
            assert!(host.learned_supply_scope(&snapshot).unwrap().is_empty());
        } else {
            assert!(scopes.is_empty());
            assert!(missions.iter().all(|(_, order, ..)| order.kind != MissionKind::Raid));
        }
    }
    assert!(exercised_override);
}

#[test]
fn operations_poll_reports_when_all_military_producers_are_unavailable() {
    let (mut host, mut snapshot) = fixture();
    let operations = host.operations.as_mut().unwrap();
    operations
        .set_learned_policy(ach_core::operations_policy::identity_model().unwrap())
        .unwrap();
    operations.configure_multiwave_probe(None).unwrap();
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();

    host.clearing_exits.extend([UnitId(1), UnitId(2)]);
    snapshot.tick = Tick(31);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();

    let polls = host.operations.as_ref().unwrap().multiwave_polls();
    assert_eq!(polls.len(), 2);
    assert_eq!(polls[0].producer_free, Some(true));
    assert_eq!(polls[1].producer_free, Some(false));
    assert_eq!(polls[0].budget_available, Some(true));
    assert_eq!(polls[1].budget_available, Some(true));
}

#[test]
fn factory_ready_wake_only_fires_on_a_new_ready_producer() {
    let mut wake = FactoryReadyWake::default();
    assert!(!wake.observe(BTreeSet::new()));
    assert!(wake.observe(BTreeSet::from([UnitId(1)])));
    assert!(!wake.observe(BTreeSet::from([UnitId(1)])));
    assert!(wake.observe(BTreeSet::from([UnitId(1), UnitId(2)])));
    assert!(!wake.observe(BTreeSet::new()));
    assert!(wake.observe(BTreeSet::from([UnitId(1)])));
    let mut bounded = FactoryReadyWake::default();
    for _ in 0..MAX_FACTORY_READY_POLLS {
        assert!(bounded.observe(BTreeSet::from([UnitId(1)])));
        assert!(!bounded.observe(BTreeSet::new()));
    }
    assert!(!bounded.observe(BTreeSet::from([UnitId(1)])));
    assert_eq!(bounded.omitted, 1);
}

#[test]
fn factory_ready_transition_wakes_operations_without_changing_identity() {
    let (mut host, mut snapshot) = fixture();
    host.capability_supply = host.capability_supply.take().map(|r| r.with_factory_ready_poll(true));
    let operations = host.operations.as_mut().unwrap();
    operations.set_learned_policy(ach_core::operations_policy::identity_model().unwrap()).unwrap();
    operations.configure_multiwave_probe(None).unwrap();
    host.clearing_exits.extend([UnitId(1), UnitId(2)]);
    host.wake_operations_for_factory_ready(&snapshot);
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    snapshot.tick = Tick(2);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.clearing_exits.remove(&UnitId(1));
    host.wake_operations_for_factory_ready(&snapshot);
    assert!(host.operations.as_ref().unwrap().learned_poll_due(snapshot.tick));
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    let polls = host.operations.as_ref().unwrap().multiwave_polls();
    assert_eq!(polls.len(), 2);
    assert_eq!(polls[1].producer_free, Some(true));
    assert!(polls.iter().all(|poll| poll.action == poll.baseline));
    snapshot.tick = Tick(3);
    host.wake_operations_for_factory_ready(&snapshot);
    assert!(!host.operations.as_ref().unwrap().learned_poll_due(snapshot.tick));
}

#[test]
fn factory_ready_wake_requires_a_fundable_combat_product() {
    let (mut host, mut snapshot) = fixture();
    host.capability_supply = host.capability_supply.take().map(|r| r.with_factory_ready_poll(true));
    let operations = host.operations.as_mut().unwrap();
    operations.set_learned_policy(ach_core::operations_policy::identity_model().unwrap()).unwrap();
    operations.configure_multiwave_probe(None).unwrap();
    host.clearing_exits.extend([UnitId(1), UnitId(2)]);
    host.wake_operations_for_factory_ready(&snapshot);
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    let cost = snapshot.profiles["armpw"].cost;
    snapshot.profiles.get_mut("armpw").unwrap().cost = ResourceAmount::new(1e9, 1e9);
    snapshot.tick = Tick(2);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.clearing_exits.remove(&UnitId(1));
    host.wake_operations_for_factory_ready(&snapshot);
    assert!(!host.operations.as_ref().unwrap().learned_poll_due(snapshot.tick));
    snapshot.profiles.get_mut("armpw").unwrap().cost = cost;
    snapshot.tick = Tick(3);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.wake_operations_for_factory_ready(&snapshot);
    assert!(host.operations.as_ref().unwrap().learned_poll_due(snapshot.tick));
    let report = host.capability_supply.as_ref().unwrap().report();
    assert_eq!(report.factory_ready_wakes, Some(1));
    assert_eq!(report.factory_ready_wakes_omitted, Some(0));
}

#[test]
fn factory_ready_override_redirects_only_new_uncommitted_work() {
    use ach_core::operations_policy::{ACTION_DEFEND_SECONDARY, FEATURE_COUNT, zeroed_model};
    let (mut host, mut snapshot) = fixture();
    host.income = ResourceAmount::new(1000., 1000.);
    host.capability_supply = host.capability_supply.take().map(|r| r.with_observed_delivery(true)
        .with_multiwave_delivery(true).with_factory_ready_poll(true));
    let mut third = snapshot.units.iter().find(|unit| unit.id == UnitId(2)).unwrap().clone();
    third.id = UnitId(3);
    third.position.x += 150.;
    snapshot.units.push(third);
    snapshot.tick = Tick(2);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    host.clearing_exits.extend([UnitId(2), UnitId(3)]);
    let first = one(&mut host, &snapshot);
    let original = host.capability_supply.as_ref().unwrap().work[&first].row.clone();
    hold(&mut host, &snapshot, first);
    let already_paid = host.ledger.used(AuthorizationId(1));
    host.bridge.register_production(ConstructionSubmission {
        job: original.job, builder: original.offer.key.producer, definition: original.offer.key.definition.clone(),
        deadline: original.offer.expires, proposal: ProposalId(789), sequence: 789, tick: snapshot.tick,
    }).unwrap();
    host.bridge.record(original.job, snapshot.tick, E::Accepted).unwrap();
    {
        let work = &mut host.capability_supply.as_mut().unwrap().work.get_mut(&first).unwrap().row;
        work.sequence = Some(789);
        work.state = CapabilityWorkState::NativeAccepted;
    }
    let mut policy = zeroed_model(0).unwrap();
    policy.parameters[ACTION_DEFEND_SECONDARY * (FEATURE_COUNT + 1)] = 20.;
    let operations = host.operations.as_mut().unwrap();
    operations.set_learned_policy(policy).unwrap();
    operations.configure_multiwave_probe(None).unwrap();
    snapshot.tick = Tick(31);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.wake_operations_for_factory_ready(&snapshot);
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    snapshot.tick = Tick(32);
    host.clearing_exits.remove(&UnitId(2));
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.wake_operations_for_factory_ready(&snapshot);
    assert!(host.operations.as_ref().unwrap().learned_poll_due(snapshot.tick));
    host.refresh_operations_policy_supply(&snapshot);
    host.operations.as_mut().unwrap().update(&mut host.team, &snapshot).unwrap();
    let poll = host.operations.as_ref().unwrap().multiwave_polls().last().unwrap();
    assert_eq!(poll.action, ACTION_DEFEND_SECONDARY, "factory wake poll: {poll:?}; projection: {:?}",
        host.operations.as_ref().unwrap().project_candidates(&host.team, &snapshot).unwrap().candidates);
    assert_ne!(poll.action, poll.baseline);
    let selected_scope = host.learned_supply_scope(&snapshot).unwrap();
    let next = host.append_capability_work(&snapshot).unwrap();
    assert!(!next.is_empty(), "factory-ready selection must admit new work");
    let runtime = host.capability_supply.as_ref().unwrap();
    assert_eq!(runtime.work[&first].row.binding, original.binding);
    assert_eq!(host.ledger.used(AuthorizationId(1)), already_paid);
    assert!(runtime.pending_value(original.platoon) > 0.);
    assert_ne!(runtime.work[&next[0]].row.platoon, original.platoon);
    assert!(selected_scope.contains(&runtime.work[&next[0]].row.binding.mission));
}

#[test]
fn operations_budget_telemetry_requires_a_complete_affordable_combat_product() {
    let (_, snapshot) = fixture();
    let cost = snapshot.profiles["armpw"].cost;
    let products = [cost];
    let enough = ResourceAmount::new(cost.metal + 1., cost.energy + 1.);
    let short_metal = ResourceAmount::new(cost.metal - 1., cost.energy + 1.);
    let short_energy = ResourceAmount::new(cost.metal + 1., cost.energy - 1.);
    assert!(multiwave_budget_available(Some(enough), Some(enough), &products));
    assert!(!multiwave_budget_available(Some(short_metal), Some(enough), &products));
    assert!(!multiwave_budget_available(Some(enough), Some(short_metal), &products));
    assert!(!multiwave_budget_available(Some(enough), Some(short_energy), &products));
    assert!(!multiwave_budget_available(None, Some(enough), &products));
    assert!(!multiwave_budget_available(Some(enough), Some(enough), &[]));
    assert!(!multiwave_budget_available(Some(enough), Some(enough), &[ResourceAmount::default()]));
    assert!(!multiwave_budget_available(Some(ResourceAmount::default()), Some(ResourceAmount::default()),
        &[ResourceAmount::default()]));
}

#[test]
fn revised_request_does_not_inherit_original_purchase() {
    observed_delivery_timeline(true, false, false);
}

#[test]
fn schema2_preference_revision_preserves_paid_delivery() {
    observed_delivery_timeline(true, true, false);
}

#[test]
fn schema2_shortened_live_deadline_keeps_timely_delivery_in_feedback() {
    observed_delivery_timeline(true, true, true);
}

fn observed_delivery_timeline(revise_before_arrival: bool, continuity: bool, shorten_deadline: bool) {
    let (mut h, mut s) = fixture();
    h.capability_supply = h
        .capability_supply
        .take()
        .map(|runtime| runtime.with_observed_delivery(true).with_multiwave_delivery(continuity)
            .with_factory_ready_poll(continuity));
    let target = UnitId(250);
    s.contacts.push(Contact {
        id: target,
        position: s.own(UnitId(1)).unwrap().position,
        identity: Some("armlab".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let events = h.operations.as_mut().unwrap().update(&mut h.team, &s).unwrap();
    h.capture_operations_source(&s, &events);
    if !revise_before_arrival || continuity {
        use ach_core::operations_policy::{ACTION_DEFEND_URGENT, FEATURE_COUNT, zeroed_model};
        let mut policy = zeroed_model(0).unwrap();
        policy.parameters[ACTION_DEFEND_URGENT * (FEATURE_COUNT + 1)] = 20.;
        h.operations.as_mut().unwrap().set_learned_policy(policy).unwrap();
        if continuity {
            h.operations.as_mut().unwrap().configure_multiwave_probe(None).unwrap();
            h.wake_operations_for_factory_ready(&s);
        }
        h.refresh_operations_policy_supply(&s);
        let events = h.operations.as_mut().unwrap().update(&mut h.team, &s).unwrap();
        h.capture_operations_source(&s, &events);
    }
    let index = one(&mut h, &s);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    hold(&mut h, &s, index);
    let tracked = &mut h
        .capability_supply
        .as_mut()
        .unwrap()
        .work
        .get_mut(&index)
        .unwrap()
        .row;
    tracked.sequence = Some(789);
    tracked.state = CapabilityWorkState::EmittedUnresolved;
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
    let p = &s.profiles[&row.offer.key.definition];
    let unit = UnitId(199);
    let project = ach_core::opening::ConstructionId(900);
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
        E::Completed {
            project,
            frame: unit,
        },
    ] {
        h.bridge.record(row.job, s.tick, event).unwrap();
    }
    s.units.push(OwnUnit {
        id: unit,
        definition: row.offer.key.definition.clone(),
        position: Point2::new(32., 32.),
        health: p.health,
        max_health: p.health,
        active: true,
        role: UnitRole::Combat,
        range: p.range,
        speed: p.speed,
    });
    s.tick = Tick(2);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let transfer = h.team.transfer_reserve(unit, row.platoon, s.tick).unwrap();
    s.tick = Tick(3);
    let mut resets = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    resets.decision.transfers.push(transfer);
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &resets.decision,
        &resets.commands,
    )
    .unwrap();
    let feedback = AdapterFeedback {
        commands: resets
            .commands
            .iter()
            .filter(|p| p.command.unit() == unit)
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    s.tick = Tick(4);
    let step = h.team.step(&s, &feedback).unwrap();
    h.observe_purchased_delivery(&s, &feedback, &step.decision, &step.commands)
        .unwrap();
    assert!(h.team.opening_member_ready(unit));
    assert_eq!(
        observe(&mut h, &s, index),
        CapabilityWorkState::AwaitingAssembly
    );
    assert_eq!(
        h.operations
            .as_ref()
            .unwrap()
            .ready_source_value(&h.team, &s, unit),
        Some(0.)
    );
    let binding = |h: &OpeningHost| {
        h.capability_supply.as_ref().unwrap().requests[&(row.platoon, row.binding.mission)]
            .demand
            .binding
            .clone()
    };
    if continuity {
        h.wake_operations_for_factory_ready(&s);
        h.refresh_operations_policy_supply(&s);
    }
    h.operations.as_mut().unwrap().update(&mut h.team, &s).unwrap();
    let mut views = h.capability_views(&s).unwrap();
    if revise_before_arrival {
        views
            .iter_mut()
            .find(|view| view.mission == row.binding.mission)
            .unwrap()
            .priority ^= 1;
    }
    let auth = h.ledger.authorization(AuthorizationId(1)).unwrap().clone();
    h.capability_supply
        .as_mut()
        .unwrap()
        .sync_requests(0, s.tick, &auth, &views);
    if shorten_deadline {
        h.capability_supply.as_mut().unwrap().requests.get_mut(&(row.platoon, row.binding.mission)).unwrap().demand.binding.expires = Tick(50);
    }
    assert_eq!(
        binding(&h).revision,
        row.binding.revision + u32::from(revise_before_arrival)
    );
    if continuity {
        let runtime = h.capability_supply.as_ref().unwrap();
        assert!(runtime.pending_value(row.platoon) > 0.);
        assert_eq!(runtime.work[&index].row.binding, row.binding);
    }
    s.tick = Tick(5);
    let assembly = h.team.opening_assembly_region(row.platoon).unwrap().center;
    s.units.iter_mut().find(|u| u.id == unit).unwrap().position = assembly;
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    let work = observe(&mut h, &s, index);
    if revise_before_arrival && !continuity {
        assert_eq!(work, CapabilityWorkState::AwaitingAssembly);
        assert_eq!(
            h.operations
                .as_ref()
                .unwrap()
                .ready_source_value(&h.team, &s, unit),
            Some(0.)
        );
        let capture = h
            .capability_supply
            .as_ref()
            .unwrap()
            .report()
            .observed_delivery
            .unwrap();
        assert!(capture.deliveries.iter().any(|fact| fact.binding == row.binding
            && fact.disposition == crate::opening::capability_delivery_facts::CapabilityDeliveryDisposition::HistoricalBinding));
        return;
    }
    assert_eq!(work, CapabilityWorkState::ReadyForRequest);
    assert!(
        h.operations
            .as_ref()
            .unwrap()
            .ready_source_value(&h.team, &s, unit)
            .unwrap()
            > 0.
    );
    let captured = h
        .capability_supply
        .as_ref()
        .unwrap()
        .report()
        .observed_delivery
        .unwrap();
    assert!(
        captured
            .deliveries
            .iter()
            .any(|value| value.ready_for_request && value.binding == row.binding)
    );
    assert!(captured.feedback.iter().any(|entry| {
        entry.platoon == row.platoon
            && entry.decision.delivery.as_ref().is_some_and(|fact| {
                fact.outcome == crate::opening::operations_feedback::DeliveryOutcome::Arrived
            })
    }));
    s.tick = Tick(6);
    h.delivery_native_effects = vec![super::super::super::capability_delivery_facts::DeliveryNativeEffect {
        event_sequence: 800,
        tick: s.tick,
        source: unit,
        target,
        kind: super::super::super::capability_delivery_facts::DeliveryEffectKind::Launch,
    }];
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(&s, &AdapterFeedback::default(), &step.decision, &step.commands).unwrap();
    s.tick = Tick(30);
    let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.observe_purchased_delivery(&s, &AdapterFeedback::default(), &step.decision, &step.commands).unwrap();
    if continuity {
        h.capability_supply.as_mut().unwrap().requests.get_mut(&(row.platoon, row.binding.mission)).unwrap().demand.canceled = true;
        s.tick = Tick(31);
        let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
        h.observe_purchased_delivery(&s, &AdapterFeedback::default(), &step.decision, &step.commands).unwrap();
        let fact = &h.capability_supply.as_ref().unwrap().observed_delivery.as_ref().unwrap().latest[&row.job];
        assert_eq!(fact.disposition, crate::opening::capability_delivery_facts::CapabilityDeliveryDisposition::HistoricalBinding);
        assert!(!fact.ready_for_request);
    }
    if continuity && std::env::var_os("ACH_OPERATIONS_FULL_SYNTHETIC_TRACE").is_some() {
        for tick in 32..=18000 {
            s.tick = Tick(tick);
            let step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
            h.observe_purchased_delivery(&s, &AdapterFeedback::default(), &step.decision, &step.commands).unwrap();
        }
    }
    let trace = h.capability_supply.as_ref().unwrap().report().observed_delivery.unwrap().source_trace.unwrap();
    assert!(!trace.overflow);
    for kind in ["candidate", "mission", "policy", "request", "admission", "payment", "production", "release", "join", "arrival", "effect", "report", "decision"] {
        assert!(trace.events.iter().any(|event| event.kind == kind), "missing {kind}");
    }
    assert!(trace.events.iter().any(|event| event.kind == "mission" && event.fact["order"]["kind"] == "raid"));
    if continuity {
        assert!(h.capability_supply.as_ref().unwrap().report().factory_ready_wakes.unwrap() > 0);
        assert_eq!(trace.events.iter().filter(|event| event.kind == "arrival" && event.fact["job"] == row.job.0).count(), 1);
    }
    if let Some(path) = std::env::var_os("ACH_OPERATIONS_SOURCE_TRACE") {
        std::fs::write(path, serde_json::to_vec_pretty(&trace).unwrap()).unwrap();
    }
}

#[test]
fn construction_escort_reports_stay_out_of_paid_delivery_source_trace() {
    use crate::opening::{ConstructionSecurityConfig, ProtectedSiteRequest};

    let (mut h, mut s) = fixture();
    h.capability_supply = h
        .capability_supply
        .take()
        .map(|runtime| runtime.with_observed_delivery(true));
    let builder = UnitId(170);
    let frame = UnitId(171);
    let position = Point2::new(s.map_size.x * 0.5, s.map_size.z * 0.5);
    for (id, name, role, active) in [
        (builder, "armcom", UnitRole::Builder, true),
        (frame, "armmex", UnitRole::Structure, false),
    ] {
        let p = &s.profiles[name];
        s.units.push(OwnUnit {
            id,
            definition: name.into(),
            position,
            health: p.health,
            max_health: p.health,
            active,
            role,
            range: p.range,
            speed: p.speed,
        });
    }
    s.tick = Tick(2);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let operations = h.operations.as_mut().unwrap();
    operations
        .update_construction_security(
            &mut h.team,
            &s,
            &[ProtectedSiteRequest {
                job: JobId(123),
                builder,
                definition: "armmex".into(),
                position,
                frame: Some(frame),
                finished: false,
                completed: false,
            }],
            &ConstructionSecurityConfig::default(),
        )
        .unwrap();
    let (guard, order, _, _) = h
        .team
        .missions()
        .into_iter()
        .find(|(id, ..)| operations.is_construction_guard(*id))
        .expect("a live construction escort");
    assert_eq!(order.kind, MissionKind::Defend);

    s.tick = Tick(3);
    let mut step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let guard_decision = step
        .decision
        .platoons
        .iter_mut()
        .find(|p| p.platoon == guard)
        .unwrap();
    guard_decision.decision.reports = vec![MissionReport {
        mission: order.key(),
        status: MissionStatus::Active,
        kind: ReportKind::Status,
        feasibility: Feasibility::Feasible,
        basis: Basis::Rule,
        progress: 0.,
        blocker: None,
        recommended: None,
        terminal_reason: None,
    }];
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    let report = h
        .capability_supply
        .as_ref()
        .unwrap()
        .report()
        .observed_delivery
        .unwrap();
    assert!(report.feedback.iter().any(|event| event.platoon == guard));
    assert!(
        report
            .source_trace
            .unwrap()
            .events
            .iter()
            .all(|event| event.fact["platoon"] != guard.0)
    );
}

#[test]
fn scoped_protection_blocker_defers_new_supply_and_preserves_mission() {
    let (mut h, mut s) = fixture();
    h.capability_supply = h
        .capability_supply
        .take()
        .map(|runtime| runtime.with_observed_delivery(true));
    let index = one(&mut h, &s);
    let row = h.capability_supply.as_ref().unwrap().work[&index]
        .row
        .clone();
    s.tick = Tick(2);
    let mut step = h.team.step(&s, &AdapterFeedback::default()).unwrap();
    let platoon = step
        .decision
        .platoons
        .iter_mut()
        .find(|p| p.platoon == row.platoon)
        .unwrap();
    platoon.decision.reports = vec![MissionReport {
        mission: row.binding.mission,
        status: MissionStatus::Active,
        kind: ReportKind::Refusal,
        feasibility: Feasibility::Infeasible,
        basis: Basis::Rule,
        progress: 0.,
        blocker: Some(Blocker::NoRoute),
        recommended: None,
        terminal_reason: None,
    }];
    h.observe_purchased_delivery(
        &s,
        &AdapterFeedback::default(),
        &step.decision,
        &step.commands,
    )
    .unwrap();
    let runtime = h.capability_supply.as_ref().unwrap();
    assert!(!runtime.request_allowed(row.binding.mission));
    assert!(!h.capability_identity(&s, index, row.offer.key.producer));
    assert!(
        h.team
            .missions()
            .iter()
            .any(|(id, order, status, _)| *id == row.platoon
                && order.key() == row.binding.mission
                && !status.terminal())
    );
    assert!(
        runtime
            .report()
            .observed_delivery
            .unwrap()
            .feedback
            .iter()
            .any(|event| event.defers_new_admission
                && event.decision.current.mission == row.binding.mission)
    );
}

#[path = "whole_job_capability_host_tests.rs"]
mod whole_job_capability_host_tests;
