use super::{
    OpeningBuildStep, OpeningConfig, OpeningStepKind, ProposedFootprint, plan_compact_power,
};
use crate::{AdapterError, err};
use ach_core::ActorSnapshot;
use minibar::{CompiledMap, WorldCatalog};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdaptiveEnergyConfig {
    pub wind_contract_path: PathBuf,
}

#[derive(Deserialize)]
struct WindContract {
    schema_version: u32,
    disable_mean_below: f32,
    source_wind_cap: f32,
    average_lookup: Vec<WindAverage>,
}
#[derive(Deserialize)]
struct WindAverage {
    min: f32,
    max: f32,
    expected: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnergyOpeningDecision {
    pub wind_min: f32,
    pub wind_max: f32,
    pub wind_build_allowed: bool,
    pub expected_wind_output: f32,
    pub early_power: Vec<String>,
    pub later_power: Vec<String>,
    pub estimated_builder_travel: f32,
    pub cluster_radius: f32,
    pub reason: String,
}

/// BAR's average-wind lookup and build restriction are distinct contracts.
pub fn wind_expectation(
    path: &std::path::Path,
    min: f32,
    max: f32,
) -> Result<(bool, f32), AdapterError> {
    let c: WindContract =
        serde_json::from_slice(&std::fs::read(path).map_err(err)?).map_err(err)?;
    if c.schema_version != 1
        || c.disable_mean_below != 5.0
        || c.source_wind_cap != 25.0
        || !min.is_finite()
        || !max.is_finite()
        || min < 0.0
        || max < min
        || c.average_lookup.len() != 450
        || c.average_lookup
            .iter()
            .any(|v| !v.expected.is_finite() || v.expected < 0.0)
    {
        return Err(err("invalid source wind contract or map wind"));
    }
    let expected = c
        .average_lookup
        .iter()
        .find(|v| v.min == min && v.max == max)
        .map_or(min.max(0.75 * max), |v| v.expected)
        .min(c.source_wind_cap);
    Ok(((min + max) * 0.5 >= c.disable_mean_below, expected))
}

/// Firm solar floor, bounded wind investment, then a later power top-up.
/// 40/80 E/s are declared initial baseline targets, not a learned optimum.
pub fn energy_mix(
    allowed: bool,
    wind: f32,
    solar: f32,
) -> Result<(Vec<String>, Vec<String>), AdapterError> {
    if !wind.is_finite() || wind < 0.0 || !solar.is_finite() || solar <= 0.0 {
        return Err(err("unknown source energy output"));
    }
    let mut early = vec!["armsolar".into()];
    let mut later = vec![];
    let mut output = solar;
    let mut winds = 0;
    let mut solars = 1;
    for (target, dest) in [(40.0, &mut early), (80.0, &mut later)] {
        while output + 0.001 < target {
            if allowed && wind > 0.0 && winds < 6 {
                dest.push("armwin".into());
                winds += 1;
                output += wind;
            } else {
                dest.push("armsolar".into());
                solars += 1;
                output += solar;
            }
            if solars > 4 {
                return Err(err("source solar output cannot meet bounded opening"));
            }
        }
    }
    Ok((early, later))
}

/// Materialize the opted-in Armada baseline from public map and actual owned
/// tick-zero state. Graph aliases preserve dependencies of replaced power steps.
pub fn prepare_energy_plan(
    config: &OpeningConfig,
    side: usize,
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
) -> Result<(Vec<OpeningBuildStep>, EnergyOpeningDecision), AdapterError> {
    let policy = config
        .adaptive_energy
        .as_ref()
        .ok_or_else(|| err("missing energy policy"))?;
    let wind = wind_expectation(&policy.wind_contract_path, map.wind_min, map.wind_max)?;
    prepare_energy_plan_with_wind(config, side, snapshot, map, catalog, wind)
}

/// Shared preparation consumes the wind value bound to its input receipt.
pub(crate) fn prepare_energy_plan_with_wind(
    config: &OpeningConfig,
    side: usize,
    snapshot: &ActorSnapshot,
    map: &CompiledMap,
    catalog: &WorldCatalog,
    (allowed, wind): (bool, f32),
) -> Result<(Vec<OpeningBuildStep>, EnergyOpeningDecision), AdapterError> {
    config.validate()?;
    if side >= 2 {
        return Err(err("invalid energy opening side"));
    }
    let (_, solar) = catalog
        .get_by_name("armsolar")
        .ok_or_else(|| err("missing source solar"))?;
    let (_, wind_def) = catalog
        .get_by_name("armwin")
        .ok_or_else(|| err("missing source wind"))?;
    let solar_output = solar.strategic.energy_make + (-solar.strategic.energy_upkeep).max(0.0);
    if wind_def.strategic.wind_generator != 1.0 || solar_output <= 0.0 {
        return Err(err(
            "adaptive opening requires normalized source wind catalog",
        ));
    }
    let (early, later) = energy_mix(allowed, wind, solar_output)?;
    let old = &config.plans[side];
    let mex = old
        .first()
        .filter(|s| s.definition == "armmex")
        .ok_or_else(|| err("adaptive opening starts with mex"))?;
    let factory = old
        .iter()
        .position(|s| s.definition == "armlab")
        .ok_or_else(|| err("adaptive opening needs lab reservation"))?;
    let is_power = |s: &OpeningBuildStep| s.definition == "armsolar" || s.definition == "armwin";
    let first_early = old
        .iter()
        .take(factory)
        .position(is_power)
        .ok_or_else(|| err("missing initial power slot"))?;
    let first_later = old
        .iter()
        .enumerate()
        .skip(factory + 1)
        .find(|(_, s)| is_power(s))
        .map(|(i, _)| i)
        .ok_or_else(|| err("missing later power slot"))?;
    let builder = snapshot
        .units
        .iter()
        .find(|u| u.definition == config.starts[side].definition && u.active)
        .map(|u| u.id)
        .ok_or_else(|| err("missing actual commander snapshot"))?;
    let reserve: Vec<_> = old
        .iter()
        .filter(|s| {
            s.kind == OpeningStepKind::Build
                && s.definition != "armmex"
                && s.definition != "armllt"
                && !is_power(s)
        })
        .map(|s| ProposedFootprint {
            definition: s.definition.clone(),
            position: s.position,
            facing: s.facing,
        })
        .collect();
    let definitions = early.iter().chain(&later).cloned().collect::<Vec<_>>();
    let compact = plan_compact_power(
        map,
        catalog,
        snapshot,
        builder,
        mex.position,
        &definitions,
        &reserve,
        config.starts[1 - side].position,
    )?;
    let mut aliases: Vec<Vec<usize>> = vec![];
    let mut plans = vec![];
    let mut site_index = 0;
    let mut early_end = None;
    let mut later_end = None;
    for (index, original) in old.iter().enumerate() {
        let dependencies = original
            .after
            .clone()
            .unwrap_or_else(|| if index == 0 { vec![] } else { vec![index - 1] });
        let mut after: Vec<_> = dependencies
            .iter()
            .flat_map(|i| aliases[*i].clone())
            .collect();
        after.sort_unstable();
        after.dedup();
        if is_power(original) {
            let group = if index == first_early {
                &early
            } else if index == first_later {
                &later
            } else {
                let end = if index < factory {
                    early_end
                } else {
                    later_end
                };
                if let Some(end) = end {
                    after.push(end);
                    after.sort_unstable();
                    after.dedup();
                }
                aliases.push(after);
                continue;
            };
            for definition in group {
                let mut s = original.clone();
                let (name, position, facing) = &compact.sites[site_index];
                site_index += 1;
                if name != definition {
                    return Err(err("compact power order mismatch"));
                }
                s.definition = definition.clone();
                s.position = *position;
                s.facing = *facing;
                s.siting = None;
                s.after = Some(after);
                after = vec![plans.len()];
                plans.push(s);
            }
            if index == first_early {
                early_end = after.last().copied();
            } else {
                later_end = after.last().copied();
            }
            aliases.push(after);
        } else {
            let mut s = original.clone();
            s.after = Some(after);
            if s.definition == "armllt" {
                s.position = compact.defense_site.position;
                s.facing = compact.defense_site.facing;
                s.siting = None;
            }
            aliases.push(vec![plans.len()]);
            plans.push(s);
        }
    }
    Ok((
        plans,
        EnergyOpeningDecision {
            wind_min: map.wind_min,
            wind_max: map.wind_max,
            wind_build_allowed: allowed,
            expected_wind_output: wind,
            early_power: early,
            later_power: later,
            estimated_builder_travel: compact.estimated_travel,
            cluster_radius: compact.cluster_radius,
            reason: format!(
                "{}; travel estimate covers mex/power/LLT subsequence only, excludes interleaved factory/radar jobs and utility; expected-wind model, no gust simulation; mex then 40 E/s initial and 80 E/s later target",
                compact.reason
            ),
        },
    ))
}
