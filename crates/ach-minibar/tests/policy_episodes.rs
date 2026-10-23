use ach_core::{platoon_policy::*, *};
use ach_minibar::{EpisodeConfig, PreparedEpisode};

fn fixture() -> EpisodeConfig {
    let mut c = EpisodeConfig {
        max_ticks: 120,
        ..Default::default()
    };
    for bot in &mut c.bots {
        bot.deadline = Tick(120);
        bot.expires = Tick(150);
        bot.region.radius = 2000.0;
    }
    c.bots[0].mission = MissionKind::Raid;
    c.bots[0].platoon_policy = PlatoonPolicy::Learned;
    c.bots[0].platoon_model = Some(new_model(0).unwrap());
    c
}

#[test]
fn migrated_v2_runtime_keeps_legacy_episode_behavior_and_records_64_inputs() {
    let legacy = fixture();
    let prepared = PreparedEpisode::new(&legacy).unwrap();
    let old = prepared.run_policy_episode(&legacy).unwrap();
    let mut v2 = legacy.clone();
    v2.bots[0].platoon_model =
        Some(upgrade_model_v2(legacy.bots[0].platoon_model.as_ref().unwrap()).unwrap());
    let upgraded = prepared.run_policy_episode(&v2).unwrap();
    assert_eq!(old.summary, upgraded.summary);
    assert_eq!(old.final_state_hash, upgraded.final_state_hash);
    assert_eq!(
        old.objective_success_ticks,
        upgraded.objective_success_ticks
    );
    assert_eq!(old.decisions.len(), upgraded.decisions.len());
    for (a, b) in old.decisions.iter().zip(upgraded.decisions) {
        assert_eq!(b.inputs.len(), 64);
        assert_eq!(a.inputs, b.inputs[..43]);
        assert_eq!(a.logits, b.logits);
        assert_eq!(a.action, b.action);
    }
}

#[test]
fn compact_policy_trace_matches_full_native_episode_and_records_legal_inputs() {
    let c = fixture();
    let p = PreparedEpisode::new(&c).unwrap();
    let full = p.run(&c).unwrap();
    let traced = p.run_policy_episode(&c).unwrap();
    assert_eq!(traced.summary, full.summary);
    assert_eq!(traced.objective_success_ticks, full.objective_success_ticks);
    assert_eq!(
        Some(traced.final_state_hash),
        full.state_hashes.last().map(|h| h.1)
    );
    assert!(!traced.decisions.is_empty());
    for d in traced.decisions {
        assert_eq!(d.inputs.len(), INPUT_NAMES.len());
        assert!(
            d.inputs
                .iter()
                .all(|x| x.is_finite() && (0.0..=1.0).contains(x))
        );
        assert!(d.mask[d.action] && d.mask[d.teacher_action]);
        assert_eq!(d.behavior, PolicyBehavior::Greedy);
    }
}

#[test]
fn stochastic_policy_is_seeded_and_never_samples_a_masked_action() {
    let mut c = fixture();
    c.bots[0].policy_sampling = Some(PolicySamplingConfig { seed: 19 });
    let p = PreparedEpisode::new(&c).unwrap();
    let a = p.run_policy_episode(&c).unwrap();
    let b = p.run_policy_episode(&c).unwrap();
    assert_eq!(a.decisions, b.decisions);
    assert_eq!(a.final_state_hash, b.final_state_hash);
    assert_eq!(a.objective_success_ticks, b.objective_success_ticks);
    assert!(
        a.decisions
            .iter()
            .all(|d| d.mask[d.action] && d.log_probability.is_finite() && d.log_probability <= 0.0)
    );
    c.bots[0].mission = MissionKind::Withdraw;
    let a = p.run_policy_episode(&c).unwrap();
    assert!(a.decisions.iter().all(|d| d.action == 3
        && d.mask == [false, false, false, true]
        && d.log_probability == 0.0));
}

#[test]
fn teacher_rollouts_and_json_diagnostics_are_explicit_and_do_not_use_referee_inputs() {
    let mut c = fixture();
    c.bots[0].policy_teacher = PolicyTeacher::Direct;
    c.bots[0].policy_teacher_rollout = true;
    c.bots[0].policy_trace = true;
    let p = PreparedEpisode::new(&c).unwrap();
    let trace = p.run_policy_episode(&c).unwrap();
    assert!(
        trace
            .decisions
            .iter()
            .all(|d| d.behavior == PolicyBehavior::Teacher && d.action == d.teacher_action)
    );
    let full = p.run(&c).unwrap();
    assert!(
        full.decisions
            .iter()
            .flat_map(|d| &d.events)
            .any(|e| e.event == "platoon_policy"
                && e.detail.contains("inputs")
                && e.detail.contains("logits"))
    );
    assert_eq!(trace.final_state_hash, full.state_hashes.last().unwrap().1);
    assert_eq!(trace.objective_success_ticks, full.objective_success_ticks);
    assert_eq!(trace.summary.rejected, 0);
}
