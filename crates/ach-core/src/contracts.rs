use crate::UnitRole;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const SCHEMA_VERSION: u32 = 1;
macro_rules! id { ($($name:ident),*) => {$ (
    #[derive(Clone,Copy,Debug,Default,PartialEq,Eq,PartialOrd,Ord,Hash,Serialize,Deserialize)]
    #[serde(transparent)] pub struct $name(pub u64);
)*}; }
id!(
    Tick,
    UnitId,
    ControllerId,
    MissionId,
    SquadId,
    PlatoonId,
    RequestId,
    OfferId,
    AuthorizationId,
    ReservationId,
    JobId,
    ProposalId
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreError {
    UnsupportedSchema,
    UnsupportedConstraint,
    InvalidInput,
    StaleRevision,
    ConflictingRevision,
    TerminalMission,
    NotOwner,
    Expired,
    BudgetUnavailable,
    MissingPrerequisite,
    InvalidTarget,
    NoRoute,
    UnknownIdentity,
    Duplicate,
    Missing,
    AuthorityViolation,
    EngineRejected,
}
impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CoreError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point2 {
    pub x: f32,
    pub z: f32,
}
impl Point2 {
    pub const fn new(x: f32, z: f32) -> Self {
        Self { x, z }
    }
    pub fn finite(self) -> bool {
        self.x.is_finite() && self.z.is_finite()
    }
    pub fn distance(self, b: Self) -> f32 {
        (self.x - b.x).hypot(self.z - b.z)
    }
    pub fn toward(self, b: Self, distance: f32) -> Self {
        let d = self.distance(b);
        if d < 0.001 {
            return self;
        }
        let s = distance / d;
        Self::new(self.x + (b.x - self.x) * s, self.z + (b.z - self.z) * s)
    }
    pub fn clamp(self, size: Self) -> Self {
        Self::new(self.x.clamp(0.0, size.x), self.z.clamp(0.0, size.z))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub center: Point2,
    pub radius: f32,
}
impl Region {
    pub fn valid(self) -> bool {
        self.center.finite() && self.radius.is_finite() && self.radius >= 0.0
    }
    pub fn contains(self, p: Point2) -> bool {
        p.finite() && self.center.distance(p) <= self.radius + 0.01
    }
    pub fn constrain(self, p: Point2) -> Point2 {
        if self.contains(p) {
            p
        } else {
            self.center.toward(p, self.radius)
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceAmount {
    pub metal: f64,
    pub energy: f64,
}
impl ResourceAmount {
    pub const fn new(metal: f64, energy: f64) -> Self {
        Self { metal, energy }
    }
    pub fn valid(self) -> bool {
        self.metal.is_finite() && self.energy.is_finite() && self.metal >= 0.0 && self.energy >= 0.0
    }
    pub fn covers(self, b: Self) -> bool {
        self.metal + 1e-7 >= b.metal && self.energy + 1e-7 >= b.energy
    }
    pub fn plus(self, b: Self) -> Self {
        Self::new(self.metal + b.metal, self.energy + b.energy)
    }
    pub fn minus(self, b: Self) -> Self {
        Self::new(
            (self.metal - b.metal).max(0.0),
            (self.energy - b.energy).max(0.0),
        )
    }
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.metal * s, self.energy * s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissionKind {
    Hold,
    Withdraw,
    Delay,
    Defend,
    Raid,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doctrine {
    #[default]
    Preserve,
    Raid,
    Sacrifice,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormationMode {
    Charge,
    Hold,
    Orbit,
    Encircle,
    Kite,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MissionStatus {
    #[default]
    Proposed,
    Accepted,
    Active,
    AtRisk,
    Blocked,
    Completed,
    Failed,
    Canceled,
}
impl MissionStatus {
    pub fn terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Canceled)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feasibility {
    Unknown,
    Feasible,
    AtRisk,
    Infeasible,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Rule,
    Heuristic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    NoCapability,
    InsufficientForce,
    NoRoute,
    InvalidAuthority,
    MissingPrerequisite,
    BudgetUnavailable,
    DeliveryTooLate,
    TargetNotObserved,
    ExecutionDrift,
    ExitBlocked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermittedDeviation {
    Reposition,
    EmergencyRetreat,
    ChangeFormation,
    RequestReinforcement,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HardConstraint {
    StayWithin { region: Region },
    Preserve { unit: UnitId },
    NoPursuit,
    WithinAuthorization { authorization: AuthorizationId },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormationStation {
    pub unit: UnitId,
    pub definition: String,
    pub radius: f32,
    pub position: Point2,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SuccessCondition {
    ProtectUntil {
        target: UnitId,
        tick: Tick,
    },
    OccupyUntil {
        region: Region,
        tick: Tick,
    },
    Reach {
        region: Region,
    },
    /// Explicit named body/formation deployment; ordinary Reach stays center-based.
    SettleFormation {
        region: Region,
        stations: Vec<FormationStation>,
        spacing: f32,
        tolerance: f32,
        max_speed: f32,
    },
    Destroy {
        target: UnitId,
    },
    Attrition {
        region: Region,
        min_enemy_losses: u32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MissionKey {
    pub id: MissionId,
    pub revision: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MissionOrder {
    pub schema_version: u32,
    pub id: MissionId,
    pub revision: u32,
    pub parent: ControllerId,
    pub recipient: ControllerId,
    pub kind: MissionKind,
    pub intent: Doctrine,
    pub issued: Tick,
    pub expires: Tick,
    pub deadline: Tick,
    pub priority: u8,
    pub region: Region,
    pub rally: Point2,
    pub target: Option<UnitId>,
    pub roster_revision: u64,
    pub max_expected_loss_metal: f64,
    pub constraints: Vec<HardConstraint>,
    pub deviations: Vec<PermittedDeviation>,
    pub success: SuccessCondition,
}
impl MissionOrder {
    pub fn new(
        id: MissionId,
        revision: u32,
        kind: MissionKind,
        issued: Tick,
        expires: Tick,
        region: Region,
    ) -> Self {
        Self {
            schema_version: 1,
            id,
            revision,
            parent: ControllerId(2),
            recipient: ControllerId(10),
            kind,
            intent: Doctrine::Preserve,
            issued,
            expires,
            deadline: expires,
            priority: 1,
            region,
            rally: region.center,
            target: None,
            roster_revision: 0,
            max_expected_loss_metal: 0.0,
            constraints: vec![HardConstraint::StayWithin { region }],
            deviations: vec![
                PermittedDeviation::Reposition,
                PermittedDeviation::ChangeFormation,
                PermittedDeviation::RequestReinforcement,
            ],
            success: SuccessCondition::OccupyUntil {
                region,
                tick: expires,
            },
        }
    }
    pub fn key(&self) -> MissionKey {
        MissionKey {
            id: self.id,
            revision: self.revision,
        }
    }
    pub fn validate(&self, now: Tick) -> Result<(), CoreError> {
        if self.schema_version != 1 {
            return Err(CoreError::UnsupportedSchema);
        }
        if self.revision == 0
            || !self.region.valid()
            || !self.rally.finite()
            || !self.region.contains(self.rally)
            || self.issued > now
            || self.expires <= now
            || self.deadline < self.issued
            || self.deadline > self.expires
            || !self.max_expected_loss_metal.is_finite()
            || self.max_expected_loss_metal < 0.0
        {
            return Err(CoreError::InvalidInput);
        }
        if self.kind == MissionKind::Delay
            && (self.intent != Doctrine::Sacrifice || self.max_expected_loss_metal <= 0.0)
        {
            return Err(CoreError::AuthorityViolation);
        }
        if self.kind == MissionKind::Defend
            && !matches!(self.success, SuccessCondition::ProtectUntil { .. })
        {
            return Err(CoreError::InvalidTarget);
        }
        for constraint in &self.constraints {
            match constraint {
                HardConstraint::StayWithin { region } if !region.valid() => {
                    return Err(CoreError::InvalidInput);
                }
                HardConstraint::StayWithin { region } if *region == self.region => {}
                HardConstraint::NoPursuit => {}
                _ => return Err(CoreError::UnsupportedConstraint),
            }
        }
        let goal_region = match self.success {
            SuccessCondition::ProtectUntil { target, tick } => {
                if self.kind != MissionKind::Defend
                    || self.target != Some(target)
                    || tick < self.issued
                    || tick != self.deadline
                {
                    return Err(CoreError::InvalidTarget);
                }
                None
            }
            SuccessCondition::OccupyUntil { region, tick } => {
                if tick < self.issued || tick > self.deadline {
                    return Err(CoreError::InvalidInput);
                }
                Some(region)
            }
            SuccessCondition::Reach { region } => Some(region),
            SuccessCondition::SettleFormation { region, ref stations, spacing, tolerance, max_speed } => {
                if self.kind != MissionKind::Withdraw || self.target.is_some()
                    || !self.deviations.contains(&PermittedDeviation::Reposition)
                    || !self.deviations.contains(&PermittedDeviation::ChangeFormation)
                    || !crate::brains::refuge_formation::valid_contract(region, stations, spacing, tolerance, max_speed) {
                    return Err(CoreError::InvalidInput);
                }
                Some(region)
            },
            SuccessCondition::Attrition {
                region,
                min_enemy_losses,
            } => {
                if min_enemy_losses == 0 {
                    return Err(CoreError::InvalidInput);
                }
                Some(region)
            }
            SuccessCondition::Destroy { target } => {
                if self.target != Some(target) {
                    return Err(CoreError::InvalidTarget);
                }
                None
            }
        };
        if goal_region.is_some_and(|r| {
            !r.valid()
                || self.region.center.distance(r.center) + r.radius > self.region.radius + 0.01
        }) {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", content = "reason", rename_all = "snake_case")]
pub enum AckResult {
    Accepted,
    Duplicate,
    Rejected(CoreError),
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderAck {
    pub proposed: MissionKey,
    pub active_revision: Option<u32>,
    pub result: AckResult,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Status,
    Recommendation,
    Refusal,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalReason {
    ObjectiveMet,
    DeadlineExceeded,
    EvidenceUnavailable,
    LostForce,
    TargetLost,
    ProtectionAbandoned,
    Superseded,
    Expired,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MissionClosure {
    pub mission: MissionKey,
    pub status: MissionStatus,
    pub reason: TerminalReason,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MissionReport {
    pub mission: MissionKey,
    pub status: MissionStatus,
    pub kind: ReportKind,
    pub feasibility: Feasibility,
    pub basis: Basis,
    pub progress: f32,
    pub blocker: Option<Blocker>,
    pub recommended: Option<MissionKind>,
    pub terminal_reason: Option<TerminalReason>,
}
impl MissionReport {
    pub fn status(mission: MissionKey, status: MissionStatus) -> Self {
        Self {
            mission,
            status,
            kind: ReportKind::Status,
            feasibility: Feasibility::Unknown,
            basis: Basis::Heuristic,
            progress: 0.0,
            blocker: None,
            recommended: None,
            terminal_reason: None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquadAssignment {
    pub units: Vec<UnitId>,
    pub key: MissionKey,
    pub squad: SquadId,
    pub revision: u32,
    pub kind: MissionKind,
    pub anchor: Point2,
    pub region: Region,
    pub rally: Point2,
    pub target: Option<UnitId>,
    pub deadline: Tick,
    pub expires: Tick,
    pub may_retreat: bool,
    pub preset_revision: u32,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquadReport {
    pub squad: SquadId,
    pub assignment: MissionKey,
    pub requested: FormationMode,
    pub accepted: FormationMode,
    pub executing: FormationMode,
    pub quality: f32,
    pub blocker: Option<Blocker>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    Entity { unit: UnitId },
    Ground { position: Point2 },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BuilderWorkKind {
    Assist { target: UnitId },
    Repair { target: UnitId },
    Reclaim { target: UnitId },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoreCommand {
    SetBuildPriority {
        builder: UnitId,
        project: crate::opening::ConstructionId,
        high: bool,
        expires: Tick,
    },
    BuilderWork {
        builder: UnitId,
        work: BuilderWorkKind,
    },
    Build {
        builder: UnitId,
        definition: String,
        position: Point2,
        facing: crate::opening::BuildFacing,
        job: JobId,
    },
    CancelConstruction {
        builder: UnitId,
        project: crate::opening::ConstructionId,
        job: JobId,
    },
    CombatIntent {
        unit: UnitId,
        destination: Option<Point2>,
        target: Option<Target>,
        pursuit: bool,
    },
    /// Independent current-entity fire preference; never authorizes movement or pursuit.
    /// None clears only the native fire preference.
    SetFireTarget {
        unit: UnitId,
        target: Option<UnitId>,
    },
    QueueProduction {
        factory: UnitId,
        definition: String,
        job: JobId,
    },
    CancelProduction {
        factory: UnitId,
        job: JobId,
    },
    CancelOrders {
        unit: UnitId,
    },
}
impl CoreCommand {
    pub fn unit(&self) -> UnitId {
        match self {
            Self::Build { builder, .. }
            | Self::SetBuildPriority { builder, .. }
            | Self::CancelConstruction { builder, .. }
            | Self::BuilderWork { builder, .. } => *builder,
            Self::CombatIntent { unit, .. }
            | Self::CancelOrders { unit }
            | Self::SetFireTarget { unit, .. } => *unit,
            Self::QueueProduction { factory, .. } | Self::CancelProduction { factory, .. } => {
                *factory
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandProposal {
    pub id: ProposalId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub mission: Option<MissionKey>,
    pub valid_until: Tick,
    pub command: CoreCommand,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandResult {
    pub proposal: ProposalId,
    pub accepted: bool,
    pub reason: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProductionEvent {
    Progress {
        job: JobId,
        progress: f64,
        spent: ResourceAmount,
    },
    Released {
        job: JobId,
        unit: UnitId,
    },
    Blocked {
        job: JobId,
        blocker: Blocker,
    },
    Canceled {
        job: JobId,
    },
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AdapterFeedback {
    pub commands: Vec<CommandResult>,
    pub production: Vec<ProductionEvent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub destructions: Vec<WitnessedDestruction>,
    /// Explicit own-unit lifecycle events the adapter disclosed (ACH-1222). Distinct from `destructions`, which
    /// are HOSTILE witnessed losses; omitted when empty so legacy wire is unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_lifecycle: Vec<crate::own_lifecycle::OwnLifecycleEvent>,
}

/// Trusted adapter evidence that a hostile unit was destroyed while visible
/// to the observing side. Missing or stale contacts are never destruction
/// evidence.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WitnessedDestruction {
    pub victim: UnitId,
    pub tick: Tick,
    pub position: Point2,
    /// Exact LOS position from the immediately preceding native step, if the
    /// adapter observed it. Regional goals retain their step-start membership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_step_position: Option<Point2>,
    pub role: UnitRole,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Strategy,
    Operations,
    Quartermaster,
    Platoon,
    Squad,
    Unit,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionEvent {
    pub tier: Tier,
    pub event: String,
    pub mission: Option<MissionKey>,
    pub unit: Option<UnitId>,
    pub detail: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub schema_version: u32,
    pub tick: Tick,
    pub side: u8,
    pub mission: Option<MissionOrder>,
    pub reports: Vec<MissionReport>,
    pub squads: Vec<SquadReport>,
    pub events: Vec<DecisionEvent>,
    pub proposed: usize,
    pub suppressed: usize,
    pub issued: Vec<CommandProposal>,
    /// Desired follow-up actions observed at episode end, never dispatched.
    pub deferred: Vec<CoreCommand>,
    pub feedback: AdapterFeedback,
    pub order_acks: Vec<OrderAck>,
    pub closures: Vec<MissionClosure>,
    pub ownership: Vec<OwnershipRecord>,
    /// Optional team context; legacy records retain their exact encoded shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<Box<crate::team::TeamDecision>>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnershipRecord {
    pub unit: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BotStep {
    pub commands: Vec<CommandProposal>,
    pub decision: DecisionRecord,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_decision: Option<crate::platoon_policy::PolicyDecision>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityRequest {
    pub id: RequestId,
    pub revision: u32,
    pub product: String,
    pub deadline: Tick,
    pub rally: Point2,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CapabilityOffer {
    pub id: OfferId,
    pub request: RequestId,
    pub revision: u32,
    pub expires: Tick,
}
impl CapabilityOffer {
    pub fn validate(&self, r: &CapabilityRequest, now: Tick) -> Result<(), CoreError> {
        if self.request != r.id || self.revision != r.revision {
            return Err(CoreError::StaleRevision);
        }
        if now >= self.expires || now >= r.deadline {
            return Err(CoreError::Expired);
        }
        Ok(())
    }
}
