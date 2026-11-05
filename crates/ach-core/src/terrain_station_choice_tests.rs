//! Pure station/default integration through the real TerrainState request/lease path.
use super::*;
use crate::terrain_station_capture::TerrainStationChoice;
use std::sync::Arc;

fn scene() -> (
    TerrainKnowledge,
    SlotRequest,
    ActorSnapshot,
    MissionOrder,
    Contact,
) {
    let (terrain, request, region) = super::tests::fixture();
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), terrain.map_size);
    snapshot.known_terrain = Some(Arc::new(terrain.clone()));
    snapshot.units.push(OwnUnit {
        id: request.unit,
        definition: "mover".into(),
        position: request.path_start.unwrap(),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 200.,
        speed: 50.,
    });
    snapshot.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::default(),
            build_time: 0.,
            build_power: 0.,
            speed: 50.,
            range: 200.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 8.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    snapshot
        .own_movement_classes
        .insert(request.unit, "arbitrary-capable".into());
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(600),
        region,
    );
    order.deadline = Tick(300);
    let focus = Contact {
        id: UnitId(99),
        position: Point2::new(400., 256.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 0.,
    };
    snapshot.contacts.push(focus.clone());
    (terrain, request, snapshot, order, focus)
}
fn prefer(
    state: &mut TerrainState,
    terrain: &TerrainKnowledge,
    request: &mut SlotRequest,
    snapshot: &ActorSnapshot,
    order: &MissionOrder,
    focus: &Contact,
    epoch: u64,
) -> BTreeMap<UnitId, Point2> {
    let unit = request.unit;
    state.prefer(
        &mut TerrainPass::for_mode(terrain, TerrainPositioning::MobilityRefuge).unwrap(),
        snapshot,
        order,
        focus,
        std::slice::from_mut(request),
        &BTreeMap::from([(unit, (ControllerId(11), epoch))]),
        &BTreeSet::from([unit]),
        &BTreeSet::new(),
    )
}
#[test]
fn explicit_default_preserves_request_and_captures_exact_masked_92_inputs() {
    let (terrain, mut request, snapshot, order, focus) = scene();
    let original = request.preferred;
    let mut state = TerrainState::default();
    state.configure_choice(TerrainStationChoice::Default);
    assert!(
        prefer(
            &mut state,
            &terrain,
            &mut request,
            &snapshot,
            &order,
            &focus,
            1
        )
        .is_empty()
    );
    assert_eq!(request.preferred, original);
    let rows = state.take_choice_captures();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].inputs.len(), 92);
    assert_eq!(rows[0].mask, [true, false, false, true, false]);
    assert_eq!(rows[0].selected_slot, Some(crate::terrain_choice::DEFAULT));
    assert_eq!(rows[0].original_mission, order);
    // Width, sensor/fire usefulness and peak-change remain unknown, not fabricated.
    assert_eq!(rows[0].inputs[12 + 3 * 16 + 10], 0.);
    assert_eq!(rows[0].inputs[12 + 3 * 16 + 13], 0.);
    assert!(!state.contains(request.unit));
}
#[test]
fn explicit_station_changes_real_request_and_persists_existing_lease() {
    let (terrain, request, mut snapshot, order, focus) = scene();
    let mut state = TerrainState::default();
    state.configure_choice(TerrainStationChoice::Station);
    let mut changed = request.clone();
    let chosen = prefer(
        &mut state,
        &terrain,
        &mut changed,
        &snapshot,
        &order,
        &focus,
        1,
    );
    let point = chosen[&request.unit];
    assert_eq!(changed.preferred, point);
    assert_ne!(point, request.preferred);
    assert!(state.contains(request.unit));
    let first = state.take_choice_captures();
    assert_eq!(first[0].selected_slot, Some(crate::terrain_choice::STATION));
    assert_eq!(first[0].proposed_station, Some(point));
    assert!(!first[0].retained_lease);
    snapshot.tick = Tick(15);
    let mut next = request.clone();
    assert_eq!(
        prefer(
            &mut state, &terrain, &mut next, &snapshot, &order, &focus, 1
        )[&request.unit],
        point
    );
    let second = state.take_choice_captures();
    assert!(second[0].retained_lease);
    assert_eq!(second[0].original_mission, order);
    assert_eq!(next.preferred, point);
    snapshot.tick = Tick(30);
    let mut next = request;
    prefer(
        &mut state, &terrain, &mut next, &snapshot, &order, &focus, 2,
    );
    assert!(!state.take_choice_captures()[0].retained_lease);
}
#[test]
fn absent_and_explicit_off_keep_legacy_station_behavior_without_capture() {
    let (terrain, request, snapshot, order, focus) = scene();
    let mut a = TerrainState::default();
    let mut b = TerrainState::default();
    b.configure_choice(TerrainStationChoice::Off);
    let mut ar = request.clone();
    let mut br = request;
    assert_eq!(
        prefer(&mut a, &terrain, &mut ar, &snapshot, &order, &focus, 1),
        prefer(&mut b, &terrain, &mut br, &snapshot, &order, &focus, 1)
    );
    assert_eq!(ar.preferred, br.preferred);
    assert!(a.take_choice_captures().is_empty());
    assert!(b.take_choice_captures().is_empty());
}
#[test]
fn disclosed_static_body_blocks_diagnostic_station_and_unknown_body_never_becomes_clear() {
    let (terrain, mut request, mut snapshot, order, focus) = scene();
    let original = request.preferred;
    snapshot.units.push(OwnUnit {
        id: UnitId(2),
        definition: "solid".into(),
        position: Point2::new(224., 256.),
        health: 1.,
        max_health: 100.,
        active: false,
        role: UnitRole::Structure,
        range: 0.,
        speed: 0.,
    });
    let mut profile = snapshot.profiles["mover"].clone();
    profile.combat.radius = 24.;
    snapshot.profiles.insert("solid".into(), profile);
    for unknown in [false, true] {
        if unknown {
            snapshot.profiles.remove("solid");
        }
        let mut state = TerrainState::default();
        state.configure_choice(TerrainStationChoice::Station);
        assert!(
            prefer(
                &mut state,
                &terrain,
                &mut request,
                &snapshot,
                &order,
                &focus,
                1
            )
            .is_empty()
        );
        assert_eq!(request.preferred, original);
        let rows = state.take_choice_captures();
        assert!(!rows[0].mask[crate::terrain_choice::STATION]);
        assert_eq!(rows[0].proposed_station, None);
        assert!(!state.contains(request.unit));
    }
}

#[test]
fn current_class_mission_and_guard_changes_invalidate_diagnostic_station_lease() {
    let (terrain, request, mut snapshot, mut order, focus) = scene();
    let mut state = TerrainState::default();
    state.configure_choice(TerrainStationChoice::Station);
    let mut actual = request.clone();
    let point = prefer(
        &mut state,
        &terrain,
        &mut actual,
        &snapshot,
        &order,
        &focus,
        1,
    )[&request.unit];
    state.take_choice_captures();
    snapshot.tick = Tick(15);
    snapshot
        .own_movement_classes
        .insert(request.unit, "missing".into());
    let mut actual = request.clone();
    assert!(
        prefer(
            &mut state,
            &terrain,
            &mut actual,
            &snapshot,
            &order,
            &focus,
            1
        )
        .is_empty()
    );
    assert!(!state.contains(request.unit));
    assert!(!state.take_choice_captures()[0].mask[crate::terrain_choice::STATION]);
    snapshot.tick = Tick(30);
    snapshot
        .own_movement_classes
        .insert(request.unit, "arbitrary-capable".into());
    let mut actual = request.clone();
    prefer(
        &mut state,
        &terrain,
        &mut actual,
        &snapshot,
        &order,
        &focus,
        1,
    );
    assert!(!state.take_choice_captures()[0].retained_lease);
    snapshot.tick = Tick(45);
    order.revision += 1;
    let mut actual = request.clone();
    prefer(
        &mut state,
        &terrain,
        &mut actual,
        &snapshot,
        &order,
        &focus,
        1,
    );
    let rows = state.take_choice_captures();
    assert_eq!(rows[0].mission, order.key());
    assert!(!rows[0].retained_lease);
    snapshot.tick = Tick(60);
    let mut guarded = request;
    guarded.exclusion_zones.push((point, 32.));
    assert!(
        prefer(
            &mut state,
            &terrain,
            &mut guarded,
            &snapshot,
            &order,
            &focus,
            1
        )
        .is_empty()
    );
    assert!(!state.contains(guarded.unit));
    assert!(!state.take_choice_captures()[0].mask[crate::terrain_choice::STATION]);
}

#[test]
fn harmless_current_enemy_factory_blocks_station_even_when_own_structure_clear() {
    let (terrain, mut request, mut snapshot, order, focus) = scene();
    let original = request.preferred;
    let mut profile = snapshot.profiles["mover"].clone();
    profile.role = UnitRole::Factory;
    profile.damage = 0.;
    profile.range = 0.;
    profile.combat.nominal_dps = 0.;
    profile.combat.radius = 24.;
    snapshot.profiles.insert("enemy-factory".into(), profile);
    snapshot.contacts.push(Contact {
        id: UnitId(100),
        identity: Some("enemy-factory".into()),
        position: Point2::new(224., 256.),
        position_error: 4.,
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
    });
    let mut state = TerrainState::default();
    state.configure_choice(TerrainStationChoice::Station);
    assert!(
        prefer(
            &mut state,
            &terrain,
            &mut request,
            &snapshot,
            &order,
            &focus,
            1
        )
        .is_empty()
    );
    assert_eq!(request.preferred, original);
    let row = state.take_choice_captures().remove(0);
    assert!(!row.mask[crate::terrain_choice::STATION]);
    let proof = row.station_path.unwrap();
    assert_eq!(proof.own_structure_clear, Some(true));
    assert_eq!(proof.disclosed_static_bodies_clear, Some(false));
    assert_eq!(proof.guaranteed_symmetric_tube_width, None);
}

// The RED build exercises the prior real default execution path, not a mock
// chooser or an invalid serde variant. GREEN enables the new automatic hook.
fn deterministic_mode() -> TerrainStationChoice {
    #[cfg(terrain_station_red)]
    { TerrainStationChoice::Default }
    #[cfg(not(terrain_station_red))]
    { serde_json::from_str("\"deterministic\"").expect("explicit opt-in deterministic station mode") }
}

#[test]
fn deterministic_station_admits_a_proved_fallback_when_default_terrain_is_blocked() {
    let (mut terrain, request, mut snapshot, order, focus) = scene();
    // The authored ordinary endpoint is inside a disclosed impassable cell.
    // The real bounded producer must still find and prove a separate station.
    let layer = &mut terrain.passability[0];
    layer.cols = 128;
    layer.rows = 128;
    layer.cell_size_x = 4.;
    layer.cell_size_z = 4.;
    layer.passable = vec![true; 128 * 128];
    layer.passable[64 * 128 + 75] = false;
    snapshot.known_terrain = Some(Arc::new(terrain.clone()));
    let mut explicit = TerrainState::default();
    explicit.configure_choice(TerrainStationChoice::Station);
    let mut diagnostic = request.clone();
    let admitted = prefer(&mut explicit, &terrain, &mut diagnostic, &snapshot, &order, &focus, 1);
    let proof = explicit.take_choice_captures().remove(0);
    assert!(!proof.mask[crate::terrain_choice::DEFAULT], "default must really be inadmissible");
    assert!(proof.mask[crate::terrain_choice::STATION], "actual station path must be proved");
    assert!(!admitted.is_empty(), "fixture must use the actual producer");
    let mut automatic = TerrainState::default();
    automatic.configure_choice(deterministic_mode());
    let mut actual = request.clone();
    let selected = prefer(&mut automatic, &terrain, &mut actual, &snapshot, &order, &focus, 1);
    assert_eq!(selected, admitted, "automatic chooser must reach the real station commit path");
    assert_eq!(actual.preferred, diagnostic.preferred);
    assert_ne!(actual.preferred, request.preferred);
    let row = automatic.take_choice_captures().remove(0);
    assert_eq!(row.selected_slot, Some(crate::terrain_choice::STATION));
    assert_eq!(row.original_mission, order);
    assert_eq!((row.owner, row.epoch), (ControllerId(11), 1));
    assert_eq!(row.reason, Some("default_unavailable_station_admitted"));
    assert!(automatic.contains(request.unit));
    let allocation = crate::formation_slots::allocate_slots(&[actual.clone()], order.region, snapshot.map_size, 16.);
    assert_eq!(allocation.positions.get(&request.unit), Some(&actual.preferred));
}

#[test]
fn deterministic_station_does_not_turn_height_or_unknown_usefulness_into_benefit() {
    let (terrain, request, snapshot, order, focus) = scene();
    let mut state = TerrainState::default();
    state.configure_choice(deterministic_mode());
    let mut actual = request.clone();
    assert!(prefer(&mut state, &terrain, &mut actual, &snapshot, &order, &focus, 1).is_empty());
    assert_eq!(actual.preferred, request.preferred);
    let row = state.take_choice_captures().remove(0);
    assert!(row.mask[crate::terrain_choice::DEFAULT] && row.mask[crate::terrain_choice::STATION]);
    assert_eq!(row.selected_slot, Some(crate::terrain_choice::DEFAULT));
    assert_eq!(row.inputs[12 + 3 * 16 + 13], 0., "sensor/fire usefulness is unknown");
    assert!(!state.contains(request.unit));
}

#[test]
fn deterministic_station_unknown_class_or_static_shape_cannot_enable_a_station() {
    for missing_class in [false, true] {
        let (terrain, request, mut snapshot, order, focus) = scene();
        if missing_class {
            snapshot.own_movement_classes.insert(request.unit, "undisclosed-class".into());
        } else {
            snapshot.units.push(OwnUnit { id: UnitId(2), definition: "unknown-shape".into(),
                position: Point2::new(448., 448.), health: 100., max_health: 100.,
                active: true, role: UnitRole::Factory, range: 0., speed: 0. });
            let mut p = snapshot.profiles["mover"].clone();
            p.name = "unknown-shape".into();p.role = UnitRole::Factory;p.speed = 0.;
            p.combat.radius = 24.;p.combat.static_footprint = None;
            snapshot.profiles.insert(p.name.clone(), p);
        }
        let mut state = TerrainState::default();state.configure_choice(deterministic_mode());
        let mut actual = request.clone();
        assert!(prefer(&mut state, &terrain, &mut actual, &snapshot, &order, &focus, 1).is_empty());
        assert_eq!(actual.preferred, request.preferred);
        assert!(!state.contains(request.unit));
        let row = state.take_choice_captures().remove(0);
        assert!(!row.mask[crate::terrain_choice::STATION]);
        assert_eq!(row.proposed_station, None);
    }
}

#[test]
fn deterministic_station_does_not_override_fixed_held_or_expired_requests() {
    for case in 0..3 {
        let (terrain, request, mut snapshot, order, focus) = scene();
        let mut actual = request.clone();
        let held = if case == 1 { BTreeSet::from([request.unit]) } else { BTreeSet::new() };
        if case == 0 { actual.fixed = true; }
        if case == 2 { snapshot.tick = order.deadline; }
        let mut state = TerrainState::default();state.configure_choice(deterministic_mode());
        let mut pass = TerrainPass::for_mode(&terrain, TerrainPositioning::MobilityRefuge).unwrap();
        assert!(state.prefer(&mut pass, &snapshot, &order, &focus, std::slice::from_mut(&mut actual),
            &BTreeMap::from([(request.unit, (ControllerId(11), 1))]),
            &BTreeSet::from([request.unit]), &held).is_empty());
        assert_eq!(actual.preferred, request.preferred);
        assert!(!state.contains(request.unit));
        assert!(state.take_choice_captures().is_empty());
    }
}

#[test]
#[cfg(not(terrain_station_red))]
fn deterministic_station_enum_roundtrip_and_existing_configuration_validation_are_explicit() {
    let mode = deterministic_mode();
    assert_eq!(serde_json::to_string(&mode).unwrap(), "\"deterministic\"");
    let default = serde_json::to_value(BotConfig::default()).unwrap();
    assert!(default.get("terrain_station_choice").is_none());
    let invalid = BotConfig { terrain_station_choice: mode, ..Default::default() };
    assert!(matches!(HierarchyBot::new(invalid.clone()), Err(CoreError::InvalidInput)));
    let valid = BotConfig { terrain_positioning: TerrainPositioning::MobilityRefuge,
        platoon_policy: PlatoonPolicy::Coordinated, combat_execution: CombatExecution::Coordinated, ..invalid };
    assert!(HierarchyBot::new(valid).is_ok());
    for mode in [TerrainStationChoice::Off, TerrainStationChoice::Default,
                 TerrainStationChoice::Station, TerrainStationChoice::Deterministic] {
        assert_eq!(serde_json::from_str::<TerrainStationChoice>(&serde_json::to_string(&mode).unwrap()).unwrap(), mode);
    }
}
