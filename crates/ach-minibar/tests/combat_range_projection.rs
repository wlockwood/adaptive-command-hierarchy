use ach_minibar::{actor_snapshot, fixtures, profile};
use minibar::{
    BuildFacing, ObservationPolicy, Vec2, World, WorldCatalog, WorldConfig,
    range_envelope::RangeModel,
};
use std::sync::Arc;

fn world(enabled: bool) -> World {
    let mut own = fixtures::synthetic_unit("own", 100.0);
    own.movement.collision_mid_y = Some(8.0);
    own.strategic.sight_distance = Some(100.0);
    own.strategic.radar_radius = Some(700.0);
    let mut structure = fixtures::synthetic_unit("structure", 0.0);
    structure.weapons.clear();
    structure.movement.max_speed = 0.0;
    structure.strategic.is_mobile = false;
    structure.movement.collision_mid_y = Some(27.0);
    let unknown = fixtures::synthetic_unit("unknown", 100.0);
    // Unspawned catalog definition opts the model in globally. Its existence
    // never discloses an enemy entity or inserts its profile into actor facts.
    let mut opt_in = fixtures::synthetic_unit("unspawned-opt-in", 100.0);
    if enabled {
        opt_in.weapons[0].range_model = RangeModel::Recoil;
    }
    let catalog = Arc::new(WorldCatalog::new(vec![own, structure, unknown, opt_in]).unwrap());
    let mut world = World::new(
        fixtures::flat_map(1024.0, 512.0),
        catalog.clone(),
        WorldConfig {
            observation_policy: ObservationPolicy::Filtered {
                line_of_sight_range: 100.0,
                radar_range: 700.0,
                radar_position_resolution: 0.0,
                remember_last_seen: false,
            },
            ..Default::default()
        },
    )
    .unwrap();
    for (name, side, x) in [
        ("own", 0, 100.0),
        ("structure", 1, 150.0),
        ("unknown", 1, 600.0),
    ] {
        world
            .spawn_active(
                side,
                catalog.id(name).unwrap(),
                Vec2::new(x, 100.0),
                BuildFacing::South,
            )
            .unwrap();
    }
    world
}

#[test]
fn globally_opted_catalog_projects_aim_offsets_for_only_legal_known_profiles() {
    let world = world(true);
    let snapshot = actor_snapshot(&world, 0).unwrap();
    assert_eq!(snapshot.profiles["own"].combat.aim_height, Some(8.0));
    assert_eq!(snapshot.profiles["structure"].combat.aim_height, Some(27.0));
    assert_eq!(snapshot.profiles["structure"].combat.range_envelope, None);
    assert!(!snapshot.profiles.contains_key("unspawned-opt-in"));
    assert!(!snapshot.profiles.contains_key("unknown"));
    let unknown = snapshot
        .contacts
        .iter()
        .find(|contact| contact.identity.is_none())
        .unwrap();
    assert!(snapshot.profile_for_contact(unknown).is_none());
}

#[test]
fn nominal_catalog_profiles_keep_exact_legacy_projection_serialization() {
    let world = world(false);
    let snapshot = actor_snapshot(&world, 0).unwrap();
    for (name, projected) in &snapshot.profiles {
        let (_, native) = world.catalog.get_by_name(name).unwrap();
        assert_eq!(
            serde_json::to_string(projected).unwrap(),
            serde_json::to_string(&profile(native)).unwrap()
        );
        assert_eq!(projected.combat.aim_height, None);
        assert!(
            !serde_json::to_string(projected)
                .unwrap()
                .contains("aim_height")
        );
    }
}
