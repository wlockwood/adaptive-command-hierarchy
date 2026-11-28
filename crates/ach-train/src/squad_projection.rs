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
#[serde(tag = "schema")]
enum Manifest {
    #[serde(rename = "ach-squad-projection-bank-v1")]
    Projected { cases: Vec<Clip> },
    #[serde(rename = "ach-squad-native-bank-v1")]
    Native { cases: Vec<NativeCase> },
}

#[derive(Deserialize)]
struct CasePin {
    path: PathBuf,
    sha256: String,
    map_sha256: String,
    catalog_sha256: String,
    split: Split,
    mission: MissionKind,
}

#[derive(Deserialize)]
struct Clip {
    #[serde(flatten)]
    pin: CasePin,
    source_match: String,
    source_seed: u64,
    source_map_sha256: String,
    source_replay_sha256: String,
    source_side: u8,
}

#[derive(Deserialize)]
struct NativeCase {
    #[serde(flatten)]
    pin: CasePin,
    match_id: String,
    seeds: [u64; 2],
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
    cases: Vec<BankCase>,
    authored_native: bool,
}

#[derive(Debug)]
struct BankCase {
    split: Split,
    path: PathBuf,
    seeds: Option<[u64; 2]>,
}

fn check_group<K: Ord>(
    groups: &mut BTreeMap<K, Split>,
    key: K,
    split: Split,
    label: &str,
) -> Result<(), String> {
    if groups
        .insert(key, split)
        .is_some_and(|previous| previous != split)
    {
        return Err(format!(
            "a Squad {label} crosses train, development or assessment splits"
        ));
    }
    Ok(())
}

fn validate_case(
    root: &Path,
    pin: CasePin,
    sources: &mut BTreeSet<String>,
) -> Result<(BankCase, Vec<u8>), String> {
    if !pin
        .path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        || pin.path.extension().and_then(|ext| ext.to_str()) != Some("json")
        || !matches!(
            pin.mission,
            MissionKind::Raid | MissionKind::Defend | MissionKind::Hold | MissionKind::Delay
        )
    {
        return Err("invalid Squad case path or mission".into());
    }
    let path = root.join(&pin.path);
    let scenario: ProjectedScenario =
        serde_json::from_slice(&checked_bytes(root, &path, &pin.sha256)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
    let local = path.parent().ok_or("Squad case has no parent directory")?;
    if scenario.map_path != Path::new("map.json")
        || scenario.catalog_path != Path::new("catalog.json")
        || scenario.bots.first().map(|bot| bot.mission) != Some(pin.mission)
    {
        return Err(format!(
            "Squad case has unexpected assets or mission: {}",
            path.display()
        ));
    }
    let map = checked_bytes(root, &local.join(scenario.map_path), &pin.map_sha256)?;
    checked_bytes(
        root,
        &local.join(scenario.catalog_path),
        &pin.catalog_sha256,
    )?;
    if !sources.insert(pin.sha256) {
        return Err("duplicate Squad case bytes".into());
    }
    Ok((
        BankCase {
            split: pin.split,
            path,
            seeds: None,
        },
        map,
    ))
}

fn terrain_identity(map: &[u8]) -> Result<String, String> {
    let mut map: BTreeMap<String, serde_json::Value> = serde_json::from_slice(map)
        .map_err(|error| format!("invalid authored Squad map: {error}"))?;
    map.remove("map_name");
    map.remove("content_hash");
    serde_json::to_vec(&map)
        .map(|bytes| sha256(&bytes))
        .map_err(|error| error.to_string())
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
        let mut matches = BTreeMap::new();
        let mut map_seeds = BTreeMap::new();
        let mut replays = BTreeMap::new();
        let mut sources = BTreeSet::new();
        let authored_native = matches!(&bank, Manifest::Native { .. });
        let len = match &bank {
            Manifest::Projected { cases } => cases.len(),
            Manifest::Native { cases } => cases.len(),
        };
        if !(1..=256).contains(&len) {
            return Err("invalid Squad bank case count".into());
        }
        let cases = match bank {
            Manifest::Projected { cases } => cases
                .into_iter()
                .map(|clip| {
                    if clip.source_match.is_empty()
                        || clip.source_side > 1
                        || ![&clip.source_map_sha256, &clip.source_replay_sha256]
                            .iter()
                            .all(|hash| {
                                hash.len() == 64
                                    && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
                            })
                    {
                        return Err("invalid Squad projection source".into());
                    }
                    let split = clip.pin.split;
                    check_group(&mut matches, clip.source_match, split, "source match")?;
                    check_group(
                        &mut map_seeds,
                        (
                            clip.source_map_sha256.to_ascii_lowercase(),
                            clip.source_seed,
                        ),
                        split,
                        "source map and seed",
                    )?;
                    check_group(
                        &mut replays,
                        clip.source_replay_sha256.to_ascii_lowercase(),
                        split,
                        "source replay",
                    )?;
                    validate_case(root, clip.pin, &mut sources).map(|(row, _)| row)
                })
                .collect::<Result<Vec<_>, String>>()?,
            Manifest::Native { cases } => {
                let mut terrains = BTreeMap::new();
                let mut seeds = BTreeMap::new();
                cases
                    .into_iter()
                    .map(|case| {
                        if case.match_id.trim().is_empty() {
                            return Err("authored Squad case requires a match ID".into());
                        }
                        let split = case.pin.split;
                        check_group(&mut matches, case.match_id, split, "match")?;
                        if case.seeds[0] == case.seeds[1] {
                            return Err("authored Squad case repeats its seed".into());
                        }
                        for seed in case.seeds {
                            check_group(&mut seeds, seed, split, "seed")?;
                        }
                        let (mut row, map) = validate_case(root, case.pin, &mut sources)?;
                        check_group(&mut terrains, terrain_identity(&map)?, split, "terrain")?;
                        row.seeds = Some(case.seeds);
                        Ok(row)
                    })
                    .collect::<Result<Vec<_>, String>>()?
            }
        };
        if cases
            .iter()
            .map(|case| case.split)
            .collect::<BTreeSet<_>>()
            .len()
            != 3
        {
            return Err("Squad projection bank requires three separate splits".into());
        }
        Ok(Self {
            sha256: sha256(&bytes),
            cases,
            authored_native,
        })
    }

    pub fn authored_native(&self) -> bool {
        self.authored_native
    }

    pub fn paths(&self, split: Split) -> impl Iterator<Item = &Path> {
        self.scenarios(split).map(|(path, _)| path)
    }

    pub fn scenarios(&self, split: Split) -> impl Iterator<Item = (&Path, Option<[u64; 2]>)> {
        self.cases
            .iter()
            .filter(move |case| case.split == split)
            .map(|case| (case.path.as_path(), case.seeds))
    }
}
