use ach_core::{MissionKind, SelectorPolicy};
use ach_minibar::{EpisodeConfig, build_world, run_episode};
use std::path::Path;

const FAMILIES: &[&str] = &[
    "range-advantage",
    "range-disadvantage",
    "mixed-ranges",
    "outnumbered",
    "numerical-advantage",
    "offset-cover",
    "stochastic-duel",
    "contact-transition",
];

fn fixture(name: &str) -> EpisodeConfig {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/selection-development");
    let mut config: EpisodeConfig = serde_json::from_slice(
        &std::fs::read(root.join(format!("{name}.json"))).expect("development family exists"),
    )
    .unwrap();
    for path in [&mut config.catalog_path, &mut config.map_path]
        .into_iter()
        .flatten()
    {
        *path = root.join(&*path);
    }
    // These are the frozen selector/contested-family controls. Current
    // formation/force guards are qualified independently below.
    for bot in &mut config.bots {
        bot.combat_execution = ach_core::CombatExecution::Historical;
    }
    config
}

#[test]
fn development_families_are_loadable_contested_and_issue_valid_native_actions() {
    for name in FAMILIES {
        let config = fixture(name);
        assert!(
            config
                .bots
                .iter()
                .any(|bot| bot.mission == MissionKind::Raid),
            "{name}"
        );
        let world = build_world(&config).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(world.catalog.definitions().len() >= 4);
        for seed in [7, 19] {
            let mut selected = config.clone();
            selected.seed = seed;
            let run = run_episode(&selected).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(run.summary.rejected, 0, "{name}, seed {seed}");
            assert!(run.summary.issued_actions > 0, "{name}");
            // A named asset is damaged or a combatant dies: approaching alone
            // does not establish that the opposing goals actually interact.
            assert!(
                run.summary
                    .outcomes
                    .iter()
                    .any(|o| o.losses > 0
                        || o.protected_target_health_deficit.is_some_and(|d| d > 0.0)),
                "{name}: no contested damage or casualties"
            );
        }
    }
}

#[test]
fn spread_exercises_native_seed_variation_and_same_seed_replays_exactly() {
    let config = fixture("stochastic-duel");
    let original = run_episode(&config).unwrap();
    let repeat = run_episode(&config).unwrap();
    assert_eq!(original.state_hashes, repeat.state_hashes);
    assert_eq!(original.summary, repeat.summary);
    // Compare four declared seeds with a zero-spread control, changing only
    // the two spread fields. Hashes alone cannot prove stochastic behavior:
    // the world hash includes the seed even when all outcomes are identical.
    let mut catalog: serde_json::Value =
        serde_json::from_slice(&std::fs::read(config.catalog_path.as_ref().unwrap()).unwrap())
            .unwrap();
    for field in ["accuracy", "moving_accuracy"] {
        catalog["unit_catalog"]["dev-spread"]["simulation"]["weapons"][0][field] = 0.into();
    }
    let control_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(format!("zero-spread-{}.json", std::process::id()));
    std::fs::write(&control_path, serde_json::to_vec(&catalog).unwrap()).unwrap();
    let mut variants = [
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    ];
    for seed in [7, 19, 31, 43] {
        for (control, signatures) in variants.iter_mut().enumerate() {
            let mut selected = config.clone();
            selected.seed = seed;
            if control == 1 {
                selected.catalog_path = Some(control_path.clone());
            }
            let run = run_episode(&selected).unwrap();
            assert_eq!(run.summary.rejected, 0);
            signatures.insert(
                serde_json::json!([
                    run.summary.outcomes,
                    run.summary.issued_actions,
                    run.summary.ticks
                ])
                .to_string(),
            );
        }
    }
    assert!(
        variants[0].len() > 1,
        "native spread must affect measured behavior across the declared seeds"
    );
    assert_eq!(
        variants[1].len(),
        1,
        "zero-spread matched control should be seed invariant"
    );
}

#[test]
fn approach_family_starts_unaware_and_later_observes_the_opponent() {
    let config = fixture("contact-transition");
    let run = run_episode(&config).unwrap();
    let replay =
        ach_minibar::replay::capture_replay(&config, &run.actions, &run.state_hashes).unwrap();
    assert!(
        replay.frames[0]
            .actors
            .iter()
            .all(|actor| actor.contacts.is_empty())
    );
    assert!(replay.frames.iter().any(|frame| {
        frame.actors[0]
            .contacts
            .iter()
            .any(|c| c.visibility == ach_core::Visibility::LineOfSight)
    }));
}

#[test]
fn tactical_approach_changes_mode_within_the_same_assignment_after_contact() {
    use ach_core::FormationMode;
    let mut config = fixture("contact-transition");
    config.bots[0].selector = serde_json::from_str("\"tactical\"").unwrap();
    let run = run_episode(&config).unwrap();
    let reports: Vec<_> = run
        .decisions
        .iter()
        .filter(|d| d.side == 0)
        .flat_map(|d| &d.squads)
        .collect();
    assert_eq!(reports[0].accepted, FormationMode::Charge);
    assert!(
        reports.windows(2).any(|pair| pair[0].squad == pair[1].squad
            && pair[0].assignment == pair[1].assignment
            && pair[0].accepted == FormationMode::Charge
            && pair[1].accepted == FormationMode::Kite),
        "native engagement must exercise an accepted switch, not merely a different fixture name or revised mission"
    );
    assert_eq!(run.summary.rejected, 0);
}

#[test]
fn captured_map_cover_blocks_native_fire_and_reconstruction_preserves_it() {
    use ach_core::Point2;
    use minibar::strategy::AttackTarget;
    use minibar::{OrderMode, QueuedAction, StrategyAction};
    let mut config = fixture("offset-cover");
    config.mission_targets = [None, None];
    for bot in &mut config.bots {
        bot.mission = MissionKind::Raid;
    }
    config.spawns = [0, 1]
        .into_iter()
        .map(|side| ach_minibar::SpawnConfig {
            name: None,
            side,
            definition: "dev-long".into(),
            position: Point2::new(if side == 0 { 300.0 } else { 480.0 }, 232.0),
            health_fraction: 1.0,
        })
        .collect();
    let mut world = build_world(&config).unwrap();
    let attacker = world.entities.iter().find(|(_, e)| e.owner == 0).unwrap().0;
    let target = world.entities.iter().find(|(_, e)| e.owner == 1).unwrap().0;
    let cover = world
        .entities
        .iter()
        .find(|(_, e)| {
            world
                .catalog
                .get(e.definition)
                .unwrap()
                .name
                .starts_with("__map_feature/")
        })
        .unwrap()
        .0;
    world.observation(0).unwrap();
    world.enqueue_action(QueuedAction {
        side: 0,
        sequence: 1,
        apply_at_tick: 0,
        action: StrategyAction::Attack {
            entities: vec![attacker],
            target: AttackTarget::Entity { entity: target },
            mode: OrderMode::Replace,
        },
    });
    world.step();
    assert!(world.action_decisions.iter().all(|d| d.result.is_ok()));
    assert_eq!(
        world.entities.get(target).unwrap().health,
        200.0,
        "cover must intercept the first native shot"
    );
    // MiniBAR's map-feature proxies have one HP. This is destructible cover,
    // not a permanent wall: the first collision clears it for later shots.
    assert!(world.entities.get(cover).is_none());
    for _ in 0..30 {
        world.step();
    }
    assert!(
        world.entities.get(target).is_none_or(|e| e.health < 200.0),
        "clearing cover must reopen the shot"
    );
    let run = run_episode(&fixture("offset-cover")).unwrap();
    let replay = ach_minibar::replay::capture_replay(
        &fixture("offset-cover"),
        &run.actions,
        &run.state_hashes,
    )
    .unwrap();
    assert_eq!(replay.verified_ticks, run.summary.ticks);
}

#[test]
fn new_families_vary_ranges_composition_force_ratio_and_movement_masks() {
    let ranges = |name| {
        let config = fixture(name);
        let world = build_world(&config).unwrap();
        (0..2)
            .map(|side| {
                config
                    .spawns
                    .iter()
                    .filter(|spawn| spawn.side == side)
                    .filter_map(|spawn| {
                        let def = world
                            .catalog
                            .get(world.catalog.id(&spawn.definition).unwrap())
                            .unwrap();
                        def.weapons.first().map(|weapon| weapon.range)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let advantage = ranges("range-advantage");
    assert!(advantage[0][0] > advantage[1][0] * 1.15);
    let disadvantage = ranges("range-disadvantage");
    assert!(disadvantage[0][0] * 1.15 < disadvantage[1][0]);
    let mixed = ranges("mixed-ranges");
    assert!(mixed[0].iter().any(|&r| r < mixed[1][0]) && mixed[0].iter().any(|&r| r > mixed[1][0]));
    let few = ranges("outnumbered");
    let many = ranges("numerical-advantage");
    assert!(few[0].len() < few[1].len());
    assert!(many[0].len() > many[1].len());
    let covered = fixture("offset-cover");
    let world = build_world(&covered).unwrap();
    assert!(covered.map_path.is_some());
    assert!(!world.map.static_blockers.is_empty());
    assert!(
        world
            .map
            .static_blockers
            .iter()
            .any(|b| b.blocks_fire && b.blocks_movement)
    );
    assert!(
        world.entities.iter().any(|(_, entity)| world
            .catalog
            .get(entity.definition)
            .is_some_and(|def| def.name.starts_with("__map_feature/"))),
        "map cover must become a runtime feature, not just retained metadata"
    );
    // This suite is development data with the old default policy. The
    // comparator independently applies each candidate to the chosen side.
    assert!(FAMILIES.iter().all(|name| {
        fixture(name)
            .bots
            .iter()
            .all(|b| b.selector == SelectorPolicy::Heuristic)
    }));
}

#[test]
fn vastly_outnumbered_attacker_can_retreat_instead_of_forcing_contested_damage() {
    let mut config = fixture("numerical-advantage");
    for bot in &mut config.bots {
        bot.combat_execution = ach_core::CombatExecution::Coordinated;
    }
    let run = run_episode(&config).unwrap();
    assert_eq!(run.summary.rejected, 0);
    assert!(run.summary.outcomes[0].success);
    assert!(!run.summary.outcomes[1].success);
    assert_eq!(run.summary.outcomes[1].losses, 0);
    assert_eq!(
        run.summary.outcomes[0].protected_target_health_deficit,
        Some(0.0)
    );
    assert!(
        run.decisions
            .iter()
            .filter(|d| d.side == 1)
            .flat_map(|d| &d.events)
            .any(|e| e.event == "combat_positioning" && e.detail.contains("screen_superior"))
    );
}
