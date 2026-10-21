//! Native regressions for the reported raid, with the earlier execution kept
//! as an explicit matched control. Range opportunities are not shot counters.
use ach_core::{CombatExecution, PlatoonPolicy, Visibility};
use ach_minibar::{EpisodeConfig, replay::capture_replay, run_episode};
use std::{collections::BTreeSet, path::Path};

fn fixture(blue: CombatExecution, red: CombatExecution) -> EpisodeConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-platoon-curriculum/assessment/raid-two-lane-breach.json");
    let mut c: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for input in [&mut c.catalog_path, &mut c.map_path].into_iter().flatten() {
        *input = path.parent().unwrap().join(&*input);
    }
    c.seed = 53;
    c.bots[0].platoon_policy = PlatoonPolicy::Direct;
    c.bots[0].combat_execution = blue;
    c.bots[1].combat_execution = red;
    c
}

#[test]
fn shared_engagement_gives_every_main_member_combat_opportunities_and_increases_overlap() {
    let mut measurements = vec![];
    for execution in [CombatExecution::Historical, CombatExecution::Coordinated] {
        let c = fixture(execution, CombatExecution::Historical);
        let run = run_episode(&c).unwrap();
        assert_eq!(run.summary.rejected, 0);
        let replay = capture_replay(&c, &run.actions, &run.state_hashes).unwrap();
        let main: BTreeSet<_> = replay.frames[0].actors[0]
            .units
            .iter()
            .filter(|u| u.definition != "armflea")
            .map(|u| u.id.clone())
            .collect();
        let mut participated = BTreeSet::new();
        let mut peak = 0;
        let mut overlapping_frames = 0;
        for frame in replay.frames {
            let actor = &frame.actors[0];
            let mut in_range = 0;
            for unit in actor.units.iter().filter(|u| main.contains(&u.id)) {
                if actor.contacts.iter().any(|c| {
                    matches!(
                        c.visibility,
                        Visibility::LineOfSight | Visibility::Radar | Visibility::Sonar
                    ) && c.identity.as_deref().is_some_and(|name| {
                        matches!(name, "armflash" | "armpw" | "armrock" | "armwar" | "armart")
                    }) && unit.position.distance(c.position) <= unit.range
                }) {
                    participated.insert(unit.id.clone());
                    in_range += 1;
                }
            }
            peak = peak.max(in_range);
            if in_range >= 4 {
                overlapping_frames += 1;
            }
        }
        if execution == CombatExecution::Coordinated {
            assert_eq!(
                participated, main,
                "all six main-force members must reach combat range"
            );
            assert!(
                overlapping_frames > 0,
                "concurrent opportunities must last across frames"
            );
            assert!(
                run.decisions
                    .iter()
                    .filter(|d| d.side == 0)
                    .flat_map(|d| &d.events)
                    .any(|e| e.event == "platoon_plan"
                        && e.detail.contains("shared combat engagement"))
            );
        }
        measurements.push(peak);
    }
    assert!(
        measurements[1] > measurements[0],
        "increase concurrent participation over matched historical control"
    );
}

#[test]
fn observed_legacy_defender_contests_the_asset_and_stays_near_it() {
    // Hold the attacker fixed when qualifying the defender. Requiring the
    // defender to win while upgrading both sides rejects legitimate attacker
    // improvements; the separate engagement regression exercises that side.
    let c = fixture(CombatExecution::Historical, CombatExecution::Coordinated);
    let run = run_episode(&c).unwrap();
    assert_eq!(run.summary.rejected, 0);
    assert!(
        run.summary.outcomes[1].success,
        "defender must actually protect the asset in this regression"
    );
    let replay = capture_replay(&c, &run.actions, &run.state_hashes).unwrap();
    let asset = replay.frames[0].actors[1]
        .units
        .iter()
        .find(|u| u.definition == "armlab")
        .unwrap();
    let at = asset.position;
    // Enforce the actual protected-asset leash for every issued destination.
    // The wider formation may use the full256 radius to avoid free AoE clumps.
    for proposal in run
        .decisions
        .iter()
        .filter(|d| d.side == 1)
        .flat_map(|d| &d.issued)
    {
        if let ach_core::CoreCommand::CombatIntent {
            destination: Some(destination),
            ..
        } = proposal.command
        {
            assert!(
                destination.distance(at) <= 256.001,
                "defense destination must remain within the protected asset leash: {destination:?}"
            );
        }
    }
    assert!(replay.frames.iter().any(|f| {
        f.actors[1]
            .units
            .iter()
            .filter(|u| u.definition != "armlab" && u.position.distance(at) <= 350.0)
            .count()
            >= 3
    }));
}
