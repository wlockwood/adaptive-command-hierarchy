use ach_core::{team::AllocationPolicy, *};
use ach_minibar::{
    team::{ScenarioPlatoon, TeamScenario},
    *,
};

fn region(x: f32, z: f32, radius: f32) -> Region {
    Region {
        center: Point2::new(x, z),
        radius,
    }
}
fn config() -> EpisodeConfig {
    let mut c = EpisodeConfig {
        name: "team-test".into(),
        max_ticks: 40,
        spawns: vec![
            ("raid", 0, "fixture-ranger", 200., 150.),
            ("defend", 0, "fixture-ranger", 200., 350.),
            ("reserve", 0, "fixture-ranger", 150., 240.),
            ("home", 0, "fixture-factory", 100., 350.),
            ("enemy", 1, "fixture-factory", 850., 150.),
            ("foe", 1, "fixture-foe", 800., 400.),
        ]
        .into_iter()
        .map(|(name, side, definition, x, z)| SpawnConfig {
            name: Some(name.into()),
            side,
            definition: definition.into(),
            position: Point2::new(x, z),
            health_fraction: 1.,
        })
        .collect(),
        ..Default::default()
    };
    let settings = |mission, deadline| BotConfig {
        mission,
        region: region(512., 256., 600.),
        deadline: Tick(deadline),
        expires: Tick(deadline + 10),
        budget: ResourceAmount::default(),
        platoon_policy: PlatoonPolicy::Coordinated,
        ..Default::default()
    };
    c.teams[0] = Some(TeamScenario {
        schema_version: 1,
        platoons: vec![
            ScenarioPlatoon {
                id: PlatoonId(1),
                settings: settings(MissionKind::Raid, 12),
                members: vec!["raid".into()],
                target_name: Some("enemy".into()),
                priority: 1,
                objective_region: region(850., 150., 70.),
                assembly_region: region(500., 150., 70.),
                desired_combat_value: 100.,
            },
            ScenarioPlatoon {
                id: PlatoonId(2),
                settings: settings(MissionKind::Defend, 30),
                members: vec!["defend".into()],
                target_name: Some("home".into()),
                priority: 2,
                objective_region: region(100., 350., 70.),
                assembly_region: region(200., 350., 70.),
                desired_combat_value: 100.,
            },
        ],
        reserve: vec!["reserve".into()],
        reserve_region: region(150., 240., 70.),
        allocation: AllocationPolicy::Fixed,
        operations_interval: 10,
        budget: ResourceAmount::default(),
    });
    c.sensors[0].radar = 2000.;
    c.bots[1].deadline = Tick(35);
    c.bots[1].expires = Tick(40);
    c
}
#[test]
fn omitted_team_config_and_summary_extensions_preserve_legacy_encoding() {
    let c = EpisodeConfig::default();
    assert!(serde_json::to_value(&c).unwrap().get("teams").is_none());
    let r = run_episode(&c).unwrap();
    let v = serde_json::to_value(r.summary).unwrap();
    assert!(v.get("platoon_outcomes").is_none());
    assert!(v.get("team_outcomes").is_none());
}
#[test]
fn simultaneous_objectives_have_independent_deadlines_and_one_side_record() {
    let c = config();
    let r = run_episode(&c).unwrap();
    assert_eq!(r.summary.rejected, 0);
    assert!(r.summary.ticks >= 30);
    assert_eq!(r.summary.platoon_outcomes.len(), 2);
    assert_eq!(r.summary.team_outcomes.len(), 1);
    assert_eq!(r.summary.outcomes.len(), 1);
    let raid = r
        .summary
        .platoon_outcomes
        .iter()
        .find(|o| o.platoon == PlatoonId(1))
        .unwrap();
    let defend = r
        .summary
        .platoon_outcomes
        .iter()
        .find(|o| o.platoon == PlatoonId(2))
        .unwrap();
    assert!(!raid.success);
    assert!(defend.success);
    assert_eq!(defend.objective_success_tick, Some(30));
    assert_eq!(raid.objective_success_tick, None);
    let mut keys = std::collections::BTreeSet::new();
    for d in &r.decisions {
        assert!(keys.insert((d.tick, d.side)));
        if d.side == 0 {
            assert_eq!(d.team.as_ref().unwrap().platoons.len(), 2);
            assert!(d.mission.is_none());
        }
    }
    let mut seq = std::collections::BTreeSet::new();
    for a in &r.actions {
        assert!(seq.insert((a.side, a.sequence)));
    }
    assert_eq!(
        replay_actions(&c, &r.actions, r.summary.ticks).unwrap(),
        r.state_hashes
    );
}
#[test]
fn team_policy_training_and_conflicting_legacy_settings_reject() {
    let mut c = config();
    let p = PreparedEpisode::new(&c).unwrap();
    assert!(
        p.run_policy_episode(&c)
            .unwrap_err()
            .to_string()
            .contains("team")
    );
    c.mission_targets[0] = Some("enemy".into());
    assert!(c.validate().is_err());
}
#[test]
fn team_metrics_match_full_evidence_and_horizon_truncates_all_objectives() {
    let mut c = config();
    c.max_ticks = 8;
    let a = run_episode(&c).unwrap();
    let b = run_episode_metrics(&c).unwrap();
    assert_eq!(a.summary, b.summary);
    assert!(a.summary.truncated);
    assert!(!a.summary.terminated);
    assert!(a.summary.platoon_outcomes.iter().all(|o| !o.success));
}

#[test]
fn unused_legacy_bot_settings_cannot_override_a_team_side() {
    let base = config();
    let expected = run_episode(&base).unwrap();
    let mut changed = base.clone();
    changed.bots[0].mission = MissionKind::Defend;
    changed.bots[0].idle_arc_alignment = true;
    let got = run_episode(&changed).unwrap();
    assert_eq!(got.state_hashes, expected.state_hashes);
    assert_eq!(got.actions, expected.actions);
    assert_eq!(got.decisions, expected.decisions);
}
#[test]
fn early_raid_success_remains_latched_while_defend_continues() {
    let mut c = config();
    c.spawns[0].position = Point2::new(780., 150.);
    c.spawns[4].health_fraction = 0.0001;
    c.teams[0].as_mut().unwrap().platoons[0]
        .settings
        .destruction_evidence = DestructionEvidence::Witnessed;
    let r = run_episode(&c).unwrap();
    let raid = &r.summary.platoon_outcomes[0];
    assert!(raid.success, "{:?}", r.summary);
    assert!(raid.objective_success_tick.unwrap() < 30);
    assert!(r.summary.ticks >= 30);
    assert!(r.summary.platoon_outcomes[1].success);
}

#[test]
fn both_sides_can_run_simultaneous_objectives_with_two_native_streams() {
    let mut c = config();
    let mut guard = c.spawns[5].clone();
    guard.name = Some("enemy-guard".into());
    guard.position = Point2::new(780., 300.);
    c.spawns.push(guard);
    let mut second = c.teams[0].clone().unwrap();
    second.reserve.clear();
    second.platoons[0].members = vec!["foe".into()];
    second.platoons[0].target_name = Some("home".into());
    second.platoons[0].objective_region = region(100., 350., 70.);
    second.platoons[0].assembly_region = region(500., 350., 70.);
    second.platoons[1].members = vec!["enemy-guard".into()];
    second.platoons[1].target_name = Some("enemy".into());
    second.platoons[1].objective_region = region(850., 150., 70.);
    second.platoons[1].assembly_region = region(750., 200., 70.);
    c.teams[1] = Some(second);
    c.sensors[1].radar = 2000.;
    let r = run_episode(&c).unwrap();
    assert!(r.summary.outcomes.is_empty());
    assert_eq!(r.summary.team_outcomes.len(), 2);
    assert_eq!(r.summary.platoon_outcomes.len(), 4);
    assert_eq!(r.summary.rejected, 0);
    assert_eq!(
        replay_actions(&c, &r.actions, r.summary.ticks).unwrap(),
        r.state_hashes
    );
    assert!(
        r.decisions
            .iter()
            .all(|d| d.team.as_ref().unwrap().platoons.len() == 2)
    );
}
