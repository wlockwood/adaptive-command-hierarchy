use crate::{Point2, ProposalId, UnitId};
use serde::{Deserialize, Serialize};

/// The purpose of a unit's current movement command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionIntent {
    Assault,
    /// Close to the platoon's shared combat focus using individual weapon range.
    Engage,
    Regroup,
    Withdraw,
    Hold,
    Support,
}

/// Why an assault destination was changed by navigation assistance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationRedirectReason {
    AvoidEnemyWeaponRange,
}

/// Structured evidence for a single command destination changed by navigation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationRedirect {
    pub proposal_id: ProposalId,
    pub unit: UnitId,
    pub intent: ExecutionIntent,
    pub threat: UnitId,
    pub threat_range: f32,
    pub original_destination: Point2,
    pub actual_destination: Point2,
    pub reason: NavigationRedirectReason,
}
