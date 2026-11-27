//! ACH-867: the opt-in `raid_plan_mask: "no_screen"` setting must not block
//! standard preparation or fixed baselines. `prepare_cases` builds each
//! `PreparedEpisode` from the authoring template (a non-Learned policy) before
//! any model is injected, and `evaluate_baselines` clones that template with a
//! fixed policy while retaining the setting.

#[path = "support/research_config.rs"]
mod research_config;

use ach_core::{MissionKind, PlatoonPolicy, RaidPlanMask, Tick, platoon_policy::PolicyTeacher};
use ach_minibar::EpisodeConfig;
use ach_train::gradient_training::{self, GradientAlgorithm, GradientTrainingConfig};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn fresh_ppo_preparation_and_fixed_baselines_accept_no_screen_on_coordinated_templates() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root: PathBuf =
        std::env::temp_dir().join(format!("ach-raid-mask-prep-{}-{nonce}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    for (name, seed) in [("train", 7), ("development", 11)] {
        let mut episode = EpisodeConfig {
            name: name.into(),
            seed,
            max_ticks: 20,
            ..EpisodeConfig::default()
        };
        for bot in &mut episode.bots {
            bot.deadline = Tick(12);
            bot.expires = Tick(20);
        }
        // The original authoring template: a fixed Coordinated policy, with
        // the opt-in carried on the side that will later be trained.
        episode.bots[0].mission = MissionKind::Raid;
        episode.bots[0].platoon_policy = PlatoonPolicy::Coordinated;
        episode.bots[0].raid_plan_mask = RaidPlanMask::NoScreen;
        fs::write(
            root.join(format!("{name}.json")),
            serde_json::to_vec(&episode).unwrap(),
        )
        .unwrap();
    }
    let on_disk: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("train.json")).unwrap()).unwrap();
    assert_eq!(on_disk["bots"][0]["raid_plan_mask"], "no_screen");
    assert_eq!(on_disk["bots"][0]["platoon_policy"], "coordinated");

    let config = GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        train: vec!["train.json".into()],
        development: vec!["development.json".into()],
        seeds: vec![7],
        development_seeds: vec![11],
        workers: 1,
        seed: 19,
        hidden: 2,
        iterations: 1,
        epochs: 1,
        batch_size: 16,
        learning_rate: 0.01,
        critic_learning_rate: 0.01,
        teacher: PolicyTeacher::Coordinated,
        ..GradientTrainingConfig::default()
    };
    let config_path = root.join("gradient.json");
    fs::write(&config_path, serde_json::to_vec_pretty(&research_config::wire(&config)).unwrap()).unwrap();

    // Fresh preparation (templates -> PreparedEpisode::new), fixed-policy
    // baseline evaluation, and one tiny PPO iteration must all succeed.
    let output = root.join("run");
    gradient_training::run_new(&config_path, &output, Some(1))
        .expect("no_screen on a Coordinated template must not block preparation or baselines");

    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("report.json")).unwrap()).unwrap();
    let names: Vec<_> = report["baselines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["policy"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "legacy",
            "coordinated",
            "direct",
            "screen",
            "pincer",
            "regroup"
        ]
    );
    for baseline in report["baselines"].as_array().unwrap() {
        assert!(baseline["stats"]["episodes"].as_u64().unwrap() > 0);
        assert_eq!(baseline["stats"]["invalid_episodes"], 0);
    }
    let checkpoint: serde_json::Value =
        serde_json::from_slice(&fs::read(output.join("checkpoint.json")).unwrap()).unwrap();
    assert_eq!(checkpoint["completed_iterations"], 1);
    let _ = fs::remove_dir_all(root);
}
