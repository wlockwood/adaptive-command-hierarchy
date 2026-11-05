use ach_minibar::opening::OpeningConfig;
fn value()->serde_json::Value {serde_json::json!({"schema_version":1,"name":"construction smoke","catalog_path":"catalog.json","map_path":"map.json","map_size":{"x":4096,"z":2048},"max_ticks":1800,"seed":1,"starting_resources":{"metal":1000,"energy":1000},"total_starting_storage":{"metal":1000,"energy":1000},"investment_limit":{"metal":10000,"energy":100000},"decision_interval_ticks":10,"starts":[{"definition":"armcom","position":{"x":320,"z":512}},{"definition":"armcom","position":{"x":3776,"z":1536}}],"plans":[[{"definition":"armmex","position":{"x":512,"z":512},"facing":"east","deadline_ticks":900}],[]]})}
#[test]
fn opening_config_rejects_unknown_fields_bad_horizons_and_free_resources() {
    let c:OpeningConfig=serde_json::from_value(value()).unwrap();assert!(c.validate().is_ok());
    for (key,bad) in [("max_ticks",serde_json::json!(0)),("max_ticks",serde_json::json!(9001)),("decision_interval_ticks",serde_json::json!(0)),("schema_version",serde_json::json!(2))] {let mut v=value();v[key]=bad;let c:OpeningConfig=serde_json::from_value(v).unwrap();assert!(c.validate().is_err());}
    let mut v=value();v["starting_resources"]["metal"]=serde_json::json!(1_000_000);let c:OpeningConfig=serde_json::from_value(v).unwrap();assert!(c.validate().is_err());
    let mut v=value();v["hidden_enemy_bank"]=serde_json::json!(1);assert!(serde_json::from_value::<OpeningConfig>(v).is_err());
}
#[test]
fn production_and_parallel_dependencies_are_explicit_and_acyclic() {
    let mut v=value();
    v["plans"][0][0]["after"]=serde_json::json!([]);
    let mut production=v["plans"][0][0].clone();production["kind"]=serde_json::json!("produce");production["definition"]=serde_json::json!("armck");production["producer_definition"]=serde_json::json!("armlab");production["after"]=serde_json::json!([0]);
    v["plans"][0].as_array_mut().unwrap().push(production);
    let c:OpeningConfig=serde_json::from_value(v.clone()).unwrap();assert!(c.validate().is_ok());
    v["plans"][0][1]["after"]=serde_json::json!([1]);let c:OpeningConfig=serde_json::from_value(v).unwrap();assert!(c.validate().is_err());
}

#[test]
fn site_policy_is_explicit_and_only_applies_to_construction() {
    let mut v=value();v["plans"][0][0]["siting"]=serde_json::json!("coverage");
    let c:OpeningConfig=serde_json::from_value(v.clone()).unwrap();assert!(c.validate().is_ok());
    v["plans"][0][0]["kind"]=serde_json::json!("produce");
    let c:OpeningConfig=serde_json::from_value(v).unwrap();assert!(c.validate().is_err());
}
