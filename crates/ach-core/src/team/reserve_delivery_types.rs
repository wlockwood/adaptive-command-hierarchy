//! Shared, actor-only reserve-delivery records. Pure mechanisms do not authorize
//! transfers or enable ReserveByDeliveryV1; the runtime transaction is separate.
use crate::terrain_route_guards::RouteMovementGuard;
use crate::{
    Contact, MissionKey, OwnershipToken, PlatoonId, Point2, Region, Tick, UnitId, UnitProfile,
};

pub const MAX_BATCH_UNITS: usize = 4;
pub const MAX_EPISODES: usize = 4096;
pub const MAX_DEFERS: usize = 4096;
pub const VALUE_DUST: f64 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum DeliveryReason {
    ConfigurationInvalid,
    AuthorityUnknown,
    AuthorityInvalid,
    StalePlan,
    CounterOverflow,
    CapacityExceeded,
    SourceValueUnknown,
    SourceValueInvalid,
    JoinedValueUnknown,
    TerrainUnknown,
    TerrainInvalid,
    MovementFactsUnknown,
    MotionEnvelopeUnsafe,
    GuardUnknown,
    ConstraintUnknown,
    ProtectedThreatUnknown,
    RouteThreatUnknown,
    KnownThreatIntersection,
    NoObservableAnchor,
    NoQualifiedRendezvous,
    NoQualifiedRoute,
    EstimatedArrivalTooLate,
    IndivisibleValueCap,
    ProtectedHoldback,
    OpenBatch,
    DeliveryPaused,
    MinimumGap,
    ResetFailed,
    StopFailed,
    ProgressBlocked,
    LiveInactive,
    OwnObservationUnavailable,
    LostBeforeJoin,
    Deadline,
    Expiry,
    MissionTerminal,
    MissionRevised,
    RosterRevised,
    ExternalTransfer,
    ReplanLimit,
    CleanupBlocked,
    CleanupCompleteAwaitingParent,
    AuthorityLost,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fact<T> {
    Known(T),
    Unknown(Vec<DeliveryReason>),
}
impl<T> Fact<T> {
    pub fn unknown(mut reasons: Vec<DeliveryReason>) -> Self {
        reasons.sort_unstable();
        reasons.dedup();
        if reasons.is_empty() {
            reasons.push(DeliveryReason::AuthorityUnknown);
        }
        Self::Unknown(reasons)
    }
    pub fn known(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Unknown(_) => None,
        }
    }
    pub fn validate(&self) -> Result<(), DeliveryError> {
        if let Self::Unknown(reasons) = self
            && (reasons.is_empty() || reasons.windows(2).any(|w| w[0] >= w[1])) {
                return Err(DeliveryError(DeliveryReason::ConfigurationInvalid));
            }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryError(pub DeliveryReason);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipientKind {
    Defend,
    Raid,
}
#[derive(Clone, Debug, PartialEq)]
pub struct MissionBinding {
    pub side: u8,
    pub recipient: PlatoonId,
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub observed_at: Tick,
    pub assignment_generation: u64,
    pub active: bool,
    pub deadline: Tick,
    pub expires: Tick,
    pub desired_value: f64,
    pub assigned: Vec<UnitId>,
    pub kind: RecipientKind,
    pub priority: u8,
}
impl MissionBinding {
    pub fn validate(&self) -> Result<(), DeliveryError> {
        if self.recipient.0 == 0
            || self.mission.id.0 == 0
            || self.mission.revision == 0
            || !self.desired_value.is_finite()
            || self.desired_value < 0.0
            || self.assigned.iter().any(|id| id.0 == 0)
            || self.assigned.windows(2).any(|w| w[0] >= w[1])
        {
            return Err(DeliveryError(DeliveryReason::ConfigurationInvalid));
        }
        Ok(())
    }
    pub fn live(&self) -> bool {
        self.active && self.observed_at < self.deadline && self.observed_at < self.expires
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BatchId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EpisodeKey {
    pub unit: UnitId,
    pub receiver_token: OwnershipToken,
    pub mission: MissionKey,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ConstraintEvidence {
    pub validated: Fact<bool>,
    pub provenance: Vec<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DeliveryAuthority {
    pub binding: MissionBinding,
    pub unit: UnitId,
    pub token: OwnershipToken,
    pub guard_origin: Point2,
    pub guard: RouteMovementGuard,
    pub mission_region: Region,
    pub config_region: Region,
    pub observed_at: Tick,
    pub constraints_validated: ConstraintEvidence,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ObservedContact {
    pub contact: Contact,
    /// Disclosed actor profile only, never a hidden definition lookup.
    pub profile: Fact<UnitProfile>,
    pub potential_damage: Fact<bool>,
    pub nominal_threat_disk: Fact<Region>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct QualificationFacts {
    pub observed_at: Tick,
    pub contacts: Vec<ObservedContact>,
    pub terrain_revision: Fact<u64>,
    pub exposure: Fact<bool>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct QualifiedCandidate {
    pub unit: UnitId,
    pub source_token: OwnershipToken,
    pub recipient: MissionBinding,
    pub value: f64,
    pub eta_ticks: u64,
    pub movement_class: String,
    pub speed: f32,
    pub body_radius: f32,
    pub anchor: Point2,
    /// Exact selected member under Spatial V2. V1 uses a geometric centroid or asset.
    pub anchor_member: Option<UnitId>,
    pub rendezvous: Point2,
    pub waypoints: Vec<Point2>,
    pub authority: DeliveryAuthority,
    pub facts: QualificationFacts,
}
impl QualifiedCandidate {
    /// Structural binding checks only. D3 and the commit adapter must also
    /// revalidate current geometry and actor facts; this is no route proof.
    pub fn validate(&self) -> Result<(), DeliveryError> {
        self.recipient.validate()?;
        self.authority.constraints_validated.validated.validate()?;
        if self.unit.0 == 0
            || self.source_token.owner.0 == 0
            || self.source_token.epoch == 0
            || !self.value.is_finite()
            || self.value <= 0.0
            || !self.speed.is_finite()
            || self.speed <= 0.0
            || !self.body_radius.is_finite()
            || self.body_radius <= 0.0
            || self.movement_class.is_empty()
            || !self.anchor.finite()
            || !self.rendezvous.finite()
            || self.waypoints.is_empty()
            || self.waypoints.iter().any(|p| !p.finite())
            || self.waypoints.last() != Some(&self.rendezvous)
        {
            return Err(DeliveryError(DeliveryReason::SourceValueInvalid));
        }
        if self.authority.binding != self.recipient
            || self.authority.unit != self.unit
            || self.authority.token != self.source_token
            || self.authority.observed_at != self.recipient.observed_at
            || self.facts.observed_at != self.recipient.observed_at
            || self.anchor_member.is_some_and(|id| {
                id == self.unit || !self.recipient.assigned.contains(&id)
            })
        {
            return Err(DeliveryError(DeliveryReason::StalePlan));
        }
        if self.authority.constraints_validated.validated != Fact::Known(true)
            || self.authority.constraints_validated.provenance.is_empty()
        {
            return Err(DeliveryError(DeliveryReason::ConstraintUnknown));
        }
        if self.authority.guard.height_dependent_station {
            return Err(DeliveryError(DeliveryReason::GuardUnknown));
        }
        if !self.authority.guard_origin.finite()
            || !self
                .authority
                .guard
                .allows_path(self.authority.guard_origin, &self.waypoints)
        {
            return Err(DeliveryError(DeliveryReason::AuthorityInvalid));
        }
        let arrival = self
            .recipient
            .observed_at
            .0
            .checked_add(self.eta_ticks)
            .ok_or(DeliveryError(DeliveryReason::CounterOverflow))?;
        if arrival >= self.recipient.deadline.0 || arrival >= self.recipient.expires.0 {
            return Err(DeliveryError(DeliveryReason::EstimatedArrivalTooLate));
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct DemandView {
    pub binding: MissionBinding,
    pub joined_value: Fact<f64>,
    pub pending_value: f64,
    pub observed_gap: Fact<f64>,
    pub effective_demand: Fact<f64>,
    pub first_unmet: Tick,
    pub batch_open: bool,
    pub paused: bool,
    pub eligible_members: Vec<UnitId>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DefendHoldback {
    pub binding: MissionBinding,
    pub base: Fact<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ReserveValue {
    pub unit: UnitId,
    pub value: Fact<f64>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct HoldbackView {
    pub observed_at: Tick,
    pub side: u8,
    pub protected_value: Fact<f64>,
    pub defenses: Vec<DefendHoldback>,
    pub free_reserve: Vec<ReserveValue>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlPurpose {
    InitialReset,
    Move,
    Stop,
    Cleanup,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlPart {
    Movement,
    Cancel,
    ClearFire,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlKey {
    pub episode: EpisodeKey,
    pub control_revision: u64,
    pub destination_revision: u64,
    pub purpose: ControlPurpose,
    pub part: ControlPart,
}
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedBatch {
    pub binding: MissionBinding,
    pub initial_effective_demand: f64,
    pub candidates: Vec<QualifiedCandidate>,
    pub credited_value: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DeferredDemand {
    pub binding: MissionBinding,
    pub reasons: Vec<DeliveryReason>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AllocationPlan {
    pub observed_at: Tick,
    pub side: u8,
    pub batches: Vec<PlannedBatch>,
    pub deferred: Vec<DeferredDemand>,
}
