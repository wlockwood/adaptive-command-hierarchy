use ach_core::{combat_range::*, range_envelope::*, terrain::*, *};
use std::sync::Arc;

fn envelope() -> PrimaryRangeEnvelope {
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

fn profile(name: &str) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.0,
        cost: ResourceAmount::default(),
        build_time: 1.0,
        build_power: 0.0,
        speed: 10.0,
        range: 100.0,
        damage: 10.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            ground_movement: true,
            aim_height: Some(6.0),
            ..Default::default()
        },
    }
}

fn fixture() -> (ActorSnapshot, OwnUnit, Contact) {
    let mut snapshot = ActorSnapshot::empty(0, Tick(1), Point2::new(200.0, 100.0));
    let mut gun = profile("gun");
    gun.combat.range_envelope = Some(envelope());
    snapshot.profiles.insert("gun".into(), gun);
    snapshot.profiles.insert("target".into(), profile("target"));
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 3,
            rows: 2,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 100.0,
            step_z: 100.0,
            values: vec![80.0, 40.0, 0.0, 80.0, 40.0, 0.0],
        },
        passability: vec![],
        metal_nodes: vec![],
    }));
    let own = OwnUnit {
        id: UnitId(1),
        definition: "gun".into(),
        position: Point2::new(100.0, 50.0),
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Combat,
        range: 100.0,
        speed: 10.0,
    };
    let target = Contact {
        id: UnitId(2),
        position: Point2::new(100.0, 50.0),
        identity: Some("target".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    };
    snapshot.units.push(own.clone());
    snapshot.contacts.push(target.clone());
    (snapshot, own, target)
}

#[test]
fn candidate_ground_height_and_both_catalog_offsets_control_primary_reach() {
    let (snapshot, own, target) = fixture();
    let uphill = primary_reach_at(&snapshot, &own, Point2::new(200.0, 50.0), &target).unwrap();
    let flat = primary_reach_at(&snapshot, &own, own.position, &target).unwrap();
    let downhill = primary_reach_at(&snapshot, &own, Point2::new(0.0, 50.0), &target).unwrap();
    assert!((flat - 100.0).abs() < 1e-3);
    assert!((uphill - 82.8295).abs() < 1e-3);
    assert!((downhill - 117.2981).abs() < 1e-3);
    let mut changed = snapshot.clone();
    changed
        .profiles
        .get_mut("target")
        .unwrap()
        .combat
        .aim_height = Some(46.0);
    assert!(
        (primary_reach_at(&changed, &own, own.position, &target).unwrap() - uphill).abs() < 1e-3
    );
}

#[test]
fn enabled_reach_requires_public_ground_known_identity_offsets_and_ground_participants() {
    let (snapshot, own, target) = fixture();
    let mut missing = vec![];
    let mut s = snapshot.clone();
    s.known_terrain = None;
    missing.push(s);
    let mut s = snapshot.clone();
    s.profiles.get_mut("target").unwrap().combat.aim_height = None;
    missing.push(s);
    let mut s = snapshot.clone();
    s.profiles.get_mut("target").unwrap().combat.ground_movement = false;
    missing.push(s);
    let mut s = snapshot.clone();
    s.profiles.get_mut("gun").unwrap().combat.ground_movement = false;
    missing.push(s);
    let mut s = snapshot.clone();
    s.profiles.remove("target");
    missing.push(s);
    for s in missing {
        assert_eq!(primary_reach_at(&s, &own, own.position, &target), None);
        assert_eq!(maximum_primary_reach(&s, &own, &target), None);
    }
    let mut unknown = target.clone();
    unknown.identity = None;
    assert_eq!(
        primary_reach_at(&snapshot, &own, own.position, &unknown),
        None
    );
    assert_eq!(maximum_primary_reach(&snapshot, &own, &unknown), None);
    for point in [Point2::new(-1.0, 50.0), Point2::new(f32::NAN, 50.0)] {
        assert_eq!(primary_reach_at(&snapshot, &own, point, &target), None);
    }
    let mut unknown_ground = target.clone();
    unknown_ground.position.x = 201.0;
    assert_eq!(
        maximum_primary_reach(&snapshot, &own, &unknown_ground),
        None
    );
}

#[test]
fn noncannon_has_no_downhill_bonus_and_cylinder_bound_stays_nominal() {
    let (mut snapshot, own, target) = fixture();
    snapshot
        .profiles
        .get_mut("gun")
        .unwrap()
        .combat
        .range_envelope
        .as_mut()
        .unwrap()
        .ballistic = false;
    let reach = primary_reach_at(&snapshot, &own, Point2::new(0.0, 50.0), &target).unwrap();
    assert!(reach < own.range);
    assert_eq!(
        maximum_primary_reach(&snapshot, &own, &target),
        Some(own.range)
    );
    let mut block = envelope();
    block.cylinder_targeting = 0.5;
    snapshot
        .profiles
        .get_mut("gun")
        .unwrap()
        .combat
        .range_envelope = Some(block);
    assert!(
        (primary_reach_at(&snapshot, &own, Point2::new(0.0, 50.0), &target).unwrap() - 100.0).abs()
            < 1e-3
    );
    assert_eq!(
        maximum_primary_reach(&snapshot, &own, &target),
        Some(own.range)
    );
}

#[test]
fn maximum_reach_bounds_all_public_ground_candidates_without_replacing_scalar() {
    let (snapshot, own, target) = fixture();
    let bound = maximum_primary_reach(&snapshot, &own, &target).unwrap();
    assert!(
        (bound - primary_reach_at(&snapshot, &own, Point2::new(0.0, 50.0), &target).unwrap()).abs()
            < 1e-3
    );
    for x in 0..=200 {
        assert!(
            primary_reach_at(&snapshot, &own, Point2::new(x as f32, 50.0), &target).unwrap()
                <= bound + 1e-3
        );
    }
    assert_eq!(snapshot.profiles["gun"].range, 100.0);
    assert_eq!(own.range, 100.0);
}

#[test]
fn maximum_reach_covers_nonmonotonic_explicit_downhill_smoothing_peak() {
    let (mut snapshot, own, mut target) = fixture();
    let terrain = Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
    terrain.heights.values = vec![100.0, 50.0, 0.0, 100.0, 50.0, 0.0];
    let envelope = snapshot
        .profiles
        .get_mut("gun")
        .unwrap()
        .combat
        .range_envelope
        .as_mut()
        .unwrap();
    envelope.height_boost_factor = 0.0;
    envelope.height_mod = 1.0;
    target.position = Point2::new(200.0, 50.0);
    let context = CombatRangeContext::new(&snapshot);
    let peak = context
        .primary_reach_at(&own, Point2::new(100.0, 50.0), &target)
        .unwrap();
    let maximum_ground_reach = context
        .primary_reach_at(&own, Point2::new(0.0, 50.0), &target)
        .unwrap();
    assert!(peak > maximum_ground_reach);
    let bound = context.maximum_primary_reach(&own, &target).unwrap();
    assert!(bound >= peak);
    for x in 0..=200 {
        let reach = context
            .primary_reach_at(&own, Point2::new(x as f32, 50.0), &target)
            .unwrap();
        assert!(
            reach <= bound + 1e-3,
            "candidate x={x}: {reach} > bound {bound}"
        );
    }
}

#[test]
fn reusable_range_context_matches_pure_convenience_queries() {
    let (snapshot, own, target) = fixture();
    let context = CombatRangeContext::new(&snapshot);
    for candidate in [
        own.position,
        Point2::new(0.0, 50.0),
        Point2::new(200.0, 50.0),
    ] {
        assert_eq!(
            context.primary_reach_at(&own, candidate, &target),
            primary_reach_at(&snapshot, &own, candidate, &target)
        );
    }
    assert_eq!(
        context.maximum_primary_reach(&own, &target),
        maximum_primary_reach(&snapshot, &own, &target)
    );
}

#[test]
fn legacy_missing_envelope_uses_scalar_without_new_fact_requirements() {
    let (mut snapshot, own, mut target) = fixture();
    snapshot
        .profiles
        .get_mut("gun")
        .unwrap()
        .combat
        .range_envelope = None;
    snapshot.known_terrain = None;
    target.identity = None;
    assert_eq!(
        primary_reach_at(&snapshot, &own, own.position, &target),
        Some(own.range)
    );
    assert_eq!(
        maximum_primary_reach(&snapshot, &own, &target),
        Some(own.range)
    );
}

#[test]
fn aim_height_is_omitted_by_default_and_only_finite_values_validate() {
    let plain = serde_json::to_value(CombatProfile::default()).unwrap();
    assert!(plain.get("aim_height").is_none());
    let old: CombatProfile = serde_json::from_str("{}").unwrap();
    assert_eq!(old.aim_height, None);
    let (mut snapshot, _, _) = fixture();
    for height in [0.0, -1.0, 6.0] {
        snapshot
            .profiles
            .get_mut("target")
            .unwrap()
            .combat
            .aim_height = Some(height);
        assert!(snapshot.validate().is_ok());
    }
    for height in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        snapshot
            .profiles
            .get_mut("target")
            .unwrap()
            .combat
            .aim_height = Some(height);
        assert!(snapshot.validate().is_err());
    }
}

#[test]
fn uncertain_contact_does_not_certify_height_at_its_center() {
    let (snapshot, own, mut target) = fixture();
    target.position_error = 64.;
    assert_eq!(
        primary_reach_at(&snapshot, &own, own.position, &target),
        None
    );
    assert_eq!(maximum_primary_reach(&snapshot, &own, &target), None);
}
