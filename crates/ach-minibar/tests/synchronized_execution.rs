//! Integration contract for the opt-in approach pacer. It does not change
//! either matched control and must be inert outside aggressive raid plans.
use ach_core::{CombatExecution, PlatoonPolicy};
use ach_minibar::{EpisodeConfig, replay::capture_replay, run_episode};
use std::path::Path;

fn execution(name: &str) -> CombatExecution {
    serde_json::from_value(serde_json::json!(name)).expect("supported explicit execution mode")
}

fn fixture(relative: &str, policy: PlatoonPolicy, execution: CombatExecution) -> EpisodeConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-platoon-curriculum")
        .join(relative);
    let mut c: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for input in [&mut c.catalog_path, &mut c.map_path].into_iter().flatten() {
        *input = path.parent().unwrap().join(&*input);
    }
    c.seed = 31;
    c.max_ticks = 180;
    c.bots[0].platoon_policy = policy;
    c.bots[0].combat_execution = execution;
    c
}

#[test]
fn synchronized_execution_is_explicit_and_does_not_change_default() {
    assert_eq!(
        ach_core::BotConfig::default().combat_execution,
        execution("coordinated")
    );
    assert_ne!(execution("synchronized"), execution("coordinated"));
}

#[test]
fn pacer_is_inert_for_defense_withdrawal_regroup_screen_and_legacy() {
    for (scenario, policy) in [
        (
            "development/defend-eastern-factory.json",
            PlatoonPolicy::Coordinated,
        ),
        (
            "development/defend-eastern-factory.json",
            PlatoonPolicy::Direct,
        ),
        (
            "development/defend-eastern-factory.json",
            PlatoonPolicy::Pincer,
        ),
        (
            "development/withdraw-southwest-column.json",
            PlatoonPolicy::Coordinated,
        ),
        ("development/raid-ringed-nest.json", PlatoonPolicy::Regroup),
        ("development/raid-ringed-nest.json", PlatoonPolicy::Screen),
        ("development/raid-ringed-nest.json", PlatoonPolicy::Legacy),
        (
            "development/defend-eastern-factory.json",
            PlatoonPolicy::Legacy,
        ),
    ] {
        let control = run_episode(&fixture(scenario, policy, execution("coordinated"))).unwrap();
        let candidate = run_episode(&fixture(scenario, policy, execution("synchronized"))).unwrap();
        assert_eq!(candidate.summary.rejected, 0);
        assert_eq!(
            candidate.state_hashes, control.state_hashes,
            "{scenario} {policy:?}"
        );
        assert_eq!(
            serde_json::to_value(candidate.actions).unwrap(),
            serde_json::to_value(control.actions).unwrap(),
            "ineligible plans must issue identical native orders: {scenario} {policy:?}"
        );
    }
}

#[test]
fn synchronized_raid_reaches_runtime_and_emits_bounded_pacing_evidence() {
    let mut c = fixture(
        "development/raid-ringed-nest.json",
        PlatoonPolicy::Direct,
        execution("synchronized"),
    );
    c.max_ticks = 1980;
    let mut control_config = c.clone();
    control_config.bots[0].combat_execution = execution("coordinated");
    let control = run_episode(&control_config).unwrap();
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.rejected, 0);
    assert!(
        run.state_hashes != control.state_hashes,
        "pacing must affect execution"
    );
    assert!(
        run.decisions
            .iter()
            .filter(|d| d.side == 0)
            .flat_map(|d| &d.events)
            .any(|e| e.event == "approach_pacing")
    );
    let replay = capture_replay(&c, &run.actions, &run.state_hashes).unwrap();
    let initial = &replay.frames[0].actors[0];
    let first = run.decisions.iter().find(|d| d.side == 0).unwrap();
    let original = control.decisions.iter().find(|d| d.side == 0).unwrap();
    let held = first.issued.iter().find_map(|p| {
        let unit=p.command.unit();
        let start=initial.units.iter().find(|u|u.id==unit.0.to_string())?;
        let stopped=match p.command {
            ach_core::CoreCommand::CancelOrders { .. } => true,
            ach_core::CoreCommand::CombatIntent { destination:Some(at),.. } => start.position.distance(at)<0.1,
            _ => false,
        };
        (stopped && original.issued.iter().any(|old| matches!(old.command,ach_core::CoreCommand::CombatIntent { unit:id,destination:Some(goal),.. } if id==unit && goal.distance(start.position)>32.0)))
            .then_some((unit,start.position))
    }).expect("a concrete advancing command must become a real hold");
    let after = replay.frames.iter().find(|f| f.tick == 10).unwrap().actors[0]
        .units
        .iter()
        .find(|u| u.id == held.0.0.to_string())
        .unwrap();
    assert!(
        after.position.distance(held.1) < 1.0,
        "the held unit must actually stay in place during the initial wait"
    );
    assert!(
        replay
            .frames
            .iter()
            .any(|f| f.actors[0].units.iter().any(|u| {
                u.definition != "armflea"
                    && f.actors[0].contacts.iter().any(|contact| {
                        contact.identity.as_deref().is_some_and(|name| {
                            matches!(name, "armwar" | "armflash" | "armpw" | "armart" | "armrock")
                        }) && u.position.distance(contact.position) <= u.range
                    })
            })),
        "the native comparison must reach main-force combat opportunities"
    );
    for decision in run.decisions.iter().filter(|d| d.side == 0) {
        for proposal in &decision.issued {
            if let ach_core::CoreCommand::CombatIntent {
                destination: Some(at),
                ..
            } = proposal.command
            {
                assert!(c.bots[0].region.contains(at));
                assert!(at.x >= 32.0 && at.z >= 32.0);
                assert!(at.x <= c.map_size.x - 32.0 && at.z <= c.map_size.z - 32.0);
            }
        }
    }
}
