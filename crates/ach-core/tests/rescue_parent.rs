//! ACH-1221 adversarial tests for the typed rescue parent intake. They drive the real `MissionBook` and the real
//! `RescueLedger`; native acknowledgments are synthetic `CommandResult`s. No World, no Cargo-only fixture.
use ach_core::team::rescue::UnknownFact;
use ach_core::team::rescue_authority::{
    CurrentRescueAuthority, RescueAuthorityRefusal, RescueUnitBinding,
};
use ach_core::team::rescue_ledger::{
    CommitOutcome, EffectPhase, EnforceableBudgets, FailureReason, LedgerLimits, LedgerRefusal,
    MissionAck, OriginalOutcome, ReceiptState,
};
use ach_core::team::rescue_parent::*;
use ach_core::*;

use ach_core::team::rescue_evidence::{CapturedRescueEvidence,EvidenceRefusal};
use ach_core::brains::orderly_withdrawal::*;

const FP: u64 = 0xfeed;

fn order() -> MissionOrder {
    let region = Region {
        center: Point2::new(500.0, 500.0),
        radius: 700.0,
    };
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(1000),
        region,
    );
    order.rally = Point2::new(900.0, 500.0);
    order.roster_revision = 1;
    order.success = SuccessCondition::Reach {
        region: Region {
            center: order.rally,
            radius: 100.0,
        },
    };
    order
}

fn cohort() -> Vec<RescueUnitBinding> {
    [(1_u64, 11_u64, 2_u64), (2, 12, 2), (3, 11, 3)]
        .into_iter()
        .map(|(unit, owner, epoch)| RescueUnitBinding {
            unit: UnitId(unit),
            token: OwnershipToken {
                owner: ControllerId(owner),
                epoch,
            },
            platoon: None,
            mission_recipient: ControllerId(10),
        })
        .collect()
}

fn full() -> EnforceableBudgets {
    EnforceableBudgets {
        metal: true,
        energy: true,
    }
}

fn runtime(enforceable: EnforceableBudgets) -> RescueParentRuntime {
    RescueParentRuntime::new(RescueParentConfig {
        enforceable,
        ..RescueParentConfig::default()
    })
    .unwrap()
}

fn response(id: u64, revision: u32, decision: ParentDecision) -> ParentResponse {
    let units = cohort();
    ParentResponse {
        authorization_id: AuthorizationId(id),
        directive_revision: revision,
        assessment_digest: 77,
        parent: ControllerId(2),
        mission: order().key(),
        roster_revision: 1,
        prices: units
            .iter()
            .map(|b| (b.unit, ResourceAmount::new(10.0, 100.0)))
            .collect(),
        cohort: units,
        mission_expires: Tick(1000),
        mission_deadline: Tick(1000),
        evidence_observed_at: Tick(10),
        evidence_expires: Tick(200),
        authorization_expires: Tick(150),
        review_tick: Tick(120),
        decision,
        objective: OriginalObjective {
            success: order().success,
            cohort_retained: true,
        },
        loss_budget: ResourceAmount::new(5.0, 50.0),
    }
}

fn current(now: u64, key: MissionKey, units: Vec<RescueUnitBinding>) -> CurrentRescueAuthority {
    CurrentRescueAuthority {
        now: Tick(now),
        mission: key,
        roster_revision: 1,
        parent: ControllerId(2),
        mission_active: true,
        mission_expires: Tick(1000),
        mission_deadline: Tick(1000),
        evidence_unchanged: true,
        current_cohort: units,
    }
}

struct Harness {
    rt: RescueParentRuntime,
    book: MissionBook,
    units: Vec<RescueUnitBinding>,
    health_delta: u64,
}

impl Harness {
    fn new(enforceable: EnforceableBudgets) -> Self {
        let mut book = MissionBook::default();
        assert_eq!(book.apply(order(), Tick(1)).result, AckResult::Accepted);
        Self {
            rt: runtime(enforceable),
            book,
            units: cohort(),
            health_delta: 0,
        }
    }
    fn active(&self) -> MissionOrder {
        self.book.active().unwrap().clone()
    }
    fn evidence(&self, now:u64) -> Option<CapturedRescueEvidence> {
        let active=self.active();
        let mut snapshot=ActorSnapshot::empty(0,Tick(now),Point2::new(1000.,1000.));
        snapshot.profiles.insert("mobile".into(),UnitProfile {name:"mobile".into(),health:100.,
            cost:ResourceAmount::new(10.,100.),build_time:1.,build_power:0.,speed:10.,range:100.,
            damage:9.,role:UnitRole::Combat,build_options:vec![],combat:CombatProfile::default()});
        for id in 1..=3 {snapshot.units.push(OwnUnit {id:UnitId(id),definition:"mobile".into(),
            position:Point2::new(100.,100.+id as f32*30.),health:100.-self.health_delta as f32,
            max_health:100.,active:true,role:UnitRole::Combat,range:100.,speed:10.});}
        let observed=OrderlyWithdrawal::default().observe_current(&active,&snapshot,
            &[UnitId(1),UnitId(2),UnitId(3)],false,OrderlyWithdrawalMode::Escorted);
        CapturedRescueEvidence::capture_observation(&order(),&active,&snapshot,&observed,&self.units,
            Default::default(),Tick(1000)).ok()
    }
    fn cadence(&mut self, now:u64) -> CadenceOutput {
        let active=self.active();let evidence=self.evidence(now);
        self.rt.cadence(CadenceInput {now:Tick(now),current:current(now,active.key(),self.units.clone()),
            evidence:evidence.as_ref(),consume_response:true,active:&active})
    }
    fn post_bound(&mut self, now:u64,digest:u64,expires:u64) -> Result<(),ParentRefusal> {
        let evidence=self.evidence(now).unwrap().bounded_until(Tick(expires)).unwrap();
        self.rt.post_assessment_bound(Tick(now),digest,evidence)
    }
    fn post(&mut self, now:u64) {self.post_bound(now,77,200).unwrap();}
    /// Submit, consume, apply and acknowledge the mission revision; returns the ticket's after-revision.
    fn accept(&mut self, id: u64, decision: ParentDecision, now: u64) -> u32 {
        self.post(now);
        assert_eq!(
            self.rt.submit(Tick(now), response(id, 1, decision)),
            Ok(SubmitOutcome::Queued)
        );
        let out = self.cadence(now + 1);
        let apply = out.apply.expect("an apply request");
        let ack = self.book.apply(apply.order.clone(), Tick(now + 1));
        assert_eq!(ack.result, AckResult::Accepted);
        assert_eq!(
            self.rt.mission_ack_order(Tick(now + 1), &ack),
            Ok(CommitOutcome::Committed)
        );
        apply.ticket.mission_revision_after
    }
    /// Issue the cancel barrier with proposals 100.. and return them.
    fn issue_barrier(&mut self, now: u64) -> Vec<(UnitId, ProposalId)> {
        let requests = self.rt.take_barrier_requests();
        let issued: Vec<_> = requests
            .iter()
            .enumerate()
            .map(|(i, r)| (r.unit, ProposalId(100 + i as u64)))
            .collect();
        self.rt.barrier_issued(Tick(now), &issued);
        issued
    }
}

fn order_ack(ack:MissionAck) -> OrderAck {
    match ack {
        MissionAck::Accepted(key)=>OrderAck {proposed:key,active_revision:Some(key.revision),result:AckResult::Accepted},
        _=>OrderAck {proposed:order().key(),active_revision:Some(1),result:AckResult::Rejected(CoreError::InvalidInput)},
    }
}

fn ack(proposal: ProposalId, accepted: bool) -> CommandResult {
    CommandResult {
        proposal,
        accepted,
        reason: None,
    }
}

fn stages(rt: &RescueParentRuntime) -> Vec<ParentStage> {
    rt.events().map(|e| e.stage).collect()
}

#[test]
fn continue_runs_every_receipt_through_a_real_mission_ack_and_exact_native_cancel_acks() {
    let mut h = Harness::new(full());
    let after = h.accept(9, ParentDecision::Continue, 10);
    assert_eq!(after, 2);
    assert_eq!(h.book.active().unwrap().revision, 2);
    assert_eq!(
        h.rt.ledger().receipt(EffectPhase::Continue),
        Some(ReceiptState::Committed)
    );
    // Not executed and not reset-ready until the native cancels are acknowledged.
    assert!(h.rt.executed().is_empty());
    let requests = h.rt.take_barrier_requests();
    assert_eq!(requests.len(), 3);
    for (request, binding) in requests.iter().zip(cohort()) {
        assert_eq!(request.unit, binding.unit);
        assert_eq!(request.token, binding.token, "the CAPTURED token, per unit");
    }
    // take_barrier_requests is once-only.
    assert!(h.rt.take_barrier_requests().is_empty());
    let issued: Vec<_> = requests
        .iter()
        .enumerate()
        .map(|(i, r)| (r.unit, ProposalId(100 + i as u64)))
        .collect();
    h.rt.barrier_issued(Tick(11), &issued);
    // Two of three acknowledged: still not ready.
    h.rt.acknowledge(&[ack(ProposalId(100), true), ack(ProposalId(101), true)]);
    h.cadence(12);
    assert!(h.rt.executed().is_empty());
    assert_eq!(
        h.rt.ledger().receipt(EffectPhase::Continue),
        Some(ReceiptState::Committed)
    );
    h.rt.acknowledge(&[ack(ProposalId(102), true)]);
    h.cadence(13);
    assert_eq!(h.rt.executed(), &[AuthorizationId(9)]);
    assert_eq!(
        h.rt.ledger().receipt(EffectPhase::Continue),
        Some(ReceiptState::Executed)
    );
    assert_eq!(
        stages(&h.rt),
        vec![
            ParentStage::AssessmentPosted,
            ParentStage::Submitted,
            ParentStage::Consumed,
            ParentStage::Accepted,
            ParentStage::Prepared,
            ParentStage::Committed,
            ParentStage::BarrierIssued,
            ParentStage::ResetReady,
            ParentStage::Executed,
        ]
    );
    // Repeated cadence and repeated feedback never execute twice or reopen the receipt.
    h.rt.acknowledge(&[ack(ProposalId(100), true)]);
    h.cadence(14);
    h.cadence(15);
    assert_eq!(h.rt.executed().len(), 1);
    // The original whole-cohort promise is untouched: no release, no success state exists.
    assert_eq!(h.rt.original_outcome(), OriginalOutcome::NoRelease);
}

#[test]
fn a_continue_revision_changes_only_the_revision_and_keeps_the_original_goal() {
    let mut h = Harness::new(full());
    let before = h.active();
    h.accept(9, ParentDecision::Continue, 10);
    let mut after = h.active();
    assert_eq!(after.revision, 2);
    after.revision = 1;
    assert_eq!(
        after, before,
        "kind, region, rally, goal, deadline, roster identity are unchanged"
    );
    // The previous revision closes as an ordinary supersession, never as abandonment.
    let closure = h.book.closures().last().unwrap();
    assert_eq!(closure.reason, TerminalReason::Superseded);
}

#[test]
fn a_same_cohort_revision_narrows_only_travel_geometry_inside_the_active_region() {
    let mut h = Harness::new(full());
    let region = Region {
        center: Point2::new(600.0, 500.0),
        radius: 400.0,
    };
    h.accept(
        9,
        ParentDecision::ReviseSameCohort {
            region,
            rally: Point2::new(900.0, 500.0),
        },
        10,
    );
    let active = h.active();
    assert_eq!(active.region, region);
    assert_eq!(
        active.constraints,
        vec![HardConstraint::StayWithin { region }]
    );
    assert_eq!(
        active.success,
        order().success,
        "the Reach goal is the original one"
    );
    assert_eq!(
        h.rt.ledger().receipt(EffectPhase::Replan),
        Some(ReceiptState::Committed)
    );
}

#[test]
fn revisions_that_leave_the_active_region_or_the_goal_are_refused_before_the_ledger_consumes_anything()
 {
    for (region, rally) in [
        // Larger than the active region.
        (
            Region {
                center: Point2::new(500.0, 500.0),
                radius: 900.0,
            },
            Point2::new(900.0, 500.0),
        ),
        // Inside the active region but the goal (a Reach area at 900,500) no longer fits.
        (
            Region {
                center: Point2::new(300.0, 500.0),
                radius: 200.0,
            },
            Point2::new(300.0, 500.0),
        ),
        // Rally outside the new region.
        (
            Region {
                center: Point2::new(600.0, 500.0),
                radius: 400.0,
            },
            Point2::new(100.0, 500.0),
        ),
    ] {
        let mut h = Harness::new(full());
        h.post(10);
        h.rt.submit(
            Tick(10),
            response(9, 1, ParentDecision::ReviseSameCohort { region, rally }),
        )
        .unwrap();
        let out = h.cadence(11);
        assert!(out.apply.is_none());
        assert_eq!(h.rt.ledger().consumed_ids(), 0, "the id was not consumed");
        assert_eq!(h.rt.ledger().rejections(), 0);
        assert!(h.rt.ledger().receipt(EffectPhase::Replan).is_none());
        assert_eq!(h.active().revision, 1);
        assert!(stages(&h.rt).contains(&ParentStage::Refused(ParentRefusal::RevisionInvalid)));
        assert!(!stages(&h.rt).contains(&ParentStage::Accepted));
    }
}

#[test]
fn release_is_refused_at_intake_with_no_mutation_whether_or_not_consent_is_present() {
    let consent = Some(UnknownRiskConsent {
        accepted_unknown: vec![UnknownFact::LossRisk],
    });
    for (consent, expected) in [
        (None, ParentRefusal::ReleaseNeedsConsent),
        (consent, ParentRefusal::ReleaseUnsupported),
    ] {
        let mut h = Harness::new(full());
        h.post(10);
        let release = ParentDecision::Release {
            released: vec![UnitId(1)],
            abandoned_protected: vec![],
            consent,
        };
        assert_eq!(
            h.rt.submit(Tick(10), response(9, 1, release.clone())),
            Err(expected)
        );
        assert_eq!(h.rt.pending_responses(), 0);
        assert!(h.cadence(11).apply.is_none());
        assert_eq!(h.rt.ledger().consumed_ids(), 0);
        assert_eq!(h.rt.ledger().rejections(), 0);
        assert_eq!(h.rt.original_outcome(), OriginalOutcome::NoRelease);
        assert_eq!(h.active().revision, 1);
        // The refusal is sticky: the same id replays as a refusal and never executes.
        assert_eq!(
            h.rt.submit(Tick(12), response(9, 1, release)),
            Err(ParentRefusal::ReplayedAuthorization)
        );
        assert!(h.rt.executed().is_empty());
    }
}

#[test]
fn a_response_that_narrows_the_original_objective_is_refused() {
    let mut h = Harness::new(full());
    h.post(10);
    let mut dropped = response(8, 1, ParentDecision::Continue);
    dropped.objective.cohort_retained = false;
    assert_eq!(
        h.rt.submit(Tick(10), dropped),
        Err(ParentRefusal::ObjectiveNarrowed)
    );
    // A different goal than the active order's.
    let mut other = response(9, 1, ParentDecision::Continue);
    other.objective.success = SuccessCondition::Reach {
        region: Region {
            center: Point2::new(900.0, 500.0),
            radius: 50.0,
        },
    };
    h.rt.submit(Tick(10), other).unwrap();
    assert!(h.cadence(11).apply.is_none());
    assert!(stages(&h.rt).contains(&ParentStage::Refused(ParentRefusal::ObjectiveNarrowed)));
    assert_eq!(h.rt.ledger().consumed_ids(), 0);
}

#[test]
fn duplicate_and_conflicting_submissions_are_deduplicated_by_authorization_id() {
    let mut h = Harness::new(full());
    h.post(10);
    let first = response(9, 1, ParentDecision::Continue);
    assert_eq!(
        h.rt.submit(Tick(10), first.clone()),
        Ok(SubmitOutcome::Queued)
    );
    assert_eq!(
        h.rt.submit(Tick(10), first.clone()),
        Ok(SubmitOutcome::DuplicateIgnored)
    );
    assert_eq!(h.rt.pending_responses(), 1);
    let mut conflicting = first.clone();
    conflicting.review_tick = Tick(121);
    assert_eq!(
        h.rt.submit(Tick(10), conflicting),
        Err(ParentRefusal::ConflictingDuplicate)
    );
    assert_eq!(h.rt.pending_responses(), 1);
    // Consumed once; an identical redelivery is ignored and a changed one still conflicts.
    let out = h.cadence(11);
    assert!(out.apply.is_some());
    assert_eq!(
        h.rt.submit(Tick(11), first.clone()),
        Ok(SubmitOutcome::DuplicateIgnored)
    );
    assert_eq!(h.rt.pending_responses(), 0);
    let mut changed = first;
    changed.loss_budget = ResourceAmount::new(1.0, 1.0);
    assert_eq!(
        h.rt.submit(Tick(11), changed),
        Err(ParentRefusal::ConflictingDuplicate)
    );
    assert_eq!(h.rt.ledger().consumed_ids(), 1);
}

#[test]
fn intake_is_bounded_and_replayed_ids_cannot_reopen_after_the_seen_table_fills() {
    let mut h = Harness::new(full());
    h.post(10);
    for id in 1..=MAX_PENDING_RESPONSES as u64 {
        assert_eq!(
            h.rt.submit(Tick(10), response(id, id as u32, ParentDecision::Continue)),
            Ok(SubmitOutcome::Queued)
        );
    }
    assert_eq!(
        h.rt.submit(Tick(10), response(99, 9, ParentDecision::Continue)),
        Err(ParentRefusal::IntakeFull)
    );
    // The 99 was not stored as seen, so it can be sent again later; refused structural ids fill the table.
    let mut h = Harness::new(full());
    for id in 1..=MAX_SEEN_RESPONSES as u64 {
        let mut bad = response(id, 1, ParentDecision::Continue);
        bad.objective.cohort_retained = false;
        assert_eq!(
            h.rt.submit(Tick(10), bad),
            Err(ParentRefusal::ObjectiveNarrowed)
        );
    }
    assert_eq!(
        h.rt.submit(Tick(10), response(10_000, 1, ParentDecision::Continue)),
        Err(ParentRefusal::SeenFull)
    );
}

#[test]
fn only_the_first_valid_response_is_accepted_and_later_ones_answer_a_satisfied_assessment() {
    let mut h = Harness::new(full());
    h.post(10);
    h.rt.submit(Tick(10), response(1, 1, ParentDecision::Continue))
        .unwrap();
    h.rt.submit(Tick(10), response(2, 2, ParentDecision::Continue))
        .unwrap();
    let out = h.cadence(11);
    assert_eq!(
        out.apply.unwrap().ticket.authorization_id,
        AuthorizationId(1)
    );
    assert!(stages(&h.rt).contains(&ParentStage::Refused(ParentRefusal::NotAwaiting)));
    assert_eq!(h.rt.pending_responses(), 0);
    assert_eq!(h.rt.ledger().consumed_ids(), 1);
}

#[test]
fn a_response_without_an_assessment_in_flight_is_refused_not_stored_for_later() {
    let mut h = Harness::new(full());
    h.rt.submit(Tick(10), response(9, 1, ParentDecision::Continue))
        .unwrap();
    assert!(h.cadence(11).apply.is_none());
    assert!(stages(&h.rt).contains(&ParentStage::Refused(ParentRefusal::NotAwaiting)));
    assert_eq!(h.rt.ledger().rejections(), 0, "the ledger was never asked");
}

fn refused_with(h: &mut Harness, response: ParentResponse, expected: ParentRefusal) {
    h.rt.submit(Tick(10), response).unwrap();
    let out = h.cadence(11);
    assert!(out.apply.is_none());
    assert!(
        stages(&h.rt).contains(&ParentStage::Refused(expected)),
        "{:?}",
        stages(&h.rt)
    );
    assert_eq!(h.rt.ledger().consumed_ids(), 0, "a refusal consumes no id");
    assert!(!h.rt.is_effect_in_flight());
    assert_eq!(h.active().revision, 1, "orders are preserved");
}

#[test]
fn stale_wrong_cohort_token_parent_roster_digest_and_mission_are_refused_before_mutation() {
    let authority = |a: RescueAuthorityRefusal| ParentRefusal::Ledger(LedgerRefusal::Authority(a));

    // A captured token whose epoch no longer matches the live roster.
    let mut h = Harness::new(full());
    h.post(10);
    h.units[1].token.epoch += 1;
    refused_with(
        &mut h,
        response(9, 1, ParentDecision::Continue),
        authority(RescueAuthorityRefusal::EvidenceChanged),
    );

    // A different owner for one unit (a transfer happened).
    let mut h = Harness::new(full());
    h.post(10);
    h.units[0].token.owner = ControllerId(40);
    refused_with(
        &mut h,
        response(9, 1, ParentDecision::Continue),
        authority(RescueAuthorityRefusal::EvidenceChanged),
    );

    // A member of the captured cohort is gone from the live roster.
    let mut h = Harness::new(full());
    h.post(10);
    h.units.pop();
    refused_with(
        &mut h,
        response(9, 1, ParentDecision::Continue),
        authority(RescueAuthorityRefusal::EvidenceChanged),
    );

    // A cohort the parent captured that omits a live member is not the whole cohort.
    let mut h = Harness::new(full());
    h.post(10);
    let mut partial = response(9, 1, ParentDecision::Continue);
    partial.cohort.pop();
    partial.prices.pop();
    refused_with(
        &mut h,
        partial,
        ParentRefusal::Evidence(EvidenceRefusal::Changed),
    );

    // Full-capture currency detects token/cohort changes before ledger assignment diagnostics.
    // Wrong parent.
    let mut h = Harness::new(full());
    h.post(10);
    let mut wrong = response(9, 1, ParentDecision::Continue);
    wrong.parent = ControllerId(11);
    refused_with(
        &mut h,
        wrong,
        authority(RescueAuthorityRefusal::WrongParent),
    );

    // Stale roster revision, as a u64 above u32::MAX is compared exactly.
    let mut h = Harness::new(full());
    h.post(10);
    let mut stale = response(9, 1, ParentDecision::Continue);
    stale.roster_revision = (1_u64 << 32) + 1;
    refused_with(
        &mut h,
        stale,
        ParentRefusal::Evidence(EvidenceRefusal::Changed),
    );

    // Assessment digest of another assessment.
    let mut h = Harness::new(full());
    h.post(10);
    let mut digest = response(9, 1, ParentDecision::Continue);
    digest.assessment_digest = 78;
    refused_with(
        &mut h,
        digest,
        ParentRefusal::Ledger(LedgerRefusal::DigestMismatch),
    );

    // A mission revision that is no longer the active one.
    let mut h = Harness::new(full());
    h.post(10);
    let mut mission = response(9, 1, ParentDecision::Continue);
    mission.mission = MissionKey {
        id: MissionId(7),
        revision: 5,
    };
    refused_with(
        &mut h,
        mission,
        authority(RescueAuthorityRefusal::StaleMission),
    );
}

#[test]
fn a_stale_directive_revision_and_replayed_id_are_refused_after_a_real_acceptance() {
    let mut h = Harness::new(full());
    h.accept(9, ParentDecision::Continue, 10);
    // Finish the barrier so the ledger is free, then expire the review so a new round is possible.
    let issued = h.issue_barrier(11);
    h.rt.acknowledge(
        &issued
            .iter()
            .map(|(_, p)| ack(*p, true))
            .collect::<Vec<_>>(),
    );
    h.cadence(12);
    assert_eq!(h.rt.executed().len(), 1);
    h.cadence(120); // review due: spends the id, frees the ledger
    h.post_bound(121, 77, 200).unwrap();
    // Same id is a replay; an older directive revision is stale; both are refused with no new effect.
    let mut replay = response(9, 3, ParentDecision::Continue);
    replay.mission = h.active().key();
    h.rt.submit(Tick(121), replay).unwrap_err();
    let mut stale = response(10, 1, ParentDecision::Continue);
    stale.mission = h.active().key();
    stale.evidence_observed_at = Tick(121);
    stale.authorization_expires = Tick(150);
    h.rt.submit(Tick(121), stale).unwrap();
    let out = h.cadence(122);
    assert!(out.apply.is_none());
    assert!(
        stages(&h.rt).contains(&ParentStage::Refused(ParentRefusal::Ledger(
            LedgerRefusal::StaleDirectiveRevision
        )))
    );
    assert_eq!(h.rt.executed().len(), 1);
}

#[test]
fn changed_evidence_expired_windows_and_unsupported_budgets_refuse_without_consuming_the_id() {
    // Current legal health differs from the complete evidence the assessment pinned.
    let mut h = Harness::new(full());
    h.post(10);
    h.health_delta = 1;
    refused_with(
        &mut h,
        response(9, 1, ParentDecision::Continue),
        ParentRefusal::Ledger(LedgerRefusal::Authority(
            RescueAuthorityRefusal::EvidenceChanged,
        )),
    );

    // The authorization window already ended when the cadence runs.
    let mut h = Harness::new(full());
    h.post(10);
    let mut late = response(9, 1, ParentDecision::Continue);
    late.authorization_expires = Tick(11);
    late.review_tick = Tick(11);
    h.rt.submit(Tick(10), late).unwrap();
    assert!(h.cadence(11).apply.is_none());
    assert_eq!(h.rt.ledger().consumed_ids(), 0);

    // Default configuration enforces nothing: a priced cohort fails explicitly instead of discarding the bound.
    let mut h = Harness::new(EnforceableBudgets::default());
    h.post(10);
    h.rt.submit(Tick(10), response(9, 1, ParentDecision::Continue))
        .unwrap();
    assert!(h.cadence(11).apply.is_none());
    assert!(stages(&h.rt).iter().any(|s| matches!(
        s,
        ParentStage::Refused(ParentRefusal::Ledger(LedgerRefusal::UnsupportedConstraint(
            _
        )))
    )));
    assert_eq!(h.rt.ledger().consumed_ids(), 0);
    assert!(h.rt.executed().is_empty());
}

#[test]
fn incomplete_pricing_is_refused_rather_than_priced_as_free() {
    let mut h = Harness::new(full());
    h.post(10);
    let mut free = response(9, 1, ParentDecision::Continue);
    free.prices.pop();
    refused_with(
        &mut h,
        free,
        ParentRefusal::SourcePriceMismatch,
    );
}

#[test]
fn a_rejected_or_mismatched_mission_ack_tombstones_the_effect_and_starts_no_barrier() {
    for rejected in [true, false] {
        let mut h = Harness::new(full());
        h.post(10);
        h.rt.submit(Tick(10), response(9, 1, ParentDecision::Continue))
            .unwrap();
        let apply = h.cadence(11).apply.unwrap();
        let ack = if rejected {
            MissionAck::Rejected
        } else {
            MissionAck::Accepted(MissionKey {
                id: MissionId(7),
                revision: 9,
            })
        };
        assert_eq!(
            h.rt.mission_ack_order(Tick(11), &order_ack(ack)),
            Ok(CommitOutcome::Tombstoned)
        );
        assert!(h.rt.take_barrier_requests().is_empty());
        assert!(!h.rt.is_effect_in_flight());
        assert_eq!(
            h.rt.ledger().tombstoned(apply.ticket.authorization_id),
            Some(FailureReason::MissionNotAcknowledged)
        );
        assert!(h.rt.executed().is_empty());
        assert_eq!(
            h.active().revision,
            1,
            "this test never applied the revision"
        );
        // The failed id cannot be retried.
        assert_eq!(
            h.rt.submit(Tick(12), response(9, 1, ParentDecision::Continue)),
            Ok(SubmitOutcome::DuplicateIgnored)
        );
        assert_eq!(h.rt.pending_responses(), 0);
    }
}

#[test]
fn a_mission_ack_from_a_later_step_or_without_a_prepared_effect_is_refused() {
    let mut h = Harness::new(full());
    assert!(h.rt.mission_ack_order(Tick(11), &order_ack(MissionAck::Rejected)).is_err());
    h.post(10);
    h.rt.submit(Tick(10), response(9, 1, ParentDecision::Continue))
        .unwrap();
    let apply = h.cadence(11).apply.unwrap();
    // The host never acknowledged in the preparing step; the next cadence fails the effect.
    h.cadence(12);
    assert!(!h.rt.is_effect_in_flight());
    assert_eq!(
        h.rt.ledger().tombstoned(apply.ticket.authorization_id),
        Some(FailureReason::MissionNotAcknowledged)
    );
    assert!(
        h.rt.mission_ack_order(Tick(12), &order_ack(MissionAck::Accepted(apply.ticket.mission_before)))
            .is_err()
    );
}

#[test]
fn a_rejected_native_reset_fails_closed_quarantines_the_unacknowledged_units_and_never_executes() {
    let mut h = Harness::new(full());
    h.accept(9, ParentDecision::Continue, 10);
    let issued = h.issue_barrier(11);
    h.rt.acknowledge(&[
        ack(issued[0].1, true),
        ack(issued[1].1, false),
        // A later conflicting answer for the rejected proposal cannot repair it.
        ack(issued[1].1, true),
    ]);
    h.cadence(12);
    assert!(h.rt.executed().is_empty());
    assert!(!h.rt.is_effect_in_flight());
    assert_eq!(
        h.rt.ledger().tombstoned(AuthorizationId(9)),
        Some(FailureReason::ResetFailed)
    );
    let quarantined: Vec<_> = h.rt.quarantined().iter().copied().collect();
    assert_eq!(quarantined, vec![UnitId(2), UnitId(3)]);
    assert!(stages(&h.rt).contains(&ParentStage::Failed(FailureReason::ResetFailed)));
    assert!(!stages(&h.rt).contains(&ParentStage::Executed));
    // The goal and the whole cohort are unchanged by a failed barrier.
    assert_eq!(h.rt.original_outcome(), OriginalOutcome::NoRelease);
    assert_eq!(h.active().success, order().success);
}

#[test]
fn missing_or_late_native_acks_time_out_and_unknown_proposals_are_ignored() {
    let mut h = Harness::new(full());
    h.accept(9, ParentDecision::Continue, 10);
    let issued = h.issue_barrier(11);
    // Acks for proposals the barrier did not issue, and an ack for one unit only.
    h.rt.acknowledge(&[ack(ProposalId(555), true), ack(issued[0].1, true)]);
    h.cadence(30);
    assert!(h.rt.is_effect_in_flight());
    // 30 ticks after the commit (tick 11): the barrier is late.
    h.cadence(41);
    assert!(!h.rt.is_effect_in_flight());
    assert_eq!(
        h.rt.ledger().tombstoned(AuthorizationId(9)),
        Some(FailureReason::EffectDeadline)
    );
    assert!(h.rt.executed().is_empty());
    let quarantined: Vec<_> = h.rt.quarantined().iter().copied().collect();
    assert_eq!(quarantined, vec![UnitId(2), UnitId(3)]);
    // A very late ack after failure changes nothing.
    h.rt.acknowledge(&[ack(issued[1].1, true), ack(issued[2].1, true)]);
    h.cadence(42);
    assert!(h.rt.executed().is_empty());
}

#[test]
fn units_never_reported_as_issued_cannot_become_reset_ready() {
    let mut h = Harness::new(full());
    h.accept(9, ParentDecision::Continue, 10);
    let requests = h.rt.take_barrier_requests();
    // The host issued a cancel for only one unit and for a unit that is not in the cohort.
    h.rt.barrier_issued(
        Tick(11),
        &[
            (requests[0].unit, ProposalId(100)),
            (UnitId(99), ProposalId(101)),
        ],
    );
    h.rt.acknowledge(&[ack(ProposalId(100), true), ack(ProposalId(101), true)]);
    h.cadence(12);
    assert!(h.rt.executed().is_empty());
    assert!(h.rt.is_effect_in_flight());
}

#[test]
fn authority_changes_during_the_barrier_fail_closed_even_if_every_ack_arrived() {
    for mutate in 0..3 {
        let mut h = Harness::new(full());
        h.accept(9, ParentDecision::Continue, 10);
        let issued = h.issue_barrier(11);
        h.rt.acknowledge(
            &issued
                .iter()
                .map(|(_, p)| ack(*p, true))
                .collect::<Vec<_>>(),
        );
        match mutate {
            0 => h.units[2].token.epoch += 1, // ownership changed (a transfer or reset)
            1 => h.health_delta += 1,                   // evidence changed
            _ => {
                h.units.pop(); // a member disappeared
            }
        }
        h.cadence(12);
        assert!(h.rt.executed().is_empty(), "mutation {mutate}");
        assert!(!h.rt.is_effect_in_flight());
        assert!(stages(&h.rt).contains(&ParentStage::AuthorityLost));
        assert!(!stages(&h.rt).contains(&ParentStage::Executed));
    }
}

#[test]
fn an_absent_parent_times_out_once_preserves_the_orders_and_stays_finite() {
    let mut h = Harness::new(full());
    h.rt = RescueParentRuntime::new(RescueParentConfig {
        limits: LedgerLimits {
            max_rounds: 2,
            pending_ticks: 40,
            ..LedgerLimits::default()
        },
        enforceable: full(),
        ..RescueParentConfig::default()
    })
    .unwrap();
    let before = h.active();
    h.post(10);
    // While waiting, nothing is applied and no second assessment is allowed.
    assert!(h.cadence(20).apply.is_none());
    assert_eq!(
        h.post_bound(20, 78, 200),
        Err(ParentRefusal::Busy)
    );
    assert!(h.cadence(50).apply.is_none());
    assert!(stages(&h.rt).contains(&ParentStage::PendingTimedOut));
    assert_eq!(h.active(), before, "the original orders were never touched");
    assert_eq!(h.rt.original_outcome(), OriginalOutcome::NoRelease);
    // The round stays charged: a second round is allowed and the third is refused.
    h.post(60);
    h.cadence(120);
    assert_eq!(
        h.post_bound(121, 79, 300),
        Err(ParentRefusal::Ledger(LedgerRefusal::RoundsExhausted))
    );
    assert!(h.rt.executed().is_empty());
}

#[test]
fn a_response_arriving_after_the_pending_window_is_refused_not_applied() {
    let mut h = Harness::new(full());
    h.post(10);
    h.rt.submit(Tick(99), response(9, 1, ParentDecision::Continue))
        .unwrap();
    // pending_ticks default 90: the window closed at tick 100.
    assert!(h.cadence(100).apply.is_none());
    assert_eq!(h.active().revision, 1);
    assert!(h.rt.executed().is_empty());
}

#[test]
fn only_one_effect_is_in_flight_and_a_new_assessment_waits_for_it() {
    let mut h = Harness::new(full());
    h.accept(9, ParentDecision::Continue, 10);
    assert_eq!(
        h.post_bound(12, 80, 200),
        Err(ParentRefusal::Busy)
    );
}

#[test]
fn diagnostics_are_a_bounded_ring() {
    let mut h = Harness::new(full());
    for tick in 0..(MAX_PARENT_EVENTS as u64 + 10) {
        // Each duplicate submission logs one event.
        if tick == 0 {
            h.post(1);
            h.rt.submit(Tick(1), response(9, 1, ParentDecision::Continue))
                .unwrap();
        }
        let _ =
            h.rt.submit(Tick(2), response(9, 1, ParentDecision::Continue));
    }
    assert_eq!(h.rt.events().count(), MAX_PARENT_EVENTS);
    assert!(h.rt.events_dropped() > 0);
}

#[test]
fn mission_ack_mapping_never_treats_duplicate_or_rejected_as_acceptance() {
    let key = MissionKey {
        id: MissionId(7),
        revision: 2,
    };
    let make = |result, active| OrderAck {
        proposed: key,
        active_revision: active,
        result,
    };
    assert_eq!(
        mission_ack_from(&make(AckResult::Accepted, Some(2))),
        MissionAck::Accepted(key)
    );
    assert_eq!(
        mission_ack_from(&make(AckResult::Accepted, Some(1))),
        MissionAck::Rejected
    );
    assert_eq!(
        mission_ack_from(&make(AckResult::Duplicate, Some(2))),
        MissionAck::Rejected
    );
    assert_eq!(
        mission_ack_from(&make(
            AckResult::Rejected(CoreError::StaleRevision),
            Some(1)
        )),
        MissionAck::Rejected
    );
}

#[test]
fn revised_order_refuses_release_and_revision_overflow_and_never_mutates_the_active_order() {
    let active = order();
    assert_eq!(
        revised_order(
            &active,
            &ParentDecision::Release {
                released: vec![UnitId(1)],
                abandoned_protected: vec![],
                consent: None
            },
            Tick(5)
        ),
        Err(ParentRefusal::ReleaseUnsupported)
    );
    let mut maxed = order();
    maxed.revision = u32::MAX;
    assert_eq!(
        revised_order(&maxed, &ParentDecision::Continue, Tick(5)),
        Err(ParentRefusal::RevisionInvalid)
    );
    assert_eq!(active, order());
    // An expired active order cannot be revised.
    assert_eq!(
        revised_order(&active, &ParentDecision::Continue, Tick(1000)),
        Err(ParentRefusal::RevisionInvalid)
    );
}

#[test]
fn all_acks_first_seen_at_or_after_the_barrier_deadline_never_execute() {
    for now in [41, 42] {
        let mut h = Harness::new(full());
        h.accept(9, ParentDecision::Continue, 10);
        let issued = h.issue_barrier(11);
        h.rt.acknowledge(
            &issued
                .iter()
                .map(|(_, p)| ack(*p, true))
                .collect::<Vec<_>>(),
        );
        h.cadence(now);
        assert!(
            h.rt.executed().is_empty(),
            "late complete ACK batch at {now} executed"
        );
        assert_eq!(
            h.rt.ledger().tombstoned(AuthorizationId(9)),
            Some(FailureReason::EffectDeadline)
        );
    }
}

#[test]
fn oversized_responses_are_rejected_before_retaining_their_payloads() {
    for prices in [false, true] {
        let mut rt = runtime(full());
        let mut r = response(9, 1, ParentDecision::Continue);
        if prices {
            r.prices = vec![r.prices[0]; 129];
        } else {
            r.cohort = vec![r.cohort[0]; 129];
        }
        assert_eq!(
            rt.submit(Tick(10), r),
            Err(ParentRefusal::Ledger(LedgerRefusal::CohortTooLarge))
        );
        assert_eq!(rt.pending_responses(), 0);
    }
}

#[test]
fn revision_refuses_non_withdraw_or_non_arrival_goals() {
    let mut active = order();
    active.kind = MissionKind::Raid;
    assert_eq!(
        revised_order(&active, &ParentDecision::Continue, Tick(10)),
        Err(ParentRefusal::WrongMission)
    );
    active = order();
    active.success = SuccessCondition::Attrition {
        region: active.region,
        min_enemy_losses: 1,
    };
    assert_eq!(
        revised_order(&active, &ParentDecision::Continue, Tick(10)),
        Err(ParentRefusal::WrongMission)
    );
}

#[test]
fn quarantine_and_in_flight_barriers_gate_tactical_generation_for_the_exact_units() {
    let mut h = Harness::new(full());
    for unit in [UnitId(1), UnitId(2), UnitId(3), UnitId(99)] {
        assert!(!h.rt.tactics_gated(unit));
    }
    h.post(10);
    h.rt.submit(Tick(10), response(9, 1, ParentDecision::Continue))
        .unwrap();
    let apply = h.cadence(11).apply.unwrap();
    // Gate before even asking MissionBook to apply the destination change.
    for unit in [UnitId(1), UnitId(2), UnitId(3)] {
        assert!(h.rt.tactics_gated(unit));
    }
    assert!(!h.rt.tactics_gated(UnitId(99)));
    let ack = h.book.apply(apply.order, Tick(11));
    h.rt.mission_ack_order(Tick(11), &ack).unwrap();
    let issued = h.issue_barrier(11);
    h.rt.acknowledge(&[
        ack_command(issued[0].1, true),
        ack_command(issued[1].1, false),
    ]);
    h.cadence(12);
    assert!(
        !h.rt.tactics_gated(UnitId(1)),
        "acknowledged member is outside quarantine"
    );
    assert!(h.rt.tactics_gated(UnitId(2)));
    assert!(h.rt.tactics_gated(UnitId(3)));
}

fn ack_command(proposal: ProposalId, accepted: bool) -> CommandResult {
    ack(proposal, accepted)
}

#[test]
fn legacy_unbound_post_and_reduced_ack_cannot_grant_authority() {
    let mut h=Harness::new(full());
    assert_eq!(h.rt.post_assessment(Tick(10),77,Tick(200),FP),Err(ParentRefusal::UnboundAssessment));
    assert_eq!(h.rt.ledger().rounds(),0);
    h.post(10);h.rt.submit(Tick(10),response(9,1,ParentDecision::Continue)).unwrap();
    let apply=h.cadence(11).apply.unwrap();
    assert!(h.rt.mission_ack(Tick(11),MissionAck::Accepted(apply.order.key())).is_err());
    assert!(h.rt.take_barrier_requests().is_empty());assert!(h.rt.executed().is_empty());
}

#[test]
fn accepted_evidence_is_not_forgotten_after_execution_before_review() {
    let mut h=Harness::new(full());h.accept(9,ParentDecision::Continue,10);
    let issued=h.issue_barrier(11);h.rt.acknowledge(&issued.iter().map(|(_,p)|ack(*p,true)).collect::<Vec<_>>());
    h.cadence(12);assert_eq!(h.rt.executed(),&[AuthorizationId(9)]);assert!(h.rt.ledger().is_accepted());
    h.health_delta+=1;h.cadence(13);assert!(!h.rt.ledger().is_accepted());
    assert!(stages(&h.rt).contains(&ParentStage::AuthorityLost));
}

#[test]
fn missing_or_stale_current_capture_cannot_execute_a_fully_acked_barrier() {
    for stale in [false,true] {
        let mut h=Harness::new(full());h.accept(9,ParentDecision::Continue,10);
        let issued=h.issue_barrier(11);h.rt.acknowledge(&issued.iter().map(|(_,p)|ack(*p,true)).collect::<Vec<_>>());
        let active=h.active();let evidence=if stale {h.evidence(11)} else {None};
        h.rt.cadence(CadenceInput {now:Tick(12),current:current(12,active.key(),h.units.clone()),
            evidence:evidence.as_ref(),consume_response:true,active:&active});
        assert!(h.rt.executed().is_empty());assert!(!h.rt.ledger().is_accepted());
    }
}
