//! ACH-1091: pure evidence contract for one builder, one accepted construction
//! job, one exact completed extractor, its first attributable income and the
//! exact-asset defense that follows. Validation and accounting only: nothing here
//! issues orders, reads a simulator or turns an outcome into a learned reward.
use ach_core::outpost_outcome::*;
use ach_core::{JobId, ResourceAmount, Tick, UnitId};

const BUILDER: UnitId = UnitId(7);
const ASSET: UnitId = UnitId(42);
const OTHER_ASSET: UnitId = UnitId(43);
const JOB: JobId = JobId(11);
const PROJECT: NativeProjectId = NativeProjectId(21);

fn amount(metal: f64, energy: f64) -> ResourceAmount {
    ResourceAmount::new(metal, energy)
}

fn extractor() -> ExtractorEvidence {
    ExtractorEvidence {
        asset: ASSET,
        project: PROJECT,
        definition: "armmex".into(),
        activated: Some(Tick(910)),
        income: vec![
            IncomeSample {
                tick: Tick(1000),
                extractor: ASSET,
                attribution: IncomeAttribution::PerExtractor,
                metal: 2.0,
            },
            IncomeSample {
                tick: Tick(1500),
                extractor: ASSET,
                attribution: IncomeAttribution::PerExtractor,
                metal: 2.0,
            },
        ],
        defense: Some(DefenseEvidence {
            protected: ASSET,
            started: Tick(910),
            survivor: Some(ASSET),
            lost: None,
        }),
    }
}

fn spend() -> Vec<SpendSample> {
    vec![
        SpendSample {
            tick: Tick(300),
            cumulative: amount(10.0, 100.0),
        },
        SpendSample {
            tick: Tick(600),
            cumulative: amount(30.0, 300.0),
        },
        SpendSample {
            tick: Tick(900),
            cumulative: amount(50.0, 500.0),
        },
    ]
}

fn project(status: ProjectStatus) -> ProjectEvidence {
    ProjectEvidence {
        project: PROJECT,
        job: JOB,
        builder: BUILDER,
        placed: Tick(200),
        frame: Some(UnitId(31)),
        status,
    }
}

fn completed() -> ProjectStatus {
    ProjectStatus::Completed {
        tick: Tick(900),
        extractor: extractor(),
    }
}

fn evidence_with(status: ProjectStatus) -> OutpostEvidence {
    OutpostEvidence {
        version: OUTPOST_OUTCOME_VERSION,
        case_id: "outpost-pair-01".into(),
        horizon: Tick(3000),
        builder: BUILDER,
        build: Some(BuildEvidence {
            job: JOB,
            builder: BUILDER,
            definition: "armmex".into(),
            accepted: Tick(100),
            reserved: amount(50.0, 500.0),
            spend: spend(),
            released: None,
            project: Some(project(status)),
        }),
        losses: LossReport::default(),
    }
}

/// The productive, surviving, exact-asset case; every rejection test breaks one thing here.
fn good() -> OutpostEvidence {
    evidence_with(completed())
}

fn build(e: &mut OutpostEvidence) -> &mut BuildEvidence {
    e.build.as_mut().unwrap()
}

fn proj(e: &mut OutpostEvidence) -> &mut ProjectEvidence {
    build(e).project.as_mut().unwrap()
}

fn ext(e: &mut OutpostEvidence) -> &mut ExtractorEvidence {
    match &mut proj(e).status {
        ProjectStatus::Completed { extractor, .. } => extractor,
        other => panic!("not completed: {other:?}"),
    }
}

fn outcome(e: &OutpostEvidence) -> OutpostOutcome {
    evaluate(e).expect("valid evidence").outcome
}

fn rejects(e: OutpostEvidence, expected: OutpostError) {
    assert_eq!(evaluate(&e), Err(expected.clone()), "evaluate");
    assert_eq!(e.validate(), Err(expected), "validate");
}

// ---- classification -------------------------------------------------------

#[test]
fn a_productive_surviving_exact_extractor_is_recognised_with_its_accounting() {
    let report = evaluate(&good()).unwrap();
    assert_eq!(report.version, OUTPOST_OUTCOME_VERSION);
    assert_eq!(report.outcome, OutpostOutcome::ProductiveSurviving);
    assert_eq!(report.spent, amount(50.0, 500.0));
    assert_eq!(report.released, ResourceAmount::default());
    assert_eq!(report.attributed_metal, 4.0);
    assert_eq!(report.completed, Some(Tick(900)));
    assert_eq!(report.first_income, Some(Tick(1000)));
    assert_eq!(report.asset_lost, None);
}

#[test]
fn no_build_baseline_is_its_own_outcome_with_no_construction_claims() {
    let mut e = good();
    e.build = None;
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::NoBuildBaseline);
    assert_eq!(report.spent, ResourceAmount::default());
    assert_eq!(report.attributed_metal, 0.0);
    assert_eq!(report.completed, None);
    assert_eq!(report.first_income, None);
}

#[test]
fn an_accepted_order_without_a_project_is_not_progress_completion_or_income() {
    let mut e = good();
    let b = build(&mut e);
    b.project = None;
    b.spend.clear();
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Incomplete);
    assert_eq!(report.spent, ResourceAmount::default());
    assert_eq!(report.completed, None);
    assert_eq!(report.first_income, None);
}

#[test]
fn spend_without_a_placed_project_is_rejected() {
    let mut e = good();
    build(&mut e).project = None;
    rejects(e, OutpostError::SpendWithoutProject);
}

#[test]
fn an_open_project_at_the_horizon_is_incomplete_and_keeps_its_partial_spend() {
    let mut e = evidence_with(ProjectStatus::Open);
    build(&mut e).spend.truncate(2);
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Incomplete);
    assert_eq!(report.spent, amount(30.0, 300.0));
    assert_eq!(report.released, ResourceAmount::default());
}

#[test]
fn a_confirmed_cancellation_reports_its_sunk_spend_and_releases_only_what_is_unspent() {
    let mut e = evidence_with(ProjectStatus::Canceled {
        tick: Tick(650),
        removal_confirmed: true,
    });
    let b = build(&mut e);
    b.spend.truncate(2);
    b.released = Some(amount(20.0, 200.0));
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Canceled);
    assert_eq!(report.spent, amount(30.0, 300.0));
    assert_eq!(report.released, amount(20.0, 200.0));
}

#[test]
fn a_release_larger_than_the_unspent_authorization_is_rejected_per_resource() {
    let status = ProjectStatus::Canceled {
        tick: Tick(650),
        removal_confirmed: true,
    };
    for released in [amount(21.0, 200.0), amount(20.0, 201.0)] {
        let mut e = evidence_with(status.clone());
        let b = build(&mut e);
        b.spend.truncate(2);
        b.released = Some(released);
        rejects(e, OutpostError::RefundExceedsUnspent);
    }
}

#[test]
fn a_cancellation_without_observed_removal_is_unknown_and_cannot_claim_a_refund() {
    let status = ProjectStatus::Canceled {
        tick: Tick(650),
        removal_confirmed: false,
    };
    let mut e = evidence_with(status);
    build(&mut e).spend.truncate(2);
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Unknown);
    assert_eq!(report.released, ResourceAmount::default());

    build(&mut e).released = Some(amount(1.0, 1.0));
    rejects(e, OutpostError::UnconfirmedRefund);
}

#[test]
fn unknown_and_still_open_projects_cannot_claim_a_refund() {
    for status in [ProjectStatus::Unknown, ProjectStatus::Open] {
        let mut e = evidence_with(status);
        let b = build(&mut e);
        b.spend.truncate(1);
        assert!(matches!(
            outcome(&e),
            OutpostOutcome::Unknown | OutpostOutcome::Incomplete
        ));
        build(&mut e).released = Some(amount(1.0, 1.0));
        rejects(e, OutpostError::UnconfirmedRefund);
    }
}

#[test]
fn an_unknown_project_outcome_never_reads_as_success_or_failure_of_the_extractor() {
    let mut e = evidence_with(ProjectStatus::Unknown);
    build(&mut e).spend.truncate(1);
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Unknown);
    assert_eq!(report.completed, None);
    assert_eq!(report.first_income, None);
    assert_eq!(report.attributed_metal, 0.0);
}

#[test]
fn a_builder_lost_mid_construction_leaves_a_visible_orphan_and_no_income() {
    let mut e = evidence_with(ProjectStatus::Orphaned { tick: Tick(700) });
    build(&mut e).spend.truncate(2);
    e.losses = LossReport {
        constructor: amount(80.0, 900.0),
        support: amount(0.0, 0.0),
        static_assets: amount(0.0, 0.0),
        constructor_lost: Some(Tick(690)),
    };
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::Orphaned);
    assert_eq!(report.spent, amount(30.0, 300.0));
    assert_eq!(report.losses.constructor, amount(80.0, 900.0));
    assert_eq!(report.first_income, None);
}

#[test]
fn an_orphaned_project_requires_evidence_of_the_builder_loss() {
    let mut e = evidence_with(ProjectStatus::Orphaned { tick: Tick(700) });
    build(&mut e).spend.truncate(2);
    rejects(e, OutpostError::OrphanWithoutBuilderLoss);
}

#[test]
fn a_completed_extractor_with_no_income_is_unproductive_not_successful() {
    let mut e = good();
    ext(&mut e).income.clear();
    assert_eq!(outcome(&e), OutpostOutcome::CompletedUnproductive);
}

#[test]
fn a_completed_but_never_activated_extractor_is_unproductive() {
    let mut e = good();
    let x = ext(&mut e);
    x.activated = None;
    x.income.clear();
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::CompletedUnproductive);
    assert_eq!(report.completed, Some(Tick(900)));
    assert_eq!(report.first_income, None);
}

#[test]
fn zero_metal_samples_are_not_productive_and_carry_no_first_income_tick() {
    let mut e = good();
    for sample in &mut ext(&mut e).income {
        sample.metal = 0.0;
    }
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::CompletedUnproductive);
    assert_eq!(report.first_income, None);
    assert_eq!(report.attributed_metal, 0.0);
}

#[test]
fn first_income_is_the_first_positive_sample_not_the_first_sample() {
    let mut e = good();
    ext(&mut e).income[0].metal = 0.0;
    let report = evaluate(&e).unwrap();
    assert_eq!(report.first_income, Some(Tick(1500)));
    assert_eq!(report.attributed_metal, 2.0);
}

#[test]
fn productive_without_defense_evidence_is_survival_unknown_not_surviving() {
    let mut e = good();
    ext(&mut e).defense = None;
    assert_eq!(outcome(&e), OutpostOutcome::ProductiveSurvivalUnknown);
}

#[test]
fn a_defense_that_neither_names_a_survivor_nor_a_loss_does_not_claim_survival() {
    let mut e = good();
    let defense = ext(&mut e).defense.as_mut().unwrap();
    defense.survivor = None;
    defense.lost = None;
    assert_eq!(outcome(&e), OutpostOutcome::ProductiveSurvivalUnknown);
}

#[test]
fn a_productive_asset_lost_later_keeps_its_income_and_records_the_loss_tick() {
    let mut e = good();
    let x = ext(&mut e);
    x.income.truncate(1);
    let defense = x.defense.as_mut().unwrap();
    defense.survivor = None;
    defense.lost = Some(Tick(1200));
    e.losses.static_assets = amount(50.0, 500.0);
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::ProductiveLost);
    assert_eq!(report.attributed_metal, 2.0);
    assert_eq!(report.asset_lost, Some(Tick(1200)));
    assert_eq!(report.losses.static_assets, amount(50.0, 500.0));
}

#[test]
fn an_extractor_lost_before_any_income_is_unproductive_and_still_reports_the_loss() {
    let mut e = good();
    let x = ext(&mut e);
    x.income.clear();
    let defense = x.defense.as_mut().unwrap();
    defense.survivor = None;
    defense.lost = Some(Tick(950));
    let report = evaluate(&e).unwrap();
    assert_eq!(report.outcome, OutpostOutcome::CompletedUnproductive);
    assert_eq!(report.asset_lost, Some(Tick(950)));
}

#[test]
fn constructor_support_and_static_losses_stay_separate_per_resource() {
    let mut e = good();
    e.losses = LossReport {
        constructor: amount(80.0, 900.0),
        support: amount(300.0, 0.0),
        static_assets: amount(0.0, 70.0),
        constructor_lost: None,
    };
    let report = evaluate(&e).unwrap();
    assert_eq!(report.losses, e.losses);
    let json = serde_json::to_value(report).unwrap();
    for part in ["constructor", "support", "static_assets"] {
        assert!(json["losses"][part]["metal"].is_number(), "{json}");
        assert!(json["losses"][part]["energy"].is_number(), "{json}");
    }
}

// ---- identity -------------------------------------------------------------

#[test]
fn a_build_by_a_different_builder_than_the_episode_builder_is_rejected() {
    let mut e = good();
    build(&mut e).builder = UnitId(8);
    rejects(e, OutpostError::BuilderMismatch);
}

#[test]
fn a_project_placed_by_a_different_builder_is_rejected() {
    let mut e = good();
    proj(&mut e).builder = UnitId(8);
    rejects(e, OutpostError::BuilderMismatch);
}

#[test]
fn a_project_from_a_different_job_is_rejected() {
    let mut e = good();
    proj(&mut e).job = JobId(12);
    rejects(e, OutpostError::JobMismatch);
}

#[test]
fn an_extractor_from_a_different_project_is_rejected() {
    let mut e = good();
    ext(&mut e).project = NativeProjectId(22);
    rejects(e, OutpostError::ProjectMismatch);
}

#[test]
fn an_extractor_of_a_different_definition_than_the_order_is_rejected() {
    let mut e = good();
    ext(&mut e).definition = "armsolar".into();
    rejects(e, OutpostError::DefinitionMismatch);
}

#[test]
fn income_attributed_to_another_extractor_is_rejected() {
    let mut e = good();
    ext(&mut e).income[1].extractor = OTHER_ASSET;
    rejects(e, OutpostError::ForeignIncome);
}

#[test]
fn a_team_total_is_not_per_extractor_income() {
    let mut e = good();
    ext(&mut e).income[0].attribution = IncomeAttribution::TeamTotal;
    rejects(e, OutpostError::TeamTotalIncome);
}

#[test]
fn a_defense_of_another_asset_is_rejected_even_if_that_asset_survives() {
    let mut e = good();
    let defense = ext(&mut e).defense.as_mut().unwrap();
    defense.protected = OTHER_ASSET;
    defense.survivor = Some(OTHER_ASSET);
    rejects(e, OutpostError::AssetMismatch);
}

#[test]
fn a_substituted_surviving_asset_is_rejected() {
    let mut e = good();
    ext(&mut e).defense.as_mut().unwrap().survivor = Some(OTHER_ASSET);
    rejects(e, OutpostError::SubstitutedAsset);
}

#[test]
fn a_defense_cannot_be_both_lost_and_surviving() {
    let mut e = good();
    ext(&mut e).defense.as_mut().unwrap().lost = Some(Tick(1200));
    rejects(e, OutpostError::ContradictoryDefense);
}

// ---- spend ---------------------------------------------------------------

#[test]
fn cumulative_spend_must_not_decrease_in_either_resource() {
    for (metal_second, energy_second) in [(5.0, 300.0), (30.0, 50.0)] {
        let mut e = good();
        build(&mut e).spend[1].cumulative = amount(metal_second, energy_second);
        rejects(e, OutpostError::NonMonotoneSpend);
    }
}

#[test]
fn spend_samples_must_not_go_back_in_time() {
    let mut e = good();
    build(&mut e).spend[1].tick = Tick(250);
    rejects(e, OutpostError::NonMonotoneSpend);
}

#[test]
fn repeated_identical_spend_samples_are_allowed() {
    let mut e = good();
    let again = build(&mut e).spend[2];
    build(&mut e).spend.push(again);
    assert_eq!(outcome(&e), OutpostOutcome::ProductiveSurviving);
}

#[test]
fn spend_beyond_the_reservation_is_rejected() {
    let mut e = good();
    build(&mut e).spend[2].cumulative = amount(50.5, 500.0);
    rejects(e, OutpostError::SpendExceedsReservation);
}

#[test]
fn spend_before_the_project_was_placed_is_rejected() {
    let mut e = good();
    build(&mut e).spend[0].tick = Tick(50);
    rejects(
        e,
        OutpostError::TickOrder("spend before the project was placed"),
    );
}

#[test]
fn spend_may_be_charged_at_the_resolution_tick_but_never_after_it() {
    // A cancel charges its sunk cost on the cancel tick itself.
    let mut at_cancel = evidence_with(ProjectStatus::Canceled {
        tick: Tick(650),
        removal_confirmed: true,
    });
    build(&mut at_cancel).spend.truncate(2);
    build(&mut at_cancel).spend[1].tick = Tick(650);
    assert_eq!(outcome(&at_cancel), OutpostOutcome::Canceled);

    let message = OutpostError::TickOrder("spend after the project was resolved");
    let mut after_cancel = evidence_with(ProjectStatus::Canceled {
        tick: Tick(650),
        removal_confirmed: true,
    });
    build(&mut after_cancel).spend[2].tick = Tick(651);
    rejects(after_cancel, message.clone());

    let mut after_completion = good();
    build(&mut after_completion).spend[2].tick = Tick(901);
    rejects(after_completion, message.clone());

    let mut after_orphaning = evidence_with(ProjectStatus::Orphaned { tick: Tick(700) });
    after_orphaning.losses.constructor_lost = Some(Tick(690));
    build(&mut after_orphaning).spend[2].tick = Tick(701);
    rejects(after_orphaning, message);
}

// ---- time ordering ------------------------------------------------------

#[test]
fn income_before_completion_is_rejected() {
    let mut e = good();
    ext(&mut e).income[0].tick = Tick(850);
    rejects(e, OutpostError::IncomeBeforeCompletion);
}

#[test]
fn income_before_activation_is_rejected() {
    let mut e = good();
    ext(&mut e).income[0].tick = Tick(905);
    rejects(e, OutpostError::IncomeBeforeActivation);
}

#[test]
fn income_for_an_extractor_that_was_never_activated_is_rejected() {
    let mut e = good();
    ext(&mut e).activated = None;
    rejects(e, OutpostError::IncomeBeforeActivation);
}

#[test]
fn activation_before_completion_is_rejected() {
    let mut e = good();
    ext(&mut e).activated = Some(Tick(899));
    rejects(e, OutpostError::TickOrder("activation before completion"));
}

#[test]
fn income_must_be_ordered_and_must_not_follow_the_loss_of_the_asset() {
    let mut unordered = good();
    ext(&mut unordered).income[1].tick = Tick(990);
    rejects(
        unordered,
        OutpostError::TickOrder("income samples out of order"),
    );

    let mut after_loss = good();
    let x = ext(&mut after_loss);
    let defense = x.defense.as_mut().unwrap();
    defense.survivor = None;
    defense.lost = Some(Tick(1200));
    rejects(after_loss, OutpostError::IncomeAfterLoss);
}

#[test]
fn the_phases_must_follow_acceptance_placement_completion_in_order_within_the_horizon() {
    let mut placed_early = good();
    proj(&mut placed_early).placed = Tick(50);
    rejects(
        placed_early,
        OutpostError::TickOrder("project placed before the order was accepted"),
    );

    let mut completed_early = good();
    if let ProjectStatus::Completed { tick, .. } = &mut proj(&mut completed_early).status {
        *tick = Tick(150);
    }
    rejects(
        completed_early,
        OutpostError::TickOrder("project resolved before it was placed"),
    );

    let mut late = good();
    ext(&mut late).income[1].tick = Tick(3001);
    rejects(late, OutpostError::TickOrder("evidence after the horizon"));
}

#[test]
fn a_defense_cannot_precede_trusted_completion_or_outlive_its_own_loss_ordering() {
    let mut early = good();
    ext(&mut early).defense.as_mut().unwrap().started = Tick(899);
    rejects(
        early,
        OutpostError::TickOrder("defense started before completion"),
    );

    let mut backwards = good();
    ext(&mut backwards).income.clear();
    let defense = ext(&mut backwards).defense.as_mut().unwrap();
    defense.survivor = None;
    defense.lost = Some(Tick(905));
    defense.started = Tick(950);
    rejects(
        backwards,
        OutpostError::TickOrder("defense lost before it started"),
    );
}

#[test]
fn a_builder_that_died_before_completion_cannot_have_completed_the_extractor() {
    let mut e = good();
    e.losses.constructor_lost = Some(Tick(800));
    rejects(e, OutpostError::ConstructorLostBeforeCompletion);
}

#[test]
fn a_builder_that_died_after_completion_does_not_undo_the_extractor() {
    let mut e = good();
    e.losses.constructor_lost = Some(Tick(1100));
    e.losses.constructor = amount(80.0, 900.0);
    assert_eq!(outcome(&e), OutpostOutcome::ProductiveSurviving);
}

// ---- numbers and shape ----------------------------------------------------

type Edit = fn(&mut OutpostEvidence);

fn edit(field: &'static str, apply: Edit) -> (&'static str, Edit) {
    (field, apply)
}

#[test]
fn nonfinite_or_negative_numeric_evidence_is_rejected_everywhere() {
    let edits = [
        edit("reserved", |e| build(e).reserved = amount(f64::NAN, 1.0)),
        edit("spend", |e| {
            build(e).spend[0].cumulative = amount(1.0, f64::INFINITY)
        }),
        edit("spend", |e| {
            build(e).spend[0].cumulative = amount(-1.0, 1.0)
        }),
        edit("released", |e| build(e).released = Some(amount(-1.0, 0.0))),
        edit("income", |e| ext(e).income[0].metal = f64::NAN),
        edit("income", |e| ext(e).income[0].metal = -0.5),
        edit("income", |e| ext(e).income[1].metal = f64::INFINITY),
        edit("losses", |e| e.losses.constructor = amount(f64::NAN, 0.0)),
        edit("losses", |e| e.losses.static_assets = amount(0.0, -3.0)),
    ];
    for (field, apply) in edits {
        let mut e = good();
        apply(&mut e);
        assert_eq!(
            evaluate(&e),
            Err(OutpostError::InvalidNumber(field)),
            "{field}"
        );
    }
}

#[test]
fn an_unsupported_version_or_empty_case_identity_is_rejected() {
    let mut old = good();
    old.version = OUTPOST_OUTCOME_VERSION + 1;
    rejects(old, OutpostError::UnsupportedVersion);
    let mut unnamed = good();
    unnamed.case_id.clear();
    rejects(unnamed, OutpostError::EmptyCaseId);
}

#[test]
fn evidence_round_trips_through_serde_and_rejects_unknown_fields() {
    let e = good();
    let json = serde_json::to_value(&e).unwrap();
    assert_eq!(json["version"], OUTPOST_OUTCOME_VERSION);
    let back: OutpostEvidence = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back, e);
    assert_eq!(evaluate(&back), evaluate(&e));

    let mut surprise = json.clone();
    surprise["surprise"] = serde_json::json!(1);
    assert!(serde_json::from_value::<OutpostEvidence>(surprise).is_err());
    let mut nested = json;
    nested["build"]["reward"] = serde_json::json!(1.0);
    assert!(serde_json::from_value::<OutpostEvidence>(nested).is_err());
}

#[test]
fn the_report_exposes_facts_only_and_no_reward_score_or_cross_resource_total() {
    let json = serde_json::to_value(evaluate(&good()).unwrap()).unwrap();
    let mut keys: Vec<&str> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "asset_lost",
            "attributed_metal",
            "completed",
            "first_income",
            "losses",
            "outcome",
            "released",
            "spent",
            "version"
        ]
    );
    assert_eq!(json["outcome"], "productive_surviving");
}

#[test]
fn evaluation_is_pure_and_repeatable() {
    let e = good();
    let before = e.clone();
    assert_eq!(evaluate(&e), evaluate(&e));
    assert_eq!(e, before);
}
