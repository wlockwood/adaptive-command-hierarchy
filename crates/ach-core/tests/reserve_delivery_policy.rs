use ach_core::team::reserve_delivery_types::*;
use ach_core::team::reserve_policy::plan_batches;
use ach_core::terrain_route_guards::RouteMovementGuard;
use ach_core::*;

fn binding(id: u64, kind: RecipientKind) -> MissionBinding {
    MissionBinding {
        side: 0,
        recipient: PlatoonId(id),
        mission: MissionKey {
            id: MissionId(id),
            revision: 1,
        },
        roster_revision: u64::from(u32::MAX) + 10,
        observed_at: Tick(5),
        assignment_generation: 9,
        active: true,
        deadline: Tick(1000),
        expires: Tick(1000),
        desired_value: 100.0,
        assigned: vec![UnitId(100 + id)],
        kind,
        priority: 1,
    }
}
fn demand(binding: MissionBinding, effective: f64) -> DemandView {
    DemandView {
        joined_value: Fact::Known(binding.desired_value - effective),
        pending_value: 0.0,
        observed_gap: Fact::Known(effective),
        effective_demand: Fact::Known(effective),
        first_unmet: Tick(1),
        batch_open: false,
        paused: false,
        eligible_members: binding.assigned.clone(),
        binding,
    }
}
fn candidate(binding: &MissionBinding, id: u64, value: f64) -> QualifiedCandidate {
    let p = Point2 { x: 20.0, z: 20.0 };
    let region = Region {
        center: p,
        radius: 100.0,
    };
    let token = OwnershipToken {
        owner: ControllerId(5),
        epoch: 42,
    };
    QualifiedCandidate {
        unit: UnitId(id),
        source_token: token,
        recipient: binding.clone(),
        value,
        eta_ticks: 20,
        movement_class: "ground".into(),
        speed: 40.0,
        body_radius: 4.0,
        anchor: p,
        anchor_member: None,
        rendezvous: p,
        waypoints: vec![p],
        authority: DeliveryAuthority {
            binding: binding.clone(),
            unit: UnitId(id),
            token,
            guard_origin: p,
            guard: RouteMovementGuard::default(),
            mission_region: region,
            config_region: region,
            observed_at: Tick(5),
            constraints_validated: ConstraintEvidence {
                validated: Fact::Known(true),
                provenance: vec!["synthetic complete hard constraints".into()],
            },
        },
        facts: QualificationFacts {
            observed_at: Tick(5),
            contacts: vec![],
            terrain_revision: Fact::Known(1),
            exposure: Fact::unknown(vec![DeliveryReason::RouteThreatUnknown]),
        },
    }
}
fn holdback(candidates: &[QualifiedCandidate]) -> HoldbackView {
    let mut values = std::collections::BTreeMap::new();
    for c in candidates {
        values.insert(c.unit, c.value);
    }
    HoldbackView {
        observed_at: Tick(5),
        side: 0,
        protected_value: Fact::Known(0.0),
        defenses: vec![],
        free_reserve: values
            .into_iter()
            .map(|(unit, value)| ReserveValue {
                unit,
                value: Fact::Known(value),
            })
            .collect(),
    }
}
#[test]
fn choose_value_fit_before_eta_and_never_reuse_source() {
    let b1 = binding(1, RecipientKind::Defend);
    let b2 = binding(2, RecipientKind::Raid);
    let c = vec![
        candidate(&b1, 1, 40.0),
        candidate(&b1, 2, 60.0),
        candidate(&b2, 1, 40.0),
        candidate(&b2, 2, 60.0),
    ];
    let plan = plan_batches(&[demand(b2, 40.0), demand(b1, 55.0)], &c, &holdback(&c)).unwrap();
    assert_eq!(plan.batches[0].candidates[0].unit, UnitId(2));
    assert_eq!(plan.batches[1].candidates[0].unit, UnitId(1));
}
#[test]
fn open_and_paused_demands_never_spend_pending_coverage() {
    let b = binding(1, RecipientKind::Defend);
    let c = vec![candidate(&b, 1, 50.0)];
    let mut d = demand(b, 100.0);
    d.pending_value = 50.0;
    d.effective_demand = Fact::Known(50.0);
    d.batch_open = true;
    d.paused = true;
    let plan = plan_batches(&[d], &c, &holdback(&c)).unwrap();
    assert!(plan.batches.is_empty());
    assert_eq!(
        plan.deferred[0].reasons,
        vec![DeliveryReason::OpenBatch, DeliveryReason::DeliveryPaused]
    );
}
#[test]
fn unknown_reserve_blocks_raid_but_not_qualified_defend() {
    let b = binding(1, RecipientKind::Defend);
    let c = vec![candidate(&b, 1, 50.0)];
    let mut h = holdback(&c);
    h.free_reserve.push(ReserveValue {
        unit: UnitId(2),
        value: Fact::unknown(vec![DeliveryReason::SourceValueUnknown]),
    });
    assert_eq!(
        plan_batches(&[demand(b, 50.0)], &c, &h)
            .unwrap()
            .batches
            .len(),
        1
    );
    let b = binding(2, RecipientKind::Raid);
    let c = vec![candidate(&b, 1, 50.0)];
    let plan = plan_batches(&[demand(b, 50.0)], &c, &h).unwrap();
    assert_eq!(
        plan.deferred[0].reasons,
        vec![DeliveryReason::SourceValueUnknown]
    );
}
#[test]
fn cap_skips_oversized_and_honors_four_units() {
    let b = binding(1, RecipientKind::Defend);
    let c = vec![candidate(&b, 1, 250.0)];
    let plan = plan_batches(&[demand(b.clone(), 100.0)], &c, &holdback(&c)).unwrap();
    assert_eq!(plan.deferred[0].reasons, vec![DeliveryReason::MinimumGap]);
    // A smaller qualified unit passes the minimum-gap gate; the oversized
    // candidate must then be skipped without an oversized-unit exception.
    let mixed = vec![candidate(&b, 1, 250.0), candidate(&b, 2, 10.0)];
    let plan = plan_batches(&[demand(b.clone(), 100.0)], &mixed, &holdback(&mixed)).unwrap();
    assert_eq!(plan.batches[0].credited_value, 10.0);
    assert_eq!(plan.batches[0].candidates[0].unit, UnitId(2));
    let c: Vec<_> = (1..7).map(|id| candidate(&b, id, 10.0)).collect();
    let plan = plan_batches(&[demand(b, 100.0)], &c, &holdback(&c)).unwrap();
    assert_eq!(plan.batches[0].candidates.len(), 4);
    assert_eq!(plan.batches[0].credited_value, 40.0);
}
#[test]
fn protected_holdback_is_not_clamped_to_available_reserve() {
    let b = binding(1, RecipientKind::Raid);
    let c = vec![candidate(&b, 1, 50.0)];
    let mut h = holdback(&c);
    h.protected_value = Fact::Known(100.0);
    h.defenses.push(DefendHoldback {
        binding: binding(2, RecipientKind::Defend),
        base: Fact::Known(100.0),
    });
    let plan = plan_batches(&[demand(b, 50.0)], &c, &h).unwrap();
    assert_eq!(
        plan.deferred[0].reasons,
        vec![DeliveryReason::ProtectedHoldback]
    );
}
#[test]
fn shared_free_reserve_cannot_be_spent_again_by_a_later_raid() {
    let defense = binding(1, RecipientKind::Defend);
    let first_raid = binding(2, RecipientKind::Raid);
    let second_raid = binding(3, RecipientKind::Raid);
    let candidates: Vec<_> = [&defense, &first_raid, &second_raid]
        .into_iter()
        .flat_map(|recipient| (1..=4).map(move |id| candidate(recipient, id, 40.0)))
        .collect();
    let mut h = holdback(&candidates);
    h.protected_value = Fact::Known(50.0);
    h.defenses.push(DefendHoldback {
        binding: defense.clone(),
        base: Fact::Known(50.0),
    });
    // Supply the demands in reverse order: Defend precedes both Raids, and
    // the remaining reserve must be recomputed after each actual allocation.
    let plan = plan_batches(
        &[
            demand(second_raid.clone(), 40.0),
            demand(first_raid.clone(), 40.0),
            demand(defense.clone(), 40.0),
        ],
        &candidates,
        &h,
    )
    .unwrap();
    assert_eq!(plan.batches.len(), 2);
    assert_eq!(plan.batches[0].binding, defense);
    assert_eq!(plan.batches[1].binding, first_raid);
    let selected: std::collections::BTreeSet<_> = plan
        .batches
        .iter()
        .flat_map(|batch| batch.candidates.iter().map(|c| c.unit))
        .collect();
    assert_eq!(selected.len(), 2);
    assert_eq!(
        plan.batches.iter().map(|b| b.credited_value).sum::<f64>(),
        80.0
    );
    assert_eq!(plan.deferred[0].binding, second_raid);
    assert_eq!(
        plan.deferred[0].reasons,
        vec![DeliveryReason::ProtectedHoldback]
    );
}

#[test]
fn unknown_protected_threat_blocks_raid_but_preserves_qualified_defense() {
    let defense = binding(1, RecipientKind::Defend);
    let raid = binding(2, RecipientKind::Raid);
    let candidates = vec![candidate(&defense, 1, 50.0), candidate(&raid, 2, 50.0)];
    let mut h = holdback(&candidates);
    h.protected_value = Fact::unknown(vec![DeliveryReason::ProtectedThreatUnknown]);
    h.defenses.push(DefendHoldback {
        binding: defense.clone(),
        base: Fact::unknown(vec![DeliveryReason::ProtectedThreatUnknown]),
    });
    let plan = plan_batches(
        &[demand(raid.clone(), 50.0), demand(defense.clone(), 50.0)],
        &candidates,
        &h,
    )
    .unwrap();
    assert_eq!(plan.batches.len(), 1);
    assert_eq!(plan.batches[0].binding, defense);
    assert_eq!(plan.deferred[0].binding, raid);
    assert_eq!(
        plan.deferred[0].reasons,
        vec![DeliveryReason::ProtectedThreatUnknown]
    );
}

#[test]
fn stale_bindings_and_cross_recipient_token_conflicts_fail_without_plan() {
    let b1 = binding(1, RecipientKind::Defend);
    let b2 = binding(2, RecipientKind::Defend);
    let mut c = vec![candidate(&b1, 1, 50.0), candidate(&b2, 1, 50.0)];
    c[1].source_token.epoch += 1;
    c[1].authority.token = c[1].source_token;
    assert_eq!(
        plan_batches(&[demand(b1, 50.0), demand(b2, 50.0)], &c, &holdback(&c)),
        Err(DeliveryError(DeliveryReason::StalePlan))
    );
}
#[test]
fn structural_types_preserve_u64_and_unknown_reason_order() {
    let b = binding(1, RecipientKind::Defend);
    b.validate().unwrap();
    assert!(b.roster_revision > u64::from(u32::MAX));
    assert_eq!(
        Fact::<f64>::unknown(vec![
            DeliveryReason::StopFailed,
            DeliveryReason::ResetFailed,
            DeliveryReason::ResetFailed
        ]),
        Fact::Unknown(vec![
            DeliveryReason::ResetFailed,
            DeliveryReason::StopFailed
        ])
    );
    assert!(Fact::<bool>::Unknown(vec![]).validate().is_err());
}
#[test]
fn guard_and_constraint_checks_cannot_be_invented_by_default() {
    let b = binding(1, RecipientKind::Defend);
    let mut c = candidate(&b, 1, 50.0);
    c.authority.constraints_validated.validated = Fact::Known(false);
    assert_eq!(
        c.validate(),
        Err(DeliveryError(DeliveryReason::ConstraintUnknown))
    );
    c.authority.constraints_validated.validated = Fact::Known(true);
    c.recipient.roster_revision = 1;
    assert_eq!(c.validate(), Err(DeliveryError(DeliveryReason::StalePlan)));
}
