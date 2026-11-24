use ach_core::{opening_investment, platoon_policy::PolicyBehavior, policy::DensePolicy};
use ach_train::{
    opening_ppo::{OpeningPpoConfig, OpeningPpoState, ReferenceCache},
    quartermaster_sandbox::{REWARD_CONTRACT, SandboxScenarios},
};
use std::path::Path;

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
