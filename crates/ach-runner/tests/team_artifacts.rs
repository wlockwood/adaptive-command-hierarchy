//! Pure artifact identity/disclosure regressions. No simulator is started.
#![allow(dead_code)]

#[path = "../src/artifacts.rs"]
mod artifacts;

// write_artifacts is linked for its pure sibling helpers but never executed here.
mod inspector {
    pub(crate) fn payload(
        _: &ach_minibar::EpisodeConfig,
        _: ach_minibar::replay::ReplayCapture,
        _: &[ach_core::DecisionRecord],
        _: &ach_minibar::EpisodeSummary,
    ) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        unreachable!("pure artifact tests do not capture native replays")
    }
    pub(crate) fn html(_: &serde_json::Value) -> Result<String, Box<dyn std::error::Error>> {
        unreachable!("pure artifact tests do not export native replays")
    }
}

use ach_core::{team::AllocationPolicy, *};
use ach_minibar::{
    EpisodeConfig,
    team::{ScenarioPlatoon, TeamScenario},
};

fn team_config() -> EpisodeConfig {
    let mut config = EpisodeConfig::default();
    let region = Region {
        center: Point2::new(500.0, 250.0),
        radius: 200.0,
    };
    config.teams[0] = Some(TeamScenario {
        schema_version: 1,
        platoons: [(9, MissionKind::Raid), (17, MissionKind::Defend)]
            .into_iter()
            .map(|(id, mission)| ScenarioPlatoon {
                id: PlatoonId(id),
                settings: BotConfig {
                    mission,
                    platoon_policy: PlatoonPolicy::Coordinated,
                    budget: ResourceAmount::default(),
                    ..Default::default()
                },
                members: vec![format!("member-{id}")],
                target_name: Some(format!("target-{id}")),
                priority: 1,
                objective_region: region,
                assembly_region: region,
                desired_combat_value: 100.0,
            })
            .collect(),
        reserve: vec!["reserve".into()],
        reserve_region: region,
        allocation: AllocationPolicy::ReserveByShortfall,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    });
    config
}

#[test]
fn team_artifacts_identity_is_explicit_and_never_selected_from_unused_bots() {
    let mut config = team_config();
    assert_eq!(
        artifacts::execution_identity(&config),
        (
            "adaptive-command-hierarchy-team-v1",
            "deterministic-team-platoons-v1"
        )
    );
    config.bots[0].combat_execution = CombatExecution::Synchronized;
    config.bots[0].platoon_policy = PlatoonPolicy::Learned;
    assert_eq!(
        artifacts::execution_identity(&config),
        (
            "adaptive-command-hierarchy-team-v1",
            "deterministic-team-platoons-v1"
        )
    );
}

#[test]
fn team_artifacts_legacy_omission_preserves_configuration_identity_bytes() {
    let omitted = EpisodeConfig::default();
    let mut explicit = omitted.clone();
    explicit.teams = [None, None];
    let (bundle, executor) = artifacts::execution_identity(&omitted);
    assert_eq!(
        (bundle, executor),
        (
            "scripted-poc-v2",
            "deterministic-five-modes-geometric-flanks-v10"
        )
    );
    assert_eq!(
        artifacts::configuration_identity_bytes(&omitted, 2, executor).unwrap(),
        serde_json::to_vec(&(executor, &omitted)).unwrap()
    );
    assert_eq!(
        artifacts::configuration_identity_bytes(&explicit, 2, executor).unwrap(),
        artifacts::configuration_identity_bytes(&omitted, 2, executor).unwrap()
    );
    assert!(
        serde_json::to_value(&omitted)
            .unwrap()
            .get("teams")
            .is_none()
    );
}

#[test]
fn team_artifacts_bind_allocation_membership_objectives_and_child_settings() {
    let base = team_config();
    let bytes = artifacts::configuration_identity_bytes(&base, 2, "same").unwrap();
    for change in 0..5 {
        let mut changed = base.clone();
        let team = changed.teams[0].as_mut().unwrap();
        match change {
            0 => team.allocation = AllocationPolicy::Fixed,
            1 => team.platoons[0].members[0] = "another-member".into(),
            2 => team.platoons[0].target_name = Some("another-target".into()),
            3 => team.platoons[1].settings.platoon_policy = PlatoonPolicy::Direct,
            _ => team.platoons[0].desired_combat_value = 200.0,
        }
        assert_ne!(
            bytes,
            artifacts::configuration_identity_bytes(&changed, 2, "same").unwrap(),
            "unbound team setting {change}"
        );
    }
}

#[test]
fn team_artifacts_ignore_unused_bot_overrides_and_scope_actual_child_disclosures() {
    let mut config = team_config();
    config.bots[0].surround_transit = SurroundTransit::Separated;
    config.bots[0].shared_fire_target = SharedFireTarget::CurrentCombatFocus;
    config.bots[0].idle_arc_alignment = true;
    config.bots[0].terrain_navigation = TerrainNavigation::Safer;
    assert!(artifacts::motion_overrides(&config).is_empty());
    assert!(artifacts::fire_target_overrides(&config).is_empty());
    assert!(artifacts::idle_arc_alignment_overrides(&config).is_empty());
    assert!(artifacts::terrain_navigation_overrides(&config).is_empty());
    config.teams[0].as_mut().unwrap().platoons[1]
        .settings
        .surround_transit = SurroundTransit::Separated;
    config.bots[1].surround_transit = SurroundTransit::Separated;
    let rows = artifacts::motion_overrides(&config);
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .any(|row| row["side"] == 0 && row["platoon"] == 17)
    );
    assert!(
        rows.iter()
            .any(|row| row["side"] == 1 && row.get("platoon").is_none())
    );
}

#[test]
fn team_artifacts_external_bytes_are_bound_even_when_paths_are_unchanged() {
    let root = std::env::temp_dir().join(format!(
        "ach-team-artifact-hashes-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let mut config = team_config();
    config.map_path = Some(root.join("map.json"));
    config.catalog_path = Some(root.join("catalog.json"));
    std::fs::write(config.map_path.as_ref().unwrap(), b"map-v1").unwrap();
    std::fs::write(config.catalog_path.as_ref().unwrap(), b"catalog-v1").unwrap();
    let initial = artifacts::configuration_identity_bytes(&config, 2, "same").unwrap();
    std::fs::write(config.map_path.as_ref().unwrap(), b"map-v2").unwrap();
    let changed_map = artifacts::configuration_identity_bytes(&config, 2, "same").unwrap();
    assert_ne!(
        initial, changed_map,
        "external map bytes must enter team identity"
    );
    std::fs::write(config.catalog_path.as_ref().unwrap(), b"catalog-v2").unwrap();
    let final_bytes = artifacts::configuration_identity_bytes(&config, 2, "same").unwrap();
    assert_ne!(
        changed_map, final_bytes,
        "external catalog bytes must enter team identity"
    );
    let map_hash = artifacts::fingerprint(b"map-v2");
    let catalog_hash = artifacts::fingerprint(b"catalog-v2");
    std::fs::remove_file(config.map_path.as_ref().unwrap()).unwrap();
    std::fs::remove_file(config.catalog_path.as_ref().unwrap()).unwrap();
    std::fs::remove_dir(root).unwrap();
    assert_eq!(
        final_bytes,
        artifacts::configuration_identity_bytes_with_sources(
            &config,
            2,
            "same",
            Some(catalog_hash),
            Some(map_hash)
        )
        .unwrap()
    );
    assert!(
        artifacts::configuration_identity_bytes(&config, 2, "same").is_err(),
        "missing original sources must not silently hash as absent"
    );
}

#[test]
fn team_artifacts_effective_disclosure_preserves_child_policy_and_declared_configuration() {
    let legacy = EpisodeConfig::default();
    assert!(artifacts::team_disclosure(&legacy).unwrap().is_none());
    assert_eq!(
        artifacts::configuration_identity_bytes_with_sources(
            &legacy,
            2,
            "legacy",
            Some("ignored".into()),
            Some("ignored".into())
        )
        .unwrap(),
        serde_json::to_vec(&("legacy", &legacy)).unwrap()
    );
    let mut config = team_config();
    config.bots[0].platoon_policy = PlatoonPolicy::Learned;
    config.teams[0].as_mut().unwrap().platoons[1]
        .settings
        .platoon_policy = PlatoonPolicy::Direct;
    let disclosure = artifacts::team_disclosure(&config).unwrap().unwrap();
    assert_eq!(
        disclosure["inactive_legacy_bot_sides"],
        serde_json::json!([0])
    );
    assert_eq!(disclosure["platoons"][0]["side"], 0);
    assert_eq!(disclosure["platoons"][0]["platoon"], 9);
    assert_eq!(
        disclosure["platoons"][0]["scenario_settings"]["platoon_policy"],
        "coordinated"
    );
    assert_eq!(
        disclosure["platoons"][1]["scenario_settings"]["platoon_policy"],
        "direct"
    );
    assert_eq!(disclosure["teams"][0]["allocation"], "reserve_by_shortfall");
    assert_eq!(
        disclosure["teams"][0]["reserve"],
        serde_json::json!(["reserve"])
    );
    let effective: EpisodeConfig =
        serde_json::from_value(artifacts::effective_configuration(&config).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&effective).unwrap(),
        serde_json::to_value(&config).unwrap()
    );
}

#[test]
fn team_artifacts_referee_extensions_retain_independent_results_and_omit_legacy_extras() {
    let mission = MissionOrder::new(
        MissionId(88),
        3,
        MissionKind::Raid,
        Tick(0),
        Tick(20),
        team_config().teams[0].as_ref().unwrap().reserve_region,
    );
    let summary: ach_minibar::EpisodeSummary = serde_json::from_value(serde_json::json!({
        "schema_version":1,"name":"pure","seed":7,"ticks":20,"terminated":false,"truncated":true,"outcomes":[],
        "platoon_outcomes":[{"side":0,"platoon":9,"mission":mission,"success":true,"objective_success_tick":5,"actor_completed":false,"actor_status":"blocked","actor_reason":null,"surviving_units":2,"losses":3,"lost_resources":{"metal":40,"energy":60}}],
        "team_outcomes":[{"side":0,"success":false,"actor_completed":false,"surviving_units":2,"losses":4,"reserve_losses":1,"economy":{"metal_generated":1,"energy_generated":2,"metal_spent":0,"energy_spent":0,"metal_overflow":0,"energy_overflow":0,"metal_stored":1,"energy_stored":2,"idle_builder_seconds":0,"stalled_build_power_seconds":0},"combat_value":{"initial":{"metal":80,"energy":120},"lost":{"metal":40,"energy":60},"surviving":{"metal":40,"energy":60},"minimum_initial_unit_value":10}}],
        "issued_actions":0,"proposed":0,"suppressed":0,"rejected":0,"completion_disagreements":1,"tiers":{}
    })).unwrap();
    let mut result = ach_minibar::EpisodeResult {
        summary,
        objective_success_ticks: [None, None],
        decisions: vec![],
        state_hashes: vec![(0, 123)],
        actions: vec![],
        jobs: vec![],
        profile: Default::default(),
    };
    let value = artifacts::referee_evidence(&result);
    assert_eq!(value["platoon_outcomes"][0]["objective_success_tick"], 5);
    assert_eq!(value["platoon_outcomes"][0]["mission"]["revision"], 3);
    assert_eq!(value["platoon_outcomes"][0]["actor_completed"], false);
    assert_eq!(value["team_outcomes"][0]["losses"], 4);
    assert!(value["platoon_outcomes"][0].get("economy").is_none());
    result.summary.platoon_outcomes.clear();
    result.summary.team_outcomes.clear();
    assert_eq!(
        artifacts::referee_evidence(&result),
        serde_json::json!({"view":"referee_truth","state_hashes":[[0,123]],"outcomes":[],"jobs":[]})
    );
}

#[test]
fn team_artifacts_inert_child_action_mask_does_not_describe_its_siblings() {
    let mut config = team_config();
    config.teams[0].as_mut().unwrap().platoons[0]
        .settings
        .platoon_policy = PlatoonPolicy::Learned;
    config.teams[0].as_mut().unwrap().platoons[1]
        .settings
        .raid_plan_mask = RaidPlanMask::NoScreen;
    let rows = artifacts::action_set_overrides(&config);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["platoon"], 17);
    assert_eq!(rows[0]["active"], false);
    assert!(
        !rows[0]["weights"].as_str().unwrap().contains("this side"),
        "a fixed child's mask cannot deny its learned sibling"
    );
    assert!(!rows[0]["scope"].as_str().unwrap().contains("this side"));
}
