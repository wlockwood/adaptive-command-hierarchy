use ach_core::MissionKind;
use ach_minibar::{EpisodeConfig, build_world};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const SPLITS: [(&str, &[&str]); 4] = [
    (
        "training",
        &[
            "raid-open-road",
            "raid-crossfire",
            "defend-central-factory",
            "defend-split-approaches",
            "withdraw-west-rally",
            "withdraw-north-flank",
        ],
    ),
    (
        "development",
        &[
            "raid-ringed-nest",
            "defend-eastern-factory",
            "withdraw-southwest-column",
        ],
    ),
    (
        "assessment",
        &[
            "raid-two-lane-breach",
            "raid-narrow-center",
            "defend-offset-west",
            "defend-inner-crossing",
            "withdraw-double-pursuit",
            "withdraw-east-rally",
        ],
    ),
    (
        "transfer",
        &[
            "raid-northwest-insertion",
            "raid-southeast-approach",
            "defend-northeast-factory",
            "defend-southwest-yard",
            "withdraw-southbound-column",
            "withdraw-northeast-rally",
        ],
    ),
];

fn curriculum_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/platoon-curriculum")
}

fn config(split: &str, name: &str) -> EpisodeConfig {
    let root = curriculum_root();
    let path = root.join(split).join(format!("{name}.json"));
    let mut config: EpisodeConfig = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    config.catalog_path = config
        .catalog_path
        .map(|source| path.parent().expect("scenario parent").join(source));
    config
}

#[test]
fn curriculum_partitions_load_with_contested_goals_and_two_squads() {
    let mut all_paths = BTreeSet::new();
    let mut target_count = 0;
    for (split, names) in SPLITS {
        for name in names {
            let scenario_path = curriculum_root().join(split).join(format!("{name}.json"));
            assert!(
                all_paths.insert(scenario_path.clone()),
                "duplicate case path"
            );
            let source = std::fs::read(&scenario_path).unwrap();
            let parsed: EpisodeConfig = serde_json::from_slice(&source)
                .unwrap_or_else(|error| panic!("{}: {error}", scenario_path.display()));
            assert_eq!(parsed.name, *name);
            assert_eq!(parsed.max_ticks, parsed.bots[0].deadline.0 + 30);
            assert_eq!(parsed.bots[0].cadences.execution, 15, "{name}");
            assert_eq!(
                parsed.bots[1].platoon_policy,
                ach_core::PlatoonPolicy::Legacy,
                "{name}"
            );
            assert_eq!(
                parsed.bots[0].platoon_policy,
                ach_core::PlatoonPolicy::Coordinated,
                "{name}"
            );
            assert!(
                parsed.bots.iter().all(|bot| {
                    bot.region.contains(ach_core::Point2::new(0.0, 0.0))
                        && bot.region.contains(parsed.map_size)
                }),
                "custom catalog cases need whole-map authority: {name}"
            );

            let combat_count = parsed
                .spawns
                .iter()
                .filter(|spawn| spawn.side == 0 && spawn.definition != "factory-asset")
                .count();
            assert!(combat_count >= 4, "{name}: learner must have two squads");
            assert!(parsed.spawns.iter().any(|spawn| spawn.side == 1));
            assert!(
                parsed
                    .bots
                    .iter()
                    .any(|bot| bot.mission == MissionKind::Raid)
            );
            let learner_mission = parsed.bots[0].mission;
            match learner_mission {
                MissionKind::Raid => {
                    assert_eq!(parsed.bots[1].mission, MissionKind::Defend, "{name}");
                    assert!(parsed.mission_targets[0].is_some());
                    assert_eq!(parsed.mission_targets[0], parsed.mission_targets[1]);
                    target_count += 1;
                }
                MissionKind::Defend => {
                    assert_eq!(parsed.bots[1].mission, MissionKind::Raid, "{name}");
                    assert!(parsed.mission_targets[0].is_some());
                    assert_eq!(parsed.mission_targets[0], parsed.mission_targets[1]);
                    target_count += 1;
                }
                MissionKind::Withdraw => {
                    assert_eq!(parsed.bots[1].mission, MissionKind::Raid, "{name}");
                    assert!(parsed.mission_targets.iter().all(Option::is_none));
                    assert!((300..=480).contains(&parsed.bots[0].deadline.0));
                }
                other => panic!("unsupported learner mission {other:?} in {name}"),
            }

            assert_eq!(
                parsed.catalog_path.as_deref(),
                Some(Path::new("../inputs/catalog.json")),
                "{name} must resolve catalog paths from its scenario directory"
            );
            let resolved = config(split, name);
            let world = build_world(&resolved).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(world.catalog.definitions().len() >= 6);
            for (side, target_name) in resolved.mission_targets.iter().enumerate() {
                let Some(target_name) = target_name else {
                    continue;
                };
                let target_spawn = resolved
                    .spawns
                    .iter()
                    .find(|spawn| spawn.name.as_deref() == Some(target_name))
                    .expect("target name binds to a spawn");
                assert_eq!(target_spawn.health_fraction, 1.0);
                let target_def = world.catalog.id(&target_spawn.definition).unwrap();
                assert!(world.catalog.get(target_def).unwrap().health >= 600.0);
                if resolved.bots[side].mission == MissionKind::Raid {
                    let observation = world.observation(side as u8).unwrap();
                    assert!(
                        observation.entities.iter().any(|entity| {
                            world.entities.iter().any(|(id, unit)| {
                                entity.id == id
                                    && unit.owner == target_spawn.side
                                    && unit.definition == target_def
                            })
                        }),
                        "named raid target must be legally disclosed at tick zero: {name}"
                    );
                }
            }
        }
    }
    assert_eq!(all_paths.len(), 21);
    assert_eq!(target_count, 14);
}

#[test]
fn family_paths_are_disjoint_and_share_one_frozen_catalog() {
    let root = curriculum_root();
    let catalog_bytes = std::fs::read(root.join("inputs/catalog.json")).unwrap();
    let mut family_paths = BTreeSet::new();
    for (split, names) in SPLITS {
        for name in names {
            let path = root.join(split).join(format!("{name}.json"));
            assert!(family_paths.insert(path));
            let config = config(split, name);
            assert_eq!(
                std::fs::read(config.catalog_path.unwrap()).unwrap(),
                catalog_bytes,
                "all partitions use the same immutable synthetic catalog"
            );
        }
    }
    assert_eq!(family_paths.len(), 21);

    let campaign: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("campaign.json")).unwrap()).unwrap();
    for path in campaign["train"]
        .as_array()
        .unwrap()
        .iter()
        .chain(campaign["development"].as_array().unwrap())
    {
        assert!(
            !path.as_str().unwrap().contains("transfer"),
            "transfer families must stay out of training and development"
        );
    }
}
