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

fn offers(eligible: Option<&BTreeSet<usize>>) -> Vec<EconomicConstructionOffer> {
    let (snapshot, map, catalog, forecast) = fixture();
    rank_economic_construction_with_node_filter(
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
        eligible,
    )
    .unwrap()
}

#[test]
fn observed_ninth_and_tenth_nodes_survive_nearest_eight_truncation() {
    // Establish that the eight nearer public nodes all pass the existing checks.
    let legacy = offers(None);
    assert_eq!(legacy.len(), 8);
    assert!(legacy.iter().all(|offer| offer.position.x < 1536.));
    let observed = offers(Some(&BTreeSet::from([8, 9])));
    assert_eq!(observed.len(), 2);
    assert_eq!(observed[0].position, Point2::new(1536., 1024.));
    assert_eq!(observed[1].position, Point2::new(1584., 1024.));
    assert!(
        observed
            .iter()
            .all(|offer| offer.definition == "armmex" && offer.builder == UnitId(2))
    );
}

#[test]
fn no_observed_eligible_nodes_produces_no_extractor_offers() {
    assert!(offers(Some(&BTreeSet::new())).is_empty());
}

#[test]
fn none_filter_preserves_every_legacy_offer_and_its_order() {
    let (snapshot, map, catalog, forecast) = fixture();
    let legacy = rank_economic_construction(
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
    )
    .unwrap();
    assert_eq!(legacy.len(), 8);
    assert_eq!(
        serde_json::to_value(legacy).unwrap(),
        serde_json::to_value(offers(None)).unwrap()
    );
}

#[test]
fn eligible_node_still_obeys_existing_claim_and_loss_guards() {
    let (snapshot, map, catalog, forecast) = fixture();
    let node = Point2::new(map.metal_nodes[8].x, map.metal_nodes[8].z);
    let eligible = BTreeSet::from([8]);
    for (claimed, losses) in [
        (vec![node], vec![]),
        (
            vec![],
            vec![LostConstructionSite {
                position: node,
                tick: snapshot.tick,
            }],
        ),
    ] {
        let ranked = rank_economic_construction_with_node_filter(
            &snapshot,
            &map,
            &catalog,
            &AdaptiveEconomyConfig::default(),
            &forecast,
            Point2::new(1024., 1024.),
            9000,
            &BTreeSet::new(),
            &claimed,
            &losses,
            &[],
            Some(&eligible),
        )
        .unwrap();
        assert!(ranked.is_empty());
    }
}
