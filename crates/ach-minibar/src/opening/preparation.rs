//! Static preparation of the initial program. This module never creates a World.
use super::{EnergyOpeningDecision, OpeningBuildStep, OpeningConfig, OpeningStepKind};
use crate::{AdapterError, err};
use ach_core::{ActorSnapshot, OwnUnit, Point2, ResourceAmount, Tick, UnitId};
use minibar::{CompiledMap, WorldCatalog, learn::content_hash::sha256};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path, sync::Arc};

#[derive(Clone, Debug, Serialize)]
pub struct OpeningInputReceipts {
    pub config_sha256: String,
    pub map_sha256: String,
    pub catalog_sha256: String,
    pub wind_contract_sha256: Option<String>,
}
impl OpeningInputReceipts {
    /// Bind the CLI's retained copies to preparation; refuse a copy/prepare
    /// race before any native World is constructed.
    pub fn verify_copies(&self, directory: &Path) -> Result<(), AdapterError> {
        let mut expected = vec![
            ("catalog.json", &self.catalog_sha256),
            ("map.json", &self.map_sha256),
        ];
        if let Some(wind) = &self.wind_contract_sha256 {
            expected.push(("wind-contract.json", wind));
        }
        for (name, hash) in expected {
            if sha256(&std::fs::read(directory.join(name)).map_err(err)?) != *hash {
                return Err(err(format!(
                    "frozen {name} differs from prepared input; registered call remains consumed"
                )));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct OpeningPreparationStage {
    pub stage: &'static str,
    pub before_jobs: usize,
    pub after_jobs: usize,
    pub before_sha256: String,
    pub after_sha256: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct PreparedOpeningSide {
    pub side: u8,
    pub declared_jobs: Vec<OpeningBuildStep>,
    pub bootstrap_jobs: Vec<OpeningBuildStep>,
    pub host_jobs: Vec<OpeningBuildStep>,
    pub required_initial_jobs: usize,
    pub energy: Option<EnergyOpeningDecision>,
    pub stages: Vec<OpeningPreparationStage>,
}
#[derive(Clone, Debug, Serialize)]
pub struct PreparedOpeningWind {
    pub map_min: f32,
    pub map_max: f32,
    pub contract_applied: bool,
    pub host_build_allowed: bool,
    pub host_expected_output: f32,
    pub world_output: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct OpeningPlanPreview {
    pub schema_version: u32,
    pub inputs: OpeningInputReceipts,
    /// SHA256 of this record with this field empty (canonical serde struct order).
    pub plan_sha256: String,
    pub wind: PreparedOpeningWind,
    pub sides: [PreparedOpeningSide; 2],
}
/// Immutable inputs and jobs shared by preview and execution. Later adaptive
/// offers are deliberately outside this initial-program receipt.
pub struct PreparedOpening {
    pub(crate) effective: OpeningConfig,
    pub(crate) map: Arc<CompiledMap>,
    pub(crate) catalog: Arc<WorldCatalog>,
    pub(crate) expected_wind: Option<(bool, f32)>,
    preview: OpeningPlanPreview,
}
impl PreparedOpening {
    pub fn preview(&self) -> &OpeningPlanPreview {
        &self.preview
    }
    pub fn host_wind(&self) -> (bool, f32) {
        self.expected_wind
            .unwrap_or((self.map.average_wind() >= 5., self.map.average_wind()))
    }
}
fn digest<T: Serialize + ?Sized>(value: &T) -> Result<String, AdapterError> {
    Ok(sha256(&serde_json::to_vec(value).map_err(err)?))
}
fn stable(path: &Path, before: &[u8]) -> Result<(), AdapterError> {
    if std::fs::read(path).map_err(err)? != before {
        return Err(err(format!(
            "opening input changed during preparation: {}",
            path.display()
        )));
    }
    Ok(())
}
fn stage(
    name: &'static str,
    before: &[OpeningBuildStep],
    after: &[OpeningBuildStep],
) -> Result<OpeningPreparationStage, AdapterError> {
    Ok(OpeningPreparationStage {
        stage: name,
        before_jobs: before.len(),
        after_jobs: after.len(),
        before_sha256: digest(before)?,
        after_sha256: digest(after)?,
    })
}

/// A local planning identity, never a prediction of a native EntityId. The
/// geometry planners need only public catalog/map and owned commander start.
fn start_view(
    c: &OpeningConfig,
    side: usize,
    catalog: &WorldCatalog,
) -> Result<ActorSnapshot, AdapterError> {
    let start = &c.starts[side];
    let (_, d) = catalog
        .get_by_name(&start.definition)
        .ok_or_else(|| err("missing opening commander"))?;
    if d.strategic.is_building
        || !d.strategic.is_builder
        || !d.strategic.is_mobile
        || d.strategic.is_factory
    {
        return Err(err("opening start must be a non-building mobile builder"));
    }
    if !c.total_starting_storage.covers(ResourceAmount::new(
        d.strategic.metal_storage as f64,
        d.strategic.energy_storage as f64,
    )) {
        return Err(err("commander storage exceeds qualified opening total"));
    }
    let mut view = ActorSnapshot::empty(side as u8, Tick(0), c.map_size);
    let id = UnitId(1);
    view.resources = c.starting_resources;
    view.units.push(OwnUnit {
        id,
        definition: d.name.clone(),
        position: start.position,
        health: d.health,
        max_health: d.health,
        active: true,
        role: crate::observation::role(d),
        range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
        speed: d.movement.max_speed,
    });
    view.profiles
        .insert(d.name.clone(), crate::observation::profile(d));
    if let Some(class) = &d.strategic.movement_class {
        view.own_movement_classes.insert(id, class.clone());
    }
    view.validate()?;
    Ok(view)
}

pub(super) fn augment(
    c: &OpeningConfig,
    side: usize,
    plans: &mut Vec<OpeningBuildStep>,
    catalog: &WorldCatalog,
) {
    if !c.builder_work
        || !c.continued_production
        || c.macro_for(side)
            .is_some_and(|config| config.feasible_supply)
    {
        return;
    }
    let Some(mut last) = plans
        .iter()
        .rposition(|p| p.kind == OpeningStepKind::Produce)
    else {
        return;
    };
    let template = plans[last].clone();
    let continuations = c.multiwave_continuations(side);
    let mut planned = plans
        .iter()
        .chain(continuations)
        .filter_map(|p| catalog.get_by_name(&p.definition))
        .fold(ResourceAmount::default(), |a, (_, d)| {
            a.plus(ResourceAmount::new(
                d.metal_cost as f64,
                d.energy_cost as f64,
            ))
        });
    for definition in ["armwar", "armrock", "armpw", "armpw"]
        .into_iter()
        .cycle()
        .take(24)
    {
        let Some((_, d)) = catalog.get_by_name(definition) else {
            break;
        };
        let cost = ResourceAmount::new(d.metal_cost as f64, d.energy_cost as f64);
        if !c.investment_limit.covers(planned.plus(cost))
            || plans.len() + continuations.len() >= 64
        {
            break;
        }
        let mut next = template.clone();
        next.definition = definition.into();
        next.after = Some(vec![last]);
        last = plans.len();
        plans.push(next);
        planned = planned.plus(cost);
    }
}

fn reachable(c: &OpeningConfig, catalog: &WorldCatalog, wind: f32) -> Result<(), AdapterError> {
    for side in 0..2 {
        let jobs = &c.plans[side];
        let mut available = BTreeSet::from([c.starts[side].definition.as_str()]);
        let mut done = BTreeSet::new();
        loop {
            let before = done.len();
            for (i, job) in jobs.iter().enumerate() {
                let dependencies = job
                    .after
                    .clone()
                    .unwrap_or_else(|| if i == 0 { vec![] } else { vec![i - 1] });
                if job.require_previous_productive
                    && dependencies.iter().any(|&i| {
                        let Some((_, d)) = catalog.get_by_name(&jobs[i].definition) else {
                            return true;
                        };
                        let s = &d.strategic;
                        // Potential income only: site yield, activation and actual
                        // gathering still require native qualification.
                        !(s.extracts_metal > 0.
                            || s.metal_make > 0.
                            || s.metal_upkeep < 0.
                            || s.energy_make > 0.
                            || s.energy_upkeep < 0.
                            || s.wind_generator * wind > 0.
                            || s.tidal_generator as f64
                                * minibar::WorldConfig::default().tidal_output
                                > 0.)
                    })
                {
                    return Err(err(
                        "opening income dependency requires a potentially income-generating predecessor",
                    ));
                }
                if done.contains(&i) || dependencies.iter().any(|j| !done.contains(j)) {
                    continue;
                }
                let can = available.iter().any(|name| {
                    catalog.get_by_name(name).is_some_and(|(_, d)| {
                        job.producer_definition.as_ref().is_none_or(|p| p == *name)
                            && d.strategic.build_options.contains(&job.definition)
                            && if job.kind == OpeningStepKind::Build {
                                d.strategic.is_builder && !d.strategic.is_factory
                            } else {
                                d.strategic.is_factory
                            }
                    })
                });
                if can {
                    done.insert(i);
                    available.insert(&job.definition);
                }
            }
            if done.len() == jobs.len() {
                break;
            }
            if done.len() == before {
                return Err(err("opening job has no reachable producer or dependency"));
            }
        }
    }
    Ok(())
}

pub fn prepare_opening(c: &OpeningConfig) -> Result<PreparedOpening, AdapterError> {
    c.validate()?;
    let map_bytes = std::fs::read(&c.map_path).map_err(err)?;
    let (source, _) = minibar::MapSource::from_json(
        std::str::from_utf8(&map_bytes).map_err(err)?,
        minibar::map::HelloMapOptions::default(),
    )
    .map_err(err)?;
    let map = Arc::new(CompiledMap::compile(source).map_err(err)?);
    if Point2::new(map.width, map.depth) != c.map_size {
        return Err(err("opening map size mismatch"));
    }
    let wind_path = c.wind_contract_path();
    let wind_bytes = wind_path.map(|p| std::fs::read(p).map_err(err)).transpose()?;
    let expected_wind = wind_path
        .map(|p| super::wind_expectation(p, map.wind_min, map.wind_max)).transpose()?;
    let catalog_bytes = std::fs::read(&c.catalog_path).map_err(err)?;
    let mut definitions = minibar::catalog::load_catalog(&c.catalog_path)
        .map_err(err)?
        .units
        .into_values()
        .collect::<Vec<_>>();
    stable(&c.catalog_path, &catalog_bytes)?;
    if expected_wind.is_some_and(|(allowed, _)| !allowed) {
        for d in &mut definitions {
            d.strategic.build_options.retain(|name| name != "armwin");
        }
    }
    if expected_wind.is_some_and(|(allowed,_)| !allowed) && c.plans.iter().flatten().any(|p| {
        matches!(&p.siting,Some(super::OpeningSitePolicy::SafePower{..})) && matches!(p.definition.as_str(),"armwin"|"corwin")
    }) {return Err(err("SafePower Wind refused by original source wind contract/map eligibility"));}
    let catalog = Arc::new(WorldCatalog::new(definitions).map_err(err)?);
    let siting = super::DefenseSiting::new(map.clone(), catalog.clone());
    if c.adaptive_energy.is_none() {
        super::validate_opening_catalog(c, &catalog, &map)?;
    }
    let mut effective = c.clone();
    let snapshots = [start_view(c, 0, &catalog)?, start_view(c, 1, &catalog)?];
    let mut stages: [Vec<OpeningPreparationStage>; 2] = [vec![], vec![]];
    let mut energy = [None, None];
    for (side, side_stages) in stages.iter_mut().enumerate() {
        let before = effective.plans[side].clone();
        if c.economy_for(side).is_some() {
            super::relocate_bootstrap_factory_with_egress(
                &mut effective.plans[side],
                &snapshots[side],
                &siting,
                c.starts[side].position,
            )?;
        }
        side_stages.push(stage("factory_egress", &before, &effective.plans[side])?);
    }
    for (side, side_stages) in stages.iter_mut().enumerate() {
        let before = effective.plans[side].clone();
        if let Some(wind) = expected_wind.filter(|_| c.adaptive_energy.is_some()) {
            let (plan, decision) = super::energy::prepare_energy_plan_with_wind(
                &effective,
                side,
                &snapshots[side],
                &map,
                &catalog,
                wind,
            )?;
            effective.plans[side] = plan;
            energy[side] = Some(decision);
        }
        side_stages.push(stage("energy", &before, &effective.plans[side])?);
    }
    // Preserve the original validation boundaries, before rolling can remove
    // any source jobs or shorten an overlarge transformed queue.
    if c.adaptive_energy.is_some() {
        effective.validate()?;
        super::validate_opening_catalog(&effective, &catalog, &map)?;
    }
    for (side, side_stages) in stages.iter_mut().enumerate() {
        let before = effective.plans[side].clone();
        if c.economy_for(side).is_some() {
            effective.plans[side] = super::economy::rolling_bootstrap_with_preservation(
                &before, c.preserve_authored_extractors,
            );
        }
        side_stages.push(stage("rolling_bootstrap", &before, &effective.plans[side])?);
    }
    if c.adaptive_economy.is_some() {
        // Preserve the legacy global transform exactly. Scoped mode rejects a
        // global incremental planner rather than rewriting a scalar flag for
        // both sides or silently changing the fixed opponent's scheduling.
        effective.builder_scheduling.incremental_extractors = None;
    }
    effective.validate()?;
    super::validate_opening_catalog(&effective, &catalog, &map)?;
    let wind = expected_wind.map_or(0., |(_, output)| output);
    if (0..2).any(|side| !c.multiwave_continuations(side).is_empty()) {
        // A later producer must never certify reachability of the bootstrap.
        reachable(&effective, &catalog, wind)?;
    }
    // Only reject facts already sufficient for a permanent live-admission
    // refusal. Runtime-selected sites and unpinned producers remain undecided;
    // no preview predicts later contacts, escort availability or native paths.
    for side in 0..2 {
        if let Some(economy) = effective.economy_for(side) {
            for (phase, jobs) in [
                ("bootstrap", effective.plans[side].as_slice()),
                ("continuation", c.multiwave_continuations(side)),
            ] {
                for (index, job) in jobs.iter().enumerate() {
                    if job.kind == OpeningStepKind::Build
                        && job.siting.is_none()
                        && job.producer_definition.as_deref().is_some_and(|producer| {
                            super::security::commander_outside_home(
                                producer,
                                effective.starts[side].position,
                                job.position,
                                &economy.safety,
                            )
                        })
                    {
                        return Err(err(format!(
                            "opening side {side} {phase} job {} ({}) has a fixed site outside the configured commander home tether; choose a reachable site or an eligible constructor",
                            index + 1,
                            job.definition,
                        )));
                    }
                }
            }
        }
    }
    let mut sides = Vec::new();
    for side in 0..2 {
        let bootstrap_jobs = effective.plans[side].clone();
        let mut host_jobs = bootstrap_jobs.clone();
        augment(c, side, &mut host_jobs, &catalog);
        stages[side].push(stage("continued_production", &bootstrap_jobs, &host_jobs)?);
        let continuations = c.multiwave_continuations(side);
        if !continuations.is_empty() {
            let original_len = host_jobs.len();
            host_jobs.extend_from_slice(continuations);
            stages[side].push(stage(
                "wave2_continuations",
                &host_jobs[..original_len],
                &host_jobs,
            )?);
        }
        sides.push(PreparedOpeningSide {
            side: side as u8,
            declared_jobs: c.plans[side].clone(),
            required_initial_jobs: bootstrap_jobs.len(),
            bootstrap_jobs,
            host_jobs,
            energy: energy[side].take(),
            stages: std::mem::take(&mut stages[side]),
        });
    }
    // Qualify the exact host queue, including continued production.
    let mut host_config = effective.clone();
    for (side, record) in sides.iter().enumerate() {
        host_config.plans[side] = record.host_jobs.clone();
    }
    if let Some(multiwave) = &mut host_config.multiwave {
        // The host queue already contains the separately authored suffix.
        multiwave.continuations = Default::default();
    }
    host_config.validate()?;
    super::validate_opening_catalog(&host_config, &catalog, &map)?;
    reachable(&host_config, &catalog, wind)?;
    if let (Some(path), Some(bytes)) = (wind_path, &wind_bytes) {
        stable(path, bytes)?;
    }
    stable(&c.catalog_path, &catalog_bytes)?;
    stable(&c.map_path, &map_bytes)?;
    let mut preview = OpeningPlanPreview {
        schema_version: 1,
        inputs: OpeningInputReceipts {
            config_sha256: digest(c)?,
            map_sha256: sha256(&map_bytes),
            catalog_sha256: sha256(&catalog_bytes),
            wind_contract_sha256: wind_bytes.as_ref().map(|b| sha256(b)),
        },
        plan_sha256: String::new(),
        wind: PreparedOpeningWind {
            map_min: map.wind_min,
            map_max: map.wind_max,
            contract_applied: expected_wind.is_some(),
            host_build_allowed: expected_wind.map_or(map.average_wind() >= 5., |v| v.0),
            host_expected_output: expected_wind.map_or(map.average_wind(), |v| v.1),
            world_output: expected_wind.map_or(0., |v| v.1 as f64),
        },
        sides: sides
            .try_into()
            .map_err(|_| err("opening requires two sides"))?,
    };
    preview.plan_sha256 = digest(&preview)?;
    Ok(PreparedOpening {
        effective,
        map,
        catalog,
        expected_wind,
        preview,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn changed_source_is_rejected() {
        let path = std::env::temp_dir().join(format!(
            "ach-preparation-stability-{}.json",
            std::process::id()
        ));
        std::fs::write(&path, b"changed").unwrap();
        assert!(
            super::stable(&path, b"original")
                .unwrap_err()
                .to_string()
                .contains("changed during preparation")
        );
        std::fs::remove_file(path).unwrap();
    }
}
