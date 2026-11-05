use ach_core::{JobId,ProposalId,ResourceAmount,Tick,UnitId};
use ach_core::opening::{ConstructionEventKind as E, ConstructionState as S};
use ach_minibar::opening::{ConstructionSubmission,OpeningBridge};
use minibar::{EntityId,WorldEvent};

fn submission(job:u64,builder:u64,sequence:u64)->ConstructionSubmission {
    ConstructionSubmission {job:JobId(job),builder:UnitId(builder),definition:"armmex".into(),deadline:Tick(100),proposal:ProposalId(job),sequence,tick:Tick(0)}
}
#[test]
fn leases_and_correlated_receipts_keep_other_sides_out() {
    let mut bridge=OpeningBridge::new(0).unwrap();
    bridge.register(submission(1,2,1)).unwrap();
    assert!(bridge.register(submission(2,2,2)).is_err());
    bridge.ingest(Tick(1),&[WorldEvent::BuildExecuted {side:1,sequence:1,builder:EntityId::from_raw(2),project_id:Some(8)}]).unwrap();
    assert_eq!(bridge.job(JobId(1)).unwrap().project(),None);
    bridge.ingest(Tick(1),&[WorldEvent::BuildExecuted {side:0,sequence:1,builder:EntityId::from_raw(2),project_id:Some(8)}]).unwrap();
    assert_eq!(bridge.job(JobId(1)).unwrap().state(),S::Ordered);
    bridge.ingest(Tick(2),&[WorldEvent::ProjectPlaced {project_id:8,entity:EntityId::from_raw(20)}]).unwrap();
    bridge.record(JobId(1),Tick(2),E::Progress {project:ach_core::opening::ConstructionId(8),progress:1.0,spent:ResourceAmount::new(50.0,500.0)}).unwrap();
    bridge.ingest(Tick(3),&[WorldEvent::ProjectCompleted {project_id:8,entity:EntityId::from_raw(20)}]).unwrap();
    assert!(!bridge.builder_busy(UnitId(2)));
    bridge.register(submission(2,2,2)).unwrap();
    let events=bridge.drain_events();
    assert!(events.iter().any(|e|e.kind==E::Completed {project:ach_core::opening::ConstructionId(8),frame:UnitId(20)}));
    assert!(bridge.drain_events().is_empty());
    assert_eq!(bridge.job(JobId(1)).unwrap().spent(),ResourceAmount::new(50.0,500.0));
    bridge.ingest(Tick(4),&[WorldEvent::BuildExecuted {side:0,sequence:1,builder:EntityId::from_raw(2),project_id:Some(8)}]).unwrap();
    assert_eq!(bridge.job(JobId(1)).unwrap().state(),S::Completed);
    assert!(bridge.drain_events().is_empty(),"stable native receipt must not be replayed at a different tick");
}
#[test]
fn generation_stays_owned_and_cancellation_preserves_spend() {
    let mut b=OpeningBridge::new(0).unwrap();b.register(submission(1,2,1)).unwrap();
    b.ingest(Tick(1),&[WorldEvent::BuildExecuted {side:0,sequence:1,builder:EntityId::from_raw(2),project_id:Some(8)}]).unwrap();
    b.ingest(Tick(2),&[WorldEvent::ProjectCanceled {project_id:8,side:0,spent_metal:12.0,spent_energy:120.0},WorldEvent::ResourceGenerated {entity:EntityId::from_raw(2),side:0,metal:0.1,energy:1.0},WorldEvent::ResourceGenerated {entity:EntityId::from_raw(3),side:1,metal:100.0,energy:1000.0}]).unwrap();
    assert_eq!(b.job(JobId(1)).unwrap().state(),S::Canceled);
    assert_eq!(b.job(JobId(1)).unwrap().spent(),ResourceAmount::new(12.0,120.0));
    assert_eq!(b.generation().len(),1);
    assert_eq!(b.generation()[&UnitId(2)],ResourceAmount::new(0.1,1.0));
}
