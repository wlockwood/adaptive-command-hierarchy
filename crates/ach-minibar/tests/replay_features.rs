use ach_core::Point2;
use ach_minibar::replay::{
    FeatureFootprint, FeatureHealthBasis, FeatureKind, FeatureRemovalCause, ReplayCapture,
    capture_replay,
};
use ach_minibar::{EpisodeConfig, build_world, replay_actions, run_episode};
use minibar::{EntityId, EntityRole};
use std::path::Path;

const ROOT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/cover-destruction"
);

fn cover_config() -> EpisodeConfig {
    let root = Path::new(ROOT);
    let mut config: EpisodeConfig = serde_json::from_slice(
        &std::fs::read(root.join("cover-destruction.json")).expect("cover fixture exists"),
    )
    .unwrap();
    for path in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        *path = root.join(&*path);
    }
    config
}

/// First native tick at which `id` is absent, found with an independent world
/// and the same polling/action order as `replay_actions`, no capture involved.
fn first_missing_tick(
    config: &EpisodeConfig,
    actions: &[minibar::QueuedAction],
    ticks: u64,
    id: EntityId,
) -> Option<u64> {
    let mut world = build_world(config).unwrap();
    let mut ordered = actions.to_vec();
    ordered.sort_by_key(|a| (a.apply_at_tick, a.side, a.sequence));
    let mut index = 0;
    while world.tick < ticks {
        world.observation(0).unwrap();
        world.observation(1).unwrap();
        while index < ordered.len() && ordered[index].apply_at_tick <= world.tick {
            world.enqueue_action(ordered[index].clone());
            index += 1;
        }
        world.step();
        if world.entities.get(id).is_none() {
            return Some(world.tick);
        }
    }
    None
}

#[test]
fn cover_destruction_replay_matches_every_native_hash_and_records_native_geometry() {
    let config = cover_config();
    let run = run_episode(&config).unwrap();
    // Capture-free reconstruction reproduces every original hash.
    assert_eq!(
        run.state_hashes,
        replay_actions(&config, &run.actions, run.summary.ticks).unwrap()
    );
    // Capture verifies each tick against those same original hashes.
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert_eq!(capture.verified_ticks, run.summary.ticks);

    let world = build_world(&config).unwrap();
    let (cover_id, cover_entity) = world
        .entities
        .iter()
        .find(|(_, e)| e.role == EntityRole::Feature)
        .expect("fixture has native cover");
    assert_eq!(cover_entity.owner, u8::MAX);
    let blocker = &world.map.static_blockers[0];

    let features = capture.neutral_features.as_ref().expect("recorded");
    assert_eq!(features.len(), 1);
    let cover = &features[0];
    assert_eq!(cover.id, cover_id.to_raw().to_string());
    assert_eq!(cover.kind, FeatureKind::MapFeature);
    assert_eq!(cover.definition, "synthetic-cover");
    assert_eq!(cover.native_feature_id, Some(1));
    assert_eq!(cover.position, Point2::new(392.0, 232.0));
    assert_eq!(cover.position, Point2::new(blocker.x, blocker.z));
    assert_eq!(
        cover.footprint,
        Some(FeatureFootprint {
            min_x: 376.0,
            min_z: 208.0,
            max_x: 408.0,
            max_z: 256.0
        })
    );
    assert_eq!(cover.radius, None, "map footprint is not a radius");
    assert_eq!(cover.fire_height, Some(60.0));
    assert_eq!(
        cover.heading, None,
        "captured map features carry no heading"
    );
    assert!(cover.blocks_movement && cover.blocks_fire);
    assert_eq!(cover.health_basis, FeatureHealthBasis::SimulatorProxy);
    assert_eq!(cover.max_health, 1.0);
    assert_eq!(cover.first_tick, 0);
    assert_eq!(cover.health[0].tick, 0);
    assert_eq!(cover.health[0].health, 1.0);

    // The recorded destruction tick equals the independently observed first
    // tick without the entity, and the native destroy event classifies it.
    let removal = cover.removal.as_ref().expect("cover is destroyed");
    assert_eq!(
        Some(removal.tick),
        first_missing_tick(&config, &run.actions, run.summary.ticks, cover_id)
    );
    assert_eq!(removal.cause, FeatureRemovalCause::Destroyed);
    assert!(removal.tick > 0 && removal.tick <= run.summary.ticks);
}

#[test]
fn feature_capture_does_not_change_actions_or_hashes() {
    let config = cover_config();
    let first = run_episode(&config).unwrap();
    let second = run_episode(&config).unwrap();
    assert_eq!(first.state_hashes, second.state_hashes);
    assert_eq!(first.actions, second.actions);
    let a = capture_replay(&config, &first.actions, &first.state_hashes).unwrap();
    let b = capture_replay(&config, &second.actions, &second.state_hashes).unwrap();
    assert_eq!(a, b, "capture is deterministic");
    // Every recorded hash is the original run's, with all actions replayed.
    assert_eq!(a.verified_ticks as usize, first.state_hashes.len());
    let mut tampered = first.state_hashes.clone();
    tampered[10].1 ^= 1;
    assert!(
        capture_replay(&config, &first.actions, &tampered)
            .unwrap_err()
            .to_string()
            .contains("hash mismatch")
    );
}

#[test]
fn neutral_features_never_enter_actor_views_player_units_or_decisions() {
    let config = cover_config();
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    let features = capture.neutral_features.as_ref().unwrap();
    let ids: Vec<&str> = features.iter().map(|f| f.id.as_str()).collect();
    assert!(!ids.is_empty());
    for frame in &capture.frames {
        // Referee units are player-owned only; features have their own list.
        assert!(frame.referee.units.iter().all(|u| u.side < 2));
        assert!(
            frame
                .referee
                .units
                .iter()
                .all(|u| !ids.contains(&u.id.as_str()))
        );
        for actor in &frame.actors {
            assert!(actor.units.iter().all(|u| !ids.contains(&u.id.as_str())));
            assert!(actor.contacts.iter().all(|c| !ids.contains(&c.id.as_str())));
        }
        let text = serde_json::to_string(&frame.actors).unwrap();
        for forbidden in [
            "neutral",
            "synthetic-cover",
            "footprint",
            "removal",
            "feature",
        ] {
            assert!(
                !text.contains(forbidden),
                "{forbidden} leaked into actor view"
            );
        }
        for id in &ids {
            assert!(!text.contains(id));
        }
    }
    // Decision records are the controller-side evidence: no geometry or id.
    let decisions = serde_json::to_string(&run.decisions).unwrap();
    for forbidden in ["synthetic-cover", "footprint", "neutral_features"] {
        assert!(!decisions.contains(forbidden), "{forbidden} in decisions");
    }
    for id in &ids {
        assert!(!decisions.contains(id), "feature id in decisions");
    }
    // The feature list is part of the capture, not of any frame.
    let frame_json = serde_json::to_string(&capture.frames).unwrap();
    assert!(!frame_json.contains("neutral_features"));
}

#[test]
fn feature_set_equals_native_neutral_entities_and_ignores_name_prefixes() {
    let config = cover_config();
    let world = build_world(&config).unwrap();
    let native: Vec<String> = world
        .entities
        .iter()
        .filter(|(_, e)| e.role == EntityRole::Feature && e.owner == u8::MAX)
        .map(|(id, _)| id.to_raw().to_string())
        .collect();
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    let recorded: Vec<String> = capture
        .neutral_features
        .unwrap()
        .into_iter()
        .filter(|f| f.first_tick == 0)
        .map(|f| f.id)
        .collect();
    assert_eq!(recorded, native);
    // Player units never become features, whatever their definition names.
    for (id, entity) in world.entities.iter() {
        if entity.owner < 2 {
            assert!(!recorded.contains(&id.to_raw().to_string()));
            assert_ne!(entity.role, EntityRole::Feature);
        }
    }
}

#[test]
fn old_captures_without_feature_data_remain_readable_and_unrecorded() {
    let config = cover_config();
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    let mut value = serde_json::to_value(&capture).unwrap();
    assert!(value.get("neutral_features").is_some());
    value.as_object_mut().unwrap().remove("neutral_features");
    let old: ReplayCapture = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(old.neutral_features, None, "absent means not recorded");
    assert_eq!(old.frames, capture.frames);
    // Re-serializing an old capture does not invent an empty feature list.
    assert_eq!(serde_json::to_value(&old).unwrap(), value);
    // An explicit empty record stays distinct from an absent one.
    let mut empty = capture.clone();
    empty.neutral_features = Some(Vec::new());
    let round: ReplayCapture =
        serde_json::from_value(serde_json::to_value(&empty).unwrap()).unwrap();
    assert_eq!(round.neutral_features, Some(Vec::new()));
}

#[test]
fn maps_without_features_record_an_empty_set_not_an_unrecorded_one() {
    let config = EpisodeConfig {
        max_ticks: 6,
        ..Default::default()
    };
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert_eq!(capture.neutral_features, Some(Vec::new()));
}

#[test]
fn wrecks_and_heaps_use_native_creation_events_and_catalog_values() {
    // Give every development unit a native corpse chain through the catalog's
    // flat corpse schema, then fight until units die.
    let mut config = cover_config();
    config.max_ticks = 240;
    for bot in &mut config.bots {
        bot.deadline = ach_core::Tick(240);
        bot.expires = ach_core::Tick(300);
    }
    let mut catalog: serde_json::Value =
        serde_json::from_slice(&std::fs::read(config.catalog_path.as_ref().unwrap()).unwrap())
            .unwrap();
    for (name, unit) in catalog["unit_catalog"].as_object_mut().unwrap() {
        unit["corpse"] = format!("{name}-wreck").into();
        unit["corpse_health"] = 40.into();
        unit["corpse_radius"] = 7.into();
        unit["corpse_height"] = 25.into();
        unit["corpse_heap_definition"] = serde_json::json!({
            "name": format!("{name}-heap"), "health": 10, "radius": 3,
            "blocks_movement": false, "blocks_fire": false
        });
    }
    // Make the first unit lethal to the second so the episode kills something.
    catalog["unit_catalog"]["dev-long"]["simulation"]["weapons"][0]["damage"] = 90.into();
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("wreck-lineage-{}.json", std::process::id()));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, serde_json::to_vec(&catalog).unwrap()).unwrap();
    config.catalog_path = Some(path.clone());
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    std::fs::remove_file(&path).ok();
    let features = capture.neutral_features.unwrap();
    let initial_units: Vec<&str> = capture.frames[0]
        .referee
        .units
        .iter()
        .map(|u| u.id.as_str())
        .collect();
    let wrecks: Vec<_> = features
        .iter()
        .filter(|f| f.kind == FeatureKind::Wreck)
        .collect();
    assert!(
        !wrecks.is_empty(),
        "a destroyed unit must leave a native wreck"
    );
    for wreck in wrecks {
        assert_eq!(wreck.definition, "dev-long-wreck");
        assert_eq!(wreck.radius, Some(7.0));
        assert_eq!(wreck.fire_height, Some(25.0));
        assert_eq!(wreck.max_health, 40.0);
        assert_eq!(wreck.health_basis, FeatureHealthBasis::NativeDefinition);
        assert!(wreck.footprint.is_none() && wreck.heading.is_some());
        assert!(wreck.first_tick > 0);
        assert!(initial_units.contains(&wreck.source_entity.as_deref().unwrap()));
        // The source unit left the player list at exactly the wreck's tick.
        let gone = capture.frames.iter().find(|frame| {
            frame.tick >= wreck.first_tick
                && !frame
                    .referee
                    .units
                    .iter()
                    .any(|u| Some(u.id.as_str()) == wreck.source_entity.as_deref())
        });
        assert_eq!(gone.map(|f| f.tick), Some(wreck.first_tick));
    }
    for heap in features.iter().filter(|f| f.kind == FeatureKind::Heap) {
        assert_eq!(heap.definition, "dev-long-heap");
        assert!(
            features
                .iter()
                .any(|f| Some(f.id.as_str()) == heap.source_entity.as_deref()
                    && f.kind == FeatureKind::Wreck
                    && f.removal.as_ref().map(|r| r.tick) == Some(heap.first_tick))
        );
    }
}
