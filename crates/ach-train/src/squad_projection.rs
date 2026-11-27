//! Validate and pin actor-visible Squad projections before using them in PPO.
use ach_core::MissionKind;
use minibar::learn::content_hash::sha256;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Train,
    Development,
    Assessment,
}

#[derive(Deserialize)]
struct Manifest {
    schema: String,
    cases: Vec<Clip>,
}

#[derive(Deserialize)]
struct Clip {
    path: PathBuf,
    sha256: String,
    map_sha256: String,
    catalog_sha256: String,
    split: Split,
    source_match: String,
    source_seed: u64,
    source_map_sha256: String,
    source_replay_sha256: String,
    source_side: u8,
    mission: MissionKind,
}

#[derive(Deserialize)]
struct ProjectedScenario {
    map_path: PathBuf,
    catalog_path: PathBuf,
    bots: Vec<ProjectedBot>,
}

#[derive(Deserialize)]
struct ProjectedBot {
    mission: MissionKind,
}

#[derive(Debug)]
pub struct ProjectionBank {
    pub sha256: String,
    cases: Vec<(Split, PathBuf)>,
}

fn check_group<K: Ord>(
    groups: &mut BTreeMap<K, Split>,
    key: K,
    split: Split,
) -> Result<(), String> {
    if groups
        .insert(key, split)
        .is_some_and(|previous| previous != split)
    {
        return Err("a Squad source match crosses train, development or assessment splits".into());
    }
    Ok(())
}

fn checked_bytes(root: &Path, path: &Path, pin: &str) -> Result<Vec<u8>, String> {
    let resolved = path
        .canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if !resolved.starts_with(root) {
        return Err(format!(
            "Squad clip asset escaped its bank: {}",
            path.display()
        ));
    }
    let bytes = fs::read(&resolved).map_err(|error| format!("{}: {error}", path.display()))?;
    if sha256(&bytes) != pin {
        return Err(format!(
            "Squad clip input hash mismatch: {}",
            path.display()
        ));
    }
    Ok(bytes)
}

impl ProjectionBank {
    pub fn load(path: &Path) -> Result<Self, String> {
        let path = path
            .canonicalize()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let root = path
            .parent()
            .ok_or("Squad bank manifest needs a parent directory")?;
        let bytes = fs::read(&path).map_err(|error| error.to_string())?;
        let bank: Manifest = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        if bank.schema != "ach-squad-projection-bank-v1" || !(1..=256).contains(&bank.cases.len()) {
            return Err("invalid Squad projection schema or case count".into());
        }
        let mut matches = BTreeMap::new();
        let mut map_seeds = BTreeMap::new();
        let mut replays = BTreeMap::new();
        let mut sources = BTreeSet::new();
        let mut cases = Vec::with_capacity(bank.cases.len());
        for clip in bank.cases {
            if clip.source_match.is_empty()
                || clip.source_side > 1
                || ![&clip.source_map_sha256, &clip.source_replay_sha256]
                    .iter()
                    .all(|hash| {
                        hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
                    })
                || !clip
                    .path
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
                || clip.path.extension().and_then(|ext| ext.to_str()) != Some("json")
                || !matches!(
                    clip.mission,
                    MissionKind::Raid
                        | MissionKind::Defend
                        | MissionKind::Hold
                        | MissionKind::Delay
                )
            {
                return Err("invalid Squad source match or projection path".into());
            }
            check_group(&mut matches, clip.source_match, clip.split)?;
            check_group(
                &mut map_seeds,
                (
                    clip.source_map_sha256.to_ascii_lowercase(),
                    clip.source_seed,
                ),
                clip.split,
            )?;
            check_group(
                &mut replays,
                clip.source_replay_sha256.to_ascii_lowercase(),
                clip.split,
            )?;
            let path = root.join(&clip.path);
            let scenario: ProjectedScenario =
                serde_json::from_slice(&checked_bytes(root, &path, &clip.sha256)?)
                    .map_err(|error| format!("{}: {error}", path.display()))?;
            let local = path.parent().ok_or("Squad clip has no parent directory")?;
            if scenario.map_path != Path::new("map.json")
                || scenario.catalog_path != Path::new("catalog.json")
                || scenario.bots.first().map(|bot| bot.mission) != Some(clip.mission)
            {
                return Err(format!(
                    "Squad clip has unexpected assets or mission: {}",
                    path.display()
                ));
            }
            checked_bytes(root, &local.join(scenario.map_path), &clip.map_sha256)?;
            checked_bytes(
                root,
                &local.join(scenario.catalog_path),
                &clip.catalog_sha256,
            )?;
            if !sources.insert(clip.sha256) {
                return Err("duplicate Squad projection bytes".into());
            }
            cases.push((clip.split, path));
        }
        if cases
            .iter()
            .map(|(split, _)| *split)
            .collect::<BTreeSet<_>>()
            .len()
            != 3
        {
            return Err("Squad projection bank requires three separate splits".into());
        }
        Ok(Self {
            sha256: sha256(&bytes),
            cases,
        })
    }

    pub fn paths(&self, split: Split) -> impl Iterator<Item = &Path> {
        self.cases
            .iter()
            .filter(move |(group, _)| *group == split)
            .map(|(_, path)| path.as_path())
    }
}
