use ach_core::*;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

fn config_with_size(size: usize) -> BotConfig {
    serde_json::from_value(json!({ "initial_squad_size": size })).unwrap()
}

fn snapshot(count: usize) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(1024.0, 1024.0));
    snapshot.units = (0..count)
        .map(|i| OwnUnit {
            id: UnitId(i as u64 + 1),
            definition: "fixture".into(),
            position: Point2::new(200.0 + (i % 10) as f32 * 3.0, 200.0 + (i / 10) as f32 * 3.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 120.0,
            speed: 60.0,
        })
        .collect();
    snapshot
}

fn initial_groups(config: BotConfig, count: usize) -> BTreeMap<ControllerId, Vec<UnitId>> {
    let snapshot = snapshot(count);
    let mut bot = HierarchyBot::new(config).unwrap();
    let output = bot.step(&snapshot, &AdapterFeedback::default()).unwrap();
    let mut groups: BTreeMap<ControllerId, Vec<UnitId>> = BTreeMap::new();
    for unit in &snapshot.units {
        let token = bot
            .roster
            .token(unit.id)
            .expect("every combat unit has an owner");
        groups.entry(token.owner).or_default().push(unit.id);
    }
    let reported: BTreeSet<_> = output.decision.squads.iter().map(|r| r.squad).collect();
    assert_eq!(
        reported.len(),
        output.decision.squads.len(),
        "one report per squad"
    );
    assert_eq!(reported.len(), groups.len(), "every owning squad reports");
    for squad in reported {
        assert!(groups.contains_key(&ControllerId(10 + squad.0)));
    }
    groups
}

#[test]
fn initial_sizes_cover_single_small_and_large_forces_with_disjoint_ownership() {
    for count in [1_usize, 7, 100] {
        for size in [1_usize, 2, 3, 7, 16, 32] {
            let groups = initial_groups(config_with_size(size), count);
            assert_eq!(
                groups.len(),
                count.div_ceil(size),
                "count={count}, size={size}"
            );
            let lengths: Vec<_> = groups.values().map(Vec::len).collect();
            assert!(lengths[..lengths.len() - 1].iter().all(|len| *len == size));
            assert_eq!(*lengths.last().unwrap(), (count - 1) % size + 1, "odd tail");
            let assigned: Vec<_> = groups.values().flatten().copied().collect();
            let unique: BTreeSet<_> = assigned.iter().copied().collect();
            assert_eq!(assigned.len(), count);
            assert_eq!(unique, (1..=count as u64).map(UnitId).collect());
        }
    }
}

#[test]
fn omitted_and_explicit_default_keep_identical_serialized_config_and_groups() {
    let default = BotConfig::default();
    let omitted: BotConfig = serde_json::from_value(json!({})).unwrap();
    let explicit = config_with_size(2);
    let canonical = serde_json::to_string(&default).unwrap();
    assert!(!canonical.contains("initial_squad_size"));
    assert_eq!(serde_json::to_string(&omitted).unwrap(), canonical);
    assert_eq!(serde_json::to_string(&explicit).unwrap(), canonical);
    assert_eq!(initial_groups(omitted, 7), initial_groups(explicit, 7));
    let changed = config_with_size(7);
    assert_eq!(
        serde_json::to_value(&changed).unwrap()["initial_squad_size"],
        7
    );
}

#[test]
fn initial_squad_size_rejects_zero_and_above_bound() {
    for size in [0_usize, 33, usize::MAX] {
        assert!(matches!(
            HierarchyBot::new(config_with_size(size)),
            Err(CoreError::InvalidInput)
        ));
    }
    for size in [1_usize, 32] {
        assert!(HierarchyBot::new(config_with_size(size)).is_ok());
    }
}
