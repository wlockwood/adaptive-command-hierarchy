// Real Host/ledger/bridge partition transfer. No World or new posture.
fn partition_transfer_host() -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = bootstrap_economic_host(true, true);
    h.macro_planner = Some(
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
            bootstrap_economy: true,
            whole_job_allocation: true,
            feasible_supply: true,
            ..Default::default()
        })
        .unwrap(),
    );
    h.capability_supply = Some(capability_runner::CapabilitySupplyRuntime::new(
        crate::opening::source_capability_products(&h.siting.catalog),
        1,
    ));
    let factory = &s.profiles["armlab"];
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: "armlab".into(),
        position: Point2::new(h.home.x + 600., h.home.z + 160.),
        health: factory.health,
        max_health: factory.health,
        active: true,
        role: UnitRole::Factory,
        range: factory.range,
        speed: 0.,
    });
    s.tick = Tick(91);
    s.resources.energy = 1206.5;
    h.income.energy = 115.8;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    (h, s)
}
fn commit_original_mandatory_pawn(h: &mut OpeningHost, s: &ActorSnapshot) {
    assert_eq!(h.plans[1].kind, OpeningStepKind::Produce);
    assert_eq!(h.plans[1].definition, "armpw");
    let cost = s.profiles["armpw"].cost;
    assert_eq!(cost, ResourceAmount::new(54., 900.));
    h.ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(2),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            s.tick,
        )
        .unwrap();
    h.ledger.commit(ReservationId(2), s.tick).unwrap();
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
            tick: s.tick,
        })
        .unwrap();
}
#[test]
fn whole_job_partition_actual_mandatory_dispatch_skipped_refresh_keeps_current_mex_book() {
    let (mut h, mut s) = partition_transfer_host();
    h.refresh_strategic(&s).unwrap();
    assert!(!h.macro_planner.as_ref().unwrap().bootstrap_ready);
    assert_eq!(
        h.bootstrap_economy_proof(&s).unwrap().unreserved_cost,
        ResourceAmount::new(54., 900.)
    );
    h.begin_whole_job_frame(&s).unwrap();
    let old = h
        .whole_job
        .input
        .as_ref()
        .expect("initial coherent book")
        .clone();
    let records = h.macro_planner.as_ref().unwrap().controller.records().len();
    let intent =
        serde_json::to_value(h.macro_planner.as_ref().unwrap().controller.intent()).unwrap();
    let protected = old.baseline.plus(old.pending_mandatory);
    commit_original_mandatory_pawn(&mut h, &s);
    s.tick = Tick(93);
    h.bridge.record(JobId(2), s.tick, E::Accepted).unwrap();
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    let runtime = h.macro_planner.as_ref().unwrap();
    assert_eq!(
        runtime.controller.records().len(),
        records,
        "paid/pending conservation must NOT force a new posture decision"
    );
    assert_eq!(
        serde_json::to_value(runtime.controller.intent()).unwrap(),
        intent
    );
    assert_eq!(
        runtime.bootstrap_economy.as_ref().unwrap().unreserved_cost,
        ResourceAmount::default()
    );
    h.begin_whole_job_frame(&s).unwrap();
    let current=h.whole_job.input.as_ref().expect("actual mandatory dispatch + skipped refresh must reconcile partition, not reject the current book");
    assert_eq!(current.pending_mandatory, ResourceAmount::default());
    assert_eq!(current.baseline, protected);
    assert!(current.frame.charge_version > old.frame.charge_version);
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .whole_job_input(
                old.frame,
                old.pending_mandatory,
                old.products,
                old.demands,
                old.feedback
            ),
        Err(CoreError::StaleRevision)
    );
    s.tick = Tick(180);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.records().len(),
        records
    );
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s, false).unwrap();
    let mex = h
        .whole_job
        .economic
        .iter()
        .find(|(offer, _)| offer.definition == "armmex" && offer.site.dispatchable())
        .expect("original source site/price/egress gates must supply a real mex quote")
        .0
        .clone();
    assert_eq!(mex.source_cost, s.profiles["armmex"].cost);
    assert!(h.whole_job_economic_allowed(&s, &mex));
    assert!(
        h.capability_military_remaining(s.tick).is_none(),
        "full mandatory completion gate remains unchanged"
    );
    assert!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .whole_job_allocations
            .is_empty(),
        "ordinary current allowance is not a transfer"
    );
}

#[test]
fn whole_job_partition_due_refresh_keeps_original_decision_path() {
    let (mut h, mut s) = partition_transfer_host();
    h.refresh_strategic(&s).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    let old = h.whole_job.input.as_ref().unwrap().frame;
    let count = h.macro_planner.as_ref().unwrap().controller.records().len();
    commit_original_mandatory_pawn(&mut h, &s);
    h.bridge.record(JobId(2), Tick(93), E::Accepted).unwrap();
    s.tick = Tick(241);
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    let runtime = h.macro_planner.as_ref().unwrap();
    assert_eq!(runtime.controller.records().len(), count + 1);
    assert_eq!(runtime.controller.records().last().unwrap().tick, s.tick);
    assert_eq!(
        h.whole_job.input.as_ref().unwrap().frame.charge_version,
        old.charge_version + 1,
        "due decide must not also reconcile/bump the partition"
    );
}
#[test]
fn whole_job_partition_energy_emergency_keeps_original_decision_path() {
    // Start before the first Strategy/Operations intent; replacing a controller
    // after ready_host() would incorrectly reuse epoch 1 with different caps.
    let (mut h, mut s) = host(true);
    h.initial_plan_len = 0;
    h.ledger_limit = ResourceAmount::new(400., 10000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    h.macro_planner = Some(
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
            whole_job_allocation: true,
            feasible_supply: true,
            ..Default::default()
        })
        .unwrap(),
    );
    h.income.energy = 200.;
    h.upkeep.energy = 0.;
    h.refresh_strategic(&s).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    let old = h.whole_job.input.as_ref().unwrap().frame;
    let count = h.macro_planner.as_ref().unwrap().controller.records().len();
    assert_ne!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .intent()
            .unwrap()
            .posture,
        macro_core::StrategicPosture::RecoverEnergy
    );
    s.tick = Tick(s.tick.0 + 1);
    s.resources.energy = 0.;
    h.income.energy = 0.;
    h.upkeep.energy = 100.;
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    let runtime = h.macro_planner.as_ref().unwrap();
    assert_eq!(runtime.controller.records().len(), count + 1);
    assert_eq!(
        runtime.controller.intent().unwrap().posture,
        macro_core::StrategicPosture::RecoverEnergy
    );
    assert_eq!(
        h.whole_job.input.as_ref().unwrap().frame.charge_version,
        old.charge_version + 1
    );
}

#[test]
fn whole_job_partition_nonbootstrap_baseline_refund_keeps_old_skipped_path() {
    // Start before the first Strategy/Operations intent; replacing a controller
    // after ready_host() would incorrectly reuse epoch 1 with different caps.
    let (mut h, mut s) = host(true);
    h.initial_plan_len = 0;
    h.ledger_limit = ResourceAmount::new(400., 10000.);
    h.ledger = BudgetLedger::default();
    h.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: h.ledger_limit,
            expires: h.limit,
        })
        .unwrap();
    h.macro_planner = Some(
        OpeningStrategicRuntime::new(macro_core::StrategicOpeningConfig {
            whole_job_allocation: true,
            feasible_supply: true,
            bootstrap_economy: false,
            ..Default::default()
        })
        .unwrap(),
    );
    h.income.energy = 200.;
    h.upkeep.energy = 0.;
    // A real committed baseline hold outside the mandatory prefix/Macro job
    // registry. Partial native spend is retained by the original ledger API.
    let cost = s.profiles["armmex"].cost;
    let spent = cost.scale(0.5);
    let job = JobId(99);
    let reservation = ReservationId(99);
    let project = ach_core::opening::ConstructionId(99);
    h.ledger
        .reserve(
            ReservationRequest {
                id: reservation,
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: cost,
            },
            s.tick,
        )
        .unwrap();
    h.ledger.commit(reservation, s.tick).unwrap();
    h.ledger.record_spend(reservation, spent).unwrap();
    h.reservations.insert(job, reservation);
    // Keep the actual flow scan known on both sides of the refund.
    h.sites.insert(job, (h.home, BuildFacing::South, None));
    h.bridge
        .register(ConstructionSubmission {
            job,
            builder: UnitId(1),
            definition: "armmex".into(),
            deadline: h.limit,
            proposal: ProposalId(99),
            sequence: 99,
            tick: s.tick,
        })
        .unwrap();
    let ordered = Tick(s.tick.0 + 1);
    h.bridge.record(job, ordered, E::Accepted).unwrap();
    h.bridge
        .record(job, ordered, E::Ordered { project })
        .unwrap();
    h.bridge
        .record(
            job,
            ordered,
            E::Placed {
                project,
                frame: UnitId(2),
            },
        )
        .unwrap();
    s.tick = Tick(s.tick.0 + 2);
    h.bridge
        .record(
            job,
            s.tick,
            E::Progress {
                project,
                progress: 0.5,
                spent,
            },
        )
        .unwrap();
    let profile = &s.profiles["armmex"];
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "armmex".into(),
        position: h.home,
        health: profile.health * 0.5,
        max_health: profile.health,
        active: false,
        role: profile.role,
        range: profile.range,
        speed: 0.,
    });
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    h.refresh_strategic(&s).unwrap();
    let alarm = h.macro_planner.as_ref().unwrap().last_alarm;
    assert!(alarm.unwrap().feedback_known);
    let count = h.macro_planner.as_ref().unwrap().controller.records().len();
    let intent =
        serde_json::to_value(h.macro_planner.as_ref().unwrap().controller.intent()).unwrap();
    assert_eq!(
        h.macro_planner
            .as_ref()
            .unwrap()
            .controller
            .records()
            .last()
            .unwrap()
            .input
            .baseline_charge,
        Some(cost)
    );
    h.ledger.cancel(reservation).unwrap();
    s.tick = Tick(s.tick.0 + 1);
    h.bridge
        .record(job, s.tick, E::Canceled { project, spent })
        .unwrap();
    s.units.retain(|u| u.id != UnitId(2));
    h.team.step(&s, &AdapterFeedback::default()).unwrap();
    assert_eq!(h.ledger.used(AuthorizationId(1)), spent);
    let refreshed = h.refresh_strategic(&s);
    assert!(
        refreshed.is_ok(),
        "non-bootstrap mode has no pending partition; original skipped-refresh result: {refreshed:?}"
    );
    assert!(h.macro_planner.as_ref().unwrap().last_alarm == alarm);
    assert_eq!(
        h.macro_planner.as_ref().unwrap().controller.records().len(),
        count
    );
    assert_eq!(
        serde_json::to_value(h.macro_planner.as_ref().unwrap().controller.intent()).unwrap(),
        intent
    );
}
