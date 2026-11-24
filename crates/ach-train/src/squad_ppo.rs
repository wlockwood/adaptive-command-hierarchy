//! MiniBAR Squad headroom, PPO, and frozen-Platoon grounding.
use crate::gradient::{
    Adam, GradientAccumulator, action_log_probability, ppo_accumulate_gradient_trusted_weighted,
    value_accumulate_gradient_trusted_weighted,
};
use ach_core::policy::DensePolicy;
use ach_core::squad_policy::{
    FEATURE_SCHEMA, INPUT_NAMES, SquadDecision, SquadExecutionTrace, action_index, identity_model,
    validate_model,
};
use ach_core::{
    CombatExecution, DestructionEvidence, MissionKind, PlatoonPolicy, Point2, Region,
    SelectorPolicy, Tick, platoon_policy,
};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SquadPolicyEpisode};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const TRAINING_SOURCES: [&str; 4] = [
    "examples/bar-formation-combat/training/raid-open-road-favorable-two-defenders.json",
    "examples/bar-formation-combat/training/raid-crossfire-moderate-three-defenders.json",
    "examples/bar-formation-curriculum/training/defend-central-factory.json",
    "examples/bar-formation-curriculum/training/defend-split-approaches.json",
];
pub const DEVELOPMENT_SOURCES: [&str; 2] = [
    "examples/bar-formation-combat/development/raid-ringed-nest.json",
    "examples/bar-formation-curriculum/development/defend-eastern-factory.json",
];
pub const GROUNDING_SOURCES: [&str; 4] = [
    "examples/bar-formation-curriculum/assessment/raid-two-lane-breach.json",
    "examples/bar-formation-curriculum/assessment/defend-offset-west.json",
    "examples/bar-formation-curriculum/transfer/raid-northwest-insertion.json",
    "examples/bar-formation-curriculum/transfer/defend-northeast-factory.json",
];
const MICRO_TICKS: u64 = 540;
const TRAINING_SEEDS: [u64; 2] = [7, 19];
const DEVELOPMENT_SEEDS: [u64; 2] = [31, 43];
const GROUNDING_SEEDS: [u64; 2] = [53, 67];
const BASELINES: [SelectorPolicy; 7] = [
    SelectorPolicy::Heuristic,
    SelectorPolicy::Tactical,
    SelectorPolicy::Charge,
    SelectorPolicy::Hold,
    SelectorPolicy::Orbit,
    SelectorPolicy::Encircle,
    SelectorPolicy::Kite,
];

fn load_scenario(path: &Path) -> Result<EpisodeConfig, String> {
    let bytes = std::fs::read(path).map_err(|err| format!("read {}: {err}", path.display()))?;
    let mut scenario: EpisodeConfig =
        serde_json::from_slice(&bytes).map_err(|err| format!("parse {}: {err}", path.display()))?;
    let parent = path
        .parent()
        .ok_or("scenario requires a parent directory")?;
    for file in [&mut scenario.map_path, &mut scenario.catalog_path]
        .into_iter()
        .flatten()
    {
        if file.is_relative() {
            *file = parent.join(&file);
        }
    }
    Ok(scenario)
}

struct MicroCase {
    source: PathBuf,
    homogeneous: bool,
    config: EpisodeConfig,
    prepared: PreparedEpisode,
}

fn micro_cases(paths: &[&str], interval: u64) -> Result<Vec<MicroCase>, String> {
    if !matches!(interval, 15 | 30) {
        return Err("Squad selection interval must be 15 or 30 ticks".into());
    }
    let mut cases = Vec::new();
    for path in paths {
        let source = PathBuf::from(path);
        let original = load_scenario(&source)?;
        for homogeneous in [true, false] {
            let mut config = original.clone();
            config.name.push_str(if homogeneous {
                "-squad-homogeneous"
            } else {
                "-squad-mixed"
            });
            config.max_ticks = MICRO_TICKS;
            config.spawns.retain(|spawn| {
                !config
                    .scout_assignments
                    .iter()
                    .flatten()
                    .any(|job| spawn.name.as_ref() == Some(&job.name))
            });
            config.scout_assignments = Default::default();
            let target = config.mission_targets[0]
                .as_ref()
                .ok_or("micro source requires a mission asset")?;
            let asset = config
                .spawns
                .iter()
                .find(|spawn| spawn.name.as_ref() == Some(target))
                .ok_or("micro source asset is absent")?;
            // Keep the named target inside the attacking column's native
            // sight range after removing the source fixture's briefing scout.
            let asset_position = Point2::new(if asset.side == 0 { 1240.0 } else { 1660.0 }, 768.0);
            let map_radius = asset_position
                .x
                .max(config.map_size.x - asset_position.x)
                .hypot(asset_position.z.max(config.map_size.z - asset_position.z))
                + 32.0;
            let mut counts = [0, 0];
            let mut first = [None, None];
            for spawn in &mut config.spawns {
                if spawn.name.as_ref() == Some(target) {
                    spawn.position = asset_position;
                    spawn.health_fraction = if spawn.side == 0 { 0.5 } else { 0.35 };
                } else {
                    let side = usize::from(spawn.side);
                    let slot = counts[side];
                    counts[side] += 1;
                    if homogeneous {
                        spawn.definition = first[side]
                            .get_or_insert_with(|| spawn.definition.clone())
                            .clone();
                    }
                    let x = if side == 0 { 1330.0 } else { 1580.0 };
                    let sign = if side == 0 { -1.0 } else { 1.0 };
                    spawn.position = Point2::new(
                        x + sign * ((slot / 3) as f32 * 65.0),
                        675.0 + (slot % 3) as f32 * 90.0,
                    );
                }
            }
            for (side, bot) in config.bots.iter_mut().enumerate() {
                bot.platoon_policy = PlatoonPolicy::Legacy;
                bot.platoon_model = None;
                bot.combat_execution = CombatExecution::Historical;
                bot.destruction_evidence = DestructionEvidence::Witnessed;
                bot.request_reinforcement = false;
                bot.initial_squad_size = counts[side].max(1);
                bot.cadences.execution = 3;
                bot.cadences.squad = interval;
                bot.deadline = Tick(MICRO_TICKS);
                bot.expires = Tick(MICRO_TICKS + 30);
                bot.region = Region {
                    center: asset_position,
                    radius: map_radius,
                };
                bot.rally = asset_position;
            }
            let prepared = PreparedEpisode::new(&config).map_err(display_err)?;
            cases.push(MicroCase {
                source: source.clone(),
                homogeneous,
                config,
                prepared,
            });
        }
    }
    Ok(cases)
}

#[derive(Clone, Debug, Serialize)]
pub struct SquadScore {
    pub reward: f32,
    pub success: bool,
    pub actor_completed: bool,
    pub objective_tick: Option<u64>,
    pub named_asset_progress: f32,
    pub losses: usize,
    pub rejected_actions: usize,
    pub simulated_ticks: u64,
}

fn score(episode: &SquadPolicyEpisode, config: &EpisodeConfig) -> Result<SquadScore, String> {
    let actor = &episode.summary.outcomes[0];
    let success = actor.success && actor.mission == config.bots[0].mission;
    let objective_tick = episode.objective_success_ticks[0];
    let progress = match config.bots[0].mission {
        MissionKind::Raid => actor.raid_target_damage_fraction.unwrap_or(0.0),
        MissionKind::Defend => actor.protected_target_health_fraction.unwrap_or(0.0),
        _ => 0.0,
    };
    let time_bonus = if success && config.bots[0].mission == MissionKind::Raid {
        objective_tick.map_or(0.0, |tick| {
            0.15 * (1.0 - (tick as f32 / config.max_ticks as f32).min(1.0))
        })
    } else {
        0.0
    };
    if !progress.is_finite() || episode.summary.rejected > 0 {
        return Err(format!(
            "invalid episode {} ({} rejected actions)",
            config.name, episode.summary.rejected
        ));
    }
    Ok(SquadScore {
        reward: f32::from(success) + 0.35 * progress.clamp(0.0, 1.0) + time_bonus,
        success,
        actor_completed: actor.actor_completed,
        objective_tick,
        named_asset_progress: progress,
        losses: actor.losses,
        rejected_actions: episode.summary.rejected,
        simulated_ticks: episode.summary.ticks,
    })
}

fn run_micro(
    case: &MicroCase,
    seed: u64,
    selector: SelectorPolicy,
    model: Option<&DensePolicy>,
    sampling_seed: Option<u64>,
) -> Result<(SquadScore, Vec<SquadExecutionTrace>), String> {
    let mut config = case.config.clone();
    config.seed = seed;
    let bot = &mut config.bots[0];
    bot.selector = selector;
    bot.squad_model = model.cloned();
    bot.squad_sampling_seed = sampling_seed;
    bot.squad_trace = true;
    let episode = case
        .prepared
        .run_squad_policy_episode(&config)
        .map_err(|err| format!("{} seed {seed} ({selector:?}): {err}", config.name))?;
    let result = score(&episode, &config)?;
    let [traces, _] = episode.traces;
    if traces.is_empty()
        || traces
            .iter()
            .map(|trace| trace.squad.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            != 1
    {
        return Err(format!(
            "{} did not execute exactly one controlled squad",
            config.name
        ));
    }
    Ok((result, traces))
}

#[derive(Serialize)]
pub struct HeadroomCase {
    source: PathBuf,
    scenario: String,
    seed: u64,
    homogeneous: bool,
    results: Vec<(SelectorPolicy, SquadScore)>,
    hindsight_mode: SelectorPolicy,
    gain_over_heuristic: f32,
    gain_over_tactical: f32,
}

#[derive(Serialize)]
pub struct HeadroomReport {
    schema: &'static str,
    interval: u64,
    cases: Vec<HeadroomCase>,
    mean_gain_over_heuristic: f32,
    mean_gain_over_tactical: f32,
}

pub fn measure_headroom(interval: u64) -> Result<HeadroomReport, String> {
    let cases = micro_cases(&TRAINING_SOURCES, interval)?;
    let matched: Vec<_> = cases
        .iter()
        .flat_map(|case| TRAINING_SEEDS.map(|seed| (case, seed)))
        .collect();
    let cases: Vec<_> = matched
        .par_iter()
        .map(|&(case, seed)| {
            let results: Vec<_> = BASELINES
                .into_iter()
                .map(|selector| {
                    run_micro(case, seed, selector, None, None)
                        .map(|(result, _)| (selector, result))
                })
                .collect::<Result<_, _>>()?;
            let (hindsight_mode, hindsight) = results[2..]
                .iter()
                .max_by(|a, b| a.1.reward.total_cmp(&b.1.reward))
                .expect("five controls");
            Ok(HeadroomCase {
                source: case.source.clone(),
                scenario: case.config.name.clone(),
                seed,
                homogeneous: case.homogeneous,
                hindsight_mode: *hindsight_mode,
                gain_over_heuristic: hindsight.reward - results[0].1.reward,
                gain_over_tactical: hindsight.reward - results[1].1.reward,
                results,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(HeadroomReport {
        schema: "ach-squad-headroom-v1",
        interval,
        mean_gain_over_heuristic: mean(cases.iter().map(|row| row.gain_over_heuristic)),
        mean_gain_over_tactical: mean(cases.iter().map(|row| row.gain_over_tactical)),
        cases,
    })
}

fn mean(values: impl ExactSizeIterator<Item = f32>) -> f32 {
    let count = values.len().max(1);
    values.sum::<f32>() / count as f32
}

fn display_err(err: impl std::fmt::Display) -> String {
    err.to_string()
}

struct PpoSample {
    choice: SquadDecision,
    advantage: f32,
    return_target: f32,
}

fn append_rollout(
    batch: &mut Vec<PpoSample>,
    actor: &DensePolicy,
    critic: &DensePolicy,
    interval: u64,
    reward: f32,
    traces: Vec<SquadExecutionTrace>,
) -> Result<(), String> {
    let mut choices: Vec<_> = traces
        .into_iter()
        .filter_map(|trace| trace.decision.map(|choice| (trace.tick.0, choice)))
        .collect();
    if choices.first().is_none_or(|(tick, _)| *tick != 0)
        || choices
            .windows(2)
            .any(|pair| pair[1].0 - pair[0].0 != interval)
    {
        return Err("micro rollout violated fixed selection cadence".into());
    }
    let mut next_value = 0.0;
    let mut advantage = 0.0;
    let mut following_reward = reward;
    let mut episode_samples = Vec::with_capacity(choices.len());
    while let Some((_, choice)) = choices.pop() {
        if !choice.sampled || !choice.log_probability.is_finite() {
            return Err("PPO requires recorded stochastic behavior".into());
        }
        let recomputed =
            action_log_probability(actor, &choice.inputs, &choice.mask, choice.action)?;
        if (recomputed - f64::from(choice.log_probability)).abs() > 1.0e-4 {
            return Err("Squad rollout log probability differs from its actor".into());
        }
        let value = critic.logits(&choice.inputs).map_err(display_err)?[0];
        let delta = following_reward + 0.99 * next_value - value;
        advantage = delta + 0.99 * 0.96 * advantage;
        episode_samples.push(PpoSample {
            choice,
            advantage,
            return_target: value + advantage,
        });
        next_value = value;
        following_reward = 0.0;
    }
    batch.extend(episode_samples.into_iter().rev());
    Ok(())
}

fn ppo_update(
    actor: &mut DensePolicy,
    critic: &mut DensePolicy,
    actor_adam: &mut Adam,
    critic_adam: &mut Adam,
    samples: &[PpoSample],
) -> Result<usize, String> {
    let free = |sample: &PpoSample| sample.choice.mask.iter().filter(|&&legal| legal).count() > 1;
    let free_samples: Vec<_> = samples.iter().filter(|sample| free(sample)).collect();
    if free_samples.is_empty() {
        return Err("Squad PPO batch contains no free decisions".into());
    }
    let center = mean(free_samples.iter().map(|sample| sample.advantage));
    let scale = mean(
        free_samples
            .iter()
            .map(|sample| (sample.advantage - center).powi(2)),
    )
    .sqrt()
    .max(1.0e-4);
    let actor_weight = 1.0 / free_samples.len() as f64;
    let critic_weight = 1.0 / samples.len() as f64;
    let mut actor_gradient = GradientAccumulator::new(actor.parameters.len());
    let mut critic_gradient = GradientAccumulator::new(critic.parameters.len());
    for _ in 0..4 {
        actor.validate().map_err(display_err)?;
        critic.validate().map_err(display_err)?;
        actor_gradient.clear();
        critic_gradient.clear();
        for sample in &free_samples {
            let choice = &sample.choice;
            ppo_accumulate_gradient_trusted_weighted(
                actor,
                &choice.inputs,
                &choice.mask,
                choice.action,
                choice.log_probability,
                ((sample.advantage - center) / scale).clamp(-5.0, 5.0),
                0.2,
                0.01,
                actor_weight,
                &mut actor_gradient,
            )?;
        }
        for sample in samples {
            value_accumulate_gradient_trusted_weighted(
                critic,
                &sample.choice.inputs,
                sample.return_target,
                critic_weight,
                &mut critic_gradient,
            )?;
        }
        let actor_gradient: Vec<_> = actor_gradient
            .sum()
            .iter()
            .map(|value| *value as f32)
            .collect();
        let critic_gradient: Vec<_> = critic_gradient
            .sum()
            .iter()
            .map(|value| *value as f32)
            .collect();
        actor_adam.update(&mut actor.parameters, &actor_gradient, 0.015, 1.0)?;
        critic_adam.update(&mut critic.parameters, &critic_gradient, 0.02, 1.0)?;
    }
    Ok(free_samples.len())
}

#[derive(Clone, Debug, Serialize)]
pub struct TrainingUpdate {
    update: usize,
    rollout_episodes: usize,
    rollout_ticks: u64,
    free_decisions: usize,
    forced_decisions: usize,
    mean_training_reward: f32,
    development_reward: f32,
    development_successes: usize,
    development_cases: Vec<(String, u64, SquadScore)>,
}

#[derive(Debug, Serialize)]
pub struct TrainingReport {
    schema: &'static str,
    interval: u64,
    training_sources: [&'static str; 4],
    development_sources: [&'static str; 2],
    training_seeds: [u64; 2],
    development_seeds: [u64; 2],
    initial_development_reward: f32,
    initial_development_successes: usize,
    initial_development_cases: Vec<(String, u64, SquadScore)>,
    pub selected_update: usize,
    pub updates: Vec<TrainingUpdate>,
}

fn development_panel(
    cases: &[MicroCase],
    actor: &DensePolicy,
) -> Result<Vec<(String, u64, SquadScore)>, String> {
    let matched: Vec<_> = cases
        .iter()
        .flat_map(|case| DEVELOPMENT_SEEDS.map(|seed| (case, seed)))
        .collect();
    matched
        .par_iter()
        .map(|&(case, seed)| {
            let (result, _) = run_micro(case, seed, SelectorPolicy::Tactical, Some(actor), None)?;
            Ok((case.config.name.clone(), seed, result))
        })
        .collect()
}

pub fn train(updates: usize, interval: u64) -> Result<(DensePolicy, TrainingReport), String> {
    if !(1..=128).contains(&updates) {
        return Err("Squad PPO update count must be between 1 and 128".into());
    }
    let cases = micro_cases(&TRAINING_SOURCES, interval)?;
    let development = micro_cases(&DEVELOPMENT_SOURCES, interval)?;
    let matched: Vec<_> = cases
        .iter()
        .flat_map(|case| TRAINING_SEEDS.map(|seed| (case, seed)))
        .collect();
    let mut actor = identity_model().map_err(display_err)?;
    let mut critic = DensePolicy::zeroed(
        FEATURE_SCHEMA,
        INPUT_NAMES.map(String::from).into(),
        vec!["value".into()],
        0,
    )
    .map_err(display_err)?;
    let mut actor_adam = Adam::new(actor.parameters.len());
    let mut critic_adam = Adam::new(critic.parameters.len());
    let initial_development_cases = development_panel(&development, &actor)?;
    let mut report = TrainingReport {
        schema: "ach-squad-ppo-v1",
        interval,
        training_sources: TRAINING_SOURCES,
        development_sources: DEVELOPMENT_SOURCES,
        training_seeds: TRAINING_SEEDS,
        development_seeds: DEVELOPMENT_SEEDS,
        initial_development_reward: mean(
            initial_development_cases.iter().map(|case| case.2.reward),
        ),
        initial_development_successes: initial_development_cases
            .iter()
            .filter(|case| case.2.success)
            .count(),
        initial_development_cases,
        selected_update: 0,
        updates: Vec::new(),
    };
    let mut best = (
        (
            report.initial_development_successes,
            report.initial_development_reward,
        ),
        actor.clone(),
    );
    for update in 1..=updates {
        let episodes: Vec<_> = matched
            .par_iter()
            .enumerate()
            .map(|(index, &(case, seed))| {
                let sampling_seed = 0x2adb_449f_7b19_0cab ^ ((update as u64) << 24) ^ index as u64;
                run_micro(
                    case,
                    seed,
                    SelectorPolicy::Tactical,
                    Some(&actor),
                    Some(sampling_seed),
                )
            })
            .collect::<Result<_, _>>()?;
        let mut samples = Vec::new();
        let mut training_rewards = Vec::with_capacity(episodes.len());
        let mut rollout_ticks = 0;
        for (result, traces) in episodes {
            append_rollout(
                &mut samples,
                &actor,
                &critic,
                interval,
                result.reward,
                traces,
            )?;
            training_rewards.push(result.reward);
            rollout_ticks += result.simulated_ticks;
        }
        let free_decisions = ppo_update(
            &mut actor,
            &mut critic,
            &mut actor_adam,
            &mut critic_adam,
            &samples,
        )?;
        let development_cases = development_panel(&development, &actor)?;
        let development_reward = mean(development_cases.iter().map(|case| case.2.reward));
        let development_successes = development_cases
            .iter()
            .filter(|case| case.2.success)
            .count();
        let key = (development_successes, development_reward);
        if key > best.0 {
            best = (key, actor.clone());
            report.selected_update = update;
        }
        eprintln!(
            "Squad PPO update {update}/{updates}, {free_decisions} free decisions, development {development_successes}/{} missions ({development_reward:.3})",
            development_cases.len()
        );
        report.updates.push(TrainingUpdate {
            update,
            rollout_episodes: training_rewards.len(),
            rollout_ticks,
            free_decisions,
            forced_decisions: samples.len() - free_decisions,
            mean_training_reward: mean(training_rewards.into_iter()),
            development_reward,
            development_successes,
            development_cases,
        });
    }
    let (_, model) = best;
    validate_model(&model).map_err(display_err)?;
    Ok((model, report))
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct GroundingEvidence {
    pub squad_count: usize,
    pub simultaneous_squads: usize,
    pub executor_polls: usize,
    pub persistent_mode_polls: usize,
    pub assignment_resets: usize,
    pub authority_overrides: usize,
    pub dwell_violations: usize,
    pub persistence_violations: usize,
    pub platoon_decisions: usize,
    pub squad_decisions: usize,
    pub free_squad_decisions: usize,
    pub learned_actions: [usize; 5],
}

fn grounding_evidence(episode: &SquadPolicyEpisode) -> GroundingEvidence {
    let mut result = GroundingEvidence {
        platoon_decisions: episode.platoon_decisions[0],
        ..Default::default()
    };
    let traces = &episode.traces[0];
    let mut squads = BTreeSet::new();
    let mut last_tick = None;
    let mut at_tick = 0;
    for trace in traces {
        if last_tick != Some(trace.tick) {
            last_tick = Some(trace.tick);
            at_tick = 0;
        }
        at_tick += 1;
        result.simultaneous_squads = result.simultaneous_squads.max(at_tick);
        result.executor_polls += 1;
        result.persistent_mode_polls += usize::from(
            !trace.assignment_reset
                && !trace.authority_override
                && trace.before == Some(trace.accepted),
        );
        result.assignment_resets += usize::from(trace.assignment_reset);
        result.authority_overrides += usize::from(trace.authority_override);
        result.dwell_violations += usize::from(trace.dwell_violation);
        result.persistence_violations += usize::from(trace.persistence_violation);
        squads.insert(trace.squad.as_str());
        if let Some(decision) = &trace.decision {
            result.squad_decisions += 1;
            result.free_squad_decisions +=
                usize::from(decision.mask.iter().filter(|&&legal| legal).count() > 1);
            result.learned_actions[action_index(decision.mode())] += 1;
        }
    }
    result.squad_count = squads.len();
    result
}

#[derive(Serialize)]
struct GroundingCase {
    source: PathBuf,
    scenario: String,
    seed: u64,
    authored_parent_result: SquadScore,
    tactical_result: SquadScore,
    learned_result: SquadScore,
    tactical_evidence: GroundingEvidence,
    learned_evidence: GroundingEvidence,
    mission_regressed: bool,
    persistence_regressed: bool,
    dwell_regressed: bool,
}

#[derive(Serialize)]
pub struct GroundingReport {
    schema: &'static str,
    pub passed: bool,
    pub free_squad_decisions: usize,
    pub mission_regressions: usize,
    pub persistence_regressions: usize,
    pub dwell_regressions: usize,
    cases: Vec<GroundingCase>,
}

pub fn ground(platoon: &DensePolicy, squad: &DensePolicy) -> Result<GroundingReport, String> {
    platoon_policy::validate_model(platoon).map_err(display_err)?;
    if platoon.feature_schema != platoon_policy::FEATURE_SCHEMA_V4 {
        return Err("grounding requires a frozen ach-platoon-features-v4 actor".into());
    }
    validate_model(squad).map_err(display_err)?;
    let tactical = identity_model().map_err(display_err)?;
    let cases = GROUNDING_SOURCES
        .par_iter()
        .map(|source| {
            let source = PathBuf::from(source);
            let mut config = load_scenario(&source)?;
            let bot = &mut config.bots[0];
            bot.platoon_policy = PlatoonPolicy::Learned;
            bot.platoon_model = Some(platoon.clone());
            bot.policy_sampling = None;
            bot.policy_teacher_rollout = false;
            bot.policy_trace = true;
            bot.squad_trace = true;
            let prepared = PreparedEpisode::new(&config).map_err(display_err)?;
            let mut results = Vec::new();
            for seed in GROUNDING_SEEDS {
                config.seed = seed;
                let mut evaluate = |model: Option<&DensePolicy>| -> Result<_, String> {
                    config.bots[0].squad_model = model.cloned();
                    let episode = prepared
                        .run_squad_policy_episode(&config)
                        .map_err(display_err)?;
                    Ok((score(&episode, &config)?, grounding_evidence(&episode)))
                };
                let (authored_parent_result, _) = evaluate(None)?;
                let (tactical_result, tactical_evidence) = evaluate(Some(&tactical))?;
                let (learned_result, learned_evidence) = evaluate(Some(squad))?;
                if learned_evidence.simultaneous_squads < 2
                    || learned_evidence.platoon_decisions == 0
                {
                    return Err(format!(
                        "{} did not exercise multiple squads under the frozen platoon actor",
                        config.name
                    ));
                }
                let mission_regressed =
                    [&authored_parent_result, &tactical_result]
                        .iter()
                        .any(|baseline| {
                            (baseline.success && !learned_result.success)
                                || (baseline.actor_completed && !learned_result.actor_completed)
                        });
                results.push(GroundingCase {
                    source: source.clone(),
                    scenario: config.name.clone(),
                    seed,
                    authored_parent_result,
                    tactical_result,
                    learned_result,
                    mission_regressed,
                    persistence_regressed: learned_evidence.persistence_violations > 0,
                    dwell_regressed: learned_evidence.dwell_violations > 0,
                    tactical_evidence,
                    learned_evidence,
                });
            }
            Ok(results)
        })
        .collect::<Result<Vec<_>, String>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let free_squad_decisions = cases
        .iter()
        .map(|case| case.learned_evidence.free_squad_decisions)
        .sum();
    let mission_regressions = cases.iter().filter(|case| case.mission_regressed).count();
    let persistence_regressions = cases
        .iter()
        .filter(|case| case.persistence_regressed)
        .count();
    let dwell_regressions = cases.iter().filter(|case| case.dwell_regressed).count();
    Ok(GroundingReport {
        schema: "ach-squad-platoon-grounding-v1",
        passed: free_squad_decisions > 0
            && mission_regressions == 0
            && persistence_regressions == 0
            && dwell_regressions == 0,
        free_squad_decisions,
        mission_regressions,
        persistence_regressions,
        dwell_regressions,
        cases,
    })
}
