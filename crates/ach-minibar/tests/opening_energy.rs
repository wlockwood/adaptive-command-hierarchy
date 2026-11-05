use ach_minibar::opening::{energy_mix, wind_expectation};
fn contract() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/wind-contract.json")
}
#[test]
fn source_legality_and_lookup_are_separate_and_cap_is_not_multiplier() {
    assert_eq!(wind_expectation(&contract(), 0., 0.).unwrap(), (false, 0.));
    assert_eq!(wind_expectation(&contract(), 4., 4.).unwrap(), (false, 4.));
    assert_eq!(
        wind_expectation(&contract(), 0., 20.).unwrap(),
        (true, 14.9)
    );
    assert_eq!(
        wind_expectation(&contract(), 20., 20.).unwrap(),
        (true, 20.)
    );
    assert_eq!(
        wind_expectation(&contract(), 30., 30.).unwrap(),
        (true, 25.)
    );
    assert!(wind_expectation(&contract(), 20., 0.).is_err());
}
#[test]
fn initial_mix_keeps_solar_floor_and_wind_limit_with_no_wind_four_solar_grid() {
    for (allowed, wind) in [
        (false, 0.),
        (false, 4.),
        (true, 5.),
        (true, 14.9),
        (true, 20.),
        (true, 25.),
    ] {
        let (early, later) = energy_mix(allowed, wind, 20.).unwrap();
        assert_eq!(early[0], "armsolar");
        assert!((1..=3).contains(&early.iter().filter(|s| s.as_str() == "armsolar").count()));
        assert!(
            early
                .iter()
                .chain(&later)
                .filter(|s| s.as_str() == "armwin")
                .count()
                <= 6
        );
        let output = |v: &Vec<String>| {
            v.iter()
                .map(|s| if s == "armsolar" { 20. } else { wind })
                .sum::<f32>()
        };
        assert!(output(&early) >= 40.);
        assert!(output(&early) + output(&later) >= 80.);
        if !allowed {
            assert!(early.iter().chain(&later).all(|s| s == "armsolar"));
            assert_eq!(early.len() + later.len(), 4);
        }
    }
}
