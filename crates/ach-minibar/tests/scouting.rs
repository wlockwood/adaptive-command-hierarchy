//! ACH-1011 MiniBAR adapter: scout facts from the BAR-derived catalog,
//! name-resolved assignments, and default-off parity.
use ach_core::*;
use ach_minibar::*;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-platoon-curriculum")
}

fn scenario(path: &str) -> EpisodeConfig {
    let path = root().join(path);
    let mut c: EpisodeConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    c.catalog_path = c.catalog_path.map(|p| path.parent().unwrap().join(p));
    c.map_path = c.map_path.map(|p| path.parent().unwrap().join(p));
    c
}

fn facts() -> (
    std::collections::BTreeMap<String, CombatProfile>,
    std::collections::BTreeMap<String, f32>,
) {
    let mut c = scenario("training/raid-open-road.json");
    c.spawns.clear();
    c.mission_targets = [None, None];
    for (i, name) in [
        "armpw", "armflash", "armrock", "armwar", "armart", "armflea", "armlab",
    ]
    .iter()
    .enumerate()
    {
        c.spawns.push(SpawnConfig {
            name: None,
            side: 0,
            definition: (*name).into(),
            position: Point2::new(150.0 + i as f32 * 180.0, 300.0),
            health_fraction: 1.0,
        });
    }
    c.spawns.push(SpawnConfig {
        name: None,
        side: 1,
        definition: "armpw".into(),
        position: Point2::new(2500.0, 1000.0),
        health_fraction: 1.0,
    });
    let world = build_world(&c).unwrap();
    let s = actor_snapshot(&world, 0).unwrap();
    let flight = s.profiles.into_iter().map(|(k, p)| (k, p.combat)).collect();
    let sight = s
        .units
        .iter()
        .map(|u| (u.definition.clone(), s.own_sight_ranges[&u.id]))
        .collect();
    (flight, sight)
}

#[test]
fn effective_own_sight_and_catalog_shot_flight_remain_distinct_facts() {
    let (f, sight) = facts();
    // These ranges come from the effective own-unit sensor API, not profiles.
    assert_eq!(sight["armflea"], 600.0);
    assert_eq!(sight["armpw"], 429.0);
    assert_eq!(sight["armart"], 364.0);
    // Shellshocker: unguided high arc, about 4.7 s (ACH-604 section 3).
    let shell = f["armart"].shot_flight_seconds;
    assert!((4.6..4.8).contains(&shell), "armart flight {shell}");
    // Direct/fast: Pawn and Blitz 180/600 s, beams and unarmed units zero.
    assert!((f["armpw"].shot_flight_seconds - 0.3).abs() < 0.01);
    assert_eq!(f["armflea"].shot_flight_seconds, 0.0);
    assert_eq!(f["armwar"].shot_flight_seconds, 0.0);
    assert_eq!(f["armlab"].shot_flight_seconds, 0.0);
    for (name, fact) in &f {
        println!("{name}: flight {}", fact.shot_flight_seconds);
    }
}

fn short_raid(seed: u64) -> EpisodeConfig {
    let mut c = scenario("training/raid-open-road.json");
    c.max_ticks = 300;
    c.seed = seed;
    c
}

#[test]
fn assignment_resolves_by_spawn_name_and_runs_with_zero_rejections() {
    let mut c = short_raid(7);
    c.bots[0].scouting.policy = ScoutingPolicy::Evasive;
    c.bots[0].scouting.seed = 7;
    c.scout_assignments[0].push(ScoutAssignmentSpec {
        name: "recon-side-0".into(),
        job: ScoutJobKind::Reconnaissance,
        from: Tick(0),
        until: None,
        area: None,
    });
    c.validate().unwrap();
    let r = run_episode(&c).unwrap();
    assert_eq!(r.summary.rejected, 0);
    let assigned: Vec<_> = r
        .decisions
        .iter()
        .flat_map(|d| d.events.iter())
        .filter(|e| e.event == "scout_assignment")
        .collect();
    assert_eq!(assigned.len(), 1);
    assert!(assigned[0].detail.contains("\"job\":\"reconnaissance\""));
    assert!(
        r.decisions
            .iter()
            .flat_map(|d| d.events.iter())
            .any(|e| e.event == "scout_action"),
        "a reconnaissance scout must act"
    );
}

#[test]
fn misuse_is_rejected_before_any_episode_starts() {
    let spec = |name: &str| ScoutAssignmentSpec {
        name: name.into(),
        job: ScoutJobKind::Reconnaissance,
        from: Tick(0),
        until: None,
        area: None,
    };
    // Policy off.
    let mut c = short_raid(7);
    c.scout_assignments[0].push(spec("recon-side-0"));
    assert!(c.validate().is_err());
    // Unknown name, and a name that belongs to the other side.
    let mut c = short_raid(7);
    c.bots[0].scouting.policy = ScoutingPolicy::Evasive;
    c.scout_assignments[0].push(spec("no-such-unit"));
    assert!(c.validate().is_err());
    let mut c = short_raid(7);
    c.bots[0].scouting.policy = ScoutingPolicy::Evasive;
    c.scout_assignments[0].push(spec("enemy-asset"));
    assert!(c.validate().is_err());
    // Unknown JSON fields are rejected.
    let json = r#"{"name":"x","job":"chaff","bogus":1}"#;
    assert!(serde_json::from_str::<ScoutAssignmentSpec>(json).is_err());
}

#[test]
fn default_configuration_is_unchanged_by_the_option() {
    let c = short_raid(7);
    let text = serde_json::to_string(&c).unwrap();
    assert!(!text.contains("scouting") && !text.contains("scout_assignments"));
    // An explicit empty/off setting is the same configuration and episode.
    let mut explicit = short_raid(7);
    explicit.bots[0].scouting = ScoutingConfig::default();
    assert_eq!(serde_json::to_string(&explicit).unwrap(), text);
    let a = run_episode(&c).unwrap();
    let b = run_episode(&explicit).unwrap();
    assert_eq!(a.state_hashes, b.state_hashes);
    assert_eq!(a.summary, b.summary);
}

#[test]
fn chaff_until_release_is_the_current_controller_then_reconnaissance_diverges() {
    let base = run_episode(&short_raid(19)).unwrap();
    let mut c = short_raid(19);
    c.bots[0].scouting.policy = ScoutingPolicy::Evasive;
    c.bots[0].scouting.seed = 19;
    for (job, from, until) in [
        (ScoutJobKind::Chaff, 0, Some(60)),
        (ScoutJobKind::Reconnaissance, 60, None),
    ] {
        c.scout_assignments[0].push(ScoutAssignmentSpec {
            name: "recon-side-0".into(),
            job,
            from: Tick(from),
            until: until.map(Tick),
            area: None,
        });
    }
    let r = run_episode(&c).unwrap();
    assert_eq!(r.summary.rejected, 0);
    let first_difference = base
        .state_hashes
        .iter()
        .zip(&r.state_hashes)
        .find(|(a, b)| a != b)
        .map(|(a, _)| a.0)
        .expect("reconnaissance after release must change the episode");
    assert!(
        first_difference > 60 && first_difference <= 90,
        "chaff must be exactly the current controller until its release; diverged at {first_difference}"
    );
}
