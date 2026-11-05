//! Pure, deterministic evidence for the opening PPO kernel. No simulator.

use ach_core::opening_investment::{FEATURE_COUNT, INPUT_NAMES};
use ach_core::policy::DensePolicy;
use ach_train::gradient::action_distribution;
use ach_train::opening_ppo::{
    ACTION_NAMES, DecisionBehavior, FEATURE_SCHEMA, OpeningEpisode, OpeningPpoConfig,
    OpeningPpoState, OpeningStep, PairedReference, ReferenceCache,
};

const CONTRACT: &str = "test-contract-v1";
const HORIZON: u64 = 9000;
const INTERVAL: u64 = 90;

fn names(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn state(hidden: usize, lr: f32, entropy: f32, budget: u64) -> OpeningPpoState {
    let inputs = names(&INPUT_NAMES);
    let actor =
        DensePolicy::zeroed(FEATURE_SCHEMA, inputs.clone(), names(&ACTION_NAMES), hidden).unwrap();
    let critic = DensePolicy::zeroed(FEATURE_SCHEMA, inputs, names(&["value"]), hidden).unwrap();
    let mut config = OpeningPpoConfig::new(CONTRACT);
    config.actor_learning_rate = lr;
    config.critic_learning_rate = lr;
    config.entropy_coefficient = entropy;
    config.epochs = 2;
    config.minibatch_size = 8;
    let mut s = OpeningPpoState::new(config, actor, critic, budget, 7).unwrap();
    s.budget_mut().reserve(budget).unwrap();
    s
}

const fn one_hot(index: usize) -> [f32; FEATURE_COUNT] {
    let mut values = [0.; FEATURE_COUNT];
    values[index] = 1.;
    values
}
const CTX_A: ([f32; FEATURE_COUNT], [bool; 4]) = (one_hot(0), [true, true, true, false]);
const CTX_B: ([f32; FEATURE_COUNT], [bool; 4]) = (one_hot(1), [true, true, false, true]);

fn step(
    tick: u64,
    ctx: ([f32; FEATURE_COUNT], [bool; 4]),
    action: usize,
    lp: f32,
    b: DecisionBehavior,
) -> OpeningStep {
    OpeningStep {
        side: 0,
        tick,
        inputs: ctx.0.to_vec(),
        mask: ctx.1,
        action,
        log_probability: lp,
        behavior: b,
    }
}

fn episode(id: &str, updates: u64, reward: f64, steps: Vec<OpeningStep>) -> OpeningEpisode {
    OpeningEpisode {
        episode_id: id.into(),
        pair_key: format!("pair-{id}"),
        side: 0,
        horizon_ticks: HORIZON,
        decision_interval_ticks: INTERVAL,
        actor_update_index: updates,
        feature_schema: FEATURE_SCHEMA.into(),
        action_names: names(&ACTION_NAMES),
        reward_contract: CONTRACT.into(),
        reward: Some(reward),
        rejected_orders: 0,
        unresolved_jobs: 0,
        steps,
    }
}

fn reference_for(e: &OpeningEpisode, reward: f64) -> PairedReference {
    PairedReference {
        pair_key: e.pair_key.clone(),
        side: e.side,
        horizon_ticks: e.horizon_ticks,
        decision_interval_ticks: e.decision_interval_ticks,
        reward_contract: CONTRACT.into(),
        reward: Some(reward),
        rejected_orders: 0,
        unresolved_jobs: 0,
    }
}

fn refs(episodes: &[OpeningEpisode], reward: f64) -> ReferenceCache {
    let mut cache = ReferenceCache::default();
    for e in episodes {
        cache.insert(reference_for(e, reward)).unwrap();
    }
    cache
}

/// Samples from the current actor exactly as a host would: masked softmax,
/// ln of the f32 probability as the stored behavior log-probability.
fn sample(
    s: &OpeningPpoState,
    ctx: ([f32; FEATURE_COUNT], [bool; 4]),
    rng: &mut u64,
) -> (usize, f32) {
    *rng = rng
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    let u = ((*rng >> 11) as f64) / ((1u64 << 53) as f64);
    let p = action_distribution(s.actor(), &ctx.0, &ctx.1).unwrap();
    let mut acc = 0.0;
    let mut chosen = None;
    for (i, &pi) in p.iter().enumerate() {
        if ctx.1[i] {
            acc += f64::from(pi);
            chosen = Some(i);
            if u < acc {
                break;
            }
        }
    }
    let a = chosen.unwrap();
    (a, f64::from(p[a]).ln() as f32)
}

fn payoff(ctx_is_a: bool, action: usize) -> f64 {
    match (ctx_is_a, action) {
        (true, 1) => 1.0,
        (true, 2) => 0.3,
        (false, 1) => 0.2,
        (false, 3) => 1.0,
        _ => 0.0,
    }
}

fn prob(s: &OpeningPpoState, ctx: ([f32; FEATURE_COUNT], [bool; 4]), action: usize) -> f32 {
    action_distribution(s.actor(), &ctx.0, &ctx.1).unwrap()[action]
}

fn bandit_batch(
    s: &OpeningPpoState,
    tag: usize,
    rng: &mut u64,
) -> (Vec<OpeningEpisode>, ReferenceCache) {
    let mut episodes = Vec::new();
    let mut cache = ReferenceCache::default();
    for i in 0..16 {
        let is_a = i % 2 == 0;
        let ctx = if is_a { CTX_A } else { CTX_B };
        let (action, lp) = sample(s, ctx, rng);
        let id = format!("u{tag}-e{i}");
        let e = episode(
            &id,
            s.updates(),
            payoff(is_a, action),
            vec![step(2070, ctx, action, lp, DecisionBehavior::Sampled)],
        );
        // Baseline reference: power in A (0.3), mex in B (0.2).
        cache
            .insert(reference_for(&e, if is_a { 0.3 } else { 0.2 }))
            .unwrap();
        episodes.push(e);
    }
    (episodes, cache)
}

#[test]
fn contextual_bandit_improves_rewarded_legal_class_with_exact_masks() {
    let mut s = state(0, 0.05, 0.0, 16 * 80);
    let mut rng = 11;
    let (a0, b0) = (prob(&s, CTX_A, 1), prob(&s, CTX_B, 3));
    for tag in 0..60 {
        let (episodes, cache) = bandit_batch(&s, tag, &mut rng);
        let report = s.update(&episodes, &cache).unwrap();
        assert_eq!(report.actor_samples, 16);
        assert_eq!(s.updates(), tag as u64 + 1);
    }
    let (a1, b1) = (prob(&s, CTX_A, 1), prob(&s, CTX_B, 3));
    assert!(a1 > a0 + 0.3 && b1 > b0 + 0.3, "{a0}->{a1}, {b0}->{b1}");
    assert!(a1 > prob(&s, CTX_A, 2) && b1 > prob(&s, CTX_B, 1));
    // Masked classes are exactly zero, and the distribution is normalized.
    assert_eq!(prob(&s, CTX_A, 3), 0.0);
    assert_eq!(prob(&s, CTX_B, 2), 0.0);
    let total: f32 = action_distribution(s.actor(), &CTX_A.0, &CTX_A.1)
        .unwrap()
        .iter()
        .sum();
    assert!((total - 1.0).abs() < 1.0e-6);
    // The critic learned something finite and moved toward positive returns.
    s.critic().validate().unwrap();
    assert!(s.critic().parameters.iter().any(|p| *p != 0.0));
}

#[test]
fn masked_class_output_row_never_receives_gradient() {
    let mut s = state(0, 0.05, 0.01, 8);
    // Every step masks class 3 (llt). With hidden 0 its output row is the last
    // FEATURE_COUNT+1 parameters and must stay exactly zero.
    let mut rng = 3;
    let mut episodes = Vec::new();
    for i in 0..8 {
        let (a, lp) = sample(&s, CTX_A, &mut rng);
        episodes.push(episode(
            &format!("m{i}"),
            0,
            payoff(true, a),
            vec![step(90, CTX_A, a, lp, DecisionBehavior::Sampled)],
        ));
    }
    let cache = refs(&episodes, 0.3);
    let report = s.update(&episodes, &cache).unwrap();
    assert!(report.actor_changed);
    let p = &s.actor().parameters;
    let width = FEATURE_COUNT + 1;
    assert!(p[3 * width..4 * width].iter().all(|v| *v == 0.));
    assert!(p[width..2 * width].iter().any(|v| *v != 0.));
}

#[test]
fn forced_and_non_sampled_steps_leave_actor_unchanged_but_train_critic() {
    let mut s = state(0, 0.05, 0.01, 4);
    let forced = (one_hot(0), [true, false, false, false]);
    let e1 = episode(
        "f1",
        0,
        2.0,
        vec![
            step(90, forced, 0, 0.0, DecisionBehavior::Sampled),
            step(
                180,
                CTX_A,
                1,
                (1.0f64 / 3.0).ln() as f32,
                DecisionBehavior::Teacher,
            ),
            step(
                270,
                CTX_B,
                3,
                (1.0f64 / 3.0).ln() as f32,
                DecisionBehavior::Greedy,
            ),
        ],
    );
    let actor_before = s.actor().clone();
    let report = s
        .update(
            std::slice::from_ref(&e1),
            &refs(std::slice::from_ref(&e1), 1.0),
        )
        .unwrap();
    assert_eq!(report.steps, 3);
    assert_eq!(report.forced_steps, 1);
    assert_eq!(report.non_sampled_steps, 2);
    assert_eq!(report.actor_samples, 0);
    assert_eq!(report.actor_optimizer_steps, 0);
    assert!(report.critic_optimizer_steps > 0);
    assert!(!report.actor_changed);
    assert_eq!(s.actor(), &actor_before);
    assert!(s.critic().parameters.iter().any(|p| *p != 0.0));
}

#[test]
fn equal_to_reference_gives_zero_advantage_no_op_without_entropy() {
    let mut s = state(0, 0.05, 0.0, 4);
    let mut rng = 5;
    let (a, lp) = sample(&s, CTX_A, &mut rng);
    let e = episode(
        "z",
        0,
        0.4,
        vec![step(90, CTX_A, a, lp, DecisionBehavior::Sampled)],
    );
    let before = s.actor().clone();
    let r = s
        .update(
            std::slice::from_ref(&e),
            &refs(std::slice::from_ref(&e), 0.4),
        )
        .unwrap();
    assert_eq!(r.mean_advantage, 0.0);
    assert!(!r.actor_changed);
    assert_eq!(s.actor(), &before);
}

#[test]
fn advantage_sign_and_clip_direction() {
    for (reward, expect_up) in [(2.0, true), (-2.0, false)] {
        let mut s = state(0, 0.05, 0.0, 4);
        let mut rng = 9;
        let (a, lp) = sample(&s, CTX_A, &mut rng);
        let before = prob(&s, CTX_A, a);
        let e = episode(
            "s",
            0,
            reward,
            vec![step(90, CTX_A, a, lp, DecisionBehavior::Sampled)],
        );
        s.update(
            std::slice::from_ref(&e),
            &refs(std::slice::from_ref(&e), 0.0),
        )
        .unwrap();
        let after = prob(&s, CTX_A, a);
        assert_eq!(after > before, expect_up, "{before}->{after}");
    }
    // Huge reward delta is bounded by advantage_clip and counted.
    let mut s = state(0, 0.05, 0.0, 4);
    let mut rng = 9;
    let (a, lp) = sample(&s, CTX_A, &mut rng);
    let e = episode(
        "c",
        0,
        1.0e5,
        vec![step(90, CTX_A, a, lp, DecisionBehavior::Sampled)],
    );
    let r = s
        .update(
            std::slice::from_ref(&e),
            &refs(std::slice::from_ref(&e), 0.0),
        )
        .unwrap();
    assert_eq!(r.clipped_advantages, 1);
    assert_eq!(r.mean_advantage, 5.0);
}

#[test]
fn checkpoint_resume_reproduces_the_next_update_bit_for_bit() {
    let mut a = state(3, 0.02, 0.01, 16 * 4);
    let mut rng = 21;
    let (e1, c1) = bandit_batch(&a, 0, &mut rng);
    a.update(&e1, &c1).unwrap();
    let json = a.to_json().unwrap();
    let mut b = OpeningPpoState::from_json(&json).unwrap();
    assert_eq!(a, b);
    let (e2, c2) = bandit_batch(&a, 1, &mut rng);
    let ra = a.update(&e2, &c2).unwrap();
    let rb = b.update(&e2, &c2).unwrap();
    assert_eq!(ra, rb);
    assert_eq!(a, b);
    assert_eq!(a.to_json().unwrap(), b.to_json().unwrap());
    assert_eq!(a.updates(), 2);
    assert_eq!(a.budget().completed(), 32);
}

#[test]
fn malformed_checkpoints_refuse() {
    let s = state(0, 0.02, 0.01, 4);
    let json = s.to_json().unwrap();
    assert!(OpeningPpoState::from_json("{").is_err());
    assert!(OpeningPpoState::from_json(&json.replace("ach-opening-ppo-v1", "other")).is_err());
    assert!(OpeningPpoState::from_json(&json.replacen("{", "{\"extra\":1,", 1)).is_err());
    // Truncated optimizer moment vector.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v["actor_optimizer"]["first_moment"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(OpeningPpoState::from_json(&v.to_string()).is_err());
    // Actor head renamed away from the four opening classes.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v["actor"]["action_names"][1] = "armmex".into();
    assert!(OpeningPpoState::from_json(&v.to_string()).is_err());
    // Out-of-bound hyperparameter.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v["config"]["clip"] = 0.9.into();
    assert!(OpeningPpoState::from_json(&v.to_string()).is_err());
}

#[test]
fn hyperparameters_are_bounded() {
    let ok = OpeningPpoConfig::new(CONTRACT);
    ok.validate().unwrap();
    let bad: Vec<Box<dyn Fn(&mut OpeningPpoConfig)>> = vec![
        Box::new(|c| c.clip = 0.0),
        Box::new(|c| c.clip = f32::NAN),
        Box::new(|c| c.entropy_coefficient = 1.0),
        Box::new(|c| c.actor_learning_rate = 1.0),
        Box::new(|c| c.critic_learning_rate = 0.0),
        Box::new(|c| c.max_grad_norm = f32::INFINITY),
        Box::new(|c| c.epochs = 0),
        Box::new(|c| c.epochs = 17),
        Box::new(|c| c.minibatch_size = 0),
        Box::new(|c| c.advantage_scale = 0.0),
        Box::new(|c| c.advantage_clip = 1.0e3),
        Box::new(|c| c.log_prob_tolerance = 0.5),
        Box::new(|c| c.max_episodes_per_update = 1000),
        Box::new(|c| c.max_steps_per_episode = 0),
        Box::new(|c| c.reward_contract = " ".into()),
        Box::new(|c| c.schema = "x".into()),
    ];
    for (i, f) in bad.iter().enumerate() {
        let mut c = ok.clone();
        f(&mut c);
        assert!(c.validate().is_err(), "case {i} accepted");
    }
}

#[test]
fn malformed_models_refuse_at_construction() {
    let inputs = names(&INPUT_NAMES);
    let cfg = OpeningPpoConfig::new(CONTRACT);
    let good_actor =
        DensePolicy::zeroed(FEATURE_SCHEMA, inputs.clone(), names(&ACTION_NAMES), 0).unwrap();
    let good_critic =
        DensePolicy::zeroed(FEATURE_SCHEMA, inputs.clone(), names(&["value"]), 0).unwrap();
    let platoon = DensePolicy::zeroed(
        FEATURE_SCHEMA,
        inputs.clone(),
        names(&["a", "b", "c", "d"]),
        0,
    )
    .unwrap();
    let wrong_schema =
        DensePolicy::zeroed("platoon", inputs.clone(), names(&ACTION_NAMES), 0).unwrap();
    let two_out =
        DensePolicy::zeroed(FEATURE_SCHEMA, inputs.clone(), names(&["value", "x"]), 0).unwrap();
    let other_inputs =
        DensePolicy::zeroed(FEATURE_SCHEMA, names(&["q", "r"]), names(&["value"]), 0).unwrap();
    for (a, c) in [
        (platoon, good_critic.clone()),
        (wrong_schema, good_critic.clone()),
        (good_actor.clone(), two_out),
        (good_actor.clone(), other_inputs),
    ] {
        assert!(OpeningPpoState::new(cfg.clone(), a, c, 4, 1).is_err());
    }
    let mut nan_actor = good_actor.clone();
    nan_actor.parameters[0] = f32::NAN;
    assert!(OpeningPpoState::new(cfg, nan_actor, good_critic, 4, 1).is_err());
}

fn base_pair(s: &OpeningPpoState) -> (OpeningEpisode, ReferenceCache) {
    let mut rng = 1;
    let (a, lp) = sample(s, CTX_A, &mut rng);
    let e = episode(
        "ok",
        s.updates(),
        1.0,
        vec![step(90, CTX_A, a, lp, DecisionBehavior::Sampled)],
    );
    let cache = refs(std::slice::from_ref(&e), 0.5);
    (e, cache)
}

/// Every mutation must be refused and leave the state byte-identical.
#[test]
fn malformed_nonfinite_rejected_or_unresolved_inputs_refuse_atomically() {
    let mut s = state(0, 0.05, 0.01, 8);
    let (good, cache) = base_pair(&s);
    let snapshot = s.clone();
    s.update(std::slice::from_ref(&good), &cache).unwrap();
    let mut s = snapshot.clone();

    type Mutation = Box<dyn Fn(&mut OpeningEpisode)>;
    let cases: Vec<(&str, Mutation)> = vec![
        ("missing reward", Box::new(|e| e.reward = None)),
        ("nan reward", Box::new(|e| e.reward = Some(f64::NAN))),
        ("inf reward", Box::new(|e| e.reward = Some(f64::INFINITY))),
        ("rejected", Box::new(|e| e.rejected_orders = 1)),
        ("unresolved", Box::new(|e| e.unresolved_jobs = 2)),
        ("stale actor", Box::new(|e| e.actor_update_index = 3)),
        ("contract", Box::new(|e| e.reward_contract = "other".into())),
        (
            "feature schema",
            Box::new(|e| e.feature_schema = "platoon".into()),
        ),
        (
            "action names",
            Box::new(|e| e.action_names[1] = "armmex".into()),
        ),
        ("no steps", Box::new(|e| e.steps.clear())),
        (
            "too many steps",
            Box::new(|e| {
                let step = e.steps[0].clone();
                e.steps = (0..129)
                    .map(|i| OpeningStep {
                        tick: 90 * i,
                        ..step.clone()
                    })
                    .collect();
            }),
        ),
        ("zero horizon", Box::new(|e| e.horizon_ticks = 0)),
        ("side mismatch", Box::new(|e| e.steps[0].side = 1)),
        ("tick off interval", Box::new(|e| e.steps[0].tick = 95)),
        ("tick at horizon", Box::new(|e| e.steps[0].tick = 9000)),
        (
            "tick repeats",
            Box::new(|e| {
                let step = e.steps[0].clone();
                e.steps.push(step);
            }),
        ),
        ("input size", Box::new(|e| e.steps[0].inputs.push(0.0))),
        (
            "input nonfinite",
            Box::new(|e| e.steps[0].inputs[0] = f32::NAN),
        ),
        ("defer masked", Box::new(|e| e.steps[0].mask[0] = false)),
        (
            "action masked",
            Box::new(|e| {
                e.steps[0].action = 3;
                e.steps[0].log_probability = -1.0;
            }),
        ),
        ("action range", Box::new(|e| e.steps[0].action = 4)),
        (
            "logprob mismatch",
            Box::new(|e| e.steps[0].log_probability -= 0.5),
        ),
        (
            "logprob positive",
            Box::new(|e| e.steps[0].log_probability = 0.5),
        ),
        (
            "logprob nan",
            Box::new(|e| e.steps[0].log_probability = f32::NAN),
        ),
        (
            "mask changed",
            Box::new(|e| e.steps[0].mask = [true, true, false, false]),
        ),
        (
            "forced non-defer",
            Box::new(|e| {
                e.steps[0].mask = [true, false, false, false];
                e.steps[0].action = 1;
            }),
        ),
    ];
    for (name, mutate) in cases {
        let mut bad = good.clone();
        mutate(&mut bad);
        let err = s
            .update(std::slice::from_ref(&bad), &cache)
            .expect_err(name);
        println!("{name}: {err}");
        assert_eq!(s, snapshot, "{name} mutated state");
    }

    // Reference-side refusals.
    type RefMutation = Box<dyn Fn(&mut PairedReference)>;
    let ref_cases: Vec<(&str, RefMutation)> = vec![
        ("ref missing reward", Box::new(|r| r.reward = None)),
        ("ref nan", Box::new(|r| r.reward = Some(f64::NAN))),
        ("ref rejected", Box::new(|r| r.rejected_orders = 1)),
        ("ref unresolved", Box::new(|r| r.unresolved_jobs = 1)),
        ("ref contract", Box::new(|r| r.reward_contract = "x".into())),
        ("ref horizon", Box::new(|r| r.horizon_ticks = 4500)),
        ("ref interval", Box::new(|r| r.decision_interval_ticks = 45)),
    ];
    for (name, mutate) in ref_cases {
        let mut r = reference_for(&good, 0.5);
        mutate(&mut r);
        let mut c = ReferenceCache::default();
        c.insert(r).unwrap();
        assert!(
            s.update(std::slice::from_ref(&good), &c).is_err(),
            "{name} accepted"
        );
        assert_eq!(s, snapshot, "{name} mutated state");
    }
    // Missing reference and wrong side reference.
    assert!(
        s.update(std::slice::from_ref(&good), &ReferenceCache::default())
            .is_err()
    );
    let mut wrong_side = reference_for(&good, 0.5);
    wrong_side.side = 1;
    let mut c = ReferenceCache::default();
    c.insert(wrong_side).unwrap();
    assert!(s.update(std::slice::from_ref(&good), &c).is_err());
    assert_eq!(s, snapshot);
}

#[test]
fn batch_shape_and_budget_refusals() {
    let mut s = state(0, 0.05, 0.01, 1);
    let (good, cache) = base_pair(&s);
    assert!(s.update(&[], &cache).is_err());
    let dup = good.clone();
    assert!(s.update(&[good.clone(), dup], &cache).is_err()); // duplicate id and over budget
    let snapshot = s.clone();
    s.update(std::slice::from_ref(&good), &cache).unwrap();
    assert_eq!(s.budget().completed(), 1);
    assert_eq!(s.budget().outstanding(), 0);
    // Budget exhausted: neither a new reservation nor an update is allowed.
    assert!(s.budget_mut().reserve(1).is_err());
    let next = episode("next", s.updates(), 1.0, good.steps.clone());
    let c2 = refs(std::slice::from_ref(&next), 0.5);
    let before = s.clone();
    assert!(s.update(std::slice::from_ref(&next), &c2).is_err());
    assert_eq!(s, before);
    assert_ne!(s, snapshot);
    // Failed episodes use outstanding reservations and cannot exceed them.
    let mut t = state(0, 0.05, 0.01, 2);
    t.budget_mut().record_failed(1).unwrap();
    assert_eq!(t.budget().failed(), 1);
    assert!(t.budget_mut().record_failed(2).is_err());
}

#[test]
fn reference_cache_is_idempotent_but_refuses_conflicts() {
    let s = state(0, 0.05, 0.01, 1);
    let (good, _) = base_pair(&s);
    let mut cache = ReferenceCache::default();
    cache.insert(reference_for(&good, 0.5)).unwrap();
    cache.insert(reference_for(&good, 0.5)).unwrap();
    assert_eq!(cache.len(), 1);
    assert!(cache.insert(reference_for(&good, 0.6)).is_err());
    let mut bad = reference_for(&good, 0.5);
    bad.pair_key = "a#b".into();
    assert!(cache.insert(bad).is_err());
    let json = serde_json::to_string(&cache).unwrap();
    assert_eq!(
        serde_json::from_str::<ReferenceCache>(&json).unwrap(),
        cache
    );
}

#[test]
fn critic_regresses_toward_scaled_sampled_reward_on_all_steps() {
    let mut s = state(0, 0.05, 0.0, 400);
    let mut inputs = one_hot(0);
    inputs[1] = 1.;
    let forced = (inputs, [true, false, false, false]);
    for tag in 0..60 {
        let e = episode(
            &format!("v{tag}"),
            tag,
            3.0,
            vec![step(90, forced, 0, 0.0, DecisionBehavior::Sampled)],
        );
        s.update(
            std::slice::from_ref(&e),
            &refs(std::slice::from_ref(&e), 3.0),
        )
        .unwrap();
    }
    let value = s.critic().logits(&forced.0).unwrap()[0];
    assert!((value - 3.0).abs() < 0.5, "critic value {value}");
}
