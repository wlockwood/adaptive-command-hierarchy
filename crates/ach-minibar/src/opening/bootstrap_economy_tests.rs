// Actual Host and bridge facts; no World, optimizer or qualification call.
fn bootstrap_economic_host(enabled: bool, activated: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = host(true);
    h.macro_planner = Some(
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
            bootstrap_economy: enabled,
            ..Default::default()
        })
        .unwrap(),
    );
    let build = h.plans[0].clone();
    let mut product = build.clone();
    product.kind = OpeningStepKind::Produce;
    product.definition = "armpw".into();
    product.producer_definition = Some("armlab".into());
    product.after = Some(vec![0]);
    h.plans = vec![build.clone(), product];
    h.initial_plan_len = 2;
    let cost = s.profiles[&build.definition].cost;
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(1),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            Tick(0),
        )
        .unwrap();
    h.ledger.commit(ReservationId(1), Tick(0)).unwrap();
    h.reservations.insert(JobId(1), ReservationId(1));
    h.submitted.insert(0);
    h.bridge
        .register(ConstructionSubmission {
            job: JobId(1),
            builder: UnitId(1),
            definition: build.definition.clone(),
            deadline: h.limit,
            proposal: ProposalId(1),
            sequence: 1,
            tick: Tick(0),
        })
        .unwrap();
    for (tick, kind) in [
        (1, E::Accepted),
        (
            2,
            E::Ordered {
                project: ach_core::opening::ConstructionId(1),
            },
        ),
        (
            3,
            E::Placed {
                project: ach_core::opening::ConstructionId(1),
                frame: UnitId(2),
            },
        ),
        (
            4,
            E::Progress {
                project: ach_core::opening::ConstructionId(1),
                progress: 1.,
                spent: cost,
            },
        ),
        (
            5,
            E::Completed {
                project: ach_core::opening::ConstructionId(1),
                frame: UnitId(2),
            },
        ),
    ] {
        h.bridge.record(JobId(1), Tick(tick), kind).unwrap();
    }
    if activated {
        h.bridge
            .record(JobId(1), Tick(6), E::Activated { frame: UnitId(2) })
            .unwrap();
    }
    let profile = &s.profiles[&build.definition];
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: build.definition,
        position: build.position,
        health: profile.health,
        max_health: profile.health,
        active: activated,
        role: UnitRole::Structure,
        range: profile.range,
        speed: 0.,
    });
    s.tick = Tick(90);
    s.resources = ResourceAmount::new(1000., 1000.);
    s.known_terrain = Some(crate::terrain_knowledge::from_compiled_map(&h.siting.map).unwrap());
    s.own_movement_classes.insert(
        UnitId(1),
        h.siting
            .catalog
            .get_by_name("armcom")
            .unwrap()
            .1
            .strategic
            .movement_class
            .clone()
            .unwrap(),
    );
    h.income = ResourceAmount::new(2., 100.);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    (h, s)
}

#[test]
fn bootstrap_economy_host_prices_unsubmitted_mandatory_production() {
    let (h, s) = bootstrap_economic_host(true, true);
    let proof = h.bootstrap_economy_proof(&s).unwrap();
    assert!(proof.construction_ready);
    assert_eq!(proof.unreserved_cost, s.profiles["armpw"].cost);
    assert!(!s.units.iter().any(|u| u.definition == "armck"));
}

#[test]
fn bootstrap_economy_host_requires_activation_and_exact_live_build_frame() {
    let (h, s) = bootstrap_economic_host(true, false);
    assert!(!h.bootstrap_economy_proof(&s).unwrap().construction_ready);
    for case in ["inactive", "wrong_definition", "missing", "dead"] {
        let (h, mut s) = bootstrap_economic_host(true, true);
        match case {
            "inactive" => s.units[1].active = false,
            "wrong_definition" => s.units[1].definition = "armsolar".into(),
            "missing" => {
                s.units.pop();
            }
            _ => s.units[1].health = 0.,
        }
        assert!(
            !h.bootstrap_economy_proof(&s).unwrap().construction_ready,
            "{case}"
        );
    }
}

#[test]
fn bootstrap_economy_host_does_not_invent_missing_source_or_submission_facts() {
    for case in ["profile", "submission", "side", "underpriced"] {
        let (mut h, mut s) = bootstrap_economic_host(true, true);
        if case == "profile" {
            s.profiles.remove("armpw");
        } else if case == "submission" {
            h.submitted.insert(1);
        } else if case == "side" {
            s.side = 1;
        } else {
            h.ledger = BudgetLedger::default();
            h.ledger
                .grant(Authorization {
                    id: AuthorizationId(1),
                    limit: h.ledger_limit,
                    expires: h.limit,
                })
                .unwrap();
            h.ledger
                .reserve(
                    ReservationRequest {
                        id: ReservationId(1),
                        authorization: AuthorizationId(1),
                        owner: ControllerId(3),
                        amount: s.profiles["armmex"].cost.scale(0.5),
                    },
                    Tick(0),
                )
                .unwrap();
        }
        assert!(h.bootstrap_economy_proof(&s).is_none(), "{case}");
    }
}

#[test]
fn bootstrap_economy_actual_host_can_offer_commander_work_before_constructor() {
    for enabled in [false, true] {
        let (mut h, s) = bootstrap_economic_host(enabled, true);
        h.refresh_strategic(&s).unwrap();
        assert!(!h.macro_planner.as_ref().unwrap().bootstrap_ready);
        assert!(h.capability_military_remaining(s.tick).is_none());
        h.append_economic_work(&s, true).unwrap();
        assert_eq!(h.economic_steps.len(), usize::from(enabled));
        if enabled {
            let offer = h.economic_steps.values().next().unwrap();
            assert_eq!(offer.builder, UnitId(1));
            assert_eq!(offer.definition, "armmex");
            assert!(
                h.macro_planner
                    .as_ref()
                    .unwrap()
                    .report()
                    .bootstrap_economy
                    .is_some()
            );
        }
    }
}

#[test]
fn bootstrap_economy_host_never_skips_a_failed_mandatory_product() {
    let (mut h, s) = bootstrap_economic_host(true, true);
    h.submitted.insert(1);
    let cost = s.profiles["armpw"].cost;
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(2),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            Tick(0),
        )
        .unwrap();
    h.reservations.insert(JobId(2), ReservationId(2));
    h.bridge
        .register(ConstructionSubmission {
            job: JobId(2),
            builder: UnitId(3),
            definition: "armpw".into(),
            deadline: h.limit,
            proposal: ProposalId(2),
            sequence: 2,
            tick: Tick(0),
        })
        .unwrap();
    h.bridge.record(JobId(2), Tick(1), E::Rejected).unwrap();
    assert!(!h.bootstrap_economy_proof(&s).unwrap().construction_ready);
    h.refresh_strategic(&s).unwrap();
    h.append_economic_work(&s, true).unwrap();
    assert!(h.economic_steps.is_empty());
}

#[test]
fn bootstrap_economy_keeps_verified_production_complete_after_combat_loss() {
    use ach_core::opening::ConstructionId;
    let (mut host, mut snapshot) = bootstrap_economic_host(true, true);
    let job = JobId(2);
    let reservation = ReservationId(job.0);
    let cost = snapshot.profiles["armpw"].cost;
    host.ledger.reserve(ReservationRequest {
        id: reservation,
        authorization: AuthorizationId(1),
        owner: ControllerId(3),
        amount: cost,
    }, Tick(0)).unwrap();
    host.ledger.commit(reservation, Tick(0)).unwrap();
    host.ledger.record_spend(reservation, cost).unwrap();
    host.reservations.insert(job, reservation);
    host.submitted.insert(1);
    let factory = UnitId(3);
    let product = UnitId(4);
    host.bridge.register_production(ConstructionSubmission {
        job,
        builder: factory,
        definition: "armpw".into(),
        deadline: host.limit,
        proposal: ProposalId(2),
        sequence: 2,
        tick: Tick(0),
    }).unwrap();
    let project = ConstructionId(2);
    for (tick, event) in [
        (1, E::Accepted),
        (2, E::Ordered { project }),
        (3, E::Placed { project, frame: product }),
        (4, E::Progress { project, progress: 1., spent: cost }),
    ] {
        host.bridge.record(job, Tick(tick), event).unwrap();
    }
    host.bridge.ingest(Tick(5), &[minibar::WorldEvent::FactoryReleased {
        factory: minibar::EntityId::from_raw(factory.0),
        entity: minibar::EntityId::from_raw(product.0),
    }]).unwrap();
    host.bridge.record(job, Tick(6), E::Activated { frame: product }).unwrap();
    host.refresh_strategic(&snapshot).unwrap();
    assert!(host.bootstrap_commander_economy_ready());
    host.bridge.record(job, Tick(91), E::Lost { project: Some(project), spent: cost }).unwrap();
    snapshot.tick = Tick(91);
    host.team.step(&snapshot, &AdapterFeedback::default()).unwrap();
    host.refresh_strategic(&snapshot).unwrap();
    assert!(host.bootstrap_commander_economy_ready());
    assert_eq!(host.ledger.reservation_charge(reservation), Some(cost));
}

#[test]
fn bootstrap_economy_pending_price_increase_blocks_between_decision_ticks() {
    let (mut h, mut s) = bootstrap_economic_host(true, true);
    h.refresh_strategic(&s).unwrap();
    let mut step = h.plans[0].clone();
    step.definition = "armsolar".into();
    assert!(
        h.strategic_job_allowed(&s, h.initial_plan_len, &step)
            .unwrap()
    );
    s.tick = Tick(91);
    s.profiles.get_mut("armpw").unwrap().cost =
        s.profiles["armpw"].cost.plus(ResourceAmount::new(1., 1.));
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert!(
        !h.strategic_job_allowed(&s, h.initial_plan_len, &step)
            .unwrap()
    );
    let last = h
        .macro_planner
        .as_ref()
        .unwrap()
        .controller
        .records()
        .last()
        .unwrap();
    assert_eq!(last.tick, Tick(91));
    assert_eq!(last.reason, macro_core::StrategicReason::UnknownAccounting);
}

#[test]
fn bootstrap_economy_pending_to_ledger_transfer_does_not_rewake_the_parent() {
    let (mut h, mut s) = bootstrap_economic_host(true, true);
    h.refresh_strategic(&s).unwrap();
    let records = h.macro_planner.as_ref().unwrap().controller.records().len();
    let cost = s.profiles["armpw"].cost;
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(2),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            Tick(90),
        )
        .unwrap();
    h.ledger.commit(ReservationId(2), Tick(90)).unwrap();
    h.reservations.insert(JobId(2), ReservationId(2));
    h.submitted.insert(1);
    h.bridge
        .register(ConstructionSubmission {
            job: JobId(2),
            builder: UnitId(3),
            definition: "armpw".into(),
            deadline: h.limit,
            proposal: ProposalId(2),
            sequence: 2,
            tick: Tick(90),
        })
        .unwrap();
    let factory = &s.profiles["armlab"];
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: "armlab".into(),
        position: h.home,
        health: factory.health,
        max_health: factory.health,
        active: true,
        role: UnitRole::Factory,
        range: 0.,
        speed: 0.,
    });
    s.tick = Tick(91);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.records().len(),
        records
    );
    let mut step = h.plans[0].clone();
    step.definition = "armsolar".into();
    assert!(
        h.strategic_job_allowed(&s, h.initial_plan_len, &step)
            .unwrap()
    );
}
