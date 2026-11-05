use super::*;
use crate::brains::orderly_withdrawal::{OrderlyWithdrawalReport, WithdrawalRole};
use crate::team::rescue_parent::{OriginalObjective, ParentDecision};
use std::collections::BTreeMap;

struct Fixture {
    evidence: CapturedRescueEvidence,
    book: MissionBook,
    assignments: TeamAssignments,
    roster: Roster,
    response: ParentResponse,
}
fn fixture() -> Fixture {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(root.join("examples/bar-opening/wind-inputs/catalog.json"))
            .unwrap(),
    )
    .unwrap();
    let region = Region {
        center: Point2::new(250., 250.),
        radius: 300.,
    };
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(300),
        region,
    );
    order.roster_revision = u64::from(u32::MAX) + 2;
    order.success = SuccessCondition::Reach {
        region: Region {
            center: Point2::new(100., 100.),
            radius: 20.,
        },
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(500., 500.));
    let mut roster = Roster::default();
    let mut assignments = TeamAssignments::default();
    assignments
        .bind_controller(order.recipient, Some(PlatoonId(1)))
        .unwrap();
    let mut cohort = vec![];
    let mut prices = vec![];
    for (id, name) in [(1, "armpw"), (2, "armwar")] {
        let d = &catalog["unit_catalog"][name];
        let cost = ResourceAmount::new(
            d["metal_cost"].as_f64().unwrap(),
            d["energy_cost"].as_f64().unwrap(),
        );
        let health = d["health"].as_f64().unwrap() as f32;
        snapshot.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                cost,
                health,
                build_time: 1.,
                build_power: 0.,
                speed: 50.,
                range: 100.,
                damage: 10.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 5.,
                    ..Default::default()
                },
            },
        );
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position: Point2::new(110. + id as f32, 100.),
            health,
            max_health: health,
            active: true,
            role: UnitRole::Combat,
            range: 100.,
            speed: 50.,
        });
        let owner = ControllerId(10 + id);
        assignments
            .bind_controller(owner, Some(PlatoonId(1)))
            .unwrap();
        roster.insert(UnitId(id), owner, UnitRole::Combat).unwrap();
        assignments
            .register(UnitId(id), Some(PlatoonId(1)), &roster)
            .unwrap();
        cohort.push(RescueUnitBinding {
            unit: UnitId(id),
            token: roster.token(UnitId(id)).unwrap(),
            platoon: Some(PlatoonId(1)),
            mission_recipient: order.recipient,
        });
        prices.push((UnitId(id), cost));
    }
    let total = prices
        .iter()
        .fold(ResourceAmount::default(), |sum, (_, p)| sum.plus(*p));
    order.max_expected_loss_metal = total.metal;
    let report = OrderlyWithdrawalReport {
        mission: Some(order.key()),
        tick: Tick(10),
        active: true,
        roles: BTreeMap::from([
            (UnitId(1), WithdrawalRole::Protected),
            (UnitId(2), WithdrawalRole::Escort),
        ]),
        ..Default::default()
    };
    let evidence = CapturedRescueEvidence::capture(
        &order,
        &order,
        &snapshot,
        &report,
        &cohort,
        Default::default(),
        Tick(100),
    )
    .unwrap();
    let mut book = MissionBook::with_recipient(order.recipient);
    assert_eq!(
        book.apply(order.clone(), Tick(10)).result,
        AckResult::Accepted
    );
    let response = ParentResponse {
        authorization_id: AuthorizationId(1),
        directive_revision: 1,
        assessment_digest: 11,
        parent: order.parent,
        mission: order.key(),
        roster_revision: order.roster_revision,
        cohort,
        mission_expires: order.expires,
        mission_deadline: order.deadline,
        evidence_observed_at: Tick(10),
        evidence_expires: Tick(100),
        authorization_expires: Tick(80),
        review_tick: Tick(70),
        decision: ParentDecision::Continue,
        objective: OriginalObjective {
            success: order.success,
            cohort_retained: true,
        },
        prices,
        loss_budget: total,
    };
    Fixture {
        evidence,
        book,
        assignments,
        roster,
        response,
    }
}
fn seal(f: &Fixture) -> OriginalRescueObligation {
    OriginalRescueObligation::seal(&f.evidence, &f.book, &f.assignments, &f.roster, Tick(10))
        .unwrap()
}
fn check(s: &OriginalRescueObligation, f: &Fixture) -> Result<(), ObligationRefusal> {
    s.validate_round(
        &f.evidence,
        &f.book,
        &f.assignments,
        &f.roster,
        &f.response,
        Tick(10),
    )
}

#[test]
fn actual_source_prices_form_one_immutable_separate_resource_basis_across_authorizations() {
    let mut f = fixture();
    let s = seal(&f);
    assert_eq!(s.total(), ResourceAmount::new(324., 4000.));
    assert_eq!(check(&s, &f), Ok(()));
    for id in 2..=20 {
        f.response.authorization_id = AuthorizationId(id);
        f.response.directive_revision = id as u32;
        assert_eq!(check(&s, &f), Ok(()));
        assert_eq!(s.total(), ResourceAmount::new(324., 4000.));
        assert_eq!(s.original(), f.evidence.original());
    }
    assert_eq!(f.assignments.history().len(), 0);
    assert_eq!(f.book.active(), Some(s.original()));
}
#[test]
fn every_smaller_or_larger_budget_component_refuses_without_tolerance() {
    let mut f = fixture();
    let s = seal(&f);
    let total = s.total();
    for bad in [
        ResourceAmount::new(total.metal - 0.0000001, total.energy),
        ResourceAmount::new(total.metal, total.energy - 0.0000001),
        ResourceAmount::new(total.metal, 0.),
        ResourceAmount::new(total.metal + 1., total.energy),
        ResourceAmount::new(total.metal, total.energy + 1.),
    ] {
        f.response.loss_budget = bad;
        assert_eq!(
            check(&s, &f),
            Err(ObligationRefusal::BudgetNotExactFullReplacement)
        );
        assert_eq!(s.total(), total);
    }
}
#[test]
fn source_repricing_definition_substitution_and_missing_price_do_not_reopen_capacity() {
    for change in 0..4 {
        let mut f = fixture();
        let s = seal(&f);
        match change {
            0 => {
                f.evidence
                    .substance
                    .snapshot
                    .profiles
                    .get_mut("armpw")
                    .unwrap()
                    .cost
                    .metal -= 1.
            }
            1 => f.evidence.substance.snapshot.units[0].definition = "armwar".into(),
            2 => {
                f.evidence.substance.snapshot.profiles.remove("armpw");
            }
            _ => f.response.prices[0].1.energy -= 1.,
        }
        assert_eq!(
            check(&s, &f),
            Err(ObligationRefusal::SourcePricesChanged),
            "change {change}"
        );
        assert_eq!(s.total(), ResourceAmount::new(324., 4000.));
    }
}
#[test]
fn late_new_member_stale_epoch_or_wrong_registered_source_refuses_the_dispatch_population() {
    for change in 0..3 {
        let mut f = fixture();
        let s = seal(&f);
        match change {
            0 => {
                f.roster
                    .insert(UnitId(3), ControllerId(11), UnitRole::Combat)
                    .unwrap();
                f.assignments
                    .register(UnitId(3), Some(PlatoonId(1)), &f.roster)
                    .unwrap();
            }
            1 => {
                let token = f.roster.token(UnitId(1)).unwrap();
                f.roster
                    .transfer(UnitId(1), token, ControllerId(12), Tick(10))
                    .unwrap();
            }
            _ => {
                f.assignments
                    .bind_controller(ControllerId(99), Some(PlatoonId(2)))
                    .unwrap();
                let token = f.roster.token(UnitId(1)).unwrap();
                f.assignments
                    .transfer(
                        UnitId(1),
                        token,
                        Some(PlatoonId(2)),
                        ControllerId(99),
                        Tick(10),
                        &mut f.roster,
                    )
                    .unwrap();
            }
        }
        assert_eq!(
            s.validate_population(&f.book, &f.assignments, &f.roster, Tick(10)),
            Err(ObligationRefusal::PopulationChanged)
        );
    }
}
#[test]
fn zero_original_mission_cap_and_changed_cap_goal_or_authority_stay_refused() {
    let mut f = fixture();
    let mut order = f.evidence.active().clone();
    order.max_expected_loss_metal = 0.;
    order.revision += 1;
    assert_eq!(
        f.book.apply(order.clone(), Tick(10)).result,
        AckResult::Accepted
    );
    f.evidence.substance.original = order.clone();
    f.evidence.substance.active = order;
    assert_eq!(
        OriginalRescueObligation::seal(&f.evidence, &f.book, &f.assignments, &f.roster, Tick(10))
            .err(),
        Some(ObligationRefusal::MissionCap)
    );
    for change in 0..5 {
        let mut f = fixture();
        let s = seal(&f);
        let mut order = f.evidence.active().clone();
        order.revision += 1;
        match change {
            0 => order.max_expected_loss_metal += 1.,
            1 => {
                order.success = SuccessCondition::Reach {
                    region: order.region,
                }
            }
            2 => order.roster_revision += 1,
            3 => order.expires = Tick(400),
            _ => order.region.radius += 1.,
        };
        if change == 4 {
            order.constraints = vec![HardConstraint::StayWithin {
                region: order.region,
            }];
        }
        assert_eq!(
            f.book.apply(order.clone(), Tick(10)).result,
            AckResult::Accepted
        );
        f.evidence.substance.active = order;
        assert_eq!(
            check(&s, &f),
            Err(ObligationRefusal::OriginalScopeChanged),
            "change {change}"
        );
    }
}
#[test]
fn acknowledged_narrowing_can_preserve_scope_but_never_proves_exact_physical_currency() {
    let mut f = fixture();
    let s = seal(&f);
    let old = f.evidence.clone();
    let mut order = f.evidence.active().clone();
    order.revision += 1;
    order.region.radius -= 10.;
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    assert_eq!(
        f.book.apply(order.clone(), Tick(10)).result,
        AckResult::Accepted
    );
    f.evidence.substance.active = order.clone();
    f.evidence.substance.withdrawal.mission = Some(order.key());
    f.response.mission = order.key();
    assert_eq!(check(&s, &f), Ok(()));
    f.evidence.substance.snapshot.units[0].position.x += 1.;
    f.evidence.substance.snapshot.units[0].health -= 1.;
    assert_eq!(
        check(&s, &f),
        Ok(()),
        "replacement scope is not full evidence currency"
    );
    assert_eq!(
        old.revalidate(&f.evidence, Tick(10)),
        Err(EvidenceRefusal::Changed)
    );
    assert_eq!(s.original().success, old.original().success);
    assert_eq!(s.total(), ResourceAmount::new(324., 4000.));
}
#[test]
fn stale_terminal_unsupported_or_reduced_original_inputs_do_not_create_a_seal() {
    for change in 0..4 {
        let mut f = fixture();
        match change {
            0 => f.evidence.expires = Tick(10),
            1 => {
                f.book
                    .report(MissionReport::status(
                        f.evidence.active().key(),
                        MissionStatus::Completed,
                    ))
                    .unwrap();
            }
            2 => f
                .evidence
                .substance
                .original
                .constraints
                .push(HardConstraint::Preserve { unit: UnitId(1) }),
            _ => {
                f.evidence.substance.cohort.pop();
            }
        }
        assert!(
            OriginalRescueObligation::seal(
                &f.evidence,
                &f.book,
                &f.assignments,
                &f.roster,
                Tick(10)
            )
            .is_err()
        );
    }
}

#[test]
fn absent_or_dead_member_never_discounts_original_replacement_and_oversized_rounds_refuse() {
    let mut f = fixture();
    let s = seal(&f);
    let total = s.total();
    for dead in [false, true] {
        let mut snapshot = f.evidence.substance.snapshot.clone();
        snapshot.tick = Tick(10);
        if dead {
            snapshot.units[0].health = 0.;
        } else {
            snapshot.units.remove(0);
        }
        let mut report = f.evidence.substance.withdrawal.clone();
        report.tick = Tick(10);
        assert!(
            CapturedRescueEvidence::capture(
                s.original(),
                s.original(),
                &snapshot,
                &report,
                f.evidence.cohort(),
                Default::default(),
                Tick(100)
            )
            .is_err()
        );
        assert_eq!(s.total(), total);
    }
    f.response.cohort.resize(129, f.response.cohort[0]);
    assert_eq!(check(&s, &f), Err(ObligationRefusal::Bound));
}

fn split_orders(f: &Fixture) -> (MissionOrder, MissionOrder) {
    let mut child = f.evidence.active().clone();
    child.id = MissionId(80);
    child.recipient = ControllerId(80);
    child.revision = 1;
    child.roster_revision += 1;
    child.issued = Tick(10);
    child.expires = Tick(80);
    child.deadline = Tick(70);
    child.rally = Point2::new(200., 200.);
    child.max_expected_loss_metal = 270.;
    child.success = SuccessCondition::Reach {
        region: Region {
            center: child.rally,
            radius: 30.,
        },
    };
    let mut residual = child.clone();
    residual.id = MissionId(81);
    residual.recipient = ControllerId(81);
    residual.rally = f.evidence.active().rally;
    residual.max_expected_loss_metal = 54.;
    residual.success = f.evidence.original().success.clone();
    (child, residual)
}
fn release_response(f: &mut Fixture) {
    use crate::team::{rescue::UnknownFact::*, rescue_parent::UnknownRiskConsent};
    f.response.decision = ParentDecision::Release {
        released: vec![UnitId(2)],
        abandoned_protected: vec![UnitId(1)],
        consent: Some(UnknownRiskConsent {
            accepted_unknown: vec![
                PursuerForce,
                PursuerPosition,
                PathSafety,
                DestinationSupport,
                SupportArrival,
                EscapeBounds,
                LossRisk,
                LossValue,
            ],
        }),
    };
}
#[test]
fn named_split_preserves_original_names_prices_and_requires_explicit_residual_orders() {
    let mut f = fixture();
    let s = seal(&f);
    release_response(&mut f);
    let (child, residual) = split_orders(&f);
    let before = f.roster.records();
    let plan = s
        .prepare_named_split(
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            &f.response,
            child.clone(),
            residual.clone(),
            Tick(10),
        )
        .unwrap();
    assert_eq!(
        plan.released()
            .iter()
            .map(|u| u.binding.unit)
            .collect::<Vec<_>>(),
        vec![UnitId(2)]
    );
    assert_eq!(
        plan.retained()
            .iter()
            .map(|u| u.binding.unit)
            .collect::<Vec<_>>(),
        vec![UnitId(1)]
    );
    assert_eq!(plan.abandoned_value(), ResourceAmount::new(54., 900.));
    assert_eq!(plan.original(), s.original());
    assert_eq!(plan.child(), &child);
    assert_eq!(plan.residual(), &residual);
    assert_eq!(f.roster.records(), before);
    assert!(f.assignments.history().is_empty());
    assert_eq!(f.book.closures(), &[]);
    assert_eq!(
        plan.revalidate(
            &s,
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            Tick(10)
        ),
        Ok(())
    );
    f.roster
        .transfer(
            UnitId(2),
            f.response.cohort[1].token,
            ControllerId(99),
            Tick(10),
        )
        .unwrap();
    assert!(
        plan.revalidate(
            &s,
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            Tick(10)
        )
        .is_err()
    );
}
#[test]
fn split_refusals_leave_every_authoritative_object_unchanged() {
    for malformed in 0..12 {
        let mut f = fixture();
        let s = seal(&f);
        release_response(&mut f);
        let (mut child, mut residual) = split_orders(&f);
        match malformed {
            0 => {
                if let ParentDecision::Release { released, .. } = &mut f.response.decision {
                    released.push(UnitId(2));
                }
            }
            1 => {
                if let ParentDecision::Release {
                    abandoned_protected,
                    ..
                } = &mut f.response.decision
                {
                    abandoned_protected.clear();
                }
            }
            2 => {
                if let ParentDecision::Release { released, .. } = &mut f.response.decision {
                    *released = vec![UnitId(1)];
                }
            }
            3 => {
                if let ParentDecision::Release { consent, .. } = &mut f.response.decision {
                    *consent = None;
                }
            }
            4 => child.id = f.evidence.original().id,
            5 => residual.id = child.id,
            6 => child.deadline = Tick(81),
            7 => child.max_expected_loss_metal += 1.,
            8 => residual.success = child.success.clone(),
            9 => child.roster_revision = f.evidence.original().roster_revision,
            10 => child.parent = ControllerId(99),
            _ => {
                if let ParentDecision::Release {
                    consent: Some(consent),
                    ..
                } = &mut f.response.decision
                {
                    consent.accepted_unknown.pop();
                }
            }
        }
        let before = f.roster.records();
        let original = f.book.active().cloned();
        assert!(
            s.prepare_named_split(
                &f.evidence,
                &f.book,
                &f.assignments,
                &f.roster,
                &f.response,
                child,
                residual,
                Tick(10)
            )
            .is_err(),
            "case {malformed}"
        );
        assert_eq!(f.roster.records(), before);
        assert_eq!(f.book.active(), original.as_ref());
        assert!(f.assignments.history().is_empty());
        assert!(f.book.closures().is_empty());
    }
}
#[test]
fn original_reach_truth_keeps_the_whole_named_cohort_after_a_survivor_arrives() {
    let f = fixture();
    let s = seal(&f);
    let mut snapshot = f.evidence.substance.snapshot.clone();
    snapshot.units[0].position = Point2::new(300., 300.);
    let p = s.observe_original_reach(&snapshot).unwrap();
    assert_eq!(p.arrived, vec![UnitId(2)]);
    assert!(p.terminal.is_none());
    snapshot.units.retain(|u| u.id != UnitId(1));
    let p = s.observe_original_reach(&snapshot).unwrap();
    assert_eq!(p.missing, vec![UnitId(1)]);
    assert!(p.terminal.is_none());
    snapshot.tick = s.original().deadline;
    let p = s.observe_original_reach(&snapshot).unwrap();
    assert_eq!(p.terminal.unwrap().reason, TerminalReason::DeadlineExceeded);
    let snapshot = f.evidence.substance.snapshot.clone();
    assert_eq!(
        s.observe_original_reach(&snapshot)
            .unwrap()
            .terminal
            .unwrap()
            .status,
        MissionStatus::Completed
    );
}

#[test]
fn named_split_refuses_an_exhausted_transfer_epoch_before_producing_a_plan() {
    let mut f = fixture();
    let binding = &mut f.evidence.substance.cohort[1];
    binding.token.epoch = u64::MAX;
    f.roster
        .commit_prepared_transfer(binding.unit, binding.token);
    f.response.cohort = f.evidence.cohort().to_vec();
    let s = seal(&f);
    release_response(&mut f);
    let (child, residual) = split_orders(&f);
    assert!(
        s.prepare_named_split(
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            &f.response,
            child,
            residual,
            Tick(10)
        )
        .is_err()
    );
    assert!(f.assignments.history().is_empty());
    assert_eq!(f.roster.token(UnitId(2)).unwrap().epoch, u64::MAX);
}
#[test]
fn original_scope_observation_and_split_never_accept_a_different_actor_side() {
    let mut f = fixture();
    let s = seal(&f);
    release_response(&mut f);
    let (child, residual) = split_orders(&f);
    f.evidence.substance.snapshot.side = 1;
    assert!(
        s.prepare_named_split(
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            &f.response,
            child,
            residual,
            Tick(10)
        )
        .is_err()
    );
    assert!(
        s.observe_original_reach(&f.evidence.substance.snapshot)
            .is_err()
    );
}

#[test]
fn child_caps_partition_the_single_original_price_basis_without_renewing_capacity() {
    let mut f = fixture();
    let s = seal(&f);
    release_response(&mut f);
    let (mut child, mut residual) = split_orders(&f);
    child.max_expected_loss_metal = 270.;
    residual.max_expected_loss_metal = 54.;
    let plan = s
        .prepare_named_split(
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            &f.response,
            child.clone(),
            residual.clone(),
            Tick(10),
        )
        .unwrap();
    assert_eq!(
        plan.child().max_expected_loss_metal + plan.residual().max_expected_loss_metal,
        s.total().metal
    );
    child.max_expected_loss_metal = s.total().metal;
    residual.max_expected_loss_metal = s.total().metal;
    assert!(
        s.prepare_named_split(
            &f.evidence,
            &f.book,
            &f.assignments,
            &f.roster,
            &f.response,
            child,
            residual,
            Tick(10)
        )
        .is_err()
    );
}
