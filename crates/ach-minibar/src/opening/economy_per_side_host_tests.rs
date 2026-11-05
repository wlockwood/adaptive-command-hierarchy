//! Actual host construction and preparation only. No World is constructed.
use super::*;

fn config() -> OpeningConfig {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bar-opening/expansion/open-rolling.json");
    let mut config: OpeningConfig = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config.resolve_paths(path.parent().unwrap());
    config.continued_production = false;
    config
}

#[test]
fn prepared_hosts_resolve_only_their_own_economy_and_keep_fixed_opponent_queue() {
    for risk in [false, true] {
        let mut config = config();
        let mut selected = config.adaptive_economy.take().unwrap();
        selected.risk_priced_continuation = risk;
        selected.observed_expansion_sites = true;
        config.adaptive_economy_per_side = Some([Some(selected), None]);
        let prepared = crate::opening::prepare_opening(&config).unwrap();
        let siting = Arc::new(crate::opening::DefenseSiting::new(
            prepared.map.clone(),
            prepared.catalog.clone(),
        ));
        let own = OpeningHost::from_prepared(
            0,
            &prepared.effective,
            Arc::new(BTreeMap::new()),
            siting.clone(),
            &prepared.preview().sides[0],
            prepared.host_wind(),
        )
        .unwrap();
        let foe = OpeningHost::from_prepared(
            1,
            &prepared.effective,
            Arc::new(BTreeMap::new()),
            siting,
            &prepared.preview().sides[1],
            prepared.host_wind(),
        )
        .unwrap();
        let economic = own
            .economic
            .as_ref()
            .expect("candidate must have its selected config");
        assert_eq!(economic.risk_priced_continuation, risk);
        assert!(economic.observed_expansion_sites);
        assert!(
            foe.economic.is_none(),
            "fixed opponent cannot inherit candidate adaptive work"
        );
        assert_eq!(
            serde_json::to_value(&foe.plans).unwrap(),
            serde_json::to_value(&prepared.preview().sides[1].host_jobs).unwrap()
        );
        assert_eq!(
            foe.initial_plan_len,
            prepared.preview().sides[1].required_initial_jobs
        );
        assert_eq!(
            own.scheduling, config.builder_scheduling,
            "scoped mode must not globally rewrite scheduling"
        );
        assert_eq!(foe.scheduling, config.builder_scheduling);
    }
}

#[test]
fn legacy_global_economy_still_constructs_both_adaptive_hosts() {
    let config = config();
    let prepared = crate::opening::prepare_opening(&config).unwrap();
    let siting = Arc::new(crate::opening::DefenseSiting::new(
        prepared.map.clone(),
        prepared.catalog.clone(),
    ));
    for side in 0..2 {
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
            serde_json::to_value(host.economic).unwrap(),
            serde_json::to_value(&config.adaptive_economy).unwrap()
        );
    }
}
