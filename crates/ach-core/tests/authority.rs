use ach_core::*;
#[test]
fn crossing_and_transfer_keep_one_writer_and_generation() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(1), UnitRole::Combat)
        .unwrap();
    r.insert(UnitId(2), ControllerId(2), UnitRole::Combat)
        .unwrap();
    let old = r.token(UnitId(1)).unwrap();
    r.transfer(UnitId(1), old, ControllerId(2), Tick(3))
        .unwrap();
    let p = CommandProposal {
        id: ProposalId(1),
        owner: old.owner,
        epoch: old.epoch,
        mission: None,
        valid_until: Tick(20),
        command: CoreCommand::CancelOrders { unit: UnitId(1) },
    };
    assert_eq!(r.authorize(&p), Err(CoreError::NotOwner));
    r.remove(UnitId(1));
    assert!(r.token(UnitId((1u64 << 32) | 1)).is_none());
    assert_eq!(r.token(UnitId(2)).unwrap().owner, ControllerId(2));
}
#[test]
fn builder_cannot_join_combat_squad() {
    let mut r = Roster::default();
    assert_eq!(
        r.insert(UnitId(1), ControllerId(10), UnitRole::Builder),
        Err(CoreError::AuthorityViolation)
    );
}

#[test]
fn builder_transfer_to_combat_owner_is_rejected() {
    let mut r = Roster::default();
    r.insert(UnitId(1), ControllerId(3), UnitRole::Builder)
        .unwrap();
    let token = r.token(UnitId(1)).unwrap();
    assert!(
        r.transfer(UnitId(1), token, ControllerId(11), Tick(2))
            .is_err()
    );
}
