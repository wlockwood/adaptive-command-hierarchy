//! Pure construction admission against source map/catalog. No World or native step.
use ach_core::*;
use ach_minibar::{observation, opening::*, terrain_knowledge};
use minibar::{CompiledMap, MapSource, WorldCatalog};

const SITE: Point2 = Point2 { x: 2184., z: 1096. };
#[expect(clippy::excessive_precision, reason = "Preserve the exact recorded native evidence values.")]
const RECORDED: Point2 = Point2 {
    x: 2216.36474609375,
    z: 1109.1214599609375,
};

fn add(
    s: &mut ActorSnapshot,
    c: &WorldCatalog,
    id: u64,
    name: &str,
    position: Point2,
    active: bool,
) {
    let d = c.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position,
        health: d.health,
        max_health: d.health,
        active,
        role: observation::role(d),
        range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
        speed: d.movement.max_speed,
    });
    if let Some(class) = &d.strategic.movement_class {
        s.own_movement_classes.insert(UnitId(id), class.clone());
    }
}

fn fixture(start: Point2) -> (ActorSnapshot, CompiledMap, WorldCatalog) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source =
        std::fs::read_to_string(root.join("examples/bar-opening/pressure-v2/pressure-v2-map.json"))
            .unwrap();
    let (source, _) = MapSource::from_json(&source, Default::default()).unwrap();
    let map = CompiledMap::compile(source).unwrap();
    let c = WorldCatalog::new(
        minibar::catalog::load_catalog(&root.join("examples/bar-opening/wind-inputs/catalog.json"))
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let mut s = ActorSnapshot::empty(1, Tick(2033), Point2::new(map.width, map.depth));
    s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    for d in c.definitions() {
        s.profiles.insert(d.name.clone(), observation::profile(d));
    }
    add(&mut s, &c, 1, "armcom", start, true);
    for (id, name, x, z) in [
        (2, "armmex", 1984., 1088.),
        (3, "armsolar", 1992., 1192.),
        (4, "armwin", 2088., 1192.),
        (5, "armwin", 2104., 1096.),
        (6, "armlab", 2432., 1120.),
        (7, "armwin", 2104., 984.),
        (8, "armwin", 2184., 1000.),
    ] {
        add(&mut s, &c, id, name, Point2::new(x, z), true);
    }
    (s, map, c)
}
fn assess(
    s: &ActorSnapshot,
    map: &CompiledMap,
    c: &WorldCatalog,
    site: Point2,
) -> ConstructionSiteAssessment {
    assess_construction_site(
        s,
        map,
        c,
        UnitId(1),
        "armwin",
        site,
        opening::BuildFacing::East,
        SITE,
        &ConstructionSafetyConfig::default(),
        &[],
        &[],
    )
    .unwrap()
}
fn rectangle_gap(p: Point2, site: Point2) -> f32 {
    (p.x - p.x.clamp(site.x - 24., site.x + 24.)).hypot(p.z - p.z.clamp(site.z - 24., site.z + 24.))
}

#[test]
fn recorded_red2033_unbuilt_wind_overlap_gets_guarded_reposition_then_fresh_build_admission() {
    let (mut s, map, c) = fixture(RECORDED);
    assert!((rectangle_gap(RECORDED, SITE) - 8.364746).abs() < 0.001);
    assert_eq!(c.get_by_name("armcom").unwrap().1.movement.radius, 14.);
    let result = assess(&s, &map, &c, SITE);
    assert_eq!(
        result.status,
        ConstructionSiteStatus::NeedsReposition,
        "{result:?}"
    );
    assert!(!result.dispatchable());
    assert_eq!(result.route[0], RECORDED);
    assert_eq!(result.route.len(), 2);
    let goal = *result.route.last().unwrap();
    assert!(rectangle_gap(goal, SITE) > 14.);
    assert!(RECORDED.distance(goal) <= 96.);
    let builder = c.get_by_name("armcom").unwrap().1;
    assert!(goal.distance(SITE) <= builder.strategic.build_distance + 24. - 4.);
    s.units[0].position = goal;
    s.tick = Tick(2034);
    assert!(assess(&s, &map, &c, SITE).dispatchable());
}

#[test]
fn future_center_and_corner_are_not_actual_structures_but_final_body_must_clear() {
    for start in [SITE, Point2::new(2216., 1128.)] {
        let (s, map, c) = fixture(start);
        let result = assess(&s, &map, &c, SITE);
        assert_eq!(
            result.status,
            ConstructionSiteStatus::NeedsReposition,
            "{start:?}: {result:?}"
        );
        assert!(!result.dispatchable());
        assert!(rectangle_gap(*result.route.last().unwrap(), SITE) > 14.);
    }
}

#[test]
fn actual_deep_structure_and_actual_mobile_frame_overlap_are_not_prospective_escape() {
    let (s, map, c) = fixture(Point2::new(2432., 1120.));
    assert_eq!(
        assess(&s, &map, &c, SITE).status,
        ConstructionSiteStatus::NoRoute
    );
    let (mut s, map, c) = fixture(RECORDED);
    add(&mut s, &c, 90, "armflea", Point2::new(2228., 1109.), false);
    assert_eq!(
        assess(&s, &map, &c, SITE).status,
        ConstructionSiteStatus::NoRoute
    );
}

#[test]
fn current_threat_and_commander_tether_still_refuse() {
    let (mut s, map, c) = fixture(RECORDED);
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(2184., 1250.),
        identity: Some("armwar".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    assert_eq!(
        assess(&s, &map, &c, SITE).status,
        ConstructionSiteStatus::UnsafeThreat
    );
    s.contacts.clear();
    let result = assess_construction_site(
        &s,
        &map,
        &c,
        UnitId(1),
        "armwin",
        SITE,
        opening::BuildFacing::East,
        Point2::new(100., 100.),
        &ConstructionSafetyConfig::default(),
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(result.status, ConstructionSiteStatus::CommanderTether);
}

#[test]
fn blocked_start_terrain_and_outside_map_body_refuse() {
    let (mut s, _, c) = fixture(RECORDED);
    let class = s.own_movement_classes[&UnitId(1)].clone();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bytes =
        std::fs::read_to_string(root.join("examples/bar-opening/pressure-v2/pressure-v2-map.json"))
            .unwrap();
    let (mut source, _) = MapSource::from_json(&bytes, Default::default()).unwrap();
    let layer = source
        .passability
        .iter_mut()
        .find(|p| p.movement_class == class)
        .unwrap();
    let col = (RECORDED.x / layer.cell_size_x).floor() as usize;
    let row = (RECORDED.z / layer.cell_size_z).floor() as usize;
    layer.passable[row * layer.cols as usize + col] = false;
    let map = CompiledMap::compile(source).unwrap();
    s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    let result = assess(&s, &map, &c, SITE);
    assert!(
        !result.dispatchable() && result.status != ConstructionSiteStatus::NeedsReposition,
        "{result:?}"
    );
    let (mut s, map, c) = fixture(Point2::new(4., 24.));
    s.units.truncate(1);
    let result = assess(&s, &map, &c, Point2::new(24., 24.));
    assert!(
        !result.dispatchable() && result.status != ConstructionSiteStatus::NeedsReposition,
        "{result:?}"
    );
}

#[test]
fn final_station_must_be_in_source_build_reach() {
    let (s, map, c) = fixture(SITE);
    let mut definitions = c.definitions().to_vec();
    definitions
        .iter_mut()
        .find(|d| d.name == "armcom")
        .unwrap()
        .strategic
        .build_distance = 0.;
    let c = WorldCatalog::new(definitions).unwrap();
    let result = assess(&s, &map, &c, SITE);
    assert_eq!(
        result.status,
        ConstructionSiteStatus::NoRoute,
        "no clear body stance fits source build reach: {result:?}"
    );
}

#[test]
fn future_escape_cannot_cut_through_actual_frames_even_with_a_clear_endpoint() {
    let (mut s, map, c) = fixture(SITE);
    let mut bodies = Vec::new();
    for (index, (dx, dz)) in [(39., 0.), (-39., 0.), (0., 39.), (0., -39.)]
        .into_iter()
        .enumerate()
    {
        let center = Point2::new(SITE.x + dx, SITE.z + dz);
        add(&mut s, &c, 100 + index as u64, "armflea", center, false);
        bodies.push(terrain::TerrainObstacle {
            center,
            radius: c.get_by_name("armflea").unwrap().1.movement.radius,
        });
    }
    let result = assess(&s, &map, &c, SITE);
    assert_eq!(
        result.status,
        ConstructionSiteStatus::NeedsReposition,
        "{result:?}"
    );
    let service = s.known_terrain.as_ref().unwrap().service().unwrap();
    let class = &s.own_movement_classes[&UnitId(1)];
    let far = Point2::new(SITE.x + 64., SITE.z);
    assert_eq!(
        service
            .segment_with_obstacles_passable(class, far, far, 14., &bodies)
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        service
            .segment_with_obstacles_passable(class, SITE, far, 14., &bodies)
            .unwrap(),
        Some(false),
        "the tempting clear endpoint must not permit crossing an actual frame"
    );
    for segment in result.route.windows(2) {
        assert_eq!(
            service
                .segment_with_obstacles_passable(class, segment[0], segment[1], 14., &bodies)
                .unwrap(),
            Some(true)
        );
    }
}
