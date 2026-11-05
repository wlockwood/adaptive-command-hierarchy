use super::*;

fn fixture() -> (CompiledMap, UnitDef) {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extractor_node_sites");
    let catalog = minibar::WorldCatalog::new(
        minibar::catalog::load_catalog(&root.join("catalog.json"))
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let source = std::fs::read_to_string(root.join("map.json")).unwrap();
    let map = CompiledMap::compile(
        minibar::MapSource::from_json(&source, Default::default())
            .unwrap()
            .0,
    )
    .unwrap();
    (map, catalog.get_by_name("armmex").unwrap().1.clone())
}

#[test]
fn observed_position_is_never_resnapped_but_planned_site_crosses_native_tie() {
    let (mut map, mex) = fixture();
    map.metal_nodes.truncate(2);
    map.metal_nodes[0].x = 1024.;
    map.metal_nodes[0].z = 1024.;
    map.metal_nodes[1].x = 1056.;
    map.metal_nodes[1].z = 1024.;
    let position = Point2::new(1041., 1024.);
    assert_eq!(
        map.nearest_metal_node(position.x, position.z, 500.),
        Some(1)
    );
    let observed = bind_observed(&map, &mex, position).unwrap();
    assert_eq!(observed.node, 1);
    assert_eq!(observed.position, position);
    let planned = bind_planned(&map, &mex, position, BuildFacing::West).unwrap();
    assert_eq!(
        planned.node, 0,
        "native snap moves to exact tie; source lower-index wins"
    );
    assert_eq!(planned.position, Point2::new(1040., 1024.));
}

#[test]
fn planned_facing_uses_native_rotated_footprint() {
    let (map, mut mex) = fixture();
    // Pure geometry boundary profile only; no production catalog or World edit.
    mex.strategic.footprint = [3, 4];
    let p = Point2::new(769., 769.);
    for (f, n) in [
        (BuildFacing::East, minibar::BuildFacing::East),
        (BuildFacing::North, minibar::BuildFacing::North),
    ] {
        let expected = minibar::placement::snap_position(
            minibar::Vec2::new(p.x, p.z),
            mex.strategic.footprint,
            n,
        );
        let bound = bind_planned(&map, &mex, p, f).unwrap();
        assert_eq!(bound.position, Point2::new(expected.x, expected.z));
    }
}

#[test]
fn legal_center_is_unchanged_and_does_no_fallback_geometry() {
    let (map, mex) = fixture();
    let home = Point2::new(768., 768.);
    let candidate = candidate_for_node(&map, &mex, 0, home, Some((home, 700.))).unwrap();
    assert!(!candidate.offset);
    assert_eq!(candidate.geometry_checks, 0);
    assert_eq!(candidate.binding.position, home);
}

#[test]
fn large_outside_center_gets_one_exact_source_bound_home_site() {
    let (map, mex) = fixture();
    let home = Point2::new(768., 768.);
    assert!(Point2::new(map.metal_nodes[2].x, map.metal_nodes[2].z).distance(home) > 700.);
    let candidate =
        candidate_for_node(&map, &mex, 2, Point2::new(896., 768.), Some((home, 700.))).unwrap();
    assert!(candidate.offset);
    assert!(candidate.geometry_checks <= 9);
    assert_eq!(candidate.binding.node, 2);
    assert!(candidate.binding.position.distance(home) <= 700.);
    assert_eq!(
        map.nearest_metal_node(
            candidate.binding.position.x,
            candidate.binding.position.z,
            500.
        ),
        Some(2)
    );
    assert!(candidate.binding.output > 0.);
}

#[test]
fn constructor_without_home_constraint_keeps_original_center() {
    let (map, mex) = fixture();
    let home = Point2::new(768., 768.);
    let candidate = candidate_for_node(&map, &mex, 2, home, None).unwrap();
    assert!(!candidate.offset);
    assert_eq!(candidate.binding.position, Point2::new(1920., 768.));
}

#[test]
fn disjoint_discs_are_known_impossible_without_search() {
    let (map, mex) = fixture();
    assert_eq!(
        candidate_for_node(
            &map,
            &mex,
            3,
            Point2::new(768., 768.),
            Some((Point2::new(768., 768.), 700.))
        ),
        Err(SitingFailure::Disjoint)
    );
}

#[test]
fn source_nearest_single_node_may_not_be_replaced_by_richer_farther_node() {
    let (mut map, mex) = fixture();
    map.metal_nodes.truncate(2);
    map.metal_nodes[0].x = 1024.;
    map.metal_nodes[0].z = 1024.;
    map.metal_nodes[0].yield_value = 1000.;
    map.metal_nodes[1].x = 1056.;
    map.metal_nodes[1].z = 1024.;
    map.metal_nodes[1].yield_value = 99999.;
    let bound = bind_observed(&map, &mex, Point2::new(1030., 1024.)).unwrap();
    assert_eq!(bound.node, 0);
    assert_eq!(
        bound.output,
        map.metal_yield_at(1030., 1024., 500.) as f64 * mex.strategic.extracts_metal as f64
    );
}

#[test]
fn invalid_or_unknown_source_cannot_fabricate_a_node() {
    let (map, mut mex) = fixture();
    assert_eq!(
        bind_observed(&map, &mex, Point2::new(f32::NAN, 768.)),
        Err(SitingFailure::InvalidSource)
    );
    mex.strategic.extracts_metal = 0.;
    assert_eq!(
        bind_observed(&map, &mex, Point2::new(768., 768.)),
        Err(SitingFailure::InvalidSource)
    );
}

#[test]
fn continuous_field_is_explicitly_unsupported_even_with_discrete_nodes() {
    let (map, mex) = fixture();
    let mut source: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/extractor_node_sites")
                .join("map.json"),
        )
        .unwrap(),
    )
    .unwrap();
    source["continuous_metal"] = serde_json::json!({"density":{"cols":2,"rows":2,
        "origin_x":0.,"origin_z":0.,"step_x":4096.,"step_z":4096.,"values":[1.,1.,1.,1.]},
        "extractor_radius":500.,"extraction_scale":0.001});
    let continuous = CompiledMap::compile(
        minibar::MapSource::from_json(&source.to_string(), Default::default())
            .unwrap()
            .0,
    )
    .unwrap();
    assert!(continuous.metal_field.is_some() && !continuous.metal_nodes.is_empty());
    assert_eq!(
        bind_observed(&continuous, &mex, Point2::new(768., 768.)),
        Err(SitingFailure::UnsupportedContinuous)
    );
    assert_eq!(
        candidate_for_node(&continuous, &mex, 0, Point2::new(768., 768.), None),
        Err(SitingFailure::UnsupportedContinuous)
    );
    assert!(map.metal_field.is_none());
}

#[test]
fn unresolved_nine_point_lens_stays_unknown_instead_of_known_empty() {
    let (mut map, mex) = fixture();
    map.metal_nodes[2].x = 1968.;
    let home = Point2::new(768., 768.);
    assert_eq!(
        home.distance(Point2::new(1968., 768.)),
        700. + mex.strategic.extract_range
    );
    assert_eq!(
        candidate_for_node(&map, &mex, 2, home, Some((home, 700.))),
        Err(SitingFailure::BoundedUnknown)
    );
}

#[test]
fn observed_binding_uses_exact_source_range_without_expanding_it() {
    let (map, mex) = fixture();
    assert_eq!(
        bind_observed(&map, &mex, Point2::new(1268., 768.))
            .unwrap()
            .node,
        0
    );
    assert_eq!(
        bind_observed(&map, &mex, Point2::new(1268.01, 768.)),
        Err(SitingFailure::NoNode)
    );
}

#[test]
fn zero_yield_cannot_become_a_positive_source_quote() {
    let (mut map, mex) = fixture();
    map.metal_nodes[0].yield_value = 0.;
    assert_eq!(
        bind_observed(&map, &mex, Point2::new(768., 768.)),
        Err(SitingFailure::NoYield)
    );
}
