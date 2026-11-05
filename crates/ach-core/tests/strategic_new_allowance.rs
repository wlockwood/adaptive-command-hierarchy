use ach_core::{strategic_opening::*, *};
fn amount(n: f64) -> ResourceAmount {
    ResourceAmount::new(n, n)
}
fn input(tick: u64) -> StrategicInput {
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(9000),
        stocks: amount(100.),
        net_energy_flow: 10.,
        lifetime_limit: amount(1000.),
        lifetime_used: amount(200.),
        baseline_charge: Some(amount(200.)),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: true,
        bootstrap_economy: None,
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: true,
        urgent_defense: false,
        anonymous_contacts: 0,
    }
}
fn controller() -> StrategicController {
    StrategicController::new(StrategicOpeningConfig::default()).unwrap()
}

#[test]
fn unknown_feedback_blocks_new_allowance_even_while_the_old_intent_is_valid() {
    let mut c = controller();
    let original = c.decide(input(0)).unwrap().intent.unwrap();
    assert!(
        c.available_new_allowance(MacroCategory::Military, Tick(0))
            .is_some()
    );
    let mut unknown = input(1);
    unknown.defense_shortfall = None;
    let deferred = c.decide(unknown).unwrap();
    assert_eq!(deferred.reason, StrategicReason::UnknownFeedback);
    assert_eq!(c.intent(), Some(&original));
    assert!(original.validate(Tick(1)).is_ok());
    assert!(matches!(
        c.check_admission(JobId(1), MacroCategory::Military, amount(1.), Tick(1)),
        AdmissionOutcome::Deferred {
            reason: AdmissionReason::UnknownFeedback
        }
    ));
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(1)),
        None
    );
    assert_eq!(c.intent(), Some(&original));
}
#[test]
fn allowance_reuses_stale_expired_and_no_intent_guards_without_renewing() {
    let mut c = controller();
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(0)),
        None
    );
    let intent = c.decide(input(0)).unwrap().intent.unwrap();
    assert!(
        c.available_new_allowance(MacroCategory::Military, Tick(149))
            .is_some()
    );
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(150)),
        None
    );
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, intent.valid_until),
        None
    );
    assert_eq!(c.intent(), Some(&intent));
}
#[test]
fn actual_admission_charge_reduces_allowance_and_block_does_not_cancel_existing_job() {
    let mut c = controller();
    c.decide(input(0)).unwrap();
    let cost = amount(50.);
    let initial = c
        .available_new_allowance(MacroCategory::Military, Tick(0))
        .unwrap();
    assert!(
        c.admit(JobId(1), MacroCategory::Military, cost, Tick(0))
            .allowed()
    );
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(0)),
        Some(initial.minus(cost))
    );
    let mut unknown = input(1);
    unknown.category_charges = Some(c.current_charges());
    unknown.lifetime_used = amount(250.);
    unknown.raid_shortfall = None;
    c.decide(unknown).unwrap();
    assert_eq!(
        c.available_new_allowance(MacroCategory::Military, Tick(1)),
        None
    );
    assert!(matches!(
        c.check_admission(JobId(1), MacroCategory::Military, cost, Tick(1)),
        AdmissionOutcome::AlreadyAdmitted { .. }
    ));
    assert_eq!(c.current_charges().military, cost);
}
