//! Actor-observation progress evidence only. A stall never authorizes release,
//! clears native orders, or grants permission to move through an active peer.
use crate::{MissionKey, OwnershipToken, Point2, Tick, UnitId};

pub const PROGRESS_WINDOW: u64 = 90;
pub const MIN_PROGRESS: f32 = 12.0;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressHold {
    Formation,
    ActivePeerSpacing,
    Reset,
    Transfer,
    Arrived,
    MissionTerminal,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressSample {
    pub unit: UnitId,
    pub mission: MissionKey,
    pub token: OwnershipToken,
    pub tick: Tick,
    pub position: Point2,
    pub goal: Point2,
    pub arrival_tolerance: f32,
    pub moving: bool,
    pub alive: bool,
    pub intentional_hold: Option<ProgressHold>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StallEvidence {
    pub unit: UnitId,
    pub mission: MissionKey,
    pub token: OwnershipToken,
    pub since: Tick,
    pub observed_at: Tick,
    pub goal: Point2,
    pub displacement: f32,
    pub goal_distance_reduction: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressError {
    InvalidFacts,
    NonmonotoneTick,
    CounterOverflow,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressWatch {
    last_tick: Option<Tick>,
    anchor: Option<ProgressSample>,
    /// Emit only once per stalled window. Actual observed progress starts a
    /// fresh window; commands/ACKs cannot reset this latch.
    reported: bool,
}
impl ProgressWatch {
    pub fn observe(
        &mut self,
        sample: ProgressSample,
    ) -> Result<Option<StallEvidence>, ProgressError> {
        if sample.unit.0 == 0
            || sample.mission.id.0 == 0
            || sample.mission.revision == 0
            || sample.token.owner.0 == 0
            || sample.token.epoch == 0
            || !sample.position.finite()
            || !sample.goal.finite()
            || !sample.arrival_tolerance.is_finite()
            || sample.arrival_tolerance < 0.0
        {
            return Err(ProgressError::InvalidFacts);
        }
        if self.last_tick.is_some_and(|last| sample.tick <= last) {
            return Err(ProgressError::NonmonotoneTick);
        }
        sample
            .tick
            .0
            .checked_add(PROGRESS_WINDOW)
            .ok_or(ProgressError::CounterOverflow)?;
        let held = sample.intentional_hold.is_some()
            || !sample.alive
            || !sample.moving
            || sample.position.distance(sample.goal) <= sample.arrival_tolerance;
        if held {
            self.last_tick = Some(sample.tick);
            self.anchor = None;
            self.reported = false;
            return Ok(None);
        }
        let scope_changed = self.anchor.is_none_or(|a| {
            a.unit != sample.unit
                || a.mission != sample.mission
                || a.token != sample.token
                || a.goal != sample.goal
                || a.arrival_tolerance != sample.arrival_tolerance
        });
        if scope_changed {
            self.last_tick = Some(sample.tick);
            self.anchor = Some(sample);
            self.reported = false;
            return Ok(None);
        }
        let anchor = self.anchor.expect("scope check requires anchor");
        let displacement = anchor.position.distance(sample.position);
        let reduction =
            anchor.position.distance(sample.goal) - sample.position.distance(sample.goal);
        // Both physical displacement and distance-to-goal are legal evidence;
        // changing command cadence alone never counts as progress.
        if displacement >= MIN_PROGRESS || reduction >= MIN_PROGRESS {
            self.last_tick = Some(sample.tick);
            self.anchor = Some(sample);
            self.reported = false;
            return Ok(None);
        }
        self.last_tick = Some(sample.tick);
        if sample.tick.0 - anchor.tick.0 < PROGRESS_WINDOW || self.reported {
            return Ok(None);
        }
        self.reported = true;
        Ok(Some(StallEvidence {
            unit: sample.unit,
            mission: sample.mission,
            token: sample.token,
            since: anchor.tick,
            observed_at: sample.tick,
            goal: sample.goal,
            displacement,
            goal_distance_reduction: reduction,
        }))
    }
}
