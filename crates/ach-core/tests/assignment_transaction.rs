//! Actual registry/roster transaction tests. No engine, opening host, mission rewrite or rescue grant.
use ach_core::{team::*, *};

fn fixture() -> (TeamAssignments, Roster) {
    let mut a=TeamAssignments::default();let mut r=Roster::default();
    for (owner,platoon) in [(11,Some(1)),(12,Some(1)),(21,Some(2)),(30,None)] {
        a.bind_controller(ControllerId(owner),platoon.map(PlatoonId)).unwrap();
    }
    for (unit,owner) in [(1,11),(2,12),(3,11)] {
        r.insert(UnitId(unit),ControllerId(owner),UnitRole::Combat).unwrap();
        a.register(UnitId(unit),Some(PlatoonId(1)),&r).unwrap();
    }
    (a,r)
}
fn request(r:&Roster,id:u64) -> ReassignmentRequest {
    ReassignmentRequest {unit:UnitId(id),expected:r.token(UnitId(id)).unwrap(),source:Some(PlatoonId(1)),
        destination:Some(PlatoonId(2)),destination_owner:ControllerId(21)}
}
fn state(a:&TeamAssignments,r:&Roster) -> (Vec<OwnershipRecord>,Vec<Option<Option<PlatoonId>>>,usize) {
    (r.records(),(1..=3).map(|id|a.assignment(UnitId(id))).collect(),a.history().len())
}

#[test]
fn a_stale_second_member_leaves_every_unit_and_history_unchanged() {
    let (mut a,mut r)=fixture();let before=state(&a,&r);let first=request(&r,1);let mut stale=request(&r,2);stale.expected.epoch+=1;
    assert_eq!(a.prepare_reassignment(&mut r,&[first,stale],&[],Tick(10)).err(),Some(CoreError::NotOwner));
    assert_eq!(state(&a,&r),before);
}

#[test]
fn dropping_a_prepared_group_does_not_bind_ids_or_transfer_any_member() {
    let (mut a,mut r)=fixture();let before=state(&a,&r);
    let mut req=request(&r,1);req.destination_owner=ControllerId(50);req.destination=Some(PlatoonId(5));
    let prepared=a.prepare_reassignment(&mut r,&[req],&[(ControllerId(50),PlatoonId(5))],Tick(10)).unwrap();
    assert_eq!(prepared.planned_token(UnitId(1)),Some(OwnershipToken {owner:ControllerId(50),epoch:2}));
    drop(prepared);assert_eq!(state(&a,&r),before);
    assert!(a.bind_controller(ControllerId(50),Some(PlatoonId(5))).is_ok());
}

#[test]
fn consuming_one_capsule_commits_exact_nonreserve_members_and_preserves_residual_group() {
    let (mut a,mut r)=fixture();let requests=[request(&r,1),request(&r,2)];
    let prepared=a.prepare_reassignment(&mut r,&requests,&[],Tick(10)).unwrap();
    assert_eq!(prepared.planned_transfers().count(),2);
    let records=prepared.commit();assert_eq!(records.len(),2);assert_eq!(a.history(),records);
    for id in [1,2] {assert_eq!(a.assignment(UnitId(id)),Some(Some(PlatoonId(2))));
        assert_eq!(r.token(UnitId(id)),Some(OwnershipToken {owner:ControllerId(21),epoch:2}));}
    assert_eq!(a.members(Some(PlatoonId(1))),[UnitId(3)].into());
    assert_eq!(r.token(UnitId(3)),Some(OwnershipToken {owner:ControllerId(11),epoch:1}));
}

#[test]
fn wrong_source_binding_noop_duplicate_or_late_batch_never_partially_changes_ownership() {
    for mutation in 0..5 {
        let (mut a,mut r)=fixture();let before=state(&a,&r);let first=request(&r,1);let mut bad=request(&r,2);
        match mutation {0=>bad.source=None,1=>bad.destination_owner=ControllerId(11),2=>bad=first,
            3=>{bad.destination=bad.source;bad.destination_owner=bad.expected.owner;},_=>bad.destination_owner=ControllerId(0)}
        assert!(a.prepare_reassignment(&mut r,&[first,bad],&[],Tick(10)).is_err());assert_eq!(state(&a,&r),before);
    }
    let (mut a,mut r)=fixture();let first=request(&r,1);a.prepare_reassignment(&mut r,&[first],&[],Tick(10)).unwrap().commit();
    let before=state(&a,&r);let next=request(&r,2);assert!(a.prepare_reassignment(&mut r,&[next],&[],Tick(9)).is_err());
    assert_eq!(state(&a,&r),before);
}

#[test]
fn reserve_return_and_new_child_owner_binding_are_real_atomic_metadata_operations() {
    let (mut a,mut r)=fixture();let mut first=request(&r,1);first.destination=None;first.destination_owner=ControllerId(30);
    let mut second=request(&r,2);second.destination=Some(PlatoonId(5));second.destination_owner=ControllerId(50);
    a.prepare_reassignment(&mut r,&[first,second],&[(ControllerId(50),PlatoonId(5))],Tick(10)).unwrap().commit();
    assert_eq!(a.assignment(UnitId(1)),Some(None));assert_eq!(a.assignment(UnitId(2)),Some(Some(PlatoonId(5))));
    assert_eq!(r.token(UnitId(2)).unwrap().owner,ControllerId(50));
    assert_eq!(a.bind_controller(ControllerId(50),Some(PlatoonId(5))),Err(CoreError::Duplicate));
}

#[test]
fn invalid_new_bindings_and_all_bounds_are_checked_before_commit() {
    for bindings in [vec![(ControllerId(11),PlatoonId(1))],vec![(ControllerId(50),PlatoonId(5));2],
        vec![(ControllerId(0),PlatoonId(5))],vec![(ControllerId(50),PlatoonId(0))],
        vec![(ControllerId(50),PlatoonId(5));MAX_REASSIGNMENT_UNITS+1]] {
        let (mut a,mut r)=fixture();let before=state(&a,&r);let req=request(&r,1);
        assert!(a.prepare_reassignment(&mut r,&[req],&bindings,Tick(10)).is_err());assert_eq!(state(&a,&r),before);
    }
    let (mut a,mut r)=fixture();let req=request(&r,1);let before=state(&a,&r);
    assert!(a.prepare_reassignment(&mut r,&[],&[],Tick(10)).is_err());
    assert!(a.prepare_reassignment(&mut r,&vec![req;MAX_REASSIGNMENT_UNITS+1],&[],Tick(10)).is_err());
    assert_eq!(state(&a,&r),before);
}
