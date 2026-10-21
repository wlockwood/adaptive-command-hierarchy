use ach_core::{CombatExecution, PlatoonPolicy};
use ach_minibar::EpisodeConfig;
use std::{
    fs,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn effective_execution_is_explicit_versioned_and_inspectable_for_all_policy_pairs() {
    let root = std::env::temp_dir().join(format!(
        "ach-execution-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    for policy in [PlatoonPolicy::Legacy, PlatoonPolicy::Direct] {
        let mut hashes = vec![];
        for execution in [
            CombatExecution::Historical,
            CombatExecution::Coordinated,
            CombatExecution::Synchronized,
        ] {
            let label = format!("{policy:?}-{execution:?}");
            let input = root.join(format!("{label}.json"));
            let run = root.join(&label);
            let mut c = EpisodeConfig {
                max_ticks: 6,
                ..Default::default()
            };
            for bot in &mut c.bots {
                bot.combat_execution = execution;
            }
            c.bots[0].platoon_policy = policy;
            fs::write(&input, serde_json::to_vec(&c).unwrap()).unwrap();
            let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
                .args([
                    "--scenario",
                    input.to_str().unwrap(),
                    "--out",
                    run.to_str().unwrap(),
                ])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let m: serde_json::Value =
                serde_json::from_slice(&fs::read(run.join("manifest.json")).unwrap()).unwrap();
            assert_eq!(m["configuration_identity_version"], 2);
            let expected = match execution {
                CombatExecution::Historical => "historical",
                CombatExecution::Coordinated => "coordinated",
                CombatExecution::Synchronized => "synchronized",
            };
            assert!(
                m["configuration"]["bots"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|b| b["combat_execution"] == expected)
            );
            let (bundle, executor) = match (policy, execution) {
                (_, CombatExecution::Synchronized) => (
                    if policy == PlatoonPolicy::Legacy {
                        "scripted-poc-v3"
                    } else {
                        "complete-platoon-v4"
                    },
                    "deterministic-five-modes-synchronized-geometric-flanks-v11",
                ),
                (_, CombatExecution::Coordinated) => (
                    if policy == PlatoonPolicy::Legacy {
                        "scripted-poc-v2"
                    } else {
                        "complete-platoon-v3"
                    },
                    "deterministic-five-modes-geometric-flanks-v10",
                ),
                (PlatoonPolicy::Legacy, _) => ("scripted-poc-v1", "deterministic-five-modes-v2"),
                _ => (
                    "complete-platoon-v2",
                    "deterministic-five-modes-coordinated-execution-v3",
                ),
            };
            assert_eq!(m["bundle"], bundle);
            assert_eq!(m["executor_version"], executor);
            hashes.push(m["configuration_fingerprint"].clone());
            let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
                .args([
                    "--inspect",
                    run.to_str().unwrap(),
                    "--out",
                    run.join("checked.html").to_str().unwrap(),
                ])
                .output()
                .unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            if policy == PlatoonPolicy::Direct && execution == CombatExecution::Coordinated {
                let mut tampered = m.clone();
                tampered["executor_version"] = "deterministic-five-modes-v2".into();
                fs::write(
                    run.join("manifest.json"),
                    serde_json::to_vec(&tampered).unwrap(),
                )
                .unwrap();
                let refused = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
                    .args([
                        "--inspect",
                        run.to_str().unwrap(),
                        "--out",
                        run.join("tampered.html").to_str().unwrap(),
                    ])
                    .output()
                    .unwrap();
                assert!(!refused.status.success());
                assert!(
                    String::from_utf8_lossy(&refused.stderr)
                        .contains("configuration_fingerprint mismatch")
                );
                assert!(!run.join("tampered.html").exists());
            }
        }
        assert_ne!(
            hashes[0], hashes[1],
            "execution semantics must affect identity"
        );
        assert_ne!(
            hashes[2], hashes[1],
            "pacing semantics must affect identity"
        );
        assert_ne!(
            hashes[2], hashes[0],
            "pacing must differ from Historical identity"
        );
    }
}

#[test]
fn asymmetric_motion_options_are_versioned_fingerprinted_and_inspectable() {
    let root = std::env::temp_dir().join(format!(
        "ach-motion-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&root).unwrap();
    let mut fingerprints = std::collections::BTreeSet::new();
    for (index, travel, ordering, experimental_side, executor) in [
        (
            0,
            "nominal",
            "stable",
            0,
            "deterministic-five-modes-geometric-flanks-v10",
        ),
        (
            1,
            "turn_aware",
            "stable",
            0,
            "deterministic-five-modes-turn-aware-ground-v14",
        ),
        (
            2,
            "nominal",
            "approach",
            0,
            "deterministic-five-modes-approach-slots-v16",
        ),
        (
            3,
            "turn_aware",
            "approach",
            0,
            "deterministic-five-modes-turn-aware-ground-approach-slots-v18",
        ),
        (
            4,
            "turn_aware",
            "approach",
            1,
            "deterministic-five-modes-turn-aware-ground-approach-slots-v18",
        ),
    ] {
        let input = root.join(format!("{index}.json"));
        let output = root.join(format!("run-{index}"));
        let mut config = EpisodeConfig {
            max_ticks: 3,
            ..Default::default()
        };
        config.bots[0].platoon_policy = PlatoonPolicy::Direct;
        let mut value = serde_json::to_value(config).unwrap();
        value["bots"][experimental_side]["travel_prediction"] = travel.into();
        value["bots"][experimental_side]["station_ordering"] = ordering.into();
        // Deserialize before spawning, so this also rejects unsupported input fields.
        let config: EpisodeConfig = serde_json::from_value(value).unwrap();
        fs::write(&input, serde_json::to_vec(&config).unwrap()).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args([
                "--scenario",
                input.to_str().unwrap(),
                "--out",
                output.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let manifest: serde_json::Value =
            serde_json::from_slice(&fs::read(output.join("manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["executor_version"], executor);
        assert_eq!(manifest["bundle"], "complete-platoon-v3");
        for side in 0..2 {
            assert_eq!(
                manifest["configuration"]["bots"][side]["travel_prediction"],
                if side == experimental_side {
                    travel
                } else {
                    "nominal"
                }
            );
            assert_eq!(
                manifest["configuration"]["bots"][side]["station_ordering"],
                if side == experimental_side {
                    ordering
                } else {
                    "stable"
                }
            );
        }
        let bytes = serde_json::to_vec(&(executor, &config)).unwrap();
        let expected = bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
        assert_eq!(
            manifest["configuration_fingerprint"],
            format!("{expected:016x}")
        );
        assert!(
            fingerprints.insert(
                manifest["configuration_fingerprint"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            )
        );
        let inspected = Command::new(env!("CARGO_BIN_EXE_ach-runner"))
            .args([
                "--inspect",
                output.to_str().unwrap(),
                "--out",
                output.join("checked.html").to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(
            inspected.status.success(),
            "{}",
            String::from_utf8_lossy(&inspected.stderr)
        );
    }
    assert_eq!(
        fingerprints.len(),
        5,
        "both flag choice and owning side affect identity"
    );
}
