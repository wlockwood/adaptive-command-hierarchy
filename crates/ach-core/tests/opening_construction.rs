use ach_core::opening::{
    BuildFacing, ConstructionEvent, ConstructionEventKind as E, ConstructionId, ConstructionJob,
    ConstructionState as S,
};
use ach_core::{JobId, ResourceAmount, Tick, UnitId};

fn job() -> ConstructionJob {
    ConstructionJob::new(JobId(1), UnitId(2), "armmex".into(), Tick(100)).unwrap()
}

fn evidence(tick: u64, kind: E) -> ConstructionEvent {
    ConstructionEvent {
        job: JobId(1),
        tick: Tick(tick),
        kind,
    }
}

fn ordered() -> ConstructionJob {
    let mut j = job();
    for (tick, kind) in [
        (1, E::Dispatched),
        (2, E::Accepted),
        (
            3,
            E::Ordered {
                project: ConstructionId(10),
            },
        ),
    ] {
        j.apply(evidence(tick, kind)).unwrap();
    }
    j
}

fn progressing() -> ConstructionJob {
    let mut j = ordered();
    j.apply(evidence(
        4,
        E::Placed {
            project: ConstructionId(10),
            frame: UnitId(20),
        },
    ))
    .unwrap();
    j.apply(evidence(
        5,
        E::Progress {
            project: ConstructionId(10),
            progress: 0.5,
            spent: ResourceAmount::new(25.0, 50.0),
        },
    ))
    .unwrap();
    j
}

#[test]
fn acceptance_does_not_invent_a_project_and_deadline_does_not_retry() {
    let mut j = job();
    j.apply(evidence(1, E::Dispatched)).unwrap();
    j.apply(evidence(2, E::Accepted)).unwrap();
    assert_eq!(j.state(), S::Accepted);
    assert_eq!(j.project(), None);
    j.expire(Tick(99));
    assert_eq!(j.state(), S::Accepted);
    j.expire(Tick(100));
    assert_eq!(j.state(), S::Unresolved);
    assert_eq!(j.project(), None);
    assert!(j.apply(evidence(101, E::Dispatched)).is_err());
    // A late real receipt reconciles the existing job, never creates a new identity.
    j.apply(evidence(
        102,
        E::Ordered {
            project: ConstructionId(10),
        },
    ))
    .unwrap();
    assert_eq!(j.project(), Some(ConstructionId(10)));
    assert_eq!(j.job(), JobId(1));
}

#[test]
fn cumulative_spend_duplicates_and_completion_preserve_evidence() {
    let mut j = progressing();
    let duplicate = evidence(
        5,
        E::Progress {
            project: ConstructionId(10),
            progress: 0.5,
            spent: ResourceAmount::new(25.0, 50.0),
        },
    );
    j.apply(evidence(
        6,
        E::Progress {
            project: ConstructionId(10),
            progress: 1.0,
            spent: ResourceAmount::new(50.0, 100.0),
        },
    ))
    .unwrap();
    let snapshot = j.clone();
    j.apply(duplicate).unwrap();
    assert_eq!(j, snapshot);
    j.apply(evidence(
        7,
        E::Completed {
            project: ConstructionId(10),
            frame: UnitId(20),
        },
    ))
    .unwrap();
    assert_eq!(j.state(), S::Completed);
    assert!(!j.productive());
    j.apply(evidence(8, E::Activated { frame: UnitId(20) }))
        .unwrap();
    assert!(j.activated());
    assert!(!j.productive());
    j.apply(evidence(
        9,
        E::Income {
            frame: UnitId(20),
            metal: 2.0,
            energy: 0.0,
        },
    ))
    .unwrap();
    assert!(j.productive());
    assert_eq!(j.first_income_tick(),Some(Tick(9)));
    assert_eq!(j.completed_tick(),Some(Tick(7)));
    assert_eq!(j.productive_ticks(),1);
    assert_eq!(j.state(), S::Completed);
    assert_eq!(j.spent(), ResourceAmount::new(50.0, 100.0));
    j.expire(Tick(200));
    assert_eq!(j.state(), S::Completed);
}

#[test]
fn invalid_identity_order_numbers_or_regressions_never_mutate_job() {
    let baseline = progressing();
    let bad = [
        evidence(
            6,
            E::Ordered {
                project: ConstructionId(11),
            },
        ),
        evidence(
            6,
            E::Placed {
                project: ConstructionId(10),
                frame: UnitId(21),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(11),
                progress: 0.6,
                spent: ResourceAmount::new(30.0, 60.0),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.4,
                spent: ResourceAmount::new(30.0, 60.0),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.6,
                spent: ResourceAmount::new(24.0, 60.0),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: f64::NAN,
                spent: ResourceAmount::new(30.0, 60.0),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: 1.1,
                spent: ResourceAmount::new(30.0, 60.0),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.6,
                spent: ResourceAmount::new(30.0, f64::INFINITY),
            },
        ),
        evidence(
            6,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.6,
                spent: ResourceAmount::new(-1.0, 60.0),
            },
        ),
        evidence(
            3,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.6,
                spent: ResourceAmount::new(30.0, 60.0),
            },
        ),
        evidence(6, E::Activated { frame: UnitId(20) }),
        evidence(
            6,
            E::Income {
                frame: UnitId(20),
                metal: 2.0,
                energy: 0.0,
            },
        ),
        ConstructionEvent {
            job: JobId(99),
            ..evidence(6, E::Unresolved)
        },
    ];
    for event in bad {
        let mut j = baseline.clone();
        assert!(j.apply(event.clone()).is_err(), "accepted {event:?}");
        assert_eq!(j, baseline, "mutated on {event:?}");
    }
}

#[test]
fn cancellation_and_loss_keep_sunk_spend_and_forbid_late_progress() {
    for terminal in [
        E::Canceled {
            project: ConstructionId(10),
            spent: ResourceAmount::new(30.0, 60.0),
        },
        E::Lost {
            project: Some(ConstructionId(10)),
            spent: ResourceAmount::new(30.0, 60.0),
        },
    ] {
        let mut j = progressing();
        let event = evidence(6, terminal);
        j.apply(event.clone()).unwrap();
        let snapshot = j.clone();
        j.apply(event).unwrap();
        assert_eq!(j, snapshot);
        assert_eq!(j.spent(), ResourceAmount::new(30.0, 60.0));
        for kind in [
            E::Progress {
                project: ConstructionId(10),
                progress: 0.8,
                spent: ResourceAmount::new(40.0, 80.0),
            },
            E::Income {
                frame: UnitId(20),
                metal: 1.0,
                energy: 0.0,
            },
            E::Completed {
                project: ConstructionId(10),
                frame: UnitId(20),
            },
        ] {
            assert!(j.apply(evidence(7, kind)).is_err());
            assert_eq!(j, snapshot);
        }
    }
}

#[test]
fn cancellation_before_placement_and_loss_before_receipt_are_distinct() {
    let mut j = ordered();
    j.apply(evidence(
        4,
        E::Canceled {
            project: ConstructionId(10),
            spent: ResourceAmount::default(),
        },
    ))
    .unwrap();
    assert_eq!(j.state(), S::Canceled);
    assert_eq!(j.frame(), None);
    let mut j = job();
    j.apply(evidence(
        1,
        E::Lost {
            project: None,
            spent: ResourceAmount::default(),
        },
    ))
    .unwrap();
    assert_eq!(j.state(), S::Lost);
    assert_eq!(j.project(), None);
}

#[test]
fn rejects_invalid_initialization_and_out_of_sequence_events() {
    assert!(ConstructionJob::new(JobId(1), UnitId(2), "  ".into(), Tick(100)).is_err());
    let mut j = job();
    assert!(j.apply(evidence(1, E::Accepted)).is_err());
    assert!(j
        .apply(evidence(
            1,
            E::Progress {
                project: ConstructionId(10),
                progress: 0.0,
                spent: ResourceAmount::default()
            }
        ))
        .is_err());
    j.apply(evidence(1, E::Dispatched)).unwrap();
    j.apply(evidence(2, E::Rejected)).unwrap();
    assert_eq!(j.state(), S::Rejected);
    assert!(j
        .apply(evidence(
            3,
            E::Ordered {
                project: ConstructionId(10)
            }
        ))
        .is_err());
}

#[test]
fn facing_has_stable_wire_names() {
    for (facing, wire) in [
        (BuildFacing::South, "south"),
        (BuildFacing::East, "east"),
        (BuildFacing::North, "north"),
        (BuildFacing::West, "west"),
    ] {
        assert_eq!(
            serde_json::to_string(&facing).unwrap(),
            format!("\"{wire}\"")
        );
        assert_eq!(
            serde_json::from_str::<BuildFacing>(&format!("\"{wire}\"")).unwrap(),
            facing
        );
    }
}

#[test]
fn completed_asset_loss_is_recorded_without_erasing_productive_history() {
    let mut j = progressing();
    j.apply(evidence(
        6,
        E::Completed {
            project: ConstructionId(10),
            frame: UnitId(20),
        },
    ))
    .unwrap();
    for (tick, kind) in [
        (
            7,
            E::Income {
                frame: UnitId(21),
                metal: 1.0,
                energy: 0.0,
            },
        ),
        (
            7,
            E::Income {
                frame: UnitId(20),
                metal: -1.0,
                energy: 0.0,
            },
        ),
        (
            7,
            E::Income {
                frame: UnitId(20),
                metal: 1.0,
                energy: f64::NAN,
            },
        ),
        (
            7,
            E::Lost {
                project: None,
                spent: ResourceAmount::new(25.0, 50.0),
            },
        ),
    ] {
        let snapshot = j.clone();
        assert!(j.apply(evidence(tick, kind)).is_err());
        assert_eq!(j, snapshot);
    }
    j.apply(evidence(
        7,
        E::Income {
            frame: UnitId(20),
            metal: 0.0,
            energy: 0.0,
        },
    ))
    .unwrap();
    assert!(!j.productive());
    j.apply(evidence(
        8,
        E::Income {
            frame: UnitId(20),
            metal: 1.0,
            energy: 0.0,
        },
    ))
    .unwrap();
    j.apply(evidence(
        9,
        E::Lost {
            project: Some(ConstructionId(10)),
            spent: ResourceAmount::new(25.0, 50.0),
        },
    ))
    .unwrap();
    assert_eq!(j.state(), S::Lost);
    assert!(j.productive());
    assert_eq!(j.spent(), ResourceAmount::new(25.0, 50.0));
    let snapshot = j.clone();
    assert!(j
        .apply(evidence(
            10,
            E::Income {
                frame: UnitId(20),
                metal: 1.0,
                energy: 0.0
            }
        ))
        .is_err());
    assert_eq!(j, snapshot);
}
