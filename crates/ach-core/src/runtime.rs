use crate::*;
mod step;
mod planning;
mod execution;
use serde::{Deserialize, Serialize};
#[path = "runtime_refuge.rs"]
mod refuge_runtime;
#[path="runtime_coherent_terrain.rs"]
mod coherent_execution;
#[path="station_target_roles.rs"]
pub(crate) mod station_target_roles;
use refuge_runtime::{RefugeReset,RefugeAuthorityLifetime};
#[cfg(test)]
#[path = "guard_runtime_tests.rs"]
mod guard_runtime_tests;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Cadences {
    pub strategy: u64,
    pub operations: u64,
    pub quartermaster: u64,
    pub platoon: u64,
    pub squad: u64,
    pub execution: u64,
}
impl Default for Cadences {
    fn default() -> Self {
        Self {
            strategy: 150,
            operations: 30,
            quartermaster: 15,
            platoon: 6,
            squad: 15,
            execution: 3,
        }
    }
}
/// Which formation decision rule a squad applies. `Heuristic` is the
/// mission-aware default; the five fixed controls pin one named mode wherever
/// that mode is applicable, so they can be compared under identical
/// execution. `Tactical` is a second, separate rule built only from legal
/// current facts (see `SquadController::tactical_mode`); it is a candidate
/// baseline, not a claimed improvement. No policy here is learned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectorPolicy {
    #[default]
    Heuristic,
    Tactical,
    Charge,
    Hold,
    Orbit,
    Encircle,
    Kite,
}
impl SelectorPolicy {
    /// Used to omit the default from serialized configs, so a legacy config
    /// round-trips unchanged and existing fingerprints stay valid.
    pub fn is_heuristic(&self) -> bool {
        *self == Self::Heuristic
    }
    /// The formation a fixed control pins, or `None` for the two rules
    /// (`Heuristic` and `Tactical`) that choose a mode from the situation.
    pub fn fixed_mode(self) -> Option<FormationMode> {
        match self {
            Self::Heuristic | Self::Tactical => None,
            Self::Charge => Some(FormationMode::Charge),
            Self::Hold => Some(FormationMode::Hold),
            Self::Orbit => Some(FormationMode::Orbit),
            Self::Encircle => Some(FormationMode::Encircle),
            Self::Kite => Some(FormationMode::Kite),
        }
    }
}
/// Complete platoon plan policy. Historical fixtures retain `Legacy`;
/// coordinated and learned policies share the same bounded plan candidates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatoonPolicy {
    #[default]
    Legacy,
    Coordinated,
    Direct,
    Screen,
    Pincer,
    Regroup,
    Learned,
}
impl PlatoonPolicy {
    pub fn is_legacy(&self) -> bool {
        *self == Self::Legacy
    }
}
/// Keep the earlier independent executors as an explicit comparison control.
/// New nonlegacy platoons coordinate engagement; legacy defenders also use
/// observed asset anchors under the coordinated execution policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatExecution {
    Historical,
    #[default]
    Coordinated,
    /// Experimental range/speed-aware approach pacing on aggressive raids.
    /// Includes the same shared engagement and asset defense as Coordinated.
    Synchronized,
}
impl CombatExecution {
    pub fn is_coordinated(&self) -> bool {
        *self == Self::Coordinated
    }
    pub fn coordinates_engagement(self) -> bool {
        self != Self::Historical
    }
}
/// Explicit Raid geometry reference; combat/fire focus remains independent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidManeuverAnchor {
    #[default]
    CombatFocus,
    ObservedObjective,
    ObservedObjectiveTempo,
}
impl RaidManeuverAnchor {
    pub fn is_combat_focus(&self) -> bool {
        *self == Self::CombatFocus
    }
    pub(crate) fn observes_objective(self) -> bool {
        matches!(self, Self::ObservedObjective | Self::ObservedObjectiveTempo)
    }
    fn validate(self, c: &BotConfig) -> Result<(), CoreError> {
        if self.observes_objective()
            && (c.platoon_policy == PlatoonPolicy::Legacy
                || c.combat_execution != CombatExecution::Coordinated
                || !c.terrain_positioning.is_off())
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}
/// Opt-in formation travel prediction. Nominal preserves qualified execution;
/// TurnAware uses available legal ground motion facts for bounded forecasting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TravelPrediction {
    #[default]
    Nominal,
    TurnAware,
}
impl TravelPrediction {
    pub fn is_nominal(&self) -> bool {
        *self == Self::Nominal
    }
}
/// Opt-in ordering of existing station candidates. Stable preserves the
/// qualified search order; Approach tries nearer points within each ring first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationOrdering {
    #[default]
    Stable,
    Approach,
}
impl StationOrdering {
    pub fn is_stable(&self) -> bool {
        *self == Self::Stable
    }
}
/// Preserve observed lateral lanes during a pre-combat Raid advance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TravelFormation {
    #[default]
    Assigned,
    Line,
}
impl TravelFormation {
    pub fn is_assigned(&self) -> bool {
        *self == Self::Assigned
    }
}
/// Opt-in legal-action restriction for learned Raid plan selection. `All`
/// preserves the qualified four-action mask; `NoScreen` removes Screen only
/// while a free learned Raid decision without a protected-asset goal is made.
/// `AssaultOnly` additionally removes unpermitted Regroup and single-squad Pincer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidPlanMask {
    #[default]
    All,
    NoScreen,
    /// Removes Screen and unpermitted Regroup from free Raid choices, and
    /// removes Pincer when fewer than two live squads exist.
    AssaultOnly,
}
impl RaidPlanMask {
    pub fn is_all(&self) -> bool {
        *self == Self::All
    }
}
/// Opt-in crossing guard for the combat `surround` phase. `Off` preserves the
/// qualified behaviour (no temporary travel waypoints once a focus exists).
/// `Separated` lets only units still closing on their firing station from
/// outside their own firing envelope receive bounded `steer_travel` detours
/// around fixed (in-envelope, held, settled or unengaged) friendly units.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurroundTransit {
    #[default]
    Off,
    Separated,
}
impl SurroundTransit {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}
/// Experimental firing-station recovery. Disabled preserves original allocation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StationRecovery {
    #[default]
    Disabled,
    Supported,
}
impl StationRecovery {
    pub fn is_disabled(&self) -> bool {
        *self == Self::Disabled
    }
}
/// Opt-in commitment readiness for Direct/Pincer Raids (ACH-1034). Off keeps the
/// original unconditional commit: every squad charges when the lead squad is
/// close, when a shared engagement ends, or when a timer expires. Gated stages
/// non-front squads at a standoff whose predicted arrival matches the front
/// squad's and commits only on a measurable readiness condition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementReadiness {
    #[default]
    Off,
    Gated,
}
impl EngagementReadiness {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}
/// Observation evidence is opt-in so existing campaigns keep their original
/// terminal behavior. Only event-time witnessed hostile destruction is supported.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DestructionEvidence {
    #[default]
    Off,
    Witnessed,
}
impl DestructionEvidence {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}
/// Optional current-contact aim preference; never authorizes movement or pursuit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedFireTarget {
    #[default]
    Off,
    CurrentCombatFocus,
    /// Diagnostic priority for the exact current Raid Destroy objective.
    MissionTargetFirst,
    /// Strike squads may prefer the in-range Destroy objective independently
    /// of whether they can reach the screening combat focus.
    RaidStrikeTargetFirst,
}
impl SharedFireTarget {
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BotConfig {
    pub doctrine: Doctrine,
    pub mission: MissionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<UnitId>,
    pub region: Region,
    pub rally: Point2,
    /// Requested Reach area around the rally, in world units. This is a
    /// declared objective, not an automatically adjusted formation tolerance.
    #[serde(skip_serializing_if = "is_default_arrival_radius")]
    pub arrival_radius: f32,
    #[serde(skip_serializing_if = "DestructionEvidence::is_off")]
    pub destruction_evidence: DestructionEvidence,
    pub deadline: Tick,
    pub delivery_deadline: Option<Tick>,
    pub expires: Tick,
    pub budget: ResourceAmount,
    pub request_reinforcement: bool,
    pub product: String,
    /// Combat units per squad at initial assignment. Later deliveries and
    /// returning scouts retain their existing membership behavior.
    #[serde(skip_serializing_if = "is_default_initial_squad_size")]
    pub initial_squad_size: usize,
    pub cadences: Cadences,
    #[serde(skip_serializing_if = "SelectorPolicy::is_heuristic")]
    pub selector: SelectorPolicy,
    /// Optional shared actor for squads with authority to select their formation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad_model: Option<crate::policy::DensePolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad_sampling_seed: Option<u64>,
    #[serde(skip_serializing_if = "is_false")]
    pub squad_trace: bool,
    #[serde(skip_serializing_if = "PlatoonPolicy::is_legacy")]
    pub platoon_policy: PlatoonPolicy,
    #[serde(skip_serializing_if = "CombatExecution::is_coordinated")]
    pub combat_execution: CombatExecution,
    /// Opt-in native hull alignment for idle units whose restricted turret
    /// cannot bear on a current legal target contact (ACH-1088).
    #[serde(skip_serializing_if = "is_false")]
    pub idle_arc_alignment: bool,
    #[serde(skip_serializing_if = "TravelPrediction::is_nominal")]
    pub travel_prediction: TravelPrediction,
    #[serde(skip_serializing_if = "StationOrdering::is_stable")]
    pub station_ordering: StationOrdering,
    #[serde(skip_serializing_if = "TravelFormation::is_assigned")]
    pub travel_formation: TravelFormation,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platoon_model: Option<crate::policy::DensePolicy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy_sampling: Option<crate::platoon_policy::PolicySamplingConfig>,
    #[serde(skip_serializing_if = "crate::platoon_policy::PolicyTeacher::is_coordinated")]
    pub policy_teacher: crate::platoon_policy::PolicyTeacher,
    #[serde(skip_serializing_if = "is_false")]
    pub policy_teacher_rollout: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub policy_trace: bool,
    #[serde(
        skip_serializing_if = "crate::brains::withdrawal::WithdrawalApproach::is_threat_aware"
    )]
    pub withdrawal_approach: crate::brains::withdrawal::WithdrawalApproach,
    /// Optional asset-leashed patrol and support stations for Defend.
    #[serde(skip_serializing_if = "crate::brains::active_defense::ActiveDefenseMode::is_off")]
    pub active_defense: crate::brains::active_defense::ActiveDefenseMode,
    /// Optional protected group, escort and screen for an ordered withdrawal.
    #[serde(
        skip_serializing_if = "crate::brains::orderly_withdrawal::OrderlyWithdrawalMode::is_legacy"
    )]
    pub orderly_withdrawal: crate::brains::orderly_withdrawal::OrderlyWithdrawalMode,
    #[serde(skip_serializing_if = "RaidPlanMask::is_all")]
    pub raid_plan_mask: RaidPlanMask,
    #[serde(skip_serializing_if = "SurroundTransit::is_off")]
    pub surround_transit: SurroundTransit,
    #[serde(skip_serializing_if = "SharedFireTarget::is_off")]
    pub shared_fire_target: SharedFireTarget,
    #[serde(skip_serializing_if = "RaidManeuverAnchor::is_combat_focus")]
    pub raid_maneuver_anchor: RaidManeuverAnchor,
    #[serde(skip_serializing_if = "StationRecovery::is_disabled")]
    pub station_recovery: StationRecovery,
    /// Prefer useful class-exclusive high-ground stations when terrain permits.
    #[serde(skip_serializing_if = "TerrainPositioning::is_off")]
    pub terrain_positioning: TerrainPositioning,
    /// Diagnostic station/default intervention; absent preserves existing positioning.
    #[serde(skip_serializing_if = "crate::terrain_station_capture::TerrainStationChoice::is_off")]
    pub terrain_station_choice: crate::terrain_station_capture::TerrainStationChoice,
    /// Explicit finite parent refusal request; absent preserves all command paths.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terrain_refusal: Option<crate::terrain_refusal::TerrainRefusalRequest>,
    /// Complete movement-group executor transaction; absent preserves all paths.
    #[serde(skip_serializing_if="Option::is_none")]
    pub coherent_terrain_execution: Option<crate::coherent_terrain::CoherentTerrainExecution>,
    #[serde(skip_serializing_if = "TerrainNavigation::is_off")]
    pub terrain_navigation: TerrainNavigation,
    /// Allow an otherwise-blocked factory-exit escape to retry at physical combat-body clearance.
    #[serde(skip_serializing_if = "is_false")]
    pub terrain_combat_egress_recovery: bool,
    /// Experimental acknowledged reset/replay and finite stop for stalled
    /// Withdraw moves. This never changes the roster or authorizes release.
    #[serde(skip_serializing_if = "is_false")]
    pub recover_progress_v1: bool,
    /// Fixed route-kind intervention; both arms use Safer's refresh schedule.
    #[serde(skip_serializing_if = "crate::terrain_navigation::TerrainRoutePin::is_off")]
    pub terrain_route_pin: crate::terrain_navigation::TerrainRoutePin,
    #[serde(skip_serializing_if = "is_false")]
    pub terrain_selection_capture: bool,
    /// Full observed route producer evidence for the separately bounded study.
    #[serde(skip_serializing_if="is_false")]
    pub terrain_headroom_capture: bool,
    /// Passive factory station/ingress diagnostics, omitted when disabled.
    #[serde(skip_serializing_if="is_false")]
    pub ingress_witness_capture: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terrain_route_model: Option<crate::policy::DensePolicy>,
    /// Keep one authorized observer inside the named factory's known sight
    /// annulus. Geometry is not destruction evidence or a terrain LOS claim.
    #[serde(skip_serializing_if = "is_false")]
    pub maintain_target_sight: bool,
    /// Opt-in evasive reconnaissance and explicit unit job assignments.
    #[serde(skip_serializing_if = "crate::scouting::ScoutingConfig::is_off")]
    pub scouting: crate::scouting::ScoutingConfig,
    /// Opt-in readiness gate for collective commitment (ACH-1034).
    #[serde(skip_serializing_if = "EngagementReadiness::is_off")]
    pub engagement_readiness: EngagementReadiness,
    /// Optional interval in ticks between learned platoon policy queries.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_decision_interval: Option<u64>,
}
impl Default for BotConfig {
    fn default() -> Self {
        Self {
            doctrine: Doctrine::Preserve,
            mission: MissionKind::Hold,
            target: None,
            region: Region {
                center: Point2::new(250.0, 200.0),
                radius: 230.0,
            },
            rally: Point2::new(100.0, 200.0),
            arrival_radius: 24.0,
            destruction_evidence: DestructionEvidence::Off,
            deadline: Tick(240),
            delivery_deadline: None,
            expires: Tick(300),
            budget: ResourceAmount::new(200.0, 200.0),
            request_reinforcement: false,
            product: "fixture-ranger".into(),
            initial_squad_size: 2,
            cadences: Cadences::default(),
            selector: SelectorPolicy::Heuristic,
            squad_model: None,
            squad_sampling_seed: None,
            squad_trace: false,
            platoon_policy: PlatoonPolicy::Legacy,
            combat_execution: CombatExecution::Coordinated,
            idle_arc_alignment: false,
            travel_prediction: TravelPrediction::Nominal,
            station_ordering: StationOrdering::Stable,
            travel_formation: TravelFormation::Assigned,
            platoon_model: None,
            policy_sampling: None,
            policy_teacher: Default::default(),
            policy_teacher_rollout: false,
            policy_trace: false,
            withdrawal_approach: Default::default(),
            active_defense: Default::default(),
            orderly_withdrawal: Default::default(),
            raid_plan_mask: RaidPlanMask::All,
            surround_transit: SurroundTransit::Off,
            shared_fire_target: SharedFireTarget::Off,
            raid_maneuver_anchor: RaidManeuverAnchor::CombatFocus,
            station_recovery: StationRecovery::Disabled,
            terrain_positioning: TerrainPositioning::Off,
            terrain_station_choice: Default::default(),
            terrain_refusal: None,
            coherent_terrain_execution: None,
            terrain_navigation: TerrainNavigation::Off,
            terrain_combat_egress_recovery: false,
            recover_progress_v1: false,
            terrain_route_pin: Default::default(),
            terrain_selection_capture: false,
            terrain_headroom_capture: false,
            ingress_witness_capture: false,
            terrain_route_model: None,
            maintain_target_sight: false,
            scouting: Default::default(),
            engagement_readiness: EngagementReadiness::Off,
            policy_decision_interval: None,
        }
    }
}
fn is_false(value: &bool) -> bool {
    !*value
}
fn is_default_arrival_radius(value: &f32) -> bool {
    *value == 24.0
}
fn is_default_initial_squad_size(value: &usize) -> bool {
    *value == 2
}
use crate::brains::{
    operations::OperationsController,
    platoon::PlatoonController,
    platoon_plan::{PlanStage, PlatoonPlanKind, PlatoonPlanner, SquadDirective},
    quartermaster::{QuartermasterController, SupplyInput},
    squad::SquadController,
    strategy::StrategyController,
    unit::{ExecutionContext, UnitExecutor},
};
use std::collections::{BTreeMap, BTreeSet};
#[path = "runtime_shared_fire_lifecycle.rs"]
mod shared_fire_lifecycle;
use shared_fire_lifecycle::SharedFireLifecycle;
#[path = "runtime_team.rs"]
mod team_execution;
pub(crate) use team_execution::PlatoonBinding;
pub struct HierarchyBot {
    binding: Option<PlatoonBinding>,
    opening_wait_for_reserves: bool,
    team_rescue_reach_names: Option<Vec<UnitId>>,
    pub config: BotConfig,
    pub roster: Roster,
    pub quartermaster: QuartermasterController,
    book: MissionBook,
    ledger: BudgetLedger,
    scheduler: Scheduler,
    strategy: StrategyController,
    operations: OperationsController,
    platoon: PlatoonController,
    planner: PlatoonPlanner,
    waypoint_settler: crate::brains::unit::UnitWaypointSettler,
    combat_positioner: crate::combat_positioning::CombatPositioner,
    withdrawal_navigator: crate::brains::withdrawal::WithdrawalNavigator,
    active_defense: crate::brains::active_defense::ActiveDefense,
    orderly_withdrawal: crate::brains::orderly_withdrawal::OrderlyWithdrawal,
    assault_navigator: crate::brains::assault::PersistentAssaultNavigator,
    terrain_navigator: crate::terrain_navigation::TerrainNavigator,
    progress_recovery: crate::progress_recovery_runtime::ProgressRecoveryRuntime,
    terrain_refusal: crate::terrain_refusal::TerrainRefusal,
    /// Opt-in typed rescue parent intake (ACH-1221); `None` by default.
    rescue_parent: Option<Box<crate::team::rescue_parent::RescueParentRuntime>>,
    refuge_destination: Option<crate::team::refuge_destination::RefugeDestinationState>,
    refuge_resets: BTreeMap<UnitId,RefugeReset>,
    refuge_authority: Option<RefugeAuthorityLifetime>,
    refuge_controls: BTreeMap<ProposalId,(UnitId,bool)>,
    refuge_automatic: bool,
    refuge_settlement: bool,
    refuge_intake_snapshot: Option<ActorSnapshot>,
    refuge_next_authorization: u64,
    rescue_post_transfer: bool,
    rescue_original: Option<(MissionOrder, Vec<UnitId>)>,
    rescue_evidence: Option<crate::team::rescue_evidence::CapturedRescueEvidence>,
    refuge_intake: Option<crate::team::refuge_intake::RefugeIntake>,
    refuge_evaluation: Option<crate::team::refuge_intake::RefugeEvaluation>,
    refuge_refusal: Option<CoreError>,
    approach_pacer: crate::brains::sync_approach::ApproachPacer,
    shared_fire: SharedFireLifecycle,
    station_roles: station_target_roles::RoleState,
    shared_focus: Option<(MissionKey, UnitId)>,
    plan_directives: BTreeMap<SquadId, SquadDirective>,
    plan_intents: BTreeMap<SquadId, ExecutionIntent>,
    policy_random: u64,
    plan_mission: Option<MissionKey>,
    plan_context: crate::platoon_policy::PlatoonPolicyContext,
    last_policy_tick: Option<Tick>,
    last_policy_plan: Option<crate::brains::platoon_plan::PlatoonPlanKind>,
    last_plan_detail: Option<String>,
    squads: BTreeMap<SquadId, SquadController>,
    /// TeamRuntime carries this latch across all subordinate workers.
    pub(crate) squad_opening_choice_seen: bool,
    pub(crate) squad_deferred_choice: crate::squad_policy::DeferredSquadChoice,
    pub(crate) squad_post_contact_spent: bool,
    members: BTreeMap<SquadId, Vec<UnitId>>,
    /// Reused only within one synchronous membership pass; never snapshot authority.
    unit_scratch: Vec<UnitId>,
    last_report: Option<MissionReport>,
    request: Option<CapabilityRequest>,
    next_proposal: u64,
    started: bool,
    last_tick: Option<Tick>,
    scout: crate::scouting::ScoutController,
    scout_home: BTreeMap<UnitId, SquadId>,
    scout_labels: BTreeMap<UnitId, &'static str>,
    /// Opt-in observe-only stage timers (ACH-1093); `None` by default.
    stage_profile: Option<Box<crate::stage_profile::StageProfile>>,
}
/// Controller identity that owns units while a reconnaissance job is active.
const SCOUT_OWNER: ControllerId = ControllerId(4);
fn platoon_snapshot_without_scouts(
    snapshot: &ActorSnapshot,
    detached: &BTreeSet<UnitId>,
) -> ActorSnapshot {
    let mut view = snapshot.clone();
    view.units.retain(|unit| !detached.contains(&unit.id));
    view.own_kinematics.retain(|id, _| !detached.contains(id));
    view.own_sight_ranges.retain(|id, _| !detached.contains(id));
    view.own_movement_classes
        .retain(|id, _| !detached.contains(id));
    view
}
impl HierarchyBot {
    pub(crate) fn set_opening_factory_release_lanes(
        &mut self,
        lanes: crate::factory_release_lanes::FactoryReleaseLanes,
    ) {
        self.combat_positioner.set_factory_release_lanes(lanes);
    }
    pub fn new(config: BotConfig) -> Result<Self, CoreError> {
        if (!config.active_defense.is_off() || !config.orderly_withdrawal.is_legacy())
            && (config.platoon_policy == PlatoonPolicy::Legacy
                || !config.combat_execution.coordinates_engagement())
        {
            return Err(CoreError::InvalidInput);
        }
        if !config.shared_fire_target.is_off()
            && (config.platoon_policy == PlatoonPolicy::Legacy
                || config.combat_execution != CombatExecution::Coordinated)
        {
            return Err(CoreError::InvalidInput);
        }
        crate::coherent_terrain::validate(&config)?;
        config.raid_maneuver_anchor.validate(&config)?;
        if !config.terrain_station_choice.is_off() && config.terrain_positioning.is_off() {
            return Err(CoreError::InvalidInput);
        }
        if !config.terrain_positioning.is_off()
            && (config.platoon_policy == PlatoonPolicy::Legacy
                || !config.combat_execution.coordinates_engagement())
        {
            return Err(CoreError::InvalidInput);
        }
        // This capture contract supports the ordinary source navigator only.
        // Off is legal and explicitly has no route producer.
        if config.terrain_headroom_capture && config.coherent_terrain_execution.is_some() {
            return Err(CoreError::InvalidInput);
        }
        if !config.terrain_route_pin.is_off() && config.terrain_navigation.is_off() {
            return Err(CoreError::InvalidInput);
        }
        if !config.terrain_navigation.is_off()
            && (config.platoon_policy == PlatoonPolicy::Legacy
                || !config.combat_execution.coordinates_engagement())
        {
            return Err(CoreError::InvalidInput);
        }
        if let Some(model) = &config.terrain_route_model {
            crate::terrain_route_policy::validate_route_model(model)?;
        }
        if config.terrain_navigation == TerrainNavigation::Learned
            && config.terrain_route_model.is_none()
        {
            return Err(CoreError::Missing);
        }
        if config.combat_execution == CombatExecution::Historical
            && (!config.travel_prediction.is_nominal()
                || !config.station_ordering.is_stable()
                || !config.travel_formation.is_assigned()
                || !config.surround_transit.is_off())
        {
            return Err(CoreError::InvalidInput);
        }
        if let Some(model) = &config.platoon_model {
            crate::platoon_policy::validate_model(model)?;
        }
        if let Some(model) = &config.squad_model {
            crate::squad_policy::validate_model(model)?;
            if matches!(
                model.feature_schema.as_str(),
                crate::squad_policy::OPENING_ROLE_FEATURE_SCHEMA
                    | crate::squad_policy::DEFERRED_ROLE_FEATURE_SCHEMA
                    | crate::squad_policy::POST_CONTACT_FEATURE_SCHEMA
            ) && config.platoon_policy == PlatoonPolicy::Legacy
            {
                return Err(CoreError::UnsupportedConstraint);
            }
        } else if config.squad_sampling_seed.is_some() {
            return Err(CoreError::InvalidInput);
        }
        if config.platoon_policy == PlatoonPolicy::Learned && config.platoon_model.is_none() {
            return Err(CoreError::Missing);
        }
        if config.policy_decision_interval == Some(0) {
            return Err(CoreError::InvalidInput);
        }
        if !config.withdrawal_approach.is_threat_aware()
            && config.platoon_policy == PlatoonPolicy::Legacy
        {
            return Err(CoreError::InvalidInput);
        }
        if (config.policy_sampling.is_some() || config.policy_teacher_rollout)
            && config.platoon_policy != PlatoonPolicy::Learned
            || config.policy_sampling.is_some() && config.policy_teacher_rollout
        {
            return Err(CoreError::InvalidInput);
        }
        let mut terrain_refusal = crate::terrain_refusal::TerrainRefusal::default();
        if let Some(request) = &config.terrain_refusal {
            if config.platoon_policy == PlatoonPolicy::Legacy
                || !config.combat_execution.coordinates_engagement()
                || config.recover_progress_v1 {
                return Err(CoreError::InvalidInput);
            }
            terrain_refusal.configure(request.clone())?;
        }
        config.scouting.validate()?;
        let scout = crate::scouting::ScoutController::with_jitter(
            config.scouting.seed,
            config.scouting.jitter,
        );
        let policy_random = config.policy_sampling.as_ref().map_or(0, |s| s.seed);
        let c = &config.cadences;
        if [
            c.strategy,
            c.operations,
            c.quartermaster,
            c.platoon,
            c.squad,
            c.execution,
        ]
        .contains(&0)
            || !(1..=32).contains(&config.initial_squad_size)
            || config.deadline.0 == 0
            || config
                .delivery_deadline
                .is_some_and(|t| t.0 == 0 || t > config.deadline)
            || config.expires < config.deadline
            || !config.region.valid()
            || !config.rally.finite()
            || !config.arrival_radius.is_finite()
            || config.arrival_radius <= 0.0
            || (matches!(config.mission, MissionKind::Withdraw | MissionKind::Hold)
                && (config.mission != MissionKind::Hold || config.doctrine != Doctrine::Sacrifice)
                && config.region.center.distance(config.rally) + config.arrival_radius
                    > config.region.radius + 0.01)
            || !config.region.contains(config.rally)
            || !config.budget.valid()
            || (config.mission == MissionKind::Delay && config.doctrine != Doctrine::Sacrifice)
            || (config.mission == MissionKind::Defend && config.target.is_none())
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            binding: None,
            opening_wait_for_reserves: false,
            team_rescue_reach_names: None,
            config,
            roster: Roster::default(),
            quartermaster: QuartermasterController::default(),
            book: MissionBook::default(),
            ledger: BudgetLedger::default(),
            scheduler: Scheduler::default(),
            strategy: StrategyController,
            operations: OperationsController,
            platoon: PlatoonController::default(),
            planner: PlatoonPlanner::default(),
            waypoint_settler: Default::default(),
            combat_positioner: Default::default(),
            withdrawal_navigator: Default::default(),
            active_defense: Default::default(),
            orderly_withdrawal: Default::default(),
            assault_navigator: Default::default(),
            terrain_navigator: Default::default(),
            progress_recovery: Default::default(),
            terrain_refusal,
            rescue_parent: None,
            refuge_destination: None,
            refuge_resets: Default::default(),
            refuge_authority: None,
            refuge_controls: Default::default(),
            refuge_automatic: false,
            refuge_settlement: false,
            refuge_intake_snapshot: None,
            refuge_next_authorization: 1,
            rescue_post_transfer: false,
            rescue_original: None,
            rescue_evidence: None,
            refuge_intake: None,
            refuge_evaluation: None,
            refuge_refusal: None,
            approach_pacer: Default::default(),
            shared_fire: Default::default(),
            station_roles: Default::default(),
            shared_focus: None,
            plan_directives: BTreeMap::new(),
            plan_intents: BTreeMap::new(),
            policy_random,
            plan_mission: None,
            plan_context: Default::default(),
            last_policy_tick: None,
            last_policy_plan: None,
            last_plan_detail: None,
            squads: BTreeMap::new(),
            squad_opening_choice_seen: false,
            squad_deferred_choice: Default::default(),
            squad_post_contact_spent: false,
            members: BTreeMap::new(),
            unit_scratch: Vec::new(),
            last_report: None,
            request: None,
            next_proposal: 0,
            started: false,
            last_tick: None,
            scout,
            scout_home: BTreeMap::new(),
            scout_labels: BTreeMap::new(),
            stage_profile: None,
        })
    }
    /// Opt-in typed rescue parent intake for a standalone orderly-withdrawal bot (ACH-1221). Default off; refused for
    /// platoon workers, whose rescue trigger and child creation do not exist (ACH-1044 P4).
    pub fn enable_rescue_parent(
        &mut self,
        config: crate::team::rescue_parent::RescueParentConfig,
    ) -> Result<(), CoreError> {
        if config.enforceable.metal || config.enforceable.energy {
            // This bot has no runtime loss-budget executor. A caller flag cannot create one.
            return Err(CoreError::UnsupportedConstraint);
        }
        if self.binding.is_some()
            || self.config.orderly_withdrawal.is_legacy()
            || self.rescue_parent.is_some()
            || self.config.terrain_refusal.is_some()
        {
            return Err(CoreError::AuthorityViolation);
        }
        self.rescue_parent = Some(Box::new(
            crate::team::rescue_parent::RescueParentRuntime::new(config)
                .map_err(|_| CoreError::InvalidInput)?,
        ));
        Ok(())
    }
    pub fn rescue_parent(&self) -> Option<&crate::team::rescue_parent::RescueParentRuntime> {
        self.rescue_parent.as_deref()
    }
    /// Current legal, pre-tactical evidence; no route, support or readiness is invented.
    /// Available only after a successful current step while rescue is enabled.
    pub fn rescue_evidence(&self) -> Option<&crate::team::rescue_evidence::CapturedRescueEvidence> {
        self.rescue_evidence.as_ref()
    }
    pub(crate) fn mission_book(&self) -> &MissionBook {
        &self.book
    }
    /// Explicit rescue-only immutable named Reach obligation. Default workers
    /// retain their existing semantics; this grants no transfer/release power.
    pub(crate) fn bind_team_rescue_reach_names(&mut self,names:&[UnitId])->Result<(),CoreError> {
        if names.is_empty() || names.len()>128 || names.iter().any(|u|u.0==0)
            || !names.windows(2).all(|w|w[0]<w[1])
            || self.config.orderly_withdrawal.is_legacy()
            || self.binding.as_ref().is_none_or(|b|b.assigned.iter().copied().collect::<Vec<_>>()!=names)
            || self.book.active().is_none_or(|o|o.kind!=MissionKind::Withdraw || !matches!(o.success,SuccessCondition::Reach {..}))
            || self.team_rescue_reach_names.as_ref().is_some_and(|old|old!=names)
        {return Err(CoreError::AuthorityViolation);}
        self.team_rescue_reach_names=Some(names.to_vec());
        Ok(())
    }
    pub(crate) fn close_team_rescue_original(&mut self, closure:MissionClosure)->Result<(),CoreError> {
        if self.binding.is_none() || self.book.active().is_none_or(|o|o.kind!=MissionKind::Withdraw || o.key()!=closure.mission) {
            return Err(CoreError::AuthorityViolation);
        }
        let mut report=MissionReport::status(closure.mission,closure.status);
        report.terminal_reason=Some(closure.reason);self.book.report(report)
    }
    pub(crate) fn capture_team_rescue(
        &self,
        original: &MissionOrder,
        snapshot: &ActorSnapshot,
        cohort: &[crate::team::rescue_authority::RescueUnitBinding],
    ) -> Result<crate::team::rescue_evidence::CapturedRescueEvidence, CoreError> {
        if self.binding.is_none()
            || self.book.state().terminal()
            || self.config.orderly_withdrawal.is_legacy()
        {
            return Err(CoreError::AuthorityViolation);
        }
        let active = self.book.active().ok_or(CoreError::Missing)?;
        if active.kind != MissionKind::Withdraw {
            return Err(CoreError::UnsupportedConstraint);
        }
        let ids = cohort.iter().map(|binding| binding.unit).collect::<Vec<_>>();
        let observation = self.orderly_withdrawal.observe_current(
            active, snapshot, &ids, false, self.config.orderly_withdrawal,
        );
        crate::team::rescue_evidence::CapturedRescueEvidence::capture_observation(
            original, active, snapshot, &observation, cohort, Default::default(),
            active.deadline.min(active.expires),
        ).map_err(|_| CoreError::InvalidInput)
    }
    pub fn refuge_evaluation(&self) -> Option<&crate::team::refuge_intake::RefugeEvaluation> {
        self.refuge_evaluation.as_ref()
    }
    pub fn refuge_refusal(&self) -> Option<&CoreError> {self.refuge_refusal.as_ref()}
    pub fn refuge_parent_proposal(&self) -> Option<crate::team::refuge_intake::RefugeParentProposal> {
        self.refuge_evaluation.as_ref()?.proposal(self.rescue_evidence.as_ref()?)
    }
    /// Explicit opt-in one-step intake. Missing future input is never refreshed from a cached hash.
    pub fn step_with_refuge(&mut self,s:&ActorSnapshot,feedback:&AdapterFeedback,
        intake:&crate::team::refuge_intake::RefugeIntake) -> Result<BotStep,CoreError> {
        self.rescue_evidence=None;self.refuge_evaluation=None;self.refuge_refusal=None;
        if (self.rescue_parent.is_none() && self.refuge_destination.is_none()) || self.binding.is_some() || self.config.orderly_withdrawal.is_legacy() {
            return Err(CoreError::AuthorityViolation);
        }
        intake.validate_at(s)?;
        self.refuge_intake=Some(intake.clone());
        let result=self.step(s,feedback);
        self.refuge_intake=None;
        result
    }
    /// Legacy digest-only posting fails closed. Read `rescue_evidence`, narrow its expiry,
    /// then use `post_rescue_assessment_bound` with the exact current capture.
    pub fn post_rescue_assessment(&mut self, _now:Tick, _digest:u64, _evidence_expires:Tick)
        -> Result<(),crate::team::rescue_parent::ParentRefusal> {
        use crate::team::rescue_parent::ParentRefusal;
        Err(if self.rescue_parent.is_none() {ParentRefusal::Disabled} else {ParentRefusal::UnboundAssessment})
    }
    pub fn post_rescue_assessment_bound(&mut self, now:Tick, digest:u64,
        evidence:crate::team::rescue_evidence::CapturedRescueEvidence)
        -> Result<(),crate::team::rescue_parent::ParentRefusal> {
        use crate::team::{rescue_parent::ParentRefusal,rescue_evidence::EvidenceRefusal};
        if self.rescue_parent.is_none() {return Err(ParentRefusal::Disabled);}
        let fresh=self.rescue_evidence.as_ref().ok_or(ParentRefusal::Evidence(EvidenceRefusal::MissingReport))?;
        if self.binding.is_some() || self.last_tick!=Some(now) || evidence.observed_at()!=now || evidence.expires()>fresh.expires()
            || evidence.revalidate(fresh,now).is_err()
            || self.book.active()!=Some(evidence.active()) || self.book.state().terminal()
            || evidence.cohort()!=self.rescue_current_from_members(now,evidence.active()).current_cohort.as_slice()
        {return Err(ParentRefusal::Evidence(EvidenceRefusal::Stale));}
        self.rescue_parent.as_mut().unwrap().post_assessment_bound(now,digest,evidence)
    }
    /// Submit a typed parent response. It is queued and consumed on the next Operations cadence.
    pub fn submit_rescue_response(
        &mut self,
        now: Tick,
        response: crate::team::rescue_parent::ParentResponse,
    ) -> Result<crate::team::rescue_parent::SubmitOutcome, crate::team::rescue_parent::ParentRefusal>
    {
        match self.rescue_parent.as_mut() {
            Some(rescue) => rescue.submit(now, response),
            None => Err(crate::team::rescue_parent::ParentRefusal::Disabled),
        }
    }
    fn rescue_current_from_members(&self, now:Tick, active:&MissionOrder)
        -> crate::team::rescue_authority::CurrentRescueAuthority {
        use crate::team::rescue_authority::{CurrentRescueAuthority,RescueUnitBinding};
        let ids:BTreeSet<_>=self.members.values().flatten().copied().collect();
        let current_cohort=ids.into_iter().filter_map(|unit| self.roster.token(unit).map(|token|
            RescueUnitBinding {unit,token,platoon:None,mission_recipient:active.recipient})).collect();
        // Standalone only: there is no platoon binding; each squad's actual token is retained.
        CurrentRescueAuthority {now,mission:active.key(),roster_revision:active.roster_revision,
            parent:active.parent,mission_active:!self.book.state().terminal(),
            mission_expires:active.expires,mission_deadline:active.deadline,
            evidence_unchanged:false,current_cohort}
    }
    fn refresh_rescue_evidence(&mut self, s:&ActorSnapshot) {
        use crate::team::rescue_evidence::{CapturedRescueEvidence,SuppliedRescueFacts};
        self.rescue_evidence=None;
        if self.rescue_parent.is_none() || self.binding.is_some() || self.book.state().terminal() {return;}
        let Some(active)=self.book.active().cloned().filter(|o|o.kind==MissionKind::Withdraw) else {return;};
        let controlled:Vec<_>=self.members.values().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect();
        if controlled.is_empty() {return;}
        if self.rescue_original.as_ref().is_none_or(|(o,_)|o.id!=active.id) {
            self.rescue_original=Some((active.clone(),controlled.clone()));
        }
        let (original,original_cohort)=self.rescue_original.as_ref().unwrap();
        if original_cohort!=&controlled {return;}
        let current=self.rescue_current_from_members(s.tick,&active);
        let observation=self.orderly_withdrawal.observe_current(&active,s,&controlled,false,self.config.orderly_withdrawal);
        if let Some(intake)=self.refuge_intake.as_ref() {
            if self.refuge_evaluation.is_none() && self.refuge_refusal.is_none() {
                match intake.evaluate(s,&active,&controlled) {
                    Ok(evaluation)=>self.refuge_evaluation=Some(evaluation),
                    Err(reason)=>self.refuge_refusal=Some(reason),
                }
            }
            if self.refuge_evaluation.as_ref().is_none_or(|e|e.request.mission!=active.key()) {return;}
        }
        let supplied=match self.refuge_evaluation.as_ref() {
            Some(e)=>SuppliedRescueFacts {route:e.route.as_ref(),refuge:Some(&e.assessment),request:Some(&e.request),
                readiness:&e.readiness,armed_table:Some(&e.table)},
            None=>SuppliedRescueFacts::default(),
        };
        self.rescue_evidence=CapturedRescueEvidence::capture_observation(original,&active,s,&observation,
            &current.current_cohort,supplied,active.deadline.min(active.expires)).ok();
    }
    /// One rescue-parent cadence: consume parent input, apply an accepted revision through the mission book, and
    /// submit the native cancel barrier through the ordinary scheduler under each unit's captured token.
    fn drive_rescue_parent(
        &mut self,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
        order_acks: &mut Vec<OrderAck>,
        cancels: &mut Vec<(UnitId, ProposalId)>,
        proposed: &mut usize,
    ) -> Result<(), CoreError> {
        use crate::team::rescue_parent::{CadenceInput, MAX_PARENT_EVENTS};
        let Some(active) = self.book.active().cloned() else {
            return Ok(());
        };
        self.refresh_rescue_evidence(s);
        let current=self.rescue_current_from_members(s.tick,&active);
        let Some(rescue) = self.rescue_parent.as_mut() else {
            return Ok(());
        };
        let total = |r: &crate::team::rescue_parent::RescueParentRuntime| {
            r.events().count() as u64 + r.events_dropped()
        };
        let seen = total(rescue);
        let output = rescue.cadence(CadenceInput {
            now: s.tick,
            current,
            evidence: self.rescue_evidence.as_ref(),
            consume_response: s.tick.0.is_multiple_of(self.config.cadences.operations),
            active: &active,
        });
        if let Some(apply) = output.apply {
            let after=apply.order.clone();
            let ack = self.book.apply(apply.order, s.tick);
            let committed=rescue.mission_ack_order(s.tick, &ack);
            if matches!(committed,Ok(crate::team::rescue_ledger::CommitOutcome::Committed))
                && let Some(evaluation)=self.refuge_evaluation.as_mut() {
                    evaluation.acknowledge(&active,&after,&ack);
                }
            if ack.result == AckResult::Accepted {
                self.last_report = None;
            }
            order_acks.push(ack);
        }
        for request in rescue.take_barrier_requests() {
            // The barrier is valid only under the token captured with the authority.
            if self.roster.token(request.unit) != Some(request.token) {
                continue;
            }
            self.next_proposal = self
                .next_proposal
                .checked_add(1)
                .ok_or(CoreError::InvalidInput)?;
            let id = ProposalId(self.next_proposal);
            self.scheduler.submit(CommandProposal {
                id,
                owner: request.token.owner,
                epoch: request.token.epoch,
                mission: None,
                valid_until: Tick(s.tick.0.saturating_add(30)),
                command: CoreCommand::CancelOrders { unit: request.unit },
            });
            cancels.push((request.unit, id));
            *proposed += 1;
        }
        let fresh = (total(rescue) - seen).min(MAX_PARENT_EVENTS as u64) as usize;
        let skip = rescue.events().count().saturating_sub(fresh);
        for fact in rescue.events().skip(skip) {
            events.push(event(
                Tier::Operations,
                "rescue_parent",
                Some(active.key()),
                format!("{fact:?}"),
            ));
        }
        Ok(())
    }
    /// Parent-issued job change. The latest active job for a unit wins.
    pub fn assign_scout_job(&mut self, job: crate::scouting::ScoutJob) -> Result<(), CoreError> {
        if self.config.scouting.policy != crate::scouting::ScoutingPolicy::Evasive {
            return Err(CoreError::UnsupportedConstraint);
        }
        let mut candidate = self.config.scouting.clone();
        candidate.jobs.push(job);
        candidate.validate()?;
        self.config.scouting = candidate;
        Ok(())
    }
    /// End every active job of `unit` at `at`, returning it to squad control.
    pub fn release_scout_job(&mut self, unit: UnitId, at: Tick) -> Result<(), CoreError> {
        let mut released = false;
        for job in &mut self.config.scouting.jobs {
            if job.unit == unit && job.active_at(at) && job.from < at {
                job.until = Some(at);
                released = true;
            }
        }
        if released {
            Ok(())
        } else {
            Err(CoreError::Missing)
        }
    }
    /// Synchronize ownership with the active jobs and return recon assignments.
    fn sync_scouts(
        &mut self,
        order: &MissionOrder,
        terminal: bool,
        s: &ActorSnapshot,
        events: &mut Vec<DecisionEvent>,
    ) -> Vec<crate::scouting::ScoutAssignmentView> {
        use crate::scouting::{ScoutAssignmentView, ScoutJobKind, ScoutingPolicy};
        if self.config.scouting.policy != ScoutingPolicy::Evasive {
            return vec![];
        }
        let authority = !terminal
            && s.tick < order.deadline.min(order.expires)
            && order.kind != MissionKind::Withdraw
            && order.deviations.contains(&PermittedDeviation::Reposition);
        let assigned: BTreeSet<UnitId> = self.config.scouting.jobs.iter().map(|j| j.unit).collect();
        let permitted = self.binding.as_ref().map(|b| b.assigned.clone());
        // Opening reserve handoffs retain their receiving epoch until native
        // movement/fire reset acknowledgments arrive. Detaching to scout owner
        // sooner would invalidate the already-issued reset proposals.
        let opening_blocked = self
            .binding
            .as_ref()
            .filter(|_| self.opening_wait_for_reserves)
            .map(|binding| binding.blocked.clone())
            .unwrap_or_default();
        let scout_owner = self.scout_owner();
        let mut views = vec![];
        for u in s.units.iter().filter(|u| {
            u.active
                && u.health > 0.0
                && u.role == UnitRole::Combat
                && permitted.as_ref().is_none_or(|ids| ids.contains(&u.id))
                && !opening_blocked.contains(&u.id)
        }) {
            let job = self.config.scouting.active_job(u.id, s.tick).cloned();
            let wants = authority
                && job
                    .as_ref()
                    .is_some_and(|j| j.kind == ScoutJobKind::Reconnaissance);
            let owned = self
                .roster
                .token(u.id)
                .is_some_and(|t| t.owner == scout_owner);
            let mut reason = None;
            if wants && !owned {
                if let Some(token) = self.roster.token(u.id)
                    && self
                        .roster
                        .transfer(u.id, token, scout_owner, s.tick)
                        .is_ok()
                {
                    let mut home = SquadId(1);
                    for (squad, units) in &mut self.members {
                        if let Some(index) = units.iter().position(|id| *id == u.id) {
                            units.remove(index);
                            home = *squad;
                        }
                    }
                    self.scout_home.insert(u.id, home);
                    reason = Some("detached from squad for reconnaissance");
                }
            } else if !wants && owned {
                let home = self.scout_home.remove(&u.id).unwrap_or(SquadId(1));
                if let Some(token) = self.roster.token(u.id)
                    && self
                        .roster
                        .transfer(u.id, token, self.squad_owner(home), s.tick)
                        .is_ok()
                {
                    self.scout.release(u.id);
                    self.members.entry(home).or_default().push(u.id);
                    self.squads.entry(home).or_default();
                    reason = Some("returned to squad control");
                }
            }
            if wants
                && self
                    .roster
                    .token(u.id)
                    .is_some_and(|t| t.owner == scout_owner)
            {
                views.push(ScoutAssignmentView {
                    unit: u.id,
                    area: job.as_ref().and_then(|j| j.area),
                });
            }
            if assigned.contains(&u.id) {
                let label = match (&job, authority) {
                    (Some(j), true) if j.kind == ScoutJobKind::Reconnaissance => "reconnaissance",
                    (Some(j), false) if j.kind == ScoutJobKind::Reconnaissance => {
                        "reconnaissance_suspended"
                    }
                    (Some(_), _) => "chaff",
                    (None, _) => "none",
                };
                let previous = self.scout_labels.insert(u.id, label);
                if previous.unwrap_or("none") != label || (reason.is_some() && previous.is_none()) {
                    events.push(DecisionEvent {
                        tier: Tier::Platoon,
                        event: "scout_assignment".into(),
                        mission: Some(order.key()),
                        unit: Some(u.id),
                        detail: plan_detail(&serde_json::json!({
                            "job": label,
                            "previous": previous.unwrap_or("none"),
                            "from": job.as_ref().map(|j| j.from.0),
                            "until": job.as_ref().and_then(|j| j.until).map(|t| t.0),
                            "area": job.as_ref().and_then(|j| j.area),
                            "authority": authority,
                            "detail": reason,
                            "inferred_from_definition": false,
                        }))
                        .unwrap_or_default(),
                    });
                }
            }
        }
        let alive: BTreeSet<UnitId> = s.units.iter().map(|u| u.id).collect();
        self.scout_home.retain(|id, _| alive.contains(id));
        self.scout_labels.retain(|id, _| alive.contains(id));
        views
    }
    pub fn mission(&self) -> Option<&MissionOrder> {
        self.book.active()
    }
    pub fn status(&self) -> MissionStatus {
        self.book.state()
    }
    pub fn status_reason(&self) -> Option<TerminalReason> {
        self.book.reason()
    }
    /// Opening-only parent authority; legacy and supplied-force workers retain
    /// their existing lost-force semantics.
    pub(crate) fn enable_opening_wait_for_reserves(&mut self) -> Result<(), CoreError> {
        if self.binding.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        self.opening_wait_for_reserves = true;
        Ok(())
    }
    pub(crate) fn revise_opening_subordinate(
        &mut self,
        config: BotConfig,
        order: MissionOrder,
        snapshot: &ActorSnapshot,
    ) -> Result<Vec<MissionClosure>, CoreError> {
        if !self.opening_wait_for_reserves || self.binding.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        let previous = self.book.active().ok_or(CoreError::Missing)?;
        if previous.id != order.id
            || previous.recipient != order.recipient
            || previous.revision.checked_add(1) != Some(order.revision)
        {
            return Err(CoreError::ConflictingRevision);
        }
        Self::new(config.clone())?;
        let closure_start = self.book.closures().len();
        self.book.set_opening_legal_targets(snapshot);
        match self.book.apply(order, snapshot.tick).result {
            AckResult::Accepted => {
                self.config = config;
                self.last_report = None;
                self.request = None;
                Ok(self.book.closures()[closure_start..].to_vec())
            }
            AckResult::Rejected(error) => Err(error),
            _ => Err(CoreError::ConflictingRevision),
        }
    }
    pub(crate) fn retire_opening_subordinate(&mut self) -> Result<(), CoreError> {
        if !self.opening_wait_for_reserves || self.binding.is_none() {
            return Err(CoreError::AuthorityViolation);
        }
        if !self.book.state().terminal() {
            let order = self.book.active().ok_or(CoreError::Missing)?;
            let mut report = MissionReport::status(
                order.key(),
                if order.kind == MissionKind::Defend {
                    MissionStatus::Failed
                } else {
                    MissionStatus::Canceled
                },
            );
            report.terminal_reason = Some(if order.kind == MissionKind::Defend {
                TerminalReason::ProtectionAbandoned
            } else {
                TerminalReason::Superseded
            });
            self.book.report(report)?;
        }
        self.request = None;
        Ok(())
    }
    fn shared_fire_proposals(
        &mut self,
        s: &ActorSnapshot,
        initial: bool,
        positioning_focus: Option<Option<UnitId>>,
    ) -> Vec<CommandProposal> {
        let enabled = !self.config.shared_fire_target.is_off();
        let owned: BTreeSet<_> = self
            .members
            .iter()
            .flat_map(|(squad, units)| {
                units.iter().copied().filter(|unit| {
                    !self
                        .rescue_parent
                        .as_ref()
                        .is_some_and(|r| r.tactics_gated(*unit))
                        && !self.refuge_tactics_gated(*unit)
                        && self
                            .roster
                            .token(*unit)
                            .is_some_and(|t| t.owner == self.squad_owner(*squad))
                })
            })
            .collect();
        // Role-owned possible Set intent survives the legacy contact-pruning path.
        // Reconcile/clear below runs every observation, including off cadence.
        let engagement: BTreeSet<_> = self
            .members
            .iter()
            .filter(|(squad, _)| {
                matches!(
                    self.plan_intents.get(squad),
                    Some(
                        ExecutionIntent::Assault
                            | ExecutionIntent::Engage
                            | ExecutionIntent::Support
                    )
                )
            })
            .flat_map(|(_, units)| units.iter().copied())
            .filter(|unit| owned.contains(unit))
            .collect();
        let active = self.book.active().cloned();
        let order = active.as_ref().filter(|order| {
            enabled
                && self.config.platoon_policy != PlatoonPolicy::Legacy
                && self.config.combat_execution == CombatExecution::Coordinated
                && !self.book.state().terminal()
                && matches!(
                    order.kind,
                    MissionKind::Raid
                        | MissionKind::Defend
                        | MissionKind::Hold
                        | MissionKind::Delay
                )
                && s.tick < order.deadline.min(order.expires)
                && order.deviations.contains(&PermittedDeviation::Reposition)
                && order
                    .deviations
                    .contains(&PermittedDeviation::ChangeFormation)
        });
        let due = initial || s.tick.0.is_multiple_of(self.config.cadences.execution);
        if let Some(order) = order {
            let prior = self
                .shared_focus
                .filter(|(mission, _)| *mission == order.key())
                .map(|(_, focus)| focus);
            if due {
                self.shared_focus = positioning_focus
                    .unwrap_or_else(|| {
                        crate::shared_fire_target::select_focus(order, s, &engagement, prior)
                    })
                    .map(|focus| (order.key(), focus));
            } else if self
                .shared_focus
                .is_some_and(|(mission, _)| mission != order.key())
            {
                self.shared_focus = None;
            }
            if self.shared_focus.is_some_and(|(_, focus)| {
                !s.current_contacts().any(|c| {
                    c.id == focus
                        && c.position_error <= 64.
                        && order.region.contains(c.position)
                        && c.health_fraction.is_none_or(|hp| hp > 0.)
                })
            }) {
                self.shared_focus = None;
            }
        } else {
            self.shared_focus = None;
        }
        let held = self.approach_pacer.held_units().into_iter().collect();
        let names=self.members.values().flatten().copied().collect();
        let role_enabled=self.config.coherent_terrain_execution.as_ref().is_some_and(|r|r.station_target_role.is_some()
            && r.choice==crate::coherent_terrain::CoherentTerrainChoice::Station);
        let role_targets=self.station_roles.reconcile(s,&self.roster,order,&names,&engagement,&held,role_enabled);
        self.shared_fire.prune(s, &owned);
        let shooters = self.shared_focus.map_or_else(BTreeSet::new, |(_, focus)| {
            crate::shared_fire_target::eligible_shooters(s, &engagement, &held, focus)
        });
        let strike = order.filter(|order| {
            self.config.shared_fire_target == SharedFireTarget::RaidStrikeTargetFirst
                && order.kind == MissionKind::Raid
        }).and_then(|order| {
            let target = order.target.filter(|id|
                matches!(order.success, SuccessCondition::Destroy { target } if *id == target))?;
            let contact = s.current_contacts().find(|contact| {
                contact.id == target
                    && contact.health_fraction.is_some_and(|hp| hp > 0.)
                    && s.profile_for_contact(contact).is_some()
                    && contact.position_error <= 48.
                    && order.region.contains(contact.position)
            })?;
            let units = self.members.iter()
                .filter(|(squad, _)| self.planner.raid_strike_squad(order.key(), **squad))
                .flat_map(|(_, members)| members.iter().copied())
                .filter(|unit| engagement.contains(unit))
                .collect();
            Some((target, s.units.iter()
                .filter(|unit| crate::shared_fire_target::eligible_shooter(s, unit, &units, &held, contact))
                .map(|unit| unit.id).collect::<BTreeSet<_>>()))
        });
        let mission = active
            .as_ref()
            .filter(|_| !self.book.state().terminal())
            .map(MissionOrder::key);
        let valid_until = active
            .as_ref()
            .filter(|_| !self.book.state().terminal())
            .map_or(Tick(s.tick.0.saturating_add(30)), |order| order.expires);
        let mut requests = BTreeMap::new();
        if due && let Some((_, focus)) = self.shared_focus {
            for unit in &shooters {
                requests.insert(
                    *unit,
                    Some(requested_fire_target(
                        self.config.shared_fire_target,
                        active.as_ref(),
                        s,
                        *unit,
                        focus,
                    )),
                );
            }
        }
        if let Some((target, units)) = &strike {
            if due {
                for unit in units { requests.insert(*unit, Some(*target)); }
            }
        }
        for unit in self.shared_fire.managed() {
            let strike_target = strike.as_ref()
                .filter(|(_, units)| units.contains(&unit)).map(|(target, _)| *target);
            let ordinary = shooters.contains(&unit).then(|| self.shared_focus.map(|(_, f)| f)).flatten();
            let desired = strike_target.or(ordinary);
            let stale_strike = self.config.shared_fire_target == SharedFireTarget::RaidStrikeTargetFirst
                && !due && desired.is_some_and(|target| self.shared_fire.may_target_other_than(unit, target));
            if (desired.is_none() || stale_strike)
                && let Some(token) = self.roster.token(unit)
                && !self.shared_fire.clear_pending(unit, token, mission, s.tick)
            {
                requests.entry(unit).or_insert(None);
            }
        }
        if let Some(role)=self.station_roles.active.as_ref() {
            for id in role.members.keys() {requests.remove(id);}
        }
        if due {for(id,target)in &role_targets {requests.insert(*id,Some(*target));}}
        for id in self.station_roles.pending_clears() {requests.remove(&id);}
        for id in self.station_roles.cleanup(s,&self.roster,&role_targets) {requests.insert(id,None);}
        requests
            .into_iter()
            .filter_map(|(unit, target)| {
                let token = self.roster.token(unit)?;
                self.next_proposal = self.next_proposal.checked_add(1)?;
                Some(CommandProposal {
                    id: ProposalId(self.next_proposal),
                    owner: token.owner,
                    epoch: token.epoch,
                    mission: if target.is_none() && self.station_roles.needs_cleanup(unit) {
                        active.as_ref().filter(|o|!self.book.state().terminal() && s.tick<o.deadline.min(o.expires)).map(MissionOrder::key)
                    } else {mission},
                    valid_until: if target.is_none() && self.station_roles.needs_cleanup(unit) {
                        Tick(s.tick.0.saturating_add(1)).min(active.as_ref().filter(|o|o.expires>s.tick).map_or(Tick(s.tick.0.saturating_add(1)),|o|o.expires))
                    } else {self.station_roles.active.as_ref().filter(|r|r.members.contains_key(&unit) && target.is_some()).map_or(valid_until,|r|valid_until.min(r.valid_until))},
                    command: CoreCommand::SetFireTarget { unit, target },
                })
            })
            .collect()
    }
    fn evaluate_report(
        &mut self,
        s: &ActorSnapshot,
        reports: &mut Vec<MissionReport>,
        events: &mut Vec<DecisionEvent>,
    ) {
        if self.book.state().terminal() {
            return;
        }
        if let Some(order) = self.book.active().cloned() {
            let units: Vec<_> = self.members.values().flatten().copied().collect();
            let mut r = self.platoon.report(&order, s, &units);
            if matches!(order.success,SuccessCondition::SettleFormation {..})
                && (!self.refuge_resets.is_empty() || !self.refuge_escape_completion_ready(order.key())) && r.status==MissionStatus::Completed {
                r.status=MissionStatus::Active;r.progress=r.progress.min(0.99);r.terminal_reason=None;
            }
            if let (Some(names),SuccessCondition::Reach {region})=(&self.team_rescue_reach_names,&order.success) {
                let arrived=names.iter().filter(|id|s.own(**id).is_some_and(|u|u.active && u.health>0. && region.contains(u.position))).count();
                r.progress=arrived as f32/names.len() as f32;
                if arrived<names.len() && r.status==MissionStatus::Completed {
                    r.status=if s.tick>=order.deadline {MissionStatus::Failed}else {MissionStatus::Active};
                    r.terminal_reason=if s.tick>=order.deadline {Some(TerminalReason::DeadlineExceeded)}else {None};
                    r.feasibility=Feasibility::Unknown;r.blocker=Some(Blocker::InsufficientForce);
                }
            }
            if self.opening_wait_for_reserves
                && self.binding.is_some()
                && r.terminal_reason == Some(TerminalReason::LostForce)
            {
                // The observed losses remain in roster/assignment evidence.
                // An opening context can request replacements until its horizon.
                if s.tick < order.deadline.min(order.expires) {
                    r.status = MissionStatus::Blocked;
                    r.terminal_reason = None;
                    r.feasibility = Feasibility::AtRisk;
                } else {
                    r.terminal_reason = Some(TerminalReason::EvidenceUnavailable);
                }
            }
            if r.kind == ReportKind::Recommendation && !self.book.note_objection(&r) {
                r.kind = ReportKind::Status;
            }
            if self.book.report(r.clone()).is_ok() {
                self.last_report = Some(r.clone());
                reports.push(r);
                events.push(event(
                    Tier::Platoon,
                    "mission_report",
                    Some(order.key()),
                    format!("{:?}", self.book.state()),
                ));
            }
        }
    }
    /// Consume the final legal observation and feedback without proposing or
    /// applying engine commands after the episode horizon.
    pub fn observe_final(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<DecisionRecord, CoreError> {
        self.rescue_evidence=None;self.refuge_evaluation=None;self.refuge_refusal=None;
        s.validate()?;
        if self.last_tick.is_some_and(|t| s.tick <= t) {
            return Err(CoreError::InvalidInput);
        }
        self.last_tick = Some(s.tick);
        self.scheduler.invalidate_fire_targets(s, &self.roster);
        self.station_roles.finish_observation();
        let closure_start = self.book.closures().len();
        for result in &feedback.commands {
            let _ = self.scheduler.acknowledge(result.clone());
            self.shared_fire.acknowledge(result);
            self.station_roles.acknowledge(result);
            self.terrain_refusal.acknowledge(s.tick, result);
            if self.config.recover_progress_v1 {
                self.progress_recovery.acknowledge(result);
            }
        }
        if self.config.destruction_evidence == DestructionEvidence::Witnessed {
            self.platoon.consume_destructions(&feedback.destructions, s);
        }
        self.reconcile_members(s);
        for u in &s.units {
            if self.binding.is_none() && self.roster.token(u.id).is_none() {
                self.roster.insert(u.id, ControllerId(3), u.role)?;
            }
        }
        let mut reports = vec![];
        let mut events = vec![];
        self.evaluate_report(s, &mut reports, &mut events);
        if self.book.state().terminal() {
            self.request = None;
        }
        self.withdraw_transferred_supply(&mut events);
        let supply = if self.binding.is_none() {
            self.quartermaster.update(
                &SupplyInput {
                    snapshot: s,
                    request: self.request.as_ref(),
                    feedback,
                    due: false,
                },
                &mut self.ledger,
            )
        } else {
            Default::default()
        };
        if !supply.events.is_empty() || supply.blocker.is_some() {
            events.push(event(
                Tier::Quartermaster,
                "final_supply_observation",
                None,
                format!("{:?} {:?}", supply.events, supply.blocker),
            ));
        }
        if !self.book.state().terminal() {
            for unit in supply.delivered {
                if let Some(old) = self
                    .roster
                    .token(unit)
                    .filter(|t| t.owner == ControllerId(3))
                {
                    let squad = *self.members.keys().next().unwrap_or(&SquadId(1));
                    self.roster
                        .transfer(unit, old, self.squad_owner(squad), s.tick)?;
                    self.members.entry(squad).or_default().push(unit);
                    events.push(DecisionEvent {
                        tier: Tier::Quartermaster,
                        event: "handoff".into(),
                        mission: self.book.active().map(MissionOrder::key),
                        unit: Some(unit),
                        detail: "rally arrival observed at episode horizon".into(),
                    });
                }
            }
        }
        let (_, refusal) = self.terrain_refusal.process(
            self.book.active(), s, &self.roster, &mut self.next_proposal, true)?;
        if let Some(refusal) = refusal {
            events.push(DecisionEvent { tier: Tier::Unit, event: "terrain_refusal".into(),
                mission: Some(refusal.request.mission), unit: Some(refusal.request.unit),
                detail: plan_detail(&refusal)? });
        }
        Ok(DecisionRecord {
            schema_version: 1,
            tick: s.tick,
            side: s.side,
            mission: self.book.active().cloned(),
            reports,
            squads: vec![],
            events,
            proposed: 0,
            suppressed: 0,
            issued: vec![],
            deferred: supply.commands,
            feedback: feedback.clone(),
            order_acks: vec![],
            closures: self.book.closures()[closure_start..].to_vec(),
            ownership: self.roster.records(),
            team: None,
        })
    }
    fn reconcile_members(&mut self, s: &ActorSnapshot) {
        self.unit_scratch.clear();
        self.unit_scratch.extend(s.units.iter().map(|u| u.id));
        self.unit_scratch.sort_unstable();
        let alive = &self.unit_scratch;
        let binding = self.binding.as_ref();
        for (&squad, units) in &mut self.members {
            let owner = binding.map_or_else(|| ControllerId(10 + squad.0),
                |binding| binding.owners.get(&squad).copied().unwrap_or(ControllerId(0)));
            units.retain(|id| {
                if alive.binary_search(id).is_err() {
                    self.roster.remove(*id);
                    false
                } else {
                    self.roster.token(*id).is_some_and(|t| t.owner == owner)
                }
            });
        }
        self.roster.retain_units(|id| alive.binary_search(&id).is_ok());
    }
    fn plan_members_changed(&mut self, s: &ActorSnapshot) -> bool {
        let mut scratch = std::mem::take(&mut self.unit_scratch);
        let changed = self.plan_members_differ(s, &mut scratch);
        self.unit_scratch = scratch;
        changed
    }
    fn plan_members_differ(&self, s: &ActorSnapshot, scratch: &mut Vec<UnitId>) -> bool {
        let mut live_squads = 0;
        for (id, units) in &self.members {
            scratch.clear();
            scratch.extend(units.iter().copied()
                .filter(|id| s.own(*id).is_some_and(|u| u.active && u.health > 0.0))
                .filter(|id| !self.refuge_tactics_gated(*id)));
            scratch.sort_unstable();
            scratch.dedup();
            if scratch.is_empty() { continue; }
            live_squads += 1;
            if self.plan_directives.get(id).is_none_or(|d| d.assignment.units != *scratch) {
                return true;
            }
        }
        live_squads != self.plan_directives.len()
    }
    fn withdraw_transferred_supply(&mut self, events: &mut Vec<DecisionEvent>) {
        if self.quartermaster.job.as_ref().is_some_and(|j| {
            j.stage == crate::brains::quartermaster::JobStage::Transit
                && j.unit
                    .and_then(|u| self.roster.token(u))
                    .is_some_and(|t| t.owner != ControllerId(3))
        }) {
            self.request = None;
            events.push(event(
                Tier::Quartermaster,
                "supply_authority_lost",
                None,
                "transit ownership transferred; request withdrawn".into(),
            ));
        }
    }
    /// Opt in to per-stage timers and counters. Observe-only: no effect on
    /// decisions, command order, RNG or configuration identity.
    pub fn enable_stage_profile(&mut self) {
        self.stage_profile.get_or_insert_with(Default::default);
    }
    pub fn stage_profile(&self) -> Option<&crate::stage_profile::StageProfile> {
        self.stage_profile.as_deref()
    }
    pub fn formation_profile(&self) -> (u128, u128, u64, u64) {
        self.squads.values().fold((0, 0, 0, 0), |a, s| {
            (
                a.0 + s.selection_ns,
                a.1 + s.execution_ns,
                a.2 + s.selections,
                a.3 + s.executions,
            )
        })
    }
    pub fn step(
        &mut self,
        s: &ActorSnapshot,
        feedback: &AdapterFeedback,
    ) -> Result<BotStep, CoreError> {
        self.rescue_evidence=None;self.refuge_evaluation=None;self.refuge_refusal=None;
        self.refuge_intake_snapshot=if self.refuge_settlement && self.refuge_intake.is_some() {Some(s.clone())}else {None};
        let result=self.step_inner(s,feedback);
        if result.is_err() {self.rescue_evidence=None;self.refuge_evaluation=None;self.refuge_intake_snapshot=None;}
        result
    }

}
/// Called only after the unchanged CP-focus shooter eligibility filter.
/// Diagnostic priority cannot enlarge that cohort or authorize movement.
fn requested_fire_target(
    mode: SharedFireTarget,
    order: Option<&MissionOrder>,
    snapshot: &ActorSnapshot,
    shooter: UnitId,
    focus: UnitId,
) -> UnitId {
    if mode != SharedFireTarget::MissionTargetFirst {
        return focus;
    }
    let Some(order) = order.filter(|order| order.kind == MissionKind::Raid) else {
        return focus;
    };
    let Some(target) = order.target.filter(|target|
        matches!(order.success, SuccessCondition::Destroy { target: requested } if requested == *target)) else { return focus; };
    let Some(unit) = snapshot.own(shooter) else {
        return focus;
    };
    snapshot
        .current_contacts()
        .find(|contact| {
            contact.id == target
                && contact.health_fraction.is_none_or(|health| health > 0.)
                && contact.position_error <= 64.
                && order.region.contains(contact.position)
                && unit.range.is_finite()
                && unit.range > 0.
                && unit.position.distance(contact.position) + contact.position_error <= unit.range
        })
        .map_or(focus, |contact| contact.id)
}

fn plan_detail(report: &impl Serialize) -> Result<String, CoreError> {
    fn identifiers(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for (name, value) in fields {
                    if ["id", "squad", "target", "proposal_id", "unit", "threat"]
                        .contains(&name.as_str())
                        && let Some(id) = value.as_u64()
                    {
                        *value = serde_json::Value::String(id.to_string());
                    } else {
                        identifiers(value);
                    }
                }
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(identifiers),
            _ => {}
        }
    }
    let _profile = crate::stage_profile::scope(crate::stage_profile::Stage::PlanDetail);
    let mut value = serde_json::to_value(report).map_err(|_| CoreError::InvalidInput)?;
    identifiers(&mut value);
    let encoded = serde_json::to_string(&value).map_err(|_| CoreError::InvalidInput)?;
    crate::stage_profile::count(
        crate::stage_profile::Counter::PlanDetailBytes,
        encoded.len() as u64,
    );
    Ok(encoded)
}
fn event(tier: Tier, name: &str, mission: Option<MissionKey>, detail: String) -> DecisionEvent {
    DecisionEvent {
        tier,
        event: name.into(),
        mission,
        unit: None,
        detail,
    }
}

#[cfg(test)]
#[path = "runtime_pacing_tests.rs"]
mod pacing_tests;

#[cfg(test)]
mod plan_event_tests {
    #[test]
    fn plan_event_identifier_strings_preserve_u64_without_changing_counts() {
        let report = serde_json::json!({"mission":{"id":u64::MAX,"revision":7},"squads":[{"squad":u64::MAX-1,"target":u64::MAX-2,"units":3}],"started":9007199254740993_u64});
        let encoded = super::plan_detail(&report).unwrap();
        let decoded: serde_json::Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded["mission"]["id"], u64::MAX.to_string());
        assert_eq!(decoded["squads"][0]["squad"], (u64::MAX - 1).to_string());
        assert_eq!(decoded["squads"][0]["target"], (u64::MAX - 2).to_string());
        assert_eq!(decoded["squads"][0]["units"], 3);
    }
}

#[cfg(test)]
#[path = "runtime_fire_target_tests.rs"]
mod fire_target_tests;

#[cfg(test)]
#[path = "runtime_shared_fire_target_tests.rs"]
mod shared_fire_target_tests;

#[cfg(test)]
#[test]
fn station_recovery_default_config_keeps_legacy_bytes_and_roundtrips() {
    let config = BotConfig::default();
    assert_eq!(config.station_recovery, StationRecovery::Disabled);
    assert!(!config.maintain_target_sight);
    assert_eq!(
        serde_json::to_string(&config).unwrap(),
        r#"{"doctrine":"preserve","mission":"hold","region":{"center":{"x":250.0,"z":200.0},"radius":230.0},"rally":{"x":100.0,"z":200.0},"deadline":240,"delivery_deadline":null,"expires":300,"budget":{"metal":200.0,"energy":200.0},"request_reinforcement":false,"product":"fixture-ranger","cadences":{"strategy":150,"operations":30,"quartermaster":15,"platoon":6,"squad":15,"execution":3}}"#
    );
    let omitted: BotConfig = serde_json::from_str(r#"{}"#).unwrap();
    assert_eq!(omitted.station_recovery, StationRecovery::Disabled);
    assert!(!omitted.maintain_target_sight);
    let sight: BotConfig = serde_json::from_str(r#"{"maintain_target_sight":true}"#).unwrap();
    assert!(sight.maintain_target_sight);
    assert_eq!(
        serde_json::to_value(sight).unwrap()["maintain_target_sight"],
        true
    );
    let supported: BotConfig = serde_json::from_str(r#"{"station_recovery":"supported"}"#).unwrap();
    assert_eq!(supported.station_recovery, StationRecovery::Supported);
    assert_eq!(
        serde_json::to_value(supported).unwrap()["station_recovery"],
        "supported"
    );
}

#[cfg(test)]
#[test]
fn target_sight_runtime_forwards_option_to_actual_positioner() {
    for enabled in [false, true] {
        let mut bot = HierarchyBot::new(BotConfig {
            mission: MissionKind::Raid,
            target: Some(UnitId(99)),
            platoon_policy: PlatoonPolicy::Direct,
            maintain_target_sight: enabled,
            region: Region {
                center: Point2::new(1000.0, 1000.0),
                radius: 950.0,
            },
            rally: Point2::new(200.0, 1000.0),
            ..Default::default()
        })
        .unwrap();
        let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2000.0, 2000.0));
        let rocket = UnitProfile {
            name: "rocket".into(),
            health: 500.0,
            cost: Default::default(),
            build_time: 0.0,
            build_power: 0.0,
            speed: 50.0,
            range: 475.0,
            damage: 50.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.0,
                nominal_dps: 50.0,
                ..Default::default()
            },
        };
        s.profiles.insert("rocket".into(), rocket.clone());
        let mut factory = rocket;
        factory.name = "factory".into();
        factory.role = UnitRole::Factory;
        factory.speed = 0.0;
        factory.range = 0.0;
        factory.damage = 0.0;
        factory.combat.nominal_dps = 0.0;
        s.profiles.insert("factory".into(), factory);
        for id in 1..=3 {
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: "rocket".into(),
                position: Point2::new(600.0, 700.0 + id as f32 * 150.0),
                health: 500.0,
                max_health: 500.0,
                active: true,
                role: UnitRole::Combat,
                range: 475.0,
                speed: 50.0,
            });
            s.own_sight_ranges.insert(UnitId(id), 380.0);
        }
        let target = Point2::new(1000.0, 1000.0);
        s.contacts.push(Contact {
            id: UnitId(99),
            position: target,
            identity: Some("factory".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        bot.step(&s, &Default::default()).unwrap();
        let mut order = bot.book.active().unwrap().clone();
        order.revision += 1;
        order.kind = MissionKind::Raid;
        order.target = Some(UnitId(99));
        order.success = SuccessCondition::Destroy { target: UnitId(99) };
        let proposals = (1..=3)
            .map(|id| CommandProposal {
                id: ProposalId(id),
                owner: ControllerId(11),
                epoch: 1,
                mission: Some(order.key()),
                valid_until: Tick(1000),
                command: CoreCommand::CombatIntent {
                    unit: UnitId(id),
                    destination: Some(Point2::new(900.0, 1000.0)),
                    target: None,
                    pursuit: false,
                },
            })
            .collect();
        let (_, report) = bot.combat_positioner.process(
            &order,
            &s,
            proposals,
            false,
            &[UnitId(1), UnitId(2), UnitId(3)].into(),
            &BTreeSet::new(),
        );
        let witnesses = report
            .unwrap()
            .stations
            .iter()
            .filter(|(_, point)| point.distance(target) <= 364.0)
            .count();
        assert_eq!(witnesses, usize::from(enabled), "runtime option {enabled}");
    }
}

#[cfg(test)]
#[test]
fn station_recovery_runtime_forwards_mode_to_actual_positioner() {
    for mode in [StationRecovery::Disabled, StationRecovery::Supported] {
        let config = BotConfig {
            mission: MissionKind::Raid,
            target: Some(UnitId(99)),
            platoon_policy: PlatoonPolicy::Direct,
            station_recovery: mode,
            region: Region {
                center: Point2::new(1536.0, 768.0),
                radius: 2100.0,
            },
            rally: Point2::new(300.0, 768.0),
            deadline: Tick(1980),
            expires: Tick(2010),
            ..Default::default()
        };
        let mut bot = HierarchyBot::new(config).unwrap();
        let empty = ActorSnapshot::empty(0, Tick(0), Point2::new(3072.0, 1536.0));
        let mut snapshot = empty;
        let mut profile = UnitProfile {
            name: "line".into(),
            health: 500.0,
            cost: ResourceAmount::default(),
            build_time: 0.0,
            build_power: 0.0,
            speed: 50.0,
            range: 180.0,
            damage: 50.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 11.0,
                nominal_dps: 50.0,
                splash_radius: 37.5,
                ..Default::default()
            },
        };
        snapshot.profiles.insert("line".into(), profile.clone());
        profile.name = "enemy".into();
        snapshot.profiles.insert("enemy".into(), profile);
        for (id, x, z) in [
            (1, 2082.1272, 911.34125),
            (2, 2315.0544, 801.24),
            (3, 2357.6326, 1009.4319),
        ] {
            snapshot.units.push(OwnUnit {
                id: UnitId(id),
                definition: "line".into(),
                position: Point2::new(x, z),
                health: 500.0,
                max_health: 500.0,
                active: true,
                role: UnitRole::Combat,
                range: 180.0,
                speed: 50.0,
            });
        }
        snapshot.contacts.push(Contact {
            id: UnitId(99),
            position: Point2::new(2426.904, 879.0968),
            identity: Some("enemy".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        bot.step(&snapshot, &Default::default()).unwrap();
        snapshot.tick = Tick(960);
        let mut order = bot.book.active().unwrap().clone();
        order.revision += 1;
        let proposals = [1, 2]
            .into_iter()
            .map(|id| CommandProposal {
                id: ProposalId(id),
                owner: ControllerId(11),
                epoch: 1,
                mission: Some(order.key()),
                valid_until: Tick(2010),
                command: CoreCommand::CombatIntent {
                    unit: UnitId(id),
                    destination: Some(Point2::new(2400.0, 768.0)),
                    target: None,
                    pursuit: false,
                },
            })
            .collect();
        let (_, report) = bot.combat_positioner.process(
            &order,
            &snapshot,
            proposals,
            false,
            &[UnitId(1), UnitId(2)].into(),
            &BTreeSet::new(),
        );
        assert_eq!(
            report.unwrap().blocked_units.contains(&UnitId(1)),
            mode == StationRecovery::Disabled,
            "runtime mode {mode:?}"
        );
    }
}

#[cfg(test)]
mod scout_snapshot_tests {
    use super::*;

    #[test]
    fn detached_scout_filter_keeps_remaining_effective_sight_facts_valid() {
        let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(256.0, 256.0));
        for (id, sight) in [(UnitId(1), 600.0), (UnitId(2), 429.0)] {
            snapshot.units.push(OwnUnit {
                id,
                definition: format!("unit-{}", id.0),
                position: Point2::new(64.0 + id.0 as f32, 64.0),
                health: 60.0,
                max_health: 60.0,
                active: true,
                role: UnitRole::Combat,
                range: 140.0,
                speed: 100.0,
            });
            snapshot.own_kinematics.insert(
                id,
                OwnKinematics {
                    heading: 0.0,
                    realized_velocity: None,
                },
            );
            snapshot.own_sight_ranges.insert(id, sight);
        }
        let view = platoon_snapshot_without_scouts(&snapshot, &[UnitId(1)].into());
        assert!(view.validate().is_ok());
        assert_eq!(view.units.len(), 1);
        assert!(!view.own_kinematics.contains_key(&UnitId(1)));
        assert!(!view.own_sight_ranges.contains_key(&UnitId(1)));
        assert_eq!(view.own_sight_ranges.get(&UnitId(2)), Some(&429.0));
    }
}

#[cfg(test)]
mod idle_arc_alignment_config_tests {
    use super::*;

    #[test]
    fn idle_arc_alignment_defaults_off_and_preserves_old_serialized_identity() {
        let old = serde_json::to_value(BotConfig::default()).unwrap();
        assert!(old.get("idle_arc_alignment").is_none());
        let decoded: BotConfig = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), old);
        let mut explicit_off = old.clone();
        explicit_off["idle_arc_alignment"] = false.into();
        let decoded: BotConfig = serde_json::from_value(explicit_off).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), old);
        let mut explicit_on = old.clone();
        explicit_on["idle_arc_alignment"] = true.into();
        let decoded: BotConfig = serde_json::from_value(explicit_on.clone()).unwrap();
        assert_eq!(serde_json::to_value(decoded).unwrap(), explicit_on);
    }
}

#[cfg(test)]
mod rescue_freshness_runtime_tests {
    use super::*;
    use crate::team::rescue_parent::*;
    #[test]
    fn current_cache_is_cleared_after_a_mid_step_failure_following_actual_mission_ack() {
        let cfg=serde_json::from_value(serde_json::json!({"mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted"})).unwrap();
        let mut bot=HierarchyBot::new(cfg).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();
        let mut s=ActorSnapshot::empty(0,Tick(0),Point2::new(1024.,1024.));
        s.profiles.insert("transport-fixture".into(),UnitProfile {name:"transport-fixture".into(),health:100.,cost:ResourceAmount::new(0.,0.),
            build_time:1.,build_power:0.,speed:10.,range:100.,damage:10.,role:UnitRole::Combat,build_options:vec![],combat:CombatProfile::default()});
        for id in [1,2] {s.units.push(OwnUnit {id:UnitId(id),definition:"transport-fixture".into(),position:Point2::new(250.,200.+id as f32*30.),
            health:100.,max_health:100.,active:true,role:UnitRole::Combat,range:100.,speed:10.});}
        bot.step(&s,&Default::default()).unwrap();let capture=bot.rescue_evidence().unwrap().clone().bounded_until(Tick(100)).unwrap();
        let order=bot.mission().unwrap().clone();let response=ParentResponse {authorization_id:AuthorizationId(8),directive_revision:1,assessment_digest:77,
            parent:order.parent,mission:order.key(),roster_revision:order.roster_revision,cohort:capture.cohort().to_vec(),mission_expires:order.expires,
            mission_deadline:order.deadline,evidence_observed_at:Tick(0),evidence_expires:Tick(100),authorization_expires:Tick(90),review_tick:Tick(60),
            decision:ParentDecision::Continue,objective:OriginalObjective {success:order.success.clone(),cohort_retained:true},
            prices:capture.assessment().source_prices.unwrap(),loss_budget:ResourceAmount::new(0.,0.)};
        bot.post_rescue_assessment_bound(Tick(0),77,capture).unwrap();bot.submit_rescue_response(Tick(0),response).unwrap();
        bot.next_proposal=u64::MAX;s.tick=Tick(30);
        assert_eq!(bot.step(&s,&Default::default()).err(),Some(CoreError::InvalidInput));
        assert_eq!(bot.mission().unwrap().revision,2,"failure occurs after real MissionBook ACK");
        assert!(bot.rescue_evidence().is_none());assert!(bot.rescue_parent().unwrap().is_effect_in_flight());
        assert!(bot.rescue_parent().unwrap().tactics_gated(UnitId(1)));
    }
}

#[cfg(test)]
#[path = "runtime_maneuver_anchor_tests.rs"]
mod maneuver_anchor_tests;

#[cfg(test)]
#[path="station_target_role_tests.rs"]
mod station_target_role_tests;

#[cfg(test)]
#[path = "runtime/reconcile_tests.rs"]
mod reconcile_allocation_tests;
