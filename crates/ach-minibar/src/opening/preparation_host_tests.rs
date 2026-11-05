//! Host-only equivalence; no native World is constructed or stepped.
use super::*;

#[test]
fn prepared_host_consumes_exact_queue_count_and_cached_wind() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    let prepared = crate::opening::prepare_opening(&config).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    for side in 0..2 {
        let old = OpeningHost::new(
            side as u8,
            &prepared.effective,
            Arc::new(BTreeMap::new()),
            siting.clone(),
        )
        .unwrap();
        let host = OpeningHost::from_prepared(
            side as u8,
            &prepared.effective,
            Arc::new(BTreeMap::new()),
            siting.clone(),
            &prepared.preview().sides[side],
            prepared.host_wind(),
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&old.plans).unwrap(),
            serde_json::to_value(&host.plans).unwrap()
        );
        assert_eq!(old.initial_plan_len, host.initial_plan_len);
        assert_eq!(
            host.initial_plan_len,
            prepared.preview().sides[side].required_initial_jobs
        );
        assert_eq!(old.wind_allowed, host.wind_allowed);
        assert_eq!(old.expected_wind, host.expected_wind);
    }
}
