//! Native bank/storage contract: capacity is an explicit opt-in scenario fact.
use ach_core::{ResourceAmount, Tick};
use ach_minibar::{EpisodeConfig, PreparedEpisode, build_world};

fn quiet_config(bank: ResourceAmount) -> EpisodeConfig {
    let mut c = EpisodeConfig {
        max_ticks: 1,
        starting_resources: bank,
        ..Default::default()
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(1);
        bot.expires = Tick(2);
    }
    c
}
fn with_capacity(c: EpisodeConfig, capacity: ResourceAmount) -> EpisodeConfig {
    let mut json = serde_json::to_value(c).unwrap();
    json["base_storage"] = serde_json::to_value(capacity).unwrap();
    serde_json::from_value(json).expect("explicit scenario storage must be accepted")
}
fn assert_initial_and_one_tick(
    c: &EpisodeConfig,
    expected: ResourceAmount,
    capacity: ResourceAmount,
) {
    let world = build_world(c).unwrap();
    for team in &world.teams {
        assert_eq!(team.starting_resources.metal, expected.metal);
        assert_eq!(team.starting_resources.energy, expected.energy);
        assert_eq!(team.base_storage.metal, capacity.metal);
        assert_eq!(team.base_storage.energy, capacity.energy);
    }
    let metrics = PreparedEpisode::new(c).unwrap().run_metrics(c).unwrap();
    for outcome in &metrics.summary.outcomes {
        let economy = outcome.economy.as_ref().unwrap();
        assert_eq!(economy.metal_stored, expected.metal);
        assert_eq!(economy.energy_stored, expected.energy);
        assert_eq!(economy.metal_generated, 0.0);
        assert_eq!(economy.energy_generated, 0.0);
        assert_eq!(economy.metal_spent, 0.0);
        assert_eq!(economy.energy_spent, 0.0);
    }
}
#[test]
fn explicit_capacity_preserves_a_large_requested_native_bank() {
    let bank = ResourceAmount::new(2500.0, 100000.0);
    let c = with_capacity(quiet_config(bank), bank);
    assert_initial_and_one_tick(&c, bank, bank);
}
#[test]
fn omitted_capacity_preserves_legacy_clamping_and_default_bank() {
    let default_bank = ResourceAmount::new(1000.0, 1000.0);
    for bank in [default_bank, ResourceAmount::new(2500.0, 100000.0)] {
        let c = quiet_config(bank);
        assert!(
            serde_json::to_value(&c)
                .unwrap()
                .get("base_storage")
                .is_none()
        );
        assert_initial_and_one_tick(&c, default_bank, default_bank);
    }
}
#[test]
fn below_capacity_bank_is_not_filled_and_each_resource_clamps_independently() {
    let legacy_capacity = ResourceAmount::new(1000.0, 1000.0);
    assert_initial_and_one_tick(
        &quiet_config(ResourceAmount::new(250.0, 450.0)),
        ResourceAmount::new(250.0, 450.0),
        legacy_capacity,
    );
    let capacity = ResourceAmount::new(300.0, 2000.0);
    let c = with_capacity(quiet_config(ResourceAmount::new(500.0, 1500.0)), capacity);
    assert_initial_and_one_tick(&c, ResourceAmount::new(300.0, 1500.0), capacity);
}
#[test]
fn explicit_storage_rejects_negative_and_nonfinite_components() {
    for capacity in [
        ResourceAmount::new(-1.0, 1000.0),
        ResourceAmount::new(1000.0, -1.0),
    ] {
        let c = with_capacity(quiet_config(ResourceAmount::new(1000.0, 1000.0)), capacity);
        assert!(c.validate().is_err());
        assert!(build_world(&c).is_err());
    }
    let mut c = with_capacity(
        quiet_config(ResourceAmount::new(1000.0, 1000.0)),
        ResourceAmount::new(1000.0, 1000.0),
    );
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        c.base_storage = Some(ResourceAmount::new(value, 1000.0));
        assert!(c.validate().is_err());
        c.base_storage = Some(ResourceAmount::new(1000.0, value));
        assert!(c.validate().is_err());
    }
}

#[test]
fn illustrative_expensive_weapon_spends_more_than_legacy_storage_through_native_combat() {
    // This deliberately synthetic weapon isolates funding, not BAR combat balance.
    // Loading it through EpisodeConfig and stepping the real tactical kernel
    // exercises the adapter's finite native weapon-energy budget bridge.
    let path = std::env::temp_dir().join(format!(
        "ach-storage-shots-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    struct RemoveFile(std::path::PathBuf);
    impl Drop for RemoveFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _cleanup = RemoveFile(path.clone());
    let gun = minibar::WeaponDef {
        name: "illustrative-expensive-laser".into(),
        damage: 1.0,
        range: 200.0,
        reload: 0.1,
        hitscan: true,
        turret: true,
        energy_cost: 600.0,
        ..Default::default()
    };
    let catalog = serde_json::json!({"unit_catalog": {
        "fixture-ranger": {"health":100000,"is_mobile":true,"movement_class":"BOT","sight_distance":500,"simulation":{"radius":5,"max_speed":0,"weapons":[gun]}},
        "fixture-foe": {"health":100000,"is_mobile":true,"movement_class":"BOT","sight_distance":500,"simulation":{"radius":5,"max_speed":0,"weapons":[]}}
    }});
    std::fs::write(&path, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let mut shot_counts = Vec::new();
    for capacity in [None, Some(ResourceAmount::new(1000.0, 3000.0))] {
        let mut c = quiet_config(ResourceAmount::new(1000.0, 3000.0));
        c.base_storage = capacity;
        c.catalog_path = Some(path.clone());
        for bot in &mut c.bots {
            bot.region = ach_core::Region {
                center: ach_core::Point2::new(512.0, 256.0),
                radius: 2000.0,
            };
        }
        c.spawns.truncate(1);
        c.spawns.push(ach_minibar::SpawnConfig {
            name: None,
            side: 1,
            definition: "fixture-foe".into(),
            position: ach_core::Point2::new(300.0, 200.0),
            health_fraction: 1.0,
        });
        let mut world = build_world(&c).unwrap();
        let shooter = world.entities.iter().find(|(_, u)| u.owner == 0).unwrap().0;
        let target = world.entities.iter().find(|(_, u)| u.owner == 1).unwrap().0;
        world.enqueue_action(minibar::QueuedAction {
            side: 0,
            sequence: 1,
            apply_at_tick: world.tick,
            action: minibar::StrategyAction::Attack {
                entities: vec![shooter],
                target: minibar::strategy::AttackTarget::Entity { entity: target },
                mode: minibar::OrderMode::Replace,
            },
        });
        for _ in 0..120 {
            world.step();
        }
        let shots = world.weapon_shot_sequences(shooter).unwrap()[0];
        let spent = world.teams[0].economy.energy.stats.spent;
        assert_eq!(spent, shots as f64 * 600.0);
        assert_eq!(world.teams[0].economy.energy.stats.generated, 0.0);
        shot_counts.push(shots);
    }
    assert_eq!(
        shot_counts,
        vec![1, 5],
        "explicit native storage must fund five 600-energy shots rather than one"
    );
}
