//! Train and assess a bounded isolated Operations tabletop actor.
use ach_core::operations_policy::{
    OperationsRng, identity_model, identity_model_with_margin, new_critic,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_train::operations_ppo::{
    OperationsPpoConfig, OperationsPpoState, OperationsTabletopScenario, evaluate_tabletop_suite,
    simulate_tabletop_episode, standard_tabletop_suite,
};
use minibar::learn::content_hash::sha256;
use std::{fs, path::PathBuf};

const USAGE: &str = "Usage: ach-operations-ppo NEW_OUTPUT_DIRECTORY [SEED] [UPDATES]";

fn panel(
    rng: &mut OperationsRng,
    base: &[OperationsTabletopScenario],
    repeats: usize,
) -> Vec<OperationsTabletopScenario> {
    let mut scenarios = Vec::with_capacity(base.len() * repeats);
    for repeat in 0..repeats {
        for scenario in base {
            let mut row = scenario.clone();
            row.scenario_id = format!("{}-{repeat}", row.scenario_id);
            let mut scale = || 0.85 + 0.30 * rng.next_unit();
            row.initial_ready_force *= scale();
            row.supply_force_gain *= scale();
            for asset in &mut row.assets {
                asset.strategic_value *= scale();
                asset.required_force *= scale();
                asset.threat_value *= scale();
            }
            if let Some(raid) = &mut row.raid {
                raid.strategic_value *= scale();
                raid.required_force *= scale();
                raid.threat_value *= scale();
            }
            scenarios.push(row);
        }
    }
    scenarios
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().ok_or(USAGE)?;
    if first == "--help" || first == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let output = PathBuf::from(first);
    let seed: u64 = args
        .next()
        .map(|arg| arg.to_string_lossy().parse())
        .transpose()?
        .unwrap_or(42);
    let updates: u64 = args
        .next()
        .map(|arg| arg.to_string_lossy().parse())
        .transpose()?
        .unwrap_or(60);
    if args.next().is_some() || !(1..=512).contains(&updates) {
        return Err(USAGE.into());
    }
    fs::create_dir(&output)?;
    let suite = standard_tabletop_suite();
    let contract = "ops-tabletop-v2";
    let repeats = 6;
    let episodes_per_update = suite.len() * repeats;
    let train_seed = seed ^ 0x392a_f778_d4e1_a2f0;
    let validation_seed = seed ^ 0x4b81_6884_706b_f215;
    let holdout_seed = seed ^ 0x9915_bd6c_e88b_3ad7;
    let mut environments = OperationsRng::new(train_seed);
    let validation = panel(&mut OperationsRng::new(validation_seed), &suite, 8);
    let holdout = panel(&mut OperationsRng::new(holdout_seed), &suite, 32);
    let mut config = OperationsPpoConfig::new(contract);
    config.critic_learning_rate = 0.01;
    config.entropy_coefficient = 0.025;
    let mut state = OperationsPpoState::new(
        config,
        identity_model_with_margin(1.0)?,
        new_critic(32, seed)?,
        updates * episodes_per_update as u64,
        seed,
    )?;
    let mut rng = OperationsRng::new(seed ^ 0x1c3b_53a9_7da5_c220);
    let identity = identity_model()?;
    let initial = evaluate_tabletop_suite(state.actor(), &validation, contract)?;
    let baseline = evaluate_tabletop_suite(&identity, &validation, contract)?;
    if initial != baseline {
        return Err("training initializer differs from the greedy identity baseline".into());
    }
    let mut selected = state.clone();
    let mut selected_rng = rng.state();
    let mut selected_environment_rng = environments.state();
    let mut best = initial;
    for update in 0..updates {
        state.budget_mut().reserve(episodes_per_update as u64)?;
        let mut batch = Vec::with_capacity(episodes_per_update);
        for (index, entry) in panel(&mut environments, &suite, repeats).iter().enumerate() {
            batch.push(simulate_tabletop_episode(
                entry,
                state.actor(),
                PolicyBehavior::Sampled,
                &mut rng,
                &format!("update-{update}-episode-{index}"),
                contract,
                state.updates(),
            )?);
        }
        state.update(&batch)?;
        let score = evaluate_tabletop_suite(state.actor(), &validation, contract)?;
        if score > best {
            best = score;
            selected = state.clone();
            selected_rng = rng.state();
            selected_environment_rng = environments.state();
        }
    }
    let actor = serde_json::to_vec_pretty(selected.actor())?;
    let checkpoint = selected.to_json()?;
    fs::write(output.join("actor.json"), &actor)?;
    fs::write(output.join("checkpoint.json"), &checkpoint)?;
    let report = serde_json::json!({
        "schema": "ach-operations-sandbox-report-v1",
        "evidence_class": "tabletop_development",
        "reward_contract": contract,
        "actor_sha256": sha256(&actor),
        "checkpoint_sha256": sha256(checkpoint.as_bytes()),
        "episodes": state.budget().completed(), "updates": updates,
        "seed": seed, "train_seed": train_seed, "validation_seed": validation_seed,
        "selected_update": selected.updates(), "initial_score": initial,
        "selected_rollout_rng_state": selected_rng,
        "selected_environment_rng_state": selected_environment_rng,
        "identity_score": baseline, "selected_score": best,
        "final_score": evaluate_tabletop_suite(state.actor(), &validation, contract)?,
        "holdout": {
            "seed": holdout_seed, "cases": holdout.len(),
            "candidate_score": evaluate_tabletop_suite(selected.actor(), &holdout, contract)?,
            "baseline_score": evaluate_tabletop_suite(&identity, &holdout, contract)?,
        },
    });
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{report}");
    Ok(())
}
