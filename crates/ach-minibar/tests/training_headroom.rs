use ach_core::PlatoonPolicy;
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-formation-combat")
}

fn document(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root().join(name)).unwrap()).unwrap()
}

const CASES: [(&str, &str); 2] = [
    ("raid-open-road-favorable-two-defenders", "raid-open-road"),
    ("raid-crossfire-moderate-three-defenders", "raid-crossfire"),
];

#[test]
fn positive_training_cases_preserve_forces_objectives_and_development_partition() {
    let provenance = document("training-headroom-provenance.json");
    for ((name, source), receipt) in CASES.iter().zip(provenance["cases"].as_array().unwrap()) {
        assert_eq!(receipt["name"], *name);
        let original = document(&format!("training/{source}.json"));
        let mut expected = original.clone();
        expected["name"] = (*name).into();
        let removed = receipt["removed_defenders"].as_array().unwrap();
        let spawns = expected["spawns"].as_array_mut().unwrap();
        for unit in removed {
            let index = spawns.iter().position(|spawn| spawn == unit).unwrap();
            spawns.remove(index);
        }
        assert!(spawns.iter().any(|s| s["definition"] == "armlab"));
        assert!(
            removed
                .iter()
                .all(|s| s["side"] == 1 && s["definition"] == "armwar")
        );
        assert_eq!(document(&format!("training/{name}.json")), expected);
    }
    let original = document("ppo-with-formation-arrival.json");
    let mut expanded = document("ppo-headroom.json");
    assert_eq!(expanded["development"], original["development"]);
    assert_eq!(expanded["development_seeds"], original["development_seeds"]);
    assert_eq!(expanded["diagnostics"], true);
    let train = expanded["train"].as_array_mut().unwrap();
    for (name, _) in CASES {
        let path = Value::String(format!("training/{name}.json"));
        let index = train.iter().position(|p| *p == path).unwrap();
        train.remove(index);
    }
    expanded.as_object_mut().unwrap().remove("diagnostics");
    assert_eq!(expanded, original);
}

#[test]
fn advancing_controls_win_contested_raids_while_waiting_fails() {
    for (name, _) in CASES {
        let path = root().join(format!("training/{name}.json"));
        let mut config: EpisodeConfig =
            serde_json::from_value(document(&format!("training/{name}.json"))).unwrap();
        config.catalog_path = config.catalog_path.map(|p| path.parent().unwrap().join(p));
        config.map_path = config.map_path.map(|p| path.parent().unwrap().join(p));
        let prepared = PreparedEpisode::new(&config).unwrap();
        for seed in [7, 19] {
            for (policy, success) in [
                (PlatoonPolicy::Pincer, true),
                (PlatoonPolicy::Regroup, false),
            ] {
                config.seed = seed;
                config.bots[0].platoon_policy = policy;
                let run = prepared.run_metrics(&config).unwrap();
                let outcome = &run.summary.outcomes[0];
                assert_eq!(outcome.success, success, "{name}/{seed}/{policy:?}");
                assert_eq!(outcome.actor_completed, success);
                assert_eq!(run.summary.rejected, 0);
                if success {
                    assert!(outcome.losses > 0, "successful raid must remain contested");
                    assert_eq!(outcome.raid_target_damage_fraction, Some(1.0));
                }
            }
        }
    }
}
