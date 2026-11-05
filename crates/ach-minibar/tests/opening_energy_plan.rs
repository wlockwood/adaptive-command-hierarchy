//! Public geometry and dependency remapping only: never constructs a World.
use ach_core::{ActorSnapshot, OwnUnit, Point2, Tick, UnitId, UnitRole};
use ach_minibar::{
    fixtures,
    opening::{OpeningConfig, prepare_energy_plan},
};
use minibar::{CompiledMap, MapSource, WorldCatalog};

fn fixture(wind: bool) -> (OpeningConfig, ActorSnapshot, CompiledMap, WorldCatalog) {
    let contract = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/wind-inputs/wind-contract.json");
    let step = |definition: &str, x: f32, z: f32, after: Vec<usize>| serde_json::json!({"definition":definition,"position":{"x":x,"z":z},"facing":"east","deadline_ticks":6000,"producer_definition":"armcom","after":after});
    let plan = vec![
        step("armmex", 384., 512., vec![]),
        step("armsolar", 384., 400., vec![0]),
        step("armsolar", 496., 512., vec![1]),
        step("armlab", 800., 800., vec![2]),
        step("armsolar", 384., 624., vec![3]),
        step("armsolar", 272., 512., vec![4]),
        serde_json::json!({"definition":"armrad","position":{"x":800,"z":128},"facing":"west","deadline_ticks":4321,"producer_definition":"armcom","require_previous_productive":true,"after":[5],"siting":"approach"}),
        step("armllt", 496., 624., vec![6]),
    ];
    let config:OpeningConfig=serde_json::from_value(serde_json::json!({"schema_version":1,"name":"energy graph fixture","catalog_path":"unused","map_path":"unused","map_size":{"x":1024,"z":1024},"seed":1,"max_ticks":9000,"starting_resources":{"metal":1000,"energy":1000},"total_starting_storage":{"metal":1000,"energy":1000},"investment_limit":{"metal":10000,"energy":100000},"decision_interval_ticks":1,"starts":[{"definition":"armcom","position":{"x":256,"z":512}},{"definition":"armcom","position":{"x":900,"z":900}}],"plans":[plan,[]],"adaptive_energy":{"wind_contract_path":contract}})).unwrap();
    let value = serde_json::json!({"map_name":"energy public geometry","map_size":[1024,1024],"water_level":-10,"terrain":{"heights":[[0,0],[0,0]],"movement_classes":{"BOT":[[true,true],[true,true]]}},"metal_spots":[{"x":384,"z":512,"worth":2000}],"geothermal_spots":[]});
    let mut map = CompiledMap::compile(
        MapSource::from_hello_json(&value.to_string(), Default::default()).unwrap(),
    )
    .unwrap();
    map.wind_min = 0.;
    map.wind_max = if wind { 20. } else { 0. };
    let mut builder = fixtures::synthetic_unit("armcom", 0.);
    builder.weapons.clear();
    builder.strategic.is_builder = true;
    builder.strategic.build_distance = 384.;
    builder.strategic.build_options = vec![
        "armmex".into(),
        "armsolar".into(),
        "armwin".into(),
        "armlab".into(),
        "armllt".into(),
        "armrad".into(),
    ];
    let building = |name: &str, footprint: [u16; 2]| {
        let mut d = fixtures::synthetic_unit(name, 0.);
        d.weapons.clear();
        d.strategic.is_mobile = false;
        d.strategic.is_building = true;
        d.strategic.movement_class = None;
        d.strategic.footprint = footprint;
        d.movement.max_speed = 0.;
        d.movement.radius = 8.;
        d
    };
    let mut mex = building("armmex", [4, 4]);
    mex.strategic.extracts_metal = 0.001;
    mex.strategic.extract_range = 64.;
    let mut solar = building("armsolar", [6, 6]);
    solar.strategic.energy_make = 0.;
    solar.strategic.energy_upkeep = -20.;
    let mut wind_def = building("armwin", [3, 3]);
    wind_def.strategic.wind_generator = 1.;
    let mut llt = building("armllt", [3, 3]);
    llt.weapons = fixtures::synthetic_unit("gun", 500.).weapons;
    llt.weapons[0].firing_origin = Some([0., 100., 0.]);
    let mut lab = building("armlab", [6, 6]);
    lab.strategic.is_factory = true;
    lab.strategic.build_options = vec!["armcom".into()];
    let catalog = WorldCatalog::new(vec![
        builder,
        mex,
        solar,
        wind_def,
        llt,
        lab,
        building("armrad", [2, 2]),
    ])
    .unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "armcom".into(),
        position: Point2::new(256., 512.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Builder,
        range: 0.,
        speed: 50.,
    });
    s.own_movement_classes.insert(UnitId(1), "BOT".into());
    (config, s, map, catalog)
}

#[test]
fn canonical_remapping_preserves_nonpower_properties_and_replaces_all_power_slots() {
    for wind in [false, true] {
        let (config, s, map, catalog) = fixture(wind);
        let before = serde_json::to_value(&config).unwrap();
        let (plan, decision) = prepare_energy_plan(&config, 0, &s, &map, &catalog).unwrap();
        assert_eq!(
            serde_json::to_value(&config).unwrap(),
            before,
            "source config remains immutable"
        );
        assert!(
            plan.iter().enumerate().all(|(i, s)| s
                .after
                .as_ref()
                .unwrap()
                .iter()
                .all(|&dep| dep < i))
        );
        assert_eq!(
            plan.iter()
                .filter(|s| s.definition == "armsolar" || s.definition == "armwin")
                .map(|s| s.definition.clone())
                .collect::<Vec<_>>(),
            decision
                .early_power
                .iter()
                .chain(&decision.later_power)
                .cloned()
                .collect::<Vec<_>>()
        );
        for name in ["armmex", "armlab", "armrad"] {
            let old = config.plans[0]
                .iter()
                .find(|s| s.definition == name)
                .unwrap();
            let new = plan.iter().find(|s| s.definition == name).unwrap();
            let mut old = serde_json::to_value(old).unwrap();
            let mut new = serde_json::to_value(new).unwrap();
            old.as_object_mut().unwrap().remove("after");
            new.as_object_mut().unwrap().remove("after");
            assert_eq!(new, old, "preserve every nonpower field of {name}");
        }
        let lab = plan.iter().position(|s| s.definition == "armlab").unwrap();
        let radar = plan.iter().position(|s| s.definition == "armrad").unwrap();
        assert_eq!(plan[lab].after, Some(vec![lab - 1]));
        assert_eq!(plan[radar].after, Some(vec![radar - 1]));
        let old_llt = config.plans[0].last().unwrap();
        let new_llt = plan.last().unwrap();
        assert_eq!(new_llt.deadline_ticks, old_llt.deadline_ticks);
        assert_eq!(new_llt.producer_definition, old_llt.producer_definition);
        assert_eq!(
            new_llt.require_previous_productive,
            old_llt.require_previous_productive
        );
        if !wind {
            assert_eq!(decision.early_power.len() + decision.later_power.len(), 4);
            assert!(
                decision
                    .early_power
                    .iter()
                    .chain(&decision.later_power)
                    .all(|name| name == "armsolar")
            );
        }
    }
}

#[test]
fn a_dependent_of_a_removed_branched_power_slot_still_waits_for_replacement_power() {
    let (mut config, s, map, catalog) = fixture(false);
    // The second authored solar is an independent branch. Its consumer must
    // retain an energy obligation after the two slots are materialized together.
    config.plans[0][2].after = Some(vec![0]);
    let (plan, _) = prepare_energy_plan(&config, 0, &s, &map, &catalog).unwrap();
    let lab = plan.iter().position(|s| s.definition == "armlab").unwrap();
    assert!(
        plan[lab].after.as_ref().unwrap().contains(&(lab - 1)),
        "lab must wait for the replacement early group's final job: {:?}",
        plan[lab].after
    );
}

#[test]
fn invalid_side_or_dependency_returns_error_instead_of_indexing_past_aliases() {
    let (mut config, s, map, catalog) = fixture(false);
    let invalid = std::panic::catch_unwind(|| prepare_energy_plan(&config, 2, &s, &map, &catalog));
    assert!(invalid.is_ok(), "public invalid side must not panic");
    assert!(invalid.unwrap().is_err());
    config.plans[0][2].after = Some(vec![99]);
    let invalid = std::panic::catch_unwind(|| prepare_energy_plan(&config, 0, &s, &map, &catalog));
    assert!(invalid.is_ok(), "public invalid dependency must not panic");
    assert!(invalid.unwrap().is_err());
}
