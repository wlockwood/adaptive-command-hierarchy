//! Host capability flag is not an executor. No World.
use ach_core::*;
use ach_core::team::{rescue_parent::RescueParentConfig,rescue_ledger::EnforceableBudgets};
#[test]
fn host_refuses_every_claimed_loss_budget_executor_dimension() {
    for (metal,energy) in [(true,false),(false,true),(true,true)] {
        let cfg=serde_json::from_value(serde_json::json!({"mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted"})).unwrap();
        let mut bot=HierarchyBot::new(cfg).unwrap();
        assert_eq!(bot.enable_rescue_parent(RescueParentConfig {enforceable:EnforceableBudgets {metal,energy},..Default::default()}),Err(CoreError::UnsupportedConstraint));
        assert!(bot.rescue_parent().is_none());
    }
}
