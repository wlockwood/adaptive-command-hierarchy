use ach_core::progress_recovery::*;
use ach_core::progress_watch::*;
use ach_core::*;

fn sample(tick: u64) -> ProgressSample {
    ProgressSample {
        unit: UnitId(1),
        mission: MissionKey {
            id: MissionId(2),
            revision: 1,
        },
        token: OwnershipToken {
            owner: ControllerId(9),
            epoch: 1,
        },
        tick: Tick(tick),
        position: Point2::new(10., 10.),
        goal: Point2::new(200., 10.),
        arrival_tolerance: 8.,
        moving: true,
        alive: true,
        intentional_hold: None,
    }
}

#[test]
fn reissues_once_then_requires_exact_current_stop_ack_before_closure() {
    let mut recovery = ProgressRecovery::default();
    assert_eq!(
        recovery.observe(sample(0), None).unwrap(),
        RecoveryAction::Observe
    );
    assert_eq!(
        recovery.observe(sample(90), None).unwrap(),
        RecoveryAction::Reissue {
            destination: sample(0).goal
        }
    );
    assert_eq!(
        recovery.observe(sample(180), None).unwrap(),
        RecoveryAction::Observe
    );
    let RecoveryAction::StopRequired { request } = recovery.observe(sample(360), None).unwrap()
    else {
        panic!("finite stop required")
    };
    assert_eq!(
        recovery.observe(sample(361), None).unwrap(),
        RecoveryAction::AwaitStop { request }
    );
    let mut wrong = request;
    wrong.token.epoch += 1;
    assert_eq!(
        recovery.observe(sample(362), Some(wrong)).unwrap(),
        RecoveryAction::AwaitStop { request }
    );
    assert_eq!(
        recovery.observe(sample(363), Some(request)).unwrap(),
        RecoveryAction::Escalated { request }
    );
    assert_eq!(
        recovery.observe(sample(364), None).unwrap(),
        RecoveryAction::Closed
    );
}

#[test]
fn spacing_hold_never_reissues_or_accumulates_stall_time() {
    let mut recovery = ProgressRecovery::default();
    for tick in [0, 90, 360, 900] {
        let mut s = sample(tick);
        s.intentional_hold = Some(ProgressHold::ActivePeerSpacing);
        assert_eq!(recovery.observe(s, None).unwrap(), RecoveryAction::Observe);
    }
    assert_eq!(
        recovery.observe(sample(901), None).unwrap(),
        RecoveryAction::Observe
    );
    assert!(matches!(
        recovery.observe(sample(991), None).unwrap(),
        RecoveryAction::Reissue { .. }
    ));
}

#[test]
fn token_change_does_not_accept_old_stop_ack_or_keep_old_attempt() {
    let mut recovery = ProgressRecovery::default();
    recovery.observe(sample(0), None).unwrap();
    recovery.observe(sample(90), None).unwrap();
    let RecoveryAction::StopRequired { request } = recovery.observe(sample(360), None).unwrap()
    else {
        panic!()
    };
    let mut s = sample(361);
    s.token.epoch += 1;
    assert_eq!(
        recovery.observe(s, Some(request)).unwrap(),
        RecoveryAction::Observe
    );
    s.tick = Tick(451);
    assert!(matches!(
        recovery.observe(s, None).unwrap(),
        RecoveryAction::Reissue { .. }
    ));
}

#[test]
fn invalid_samples_leave_recovery_unchanged_and_real_progress_restarts_attempt() {
    let mut recovery = ProgressRecovery::default();
    recovery.observe(sample(0), None).unwrap();
    recovery.observe(sample(90), None).unwrap();
    let before = recovery.clone();
    assert!(recovery.observe(sample(90), None).is_err());
    assert_eq!(before, recovery);
    let mut s = sample(180);
    s.position.x += MIN_PROGRESS;
    assert_eq!(recovery.observe(s, None).unwrap(), RecoveryAction::Observe);
    s.tick = Tick(270);
    assert!(matches!(
        recovery.observe(s, None).unwrap(),
        RecoveryAction::Reissue { .. }
    ));
}
