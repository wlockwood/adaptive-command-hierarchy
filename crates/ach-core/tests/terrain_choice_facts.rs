use ach_core::{terrain::*, *};
use std::{collections::BTreeSet, sync::Arc};

fn setup() -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let size = Point2::new(1024., 768.);
    let mut s = ActorSnapshot::empty(0, Tick(10), size);
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 768.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 12,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 192],
        }],
        metal_nodes: vec![],
    }));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "mover".into(),
        position: Point2::new(160., 384.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 80.,
        speed: 60.,
    });
    s.profiles.insert(
        "mover".into(),
        UnitProfile {
            name: "mover".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 60.,
            range: 80.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.,
                ground_movement: true,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    let mut order = MissionOrder::new(
        MissionId(10),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(512., 384.),
            radius: 800.,
        },
    );
    order.deadline = Tick(2900);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let command = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(10),
        epoch: 1,
        mission: Some(order.key()),
        valid_until: Tick(2999),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(864., 384.)),
            target: None,
            pursuit: false,
        },
    };
    (s, order, roster, command)
}
#[test]
fn complete_flat_tube_is_a_bounded_lower_bound_not_capacity() {
    let (s, _, _, _) = setup();
    let facts = ach_core::terrain_choice_facts::measure_path(
        &s,
        UnitId(1),
        "BOT",
        12.,
        &[Point2::new(160., 384.), Point2::new(864., 384.)],
        2000,
    );
    assert_eq!(facts.own_structure_clear, Some(true));
    assert!(facts.body_inventory_hash.is_some());
    assert_eq!(facts.probe_radius_cap, 256.);
    assert_eq!(facts.width_resolution, 0.125);
    let width = facts.guaranteed_symmetric_tube_width.unwrap();
    assert!(width > 300. && width <= 320.);
    assert!(facts.reason.is_none());
    assert!(
        !serde_json::to_string(&facts)
            .unwrap()
            .contains("minimum_width")
    );
}

fn body(s: &mut ActorSnapshot, center: Point2, active: bool) {
    s.units.push(OwnUnit {
        id: UnitId(2),
        definition: "body".into(),
        position: center,
        health: 1.,
        max_health: 100.,
        active,
        role: if active {
            UnitRole::Structure
        } else {
            UnitRole::Combat
        },
        range: 0.,
        speed: 0.,
    });
    let mut profile = s.profiles["mover"].clone();
    profile.combat.radius = 20.;
    s.profiles.insert("body".into(), profile);
}

#[test]
fn current_body_and_nanoframe_proofs_use_the_whole_chord() {
    let (mut s, _, _, _) = setup();
    body(&mut s, Point2::new(512., 420.), true);
    let path = [Point2::new(160., 384.), Point2::new(864., 384.)];
    let small =
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 2000);
    assert_eq!(small.own_structure_clear, Some(true));
    assert!(small.guaranteed_symmetric_tube_width.unwrap() <= 32.);
    let large =
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 24., &path, 2000);
    assert_eq!(large.own_structure_clear, Some(false));
    s.units[1].active = false;
    s.units[1].role = UnitRole::Combat;
    s.units[1].position = Point2::new(512., 384.);
    let frame =
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 2000);
    assert_eq!(frame.own_structure_clear, Some(false));
    assert!(frame.guaranteed_symmetric_tube_width.is_none());
    assert_eq!(frame.own_bodies, 1);
    assert_ne!(small.body_inventory_hash, frame.body_inventory_hash);
}

#[test]
fn complete_path_budget_unknown_class_and_missing_body_facts_never_publish_width() {
    let (mut s, _, _, _) = setup();
    let path = [
        Point2::new(160., 384.),
        Point2::new(320., 384.),
        Point2::new(864., 384.),
    ];
    let exhausted =
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 1);
    assert_eq!(exhausted.guaranteed_symmetric_tube_width, None);
    assert_eq!(
        exhausted.reason.as_deref(),
        Some("whole_path_probe_budget_exhausted")
    );
    assert!(
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "missing", 12., &path, 2000)
            .guaranteed_symmetric_tube_width
            .is_none()
    );
    body(&mut s, Point2::new(512., 384.), true);
    s.profiles.remove("body");
    let unknown =
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 2000);
    assert_eq!(unknown.own_structure_clear, None);
    assert_eq!(unknown.guaranteed_symmetric_tube_width, None);
}

#[test]
fn diagonal_obstruction_and_anisotropic_grid_do_not_inherit_clear_prefixes() {
    let (mut s, _, _, _) = setup();
    body(&mut s, Point2::new(512., 384.), true);
    let path = [Point2::new(160., 160.), Point2::new(864., 608.)];
    assert_eq!(
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 2000)
            .own_structure_clear,
        Some(false)
    );
    s.units.pop();
    let terrain = std::sync::Arc::make_mut(s.known_terrain.as_mut().unwrap());
    terrain.passability[0].cols = 8;
    terrain.passability[0].cell_size_x = 128.;
    terrain.passability[0].passable = vec![true; 96];
    terrain.passability[0].passable[6 * 8 + 4] = false;
    assert!(
        ach_core::terrain_choice_facts::measure_path(&s, UnitId(1), "BOT", 12., &path, 2000)
            .guaranteed_symmetric_tube_width
            .is_none()
    );
}

#[test]
fn current_nondamaging_enemy_static_body_blocks_the_full_tube_and_changes_inventory() {
    for role in [UnitRole::Structure, UnitRole::Factory] {
        let (mut snapshot, _, _, _) = setup();
        let path = [Point2::new(160., 256.), Point2::new(864., 256.)];
        let empty = ach_core::terrain_choice_facts::measure_path(
            &snapshot,
            UnitId(1),
            "BOT",
            12.,
            &path,
            2000,
        );
        let mut profile = snapshot.profiles["mover"].clone();
        profile.role = role;
        profile.damage = 0.;
        profile.range = 0.;
        profile.combat.nominal_dps = 0.;
        profile.combat.radius = 240.;
        snapshot.profiles.insert("harmless-solid".into(), profile);
        snapshot.contacts.push(Contact {
            id: UnitId(99),
            identity: Some("harmless-solid".into()),
            position: Point2::new(512., 480.),
            position_error: 20.,
            health_fraction: None,
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
        });
        let occupied = ach_core::terrain_choice_facts::measure_path(
            &snapshot,
            UnitId(1),
            "BOT",
            12.,
            &path,
            2000,
        );
        assert_eq!(occupied.nominal_disclosed_threat_cost, Some(0.));
        assert_eq!(occupied.own_structure_clear, Some(true));
        assert_eq!(occupied.own_bodies, 0);
        assert_eq!(occupied.disclosed_static_bodies, 1);
        assert_eq!(occupied.disclosed_static_bodies_clear, Some(false));
        assert_eq!(occupied.guaranteed_symmetric_tube_width, None);
        assert_ne!(occupied.body_inventory_hash, empty.body_inventory_hash);
        snapshot.contacts[0].visibility = Visibility::Ghost;
        let ghost = ach_core::terrain_choice_facts::measure_path(
            &snapshot,
            UnitId(1),
            "BOT",
            12.,
            &path,
            2000,
        );
        assert_eq!(ghost.disclosed_static_bodies, 0);
        assert_eq!(ghost.body_inventory_hash, empty.body_inventory_hash);
        assert_eq!(
            ghost.guaranteed_symmetric_tube_width,
            empty.guaranteed_symmetric_tube_width
        );
    }
}

#[test]
fn identified_static_contact_with_unknown_radius_never_proves_complete_body_clearance() {
    let (mut snapshot, _, _, _) = setup();
    let mut profile = snapshot.profiles["mover"].clone();
    profile.role = UnitRole::Factory;
    profile.damage = 0.;
    profile.range = 0.;
    profile.combat.radius = f32::NAN;
    snapshot.profiles.insert("unknown-solid".into(), profile);
    snapshot.contacts.push(Contact {
        id: UnitId(99),
        identity: Some("unknown-solid".into()),
        position: Point2::new(512., 384.),
        position_error: 0.,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
    });
    let facts = ach_core::terrain_choice_facts::measure_path(
        &snapshot,
        UnitId(1),
        "BOT",
        12.,
        &[Point2::new(160., 384.), Point2::new(864., 384.)],
        2000,
    );
    assert_eq!(facts.own_structure_clear, Some(true));
    assert_eq!(facts.disclosed_static_bodies_clear, None);
    assert_eq!(facts.guaranteed_symmetric_tube_width, None);
    assert_eq!(facts.body_inventory_hash, None);
    assert_eq!(
        facts.reason.as_deref(),
        Some("disclosed_static_body_facts_unknown")
    );
}
