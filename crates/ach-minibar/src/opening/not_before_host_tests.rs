//! Actual OpeningHost dispatch with legal synthetic observations; no World.
use super::*;
use minibar::ResourceObservation;

fn controller(gate: Option<u64>, second: bool) -> StrategyController<OpeningHost> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut cfg: OpeningConfig =
        serde_json::from_slice(&std::fs::read(root.join("open-rolling.json")).unwrap()).unwrap();
    cfg.resolve_paths(&root);
    cfg.adaptive_energy = None;
    cfg.adaptive_economy = None;
    cfg.investment_policy = None;
    cfg.builder_work = false;
    cfg.builder_scheduling = Default::default();
    cfg.operations = false;
    cfg.max_ticks = 600;
    for plan in &mut cfg.plans {
        plan.truncate(1);
        plan[0].not_before_tick = gate;
        plan[0].deadline_ticks = 300;
        plan[0].after = Some(vec![]);
        if second {
            let mut dependent = plan[0].clone();
            dependent.not_before_tick = Some(180);
            dependent.after = Some(vec![0]);
            plan.push(dependent);
        }
    }
    let prepared = crate::opening::prepare_opening(&cfg).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    let capabilities = Arc::new(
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
                        upkeep: ResourceAmount::new(
                            d.strategic.metal_upkeep.max(0.) as f64,
                            d.strategic.energy_upkeep.max(0.) as f64,
                        ),
                    },
                )
            })
            .collect(),
    );
    let host = OpeningHost::from_prepared(
        0,
        &prepared.effective,
        capabilities,
        siting,
        &prepared.preview().sides[0],
        prepared.host_wind(),
    )
    .unwrap();
    StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), host)
}

fn poll(c: &mut StrategyController<OpeningHost>, tick: u64) {
    let h = c.strategy();
    let map = Point2::new(h.siting.map.width, h.siting.map.depth);
    let mut s = ActorSnapshot::empty(0, Tick(tick), map);
    s.resources = ResourceAmount::new(1000., 1000.);
    let d = h.siting.catalog.get_by_name("armcom").unwrap().1;
    let p = h.plans[0].position;
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armcom".into(),
        position: Point2::new(p.x - 100., p.z),
        health: d.health,
        max_health: d.health,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed: d.movement.max_speed,
    });
    s.own_sight_ranges
        .insert(UnitId(1), d.strategic.sight_distance.unwrap_or(0.));
    for d in h.siting.catalog.definitions() {
        s.profiles
            .insert(d.name.clone(), crate::observation::profile(d));
    }
    c.strategy_mut().snapshot = Some(s);
    let resources = || ResourceObservation {
        stored: 1000.,
        capacity: 1000.,
        income_per_second: 0.,
        expense_per_second: 0.,
    };
    c.poll(&StrategyObservation {
        tick,
        side: 0,
        map_size: Vec2::new(map.x, map.z),
        metal: resources(),
        energy: resources(),
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    });
    assert!(c.strategy().error.is_none(), "{:?}", c.strategy().error);
}

#[test]
fn actual_host_dispatches_once_at_gate_and_deadline_starts_at_dispatch() {
    let mut c = controller(Some(180), false);
    poll(&mut c, 1);
    poll(&mut c, 179);
    assert_eq!(c.strategy().bridge.jobs().count(), 0);
    poll(&mut c, 180);
    let jobs = c.strategy().bridge.jobs().collect::<Vec<_>>();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].deadline(), Tick(480));
    poll(&mut c, 181);
    assert_eq!(c.strategy().bridge.jobs().count(), 1);
}

#[test]
fn released_dependent_cannot_bypass_unresolved_predecessor() {
    let mut c = controller(Some(300), true);
    poll(&mut c, 180);
    assert_eq!(c.strategy().bridge.jobs().count(), 0);
    poll(&mut c, 300);
    assert!(c.strategy().bridge.job(JobId(1)).is_some());
    assert!(c.strategy().bridge.job(JobId(2)).is_none());
}

#[test]
fn ungated_host_preserves_immediate_dispatch() {
    let mut c = controller(None, false);
    poll(&mut c, 1);
    assert_eq!(c.strategy().bridge.jobs().count(), 1);
}

#[test]
fn unauthorized_job_is_deferred_instead_of_crashing_the_legacy_host() {
    let mut c = controller(None, false);
    let host = c.strategy_mut();
    host.ledger_limit = ResourceAmount::new(10., 1000.);
    host.ledger = BudgetLedger::default();
    host.ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: host.ledger_limit,
            expires: host.limit,
        })
        .unwrap();
    poll(&mut c, 1);
    poll(&mut c, 2);
    assert_eq!(c.strategy().bridge.jobs().count(), 0);
    assert_eq!(
        c.strategy().ledger.used(AuthorizationId(1)),
        ResourceAmount::default()
    );
}

fn overdue_project(progress: f64) -> (StrategyController<OpeningHost>, Tick) {
    use ach_core::opening::ConstructionId;
    let mut c = controller(None, false);
    poll(&mut c, 1);
    let h = c.strategy_mut();
    let job = JobId(1);
    let project = ConstructionId(77);
    let epoch = h.epochs[&job];
    let deadline = h.bridge.job(job).unwrap().deadline();
    h.bridge.record(job, Tick(2), E::Accepted).unwrap();
    h.bridge.record(job, Tick(2), E::Ordered { project }).unwrap();
    h.bridge.record(job, Tick(2), E::Placed { project, frame: UnitId(20) }).unwrap();
    h.bridge.record(job, Tick(2), E::Progress {
        project, progress, spent: ResourceAmount::new(50. * progress, 500. * progress),
    }).unwrap();
    h.pending.bind_owned_project(project, job, UnitId(1), epoch).unwrap();
    h.bridge.record(job, deadline, E::Unresolved).unwrap();
    (c, deadline)
}

#[test]
fn overdue_full_work_waits_for_real_release_without_canceling_an_unavailable_project() {
    use ach_core::opening::ConstructionId;
    let (mut c, deadline) = overdue_project(1.);
    let original_spent = c.strategy().bridge.job(JobId(1)).unwrap().spent();
    poll(&mut c, deadline.0);
    assert!(!c.strategy().canceled.contains(&JobId(1)), "full-work pending release has no unfinished project to cancel");
    let job = c.strategy().bridge.job(JobId(1)).unwrap();
    assert_eq!(job.state(), S::Unresolved);
    assert!(!job.activated());
    assert_eq!(job.deadline(), deadline);
    assert_eq!(job.spent(), original_spent);
    // Late physical evidence can reconcile the original identity; it is not a
    // deadline extension, fabricated activation, refund or replacement order.
    c.strategy_mut().bridge.record(JobId(1), Tick(deadline.0 + 17), E::Completed {
        project: ConstructionId(77), frame: UnitId(20),
    }).unwrap();
    assert_eq!(c.strategy().bridge.job(JobId(1)).unwrap().state(), S::Completed);
    assert!(!c.strategy().bridge.job(JobId(1)).unwrap().activated());
    assert_eq!(c.strategy().bridge.job(JobId(1)).unwrap().deadline(), deadline);
}

#[test]
fn overdue_unfinished_work_still_requests_cancellation() {
    let (mut c, deadline) = overdue_project(0.99);
    poll(&mut c, deadline.0);
    assert!(c.strategy().canceled.contains(&JobId(1)));
}
