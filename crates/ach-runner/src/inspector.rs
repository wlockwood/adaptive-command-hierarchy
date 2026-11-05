//! Export existing engine evidence without invoking a controller.
use ach_core::DecisionRecord;
use ach_minibar::{EpisodeConfig, EpisodeSummary, replay::ReplayCapture};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

type Error = Box<dyn std::error::Error>;

pub(crate) fn payload(
    config: &EpisodeConfig,
    capture: ReplayCapture,
    decisions: &[DecisionRecord],
    summary: &EpisodeSummary,
) -> Result<Value, Error> {
    let final_tick = capture
        .frames
        .last()
        .ok_or("replay capture has no frames")?
        .tick;
    if final_tick != summary.ticks {
        return Err("replay final tick does not match the episode summary".into());
    }
    let mut value = serde_json::json!({
        "schema_version": 1,
        "name": config.name,
        "seed": config.seed,
        "ticks_per_second": 30,
        "map_size": config.map_size,
        "final_tick": final_tick,
        "sample_stride": capture.sample_stride,
        "verified_ticks": capture.verified_ticks,
        "frames": capture.frames,
        "decisions": decisions,
        "summary": summary
    });
    // Referee-only. Omitted, not emptied, when a capture has no feature record
    // so the viewer can say "not recorded" instead of showing an empty map.
    if let Some(features) = &capture.neutral_features {
        value["neutral_features"] = serde_json::to_value(features)?;
    }
    // Static public terrain is independent of referee-only feature history.
    if let Some(battlefield) = &capture.battlefield {
        value["battlefield"] = serde_json::to_value(battlefield)?;
    }
    stringify_identifiers(&mut value);
    Ok(value)
}

fn stringify_identifiers(value: &mut Value) { crate::viewer_payload::stringify_identifiers(value) }

#[test]
fn witnessed_victim_identifiers_remain_exact_in_inspector_payloads() {
    let mut value = serde_json::json!({"feedback":{"destructions":[{"victim":18446744073709551614u64,"tick":5}]}});
    stringify_identifiers(&mut value);
    assert_eq!(
        value["feedback"]["destructions"][0]["victim"],
        "18446744073709551614"
    );
    assert_eq!(value["feedback"]["destructions"][0]["tick"], 5);
}

pub(crate) fn html(value: &Value) -> Result<String, Error> { crate::viewer_payload::html(value) }

fn validate_team_record(d: &DecisionRecord) -> Result<(), Error> {
    let Some(team) = &d.team else { return Ok(()) };
    if team.side != d.side || team.tick != d.tick || d.mission.is_some() || team.platoons.is_empty()
    {
        return Err("invalid nested team identity".into());
    }
    let mut platoons = BTreeSet::new();
    let mut missions = BTreeSet::new();
    let mut owners = BTreeSet::new();
    let global: std::collections::BTreeMap<_, _> = d.issued.iter().map(|p| (p.id, p)).collect();
    if global.len() != d.issued.len() {
        return Err("duplicate global proposal identity".into());
    }
    let mut memberships = BTreeSet::new();
    for a in &team.assignments {
        if !memberships.insert(a.unit) {
            return Err("duplicate team membership".into());
        }
    }
    for p in &team.platoons {
        if p.platoon.0 == 0
            || !platoons.insert(p.platoon)
            || p.decision.team.is_some()
            || p.decision.side != d.side
            || p.decision.tick != d.tick
            || p.decision.schema_version != 1
        {
            return Err("invalid or duplicate nested platoon".into());
        }
        let m = p
            .decision
            .mission
            .as_ref()
            .ok_or("missing platoon mission")?;
        if m.schema_version != 1 || !missions.insert(m.key()) {
            return Err("invalid or duplicate platoon mission".into());
        }
        if p.scout_owner.0 == 0 || !owners.insert(p.scout_owner) {
            return Err("ambiguous scout controller".into());
        }
        let mut squads = BTreeSet::new();
        for binding in &p.squad_owners {
            if binding.owner.0 == 0
                || !owners.insert(binding.owner)
                || !squads.insert(binding.squad)
            {
                return Err("ambiguous squad controller".into());
            }
        }
        for command in &p.decision.issued {
            if global.get(&command.id).copied() != Some(command) {
                return Err("child proposal disagrees with global stream".into());
            }
        }
    }
    for a in &team.assignments {
        if a.platoon.is_some_and(|id| !platoons.contains(&id)) {
            return Err("assignment names unknown platoon".into());
        }
    }
    Ok(())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, Error> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()).into())
}

fn read_jsonl<T: DeserializeOwned>(path: &Path) -> Result<Vec<T>, Error> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            serde_json::from_str(line)
                .map_err(|e| format!("{} line {}: {e}", path.display(), i + 1).into())
        })
        .collect()
}

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    actor_schema: u32,
    configuration: EpisodeConfig,
    configuration_fingerprint: Option<String>,
    #[serde(default = "legacy_configuration_identity")]
    configuration_identity_version: u32,
    #[serde(default)]
    executor_version: String,
    catalog_fingerprint: Option<String>,
    map_fingerprint: Option<String>,
}
fn legacy_configuration_identity() -> u32 {
    1
}

#[derive(Deserialize)]
struct Referee {
    view: String,
    state_hashes: Vec<(u64, u64)>,
}

fn resolve_source(
    run: &Path,
    path: &Path,
    fingerprint: Option<&str>,
    label: &str,
) -> Result<PathBuf, Error> {
    let mut candidates = vec![path.to_path_buf()];
    if path.is_relative() {
        candidates.push(run.join(path));
        if let Some(parent) = run.parent() {
            candidates.push(parent.join(path));
        }
        candidates.push(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(path),
        );
    }
    let mut found = BTreeSet::new();
    for candidate in &candidates {
        if candidate.is_file() {
            let canonical = candidate.canonicalize()?;
            if let Some(expected) = fingerprint
                && crate::artifacts::fingerprint(&fs::read(&canonical)?) != expected
            {
                continue;
            }
            found.insert(canonical);
        }
    }
    match found.len() {
        0 => Err(format!("missing or changed {label} source {}; restore the recorded source{}; searched: {}",
            path.display(), if fingerprint.is_some() { " with its manifest fingerprint" } else { "" },
            candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")).into()),
        1 => Ok(found.into_iter().next().expect("one source")),
        _ if fingerprint.is_some() => Ok(found.into_iter().next().expect("identical source content")),
        _ => Err(format!("ambiguous {label} source {}; use an absolute configuration path with a recorded fingerprint", path.display()).into()),
    }
}

pub(crate) fn inspect(run: &Path, output: &Path) -> Result<(), Error> {
    if output.exists() {
        return Err(format!(
            "output already exists: {}; choose a new --out HTML file",
            output.display()
        )
        .into());
    }
    if !output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html"))
    {
        return Err("--inspect --out must name a new .html file".into());
    }
    let manifest: Manifest = read_json(&run.join("manifest.json"))?;
    if manifest.schema_version != 1 || manifest.actor_schema != 1 {
        return Err("unsupported manifest or actor schema_version; expected 1".into());
    }
    let mut config = manifest.configuration;
    let original_config = config.clone();
    if let Some(path) = &config.catalog_path {
        config.catalog_path = Some(resolve_source(
            run,
            path,
            manifest.catalog_fingerprint.as_deref(),
            "catalog",
        )?);
    }
    if let Some(path) = &config.map_path {
        config.map_path = Some(resolve_source(
            run,
            path,
            manifest.map_fingerprint.as_deref(),
            "map",
        )?);
    }
    let encoded_config = crate::artifacts::configuration_identity_bytes_with_sources(
        &original_config,
        manifest.configuration_identity_version,
        &manifest.executor_version,
        if original_config.teams.iter().any(Option::is_some) {
            crate::artifacts::external_fingerprint(&config.catalog_path)?
        } else {
            None
        },
        if original_config.teams.iter().any(Option::is_some) {
            crate::artifacts::external_fingerprint(&config.map_path)?
        } else {
            None
        },
    )?;
    if let Some(expected) = manifest.configuration_fingerprint
        && crate::artifacts::fingerprint(&encoded_config) != expected
    {
        return Err("manifest configuration_fingerprint mismatch; restore the original effective configuration".into());
    }
    config.validate()?;
    let summary: EpisodeSummary = read_json(&run.join("summary.json"))?;
    if summary.schema_version != 1 {
        return Err("unsupported summary schema_version; expected 1".into());
    }
    if summary.name != config.name || summary.seed != config.seed {
        return Err("summary does not match manifest configuration name/seed".into());
    }
    if summary.ticks == 0 || summary.ticks > config.max_ticks {
        return Err("summary ticks must be within the configured episode limit".into());
    }
    let referee: Referee = read_json(&run.join("referee.json"))?;
    if referee.view != "referee_truth" {
        return Err("referee.json has an unsupported view".into());
    }
    if referee.state_hashes.last().map(|p| p.0) != Some(summary.ticks) {
        return Err(
            "incomplete recording: summary ticks do not match the final recorded hash".into(),
        );
    }
    let decisions: Vec<DecisionRecord> = read_jsonl(&run.join("decisions.jsonl"))?;
    let mut seen = BTreeSet::new();
    for decision in &decisions {
        validate_team_record(decision)?;
        if decision.side <= 1 {
            match (&config.teams[decision.side as usize], &decision.team) {
                (None, None) => {}
                (Some(expected), Some(actual)) => {
                    let expected: BTreeSet<_> = expected.platoons.iter().map(|p| p.id).collect();
                    let actual: BTreeSet<_> = actual.platoons.iter().map(|p| p.platoon).collect();
                    if expected != actual {
                        return Err("team evidence does not cover configured platoons".into());
                    }
                }
                _ => return Err("team evidence/configuration mismatch".into()),
            }
        }
        if decision.schema_version != 1
            || decision
                .mission
                .as_ref()
                .is_some_and(|m| m.schema_version != 1)
        {
            return Err("unsupported decisions.jsonl schema_version; expected 1".into());
        }
        if decision.side > 1
            || decision.tick.0 > summary.ticks
            || !seen.insert((decision.tick.0, decision.side))
        {
            return Err(
                "invalid decisions.jsonl: duplicate, out-of-range tick or invalid side".into(),
            );
        }
    }
    if seen.len() as u64 != (summary.ticks + 1) * 2 {
        return Err("incomplete decisions.jsonl: expected both actor records at every tick including the final tick".into());
    }
    if decisions
        .windows(2)
        .any(|pair| (pair[0].tick, pair[0].side) >= (pair[1].tick, pair[1].side))
    {
        return Err("decisions.jsonl is not in recorded tick/side order".into());
    }
    let actions = read_jsonl(&run.join("actions.jsonl"))?;
    if actions.len() != summary.issued_actions {
        return Err("incomplete actions.jsonl: action count does not match summary".into());
    }
    let capture = ach_minibar::replay::capture_replay(&config, &actions, &referee.state_hashes)?;
    let data = payload(&config, capture, &decisions, &summary)?;
    let contents = html(&data)?;
    // create_new closes the overwrite race; input artifacts are read only.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .map_err(|e| format!("cannot create {}: {e}", output.display()))?;
    file.write_all(contents.as_bytes())?;
    file.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspector_identifiers_preserve_every_named_u64_at_any_depth() {
        let mut value = serde_json::json!({
            "id": u64::MAX,
            "nested": [{"unit": 9_007_199_254_740_993u64, "factory": u64::MAX, "owner": 3, "tick": 4}],
            "missing": {"unit": null},
            "text": {"id": "already-a-string"}
        });
        stringify_identifiers(&mut value);
        assert_eq!(value["id"], u64::MAX.to_string());
        assert_eq!(value["nested"][0]["unit"], "9007199254740993");
        assert_eq!(value["nested"][0]["factory"], u64::MAX.to_string());
        assert_eq!(value["nested"][0]["owner"], "3");
        assert_eq!(value["nested"][0]["tick"], 4);
        assert!(value["missing"]["unit"].is_null());
        assert_eq!(value["text"]["id"], "already-a-string");
    }

    #[test]
    fn payload_distinguishes_unrecorded_neutral_features_from_a_recorded_empty_set() {
        use ach_minibar::replay::{
            FeatureFootprint, FeatureHealthBasis, FeatureHealthSample, FeatureKind, ReplayFeature,
            capture_replay,
        };
        let config = EpisodeConfig {
            max_ticks: 6,
            ..Default::default()
        };
        let run = ach_minibar::run_episode(&config).unwrap();
        let mut capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
        assert_eq!(capture.neutral_features, Some(Vec::new()));
        let recorded = payload(&config, capture.clone(), &run.decisions, &run.summary).unwrap();
        assert_eq!(recorded["neutral_features"], serde_json::json!([]));

        capture.neutral_features = Some(vec![ReplayFeature {
            id: u64::MAX.to_string(),
            kind: FeatureKind::MapFeature,
            definition: "synthetic-cover".into(),
            native_feature_id: Some(1),
            source_entity: Some("9007199254740993".into()),
            position: ach_core::Point2::new(392.0, 232.0),
            heading: None,
            footprint: Some(FeatureFootprint {
                min_x: 376.0,
                min_z: 208.0,
                max_x: 408.0,
                max_z: 256.0,
            }),
            radius: None,
            fire_height: Some(60.0),
            blocks_movement: true,
            blocks_fire: true,
            health_basis: FeatureHealthBasis::SimulatorProxy,
            max_health: 1.0,
            first_tick: 0,
            health: vec![FeatureHealthSample {
                tick: 0,
                health: 1.0,
            }],
            removal: None,
        }]);
        let value = payload(&config, capture.clone(), &run.decisions, &run.summary).unwrap();
        let feature = &value["neutral_features"][0];
        assert_eq!(feature["id"], u64::MAX.to_string());
        assert_eq!(feature["source_entity"], "9007199254740993");
        assert_eq!(feature["native_feature_id"], 1);
        assert_eq!(feature["kind"], "map_feature");
        assert!(feature.get("heading").is_none() && feature.get("removal").is_none());
        let html = html(&value).unwrap();
        assert!(html.contains("\"neutral_features\""));

        // Frames and actors never carry feature fields.
        let frames = serde_json::to_string(&value["frames"]).unwrap();
        assert!(!frames.contains("neutral") && !frames.contains("synthetic-cover"));

        capture.neutral_features = None;
        let old = payload(&config, capture, &run.decisions, &run.summary).unwrap();
        assert!(old.get("neutral_features").is_none());
    }

    #[test]
    fn typed_identifier_references_preserve_precision_without_changing_counters() {
        let keys = [
            "proposal",
            "squad",
            "job",
            "request",
            "offer",
            "authorization",
            "reservation",
            "parent",
            "recipient",
            "target",
            "platoon",
            "expected_owner",
            "orphan",
            "protected_target",
        ];
        let mut references = serde_json::Map::new();
        for key in keys {
            references.insert(key.into(), serde_json::json!(9_007_199_254_740_993u64));
        }
        let mut value = serde_json::json!({
            "references": references,
            "units": [9_007_199_254_740_993u64, {"id": u64::MAX, "health": 4}],
            "delivered": [u64::MAX],
            "target": {"kind": "entity", "unit": u64::MAX},
            "summary": {"tiers": {"unit": 17, "squad": 8, "platoon": 4}, "issued_actions": 4},
            "tick": 5, "epoch": 6, "revision": 7, "resources": {"metal": 9, "energy": 10}
        });
        stringify_identifiers(&mut value);
        for key in keys {
            assert_eq!(value["references"][key], "9007199254740993", "{key}");
        }
        assert_eq!(value["units"][0], "9007199254740993");
        assert_eq!(value["units"][1]["id"], u64::MAX.to_string());
        assert_eq!(value["units"][1]["health"], 4);
        assert_eq!(value["delivered"][0], u64::MAX.to_string());
        assert_eq!(value["target"]["unit"], u64::MAX.to_string());
        assert_eq!(
            value["summary"]["tiers"],
            serde_json::json!({"unit":17,"squad":8,"platoon":4})
        );
        assert_eq!(value["summary"]["issued_actions"], 4);
        assert_eq!(value["tick"], 5);
        assert_eq!(value["epoch"], 6);
        assert_eq!(value["revision"], 7);
        assert_eq!(
            value["resources"],
            serde_json::json!({"metal":9,"energy":10})
        );
    }
}

#[test]
fn team_transfer_ids_are_exact_but_scout_clock_from_remains_numeric() {
    let mut v = serde_json::json!({"transfers":[{"unit":u64::MAX,"old_owner":u64::MAX-1,"new_owner":u64::MAX-2,"old_epoch":4,"new_epoch":5,"from":u64::MAX-3,"to":u64::MAX-4}],"scout_owner":u64::MAX,"job":{"from":42,"until":50}});
    stringify_identifiers(&mut v);
    assert_eq!(v["transfers"][0]["old_owner"], (u64::MAX - 1).to_string());
    assert_eq!(v["transfers"][0]["from"], (u64::MAX - 3).to_string());
    assert_eq!(v["transfers"][0]["to"], (u64::MAX - 4).to_string());
    assert_eq!(v["job"]["from"], 42);
    assert_eq!(v["scout_owner"], u64::MAX.to_string());
}
#[test]
fn malformed_nested_team_records_cannot_replace_sibling_evidence() {
    let c = EpisodeConfig {
        max_ticks: 2,
        ..Default::default()
    };
    let mut d = ach_minibar::run_episode(&c).unwrap().decisions.remove(0);
    let child = d.clone();
    d.mission = None;
    d.team = Some(Box::new(ach_core::team::TeamDecision {
        tick: d.tick,
        side: d.side,
        operations: vec![],
        transfers: vec![],
        assignments: vec![],
        reserve_delivery: None,
        rescue: None,
        platoons: vec![ach_core::team::PlatoonDecision {
            platoon: ach_core::PlatoonId(1),
            decision: child,
            squad_owners: vec![],
            scout_owner: ach_core::ControllerId(1024),
        }],
    }));
    validate_team_record(&d).unwrap();
    let mut bad = d.clone();
    bad.team.as_mut().unwrap().platoons[0].decision.side = 1;
    assert!(validate_team_record(&bad).is_err());
    let mut bad = d.clone();
    let dup = bad.team.as_ref().unwrap().platoons[0].clone();
    bad.team.as_mut().unwrap().platoons.push(dup);
    assert!(validate_team_record(&bad).is_err());
    let mut bad = d.clone();
    bad.team.as_mut().unwrap().platoons[0].decision.team = d.team.clone();
    assert!(validate_team_record(&bad).is_err());
    let mut bad = d.clone();
    let command = bad.issued[0].clone();
    bad.issued.push(command);
    assert!(validate_team_record(&bad).is_err());
}
