//! Two separately registered native Worlds; no steps or commands applied.
use super::*;

#[test]
#[ignore = "requires the separate finite ACH-1166 native qualification manifest"]
fn native_hidden_worlds_preserve_first_opening_command() {
    use minibar::{BuildFacing as Facing, StrategyAction};
    let manifest = PathBuf::from(
        std::env::var_os("ACH_NATIVE_HIDDEN_WORLD_MANIFEST")
            .expect("explicit native manifest required"),
    );
    let output = manifest.parent().unwrap();
    assert!(
        !output.join("paired-result.json").exists(),
        "never overwrite a previous comparison"
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut cfg: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg.resolve_paths(path.parent().unwrap());
    cfg.adaptive_economy = None;
    cfg.adaptive_energy = None;
    cfg.builder_work = false;
    cfg.builder_scheduling = Default::default();
    cfg.operations = false;
    cfg.combat_simulation = false;
    cfg.capture_replay = false;
    cfg.max_ticks = 1;
    let target = Point2::new(2048., 2048.);
    for jobs in &mut cfg.plans {
        let mut mex = jobs[0].clone();
        mex.position = target;
        mex.after = Some(vec![]);
        *jobs = vec![mex];
    }
    let prepared = crate::opening::prepare_opening(&cfg).unwrap();
    assert!(
        prepared
            .map
            .metal_nodes
            .iter()
            .any(|n| n.x == target.x && n.z == target.z)
    );
    let mut records = vec![];
    for occupied in [false, true] {
        let call = crate::opening::register_manifest_call(
            &manifest,
            "A",
            if occupied {
                "hidden-occupied-site"
            } else {
                "hidden-empty-site"
            },
            1,
            false,
        )
        .unwrap();
        let mut w = World::new_with_static_features(
            prepared.map.clone(),
            prepared.catalog.clone(),
            WorldConfig {
                starting_resources: minibar::economy::Resources::new(1000., 1000.),
                base_storage: minibar::economy::Resources::new(1000., 1000.),
                base_income: minibar::economy::Resources::ZERO,
                observation_policy: ObservationPolicy::Filtered {
                    line_of_sight_range: 0.,
                    radar_range: 0.,
                    radar_position_resolution: 32.,
                    remember_last_seen: true,
                },
                ..Default::default()
            },
        )
        .unwrap();
        for side in 0..2 {
            let id = w.catalog.id(&cfg.starts[side].definition).unwrap();
            let d = w.catalog.get(id).unwrap();
            w.teams[side].base_storage = minibar::economy::Resources::new(
                1000. - d.strategic.metal_storage as f64,
                1000. - d.strategic.energy_storage as f64,
            );
            w.spawn_active(
                side as u8,
                id,
                Vec2::new(cfg.starts[side].position.x, cfg.starts[side].position.z),
                if side == 0 {
                    Facing::East
                } else {
                    Facing::West
                },
            )
            .unwrap();
            w.set_team_starting_resources(
                side as u8,
                minibar::economy::Resources::new(1000., 1000.),
            )
            .unwrap();
        }
        let mut hidden = vec![];
        if occupied {
            for (name, at) in [
                ("armmex", target),
                ("armwar", Point2::new(target.x + 160., target.z)),
            ] {
                let id = w
                    .spawn_active(
                        1,
                        w.catalog.id(name).unwrap(),
                        Vec2::new(at.x, at.z),
                        Facing::West,
                    )
                    .unwrap();
                let entity = w.entities.get(id).unwrap();
                assert_eq!(entity.owner, 1);
                hidden.push(serde_json::json!({"definition":name,"position":{"x":entity.position.x,"z":entity.position.z}}));
            }
        }
        let observation = w.observation(0).unwrap();
        let snapshot = crate::from_observation(&w, &observation).unwrap();
        assert!(
            snapshot.contacts.is_empty(),
            "hidden targets must truly be outside legal sensors"
        );
        assert_eq!(snapshot.units.len(), 1);
        let siting = Arc::new(crate::opening::DefenseSiting::new(
            prepared.map.clone(),
            prepared.catalog.clone(),
        ));
        let capabilities = Arc::new(
            prepared
                .catalog
                .definitions()
                .iter()
                .map(|d| {
                    (
                        d.name.clone(),
                        ach_core::opening::ConstructionCapability {
                            build_distance: d.strategic.build_distance,
                            footprint: [
                                d.strategic.footprint[0] as u32,
                                d.strategic.footprint[1] as u32,
                            ],
                            extracts_metal: d.strategic.extracts_metal,
                            extract_range: d.strategic.extract_range,
                            upkeep: ResourceAmount::new(
                                d.strategic.metal_upkeep.max(0.) as f64,
                                d.strategic.energy_upkeep.max(0.) as f64,
                            ),
                        },
                    )
                })
                .collect(),
        );
        let mut host = OpeningHost::from_prepared(
            0,
            &prepared.effective,
            capabilities,
            siting,
            &prepared.preview().sides[0],
            prepared.host_wind(),
        )
        .unwrap();
        host.snapshot = Some(snapshot.clone());
        let mut controller = StrategyController::new(0, StrategyCadence::new(1, 0).unwrap(), host);
        let commands = controller.poll(&observation);
        assert!(
            controller.strategy().error.is_none(),
            "{:?}",
            controller.strategy().error
        );
        assert!(commands.iter().any(|a| matches!(&a.action, StrategyAction::Build { position, definition, .. } if definition == "armmex" && position.distance(Vec2::new(target.x,target.z)) < 16.)), "expected actual first forward extractor command: {commands:?}");
        assert_eq!(w.tick, 0);
        let record = serde_json::json!({"call":call,"occupied":occupied,"tick":w.tick,"observation":format!("{observation:?}"),"actor_snapshot":snapshot,"commands":format!("{commands:?}"),"referee_hidden":hidden,"entities":w.entities.len()});
        let bytes = serde_json::to_vec_pretty(&record).unwrap();
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(output.join(format!("world-{call}.json")))
            .unwrap();
        std::io::Write::write_all(&mut file, &bytes).unwrap();
        records.push(record);
    }
    assert_ne!(records[0]["referee_hidden"], records[1]["referee_hidden"]);
    assert_ne!(records[0]["entities"], records[1]["entities"]);
    for field in ["observation", "actor_snapshot", "commands"] {
        assert_eq!(records[0][field], records[1][field], "diverged {field}");
    }
    std::fs::write(output.join("paired-result.json"), serde_json::to_vec_pretty(&serde_json::json!({"passed":true,"world_calls":2,"native_steps":0,"commands_applied":0,"scope":"native filtered observation to actual first opening command only","prepared_plan":prepared.preview(),"world_records":["world-1.json","world-2.json"]})).unwrap()).unwrap();
}
