use ach_core::{ResourceAmount,opening_policy::bounded_demand};
#[test]
fn short_jobs_never_reserve_more_than_their_remaining_cost_in_the_window() {
    let radar=bounded_demand(ResourceAmount::new(60.0,630.0),3.8,8.0).unwrap();
    assert_eq!(radar,ResourceAmount::new(7.5,78.75));
    let long=bounded_demand(ResourceAmount::new(110.0,1600.0),23.0,8.0).unwrap();
    assert!((long.energy-1600.0/23.0).abs()<1e-9);
    assert!(bounded_demand(ResourceAmount::new(-1.0,0.0),1.0,8.0).is_err());
    assert!(bounded_demand(ResourceAmount::new(1.0,0.0),0.0,0.0).is_err());
}
