//! ACH-1044: pure acceptance cases for the parent rescue/release contract.
//! No snapshot, runner or native episode is involved.
use ach_core::team::rescue::*;
use ach_core::{
    AuthorizationId, ControllerId, CoreError, MissionId, MissionKey, Point2, Region,
    ResourceAmount, Tick, UnitId,
};

const ARTILLERY: u64 = 1;
const WARRIOR: u64 = 2;
const ROCKETEER: u64 = 3;
const FAST_A: u64 = 4;
const FAST_B: u64 = 5;
const SECOND_PROTECTED: u64 = 6;

fn u(id: u64) -> UnitId {
    UnitId(id)
}
fn mission() -> MissionKey {
    MissionKey {
        id: MissionId(7),
        revision: 2,
    }
}
fn region() -> Region {
    Region {
        center: Point2::new(500.0, 500.0),
        radius: 700.0,
    }
}
fn dest() -> Point2 {
    Point2::new(900.0, 500.0)
}

fn ctx() -> RescueContext {
    let ids = [
        ARTILLERY,
        WARRIOR,
        ROCKETEER,
        FAST_A,
        FAST_B,
        SECOND_PROTECTED,
    ];
    RescueContext {
        now: Tick(100),
        parent: ControllerId(2),
        mission: mission(),
        roster_revision: 3,
        last_directive_revision: 0,
        consumed_authorizations: vec![],
        members: ids
            .iter()
            .map(|&id| ObservedMember {
                unit: u(id),
                alive: true,
                mobile: true,
            })
            .collect(),
        leases: ids
            .iter()
            .map(|&id| LeaseView {
                unit: u(id),
                holder: ControllerId(2),
                mission: mission(),
                expires: Tick(1000),
            })
            .collect(),
    }
}

fn value(id: u64, metal: f64, energy: f64) -> UnitValue {
    UnitValue {
        unit: u(id),
        replacement: ResourceAmount::new(metal, energy),
    }
}
fn evidence() -> Vec<LegalEvidenceRef> {
    vec![LegalEvidenceRef {
        source: EvidenceSource::OwnSnapshot,
        observed_at: Tick(90),
        key: "own-roster".into(),
    }]
}
fn risk() -> LossRisk {
    LossRisk::CalibratedIntervals {
        model_id: "rescue-risk-v1".into(),
        horizon_ticks: 300,
        per_unit: vec![UnitLossProbability {
            unit: u(ARTILLERY),
            probability: Interval::new(0.1, 0.4),
        }],
    }
}
fn bounds(metal: (f64, f64), energy: (f64, f64)) -> LossValue {
    LossValue::Bounds(ResourceLossBounds {
        horizon_ticks: 300,
        basis: BoundBasis::ConservativeBound {
            justification: "catalog replacement price of units at stake".into(),
        },
        metal: Interval::new(metal.0, metal.1),
        energy: Interval::new(energy.0, energy.1),
    })
}
fn option(escape: Escape, metal: (f64, f64), energy: (f64, f64)) -> OptionAssessment {
    OptionAssessment {
        escape,
        loss_risk: risk(),
        loss_value: bounds(metal, energy),
        evidence: evidence(),
    }
}

/// Artillery protected, Warrior escort. Release abandons the artillery
/// (135/2200); continuing risks little: retaining dominates.
fn assessment() -> RescueAssessment {
    RescueAssessment {
        schema_version: RESCUE_SCHEMA_VERSION,
        mission: mission(),
        roster_revision: 3,
        observed_at: Tick(90),
        evidence_expires: Tick(200),
        protected: vec![u(ARTILLERY)],
        escorts: vec![u(WARRIOR)],
        candidate_survivors: vec![u(WARRIOR), u(ROCKETEER), u(FAST_A), u(FAST_B)],
        unit_values: vec![
            value(ARTILLERY, 135.0, 2200.0),
            value(WARRIOR, 270.0, 3100.0),
            value(ROCKETEER, 100.0, 1000.0),
            value(FAST_A, 50.0, 500.0),
            value(FAST_B, 50.0, 500.0),
        ],
        continue_escort: option(Escape::KnownFeasible, (0.0, 50.0), (0.0, 300.0)),
        release_survivors: option(Escape::KnownFeasible, (135.0, 135.0), (2200.0, 2200.0)),
        uncertainty: vec![],
        escalation: vec![],
    }
}

/// Escape, risk and value all unknown (radar-only force, no model).
fn unknown_assessment() -> RescueAssessment {
    let unknown = OptionAssessment {
        escape: Escape::Unknown,
        loss_risk: LossRisk::Unknown,
        loss_value: LossValue::Unknown,
        evidence: vec![],
    };
    let mut a = assessment();
    a.continue_escort = unknown.clone();
    a.release_survivors = unknown;
    a.uncertainty = vec![
        UnknownFact::PursuerForce,
        UnknownFact::EscapeBounds,
        UnknownFact::LossRisk,
        UnknownFact::LossValue,
    ];
    a.escalation =
        vec![ach_core::brains::orderly_withdrawal::WithdrawalEscalation::ProtectedStalled];
    a
}

fn directive(a: &RescueAssessment, decision: RescueDecision) -> RescueDirective {
    let release = decision == RescueDecision::ReleaseNamedSurvivors;
    RescueDirective {
        schema_version: RESCUE_SCHEMA_VERSION,
        authorization_id: AuthorizationId(11),
        parent: ControllerId(2),
        mission: mission(),
        roster_revision: 3,
        directive_revision: 1,
        issued: Tick(100),
        expires: Tick(400),
        assessment_digest: a.digest(),
        protected: a.protected.clone(),
        released_survivors: if release {
            vec![u(WARRIOR), u(ROCKETEER), u(FAST_A), u(FAST_B)]
        } else {
            vec![]
        },
        decision,
        allowed_region: region(),
        authorized_destination: dest(),
        residual: None,
        latest_review_tick: Tick(300),
        loss_budget: ResourceAmount::new(300.0, 2500.0),
        valuation: Valuation::SeparateResources,
        unknown_fallback: None,
        abandoned_protected: if release { a.protected.clone() } else { vec![] },
        reason: "named justification".into(),
    }
}

fn accept(a: &RescueAssessment, d: &RescueDirective) -> Result<AcceptedRescue, RescueRefusal> {
    validate_directive(RescuePolicyMode::ParentAuthorized, &ctx(), a, d)
}
fn refuse(a: &RescueAssessment, d: &RescueDirective) -> RescueRefusal {
    accept(a, d).expect_err("directive must be refused")
}

fn consent(released: &[u64], abandoned: &[u64], unknown: &RescueAssessment) -> UnknownFallback {
    UnknownFallback::ReleaseNamedWithExplicitUnknownRiskConsent {
        released_survivors: released.iter().map(|&i| u(i)).collect(),
        abandoned_protected: abandoned.iter().map(|&i| u(i)).collect(),
        allowed_region: region(),
        destination: dest(),
        residual: None,
        accepted_unknown: unknown.uncertainty.clone(),
    }
}

// ------------------------------------------------------------ default / serde

#[test]
fn default_mode_is_disabled_and_accepts_nothing() {
    assert_eq!(RescuePolicyMode::default(), RescuePolicyMode::Disabled);
    let a = assessment();
    let d = directive(&a, RescueDecision::ContinueEscort);
    let err = validate_directive(RescuePolicyMode::default(), &ctx(), &a, &d).unwrap_err();
    assert_eq!(err, RescueRefusal::PolicyDisabled);
    assert_eq!(err.core_error(), CoreError::AuthorityViolation);
    assert_eq!(
        effect_without_directive(),
        RescueEffect::UnresolvedParentAuthority
    );
}

#[test]
fn contract_round_trips_and_rejects_hidden_fields_and_sources() {
    let a = assessment();
    let json = serde_json::to_string(&a).unwrap();
    assert_eq!(serde_json::from_str::<RescueAssessment>(&json).unwrap(), a);
    let d = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    let json = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<RescueDirective>(&json).unwrap(), d);
    let mut unknown = unknown_assessment();
    unknown.escalation.clear();
    let json = serde_json::to_string(&unknown).unwrap();
    assert_eq!(
        serde_json::from_str::<RescueAssessment>(&json).unwrap(),
        unknown
    );

    // A hidden-enemy channel cannot be smuggled in as a field or as a source.
    let mut value: serde_json::Value = serde_json::to_value(&a).unwrap();
    value["enemy_true_positions"] = serde_json::json!([[1.0, 2.0]]);
    assert!(serde_json::from_value::<RescueAssessment>(value).is_err());
    let mut value: serde_json::Value = serde_json::to_value(&a).unwrap();
    value["continue_escort"]["evidence"][0]["source"] = "referee_truth".into();
    assert!(serde_json::from_value::<RescueAssessment>(value).is_err());
}

#[test]
fn digest_is_stable_and_binds_the_assessment() {
    let a = assessment();
    assert_eq!(a.digest(), assessment().digest());
    let mut changed = assessment();
    changed.release_survivors.escape = Escape::KnownBlocked;
    assert_ne!(a.digest(), changed.digest());
    let d = directive(&a, RescueDecision::ContinueEscort);
    assert_eq!(refuse(&changed, &d), RescueRefusal::DigestMismatch);
}

// ------------------------------------------------------------ option verdicts

#[test]
fn feasible_escort_with_lower_losses_is_retained() {
    let a = assessment();
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::RetainDominates
    );
    accept(&a, &directive(&a, RescueDecision::ContinueEscort)).unwrap();
    // Releasing named survivors against robust dominance is refused.
    assert_eq!(
        refuse(&a, &directive(&a, RescueDecision::ReleaseNamedSurvivors)),
        RescueRefusal::DecisionNotSupported(OptionVerdict::RetainDominates)
    );
}

#[test]
fn robust_dominance_by_release_supports_release_and_refuses_continue() {
    let mut a = assessment();
    // Escort's Warrior is at risk: 270/3100 versus abandoning artillery 135/2200.
    a.continue_escort = option(Escape::KnownFeasible, (270.0, 405.0), (3100.0, 5300.0));
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::ReleaseDominates
    );
    let accepted = accept(&a, &directive(&a, RescueDecision::ReleaseNamedSurvivors)).unwrap();
    assert_eq!(accepted.verdict(), OptionVerdict::ReleaseDominates);
    assert_eq!(
        refuse(&a, &directive(&a, RescueDecision::ContinueEscort)),
        RescueRefusal::DecisionNotSupported(OptionVerdict::ReleaseDominates)
    );
}

#[test]
fn warrior_versus_artillery_tradeoff_needs_explicit_valuation_or_choice() {
    let mut a = assessment();
    // Metal overlaps, energy favors release: a genuine tradeoff.
    a.continue_escort = option(Escape::KnownFeasible, (0.0, 270.0), (3100.0, 3100.0));
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::ParentChoiceRequired
    );
    // No default energy-to-metal conversion: both deliberate choices stand,
    // each with its own supported loss upper bound inside the budget.
    let mut cont = directive(&a, RescueDecision::ContinueEscort);
    cont.loss_budget = ResourceAmount::new(300.0, 3200.0);
    accept(&a, &cont).unwrap();
    accept(&a, &directive(&a, RescueDecision::ReleaseNamedSurvivors)).unwrap();
    // The budget cannot be narrower than the chosen option's supported bound.
    let mut tight = directive(&a, RescueDecision::ContinueEscort);
    tight.loss_budget = ResourceAmount::new(300.0, 2500.0);
    assert_eq!(refuse(&a, &tight), RescueRefusal::BudgetBelowBounds);

    // Explicit parent weights can decide: energy only -> release dominates.
    let energy_only = Valuation::ParentWeights {
        metal_weight: 0.0,
        energy_weight: 1.0,
        units: "energy".into(),
        provenance: "parent-brief-12".into(),
        valid_from: Tick(0),
        valid_until: Tick(1000),
    };
    assert_eq!(
        compare_options(&a, &energy_only),
        OptionVerdict::ReleaseDominates
    );
    let mut weighted_continue = directive(&a, RescueDecision::ContinueEscort);
    weighted_continue.valuation = energy_only.clone();
    assert_eq!(
        refuse(&a, &weighted_continue),
        RescueRefusal::DecisionNotSupported(OptionVerdict::ReleaseDominates)
    );
    let mut weighted_release = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    weighted_release.valuation = energy_only;
    accept(&a, &weighted_release).unwrap();
    // Weights that still overlap leave the choice with the parent.
    let balanced = Valuation::ParentWeights {
        metal_weight: 1.0,
        energy_weight: 0.1,
        units: "metal-equivalent".into(),
        provenance: "parent-brief-12".into(),
        valid_from: Tick(0),
        valid_until: Tick(1000),
    };
    assert_eq!(
        compare_options(&a, &balanced),
        OptionVerdict::ParentChoiceRequired
    );
}

#[test]
fn escape_feasibility_precedes_resources() {
    let mut a = assessment();
    // Only the fast units can escape: escorting is blocked even if cheaper.
    a.continue_escort.escape = Escape::KnownBlocked;
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::ReleaseOnlyFeasible
    );
    accept(&a, &directive(&a, RescueDecision::ReleaseNamedSurvivors)).unwrap();
    assert_eq!(
        refuse(&a, &directive(&a, RescueDecision::ContinueEscort)),
        RescueRefusal::DecisionNotSupported(OptionVerdict::ReleaseOnlyFeasible)
    );
    // Neither option can escape: only a group replan is authorizable.
    a.release_survivors.escape = Escape::KnownBlocked;
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::NoFeasibleOption
    );
    assert!(matches!(
        refuse(&a, &directive(&a, RescueDecision::ReleaseNamedSurvivors)),
        RescueRefusal::DecisionNotSupported(OptionVerdict::NoFeasibleOption)
    ));
    accept(&a, &directive(&a, RescueDecision::ReplanGroup)).unwrap();
}

#[test]
fn unsupported_loss_claims_and_scores_are_refused() {
    let a = assessment();
    // Bounds above the named units' total replacement value are fabricated.
    let mut over = a.clone();
    over.continue_escort = option(Escape::KnownFeasible, (0.0, 9999.0), (0.0, 300.0));
    assert!(matches!(
        refuse(&over, &directive(&over, RescueDecision::ContinueEscort)),
        RescueRefusal::InvalidAssessment(_)
    ));
    // A missing unit price forces bounds Unknown and an OwnProfile declaration.
    let mut missing = a.clone();
    missing.unit_values.pop();
    assert!(matches!(
        refuse(
            &missing,
            &directive(&missing, RescueDecision::ContinueEscort)
        ),
        RescueRefusal::InvalidAssessment(_)
    ));
    // A known claim without legal evidence is refused.
    let mut bare = a.clone();
    bare.continue_escort.evidence.clear();
    assert!(matches!(
        refuse(&bare, &directive(&bare, RescueDecision::ContinueEscort)),
        RescueRefusal::InvalidAssessment(_)
    ));
    // Probabilities outside [0,1] and mismatched horizons are refused.
    let mut prob = a.clone();
    prob.continue_escort.loss_risk = LossRisk::CalibratedIntervals {
        model_id: "m".into(),
        horizon_ticks: 300,
        per_unit: vec![UnitLossProbability {
            unit: u(ARTILLERY),
            probability: Interval::new(0.2, 1.4),
        }],
    };
    assert!(matches!(
        refuse(&prob, &directive(&prob, RescueDecision::ContinueEscort)),
        RescueRefusal::InvalidAssessment(_)
    ));
    let mut horizon = a.clone();
    if let LossValue::Bounds(b) = &mut horizon.release_survivors.loss_value {
        b.horizon_ticks = 600;
    }
    assert!(matches!(
        refuse(
            &horizon,
            &directive(&horizon, RescueDecision::ContinueEscort)
        ),
        RescueRefusal::InvalidAssessment(_)
    ));
    // Unknown facts must be declared, and declarations must be real.
    let mut hidden = a.clone();
    hidden.release_survivors.escape = Escape::Unknown;
    assert!(matches!(
        refuse(&hidden, &directive(&hidden, RescueDecision::ContinueEscort)),
        RescueRefusal::InvalidAssessment(_)
    ));
    let mut spurious = a.clone();
    spurious.uncertainty = vec![UnknownFact::PathSafety, UnknownFact::LossRisk];
    assert!(matches!(
        refuse(
            &spurious,
            &directive(&spurious, RescueDecision::ContinueEscort)
        ),
        RescueRefusal::InvalidAssessment(_)
    ));
}

// ---------------------------------------------------------------- authority

#[test]
fn stale_wrong_parent_and_replayed_authority_is_refused() {
    let a = assessment();
    let good = directive(&a, RescueDecision::ContinueEscort);
    let accepted = accept(&a, &good).unwrap();
    assert_eq!(accepted.directive(), &good);

    let mut d = good.clone();
    d.parent = ControllerId(9);
    assert_eq!(refuse(&a, &d), RescueRefusal::WrongParent);
    assert_eq!(RescueRefusal::WrongParent.core_error(), CoreError::NotOwner);

    let mut d = good.clone();
    d.mission.revision = 1;
    assert_eq!(refuse(&a, &d), RescueRefusal::StaleMission);
    let mut d = good.clone();
    d.roster_revision = 2;
    assert_eq!(refuse(&a, &d), RescueRefusal::StaleRosterRevision);
    // A stale assessment is refused even when the directive is current.
    let mut stale_roster = a.clone();
    stale_roster.roster_revision = 2;
    assert_eq!(
        refuse(
            &stale_roster,
            &directive(&stale_roster, RescueDecision::ContinueEscort)
        ),
        RescueRefusal::StaleRosterRevision
    );

    let mut c = ctx();
    c.consumed_authorizations.push(good.authorization_id);
    assert_eq!(
        validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &good).unwrap_err(),
        RescueRefusal::ReplayedAuthorization
    );
    // Revisions are strictly monotonic, even for a fresh authorization id.
    let mut c = ctx();
    c.last_directive_revision = 1;
    let mut again = good.clone();
    again.authorization_id = AuthorizationId(12);
    assert_eq!(
        validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &again).unwrap_err(),
        RescueRefusal::StaleDirectiveRevision
    );
    again.directive_revision = 2;
    validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &again).unwrap();
}

#[test]
fn expired_directives_and_evidence_cannot_authorize() {
    let a = assessment();
    let good = directive(&a, RescueDecision::ContinueEscort);
    let mut late = ctx();
    late.now = Tick(400);
    // Evidence expired at 200 first, but the directive also expired at 400.
    assert_eq!(
        validate_directive(RescuePolicyMode::ParentAuthorized, &late, &a, &good).unwrap_err(),
        RescueRefusal::DirectiveExpired
    );
    let mut stale_evidence = ctx();
    stale_evidence.now = Tick(200);
    let mut mid = good.clone();
    mid.issued = Tick(150);
    assert_eq!(
        validate_directive(
            RescuePolicyMode::ParentAuthorized,
            &stale_evidence,
            &a,
            &mid
        )
        .unwrap_err(),
        RescueRefusal::EvidenceStale
    );
    let mut future = a.clone();
    future.observed_at = Tick(101);
    future.continue_escort.evidence[0].observed_at = Tick(101);
    future.release_survivors.evidence[0].observed_at = Tick(101);
    assert_eq!(
        refuse(&future, &directive(&future, RescueDecision::ContinueEscort)),
        RescueRefusal::EvidenceFromFuture
    );
    let mut d = good.clone();
    d.issued = Tick(101);
    assert_eq!(refuse(&a, &d), RescueRefusal::DirectiveNotYetValid);
    let mut d = good.clone();
    d.expires = d.issued;
    assert_eq!(refuse(&a, &d), RescueRefusal::InvalidWindow);
}

fn release_assessment() -> RescueAssessment {
    let mut a = assessment();
    a.continue_escort = option(Escape::KnownFeasible, (270.0, 405.0), (3100.0, 5300.0));
    a
}

fn lease_mut(c: &mut RescueContext, id: u64) -> &mut LeaseView {
    c.leases.iter_mut().find(|l| l.unit == u(id)).unwrap()
}

#[test]
fn lease_expiry_missing_and_foreign_leases_are_refused() {
    let a = release_assessment();
    let d = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    accept(&a, &d).unwrap();
    let run = |edit: &dyn Fn(&mut RescueContext)| {
        let mut c = ctx();
        edit(&mut c);
        validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &d).unwrap_err()
    };
    // Released survivor's lease already expired.
    assert_eq!(
        run(&|c| lease_mut(c, FAST_A).expires = Tick(100)),
        RescueRefusal::LeaseNotActive(u(FAST_A))
    );
    // Lease ends before the directive does.
    assert_eq!(
        run(&|c| lease_mut(c, ROCKETEER).expires = Tick(399)),
        RescueRefusal::LeaseShorterThanDirective(u(ROCKETEER))
    );
    // Protected asset's lease is held by someone else.
    assert_eq!(
        run(&|c| lease_mut(c, ARTILLERY).holder = ControllerId(5)),
        RescueRefusal::LeaseWrongHolder(u(ARTILLERY))
    );
    // Lease belongs to a different mission revision.
    assert_eq!(
        run(&|c| lease_mut(c, WARRIOR).mission.revision = 1),
        RescueRefusal::LeaseWrongHolder(u(WARRIOR))
    );
    assert_eq!(
        run(&|c| c.leases.retain(|l| l.unit != u(FAST_B))),
        RescueRefusal::MissingLease(u(FAST_B))
    );
}

// --------------------------------------------------------------- named sets

#[test]
fn named_sets_must_be_disjoint_observed_live_and_complete() {
    let a = release_assessment();
    let good = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    accept(&a, &good).unwrap();

    let mut d = good.clone();
    d.released_survivors.push(u(ARTILLERY));
    assert_eq!(refuse(&a, &d), RescueRefusal::NamedSetsOverlap);

    let mut d = good.clone();
    d.released_survivors.push(u(99));
    assert_eq!(refuse(&a, &d), RescueRefusal::UnknownUnit(u(99)));

    // A release must list the protected asset whose obligation is dropped.
    let mut d = good.clone();
    d.abandoned_protected.clear();
    assert_eq!(refuse(&a, &d), RescueRefusal::IncompleteRelease);
    let mut d = good.clone();
    d.abandoned_protected = vec![u(WARRIOR)];
    assert_eq!(refuse(&a, &d), RescueRefusal::ProtectedMismatch);
    let mut d = good.clone();
    d.protected = vec![u(WARRIOR)];
    assert_eq!(refuse(&a, &d), RescueRefusal::ProtectedMismatch);
    let mut d = good.clone();
    d.released_survivors.clear();
    assert_eq!(refuse(&a, &d), RescueRefusal::IncompleteRelease);

    // Dead protected unit, dead survivor, and a disabled survivor.
    let run = |edit: &dyn Fn(&mut RescueContext)| {
        let mut c = ctx();
        edit(&mut c);
        validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &good).unwrap_err()
    };
    assert_eq!(
        run(&|c| c.members[0].alive = false),
        RescueRefusal::DeadUnit(u(ARTILLERY))
    );
    assert_eq!(
        run(&|c| c.members[3].alive = false),
        RescueRefusal::DeadUnit(u(FAST_A))
    );
    assert_eq!(
        run(&|c| c.members[3].mobile = false),
        RescueRefusal::UnavailableSurvivor(u(FAST_A))
    );
    // A disabled (immobile) protected unit is still a valid, named, abandonable asset.
    let mut c = ctx();
    c.members[0].mobile = false;
    validate_directive(RescuePolicyMode::ParentAuthorized, &c, &a, &good).unwrap();
}

#[test]
fn partial_release_needs_a_residual_order_for_remaining_protected() {
    let mut a = release_assessment();
    a.protected.push(u(SECOND_PROTECTED));
    a.unit_values.push(value(SECOND_PROTECTED, 100.0, 1000.0));
    let mut d = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    d.abandoned_protected = vec![u(ARTILLERY)];
    d.loss_budget = ResourceAmount::new(300.0, 2500.0);
    assert_eq!(refuse(&a, &d), RescueRefusal::ResidualOrderMissing);
    d.residual = Some(ResidualOrder {
        allowed_region: region(),
        destination: Point2::new(2000.0, 2000.0),
    });
    assert_eq!(refuse(&a, &d), RescueRefusal::InvalidGeometry);
    d.residual = Some(ResidualOrder {
        allowed_region: region(),
        destination: Point2::new(300.0, 500.0),
    });
    let effect = accept(&a, &d).unwrap().effect_at(Tick(150));
    let RescueEffect::Release(plan) = effect else {
        panic!("expected release plan");
    };
    assert_eq!(plan.abandoned_protected, vec![u(ARTILLERY)]);
    assert!(plan.residual.is_some());
    assert!(!plan.from_unknown_risk_fallback);
    // Abandoning every protected asset with a residual order is contradictory.
    let mut all = d.clone();
    all.abandoned_protected = vec![u(ARTILLERY), u(SECOND_PROTECTED)];
    assert_eq!(refuse(&a, &all), RescueRefusal::ResidualOrderUnexpected);
}

#[test]
fn geometry_valuation_budget_and_reason_are_validated() {
    let a = assessment();
    let good = directive(&a, RescueDecision::ContinueEscort);
    let mut d = good.clone();
    d.authorized_destination = Point2::new(5000.0, 5000.0);
    assert_eq!(refuse(&a, &d), RescueRefusal::InvalidGeometry);
    let mut d = good.clone();
    d.reason = "  ".into();
    assert_eq!(refuse(&a, &d), RescueRefusal::EmptyReason);
    let mut d = good.clone();
    d.latest_review_tick = Tick(100);
    assert_eq!(refuse(&a, &d), RescueRefusal::ReviewTickInvalid);
    d.latest_review_tick = Tick(401);
    assert_eq!(refuse(&a, &d), RescueRefusal::ReviewTickInvalid);
    let mut d = good.clone();
    d.loss_budget = ResourceAmount::new(-1.0, 0.0);
    assert_eq!(refuse(&a, &d), RescueRefusal::BudgetBelowBounds);

    let weights = |wm: f64, we: f64, units: &str, prov: &str, from: u64, until: u64| {
        let mut d = good.clone();
        d.valuation = Valuation::ParentWeights {
            metal_weight: wm,
            energy_weight: we,
            units: units.into(),
            provenance: prov.into(),
            valid_from: Tick(from),
            valid_until: Tick(until),
        };
        d
    };
    accept(&a, &weights(1.0, 0.1, "metal", "brief", 0, 500)).unwrap();
    for bad in [
        weights(0.0, 0.0, "metal", "brief", 0, 500),
        weights(-1.0, 1.0, "metal", "brief", 0, 500),
        weights(1.0, f64::NAN, "metal", "brief", 0, 500),
        weights(1.0, 0.1, "", "brief", 0, 500),
        weights(1.0, 0.1, "metal", "", 0, 500),
        weights(1.0, 0.1, "metal", "brief", 101, 500),
        weights(1.0, 0.1, "metal", "brief", 0, 399),
    ] {
        assert_eq!(refuse(&a, &bad), RescueRefusal::InvalidValuation);
    }
}

// ------------------------------------------------------- unknown-risk timeout

#[test]
fn unknown_risk_requires_a_self_contained_fallback_and_consent() {
    let a = unknown_assessment();
    assert_eq!(
        compare_options(&a, &Valuation::SeparateResources),
        OptionVerdict::UnknownBasis
    );
    // Stall/escalation alone, without a fallback, authorizes nothing.
    let bare = directive(&a, RescueDecision::ContinueEscort);
    assert_eq!(refuse(&a, &bare), RescueRefusal::UnknownRiskNeedsFallback);
    let direct_release = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    assert_eq!(
        refuse(&a, &direct_release),
        RescueRefusal::UnknownRiskNeedsFallback
    );

    // A direct release under unknown risk needs consent naming this release.
    let mut with_consent = direct_release.clone();
    with_consent.unknown_fallback = Some(consent(
        &[WARRIOR, ROCKETEER, FAST_A, FAST_B],
        &[ARTILLERY],
        &a,
    ));
    with_consent.loss_budget = ResourceAmount::new(300.0, 3000.0);
    accept(&a, &with_consent).unwrap();
    let mut wrong_lists = with_consent.clone();
    wrong_lists.unknown_fallback = Some(consent(&[FAST_A, FAST_B], &[ARTILLERY], &a));
    assert_eq!(refuse(&a, &wrong_lists), RescueRefusal::FallbackInvalid);
    // Release consent cannot be replaced by a fallback replan.
    let mut replan_fallback = with_consent.clone();
    replan_fallback.unknown_fallback = Some(UnknownFallback::ReplanGroup {
        allowed_region: region(),
        destination: dest(),
    });
    assert_eq!(
        refuse(&a, &replan_fallback),
        RescueRefusal::UnknownRiskNeedsFallback
    );
    // Consent must cover every declared unknown.
    let mut partial = with_consent.clone();
    partial.unknown_fallback = Some(
        UnknownFallback::ReleaseNamedWithExplicitUnknownRiskConsent {
            released_survivors: vec![u(WARRIOR), u(ROCKETEER), u(FAST_A), u(FAST_B)],
            abandoned_protected: vec![u(ARTILLERY)],
            allowed_region: region(),
            destination: dest(),
            residual: None,
            accepted_unknown: vec![UnknownFact::LossRisk],
        },
    );
    assert_eq!(
        refuse(&a, &partial),
        RescueRefusal::FallbackDoesNotCoverUncertainty
    );
    // A fallback with no geometry is just another wait.
    let mut empty = bare.clone();
    empty.unknown_fallback = Some(UnknownFallback::ReplanGroup {
        allowed_region: Region {
            center: Point2::new(0.0, 0.0),
            radius: 0.0,
        },
        destination: Point2::new(0.0, 0.0),
    });
    assert_eq!(refuse(&a, &empty), RescueRefusal::FallbackInvalid);
}

#[test]
fn finite_timeout_executes_the_preauthorized_fallback_then_expires() {
    let a = unknown_assessment();
    let mut d = directive(&a, RescueDecision::ContinueEscort);
    d.unknown_fallback = Some(consent(&[ROCKETEER, FAST_A, FAST_B], &[ARTILLERY], &a));
    let accepted = accept(&a, &d).unwrap();
    assert!(matches!(
        accepted.effect_at(Tick(150)),
        RescueEffect::ContinueBounded {
            until: Tick(300),
            ..
        }
    ));
    assert!(matches!(
        accepted.effect_at(Tick(299)),
        RescueEffect::ContinueBounded { .. }
    ));
    match accepted.effect_at(Tick(300)) {
        RescueEffect::Release(plan) => {
            assert!(plan.from_unknown_risk_fallback);
            assert_eq!(
                plan.released_survivors,
                vec![u(ROCKETEER), u(FAST_A), u(FAST_B)]
            );
            assert_eq!(plan.abandoned_protected, vec![u(ARTILLERY)]);
            assert_eq!(plan.directive_revision, 1);
            // Delayed execution is rechecked against then-current facts.
            let mut c = ctx();
            c.now = Tick(300);
            plan.revalidate(&c).unwrap();
            c.members[3].alive = false;
            assert_eq!(plan.revalidate(&c), Err(RescueRefusal::DeadUnit(u(FAST_A))));
            let mut c = ctx();
            c.now = Tick(300);
            c.roster_revision = 4;
            assert_eq!(plan.revalidate(&c), Err(RescueRefusal::StaleRosterRevision));
            let mut c = ctx();
            c.now = Tick(400);
            assert_eq!(plan.revalidate(&c), Err(RescueRefusal::DirectiveExpired));
        }
        other => panic!("expected fallback release, got {other:?}"),
    }
    // An expired directive neither starts nor extends a release.
    assert_eq!(accepted.effect_at(Tick(400)), RescueEffect::Expired);
    assert_eq!(accepted.effect_at(Tick(5000)), RescueEffect::Expired);

    // Replan fallback.
    let mut r = directive(&a, RescueDecision::ContinueEscort);
    r.unknown_fallback = Some(UnknownFallback::ReplanGroup {
        allowed_region: region(),
        destination: Point2::new(700.0, 500.0),
    });
    let accepted = accept(&a, &r).unwrap();
    assert!(matches!(
        accepted.effect_at(Tick(300)),
        RescueEffect::Replan { destination, .. } if destination == Point2::new(700.0, 500.0)
    ));
}

#[test]
fn known_basis_continue_never_abandons_at_the_review_tick() {
    let a = assessment();
    let accepted = accept(&a, &directive(&a, RescueDecision::ContinueEscort)).unwrap();
    assert_eq!(accepted.effect_at(Tick(300)), RescueEffect::ReviewDue);
    assert!(matches!(
        accepted.effect_at(Tick(399)),
        RescueEffect::ReviewDue
    ));
}

#[test]
fn escalation_events_and_stall_alone_do_not_authorize_release() {
    use ach_core::brains::orderly_withdrawal::WithdrawalEscalation as W;
    let mut a = unknown_assessment();
    a.escalation = vec![
        W::ProtectedStalled,
        W::ProtectedImmobile,
        W::DeadlinePressure,
        W::ObservedPressure,
    ];
    // Every escalation reason together still leaves the release unauthorized.
    let d = directive(&a, RescueDecision::ReleaseNamedSurvivors);
    assert_eq!(refuse(&a, &d), RescueRefusal::UnknownRiskNeedsFallback);
    // Absent a directive the executor cannot abandon anyone.
    assert_eq!(
        effect_without_directive(),
        RescueEffect::UnresolvedParentAuthority
    );
}

#[test]
fn refusals_map_to_core_errors() {
    for (refusal, expected) in [
        (RescueRefusal::StaleRosterRevision, CoreError::StaleRevision),
        (RescueRefusal::DirectiveExpired, CoreError::Expired),
        (RescueRefusal::ReplayedAuthorization, CoreError::Duplicate),
        (RescueRefusal::LeaseNotActive(u(1)), CoreError::Expired),
        (
            RescueRefusal::BudgetBelowBounds,
            CoreError::BudgetUnavailable,
        ),
        (RescueRefusal::InvalidGeometry, CoreError::InvalidInput),
    ] {
        assert_eq!(refusal.core_error(), expected);
    }
}
