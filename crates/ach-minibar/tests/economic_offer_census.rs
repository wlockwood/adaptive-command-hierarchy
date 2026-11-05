//! Passive census must expose real filtering without changing offers; no World.
//! Node eligibility is public observation input; these tests never construct a World.
use ach_core::*;
use ach_minibar::{observation, opening::*, terrain_knowledge};
use minibar::{CompiledMap, MapSource, WorldCatalog};
use std::collections::BTreeSet;

fn fixture() -> (ActorSnapshot, CompiledMap, WorldCatalog, EconomicForecast) {
    let nodes = (0..10)
        .map(|i| serde_json::json!({"x":1152 + i * 48,"z":1024,"worth":2000}))
        .collect::<Vec<_>>();
    let value = serde_json::json!({
        "map_name":"observed economic nodes","map_size":[4096,4096],"water_level":-10,
        "terrain":{"heights":vec![vec![10.;65];65],
            "movement_classes":{"BOT3":vec![vec![true;64];64]}},
        "metal_spots":nodes,"geothermal_spots":[]
    });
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
    let builder = catalog.get_by_name("armck").unwrap().1;
    let class = builder.strategic.movement_class.as_ref().unwrap();
    if !map.passability.iter().any(|p| p.movement_class == *class) {
        let mut passability = map.passability[0].clone();
        passability.movement_class = class.clone();
        map.passability.push(passability);
    }
    let mut snapshot = ActorSnapshot::empty(0, Tick(2300), Point2::new(4096., 4096.));
    snapshot.resources = ResourceAmount::new(200., 1000.);
    snapshot.known_terrain = Some(terrain_knowledge::from_compiled_map(&map).unwrap());
    snapshot.units.push(OwnUnit {
        id: UnitId(2),
        definition: builder.name.clone(),
        position: Point2::new(1024., 1024.),
        health: builder.health,
        max_health: builder.health,
        active: true,
        role: observation::role(builder),
        range: builder.weapons.iter().map(|w| w.range).fold(0., f32::max),
        speed: builder.movement.max_speed,
    });
    snapshot
        .own_movement_classes
        .insert(UnitId(2), class.clone());
    for definition in catalog.definitions() {
        snapshot
            .profiles
            .insert(definition.name.clone(), observation::profile(definition));
    }
    let forecast = EconomicForecast {
        stocks: snapshot.resources,
        capacity: ResourceAmount::new(1000., 1200.),
        income: ResourceAmount::new(4., 65.),
        upkeep: ResourceAmount::new(0., 3.),
        committed: ResourceAmount::new(10., 60.),
        remaining_authorization: ResourceAmount::new(1000., 10000.),
        expected_wind: 14.9,
        wind_allowed: true,
    };
    (snapshot, map, catalog, forecast)
}

#[test]
fn census_switch_defaults_off_and_is_omitted() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let config: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    assert!(!config.capture_investment_offer_census);
    assert!(
        serde_json::to_value(config)
            .unwrap()
            .get("capture_investment_offer_census")
            .is_none()
    );
    value["capture_investment_offer_census"] = true.into();
    let config: OpeningConfig = serde_json::from_value(value).unwrap();
    assert!(config.capture_investment_offer_census);
}

fn captured(
    eligible: Option<&BTreeSet<usize>>,
    busy: &BTreeSet<UnitId>,
    authorization: Option<ResourceAmount>,
) -> (Vec<EconomicConstructionOffer>, EconomicOfferCensusRow) {
    let (snapshot, map, catalog, mut forecast) = fixture();
    if let Some(value) = authorization {
        forecast.remaining_authorization = value;
    }
    let mut row = EconomicOfferCensusRow::new(snapshot.tick);
    let offers = rank_economic_construction_with_census(
        &snapshot,
        &map,
        &catalog,
        &AdaptiveEconomyConfig::default(),
        &forecast,
        Point2::new(1024., 1024.),
        9000,
        busy,
        &[],
        &[],
        &[],
        eligible,
        Some(&mut row),
    )
    .unwrap();
    (offers, row)
}
#[test]
fn vacancy_not_eligible_and_not_evaluated_stages_stay_distinct() {
    let (offers, row) = captured(Some(&BTreeSet::new()), &BTreeSet::new(), None);
    assert!(offers.is_empty());
    assert_eq!(row.stages["armmex/vacancy_not_eligible"], 10);
    assert!(!row.stages.contains_key("armmex/site_rejected"));
    assert_eq!(row.stages["armwin/class_need_or_structure_cap"], 1);
    let (_, busy) = captured(None, &BTreeSet::from([UnitId(2)]), None);
    assert_eq!(busy.stages["all/available_builder"], 0);
    assert!(!busy.stages.contains_key("armmex/vacancy_not_eligible"));
}
#[test]
fn authorization_failure_stops_before_observation_or_geometry() {
    let (offers, row) = captured(
        Some(&BTreeSet::new()),
        &BTreeSet::new(),
        Some(ResourceAmount::default()),
    );
    assert!(offers.is_empty());
    assert_eq!(row.stages["armmex/lifetime_authorization"], 1);
    assert!(!row.stages.contains_key("armmex/vacancy_not_eligible"));
}
#[test]
fn enabled_census_preserves_every_offer_and_original_sort_order() {
    let (snapshot, map, catalog, forecast) = fixture();
    let ordinary = rank_economic_construction_with_node_filter(
        &snapshot,
        &map,
        &catalog,
        &AdaptiveEconomyConfig::default(),
        &forecast,
        Point2::new(1024., 1024.),
        9000,
        &BTreeSet::new(),
        &[],
        &[],
        &[],
        None,
    )
    .unwrap();
    let (captured, row) = captured(None, &BTreeSet::new(), None);
    assert_eq!(
        serde_json::to_value(ordinary).unwrap(),
        serde_json::to_value(captured).unwrap()
    );
    assert_eq!(row.stages["armmex/ranked_offer"], 8);
    assert_eq!(row.stages["armmex/positions_generated"], 10);
}
