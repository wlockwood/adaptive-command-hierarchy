//! Train and assess a bounded isolated Operations tabletop actor.
use ach_core::operations_policy::{
    self, OperationsRng, identity_model, identity_model_with_margin, new_critic,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_core::policy::DensePolicy;
use ach_train::native_retention::NativeRetention;
use ach_train::operations_ppo::{
    OperationsPpoConfig, OperationsPpoState, OperationsTabletopScenario, TabletopAdmissionWindow,
    TabletopArch, TabletopDeliveryOutcome, evaluate_tabletop_suite, simulate_tabletop_episode,
    standard_tabletop_suite, validate_admission_schedule,
};
use minibar::learn::content_hash::sha256;
use serde::Deserialize;
use std::{fs, path::PathBuf};

const USAGE: &str = "Usage: ach-operations-ppo NEW_OUTPUT_DIRECTORY [SEED] [UPDATES] [DELIVERY_CALIBRATION.json] [NATIVE_RETENTION.json] [INITIAL_ACTOR.json]";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveryCalibration {
    horizon_steps: usize,
    forecast_steps: usize,
    outcomes: Vec<TabletopDeliveryOutcome>,
    #[serde(default)]
    route_supply_by_objective: bool,
    #[serde(default)]
    admission_schedules: Option<Vec<Vec<TabletopAdmissionWindow>>>,
}

impl DeliveryCalibration {
    fn validate(&self) -> Result<(), &'static str> {
        if !(8..=64).contains(&self.horizon_steps)
            || !(1..self.horizon_steps).contains(&self.forecast_steps)
            || self.outcomes.len() > 256
            || (self.outcomes.is_empty() && self.admission_schedules.is_none())
            || self.outcomes.iter().any(|outcome| match outcome {
                TabletopDeliveryOutcome::ReadyAfter(delay) => !(1..=128).contains(delay),
                TabletopDeliveryOutcome::ReadyThenEffect { .. } => true,
                TabletopDeliveryOutcome::NoReadyAssembly => false,
            })
        {
            return Err("invalid Operations delivery calibration horizon, forecast or outcome");
        }
        if let Some(schedules) = &self.admission_schedules {
            if !self.route_supply_by_objective || !(1..=256).contains(&schedules.len()) {
                return Err(
                    "Operations admission schedules require scoped delivery and 1–256 samples",
                );
            }
            for schedule in schedules {
                validate_admission_schedule(schedule, self.horizon_steps)?;
            }
        }
        Ok(())
    }
}

fn panel(
    rng: &mut OperationsRng,
    base: &[OperationsTabletopScenario],
    repeats: usize,
    calibration: Option<&DeliveryCalibration>,
) -> Vec<OperationsTabletopScenario> {
    let mut scenarios = Vec::with_capacity(base.len() * repeats);
    let mut delivery_rng = OperationsRng::new(rng.state() ^ 0x361f_d080_d925_012c);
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
            if row.arch == TabletopArch::ProducibleSupplyDelivery
                && let Some(calibration) = calibration
            {
                row.route_supply_by_objective = calibration.route_supply_by_objective;
                if row.route_supply_by_objective {
                    let mut secondary = row.assets[0].clone();
                    secondary.id += 1;
                    secondary.strategic_value *= 0.65;
                    row.assets.push(secondary);
                }
                for asset in &mut row.assets {
                    asset.attack_arrives_step = (asset.attack_arrives_step
                        * calibration.horizon_steps)
                        .div_ceil(row.max_steps);
                    asset.deadline_step = calibration.horizon_steps;
                }
                if let Some(raid) = &mut row.raid {
                    raid.deadline_step = calibration.horizon_steps;
                }
                row.max_steps = calibration.horizon_steps;
                row.supply_delivery_steps = calibration.forecast_steps;
                let sample = delivery_rng.next_unit();
                if let Some(schedules) = &calibration.admission_schedules {
                    row.admission_schedule =
                        Some(schedules[(sample * schedules.len() as f64) as usize].clone());
                } else {
                    row.realized_delivery = Some(
                        calibration.outcomes[(sample * calibration.outcomes.len() as f64) as usize],
                    );
                }
            }
            scenarios.push(row);
        }
    }
    scenarios
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_profiles_route_explicit_quotes_only_in_the_calibrated_regime() {
        let legacy = r#"{
            "horizon_steps": 8, "forecast_steps": 2,
            "outcomes": [{"ready_after": 3}], "route_supply_by_objective": true
        }"#;
        let legacy: DeliveryCalibration = serde_json::from_str(legacy).unwrap();
        legacy.validate().unwrap();
        let explicit = r#"{
            "horizon_steps": 8, "forecast_steps": 2, "outcomes": [],
            "route_supply_by_objective": true,
            "admission_schedules": [[{"step": 4, "offers": [
                {"objective": "defend_secondary", "forecast_steps": 2,
                 "outcome": {"ready_then_effect": {"ready_after": 1, "effect_after": 2}}}
            ]}]]
        }"#;
        let mut explicit: DeliveryCalibration = serde_json::from_str(explicit).unwrap();
        explicit.validate().unwrap();
        let suite = standard_tabletop_suite();
        let rollout = |profile| panel(&mut OperationsRng::new(9), &suite, 1, Some(profile));
        let old = rollout(&legacy);
        let new = rollout(&explicit);
        assert!(old.iter().all(|case| case.admission_schedule.is_none()));
        assert_eq!(
            old[2].realized_delivery,
            Some(TabletopDeliveryOutcome::ReadyAfter(3))
        );
        assert!(
            new.iter()
                .enumerate()
                .all(|(index, case)| case.admission_schedule.is_some() == (index == 2))
        );
        assert_eq!(new[2].admission_schedule.as_ref().unwrap()[0].step, 4);
        assert_eq!(
            new[2].admission_schedule.as_ref().unwrap()[0].offers[0].outcome,
            TabletopDeliveryOutcome::ReadyThenEffect {
                ready_after: 1,
                effect_after: Some(2),
            }
        );
        assert!(new[2].realized_delivery.is_none());
        explicit.admission_schedules.as_mut().unwrap()[0][0].step = 6;
        assert!(explicit.validate().is_err());
    }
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
    let calibration_bytes = args.next().map(fs::read).transpose()?;
    let retention_bytes = args.next().map(fs::read).transpose()?;
    let warm_start_bytes = args.next().map(fs::read).transpose()?;
    if args.next().is_some() || !(1..=512).contains(&updates) {
        return Err(USAGE.into());
    }
    let calibration: Option<DeliveryCalibration> = calibration_bytes
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()?;
    if let Some(profile) = &calibration {
        profile.validate()?;
    }
    let retention = retention_bytes
        .as_deref()
        .map(|bytes| {
            NativeRetention::parse(
                bytes,
                operations_policy::OPERATIONS_POLICY_SCHEMA,
                operations_policy::FEATURE_COUNT,
                operations_policy::ACTION_COUNT,
            )
        })
        .transpose()?;
    let starting_actor = if let Some(bytes) = &warm_start_bytes {
        let actor: DensePolicy = serde_json::from_slice(bytes)?;
        operations_policy::validate_model(&actor)?;
        actor
    } else {
        identity_model_with_margin(1.0)?
    };
    if let Some(profile) = &retention
        && !profile.accepts(&starting_actor, operations_policy::model_logits_f64)?
    {
        return Err(
            "Operations initial actor does not reproduce the native retention observations".into(),
        );
    }
    fs::create_dir(&output)?;
    if let Some(bytes) = &calibration_bytes {
        fs::write(output.join("delivery-calibration.json"), bytes)?;
    }
    if let Some(bytes) = &retention_bytes {
        fs::write(output.join("native-retention.json"), bytes)?;
    }
    if let Some(bytes) = &warm_start_bytes {
        fs::write(output.join("initial-actor.json"), bytes)?;
    }
    let suite = standard_tabletop_suite();
    let windowed = calibration
        .as_ref()
        .and_then(|profile| profile.admission_schedules.as_ref());
    let contract = if windowed.is_some() {
        "ops-tabletop-windowed-scoped-delivery-v1"
    } else if calibration
        .as_ref()
        .is_some_and(|p| p.route_supply_by_objective)
    {
        "ops-tabletop-scoped-delivery-v1"
    } else if calibration.is_some() {
        "ops-tabletop-calibrated-delivery-v1"
    } else {
        "ops-tabletop-v2"
    };
    let repeats = 6;
    let episodes_per_update = suite.len() * repeats;
    let train_seed = seed ^ 0x392a_f778_d4e1_a2f0;
    let validation_seed = seed ^ 0x4b81_6884_706b_f215;
    let holdout_seed = seed ^ 0x9915_bd6c_e88b_3ad7;
    let mut environments = OperationsRng::new(train_seed);
    let validation = panel(
        &mut OperationsRng::new(validation_seed),
        &suite,
        8,
        calibration.as_ref(),
    );
    let holdout = panel(
        &mut OperationsRng::new(holdout_seed),
        &suite,
        32,
        calibration.as_ref(),
    );
    let mut config = OperationsPpoConfig::new(contract);
    config.critic_learning_rate = 0.01;
    config.entropy_coefficient = 0.025;
    let mut state = OperationsPpoState::new(
        config,
        starting_actor,
        new_critic(32, seed)?,
        updates * episodes_per_update as u64,
        seed,
    )?;
    let mut rng = OperationsRng::new(seed ^ 0x1c3b_53a9_7da5_c220);
    let identity = identity_model()?;
    let initial = evaluate_tabletop_suite(state.actor(), &validation, contract)?;
    let baseline = evaluate_tabletop_suite(&identity, &validation, contract)?;
    if warm_start_bytes.is_none() && initial != baseline {
        return Err("training initializer differs from the greedy identity baseline".into());
    }
    let mut selected = state.clone();
    let mut selected_rng = rng.state();
    let mut selected_environment_rng = environments.state();
    let mut best = initial;
    let mut rejected_by_retention = 0;
    let mut credited_windows = 0;
    let mut excluded_windows = 0;
    for update in 0..updates {
        state.budget_mut().reserve(episodes_per_update as u64)?;
        let mut batch = Vec::with_capacity(episodes_per_update);
        for (index, entry) in panel(&mut environments, &suite, repeats, calibration.as_ref())
            .iter()
            .enumerate()
        {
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
        for step in batch
            .iter()
            .flat_map(|episode| &episode.steps)
            .filter(|step| !step.is_forced())
        {
            match step.actor_credit {
                Some(true) => credited_windows += 1,
                Some(false) => excluded_windows += 1,
                None => {}
            }
        }
        state.update(&batch)?;
        if let Some(profile) = &retention
            && !profile.accepts(state.actor(), operations_policy::model_logits_f64)?
        {
            rejected_by_retention += 1;
            continue;
        }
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
    let delivery_holdout: Vec<_> = holdout
        .iter()
        .filter(|row| row.arch == TabletopArch::ProducibleSupplyDelivery)
        .cloned()
        .collect();
    let mut report = serde_json::json!({
        "schema": "ach-operations-sandbox-report-v1",
        "evidence_class": "tabletop_development",
        "reward_contract": contract,
        "actor_sha256": sha256(&actor),
        "checkpoint_sha256": sha256(checkpoint.as_bytes()),
        "delivery_calibration_sha256": calibration_bytes.as_deref().map(sha256),
        "warm_start_sha256": warm_start_bytes.as_deref().map(sha256),
        "native_retention": retention.as_ref().map(|profile| serde_json::json!({
            "sha256": retention_bytes.as_deref().map(sha256),
            "witnesses": profile.count(), "rejected_updates": rejected_by_retention,
            "selected_matches_witnesses": true,
        })),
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
            "supply_regime": {
                "cases": delivery_holdout.len(),
                "baseline_score": evaluate_tabletop_suite(&identity, &delivery_holdout, contract)?,
                "candidate_score": evaluate_tabletop_suite(selected.actor(), &delivery_holdout, contract)?,
            },
        },
    });
    if let Some(schedules) = windowed {
        report["admission_schedules"] = serde_json::json!({
            "samples": schedules.len(), "credited_polls": credited_windows, "excluded_polls": excluded_windows,
        });
    }
    fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{report}");
    Ok(())
}
