use ach_core::{platoon_policy::*, policy::DensePolicy, *};
use std::collections::BTreeMap;

fn fixture(n: usize) -> (MissionOrder, ActorSnapshot, BTreeMap<SquadId, Vec<UnitId>>) {
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Raid,
        Tick(0),
        Tick(3000),
        Region {
            center: Point2::new(100.0, 100.0),
            radius: 100.0,
        },
    );
    let mut s = ActorSnapshot::empty(0, Tick(60), Point2::new(1024.0, 1024.0));
    s.profiles.insert(
        "tank".into(),
        UnitProfile {
            name: "tank".into(),
            health: 100.0,
            cost: ResourceAmount {
                metal: 120.0,
                energy: 600.0,
            },
            build_time: 1.0,
            build_power: 0.0,
            speed: 30.0,
            range: 100.0,
            damage: 10.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    let mut members = BTreeMap::new();
    for i in 0..n {
        let id = UnitId(i as u64 + 1);
        s.units.push(OwnUnit {
            id,
            definition: "tank".into(),
            position: Point2::new(100.0 + (i % 10) as f32, 100.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 100.0,
            speed: 30.0,
        });
        members.insert(SquadId(i as u64 + 1), vec![id]);
        s.contacts.push(Contact {
            id: UnitId(10000 + i as u64),
            position: Point2::new(300.0, 300.0),
            identity: Some("tank".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    (order, s, members)
}
fn inputs(
    model: &DensePolicy,
    s: &ActorSnapshot,
    o: &MissionOrder,
    m: &BTreeMap<SquadId, Vec<UnitId>>,
) -> Vec<f32> {
    model_features(model, o, s, m, PlatoonPolicyContext::default()).unwrap()
}
fn feature(model: &DensePolicy, x: &[f32], name: &str) -> f32 {
    x[model.input_names.iter().position(|n| n == name).unwrap()]
}

#[test]
fn upgrades_preserve_old_prefix_and_logits_exactly_for_linear_and_hidden_models() {
    let (o, s, members) = fixture(16);
    for hidden in [0, 8] {
        for mut old in [new_model(hidden).unwrap(), new_model_v2(hidden).unwrap()] {
            for (i, p) in old.parameters.iter_mut().enumerate() {
                *p = ((i % 17) as f32 - 8.0) / 32.0;
            }
            let old_x = inputs(&old, &s, &o, &members);
            let upgraded = upgrade_model_v3(&old).unwrap();
            let x = inputs(&upgraded, &s, &o, &members);
            assert_eq!(&x[..old_x.len()], old_x);
            assert_eq!(old.logits(&old_x).unwrap(), upgraded.logits(&x).unwrap());
            assert_eq!(upgrade_model_v3(&upgraded).unwrap(), upgraded);
            assert!(upgrade_model_v2(&upgraded).is_err());
        }
    }
}

#[test]
fn counts_distinguish_small_and_large_forces_without_a_512_cap() {
    let model = new_model_v3(0).unwrap();
    let mut previous = [0.0; 3];
    for n in [1, 8, 16, 64, 128, 300, 512, 1024] {
        let (o, s, members) = fixture(n);
        let x = inputs(&model, &s, &o, &members);
        assert!(x.iter().all(|v| v.is_finite()));
        for (i, name) in [
            "own_combat_count_scale",
            "current_contacts_scale",
            "live_squads_scale",
        ]
        .iter()
        .enumerate()
        {
            let v = feature(&model, &x, name);
            assert!(v > previous[i] && v < 1.0, "{name} at {n}: {v}");
            previous[i] = v;
        }
    }
}

#[test]
fn unknown_identity_and_missing_own_cost_are_explicit_and_do_not_read_unobserved_catalog_entries() {
    let model = new_model_v3(0).unwrap();
    let (o, mut s, members) = fixture(2);
    let known = inputs(&model, &s, &o, &members);
    assert_eq!(feature(&model, &known, "combat_value_share_known"), 1.0);
    assert_eq!(
        feature(&model, &known, "identified_enemy_combat_value_share"),
        0.5
    );
    s.contacts[1].identity = None;
    let unknown = inputs(&model, &s, &o, &members);
    assert_eq!(
        feature(&model, &unknown, "current_enemy_cost_known_fraction"),
        0.5
    );
    assert_eq!(feature(&model, &unknown, "combat_value_share_known"), 0.0);
    assert!(feature(&model, &unknown, "unknown_current_contacts_scale") > 0.0);
    let mut secret = s.profiles["tank"].clone();
    secret.cost.metal = 1e9;
    s.profiles.insert("never_observed".into(), secret);
    assert_eq!(inputs(&model, &s, &o, &members), unknown);
    s.units[0].definition = "missing".into();
    let missing = inputs(&model, &s, &o, &members);
    assert_eq!(
        feature(&model, &missing, "own_combat_cost_known_fraction"),
        0.5
    );
    s.contacts[0].visibility = Visibility::Remembered;
    let remembered = inputs(&model, &s, &o, &members);
    assert_eq!(
        feature(&model, &remembered, "identified_enemy_combat_value_scale"),
        0.0
    );
}

#[test]
fn schemas_names_shapes_and_serialized_old_checkpoints_are_validated() {
    for old in [new_model(0).unwrap(), new_model_v2(8).unwrap()] {
        let loaded = DensePolicy::from_json(&old.to_json().unwrap()).unwrap();
        validate_model(&loaded).unwrap();
        assert_eq!(loaded, old);
    }
    let model = new_model_v3(8).unwrap();
    assert_eq!(model.input_names.len(), 64 + EXTRA_INPUT_NAMES_V3.len());
    let mut wrong_names = model.clone();
    wrong_names.input_names.swap(64, 65);
    assert_eq!(
        validate_model(&wrong_names),
        Err(CoreError::UnsupportedSchema)
    );
    let mut wrong_shape = model;
    wrong_shape.parameters.pop();
    assert_eq!(validate_model(&wrong_shape), Err(CoreError::InvalidInput));
}
