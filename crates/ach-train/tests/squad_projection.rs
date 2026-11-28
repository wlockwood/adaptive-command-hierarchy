use ach_train::squad_projection::{ProjectionBank, Split};
use minibar::learn::content_hash::sha256;
use serde_json::{Value, json};
use std::{fs, path::PathBuf, time::SystemTime};

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "ach-squad-projections-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn manifest(&self, cases: Vec<Value>) -> PathBuf {
        let path = self.0.join("manifest.json");
        fs::write(
            &path,
            serde_json::to_vec(&json!({
                "schema": "ach-squad-projection-bank-v1", "cases": cases
            }))
            .unwrap(),
        )
        .unwrap();
        path
    }

    fn case(&self, path: &str, split: &str, source_match: &str, seed: u64) -> Value {
        let scenario = self.0.join(path);
        let folder = scenario.parent().unwrap();
        fs::create_dir_all(folder).unwrap();
        let scenario_bytes = serde_json::to_vec(&json!({
            "name": path, "map_path":"map.json","catalog_path":"catalog.json","bots":[{"mission":"raid"}]
        })).unwrap();
        fs::write(&scenario, &scenario_bytes).unwrap();
        fs::write(folder.join("map.json"), b"map").unwrap();
        fs::write(folder.join("catalog.json"), b"catalog").unwrap();
        json!({
            "path":path, "sha256":sha256(&scenario_bytes), "map_sha256":sha256(b"map"),
            "catalog_sha256":sha256(b"catalog"), "split":split, "source_match":source_match,
            "source_seed":seed, "source_map_sha256":sha256(b"match map"),
            "source_replay_sha256":sha256(source_match.as_bytes()), "source_side":0,
            "mission":"raid"
        })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn clips_from_a_match_can_repeat_within_one_split_and_inputs_are_pinned() {
    let root = Scratch::new();
    let manifest = root.manifest(vec![
        root.case("train/match-one/a.json", "train", "match-one", 7),
        root.case("train/match-one/b.json", "train", "match-one", 7),
        root.case(
            "development/match-two/c.json",
            "development",
            "match-two",
            19,
        ),
        root.case(
            "assessment/match-three/d.json",
            "assessment",
            "match-three",
            31,
        ),
    ]);
    let bank = ProjectionBank::load(&manifest).unwrap();
    assert_eq!(bank.paths(Split::Train).count(), 2);
    assert_eq!(bank.paths(Split::Assessment).count(), 1);
    fs::write(root.0.join("train/match-one/catalog.json"), b"changed").unwrap();
    assert!(
        ProjectionBank::load(&manifest)
            .unwrap_err()
            .contains("hash mismatch")
    );
}

#[test]
fn native_bank_requires_distinct_match_and_terrain_splits() {
    let root = Scratch::new();
    let native_case = |path: &str, split: &str, match_id: &str, relief: u64| {
        let mut row = root.case(path, split, match_id, relief);
        let folder = root.0.join(path).parent().unwrap().to_path_buf();
        let bytes = serde_json::to_vec(&json!({
            "map_name": path, "content_hash": path, "heights": [relief]
        }))
        .unwrap();
        fs::write(folder.join("map.json"), &bytes).unwrap();
        row["map_sha256"] = json!(sha256(&bytes));
        row["match_id"] = json!(match_id);
        row["seeds"] = match split {
            "train" => json!([201, 202]),
            "development" => json!([301, 302]),
            _ => json!([401, 402]),
        };
        for field in [
            "source_match",
            "source_seed",
            "source_map_sha256",
            "source_replay_sha256",
            "source_side",
        ] {
            row.as_object_mut().unwrap().remove(field);
        }
        row
    };
    let write = |rows: Vec<Value>| {
        let manifest = root.0.join("native.json");
        fs::write(
            &manifest,
            serde_json::to_vec(&json!({
                "schema":"ach-squad-native-bank-v1", "cases":rows
            }))
            .unwrap(),
        )
        .unwrap();
        manifest
    };
    let a = native_case("train/a/scenario.json", "train", "first", 1);
    let b = native_case("dev/b/scenario.json", "development", "second", 2);
    let c = native_case("assessment/c/scenario.json", "assessment", "third", 3);
    let bank = ProjectionBank::load(&write(vec![a.clone(), b, c.clone()])).unwrap();
    assert!(bank.authored_native());
    assert_eq!(bank.paths(Split::Train).count(), 1);
    let b = native_case("dev/b/scenario.json", "development", "second", 1);
    assert!(
        ProjectionBank::load(&write(vec![a.clone(), b, c.clone()]))
            .unwrap_err()
            .contains("terrain")
    );
    let b = native_case("dev/b/scenario.json", "development", "first", 2);
    assert!(
        ProjectionBank::load(&write(vec![a.clone(), b, c.clone()]))
            .unwrap_err()
            .contains("match")
    );
    let mut b = native_case("dev/b/scenario.json", "development", "second", 2);
    b["seeds"] = json!([202, 303]);
    assert!(
        ProjectionBank::load(&write(vec![a, b, c]))
            .unwrap_err()
            .contains("seed")
    );
}

#[test]
fn renamed_matches_and_replay_aliases_cannot_leak_into_another_split() {
    let root = Scratch::new();
    let train = root.case("train/match-one/a.json", "train", "match-one", 7);
    let dev = root.case("development/renamed/b.json", "development", "renamed", 7);
    let manifest = root.manifest(vec![train.clone(), dev.clone()]);
    assert!(
        ProjectionBank::load(&manifest)
            .unwrap_err()
            .contains("crosses")
    );
    let mut dev = dev;
    dev["source_seed"] = json!(19);
    dev["source_replay_sha256"] = train["source_replay_sha256"].clone();
    let manifest = root.manifest(vec![train, dev]);
    assert!(
        ProjectionBank::load(&manifest)
            .unwrap_err()
            .contains("crosses")
    );
}
