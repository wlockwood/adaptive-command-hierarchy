use ach_core::{opening_investment, platoon_policy::PolicyBehavior, policy::DensePolicy};
use ach_train::{
    opening_ppo::{OpeningPpoConfig, OpeningPpoState, ReferenceCache},
    quartermaster_sandbox::{REWARD_CONTRACT, SandboxScenarios},
};
use std::path::Path;

#[test]
fn pinned_pressure_profile_retimes_the_ordinary_wave_without_moving_stress_events() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let source = "ab".repeat(32);
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema": "ach-quartermaster-pressure-onset-v1",
        "source_sha256": source,
        "first_asset_pressure_ticks": [5400],
    }))
    .unwrap();
    let setup = || {
        SandboxScenarios::load(&root)
            .unwrap()
            .with_decision_seconds(3)
            .unwrap()
    };
    let legacy = setup();
    let calibrated = setup().with_pressure_onsets(&bytes).unwrap();
    assert_eq!(
        calibrated.pressure_onsets_source_sha256(),
        Some(source.as_str())
    );
    assert_eq!(
        calibrated.pressure_onsets_sha256().unwrap(),
        minibar::learn::content_hash::sha256(&bytes)
    );
    assert_eq!(
        calibrated.reward_contract(),
        format!(
            "{}-pressure-onsets-v1-{}",
            legacy.reward_contract(),
            calibrated.pressure_onsets_sha256().unwrap()
        )
    );
    let contacts = opening_investment::INPUT_NAMES
        .iter()
        .position(|name| *name == "current_contacts_scale")
        .unwrap();
    let actor = opening_investment::zeroed_model(0).unwrap();
    let observations = |suite: &SandboxScenarios, index| {
        suite
            .sample(index, 17)
            .unwrap()
            .trace_observations(&actor)
            .unwrap()
            .0
    };
    let first_contact = |rows: &[opening_investment::InvestmentDecision]| {
        rows.iter()
            .find(|row| row.inputs[contacts] > 0.0)
            .unwrap()
            .tick
            .0
    };
    let old = observations(&legacy, 0);
    let new = observations(&calibrated, 0);
    let previous_onset = first_contact(&old);
    assert!(previous_onset < 5400);
    assert_eq!(first_contact(&new), 5400);
    assert_eq!(observations(&calibrated, 0), new);
    assert_eq!(
        old.iter()
            .take_while(|row| row.tick.0 < previous_onset)
            .collect::<Vec<_>>(),
        new.iter()
            .take_while(|row| row.tick.0 < previous_onset)
            .collect::<Vec<_>>()
    );

    // Fixture 5 declares its own factory pressure at tick 2100 after
    // tabletop scaling. The first three-second decision afterward is 2160.
    assert_eq!(first_contact(&observations(&calibrated, 4)), 2160);
}

#[test]
fn pressure_profile_rejects_out_of_horizon_observations_and_invalid_source_pins() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    for (source, ticks) in [
        ("ab".repeat(32), vec![]),
        ("ab".repeat(32), vec![9000]),
        ("not-a-pin".into(), vec![5400]),
    ] {
        let profile = serde_json::to_vec(&serde_json::json!({
            "schema": "ach-quartermaster-pressure-onset-v1",
            "source_sha256": source,
            "first_asset_pressure_ticks": ticks,
        }))
        .unwrap();
        assert!(
            SandboxScenarios::load(&root)
                .unwrap()
                .with_pressure_onsets(&profile)
                .is_err()
        );
    }
}

#[test]
fn observation_trace_matches_greedy_episode_and_exposes_legal_teacher() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let scenarios = SandboxScenarios::load(&root)
        .unwrap()
        .with_decision_seconds(3)
        .unwrap();
    let scenario = scenarios.sample(1, 92).unwrap();
    let actor = opening_investment::identity_model_with_margin(0.7).unwrap();
    let (episode, outcome) = scenario.episode(&actor, PolicyBehavior::Greedy, 0).unwrap();
    let (observations, traced_outcome) = scenario.trace_observations(&actor).unwrap();
    assert_eq!(traced_outcome, outcome);
    assert_eq!(observations.len(), episode.steps.len());
    for (row, step) in observations.iter().zip(&episode.steps) {
        assert_eq!(
            (row.tick.0, &row.inputs, row.mask, row.action),
            (step.tick, &step.inputs, step.mask, step.action)
        );
        assert!(row.mask[row.teacher_action]);
        assert_eq!(row.inputs[23 + row.teacher_action], 1.0);
        assert_eq!(
            row.logits,
            opening_investment::model_logits_f64(&actor, &row.inputs).unwrap()
        );
    }
}

#[test]
fn native_llt_offers_use_disclosed_asset_pressure_and_remaining_work_horizon() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let previous = SandboxScenarios::load(&root)
        .unwrap()
        .with_decision_seconds(3)
        .unwrap();
    let calibrated = SandboxScenarios::load(&root)
        .unwrap()
        .with_native_llt_offers()
        .with_assembly_seconds(2)
        .unwrap()
        .with_decision_seconds(3)
        .unwrap();
    assert_eq!(
        calibrated.reward_contract(),
        "ach-quartermaster-tabletop-assembly-v1-2s-decision-3s-native-llt"
    );
    let actor = opening_investment::zeroed_model(0).unwrap();
    let feature = |name| {
        opening_investment::INPUT_NAMES
            .iter()
            .position(|entry| *entry == name)
            .unwrap()
    };
    let nearby = feature("contacts_near_assets_scale");
    let contacts = feature("current_contacts_scale");
    let travel = feature("llt_travel_scale");
    let expected_return = feature("llt_expected_return_scale");
    let llt = opening_investment::ACTION_LLT;
    let mut calm_legacy_offer = false;
    let mut local_offer = false;
    let mut distant_contact = false;
    for index in 0..20 {
        let old = previous
            .sample(index, 17)
            .unwrap()
            .trace_observations(&actor)
            .unwrap()
            .0;
        calm_legacy_offer |= old
            .iter()
            .any(|row| row.inputs[nearby] == 0.0 && row.mask[llt]);
        let case = calibrated.sample(index, 17).unwrap();
        let (rows, outcome) = case.trace_observations(&actor).unwrap();
        assert!(outcome.conservation_error.metal.abs() < 1e-7);
        assert!(outcome.conservation_error.energy.abs() < 1e-7);
        for row in rows {
            distant_contact |= row.inputs[contacts] > 0.0 && row.inputs[nearby] == 0.0;
            if row.inputs[nearby] == 0.0 {
                assert!(!row.mask[llt]);
            }
            if row.mask[llt] {
                local_offer = true;
                let seconds = row.tick.0 as f64 / 30.0;
                let scaled_travel = f64::from(row.inputs[travel]);
                let travel_seconds = 30.0 * scaled_travel / (1.0 - scaled_travel);
                // The pinned ARM Commander builds an 85-metal LLT in 8 seconds.
                let value = (300.0 - seconds - travel_seconds - 8.0) / 85.0;
                assert!(
                    (f64::from(row.inputs[expected_return]) - value / (value + 1.0)).abs() < 1e-6
                );
            }
        }
    }
    assert!(calm_legacy_offer && local_offer && distant_contact);
}

#[test]
fn native_economy_prices_quotes_over_productive_time_and_preserves_the_selected_site() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/quartermaster-stress");
    let load = || {
        SandboxScenarios::load(&root)
            .unwrap()
            .with_decision_seconds(3)
            .unwrap()
    };
    let legacy = load().with_native_llt_offers();
    let calibrated = load().with_native_economy_offers();
    assert!(calibrated.reward_contract().ends_with("-native-economy"));
    let actor = opening_investment::identity_model().unwrap();
    let feature = |name: &str| {
        opening_investment::INPUT_NAMES
            .iter()
            .position(|entry| *entry == name)
            .unwrap()
    };
    let mut checked = [0; 3];
    for index in 0..8 {
        let trace = |scenarios: &SandboxScenarios| {
            scenarios
                .sample(index, 17)
                .unwrap()
                .trace_observations(&actor)
                .unwrap()
        };
        let (old_rows, old_outcome) = trace(&legacy);
        let (new_rows, new_outcome) = trace(&calibrated);
        assert_eq!(old_outcome, new_outcome);
        assert_eq!(old_rows.len(), new_rows.len());
        for (old, new) in old_rows.iter().zip(&new_rows) {
            assert_eq!(
                (old.tick, old.mask, old.action),
                (new.tick, new.mask, new.action)
            );
            let wind = old.inputs[feature("wind_allowed")] > 0.0;
            let (power_index, power_cost, power_work) = if wind {
                (1, 40.0, 1600.0)
            } else {
                (2, 155.0, 2600.0)
            };
            for (index, action, name, cost, work) in [
                (0, opening_investment::ACTION_MEX, "mex", 50.0, 1800.0),
                (
                    power_index,
                    opening_investment::ACTION_POWER,
                    "power",
                    power_cost,
                    power_work,
                ),
            ] {
                if old.mask[action] {
                    checked[index] += 1;
                    let field = feature(&format!("{name}_expected_return_scale"));
                    let old_return = f64::from(old.inputs[field]);
                    let output = old_return / (1.0 - old_return);
                    let travel = f64::from(old.inputs[feature(&format!("{name}_travel_scale"))]);
                    let travel = 30.0 * travel / (1.0 - travel);
                    let seconds = old.tick.0 as f64 / 30.0;
                    let expected = output * (300.0 - seconds - travel - work / 300.0) / cost;
                    assert!(
                        (f64::from(new.inputs[field]) - expected / (expected + 1.0)).abs() < 1e-6
                    );
                }
            }
            let llt_return = feature("llt_expected_return_scale");
            assert_eq!(old.inputs[llt_return], new.inputs[llt_return]);
        }
    }
    assert!(checked.into_iter().all(|count| count > 0), "{checked:?}");
}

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
    let delayed = SandboxScenarios::load(&root)
        .unwrap()
        .with_assembly_seconds(11)
        .unwrap();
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
