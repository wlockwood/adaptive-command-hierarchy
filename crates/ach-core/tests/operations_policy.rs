use ach_core::capability_supply::Capability;
use ach_core::operations_policy::{
    ACTION_COUNT, ACTION_DEFEND_SECONDARY, ACTION_DEFEND_URGENT, ACTION_DEFER, ACTION_NAMES,
    ACTION_RAID_PRIMARY, ACTION_RECON, FEATURE_COUNT, INPUT_NAMES, OPERATIONS_POLICY_SCHEMA,
    OperationsPolicyContext, OperationsRng, action_mask, baseline_action, baseline_decision,
    decide_operations_action, identity_model, new_model, operations_features, resolve_slots,
    validate_model, zeroed_model,
};
use ach_core::operations_ranking::{
    ObjectiveCandidate, ObjectiveId, ObjectiveKind, RankingConfig,
};
use ach_core::platoon_policy::PolicyBehavior;
use ach_core::{Tick, UnitId};
use std::collections::BTreeSet;

#[allow(clippy::too_many_arguments)]
fn candidate(
    id: u64,
    kind: ObjectiveKind,
    value: f64,
    urgency: u8,
    required_force: f64,
    matched: Vec<Capability>,
    route_feasible: Option<bool>,
    known_enemy: bool,
) -> ObjectiveCandidate {
    let required_capabilities = match kind {
        ObjectiveKind::Recon => vec![Capability::Recon],
        ObjectiveKind::Defer => vec![],
        _ => vec![Capability::GroundCombat],
    };
    ObjectiveCandidate {
        id: ObjectiveId(id),
        kind,
        strategic_value: value,
        critical_defense_urgency: urgency,
        protected_asset: (kind == ObjectiveKind::DefendAsset).then_some(UnitId(id)),
        deadline: Tick(9_000),
        required_force_value: required_force,
        required_capabilities,
        matched_capabilities: matched,
        travel_eta_seconds: route_feasible.filter(|b| *b).map(|_| 10.0),
        delivery_eta_seconds: Some(5.0),
        route_known_feasible: route_feasible,
        enemy_identity_known: known_enemy,
        known_threat_value: if known_enemy { 100.0 } else { 0.0 },
        abandonment_cost: 0.0,
    }
}

fn base_ctx() -> OperationsPolicyContext {
    OperationsPolicyContext {
        tick: Tick(300),
        horizon_ticks: 9_000,
        available_force_value: 500.0,
        defense_priority: 120,
        raid_priority: 180,
        active_defend_missions: 1,
        active_raid_present: false,
        pending_supply_requests: 0,
        recent_delivery_arrived: false,
        recent_report_at_risk: false,
        anonymous_or_stale_contacts: 0,
        producible_capabilities: [Capability::GroundCombat].into_iter().collect(),
        candidates: vec![
            candidate(
                10,
                ObjectiveKind::DefendAsset,
                800.0,
                0,
                300.0,
                vec![Capability::GroundCombat],
                Some(true),
                true,
            ),
            candidate(
                11,
                ObjectiveKind::DefendAsset,
                600.0,
                0,
                300.0,
                vec![Capability::GroundCombat],
                Some(true),
                true,
            ),
            candidate(
                20,
                ObjectiveKind::Raid,
                1000.0,
                0,
                300.0,
                vec![Capability::GroundCombat],
                Some(true),
                true,
            ),
            candidate(
                30,
                ObjectiveKind::Recon,
                400.0,
                0,
                0.0,
                vec![Capability::Recon],
                Some(true),
                false,
            ),
        ],
        ranking_config: RankingConfig::default(),
    }
}

#[test]
fn features_are_bounded_and_permutation_invariant() {
    let ctx = base_ctx();
    let f = operations_features(&ctx).unwrap();
    assert_eq!(f.len(), FEATURE_COUNT);
    assert!(f.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    assert_eq!(INPUT_NAMES.len(), FEATURE_COUNT);
    assert_eq!(ACTION_NAMES.len(), ACTION_COUNT);

    let mut permuted = ctx.clone();
    permuted.candidates.reverse();
    assert_eq!(operations_features(&permuted).unwrap(), f);
    assert_eq!(action_mask(&permuted).unwrap(), action_mask(&ctx).unwrap());
    assert_eq!(
        baseline_action(&permuted).unwrap(),
        baseline_action(&ctx).unwrap()
    );
}

#[test]
fn mask_distinguishes_actionable_producible_and_unproducible_candidates() {
    let mut ctx = base_ctx();
    let mask_all = action_mask(&ctx).unwrap();
    assert_eq!(mask_all, [true, true, true, true, true]);

    // Blocked route disables that slot; unproducible shortfall disables slots without capability.
    ctx.candidates[2].route_known_feasible = Some(false);
    ctx.candidates[0].matched_capabilities.clear();
    ctx.candidates[1].required_force_value = 900.0;
    let mask_prod = action_mask(&ctx).unwrap();
    // Defend slots remain legal because GroundCombat is producible and ETA fits deadline.
    assert!(mask_prod[ACTION_DEFER]);
    assert!(mask_prod[ACTION_DEFEND_URGENT]);
    assert!(mask_prod[ACTION_DEFEND_SECONDARY]);
    assert!(!mask_prod[ACTION_RAID_PRIMARY]);
    assert!(mask_prod[ACTION_RECON]);

    // Removing producibility turns shortfalls into illegal slots (forced to defer if recon absent).
    ctx.producible_capabilities.clear();
    ctx.candidates.pop(); // remove recon
    let mask_forced = action_mask(&ctx).unwrap();
    assert_eq!(mask_forced, [true, false, false, false, false]);
    let dec = baseline_decision(&ctx).unwrap();
    assert!(dec.forced());
    assert!(!dec.actor_eligible());
    assert_eq!(dec.action, ACTION_DEFER);
    assert_eq!(dec.log_probability, 0.0);
}

#[test]
fn identity_model_reproduces_baseline_and_prefers_recon_on_anonymous_contacts() {
    let id = identity_model().unwrap();
    validate_model(&id).unwrap();
    assert_eq!(id.feature_schema, OPERATIONS_POLICY_SCHEMA);

    // 1. Urgent defense takes priority over raid when asset under active urgency.
    let mut urgent = base_ctx();
    urgent.candidates[0].critical_defense_urgency = 2;
    let mut rng = OperationsRng::new(7);
    let dec_urgent = decide_operations_action(&id, &urgent, PolicyBehavior::Greedy, &mut rng).unwrap();
    assert_eq!(dec_urgent.action, ACTION_DEFEND_URGENT);
    assert_eq!(dec_urgent.selected_objective, Some(ObjectiveId(10)));

    // 2. Radar-only / anonymous contact with no legal raid prefers recon.
    let mut anon = base_ctx();
    anon.candidates.retain(|c| c.kind == ObjectiveKind::Recon);
    anon.candidates[0].strategic_value = 50.0;
    anon.candidates[0].route_known_feasible = None; // high uncertainty penalty lowers net_score <= 0.05
    anon.anonymous_or_stale_contacts = 1;
    let dec_anon = decide_operations_action(&id, &anon, PolicyBehavior::Greedy, &mut rng).unwrap();
    assert_eq!(dec_anon.action, ACTION_RECON);
    assert_eq!(dec_anon.selected_objective, Some(ObjectiveId(30)));

    // 3. Normal highest-net-score raid when defense is not urgent.
    let dec_raid = decide_operations_action(&id, &base_ctx(), PolicyBehavior::Greedy, &mut rng).unwrap();
    assert_eq!(dec_raid.action, ACTION_RAID_PRIMARY);
    assert_eq!(dec_raid.selected_objective, Some(ObjectiveId(20)));
}

#[test]
fn new_model_and_zeroed_model_validate_and_reject_wrong_schema() {
    let m0 = zeroed_model(0).unwrap();
    let m32 = new_model(32, 42).unwrap();
    validate_model(&m0).unwrap();
    validate_model(&m32).unwrap();

    let mut bad = m32.clone();
    bad.feature_schema = "wrong-schema".into();
    assert!(validate_model(&bad).is_err());

    let (slots, _, _) = resolve_slots(&base_ctx()).unwrap();
    assert_eq!(slots[0].as_ref().unwrap().id, ObjectiveId(10));
    assert_eq!(slots[1].as_ref().unwrap().id, ObjectiveId(11));
    assert_eq!(slots[2].as_ref().unwrap().id, ObjectiveId(20));
    assert_eq!(slots[3].as_ref().unwrap().id, ObjectiveId(30));

    let slot_summaries = ach_core::operations_policy::slot_candidates(&base_ctx()).unwrap();
    assert_eq!(slot_summaries[0].as_ref().unwrap().objective, ObjectiveId(10));
    assert_eq!(slot_summaries[2].as_ref().unwrap().objective, ObjectiveId(20));

    let mut rng = OperationsRng::new(99);
    let sampled = decide_operations_action(&m32, &base_ctx(), PolicyBehavior::Sampled, &mut rng).unwrap();
    assert!(sampled.ppo_eligible());
    assert!(sampled.validate().is_ok());

    // Hidden-world independence: OperationsPolicyContext contains only actor-legal facts,
    // and identical contexts produce bit-exact features and decisions.
    let ctx_a = base_ctx();
    let ctx_b = ctx_a.clone();
    assert_eq!(operations_features(&ctx_a).unwrap(), operations_features(&ctx_b).unwrap());
    let mut r1 = OperationsRng::new(5);
    let mut r2 = OperationsRng::new(5);
    assert_eq!(
        decide_operations_action(&m32, &ctx_a, PolicyBehavior::Sampled, &mut r1).unwrap(),
        decide_operations_action(&m32, &ctx_b, PolicyBehavior::Sampled, &mut r2).unwrap()
    );
    let _unused: BTreeSet<Capability> = BTreeSet::new();
}
