use ach_core::{Tick,UnitId};
use ach_minibar::opening::{OpeningDestruction,destroyed_within};

#[test]
fn later_kill_does_not_retroactively_win_expired_or_retired_raid() {
    let events=[OpeningDestruction {unit:UnitId(9),tick:Tick(120)}];
    assert!(!destroyed_within(UnitId(9),Tick(20),Tick(100),Tick(200),&events));
    assert!(!destroyed_within(UnitId(9),Tick(20),Tick(200),Tick(100),&events));
    assert!(!destroyed_within(UnitId(9),Tick(121),Tick(200),Tick(200),&events));
    assert!(destroyed_within(UnitId(9),Tick(20),Tick(120),Tick(200),&events));
    assert!(!destroyed_within(UnitId(10),Tick(20),Tick(200),Tick(200),&events));
}
