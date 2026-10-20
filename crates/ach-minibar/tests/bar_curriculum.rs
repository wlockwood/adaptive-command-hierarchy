use ach_core::{MissionKind, UnitRole};
use ach_minibar::{EpisodeConfig, PreparedEpisode, actor_snapshot, build_world};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-platoon-curriculum")
}

fn document(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(root().join(name)).unwrap()).unwrap()
}

fn scenario(path: &str) -> EpisodeConfig {
    let path = root().join(path);
    let mut c: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    c.catalog_path = c.catalog_path.map(|p| path.parent().unwrap().join(p));
    c.map_path = c.map_path.map(|p| path.parent().unwrap().join(p));
    c
}

#[test]
fn real_roles_retain_weapon_and_movement_differences_in_native_observations() {
    let catalog = document("inputs/catalog.json");
    let u = &catalog["unit_catalog"];
    assert_eq!(u["armart"]["health"], 620.0);
    assert_eq!(u["armart"]["simulation"]["max_speed"], 54);
    let artillery = &u["armart"]["simulation"]["weapons"][0];
    assert_eq!(artillery["range"], 710.0);
    assert_eq!(artillery["damage"], 182.0);
    assert_eq!(artillery["reload"], 4.3);
    assert_eq!(artillery["hitscan"], false);
    assert_eq!(artillery["high_trajectory"], true);
    assert_eq!(artillery["area_of_effect"], 37.5);
    assert_eq!(u["armpw"]["simulation"]["weapons"][0]["burst"], 3);
    assert_eq!(u["armwar"]["health"], 1590.0);
    assert_eq!(u["armflash"]["simulation"]["max_speed"], 101);
    assert_eq!(u["armlab"]["health"], 2900.0);
    assert_ne!(u["armart"]["metal_cost"], u["armpw"]["metal_cost"]);
    let mut c = scenario("training/raid-open-road.json");
    c.spawns.clear();
    c.mission_targets = [None, None];
    for (i, name) in [
        "armpw", "armflash", "armrock", "armwar", "armart", "armflea", "armlab",
    ]
    .iter()
    .enumerate()
    {
        c.spawns.push(ach_minibar::SpawnConfig {
            name: None,
            side: 0,
            definition: (*name).into(),
            position: ach_core::Point2::new(150.0 + i as f32 * 180.0, 300.0),
            health_fraction: 1.0,
        });
    }
    c.spawns.push(ach_minibar::SpawnConfig {
        name: None,
        side: 1,
        definition: "armpw".into(),
        position: ach_core::Point2::new(2500.0, 1000.0),
        health_fraction: 1.0,
    });
    let world = build_world(&c).unwrap();
    let s = actor_snapshot(&world, 0).unwrap();
    let art = s.units.iter().find(|v| v.definition == "armart").unwrap();
    let guard = s.units.iter().find(|v| v.definition == "armwar").unwrap();
    assert_eq!(
        (art.health, art.max_health, art.speed, art.range),
        (620.0, 620.0, 54.0, 710.0)
    );
    assert_eq!(guard.max_health, 1590.0);
    assert_eq!(guard.range, 325.0);
    assert!(art.max_health < guard.max_health && art.range > guard.range);
    assert_eq!(
        s.units
            .iter()
            .find(|v| v.definition == "armlab")
            .unwrap()
            .role,
        UnitRole::Factory
    );
    let pawn = world
        .catalog
        .get(world.catalog.id("armpw").unwrap())
        .unwrap();
    let artillery = world
        .catalog
        .get(world.catalog.id("armart").unwrap())
        .unwrap();
    assert_eq!(pawn.weapons[0].burst, 3);
    assert!(!artillery.weapons[0].hitscan);
    assert_eq!(artillery.weapons[0].reload, 4.3);
    assert!(artillery.weapons[0].projectile_speed > 0.0);
}

#[test]
fn source_backed_families_run_without_sensor_boosts_or_rejected_orders() {
    let campaign = document("campaign-hidden8-seed1.json");
    let train = campaign["train"].as_array().unwrap();
    let dev = campaign["development"].as_array().unwrap();
    assert!(train.iter().all(|p| !dev.contains(p)));
    let provenance = document("provenance.json");
    assert_eq!(provenance["mcp_freshness"]["up_to_date"], true);
    for case in provenance["cases"].as_array().unwrap() {
        let path = case["path"].as_str().unwrap();
        let c = scenario(path);
        assert!(
            c.sensors
                .iter()
                .all(|sensor| sensor.sight == 0.0 && sensor.radar == 0.0)
        );
        let prepared = PreparedEpisode::new(&c).unwrap();
        let metrics = prepared
            .run_metrics(&c)
            .unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(metrics.summary.rejected, 0, "{path}");
        assert!(prepared.initial_combat_count(&c, 0).unwrap() >= 4);
        assert!(c.bots.iter().all(|b| b.product == "armpw"));
        if c.bots.iter().any(|b| b.mission == MissionKind::Raid) {
            assert!(
                c.spawns.iter().any(|s| s.definition == "armflea"),
                "legal reconnaissance: {path}"
            );
        }
    }
}

#[test]
fn bar_force_physically_approaches_and_engages_on_the_imported_movement_layers() {
    let mut c = scenario("training/raid-open-road.json");
    c.seed = 7;
    let run = ach_minibar::run_episode(&c).unwrap();
    let early_actions: Vec<_> = run
        .actions
        .iter()
        .filter(|a| a.apply_at_tick < 150)
        .cloned()
        .collect();
    let replay =
        ach_minibar::replay::capture_replay(&c, &early_actions, &run.state_hashes[..150]).unwrap();
    let start = &replay.frames.first().unwrap().actors[0].units;
    let end = &replay.frames.last().unwrap().actors[0].units;
    let advanced = start
        .iter()
        .filter(|unit| {
            end.iter()
                .find(|other| other.id == unit.id)
                .is_some_and(|other| unit.position.distance(other.position) > 100.0)
        })
        .count();
    assert!(
        advanced >= 2,
        "orders accepted on a map with missing movement classes can leave every unit stationary"
    );
    assert!(
        run.summary
            .outcomes
            .iter()
            .any(|outcome| outcome.losses > 0)
    );
    assert!(
        run.summary.outcomes[0]
            .raid_target_damage_fraction
            .unwrap_or(0.0)
            > 0.0
    );
    assert_eq!(run.summary.rejected, 0);
}
