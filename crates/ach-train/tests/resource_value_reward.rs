use ach_core::{MissionKind, MissionStatus};
use ach_minibar::{CombatReadinessOutcome, CombatValueOutcome, ResourceTotals, SideOutcome};
use ach_train::reward::{
    RewardProfile, SuccessClock, TimeBonusStatus, goal_qualified_for, score_components,
    resource_accounting_valid_for,
};

#[test]
fn resource_validity_checks_health_evidence_only_for_v3() {
    let mut o = outcome(0.0, 1000.0);
    assert!(resource_accounting_valid_for(RewardProfile::ResourceValueV3, &o));
    o.combat_readiness = None;
    assert!(!resource_accounting_valid_for(RewardProfile::ResourceValueV3, &o));
    assert!(resource_accounting_valid_for(RewardProfile::ResourceValueV2, &o));
}

#[test]
fn v3_score_ignores_opponent_actions_while_v2_remains_frozen() {
    let run = ach_minibar::run_episode(&ach_minibar::EpisodeConfig { max_ticks: 20, ..Default::default() }).unwrap();
    let mut changed = run.summary.clone();
    changed.issued_actions_by_side.as_mut().unwrap()[1] += 500;
    changed.issued_actions += 500;
    let mut o = outcome(0.0, 1000.0);
    o.mission = MissionKind::Defend;
    let score = |summary: &ach_minibar::EpisodeSummary, profile: RewardProfile| {
        let actions = summary.actions_for_reward(0, profile.uses_side_action_count()).unwrap();
        score_components(profile, &o, MissionKind::Defend, 4, actions, None).total
    };
    assert_eq!(score(&run.summary, RewardProfile::ResourceValueV3), score(&changed, RewardProfile::ResourceValueV3));
    assert_ne!(score(&run.summary, RewardProfile::ResourceValueV2), score(&changed, RewardProfile::ResourceValueV2));
}

#[test]
fn resource_v3_rejects_costly_success_for_each_mission_without_erasing_reinforcement_losses() {
    let profile: RewardProfile = serde_json::from_str("\"resource_value_v3\"").unwrap();
    assert!(profile.uses_side_action_count());
    for mission in [MissionKind::Hold, MissionKind::Withdraw, MissionKind::Delay, MissionKind::Defend, MissionKind::Raid] {
        let mut at_limit = outcome(250.0, 750.0);
        at_limit.mission = mission;
        assert!(goal_qualified_for(profile, &at_limit, mission, 4));
        let mut excessive = outcome(251.0, 2000.0);
        excessive.mission = mission;
        assert!(!goal_qualified_for(profile, &excessive, mission, 4));
        assert_eq!(score_components(profile, &excessive, mission, 4, 0, None).primary, 0.0);
        if mission != MissionKind::Withdraw {
            assert!(goal_qualified_for(RewardProfile::ResourceValueV2, &excessive, mission, 4));
        }
    }
}

#[test]
fn resource_v2_credits_referee_confirmed_named_raid_kill_without_actor_confirmation() {
    let profile = RewardProfile::ResourceValueV2;
    let mut raid = outcome(0.0, 1000.0);
    raid.mission = MissionKind::Raid;
    raid.actor_completed = false;
    raid.actor_status = MissionStatus::Failed;
    raid.raid_target_damage_fraction = Some(1.0);

    let clock = SuccessClock {
        success_tick: Some(10),
        issue_tick: 0,
        deadline: 100,
        expires: 100,
        episode_ticks: 100,
    };
    let score = score_components(profile, &raid, MissionKind::Raid, 3, 0, Some(&clock));
    assert_eq!(score.primary, 1000.0);
    assert_eq!(score.time_bonus, 0.0);
    assert_eq!(score.time_status, TimeBonusStatus::ActorRefereeDisagreement);
    assert!(!goal_qualified_for(
        RewardProfile::ResourceValueV1, &raid, MissionKind::Raid, 3,
    ));
    assert!(!goal_qualified_for(profile, &raid, MissionKind::Defend, 3));

    raid.success = false;
    assert!(!goal_qualified_for(profile, &raid, MissionKind::Raid, 3));
    raid.success = true;
    for damage in [None, Some(0.99), Some(f32::NAN)] {
        raid.raid_target_damage_fraction = damage;
        assert!(!goal_qualified_for(profile, &raid, MissionKind::Raid, 3));
    }
    raid.raid_target_damage_fraction = Some(1.0);
    raid.combat_value = None;
    assert!(!goal_qualified_for(profile, &raid, MissionKind::Raid, 3));
}

fn outcome(lost: f64, surviving: f64) -> SideOutcome {
    SideOutcome {
        side: 0,
        mission: MissionKind::Withdraw,
        success: true,
        actor_completed: true,
        actor_status: MissionStatus::Completed,
        actor_reason: None,
        surviving_units: 3,
        losses: 1,
        delivered: false,
        delivered_on_time: false,
        protected_target: None,
        protected_target_health_fraction: None,
        protected_target_health_deficit: None,
        raid_target_damage_fraction: None,
        economy: None,
        combat_readiness: Some(CombatReadinessOutcome {
            health_weighted_surviving: Some(ResourceTotals { metal: surviving, energy: 0.0 }),
            initial_combat_health_weighted_surviving: Some(ResourceTotals { metal: surviving.min((1000.0 - lost).max(0.0)), energy: 0.0 }),
            reinforcement_combat_lost: Some(ResourceTotals::default()),
            noncombat_lost: ResourceTotals::default(),
            noncombat_losses: 0,
        }),
        combat_value: Some(CombatValueOutcome {
            initial: ResourceTotals {
                metal: 1000.0,
                energy: 0.0,
            },
            lost: ResourceTotals {
                metal: lost,
                energy: 0.0,
            },
            surviving: ResourceTotals {
                metal: surviving,
                energy: 0.0,
            },
            minimum_initial_unit_value: 100.0,
        }),
    }
}

#[test]
fn resource_v3_failed_raid_damage_never_compensates_for_lost_force() {
    let mut safe = outcome(0.0, 1000.0);
    safe.mission = MissionKind::Raid;
    safe.success = false;
    safe.raid_target_damage_fraction = Some(0.0);
    let mut sacrificed = outcome(1000.0, 0.0);
    sacrificed.mission = MissionKind::Raid;
    sacrificed.success = false;
    sacrificed.raid_target_damage_fraction = Some(1.0);
    let score = |profile, o: &SideOutcome| score_components(profile, o, MissionKind::Raid, 4, 0, None);
    assert!(score(RewardProfile::ResourceValueV2, &sacrificed).total > score(RewardProfile::ResourceValueV2, &safe).total);
    assert_eq!(score(RewardProfile::ResourceValueV3, &sacrificed).raid_progress, 0.0);
    assert!(score(RewardProfile::ResourceValueV3, &sacrificed).total < score(RewardProfile::ResourceValueV3, &safe).total);
}

#[test]
fn resource_v3_health_weighted_gate_and_survival_fail_closed() {
    let mut healthy = outcome(0.0, 1000.0);
    healthy.mission = MissionKind::Defend;
    let mut injured = healthy.clone();
    injured.combat_readiness.as_mut().unwrap().initial_combat_health_weighted_surviving.as_mut().unwrap().metal = 740.0;
    let score = |profile, o: &SideOutcome| score_components(profile, o, MissionKind::Defend, 4, 0, None);
    assert!(goal_qualified_for(RewardProfile::ResourceValueV3, &healthy, MissionKind::Defend, 4));
    assert!(!goal_qualified_for(RewardProfile::ResourceValueV3, &injured, MissionKind::Defend, 4));
    assert!(score(RewardProfile::ResourceValueV3, &healthy).survival > score(RewardProfile::ResourceValueV3, &injured).survival);
    assert!(goal_qualified_for(RewardProfile::ResourceValueV2, &injured, MissionKind::Defend, 4));
    let mut reinforced = injured.clone();
    reinforced.combat_value.as_mut().unwrap().surviving.metal = 2000.0;
    reinforced.combat_readiness.as_mut().unwrap().health_weighted_surviving.as_mut().unwrap().metal = 1740.0;
    assert!(!goal_qualified_for(RewardProfile::ResourceValueV3, &reinforced, MissionKind::Defend, 4));
    assert_eq!(score(RewardProfile::ResourceValueV3, &reinforced).survival, score(RewardProfile::ResourceValueV3, &injured).survival);
    for invalid in [None, Some(f64::NAN), Some(-1.0), Some(1001.0)] {
        let mut bad = healthy.clone();
        bad.combat_readiness.as_mut().unwrap().initial_combat_health_weighted_surviving = invalid.map(|metal| ResourceTotals { metal, energy: 0.0 });
        assert!(!goal_qualified_for(RewardProfile::ResourceValueV3, &bad, MissionKind::Defend, 4));
        assert!(score(RewardProfile::ResourceValueV3, &bad).total < -1_000_000.0);
        assert!(goal_qualified_for(RewardProfile::ResourceValueV2, &bad, MissionKind::Defend, 4));
    }
}

#[test]
fn resource_v3_combines_original_damage_and_reinforcement_losses_without_double_counting() {
    let mut base = outcome(200.0, 1800.0);
    base.mission = MissionKind::Defend;
    base.combat_readiness.as_mut().unwrap().initial_combat_health_weighted_surviving.as_mut().unwrap().metal = 800.0;
    let mut json = serde_json::to_value(&base).unwrap();
    json["combat_readiness"]["reinforcement_combat_lost"] = serde_json::json!({"metal":200.0,"energy":0.0});
    let reinforcement_loss: SideOutcome = serde_json::from_value(json.clone()).unwrap();
    let score = |o: &SideOutcome| score_components(RewardProfile::ResourceValueV3, o, MissionKind::Defend, 4, 0, None);
    assert!(!goal_qualified_for(RewardProfile::ResourceValueV3, &reinforcement_loss, MissionKind::Defend, 4));
    assert!((score(&reinforcement_loss).survival - 7.2).abs() < 1e-9);
    json["combat_readiness"]["reinforcement_combat_lost"]["metal"] = serde_json::json!(0.0);
    let original_loss: SideOutcome = serde_json::from_value(json).unwrap();
    assert!((score(&original_loss).survival - 9.6).abs() < 1e-9);
}

#[test]
fn cheaper_casualty_scores_better_and_withdraw_uses_value() {
    let cheap = outcome(100.0, 900.0);
    let costly = outcome(700.0, 300.0);
    let profile = RewardProfile::ResourceValueV1;
    assert!(goal_qualified_for(
        profile,
        &cheap,
        MissionKind::Withdraw,
        4
    ));
    assert!(!goal_qualified_for(
        profile,
        &costly,
        MissionKind::Withdraw,
        4
    ));
    let score = |o: &SideOutcome| score_components(profile, o, MissionKind::Withdraw, 4, 0, None);
    assert!(score(&cheap).survival > score(&costly).survival);
    let reinforced = outcome(700.0, 1000.0);
    assert_eq!(score(&costly).survival, score(&reinforced).survival);
    assert!(score(&outcome(1200.0, 0.0)).survival < score(&outcome(1000.0, 0.0)).survival);
}

#[test]
fn missing_or_invalid_accounting_never_falls_back_to_counts() {
    let mut o = outcome(0.0, 1000.0);
    o.combat_value = None;
    let score = score_components(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Withdraw,
        4,
        0,
        None,
    );
    assert!(score.total < -1_000_000.0);
    assert!(!goal_qualified_for(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Withdraw,
        4
    ));
    o.combat_value = outcome(-1.0, 1000.0).combat_value;
    assert!(
        score_components(
            RewardProfile::ResourceValueV1,
            &o,
            MissionKind::Withdraw,
            4,
            0,
            None
        )
        .total
            < -1_000_000.0
    );
}

#[test]
fn energy_is_weighted_at_sixty_to_one_and_old_profiles_ignore_value() {
    let a = outcome(100.0, 900.0);
    let mut b = a.clone();
    b.combat_value.as_mut().unwrap().lost = ResourceTotals {
        metal: 0.0,
        energy: 6000.0,
    };
    let score = |profile, o: &SideOutcome| {
        score_components(profile, o, MissionKind::Withdraw, 4, 0, None).total
    };
    assert_eq!(
        score(RewardProfile::ResourceValueV1, &a),
        score(RewardProfile::ResourceValueV1, &b)
    );
    for profile in [RewardProfile::Legacy, RewardProfile::SuccessTimeV1] {
        let mut absent = a.clone();
        absent.combat_value = None;
        assert_eq!(
            score(profile, &a).to_bits(),
            score(profile, &absent).to_bits()
        );
    }
}

#[test]
fn retained_objective_outweighs_avoiding_all_losses_and_clock_is_bounded() {
    let mut achieved = outcome(700.0, 300.0);
    achieved.mission = MissionKind::Raid;
    achieved.raid_target_damage_fraction = Some(1.0);
    let mut idle = outcome(0.0, 1000.0);
    idle.mission = MissionKind::Raid;
    idle.success = false;
    idle.actor_completed = false;
    idle.actor_status = MissionStatus::Failed;
    let clock = SuccessClock {
        success_tick: Some(10),
        issue_tick: 0,
        deadline: 100,
        expires: 120,
        episode_ticks: 100,
    };
    let score = |o: &SideOutcome| {
        score_components(
            RewardProfile::ResourceValueV1,
            o,
            MissionKind::Raid,
            4,
            0,
            Some(&clock),
        )
    };
    assert!(score(&achieved).total > score(&idle).total);
    assert!(score(&achieved).time_bonus > 0.0);
    assert!(score(&achieved).time_bonus <= 0.3);
    assert_eq!(score(&idle).time_bonus, 0.0);
    for invalid in [f64::NAN, f64::INFINITY, -1.0] {
        achieved.combat_value.as_mut().unwrap().lost.energy = invalid;
        assert!(score(&achieved).total < -1_000_000.0);
    }
}

#[test]
fn timing_and_actions_cannot_buy_one_cheap_initial_unit() {
    let mut safe = outcome(0.0, 1000.0);
    safe.mission = MissionKind::Raid;
    safe.combat_value
        .as_mut()
        .unwrap()
        .minimum_initial_unit_value = 0.1;
    let mut cheap_loss = safe.clone();
    cheap_loss.combat_value.as_mut().unwrap().lost.metal = 0.1;
    cheap_loss.combat_value.as_mut().unwrap().surviving.metal = 999.9;
    let clock = |tick| SuccessClock {
        success_tick: Some(tick),
        issue_tick: 0,
        deadline: 100,
        expires: 120,
        episode_ticks: 100,
    };
    let slow = score_components(
        RewardProfile::ResourceValueV1,
        &safe,
        MissionKind::Raid,
        4,
        10000,
        Some(&clock(100)),
    );
    let fast = score_components(
        RewardProfile::ResourceValueV1,
        &cheap_loss,
        MissionKind::Raid,
        4,
        0,
        Some(&clock(0)),
    );
    assert!(slow.total > fast.total);
    safe.combat_value
        .as_mut()
        .unwrap()
        .minimum_initial_unit_value = 0.0;
    let zero = score_components(
        RewardProfile::ResourceValueV1,
        &safe,
        MissionKind::Raid,
        4,
        10000,
        Some(&clock(0)),
    );
    assert_eq!(zero.time_budget, 0.0);
    assert_eq!(zero.time_bonus, 0.0);
    assert_eq!(zero.action_penalty, 0.0);
}

#[test]
fn referee_success_without_actor_completion_does_not_qualify_resource_goal() {
    let mut o = outcome(0.0, 1000.0);
    o.mission = MissionKind::Raid;
    o.actor_completed = false;
    o.actor_status = MissionStatus::Active;
    let score = score_components(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Raid,
        4,
        0,
        None,
    );
    assert_eq!(score.primary, 0.0);
    assert!(!goal_qualified_for(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Raid,
        4
    ));
    // The two frozen profiles retain their existing referee qualification.
    for profile in [RewardProfile::Legacy, RewardProfile::SuccessTimeV1] {
        assert_eq!(
            score_components(profile, &o, MissionKind::Raid, 4, 0, None).primary,
            1000.0
        );
    }
    o.actor_completed = true;
    assert!(!goal_qualified_for(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Raid,
        4
    ));
    o.actor_status = MissionStatus::Completed;
    assert!(goal_qualified_for(
        RewardProfile::ResourceValueV1,
        &o,
        MissionKind::Raid,
        4
    ));
}
