//! Pure diagnostic path -> station admission; no World/native execution.
use ach_core::{terrain_choice_facts::measure_path, terrain_station_capture::*, *};

fn scene() -> (ActorSnapshot, MissionOrder) {
    let mut s = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 768.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(100., 446.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 50.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::default(),
            build_time: 0.,
            build_power: 0.,
            speed: 50.,
            range: 100.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 4.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(512., 384.),
            radius: 1000.,
        },
    );
    (s, order)
}

fn lab(s: &mut ActorSnapshot, footprint: bool) {
    let mut profile = s.profiles["mover"].clone();
    profile.role = UnitRole::Factory;
    profile.combat.radius = 42.;
    profile.combat.static_footprint = footprint
        .then(|| ach_core::static_footprint::StaticFootprint::from_catalog_cells(6, 6).unwrap());
    s.profiles.insert("lab".into(), profile);
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "lab".into(),
        position: Point2::new(512., 400.),
        health: 1.,
        max_health: 100.,
        active: false,
        role: UnitRole::Factory,
        range: 0.,
        speed: 0.,
    });
}

fn selection(s: &ActorSnapshot, order: &MissionOrder, path: &[Point2]) -> StationSelectionRecord {
    let proof = measure_path(s, UnitId(1), "BOT", 4., path, 2000);
    capture(
        s,
        order,
        &s.units[0],
        ControllerId(1),
        1,
        TerrainStationChoice::Station,
        path[0],
        Some(path[1]),
        [Some(400.), Some(400.)],
        [Some(proof.clone()), Some(proof)],
        false,
    )
    .unwrap()
}

#[test]
fn nominal_circle_clear_but_catalog_corner_blocks_real_station_mask() {
    let (mut s, order) = scene();
    lab(&mut s, true);
    // Separation46 clears radius42 + mover4 only at strict >46: use47.
    // Actual footprint extends48, so the full endpoint/chord still overlaps.
    let path = [Point2::new(100., 447.), Point2::new(900., 447.)];
    let row = selection(&s, &order, &path);
    let proof = row.station_path.unwrap();
    assert_eq!(proof.disclosed_static_bodies_clear, Some(true));
    let physical = proof.physical_static_shapes.unwrap();
    assert_eq!(physical.clear, Some(false));
    assert!(physical.circle_model_understates);
    assert!(!row.mask[ach_core::terrain_choice::STATION]);
    assert_ne!(row.selected_slot, Some(ach_core::terrain_choice::STATION));
}

#[test]
fn missing_footprint_masks_station_and_legacy_path_deserialization_is_unknown() {
    let (mut s, order) = scene();
    lab(&mut s, false);
    let path = [Point2::new(100., 500.), Point2::new(900., 500.)];
    let row = selection(&s, &order, &path);
    let proof = row.station_path.unwrap();
    assert_eq!(proof.disclosed_static_bodies_clear, Some(true));
    assert_eq!(proof.physical_static_shapes.as_ref().unwrap().clear, None);
    assert!(!row.mask[ach_core::terrain_choice::STATION]);
    let mut value = serde_json::to_value(&proof).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .remove("physical_static_shapes");
    let old: ach_core::terrain_choice_facts::PathFacts = serde_json::from_value(value).unwrap();
    assert!(old.physical_static_shapes.is_none());
    let legacy = capture(
        &s,
        &order,
        &s.units[0],
        ControllerId(1),
        1,
        TerrainStationChoice::Station,
        path[0],
        Some(path[1]),
        [Some(400.), Some(400.)],
        [Some(old.clone()), Some(old)],
        false,
    )
    .unwrap();
    assert!(!legacy.mask[ach_core::terrain_choice::STATION]);
}

#[test]
fn known_shape_clear_is_not_a_public_blocker_or_group_width_certificate() {
    let (mut s, order) = scene();
    lab(&mut s, true);
    let path = [Point2::new(100., 500.), Point2::new(900., 500.)];
    let row = selection(&s, &order, &path);
    let physical = row.station_path.unwrap().physical_static_shapes.unwrap();
    assert_eq!(physical.clear, Some(true));
    assert!(
        physical
            .unavailable
            .iter()
            .any(|x| x.contains("public map blockers"))
    );
    assert!(row.mask[ach_core::terrain_choice::STATION]);
    assert!(!row.mask[ach_core::terrain_choice::REFUSE]);
}
