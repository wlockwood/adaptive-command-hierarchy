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
        position: Point2 { x: 10.0, z: 10.0 },
        goal: Point2 { x: 200.0, z: 10.0 },
        arrival_tolerance: 8.0,
        moving: true,
        alive: true,
        intentional_hold: None,
    }
}
#[test]
fn stationary_move_reports_once_after_full_window() {
    let mut watch = ProgressWatch::default();
    assert_eq!(watch.observe(sample(10)).unwrap(), None);
    assert_eq!(watch.observe(sample(99)).unwrap(), None);
    let evidence = watch.observe(sample(100)).unwrap().unwrap();
    assert_eq!(evidence.since, Tick(10));
    assert_eq!(watch.observe(sample(200)).unwrap(), None);
}
#[test]
fn intentional_spacing_and_reset_wait_do_not_accumulate_stall_time() {
    for hold in [
        ProgressHold::ActivePeerSpacing,
        ProgressHold::Reset,
        ProgressHold::Transfer,
    ] {
        let mut watch = ProgressWatch::default();
        watch.observe(sample(0)).unwrap();
        let mut s = sample(90);
        s.intentional_hold = Some(hold);
        assert_eq!(watch.observe(s).unwrap(), None);
        assert_eq!(watch.observe(sample(100)).unwrap(), None);
        assert_eq!(watch.observe(sample(189)).unwrap(), None);
        assert!(watch.observe(sample(190)).unwrap().is_some());
    }
}
#[test]
fn actual_progress_and_changed_epoch_reset_window() {
    let mut watch = ProgressWatch::default();
    watch.observe(sample(0)).unwrap();
    let mut s = sample(90);
    s.position.x += MIN_PROGRESS;
    assert_eq!(watch.observe(s).unwrap(), None);
    s.tick = Tick(179);
    assert_eq!(watch.observe(s).unwrap(), None);
    s.tick = Tick(180);
    s.token.epoch += 1;
    assert_eq!(watch.observe(s).unwrap(), None);
    s.tick = Tick(270);
    assert!(watch.observe(s).unwrap().is_some());
}
#[test]
fn invalid_or_nonmonotone_observation_leaves_watch_unchanged() {
    let mut watch = ProgressWatch::default();
    watch.observe(sample(3)).unwrap();
    let before = watch.clone();
    assert_eq!(
        watch.observe(sample(3)),
        Err(ProgressError::NonmonotoneTick)
    );
    assert_eq!(watch, before);
    let mut s = sample(4);
    s.position.x = f32::NAN;
    assert_eq!(watch.observe(s), Err(ProgressError::InvalidFacts));
    assert_eq!(watch, before);
    s = sample(u64::MAX);
    assert_eq!(watch.observe(s), Err(ProgressError::CounterOverflow));
    assert_eq!(watch, before);
}
