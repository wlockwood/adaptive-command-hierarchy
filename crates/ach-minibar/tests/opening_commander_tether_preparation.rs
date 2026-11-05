use ach_core::Point2;
use ach_minibar::opening::{OpeningConfig, OpeningSitePolicy, prepare_opening};

fn config(producer: &str, distance: f32) -> OpeningConfig {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut c: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    c.resolve_paths(path.parent().unwrap());
    c.adaptive_energy = None;
    let mut step = c.plans[0]
        .iter()
        .find(|j| j.definition == "armrad")
        .unwrap()
        .clone();
    step.producer_definition = Some(producer.into());
    step.position = Point2::new(c.starts[0].position.x + distance, c.starts[0].position.z);
    step.after = Some(vec![]);
    step.siting = None;
    c.plans[0].push(step);
    c
}

#[test]
fn rejects_fixed_commander_work_that_live_admission_would_tether_forever() {
    let c = config("armcom", 704.);
    let error = prepare_opening(&c)
        .err()
        .expect("known impossible fixed site must fail before World");
    assert!(
        error.to_string().contains("commander home tether"),
        "{error}"
    );
    assert!(error.to_string().contains("side 0"), "{error}");
}

#[test]
fn uses_the_configured_tether_instead_of_a_second_constant() {
    let mut c = config("armcom", 704.);
    c.adaptive_economy.as_mut().unwrap().safety.home_radius = 720.;
    assert!(prepare_opening(&c).is_ok());
}

#[test]
fn does_not_claim_static_impossibility_for_constructor_or_runtime_siting() {
    assert!(prepare_opening(&config("armck", 704.)).is_ok());
    let mut c = config("armcom", 704.);
    c.plans[0].last_mut().unwrap().siting = Some(OpeningSitePolicy::Coverage);
    assert!(prepare_opening(&c).is_ok());
}

#[test]
fn leaves_non_economic_scripted_admission_unchanged() {
    let mut c = config("armcom", 704.);
    c.adaptive_economy = None;
    c.builder_scheduling = Default::default();
    assert!(prepare_opening(&c).is_ok());
}
