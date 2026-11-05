use ach_minibar::{
    EpisodeConfig, build_world,
    replay::{ReplayCapture, capture_replay},
    run_episode,
};

#[test]
fn public_battlefield_preserves_native_geometry_masks_and_nodes_exactly() {
    let directory = std::env::temp_dir().join(format!(
        "ach-replay-terrain-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("asymmetric-map.json");
    let source = serde_json::json!({
        "source_version":1,"map_name":"asymmetric public map","content_hash":"terrain-test",
        "width":3072.0,"depth":1536.0,"water_level":-5.0,
        "heights":{"cols":4,"rows":3,"origin_x":0.0,"origin_z":0.0,"step_x":1024.0,"step_z":768.0,
            "values":[1.0,2.0,3.0,4.0,11.0,12.0,13.0,14.0,21.0,22.0,23.0,24.0]},
        "passability":[
            {"movement_class":"BOT","cols":3,"rows":2,"cell_size_x":1024.0,"cell_size_z":768.0,"passable":[true,false,true,true,true,false]},
            {"movement_class":"HOVER","cols":3,"rows":2,"cell_size_x":1024.0,"cell_size_z":768.0,"passable":[false,true,true,true,false,true]}
        ],
        "metal_nodes":[{"x":320.0,"y":5.0,"z":240.0,"yield_value":2.75}],
        "continuous_metal":null
    });
    std::fs::write(&path, serde_json::to_vec(&source).unwrap()).unwrap();
    let mut config = EpisodeConfig {
        max_ticks: 6,
        map_size: ach_core::Point2::new(3072.0, 1536.0),
        map_path: Some(path),
        ..Default::default()
    };
    for bot in &mut config.bots {
        bot.region = ach_core::Region {
            center: ach_core::Point2::new(1536.0, 768.0),
            radius: 1800.0,
        };
    }
    let world = build_world(&config).unwrap();
    let run = run_episode(&config).unwrap();
    let capture = capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    let terrain = capture.battlefield.as_ref().unwrap();
    assert_eq!(terrain.heights, world.map.heights);
    assert_eq!(terrain.metal_nodes, world.map.metal_nodes);
    assert_eq!(terrain.map_name, world.map.map_name);
    assert_eq!(terrain.content_hash, world.map.content_hash);
    assert_eq!(terrain.width, world.map.width);
    assert_eq!(terrain.depth, world.map.depth);
    assert_eq!(terrain.water_level, world.map.water_level);
    for (shown, native) in terrain.passability.iter().zip(&world.map.passability) {
        assert_eq!(shown.movement_class, native.movement_class);
        assert_eq!((shown.cols, shown.rows), (native.cols, native.rows));
        assert_eq!(
            (shown.cell_size_x, shown.cell_size_z),
            (native.cell_size_x, native.cell_size_z)
        );
        for row in 0..native.rows {
            for col in 0..native.cols {
                assert_eq!(
                    shown.passable[(row * native.cols + col) as usize],
                    native.is_passable(
                        (col as f32 + 0.5) * native.cell_size_x,
                        (row as f32 + 0.5) * native.cell_size_z
                    )
                );
            }
        }
    }
    let encoded = serde_json::to_value(&capture).unwrap();
    assert!(encoded["battlefield"].get("static_blockers").is_none());
    assert!(
        encoded["frames"][0]["actors"][0]
            .get("battlefield")
            .is_none(),
        "public map is recorded once, not per actor/frame"
    );
    let mut old = encoded;
    old.as_object_mut().unwrap().remove("battlefield");
    let legacy: ReplayCapture = serde_json::from_value(old).unwrap();
    assert!(legacy.battlefield.is_none());
    let _ = std::fs::remove_dir_all(directory);
}
