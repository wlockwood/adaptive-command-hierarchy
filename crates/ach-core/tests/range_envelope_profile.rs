//! The optional primary-mount range block on `CombatProfile` (ACH-1073 boundary):
//! default omission, strict deserialization and snapshot validation.
use ach_core::range_envelope::{PrimaryRangeEnvelope, RANGE_ENVELOPE_VERSION};
use ach_core::*;

fn block() -> PrimaryRangeEnvelope {
    PrimaryRangeEnvelope {
        version: RANGE_ENVELOPE_VERSION,
        ballistic: true,
        nominal_range: 100.0,
        mount_height: 6.0,
        height_mod: 0.8,
        cylinder_targeting: 0.0,
        projectile_speed: 150.0,
        projectile_gravity: 100.0,
        height_boost_factor: -1.0,
    }
}

fn profile(combat: CombatProfile) -> UnitProfile {
    UnitProfile {
        name: "gun".into(),
        health: 100.0,
        cost: ResourceAmount::new(1.0, 1.0),
        build_time: 1.0,
        build_power: 0.0,
        speed: 1.0,
        range: 100.0,
        damage: 10.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat,
    }
}

fn snapshot_with(combat: CombatProfile) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(100.0, 100.0));
    snapshot.profiles.insert("gun".into(), profile(combat));
    snapshot
}

#[test]
fn a_profile_without_the_block_serializes_exactly_as_before() {
    let json = serde_json::to_value(CombatProfile::default()).unwrap();
    assert!(json.get("range_envelope").is_none(), "{json}");
    let old: CombatProfile = serde_json::from_str(r#"{"radius": 12.0}"#).unwrap();
    assert_eq!(old.range_envelope, None);
    assert_eq!(
        old,
        CombatProfile {
            radius: 12.0,
            ..Default::default()
        }
    );
}

#[test]
fn the_block_round_trips_and_a_profile_with_it_is_not_default() {
    let combat = CombatProfile {
        range_envelope: Some(block()),
        ..Default::default()
    };
    let json = serde_json::to_value(combat).unwrap();
    assert_eq!(json["range_envelope"]["version"], 1);
    assert_eq!(json["range_envelope"]["ballistic"], true);
    let back: CombatProfile = serde_json::from_value(json).unwrap();
    assert_eq!(back, combat);
    // UnitProfile skips a default CombatProfile but must keep this one.
    let unit = serde_json::to_value(profile(combat)).unwrap();
    assert!(unit["combat"].get("range_envelope").is_some());
    let plain = serde_json::to_value(profile(CombatProfile::default())).unwrap();
    assert!(plain.get("combat").is_none());
}

#[test]
fn unknown_fields_in_the_block_and_in_the_profile_are_rejected() {
    let mut json = serde_json::to_value(CombatProfile {
        range_envelope: Some(block()),
        ..Default::default()
    })
    .unwrap();
    json["range_envelope"]["surprise"] = serde_json::json!(1);
    assert!(serde_json::from_value::<CombatProfile>(json).is_err());
    assert!(serde_json::from_str::<CombatProfile>(r#"{"range_envelope_v2": {}}"#).is_err());
}

#[test]
fn snapshot_validation_accepts_a_valid_block_and_rejects_invalid_ones() {
    assert!(snapshot_with(CombatProfile::default()).validate().is_ok());
    assert!(
        snapshot_with(CombatProfile {
            range_envelope: Some(block()),
            ..Default::default()
        })
        .validate()
        .is_ok()
    );
    let invalid = [
        PrimaryRangeEnvelope {
            version: 2,
            ..block()
        },
        PrimaryRangeEnvelope {
            height_mod: f32::NAN,
            ..block()
        },
        PrimaryRangeEnvelope {
            nominal_range: 0.0,
            ..block()
        },
        PrimaryRangeEnvelope {
            mount_height: -1.0,
            ..block()
        },
        PrimaryRangeEnvelope {
            mount_height: f32::INFINITY,
            ..block()
        },
        PrimaryRangeEnvelope {
            cylinder_targeting: 500.0,
            ..block()
        },
        PrimaryRangeEnvelope {
            projectile_gravity: 0.0,
            ..block()
        },
        PrimaryRangeEnvelope {
            height_boost_factor: f32::INFINITY,
            ..block()
        },
    ];
    for bad in invalid {
        assert!(
            snapshot_with(CombatProfile {
                range_envelope: Some(bad),
                ..Default::default()
            })
            .validate()
            .is_err(),
            "{bad:?} must be rejected"
        );
    }
}

#[test]
fn the_scalar_nominal_range_is_never_replaced() {
    let snapshot = snapshot_with(CombatProfile {
        range_envelope: Some(block()),
        ..Default::default()
    });
    assert_eq!(snapshot.profiles["gun"].range, 100.0);
    // A downhill reach beyond the scalar lives only in the query.
    let downhill = snapshot.profiles["gun"]
        .combat
        .range_envelope
        .unwrap()
        .horizontal_reach(0.0, -40.0, ach_core::range_envelope::TargetKind::Unit);
    assert!(downhill > snapshot.profiles["gun"].range);
}
