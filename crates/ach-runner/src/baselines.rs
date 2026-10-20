//! Matched development evaluation of selectors; no optimization or per-game exports.
use ach_core::{FormationMode, MissionKey, MissionKind, SquadId};
use ach_minibar::{EpisodeConfig, EpisodeResult, EpisodeSummary, SideOutcome};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};

type Error = Box<dyn std::error::Error>;
pub(crate) const SELECTORS: [&str; 7] = [
    "heuristic",
    "tactical",
    "charge",
    "hold",
    "orbit",
    "encircle",
    "kite",
];
const FIXED_MODES: [&str; 5] = ["charge", "hold", "orbit", "encircle", "kite"];

pub(crate) fn set_selector(
    config: &mut EpisodeConfig,
    side: usize,
    selector: &str,
) -> Result<(), Error> {
    if side > 1 || !SELECTORS.contains(&selector) {
        return Err("invalid selector or learner side; use heuristic|tactical|charge|hold|orbit|encircle|kite and side 0|1".into());
    }
    let mut bot = serde_json::to_value(&config.bots[side])?;
    bot["selector"] = serde_json::json!(selector);
    config.bots[side] = serde_json::from_value(bot)?;
    Ok(())
}

pub(crate) fn load_scenario(path: &Path) -> Result<EpisodeConfig, Error> {
    let mut config: EpisodeConfig =
        serde_json::from_slice(&fs::read(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
    for input in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        if input.is_relative() {
            *input = path.parent().unwrap_or(Path::new(".")).join(&*input);
        }
        *input = input
            .canonicalize()
            .map_err(|e| format!("scenario source {}: {e}", input.display()))?;
    }
    Ok(config)
}

#[derive(Default, PartialEq, Serialize)]
struct FormationStats {
    requested: BTreeMap<String, u64>,
    accepted: BTreeMap<String, u64>,
    reported_executing: BTreeMap<String, u64>,
    named_mode_request_share: Option<f64>,
    mode_switches: u64,
    squad_reports: u64,
}

fn formation_stats(
    run: &EpisodeResult,
    side: usize,
    selector: &str,
) -> Result<FormationStats, Error> {
    let mut stats = FormationStats::default();
    let mut last: BTreeMap<SquadId, (MissionKey, FormationMode)> = BTreeMap::new();
    for record in run
        .decisions
        .iter()
        .filter(|record| record.side as usize == side)
    {
        for report in &record.squads {
            for (mode, counts) in [
                (report.requested, &mut stats.requested),
                (report.accepted, &mut stats.accepted),
                (report.executing, &mut stats.reported_executing),
            ] {
                let name = serde_json::to_value(mode)?
                    .as_str()
                    .ok_or("formation name missing")?
                    .to_owned();
                *counts.entry(name).or_default() += 1;
            }
            if let Some((key, mode)) =
                last.insert(report.squad, (report.assignment, report.executing))
                && key == report.assignment
                && mode != report.executing
            {
                stats.mode_switches += 1;
            }
            stats.squad_reports += 1;
        }
    }
    stats.named_mode_request_share = (FIXED_MODES.contains(&selector) && stats.squad_reports > 0)
        .then(|| {
            stats.requested.get(selector).copied().unwrap_or(0) as f64 / stats.squad_reports as f64
        });
    Ok(stats)
}

fn requested_goal_met(original: MissionKind, outcome: &SideOutcome) -> bool {
    // Completing a replacement withdrawal is not success at the original HOLD.
    outcome.mission == original && outcome.success
}

#[derive(Serialize)]
struct Row {
    case_id: usize,
    scenario: String,
    seed: u64,
    selector: String,
    base_configuration_fingerprint: String,
    effective_configuration_fingerprint: String,
    opponent_fingerprint: String,
    original_mission: MissionKind,
    requested_mission_success: bool,
    final_mission_changed: bool,
    formations: FormationStats,
    episode_ms: f64,
    summary: EpisodeSummary,
}

#[derive(Serialize)]
struct Aggregate {
    selector: String,
    episodes: usize,
    requested_mission_successes: usize,
    final_mission_successes: usize,
    mission_changes: usize,
    learner_combat_losses: usize,
    engine_actions: usize,
    engine_rejections: usize,
    named_mode_request_share: Option<f64>,
}

#[derive(Serialize)]
struct Paired {
    selector: String,
    requested_mission_gain_cases: Vec<usize>,
    requested_mission_regression_cases: Vec<usize>,
    final_mission_gain_cases: Vec<usize>,
    final_mission_regression_cases: Vec<usize>,
    mission_changed_cases: Vec<usize>,
    learner_losses_delta: i64,
    engine_actions_delta: i64,
}

fn paired_regressions(
    candidate: &[(usize, bool, bool)],
    reference: &[(usize, bool, bool)],
) -> (Vec<usize>, Vec<usize>) {
    let mut requested = Vec::new();
    let mut final_goal = Vec::new();
    for &(case_id, requested_success, final_success) in candidate {
        let Some((_, reference_requested, reference_final)) =
            reference.iter().find(|(id, _, _)| *id == case_id)
        else {
            continue;
        };
        if !requested_success && *reference_requested {
            requested.push(case_id);
        }
        if !final_success && *reference_final {
            final_goal.push(case_id);
        }
    }
    (requested, final_goal)
}

// Seed metadata and timings are not behavioral measurements. Compare only the
// outcomes, counts and formation reports actually exposed by this evaluator.
fn same_reported_behavior(a: &Row, b: &Row) -> bool {
    let mut summary = a.summary.clone();
    summary.seed = b.summary.seed;
    summary == b.summary
        && a.formations == b.formations
        && a.requested_mission_success == b.requested_mission_success
        && a.final_mission_changed == b.final_mission_changed
}

pub(crate) fn compare(
    directory: &Path,
    seeds: &[u64],
    side: usize,
    output: &Path,
) -> Result<(), Error> {
    if side > 1 {
        return Err("learner side must be 0 or 1".into());
    }
    if output.exists() {
        return Err(format!(
            "output already exists: {}; choose a new --out",
            output.display()
        )
        .into());
    }
    let mut paths = fs::read_dir(directory)
        .map_err(|e| {
            format!(
                "cannot read scenario directory {}: {e}",
                directory.display()
            )
        })?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.retain(|path| {
        path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    });
    paths.sort();
    if paths.is_empty() {
        return Err("scenario directory contains no JSON scenarios".into());
    }
    let mut scenarios = Vec::new();
    for path in paths {
        let config = load_scenario(&path)?;
        // Preflight external sources, named assets and native map/catalog validation.
        ach_minibar::build_world(&config).map_err(|e| format!("{}: {e}", path.display()))?;
        let content_fingerprint =
            |path: &Option<std::path::PathBuf>| -> Result<Option<String>, Error> {
                path.as_ref()
                    .map(|path| {
                        fs::read(path)
                            .map(|bytes| crate::artifacts::fingerprint(&bytes))
                            .map_err(Into::into)
                    })
                    .transpose()
            };
        let external_sources = serde_json::json!({
            "map_fingerprint":content_fingerprint(&config.map_path)?,
            "catalog_fingerprint":content_fingerprint(&config.catalog_path)?,
            "fingerprint_algorithm":"fnv1a64"
        });
        scenarios.push((path, config, external_sources));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let minibar = root.parent().ok_or("missing BAR parent")?.join("minibar");
    let executor_versions: Vec<_> = scenarios
        .iter()
        .map(|(_, config, _)| crate::artifacts::execution_identity(config).1)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let provenance = serde_json::json!({
        "build": crate::artifacts::build_identity(),
        "current_worktree": {"ach":crate::artifacts::identity(&root)?,"minibar":crate::artifacts::identity(&minibar)?},
        "executable":crate::artifacts::executable_identity()?,
        "executor_version":if executor_versions.len() == 1 {executor_versions[0]} else {"mixed-explicit-executors"},
        "executor_versions":executor_versions,
        "configuration_fingerprint_algorithm":"fnv1a64"
    });
    let total = scenarios.len() * seeds.len() * SELECTORS.len();
    let mut rows = Vec::with_capacity(total);
    let mut cases = Vec::new();
    let clock = Instant::now();
    for (path, source, external_sources) in &scenarios {
        for &seed in seeds {
            let case_id = cases.len();
            let mut base = source.clone();
            base.seed = seed;
            let base_fingerprint = crate::artifacts::fingerprint(&serde_json::to_vec(&base)?);
            let opponent_fingerprint =
                crate::artifacts::fingerprint(&serde_json::to_vec(&base.bots[1 - side])?);
            cases.push(serde_json::json!({"case_id":case_id,"source":path,"configuration":base,"base_configuration_fingerprint":base_fingerprint,"external_sources":external_sources}));
            for selector in SELECTORS {
                let mut config = base.clone();
                set_selector(&mut config, side, selector)?;
                let start = Instant::now();
                let run = ach_minibar::run_episode(&config).map_err(|e| {
                    format!("{} seed {seed} selector {selector}: {e}", path.display())
                })?;
                let episode_ms = start.elapsed().as_secs_f64() * 1000.0;
                let outcome = &run.summary.outcomes[side];
                let original = base.bots[side].mission;
                rows.push(Row {
                    case_id,
                    scenario: base.name.clone(),
                    seed,
                    selector: selector.into(),
                    base_configuration_fingerprint: base_fingerprint.clone(),
                    effective_configuration_fingerprint: crate::artifacts::fingerprint(
                        &serde_json::to_vec(&config)?,
                    ),
                    opponent_fingerprint: opponent_fingerprint.clone(),
                    original_mission: original,
                    requested_mission_success: requested_goal_met(original, outcome),
                    final_mission_changed: outcome.mission != original,
                    formations: formation_stats(&run, side, selector)?,
                    episode_ms,
                    summary: run.summary,
                });
                if rows.len().is_multiple_of((total / 20).max(1)) || rows.len() == total {
                    eprintln!(
                        "[{}/{}] {} seed {} {} · {:.0} episodes/s",
                        rows.len(),
                        total,
                        base.name,
                        seed,
                        selector,
                        rows.len() as f64 / clock.elapsed().as_secs_f64().max(f64::EPSILON)
                    );
                }
            }
        }
    }
    let elapsed = clock.elapsed().as_secs_f64();
    let aggregates: Vec<_> = SELECTORS
        .iter()
        .map(|&selector| {
            let selected: Vec<_> = rows.iter().filter(|row| row.selector == selector).collect();
            Aggregate {
                selector: selector.into(),
                episodes: selected.len(),
                requested_mission_successes: selected
                    .iter()
                    .filter(|row| row.requested_mission_success)
                    .count(),
                final_mission_successes: selected
                    .iter()
                    .filter(|row| row.summary.outcomes[side].success)
                    .count(),
                mission_changes: selected
                    .iter()
                    .filter(|row| row.final_mission_changed)
                    .count(),
                learner_combat_losses: selected
                    .iter()
                    .map(|row| row.summary.outcomes[side].losses)
                    .sum(),
                engine_actions: selected.iter().map(|row| row.summary.issued_actions).sum(),
                engine_rejections: selected.iter().map(|row| row.summary.rejected).sum(),
                named_mode_request_share: {
                    let total: u64 = selected
                        .iter()
                        .map(|row| row.formations.squad_reports)
                        .sum();
                    (FIXED_MODES.contains(&selector) && total > 0).then(|| {
                        selected
                            .iter()
                            .map(|row| row.formations.requested.get(selector).copied().unwrap_or(0))
                            .sum::<u64>() as f64
                            / total as f64
                    })
                },
            }
        })
        .collect();
    let paired: Vec<_> = SELECTORS
        .iter()
        .skip(1)
        .map(|&selector| {
            let candidate_outcomes: Vec<_> = rows
                .iter()
                .filter(|row| row.selector == selector)
                .map(|row| {
                    (
                        row.case_id,
                        row.requested_mission_success,
                        row.summary.outcomes[side].success,
                    )
                })
                .collect();
            let reference_outcomes: Vec<_> = rows
                .iter()
                .filter(|row| row.selector == "heuristic")
                .map(|row| {
                    (
                        row.case_id,
                        row.requested_mission_success,
                        row.summary.outcomes[side].success,
                    )
                })
                .collect();
            let (requested_regressions, final_regressions) =
                paired_regressions(&candidate_outcomes, &reference_outcomes);
            let mut pair = Paired {
                selector: selector.into(),
                requested_mission_gain_cases: vec![],
                requested_mission_regression_cases: requested_regressions,
                final_mission_gain_cases: vec![],
                final_mission_regression_cases: final_regressions,
                mission_changed_cases: vec![],
                learner_losses_delta: 0,
                engine_actions_delta: 0,
            };
            for row in rows.iter().filter(|row| row.selector == selector) {
                let heuristic = rows
                    .iter()
                    .find(|other| other.case_id == row.case_id && other.selector == "heuristic")
                    .expect("matched heuristic");
                if row.requested_mission_success && !heuristic.requested_mission_success {
                    pair.requested_mission_gain_cases.push(row.case_id);
                }
                let final_success = row.summary.outcomes[side].success;
                let reference_success = heuristic.summary.outcomes[side].success;
                if final_success && !reference_success {
                    pair.final_mission_gain_cases.push(row.case_id);
                }
                if row.final_mission_changed || heuristic.final_mission_changed {
                    pair.mission_changed_cases.push(row.case_id);
                }
                pair.learner_losses_delta += row.summary.outcomes[side].losses as i64
                    - heuristic.summary.outcomes[side].losses as i64;
                pair.engine_actions_delta +=
                    row.summary.issued_actions as i64 - heuristic.summary.issued_actions as i64;
            }
            pair
        })
        .collect();
    let hindsight: Vec<_> = (0..cases.len())
        .map(|case_id| {
            let successful: Vec<_> = rows
                .iter()
                .filter(|row| {
                    row.case_id == case_id
                        && FIXED_MODES.contains(&row.selector.as_str())
                        && row.requested_mission_success
                })
                .map(|row| &row.selector)
                .collect();
            let final_successful: Vec<_> = rows.iter().filter(|row| row.case_id == case_id && FIXED_MODES.contains(&row.selector.as_str()) && row.summary.outcomes[side].success).map(|row| &row.selector).collect();
            let revised: Vec<_> = rows.iter().filter(|row| row.case_id == case_id && row.final_mission_changed).map(|row| &row.selector).collect();
            serde_json::json!({"case_id":case_id,"requested_mission_successful_fixed_modes":successful,"final_mission_successful_fixed_modes":final_successful,"mission_changed_selectors":revised})
        })
        .collect();
    let mut multi_seed_groups = 0;
    let mut identical_groups = 0;
    let mut distinct_metric_variants = 0;
    for scenario_index in 0..scenarios.len() {
        for selector in SELECTORS {
            let group: Vec<_> = rows
                .iter()
                .filter(|row| {
                    row.case_id / seeds.len() == scenario_index && row.selector == selector
                })
                .collect();
            let mut variants: Vec<&Row> = Vec::new();
            for row in &group {
                if !variants
                    .iter()
                    .any(|other| same_reported_behavior(row, other))
                {
                    variants.push(row);
                }
            }
            distinct_metric_variants += variants.len();
            if group.len() > 1 {
                multi_seed_groups += 1;
                if variants.len() == 1 {
                    identical_groups += 1;
                }
            }
        }
    }
    let seed_sensitivity = serde_json::json!({
        "scenario_files":scenarios.len(),"seed_count":seeds.len(),
        "scenario_selector_groups":scenarios.len()*SELECTORS.len(),
        "groups_with_multiple_seeds":multi_seed_groups,
        "groups_with_identical_reported_metrics":identical_groups,
        "distinct_reported_metric_variants":distinct_metric_variants,
        "seed_variation_observed":if multi_seed_groups == 0 { None } else { Some(identical_groups < multi_seed_groups) },
        "interpretation":"Compares recorded outcome/count/formation metrics, not complete trajectories. Additional seeds alone do not establish independent replicates or generalization."
    });
    let report = serde_json::json!({
        "schema_version":1,"kind":"formation-baseline-comparison","learner_side":side,"seeds":seeds,
        "reference_selector":"heuristic","candidate_selectors":["tactical"],"fixed_mode_selectors":FIXED_MODES,
        "provenance":provenance,"cases":cases,"results":rows,"selectors":aggregates,"paired_comparisons":paired,
        "hindsight_diagnostic":{"criterion":"requested and final mission success shown separately; not a deployable selector or an optimal-switching upper bound","cases":hindsight},
        "seed_sensitivity":seed_sensitivity,
        "timing":{"evaluation_seconds":elapsed,"episodes_per_second":total as f64/elapsed.max(f64::EPSILON),"native_ticks":rows.iter().map(|row|row.summary.ticks).sum::<u64>()},
        "known_limits":["Synthetic development fixtures, not sealed tests or BAR validation","Legacy heuristic is the pairing reference; tactical is an unpromoted rule-based candidate, not learned or presumed superior","Fixed modes retain lifecycle, dwell and authority rules; mode request share is a label count, not causal control time","Reported executing mode is the existing accepted-mode report, not measured physical execution","Requested-mission success conservatively requires the final mission kind to remain the requested kind; final-mission pairings expose revised-goal regressions separately","Check seed_sensitivity: repeated seeds can produce identical metrics and must not be counted as independent evidence","Sequential formation comparisons retain internal traces; ach-train separately uses compact parallel native episodes"]
    });
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(output)?;
    let mut writer = BufWriter::new(fs::File::create(output.join("baseline-report.json"))?);
    serde_json::to_writer_pretty(&mut writer, &report)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    for aggregate in aggregates {
        println!(
            "{}: requested mission {}/{}, final mission {}, changes {}, combat losses {}",
            aggregate.selector,
            aggregate.requested_mission_successes,
            aggregate.episodes,
            aggregate.final_mission_successes,
            aggregate.mission_changes,
            aggregate.learner_combat_losses
        );
    }
    if multi_seed_groups > 0 {
        println!(
            "Seed check: {identical_groups}/{multi_seed_groups} scenario-selector groups have identical reported metrics across seeds ({} scenario files); repeated seeds are not independent evidence.",
            scenarios.len()
        );
    } else {
        println!("Seed check: one seed; no cross-seed comparison.");
    }
    println!(
        "Compared {total} episodes in {elapsed:.3}s; report: {}",
        output.join("baseline-report.json").display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::paired_regressions;

    #[test]
    fn paired_regressions_keep_requested_and_final_goal_failures_distinct() {
        let candidate = [
            (0, false, false), // candidate loses the replacement that reference completed
            (1, false, false), // regressed on both the requested and final goals
            (2, true, true),
            (3, false, false), // no regression where the reference also failed
            (4, false, true),  // completed a replacement but missed a requested-goal win
        ];
        let reference = [
            (0, false, true),
            (1, true, true),
            (2, true, false),
            (3, false, false),
            (4, true, true),
        ];

        assert_eq!(
            paired_regressions(&candidate, &reference),
            (vec![1, 4], vec![0, 1])
        );
    }
}
