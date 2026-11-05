//! Focused source producer/config/geometry tests. No World or native ticks.
use super::*;
use ach_core::{
    ActorSnapshot, Point2, Tick,
    static_footprint::{self as shape, Cardinal, Orientation},
};
fn catalog_with(edit: impl FnOnce(&mut minibar::UnitDef)) -> minibar::WorldCatalog {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/square-factory-observation-catalog.json");
    let mut source = minibar::catalog::load_catalog(&path).unwrap();
    edit(source.units.get_mut("corlab").unwrap());
    minibar::WorldCatalog::new(source.units.into_values().collect()).unwrap()
}
fn catalog() -> minibar::WorldCatalog {
    catalog_with(|_| {})
}
fn frame(c: &minibar::WorldCatalog, names: &[&str]) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2048., 1536.));
    for name in names {
        let (_, d) = c.get_by_name(name).unwrap();
        s.profiles
            .insert(name.to_string(), crate::observation::profile(d));
    }
    s.validate().unwrap();
    s
}
fn enabled() -> crate::EpisodeConfig {
    serde_json::from_value(
        serde_json::json!({"observation_profile":"native_centered_square_factories"}),
    )
    .unwrap()
}
#[test]
fn actual_episode_config_selects_real_catalog_square_fact() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    assert!(s.profiles["corlab"].combat.static_footprint.is_none());
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    let f = s.profiles["corlab"]
        .combat
        .static_footprint
        .expect("actual selected producer must deliver public square dimensions");
    assert_eq!((f.cells_x, f.cells_z), (6, 6));
    assert_eq!(f.half_extents(Orientation::UnionOfCardinals), (48., 48.));
}
#[test]
fn legacy_config_and_api_are_exact_noops() {
    let c = catalog();
    let mut s = frame(&c, &["corlab", "armrad", "legsrail"]);
    let before = serde_json::to_vec(&s).unwrap();
    let implicit = crate::EpisodeConfig::default();
    assert!(
        serde_json::to_value(&implicit)
            .unwrap()
            .get("observation_profile")
            .is_none()
    );
    implicit.apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
    let explicit: crate::EpisodeConfig =
        serde_json::from_value(serde_json::json!({"observation_profile":"legacy"})).unwrap();
    assert_eq!(
        serde_json::to_vec(&explicit).unwrap(),
        serde_json::to_vec(&implicit).unwrap()
    );
    apply_observation_profile(&c, &mut s, ObservationProfile::Legacy).unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
    assert!(s.profiles["corlab"].combat.static_footprint.is_none());
}
#[test]
fn profile_is_typed_and_explicit_only() {
    for bad in [
        serde_json::json!(true),
        serde_json::json!("public_static"),
        serde_json::json!(1),
        serde_json::Value::Null,
    ] {
        assert!(
            serde_json::from_value::<crate::EpisodeConfig>(
                serde_json::json!({"observation_profile":bad})
            )
            .is_err()
        );
    }
    assert_eq!(
        serde_json::to_value(enabled()).unwrap()["observation_profile"],
        "native_centered_square_factories"
    );
}
#[test]
fn only_existing_known_profiles_receive_size_and_no_entity_facts_change() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    let mut expected = s.clone();
    let fp = shape::StaticFootprint::from_catalog_cells(6, 6).unwrap();
    expected
        .profiles
        .get_mut("corlab")
        .unwrap()
        .combat
        .static_footprint = Some(fp);
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(
        serde_json::to_vec(&s).unwrap(),
        serde_json::to_vec(&expected).unwrap()
    );
    assert!(!s.profiles.contains_key("armlab"));
    assert!(c.get_by_name("armlab").is_some());
    assert!(s.contacts.is_empty() && s.units.is_empty());
}
#[test]
fn non_square_and_other_roles_receive_no_new_fact() {
    let c = catalog_with(|d| d.strategic.footprint = [4, 6]);
    let mut s = frame(&c, &["corlab", "armrad", "legsrail", "legstr"]);
    let before = serde_json::to_vec(&s).unwrap();
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn existing_truthful_fields_are_preserved_and_application_is_idempotent() {
    let c = catalog_with(|d| d.strategic.footprint = [4, 6]);
    let mut s = frame(&c, &["corlab", "armrad"]);
    // Compatibility state: a prior truthful catalog-size producer already disclosed it.
    // This is not a claimed new-profile grant or the six-case qualification producer.
    for name in ["corlab", "armrad"] {
        let (_, d) = c.get_by_name(name).unwrap();
        s.profiles.get_mut(name).unwrap().combat.static_footprint =
            shape::StaticFootprint::from_catalog_cells(
                d.strategic.footprint[0].into(),
                d.strategic.footprint[1].into(),
            );
    }
    let before = serde_json::to_vec(&s).unwrap();
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    let before = serde_json::to_vec(&s).unwrap();
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn invalid_source_dimensions_remain_unknown() {
    for cells in [[0, 0], [65, 65], [0, 6]] {
        let c = catalog_with(|d| d.strategic.footprint = cells);
        let mut s = frame(&c, &["corlab"]);
        enabled().apply_observation_profile(&c, &mut s).unwrap();
        assert!(s.profiles["corlab"].combat.static_footprint.is_none());
    }
}
#[test]
fn unsupported_native_factory_placement_contract_receives_no_fact() {
    for which in 0..3 {
        let c = catalog_with(|d| match which {
            0 => d.strategic.is_mobile = true,
            1 => d.strategic.is_building = false,
            _ => d.movement.max_speed = 1.,
        });
        let mut s = frame(&c, &["corlab"]);
        enabled().apply_observation_profile(&c, &mut s).unwrap();
        assert!(s.profiles["corlab"].combat.static_footprint.is_none());
    }
}
#[test]
fn invalid_source_identity_is_atomic_and_legacy_does_not_add_validation() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    let mut missing = s.profiles["corlab"].clone();
    missing.name = "zzz-missing".into();
    s.profiles.insert(missing.name.clone(), missing);
    s.validate().unwrap();
    let before = serde_json::to_vec(&s).unwrap();
    assert!(enabled().apply_observation_profile(&c, &mut s).is_err());
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
    crate::EpisodeConfig::default()
        .apply_observation_profile(&c, &mut s)
        .unwrap();
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn contradictory_existing_dimensions_are_rejected_not_overwritten() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    s.profiles
        .get_mut("corlab")
        .unwrap()
        .combat
        .static_footprint = shape::StaticFootprint::from_catalog_cells(4, 4);
    let before = serde_json::to_vec(&s).unwrap();
    assert!(enabled().apply_observation_profile(&c, &mut s).is_err());
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn source_role_mismatch_is_rejected_without_partial_grant() {
    let c = catalog();
    let mut s = frame(&c, &["corlab", "legsrail"]);
    s.profiles.get_mut("legsrail").unwrap().role = ach_core::UnitRole::Structure;
    let before = serde_json::to_vec(&s).unwrap();
    assert!(enabled().apply_observation_profile(&c, &mut s).is_err());
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn actual_square_factory_source_snap_and_cardinal_sizes_agree() {
    let c = catalog();
    let (_, d) = c.get_by_name("corlab").unwrap();
    let mut s = frame(&c, &["corlab"]);
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    let f = s.profiles["corlab"].combat.static_footprint.unwrap();
    for (facing, cardinal) in [
        (minibar::placement::BuildFacing::East, Cardinal::East),
        (minibar::placement::BuildFacing::West, Cardinal::West),
        (minibar::placement::BuildFacing::North, Cardinal::North),
        (minibar::placement::BuildFacing::South, Cardinal::South),
    ] {
        let p = minibar::placement::snap_position(
            minibar::Vec2::new(1280., 768.),
            d.strategic.footprint,
            facing,
        );
        assert_eq!(p, minibar::Vec2::new(1280., 768.));
        assert_eq!(f.half_extents(Orientation::Known(cardinal)), (48., 48.));
    }
}
#[test]
fn published_dimensions_do_not_drop_native_circle_or_closed_tangency() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    let radius = s.profiles["corlab"].combat.radius;
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(s.profiles["corlab"].combat.radius, radius);
    let center = Point2::new(256., 256.);
    let rect = shape::body_rect(
        center,
        s.profiles["corlab"].combat.static_footprint.unwrap(),
        Orientation::UnionOfCardinals,
        0.,
    )
    .unwrap();
    let path = [Point2::new(306., 180.), Point2::new(306., 332.)];
    let fact = shape::evaluate_path_with_blockers(
        &path,
        2.,
        &[rect.clone()],
        &[shape::CircleBody { center, radius }],
        None,
        0,
        1,
        None,
    );
    assert_eq!(fact.clear, Some(false));
    assert_eq!(fact.rectangle_bodies, 1);
    assert_eq!(fact.circle_bodies, 1);
    // Pure union negative: a larger native circle blocks where the same rectangle is clear.
    let path = [Point2::new(318., 180.), Point2::new(318., 332.)];
    assert_eq!(
        shape::evaluate_path_with_blockers(&path, 2., &[rect.clone()], &[], None, 0, 1, None).clear,
        Some(true)
    );
    assert_eq!(
        shape::evaluate_path_with_blockers(
            &path,
            2.,
            &[rect],
            &[shape::CircleBody {
                center,
                radius: 64.
            }],
            None,
            0,
            1,
            None
        )
        .clear,
        Some(false)
    );
}

#[test]
fn native_circle_and_anchor_critical_contradictions_reject_atomically() {
    for which in 0..4 {
        let c = catalog();
        let mut s = frame(&c, &["armlab", "corlab"]);
        let p = s.profiles.get_mut("corlab").unwrap();
        match which {
            0 => p.combat.radius *= 0.5,
            1 => p.speed = 1.,
            2 => p.combat.ground_movement = false,
            _ => p.combat.immutable_unarmed_static = false,
        }
        s.validate().unwrap();
        let before = serde_json::to_vec(&s).unwrap();
        assert!(enabled().apply_observation_profile(&c, &mut s).is_err());
        assert_eq!(
            serde_json::to_vec(&s).unwrap(),
            before,
            "earlier armlab addition must stay unpublished"
        );
        crate::EpisodeConfig::default()
            .apply_observation_profile(&c, &mut s)
            .unwrap();
        assert_eq!(
            serde_json::to_vec(&s).unwrap(),
            before,
            "Legacy adds no new validation"
        );
    }
}
#[test]
fn forged_empty_mount_claim_cannot_certify_an_armed_factory() {
    let source_weapons = catalog().get_by_name("corak").unwrap().1.weapons.clone();
    // Explicit source fault fixture, not a changed qualification actor/catalog.
    let c = catalog_with(|d| d.weapons = source_weapons);
    let mut s = frame(&c, &["armlab", "corlab"]);
    assert!(!s.profiles["corlab"].combat.immutable_unarmed_static);
    s.profiles
        .get_mut("corlab")
        .unwrap()
        .combat
        .immutable_unarmed_static = true;
    let before = serde_json::to_vec(&s).unwrap();
    assert!(enabled().apply_observation_profile(&c, &mut s).is_err());
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
#[test]
fn source_critical_binding_does_not_overvalidate_truthful_aim_facts() {
    let c = catalog();
    let mut s = frame(&c, &["corlab"]);
    let aim = c
        .get_by_name("corlab")
        .unwrap()
        .1
        .movement
        .collision_mid_y();
    s.profiles.get_mut("corlab").unwrap().combat.aim_height = Some(aim);
    enabled().apply_observation_profile(&c, &mut s).unwrap();
    assert_eq!(s.profiles["corlab"].combat.aim_height, Some(aim));
    assert!(s.profiles["corlab"].combat.static_footprint.is_some());
}
#[test]
fn profile_inventory_bound_rejects_before_partial_grants() {
    let c = catalog();
    let mut s = frame(&c, &["armlab"]);
    let p = s.profiles["armlab"].clone();
    for index in 0..4096 {
        let mut extra = p.clone();
        extra.name = format!("unknown-{index}");
        s.profiles.insert(extra.name.clone(), extra);
    }
    s.validate().unwrap();
    let before = serde_json::to_vec(&s).unwrap();
    let error = enabled().apply_observation_profile(&c, &mut s).unwrap_err();
    assert!(error.to_string().contains("inventory bound"));
    assert_eq!(serde_json::to_vec(&s).unwrap(), before);
}
