use ach_core::{opening_temporal::*, CoreError, ResourceAmount, Tick};

fn start(ticks_per_second: u32) -> TemporalOpening {
    let mut opening = TemporalOpening::new(ticks_per_second).unwrap();
    opening
        .observe(
            Tick(0),
            ResourceAmount::default(),
            ResourceAmount::default(),
            CombatAvailability::default(),
        )
        .unwrap();
    opening
}
fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-9, "{actual} != {expected}");
}

#[test]
fn equal_terminal_production_rewards_earlier_actual_generation() {
    let mut early = start(2);
    let mut late = start(2);
    for tick in 1..=2 {
        early
            .observe(
                Tick(tick),
                ResourceAmount::new(100., 0.),
                ResourceAmount::default(),
                CombatAvailability::default(),
            )
            .unwrap();
        late.observe(
            Tick(tick),
            ResourceAmount::new(if tick == 1 { 0. } else { 100. }, 0.),
            ResourceAmount::default(),
            CombatAvailability::default(),
        )
        .unwrap();
    }
    let early = early.result();
    let late = late.result();
    assert_eq!(early.cumulative_generated, late.cumulative_generated);
    close(early.metal_generated_time, 100.);
    close(late.metal_generated_time, 50.);
    assert!(early.metal_usable_time > late.metal_usable_time);
    close(early.elapsed_seconds, 1.);
    assert_eq!(early.schema_version, 1);
}

#[test]
fn separate_resource_channels_and_overflow_do_not_create_useful_income() {
    let mut opening = start(1);
    opening
        .observe(
            Tick(1),
            ResourceAmount::new(10., 200.),
            ResourceAmount::new(10., 50.),
            CombatAvailability::default(),
        )
        .unwrap();
    let result = opening.result();
    close(result.metal_generated_time, 10.);
    close(result.energy_generated_time, 200.);
    close(result.metal_usable_time, 0.);
    close(result.energy_usable_time, 150.);
    close(result.metal_overflow_time, 10.);
    close(result.energy_overflow_time, 50.);
    assert_eq!(result.usable_generated, ResourceAmount::new(0., 150.));
    // Clamping generated-minus-overflow cannot turn overflow into production.
    opening
        .observe(
            Tick(2),
            ResourceAmount::new(10., 200.),
            ResourceAmount::new(20., 250.),
            CombatAvailability::default(),
        )
        .unwrap();
    assert_eq!(opening.result().usable_generated, ResourceAmount::default());
    close(opening.result().metal_usable_time, 0.);
    close(opening.result().energy_usable_time, 150.);
}

#[test]
fn earlier_real_release_counts_next_interval_and_horizon_release_has_no_instant_credit() {
    let ready = CombatAvailability {
        nominal_dps: 10.,
        remaining_hp: 100.,
    };
    let mut early = start(1);
    let mut late = start(1);
    early
        .observe(
            Tick(1),
            ResourceAmount::default(),
            ResourceAmount::default(),
            ready,
        )
        .unwrap();
    assert_eq!(early.result().combat_dps_seconds, 0.);
    early
        .observe(
            Tick(2),
            ResourceAmount::default(),
            ResourceAmount::default(),
            ready,
        )
        .unwrap();
    late.observe(
        Tick(1),
        ResourceAmount::default(),
        ResourceAmount::default(),
        CombatAvailability::default(),
    )
    .unwrap();
    late.observe(
        Tick(2),
        ResourceAmount::default(),
        ResourceAmount::default(),
        ready,
    )
    .unwrap();
    close(early.result().combat_dps_seconds, 10.);
    close(early.result().combat_hp_seconds, 100.);
    close(late.result().combat_dps_seconds, 0.);
    close(late.result().combat_hp_seconds, 0.);
}

#[test]
fn dead_unit_stops_future_availability_and_damage_reduces_future_hp_integral() {
    let mut opening = start(1);
    for (tick, combat) in [
        (
            1,
            CombatAvailability {
                nominal_dps: 10.,
                remaining_hp: 100.,
            },
        ),
        (
            2,
            CombatAvailability {
                nominal_dps: 10.,
                remaining_hp: 25.,
            },
        ),
        (3, CombatAvailability::default()),
        (4, CombatAvailability::default()),
    ] {
        opening
            .observe(
                Tick(tick),
                ResourceAmount::default(),
                ResourceAmount::default(),
                combat,
            )
            .unwrap();
    }
    close(opening.result().combat_dps_seconds, 20.);
    close(opening.result().combat_hp_seconds, 125.);
}

#[test]
fn initial_bank_and_missing_skipped_duplicate_or_retrograde_ticks_are_rejected_atomically() {
    assert!(TemporalOpening::new(0).is_err());
    let mut opening = TemporalOpening::new(30).unwrap();
    let empty = opening.result();
    assert_eq!(empty.observed_through_tick, None);
    assert!(opening
        .observe(
            Tick(1),
            ResourceAmount::default(),
            ResourceAmount::default(),
            CombatAvailability::default()
        )
        .is_err());
    assert!(opening
        .observe(
            Tick(0),
            ResourceAmount::new(1000., 1000.),
            ResourceAmount::default(),
            CombatAvailability::default()
        )
        .is_err());
    assert_eq!(opening.result(), empty);
    opening
        .observe(
            Tick(0),
            ResourceAmount::default(),
            ResourceAmount::default(),
            CombatAvailability::default(),
        )
        .unwrap();
    for tick in [Tick(0), Tick(2)] {
        let before = opening.result();
        assert!(opening
            .observe(
                tick,
                ResourceAmount::default(),
                ResourceAmount::default(),
                CombatAvailability::default()
            )
            .is_err());
        assert_eq!(opening.result(), before);
    }
    opening
        .observe(
            Tick(1),
            ResourceAmount::default(),
            ResourceAmount::default(),
            CombatAvailability::default(),
        )
        .unwrap();
    let before = opening.result();
    assert!(opening
        .observe(
            Tick(0),
            ResourceAmount::default(),
            ResourceAmount::default(),
            CombatAvailability::default()
        )
        .is_err());
    assert_eq!(opening.result(), before);
}

#[test]
fn invalid_numbers_and_cumulative_regression_do_not_mutate_or_consume_ticks() {
    let mut opening = start(1);
    opening
        .observe(
            Tick(1),
            ResourceAmount::new(10., 20.),
            ResourceAmount::new(2., 3.),
            CombatAvailability::default(),
        )
        .unwrap();
    for bad in [-1., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for field in 0..6 {
            let mut generated = ResourceAmount::new(10., 20.);
            let mut overflow = ResourceAmount::new(2., 3.);
            let mut combat = CombatAvailability::default();
            match field {
                0 => generated.metal = bad,
                1 => generated.energy = bad,
                2 => overflow.metal = bad,
                3 => overflow.energy = bad,
                4 => combat.nominal_dps = bad,
                _ => combat.remaining_hp = bad,
            }
            let before = opening.result();
            assert!(opening
                .observe(Tick(2), generated, overflow, combat)
                .is_err());
            assert_eq!(opening.result(), before);
        }
    }
    for (generated, overflow) in [
        (ResourceAmount::new(9., 20.), ResourceAmount::new(2., 3.)),
        (ResourceAmount::new(10., 20.), ResourceAmount::new(1., 3.)),
    ] {
        let before = opening.result();
        assert!(opening
            .observe(Tick(2), generated, overflow, CombatAvailability::default())
            .is_err());
        assert_eq!(opening.result(), before);
    }
    opening
        .observe(
            Tick(2),
            ResourceAmount::new(10., 20.),
            ResourceAmount::new(2., 3.),
            CombatAvailability::default(),
        )
        .unwrap();
    assert_eq!(opening.result().observed_through_tick, Some(Tick(2)));
}

fn scoring() -> TemporalScoreConfig {
    TemporalScoreConfig {
        normalizers: TemporalChannels {
            usable_metal: 200.,
            usable_energy: 400.,
            combat_dps: 10.,
            combat_hp: 100.,
        },
        weights: TemporalChannels {
            usable_metal: 1.,
            usable_energy: 2.,
            combat_dps: 3.,
            combat_hp: 4.,
        },
    }
}

#[test]
fn optional_scoring_exposes_explicit_four_channel_components_without_changing_metrics() {
    let mut opening = start(1);
    for tick in 1..=2 {
        opening
            .observe(
                Tick(tick),
                ResourceAmount::new(100., 200.),
                ResourceAmount::default(),
                CombatAvailability {
                    nominal_dps: 10.,
                    remaining_hp: 100.,
                },
            )
            .unwrap();
    }
    let before = opening.result();
    let score = before.score(&scoring()).unwrap();
    assert_eq!(score.schema_version, 1);
    assert_eq!(
        score.normalized,
        TemporalChannels {
            usable_metal: 1.,
            usable_energy: 1.,
            combat_dps: 1.,
            combat_hp: 1.
        }
    );
    assert_eq!(score.weighted, scoring().weights);
    close(score.total, 10.);
    assert_eq!(opening.result(), before);
    let mut zero = scoring();
    zero.weights = TemporalChannels {
        usable_metal: 0.,
        usable_energy: 0.,
        combat_dps: 0.,
        combat_hp: 0.,
    };
    assert_eq!(before.score(&zero).unwrap().total, 0.);
}

#[test]
fn scores_refuse_undeclared_invalid_or_nonfinite_configuration() {
    assert_eq!(
        TemporalOpening::new(30).unwrap().result().score(&scoring()),
        Err(CoreError::MissingPrerequisite)
    );
    let result = start(1).result();
    for bad in [0., -1., f64::NAN, f64::INFINITY] {
        let mut config = scoring();
        config.normalizers.usable_metal = bad;
        assert!(result.score(&config).is_err());
        let mut config = scoring();
        config.normalizers.usable_energy = bad;
        assert!(result.score(&config).is_err());
        let mut config = scoring();
        config.normalizers.combat_dps = bad;
        assert!(result.score(&config).is_err());
        let mut config = scoring();
        config.normalizers.combat_hp = bad;
        assert!(result.score(&config).is_err());
    }
    for bad in [-1., f64::NAN, f64::INFINITY] {
        let mut config = scoring();
        config.weights.combat_hp = bad;
        assert!(result.score(&config).is_err());
    }
}

#[test]
fn arithmetic_overflow_is_rejected_atomically() {
    let mut opening = start(1);
    opening
        .observe(
            Tick(1),
            ResourceAmount::new(f64::MAX, 0.),
            ResourceAmount::default(),
            CombatAvailability::default(),
        )
        .unwrap();
    let before = opening.result();
    assert!(opening
        .observe(
            Tick(2),
            ResourceAmount::new(f64::MAX, 0.),
            ResourceAmount::default(),
            CombatAvailability::default()
        )
        .is_err());
    assert_eq!(opening.result(), before);
}
