use ach_core::opening_temporal::{
    CombatAvailability, TemporalChannels, TemporalOpening, TemporalScoreConfig,
};
use ach_core::outpost_outcome::{
    evaluate as evaluate_outpost, BuildEvidence, DefenseEvidence, ExtractorEvidence,
    IncomeAttribution, IncomeSample, LossReport, NativeProjectId, OutpostError, OutpostEvidence,
    OutpostOutcome, ProjectEvidence, ProjectStatus, SpendSample, OUTPOST_OUTCOME_VERSION,
};
use ach_core::{CoreError, JobId, ResourceAmount, Tick, UnitId};

fn fixed_score_config() -> TemporalScoreConfig {
    TemporalScoreConfig {
        normalizers: TemporalChannels {
            usable_metal: 100.0,
            usable_energy: 1000.0,
            combat_dps: 500.0,
            combat_hp: 2500.0,
        },
        weights: TemporalChannels {
            usable_metal: 0.4,
            usable_energy: 0.2,
            combat_dps: 0.25,
            combat_hp: 0.15,
        },
    }
}

fn step_opening(
    tps: u32,
    ticks: u64,
    gen_at: impl Fn(u64) -> ResourceAmount,
    ovf_at: impl Fn(u64) -> ResourceAmount,
    combat_at: impl Fn(u64) -> CombatAvailability,
) -> TemporalOpening {
    let mut o = TemporalOpening::new(tps).expect("valid tps");
    for t in 0..=ticks {
        o.observe(Tick(t), gen_at(t), ovf_at(t), combat_at(t))
            .expect("valid monotone step");
    }
    o
}

#[test]
fn earlier_generation_and_readiness_strictly_outscore_delayed_equivalent_final_state() {
    let cfg = fixed_score_config();
    let horizon = 180u64; // 6 seconds at 30 Hz

    // Convention: right-end cumulative generation AUC over (t-1, t].
    // Both reach cumulative (120m, 1200e) at tick 180; earlier producer activates at tick 30,
    // delayed producer activates at tick 120.
    let earlier = step_opening(
        30,
        horizon,
        |t| {
            let frac = if t <= 30 {
                0.0
            } else {
                (t - 30) as f64 / (horizon - 30) as f64
            };
            ResourceAmount::new(120.0 * frac, 1200.0 * frac)
        },
        |_| ResourceAmount::default(),
        |t| {
            if t >= 45 {
                CombatAvailability {
                    nominal_dps: 40.0,
                    remaining_hp: 250.0,
                }
            } else {
                CombatAvailability::default()
            }
        },
    );

    let delayed = step_opening(
        30,
        horizon,
        |t| {
            let frac = if t <= 120 {
                0.0
            } else {
                (t - 120) as f64 / (horizon - 120) as f64
            };
            ResourceAmount::new(120.0 * frac, 1200.0 * frac)
        },
        |_| ResourceAmount::default(),
        |t| {
            if t >= 135 {
                CombatAvailability {
                    nominal_dps: 40.0,
                    remaining_hp: 250.0,
                }
            } else {
                CombatAvailability::default()
            }
        },
    );

    let r_early = earlier.result();
    let r_late = delayed.result();
    assert!((r_early.cumulative_generated.metal - r_late.cumulative_generated.metal).abs() < 1e-9);
    assert!(r_early.metal_usable_time > r_late.metal_usable_time);
    assert!(r_early.energy_usable_time > r_late.energy_usable_time);
    assert!(r_early.combat_dps_seconds > r_late.combat_dps_seconds);
    assert!(r_early.combat_hp_seconds > r_late.combat_hp_seconds);

    let s_early = r_early.score(&cfg).expect("score");
    let s_late = r_late.score(&cfg).expect("score");
    assert!(s_early.total > s_late.total);
}

#[test]
fn terminal_tick_factory_release_and_nanoframes_yield_zero_instantaneous_army_time() {
    let cfg = fixed_score_config();
    let horizon = 90u64;

    // Left-end combat availability rule: units present ONLY at `horizon` contribute 0.0
    // across `(t-1, t]` because they have 0 completed future intervals.
    let quiet = step_opening(
        30,
        horizon,
        |t| ResourceAmount::new(t as f64 * 0.5, t as f64 * 5.0),
        |_| ResourceAmount::default(),
        |_| CombatAvailability::default(),
    );

    let terminal_dump = step_opening(
        30,
        horizon,
        |t| ResourceAmount::new(t as f64 * 0.5, t as f64 * 5.0),
        |_| ResourceAmount::default(),
        |t| {
            if t == horizon {
                CombatAvailability {
                    nominal_dps: 500.0,
                    remaining_hp: 4000.0,
                }
            } else {
                // Pre-completion nanoframe ticks must stay excluded by host contract (0.0).
                CombatAvailability::default()
            }
        },
    );

    assert_eq!(quiet.result().combat_dps_seconds, 0.0);
    assert_eq!(terminal_dump.result().combat_dps_seconds, 0.0);
    assert_eq!(terminal_dump.result().combat_hp_seconds, 0.0);
    assert_eq!(
        quiet.result().score(&cfg).unwrap(),
        terminal_dump.result().score(&cfg).unwrap()
    );
}

#[test]
fn starting_stock_refunds_spending_and_overflow_cannot_manufacture_usable_score() {
    let cfg = fixed_score_config();
    let horizon = 60u64;

    // 1. Tick(0) refuses non-zero starting stock masquerading as generated resources.
    let mut forged_start = TemporalOpening::new(30).unwrap();
    assert_eq!(
        forged_start.observe(
            Tick(0),
            ResourceAmount::new(1000.0, 1000.0),
            ResourceAmount::default(),
            CombatAvailability::default(),
        ),
        Err(CoreError::MissingPrerequisite)
    );
    assert_eq!(
        forged_start.result().score(&cfg),
        Err(CoreError::MissingPrerequisite)
    );

    // 2. Overflowing every extra unit generated yields zero additional usable resource-seconds or score.
    let no_overflow = step_opening(
        30,
        horizon,
        |t| ResourceAmount::new(t as f64 * 1.0, t as f64 * 10.0),
        |_| ResourceAmount::default(),
        |_| CombatAvailability::default(),
    );
    let pure_wasted_excess = step_opening(
        30,
        horizon,
        |t| ResourceAmount::new(t as f64 * 3.0, t as f64 * 25.0),
        |t| ResourceAmount::new(t as f64 * 2.0, t as f64 * 15.0),
        |_| CombatAvailability::default(),
    );

    assert!(
        (no_overflow.result().metal_usable_time - pure_wasted_excess.result().metal_usable_time).abs()
            < 1e-9
    );
    assert!(
        (no_overflow.result().energy_usable_time - pure_wasted_excess.result().energy_usable_time)
            .abs()
            < 1e-9
    );
    assert!(
        (no_overflow.result().score(&cfg).unwrap().total
            - pure_wasted_excess.result().score(&cfg).unwrap().total)
            .abs()
            < 1e-12
    );

    // 3. Spending / refund exploits fail OutpostEvidence accounting contracts cleanly.
    let unconfirmed_refund = OutpostEvidence {
        version: OUTPOST_OUTCOME_VERSION,
        case_id: "refund-exploit".into(),
        horizon: Tick(120),
        builder: UnitId(1),
        build: Some(BuildEvidence {
            job: JobId(7),
            builder: UnitId(1),
            definition: "armmex".into(),
            accepted: Tick(5),
            reserved: ResourceAmount::new(50.0, 500.0),
            spend: vec![SpendSample {
                tick: Tick(20),
                cumulative: ResourceAmount::new(25.0, 250.0),
            }],
            released: Some(ResourceAmount::new(25.0, 250.0)),
            project: Some(ProjectEvidence {
                project: NativeProjectId(99),
                job: JobId(7),
                builder: UnitId(1),
                placed: Tick(10),
                frame: Some(UnitId(2)),
                status: ProjectStatus::Canceled {
                    tick: Tick(30),
                    removal_confirmed: false,
                },
            }),
        }),
        losses: LossReport::default(),
    };
    assert_eq!(
        evaluate_outpost(&unconfirmed_refund),
        Err(OutpostError::UnconfirmedRefund)
    );

    let spend_without_income = OutpostEvidence {
        version: OUTPOST_OUTCOME_VERSION,
        case_id: "spend-for-spending".into(),
        horizon: Tick(120),
        builder: UnitId(1),
        build: Some(BuildEvidence {
            job: JobId(8),
            builder: UnitId(1),
            definition: "armmex".into(),
            accepted: Tick(5),
            reserved: ResourceAmount::new(50.0, 500.0),
            spend: vec![SpendSample {
                tick: Tick(40),
                cumulative: ResourceAmount::new(50.0, 500.0),
            }],
            released: None,
            project: Some(ProjectEvidence {
                project: NativeProjectId(100),
                job: JobId(8),
                builder: UnitId(1),
                placed: Tick(10),
                frame: Some(UnitId(3)),
                status: ProjectStatus::Completed {
                    tick: Tick(40),
                    extractor: ExtractorEvidence {
                        asset: UnitId(3),
                        project: NativeProjectId(100),
                        definition: "armmex".into(),
                        activated: Some(Tick(41)),
                        income: vec![], // Completed, zero attributed extractor income
                        defense: None,
                    },
                },
            }),
        }),
        losses: LossReport::default(),
    };
    let spent_report = evaluate_outpost(&spend_without_income).expect("valid");
    assert_eq!(spent_report.outcome, OutpostOutcome::CompletedUnproductive);
    assert_eq!(spent_report.attributed_metal, 0.0);
}

#[test]
fn duplicate_skipped_and_non_monotone_observations_reject_without_mutating_state() {
    let mut o = TemporalOpening::new(30).unwrap();
    o.observe(
        Tick(0),
        ResourceAmount::default(),
        ResourceAmount::default(),
        CombatAvailability {
            nominal_dps: 10.0,
            remaining_hp: 100.0,
        },
    )
    .unwrap();
    o.observe(
        Tick(1),
        ResourceAmount::new(1.0, 10.0),
        ResourceAmount::default(),
        CombatAvailability {
            nominal_dps: 10.0,
            remaining_hp: 100.0,
        },
    )
    .unwrap();
    let frozen = o.result();

    // Duplicate tick
    assert_eq!(
        o.observe(
            Tick(1),
            ResourceAmount::new(2.0, 20.0),
            ResourceAmount::default(),
            CombatAvailability::default()
        ),
        Err(CoreError::StaleRevision)
    );
    assert_eq!(o.result(), frozen);

    // Skipped tick (incomplete history)
    assert_eq!(
        o.observe(
            Tick(3),
            ResourceAmount::new(3.0, 30.0),
            ResourceAmount::default(),
            CombatAvailability::default()
        ),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(o.result(), frozen);

    // Retrograde cumulative generated
    assert_eq!(
        o.observe(
            Tick(2),
            ResourceAmount::new(0.5, 10.0),
            ResourceAmount::default(),
            CombatAvailability::default()
        ),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(o.result(), frozen);

    // Negative / NaN combat availability
    assert_eq!(
        o.observe(
            Tick(2),
            ResourceAmount::new(2.0, 20.0),
            ResourceAmount::default(),
            CombatAvailability {
                nominal_dps: f64::NAN,
                remaining_hp: 100.0,
            }
        ),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(o.result(), frozen);
    for combat in [
        CombatAvailability { nominal_dps: -1.0, remaining_hp: 100.0 },
        CombatAvailability { nominal_dps: 10.0, remaining_hp: -1.0 },
        CombatAvailability { nominal_dps: 10.0, remaining_hp: f64::INFINITY },
    ] {
        assert_eq!(
            o.observe(Tick(2), ResourceAmount::new(2.0, 20.0),
                      ResourceAmount::default(), combat),
            Err(CoreError::InvalidInput)
        );
        assert_eq!(o.result(), frozen);
    }
    // Rejected records must preserve the hidden previous-combat state as well.
    o.observe(Tick(2), ResourceAmount::new(2.0, 20.0),
              ResourceAmount::default(), CombatAvailability::default()).unwrap();
    assert!((o.result().combat_dps_seconds - 20.0 / 30.0).abs() < 1e-12);
}

#[test]
fn tick_partition_and_linear_rate_homogeneity_identities() {
    let cfg = fixed_score_config();
    // Over T = 4.0s at constant metal rate r_m = 6.0/s, energy rate r_e = 60.0/s,
    // steady combat (50 DPS, 200 HP):
    // Right-end integral identity for c(t) = r * t:
    //   sum_{k=1}^{N} r * (k * dt) * dt = 0.5 * r * T^2 + 0.5 * r * T * dt
    // Whereas steady left-end combat integral equals `combat * T` identically across partitions.
    let t_sec = 4.0_f64;
    let r_m = 6.0_f64;
    let r_e = 60.0_f64;
    let dps = 50.0_f64;
    let hp = 200.0_f64;

    let r30 = step_opening(
        30,
        120,
        |t| ResourceAmount::new(r_m * (t as f64 / 30.0), r_e * (t as f64 / 30.0)),
        |_| ResourceAmount::default(),
        |_| CombatAvailability {
            nominal_dps: dps,
            remaining_hp: hp,
        },
    )
    .result();

    let r60 = step_opening(
        60,
        240,
        |t| ResourceAmount::new(r_m * (t as f64 / 60.0), r_e * (t as f64 / 60.0)),
        |_| ResourceAmount::default(),
        |_| CombatAvailability {
            nominal_dps: dps,
            remaining_hp: hp,
        },
    )
    .result();

    assert!((r30.elapsed_seconds - t_sec).abs() < 1e-12);
    assert!((r60.elapsed_seconds - t_sec).abs() < 1e-12);
    assert!((r30.combat_dps_seconds - dps * t_sec).abs() < 1e-9);
    assert!((r60.combat_dps_seconds - dps * t_sec).abs() < 1e-9);
    assert!((r30.combat_hp_seconds - hp * t_sec).abs() < 1e-9);
    assert!((r60.combat_hp_seconds - hp * t_sec).abs() < 1e-9);

    let expected_diff_m = 0.5 * r_m * t_sec * (1.0 / 30.0 - 1.0 / 60.0);
    assert!(((r30.metal_usable_time - r60.metal_usable_time) - expected_diff_m).abs() < 1e-9);
    let expected_diff_e = 0.5 * r_e * t_sec * (1.0 / 30.0 - 1.0 / 60.0);
    assert!(((r30.energy_usable_time - r60.energy_usable_time) - expected_diff_e).abs() < 1e-9);
    // Independent closed-form channel totals: 48.4 M*s, 484 E*s,
    // 200 DPS*s, 800 HP*s with the fixed declared scales and weights.
    assert!((r30.score(&cfg).unwrap().total - 0.4384).abs() < 1e-12);


    // Metamorphic check: doubling rate (without changing horizon) doubles score linearly (no double counting).
    let r30_double = step_opening(
        30,
        120,
        |t| ResourceAmount::new(2.0 * r_m * (t as f64 / 30.0), 2.0 * r_e * (t as f64 / 30.0)),
        |_| ResourceAmount::default(),
        |_| CombatAvailability {
            nominal_dps: 2.0 * dps,
            remaining_hp: 2.0 * hp,
        },
    )
    .result();

    let s1 = r30.score(&cfg).unwrap().total;
    let s2 = r30_double.score(&cfg).unwrap().total;
    assert!((s2 - 2.0 * s1).abs() < 1e-11);
}

#[test]
fn unit_replacement_and_sacrifice_vs_defended_asset_distinction() {
    let cfg = fixed_score_config();
    let horizon = 120u64; // 4 seconds

    // Original unit (30 DPS, 300 HP) holds throughout vs killed at t=60 and replaced at t=61
    // (1 dead transition tick = 1/30s).
    let continuous = step_opening(
        30,
        horizon,
        |_| ResourceAmount::default(),
        |_| ResourceAmount::default(),
        |_| CombatAvailability {
            nominal_dps: 30.0,
            remaining_hp: 300.0,
        },
    );
    let replaced = step_opening(
        30,
        horizon,
        |_| ResourceAmount::default(),
        |_| ResourceAmount::default(),
        |t| {
            if t == 60 {
                CombatAvailability::default()
            } else {
                CombatAvailability {
                    nominal_dps: 30.0,
                    remaining_hp: 300.0,
                }
            }
        },
    );
    // Difference is exactly 1 interval `dt = 1/30`.
    let diff = continuous.result().combat_dps_seconds - replaced.result().combat_dps_seconds;
    assert!((diff - 1.0).abs() < 1e-9, "1 tick gap at 30 DPS = 1.0 dps*s");
    assert!(continuous.result().score(&cfg).unwrap().total > replaced.result().score(&cfg).unwrap().total);

    // Authorized defense outcome separates ProductiveSurviving from ProductiveLost & CompletedUnproductive.
    let defended = OutpostEvidence {
        version: OUTPOST_OUTCOME_VERSION,
        case_id: "defended-outpost".into(),
        horizon: Tick(300),
        builder: UnitId(1),
        build: Some(BuildEvidence {
            job: JobId(1),
            builder: UnitId(1),
            definition: "armmex".into(),
            accepted: Tick(10),
            reserved: ResourceAmount::new(50.0, 500.0),
            spend: vec![SpendSample {
                tick: Tick(70),
                cumulative: ResourceAmount::new(50.0, 500.0),
            }],
            released: None,
            project: Some(ProjectEvidence {
                project: NativeProjectId(1),
                job: JobId(1),
                builder: UnitId(1),
                placed: Tick(20),
                frame: Some(UnitId(2)),
                status: ProjectStatus::Completed {
                    tick: Tick(70),
                    extractor: ExtractorEvidence {
                        asset: UnitId(2),
                        project: NativeProjectId(1),
                        definition: "armmex".into(),
                        activated: Some(Tick(71)),
                        income: vec![IncomeSample {
                            tick: Tick(150),
                            extractor: UnitId(2),
                            attribution: IncomeAttribution::PerExtractor,
                            metal: 120.0,
                        }],
                        defense: Some(DefenseEvidence {
                            protected: UnitId(2),
                            started: Tick(80),
                            survivor: Some(UnitId(2)),
                            lost: None,
                        }),
                    },
                },
            }),
        }),
        losses: LossReport {
            constructor: ResourceAmount::default(),
            support: ResourceAmount::new(40.0, 300.0),
            static_assets: ResourceAmount::default(),
            constructor_lost: None,
        },
    };
    let defended_rep = evaluate_outpost(&defended).expect("defended");
    assert_eq!(defended_rep.outcome, OutpostOutcome::ProductiveSurviving);
    assert_eq!(defended_rep.attributed_metal, 120.0);
    assert_eq!(defended_rep.losses.support, ResourceAmount::new(40.0, 300.0));
    assert_eq!(defended_rep.spent, ResourceAmount::new(50.0, 500.0));

    fn extractor(evidence: &mut OutpostEvidence) -> &mut ExtractorEvidence {
        let project = evidence.build.as_mut().unwrap().project.as_mut().unwrap();
        match &mut project.status {
            ProjectStatus::Completed { extractor, .. } => extractor,
            _ => panic!("completed fixture required"),
        }
    }

    let mut no_support_loss = defended.clone();
    no_support_loss.losses.support = ResourceAmount::default();
    let no_support_report = evaluate_outpost(&no_support_loss).unwrap();
    assert_eq!(no_support_report.outcome, OutpostOutcome::ProductiveSurviving);
    assert_eq!(no_support_report.attributed_metal, defended_rep.attributed_metal);
    assert_eq!(no_support_report.losses.support, ResourceAmount::default());

    let mut lost_asset = defended.clone();
    extractor(&mut lost_asset).defense = Some(DefenseEvidence {
        protected: UnitId(2), started: Tick(80), survivor: None, lost: Some(Tick(200)),
    });
    let lost_report = evaluate_outpost(&lost_asset).unwrap();
    assert_eq!(lost_report.outcome, OutpostOutcome::ProductiveLost);
    assert_eq!(lost_report.asset_lost, Some(Tick(200)));
    assert_eq!(lost_report.attributed_metal, 120.0); // Earned before loss, never fabricated after it.
    assert_eq!(lost_report.losses.support, defended_rep.losses.support);

    let mut survival_unknown = defended.clone();
    extractor(&mut survival_unknown).defense = None;
    assert_eq!(evaluate_outpost(&survival_unknown).unwrap().outcome,
               OutpostOutcome::ProductiveSurvivalUnknown);

    let mut unproductive = defended.clone();
    extractor(&mut unproductive).income.clear();
    assert_eq!(evaluate_outpost(&unproductive).unwrap().outcome,
               OutpostOutcome::CompletedUnproductive);

    let mut substituted = defended.clone();
    extractor(&mut substituted).defense.as_mut().unwrap().survivor = Some(UnitId(3));
    assert_eq!(evaluate_outpost(&substituted), Err(OutpostError::SubstitutedAsset));

    let mut team_total = defended.clone();
    extractor(&mut team_total).income[0].attribution = IncomeAttribution::TeamTotal;
    assert_eq!(evaluate_outpost(&team_total), Err(OutpostError::TeamTotalIncome));

    let mut foreign_income = defended.clone();
    extractor(&mut foreign_income).income[0].extractor = UnitId(3);
    assert_eq!(evaluate_outpost(&foreign_income), Err(OutpostError::ForeignIncome));

    let mut premature_income = defended.clone();
    extractor(&mut premature_income).income[0].tick = Tick(60);
    assert_eq!(evaluate_outpost(&premature_income), Err(OutpostError::IncomeBeforeCompletion));

    let mut inactive_income = defended.clone();
    extractor(&mut inactive_income).activated = None;
    assert_eq!(evaluate_outpost(&inactive_income), Err(OutpostError::IncomeBeforeActivation));
    // No sacrifice authorization/utility field exists in this accounting API.
    // These distinctions cannot establish that a support loss was useful or authorized.
}
