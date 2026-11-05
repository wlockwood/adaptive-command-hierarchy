//! Runtime integration of opt-in defense/withdrawal, not just module geometry.
use ach_core::{
    BotConfig, CombatExecution, HierarchyBot, PlatoonPolicy,
    brains::{active_defense::ActiveDefenseMode, orderly_withdrawal::OrderlyWithdrawalMode},
};
use ach_minibar::{EpisodeConfig, run_episode};
use std::path::PathBuf;

fn scenario(bundle: &str, file: &str) -> EpisodeConfig {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(bundle);
    let mut config: EpisodeConfig =
        serde_json::from_slice(&std::fs::read(root.join("development").join(file)).unwrap())
            .unwrap();
    config.catalog_path = Some(root.join("inputs/catalog.json"));
    config.map_path = Some(root.join("inputs/map.json"));
    config
}

#[test]
fn coordination_defaults_omit_new_fields_and_require_coordinated_safety() {
    let config = BotConfig::default();
    let encoded = serde_json::to_value(&config).unwrap();
    assert!(encoded.get("active_defense").is_none());
    assert!(encoded.get("orderly_withdrawal").is_none());
    let explicit: BotConfig = serde_json::from_value(serde_json::json!({
        "active_defense":"off", "orderly_withdrawal":"legacy"
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(explicit).unwrap(), encoded);
    for config in [
        BotConfig {
            active_defense: ActiveDefenseMode::Patrol,
            ..Default::default()
        },
        BotConfig {
            orderly_withdrawal: OrderlyWithdrawalMode::Escorted,
            ..Default::default()
        },
        BotConfig {
            active_defense: ActiveDefenseMode::Patrol,
            platoon_policy: PlatoonPolicy::Coordinated,
            combat_execution: CombatExecution::Historical,
            ..Default::default()
        },
    ] {
        assert!(HierarchyBot::new(config).is_err());
    }
}

#[test]
fn defense_hook_uses_mobile_roster_and_stops_after_deadline() {
    let mut config = scenario("bar-radar-defense", "defend-offset-yard-radar.json");
    config.bots[0].active_defense = ActiveDefenseMode::Patrol;
    config.bots[0].deadline = ach_core::Tick(90);
    config.bots[0].expires = ach_core::Tick(120);
    config.max_ticks = 150;
    let result = run_episode(&config).unwrap();
    assert_eq!(result.summary.rejected, 0);
    let records: Vec<_> = result.decisions.iter().filter(|d| d.side == 0).collect();
    let mut count = 0;
    for record in records {
        for event in record.events.iter().filter(|e| e.event == "active_defense") {
            assert!(
                record.tick.0 < 90,
                "terminal mission must not keep patrolling"
            );
            let jobs: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
            assert_eq!(jobs.as_array().unwrap().len(), 5, "tower/base excluded");
            count += 1;
        }
    }
    assert!(
        count > 0,
        "runtime must actually invoke the movement adapter"
    );
}

#[test]
fn no_contact_defense_uses_parent_home_axis_for_support_stations() {
    let mut config = scenario(
        "bar-extended-platoons",
        "defend-offset-yard-mixed-raid.json",
    );
    config.bots[0].active_defense = ActiveDefenseMode::Patrol;
    config.max_ticks = 15;
    let result = run_episode(&config).unwrap();
    let initial = result.decisions.iter().find(|d| d.side == 0).unwrap();
    let event = initial
        .events
        .iter()
        .find(|e| e.event == "active_defense")
        .unwrap();
    let jobs: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
    let support: Vec<_> = jobs
        .as_array()
        .unwrap()
        .iter()
        .filter(|job| job["job"] == "support")
        .collect();
    assert_eq!(support.len(), 2);
    // Parent rally is east of the protected factory: the exposed frontage
    // is west, independent of undisclosed enemy spawn positions.
    let asset_x = config
        .spawns
        .iter()
        .find(|s| s.name.as_deref() == Some("home-asset"))
        .unwrap()
        .position
        .x;
    assert!(
        support
            .iter()
            .all(|job| job["requested_station"]["x"].as_f64().unwrap() < f64::from(asset_x))
    );
}

#[test]
fn withdrawal_hook_aggregates_all_squads_before_assigning_roles() {
    let mut config = scenario(
        "bar-extended-platoons",
        "withdraw-spread-pursued-column.json",
    );
    config.bots[0].orderly_withdrawal = OrderlyWithdrawalMode::Escorted;
    config.max_ticks = 120;
    let result = run_episode(&config).unwrap();
    assert_eq!(result.summary.rejected, 0);
    let reports: Vec<serde_json::Value> = result
        .decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| &d.events)
        .filter(|e| e.event == "orderly_withdrawal")
        .map(|e| serde_json::from_str(&e.detail).unwrap())
        .collect();
    assert!(!reports.is_empty());
    let roles = reports[0]["roles"].as_object().unwrap();
    assert_eq!(roles.len(), 5, "full roster, not one two-unit squad");
    assert_eq!(roles.values().filter(|r| **r == "protected").count(), 1);
    assert_eq!(roles.values().filter(|r| **r == "escort").count(), 1);
    assert_eq!(roles.values().filter(|r| **r == "screen").count(), 2);
}
