//! Bounded recovery proposals built only from ProgressWatch. No abandonment or
//! movement through peers is authorized. Closing requires an exact stop ACK.
use crate::progress_watch::*;
use crate::*;

pub const RECOVERY_LIMIT: u64 = 3 * PROGRESS_WINDOW;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecoveryStop {
    pub unit: UnitId,
    pub mission: MissionKey,
    pub token: OwnershipToken,
    pub sequence: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecoveryAction {
    Observe,
    /// The runtime must perform a reset/ACK before replaying the destination;
    /// otherwise scheduler duplicate suppression would make this a no-op.
    Reissue {
        destination: Point2,
    },
    StopRequired {
        request: RecoveryStop,
    },
    AwaitStop {
        request: RecoveryStop,
    },
    Escalated {
        request: RecoveryStop,
    },
    Closed,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProgressRecovery {
    watch: ProgressWatch,
    previous: Option<ProgressSample>,
    first_stall: Option<ProgressSample>,
    stop: Option<RecoveryStop>,
    closed: bool,
    sequence: u64,
}
impl ProgressRecovery {
    /// Invalid/nonmonotone observations refuse atomically. The only move this
    /// slice proposes is one replay of the original destination; clearing and
    /// alternate-station moves await their own guarded integration.
    pub fn observe(
        &mut self,
        sample: ProgressSample,
        stop_ack: Option<RecoveryStop>,
    ) -> Result<RecoveryAction, ProgressError> {
        let mut next = self.clone();
        let action = next.advance(sample, stop_ack)?;
        *self = next;
        Ok(action)
    }
    fn advance(
        &mut self,
        sample: ProgressSample,
        stop_ack: Option<RecoveryStop>,
    ) -> Result<RecoveryAction, ProgressError> {
        let evidence = self.watch.observe(sample)?;
        let changed = self.previous.is_some_and(|p| {
            p.unit != sample.unit
                || p.mission != sample.mission
                || p.token != sample.token
                || p.goal != sample.goal
                || p.arrival_tolerance != sample.arrival_tolerance
        });
        self.previous = Some(sample);
        if changed {
            self.first_stall = None;
            self.stop = None;
            self.closed = false;
        }
        if self.closed {
            return Ok(RecoveryAction::Closed);
        }
        if let Some(request) = self.stop {
            if stop_ack == Some(request) {
                self.closed = true;
                return Ok(RecoveryAction::Escalated { request });
            }
            return Ok(RecoveryAction::AwaitStop { request });
        }
        let held = sample.intentional_hold.is_some()
            || !sample.alive
            || !sample.moving
            || sample.position.distance(sample.goal) <= sample.arrival_tolerance;
        if held {
            self.first_stall = None;
            return Ok(RecoveryAction::Observe);
        }
        if let Some(first) = self.first_stall {
            let reduction =
                first.position.distance(sample.goal) - sample.position.distance(sample.goal);
            if first.position.distance(sample.position) >= MIN_PROGRESS || reduction >= MIN_PROGRESS
            {
                self.first_stall = None;
            } else if sample.tick.0
                >= first
                    .tick
                    .0
                    .checked_add(RECOVERY_LIMIT)
                    .ok_or(ProgressError::CounterOverflow)?
            {
                self.sequence = self
                    .sequence
                    .checked_add(1)
                    .ok_or(ProgressError::CounterOverflow)?;
                let request = RecoveryStop {
                    unit: sample.unit,
                    mission: sample.mission,
                    token: sample.token,
                    sequence: self.sequence,
                };
                self.stop = Some(request);
                return Ok(RecoveryAction::StopRequired { request });
            }
        }
        if self.first_stall.is_none() && evidence.is_some() {
            sample
                .tick
                .0
                .checked_add(RECOVERY_LIMIT)
                .ok_or(ProgressError::CounterOverflow)?;
            self.first_stall = Some(sample);
            return Ok(RecoveryAction::Reissue {
                destination: sample.goal,
            });
        }
        Ok(RecoveryAction::Observe)
    }
}
