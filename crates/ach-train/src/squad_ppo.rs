//! MiniBAR Squad headroom, PPO, and frozen-Platoon grounding.
use crate::gradient::{
    Adam, GradientAccumulator, action_log_probability, ppo_accumulate_gradient_trusted_weighted,
    supervised_loss_and_gradient, value_accumulate_gradient_trusted_weighted,
};
use crate::squad_projection::{ProjectionBank, Split};
use ach_core::policy::DensePolicy;
use ach_core::squad_policy::{
    INPUT_NAMES, MODES, ROLE_FEATURE_SCHEMA, SquadDecision, SquadExecutionTrace,
    action_index, identity_model, identity_model_with_role, validate_model,
};
use ach_core::{
    CombatExecution, DestructionEvidence, Doctrine, MissionKind, PlatoonPolicy, Point2, Region,
    SelectorPolicy, Tick, platoon_policy,
};
use ach_minibar::{EpisodeConfig, PreparedEpisode, SquadMotionSample, SquadPolicyEpisode};
use minibar::learn::content_hash::sha256;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[path = "squad_grounding_panel.rs"]
mod grounding_panel;
pub use grounding_panel::{ground_native_panel, preflight_native_panel};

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
const HOLD_DELAY_GROUNDING_SEEDS: [u64; 2] = [191, 199];
const HOLD_DELAY_GROUNDING_SOURCE: &str =
    "examples/bar-extended-platoons/evaluation/defend-south-yard-rocket-pressure.json";
const PROJECTION_ASSESSMENT_SEEDS: [u64; 2] = [211, 223];
const ASSESSMENT_SEEDS: [u64; 2] = [173, 181];
const ASSESSMENT_SOURCES: [&str; 2] = [
    "examples/bar-diverse-platoons/evaluation/raid-flank-artillery-support.json",
    "examples/bar-diverse-platoons/training/defend-reflected-yard.json",
];
const HOLD_DELAY_TRAIN: &str =
    "examples/bar-withdrawal-purpose/train/parity-hold-control-a-hold.json";
const HOLD_DELAY_DEVELOPMENT: &str =
    "examples/bar-withdrawal-purpose/development/supported-fallback-b-hold.json";
const HOLD_DELAY_ASSESSMENT: &str =
    "examples/bar-withdrawal-purpose/train/outmatched-escape-a-hold.json";
const HOLD_DELAY_ASSESSMENT_SECOND: &str =
    "examples/bar-withdrawal-purpose/train/overrun-fast-escape-a-hold.json";
const PRIOR_TRAINING_PAIRS: [&str; 2] = [
    "examples/bar-withdrawal-purpose/train/damaged-valuable-regroup-a-hold.json",
    "examples/bar-withdrawal-purpose/train/supported-fallback-a-hold.json",
];
const PRIOR_DEVELOPMENT_PAIRS: [&str; 2] = [
    "examples/bar-withdrawal-purpose/development/damaged-valuable-regroup-b-hold.json",
    "examples/bar-withdrawal-purpose/development/outmatched-escape-b-hold.json",
];
const PRIOR_MISSIONS: [MissionKind; 4] = [
    MissionKind::Hold,
    MissionKind::Defend,
    MissionKind::Raid,
    MissionKind::Delay,
];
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
    parse_scenario(path, &bytes)
}

fn parse_scenario(path: &Path, bytes: &[u8]) -> Result<EpisodeConfig, String> {
    let mut scenario: EpisodeConfig =
        serde_json::from_slice(bytes).map_err(|err| format!("parse {}: {err}", path.display()))?;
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

#[derive(Clone)]
struct MicroCase {
    source: PathBuf,
    homogeneous: bool,
    config: EpisodeConfig,
    prepared: PreparedEpisode,
    seeds: Option<[u64; 2]>,
}

fn matched_trials(cases: &[MicroCase], default_seeds: [u64; 2]) -> Vec<(&MicroCase, u64)> {
    cases
        .iter()
        .flat_map(|case| case.seeds.unwrap_or(default_seeds).map(|seed| (case, seed)))
        .collect()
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
            for bot in &mut config.bots {
                bot.region = Region {
                    center: asset_position,
                    radius: map_radius,
                };
                bot.rally = asset_position;
            }
            configure_micro(&mut config, counts, interval);
            let prepared = PreparedEpisode::new(&config).map_err(display_err)?;
            cases.push(MicroCase {
                source: source.clone(),
                homogeneous,
                config,
                prepared,
                seeds: None,
            });
        }
    }
    Ok(cases)
}

fn configure_micro(config: &mut EpisodeConfig, counts: [usize; 2], interval: u64) {
    config.max_ticks = MICRO_TICKS;
    for (side, bot) in config.bots.iter_mut().enumerate() {
        bot.platoon_policy = PlatoonPolicy::Legacy;
        bot.platoon_model = None;
        bot.combat_execution = CombatExecution::Historical;
        // Captured episodes can carry route and surround policies that require
        // coordinated execution. The isolated Squad supplies its own orders.
        bot.terrain_navigation = Default::default();
        bot.terrain_route_pin = Default::default();
        bot.surround_transit = Default::default();
        bot.destruction_evidence = DestructionEvidence::Witnessed;
        bot.request_reinforcement = false;
        bot.initial_squad_size = counts[side].max(1);
        bot.cadences.execution = 3;
        bot.cadences.squad = interval;
        bot.deadline = Tick(MICRO_TICKS);
        bot.expires = Tick(MICRO_TICKS + 30);
    }
}

fn configure_delegated_cases(
    cases: &mut [MicroCase],
    platoon: &DensePolicy,
    combat_execution: CombatExecution,
) {
    configure_parent(cases, Some(platoon), combat_execution);
}

fn configure_parent(
    cases: &mut [MicroCase],
    platoon: Option<&DensePolicy>,
    combat_execution: CombatExecution,
) {
    for case in cases {
        let bot = &mut case.config.bots[0];
        bot.platoon_policy = if platoon.is_some() {
            PlatoonPolicy::Learned
        } else {
            PlatoonPolicy::Coordinated
        };
        bot.platoon_model = platoon.cloned();
        bot.combat_execution = combat_execution;
        bot.initial_squad_size = 2;
        bot.policy_sampling = None;
        bot.policy_teacher_rollout = false;
        bot.policy_trace = true;
    }
}

fn direct_micro(
    source: &Path,
    mut config: EpisodeConfig,
    interval: u64,
) -> Result<MicroCase, String> {
    let mut counts = [0, 0];
    config.spawns.retain(|spawn| {
        !config
            .scout_assignments
            .iter()
            .flatten()
            .any(|job| spawn.name.as_ref() == Some(&job.name))
    });
    config.scout_assignments = Default::default();
    for spawn in &config.spawns {
        let slot = counts
            .get_mut(usize::from(spawn.side))
            .ok_or("invalid Squad spawn side")?;
        *slot += 1;
    }
    configure_micro(&mut config, counts, interval);
    let prepared =
        PreparedEpisode::new(&config).map_err(|error| format!("{}: {error}", source.display()))?;
    Ok(MicroCase {
        source: source.to_owned(),
        homogeneous: false,
        config,
        prepared,
        seeds: None,
    })
}

fn arena_cases(
    authored: &[&str],
    hold_source: &str,
    bank: &ProjectionBank,
    split: Split,
    interval: u64,
) -> Result<Vec<MicroCase>, String> {
    let mut cases = micro_cases(authored, interval)?;
    for path in bank.paths(split) {
        cases.push(direct_micro(path, load_scenario(path)?, interval)?);
    }
    append_hold_delay_pair(&mut cases, hold_source, interval)?;
    Ok(cases)
}

fn append_hold_delay_pair(
    cases: &mut Vec<MicroCase>,
    hold_source: &str,
    interval: u64,
) -> Result<(), String> {
    let source = Path::new(hold_source);
    let hold = load_scenario(source)?;
    let mut delay = hold.clone();
    delay.name.push_str("-delay");
    delay.bots[0].mission = MissionKind::Delay;
    delay.bots[0].doctrine = Doctrine::Sacrifice;
    cases.push(direct_micro(source, hold, interval)?);
    cases.push(direct_micro(source, delay, interval)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_duration_development_preserves_original_setup() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(DEVELOPMENT_SOURCES[0]);
        let original = load_scenario(&path).unwrap();
        let mut cases = Vec::new();
        append_full_duration_cases(&mut cases, &[path.to_str().unwrap()], 15).unwrap();
        let prepared = &cases[0].config;
        assert!(prepared.max_ticks > MICRO_TICKS);
        assert_eq!(prepared.max_ticks, original.max_ticks);
        assert_eq!(prepared.bots[0].deadline, original.bots[0].deadline);
        assert_eq!(prepared.mission_targets, original.mission_targets);
        assert_eq!(prepared.spawns[0].position, original.spawns[0].position);
    }

    #[test]
    fn full_duration_hold_delay_preserve_the_authored_engagement() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(HOLD_DELAY_DEVELOPMENT);
        let original = load_scenario(&source).unwrap();
        let mut cases = Vec::new();
        append_full_duration_hold_delay(&mut cases, source.to_str().unwrap(), 30).unwrap();
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].config.bots[0].mission, MissionKind::Hold);
        assert_eq!(cases[1].config.bots[0].mission, MissionKind::Delay);
        assert_eq!(cases[1].config.bots[0].doctrine, Doctrine::Sacrifice);
        for case in cases {
            assert_eq!(case.config.max_ticks, original.max_ticks);
            assert_eq!(case.config.bots[0].deadline, original.bots[0].deadline);
            assert_eq!(case.config.bots[0].cadences.squad, 30);
            assert_eq!(case.config.mission_targets, original.mission_targets);
            assert_eq!(case.config.spawns[0].position, original.spawns[0].position);
        }
    }

    #[test]
    fn delegated_rollout_credits_irregular_choices_and_ignores_absent_grants() {
        use ach_core::squad_policy::{SquadPolicyContext, decide_squad_action};

        let actor = identity_model().unwrap();
        let critic = DensePolicy::zeroed(
            ach_core::squad_policy::FEATURE_SCHEMA,
            INPUT_NAMES.map(String::from).into(),
            vec!["value".into()],
            0,
        )
        .unwrap();
        let inputs = [0.0; INPUT_NAMES.len()];
        let decision = |mask| {
            decide_squad_action(
                &actor,
                &SquadPolicyContext {
                    inputs,
                    mask,
                    tactical: MODES[0],
                },
                Some(19),
            )
            .unwrap()
        };
        let trace = |tick, squad: &str, decision| SquadExecutionTrace {
            squad: squad.into(),
            tick: Tick(tick),
            before: None,
            accepted: MODES[0],
            assignment_reset: false,
            authority_override: false,
            dwell_violation: false,
            persistence_violation: false,
            decision,
        };
        let free = decision([true, true, false, false, false]);
        let forced = decision([true, false, false, false, false]);
        let mut samples = Vec::new();
        append_rollout(
            &mut samples,
            &actor,
            &critic,
            None,
            RolloutReturn {
                reward: 0.25,
                retention_violated: true,
            },
            vec![
                trace(12, "1", None),
                trace(33, "1", Some(free.clone())),
                trace(33, "2", Some(forced)),
                trace(177, "2", Some(free)),
            ],
        )
        .unwrap();
        assert_eq!(samples.len(), 2);
        assert!(samples.iter().all(|sample| sample.advantage == 0.25));
        assert!(samples.iter().all(|sample| sample.return_target == 0.25));
        assert!(samples.iter().all(|sample| sample.retention_violated));
    }

    #[test]
    fn direct_micro_accepts_coordinated_capture_with_navigation_and_surround() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(TRAINING_SOURCES[0]);
        let mut captured = load_scenario(&source).unwrap();
        for bot in &mut captured.bots {
            bot.platoon_policy = PlatoonPolicy::Coordinated;
            bot.combat_execution = CombatExecution::Coordinated;
            bot.terrain_navigation = ach_core::TerrainNavigation::Shortest;
            bot.surround_transit = serde_json::from_str(r#""separated""#).unwrap();
        }
        PreparedEpisode::new(&captured).unwrap();
        let original_rally = captured.bots[0].rally;
        let original_target = captured.mission_targets[0].clone();
        let case = direct_micro(&source, captured, 15).unwrap();
        assert_eq!(case.config.bots[0].mission, MissionKind::Raid);
        assert_eq!(case.config.bots[0].rally, original_rally);
        assert_eq!(case.config.mission_targets[0], original_target);
    }

    #[test]
    fn counterfactual_teacher_falls_back_to_tactical_when_its_mode_is_illegal() {
        let identity = identity_model().unwrap();
        let mut inputs = [0.0; INPUT_NAMES.len()];
        let tactical = INPUT_NAMES
            .iter()
            .position(|name| *name == "tactical_hold")
            .unwrap();
        inputs[tactical] = 1.0;
        for (mode, actor) in counterfactual_teachers(&identity).iter().enumerate() {
            assert_eq!(actor.choose(&inputs, &[true; MODES.len()]).unwrap(), mode);
            let mut legal = [true; MODES.len()];
            legal[mode] = false;
            assert_eq!(
                actor.choose(&inputs, &legal),
                identity.choose(&inputs, &legal)
            );
        }
    }

    #[test]
    fn arena_retention_uses_the_referee_outcome_for_a_lost_hold() {
        let completed_but_lost = SquadScore {
            mission: MissionKind::Hold,
            reward: 0.0,
            success: false,
            actor_completed: true,
            objective_tick: Some(451),
            named_asset_progress: 0.0,
            formation_progress: 0.0,
            losses: 6,
            rejected_actions: 0,
            simulated_ticks: MICRO_TICKS,
            delegated_free_choices: None,
            delegated_accepted_modes: None,
            native_final_state_hash: None,
        };
        let no_completion = SquadScore {
            actor_completed: false,
            objective_tick: None,
            ..completed_but_lost.clone()
        };
        assert!(retains_arena_objective(&completed_but_lost, &no_completion));
        assert!(!retains_outcome(&completed_but_lost, &no_completion));
        let preserved_hold = SquadScore {
            success: true,
            ..completed_but_lost
        };
        assert!(!retains_arena_objective(&preserved_hold, &no_completion));
    }

    #[test]
    fn paired_outcome_reward_penalizes_regressions_even_when_the_score_rises() {
        let identity = SquadScore {
            mission: MissionKind::Raid,
            reward: 0.25,
            success: false,
            actor_completed: true,
            objective_tick: None,
            named_asset_progress: 0.7,
            formation_progress: 0.7,
            losses: 1,
            rejected_actions: 0,
            simulated_ticks: MICRO_TICKS,
            delegated_free_choices: None,
            delegated_accepted_modes: None,
            native_final_state_hash: None,
        };
        let won = SquadScore {
            reward: 1.25,
            success: true,
            ..identity.clone()
        };
        let extra_loss = SquadScore {
            losses: 2,
            ..won.clone()
        };
        let lost_completion = SquadScore {
            actor_completed: false,
            ..won.clone()
        };
        let lost_objective = SquadScore {
            success: false,
            ..won.clone()
        };
        let mode = SquadFit::RoleAwareOutcomeRetention;
        let improved = mode.paired_rollout_return(&identity, &won);
        assert_eq!(improved.reward, 1.0);
        assert!(!improved.retention_violated);
        assert_eq!(mode.paired_rollout_return(&identity, &identity).reward, 0.0);
        for (baseline, candidate) in [
            (&identity, &extra_loss),
            (&identity, &lost_completion),
            (&won, &lost_objective),
        ] {
            let result = mode.paired_rollout_return(baseline, candidate);
            assert!(result.reward < 0.0);
            assert!(result.retention_violated);
        }
        assert!(
            SquadFit::RoleAwareCasualtyPenalty
                .paired_rollout_return(&identity, &extra_loss)
                .reward
                > 0.0
        );
        let severe_loss = SquadScore {
            reward: -3.75,
            ..extra_loss.clone()
        };
        assert_outcome_constraint_credit(&identity, [&identity, &extra_loss, &severe_loss]);
    }

    fn assert_outcome_constraint_credit(baseline: &SquadScore, candidates: [&SquadScore; 3]) {
        use ach_core::squad_policy::{SquadPolicyContext, decide_squad_action};

        // An advantage of -1 is above the -2 batch mean, even though the
        // rollout has already lost a unit relative to identity.
        let control = SquadFit::RoleAwareOutcomeRetention;
        let constraint = SquadFit::RoleAwareOutcomeConstraint;
        assert_eq!(constraint.actor_advantage(2.0, false), 2.0);
        assert_eq!(constraint.actor_advantage(-4.0, true), -4.0);
        let update = |mode: SquadFit| {
            let mut actor = identity_model_with_role().unwrap();
            let mut critic = DensePolicy::zeroed(
                &actor.feature_schema,
                actor.input_names.clone(),
                vec!["value".into()],
                0,
            )
            .unwrap();
            let mut actor_adam = Adam::new(actor.parameters.len());
            let mut critic_adam = Adam::new(critic.parameters.len());
            let choice = decide_squad_action(
                &actor,
                &SquadPolicyContext {
                    inputs: [0.0; INPUT_NAMES.len()],
                    mask: [true, true, false, false, false],
                    tactical: MODES[0],
                },
                Some(19),
            )
            .unwrap();
            let mut samples = Vec::new();
            for candidate in candidates {
                append_rollout(
                    &mut samples,
                    &actor,
                    &critic,
                    None,
                    mode.paired_rollout_return(baseline, candidate),
                    vec![SquadExecutionTrace {
                        squad: "1".into(),
                        tick: Tick(0),
                        before: None,
                        accepted: MODES[0],
                        assignment_reset: false,
                        authority_override: false,
                        dwell_violation: false,
                        persistence_violation: false,
                        decision: Some(choice.clone()),
                    }],
                )
                .unwrap();
            }
            let (free, credit) = ppo_update(
                &mut actor,
                &mut critic,
                &mut actor_adam,
                &mut critic_adam,
                &samples,
                mode,
            )
            .unwrap();
            assert_eq!(free, 3);
            let credit = credit.unwrap();
            assert_eq!(credit.violating_free_decisions, 2);
            assert_eq!(credit.positive_before_batch_normalization, 0);
            assert_eq!(credit.positive_after_batch_normalization, 1);
            (
                credit.positive_reward_advantages,
                actor.parameters,
                critic.parameters,
            )
        };
        let (control_credit, control_actor, control_critic) = update(control);
        let (constraint_credit, constraint_actor, constraint_critic) = update(constraint);
        assert_eq!(control_credit, 1);
        assert_eq!(constraint_credit, 0);
        assert_ne!(control_actor, constraint_actor);
        assert_eq!(control_critic, constraint_critic);
    }

    #[test]
    fn native_oracle_retains_both_outcomes_and_can_keep_identity() {
        let identity = SquadScore {
            mission: MissionKind::Hold,
            reward: 1.1,
            success: true,
            actor_completed: true,
            objective_tick: Some(300),
            named_asset_progress: 0.0,
            formation_progress: 0.3,
            losses: 0,
            rejected_actions: 0,
            simulated_ticks: 540,
            delegated_free_choices: Some(3),
            delegated_accepted_modes: Some([0, 3, 0, 0, 0]),
            native_final_state_hash: Some(1),
        };
        let mode = |selector, reward, success, actor_completed| {
            native_headroom_mode(
                selector,
                &identity,
                SquadScore {
                    reward,
                    success,
                    actor_completed,
                    ..identity.clone()
                },
                NativeMotionSummary::default(),
            )
        };
        let mut modes = vec![
            mode(SelectorPolicy::Charge, 1.3, true, false),
            mode(SelectorPolicy::Encircle, 1.35, false, true),
            mode(SelectorPolicy::Hold, 1.0, true, true),
        ];
        let mut costly = mode(SelectorPolicy::Orbit, 1.4, true, true);
        costly.score.losses += 1;
        modes.push(costly);
        assert!(!improves_native_outcome(&identity, &modes[3].score));
        let reference = [("sustained-hold".to_owned(), 19, identity.clone())];
        let trials = [("sustained-hold".to_owned(), 19, modes[0].score.clone())];
        let mut prior = MissionPrior::initial(MissionKind::Hold, &reference);
        assert!(!prior.consider(1, &reference, &trials, &[true]));
        assert!(prior.consider(1, &reference, &trials, &[false]));
        assert!(eligible_native_oracle(&identity, &modes).is_none());
        modes.push(mode(SelectorPolicy::Kite, 1.2, true, true));
        assert_eq!(
            eligible_native_oracle(&identity, &modes).unwrap().mode,
            SelectorPolicy::Kite
        );
        let tagged = |name: &str, score: &SquadScore| (name.to_owned(), 19, score.clone());
        let base = [tagged("scripted", &identity), tagged("frozen", &identity)];
        let no_gain = [
            tagged("scripted", &modes[4].score),
            tagged("frozen", &identity),
        ];
        let pass = [
            tagged("scripted", &modes[4].score),
            tagged("frozen", &modes[4].score),
        ];
        assert!(balanced_development_gain(&base, &no_gain, 1).is_none());
        assert!(balanced_development_gain(&base, &pass, 1).is_some());
        let extra_loss = [
            tagged("scripted", &modes[4].score),
            tagged("frozen", &modes[3].score),
        ];
        assert!(balanced_development_gain(&base, &extra_loss, 1).is_none());
    }

    #[test]
    fn compiled_mission_residual_preserves_greedy_policy_outside_its_mission() {
        let identity = identity_model().unwrap();
        let mut raid = identity.clone();
        let width = INPUT_NAMES.len() + 1;
        raid.parameters[action_index(ach_core::FormationMode::Orbit) * width + 14] = 1.75;
        let models = [&identity, &identity, &raid, &identity, &identity];
        let assembled = compose_mission_models(models).unwrap();
        for mission in 0..models.len() {
            for tactical in 0..MODES.len() {
                for feature in [0.0, 0.4, 1.0] {
                    let mut inputs = [0.0; INPUT_NAMES.len()];
                    inputs[mission] = 1.0;
                    inputs[13] = feature;
                    inputs[INPUT_NAMES.len() - MODES.len() + tactical] = 1.0;
                    for mask in [[true; 5], [true, true, false, true, true]] {
                        assert_eq!(
                            assembled.choose(&inputs, &mask).unwrap(),
                            models[mission].choose(&inputs, &mask).unwrap(),
                        );
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SquadScore {
    pub mission: MissionKind,
    pub reward: f32,
    pub success: bool,
    pub actor_completed: bool,
    pub objective_tick: Option<u64>,
    pub named_asset_progress: f32,
    pub formation_progress: f32,
    pub losses: usize,
    pub rejected_actions: usize,
    pub simulated_ticks: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delegated_free_choices: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delegated_accepted_modes: Option<[usize; MODES.len()]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_final_state_hash: Option<u64>,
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
    let formation_progress = match config.bots[0].mission {
        MissionKind::Hold | MissionKind::Delay => {
            let total =
                |resources: ach_minibar::ResourceTotals| resources.metal + resources.energy / 60.0;
            actor
                .combat_readiness
                .and_then(|value| value.initial_combat_health_weighted_surviving)
                .zip(actor.combat_value)
                .filter(|(_, value)| total(value.initial) > 0.0)
                .map_or(0.0, |(surviving, value)| {
                    (total(surviving) / total(value.initial)) as f32
                })
        }
        _ => progress,
    };
    let time_bonus = if success && config.bots[0].mission == MissionKind::Raid {
        objective_tick.map_or(0.0, |tick| {
            0.15 * (1.0 - (tick as f32 / config.max_ticks as f32).min(1.0))
        })
    } else {
        0.0
    };
    if !formation_progress.is_finite() || episode.summary.rejected > 0 {
        return Err(format!(
            "invalid episode {} ({} rejected actions)",
            config.name, episode.summary.rejected
        ));
    }
    let delegated_accepted_modes =
        (config.bots[0].platoon_policy != PlatoonPolicy::Legacy).then(|| {
            let mut counts = [0; MODES.len()];
            for trace in &episode.traces[0] {
                if trace.decision.as_ref().is_some_and(is_free_choice) {
                    counts[action_index(trace.accepted)] += 1;
                }
            }
            counts
        });
    Ok(SquadScore {
        mission: config.bots[0].mission,
        reward: f32::from(success) + 0.35 * formation_progress.clamp(0.0, 1.0) + time_bonus,
        success,
        actor_completed: actor.actor_completed,
        objective_tick,
        named_asset_progress: progress,
        formation_progress,
        losses: actor.losses,
        rejected_actions: episode.summary.rejected,
        simulated_ticks: episode.summary.ticks,
        delegated_free_choices: delegated_accepted_modes.map(|counts| counts.into_iter().sum()),
        delegated_accepted_modes,
        native_final_state_hash: delegated_accepted_modes.map(|_| episode.final_state_hash),
    })
}

fn run_micro(
    case: &MicroCase,
    seed: u64,
    selector: SelectorPolicy,
    model: Option<&DensePolicy>,
    sampling_seed: Option<u64>,
) -> Result<(SquadScore, Vec<SquadExecutionTrace>), String> {
    let config = squad_trial_config(case, seed, selector, model, sampling_seed);
    let episode = case
        .prepared
        .run_squad_policy_episode(&config)
        .map_err(|err| format!("{} seed {seed} ({selector:?}): {err}", config.name))?;
    let result = score_squad_trial(&episode, &config)?;
    let [traces, _] = episode.traces;
    Ok((result, traces))
}

fn squad_trial_config(
    case: &MicroCase,
    seed: u64,
    selector: SelectorPolicy,
    model: Option<&DensePolicy>,
    sampling_seed: Option<u64>,
) -> EpisodeConfig {
    let mut config = case.config.clone();
    config.seed = seed;
    let bot = &mut config.bots[0];
    bot.selector = selector;
    bot.squad_model = model.cloned();
    bot.squad_sampling_seed = sampling_seed;
    bot.squad_trace = true;
    config
}

fn score_squad_trial(
    episode: &SquadPolicyEpisode,
    config: &EpisodeConfig,
) -> Result<SquadScore, String> {
    let result = score(episode, config)?;
    let traces = &episode.traces[0];
    if config.bots[0].platoon_policy == PlatoonPolicy::Legacy
        && (traces.is_empty()
            || traces
                .iter()
                .map(|trace| trace.squad.as_str())
                .collect::<BTreeSet<_>>()
                .len()
                != 1)
    {
        return Err(format!(
            "{} did not execute exactly one controlled squad",
            config.name
        ));
    }
    if traces
        .iter()
        .any(|trace| trace.dwell_violation || trace.persistence_violation)
    {
        return Err(format!(
            "{} violated Squad dwell or assignment persistence",
            config.name
        ));
    }
    Ok(result)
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
    measure_panel_headroom(&cases, TRAINING_SEEDS, interval, None)
}

#[derive(Serialize)]
pub struct ArenaHeadroomReport {
    schema: &'static str,
    projection_bank_sha256: String,
    training: HeadroomReport,
    development: HeadroomReport,
}

pub fn measure_bank_headroom(
    interval: u64,
    path: &Path,
    delegated: Option<(&DensePolicy, CombatExecution)>,
) -> Result<ArenaHeadroomReport, String> {
    let bank = ProjectionBank::load(path)?;
    if bank.authored_native() {
        return Err("authored Squad banks require headroom --full-duration".into());
    }
    let (mut training, mut development) = training_panels(Some(&bank), interval)?;
    if let Some((platoon, combat_execution)) = delegated {
        validate_frozen_platoon(platoon)?;
        configure_delegated_cases(&mut training, platoon, combat_execution);
        configure_delegated_cases(&mut development, platoon, combat_execution);
    }
    let identity = identity_model().map_err(display_err)?;
    Ok(ArenaHeadroomReport {
        schema: "ach-squad-arena-headroom-v1",
        projection_bank_sha256: bank.sha256,
        training: measure_panel_headroom(&training, TRAINING_SEEDS, interval, Some(&identity))?,
        development: measure_panel_headroom(
            &development,
            DEVELOPMENT_SEEDS,
            interval,
            Some(&identity),
        )?,
    })
}

fn measure_panel_headroom(
    cases: &[MicroCase],
    seeds: [u64; 2],
    interval: u64,
    tactical_model: Option<&DensePolicy>,
) -> Result<HeadroomReport, String> {
    let matched = matched_trials(cases, seeds);
    let fixed_models = tactical_model.map(counterfactual_teachers);
    let cases: Vec<_> = matched
        .par_iter()
        .map(|&(case, seed)| {
            let results: Vec<_> = BASELINES
                .into_iter()
                .enumerate()
                .map(|(index, selector)| {
                    let model = if selector == SelectorPolicy::Tactical {
                        tactical_model
                    } else if index >= 2
                        && case.config.bots[0].platoon_policy == PlatoonPolicy::Learned
                    {
                        fixed_models.as_ref().map(|models| &models[index - 2])
                    } else {
                        None
                    };
                    run_micro(case, seed, selector, model, None)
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

#[derive(Serialize)]
pub struct NativeHeadroomReport {
    schema: &'static str,
    interval: u64,
    training: NativeHeadroomPanel,
    development: NativeHeadroomPanel,
}

#[derive(Serialize)]
struct NativeHeadroomPanel {
    mean_eligible_oracle_gain: f32,
    by_mission: [NativeMissionHeadroom; 4],
    cases: Vec<NativeHeadroomCase>,
}

#[derive(Serialize)]
struct NativeMissionHeadroom {
    mission: MissionKind,
    cases: usize,
    identity_cases_with_free_choices: usize,
    identity_free_choices: usize,
    physically_distinct_cases: usize,
    mean_eligible_oracle_gain: f32,
}

#[derive(Serialize)]
struct NativeHeadroomCase {
    source: PathBuf,
    scenario: String,
    seed: u64,
    identity: SquadScore,
    identity_motion: NativeMotionSummary,
    fixed_modes: Vec<NativeHeadroomMode>,
    eligible_oracle_mode: Option<SelectorPolicy>,
    eligible_oracle_gain: f32,
}

#[derive(Serialize)]
struct NativeHeadroomMode {
    mode: SelectorPolicy,
    score: SquadScore,
    mission_regressed: bool,
    motion: NativeMotionSummary,
}

#[derive(Default, Serialize)]
struct NativeMotionSummary {
    sampled_ticks: usize,
    position_sha256: String,
    visible_contact_poses: usize,
    mean_visible_contact_in_weapon_ranges: Option<f32>,
    matched_identity_poses: usize,
    mean_position_difference_from_identity: Option<f32>,
    max_position_difference_from_identity: Option<f32>,
}

fn summarize_native_motion(
    samples: &[SquadMotionSample],
    identity: &[SquadMotionSample],
) -> NativeMotionSummary {
    let mut bytes = Vec::new();
    let mut contacts = Vec::new();
    for sample in samples {
        bytes.extend(sample.tick.0.to_le_bytes());
        bytes.extend((sample.units.len() as u64).to_le_bytes());
        for unit in &sample.units {
            bytes.extend(unit.id.0.to_le_bytes());
            bytes.extend(unit.position.x.to_le_bytes());
            bytes.extend(unit.position.z.to_le_bytes());
            contacts.extend(unit.nearest_visible_contact_in_weapon_ranges);
        }
    }
    let matched = samples
        .iter()
        .zip(identity)
        .filter(|(sample, reference)| sample.tick == reference.tick)
        .flat_map(|(sample, reference)| {
            sample.units.iter().filter_map(|unit| {
                let index = reference
                    .units
                    .binary_search_by_key(&unit.id, |unit| unit.id)
                    .ok()?;
                Some(unit.position.distance(reference.units[index].position))
            })
        })
        .collect::<Vec<_>>();
    NativeMotionSummary {
        sampled_ticks: samples.len(),
        position_sha256: sha256(&bytes),
        visible_contact_poses: contacts.len(),
        mean_visible_contact_in_weapon_ranges: (!contacts.is_empty())
            .then(|| mean(contacts.into_iter())),
        matched_identity_poses: matched.len(),
        mean_position_difference_from_identity: (!matched.is_empty())
            .then(|| mean(matched.iter().copied())),
        max_position_difference_from_identity: matched.into_iter().max_by(f32::total_cmp),
    }
}

fn native_headroom_mode(
    mode: SelectorPolicy,
    identity: &SquadScore,
    score: SquadScore,
    motion: NativeMotionSummary,
) -> NativeHeadroomMode {
    NativeHeadroomMode {
        mode,
        mission_regressed: !retains_outcome(identity, &score),
        score,
        motion,
    }
}

fn eligible_native_oracle<'a>(
    identity: &SquadScore,
    modes: &'a [NativeHeadroomMode],
) -> Option<&'a NativeHeadroomMode> {
    modes
        .iter()
        .filter(|mode| improves_native_outcome(identity, &mode.score))
        .max_by(|a, b| a.score.reward.total_cmp(&b.score.reward))
}

fn improves_native_outcome(identity: &SquadScore, candidate: &SquadScore) -> bool {
    candidate.reward > identity.reward
        && candidate.losses <= identity.losses
        && retains_outcome(identity, candidate)
}

pub fn measure_native_headroom(
    interval: u64,
    platoon: &DensePolicy,
) -> Result<NativeHeadroomReport, String> {
    validate_frozen_platoon(platoon)?;
    if !matches!(interval, 15 | 30) {
        return Err("Squad selection interval must be 15 or 30 ticks".into());
    }
    let panel = |sources: &[&str], hold_source, seeds| {
        let mut cases = Vec::new();
        append_full_duration_panel(&mut cases, sources, hold_source, interval)?;
        configure_delegated_cases(&mut cases, platoon, CombatExecution::Coordinated);
        measure_native_headroom_panel(&cases, seeds)
    };
    Ok(NativeHeadroomReport {
        schema: "ach-squad-native-headroom-v1",
        interval,
        training: panel(&TRAINING_SOURCES, HOLD_DELAY_TRAIN, TRAINING_SEEDS)?,
        development: panel(
            &DEVELOPMENT_SOURCES,
            HOLD_DELAY_DEVELOPMENT,
            DEVELOPMENT_SEEDS,
        )?,
    })
}

pub fn measure_native_bank_headroom(
    interval: u64,
    platoon: &DensePolicy,
    path: &Path,
) -> Result<(String, NativeHeadroomReport), String> {
    measure_native_bank_parent_headroom(interval, Some(platoon), path)
}

pub fn measure_native_bank_parent_headroom(
    interval: u64,
    platoon: Option<&DensePolicy>,
    path: &Path,
) -> Result<(String, NativeHeadroomReport), String> {
    if let Some(platoon) = platoon {
        validate_frozen_platoon(platoon)?;
    }
    let bank = ProjectionBank::load(path)?;
    if !bank.authored_native() {
        return Err("full-duration bank headroom requires an authored native Squad bank".into());
    }
    let (mut training, mut development) = training_panels(Some(&bank), interval)?;
    configure_parent(&mut training, platoon, CombatExecution::Coordinated);
    configure_parent(&mut development, platoon, CombatExecution::Coordinated);
    let report = NativeHeadroomReport {
        schema: "ach-squad-native-headroom-v1",
        interval,
        training: measure_native_headroom_panel(&training, TRAINING_SEEDS)?,
        development: measure_native_headroom_panel(&development, DEVELOPMENT_SEEDS)?,
    };
    Ok((bank.sha256, report))
}

fn measure_native_headroom_panel(
    cases: &[MicroCase],
    seeds: [u64; 2],
) -> Result<NativeHeadroomPanel, String> {
    let identity_model = identity_model().map_err(display_err)?;
    let teachers = counterfactual_teachers(&identity_model);
    let matched = matched_trials(cases, seeds);
    let cases: Vec<_> = matched
        .par_iter()
        .map(|&(case, seed)| {
            let run = |mode, model| {
                // Every arm has the training selector outside of delegated authority.
                let config =
                    squad_trial_config(case, seed, SelectorPolicy::Tactical, Some(model), None);
                let (episode, motion) = case
                    .prepared
                    .run_squad_policy_episode_with_motion(&config)
                    .map_err(|err| format!("{} seed {seed} ({mode:?}): {err}", config.name))?;
                Ok::<_, String>((score_squad_trial(&episode, &config)?, motion))
            };
            let (identity, identity_motion) = run(SelectorPolicy::Tactical, &identity_model)?;
            let fixed_modes = BASELINES[2..]
                .iter()
                .copied()
                .zip(&teachers)
                .map(|(mode, actor)| {
                    let (score, motion) = run(mode, actor)?;
                    Ok(native_headroom_mode(
                        mode,
                        &identity,
                        score,
                        summarize_native_motion(&motion, &identity_motion),
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            let oracle = eligible_native_oracle(&identity, &fixed_modes);
            Ok(NativeHeadroomCase {
                source: case.source.clone(),
                scenario: case.config.name.clone(),
                seed,
                eligible_oracle_mode: oracle.map(|result| result.mode),
                eligible_oracle_gain: oracle
                    .map_or(0.0, |result| result.score.reward - identity.reward),
                identity,
                identity_motion: summarize_native_motion(&identity_motion, &identity_motion),
                fixed_modes,
            })
        })
        .collect::<Result<_, String>>()?;
    let by_mission = PRIOR_MISSIONS.map(|mission| {
        let rows: Vec<_> = cases
            .iter()
            .filter(|row| row.identity.mission == mission)
            .collect();
        let free_choices =
            |row: &&NativeHeadroomCase| row.identity.delegated_free_choices.unwrap_or(0);
        NativeMissionHeadroom {
            mission,
            cases: rows.len(),
            identity_cases_with_free_choices: rows
                .iter()
                .filter(|row| free_choices(row) > 0)
                .count(),
            identity_free_choices: rows.iter().map(free_choices).sum(),
            physically_distinct_cases: rows
                .iter()
                .filter(|row| {
                    row.fixed_modes.iter().any(|mode| {
                        mode.motion
                            .max_position_difference_from_identity
                            .is_some_and(|distance| distance > 1e-3)
                    })
                })
                .count(),
            mean_eligible_oracle_gain: mean(rows.iter().map(|row| row.eligible_oracle_gain)),
        }
    });
    Ok(NativeHeadroomPanel {
        mean_eligible_oracle_gain: mean(cases.iter().map(|row| row.eligible_oracle_gain)),
        by_mission,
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
    retention_violated: bool,
}

struct RolloutReturn {
    reward: f32,
    retention_violated: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
struct RetentionActorCredit {
    violating_free_decisions: usize,
    positive_before_batch_normalization: usize,
    positive_after_batch_normalization: usize,
    positive_reward_advantages: usize,
}

fn is_free_choice(choice: &SquadDecision) -> bool {
    choice.mask.iter().filter(|&&legal| legal).count() > 1
}

fn append_rollout(
    batch: &mut Vec<PpoSample>,
    actor: &DensePolicy,
    critic: &DensePolicy,
    interval: Option<u64>,
    rollout: RolloutReturn,
    traces: Vec<SquadExecutionTrace>,
) -> Result<(), String> {
    let mut choices: Vec<_> = traces
        .into_iter()
        .filter_map(|trace| trace.decision.map(|choice| (trace.tick.0, choice)))
        .collect();
    if let Some(interval) = interval {
        if choices.first().is_none_or(|(tick, _)| *tick != 0)
            || choices
                .windows(2)
                .any(|pair| pair[1].0 - pair[0].0 != interval)
        {
            return Err("micro rollout violated fixed selection cadence".into());
        }
    } else {
        choices.retain(|(_, choice)| is_free_choice(choice));
    }
    let mut next_value = 0.0;
    let mut advantage = 0.0;
    let mut following_reward = rollout.reward;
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
        let return_target = if interval.is_some() {
            let delta = following_reward + 0.99 * next_value - value;
            advantage = delta + 0.99 * 0.96 * advantage;
            value + advantage
        } else {
            // Orders may move between squads or return to the parent. Use the
            // paired episode return without bootstrapping between those grants.
            advantage = rollout.reward - value;
            rollout.reward
        };
        episode_samples.push(PpoSample {
            choice,
            advantage,
            return_target,
            retention_violated: rollout.retention_violated,
        });
        next_value = value;
        following_reward = 0.0;
    }
    batch.extend(episode_samples.into_iter().rev());
    Ok(())
}

fn normalized_advantage(advantage: f32, center: f32, scale: f32) -> f32 {
    ((advantage - center) / scale).clamp(-5.0, 5.0)
}

fn ppo_update(
    actor: &mut DensePolicy,
    critic: &mut DensePolicy,
    actor_adam: &mut Adam,
    critic_adam: &mut Adam,
    samples: &[PpoSample],
    mode: SquadFit,
) -> Result<(usize, Option<RetentionActorCredit>), String> {
    let free = |sample: &PpoSample| is_free_choice(&sample.choice);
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
    let mut retention_actor_credit = mode
        .uses_outcome_retention()
        .then(RetentionActorCredit::default);
    let actor_advantages: Vec<_> = free_samples
        .iter()
        .map(|sample| {
            let normalized = normalized_advantage(sample.advantage, center, scale);
            let applied = mode.actor_advantage(normalized, sample.retention_violated);
            if let Some(credit) = &mut retention_actor_credit
                && sample.retention_violated
            {
                credit.violating_free_decisions += 1;
                credit.positive_before_batch_normalization += usize::from(sample.advantage > 0.0);
                credit.positive_after_batch_normalization += usize::from(normalized > 0.0);
                credit.positive_reward_advantages += usize::from(applied > 0.0);
            }
            applied
        })
        .collect();
    let actor_weight = 1.0 / free_samples.len() as f64;
    let critic_weight = 1.0 / samples.len() as f64;
    let mut actor_gradient = GradientAccumulator::new(actor.parameters.len());
    let mut critic_gradient = GradientAccumulator::new(critic.parameters.len());
    for _ in 0..4 {
        actor.validate().map_err(display_err)?;
        critic.validate().map_err(display_err)?;
        actor_gradient.clear();
        critic_gradient.clear();
        for (sample, &advantage) in free_samples.iter().zip(&actor_advantages) {
            let choice = &sample.choice;
            ppo_accumulate_gradient_trusted_weighted(
                actor,
                &choice.inputs,
                &choice.mask,
                choice.action,
                choice.log_probability,
                advantage,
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
            .enumerate()
            .map(|(index, value)| {
                let column = index % (INPUT_NAMES.len() + 1);
                if mode == SquadFit::MissionPriors && !(1..=PRIOR_MISSIONS.len()).contains(&column)
                {
                    0.0
                } else {
                    *value as f32
                }
            })
            .collect();
        let critic_gradient: Vec<_> = critic_gradient
            .sum()
            .iter()
            .map(|value| *value as f32)
            .collect();
        actor_adam.update(&mut actor.parameters, &actor_gradient, 0.015, 1.0)?;
        critic_adam.update(&mut critic.parameters, &critic_gradient, 0.02, 1.0)?;
    }
    Ok((free_samples.len(), retention_actor_credit))
}

fn counterfactual_teachers(identity: &DensePolicy) -> [DensePolicy; MODES.len()] {
    std::array::from_fn(|action| {
        let mut teacher = identity.clone();
        // A legal preferred mode outranks the Tactical logit of 1. The
        // identity ordering remains available when that mode is masked.
        teacher.parameters[action * (identity.input_names.len() + 1)] += 2.0;
        teacher
    })
}

#[derive(Debug, Serialize)]
struct CounterfactualWarmStart {
    improving_training_episodes: usize,
    #[serde(skip_serializing_if = "is_zero_count")]
    identity_training_episodes: usize,
    demonstrated_decisions: usize,
    epochs: usize,
}

fn is_zero_count(count: &usize) -> bool {
    *count == 0
}

fn fit_counterfactual_warm_start(
    actor: &mut DensePolicy,
    matched: &[(&MicroCase, u64)],
    reference: &[(String, u64, SquadScore)],
    native_bank: bool,
) -> Result<CounterfactualWarmStart, String> {
    let teachers = counterfactual_teachers(actor);
    let demonstrations: Vec<_> = matched
        .par_iter()
        .zip(reference)
        .map(|(&(case, seed), (_, _, identity))| {
            let mut best_reward = identity.reward + 1e-6;
            let mut best = Vec::new();
            for teacher in &teachers {
                let (score, traces) =
                    run_micro(case, seed, SelectorPolicy::Tactical, Some(teacher), None)?;
                let eligible = if native_bank {
                    improves_native_outcome(identity, &score)
                } else {
                    retains_outcome(identity, &score)
                };
                if score.reward > best_reward && eligible {
                    best_reward = score.reward;
                    best = free_teacher_choices(traces);
                }
            }
            let improved = !best.is_empty();
            if native_bank && !improved {
                let (_, traces) =
                    run_micro(case, seed, SelectorPolicy::Tactical, Some(actor), None)?;
                best = free_teacher_choices(traces);
            }
            Ok((improved, best))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let improving_training_episodes = demonstrations
        .iter()
        .filter(|(improved, _)| *improved)
        .count();
    if improving_training_episodes == 0 {
        return Err("no objective-retaining Squad teacher improved upon identity".into());
    }
    let demonstrated_episodes = demonstrations
        .iter()
        .filter(|(_, episode)| !episode.is_empty());
    let demonstrated_count = demonstrated_episodes.clone().count();
    let epochs = 12;
    let mut optimizer = Adam::new(actor.parameters.len());
    for _ in 0..epochs {
        let mut gradient = vec![0.0_f64; actor.parameters.len()];
        for (_, episode) in demonstrated_episodes.clone() {
            let weight = 1.0 / (demonstrated_count * episode.len()) as f64;
            for choice in episode {
                let (_, sample) = supervised_loss_and_gradient(
                    actor,
                    &choice.inputs,
                    &choice.mask,
                    choice.action,
                )?;
                for (total, value) in gradient.iter_mut().zip(sample) {
                    *total += f64::from(value) * weight;
                }
            }
        }
        let gradient: Vec<_> = gradient.into_iter().map(|value| value as f32).collect();
        optimizer.update(&mut actor.parameters, &gradient, 0.015, 1.0)?;
    }
    Ok(CounterfactualWarmStart {
        improving_training_episodes,
        identity_training_episodes: demonstrated_count - improving_training_episodes,
        demonstrated_decisions: demonstrated_episodes
            .map(|(_, episode)| episode.len())
            .sum(),
        epochs,
    })
}

fn free_teacher_choices(traces: Vec<SquadExecutionTrace>) -> Vec<SquadDecision> {
    traces
        .into_iter()
        .filter_map(|trace| trace.decision)
        .filter(|choice| choice.mask.iter().filter(|&&legal| legal).count() > 1)
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct TrainingUpdate {
    update: usize,
    rollout_episodes: usize,
    rollout_ticks: u64,
    free_decisions: usize,
    forced_decisions: usize,
    mean_training_reward: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    mean_training_gain_over_identity: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retention_actor_credit: Option<RetentionActorCredit>,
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
    training_seeds: Vec<u64>,
    development_seeds: Vec<u64>,
    initial_development_reward: f32,
    initial_development_successes: usize,
    initial_development_cases: Vec<(String, u64, SquadScore)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    initial_training_reference: Option<Vec<(String, u64, SquadScore)>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    counterfactual_warm_start: Option<CounterfactualWarmStart>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mission_priors: Option<[MissionPrior; PRIOR_MISSIONS.len()]>,
    pub projection_bank_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen_platoon_sha256: Option<String>,
    pub assessment: Option<AssessmentReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scripted_assessment: Option<AssessmentReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assessed_actor_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    additional_casualty_penalty: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paired_outcome_reward: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    paired_actor_constraint: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    development_scripted_start: Option<usize>,
    pub selected_update: usize,
    pub updates: Vec<TrainingUpdate>,
}

fn greedy_panel(
    cases: &[MicroCase],
    actor: &DensePolicy,
    seeds: [u64; 2],
) -> Result<Vec<(String, u64, SquadScore)>, String> {
    greedy_trials(cases, actor, seeds).into_iter().collect()
}

fn greedy_trials(
    cases: &[MicroCase],
    actor: &DensePolicy,
    seeds: [u64; 2],
) -> Vec<Result<(String, u64, SquadScore), String>> {
    let matched = matched_trials(cases, seeds);
    matched
        .par_iter()
        .map(|&(case, seed)| {
            let (result, _) = run_micro(case, seed, SelectorPolicy::Tactical, Some(actor), None)?;
            Ok((case.config.name.clone(), seed, result))
        })
        .collect()
}

#[derive(Serialize, Debug)]
struct AssessmentCase {
    scenario: String,
    seed: u64,
    identity: SquadScore,
    learned: SquadScore,
}

#[derive(Serialize, Debug)]
pub struct AssessmentReport {
    pub passed: bool,
    pub identity_mean_reward: f32,
    pub learned_mean_reward: f32,
    pub mission_regressions: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bank_sha256: Option<String>,
    cases: Vec<AssessmentCase>,
}

fn retains_outcome(baseline: &SquadScore, learned: &SquadScore) -> bool {
    (!baseline.success || learned.success) && (!baseline.actor_completed || learned.actor_completed)
}

fn retains_arena_objective(baseline: &SquadScore, learned: &SquadScore) -> bool {
    // The referee evaluates the physical objective. The acting controller's
    // completion report can disagree, for example when a Hold is lost later.
    !baseline.success || learned.success
}

fn retains_development_outcome(
    baseline: &SquadScore,
    learned: &SquadScore,
    sustained: bool,
) -> bool {
    if sustained {
        retains_outcome(baseline, learned)
    } else {
        retains_arena_objective(baseline, learned)
    }
}

type PanelRow = (String, u64, SquadScore);

fn balanced_development_gain(
    reference: &[PanelRow],
    trials: &[PanelRow],
    split: usize,
) -> Option<f32> {
    let gain = |reference: &[PanelRow], trials: &[PanelRow]| {
        if reference
            .iter()
            .zip(trials)
            .any(|(baseline, learned)| !retains_outcome(&baseline.2, &learned.2))
            || trials.iter().map(|row| row.2.losses).sum::<usize>()
                > reference.iter().map(|row| row.2.losses).sum::<usize>()
        {
            return None;
        }
        Some(mean(trials.iter().zip(reference).map(
            |(learned, baseline)| learned.2.reward - baseline.2.reward,
        )))
    };
    let frozen = gain(&reference[..split], &trials[..split])?;
    let scripted = gain(&reference[split..], &trials[split..])?;
    let worst = frozen.min(scripted);
    (worst > 1e-6).then_some(worst)
}

#[derive(Serialize, Debug)]
struct MissionPrior {
    mission: MissionKind,
    selected_update: usize,
    development_reward: f32,
}

impl MissionPrior {
    fn initial(mission: MissionKind, baseline: &[PanelRow]) -> Self {
        let cases: Vec<_> = baseline
            .iter()
            .filter(|row| row.2.mission == mission)
            .collect();
        Self {
            mission,
            selected_update: 0,
            development_reward: mean(cases.iter().map(|row| row.2.reward)),
        }
    }

    fn consider(
        &mut self,
        update: usize,
        reference: &[PanelRow],
        trials: &[PanelRow],
        sustained: &[bool],
    ) -> bool {
        let cases: Vec<_> = reference
            .iter()
            .zip(trials)
            .zip(sustained.iter().copied())
            .filter(|((base, _), _)| base.2.mission == self.mission)
            .collect();
        let reward = mean(cases.iter().map(|((_, trial), _)| trial.2.reward));
        if reward <= self.development_reward + 1e-6
            || cases.iter().any(|((base, trial), sustained)| {
                !retains_development_outcome(&base.2, &trial.2, *sustained)
            })
        {
            return false;
        }
        self.selected_update = update;
        self.development_reward = reward;
        true
    }
}

fn assess_arena(
    cases: &[MicroCase],
    identity: &DensePolicy,
    learned: &DensePolicy,
    seeds: [u64; 2],
) -> Result<AssessmentReport, String> {
    let baselines = greedy_panel(cases, identity, seeds)?;
    let outcomes = greedy_panel(cases, learned, seeds)?;
    let cases: Vec<_> = baselines
        .into_iter()
        .zip(outcomes)
        .map(|((scenario, seed, identity), (name, trial, learned))| {
            if (scenario.as_str(), seed) != (name.as_str(), trial) {
                return Err("Squad assessment arms differ in case or seed".into());
            }
            Ok(AssessmentCase {
                scenario,
                seed,
                identity,
                learned,
            })
        })
        .collect::<Result<_, String>>()?;
    let identity_mean_reward = mean(cases.iter().map(|case| case.identity.reward));
    let learned_mean_reward = mean(cases.iter().map(|case| case.learned.reward));
    let mission_regressions = cases
        .iter()
        .filter(|case| !retains_arena_objective(&case.identity, &case.learned))
        .count();
    Ok(AssessmentReport {
        passed: learned_mean_reward > identity_mean_reward + 1e-6 && mission_regressions == 0,
        identity_mean_reward,
        learned_mean_reward,
        mission_regressions,
        parent: None,
        bank_sha256: None,
        cases,
    })
}

pub fn train(updates: usize, interval: u64) -> Result<(DensePolicy, TrainingReport), String> {
    train_in_arena(updates, interval, None, SquadFit::Standard, None)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SquadFit {
    Standard,
    CounterfactualTeacher,
    BalancedParents,
    RoleAware,
    RoleAwareCasualtyPenalty,
    RoleAwareOutcomeRetention,
    RoleAwareOutcomeConstraint,
    MissionPriors,
    MissionResiduals,
}

impl SquadFit {
    pub fn role_aware(self) -> bool {
        matches!(self, Self::RoleAware | Self::RoleAwareCasualtyPenalty)
            || self.uses_outcome_retention()
    }

    fn balances_parents(self) -> bool {
        self == Self::BalancedParents || self.role_aware()
    }

    fn additional_casualty_penalty(self) -> Option<f32> {
        (self == Self::RoleAwareCasualtyPenalty).then_some(0.15)
    }

    fn uses_outcome_retention(self) -> bool {
        matches!(
            self,
            Self::RoleAwareOutcomeRetention | Self::RoleAwareOutcomeConstraint
        )
    }

    fn paired_rollout_return(self, identity: &SquadScore, result: &SquadScore) -> RolloutReturn {
        let gain = result.reward - identity.reward;
        let additional_losses = result.losses.saturating_sub(identity.losses);
        let retention_violated = self.uses_outcome_retention()
            && (additional_losses > 0 || !retains_outcome(identity, result));
        let reward = if retention_violated {
            // Give a violating rollout a negative paired return even when its score rose.
            // One mission success is worth one reward unit.
            gain.min(0.0) - 1.0
        } else {
            gain - self.additional_casualty_penalty().unwrap_or_default() * additional_losses as f32
        };
        RolloutReturn {
            reward,
            retention_violated,
        }
    }

    fn actor_advantage(self, normalized: f32, retention_violated: bool) -> f32 {
        if self == Self::RoleAwareOutcomeConstraint && retention_violated {
            // Critic subtraction and batch centering can turn a negative return
            // into positive actor credit. Keep the entropy bonus independent.
            normalized.min(0.0)
        } else {
            normalized
        }
    }
}

// Each mission input is one-hot. Disabled branches saturate to -1 for all
// actions, and the active branch preserves its linear actor's greedy ranking.
fn compose_mission_models(
    models: [&DensePolicy; PRIOR_MISSIONS.len() + 1],
) -> Result<DensePolicy, String> {
    const INACTIVE: f32 = 24.0;
    let width = INPUT_NAMES.len() + 1;
    let hidden = models.len() * MODES.len();
    let mut composed = ach_core::squad_policy::new_model(hidden).map_err(display_err)?;
    for (mission, model) in models.into_iter().enumerate() {
        let scale = model
            .parameters
            .chunks_exact(width)
            .map(|row| row.iter().map(|weight| weight.abs()).sum::<f32>())
            .fold(1.0, f32::max)
            .recip();
        for (action, row) in model.parameters.chunks_exact(width).enumerate() {
            let neuron = mission * MODES.len() + action;
            let inputs = &mut composed.parameters[neuron * width..(neuron + 1) * width];
            for (output, weight) in inputs.iter_mut().zip(row) {
                *output = *weight * scale;
            }
            inputs[0] -= INACTIVE;
            inputs[1 + mission] += INACTIVE;
            composed.parameters[hidden * width + action * (hidden + 1) + 1 + neuron] = 1.0;
        }
    }
    composed.validate().map_err(display_err)?;
    Ok(composed)
}

pub fn train_with_bank(
    updates: usize,
    interval: u64,
    path: &Path,
    mode: SquadFit,
) -> Result<(DensePolicy, TrainingReport), String> {
    let bank = ProjectionBank::load(path)?;
    if bank.authored_native() {
        return Err("authored Squad banks require train-delegated --full-duration".into());
    }
    train_in_arena(updates, interval, Some(&bank), mode, None)
}

pub fn train_delegated(
    updates: usize,
    interval: u64,
    path: &Path,
    platoon: &DensePolicy,
    full_duration: bool,
) -> Result<(DensePolicy, TrainingReport), String> {
    train_delegated_with_fit(
        updates,
        interval,
        path,
        platoon,
        full_duration,
        SquadFit::Standard,
    )
}

pub fn train_delegated_with_fit(
    updates: usize,
    interval: u64,
    path: &Path,
    platoon: &DensePolicy,
    full_duration: bool,
    mode: SquadFit,
) -> Result<(DensePolicy, TrainingReport), String> {
    validate_frozen_platoon(platoon)?;
    let bank = ProjectionBank::load(path)?;
    if bank.authored_native() && !full_duration {
        return Err("authored Squad banks require train-delegated --full-duration".into());
    }
    if mode.balances_parents() && !bank.authored_native() {
        return Err("balanced Squad fitting requires an authored native bank".into());
    }
    train_in_arena(
        updates,
        interval,
        Some(&bank),
        mode,
        Some((platoon, full_duration)),
    )
}

fn assessment_panel(bank: &ProjectionBank, interval: u64) -> Result<Vec<MicroCase>, String> {
    if bank.authored_native() {
        return native_bank_cases(bank, Split::Assessment, interval);
    }
    let mut cases = arena_cases(
        &ASSESSMENT_SOURCES,
        HOLD_DELAY_ASSESSMENT,
        bank,
        Split::Assessment,
        interval,
    )?;
    append_hold_delay_pair(&mut cases, HOLD_DELAY_ASSESSMENT_SECOND, interval)?;
    Ok(cases)
}

pub fn preflight_assessment(interval: u64, path: &Path) -> Result<usize, String> {
    let bank = ProjectionBank::load(path)?;
    let cases = assessment_panel(&bank, interval)?;
    let identity = identity_model().map_err(display_err)?;
    let trials = greedy_trials(&cases, &identity, ASSESSMENT_SEEDS);
    let total = trials.len();
    let errors: Vec<_> = trials.into_iter().filter_map(Result::err).collect();
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    Ok(total)
}

pub fn assess_with_bank(
    actor: &DensePolicy,
    interval: u64,
    path: &Path,
    manifest_sha256: &str,
    platoon: Option<&DensePolicy>,
) -> Result<AssessmentReport, String> {
    validate_model(actor).map_err(display_err)?;
    let bank = ProjectionBank::load(path)?;
    if bank.sha256 != manifest_sha256 {
        return Err("Squad projection bank changed between training and assessment".into());
    }
    let mut cases = assessment_panel(&bank, interval)?;
    if let Some(model) = platoon {
        validate_frozen_platoon(model)?;
    }
    let role_aware = actor.feature_schema == ROLE_FEATURE_SCHEMA;
    if role_aware || platoon.is_some() {
        configure_parent(&mut cases, platoon, CombatExecution::Coordinated);
    }
    let identity = if role_aware { identity_model_with_role() } else { identity_model() }
        .map_err(display_err)?;
    let mut result = assess_arena(&cases, &identity, actor, ASSESSMENT_SEEDS)?;
    if role_aware {
        result.parent = Some(if platoon.is_some() { "frozen" } else { "scripted" });
        result.bank_sha256 = Some(bank.sha256.clone());
        result.mission_regressions = result.cases.iter().filter(|case| {
            !retains_outcome(&case.identity, &case.learned)
        }).count();
        let losses = |learned| result.cases.iter().map(|case| {
            if learned { case.learned.losses } else { case.identity.losses }
        }).sum::<usize>();
        result.passed &= result.mission_regressions == 0 && losses(true) <= losses(false);
    }
    Ok(result)
}

pub fn assess_frozen_projections(
    actor: &DensePolicy,
    interval: u64,
    path: &Path,
) -> Result<(String, AssessmentReport), String> {
    validate_model(actor).map_err(display_err)?;
    if !matches!(interval, 15 | 30) {
        return Err("Squad selection interval must be 15 or 30 ticks".into());
    }
    let bank = ProjectionBank::load(path)?;
    if bank.authored_native() {
        return Err("authored Squad banks require delegated assessment".into());
    }
    let cases = bank
        .paths(Split::Assessment)
        .map(|path| direct_micro(path, load_scenario(path)?, interval))
        .collect::<Result<Vec<_>, String>>()?;
    let identity = identity_model().map_err(display_err)?;
    let result = assess_arena(&cases, &identity, actor, PROJECTION_ASSESSMENT_SEEDS)?;
    Ok((bank.sha256, result))
}

fn training_panels(
    bank: Option<&ProjectionBank>,
    interval: u64,
) -> Result<(Vec<MicroCase>, Vec<MicroCase>), String> {
    if let Some(bank) = bank {
        if bank.authored_native() {
            return Ok((
                native_bank_cases(bank, Split::Train, interval)?,
                native_bank_cases(bank, Split::Development, interval)?,
            ));
        }
        Ok((
            arena_cases(
                &TRAINING_SOURCES,
                HOLD_DELAY_TRAIN,
                bank,
                Split::Train,
                interval,
            )?,
            arena_cases(
                &DEVELOPMENT_SOURCES,
                HOLD_DELAY_DEVELOPMENT,
                bank,
                Split::Development,
                interval,
            )?,
        ))
    } else {
        Ok((
            micro_cases(&TRAINING_SOURCES, interval)?,
            micro_cases(&DEVELOPMENT_SOURCES, interval)?,
        ))
    }
}

fn native_bank_cases(
    bank: &ProjectionBank,
    split: Split,
    interval: u64,
) -> Result<Vec<MicroCase>, String> {
    if !matches!(interval, 15 | 30) {
        return Err("Squad selection interval must be 15 or 30 ticks".into());
    }
    bank.scenarios(split)
        .map(|(path, seeds)| {
            let config = load_scenario(path)?;
            if config.max_ticks <= MICRO_TICKS {
                return Err(format!("{} has a truncated Squad horizon", path.display()));
            }
            let mut case = full_duration_case(path.to_owned(), config, interval)?;
            case.seeds = seeds;
            Ok(case)
        })
        .collect()
}

fn append_full_duration_cases(
    cases: &mut Vec<MicroCase>,
    sources: &[&str],
    interval: u64,
) -> Result<(), String> {
    for source in sources {
        let source = PathBuf::from(source);
        let config = load_scenario(&source)?;
        cases.push(full_duration_case(source, config, interval)?);
    }
    Ok(())
}

fn append_full_duration_hold_delay(
    cases: &mut Vec<MicroCase>,
    source: &str,
    interval: u64,
) -> Result<(), String> {
    let source = PathBuf::from(source);
    let hold = load_scenario(&source)?;
    let mut delay = hold.clone();
    delay.name.push_str("-delay");
    delay.bots[0].mission = MissionKind::Delay;
    delay.bots[0].doctrine = Doctrine::Sacrifice;
    cases.push(full_duration_case(source.clone(), hold, interval)?);
    cases.push(full_duration_case(source, delay, interval)?);
    Ok(())
}

fn full_duration_case(
    source: PathBuf,
    mut config: EpisodeConfig,
    interval: u64,
) -> Result<MicroCase, String> {
    config.name.push_str("-full-duration");
    config.bots[0].cadences.squad = interval;
    let prepared =
        PreparedEpisode::new(&config).map_err(|error| format!("{}: {error}", source.display()))?;
    Ok(MicroCase {
        source,
        homogeneous: false,
        config,
        prepared,
        seeds: None,
    })
}

fn append_full_duration_panel(
    cases: &mut Vec<MicroCase>,
    sources: &[&str],
    hold_source: &str,
    interval: u64,
) -> Result<(), String> {
    append_full_duration_cases(cases, sources, interval)?;
    append_full_duration_hold_delay(cases, hold_source, interval)
}

fn train_in_arena(
    updates: usize,
    interval: u64,
    bank: Option<&ProjectionBank>,
    mode: SquadFit,
    platoon: Option<(&DensePolicy, bool)>,
) -> Result<(DensePolicy, TrainingReport), String> {
    if !(1..=128).contains(&updates) {
        return Err("Squad PPO update count must be between 1 and 128".into());
    }
    if mode.role_aware() && (!bank.is_some_and(ProjectionBank::authored_native)
        || !platoon.is_some_and(|(_, full_duration)| full_duration))
    {
        return Err("role-aware Squad fitting requires delegation and a full-duration native bank".into());
    }
    let (mut cases, mut development) = training_panels(bank, interval)?;
    let balanced_parents = mode.balances_parents();
    let development_scripted_start =
        balanced_parents.then(|| matched_trials(&development, DEVELOPMENT_SEEDS).len());
    if let Some((platoon, full_duration)) = platoon {
        if full_duration && !bank.is_some_and(ProjectionBank::authored_native) {
            append_full_duration_panel(&mut cases, &TRAINING_SOURCES, HOLD_DELAY_TRAIN, interval)?;
            append_full_duration_panel(
                &mut development,
                &DEVELOPMENT_SOURCES,
                HOLD_DELAY_DEVELOPMENT,
                interval,
            )?;
        }
        for panel in [&mut cases, &mut development] {
            let scripted = balanced_parents.then(|| panel.clone());
            configure_delegated_cases(panel, platoon, CombatExecution::Coordinated);
            if let Some(mut scripted) = scripted {
                configure_parent(&mut scripted, None, CombatExecution::Coordinated);
                for case in &mut scripted {
                    case.config.name.push_str("-scripted-platoon");
                }
                panel.extend(scripted);
            }
        }
    }
    if mode == SquadFit::MissionPriors && platoon.is_none() {
        for path in PRIOR_TRAINING_PAIRS {
            append_hold_delay_pair(&mut cases, path, interval)?;
        }
        for path in PRIOR_DEVELOPMENT_PAIRS {
            append_hold_delay_pair(&mut development, path, interval)?;
        }
    }
    let sustained_development: Vec<_> = development
        .iter()
        .flat_map(|case| [case.config.max_ticks > MICRO_TICKS; DEVELOPMENT_SEEDS.len()])
        .collect();
    let matched = matched_trials(&cases, TRAINING_SEEDS);
    let mut actor = if mode.role_aware() {
        identity_model_with_role()
    } else {
        identity_model()
    }
    .map_err(display_err)?;
    let identity = actor.clone();
    let mut critic = DensePolicy::zeroed(
        &actor.feature_schema,
        actor.input_names.clone(),
        vec!["value".into()],
        0,
    )
    .map_err(display_err)?;
    let mut actor_adam = Adam::new(actor.parameters.len());
    let mut critic_adam = Adam::new(critic.parameters.len());
    let initial_development_cases = greedy_panel(&development, &actor, DEVELOPMENT_SEEDS)?;
    let initial_training_reference = bank
        .map(|_| greedy_panel(&cases, &identity, TRAINING_SEEDS))
        .transpose()?;
    let counterfactual_warm_start = if matches!(
        mode,
        SquadFit::CounterfactualTeacher
    ) || balanced_parents {
        let reference = initial_training_reference
            .as_deref()
            .ok_or("the Squad teacher requires a split projection bank")?;
        Some(fit_counterfactual_warm_start(
            &mut actor,
            &matched,
            reference,
            bank.is_some_and(ProjectionBank::authored_native),
        )?)
    } else {
        None
    };
    let mission_priors =
        matches!(mode, SquadFit::MissionPriors | SquadFit::MissionResiduals).then(|| {
            PRIOR_MISSIONS.map(|mission| MissionPrior::initial(mission, &initial_development_cases))
        });
    let mut mission_models = (mode == SquadFit::MissionResiduals)
        .then(|| std::array::from_fn::<_, { PRIOR_MISSIONS.len() + 1 }, _>(|_| identity.clone()));
    let mut report = TrainingReport {
        schema: "ach-squad-ppo-v1",
        interval,
        training_sources: TRAINING_SOURCES,
        development_sources: DEVELOPMENT_SOURCES,
        training_seeds: matched
            .iter()
            .map(|(_, seed)| *seed)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        development_seeds: matched_trials(&development, DEVELOPMENT_SEEDS)
            .into_iter()
            .map(|(_, seed)| seed)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
        initial_development_reward: mean(
            initial_development_cases.iter().map(|case| case.2.reward),
        ),
        initial_development_successes: initial_development_cases
            .iter()
            .filter(|case| case.2.success)
            .count(),
        initial_development_cases,
        initial_training_reference,
        counterfactual_warm_start,
        mission_priors,
        projection_bank_sha256: bank.map(|bank| bank.sha256.clone()),
        frozen_platoon_sha256: None,
        assessment: None,
        scripted_assessment: None,
        assessed_actor_sha256: None,
        additional_casualty_penalty: mode.additional_casualty_penalty(),
        paired_outcome_reward: mode
            .uses_outcome_retention()
            .then_some("mission_and_casualty_retention_v1"),
        paired_actor_constraint: (mode == SquadFit::RoleAwareOutcomeConstraint)
            .then_some("nonpositive_reward_advantage_for_retention_violations_v1"),
        development_scripted_start,
        selected_update: 0,
        updates: Vec::new(),
    };
    let mut best = (
        (
            report.initial_development_successes,
            report.initial_development_reward,
        ),
        identity.clone(),
    );
    let mut best_balanced_gain = 0.;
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
        for (index, (result, traces)) in episodes.into_iter().enumerate() {
            // Subtract a frozen identity episode on the same layout and seed
            // so PPO credits improvements over the baseline for each case.
            let reference = report
                .initial_training_reference
                .as_ref()
                .map(|rows| &rows[index].2);
            let rollout = reference.map_or(
                RolloutReturn {
                    reward: result.reward,
                    retention_violated: false,
                },
                |row| mode.paired_rollout_return(row, &result),
            );
            append_rollout(
                &mut samples,
                &actor,
                &critic,
                platoon.is_none().then_some(interval),
                rollout,
                traces,
            )?;
            training_rewards.push(result.reward);
            rollout_ticks += result.simulated_ticks;
        }
        let (free_decisions, retention_actor_credit) = ppo_update(
            &mut actor,
            &mut critic,
            &mut actor_adam,
            &mut critic_adam,
            &samples,
            mode,
        )?;
        let development_cases = greedy_panel(&development, &actor, DEVELOPMENT_SEEDS)?;
        let development_reward = mean(development_cases.iter().map(|case| case.2.reward));
        let development_successes = development_cases
            .iter()
            .filter(|case| case.2.success)
            .count();
        let key = (development_successes, development_reward);
        let retains_development = report
            .initial_development_cases
            .iter()
            .zip(&development_cases)
            .zip(&sustained_development)
            .all(|((base, learned), sustained)| {
                retains_development_outcome(&base.2, &learned.2, *sustained)
            });
        if let Some(priors) = report.mission_priors.as_mut() {
            for (index, prior) in priors.iter_mut().enumerate() {
                if prior.consider(
                    update,
                    &report.initial_development_cases,
                    &development_cases,
                    &sustained_development,
                ) {
                    if let Some(models) = &mut mission_models {
                        models[index] = actor.clone();
                    } else {
                        for action in 0..MODES.len() {
                            let coefficient = action * (INPUT_NAMES.len() + 1) + index + 1;
                            best.1.parameters[coefficient] = actor.parameters[coefficient];
                        }
                    }
                }
            }
        } else if let Some(split) = development_scripted_start {
            if let Some(gain) = balanced_development_gain(
                &report.initial_development_cases,
                &development_cases,
                split,
            ) && gain > best_balanced_gain
            {
                best_balanced_gain = gain;
                best = (key, actor.clone());
                report.selected_update = update;
            }
        } else if key > best.0 && (bank.is_none() || retains_development) {
            best = (key, actor.clone());
            report.selected_update = update;
        }
        eprintln!(
            "Squad PPO update {update}/{updates}, {free_decisions} free decisions, development {development_successes}/{} missions ({development_reward:.3})",
            development_cases.len()
        );
        let mean_training_gain_over_identity =
            report.initial_training_reference.as_ref().map(|reference| {
                mean(
                    training_rewards
                        .iter()
                        .zip(reference)
                        .map(|(reward, row)| reward - row.2.reward),
                )
            });
        report.updates.push(TrainingUpdate {
            update,
            rollout_episodes: training_rewards.len(),
            rollout_ticks,
            free_decisions,
            forced_decisions: samples.len() - free_decisions,
            mean_training_reward: mean(training_rewards.into_iter()),
            mean_training_gain_over_identity,
            retention_actor_credit,
            development_reward,
            development_successes,
            development_cases,
        });
    }
    let (_, mut model) = best;
    if let Some(priors) = report.mission_priors.as_mut() {
        if let Some(models) = &mission_models
            && priors.iter().any(|prior| prior.selected_update > 0)
        {
            model = compose_mission_models(std::array::from_fn(|index| &models[index]))?;
        }
        let assembled = greedy_panel(&development, &model, DEVELOPMENT_SEEDS)?;
        let reference = &report.initial_development_cases;
        if mean(assembled.iter().map(|row| row.2.reward))
            <= report.initial_development_reward + 1e-6
            || reference
                .iter()
                .zip(assembled)
                .zip(&sustained_development)
                .any(|((base, trial), sustained)| {
                    !retains_development_outcome(&base.2, &trial.2, *sustained)
                })
        {
            model = identity;
            *priors = PRIOR_MISSIONS.map(|mission| MissionPrior::initial(mission, reference));
        }
        report.selected_update = priors
            .iter()
            .map(|prior| prior.selected_update)
            .max()
            .unwrap_or(0);
    }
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

fn validate_frozen_platoon(platoon: &DensePolicy) -> Result<(), String> {
    platoon_policy::validate_model(platoon).map_err(display_err)?;
    if platoon.feature_schema != platoon_policy::FEATURE_SCHEMA_V4 {
        return Err("Squad delegation requires a frozen ach-platoon-features-v4 actor".into());
    }
    Ok(())
}

pub fn ground(platoon: &DensePolicy, squad: &DensePolicy) -> Result<GroundingReport, String> {
    let cases = GROUNDING_SOURCES.map(|path| (path, None));
    ground_sources(platoon, squad, &cases, GROUNDING_SEEDS)
}

pub fn ground_hold_delay(
    platoon: &DensePolicy,
    squad: &DensePolicy,
) -> Result<GroundingReport, String> {
    let cases = [MissionKind::Hold, MissionKind::Delay]
        .map(|mission| (HOLD_DELAY_GROUNDING_SOURCE, Some(mission)));
    ground_sources(platoon, squad, &cases, HOLD_DELAY_GROUNDING_SEEDS)
}

fn ground_sources(
    platoon: &DensePolicy,
    squad: &DensePolicy,
    sources: &[(&str, Option<MissionKind>)],
    seeds: [u64; 2],
) -> Result<GroundingReport, String> {
    validate_frozen_platoon(platoon)?;
    validate_model(squad).map_err(display_err)?;
    let tactical = identity_model().map_err(display_err)?;
    let cases = sources
        .par_iter()
        .map(|(source, mission)| {
            let source = PathBuf::from(source);
            let mut config = load_scenario(&source)?;
            let bot = &mut config.bots[0];
            if let Some(mission) = mission {
                config.name.push_str(if *mission == MissionKind::Hold {
                    "-hold"
                } else {
                    "-delay"
                });
                config.mission_targets[0] = None;
                bot.mission = *mission;
                if *mission == MissionKind::Delay {
                    bot.doctrine = Doctrine::Sacrifice;
                }
            }
            bot.platoon_policy = PlatoonPolicy::Learned;
            bot.platoon_model = Some(platoon.clone());
            bot.policy_sampling = None;
            bot.policy_teacher_rollout = false;
            bot.policy_trace = true;
            bot.squad_trace = true;
            let prepared = PreparedEpisode::new(&config).map_err(display_err)?;
            let mut results = Vec::new();
            for seed in seeds {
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
                let mission_regressed = [&authored_parent_result, &tactical_result]
                    .iter()
                    .any(|baseline| !retains_outcome(baseline, &learned_result));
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
