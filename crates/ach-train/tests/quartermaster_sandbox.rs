use ach_core::{opening_investment, platoon_policy::PolicyBehavior, policy::DensePolicy};
use ach_train::{
    opening_ppo::{OpeningPpoConfig, OpeningPpoState, ReferenceCache},
    quartermaster_sandbox::{REWARD_CONTRACT, SandboxScenarios},
};
use std::path::Path;

#[test]
fn native_investment_cadence_changes_polls_and_pairs_actor_to_same_teacher() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let scenarios = SandboxScenarios::load(&root)
        .unwrap()
        .with_assembly_seconds(1)
        .unwrap()
        .with_decision_seconds(3)
        .unwrap();
    let scenario = scenarios.sample(0, 17).unwrap();
    let actor = opening_investment::identity_model().unwrap();
    let (episode, candidate) = scenario.episode(&actor, PolicyBehavior::Greedy, 0).unwrap();
    let (reference, teacher) = scenario.reference().unwrap();
    assert_eq!(candidate, teacher);
    assert_eq!(episode.decision_interval_ticks, 90);
    assert_eq!(reference.decision_interval_ticks, 90);
    assert_eq!(episode.steps.len(), 100);
    assert!(
        episode
            .steps
            .iter()
            .enumerate()
            .all(|(i, step)| step.tick == i as u64 * 90)
    );
    assert_eq!(
        episode.reward_contract,
        "ach-quartermaster-tabletop-assembly-v1-1s-decision-3s"
    );
    assert_eq!(episode.reward_contract, reference.reward_contract);
    assert!(candidate.conservation_error.metal.abs() < 1e-7);
    assert!(candidate.conservation_error.energy.abs() < 1e-7);
}

#[test]
fn post_release_assembly_changes_delivery_timing_with_paired_resource_conservation() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let instant = SandboxScenarios::load(&root).unwrap();
    let delayed = SandboxScenarios::load(&root).unwrap().with_assembly_seconds(11).unwrap();
    let actor = opening_investment::identity_model().unwrap();
    let mut delivery_changed = false;
    for index in 0..10 {
        let (_, old) = instant.sample(index, 17).unwrap().reference().unwrap();
        let scenario = delayed.sample(index, 17).unwrap();
        let (reference, teacher) = scenario.reference().unwrap();
        let (episode, candidate) = scenario.episode(&actor, PolicyBehavior::Greedy, 0).unwrap();
        assert_eq!(candidate, teacher);
        assert_eq!(reference.reward_contract, delayed.reward_contract());
        assert_eq!(episode.reward_contract, reference.reward_contract);
        assert_ne!(reference.reward_contract, REWARD_CONTRACT);
        assert!(teacher.conservation_error.metal.abs() < 1e-7);
        assert!(teacher.conservation_error.energy.abs() < 1e-7);
        delivery_changed |= old.deliveries != teacher.deliveries;
    }
    assert!(delivery_changed);
}

#[test]
fn seeded_fixture_rollouts_feed_valid_on_policy_batches_and_conserve_resources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let scenarios = SandboxScenarios::load(&root).unwrap();
    let actor = opening_investment::zeroed_model(0).unwrap();
    let critic = DensePolicy::zeroed(
        opening_investment::INVESTMENT_SCHEMA,
        actor.input_names.clone(),
        vec!["value".into()],
        0,
    )
    .unwrap();
    let mut state = OpeningPpoState::new(
        OpeningPpoConfig::new(REWARD_CONTRACT),
        actor,
        critic,
        10,
        17,
    )
    .unwrap();
    state.budget_mut().reserve(10).unwrap();

    let mut episodes = Vec::new();
    let mut references = ReferenceCache::default();
    for index in 0..10 {
        let scenario = scenarios.sample(index, 17).unwrap();
        let (episode, outcome) = scenario
            .episode(state.actor(), PolicyBehavior::Sampled, state.updates())
            .unwrap();
        let (same, _) = scenario
            .episode(state.actor(), PolicyBehavior::Sampled, state.updates())
            .unwrap();
        assert_eq!(episode, same);
        assert_eq!(outcome.temporal.elapsed_seconds, 300.0);
        assert!(outcome.conservation_error.metal.abs() < 1e-7);
        assert!(outcome.conservation_error.energy.abs() < 1e-7);
        assert!(outcome.deliveries <= outcome.requests);
        let (reference, baseline) = scenario.reference().unwrap();
        assert!(baseline.conservation_error.metal.abs() < 1e-7);
        assert!(baseline.conservation_error.energy.abs() < 1e-7);
        references.insert(reference).unwrap();
        episodes.push(episode);
    }
    let report = state.update(&episodes, &references).unwrap();
    assert_eq!(report.episodes, 10);
    assert!(report.actor_changed);
    assert!(report.actor_samples_by_class.iter().all(|count| *count > 0));
}
