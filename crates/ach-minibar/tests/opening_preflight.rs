use ach_minibar::opening::{OpeningConfig,validate_opening_catalog};
#[test]
fn invalid_menus_unknown_builder_routes_and_unfunded_authorization_fail_before_stepping() {
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening");
    let c:OpeningConfig=serde_json::from_slice(&std::fs::read(root.join("scenarios/opening-selfplay.json")).unwrap()).unwrap();
    let (source,_)=minibar::MapSource::from_json(&std::fs::read_to_string(root.join("terrain-inputs/flat-map.json")).unwrap(),Default::default()).unwrap();
    let map=minibar::CompiledMap::compile(source).unwrap();
    let units=minibar::catalog::load_catalog(&root.join("terrain-inputs/catalog.json")).unwrap().units.into_values().collect::<Vec<_>>();
    let cat=minibar::WorldCatalog::new(units.clone()).unwrap();
    validate_opening_catalog(&c,&cat,&map).unwrap();
    let mut bad=c.clone();bad.plans[0][0].definition="not_a_unit".into();assert!(validate_opening_catalog(&bad,&cat,&map).is_err());
    bad=c.clone();bad.investment_limit=ach_core::ResourceAmount::new(1.0,1.0);assert!(validate_opening_catalog(&bad,&cat,&map).is_err());
    let mut changed=units;changed.iter_mut().find(|d|d.name=="armcom").unwrap().strategic.movement_class=None;
    let unknown=minibar::WorldCatalog::new(changed).unwrap();assert!(validate_opening_catalog(&c,&unknown,&map).is_err());
}
