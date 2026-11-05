use ach_core::brains::quartermaster::{
    JobStage, QuartermasterController, SupplyInput, SupplyOutput,
};
use ach_core::*;
use std::collections::BTreeMap;

const FACTORY: UnitId = UnitId(100);
const PRODUCT: UnitId = UnitId(200);
const AUTH: AuthorizationId = AuthorizationId(1);

fn request(revision: u32, deadline: u64) -> CapabilityRequest {
    CapabilityRequest {
        id: RequestId(1),
        revision,
        product: "fixture-ranger".into(),
        deadline: Tick(deadline),
        rally: Point2::new(100.0, 200.0),
    }
}

fn profiles() -> BTreeMap<String, UnitProfile> {
    let mut p = BTreeMap::new();
    p.insert(
        "fixture-ranger".into(),
        UnitProfile {
            name: "fixture-ranger".into(),
            health: 100.0,
            cost: ResourceAmount::new(40.0, 20.0),
            build_time: 30.0,
            build_power: 0.0,
            speed: 50.0,
            range: 100.0,
            damage: 5.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    p.insert(
        "fixture-factory".into(),
        UnitProfile {
            name: "fixture-factory".into(),
            health: 1000.0,
            cost: ResourceAmount::default(),
            build_time: 0.0,
            build_power: 30.0,
            speed: 0.0,
            range: 0.0,
            damage: 0.0,
            role: UnitRole::Factory,
            build_options: vec!["fixture-ranger".into()],
            combat: Default::default(),
        },
    );
    p
}

fn own(id: UnitId, definition: &str, role: UnitRole, at: Point2) -> OwnUnit {
    OwnUnit {
        id,
        definition: definition.into(),
        position: at,
        health: 100.0,
        max_health: 100.0,
        active: true,
        role,
        range: 0.0,
        speed: 0.0,
    }
}

/// Plays the adapter/runtime side of the Quartermaster contract: it marks
/// dispatched production proposals and hands their results back next tick.
struct Rig {
    q: QuartermasterController,
    ledger: BudgetLedger,
    tick: u64,
    factory: bool,
    unit: Option<(UnitId, Point2, bool)>,
    next_proposal: u64,
    last_proposal: Option<ProposalId>,
    request: Option<CapabilityRequest>,
}

impl Rig {
    fn new(request: CapabilityRequest) -> Self {
        let mut ledger = BudgetLedger::default();
        ledger
            .grant(Authorization {
                id: AUTH,
                limit: ResourceAmount::new(200.0, 200.0),
                expires: Tick(1_000),
            })
            .unwrap();
        Self {
            q: QuartermasterController::default(),
            ledger,
            tick: 0,
            factory: true,
            unit: None,
            next_proposal: 0,
            last_proposal: None,
            request: Some(request),
        }
    }
    fn snapshot(&self) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(0, Tick(self.tick), Point2::new(1024.0, 512.0));
        s.profiles = profiles();
        if self.factory {
            s.units.push(own(
                FACTORY,
                "fixture-factory",
                UnitRole::Factory,
                Point2::new(100.0, 350.0),
            ));
        }
        if let Some((id, at, active)) = self.unit {
            let mut u = own(id, "fixture-ranger", UnitRole::Combat, at);
            u.active = active;
            s.units.push(u);
        }
        s
    }
    fn step(&mut self, feedback: AdapterFeedback) -> SupplyOutput {
        let snapshot = self.snapshot();
        let out = self.q.update(
            &SupplyInput {
                snapshot: &snapshot,
                request: self.request.as_ref(),
                feedback: &feedback,
                due: true,
            },
            &mut self.ledger,
        );
        for c in &out.commands {
            if matches!(
                c,
                CoreCommand::QueueProduction { .. } | CoreCommand::CancelProduction { .. }
            ) {
                self.next_proposal += 1;
                let id = ProposalId(self.next_proposal);
                self.q.mark_proposal(id);
                self.last_proposal = Some(id);
            }
        }
        self.tick += 1;
        out
    }
    fn idle(&mut self) -> SupplyOutput {
        self.step(AdapterFeedback::default())
    }
    /// Answer the most recently dispatched proposal.
    fn answer(&mut self, accepted: bool) -> SupplyOutput {
        let proposal = self.last_proposal.take().expect("a dispatched proposal");
        self.step(AdapterFeedback {
            commands: vec![CommandResult {
                proposal,
                accepted,
                reason: (!accepted).then(|| "rejected".into()),
            }],
            production: vec![],
            destructions: vec![],
            ..Default::default()
        })
    }
    fn production(&mut self, events: Vec<ProductionEvent>) -> SupplyOutput {
        self.step(AdapterFeedback {
            commands: vec![],
            production: events,
            destructions: vec![],
            ..Default::default()
        })
    }
    fn run_to(&mut self, tick: u64) -> Vec<SupplyOutput> {
        let mut outs = vec![];
        while self.tick < tick {
            outs.push(self.idle());
        }
        outs
    }
    fn stage(&self) -> JobStage {
        self.q.job.as_ref().expect("a job").stage
    }
    fn used(&self) -> ResourceAmount {
        self.ledger.used(AUTH)
    }
    /// Start a job and get its queue request accepted.
    fn building(&mut self) -> JobId {
        let out = self.idle();
        assert!(
            out.commands
                .iter()
                .any(|c| matches!(c, CoreCommand::QueueProduction { .. })),
            "offer should queue production: {:?}",
            out.blocker
        );
        self.answer(true);
        assert_eq!(self.stage(), JobStage::Building);
        self.q.job.as_ref().unwrap().id
    }
}

fn count(out: &[SupplyOutput], f: impl Fn(&CoreCommand) -> bool) -> usize {
    out.iter()
        .flat_map(|o| &o.commands)
        .filter(|c| f(c))
        .count()
}
fn is_queue(c: &CoreCommand) -> bool {
    matches!(c, CoreCommand::QueueProduction { .. })
}
fn is_cancel(c: &CoreCommand) -> bool {
    matches!(c, CoreCommand::CancelProduction { .. })
}
fn half() -> ResourceAmount {
    ResourceAmount::new(20.0, 10.0)
}
fn full() -> ResourceAmount {
    ResourceAmount::new(40.0, 20.0)
}
fn close_to(a: ResourceAmount, b: ResourceAmount) -> bool {
    (a.metal - b.metal).abs() < 1e-6 && (a.energy - b.energy).abs() < 1e-6
}

#[test]
fn capability_offer_revisions_expiry_and_budget_refusal() {
    let r = request(2, 100);
    assert!(
        CapabilityOffer {
            id: OfferId(1),
            request: RequestId(1),
            revision: 1,
            expires: Tick(20)
        }
        .validate(&r, Tick(0))
        .is_err()
    );
    assert!(
        CapabilityOffer {
            id: OfferId(1),
            request: RequestId(1),
            revision: 2,
            expires: Tick(20)
        }
        .validate(&r, Tick(20))
        .is_err()
    );
    let mut q = QuartermasterController::default();
    let mut ledger = BudgetLedger::default();
    ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: ResourceAmount::default(),
            expires: Tick(100),
        })
        .unwrap();
    let view = ActorSnapshot::empty(0, Tick(0), Point2::new(512.0, 512.0));
    let out = q.update(
        &SupplyInput {
            snapshot: &view,
            request: Some(&r),
            feedback: &AdapterFeedback::default(),
            due: true,
        },
        &mut ledger,
    );
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    assert!(out.commands.is_empty());
}

#[test]
fn missing_factory_or_non_combat_product_reserves_nothing() {
    let mut rig = Rig::new(request(1, 180));
    rig.factory = false;
    let out = rig.idle();
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    assert!(out.commands.is_empty());
    assert!(close_to(rig.used(), ResourceAmount::default()));
    assert!(rig.q.job.is_none());

    let mut rig = Rig::new(CapabilityRequest {
        product: "fixture-factory".into(),
        ..request(1, 180)
    });
    let out = rig.idle();
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    assert!(close_to(rig.used(), ResourceAmount::default()));
}

#[test]
fn offer_that_cannot_arrive_by_the_deadline_is_refused_before_reserving() {
    // Model ETA is 120 ticks (1 s of build plus 150 units at speed 50).
    let mut rig = Rig::new(request(1, 100));
    let out = rig.idle();
    assert_eq!(out.blocker, Some(Blocker::DeliveryTooLate));
    assert!(out.commands.is_empty());
    assert!(close_to(rig.used(), ResourceAmount::default()));
    assert!(rig.q.job.is_none());
    // Nothing is retried for the same revision.
    assert!(rig.run_to(20).iter().all(|o| o.commands.is_empty()));
}

#[test]
fn queue_acceptance_is_not_delivery() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    let out = rig.idle();
    assert!(out.delivered.is_empty());
    assert_eq!(rig.stage(), JobStage::Building);
    // Production progress alone never counts as a unit either.
    let out = rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    assert!(out.delivered.is_empty());
    assert_eq!(rig.stage(), JobStage::Building);
    assert!(
        close_to(rig.used(), full()),
        "reserved until spent or released"
    );
}

#[test]
fn rejected_queue_releases_the_reservation_once_and_a_new_revision_is_handled() {
    let mut rig = Rig::new(request(1, 400));
    rig.idle();
    let out = rig.answer(false);
    assert_eq!(rig.stage(), JobStage::Refused);
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    assert!(close_to(rig.used(), ResourceAmount::default()));
    let outs = rig.run_to(10);
    assert_eq!(count(&outs, is_queue), 0, "a refused job is not retried");
    assert!(close_to(rig.used(), ResourceAmount::default()));

    // A revised request must not be blocked by the dead job or its old IDs.
    rig.request = Some(request(2, 400));
    let out = rig.idle();
    assert!(
        out.commands.iter().any(is_queue),
        "revision 2 should queue: {:?}",
        out.blocker
    );
    assert!(close_to(rig.used(), full()));
}

#[test]
fn withdrawal_with_a_queue_request_in_flight_cancels_production_after_acceptance() {
    let mut rig = Rig::new(request(1, 400));
    let out = rig.idle();
    assert_eq!(count(&[out], is_queue), 1);
    rig.request = None;
    let out = rig.idle();
    assert_eq!(
        count(&[out], is_cancel),
        0,
        "cannot cancel what is not yet queued"
    );
    // The world accepts the queue item: it now exists and must be canceled.
    let out = rig.answer(true);
    assert_eq!(
        count(&[out], is_cancel),
        1,
        "accepted production must be canceled, not left to run"
    );
    assert_ne!(
        rig.stage(),
        JobStage::Canceled,
        "not canceled until the world says so"
    );
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(close_to(rig.used(), ResourceAmount::default()));
}

#[test]
fn cancel_keeps_actual_spend_releases_the_rest_and_ignores_late_events() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    let outs = rig.run_to(201);
    assert_eq!(count(&outs, is_cancel), 1, "one cancel, not one per tick");
    assert!(
        outs.iter()
            .any(|o| o.blocker == Some(Blocker::DeliveryTooLate))
    );
    assert_eq!(rig.stage(), JobStage::Building, "waiting for the world");
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(close_to(rig.used(), half()), "actual spend stays charged");

    // Later events or repeated answers change nothing.
    let out = rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.9,
        spent: ResourceAmount::new(36.0, 18.0),
    }]);
    assert!(out.commands.is_empty() && out.delivered.is_empty());
    assert!(close_to(rig.used(), half()));
    rig.run_to(rig.tick + 5);
    assert!(close_to(rig.used(), half()));
}

#[test]
fn a_unit_released_after_cancellation_is_never_handed_off() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.run_to(201);
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    let out = rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert!(out.delivered.is_empty());
    assert!(out.commands.iter().all(|c| c.unit() != PRODUCT));
    rig.unit = Some((PRODUCT, Point2::new(100.0, 200.0), true));
    let outs = rig.run_to(rig.tick + 10);
    assert!(outs.iter().all(|o| o.delivered.is_empty()));
    assert_eq!(count(&outs, |c| c.unit() == PRODUCT), 0);
    assert_eq!(rig.stage(), JobStage::Canceled);
}

#[test]
fn withdrawn_request_cancels_the_job_without_waiting_for_the_deadline() {
    let mut rig = Rig::new(request(1, 400));
    rig.building();
    rig.request = None;
    let out = rig.idle();
    assert_eq!(count(&[out], is_cancel), 1);
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(close_to(rig.used(), ResourceAmount::default()));
}

#[test]
fn a_newer_revision_replaces_the_job_with_fresh_identities() {
    let mut rig = Rig::new(request(1, 400));
    let first = rig.building();
    rig.request = Some(request(2, 400));
    let out = rig.idle();
    assert_eq!(
        count(&[out], is_cancel),
        1,
        "old revision is canceled first"
    );
    let out = rig.answer(true);
    let _ = out;
    // The old job is closed and the new revision is taken up.
    let outs = rig.run_to(rig.tick + 2);
    assert!(count(&outs, is_queue) <= 1);
    let job = rig.q.job.as_ref().expect("job");
    assert_eq!(job.request.revision, 2);
    assert_ne!(job.id, first, "a revision must not reuse the old job ID");
    assert!(
        close_to(rig.used(), full()),
        "only the new reservation is held"
    );
}

#[test]
fn losing_the_factory_fails_the_job_and_releases_the_reservation() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.25,
        spent: ResourceAmount::new(10.0, 5.0),
    }]);
    rig.factory = false;
    let out = rig.idle();
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    assert!(
        out.commands.iter().all(|c| !is_cancel(c)),
        "nothing to cancel on a dead factory"
    );
    assert!(
        matches!(rig.stage(), JobStage::Failed | JobStage::Canceled),
        "job must end now, not at the deadline: {:?}",
        rig.stage()
    );
    assert!(close_to(rig.used(), ResourceAmount::new(10.0, 5.0)));
    assert!(
        rig.run_to(rig.tick + 5)
            .iter()
            .all(|o| o.commands.is_empty())
    );
}

#[test]
fn a_queue_accepted_after_the_authorization_lapses_keeps_the_actual_spend() {
    let mut rig = Rig::new(request(1, 200));
    rig.ledger = {
        let mut l = BudgetLedger::default();
        l.grant(Authorization {
            id: AUTH,
            limit: ResourceAmount::new(200.0, 200.0),
            expires: Tick(2),
        })
        .unwrap();
        l
    };
    let out = rig.idle(); // reserved and committed at tick 0, queue dispatched
    assert_eq!(count(&[out], is_queue), 1);
    rig.idle();
    // The world accepts the item after the authorization has expired.
    let out = rig.answer(true);
    assert!(out.commands.iter().all(|c| !is_queue(c) && !is_cancel(c)));
    assert_eq!(
        rig.stage(),
        JobStage::Building,
        "production is real, keep tracking it"
    );
    let id = rig.q.job.as_ref().unwrap().id;
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    assert!(close_to(rig.q.job.as_ref().unwrap().spent, half()));
    // Cancel at the deadline: what was really spent stays charged.
    rig.run_to(201);
    rig.answer(true);
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Canceled);
    assert!(
        job.accounting_errors.is_empty(),
        "{:?}",
        job.accounting_errors
    );
    assert!(close_to(job.spent, half()));
    assert!(close_to(job.released, half()));
    assert!(
        close_to(rig.used(), half()),
        "not silently treated as unspent"
    );
}

#[test]
fn blocked_exit_is_reported_when_learned_and_the_unit_is_never_delivered() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 1.0,
        spent: full(),
    }]);
    let out = rig.production(vec![ProductionEvent::Blocked {
        job: id,
        blocker: Blocker::ExitBlocked,
    }]);
    assert_eq!(out.blocker, Some(Blocker::ExitBlocked));
    let before = rig.run_to(200);
    assert!(
        before
            .iter()
            .all(|o| o.blocker.is_none() && o.delivered.is_empty()),
        "a known blocker is not re-announced every tick"
    );
    let out = rig.idle();
    assert_eq!(count(&[out], is_cancel), 1);
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(
        close_to(rig.used(), full()),
        "the finished unit was paid for"
    );
}

#[test]
fn canceling_a_finished_unit_quarantines_the_factory_until_the_unit_surfaces() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 1.0,
        spent: full(),
    }]);
    rig.production(vec![ProductionEvent::Blocked {
        job: id,
        blocker: Blocker::ExitBlocked,
    }]);
    rig.run_to(201);
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);

    // The cancel cannot stop a unit that is already complete, so a second job
    // on this factory would be credited with the first job's release.
    rig.request = Some(request(2, 600));
    let out = rig.idle();
    assert!(
        out.commands.iter().all(|c| !is_queue(c)),
        "no job on a quarantined factory"
    );
    assert_eq!(out.blocker, Some(Blocker::ExitBlocked));

    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    rig.request = Some(request(3, 800));
    let out = rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert!(
        out.delivered.is_empty(),
        "the surfaced unit belongs to nobody"
    );
    assert!(out.commands.iter().all(|c| c.unit() != PRODUCT));
    assert!(
        out.commands.iter().any(is_queue),
        "factory is usable again once the old unit has surfaced"
    );
}

#[test]
fn an_unanswered_queue_is_never_appended_twice_and_the_reservation_stays_held() {
    let mut rig = Rig::new(request(1, 400));
    let first = rig.idle(); // queue dispatched, never answered
    assert_eq!(count(&[first], is_queue), 1);
    let outs = rig.run_to(300);
    assert_eq!(
        count(&outs, is_queue),
        0,
        "a second Append could build a second unit"
    );
    assert_eq!(rig.stage(), JobStage::Reserved);
    let job = rig.q.job.as_ref().unwrap();
    assert!(job.unconfirmed, "the outcome is unknown, and says so");
    assert!(
        outs.iter()
            .any(|o| o.events.iter().any(|e| e == "queue_unconfirmed"))
    );
    assert!(
        close_to(rig.used(), full()),
        "a live reservation is not freed on silence"
    );
}

#[test]
fn production_events_reconcile_an_unanswered_queue() {
    let mut rig = Rig::new(request(1, 400));
    rig.idle();
    rig.run_to(100);
    assert!(rig.q.job.as_ref().unwrap().unconfirmed);
    let id = rig.q.job.as_ref().unwrap().id;
    let out = rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.25,
        spent: ResourceAmount::new(10.0, 5.0),
    }]);
    assert!(out.events.iter().any(|e| e == "execution_observed"));
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Building);
    assert!(!job.unconfirmed);
    assert!(close_to(job.spent, ResourceAmount::new(10.0, 5.0)));
    assert!(
        rig.run_to(rig.tick + 5)
            .iter()
            .all(|o| o.commands.is_empty())
    );
}

#[test]
fn an_unconfirmed_queue_is_canceled_at_the_deadline_and_freed_only_when_the_cancel_is_answered() {
    let mut rig = Rig::new(request(1, 200));
    rig.idle(); // queue dispatched, never answered
    let outs = rig.run_to(201);
    assert_eq!(count(&outs, is_cancel), 1, "the ambiguous item is canceled");
    assert!(
        close_to(rig.used(), full()),
        "still held until the cancel is answered"
    );
    assert_ne!(rig.stage(), JobStage::Canceled);
    rig.answer(true);
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(close_to(rig.used(), ResourceAmount::default()));
    assert!(close_to(rig.q.job.as_ref().unwrap().released, full()));
}

#[test]
fn an_unanswered_cancel_does_not_free_the_reservation() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    let outs = rig.run_to(500);
    assert_eq!(
        count(&outs, is_cancel),
        3,
        "idempotent cancels are retried a bounded number of times"
    );
    assert_eq!(
        rig.stage(),
        JobStage::Building,
        "never claims a cancel it did not see"
    );
    let job = rig.q.job.as_ref().unwrap();
    assert!(job.unconfirmed);
    assert!(close_to(job.released, ResourceAmount::default()));
    assert!(close_to(rig.used(), full()), "reservation still held");
    assert!(
        outs.iter()
            .any(|o| o.events.iter().any(|e| e == "cancel_unconfirmed"))
    );
    // Evidence arrives later: the world reports the project canceled.
    let out = rig.production(vec![ProductionEvent::Canceled { job: id }]);
    assert!(out.events.iter().any(|e| e == "job_canceled"));
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert!(
        close_to(rig.used(), half()),
        "spend stays, the rest is released"
    );
}

#[test]
fn a_command_that_never_reached_the_scheduler_is_retried_a_bounded_number_of_times() {
    let mut rig = Rig::new(request(1, 400));
    // The host never marks a proposal, as when the factory has no owner token.
    let mut queued = 0;
    for _ in 0..6 {
        let snapshot = rig.snapshot();
        let out = rig.q.update(
            &SupplyInput {
                snapshot: &snapshot,
                request: rig.request.as_ref(),
                feedback: &AdapterFeedback::default(),
                due: true,
            },
            &mut rig.ledger,
        );
        queued += count(&[out], is_queue);
        rig.tick += 1;
    }
    assert_eq!(queued, 3);
    assert_eq!(rig.stage(), JobStage::Failed);
    assert!(
        close_to(rig.used(), ResourceAmount::default()),
        "nothing ran, so nothing is held"
    );
}

#[test]
fn a_withdrawn_request_never_acknowledges_a_handoff_even_on_arrival() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert_eq!(rig.stage(), JobStage::Transit);
    // The mission is closed on the very tick the unit reaches the rally point.
    rig.unit = Some((PRODUCT, Point2::new(100.0, 200.0), true));
    rig.request = None;
    let out = rig.idle();
    assert!(
        out.delivered.is_empty(),
        "no handoff for a withdrawn request"
    );
    assert_eq!(rig.stage(), JobStage::Canceled);
    assert_eq!(rig.q.job.as_ref().unwrap().orphan, Some(PRODUCT));
    assert!(
        out.commands
            .iter()
            .all(|c| matches!(c, CoreCommand::CancelOrders { unit } if *unit == PRODUCT))
    );
    assert!(
        rig.run_to(rig.tick + 5)
            .iter()
            .all(|o| o.delivered.is_empty() && o.commands.is_empty())
    );
}

#[test]
fn transit_has_one_writer_and_handoff_stops_quartermaster_commands() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    let out = rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert_eq!(rig.stage(), JobStage::Transit);
    assert!(out.delivered.is_empty(), "release is not delivery");
    let out = rig.idle();
    assert!(
        !out.commands.is_empty()
            && out
                .commands
                .iter()
                .all(|c| matches!(c, CoreCommand::CombatIntent { unit, .. } if *unit == PRODUCT)),
        "only the transit unit is commanded"
    );
    // Arrival hands off exactly once and then the Quartermaster goes silent.
    rig.unit = Some((PRODUCT, Point2::new(100.0, 205.0), true));
    let out = rig.idle();
    assert_eq!(out.delivered, vec![PRODUCT]);
    assert_eq!(rig.stage(), JobStage::Delivered);
    let outs = rig.run_to(rig.tick + 10);
    assert!(
        outs.iter()
            .all(|o| o.commands.is_empty() && o.delivered.is_empty())
    );
    assert!(close_to(rig.used(), full()));
}

#[test]
fn losing_the_unit_in_transit_fails_the_job() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    rig.unit = None;
    let outs = rig.run_to(rig.tick + 3);
    assert!(outs.iter().all(|o| o.delivered.is_empty()));
    assert_eq!(rig.stage(), JobStage::Failed);
    assert!(close_to(rig.used(), full()));
}

#[test]
fn cancellation_evidence_records_spend_release_reason_and_no_accounting_errors() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    rig.run_to(201);
    rig.answer(true);
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Canceled);
    assert_eq!(
        job.cancel_reason,
        Some(ach_core::brains::quartermaster::CancelReason::DeadlinePassed)
    );
    assert!(close_to(job.spent, half()));
    assert!(close_to(job.released, half()));
    assert!(close_to(job.spent.plus(job.released), job.cost));
    assert!(!job.release_pending, "a half-built unit is really canceled");
    assert!(job.accounting_errors.is_empty());
    let released = job.released;
    rig.run_to(rig.tick + 20);
    assert!(close_to(rig.q.job.as_ref().unwrap().released, released));
    assert!(close_to(rig.used(), half()));
}

#[test]
fn a_unit_surfacing_after_an_effective_cancel_is_recorded_as_an_orphan() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.run_to(201);
    rig.answer(true);
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    let out = rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert!(out.delivered.is_empty());
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.orphan, Some(PRODUCT));
    assert_eq!(job.stage, JobStage::Canceled);
    assert!(out.events.iter().any(|e| e == "orphan_released"));
}

#[test]
fn a_late_unit_is_flagged_once_and_still_delivered() {
    let mut rig = Rig::new(request(1, 150));
    let id = rig.building();
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    let outs = rig.run_to(160);
    let late: Vec<_> = outs
        .iter()
        .filter(|o| o.blocker == Some(Blocker::DeliveryTooLate))
        .collect();
    assert_eq!(late.len(), 1, "announced once, not every tick");
    assert_eq!(
        rig.stage(),
        JobStage::Transit,
        "a built unit is not thrown away"
    );
    rig.unit = Some((PRODUCT, Point2::new(100.0, 200.0), true));
    let out = rig.idle();
    assert_eq!(out.delivered, vec![PRODUCT]);
    assert!(rig.q.job.as_ref().unwrap().late);
}

#[test]
fn ended_jobs_and_refusals_are_kept_as_evidence() {
    let mut rig = Rig::new(request(1, 400));
    rig.idle();
    rig.answer(false);
    rig.request = Some(request(2, 400));
    rig.idle();
    assert_eq!(rig.q.history.len(), 1);
    assert_eq!(rig.q.history[0].stage, JobStage::Refused);
    assert_eq!(rig.q.job.as_ref().unwrap().request.revision, 2);

    let mut late = Rig::new(request(1, 50));
    late.idle();
    assert_eq!(late.q.refusals.len(), 1);
    assert_eq!(late.q.refusals[0].blocker, Some(Blocker::DeliveryTooLate));
    assert_eq!(late.q.refusals[0].revision, 1);
}

#[test]
fn ledger_failures_are_surfaced_not_swallowed() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    // Lose the reservation behind the Quartermaster's back.
    rig.ledger = BudgetLedger::default();
    let out = rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 0.5,
        spent: half(),
    }]);
    assert!(
        out.events
            .iter()
            .any(|e| e.starts_with("ledger_error:record_spend")),
        "{:?}",
        out.events
    );
    assert!(!rig.q.job.as_ref().unwrap().accounting_errors.is_empty());
    assert!(close_to(
        rig.q.job.as_ref().unwrap().spent,
        ResourceAmount::default()
    ));
}

#[test]
fn a_transient_exit_block_is_cleared_when_the_unit_gets_out() {
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    let out = rig.production(vec![ProductionEvent::Blocked {
        job: id,
        blocker: Blocker::ExitBlocked,
    }]);
    assert_eq!(out.blocker, Some(Blocker::ExitBlocked));
    assert_eq!(
        rig.q.job.as_ref().unwrap().blocker,
        Some(Blocker::ExitBlocked)
    );
    // Reported once, however long it lasts.
    assert!(
        rig.run_to(rig.tick + 20)
            .iter()
            .all(|o| o.blocker.is_none())
    );
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    let out = rig.production(vec![ProductionEvent::Released {
        job: id,
        unit: PRODUCT,
    }]);
    assert!(
        out.events
            .iter()
            .any(|e| e == "blocker_cleared:ExitBlocked")
    );
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.blocker, None);
    assert_eq!(job.stage, JobStage::Transit);
}

#[test]
fn spending_reported_alongside_a_terminal_event_is_still_charged() {
    // Factory lost: the adapter lists the loss before the final expenditure.
    let mut rig = Rig::new(request(1, 400));
    let id = rig.building();
    let out = rig.production(vec![
        ProductionEvent::Blocked {
            job: id,
            blocker: Blocker::MissingPrerequisite,
        },
        ProductionEvent::Progress {
            job: id,
            progress: 0.5,
            spent: half(),
        },
    ]);
    assert_eq!(out.blocker, Some(Blocker::MissingPrerequisite));
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Failed);
    assert!(
        close_to(job.spent, half()),
        "final spend must not be dropped"
    );
    assert!(close_to(job.released, half()));
    assert!(close_to(rig.used(), half()));

    // Cancel answered on the same tick as the last progress report.
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.run_to(201);
    let proposal = rig.last_proposal.take().unwrap();
    rig.step(AdapterFeedback {
        commands: vec![CommandResult {
            proposal,
            accepted: true,
            reason: None,
        }],
        production: vec![ProductionEvent::Progress {
            job: id,
            progress: 0.5,
            spent: half(),
        }],
        destructions: vec![],
        ..Default::default()
    });
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Canceled);
    assert!(close_to(job.spent, half()));
    assert!(close_to(rig.used(), half()));
}

#[test]
fn revisions_that_alias_in_sixteen_bits_do_not_share_an_identity() {
    let mut rig = Rig::new(request(1, 400));
    rig.idle();
    rig.answer(false);
    let first = rig.q.job.as_ref().unwrap().clone();
    assert_eq!(first.stage, JobStage::Refused);

    // Revision 65537 would alias revision 1 under a 16-bit scheme.
    rig.request = Some(request(65_537, 400));
    let out = rig.idle();
    assert!(
        out.commands.iter().any(is_queue),
        "an unrelated revision must be able to reserve: {:?}",
        out.events
    );
    let second = rig.q.job.as_ref().unwrap();
    assert_ne!(second.id, first.id);
    assert_ne!(second.reservation, first.reservation);
    assert!(close_to(rig.used(), full()));
}

#[test]
fn large_request_ids_do_not_wrap_into_another_requests_identity() {
    let mut rig = Rig::new(request(1, 400));
    rig.idle();
    rig.answer(false);
    let first = rig.q.job.as_ref().unwrap().clone();

    // (1 << 48) + 1 wraps to the same value as request 1 when scaled by 2^16.
    let wrapped = CapabilityRequest {
        id: RequestId((1 << 48) + 1),
        ..request(1, 400)
    };
    rig.request = Some(wrapped);
    let out = rig.idle();
    assert!(out.commands.iter().any(is_queue), "{:?}", out.events);
    let second = rig.q.job.as_ref().unwrap();
    assert_ne!(second.id, first.id);
    assert_ne!(second.reservation, first.reservation);
}

#[test]
fn a_lower_revision_after_a_newer_terminal_request_cannot_reserve() {
    let mut rig = Rig::new(request(2, 400));
    rig.idle();
    rig.answer(false);
    assert_eq!(rig.stage(), JobStage::Refused);
    assert!(close_to(rig.used(), ResourceAmount::default()));

    // A stale revision 1 shows up after revision 2 has already ended.
    rig.request = Some(request(1, 400));
    let outs = rig.run_to(rig.tick + 5);
    assert_eq!(count(&outs, is_queue), 0, "stale revision must not queue");
    assert!(
        close_to(rig.used(), ResourceAmount::default()),
        "nor reserve"
    );
    assert_eq!(rig.q.job.as_ref().unwrap().request.revision, 2);
    assert!(rig.q.history.is_empty(), "no job was created for it");

    // The same request id with a higher revision still works.
    rig.request = Some(request(3, 400));
    let out = rig.idle();
    assert!(out.commands.iter().any(is_queue));
}

#[test]
fn a_refused_newer_revision_also_raises_the_high_water() {
    // Revision 3 is refused as too late; revision 2 must not sneak in after it.
    let mut rig = Rig::new(request(3, 50));
    rig.idle();
    assert_eq!(rig.q.refusals.len(), 1);
    rig.request = Some(request(2, 400));
    let outs = rig.run_to(rig.tick + 5);
    assert_eq!(count(&outs, is_queue), 0);
    assert!(close_to(rig.used(), ResourceAmount::default()));
    assert!(rig.q.job.is_none());
}

#[test]
fn an_accepted_cancel_and_a_release_in_one_feedback_still_record_the_orphan() {
    let mut rig = Rig::new(request(1, 200));
    let id = rig.building();
    rig.production(vec![ProductionEvent::Progress {
        job: id,
        progress: 1.0,
        spent: full(),
    }]);
    rig.production(vec![ProductionEvent::Blocked {
        job: id,
        blocker: Blocker::ExitBlocked,
    }]);
    // The deadline begins a cancel of the finished unit.
    let outs = rig.run_to(201);
    assert_eq!(count(&outs, is_cancel), 1);
    // MiniBAR can accept the ineffective cancel and release the unit in the
    // same native tick, so both arrive in one feedback.
    let proposal = rig.last_proposal.take().unwrap();
    rig.unit = Some((PRODUCT, Point2::new(100.0, 340.0), true));
    let out = rig.step(AdapterFeedback {
        commands: vec![CommandResult {
            proposal,
            accepted: true,
            reason: None,
        }],
        production: vec![ProductionEvent::Released {
            job: id,
            unit: PRODUCT,
        }],
        destructions: vec![],
        ..Default::default()
    });
    assert!(out.delivered.is_empty());
    let job = rig.q.job.as_ref().unwrap();
    assert_eq!(job.stage, JobStage::Canceled);
    assert_eq!(job.orphan, Some(PRODUCT), "the release must not be dropped");
    assert!(!job.release_pending, "nothing is left to surface");

    // The factory is usable again for a later valid request.
    rig.request = Some(request(2, 800));
    let out = rig.idle();
    assert!(
        out.commands.iter().any(is_queue),
        "factory must not stay quarantined: {:?} {:?}",
        out.blocker,
        out.events
    );
}

#[test]
fn stale_and_invalid_revisions_are_noted_once_with_a_protocol_error() {
    let mut rig = Rig::new(request(2, 400));
    rig.idle();
    rig.answer(false);
    let refused_before = rig.q.refusals.len();
    rig.request = Some(request(1, 400));
    rig.run_to(rig.tick + 10);
    assert_eq!(
        rig.q.refusals.len(),
        refused_before + 1,
        "noted once, not every tick"
    );
    let note = rig.q.refusals.last().unwrap();
    assert_eq!(note.error, Some(CoreError::StaleRevision));
    assert_eq!(
        (note.request, note.revision, note.blocker),
        (RequestId(1), 1, None)
    );

    // Revision zero is not a revision.
    rig.request = Some(request(0, 400));
    let outs = rig.run_to(rig.tick + 10);
    assert_eq!(count(&outs, is_queue), 0);
    assert_eq!(
        rig.q.refusals.last().unwrap().error,
        Some(CoreError::InvalidInput)
    );
    assert_eq!(rig.q.refusals.len(), refused_before + 2);
}

#[test]
fn identities_come_from_a_counter_and_never_repeat() {
    let mut rig = Rig::new(request(1, 400));
    let mut seen = std::collections::BTreeSet::new();
    for revision in [1u32, 2, 70_000, 4_000_000_000] {
        rig.request = Some(request(revision, 400));
        let out = rig.idle();
        assert!(
            out.commands.iter().any(is_queue),
            "revision {revision}: {:?}",
            out.events
        );
        let job = rig.q.job.as_ref().unwrap();
        assert!(seen.insert(job.id), "job id reused");
        assert!(
            seen.insert(JobId(job.reservation.0 + (1 << 63))),
            "reservation id reused"
        );
        rig.answer(false); // end it so the next revision can start
    }
    assert_eq!(rig.q.history.len(), 3);
}

#[test]
fn changed_content_under_the_same_request_revision_is_rejected_once() {
    let mut rig = Rig::new(request(1, 400));
    rig.building();
    let accepted = rig.q.job.as_ref().unwrap().request.clone();
    let used = rig.used();
    rig.request.as_mut().unwrap().rally = Point2::new(300.0, 200.0);
    rig.run_to(rig.tick + 4);
    assert_eq!(
        rig.q
            .refusals
            .iter()
            .filter(|r| r.error == Some(CoreError::ConflictingRevision))
            .count(),
        1
    );
    assert_eq!(rig.q.job.as_ref().unwrap().request, accepted);
    assert!(close_to(rig.used(), used));
}
