use ach_core::{*,opening::*,opening_policy::predecessor_resolved};
#[test]
fn later_loss_does_not_undo_production_or_block_following_orders() {
    let mut job=ConstructionJob::new(JobId(1),UnitId(2),"armpw".into(),Tick(100)).unwrap();
    let events=[ConstructionEventKind::Dispatched,ConstructionEventKind::Ordered {project:ConstructionId(3)},ConstructionEventKind::Placed {project:ConstructionId(3),frame:UnitId(4)},ConstructionEventKind::Progress {project:ConstructionId(3),progress:1.0,spent:ResourceAmount::new(54.0,900.0)},ConstructionEventKind::Completed {project:ConstructionId(3),frame:UnitId(4)},ConstructionEventKind::Activated {frame:UnitId(4)}];
    for (tick,kind) in events.into_iter().enumerate() {job.apply(ConstructionEvent {job:JobId(1),tick:Tick(tick as u64),kind}).unwrap();}
    assert!(predecessor_resolved(&job,false));assert!(!predecessor_resolved(&job,true));
    job.apply(ConstructionEvent {job:JobId(1),tick:Tick(6),kind:ConstructionEventKind::Lost {project:Some(ConstructionId(3)),spent:ResourceAmount::new(54.0,900.0)}}).unwrap();
    assert!(predecessor_resolved(&job,false),"a destroyed Pawn must not prevent the factory from making its next unit");
}
#[test]
fn unresolved_execution_blocks_order_replacement_but_confirmed_failure_is_finished() {
    let mut job=ConstructionJob::new(JobId(1),UnitId(2),"armmex".into(),Tick(100)).unwrap();
    job.apply(ConstructionEvent {job:JobId(1),tick:Tick(1),kind:ConstructionEventKind::Dispatched}).unwrap();
    assert!(!predecessor_resolved(&job,false));job.expire(Tick(100));assert!(!predecessor_resolved(&job,false));
    job.apply(ConstructionEvent {job:JobId(1),tick:Tick(101),kind:ConstructionEventKind::Rejected}).unwrap();
    assert!(predecessor_resolved(&job,false));assert!(!predecessor_resolved(&job,true));
}
