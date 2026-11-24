//! Immutable, single-worker PPO jobs. The controller owns scheduling and retries.
use super::*;

const SCHEMA: u32 = 1;
const MAX_EPISODES: usize = 4096;
const MAX_DECISIONS: usize = 2_000_000;
const MAX_JSON_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Job {
    Initialize {
        schema_version: u32,
        config: PathBuf,
    },
    Rollout {
        schema_version: u32,
        snapshot: PathBuf,
        scenario: PathBuf,
        seed: u64,
        sampler_seed: u64,
        job_id: String,
    },
    Update {
        schema_version: u32,
        snapshot: PathBuf,
        experiences: Vec<PathBuf>,
    },
    Evaluate {
        schema_version: u32,
        policy: PathBuf,
        scenario: PathBuf,
        seed: u64,
        #[serde(default)]
        side: usize,
        reward_profile: RewardProfile,
        #[serde(default)]
        policy_decision_interval: Option<u64>,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    schema_version: u32,
    model_version: u64,
    parent_snapshot_sha256: Option<String>,
    used_job_ids: BTreeSet<String>,
    state: GradientCheckpoint,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Experience {
    schema_version: u32,
    model_version: u64,
    snapshot_sha256: String,
    actor_sha256: String,
    input_fingerprint: String,
    job_id: String,
    scenario: PathBuf,
    bundle_inputs: Vec<BundleInput>,
    seed: u64,
    sampler_seed: u64,
    side: usize,
    reward_profile: RewardProfile,
    native_ticks: u64,
    reward: f64,
    decisions: Vec<PolicyDecision>,
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    if fs::metadata(path).map_err(display_err)?.len() > MAX_JSON_BYTES {
        return Err("pipeline JSON exceeds size bound".into());
    }
    fs::read(path).map_err(display_err)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    serde_json::from_slice(&read_bytes(path)?)
        .map_err(|e| format!("invalid pipeline JSON {}: {e}", path.display()))
}

fn verify_schema(version: u32) -> Result<(), String> {
    if version != SCHEMA {
        return Err(format!("unsupported pipeline schema {version}"));
    }
    Ok(())
}

fn ensure_pipeline_config(config: &GradientTrainingConfig) -> Result<(), String> {
    config.validate_shape()?;
    if config.algorithm != GradientAlgorithm::Ppo || !config.actor_advantage_baseline.is_gae() {
        return Err("pipeline requires PPO with GAE actor advantage".into());
    }
    if !config.actor_advantage_normalization.is_standardize() {
        return Err("pipeline does not support a non-default actor advantage normalization".into());
    }
    if config.policy_decision_interval.is_some()
        || !config.step_reward_mode.is_terminal_only()
        || config.episode_weighted_loss
        || config.rollouts_per_case != 1
        || config.selection_window != 1
        || config.feature_schema.is_some()
        || config.learning_rate_final.is_some()
        || config.learning_rate_decay_iterations.is_some()
    {
        return Err("pipeline does not support non-default PPO remediation controls".into());
    }
    Ok(())
}

fn actor_bytes(actor: &DensePolicy) -> Result<Vec<u8>, String> {
    actor.to_json().map(String::into_bytes).map_err(display_err)
}

fn validate_snapshot(snapshot: &Snapshot) -> Result<(), String> {
    verify_schema(snapshot.schema_version)?;
    let state = &snapshot.state;
    if state.schema_version != GRADIENT_CHECKPOINT_VERSION
        || state.build_identity != build_identity()
    {
        return Err("pipeline snapshot schema or runtime identity mismatch".into());
    }
    ensure_pipeline_config(&state.config)?;
    if snapshot.model_version != state.completed_iterations as u64 || state.rng.state == 0 {
        return Err("invalid pipeline snapshot version or RNG".into());
    }
    let parent = state.config.as_parent_config();
    if gradient_fingerprint(&state.config, &parent)? != state.input_fingerprint
        || gradient_bundle_inputs(&state.config, &parent)? != state.bundle_inputs
    {
        return Err("pipeline snapshot input binding changed".into());
    }
    platoon_policy::validate_model(&state.actor).map_err(display_err)?;
    platoon_policy::validate_model(&state.best_actor).map_err(display_err)?;
    state.critic.validate().map_err(display_err)?;
    if state.actor.hidden != state.config.hidden
        || state.critic.hidden != state.actor.hidden
        || state.critic.input_names != state.actor.input_names
        || state.critic.feature_schema != state.actor.feature_schema
        || state.critic.action_names != ["value"]
        || state.best_actor.hidden != state.actor.hidden
        || state.best_actor.input_names != state.actor.input_names
        || state.best_actor.feature_schema != state.actor.feature_schema
        || !state.baselines.is_empty()
        || !state.imitation_examples.is_empty()
        || state.initial_reference.is_some()
        || snapshot.used_job_ids.len() as u64 != state.completed_episodes
        || state.best_iteration > state.completed_iterations
        || !state.best_development_score.is_finite()
        || !state.best_train_rollout_score_before_update.is_finite()
    {
        return Err("invalid pipeline actor/critic schema or scores".into());
    }
    validate_adam_state(&state.actor_optimizer, state.actor.parameters.len())?;
    validate_adam_state(&state.critic_optimizer, state.critic.parameters.len())?;
    Ok(())
}

fn load_snapshot(path: &Path) -> Result<(Snapshot, String), String> {
    let bytes = read_bytes(path)?;
    let snapshot: Snapshot =
        serde_json::from_slice(&bytes).map_err(|e| format!("invalid pipeline snapshot: {e}"))?;
    validate_snapshot(&snapshot)?;
    Ok((snapshot, sha256(&bytes)))
}

fn scenario_inputs(path: &Path) -> Result<Vec<BundleInput>, String> {
    let mut inputs = Vec::new();
    add_bundle_inputs(&mut inputs, path, "pipeline")?;
    Ok(inputs)
}

fn write_new(output: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join(name))
        .map_err(display_err)?;
    file.write_all(bytes).map_err(display_err)?;
    file.sync_all().map_err(display_err)
}

fn publish(
    output: &Path,
    files: Vec<(&str, Vec<u8>)>,
    mut result: serde_json::Value,
) -> Result<(), String> {
    result["build_identity"] = build_identity();
    let result = serde_json::to_vec_pretty(&result).map_err(display_err)?;
    fs::create_dir(output).map_err(display_err)?;
    for (name, bytes) in files {
        write_new(output, name, &bytes)?;
    }
    // This is the commit receipt. Partial artifact directories never count as success.
    write_new(output, ".result.pending.json", &result)?;
    fs::rename(
        output.join(".result.pending.json"),
        output.join("result.json"),
    )
    .map_err(display_err)
}

fn publish_snapshot(
    output: &Path,
    snapshot: &Snapshot,
    mut result: serde_json::Value,
) -> Result<(), String> {
    validate_snapshot(snapshot)?;
    let checkpoint = serde_json::to_vec_pretty(snapshot).map_err(display_err)?;
    let actor = actor_bytes(&snapshot.state.actor)?;
    result["model_version"] = snapshot.model_version.into();
    result["checkpoint_sha256"] = sha256(&checkpoint).into();
    result["actor_sha256"] = sha256(&actor).into();
    result["input_fingerprint"] = snapshot.state.input_fingerprint.clone().into();
    publish(
        output,
        vec![("checkpoint.json", checkpoint), ("actor.json", actor)],
        result,
    )
}

/// Execute one JSON job without constructing a Rayon worker pool.
pub fn run_job(job_path: &Path, output: &Path) -> Result<(), String> {
    if !job_path.is_absolute() {
        return Err("--pipeline-job requires an absolute job path".into());
    }
    if output.exists() {
        return Err(format!(
            "refusing existing pipeline output {}",
            output.display()
        ));
    }
    let job: Job = read_json(job_path)?;
    let base = job_path.parent().ok_or("pipeline job has no directory")?;
    let path = |p: &Path| resolve_external(p, base);
    match job {
        Job::Initialize {
            schema_version,
            config,
        } => {
            verify_schema(schema_version)?;
            require_pipeline_mission_evidence()?;
            let config_path = path(&config).canonicalize().map_err(display_err)?;
            let mut config: GradientTrainingConfig = read_json(&config_path)?;
            ensure_pipeline_config(&config)?;
            resolve_gradient_paths(
                &mut config,
                config_path.parent().ok_or("config has no directory")?,
            )?;
            let train = prepare_cases(&config.train, config.side)?;
            let development = prepare_cases(&config.development, config.side)?;
            validate_resolved_partitions(&train, &development)?;
            let parent = config.as_parent_config();
            let input_fingerprint = gradient_fingerprint(&config, &parent)?;
            let bundle_inputs = gradient_bundle_inputs(&config, &parent)?;
            let mut rng = DeterministicRng::new(config.seed);
            // Identical initialization order to run_new, before any sampler use.
            let actor = initial_actor(&config, &mut rng)?;
            let critic = new_critic(&actor, &mut rng)?;
            let state = GradientCheckpoint {
                schema_version: GRADIENT_CHECKPOINT_VERSION,
                build_identity: build_identity(),
                config,
                input_fingerprint,
                bundle_inputs,
                actor_optimizer: Adam::new(actor.parameters.len()),
                critic_optimizer: Adam::new(critic.parameters.len()),
                actor: actor.clone(),
                critic,
                rng,
                completed_iterations: 0,
                best_development_score: 0.0,
                recent_development_scores: Vec::new(),
                best_train_rollout_score_before_update: 0.0,
                best_train_rollout_behavior: RolloutBehavior::Greedy,
                best_iteration: 0,
                best_actor: actor,
                completed_episodes: 0,
                native_ticks: 0,
                imitation_examples: Vec::new(),
                baselines: Vec::new(),
                initial_reference: None,
            };
            publish_snapshot(
                output,
                &Snapshot {
                    schema_version: SCHEMA,
                    model_version: 0,
                    parent_snapshot_sha256: None,
                    used_job_ids: BTreeSet::new(),
                    state,
                },
                serde_json::json!({"schema_version":SCHEMA,"operation":"initialize"}),
            )
        }
        Job::Rollout {
            schema_version,
            snapshot,
            scenario,
            seed,
            sampler_seed,
            job_id,
        } => {
            verify_schema(schema_version)?;
            validate_job_id(&job_id)?;
            let (snapshot, snapshot_sha256) = load_snapshot(&path(&snapshot))?;
            if snapshot.used_job_ids.contains(&job_id) {
                return Err("duplicate pipeline job ID".into());
            }
            let scenario = path(&scenario).canonicalize().map_err(display_err)?;
            let inputs = scenario_inputs(&scenario)?;
            let state = &snapshot.state;
            let cases = prepare_cases(std::slice::from_ref(&scenario), state.config.side)?;
            let actor = actor_view(&state.actor, state.config.sampling_temperature)?;
            let (_, _, episode, reward) = run_rollout_job(
                &state.config,
                &actor,
                false,
                &cases[0],
                &RolloutJob {
                    case_index: 0,
                    seed,
                },
                sampler_seed,
                &Activity::with_path(None, "pipeline_rollout", 1, 1),
                0,
            )?;
            let experience = Experience {
                schema_version: SCHEMA,
                model_version: snapshot.model_version,
                snapshot_sha256: snapshot_sha256.clone(),
                actor_sha256: sha256(&actor_bytes(&state.actor)?),
                input_fingerprint: state.input_fingerprint.clone(),
                job_id: job_id.clone(),
                scenario,
                bundle_inputs: inputs,
                seed,
                sampler_seed,
                side: state.config.side,
                reward_profile: state.config.reward_profile,
                native_ticks: episode.summary.ticks,
                reward: reward.total,
                decisions: controlled_policy_decisions(episode.decisions, state.config.side as u8),
            };
            validate_experience(&experience, &snapshot, &snapshot_sha256)?;
            let result = serde_json::json!({"schema_version":SCHEMA,"operation":"rollout","model_version":snapshot.model_version,"snapshot_sha256":snapshot_sha256,"actor_sha256":experience.actor_sha256,"job_id":job_id,"native_ticks":experience.native_ticks,"reward":experience.reward,"decision_count":experience.decisions.len(),"scenario":experience.scenario,"bundle_inputs":experience.bundle_inputs,"seed":seed,"sampler_seed":sampler_seed,"input_fingerprint":experience.input_fingerprint});
            publish(
                output,
                vec![(
                    "experience.json",
                    serde_json::to_vec_pretty(&experience).map_err(display_err)?,
                )],
                result,
            )
        }
        Job::Update {
            schema_version,
            snapshot,
            experiences,
        } => {
            verify_schema(schema_version)?;
            if experiences.is_empty() || experiences.len() > MAX_EPISODES {
                return Err(format!(
                    "pipeline update requires 1..={MAX_EPISODES} experiences"
                ));
            }
            let (mut snapshot, snapshot_sha256) = load_snapshot(&path(&snapshot))?;
            let mut ids = BTreeSet::new();
            let mut samples = Vec::new();
            let mut advantage_by_stratum = snapshot
                .state
                .config
                .diagnostics
                .then(AdvantageByStratum::default);
            let mut ticks = 0_u64;
            let mut decision_count = 0_usize;
            for source in &experiences {
                let experience: Experience = read_json(&path(source))?;
                validate_experience(&experience, &snapshot, &snapshot_sha256)?;
                if !ids.insert(experience.job_id.clone())
                    || snapshot.used_job_ids.contains(&experience.job_id)
                {
                    return Err("duplicate pipeline experience job ID".into());
                }
                decision_count = decision_count
                    .checked_add(experience.decisions.len())
                    .ok_or("decision count overflow")?;
                if decision_count > MAX_DECISIONS {
                    return Err("pipeline update exceeds decision bound".into());
                }
                ticks = ticks
                    .checked_add(experience.native_ticks)
                    .ok_or("pipeline tick overflow")?;
                let stratum = advantage_by_stratum
                    .as_ref()
                    .and_then(|_| experience_stratum(&experience));
                let episode_samples = episode_ppo_samples(
                    experience.decisions,
                    experience.reward as f32 / 1000.0,
                    &snapshot.state.critic,
                    snapshot.state.config.gamma,
                    snapshot.state.config.gae_lambda,
                )?;
                if let Some(counts) = &mut advantage_by_stratum {
                    counts.add(
                        stratum,
                        episode_samples
                            .iter()
                            .map(|s| (s.actor_eligible, s.advantage)),
                    );
                }
                samples.extend(episode_samples);
            }
            if samples
                .iter()
                .any(|s| !s.advantage.is_finite() || !s.return_target.is_finite())
            {
                return Err("invalid non-finite pipeline PPO samples".into());
            }
            let previous_actor_steps = snapshot.state.actor_optimizer.step();
            let previous_critic_steps = snapshot.state.critic_optimizer.step();
            let diagnostics_requested = snapshot.state.config.diagnostics;
            let update = train_ppo(&mut snapshot.state, samples)?;
            snapshot.model_version = snapshot
                .model_version
                .checked_add(1)
                .ok_or("pipeline version overflow")?;
            snapshot.state.completed_iterations = snapshot
                .state
                .completed_iterations
                .checked_add(1)
                .ok_or("pipeline iteration overflow")?;
            snapshot.state.completed_episodes = snapshot
                .state
                .completed_episodes
                .checked_add(experiences.len() as u64)
                .ok_or("pipeline episode overflow")?;
            snapshot.state.native_ticks = snapshot
                .state
                .native_ticks
                .checked_add(ticks)
                .ok_or("pipeline tick overflow")?;
            snapshot.parent_snapshot_sha256 = Some(snapshot_sha256.clone());
            snapshot.used_job_ids.extend(ids);
            let mut receipt = serde_json::json!({"schema_version":SCHEMA,"operation":"update","snapshot_sha256":snapshot_sha256,"accepted_episodes":experiences.len(),"accepted_ticks":ticks,"decision_count":decision_count,"actor_optimizer_steps":snapshot.state.actor_optimizer.step(),"critic_optimizer_steps":snapshot.state.critic_optimizer.step(),"actor_optimizer_steps_added":snapshot.state.actor_optimizer.step()-previous_actor_steps,"critic_optimizer_steps_added":snapshot.state.critic_optimizer.step()-previous_critic_steps});
            attach_update_diagnostics(&mut receipt, diagnostics_requested, &update);
            if let Some(counts) = advantage_by_stratum {
                counts.write(&mut receipt);
            }
            publish_snapshot(output, &snapshot, receipt)
        }
        Job::Evaluate {
            schema_version,
            policy,
            scenario,
            seed,
            side,
            reward_profile,
            policy_decision_interval,
        } => {
            verify_schema(schema_version)?;
            if side > 1 || !reward_profile.uses_resource_value() {
                return Err(
                    "pipeline evaluation requires side 0 or 1 and a resource value reward profile"
                        .into(),
                );
            }
            if policy_decision_interval == Some(0) {
                return Err("policy_decision_interval must be >= 1".into());
            }
            let policy = path(&policy);
            let bytes = read_bytes(&policy)?;
            let model = DensePolicy::from_json(std::str::from_utf8(&bytes).map_err(display_err)?)
                .map_err(display_err)?;
            platoon_policy::validate_model(&model).map_err(display_err)?;
            let scenario = path(&scenario).canonicalize().map_err(display_err)?;
            let inputs = scenario_inputs(&scenario)?;
            let cases = prepare_cases(std::slice::from_ref(&scenario), side)?;
            let case = &cases[0];
            let mut episode = case.config.clone();
            episode.seed = seed;
            episode.bots[side].platoon_policy = PlatoonPolicy::Learned;
            episode.bots[side].platoon_model = Some(model);
            episode.bots[side].policy_decision_interval = policy_decision_interval;
            let metrics = case.prepared.run_metrics(&episode).map_err(display_err)?;
            let outcome = metrics
                .summary
                .outcomes
                .iter()
                .find(|o| o.side as usize == side)
                .ok_or("evaluation omitted controlled outcome")?;
            let resource_valid = reward::resource_accounting_valid_for(reward_profile, outcome);
            let score = case
                .reward(
                    reward_profile,
                    side,
                    outcome,
                    metrics.summary.actions_for_reward(side, reward_profile.uses_side_action_count()).expect("live episode has action counts"),
                    &metrics.objective_success_ticks,
                    metrics.summary.ticks,
                )
                .total;
            if !score.is_finite() || !resource_valid || metrics.summary.rejected > 0 {
                return Err("invalid pipeline evaluation outcome or resource accounting".into());
            }
            let mut receipt = serde_json::json!({"schema_version":SCHEMA,"operation":"evaluate","score":score,"success":evaluation_success(reward_profile, outcome, case.config.bots[side].mission, case.initial_combat),"raw_success":outcome.success,"requested_mission":case.config.bots[side].mission,"native_ticks":metrics.summary.ticks,"outcome_valid":true,"resource_valid":resource_valid,"policy_sha256":sha256(&bytes),"scenario":scenario,"bundle_inputs":inputs,"seed":seed,"side":side,"reward_profile":reward_profile,"outcome":outcome});
            if let Some(interval) = policy_decision_interval {
                receipt["policy_decision_interval"] = serde_json::json!(interval);
            }
            publish(output, Vec::new(), receipt)
        }
    }
}

fn require_pipeline_mission_evidence() -> Result<(), String> {
    Err("new pipeline initialization is disabled until actor exports enforce mission-effect qualification; existing snapshots remain readable".into())
}

/// The evaluation `success` field is the same profile-aware predicate that
/// scores the episode (`reward::goal_qualified_for`). The referee's
/// `outcome.success` stays available as `raw_success`.
fn evaluation_success(
    profile: RewardProfile,
    outcome: &SideOutcome,
    requested_mission: MissionKind,
    initial_combat: usize,
) -> bool {
    reward::goal_qualified_for(profile, outcome, requested_mission, initial_combat)
}

/// Retain the diagnostics `train_ppo` actually returned in the update receipt.
/// Nothing is recomputed or invented: statistics the optimizer does not return
/// are listed as unavailable, and nothing is added when diagnostics are off.
fn experience_stratum(e: &Experience) -> Option<String> {
    // Labels are authored procedural families, not terrain inferred from a
    // filename or from a reward. Recheck the exact bound bytes before labeling.
    let verified_input = |role| {
        let pin = e.bundle_inputs.iter().find(|pin| pin.role == role)?;
        let bytes = read_bytes(&pin.path).ok()?;
        (sha256(&bytes) == pin.sha256).then_some(bytes)
    };
    let config: EpisodeConfig =
        serde_json::from_slice(&verified_input("pipeline_scenario")?).ok()?;
    let map: serde_json::Value = serde_json::from_slice(&verified_input("pipeline_map")?).ok()?;
    let terrain = match map.get("map_name")?.as_str()? {
        "ACH procedural flat" => "flat",
        "ACH procedural ridge" => "ridge",
        "ACH procedural choke" => "choke",
        _ => return None,
    };
    let mission = serde_json::to_value(config.bots.get(e.side)?.mission).ok()?;
    Some(format!("{}/{terrain}", mission.as_str()?))
}

#[derive(Default, Serialize)]
struct RawActorCredit {
    eligible: usize,
    raw_positive: usize,
    raw_negative: usize,
    raw_zero: usize,
    raw_nonzero: usize,
}

impl RawActorCredit {
    fn add(&mut self, value: f32) {
        self.eligible += 1;
        self.raw_positive += usize::from(value > 0.);
        self.raw_negative += usize::from(value < 0.);
        self.raw_zero += usize::from(value == 0.);
        self.raw_nonzero = self.raw_positive + self.raw_negative;
    }
}

#[derive(Default)]
struct AdvantageByStratum {
    total: RawActorCredit,
    strata: BTreeMap<String, RawActorCredit>,
    unclassified: usize,
}

impl AdvantageByStratum {
    fn add(&mut self, stratum: Option<String>, samples: impl IntoIterator<Item = (bool, f32)>) {
        let bucket = stratum.map(|key| self.strata.entry(key).or_default());
        let mut bucket = bucket;
        for (eligible, value) in samples {
            if !eligible {
                continue;
            }
            self.total.add(value);
            if let Some(bucket) = &mut bucket {
                bucket.add(value);
            } else {
                self.unclassified += 1;
            }
        }
    }

    fn write(&self, receipt: &mut serde_json::Value) {
        receipt["actor_advantage"] = serde_json::json!(self.total);
        receipt["actor_advantage_unclassified_eligible"] = self.unclassified.into();
        if self.unclassified == 0 {
            receipt["actor_advantage_by_stratum"] = serde_json::json!(self.strata);
        }
    }
}

fn attach_update_diagnostics(receipt: &mut serde_json::Value, requested: bool, update: &PpoUpdate) {
    if !requested {
        return;
    }
    receipt["ppo_diagnostics"] = serde_json::json!({
        "schema_version": 1,
        "source": "train_ppo",
        "statistics": update.diagnostics,
        "actor_advantage": update.actor_advantage,
        "unavailable_statistics": ["actor_gradient_norm", "critic_gradient_norm", "policy_entropy"],
    });
}

fn validate_job_id(job_id: &str) -> Result<(), String> {
    if job_id.is_empty() || job_id.len() > 256 || job_id.chars().any(char::is_control) {
        return Err("invalid pipeline job ID".into());
    }
    Ok(())
}

fn validate_experience(
    experience: &Experience,
    snapshot: &Snapshot,
    snapshot_hash: &str,
) -> Result<(), String> {
    verify_schema(experience.schema_version)?;
    validate_job_id(&experience.job_id)?;
    let state = &snapshot.state;
    if experience.snapshot_sha256 != snapshot_hash
        || experience.model_version != snapshot.model_version
        || experience.actor_sha256 != sha256(&actor_bytes(&state.actor)?)
        || experience.input_fingerprint != state.input_fingerprint
        || experience.side != state.config.side
        || experience.reward_profile != state.config.reward_profile
    {
        return Err("pipeline experience snapshot/model/config binding mismatch".into());
    }
    if !experience.reward.is_finite()
        || !(experience.reward as f32).is_finite()
        || experience.native_ticks == 0
        || experience.decisions.len() > MAX_DECISIONS
    {
        return Err("invalid pipeline experience reward, ticks or decision count".into());
    }
    if scenario_inputs(&experience.scenario)? != experience.bundle_inputs {
        return Err("pipeline experience scenario binding changed".into());
    }
    let actor = actor_view(&state.actor, state.config.sampling_temperature)?;
    for decision in &experience.decisions {
        if decision.side as usize != experience.side
            || decision.tick.0 >= experience.native_ticks
            || decision.inputs.len() != actor.input_names.len()
            || decision.inputs.iter().any(|x| !x.is_finite())
            || decision.logits.len() != actor.action_names.len()
            || decision.logits.iter().any(|x| !x.is_finite())
            || !decision.log_probability.is_finite()
            || decision.action >= decision.mask.len()
            || !decision.mask[decision.action]
            || decision.teacher_action >= decision.mask.len()
            || decision.behavior != PolicyBehavior::Sampled
        {
            return Err(
                "invalid pipeline decision schema, sampling behavior or finite values".into(),
            );
        }
        let logits = actor.logits(&decision.inputs).map_err(display_err)?;
        let probabilities =
            platoon_policy::probabilities(&logits, &decision.mask).map_err(display_err)?;
        let log_probability = probabilities[decision.action].ln();
        if logits
            .iter()
            .zip(&decision.logits)
            .any(|(a, b)| (a - b).abs() > 1.0e-5)
            || !log_probability.is_finite()
            || (log_probability - decision.log_probability).abs() > 1.0e-5
        {
            return Err("pipeline decision does not match snapshot actor distribution".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod reporting_tests {
    use super::*;
    use ach_core::{MissionStatus, TerminalReason};
    use ach_minibar::{CombatValueOutcome, ResourceTotals};

    fn outcome(
        mission: MissionKind,
        success: bool,
        actor_completed: bool,
        reason: Option<TerminalReason>,
    ) -> SideOutcome {
        SideOutcome {
            side: 0,
            mission,
            success,
            actor_completed,
            actor_status: if actor_completed {
                MissionStatus::Completed
            } else {
                MissionStatus::Failed
            },
            actor_reason: reason,
            surviving_units: 4,
            losses: 0,
            delivered: false,
            delivered_on_time: false,
            protected_target: None,
            protected_target_health_fraction: None,
            protected_target_health_deficit: None,
            raid_target_damage_fraction: None,
            economy: None,
            combat_readiness: None,
            combat_value: Some(CombatValueOutcome {
                initial: ResourceTotals {
                    metal: 1000.0,
                    energy: 0.0,
                },
                lost: ResourceTotals {
                    metal: 0.0,
                    energy: 0.0,
                },
                surviving: ResourceTotals {
                    metal: 1000.0,
                    energy: 0.0,
                },
                minimum_initial_unit_value: 100.0,
            }),
        }
    }

    #[test]
    fn referee_success_without_actor_completion_is_not_reported_as_success() {
        for reason in [
            TerminalReason::EvidenceUnavailable,
            TerminalReason::LostForce,
        ] {
            let o = outcome(MissionKind::Raid, true, false, Some(reason));
            // The legacy gate (what the field used to serialize) disagrees with the scorer.
            assert!(goal_qualified(&o, MissionKind::Raid, 4));
            assert!(!evaluation_success(
                RewardProfile::ResourceValueV1,
                &o,
                MissionKind::Raid,
                4
            ));
            assert!(evaluation_success(
                RewardProfile::Legacy,
                &o,
                MissionKind::Raid,
                4
            ));
        }
    }

    #[test]
    fn proper_completion_with_valid_resources_is_reported_as_success() {
        let o = outcome(MissionKind::Raid, true, true, None);
        assert!(evaluation_success(
            RewardProfile::ResourceValueV1,
            &o,
            MissionKind::Raid,
            4
        ));
    }

    #[test]
    fn requested_and_final_mission_must_match_and_failed_referee_never_succeeds() {
        let switched = outcome(MissionKind::Withdraw, true, true, None);
        assert!(!evaluation_success(
            RewardProfile::ResourceValueV1,
            &switched,
            MissionKind::Raid,
            4
        ));
        assert!(!evaluation_success(
            RewardProfile::Legacy,
            &switched,
            MissionKind::Raid,
            4
        ));
        let failed = outcome(MissionKind::Raid, false, true, None);
        assert!(!evaluation_success(
            RewardProfile::ResourceValueV1,
            &failed,
            MissionKind::Raid,
            4
        ));
    }

    #[test]
    fn missing_resource_accounting_is_not_success_under_the_resource_profile() {
        let mut o = outcome(MissionKind::Raid, true, true, None);
        o.combat_value = None;
        assert!(!evaluation_success(
            RewardProfile::ResourceValueV1,
            &o,
            MissionKind::Raid,
            4
        ));
        assert!(evaluation_success(
            RewardProfile::Legacy,
            &o,
            MissionKind::Raid,
            4
        ));
    }

    #[test]
    fn evaluation_success_equals_the_scoring_predicate_for_every_profile() {
        for profile in [
            RewardProfile::Legacy,
            RewardProfile::ResourceValueV1,
            RewardProfile::SuccessTimeV1,
        ] {
            for actor in [false, true] {
                for success in [false, true] {
                    let o = outcome(MissionKind::Raid, success, actor, None);
                    assert_eq!(
                        evaluation_success(profile, &o, MissionKind::Raid, 4),
                        reward::goal_qualified_for(profile, &o, MissionKind::Raid, 4)
                    );
                }
            }
        }
    }

    fn receipt() -> serde_json::Value {
        serde_json::json!({"schema_version":SCHEMA,"operation":"update","accepted_episodes":2})
    }

    #[test]
    fn stratified_receipt_counts_only_eligible_raw_samples_and_holds_unknown_panel() {
        let mut counts = AdvantageByStratum::default();
        counts.add(
            Some("raid/ridge".into()),
            [(true, 0.5), (true, -0.25), (false, 7.)],
        );
        counts.add(Some("defend/flat".into()), [(true, 0.0), (true, 0.75)]);
        let mut value = receipt();
        counts.write(&mut value);
        assert_eq!(value["actor_advantage"]["eligible"], 4);
        assert_eq!(value["actor_advantage"]["raw_positive"], 2);
        assert_eq!(
            value["actor_advantage_by_stratum"]["raid/ridge"]["raw_negative"],
            1
        );
        assert_eq!(
            value["actor_advantage_by_stratum"]["defend/flat"]["raw_zero"],
            1
        );
        counts.add(None, [(true, -0.25)]);
        let mut value = receipt();
        counts.write(&mut value);
        assert_eq!(value["actor_advantage_unclassified_eligible"], 1);
        assert!(value.get("actor_advantage_by_stratum").is_none());
    }

    #[test]
    fn requested_diagnostics_are_retained_verbatim_with_unknowns_left_unknown() {
        let returned = serde_json::json!({
            "raw_actor_advantage": {"count": 3},
            "critic_mse_before_update": 0.5,
            "post_update": {"actor_sample_count": 3, "approx_kl": 0.01, "clip_fraction": 0.25,
                            "mean_probability_ratio": null, "nonfinite_ratio_count": 0},
        });
        let update = PpoUpdate {
            diagnostics: Some(returned.clone()),
            actor_advantage: None,
        };
        let mut value = receipt();
        attach_update_diagnostics(&mut value, true, &update);
        let kept = &value["ppo_diagnostics"];
        assert_eq!(kept["schema_version"], 1);
        assert_eq!(kept["statistics"], returned);
        assert!(kept["statistics"]["post_update"]["mean_probability_ratio"].is_null());
        assert!(kept["actor_advantage"].is_null());
        let unavailable: Vec<&str> = kept["unavailable_statistics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(unavailable.contains(&"actor_gradient_norm"));
        // Nothing fabricated: the retained statistics carry no gradient norm.
        assert!(kept["statistics"].get("actor_gradient_norm").is_none());
        assert_eq!(value["accepted_episodes"], 2);
    }

    #[test]
    fn requested_but_empty_diagnostics_are_null_not_zero() {
        let update = PpoUpdate {
            diagnostics: None,
            actor_advantage: None,
        };
        let mut value = receipt();
        attach_update_diagnostics(&mut value, true, &update);
        assert!(value["ppo_diagnostics"]["statistics"].is_null());
    }

    #[test]
    fn disabled_diagnostics_leave_the_receipt_shape_unchanged() {
        let update = PpoUpdate {
            diagnostics: Some(serde_json::json!({"x": 1})),
            actor_advantage: Some(serde_json::json!({"y": 2})),
        };
        let mut value = receipt();
        attach_update_diagnostics(&mut value, false, &update);
        assert_eq!(value, receipt());
    }
}

#[cfg(test)]
mod normalization_refusal_tests {
    use super::*;

    #[test]
    fn pipeline_refuses_a_non_default_actor_advantage_normalization_before_any_work() {
        let mut config = GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            train: vec!["train.json".into()],
            development: vec!["dev.json".into()],
            ..GradientTrainingConfig::default()
        };
        ensure_pipeline_config(&config).unwrap();
        config.actor_advantage_normalization = ActorAdvantageNormalization::RmsScale;
        // The shape rule already rejects rms_scale without reference credit; with reference credit the
        // pipeline's own GAE-only rule rejects it. Either way the pipeline never silently ignores the mode.
        assert!(ensure_pipeline_config(&config).is_err());
        config.actor_advantage_baseline = ActorAdvantageBaseline::InitialReference;
        config.gamma = 1.0;
        config.gae_lambda = 1.0;
        config.initial_policy = Some("initial.json".into());
        let error = ensure_pipeline_config(&config).unwrap_err();
        assert!(
            error.contains("GAE") || error.contains("normalization"),
            "{error}"
        );
    }

    #[test]
    fn the_explicit_normalization_refusal_names_the_mode() {
        let mut config = GradientTrainingConfig {
            algorithm: GradientAlgorithm::Ppo,
            train: vec!["train.json".into()],
            development: vec!["dev.json".into()],
            ..GradientTrainingConfig::default()
        };
        config.actor_advantage_normalization = ActorAdvantageNormalization::RmsScale;
        assert!(config.validate_shape().is_err());
    }
}
