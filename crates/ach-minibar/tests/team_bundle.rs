//! Initial construction only: no World::step and no outcomes collected.
use ach_minibar::*;
#[test]
fn source_backed_team_bundle_resolves_both_native_sides_before_any_step() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-multiple-platoons/scenarios");
    let mut count = 0;
    for file in std::fs::read_dir(&root).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let mut c: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for input in [&mut c.catalog_path, &mut c.map_path].into_iter().flatten() {
            if input.is_relative() {
                *input = path.parent().unwrap().join(&*input);
            }
        }
        let p = PreparedEpisode::new(&c).unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        let teams = p
            .resolve_initial_teams(&c)
            .unwrap_or_else(|e| panic!("{}: {}", path.display(), e));
        assert!(teams.iter().all(Option::is_some));
        let world = build_world(&c).unwrap();
        for (side, team) in teams.into_iter().enumerate() {
            let team = team.unwrap();
            team.validate().unwrap();
            assert_eq!(team.platoons.len(), 2);
            let mut snapshot = actor_snapshot(&world, side as u8).unwrap();
            snapshot.known_terrain =
                Some(terrain_knowledge::from_compiled_map(&world.map).unwrap());
            let mut runtime = ach_core::team::TeamRuntime::new(team).unwrap();
            let step = runtime
                .step(&snapshot, &ach_core::AdapterFeedback::default())
                .unwrap();
            assert!(
                step.decision.transfers.is_empty(),
                "{} side{}: rounding must not create an initial reinforcement",
                path.display(),
                side
            );
            assert!(
                step.decision
                    .operations
                    .iter()
                    .all(|event| event.event != "reserve_request"),
                "{} side{}",
                path.display(),
                side
            );
        }
        count += 1;
    }
    assert_eq!(count, 20);
}
