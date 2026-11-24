use ach_core::capability_supply::Capability;
use ach_core::operations_ranking::{
    Actionability, MAX_CANDIDATE_OBJECTIVES, ObjectiveCandidate, ObjectiveId, ObjectiveKind,
    RankingConfig, RankingInput, UnactionableReason, rank_objectives,
};
use ach_core::{CoreError, Tick, UnitId};

fn base_cand(id: u64, kind: ObjectiveKind, value: f64, deadline: u64) -> ObjectiveCandidate {
    ObjectiveCandidate {
        id: ObjectiveId(id),
        kind,
        strategic_value: value,
        critical_defense_urgency: 0,
        protected_asset: None,
        deadline: Tick(deadline),
        required_force_value: 200.0,
        required_capabilities: vec![Capability::GroundCombat],
        matched_capabilities: vec![Capability::GroundCombat],
        travel_eta_seconds: Some(4.0),
        delivery_eta_seconds: Some(0.0),
        route_known_feasible: Some(true),
        enemy_identity_known: true,
        known_threat_value: 100.0,
        abandonment_cost: 0.0,
    }
}

#[test]
fn permutation_invariance_and_deterministic_ties() {
    let cfg = RankingConfig::default();
    let a = base_cand(1, ObjectiveKind::Raid, 400.0, 900);
    let mut b = base_cand(2, ObjectiveKind::Raid, 400.0, 900);
    b.id = ObjectiveId(2);
    let mut c = base_cand(3, ObjectiveKind::Recon, 400.0, 600); // Tighter deadline!
    c.id = ObjectiveId(3);
    let d = base_cand(99, ObjectiveKind::Defer, 0.0, 9000);

    let r1 = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 500.0,
            candidates: vec![a.clone(), b.clone(), c.clone(), d.clone()],
        },
    )
    .unwrap();

    // Reverse permutation must yield identical rank order & scores.
    let r2 = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 500.0,
            candidates: vec![d, c, b, a],
        },
    )
    .unwrap();

    assert_eq!(r1.ranked, r2.ranked);
    // Objective 3 wins on tighter deadline urgency bonus; ties between 1 and 2 break deterministically by ObjectiveId.
    assert_eq!(r1.top_actionable, Some(ObjectiveId(3)));
    let pos1 = r1
        .ranked
        .iter()
        .position(|r| r.id == ObjectiveId(1))
        .unwrap();
    let pos2 = r1
        .ranked
        .iter()
        .position(|r| r.id == ObjectiveId(2))
        .unwrap();
    assert!(pos1 < pos2, "deterministic lower ID tie-break");
}

#[test]
fn critical_defended_asset_beats_irrelevant_high_ground_and_routine_raid() {
    let cfg = RankingConfig::default();

    let mut defend = base_cand(10, ObjectiveKind::DefendAsset, 150.0, 1200);
    defend.critical_defense_urgency = 3;
    defend.protected_asset = Some(UnitId(888));

    // Tempting irrelevant high ground has zero strategic theater value!
    let mut high_ground = base_cand(11, ObjectiveKind::Raid, 0.0, 1500);
    high_ground.travel_eta_seconds = Some(1.0);
    high_ground.known_threat_value = 0.0;

    let routine_raid = base_cand(12, ObjectiveKind::Raid, 300.0, 1200);

    let report = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 400.0,
            candidates: vec![high_ground, routine_raid, defend],
        },
    )
    .unwrap();

    assert_eq!(report.top_actionable, Some(ObjectiveId(10)));
    let hg = report
        .ranked
        .iter()
        .find(|r| r.id == ObjectiveId(11))
        .unwrap();
    assert_eq!(
        hg.actionability,
        Actionability::Unactionable(UnactionableReason::IrrelevantSector)
    );
}

#[test]
fn impossible_deadlines_and_scarce_forces_surface_unmet_needs_and_defer() {
    let cfg = RankingConfig::default();

    let mut late = base_cand(20, ObjectiveKind::Raid, 800.0, 120); // 3s remaining vs 8s ETA -> impossible
    late.travel_eta_seconds = Some(8.0);

    let mut scarce = base_cand(21, ObjectiveKind::DefendAsset, 900.0, 3000);
    scarce.required_force_value = 600.0;
    scarce.required_capabilities = vec![Capability::GroundCombat, Capability::AntiAir];
    scarce.matched_capabilities = vec![Capability::GroundCombat];

    let defer = base_cand(22, ObjectiveKind::Defer, 0.0, 9000);

    let report = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 250.0, // scarce (< 600.0)
            candidates: vec![late, scarce, defer],
        },
    )
    .unwrap();

    assert!(report.recommended_defer);
    assert_eq!(report.top_actionable, None);

    let r_late = report
        .ranked
        .iter()
        .find(|r| r.id == ObjectiveId(20))
        .unwrap();
    assert_eq!(
        r_late.actionability,
        Actionability::Unactionable(UnactionableReason::ImpossibleDeadline)
    );

    let r_scarce = report
        .ranked
        .iter()
        .find(|r| r.id == ObjectiveId(21))
        .unwrap();
    assert_eq!(
        r_scarce.actionability,
        Actionability::Unactionable(UnactionableReason::MissingCapability)
    );
    let need = r_scarce.unmet_need.as_ref().unwrap();
    assert_eq!(need.missing_capabilities, vec![Capability::AntiAir]);
    assert!((need.unmet_force_value - 350.0).abs() < 1e-6);
}

#[test]
fn unknown_enemy_and_unknown_route_never_collapse_to_zero_threat_or_instant_eta() {
    let cfg = RankingConfig::default();

    let mut unknown = base_cand(30, ObjectiveKind::Raid, 300.0, 4000);
    unknown.enemy_identity_known = false;
    unknown.known_threat_value = 0.0; // Unidentified echo -> MUST NOT be zero threat!
    unknown.route_known_feasible = None; // Unknown route -> MUST NOT be 0.0s ETA!
    unknown.travel_eta_seconds = None;

    let report = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 200.0,
            candidates: vec![unknown],
        },
    )
    .unwrap();

    let r = &report.ranked[0];
    assert!(
        r.effective_threat_value >= cfg.unknown_enemy_threat_floor,
        "unknown enemy never yields zero threat"
    );
    assert!(
        r.effective_eta_seconds >= cfg.unknown_route_travel_seconds,
        "unknown route never yields instant 0s delivery"
    );
    assert!(r.uncertainty_penalty > 0.0);
}

#[test]
fn unknown_delivery_eta_can_make_a_known_route_miss_its_deadline() {
    let cfg = RankingConfig::default();
    let immediate = base_cand(40, ObjectiveKind::Raid, 400.0, 630);
    let mut unknown = immediate.clone();
    unknown.id = ObjectiveId(41);
    unknown.delivery_eta_seconds = None;

    let report = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 300.0,
            candidates: vec![unknown, immediate],
        },
    )
    .unwrap();

    assert_eq!(report.top_actionable, Some(ObjectiveId(40)));
    let unknown = &report.ranked[1];
    assert_eq!(unknown.id, ObjectiveId(41));
    assert_eq!(
        unknown.effective_eta_seconds,
        4.0 + cfg.unknown_route_travel_seconds
    );
    assert!(unknown.uncertainty_penalty > 0.0);
    assert_eq!(
        unknown.actionability,
        Actionability::Unactionable(UnactionableReason::ImpossibleDeadline)
    );
}

#[test]
fn excessive_candidate_count_rejects_bounded_input() {
    let cfg = RankingConfig::default();
    let too_many: Vec<_> = (1..=(MAX_CANDIDATE_OBJECTIVES as u64 + 1))
        .map(|i| base_cand(i, ObjectiveKind::Recon, 100.0, 2000))
        .collect();
    let err = rank_objectives(
        &cfg,
        &RankingInput {
            now: Tick(30),
            available_force_value: 300.0,
            candidates: too_many,
        },
    )
    .unwrap_err();
    assert_eq!(err, CoreError::InvalidInput);
}
