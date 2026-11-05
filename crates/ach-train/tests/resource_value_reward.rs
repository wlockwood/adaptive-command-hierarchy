use ach_core::{MissionKind, MissionStatus};
use ach_minibar::{CombatValueOutcome, ResourceTotals, SideOutcome};
use ach_train::reward::{RewardProfile, SuccessClock, goal_qualified_for, score_components};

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
