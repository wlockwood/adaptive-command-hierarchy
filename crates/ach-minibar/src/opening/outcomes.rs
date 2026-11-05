use ach_core::{Tick, UnitId};
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningDestruction {
    pub unit: UnitId,
    pub tick: Tick,
}

/// Referee-only physical evidence within the order's actual validity window.
pub fn destroyed_within(
    target: UnitId,
    issued: Tick,
    deadline: Tick,
    expires: Tick,
    events: &[OpeningDestruction],
) -> bool {
    events
        .iter()
        .any(|e| e.unit == target && e.tick >= issued && e.tick <= deadline.min(expires))
}
