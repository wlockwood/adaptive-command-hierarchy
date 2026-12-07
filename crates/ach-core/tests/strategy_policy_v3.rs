use ach_core::strategy_policy_v3::{identity_model, anchored_model, typed_features, doctrine, validate_model, INPUT_NAMES, ACTION_NAMES};

#[test]
fn v3_identity_reproduces_each_baseline_anchor() {
    let model = identity_model().unwrap();
    assert_eq!(model.action_names, ACTION_NAMES);
    assert_eq!(model.input_names, INPUT_NAMES);
    assert_eq!(&INPUT_NAMES[..32], &ach_core::strategy_policy::INPUT_NAMES_V2);
    let anchors = [21, 22, 23, 36, 24];
    for (expected, anchor) in anchors.into_iter().enumerate() {
        let mut inputs = vec![0.; INPUT_NAMES.len()];
        inputs[anchor] = 1.;
        assert_eq!(model.choose(&inputs, &[true; 5]).unwrap(), expected);
    }
}

#[test]
fn wider_v3_anchors_preserve_every_teacher_choice() {
    for hidden in [16, 32] {
        let model = anchored_model(hidden).unwrap();
        for (expected, anchor) in [21, 22, 23, 36, 24].into_iter().enumerate() {
            let mut inputs = vec![0.; INPUT_NAMES.len()];
            inputs[anchor] = 1.;
            assert_eq!(model.choose(&inputs, &[true; 5]).unwrap(), expected);
        }
    }
}

#[test]
fn typed_features_preserve_v2_prefix_and_separate_hostile_categories() {
    let mut v2 = [0.; 32];
    v2[21] = 1.;
    let features = typed_features(&v2, 2, 3, true, false, false).unwrap();
    assert_eq!(&features[..32], &v2);
    assert!((features[32] - 0.2_f32.tanh()).abs() < 1e-6);
    assert!((features[33] - 0.3_f32.tanh()).abs() < 1e-6);
    assert_eq!(features[34], 1.);
    assert_eq!(&features[35..], &[0., 0.]);
    v2[0] = f32::NAN;
    assert!(typed_features(&v2, 0, 0, false, false, false).is_err());
}

#[test]
fn doctrine_profiles_encode_distinct_physical_preferences_and_energy_allocation() {
    let eco = doctrine(0).unwrap();
    let defense = doctrine(1).unwrap();
    let raider = doctrine(2).unwrap();
    let siege = doctrine(3).unwrap();
    let energy = doctrine(4).unwrap();
    assert_eq!(eco.construction_preference, &["armmex", "armsolar", "armwin", "armllt"]);
    assert_eq!(defense.construction_preference[0], "armllt");
    assert_eq!(defense.factory_preference, &["armwar", "armpw"]);
    assert_eq!(raider.factory_preference[0], "armpw");
    assert_eq!(siege.factory_preference, &["armrock", "armwar", "armpw"]);
    assert_eq!(energy.construction_preference[0], "armsolar");
    assert_eq!((energy.economy_share, energy.military_share), (0.65, 0.35));
    assert_eq!((defense.defense_priority, defense.defense_multiplier), (210, 1.6));
    assert_eq!((raider.raid_priority, raider.raid_multiplier), (190, 1.6));
    assert!(doctrine(5).is_err());
}

#[test]
fn v3_model_validation_rejects_misordered_or_legacy_schemas() {
    let mut model = identity_model().unwrap();
    assert!(validate_model(&model).is_ok());
    model.action_names.swap(0, 1);
    assert!(validate_model(&model).is_err());
    let legacy = ach_core::strategy_policy::identity_model_v2().unwrap();
    assert!(validate_model(&legacy).is_err());
}
