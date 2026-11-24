//! Pure conversion of frozen opening results into explicitly priced optimizer evidence.
use crate::opening_ppo::{OpeningEpisode, PairedReference};
use ach_core::{ResourceAmount, opening_temporal::TemporalScoreConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HorizonWorkPolicy {
    RequireTerminal,
    AllowRecordedWip,
}

/// All coefficients and units are explicit. No reward defaults are supplied.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningRewardContract {
    pub id: String,
    pub temporal_scoring: TemporalScoreConfig,
    pub energy_per_metal: f64,
    pub casualty_value_normalizer: f64,
    pub abandoned_value_normalizer: f64,
    pub unassigned_seconds_normalizer: f64,
    pub casualty_weight: f64,
    pub abandoned_weight: f64,
    pub unassigned_weight: f64,
    pub horizon_work: HorizonWorkPolicy,
}
impl OpeningRewardContract {
    /// Used as the optimizer/reference reward id so coefficient changes cannot alias.
    pub fn identity(&self) -> Result<String, String> {
        Ok(format!(
            "ach-opening-reward:{}",
            minibar::learn::content_hash::sha256(
                &serde_json::to_vec(self).map_err(|e| e.to_string())?
            )
        ))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceReceipts {
    pub result_sha256: String,
    pub manifest_sha256: String,
    pub actor_sha256: String,
    pub catalog_sha256: String,
}
/// Trusted caller registration, supplied separately from the files being checked.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpeningEvidenceBinding {
    pub episode_id: String,
    pub pair_key: String,
    pub scenario: String,
    pub side: u8,
    pub seed: u64,
    pub horizon_ticks: u64,
    pub decision_interval_ticks: u64,
    pub actor_update_index: u64,
    pub source_identities: BTreeMap<String, String>,
    pub receipts: EvidenceReceipts,
    pub reward_identity: String,
}
pub struct OpeningEvidenceFiles<'a> {
    pub result_json: &'a [u8],
    pub manifest_json: &'a [u8],
    pub actor_json: &'a [u8],
    pub catalog_json: &'a [u8],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningRewardComponents {
    pub temporal_total: f64,
    pub active_casualty_cost: ResourceAmount,
    pub abandoned_spend: ResourceAmount,
    pub unassigned_builder_seconds: f64,
    pub wip_jobs: Vec<u64>,
    pub wip_spend: ResourceAmount,
    pub casualty_penalty: f64,
    pub abandoned_penalty: f64,
    pub unassigned_penalty: f64,
    pub total: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ValidatedOpeningEvidence {
    pub episode: OpeningEpisode,
    /// Only an exact Teacher run is eligible for the scripted-reference cache.
    pub reference: Option<PairedReference>,
    pub components: OpeningRewardComponents,
    pub receipts: EvidenceReceipts,
    pub reward_identity: String,
    pub actor_samples: usize,
}
pub fn convert_opening_evidence(
    files: OpeningEvidenceFiles<'_>,
    binding: &OpeningEvidenceBinding,
    reward: &OpeningRewardContract,
) -> Result<ValidatedOpeningEvidence, String> {
    use crate::opening_ppo::{DecisionBehavior, OpeningStep};
    use ach_core::{
        opening::ConstructionState as State, opening_investment as policy,
        platoon_policy::PolicyBehavior, policy::DensePolicy,
    };
    use minibar::learn::content_hash::sha256;
    use std::collections::{BTreeMap, BTreeSet};
    let require = |ok: bool, message: &str| if ok { Ok(()) } else { Err(message.to_string()) };
    for (bytes, expected) in [
        (files.result_json, &binding.receipts.result_sha256),
        (files.manifest_json, &binding.receipts.manifest_sha256),
        (files.actor_json, &binding.receipts.actor_sha256),
        (files.catalog_json, &binding.receipts.catalog_sha256),
    ] {
        require(sha256(bytes) == *expected, "source SHA256 receipt mismatch")?;
    }
    require(
        binding.side < 2
            && binding.horizon_ticks > 0
            && binding.horizon_ticks <= 9000
            && (1..=300).contains(&binding.decision_interval_ticks),
        "invalid side/horizon/interval",
    )?;
    for id in [
        &binding.episode_id,
        &binding.pair_key,
        &binding.scenario,
        &reward.id,
    ] {
        require(
            !id.trim().is_empty() && id.len() <= 256,
            "empty or oversized evidence id",
        )?;
    }
    for value in [
        reward.energy_per_metal,
        reward.casualty_value_normalizer,
        reward.abandoned_value_normalizer,
        reward.unassigned_seconds_normalizer,
    ] {
        require(
            value.is_finite() && value > 0.,
            "reward exchange/normalizers must be positive finite",
        )?;
    }
    for value in [
        reward.casualty_weight,
        reward.abandoned_weight,
        reward.unassigned_weight,
    ] {
        require(
            value.is_finite() && value >= 0.,
            "reward weights must be finite nonnegative",
        )?;
    }
    let reward_identity = reward.identity()?;
    require(
        reward_identity == binding.reward_identity,
        "reward contract identity mismatch",
    )?;
    let run: RunView = serde_json::from_slice(files.result_json).map_err(display)?;
    let manifest: serde_json::Value =
        serde_json::from_slice(files.manifest_json).map_err(display)?;
    require(
        manifest["schema_version"].as_u64() == Some(1) && run.schema_version == 1,
        "unsupported evidence schema",
    )?;
    require(
        manifest["scenario"].as_str() == Some(binding.scenario.as_str()),
        "scenario mismatch",
    )?;
    for key in [
        "catalog_identity",
        "executable_identity",
        "map_identity",
        "native_map_identity",
        "native_patch_identity",
        "native_world_identity",
        "native_strategy_identity",
        "native_placement_identity",
    ] {
        let expected = binding
            .source_identities
            .get(key)
            .ok_or_else(|| format!("missing source binding {key}"))?;
        require(
            !expected.is_empty() && manifest[key].as_str() == Some(expected.as_str()),
            "source identity mismatch",
        )?;
    }
    for (key, value) in &binding.source_identities {
        require(
            !value.is_empty() && manifest[key].as_str() == Some(value.as_str()),
            "additional source identity mismatch",
        )?;
    }
    let mut h = 0xcbf29ce484222325_u64;
    for &byte in files.catalog_json {
        h = (h ^ u64::from(byte)).wrapping_mul(0x100000001b3);
    }
    require(
        manifest["catalog_identity"].as_str() == Some(format!("fnv1a64:{h:016x}").as_str()),
        "catalog byte identity mismatch",
    )?;
    let config: ConfigView =
        serde_json::from_value(manifest["resolved_config"].clone()).map_err(display)?;
    config.validate_policy_scopes()?;
    let configured_policy = config.investment_for(binding.side)?;
    let configured_economy = config.economy_for(binding.side)?;
    require(
        !config
            .builder_scheduling
            .as_ref()
            .is_some_and(|s| s.event_driven_refill),
        "event-driven learned decision clock is unsupported",
    )?;
    require(
        run.name == config.name
            && run.seed == binding.seed
            && config.seed == binding.seed
            && run.ticks == binding.horizon_ticks
            && config.max_ticks == binding.horizon_ticks
            && configured_economy.interval_ticks == binding.decision_interval_ticks,
        "config/result horizon, seed or decision interval mismatch",
    )?;
    require(
        config.temporal_scoring == reward.temporal_scoring,
        "temporal scoring contract mismatch",
    )?;
    let actor: DensePolicy = serde_json::from_slice(files.actor_json).map_err(display)?;
    policy::validate_model(&actor).map_err(display)?;
    let configured_actor = configured_policy
        .model
        .clone()
        .map_or_else(policy::identity_model, Ok)
        .map_err(display)?;
    require(
        actor == configured_actor,
        "actor differs from frozen resolved configuration",
    )?;
    let catalog: CatalogView = serde_json::from_slice(files.catalog_json).map_err(display)?;
    require(
        run.rejected_actions == 0 && run.sides.len() == 2,
        "rejected engine action or incomplete sides",
    )?;
    let mut sides = BTreeSet::new();
    for s in &run.sides {
        require(
            s.side < 2 && sides.insert(s.side) && s.rejected == 0 && s.unresolved == 0,
            "duplicate side, rejected or unresolved jobs",
        )?;
    }
    let side = run
        .sides
        .iter()
        .find(|s| s.side == binding.side)
        .ok_or("missing side")?;
    require(
        run.referee.native_combat_enabled && run.referee.unattributed_casualties.is_empty(),
        "disabled combat or unattributed loss evidence",
    )?;
    let temporal = &side.temporal;
    require(
        temporal.observed_through_tick == Some(ach_core::Tick(binding.horizon_ticks))
            && temporal.ticks_per_second == 30
            && near(
                temporal.elapsed_seconds,
                binding.horizon_ticks as f64 / temporal.ticks_per_second as f64,
            ),
        "incomplete temporal horizon",
    )?;
    let recomputed = temporal.score(&reward.temporal_scoring).map_err(display)?;
    require(
        score_equal(&recomputed, &side.temporal_score),
        "recorded temporal score disagrees with raw metrics/contract",
    )?;
    require(
        side.builder_utilization
            .unassigned_builder_seconds
            .is_finite()
            && side.builder_utilization.unassigned_builder_seconds >= 0.,
        "invalid unassigned builder time",
    )?;
    let mut jobs = BTreeMap::new();
    let mut all_jobs = BTreeSet::new();
    let mut frames = BTreeMap::new();
    for owner in &run.sides {
        for job in &owner.jobs {
            if owner.side == binding.side {
                jobs.insert(job.job.0, job);
            }
            require(
                all_jobs.insert(job.job.0)
                    && valid_job_id(job.job.0, owner.side)
                    && job.spent.valid()
                    && job.progress.is_finite()
                    && (0.0..=1.0).contains(&job.progress),
                "invalid or duplicate job",
            )?;
            let source = catalog.cost(&job.definition)?;
            require(
                job.spent.metal <= source.metal + 1e-4 && job.spent.energy <= source.energy + 1e-4,
                "project spend exceeds catalog cost",
            )?;
            let terminal = matches!(
                job.state,
                State::Completed | State::Canceled | State::Lost | State::Rejected
            );
            require(
                job.state != State::Rejected && job.state != State::Unresolved,
                "rejected/unresolved job state",
            )?;
            require(terminal != job.censored, "inconsistent job censoring/state")?;
            require(
                job.state != State::Completed
                    || (near(job.progress, 1.) && job.completed_tick.is_some()),
                "completed job lacks full progress",
            )?;
            require(
                job.completed_tick
                    .is_none_or(|t| t.0 <= binding.horizon_ticks)
                    && job.first_income_tick.is_none_or(|t| {
                        t.0 <= binding.horizon_ticks
                            && job.completed_tick.is_some_and(|c| c.0 <= t.0)
                    })
                    && (!job.activated || (job.completed_tick.is_some() && near(job.progress, 1.))),
                "inconsistent completion/activation/income chronology",
            )?;
            if let Some(frame) = job.frame {
                require(
                    frames.insert(frame, (owner.side, job)).is_none(),
                    "duplicate project frame",
                )?;
            }
            if job.censored {
                require(
                    !job.activated
                        && job.completed_tick.is_none()
                        && job.first_income_tick.is_none(),
                    "censored work cannot claim completion, activation or income",
                )?;
                require(
                    reward.horizon_work == HorizonWorkPolicy::AllowRecordedWip,
                    "terminal-only contract refuses horizon WIP",
                )?;
            }
        }
    }
    let mut casualties = BTreeMap::new();
    let destroyed: BTreeSet<_> = run.referee.destroyed_units.iter().copied().collect();
    require(
        destroyed.len() == run.referee.destroyed_units.len(),
        "duplicate destroyed unit",
    )?;
    for loss in &run.referee.casualties {
        require(
            loss.side < 2
                && loss.tick.0 <= binding.horizon_ticks
                && casualties.insert(loss.unit, loss).is_none()
                && destroyed.contains(&loss.unit)
                && loss.source_cost.valid(),
            "invalid or duplicate casualty",
        )?;
        let source = catalog.cost(&loss.definition)?;
        require(
            near(source.metal, loss.source_cost.metal)
                && near(source.energy, loss.source_cost.energy),
            "casualty source cost differs from catalog",
        )?;
        if let Some((owner, job)) = frames.get(&loss.unit) {
            require(
                *owner == loss.side
                    && job.definition == loss.definition
                    && job.activated == loss.was_active
                    && job.completed_tick.is_none_or(|t| t.0 <= loss.tick.0),
                "casualty contradicts known frame ownership/lifecycle",
            )?;
        }
        if loss.side == binding.side && !loss.was_active {
            require(
                side.jobs
                    .iter()
                    .any(|j| j.frame == Some(loss.unit) && j.state == State::Lost),
                "inactive casualty has no abandoned project accounting",
            )?;
        }
    }
    require(
        casualties.len() == destroyed.len(),
        "destroyed unit has no priced casualty",
    )?;
    let mut components = OpeningRewardComponents {
        temporal_total: recomputed.total,
        active_casualty_cost: ResourceAmount::default(),
        abandoned_spend: ResourceAmount::default(),
        unassigned_builder_seconds: side.builder_utilization.unassigned_builder_seconds,
        wip_jobs: vec![],
        wip_spend: ResourceAmount::default(),
        casualty_penalty: 0.,
        abandoned_penalty: 0.,
        unassigned_penalty: 0.,
        total: 0.,
    };
    for loss in run
        .referee
        .casualties
        .iter()
        .filter(|c| c.side == binding.side && c.was_active)
    {
        components.active_casualty_cost = components.active_casualty_cost.plus(loss.source_cost);
    }
    for job in &side.jobs {
        if job.censored {
            components.wip_jobs.push(job.job.0);
            components.wip_spend = components.wip_spend.plus(job.spent);
        } else if matches!(job.state, State::Canceled | State::Lost) {
            // An active destroyed frame is already replacement-priced above.
            let replacement_priced = job
                .frame
                .and_then(|id| casualties.get(&id))
                .is_some_and(|c| c.side == binding.side && c.was_active);
            if !replacement_priced {
                components.abandoned_spend = components.abandoned_spend.plus(job.spent);
            }
        }
    }
    let value = |r: ResourceAmount| r.metal + r.energy / reward.energy_per_metal;
    components.casualty_penalty = reward.casualty_weight * value(components.active_casualty_cost)
        / reward.casualty_value_normalizer;
    components.abandoned_penalty = reward.abandoned_weight * value(components.abandoned_spend)
        / reward.abandoned_value_normalizer;
    components.unassigned_penalty = reward.unassigned_weight
        * components.unassigned_builder_seconds
        / reward.unassigned_seconds_normalizer;
    components.total = components.temporal_total
        - components.casualty_penalty
        - components.abandoned_penalty
        - components.unassigned_penalty;
    require(
        [
            components.casualty_penalty,
            components.abandoned_penalty,
            components.unassigned_penalty,
            components.total,
        ]
        .iter()
        .all(|v| v.is_finite()),
        "nonfinite reward components",
    )?;
    require(
        !side.investment_decisions.is_empty() && side.investment_decisions.len() <= 256,
        "missing or oversized investment trace",
    )?;
    let mut previous = None;
    let mut linked = BTreeSet::new();
    let mut steps = Vec::new();
    for row in &side.investment_decisions {
        row.validate().map_err(display)?;
        require(
            row.side == binding.side
                && row.tick.0 < binding.horizon_ticks
                && row.tick.0 % binding.decision_interval_ticks == 0
                && previous.is_none_or(|t| row.tick.0 > t)
                && row.behavior == configured_policy.behavior,
            "decision side/tick/order/behavior mismatch",
        )?;
        require(
            (row.inputs[0] - (row.tick.0 as f64 / binding.horizon_ticks as f64) as f32).abs()
                <= 1e-6
                && (0..4)
                    .all(|a| row.inputs[23 + a] == if a == row.teacher_action { 1. } else { 0. })
                && [27, 35, 43]
                    .iter()
                    .enumerate()
                    .all(|(a, index)| row.inputs[*index] == if row.mask[a + 1] { 1. } else { 0. }),
            "decision features disagree with tick/baseline/availability mask",
        )?;
        previous = Some(row.tick.0);
        let logits = policy::model_logits_f64(&actor, &row.inputs).map_err(display)?;
        require(
            logits
                .iter()
                .zip(&row.logits)
                .all(|(a, b)| (*a - *b).abs() <= 1e-8),
            "decision logits differ from bound actor",
        )?;
        if row.action == policy::ACTION_DEFER {
            require(row.job.is_none(), "defer cannot own a construction job")?;
        } else {
            let job = row
                .job
                .and_then(|j| jobs.get(&j.0).copied())
                .ok_or("missing/forged decision job")?;
            require(
                linked.insert(job.job.0)
                    && policy::InvestmentClass::from_definition(&job.definition)
                        .is_some_and(|c| c.action() == row.action),
                "duplicate or wrong-class decision job",
            )?;
            require(
                job.completed_tick.is_none_or(|t| t.0 >= row.tick.0)
                    && side
                        .economic_decisions
                        .iter()
                        .filter(|e| {
                            e.job == Some(job.job)
                                && e.tick == row.tick
                                && e.definition == job.definition
                                && e.decision.starts_with("offered:")
                        })
                        .count()
                        == 1,
                "decision job lacks its exact offer or predates commitment",
            )?;
        }
        steps.push(OpeningStep {
            side: row.side,
            tick: row.tick.0,
            inputs: row.inputs.clone(),
            mask: row.mask,
            action: row.action,
            log_probability: row.log_probability,
            behavior: match row.behavior {
                PolicyBehavior::Sampled => DecisionBehavior::Sampled,
                PolicyBehavior::Greedy => DecisionBehavior::Greedy,
                PolicyBehavior::Teacher => DecisionBehavior::Teacher,
            },
        });
    }
    let actor_samples = steps.iter().filter(|s| s.actor_eligible()).count();
    let episode = OpeningEpisode {
        episode_id: binding.episode_id.clone(),
        pair_key: binding.pair_key.clone(),
        side: binding.side,
        horizon_ticks: binding.horizon_ticks,
        decision_interval_ticks: binding.decision_interval_ticks,
        actor_update_index: binding.actor_update_index,
        feature_schema: policy::INVESTMENT_SCHEMA.into(),
        action_names: policy::ACTION_NAMES.iter().map(|s| s.to_string()).collect(),
        reward_contract: reward_identity.clone(),
        reward: Some(components.total),
        rejected_orders: 0,
        unresolved_jobs: 0,
        steps,
    };
    let reference =
        (configured_policy.behavior == PolicyBehavior::Teacher).then(|| PairedReference {
            pair_key: binding.pair_key.clone(),
            side: binding.side,
            horizon_ticks: binding.horizon_ticks,
            decision_interval_ticks: binding.decision_interval_ticks,
            reward_contract: reward_identity.clone(),
            reward: Some(components.total),
            rejected_orders: 0,
            unresolved_jobs: 0,
        });
    Ok(ValidatedOpeningEvidence {
        episode,
        reference,
        components,
        receipts: binding.receipts.clone(),
        reward_identity,
        actor_samples,
    })
}

fn display(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn near(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-8 * (1. + a.abs().max(b.abs()))
}
fn valid_job_id(id: u64, side: u8) -> bool {
    id > u64::from(side) * 1_000_000 && id < (u64::from(side) + 1) * 1_000_000
}
fn score_equal(
    a: &ach_core::opening_temporal::TemporalScore,
    b: &ach_core::opening_temporal::TemporalScore,
) -> bool {
    let channels = |c: ach_core::opening_temporal::TemporalChannels| {
        [c.usable_metal, c.usable_energy, c.combat_dps, c.combat_hp]
    };
    a.schema_version == b.schema_version
        && near(a.total, b.total)
        && channels(a.normalized)
            .iter()
            .zip(channels(b.normalized))
            .all(|(x, y)| near(*x, y))
        && channels(a.weighted)
            .iter()
            .zip(channels(b.weighted))
            .all(|(x, y)| near(*x, y))
}
#[derive(Deserialize)]
struct RunView {
    schema_version: u32,
    name: String,
    seed: u64,
    ticks: u64,
    rejected_actions: usize,
    sides: Vec<SideView>,
    referee: RefereeView,
}
#[derive(Deserialize)]
struct SideView {
    side: u8,
    rejected: usize,
    unresolved: usize,
    jobs: Vec<JobView>,
    temporal: ach_core::opening_temporal::TemporalOpeningResult,
    temporal_score: ach_core::opening_temporal::TemporalScore,
    builder_utilization: UtilizationView,
    // The runtime omits empty policy traces, including disabled opponent sides.
    // Focal policy resolution and the nonempty decision gate remain mandatory.
    #[serde(default)]
    investment_decisions: Vec<ach_core::opening_investment::InvestmentDecision>,
    // Disabled sides and all-defer policies omit this empty runtime trace.
    // A selected focal spend still requires its exact matching offer below.
    #[serde(default)]
    economic_decisions: Vec<OfferView>,
}
#[derive(Deserialize)]
struct OfferView {
    tick: ach_core::Tick,
    job: Option<ach_core::JobId>,
    definition: String,
    decision: String,
}
#[derive(Deserialize)]
struct UtilizationView {
    unassigned_builder_seconds: f64,
}
#[derive(Deserialize)]
struct JobView {
    job: ach_core::JobId,
    definition: String,
    frame: Option<ach_core::UnitId>,
    state: ach_core::opening::ConstructionState,
    progress: f64,
    spent: ResourceAmount,
    censored: bool,
    activated: bool,
    completed_tick: Option<ach_core::Tick>,
    first_income_tick: Option<ach_core::Tick>,
}
#[derive(Deserialize)]
struct RefereeView {
    native_combat_enabled: bool,
    casualties: Vec<CasualtyView>,
    destroyed_units: Vec<ach_core::UnitId>,
    unattributed_casualties: Vec<serde_json::Value>,
}
#[derive(Deserialize)]
struct CasualtyView {
    unit: ach_core::UnitId,
    side: u8,
    tick: ach_core::Tick,
    definition: String,
    was_active: bool,
    source_cost: ResourceAmount,
}
#[derive(Deserialize)]
struct ConfigView {
    name: String,
    seed: u64,
    max_ticks: u64,
    #[serde(default)]
    adaptive_economy: Option<IntervalView>,
    #[serde(default)]
    adaptive_economy_per_side: Option<[Option<IntervalView>; 2]>,
    #[serde(default)]
    investment_policy: Option<ach_minibar::opening::OpeningInvestmentConfig>,
    #[serde(default)]
    investment_policy_per_side: Option<[Option<ach_minibar::opening::OpeningInvestmentConfig>; 2]>,
    #[serde(default)]
    builder_scheduling: Option<ach_minibar::opening::BuilderScheduling>,
    temporal_scoring: TemporalScoreConfig,
}
impl ConfigView {
    fn validate_policy_scopes(&self) -> Result<(), String> {
        if self.investment_policy.is_some() && self.investment_policy_per_side.is_some() {
            return Err("global and per-side investment policy are mutually exclusive".into());
        }
        if self.investment_policy.is_some() && self.adaptive_economy_per_side.is_some() {
            return Err(
                "legacy shared investment policy cannot use per-side adaptive economy".into(),
            );
        }
        for side in 0..2 {
            let policy = match &self.investment_policy_per_side {
                Some(sides) => sides[side].as_ref(),
                None => self.investment_policy.as_ref(),
            };
            if let Some(policy) = policy {
                policy.validate().map_err(display)?;
                let economy = self.economy_for(side as u8)?;
                if economy.interval_ticks == 0
                    || economy.interval_ticks > 300
                    || self.max_ticks / economy.interval_ticks + 1 > 256
                {
                    return Err("invalid or oversized side-local investment clock".into());
                }
            }
        }
        Ok(())
    }
    fn investment_for(
        &self,
        side: u8,
    ) -> Result<&ach_minibar::opening::OpeningInvestmentConfig, String> {
        if self.investment_policy.is_some() && self.investment_policy_per_side.is_some() {
            return Err("global and per-side investment policy are mutually exclusive".into());
        }
        let policy = match &self.investment_policy_per_side {
            Some(sides) => sides.get(side as usize).and_then(Option::as_ref),
            None if side < 2 => self.investment_policy.as_ref(),
            None => None,
        };
        policy.ok_or_else(|| "selected side has no investment policy".into())
    }
    fn economy_for(&self, side: u8) -> Result<&IntervalView, String> {
        if self.adaptive_economy.is_some() && self.adaptive_economy_per_side.is_some() {
            return Err("global and per-side adaptive economy are mutually exclusive".into());
        }
        let economy = match &self.adaptive_economy_per_side {
            Some(sides) => sides.get(side as usize).and_then(Option::as_ref),
            None if side < 2 => self.adaptive_economy.as_ref(),
            None => None,
        };
        economy.ok_or_else(|| "selected side has no adaptive economy".into())
    }
}
#[derive(Deserialize)]
struct IntervalView {
    interval_ticks: u64,
}
#[derive(Deserialize)]
struct CatalogView {
    unit_catalog: BTreeMap<String, CostView>,
}
#[derive(Deserialize)]
struct CostView {
    metal_cost: f64,
    energy_cost: f64,
}
impl CatalogView {
    fn cost(&self, name: &str) -> Result<ResourceAmount, String> {
        let c = self
            .unit_catalog
            .get(name)
            .ok_or_else(|| format!("unknown source cost {name}"))?;
        let r = ResourceAmount {
            metal: c.metal_cost,
            energy: c.energy_cost,
        };
        if r.valid() {
            Ok(r)
        } else {
            Err("invalid catalog source cost".into())
        }
    }
}
