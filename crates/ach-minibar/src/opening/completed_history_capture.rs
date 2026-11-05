//! Passive completed-result projection only. Never read by a runtime/actor.
use super::OpeningResult;
use serde::{Deserialize, Serialize};

pub const OBJECTIVE_HISTORY_LIMIT: usize = 4096;
pub const MISSION_CLOSURE_LIMIT: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompletedHistoryCaptureProfile {
    BoundedV1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletedHistoryCount {
    pub original: usize,
    pub retained: usize,
    pub omitted: usize,
}
impl CompletedHistoryCount {
    fn project<T>(rows: &mut Vec<T>, limit: usize) -> Self {
        let original = rows.len();
        rows.truncate(limit);
        let retained = rows.len();
        Self {
            original,
            retained,
            omitted: original - retained,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletedHistoryCapture {
    pub profile: CompletedHistoryCaptureProfile,
    pub objectives: CompletedHistoryCount,
    pub mission_closures: CompletedHistoryCount,
}

/// The caller invokes this once, AFTER constructing the complete result.
/// Runtime mission storage, observations, decisions and actions are untouched.
pub(super) fn apply(profile: Option<CompletedHistoryCaptureProfile>, result: &mut OpeningResult) {
    let Some(profile) = profile else {
        return;
    };
    for side in &mut result.sides {
        // A second application cannot erase the first omission report.
        if side.completed_history_capture.is_some() {
            continue;
        }
        side.completed_history_capture = Some(CompletedHistoryCapture {
            profile,
            objectives: CompletedHistoryCount::project(
                &mut side.objectives,
                OBJECTIVE_HISTORY_LIMIT,
            ),
            mission_closures: CompletedHistoryCount::project(
                &mut side.mission_closures,
                MISSION_CLOSURE_LIMIT,
            ),
        });
    }
}
