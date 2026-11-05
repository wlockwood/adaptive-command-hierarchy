//! Passive typed witnesses for the factory station/ingress decision (ACH-1223).
//!
//! These types only RECORD what the existing positioner and ingress planner
//! already decided. Nothing here is read back by a controller, changes a
//! candidate order, mask, query count, threshold, owner or command, or runs a
//! route query. A fact the decision did not produce is `None`, and the
//! `unknown` list names it; absence is never "no route", "held" or "no
//! proposal". Capture is off by default and nothing is serialized when off.
use crate::terrain::TerrainError;
use crate::*;
use serde::Serialize;

pub const WITNESS_SCHEMA: u32 = 1;
/// Upper bound on per-unit witnesses in one batch; the rest is counted.
pub const MAX_WITNESSES: usize = 64;
/// Bound on retained parent `StayWithin` regions per witness.
pub const MAX_STAY_WITHIN: usize = 4;

/// Passive allocation inputs. A truncated list is never an empty-world proof.
pub const MAX_SLOT_REQUESTS: usize = 128;
pub const MAX_SLOT_EXCLUSIONS: usize = 64;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SlotRequestFacts {
    pub unit: UnitId,
    pub preferred: Point2,
    pub radius: f32,
    pub boundary_margin: f32,
    pub firing_limit: Option<(Point2, f32)>,
    pub minimum_firing_distance: f32,
    pub exclusion_zones: Vec<(Point2, f32)>,
    pub total_exclusions: usize,
    pub exclusions_truncated: bool,
    pub movement_limit: Option<(Point2, f32)>,
    pub path_start: Option<Point2>,
    pub fixed: bool,
    pub forward_limit: Option<(Point2, Point2)>,
    pub allow_annulus_recovery: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SlotLaneFacts {
    pub factory: UnitId,
    pub start: Point2,
    pub end: Point2,
    pub product_radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SlotAllocationInputs {
    pub minimum_separation: f32,
    pub requests: Vec<SlotRequestFacts>,
    pub total_requests: usize,
    pub requests_truncated: bool,
    pub allocated: Vec<(UnitId, Point2)>,
    pub allocated_truncated: bool,
    pub ingress_units: Vec<UnitId>,
    pub ingress_units_truncated: bool,
    pub lanes: Vec<SlotLaneFacts>,
    pub lanes_truncated: bool,
    pub height_dependent_units: Vec<UnitId>,
    pub height_units_truncated: bool,
}

impl SlotAllocationInputs {
    /// Copies values already used by the allocator; never evaluates a predicate
    /// or runs the allocator/route service again for instrumentation.
    pub(crate) fn capture(
        requests: &[crate::formation_slots::SlotRequest],
        minimum_separation: f32,
        allocated: &std::collections::BTreeMap<UnitId, Point2>,
        ingress_units: &std::collections::BTreeSet<UnitId>,
        lanes: &[crate::factory_release_lanes::FactoryReleaseLane],
        height_units: &std::collections::BTreeSet<UnitId>,
    ) -> Self {
        Self {
            minimum_separation,
            requests: requests
                .iter()
                .take(MAX_SLOT_REQUESTS)
                .map(|r| SlotRequestFacts {
                    unit: r.unit,
                    preferred: r.preferred,
                    radius: r.radius,
                    boundary_margin: r.boundary_margin,
                    firing_limit: r.firing_limit,
                    minimum_firing_distance: r.minimum_firing_distance,
                    exclusion_zones: r
                        .exclusion_zones
                        .iter()
                        .copied()
                        .take(MAX_SLOT_EXCLUSIONS)
                        .collect(),
                    total_exclusions: r.exclusion_zones.len(),
                    exclusions_truncated: r.exclusion_zones.len() > MAX_SLOT_EXCLUSIONS,
                    movement_limit: r.movement_limit,
                    path_start: r.path_start,
                    fixed: r.fixed,
                    forward_limit: r.forward_limit,
                    allow_annulus_recovery: r.allow_annulus_recovery,
                })
                .collect(),
            total_requests: requests.len(),
            requests_truncated: requests.len() > MAX_SLOT_REQUESTS,
            allocated: allocated
                .iter()
                .take(MAX_SLOT_REQUESTS)
                .map(|(&u, &p)| (u, p))
                .collect(),
            allocated_truncated: allocated.len() > MAX_SLOT_REQUESTS,
            ingress_units: ingress_units
                .iter()
                .copied()
                .take(MAX_SLOT_REQUESTS)
                .collect(),
            ingress_units_truncated: ingress_units.len() > MAX_SLOT_REQUESTS,
            lanes: lanes
                .iter()
                .take(MAX_WITNESSES)
                .map(|l| SlotLaneFacts {
                    factory: l.factory,
                    start: l.start,
                    end: l.end,
                    product_radius: l.product_radius,
                })
                .collect(),
            lanes_truncated: lanes.len() > MAX_WITNESSES,
            height_dependent_units: height_units
                .iter()
                .copied()
                .take(MAX_SLOT_REQUESTS)
                .collect(),
            height_units_truncated: height_units.len() > MAX_SLOT_REQUESTS,
        }
    }
}

/// First failing predicate of `factory_release_ingress::eligible`, in the
/// order the existing code evaluates them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EligibilityRefusal {
    MissionNotDefend,
    OrderOrProposalExpired,
    ProposalMissionMismatch,
    RepositionNotPermitted,
    ChangeFormationNotPermitted,
    LanesStale,
    NoLanes,
    NotQuietDestinationIntent,
    UnitNotActiveCombatMover,
    UnitProfileMissing,
    UnitNotGroundMovable,
    AssetMissing,
    AssetNotActiveStructure,
    InsideFinalLeash,
    InsideQuietStation,
}

/// Why the single route query returned no route (the engine's own answer).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteErrorKind {
    InvalidMap,
    InvalidQuery,
    UnknownMovementClass,
    UnknownThreat,
    NoRoute,
    SearchLimit,
}

impl From<TerrainError> for RouteErrorKind {
    fn from(error: TerrainError) -> Self {
        match error {
            TerrainError::InvalidMap => Self::InvalidMap,
            TerrainError::InvalidQuery => Self::InvalidQuery,
            TerrainError::UnknownMovementClass => Self::UnknownMovementClass,
            TerrainError::UnknownThreat => Self::UnknownThreat,
            TerrainError::NoRoute => Self::NoRoute,
            TerrainError::SearchLimit => Self::SearchLimit,
        }
    }
}

/// The precise existing return of `factory_release_ingress::plan` that refused
/// a path, in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum IngressRefusal {
    NotEligible(EligibilityRefusal),
    ContinuationLaneGone,
    MissionTargetMissing,
    UnitMissing,
    UnitProfileMissing,
    StationOutsideFinalLeash,
    StationInsideQuietLane,
    UnitPositionIllegalForMission,
    StationIllegalForMission,
    TerrainKnowledgeMissing,
    TerrainServiceUnavailable,
    MovementClassUnknown,
    /// `route_with_constraints` returned an error; see `RouteFacts::refused_edges`.
    RouteQueryFailed(RouteErrorKind),
    RouteExpansionBound,
    RouteWaypointBound,
    RouteLengthNotFinite,
    RouteLengthOverCap,
    RouteEndpointMismatch,
    RouteEdgeRecheckFailed,
    TravelTimeExceedsAuthority,
    NoFirstWaypoint,
    FirstEdgeRefused,
    TransitProofUnavailable,
    SourceLaneNotFound,
}

/// Search-edge rejections counted inside the ONE actual route query, by the
/// first failing term of the existing edge predicate. Counts are not routes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct EdgeRefusals {
    pub calls: u32,
    pub illegal_for_mission: u32,
    pub displacement_over_cap: u32,
    pub lane_transit: u32,
    pub body_guard: u32,
    /// Subcounts of body_guard, observed in the original single edge query.
    #[serde(skip_serializing_if = "zero_edge_refusals")]
    pub unknown_contact: u32,
    #[serde(skip_serializing_if = "zero_edge_refusals")]
    pub height_dependent_contact: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_unknown_contact: Option<UnitId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_height_dependent_contact: Option<UnitId>,
}
fn zero_edge_refusals(value: &u32) -> bool { *value == 0 }


/// Facts from the single actual route query. `None` is unknown; the helper
/// never reruns a query to obtain a reason.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RouteFacts {
    pub query_issued: bool,
    pub from: Option<Point2>,
    pub final_station: Option<Point2>,
    /// Straight-line distance from the unit to the selected final point.
    pub straight_distance: Option<f64>,
    pub length_cap: f64,
    pub waypoint_cap: usize,
    pub expansion_cap: usize,
    pub error: Option<RouteErrorKind>,
    pub expanded: Option<usize>,
    pub waypoints: Option<usize>,
    /// Length of the route the query returned, whether or not it was accepted.
    pub measured_length: Option<f64>,
    pub accepted: bool,
    pub refused_edges: EdgeRefusals,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ParentAuthority {
    pub mission_region: Region,
    pub stay_within: Vec<Region>,
    pub stay_within_truncated: bool,
    pub reposition: bool,
    pub change_formation: bool,
    pub order_deadline: Tick,
    pub order_expires: Tick,
    pub proposal_valid_until: Option<Tick>,
}

/// The existing lane-unit/eligibility predicate, one boolean per term.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EligibilityFacts {
    pub positioning_allowed: bool,
    pub kind_hold_or_defend: bool,
    /// Platoon engagement focus exists (the existing `focus.is_none()` term).
    pub engagement_focus: bool,
    /// This unit is in the platoon's engagement set (not itself a predicate term).
    pub engagement_unit: bool,
    pub held: bool,
    pub role_combat: Option<bool>,
    /// The proposal is a destination CombatIntent with no target and no pursuit.
    pub quiet_intent: Option<bool>,
    pub explicit_assignment: bool,
    pub lane_unit: bool,
    pub continuing_cohort: bool,
    pub cohort_cap_reached: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "stage", rename_all = "snake_case")]
pub enum IngressDecision {
    /// A roster member with no destination CombatIntent proposal to position.
    NoProposal {
        command: Option<&'static str>,
    },
    /// Not in the ingress population; the facts name the failing predicate terms.
    NotIngressUnit,
    NotEligible {
        refusal: EligibilityRefusal,
    },
    CohortCapReached,
    /// Eligible, but the allocator selected no final point.
    NoCandidate {
        unplaced: bool,
    },
    /// The existing terrain pass already put this unit on travel hold.
    TravelHold,
    IngressRefused {
        refusal: IngressRefusal,
    },
    Planned {
        path_waypoints: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct IngressWitness {
    pub unit: UnitId,
    pub role: Option<UnitRole>,
    pub movement_class: Option<String>,
    pub owner: Option<ControllerId>,
    pub epoch: Option<u64>,
    pub mission: MissionKey,
    pub tick: Tick,
    pub proposal: Option<ProposalId>,
    pub unit_position: Option<Point2>,
    pub parent_authority: ParentAuthority,
    /// The asset's 256-unit final station leash, distinct from parent authority.
    pub final_leash: Option<Region>,
    pub source_lane_factory: Option<UnitId>,
    pub eligibility: Option<EligibilityFacts>,
    pub selected_final: Option<Point2>,
    pub decision: IngressDecision,
    pub route: Option<RouteFacts>,
    /// Names of facts this decision did not produce.
    pub unknown: Vec<&'static str>,
}

/// Why a batch carries no per-unit evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchEntry {
    RepositionNotPermitted,
    NoMoverProposals,
    Evaluated,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct IngressWitnessBatch {
    pub schema: u32,
    pub tick: Tick,
    pub mission: MissionKey,
    pub entry: BatchEntry,
    pub lanes_present: bool,
    pub movers: u32,
    pub roster: Vec<UnitId>,
    pub witnesses: Vec<IngressWitness>,
    pub dropped: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot_allocation: Option<SlotAllocationInputs>,
}

impl IngressWitnessBatch {
    pub(crate) fn new(
        snapshot: &ActorSnapshot,
        order: &MissionOrder,
        entry: BatchEntry,
        lanes_present: bool,
        movers: usize,
        roster: &std::collections::BTreeSet<UnitId>,
    ) -> Self {
        Self {
            schema: WITNESS_SCHEMA,
            tick: snapshot.tick,
            mission: order.key(),
            entry,
            lanes_present,
            movers: movers.min(u32::MAX as usize) as u32,
            roster: roster.iter().copied().take(MAX_WITNESSES).collect(),
            witnesses: vec![],
            dropped: 0,
            slot_allocation: None,
        }
    }

    pub(crate) fn push(&mut self, witness: IngressWitness) {
        if self.witnesses.len() < MAX_WITNESSES {
            self.witnesses.push(witness);
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}

pub(crate) fn parent_authority(
    order: &MissionOrder,
    proposal: Option<&CommandProposal>,
) -> ParentAuthority {
    let mut stay: Vec<Region> = order
        .constraints
        .iter()
        .filter_map(|c| match c {
            HardConstraint::StayWithin { region } => Some(*region),
            _ => None,
        })
        .collect();
    let truncated = stay.len() > MAX_STAY_WITHIN;
    stay.truncate(MAX_STAY_WITHIN);
    ParentAuthority {
        mission_region: order.region,
        stay_within: stay,
        stay_within_truncated: truncated,
        reposition: order.deviations.contains(&PermittedDeviation::Reposition),
        change_formation: order
            .deviations
            .contains(&PermittedDeviation::ChangeFormation),
        order_deadline: order.deadline,
        order_expires: order.expires,
        proposal_valid_until: proposal.map(|p| p.valid_until),
    }
}

pub(crate) fn command_kind(command: &CoreCommand) -> &'static str {
    match command {
        CoreCommand::CombatIntent { .. } => "combat_intent",
        CoreCommand::CancelOrders { .. } => "cancel_orders",
        _ => "other",
    }
}
