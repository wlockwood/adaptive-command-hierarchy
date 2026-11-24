use ach_core::strategy_policy::{ACTION_COUNT, identity_model, validate_model};
use ach_train::strategy_ppo::{
    INTERVAL_TICKS, STEPS_PER_EPISODE, StrategyTrainingConfig, simulate_episode, train,
};

#[test]
fn paired_inputs_and_identity_produce_identical_macro_metrics() {
    let identity = identity_model().unwrap();
    let scripted = simulate_episode(19, None).unwrap();
    let learned = simulate_episode(19, Some(&identity)).unwrap();
    assert_eq!(scripted, learned);
    assert_eq!(scripted.steps, STEPS_PER_EPISODE);
    assert_eq!(scripted.horizon_ticks, 9000);
    assert_eq!(
        scripted.horizon_ticks,
        u64::from(scripted.steps) * INTERVAL_TICKS
    );
    assert_eq!(
        scripted.postures.iter().sum::<u32>() + scripted.bootstrap_steps,
        scripted.steps
    );
    assert!(scripted.score.is_finite());
}

#[test]
fn ppo_updates_the_actor_and_returns_reproducible_frozen_evidence() {
    let config = StrategyTrainingConfig {
        updates: 2,
        episodes_per_update: 4,
        validation_episodes: 4,
        assessment_episodes: 4,
        seed: 19,
    };
    let (first, report) = train(config).unwrap();
    assert_eq!((first.clone(), report.clone()), train(config).unwrap());
    validate_model(&first).unwrap();
    assert_ne!(first, identity_model().unwrap());
    assert_eq!(report.updates.len(), 2);
    assert!(
        report
            .updates
            .iter()
            .all(|update| update.actor_optimizer_steps > 0)
    );
    assert!(report.updates.iter().all(|update| update.actor_samples > 0));
    assert_eq!(report.assessment_baseline.episodes, 4);
    assert_eq!(report.assessment_candidate.episodes, 4);
    assert_eq!(report.assessment_candidate.postures.len(), ACTION_COUNT);
    assert!(report.assessment_delta.is_finite());
}
