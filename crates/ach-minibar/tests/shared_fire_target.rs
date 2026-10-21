//! Native policy probes use illustrative fixtures to isolate targeting from
//! changes in damage, unit deaths or BAR catalog approximations.
use ach_core::{CoreCommand, MissionKind, PlatoonPolicy, Point2, SharedFireTarget};
use ach_minibar::{EpisodeConfig, SpawnConfig, replay::capture_replay, run_episode};
use minibar::StrategyAction;

fn scenario(enabled: bool, decoy: bool) -> EpisodeConfig {
    let mut config = EpisodeConfig {
        name: "shared-focus-native-probe".into(),
        max_ticks: 60,
        ..Default::default()
    };
    config.bots[0].mission = MissionKind::Raid;
    config.bots[0].platoon_policy = PlatoonPolicy::Direct;
    config.bots[0].shared_fire_target = if enabled {
        SharedFireTarget::CurrentCombatFocus
    } else {
        SharedFireTarget::Off
    };
    config.mission_targets[0] = Some("objective".into());
    config.spawns = vec![
        spawn(None, 0, "fixture-ranger", 260., 180.),
        spawn(None, 0, "fixture-ranger", 260., 220.),
        spawn(Some("objective"), 1, "fixture-factory", 350., 200.),
    ];
    if decoy {
        config
            .spawns
            .push(spawn(Some("decoy"), 1, "fixture-factory", 300., 250.));
    }
    config
}

fn spawn(name: Option<&str>, side: u8, definition: &str, x: f32, z: f32) -> SpawnConfig {
    SpawnConfig {
        name: name.map(str::to_owned),
        side,
        definition: definition.into(),
        position: Point2::new(x, z),
        health_fraction: 1.,
    }
}

#[test]
fn same_target_opt_in_preserves_every_native_pose_health_and_launch_frame() {
    let off = scenario(false, false);
    let on = scenario(true, false);
    let baseline = run_episode(&off).unwrap();
    let candidate = run_episode(&on).unwrap();
    assert_eq!(candidate.summary.rejected, 0);
    assert!(candidate.actions.iter().any(|a| matches!(
        a.action,
        StrategyAction::SetFireTarget {
            target: Some(_),
            ..
        }
    )));
    let a = capture_replay(&off, &baseline.actions, &baseline.state_hashes).unwrap();
    let b = capture_replay(&on, &candidate.actions, &candidate.state_hashes).unwrap();
    assert_eq!(
        a.frames, b.frames,
        "aim must not rewrite locomotion or change this sole-target fight"
    );
    let primary = |run: &ach_minibar::EpisodeResult| {
        run.decisions
            .iter()
            .flat_map(|d| {
                d.issued.iter().filter_map(move |p| {
                    (!matches!(p.command, CoreCommand::SetFireTarget { .. })).then_some((
                        d.tick,
                        p.owner,
                        p.epoch,
                        p.mission,
                        p.valid_until,
                        p.command.clone(),
                    ))
                })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(primary(&baseline), primary(&candidate));
}

#[test]
fn two_shooters_damage_the_shared_objective_instead_of_the_nearer_decoy() {
    let off = scenario(false, true);
    let on = scenario(true, true);
    let baseline = run_episode(&off).unwrap();
    let candidate = run_episode(&on).unwrap();
    assert_eq!(candidate.summary.rejected, 0);
    let aimed: std::collections::BTreeSet<_> = candidate
        .actions
        .iter()
        .filter_map(|a| match &a.action {
            StrategyAction::SetFireTarget {
                entities,
                target: Some(_),
            } if a.side == 0 => Some(entities[0]),
            _ => None,
        })
        .collect();
    assert_eq!(aimed.len(), 2);
    let a = capture_replay(&off, &baseline.actions, &baseline.state_hashes).unwrap();
    let b = capture_replay(&on, &candidate.actions, &candidate.state_hashes).unwrap();
    let objective = &b.frames[0].referee.units[2].id;
    let health = |capture: &ach_minibar::replay::ReplayCapture| {
        capture
            .frames
            .last()
            .unwrap()
            .referee
            .units
            .iter()
            .find(|u| &u.id == objective)
            .unwrap()
            .health
    };
    assert!(
        health(&b) < health(&a),
        "accepted aiming requests must produce objective damage here"
    );
    for shooter in b
        .frames
        .last()
        .unwrap()
        .referee
        .units
        .iter()
        .filter(|u| u.side == 0)
    {
        assert!(
            shooter.shots_fired.iter().sum::<u64>() > 0,
            "every assigned shooter must actually launch"
        );
    }
    assert!(
        candidate
            .actions
            .iter()
            .all(|a| !matches!(a.action, StrategyAction::Attack { .. }))
    );
}
