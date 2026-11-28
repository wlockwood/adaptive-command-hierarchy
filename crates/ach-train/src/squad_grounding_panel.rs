//! Locked full-duration MiniBAR qualification of Squad against two parent arms.
use super::*;
use minibar::score::{
    ResourceConservation, ResourceLedger, StrategicMetric, StrategicMetricVector,
};
use serde::Deserialize;

const PANEL_SCHEMA: &str = "ach-squad-grounding-panel-v1";
const GAIN_TOLERANCE: f32 = 1e-6;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    squad_selection_interval: u64,
    platoon_actor: PathBuf,
    platoon_actor_sha256: String,
    exposure_ledger_sha256: String,
    cases: Vec<CasePin>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct CasePin {
    mission: MissionKind,
    scenario: PathBuf,
    scenario_sha256: String,
    map: PathBuf,
    map_sha256: String,
    map_geometry_sha256: String,
    catalog: PathBuf,
    catalog_sha256: String,
    seeds: [u64; 2],
}

#[derive(Serialize)]
pub struct NativeGroundingReport {
    schema: &'static str,
    pub panel_sha256: String,
    pinned_exposure_ledger_sha256: String,
    squad_selection_interval: u64,
    pub passed: bool,
    scripted: PairSummary,
    frozen: PairSummary,
    interaction: f32,
    cases: Vec<Trial>,
}

#[derive(Serialize)]
struct Trial {
    mission: MissionKind,
    seed: u64,
    pins: CasePin,
    scripted: Pair,
    frozen: Pair,
}

#[derive(Serialize)]
struct Pair {
    identity: Arm,
    learned: Arm,
}

#[derive(Serialize)]
struct Arm {
    score: SquadScore,
    evidence: GroundingEvidence,
    casualty_metal: f64,
    casualty_energy: f64,
    resource_conservation: [ResourceConservation; 2],
}

#[derive(Serialize)]
struct PairSummary {
    identity_mean_reward: f32,
    learned_mean_reward: f32,
    mean_gain: f32,
    casualty_count_delta: i64,
    casualty_metal_delta: f64,
    mission_regressions: usize,
    invariant_regressions: usize,
    resource_violations: usize,
    by_mission: [MissionCoverage; 4],
}

#[derive(Serialize)]
struct MissionCoverage {
    mission: MissionKind,
    cases: usize,
    identity_free_choices: usize,
    learned_free_choices: usize,
}

fn is_hash(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_manifest(manifest: &Manifest) -> Result<(), String> {
    if manifest.schema != PANEL_SCHEMA || !matches!(manifest.squad_selection_interval, 15 | 30) {
        return Err("unsupported Squad grounding panel schema or cadence".into());
    }
    if !is_hash(&manifest.platoon_actor_sha256) || !is_hash(&manifest.exposure_ledger_sha256) {
        return Err("missing Squad panel parent or exposure provenance hash".into());
    }
    let mut scenarios = BTreeSet::new();
    let mut maps = BTreeSet::new();
    let mut geometry = BTreeSet::new();
    let mut seeds = BTreeSet::new();
    for row in &manifest.cases {
        if !PRIOR_MISSIONS.contains(&row.mission)
            || ![
                &row.scenario_sha256,
                &row.map_sha256,
                &row.map_geometry_sha256,
                &row.catalog_sha256,
            ]
            .into_iter()
            .all(|pin| is_hash(pin))
            || !scenarios.insert(&row.scenario_sha256)
            || !maps.insert(&row.map_sha256)
            || !geometry.insert(&row.map_geometry_sha256)
            || !row.seeds.into_iter().all(|seed| seeds.insert(seed))
        {
            return Err(format!(
                "invalid or repeated Squad panel input for {}",
                row.scenario.display()
            ));
        }
    }
    if PRIOR_MISSIONS
        .iter()
        .any(|mission| !manifest.cases.iter().any(|row| row.mission == *mission))
    {
        return Err("Squad grounding panel requires Raid, Defend, Hold and Delay".into());
    }
    Ok(())
}

fn canonical_path(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|error| format!("resolve {}: {error}", path.display()))
}

fn sealed_path(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let resolved = canonical_path(&root.join(path))?;
    if path.is_absolute() || !resolved.starts_with(root) || !resolved.is_file() {
        return Err(format!(
            "Squad input escaped the sealed panel: {}",
            path.display()
        ));
    }
    Ok(resolved)
}

fn load_case(root: &Path, pin: &CasePin, interval: u64) -> Result<MicroCase, String> {
    let source = sealed_path(root, &pin.scenario)?;
    let bytes = std::fs::read(&source).map_err(display_err)?;
    if sha256(&bytes) != pin.scenario_sha256 {
        return Err(format!(
            "Squad scenario hash mismatch at {}",
            source.display()
        ));
    }
    let mut config = parse_scenario(&source, &bytes)?;
    let map = sealed_path(root, &pin.map)?;
    let catalog = sealed_path(root, &pin.catalog)?;
    if config
        .map_path
        .as_deref()
        .map(canonical_path)
        .transpose()?
        .as_ref()
        != Some(&map)
        || config
            .catalog_path
            .as_deref()
            .map(canonical_path)
            .transpose()?
            .as_ref()
            != Some(&catalog)
        || config.seed != pin.seeds[0]
        || config.bots[0].mission != pin.mission
        || config.max_ticks <= MICRO_TICKS
        || config.teams.iter().any(Option::is_some)
    {
        return Err(format!(
            "Squad scenario differs from the declared panel fixture: {}",
            source.display()
        ));
    }
    config.map_path = Some(map);
    config.catalog_path = Some(catalog);
    config.bots[0].cadences.squad = interval;
    let prepared =
        PreparedEpisode::new_with_input_hashes(&config, &pin.map_sha256, &pin.catalog_sha256)
            .map_err(|error| format!("prepare {}: {error}", source.display()))?;
    prepared
        .validate_initial_targets(&config)
        .map_err(|error| format!("initial targets for {}: {error}", source.display()))?;
    Ok(MicroCase {
        source,
        homogeneous: false,
        config,
        prepared,
        seeds: Some(pin.seeds),
    })
}

struct PreparedPanel {
    manifest: Manifest,
    cases: Vec<MicroCase>,
    sha256: String,
}

fn prepare_panel(
    manifest_path: &Path,
    platoon_path: &Path,
    platoon_sha256: &str,
    platoon: &DensePolicy,
) -> Result<PreparedPanel, String> {
    validate_frozen_platoon(platoon)?;
    let manifest_path = canonical_path(manifest_path)?;
    let root = manifest_path
        .parent()
        .ok_or("Squad panel requires an enclosing directory")?;
    let bytes = std::fs::read(&manifest_path).map_err(display_err)?;
    let manifest: Manifest = serde_json::from_slice(&bytes).map_err(display_err)?;
    validate_manifest(&manifest)?;
    if manifest.platoon_actor_sha256 != platoon_sha256
        || canonical_path(&root.join(&manifest.platoon_actor))? != canonical_path(platoon_path)?
    {
        return Err("Squad qualification requires the manifest's frozen Platoon checkpoint".into());
    }
    let cases = manifest
        .cases
        .iter()
        .map(|pin| load_case(root, pin, manifest.squad_selection_interval))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PreparedPanel {
        manifest,
        cases,
        sha256: sha256(&bytes),
    })
}

pub fn preflight_native_panel(
    manifest_path: &Path,
    platoon_path: &Path,
    platoon_sha256: &str,
    platoon: &DensePolicy,
) -> Result<usize, String> {
    let panel = prepare_panel(manifest_path, platoon_path, platoon_sha256, platoon)?;
    Ok(panel
        .manifest
        .cases
        .iter()
        .map(|case| case.seeds.len())
        .sum())
}

pub fn ground_native_panel(
    manifest_path: &Path,
    platoon_path: &Path,
    platoon_sha256: &str,
    platoon: &DensePolicy,
    squad: &DensePolicy,
) -> Result<NativeGroundingReport, String> {
    validate_model(squad).map_err(display_err)?;
    let PreparedPanel {
        manifest,
        cases,
        sha256,
    } = prepare_panel(manifest_path, platoon_path, platoon_sha256, platoon)?;
    let identity = identity_model().map_err(display_err)?;
    let matched: Vec<_> = cases
        .iter()
        .zip(&manifest.cases)
        .flat_map(|(case, pin)| pin.seeds.map(|seed| (case, pin, seed)))
        .collect();
    let trials: Vec<_> = matched
        .par_iter()
        .map(|&(case, pin, seed)| {
            let run_pair = |parent| -> Result<Pair, String> {
                Ok(Pair {
                    identity: run_arm(case, seed, parent, &identity)?,
                    learned: run_arm(case, seed, parent, squad)?,
                })
            };
            Ok(Trial {
                mission: pin.mission,
                seed,
                pins: pin.clone(),
                scripted: run_pair(None)?,
                frozen: run_pair(Some(platoon))?,
            })
        })
        .collect::<Result<_, String>>()?;
    let scripted = summarize_pairs(&trials, |trial| &trial.scripted);
    let frozen = summarize_pairs(&trials, |trial| &trial.frozen);
    let interaction = frozen.mean_gain - scripted.mean_gain;
    Ok(NativeGroundingReport {
        schema: "ach-squad-native-grounding-v1",
        panel_sha256: sha256,
        pinned_exposure_ledger_sha256: manifest.exposure_ledger_sha256,
        squad_selection_interval: manifest.squad_selection_interval,
        passed: pair_passed(&scripted) && pair_passed(&frozen) && interaction >= -GAIN_TOLERANCE,
        scripted,
        frozen,
        interaction,
        cases: trials,
    })
}

fn run_arm(
    case: &MicroCase,
    seed: u64,
    parent: Option<&DensePolicy>,
    actor: &DensePolicy,
) -> Result<Arm, String> {
    let mut config = squad_trial_config(case, seed, SelectorPolicy::Tactical, Some(actor), None);
    let bot = &mut config.bots[0];
    bot.combat_execution = CombatExecution::Coordinated;
    bot.platoon_policy = if parent.is_some() {
        PlatoonPolicy::Learned
    } else {
        PlatoonPolicy::Coordinated
    };
    bot.initial_squad_size = 2;
    bot.platoon_model = parent.cloned();
    bot.policy_sampling = None;
    bot.policy_teacher_rollout = false;
    bot.policy_trace = true;
    let result = case
        .prepared
        .run_squad_policy_episode(&config)
        .map_err(display_err)?;
    let mut score = score(&result, &config)?;
    let evidence = grounding_evidence(&result);
    if score.delegated_accepted_modes.is_none() {
        let mut accepted = [0; MODES.len()];
        for trace in &result.traces[0] {
            if trace.decision.as_ref().is_some_and(is_free_choice) {
                accepted[action_index(trace.accepted)] += 1;
            }
        }
        score.delegated_accepted_modes = Some(accepted);
        score.delegated_free_choices = Some(evidence.free_squad_decisions);
        score.native_final_state_hash = Some(result.final_state_hash);
    }
    let casualties = result.summary.outcomes[0]
        .combat_value
        .ok_or("native combat resource losses missing")?
        .lost;
    let resources = result
        .summary
        .outcomes
        .iter()
        .map(|outcome| resource_conservation(&config, outcome))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Arm {
        score,
        evidence,
        casualty_metal: casualties.metal,
        casualty_energy: casualties.energy,
        resource_conservation: resources
            .try_into()
            .map_err(|_| "native grounding requires two resource ledgers")?,
    })
}

fn resource_conservation(
    config: &EpisodeConfig,
    outcome: &ach_minibar::SideOutcome,
) -> Result<ResourceConservation, String> {
    let economy = outcome
        .economy
        .as_ref()
        .ok_or("native economy totals missing")?;
    let capacity = config.base_storage.unwrap_or_else(|| {
        let native = minibar::WorldConfig::default().base_storage;
        ach_core::ResourceAmount::new(native.metal, native.energy)
    });
    let ledger = ResourceLedger {
        starting_metal: config.starting_resources.metal.min(capacity.metal),
        starting_energy: config.starting_resources.energy.min(capacity.energy),
        ending_metal: economy.metal_stored,
        ending_energy: economy.energy_stored,
    };
    let mut metrics = StrategicMetricVector::default();
    for (metric, value) in [
        (StrategicMetric::MetalGenerated, economy.metal_generated),
        (StrategicMetric::EnergyGenerated, economy.energy_generated),
        (StrategicMetric::MetalSpent, economy.metal_spent),
        (StrategicMetric::EnergySpent, economy.energy_spent),
        (StrategicMetric::MetalOverflow, economy.metal_overflow),
        (StrategicMetric::EnergyOverflow, economy.energy_overflow),
    ] {
        metrics.set(metric, value);
    }
    Ok(ledger.conservation(&metrics, 1e-6))
}

fn summarize_pairs(trials: &[Trial], pair: impl Fn(&Trial) -> &Pair) -> PairSummary {
    let identity_mean_reward = mean(trials.iter().map(|trial| pair(trial).identity.score.reward));
    let learned_mean_reward = mean(trials.iter().map(|trial| pair(trial).learned.score.reward));
    let pairs: Vec<_> = trials.iter().map(pair).collect();
    let by_mission = PRIOR_MISSIONS.map(|mission| {
        let arms: Vec<_> = pairs
            .iter()
            .filter(|p| p.identity.score.mission == mission)
            .collect();
        MissionCoverage {
            mission,
            cases: arms.len(),
            identity_free_choices: arms
                .iter()
                .map(|p| p.identity.evidence.free_squad_decisions)
                .sum(),
            learned_free_choices: arms
                .iter()
                .map(|p| p.learned.evidence.free_squad_decisions)
                .sum(),
        }
    });
    PairSummary {
        identity_mean_reward,
        learned_mean_reward,
        mean_gain: learned_mean_reward - identity_mean_reward,
        casualty_count_delta: pairs
            .iter()
            .map(|p| p.learned.score.losses as i64 - p.identity.score.losses as i64)
            .sum(),
        casualty_metal_delta: pairs
            .iter()
            .map(|p| p.learned.casualty_metal - p.identity.casualty_metal)
            .sum(),
        mission_regressions: pairs
            .iter()
            .filter(|p| !retains_outcome(&p.identity.score, &p.learned.score))
            .count(),
        invariant_regressions: pairs
            .iter()
            .flat_map(|p| [&p.identity, &p.learned])
            .filter(|arm| {
                arm.evidence.dwell_violations > 0
                    || arm.evidence.persistence_violations > 0
                    || arm.score.rejected_actions > 0
            })
            .count(),
        resource_violations: pairs
            .iter()
            .flat_map(|p| [&p.identity, &p.learned])
            .filter(|arm| {
                arm.resource_conservation
                    .iter()
                    .any(|ledger| !ledger.closes)
            })
            .count(),
        by_mission,
    }
}

fn pair_passed(pair: &PairSummary) -> bool {
    pair.mean_gain > GAIN_TOLERANCE
        && pair.casualty_count_delta <= 0
        && pair.casualty_metal_delta <= 1e-6
        && pair.mission_regressions == 0
        && pair.invariant_regressions == 0
        && pair.resource_violations == 0
        && pair
            .by_mission
            .iter()
            .all(|coverage| coverage.identity_free_choices > 0 && coverage.learned_free_choices > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_all_missions_and_distinct_maps_geometry_and_seeds() {
        let mut manifest = Manifest {
            schema: PANEL_SCHEMA.into(),
            squad_selection_interval: 15,
            platoon_actor: "actor.json".into(),
            platoon_actor_sha256: sha256(b"parent"),
            exposure_ledger_sha256: sha256(b"ledger"),
            cases: PRIOR_MISSIONS
                .into_iter()
                .enumerate()
                .map(|(index, mission)| CasePin {
                    mission,
                    scenario: format!("{index}.json").into(),
                    scenario_sha256: sha256(&[index as u8]),
                    map: "map.json".into(),
                    map_sha256: sha256(&[index as u8, 1]),
                    map_geometry_sha256: sha256(&[index as u8, 2]),
                    catalog: "catalog.json".into(),
                    catalog_sha256: sha256(b"catalog"),
                    seeds: [2 * index as u64, 2 * index as u64 + 1],
                })
                .collect(),
        };
        validate_manifest(&manifest).unwrap();
        let saved = manifest.cases[3].clone();
        manifest.cases[3].seeds[0] = manifest.cases[0].seeds[0];
        assert!(validate_manifest(&manifest).is_err());
        manifest.cases[3] = saved.clone();
        manifest.cases[3].map_geometry_sha256 = manifest.cases[0].map_geometry_sha256.clone();
        assert!(validate_manifest(&manifest).is_err());
        manifest.cases[3] = saved;
        manifest.cases.pop();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn qualification_requires_a_gain_and_both_arms_to_have_mission_coverage() {
        let mut pair = PairSummary {
            identity_mean_reward: 0.5,
            learned_mean_reward: 0.6,
            mean_gain: 0.1,
            casualty_count_delta: 0,
            casualty_metal_delta: 0.0,
            mission_regressions: 0,
            invariant_regressions: 0,
            resource_violations: 0,
            by_mission: PRIOR_MISSIONS.map(|mission| MissionCoverage {
                mission,
                cases: 2,
                identity_free_choices: 10,
                learned_free_choices: 10,
            }),
        };
        assert!(pair_passed(&pair));
        pair.by_mission[3].learned_free_choices = 0;
        assert!(!pair_passed(&pair));
        pair.by_mission[3].learned_free_choices = 5;
        pair.mean_gain = 0.0;
        assert!(!pair_passed(&pair));
        pair.mean_gain = 0.1;
        pair.casualty_metal_delta = 10.0;
        assert!(!pair_passed(&pair));
    }

    #[test]
    fn prepared_qualification_inputs_require_both_consumed_hashes() {
        let scenario = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(HOLD_DELAY_DEVELOPMENT);
        let config = load_scenario(&scenario).unwrap();
        let hash = |path: &Option<PathBuf>| sha256(&std::fs::read(path.as_ref().unwrap()).unwrap());
        let map = hash(&config.map_path);
        let catalog = hash(&config.catalog_path);
        PreparedEpisode::new_with_input_hashes(&config, &map, &catalog).unwrap();
        let wrong = sha256(b"different input");
        for (map, catalog, kind) in [(&wrong, &catalog, "map"), (&map, &wrong, "catalog")] {
            let Err(error) = PreparedEpisode::new_with_input_hashes(&config, map, catalog) else {
                panic!("wrong {kind} hash was accepted");
            };
            assert!(error.to_string().contains(&format!("pinned {kind} hash")));
        }
    }
}
