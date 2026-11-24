use super::*;
#[path="refuge_native53_facts_v1.rs"]
mod facts;

#[test]
fn native53_storage_actual_snapshot_preserves_original_finite_refusal() {
    let (s, o, value) = facts::storage();
    assert_eq!(s.tick, Tick(1737));
    assert_eq!(s.units.len(), 61);
    assert!(s.contacts.is_empty());
    for row in value["actual_navigation"].as_array().unwrap() {
        assert_eq!(row["reason"], "roadmap_storage_budget_unknown");
    }
    let (mut paths, mut legs) = (8192, 24576);
    let mut discovery = DiscoveryBudget::default();
    let result = Roadmap::build(&s, o.region, 15.5, &mut paths, &mut legs, &mut discovery);
    assert!(matches!(result, Err(LocalDetourFailure::DiscoveryStorage)));
    assert!(discovery.used() > 0 && discovery.used() <= MAX_ROUTE_DISCOVERY_OPERATIONS);
    assert!(discovery.peak_scratch_bytes() <= SCRATCH_BYTES);
    eprintln!("ACTUAL_NATIVE53_STORAGE operations={} remaining_paths={} remaining_legs={}; source geometry replay only", discovery.used(), paths, legs);
}

#[test]
fn native53_storage_goal_directed_fallback_readmits_both_remaining_members() {
    let (s, o, _) = facts::storage();
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else { panic!() };
    let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
    let guard = RouteMovementGuard::default();
    let mut ledger = RefugeNavigationLedger::default();
    for id in [UnitId(4294967322), UnitId(4294967323)] {
        let p = stations.iter().find(|p| p.unit == id).unwrap();
        let token = OwnershipToken { owner: ControllerId(12), epoch: 1 };
        let waypoint = ledger.waypoint(&terrain, &s, &o, p, token, &guard);
        let report = ledger.reports.iter().find(|(unit, _)| **unit == id).unwrap().1;
        assert!(waypoint.is_some(), "actual native1737 {} remains {}; propose within existing caps, never bypass admission", id.0, report.reason);
        let mut path = vec![s.own(id).unwrap().position];
        path.extend_from_slice(&report.remaining);
        assert!(path.len() <= MAX_ROADMAP_POINTS);
        let context = Context::new(&terrain, &s, &o, p, &guard).unwrap();
        assert!(context.admit_roadmap(&path, &mut Work::default()));
    }
    assert!(ledger.discovery.used() <= MAX_DISCOVERY_OPERATIONS);
    assert!(ledger.discovery.peak_scratch_bytes() <= SCRATCH_BYTES);
    assert!(ledger.charged_paths <= 8192 && ledger.charged_segments <= 24576);
}

#[test]
fn native53_storage_no_fallback_renews_exhausted_shared_discovery() {
    let (s, o, _) = facts::storage();
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else { panic!() };
    let p = stations.iter().find(|p| p.unit == UnitId(4294967322)).unwrap();
    let terrain = s.known_terrain.as_ref().unwrap().service().unwrap();
    let mut ledger = RefugeNavigationLedger::default();
    ledger.discovery_tick = Some(s.tick);
    ledger.discovery = DiscoveryBudget::with_limit(0);
    let result = ledger.waypoint(&terrain, &s, &o, p, OwnershipToken { owner: ControllerId(12), epoch: 1 }, &Default::default());
    assert!(result.is_none());
    assert_eq!(ledger.discovery.used(), 0);
    assert_eq!(ledger.discovery.remaining(), 0);
}
