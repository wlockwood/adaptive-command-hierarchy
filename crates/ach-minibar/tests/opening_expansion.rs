//! Pure public geometry/economy decisions, without constructing a native World.
use ach_core::*;
use ach_minibar::{observation, opening::*, terrain_knowledge};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::collections::BTreeSet;
fn fixture() -> (ActorSnapshot, CompiledMap, WorldCatalog) {
    let value = serde_json::json!({"map_name":"public expansion test","map_size":[4096,4096],"water_level":-10,
        "terrain":{"heights":vec![vec![10.;65];65],"movement_classes":{"COMMANDER":vec![vec![true;64];64],"BOT3":vec![vec![true;64];64]}},
        "metal_spots":[{"x":768,"z":768,"worth":2000},{"x":1152,"z":768,"worth":2000},{"x":2048,"z":768,"worth":3000}],"geothermal_spots":[]});
    let mut map = CompiledMap::compile(
        MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/catalog.json");
    let catalog = WorldCatalog::new(
        minibar::catalog::load_catalog(&path)
            .unwrap()
            .units
            .into_values()
            .collect(),
    )
    .unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(2300), Point2::new(4096., 4096.));
    s.resources = ResourceAmount::new(200., 1000.);
    // Adapt fixture mask names to the source class, never infer from elevation.
    for name in ["armcom", "armck"] {
        let d = catalog.get_by_name(name).unwrap().1;
        let class = d.strategic.movement_class.as_ref().unwrap();
        if !map.passability.iter().any(|p| p.movement_class == *class) {
            let mut p = map.passability[0].clone();
            p.movement_class = class.clone();
            map.passability.push(p);
        }
    }
    s.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    for (id, name, position) in [
        (1, "armcom", Point2::new(640., 768.)),
        (2, "armck", Point2::new(992., 768.)),
        (3, "armmex", Point2::new(768., 768.)),
        (4, "armlab", Point2::new(1024., 1056.)),
    ] {
        add(&mut s, &catalog, id, name, position);
    }
    for d in catalog.definitions() {
        s.profiles.insert(d.name.clone(), observation::profile(d));
    }
    (s, map, catalog)
}
fn add(s: &mut ActorSnapshot, c: &WorldCatalog, id: u64, name: &str, position: Point2) {
    let d = c.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
        id: UnitId(id),
        definition: name.into(),
        position,
        health: d.health,
        max_health: d.health,
        active: true,
        role: observation::role(d),
        range: d.weapons.iter().map(|w| w.range).fold(0., f32::max),
        speed: d.movement.max_speed,
    });
    if let Some(class) = &d.strategic.movement_class {
        s.own_movement_classes.insert(UnitId(id), class.clone());
    }
}
#[test]
fn source_safe_home_expansion_and_forward_escort_are_distinguished() {
    let (mut s, m, c) = fixture();
    let cfg = ConstructionSafetyConfig::default();
    let home = Point2::new(640., 768.);
    let assess = |s: &ActorSnapshot, builder, position| {
        assess_construction_site(
            s,
            &m,
            &c,
            builder,
            "armmex",
            position,
            opening::BuildFacing::East,
            home,
            &cfg,
            &[],
            &[],
        )
        .unwrap()
    };
    assert_eq!(
        assess(&s, UnitId(2), Point2::new(1152., 768.)).status,
        ConstructionSiteStatus::HomeClear
    );
    assert_eq!(
        assess(&s, UnitId(2), Point2::new(2048., 768.)).status,
        ConstructionSiteStatus::NeedsEscort
    );
    add(&mut s, &c, 5, "armwar", Point2::new(1888., 768.));
    assert_eq!(
        assess(&s, UnitId(2), Point2::new(2048., 768.)).status,
        ConstructionSiteStatus::EscortedClear
    );
    assert_eq!(
        assess(&s, UnitId(1), Point2::new(2048., 768.)).status,
        ConstructionSiteStatus::CommanderTether
    );
}
#[test]
fn current_anonymous_threat_blocks_only_relevant_routes_and_lost_sites_cool_down() {
    let (mut s, m, c) = fixture();
    let cfg = ConstructionSafetyConfig::default();
    let home = Point2::new(640., 768.);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1200., 800.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 32.,
    });
    let assess = |s: &ActorSnapshot, losses: &[LostConstructionSite]| {
        assess_construction_site(
            s,
            &m,
            &c,
            UnitId(2),
            "armmex",
            Point2::new(1152., 768.),
            opening::BuildFacing::East,
            home,
            &cfg,
            losses,
            &[],
        )
        .unwrap()
    };
    assert_eq!(assess(&s, &[]).status, ConstructionSiteStatus::UnsafeThreat);
    s.contacts[0].position = Point2::new(3500., 3500.);
    assert!(assess(&s, &[]).dispatchable());
    assert_eq!(
        assess(
            &s,
            &[LostConstructionSite {
                position: Point2::new(1152., 768.),
                tick: Tick(2200)
            }]
        )
        .status,
        ConstructionSiteStatus::LostSiteCooldown
    );
}
#[test]
fn economic_choice_uses_public_metal_and_source_cost_without_hoarding_cash() {
    let (s, m, c) = fixture();
    let cfg = AdaptiveEconomyConfig::default();
    let busy = BTreeSet::new();
    let cash = opening_economy(&s);
    let offers = rank_economic_construction(
        &s,
        &m,
        &c,
        &cfg,
        &cash,
        Point2::new(640., 768.),
        9000,
        &busy,
        &[],
        &[],
        &[],
    )
    .unwrap();
    let first = offers.first().unwrap();
    assert_eq!(first.definition, "armmex");
    assert_eq!(first.builder, UnitId(2));
    assert!(first.reason.contains("metal"));
    assert_eq!(first.position, Point2::new(1152., 768.));
    assert!(first.source_cost.metal > 0.);
    assert!(
        rank_economic_construction(
            &s,
            &m,
            &c,
            &cfg,
            &cash,
            Point2::new(640., 768.),
            s.tick.0 + 10,
            &busy,
            &[],
            &[],
            &[]
        )
        .unwrap()
        .is_empty()
    );
}
fn opening_economy(s: &ActorSnapshot) -> EconomicForecast {
    EconomicForecast {
        stocks: s.resources,
        capacity: ResourceAmount::new(1000., 1200.),
        income: ResourceAmount::new(4., 65.),
        upkeep: ResourceAmount::new(0., 3.),
        committed: ResourceAmount::new(10., 60.),
        remaining_authorization: ResourceAmount::new(1000., 10000.),
        expected_wind: 14.9,
        wind_allowed: true,
    }
}

#[test]
fn idle_constructor_clears_source_factory_exit_before_next_unit_finishes() {
    let (mut s, m, c) = fixture();
    s.units.retain(|u| matches!(u.id.0, 1 | 2));
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position = Point2::new(939.5, 736.);
    add(&mut s, &c, 20, "armlab", Point2::new(864., 736.));
    let goal = factory_exit_clearance_goal(&s, &m, &c, UnitId(2))
        .unwrap()
        .expect("source exit must clear");
    assert!(goal.distance(Point2::new(864., 736.)) > 100.);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .position = Point2::new(1200., 736.);
    assert!(
        factory_exit_clearance_goal(&s, &m, &c, UnitId(2))
            .unwrap()
            .is_none()
    );
}

#[test]
fn meeting_a_minimum_income_target_does_not_stop_profitable_growth_under_real_metal_drain() {
    let (mut s, m, c) = fixture();
    s.resources.metal = 10.;
    let cfg = AdaptiveEconomyConfig::default();
    let mut forecast = opening_economy(&s);
    forecast.income.metal = cfg.target_metal_income;
    forecast.committed.metal = 20.;
    let offers = rank_economic_construction(
        &s,
        &m,
        &c,
        &cfg,
        &forecast,
        Point2::new(640., 768.),
        9000,
        &BTreeSet::new(),
        &[],
        &[],
        &[],
    )
    .unwrap();
    assert!(offers.iter().any(|offer| offer.definition == "armmex"));
}

#[test]
fn bootstrap_factory_placement_preserves_public_extractor_sites() {
    let (_, map, catalog) = fixture();
    let step = |definition: &str, position: Point2| {
        serde_json::from_value::<OpeningBuildStep>(serde_json::json!({"definition":definition,"position":position,"facing":"east","deadline_ticks":6000,"after":[]})).unwrap()
    };
    let mut plans = vec![
        step("armmex", Point2::new(768., 768.)),
        step("armlab", Point2::new(1152., 768.)),
    ];
    assert!(
        relocate_bootstrap_factory(&mut plans, &map, &catalog, Point2::new(640., 768.)).unwrap()
    );
    assert_eq!(plans[0].position, Point2::new(768., 768.));
    assert!(plans[1].position.distance(Point2::new(1152., 768.)) >= 96.);
    let saved = plans[1].position;
    assert!(
        !relocate_bootstrap_factory(&mut plans, &map, &catalog, Point2::new(640., 768.)).unwrap()
    );
    assert_eq!(saved, plans[1].position);
}

#[test]
fn relocated_source_bootstraps_keep_qualified_power_clusters_on_both_layouts_and_sides() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion");
    for layout in ["open", "ridge"] {
        let path = root.join(format!("{layout}-protected.json"));
        let mut cfg: OpeningConfig =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        cfg.resolve_paths(&root);
        cfg.validate().unwrap();
        let (source, _) = MapSource::from_json(
            &std::fs::read_to_string(&cfg.map_path).unwrap(),
            Default::default(),
        )
        .unwrap();
        let map = CompiledMap::compile(source).unwrap();
        let catalog = WorldCatalog::new(
            minibar::catalog::load_catalog(&cfg.catalog_path)
                .unwrap()
                .units
                .into_values()
                .collect(),
        )
        .unwrap();
        for side in 0..2 {
            relocate_bootstrap_factory(
                &mut cfg.plans[side],
                &map,
                &catalog,
                cfg.starts[side].position,
            )
            .unwrap();
            let mut s = ActorSnapshot::empty(side as u8, Tick(0), cfg.map_size);
            add(&mut s, &catalog, 1, "armcom", cfg.starts[side].position);
            let (plan, decision) = prepare_energy_plan(&cfg, side, &s, &map, &catalog).unwrap();
            assert!(!plan.is_empty());
            assert!(decision.cluster_radius < 430.);
        }
    }
}
