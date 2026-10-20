use ach_core::*;
#[test]
fn standing_envelope_prevents_double_spend_and_double_release() {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: ResourceAmount::new(100.0, 200.0),
        expires: Tick(90),
    })
    .unwrap();
    let req = ReservationRequest {
        id: ReservationId(1),
        authorization: AuthorizationId(1),
        owner: ControllerId(3),
        amount: ResourceAmount::new(60.0, 100.0),
    };
    let id = l.reserve(req.clone(), Tick(0)).unwrap();
    let mut next = req;
    next.id = ReservationId(2);
    assert_eq!(l.reserve(next, Tick(0)), Err(CoreError::BudgetUnavailable));
    l.commit(id, Tick(1)).unwrap();
    l.record_spend(id, ResourceAmount::new(20.0, 30.0)).unwrap();
    assert_eq!(l.cancel(id).unwrap(), ResourceAmount::new(40.0, 70.0));
    assert_eq!(l.cancel(id).unwrap(), ResourceAmount::default());
    assert_eq!(l.used(AuthorizationId(1)), ResourceAmount::new(20.0, 30.0));
}
#[test]
fn expired_envelope_does_not_erase_committed_spend() {
    let mut l = BudgetLedger::default();
    l.grant(Authorization {
        id: AuthorizationId(1),
        limit: ResourceAmount::new(100.0, 100.0),
        expires: Tick(3),
    })
    .unwrap();
    let req = ReservationRequest {
        id: ReservationId(1),
        authorization: AuthorizationId(1),
        owner: ControllerId(3),
        amount: ResourceAmount::new(20.0, 20.0),
    };
    let id = l.reserve(req, Tick(1)).unwrap();
    l.commit(id, Tick(2)).unwrap();
    l.record_spend(id, ResourceAmount::new(20.0, 20.0)).unwrap();
    assert_eq!(l.used(AuthorizationId(1)), ResourceAmount::new(20.0, 20.0));
    assert_eq!(
        l.reserve(
            ReservationRequest {
                id: ReservationId(2),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: ResourceAmount::new(1.0, 1.0)
            },
            Tick(3)
        ),
        Err(CoreError::Expired)
    );
}
