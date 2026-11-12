//! PreparedEpisode constructor checks only: no World/spawn/poll/step.
use ach_core::{Point2, Region};
use ach_minibar::{EpisodeConfig, PreparedEpisode};
use serde_json::json;

#[test]
fn native_default_class_is_required_during_pure_preparation() {
    let path = std::env::temp_dir().join(format!(
        "ach-prepared-class-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut map = json!({"source_version":1,"map_name":"pure-prepared-class","content_hash":"source",
        "width":1024,"depth":512,"heights":{"cols":2,"rows":2,"origin_x":0,"origin_z":0,
            "step_x":1024,"step_z":512,"values":[0,0,0,0]},
        "passability":[{"movement_class":"bot3","cols":1,"rows":1,"cell_size_x":1024,
            "cell_size_z":512,"passable":[true]}],"static_blockers":[],"metal_nodes":[],
        "continuous_metal":null,"geothermal_nodes":[],"water_level":0,"wind_min":0,"wind_max":0,"tidal":0});
    std::fs::write(&path, serde_json::to_vec(&map).unwrap()).unwrap();
    let mut config = EpisodeConfig { map_path: Some(path.clone()), ..Default::default() };
    for bot in &mut config.bots {
        bot.region = Region {
            center: Point2::new(512., 256.),
            radius: 2000.,
        };
    }
    let error = PreparedEpisode::new(&config)
        .err()
        .expect("missing native BOT must fail before World");
    assert!(
        error.0.contains("startup default movement class BOT"),
        "{error}"
    );
    let mut fallback = map["passability"][0].clone();
    fallback["movement_class"] = "BOT".into();
    map["passability"].as_array_mut().unwrap().push(fallback);
    std::fs::write(&path, serde_json::to_vec(&map).unwrap()).unwrap();
    assert!(PreparedEpisode::new(&config).is_ok());
    std::fs::remove_file(path).unwrap();
}
