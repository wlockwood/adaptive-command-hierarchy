//! Pure factory lifecycle records: no World steps or native episodes.
use ach_core::opening::{ConstructionEventKind as E, ConstructionId, ConstructionState as S};
use ach_core::{JobId, ProposalId, ResourceAmount, Tick, UnitId};
use ach_minibar::opening::{ConstructionSubmission, OpeningBridge};
use minibar::{EntityId, WorldEvent};

fn submission(job: u64, factory: u64, tick: u64) -> ConstructionSubmission {
    ConstructionSubmission {
        job: JobId(job),
        builder: UnitId(factory),
        definition: "armck".into(),
        deadline: Tick(500),
        proposal: ProposalId(job),
        sequence: job,
        tick: Tick(tick),
    }
}
fn placed(bridge: &mut OpeningBridge, job: u64, factory: u64, project: u64, frame: u64) {
    bridge
        .register_production(submission(job, factory, 0))
        .unwrap();
    bridge.record(JobId(job), Tick(1), E::Accepted).unwrap();
    bridge
        .record(
            JobId(job),
            Tick(2),
            E::Ordered {
                project: ConstructionId(project),
            },
        )
        .unwrap();
    bridge
        .record(
            JobId(job),
            Tick(2),
            E::Placed {
                project: ConstructionId(project),
                frame: UnitId(frame),
            },
        )
        .unwrap();
    bridge
        .record(
            JobId(job),
            Tick(3),
            E::Progress {
                project: ConstructionId(project),
                progress: 1.0,
                spent: ResourceAmount::new(110.0, 1600.0),
            },
        )
        .unwrap();
}
fn release(factory: u64, frame: u64) -> WorldEvent {
    WorldEvent::FactoryReleased {
        factory: EntityId::from_raw(factory),
        entity: EntityId::from_raw(frame),
    }
}

#[test]
fn factory_release_completes_exact_product_and_retains_spend_until_activation() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    bridge.ingest(Tick(4), &[release(10, 30)]).unwrap();
    let job = bridge.job(JobId(1)).unwrap();
    assert_eq!(job.state(), S::Completed);
    assert_eq!(
        job.builder(),
        UnitId(10),
        "producer factory occupies builder identity slot"
    );
    assert_eq!(job.frame(), Some(UnitId(30)));
    assert_eq!(job.spent(), ResourceAmount::new(110.0, 1600.0));
    assert!(!job.activated());
    bridge
        .ingest(
            Tick(5),
            &[WorldEvent::EntityActivated {
                entity: EntityId::from_raw(30),
            }],
        )
        .unwrap();
    assert!(bridge.job(JobId(1)).unwrap().activated());
}
#[test]
fn factory_is_exclusive_and_registration_conflict_does_not_consume_new_identity() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    bridge.register_production(submission(1, 10, 0)).unwrap();
    assert!(bridge.register_production(submission(2, 10, 0)).is_err());
    assert!(bridge.job(JobId(2)).is_none());
    assert!(bridge.builder_busy(UnitId(10)));
    bridge.register_production(submission(2, 11, 0)).unwrap();
}
#[test]
fn release_cannot_substitute_another_entity_or_unbound_project() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    assert!(bridge.ingest(Tick(4), &[release(10, 31)]).is_err());
    assert_eq!(bridge.job(JobId(1)).unwrap().state(), S::Progressing);
    assert_eq!(bridge.job(JobId(1)).unwrap().frame(), Some(UnitId(30)));
    bridge.register_production(submission(2, 11, 0)).unwrap();
    assert!(bridge.ingest(Tick(4), &[release(11, 31)]).is_err());
    assert_eq!(bridge.job(JobId(2)).unwrap().state(), S::Dispatched);
}
#[test]
fn repeated_release_does_not_reset_completion_or_produce_duplicate_evidence() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    bridge.ingest(Tick(4), &[release(10, 30)]).unwrap();
    bridge.drain_events();
    bridge.ingest(Tick(5), &[release(10, 30)]).unwrap();
    assert!(bridge.drain_events().is_empty());
    assert_eq!(
        bridge.job(JobId(1)).unwrap().completed_tick(),
        Some(Tick(4))
    );
}
#[test]
fn completed_factory_job_can_rebind_without_late_old_release_completing_next_item() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    bridge.ingest(Tick(4), &[release(10, 30)]).unwrap();
    bridge
        .ingest(
            Tick(5),
            &[WorldEvent::EntityActivated {
                entity: EntityId::from_raw(30),
            }],
        )
        .unwrap();
    bridge.register_production(submission(2, 10, 6)).unwrap();
    bridge.ingest(Tick(7), &[release(10, 30)]).unwrap();
    assert_eq!(bridge.job(JobId(2)).unwrap().state(), S::Dispatched);
    assert_eq!(bridge.job(JobId(1)).unwrap().frame(), Some(UnitId(30)));
}
#[test]
fn unrelated_factory_release_is_ignored_without_adopting_a_product() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    bridge.register_production(submission(1, 10, 0)).unwrap();
    bridge.ingest(Tick(1), &[release(99, 100)]).unwrap();
    assert_eq!(bridge.job(JobId(1)).unwrap().state(), S::Dispatched);
    assert_eq!(bridge.jobs().count(), 1);
}

#[test]
fn factory_loss_retains_orphaned_frame_and_sunk_spend_without_refund() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    bridge
        .ingest(
            Tick(4),
            &[WorldEvent::EntityDestroyed {
                entity: EntityId::from_raw(10),
            }],
        )
        .unwrap();
    let job = bridge.job(JobId(1)).unwrap();
    assert_eq!(job.state(), S::Unresolved);
    assert_eq!(job.frame(), Some(UnitId(30)));
    assert_eq!(job.project(), Some(ConstructionId(20)));
    assert_eq!(job.spent(), ResourceAmount::new(110.0, 1600.0));
    assert!(!bridge.builder_busy(UnitId(10)));
    assert!(bridge.register_production(submission(2, 10, 5)).is_err());
    assert!(bridge.job(JobId(2)).is_none());
}

#[test]
fn release_does_not_fabricate_missing_final_spend() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    bridge.register_production(submission(1, 10, 0)).unwrap();
    bridge.record(JobId(1), Tick(1), E::Accepted).unwrap();
    bridge
        .record(
            JobId(1),
            Tick(2),
            E::Ordered {
                project: ConstructionId(20),
            },
        )
        .unwrap();
    bridge
        .record(
            JobId(1),
            Tick(2),
            E::Placed {
                project: ConstructionId(20),
                frame: UnitId(30),
            },
        )
        .unwrap();
    bridge
        .record(
            JobId(1),
            Tick(3),
            E::Progress {
                project: ConstructionId(20),
                progress: 0.5,
                spent: ResourceAmount::new(55.0, 800.0),
            },
        )
        .unwrap();
    assert!(bridge.ingest(Tick(4), &[release(10, 30)]).is_err());
    let job = bridge.job(JobId(1)).unwrap();
    assert_eq!(job.state(), S::Progressing);
    assert_eq!(job.progress(), 0.5);
    assert_eq!(job.spent(), ResourceAmount::new(55.0, 800.0));
}

#[test]
fn release_activation_and_actual_income_can_share_one_physical_tick() {
    let mut bridge = OpeningBridge::new(0).unwrap();
    placed(&mut bridge, 1, 10, 20, 30);
    bridge.drain_events();
    bridge
        .ingest(
            Tick(4),
            &[
                release(10, 30),
                WorldEvent::EntityActivated {
                    entity: EntityId::from_raw(30),
                },
                WorldEvent::ResourceGenerated {
                    entity: EntityId::from_raw(30),
                    side: 0,
                    metal: 0.0,
                    energy: 7.0 / 30.0,
                },
            ],
        )
        .unwrap();
    let job = bridge.job(JobId(1)).unwrap();
    assert_eq!(job.completed_tick(), Some(Tick(4)));
    assert_eq!(job.first_income_tick(), Some(Tick(4)));
    assert!(job.activated());
    assert!(job.productive());
    assert_eq!(job.spent(), ResourceAmount::new(110.0, 1600.0));
    let events = bridge.drain_events();
    assert!(matches!(events[0].kind, E::Completed { .. }));
    assert!(matches!(events[1].kind, E::Activated { .. }));
    assert!(matches!(events[2].kind, E::Income { .. }));
}
