use ach_core::platoon_policy::{
    ACTION_NAMES, EXTRA_INPUT_NAMES_V2, EXTRA_INPUT_NAMES_V3, EXTRA_INPUT_NAMES_V4,
    FEATURE_SCHEMA_V4, INPUT_NAMES, PlatoonPolicyContext, features_v4_extra, model_features,
    new_model, new_model_v2, new_model_v3, new_model_v4, upgrade_model_v2, upgrade_model_v3,
    upgrade_model_v4, validate_model,
};
use ach_core::policy::DensePolicy;
use ach_core::terrain::{ElevationGrid, MovementLayer, TERRAIN_SCHEMA_VERSION, TerrainKnowledge};
use ach_core::{
    ActorSnapshot, Contact, CoreError, Doctrine, MissionId, MissionKind, MissionOrder, OwnUnit,
    Point2, Region, ResourceAmount, SquadId, Tick, UnitId, UnitProfile, UnitRole, Visibility,
};
use std::collections::BTreeMap;
use std::sync::Arc;

fn order() -> MissionOrder {
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(1800),
        Region {
            center: Point2::new(1536.0, 512.0),
            radius: 1024.0,
        },
    );
    order.intent = Doctrine::Raid;
    order.target = Some(UnitId(20));
    order
}

fn terrain_grid(heights: Vec<f32>, passable: Vec<bool>) -> Arc<TerrainKnowledge> {
    Arc::new(TerrainKnowledge {
        schema_version: TERRAIN_SCHEMA_VERSION,
        map_size: Point2::new(2048.0, 1024.0),
        heights: ElevationGrid {
            cols: 5,
            rows: 3,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 512.0,
            step_z: 512.0,
            values: heights,
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 8,
            rows: 4,
            cell_size_x: 256.0,
            cell_size_z: 256.0,
            passable,
        }],
        metal_nodes: Vec::new(),
    })
}

fn profile(name: &str, range: f32, speed: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 200.0,
        cost: ResourceAmount {
            metal: 120.0,
            energy: 600.0,
        },
        build_time: 1.0,
        build_power: 0.0,
        speed,
        range,
        damage: 20.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: Default::default(),
    }
}

fn snapshot(
    terrain: Option<Arc<TerrainKnowledge>>,
) -> (ActorSnapshot, BTreeMap<SquadId, Vec<UnitId>>) {
    let mut s = ActorSnapshot::empty(0, Tick(120), Point2::new(2048.0, 1024.0));
    s.profiles
        .insert("raider".into(), profile("raider", 250.0, 55.0));
    s.profiles
        .insert("target".into(), profile("target", 300.0, 0.0));
    s.resources = ResourceAmount {
        metal: 500.0,
        energy: 3000.0,
    };
    s.units = vec![
        OwnUnit {
            id: UnitId(1),
            definition: "raider".into(),
            position: Point2::new(256.0, 512.0),
            health: 200.0,
            max_health: 200.0,
            active: true,
            role: UnitRole::Combat,
            range: 250.0,
            speed: 55.0,
        },
        OwnUnit {
            id: UnitId(2),
            definition: "raider".into(),
            position: Point2::new(320.0, 512.0),
            health: 180.0,
            max_health: 200.0,
            active: true,
            role: UnitRole::Combat,
            range: 250.0,
            speed: 55.0,
        },
    ];
    s.contacts = vec![Contact {
        id: UnitId(20),
        position: Point2::new(1536.0, 512.0),
        identity: Some("target".into()),
        health_fraction: Some(0.9),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    }];
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    s.own_movement_classes.insert(UnitId(2), "BOT".into());
    s.known_terrain = terrain;

    let mut members = BTreeMap::new();
    members.insert(SquadId(0), vec![UnitId(1), UnitId(2)]);
    (s, members)
}

#[test]
fn upgrade_to_v4_from_v1_v2_and_v3_preserves_logits_and_blocks_downgrades() {
    let order = order();
    let ridge = terrain_grid(
        vec![
            0.0, 0.0, 128.0, 0.0, 0.0, //
            0.0, 64.0, 192.0, 64.0, 0.0, //
            0.0, 0.0, 128.0, 0.0, 0.0,
        ],
        vec![true; 32],
    );
    let (s, members) = snapshot(Some(ridge));
    let ctx = PlatoonPolicyContext::default();

    for hidden in [0, 6] {
        for mut old in [
            new_model(hidden).unwrap(),
            new_model_v2(hidden).unwrap(),
            new_model_v3(hidden).unwrap(),
        ] {
            for (i, p) in old.parameters.iter_mut().enumerate() {
                *p = ((i % 13) as f32 - 6.0) * 0.03;
            }
            let old_x = model_features(&old, &order, &s, &members, ctx).unwrap();
            let old_logits = old.logits(&old_x).unwrap();

            let upgraded = upgrade_model_v4(&old).unwrap();
            validate_model(&upgraded).unwrap();
            assert_eq!(upgraded.feature_schema, FEATURE_SCHEMA_V4);
            assert_eq!(upgraded.input_names.len(), 92);
            assert_eq!(upgraded.action_names, ACTION_NAMES);
            assert_eq!(upgrade_model_v4(&upgraded).unwrap(), upgraded);
            assert_eq!(
                upgrade_model_v2(&upgraded),
                Err(CoreError::UnsupportedSchema)
            );
            assert_eq!(
                upgrade_model_v3(&upgraded),
                Err(CoreError::UnsupportedSchema)
            );

            let new_x = model_features(&upgraded, &order, &s, &members, ctx).unwrap();
            assert_eq!(new_x.len(), 92);
            let new_logits = upgraded.logits(&new_x).unwrap();
            for (a, b) in old_logits.iter().zip(&new_logits) {
                assert!((a - b).abs() < 1e-6);
            }
        }
    }

    let expected_names: Vec<String> = INPUT_NAMES
        .iter()
        .chain(EXTRA_INPUT_NAMES_V2.iter())
        .chain(EXTRA_INPUT_NAMES_V3.iter())
        .chain(EXTRA_INPUT_NAMES_V4.iter())
        .map(|s| (*s).into())
        .collect();
    assert_eq!(new_model_v4(64).unwrap().input_names, expected_names);

    let mut bad = new_model_v4(4).unwrap();
    bad.input_names[91] = "wrong".into();
    assert_eq!(validate_model(&bad), Err(CoreError::UnsupportedSchema));
    let unknown = DensePolicy::zeroed(
        "ach-platoon-features-v99",
        expected_names,
        ACTION_NAMES.iter().map(|s| (*s).into()).collect(),
        4,
    )
    .unwrap();
    assert_eq!(validate_model(&unknown), Err(CoreError::UnsupportedSchema));
}

#[test]
fn v4_features_remain_zero_without_terrain_and_distinguish_flat_ridge_and_asymmetric_flanks() {
    let order = order();
    let ctx = PlatoonPolicyContext::default();

    let (no_terrain_s, members) = snapshot(None);
    assert_eq!(
        features_v4_extra(&order, &no_terrain_s, &members),
        [0.0; 16]
    );

    let flat = terrain_grid(vec![10.0; 15], vec![true; 32]);
    let (flat_s, _) = snapshot(Some(flat));
    let flat_v4 = features_v4_extra(&order, &flat_s, &members);
    assert_eq!(flat_v4[0], 1.0);
    assert_eq!(flat_v4[1], 0.0);
    assert_eq!(flat_v4[7], 1.0);
    assert_eq!(flat_v4[8], 0.0);
    assert_eq!(flat_v4[11], 0.0);

    let mut passable_left_blocked = vec![true; 32];
    for col in 2..6 {
        passable_left_blocked[3 * 8 + col] = false;
    }
    let ridge = terrain_grid(
        vec![
            0.0, 0.0, 64.0, 0.0, 0.0, //
            0.0, 32.0, 192.0, 32.0, 0.0, //
            0.0, 0.0, 64.0, 0.0, 0.0,
        ],
        passable_left_blocked,
    );
    let (ridge_s, _) = snapshot(Some(ridge));
    let ridge_v4 = features_v4_extra(&order, &ridge_s, &members);
    assert!(ridge_v4[1] > 0.5);
    assert!(ridge_v4[8] > 0.5);
    assert!(ridge_v4[9] < ridge_v4[10]);
    assert!(ridge_v4[11] < 0.0);

    let model_v3 = new_model_v3(64).unwrap();
    let v3_x = model_features(&model_v3, &order, &ridge_s, &members, ctx).unwrap();
    let model_v4 = new_model_v4(64).unwrap();
    let full = model_features(&model_v4, &order, &ridge_s, &members, ctx).unwrap();
    assert_eq!(full.len(), 92);
    assert_eq!(&full[..76], v3_x.as_slice());
    assert_eq!(&full[76..], &ridge_v4);
}

#[test]
fn v4_defend_without_contacts_probes_forward_corridor_across_region_center() {
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Defend,
        Tick(0),
        Tick(1800),
        Region {
            center: Point2::new(1024.0, 512.0),
            radius: 1200.0,
        },
    );
    order.intent = Doctrine::Preserve;
    order.target = Some(UnitId(99));

    let mut passable_left_blocked = vec![true; 32];
    for col in 2..6 {
        passable_left_blocked[3 * 8 + col] = false;
    }
    let ridge = terrain_grid(
        vec![
            0.0, 0.0, 64.0, 0.0, 0.0, //
            0.0, 0.0, 192.0, 0.0, 0.0, //
            0.0, 0.0, 64.0, 0.0, 0.0,
        ],
        passable_left_blocked,
    );
    let flat = terrain_grid(vec![0.0; 15], vec![true; 32]);

    let make_defend_snapshot = |terrain: Arc<TerrainKnowledge>| {
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2048.0, 1024.0));
        s.profiles
            .insert("defender".into(), profile("defender", 250.0, 55.0));
        s.profiles
            .insert("asset".into(), profile("asset", 0.0, 0.0));
        s.units = vec![
            OwnUnit {
                id: UnitId(1),
                definition: "defender".into(),
                position: Point2::new(352.0, 512.0),
                health: 200.0,
                max_health: 200.0,
                active: true,
                role: UnitRole::Combat,
                range: 250.0,
                speed: 55.0,
            },
            OwnUnit {
                id: UnitId(2),
                definition: "defender".into(),
                position: Point2::new(416.0, 512.0),
                health: 200.0,
                max_health: 200.0,
                active: true,
                role: UnitRole::Combat,
                range: 250.0,
                speed: 55.0,
            },
            OwnUnit {
                id: UnitId(99),
                definition: "asset".into(),
                position: Point2::new(128.0, 512.0),
                health: 500.0,
                max_health: 500.0,
                active: true,
                role: UnitRole::Factory,
                range: 0.0,
                speed: 0.0,
            },
        ];
        s.own_movement_classes.insert(UnitId(1), "BOT".into());
        s.own_movement_classes.insert(UnitId(2), "BOT".into());
        s.known_terrain = Some(terrain);
        let mut members = BTreeMap::new();
        members.insert(SquadId(0), vec![UnitId(1), UnitId(2)]);
        (s, members)
    };

    let (flat_s, members) = make_defend_snapshot(flat);
    let flat_v4 = features_v4_extra(&order, &flat_s, &members);
    assert_eq!(flat_v4[8], 0.0);
    assert_eq!(flat_v4[9], 1.0);
    assert_eq!(flat_v4[10], 1.0);
    assert_eq!(flat_v4[11], 0.0);

    let (ridge_s, _) = make_defend_snapshot(ridge);
    let ridge_v4 = features_v4_extra(&order, &ridge_s, &members);
    assert!(
        ridge_v4[8] > 0.5,
        "defend with no contacts must probe forward ridge across region.center: {ridge_v4:?}"
    );
    assert!(ridge_v4[9] < ridge_v4[10]);
    assert!(ridge_v4[11] < 0.0);
}
