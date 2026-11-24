//! Actual settled provider from original captured53 facts; no injected sites,
//! supplied destination/ACK, World, process, future vacancy or token transfer.
use ach_core::{armed_refuge::*, *};
use serde_json::Value;
use std::collections::BTreeMap;

fn fixtures() -> (Value, Value) {
    (
        serde_json::from_str(include_str!("fixtures/refuge-roadmap-53-v1.json")).unwrap(),
        serde_json::from_str(include_str!("fixtures/refuge-station-ownership-53-v1.json")).unwrap(),
    )
}

#[test]
fn settled_provider_repairs_original53_peer_cells_before_destination_admission() {
    let (source, metadata) = fixtures();
    let snapshot: ActorSnapshot = serde_json::from_value(source["snapshot"].clone()).unwrap();
    snapshot.validate().unwrap();
    let original_snapshot = serde_json::to_value(&snapshot).unwrap();
    let ids: Vec<UnitId> = serde_json::from_value(source["cohort"].clone()).unwrap();
    let config: BotConfig = serde_json::from_value(metadata["config"].clone()).unwrap();
    let readiness: Vec<ReadinessFact> = metadata["readiness"]
        .as_array().unwrap().iter().map(|r| ReadinessFact {
            unit: UnitId(r["unit"].as_u64().unwrap()), definition: "armhlt".into(),
            weapon: r["weapon"].as_u64().unwrap() as usize,
            observed_at: Tick(r["observed_at"].as_u64().unwrap()),
            expires: Tick(r["expires"].as_u64().unwrap()), ready: r["ready"].as_bool().unwrap(),
        }).collect();
    let table = ArmedDefinitionTable {
        catalog_sha256: "5d9cd6db075042f033839e21b1f44f7410297ce3c37f7b79eea6d43aff489040".into(),
        definitions: BTreeMap::from([("armhlt".into(), vec![DefinitionWeapon { index: 0, range: 620. }])]),
    };
    let intake = team::refuge_intake::RefugeIntake::from_owned_support_settled(
        &snapshot, &table, &ids, &readiness, 96., 30, 256,
    ).unwrap();
    let mut bot = HierarchyBot::new(config).unwrap();
    bot.enable_refuge_settlement_destinations(Default::default(), true).unwrap();
    let step = bot.step_with_refuge(&snapshot, &AdapterFeedback::default(), &intake).unwrap();
    let evaluated = bot.refuge_evaluation()
        .or_else(|| bot.refuge_acknowledged_evaluation().map(|e| &e.evaluation)).unwrap();
    assert_eq!(evaluated.request.withdrawing, ids);
    assert_eq!(evaluated.request.sites.len(), 8);
    for (actual, expected) in evaluated.request.sites.iter().zip(source["sites"].as_array().unwrap()) {
        assert_eq!(actual.support.0, expected["support"].as_u64().unwrap());
        assert_eq!(actual.arrival, serde_json::from_value::<Region>(expected["arrival"].clone()).unwrap());
        for (station, retained) in actual.stations.iter().zip(expected["stations"].as_array().unwrap()) {
            assert_eq!(station.unit.0, retained["unit"].as_u64().unwrap());
            assert_eq!(station.position, serde_json::from_value::<Point2>(retained["position"].clone()).unwrap(),
                "ordinary opt-in provider must generate this goal binding; do not inject retained sites");
            let own = snapshot.own(station.unit).unwrap();
            assert_eq!(station.radius, snapshot.profiles[&own.definition].combat.radius);
        }
    }
    let complete: Vec<_> = evaluated.route_diagnostics.iter()
        .filter(|d| d.route == RefugeRoute::KnownClear).map(|d| d.support).collect();
    assert_eq!(complete, vec![UnitId(4294967351), UnitId(4294967352)]);
    assert_eq!(evaluated.route.as_ref().unwrap().units.len(), 53);
    assert!(evaluated.budget.queries <= 256 && evaluated.budget.local_candidate_paths <= 8192
        && evaluated.budget.local_segment_checks <= 24576);
    assert!(matches!(step.decision.mission.as_ref().unwrap().success,
        SuccessCondition::SettleFormation { .. }));
    assert_eq!(step.decision.mission.as_ref().unwrap().deadline, Tick(1740));
    assert_eq!(step.decision.mission.as_ref().unwrap().expires, Tick(1800));
    assert_eq!(serde_json::to_value(&snapshot).unwrap(), original_snapshot);
    // Separate native ownership metadata is never passed to the assignment
    // helper. Check the real source dispatcher retains its original owners.
    for row in metadata["original_ownership"].as_array().unwrap() {
        let uid = row["unit"].as_u64().unwrap();
        let observed = step.decision.ownership.iter().find(|r| r.unit.0 == uid).unwrap();
        assert_eq!(observed.owner.0, row["owner"].as_u64().unwrap());
        assert_eq!(observed.epoch, row["epoch"].as_u64().unwrap());
    }
}
