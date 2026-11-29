use crate::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationPolicy {
    #[default]
    Fixed,
    ReserveByShortfall,
    /// Opt-in supplied-force reserve allocation with an observable, ledgered delivery. Never a default;
    /// refused for opening teams and unless every runtime component below is present.
    ReserveByDeliveryV1,
    /// Opt-in distributed ground platoon delivery. Uses current eligible member
    /// neighborhoods instead of requiring convergence on the whole centroid.
    ReserveByDeliverySpatialV2,
}

impl AllocationPolicy {
    pub(crate) fn delivery_enabled(self) -> bool {
        matches!(self, Self::ReserveByDeliveryV1 | Self::ReserveByDeliverySpatialV2)
    }
}

/// The runtime components `ReserveByDeliveryV1` needs. Validation refuses the mode if any is absent, so a
/// partially integrated tree cannot silently run it.
pub const RESERVE_DELIVERY_COMPONENTS: [(&str, bool); 6] = [
    ("current_demand_and_holdback_facts", true),
    ("joint_prepared_roster_assignment_ledger_admission", true),
    ("pre_generation_tactical_and_scout_gate", true),
    (
        "epoch_bound_command_reset_stop_cleanup_acknowledgments",
        true,
    ),
    ("compact_lifecycle_reporting", true),
    ("direct_transfer_reserve_refused", true),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatoonSpec {
    pub id: PlatoonId,
    pub settings: BotConfig,
    pub members: Vec<UnitId>,
    pub priority: u8,
    pub objective_region: Region,
    pub assembly_region: Region,
    pub desired_combat_value: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamConfig {
    pub schema_version: u32,
    pub platoons: Vec<PlatoonSpec>,
    pub reserve: Vec<UnitId>,
    pub reserve_region: Region,
    pub allocation: AllocationPolicy,
    pub operations_interval: u64,
    pub budget: ResourceAmount,
}

impl TeamConfig {
    pub fn validate(&self) -> Result<(), CoreError> {
        self.validate_mode(false)
    }

    /// Opening contexts may start empty and wait for produced combat reserves.
    /// This does not change the supplied-force configuration or its wire shape.
    pub(crate) fn validate_opening(&self) -> Result<(), CoreError> {
        self.validate_mode(true)
    }

    fn validate_mode(&self, opening: bool) -> Result<(), CoreError> {
        if self.schema_version != 1 {
            return Err(CoreError::UnsupportedSchema);
        }
        if self.allocation.delivery_enabled()
            && (opening
                || RESERVE_DELIVERY_COMPONENTS
                    .iter()
                    .any(|(_, present)| !present))
        {
            return Err(CoreError::UnsupportedConstraint);
        }
        if self.platoons.len() > 32
            || (!opening && self.platoons.len() < 2)
            || self.operations_interval == 0
            || !self.reserve_region.valid()
            || !self.budget.valid()
        {
            return Err(CoreError::InvalidInput);
        }
        let squad_models = || {
            self.platoons
                .iter()
                .filter_map(|p| p.settings.squad_model.as_ref())
        };
        // Separate learned scopes could each spend an override on the same side.
        for scoped in [crate::squad_policy::DEFERRED_ROLE_FEATURE_SCHEMA, crate::squad_policy::POST_CONTACT_FEATURE_SCHEMA] {
            if squad_models().any(|model| model.feature_schema == scoped)
                && squad_models().any(|model| model.feature_schema != scoped)
            {
                return Err(CoreError::UnsupportedConstraint);
            }
        }
        let mut platoons = BTreeSet::new();
        let mut units = BTreeSet::new();
        let mut objectives = BTreeSet::new();
        for p in &self.platoons {
            if self.allocation == AllocationPolicy::ReserveByDeliverySpatialV2
                && p.members.len()>super::reserve_delivery_geometry::MAX_SPATIAL_MEMBERS {
                return Err(CoreError::InvalidInput);
            }
            if p.id.0 == 0
                || (!opening && p.members.is_empty())
                || !p.desired_combat_value.is_finite()
                || p.desired_combat_value <= 0.
                || !contained(p.objective_region, p.settings.region)
                || !contained(p.assembly_region, p.settings.region)
            {
                return Err(CoreError::InvalidInput);
            }
            if !platoons.insert(p.id) {
                return Err(CoreError::Duplicate);
            }
            if !(matches!(p.settings.mission, MissionKind::Raid | MissionKind::Defend)
                || (opening && p.settings.mission == MissionKind::Hold))
                || p.settings.request_reinforcement
                || p.settings.budget != ResourceAmount::default()
                || p.settings.policy_sampling.is_some()
                || p.settings.policy_teacher_rollout
                || p.settings.idle_arc_alignment
            {
                return Err(CoreError::UnsupportedConstraint);
            }
            if p.settings.mission == MissionKind::Hold {
                if p.settings.target.is_some() {
                    return Err(CoreError::InvalidTarget);
                }
            } else {
                let target = p.settings.target.ok_or(CoreError::InvalidTarget)?;
                if !objectives.insert((p.settings.mission == MissionKind::Defend, target)) {
                    return Err(CoreError::Duplicate);
                }
            }
            let mut settings = p.settings.clone();
            settings.rally = p.assembly_region.center;
            settings.arrival_radius = p.assembly_region.radius;
            HierarchyBot::new(settings)?;
            for id in &p.members {
                if id.0 == 0 {
                    return Err(CoreError::InvalidInput);
                }
                if !units.insert(*id) {
                    return Err(CoreError::Duplicate);
                }
            }
            if p.settings
                .scouting
                .jobs
                .iter()
                .any(|job| !p.members.contains(&job.unit))
            {
                return Err(CoreError::AuthorityViolation);
            }
        }
        for id in &self.reserve {
            if id.0 == 0 {
                return Err(CoreError::InvalidInput);
            }
            if !units.insert(*id) {
                return Err(CoreError::Duplicate);
            }
        }
        Ok(())
    }
}
fn contained(inner: Region, outer: Region) -> bool {
    inner.valid()
        && outer.valid()
        && inner.center.distance(outer.center) + inner.radius <= outer.radius + 0.01
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatoonDecision {
    pub platoon: PlatoonId,
    pub decision: DecisionRecord,
    pub squad_owners: Vec<PlatoonSquadOwner>,
    pub scout_owner: ControllerId,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatoonSquadOwner {
    pub squad: SquadId,
    pub owner: ControllerId,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamAssignmentState {
    Assigned,
    Reserve,
    Transferring,
    Lost,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamUnitAssignment {
    pub unit: UnitId,
    pub platoon: Option<PlatoonId>,
    pub state: TeamAssignmentState,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamDecision {
    pub tick: Tick,
    pub side: u8,
    pub operations: Vec<DecisionEvent>,
    pub platoons: Vec<PlatoonDecision>,
    pub transfers: Vec<super::AssignmentTransfer>,
    pub assignments: Vec<TeamUnitAssignment>,
    /// Present only for the opt-in reserve delivery policies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserve_delivery: Option<ReserveDeliveryReport>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub rescue:Option<Vec<super::RescueExecutionReport>>,
}
/// Compact, typed-then-stringified lifecycle evidence. Strings are presentation only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveDeliveryReport {
    pub tick: Tick,
    pub transfers: u64,
    /// Episode counts: open, joined, lost_before_join, failed_before_join, aborted_before_join.
    pub counts: [u64; 5],
    pub admitted_values: [f64; 5],
    pub pending_value: f64,
    pub holdback_value: Option<f64>,
    pub holdback_reasons: Vec<String>,
    /// Orthogonal authored-assembly observations, never Joined credits.
    pub assembly_arrived: u64,
    /// Cleanup counts: required, pending, complete_awaiting_parent, blocked, authority_lost.
    pub cleanup: [u64; 5],
    pub missions: Vec<ReserveDeliveryMission>,
    pub episodes: Vec<ReserveDeliveryEpisode>,
    pub defers: Vec<ReserveDeliveryDefer>,
    /// Units held out of ordinary tactics this tick (open, quarantined, or joined this tick).
    pub gated_units: Vec<UnitId>,
    pub admitted_this_tick: u64,
    pub ignored_feedback: u64,
    /// Why this interval admitted nothing, when it did not (typed reason names, first is presentation).
    pub interval_note: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveDeliveryMission {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub joined_value: Option<f64>,
    pub pending_value: f64,
    pub observed_gap: Option<f64>,
    pub effective_demand: Option<f64>,
    pub batch_open: bool,
    pub paused: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveDeliveryEpisode {
    pub terminal_context: Vec<String>,
    pub unit: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub mission: MissionKey,
    pub batch: u64,
    pub outcome: String,
    pub reason: Option<String>,
    pub cleanup: String,
    pub admitted_value: f64,
    pub observed_value: Option<f64>,
    pub transferred_at: Tick,
    pub reset_ready_at: Option<Tick>,
    pub destination_review_at: Tick,
    pub destination_revision: u64,
    pub replans: u8,
    pub assembly_arrived_at: Option<Tick>,
    pub joined_at: Option<Tick>,
    pub ended_at: Option<Tick>,
    pub reset_ready: bool,
    pub stopped: bool,
    pub paused: bool,
    /// Audit evidence emitted only by Spatial V2.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spatial_anchor: Option<SpatialAnchorAudit>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialAnchorAudit {
    pub recipient: PlatoonId,
    pub rendezvous: Point2,
    pub qualification: SpatialAnchorObservation,
    /// First and final observations of the stopped confirmation that committed Join.
    pub confirmation: Option<[SpatialAnchorObservation; 2]>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpatialAnchorObservation {
    pub tick: Tick,
    pub member: OwnershipRecord,
    pub member_position: Point2,
    pub source_position: Point2,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReserveDeliveryDefer {
    pub platoon: PlatoonId,
    pub mission: MissionKey,
    pub reason: String,
    pub first_tick: Tick,
    pub last_tick: Tick,
    pub observations: u64,
    pub closed_at: Option<Tick>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeamStep {
    pub commands: Vec<CommandProposal>,
    pub decision: TeamDecision,
}
