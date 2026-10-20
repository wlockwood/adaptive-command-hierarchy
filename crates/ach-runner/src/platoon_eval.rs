//! Matched mission evaluation of complete platoon plans.
use ach_core::{MissionKind, PlatoonPolicy, policy::DensePolicy};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path, time::Instant};
type Error = Box<dyn std::error::Error>;

pub(crate) fn load_model(path: &Path) -> Result<DensePolicy, Error> {
    let model = DensePolicy::from_json(&fs::read_to_string(path)?)?;
    ach_core::platoon_policy::validate_model(&model)?;
    Ok(model)
}

pub(crate) fn compare(
    directory: &Path,
    model_path: Option<&Path>,
    seeds: &[u64],
    side: usize,
    output: &Path,
) -> Result<(), Error> {
    if side > 1 || seeds.is_empty() {
        return Err("invalid learner side or empty seeds".into());
    }
    if output.exists() {
        return Err("comparison output already exists; choose a new --out".into());
    }
    let model = model_path.map(load_model).transpose()?;
    let model_fingerprint = model
        .as_ref()
        .map(|m| serde_json::to_vec(m).map(|bytes| crate::artifacts::fingerprint(&bytes)))
        .transpose()?;
    let mut paths: Vec<_> = fs::read_dir(directory)
        .map_err(|e| format!("{}: {e}", directory.display()))?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    paths.retain(|p| {
        p.is_file()
            && p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
    });
    paths.sort();
    if paths.is_empty() {
        return Err("scenario directory has no top-level JSON files".into());
    }
    let mut policies = vec![
        ("legacy", PlatoonPolicy::Legacy),
        ("coordinated", PlatoonPolicy::Coordinated),
        ("direct", PlatoonPolicy::Direct),
        ("screen", PlatoonPolicy::Screen),
        ("pincer", PlatoonPolicy::Pincer),
        ("regroup", PlatoonPolicy::Regroup),
    ];
    if model.is_some() {
        policies.push(("learned", PlatoonPolicy::Learned));
    }
    let mut inputs = vec![];
    for path in paths {
        let config = crate::baselines::load_scenario(&path)?;
        let prepared = PreparedEpisode::new(&config)?;
        let initial = prepared.initial_combat_count(&config, side as u8)?;
        let external = json!({"catalog":config.catalog_path.as_ref().map(fs::read).transpose()?.as_deref().map(crate::artifacts::fingerprint),"map":config.map_path.as_ref().map(fs::read).transpose()?.as_deref().map(crate::artifacts::fingerprint)});
        inputs.push((path, config, prepared, initial, external));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let provenance = json!({"build":crate::artifacts::build_identity(),"current_worktree":{"ach":crate::artifacts::identity(&root)?,"minibar":crate::artifacts::identity(&root.parent().ok_or("missing BAR parent")?.join("minibar"))?},"executable":crate::artifacts::executable_identity()?,"fingerprint_algorithm":"fnv1a64"});
    let start = Instant::now();
    let mut rows = Vec::new();
    let mut cases = Vec::new();
    for (path, source, prepared, initial, external) in &inputs {
        for &seed in seeds {
            let mut base = source.clone();
            base.seed = seed;
            let case_id = cases.len();
            let opponent =
                crate::artifacts::fingerprint(&serde_json::to_vec(&base.bots[1 - side])?);
            cases.push(json!({"id":case_id,"source":path,"configuration":base,"initial_combat":initial,"external_fingerprints":external}));
            for &(name, policy) in &policies {
                let mut config: EpisodeConfig = base.clone();
                config.bots[side].platoon_policy = policy;
                config.bots[side].platoon_model = if policy == PlatoonPolicy::Learned {
                    model.clone()
                } else {
                    None
                };
                let run = prepared.run_metrics(&config)?;
                let outcome = &run.summary.outcomes[side];
                let requested = base.bots[side].mission;
                let survival = outcome.surviving_units as f64 / (*initial).max(1) as f64;
                let qualified = outcome.success
                    && outcome.mission == requested
                    && (requested != MissionKind::Withdraw
                        || outcome.surviving_units * 4 >= initial * 3)
                    && run.summary.rejected == 0;
                rows.push(json!({"case_id":case_id,"scenario":base.name,"seed":seed,"policy":name,"requested_mission":requested,"qualified_success":qualified,"surviving_combat_fraction":survival,"model_fingerprint":if policy==PlatoonPolicy::Learned {model_fingerprint.as_ref()}else{None},"opponent_fingerprint":opponent,"final_state_hash":format!("{:016x}",run.final_state_hash),"summary":run.summary}));
            }
        }
    }
    let mut aggregates = vec![];
    for &(name, _) in &policies {
        let selected: Vec<&Value> = rows.iter().filter(|r| r["policy"] == name).collect();
        let successes = selected
            .iter()
            .filter(|r| r["qualified_success"] == true)
            .count();
        let mut missions: BTreeMap<String, Value> = BTreeMap::new();
        for mission in ["raid", "defend", "withdraw", "hold", "delay"] {
            let group: Vec<_> = selected
                .iter()
                .filter(|r| r["requested_mission"] == mission)
                .collect();
            if group.is_empty() {
                continue;
            }
            let count = group
                .iter()
                .filter(|r| r["qualified_success"] == true)
                .count();
            let families = group
                .iter()
                .map(|r| r["scenario"].as_str().expect("scenario"))
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            missions.insert(mission.into(), json!({"qualified_successes":count,"episodes":group.len(),"scenario_families":families,"rate":count as f64/group.len() as f64}));
        }
        let rejected: u64 = selected
            .iter()
            .map(|r| r["summary"]["rejected"].as_u64().unwrap_or(0))
            .sum();
        let gate = rejected == 0
            && ["raid", "defend", "withdraw"].iter().all(|mission| {
                missions.get(*mission).is_some_and(|m| {
                    m["rate"].as_f64().unwrap_or(0.0) >= 0.75
                        && m["scenario_families"].as_u64().unwrap_or(0) >= 2
                })
            });
        let losses: u64 = selected
            .iter()
            .map(|r| {
                r["summary"]["outcomes"][side]["losses"]
                    .as_u64()
                    .unwrap_or(0)
            })
            .sum();
        println!(
            "{name}: qualified goals {successes}/{}, combat losses {losses}, rejected {rejected}, functional mission gate {gate}",
            selected.len()
        );
        aggregates.push(json!({"policy":name,"episodes":selected.len(),"qualified_successes":successes,"combat_losses":losses,"engine_rejections":rejected,"by_mission":missions,"functional_mission_gate":gate}));
    }
    let report = json!({"schema_version":1,"kind":"platoon-comparison","learner_side":side,"seeds":seeds,"provenance":provenance,"candidate_model":model,"cases":cases,"results":rows,"policies":aggregates,"timing":{"evaluation_seconds":start.elapsed().as_secs_f64(),"episodes":rows.len()},"goal_definition":"Retained requested mission succeeds; withdrawal also retains at least 75% of initial combat-role units; zero engine rejection","limits":["Synthetic MiniBAR vertical slice, not BAR strength","Functional mission gate also requires separate inspected behavior evidence; this report alone does not establish coordination","Fixed plans keep native authority and dwell rules","Evaluation is compact native simulation, not replay export"]});
    fs::create_dir_all(output.parent().unwrap_or(Path::new(".")))?;
    fs::create_dir(output)?;
    fs::write(
        output.join("platoon-report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}
