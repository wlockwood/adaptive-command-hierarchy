use ach_core::team::{AssignmentTransfer, ControllerIds, ProposalIds, TeamAssignments};
use ach_core::*;
use std::collections::BTreeSet;

const RESERVE: ControllerId = ControllerId(1024);
const FIRST: ControllerId = ControllerId(1025);
const SECOND: ControllerId = ControllerId(1026);
const A: PlatoonId = PlatoonId(1);
const B: PlatoonId = PlatoonId(2);
const UNIT: UnitId = UnitId(17);

fn setup() -> (TeamAssignments, Roster) {
    let mut assignments = TeamAssignments::default();
    assignments.bind_controller(RESERVE, None).unwrap();
    assignments.bind_controller(FIRST, Some(A)).unwrap();
    assignments.bind_controller(SECOND, Some(B)).unwrap();
    let mut roster = Roster::default();
    roster.insert(UNIT, RESERVE, UnitRole::Combat).unwrap();
    assignments.register(UNIT, None, &roster).unwrap();
    (assignments, roster)
}

fn state(
    assignments: &TeamAssignments,
    roster: &Roster,
) -> (
    Option<Option<PlatoonId>>,
    OwnershipToken,
    Vec<AssignmentTransfer>,
) {
    (
        assignments.assignment(UNIT),
        roster.token(UNIT).unwrap(),
        assignments.history().to_vec(),
    )
}

#[test]
fn bindings_are_positive_unique_and_can_share_a_platoon() {
    let mut assignments = TeamAssignments::default();
    assert_eq!(
        assignments.bind_controller(ControllerId(0), None),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(
        assignments.bind_controller(FIRST, Some(PlatoonId(0))),
        Err(CoreError::InvalidInput)
    );
    assignments.bind_controller(FIRST, Some(A)).unwrap();
    assert_eq!(
        assignments.bind_controller(FIRST, Some(B)),
        Err(CoreError::Duplicate)
    );
    assignments.bind_controller(SECOND, Some(A)).unwrap();
    let mut roster = Roster::default();
    roster.insert(UNIT, FIRST, UnitRole::Combat).unwrap();
    assignments.register(UNIT, Some(A), &roster).unwrap();
    assert_eq!(assignments.assignment(UNIT), Some(Some(A)));
}

#[test]
fn registration_rejects_missing_noncombat_wrong_binding_and_duplicates() {
    let (mut assignments, mut roster) = setup();
    assert_eq!(
        assignments.register(UnitId(99), None, &roster),
        Err(CoreError::Missing)
    );
    roster
        .insert(UnitId(18), ControllerId(3), UnitRole::Builder)
        .unwrap();
    assignments.bind_controller(ControllerId(3), None).unwrap();
    assert_eq!(
        assignments.register(UnitId(18), None, &roster),
        Err(CoreError::AuthorityViolation)
    );
    roster.insert(UnitId(19), FIRST, UnitRole::Combat).unwrap();
    assert_eq!(
        assignments.register(UnitId(19), Some(B), &roster),
        Err(CoreError::AuthorityViolation)
    );
    assert_eq!(assignments.assignment(UnitId(19)), None);
    roster
        .insert(UnitId(20), ControllerId(9000), UnitRole::Combat)
        .unwrap();
    assert_eq!(
        assignments.register(UnitId(20), None, &roster),
        Err(CoreError::AuthorityViolation)
    );
    assert_eq!(
        assignments.register(UNIT, None, &roster),
        Err(CoreError::Duplicate)
    );
    assert_eq!(assignments.members(None), BTreeSet::from([UNIT]));
    assert!(assignments.history().is_empty());
}

#[test]
fn transfers_update_membership_epochs_and_append_exact_history() {
    let (mut assignments, mut roster) = setup();
    let old = roster.token(UNIT).unwrap();
    let first = assignments
        .transfer(UNIT, old, Some(A), FIRST, Tick(4), &mut roster)
        .unwrap();
    assert_eq!(
        first,
        AssignmentTransfer {
            unit: UNIT,
            from: None,
            to: Some(A),
            old_owner: RESERVE,
            new_owner: FIRST,
            old_epoch: 1,
            new_epoch: 2,
            tick: Tick(4)
        }
    );
    assert_eq!(assignments.assignment(UNIT), Some(Some(A)));
    assert!(assignments.members(None).is_empty());
    assert_eq!(assignments.members(Some(A)), BTreeSet::from([UNIT]));
    assert_eq!(
        roster.token(UNIT),
        Some(OwnershipToken {
            owner: FIRST,
            epoch: 2
        })
    );
    let second = assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(B),
            SECOND,
            Tick(4),
            &mut roster,
        )
        .unwrap();
    assert_eq!(second.from, Some(A));
    assert_eq!(second.to, Some(B));
    assert_eq!((second.old_epoch, second.new_epoch), (2, 3));
    assert!(assignments.members(Some(A)).is_empty());
    assert_eq!(assignments.members(Some(B)), BTreeSet::from([UNIT]));
    let third = assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            None,
            RESERVE,
            Tick(5),
            &mut roster,
        )
        .unwrap();
    assert_eq!(third.from, Some(B));
    assert_eq!(third.to, None);
    assert_eq!(assignments.assignment(UNIT), Some(None));
    assert_eq!(assignments.history(), &[first, second, third]);
}

#[test]
fn stale_source_token_cannot_change_any_authority_or_history() {
    let (mut assignments, mut roster) = setup();
    let stale = roster.token(UNIT).unwrap();
    assignments
        .transfer(UNIT, stale, Some(A), FIRST, Tick(4), &mut roster)
        .unwrap();
    let before = state(&assignments, &roster);
    assert_eq!(
        assignments.transfer(UNIT, stale, Some(B), SECOND, Tick(5), &mut roster),
        Err(CoreError::NotOwner)
    );
    assert_eq!(state(&assignments, &roster), before);
}

#[test]
fn destination_owner_must_be_bound_to_the_requested_membership() {
    let (mut assignments, mut roster) = setup();
    let token = roster.token(UNIT).unwrap();
    let before = state(&assignments, &roster);
    for (destination, owner) in [
        (Some(A), SECOND),
        (None, FIRST),
        (Some(A), RESERVE),
        (Some(A), ControllerId(9000)),
    ] {
        assert_eq!(
            assignments.transfer(UNIT, token, destination, owner, Tick(4), &mut roster),
            Err(CoreError::AuthorityViolation)
        );
        assert_eq!(state(&assignments, &roster), before);
    }
}

#[test]
fn source_owner_must_still_be_bound_to_registered_membership() {
    let (mut assignments, mut roster) = setup();
    roster
        .transfer(UNIT, roster.token(UNIT).unwrap(), FIRST, Tick(1))
        .unwrap();
    let before = state(&assignments, &roster);
    assert_eq!(
        assignments.transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(B),
            SECOND,
            Tick(2),
            &mut roster
        ),
        Err(CoreError::AuthorityViolation)
    );
    assert_eq!(state(&assignments, &roster), before);
}

#[test]
fn redundant_or_backwards_transfers_are_atomic() {
    let (mut assignments, mut roster) = setup();
    let before = state(&assignments, &roster);
    assert_eq!(
        assignments.transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            None,
            RESERVE,
            Tick(1),
            &mut roster
        ),
        Err(CoreError::Duplicate)
    );
    assert_eq!(state(&assignments, &roster), before);
    assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(A),
            FIRST,
            Tick(4),
            &mut roster,
        )
        .unwrap();
    let before = state(&assignments, &roster);
    assert_eq!(
        assignments.transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(B),
            SECOND,
            Tick(3),
            &mut roster
        ),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(state(&assignments, &roster), before);
}

#[test]
fn same_platoon_new_controller_still_advances_ownership() {
    let (mut assignments, mut roster) = setup();
    assignments
        .bind_controller(ControllerId(1027), Some(A))
        .unwrap();
    assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(A),
            FIRST,
            Tick(1),
            &mut roster,
        )
        .unwrap();
    let moved = assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(A),
            ControllerId(1027),
            Tick(2),
            &mut roster,
        )
        .unwrap();
    assert_eq!((moved.from, moved.to), (Some(A), Some(A)));
    assert_eq!((moved.old_epoch, moved.new_epoch), (2, 3));
    assert_eq!(assignments.members(Some(A)), BTreeSet::from([UNIT]));
}

#[test]
fn missing_membership_or_roster_entry_cannot_transfer() {
    let (mut assignments, mut roster) = setup();
    let token = roster.token(UNIT).unwrap();
    roster
        .insert(UnitId(18), RESERVE, UnitRole::Combat)
        .unwrap();
    assert_eq!(
        assignments.transfer(
            UnitId(18),
            roster.token(UnitId(18)).unwrap(),
            Some(A),
            FIRST,
            Tick(1),
            &mut roster
        ),
        Err(CoreError::Missing)
    );
    roster.remove(UNIT);
    assert_eq!(
        assignments.transfer(UNIT, token, Some(A), FIRST, Tick(1), &mut roster),
        Err(CoreError::Missing)
    );
    assert_eq!(assignments.assignment(UNIT), Some(None));
    assert!(assignments.history().is_empty());
}

#[test]
fn transfer_record_roundtrips_and_rejects_unknown_fields() {
    let (mut assignments, mut roster) = setup();
    let event = assignments
        .transfer(
            UNIT,
            roster.token(UNIT).unwrap(),
            Some(A),
            FIRST,
            Tick(2),
            &mut roster,
        )
        .unwrap();
    let encoded = serde_json::to_value(&event).unwrap();
    assert_eq!(
        serde_json::from_value::<AssignmentTransfer>(encoded.clone()).unwrap(),
        event
    );
    let mut extra = encoded;
    extra
        .as_object_mut()
        .unwrap()
        .insert("untrusted".to_owned(), serde_json::Value::Bool(true));
    assert!(serde_json::from_value::<AssignmentTransfer>(extra).is_err());
}

#[test]
fn checked_identity_defaults_and_exhaustion_never_wrap_or_reuse() {
    assert_eq!(
        ControllerIds::default().allocate().unwrap(),
        ControllerId(1024)
    );
    assert_eq!(ProposalIds::default().allocate().unwrap(), ProposalId(1));
    assert!(matches!(
        ControllerIds::new(0),
        Err(CoreError::InvalidInput)
    ));
    assert!(matches!(ProposalIds::new(0), Err(CoreError::InvalidInput)));
    let mut controllers = ControllerIds::new(u64::MAX - 1).unwrap();
    assert_eq!(controllers.allocate(), Ok(ControllerId(u64::MAX - 1)));
    assert_eq!(controllers.allocate(), Ok(ControllerId(u64::MAX)));
    assert_eq!(controllers.allocate(), Err(CoreError::InvalidInput));
    assert_eq!(controllers.allocate(), Err(CoreError::InvalidInput));
    let mut proposals = ProposalIds::new(u64::MAX).unwrap();
    assert_eq!(proposals.allocate(), Ok(ProposalId(u64::MAX)));
    assert_eq!(proposals.allocate(), Err(CoreError::InvalidInput));
    assert_eq!(proposals.allocate(), Err(CoreError::InvalidInput));
}
