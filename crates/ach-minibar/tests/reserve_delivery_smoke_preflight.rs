//! Pure source/catalog/map/TeamRuntime preflight. Constructs zero engine Worlds.
use ach_core::{team::*, *};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use std::{collections::BTreeMap, path::PathBuf};

#[test]
fn legacy_nominal_source_prepares_but_missing_static_footprints_refuse_delivery() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join("crates/ach-minibar/tests/fixtures/reserve-delivery/legacy-scenario.json");
    let mut config: EpisodeConfig = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    config.catalog_path = config.catalog_path.map(|path| root.join(path));
    config.map_path = config.map_path.map(|path| root.join(path));
    config.validate().unwrap();
    // PreparedEpisode loads immutable source/catalog/terrain; its constructor does not build a World.
    let _prepared = PreparedEpisode::new(&config).unwrap();
    let catalog = minibar::catalog::load_catalog(config.catalog_path.as_ref().unwrap()).unwrap();
    let json = std::fs::read_to_string(config.map_path.as_ref().unwrap()).unwrap();
    let (source, _) = minibar::MapSource::from_json(&json, Default::default()).unwrap();
    let map = minibar::CompiledMap::compile(source).unwrap();
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), config.map_size);
    snapshot.resources = config.starting_resources;
    snapshot.known_terrain = Some(ach_minibar::terrain_knowledge::from_compiled_map(&map).unwrap());
    snapshot.known_static_blockers = Some(
        ach_minibar::terrain_knowledge::static_blocker_inventory(&map),
    );
    assert_eq!(
        snapshot.known_static_blockers.as_ref().unwrap().kind(),
        static_blockers::InventoryKind::KnownEmpty
    );
    let mut names = BTreeMap::new();
    for (index, spawn) in config.spawns.iter().enumerate() {
        let id = UnitId(index as u64 + 1);
        names.insert(spawn.name.clone().unwrap(), (spawn.side, id));
        if spawn.side != 0 {
            continue;
        }
        let definition = &catalog.units[&spawn.definition];
        let profile = ach_minibar::observation::profile(definition);
        if profile.role == UnitRole::Combat {
            assert!(!profile.combat.primary_ballistic);
            assert!(
                profile.combat.range_envelope.is_none(),
                "legacy fixture retains its historical nominal metadata"
            );
            snapshot
                .own_movement_classes
                .insert(id, definition.strategic.movement_class.clone().unwrap());
        }
        snapshot.units.push(OwnUnit {
            id,
            definition: spawn.definition.clone(),
            position: spawn.position,
            health: definition.health,
            max_health: definition.health,
            active: true,
            role: profile.role,
            range: profile.range,
            speed: profile.speed,
        });
        snapshot.profiles.insert(spawn.definition.clone(), profile);
    }
    snapshot.validate().unwrap();
    let resolved = config.teams[0]
        .as_ref()
        .unwrap()
        .resolve(&names, &snapshot)
        .unwrap();
    assert_eq!(resolved.allocation, AllocationPolicy::ReserveByDeliveryV1);
    let mut runtime = TeamRuntime::new(resolved).unwrap();
    let step = runtime.step(&snapshot, &Default::default()).unwrap();
    let report = step.decision.reserve_delivery.unwrap();
    // The actual legacy adapter does not enrich static footprints for this
    // nominal-only catalog. Its historical native receipt stays unchanged;
    // current D3 must not invent those missing facts to repeat its admission.
    assert_eq!(report.admitted_this_tick, 0, "{report:?}");
    assert_eq!(report.transfers, 0);
    assert!(report.episodes.is_empty());
    assert!(
        report
            .defers
            .iter()
            .any(|d| d.reason == "movement_facts_unknown")
    );
    assert!(step.decision.transfers.is_empty());
    // Ordinary unassigned-reserve Hold commands are independent of delivery.
    // They retain the original epoch and carry no recipient mission authority.
    assert!(
        step.commands
            .iter()
            .filter(|c| c.command.unit() == names["reserve"].1)
            .all(|c| c.epoch == 1 && c.mission.is_none())
    );
    // Missing movement classes remain an independent refusal.
    let mut unknown = snapshot;
    unknown.own_movement_classes.remove(&names["reserve"].1);
    let resolved = config.teams[0]
        .as_ref()
        .unwrap()
        .resolve(&names, &unknown)
        .unwrap();
    let step = TeamRuntime::new(resolved)
        .unwrap()
        .step(&unknown, &Default::default())
        .unwrap();
    assert_eq!(step.decision.reserve_delivery.unwrap().transfers, 0);
}
