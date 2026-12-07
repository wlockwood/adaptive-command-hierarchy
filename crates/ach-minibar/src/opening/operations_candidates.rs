//! ACH-1318: read-only, actor-legal input projection for the Operations
//! objective ranker (`ach_core::operations_ranking`, ACH-1290).
//!
//! The helper receives only caller-owned, already actor-legal facts: the current
//! `ActorSnapshot` (own assets and disclosed contacts), the active Operations
//! bindings, public travel information, the current Strategy intent and the
//! known ready force (or its uncertainty). It hydrates the existing
//! `RankingInput`, calls the existing pure ranker and returns the ranked
//! candidates, each with a stable typed `SourceBinding`.
//!
//! Boundaries:
//! - Advisory only. No `TeamRuntime`, mission, reserve, ledger, production or
//!   demand type is accepted or constructed. A `MissionKey` appears only as an
//!   echo of an already-active binding the caller supplied. The report carries
//!   `ProjectionAuthority::AdvisoryOnly`; spending, mission and transfer
//!   authority stay with Strategy, Quartermaster and the owning Operations caller.
//! - Nothing here reads hidden world state. The sole world-derived input is the
//!   legal snapshot; an unidentified or merely remembered enemy yields a
//!   scouting lead, never a target-specific Raid.
//! - Deterministic. All inputs are sorted by stable identity before use, so the
//!   result is independent of enumeration order and of repeated polls.
//!
//! Strategy mapping (mirrors `OpeningOperations::strategic_allocation`): the
//! active intent supplies the Defend/Raid priority (higher is served first) and
//! the demand multipliers. Strategic value scales linearly with priority; the
//! multiplier scales the force the objective requires. An absent or expired
//! intent uses the host defaults (Defend 100, Raid 180) and says so in
//! `IntentBasis`. Priority 0 gives zero value, which the ranker reports as
//! `IrrelevantSector`; this layer relabels it `NoStrategicValue`.
//!
//! Limits inherited from the ranker: each candidate is scored independently
//! against the same ready force (no allocation across candidates; see
//! `ForceContention`), and value is a baseline heuristic, not a tactical claim.

use ach_core::capability_supply::Capability;
use ach_core::operations_ranking::{
    Actionability, MAX_CANDIDATE_OBJECTIVES, ObjectiveCandidate, ObjectiveId, ObjectiveKind,
    RankedObjective, RankingConfig, RankingInput, UnactionableReason, rank_objectives,
};
use ach_core::strategic_opening::StrategicIntent;
use ach_core::{
    ActorSnapshot, Contact, CoreError, MissionKey, Point2, Region, Tick, UnitId, UnitProfile,
    UnitRole,
};
use std::collections::{BTreeMap, BTreeSet};

/// Host default Defend allocation priority when no intent is active.
pub const DEFAULT_DEFENSE_PRIORITY: u8 = 100;
/// Host default Raid allocation priority when no intent is active.
pub const DEFAULT_RAID_PRIORITY: u8 = 180;
/// Own units examined per projection; the rest are reported as omitted.
pub const MAX_SCANNED_ASSETS: usize = 256;
/// Contacts examined per projection; the rest are reported as omitted.
pub const MAX_SCANNED_CONTACTS: usize = 1024;
/// Active bindings accepted per projection.
pub const MAX_BINDINGS: usize = 64;
/// Omissions listed in a report; the remainder is counted in `omissions_truncated`.
pub const MAX_REPORTED_OMISSIONS: usize = 32;
/// Uncertain inputs listed in a report; the remainder is counted in `uncertain_truncated`.
pub const MAX_REPORTED_UNCERTAIN: usize = 96;
/// Candidates handed to the ranker, leaving one slot for the explicit Defer alternative.
pub const MAX_PROJECTED_CANDIDATES: usize = MAX_CANDIDATE_OBJECTIVES - 1;

const ID_DOMAIN: &[u8] = b"ach-1318/objective/v1";

/// Index half of a generational unit id (low 32 bits, as in `OwnLossLedger`).
pub fn entity_index(id: UnitId) -> u32 {
    (id.0 & 0xFFFF_FFFF) as u32
}

/// Generation half of a generational unit id (high 32 bits). A reused index
/// with a new generation is a different entity.
pub fn entity_generation(id: UnitId) -> u32 {
    (id.0 >> 32) as u32
}

/// What a candidate is anchored to. Identity never includes position, age or
/// visibility, so fresh observations of the same entity keep the same binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectiveSource {
    /// Defend: an own economic asset (full generational id).
    OwnAsset(UnitId),
    /// Raid target or scouting lead: a disclosed contact (full generational id).
    Contact(UnitId),
    /// Scouting over the declared public starting-region prior.
    SurveyPrior,
    /// The explicit defer alternative.
    Defer,
}

impl ObjectiveSource {
    /// The anchored entity, if any.
    pub fn entity(&self) -> Option<UnitId> {
        match self {
            Self::OwnAsset(id) | Self::Contact(id) => Some(*id),
            Self::SurveyPrior | Self::Defer => None,
        }
    }
}

/// How well the anchoring evidence supports the candidate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceClass {
    /// Own asset observed active in the snapshot.
    OwnObserved,
    /// Current contact whose identity has a catalog profile and a usable position.
    CurrentIdentified,
    /// Current contact with an identity the snapshot has no profile for.
    CurrentUncataloged,
    /// Current contact without an identity (for example a radar blip).
    CurrentAnonymous,
    /// Current identified contact whose position error or age exceeds the limit.
    CurrentImprecise,
    /// Ghost or remembered contact: never current evidence.
    Stale,
    /// The bound target is no longer disclosed at all.
    Unavailable,
    /// Declared public prior, not a live position.
    PublicPrior,
    /// Not evidence-based (Defer).
    NotApplicable,
}

/// Stable typed binding of one ranked candidate to its source.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceBinding {
    pub objective: ObjectiveId,
    pub kind: ObjectiveKind,
    pub source: ObjectiveSource,
    pub evidence: EvidenceClass,
    /// The already-active mission this candidate continues, echoed from the caller.
    pub mission: Option<MissionKey>,
}

impl SourceBinding {
    /// Generation of the anchored entity; `None` for prior/defer candidates.
    pub fn generation(&self) -> Option<u32> {
        self.source.entity().map(entity_generation)
    }
}

/// Stable objective id: FNV-1a 64 over (kind, source tag, full generational id).
/// Independent of enumeration order, tick, position, health and visibility.
pub fn objective_id(kind: ObjectiveKind, source: &ObjectiveSource) -> ObjectiveId {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(ID_DOMAIN);
    feed(&[match kind {
        ObjectiveKind::DefendAsset => 1,
        ObjectiveKind::Raid => 2,
        ObjectiveKind::Recon => 3,
        ObjectiveKind::Defer => 4,
    }]);
    let (tag, entity) = match source {
        ObjectiveSource::OwnAsset(id) => (1_u8, id.0),
        ObjectiveSource::Contact(id) => (2, id.0),
        ObjectiveSource::SurveyPrior => (3, 0),
        ObjectiveSource::Defer => (4, 0),
    };
    feed(&[tag]);
    feed(&entity.to_le_bytes());
    // Zero is not a valid ranker id.
    ObjectiveId(if hash == 0 { 1 } else { hash })
}

/// An already-active Operations binding for a Defend or Raid objective.
#[derive(Clone, Debug, PartialEq)]
pub struct OperationBinding {
    /// `DefendAsset` or `Raid` only.
    pub kind: ObjectiveKind,
    pub target: UnitId,
    pub mission: MissionKey,
    pub expires: Tick,
    /// Current ready-force shortfall of that mission; `None` is unknown.
    pub ready_shortfall: Option<f64>,
}

/// Public route fact for one target. Absence from the map means unknown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RouteFact {
    /// A known feasible route of this length (world units).
    Feasible { length: f32 },
    /// Known blocked.
    Blocked,
}

/// Public travel information. Nothing here is a live enemy position.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PublicTravel {
    /// Public speed of the committing force (world units per second); `None` is unknown.
    pub force_speed: Option<f32>,
    /// Route per anchored entity (own asset or contact).
    pub routes: BTreeMap<UnitId, RouteFact>,
    /// Route toward the public survey prior.
    pub survey_route: Option<RouteFact>,
}

/// Known ready force. `None` fields are unknown, never zero or complete.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadyForce {
    /// Ready (not pending) force value free to commit.
    pub value: Option<f64>,
    /// Capabilities the ready force actually has.
    pub capabilities: Option<BTreeSet<Capability>>,
    /// Seconds for ready force to reach the objective area once committed.
    pub delivery_eta_seconds: Option<f64>,
}

/// What Quartermaster-visible production says about a missing capability.
/// Describes producibility only; it authorizes nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProductionFact {
    /// Seconds to produce and ready the capability; `None` is unknown.
    pub eta_seconds: Option<f64>,
}

/// Projection weights. Force values mirror `OpeningOperationsConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct CandidateProjectionConfig {
    pub defend_force_value: f64,
    pub raid_force_value: f64,
    pub scout_force_value: f64,
    pub defend_value: f64,
    pub raid_value: f64,
    pub recon_value: f64,
    /// Defend value factor for a non-factory economic asset (a factory is 1.0).
    pub extractor_asset_weight: f64,
    /// Raid value factor by target class (a factory is 1.0).
    pub extractor_target_weight: f64,
    pub other_target_weight: f64,
    /// Radius within which a current contact is pressure on an asset or escort of a target.
    pub pressure_radius: f32,
    /// Cap on `critical_defense_urgency`.
    pub max_urgency: u8,
    /// Largest position error for a target-specific Raid.
    pub max_position_error: f32,
    /// Largest age for a current contact to be raid evidence.
    pub max_contact_age_seconds: f32,
    pub ranking: RankingConfig,
}

impl Default for CandidateProjectionConfig {
    fn default() -> Self {
        Self {
            defend_force_value: 300.0,
            raid_force_value: 300.0,
            scout_force_value: 0.0,
            defend_value: 1000.0,
            raid_value: 1000.0,
            recon_value: 400.0,
            extractor_asset_weight: 0.5,
            extractor_target_weight: 0.7,
            other_target_weight: 0.35,
            pressure_radius: 600.0,
            max_urgency: 3,
            max_position_error: 64.0,
            max_contact_age_seconds: 5.0,
            ranking: RankingConfig::default(),
        }
    }
}

impl CandidateProjectionConfig {
    fn validate(&self) -> Result<(), CoreError> {
        let finite = [
            self.defend_force_value,
            self.raid_force_value,
            self.scout_force_value,
            self.defend_value,
            self.raid_value,
            self.recon_value,
            self.extractor_asset_weight,
            self.extractor_target_weight,
            self.other_target_weight,
            f64::from(self.pressure_radius),
            f64::from(self.max_position_error),
            f64::from(self.max_contact_age_seconds),
        ];
        if finite.iter().any(|v| !v.is_finite() || *v < 0.0) || self.pressure_radius <= 0.0 {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}

/// Everything the projection reads. All borrowed, caller-owned and actor-legal.
#[derive(Clone, Copy)]
pub struct CandidateInputs<'a> {
    pub snapshot: &'a ActorSnapshot,
    /// Operations authority region; targets outside it are not candidates.
    pub authority: Region,
    /// Declared public starting-region prior for the survey lead.
    pub enemy_survey: Region,
    /// Opening deadline; an active binding may shorten it for its own candidate.
    pub deadline: Tick,
    pub bindings: &'a [OperationBinding],
    /// Raid targets already closed by the owner.
    pub closed_raid_targets: &'a BTreeSet<UnitId>,
    /// Definition names that extract metal (economic assets and raid classes).
    pub extractor_definitions: &'a BTreeSet<String>,
    pub travel: &'a PublicTravel,
    pub intent: Option<&'a StrategicIntent>,
    pub ready: &'a ReadyForce,
    pub producible: &'a BTreeMap<Capability, ProductionFact>,
}

/// Which Strategy facts priced the candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentBasis {
    Active { epoch: u64, revision: u64 },
    /// No intent supplied: host default priorities.
    Absent,
    /// Intent supplied but expired at this tick: host default priorities.
    Expired { epoch: u64, revision: u64 },
}

/// This projection never grants authority; the type exists so a consumer cannot
/// mistake the report for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectionAuthority {
    AdvisoryOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IllegalTargetReason {
    OutsideAuthority,
    ClosedTarget,
    ZeroHealthObserved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ScanKind {
    Assets,
    Contacts,
}

/// Something deliberately not offered to the ranker, or cut by a bound.
///
/// Variant order is the report order and therefore the truncation priority:
/// the most consequential kinds come first, so `MAX_REPORTED_OMISSIONS`
/// truncation drops `CandidateBound` entries before anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Omission {
    /// Cut by an input scan bound.
    ScanBound { what: ScanKind, omitted: u32 },
    /// Two distinct sources produced the same id; both are withheld.
    IdCollision { objective: ObjectiveId },
    /// An active bound asset is not observed. Absence is not confirmed destruction.
    BoundAssetUnavailable {
        target: UnitId,
        mission: MissionKey,
        deadline: Tick,
    },
    /// The target is illegal for this objective; this is not a capability shortfall.
    IllegalTarget {
        kind: ObjectiveKind,
        source: ObjectiveSource,
        reason: IllegalTargetReason,
        deadline: Tick,
        mission: Option<MissionKey>,
    },
    /// Cut by `MAX_PROJECTED_CANDIDATES` (lowest strategic value first).
    CandidateBound {
        objective: ObjectiveId,
        kind: ObjectiveKind,
        source: ObjectiveSource,
    },
}

/// A required input the projection could not know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UncertainInput {
    ReadyForceUnknown,
    ReadyCapabilitiesUnknown,
    DeliveryEtaUnknown,
    TravelSpeedUnknown,
    StrategyIntentUnavailable,
    RouteUnknown { objective: ObjectiveId },
    ContactIdentityUnknown { contact: UnitId },
    ContactEvidenceStale { contact: UnitId },
    TargetMobilityUnknown { contact: UnitId },
    BindingShortfallUnknown { mission: MissionKey },
    ProductionEtaUnknown { capability: Capability },
}

/// Why a capability or force gap is not directly executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortfallClass {
    /// Every missing capability is producible and production fits the deadline.
    ProducibleCapability,
    /// Producible, but production plus delivery cannot meet the deadline.
    ProducibleCapabilityTooLate,
    /// At least one missing capability is not producible.
    UnproducibleCapability,
    /// Capabilities are present; known ready force is below the requirement.
    ForceGap,
    /// Ready force or capabilities are unknown, so the gap cannot be sized.
    ReadyStateUnknown,
}

/// The exact objective/deadline context of an actionable shortfall.
#[derive(Clone, Debug, PartialEq)]
pub struct ShortfallContext {
    pub objective: ObjectiveId,
    pub kind: ObjectiveKind,
    pub source: ObjectiveSource,
    pub mission: Option<MissionKey>,
    /// Exact deadline (opening deadline, shortened by an active binding).
    pub deadline: Tick,
    pub seconds_remaining: f64,
    pub missing_capabilities: Vec<Capability>,
    pub unmet_force_value: f64,
    pub effective_eta_seconds: f64,
    pub class: ShortfallClass,
}

/// Typed feasibility. Only `Shortfall` is a candidate for a supply request; the
/// others are different situations and must not be conflated with it.
#[derive(Clone, Debug, PartialEq)]
pub enum Feasibility {
    Executable,
    Deferred,
    Shortfall(ShortfallContext),
    ImpossibleDeadline {
        deadline: Tick,
        seconds_remaining: f64,
        effective_eta_seconds: f64,
    },
    RouteBlocked,
    NoStrategicValue,
    BelowDeferThreshold,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RankedCandidate {
    pub ranked: RankedObjective,
    pub source: SourceBinding,
    pub feasibility: Feasibility,
}

/// Two or more individually actionable candidates need more force than is ready.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceContention {
    pub available: f64,
    pub combined_required: f64,
    pub actionable: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OperationsCandidateReport {
    pub tick: Tick,
    pub authority: ProjectionAuthority,
    pub intent: IntentBasis,
    /// The exact input handed to the existing ranker, for audit and replay.
    pub ranking_input: RankingInput,
    /// Ranker order.
    pub candidates: Vec<RankedCandidate>,
    pub top_actionable: Option<ObjectiveId>,
    pub recommended_defer: bool,
    pub contention: Option<ForceContention>,
    pub omissions: Vec<Omission>,
    pub omissions_truncated: u32,
    pub uncertain_inputs: Vec<UncertainInput>,
    pub uncertain_truncated: u32,
}

struct Built {
    candidate: ObjectiveCandidate,
    source: SourceBinding,
}

struct Allocation {
    defense_priority: u8,
    raid_priority: u8,
    defense_multiplier: f64,
    raid_multiplier: f64,
    basis: IntentBasis,
}

#[derive(Default)]
struct Pressure {
    sources: u32,
    anonymous: bool,
    known_value: f64,
}

struct Seen<'a> {
    contact: &'a Contact,
    evidence: EvidenceClass,
    profile: Option<&'a UnitProfile>,
}

fn priority_weight(priority: u8) -> f64 {
    f64::from(priority) / 100.0
}

fn allocation(now: Tick, intent: Option<&StrategicIntent>) -> Result<Allocation, CoreError> {
    let defaults = |basis| Allocation {
        defense_priority: DEFAULT_DEFENSE_PRIORITY,
        raid_priority: DEFAULT_RAID_PRIORITY,
        defense_multiplier: 1.0,
        raid_multiplier: 1.0,
        basis,
    };
    let Some(intent) = intent else {
        return Ok(defaults(IntentBasis::Absent));
    };
    match intent.validate(now) {
        Ok(()) => Ok(Allocation {
            defense_priority: intent.defense_priority,
            raid_priority: intent.raid_priority,
            defense_multiplier: intent.defense_demand_multiplier,
            raid_multiplier: intent.raid_demand_multiplier,
            basis: IntentBasis::Active {
                epoch: intent.epoch,
                revision: intent.revision,
            },
        }),
        Err(CoreError::Expired) => Ok(defaults(IntentBasis::Expired {
            epoch: intent.epoch,
            revision: intent.revision,
        })),
        Err(error) => Err(error),
    }
}

fn source_value(profile: &UnitProfile) -> f64 {
    profile.cost.metal + profile.cost.energy / 60.0
}

fn armed(profile: &UnitProfile) -> bool {
    profile.damage > 0.0 || profile.combat.nominal_dps > 0.0
}

fn classify_contact<'a>(
    snapshot: &'a ActorSnapshot,
    contact: &'a Contact,
    config: &CandidateProjectionConfig,
) -> Seen<'a> {
    let profile = snapshot.profile_for_contact(contact);
    let evidence = if !contact.current() {
        EvidenceClass::Stale
    } else if contact.identity.is_none() {
        EvidenceClass::CurrentAnonymous
    } else if profile.is_none() {
        EvidenceClass::CurrentUncataloged
    } else if contact.position_error > config.max_position_error
        || contact.age_seconds > config.max_contact_age_seconds
    {
        EvidenceClass::CurrentImprecise
    } else {
        EvidenceClass::CurrentIdentified
    };
    Seen {
        contact,
        evidence,
        profile,
    }
}

pub(super) fn current_raid_evidence(snapshot: &ActorSnapshot, contact: &Contact) -> bool {
    contact.health_fraction.is_none_or(|health| health > 0.)
        && classify_contact(snapshot, contact, &CandidateProjectionConfig::default()).evidence
            == EvidenceClass::CurrentIdentified
}

fn pressure_near(center: Point2, radius: f32, seen: &[Seen<'_>]) -> Pressure {
    let mut pressure = Pressure::default();
    for s in seen {
        if s.evidence == EvidenceClass::Stale || center.distance(s.contact.position) > radius {
            continue;
        }
        match s.profile {
            None => {
                pressure.sources += 1;
                pressure.anonymous = true;
            }
            Some(p) if armed(p) => {
                pressure.sources += 1;
                pressure.known_value +=
                    source_value(p) * f64::from(s.contact.health_fraction.unwrap_or(1.0));
            }
            Some(_) => {}
        }
    }
    pressure
}

struct Context<'a> {
    inputs: &'a CandidateInputs<'a>,
    bindings: BTreeMap<(ObjectiveKind, UnitId), &'a OperationBinding>,
    available_caps: BTreeSet<Capability>,
}

impl Context<'_> {
    fn route(&self, fact: Option<RouteFact>) -> (Option<bool>, Option<f64>) {
        match fact {
            Some(RouteFact::Feasible { length }) => (
                Some(true),
                self.inputs
                    .travel
                    .force_speed
                    .map(|speed| f64::from(length) / f64::from(speed)),
            ),
            Some(RouteFact::Blocked) => (Some(false), None),
            None => (None, None),
        }
    }

    fn deadline(&self, binding: Option<&OperationBinding>) -> Tick {
        binding.map_or(self.inputs.deadline, |b| b.expires.min(self.inputs.deadline))
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        &self,
        kind: ObjectiveKind,
        source: ObjectiveSource,
        evidence: EvidenceClass,
        binding: Option<&OperationBinding>,
        fact: Option<RouteFact>,
        capability: Capability,
        values: (f64, f64),
        threat: (bool, f64),
        urgency: (u8, Option<UnitId>),
    ) -> Built {
        let objective = objective_id(kind, &source);
        let (route_known_feasible, travel_eta_seconds) = self.route(fact);
        let (strategic_value, required_force_value) = values;
        Built {
            candidate: ObjectiveCandidate {
                id: objective,
                kind,
                strategic_value,
                critical_defense_urgency: urgency.0,
                protected_asset: urgency.1,
                deadline: self.deadline(binding),
                required_force_value,
                required_capabilities: vec![capability],
                matched_capabilities: if self.available_caps.contains(&capability) {
                    vec![capability]
                } else {
                    vec![]
                },
                travel_eta_seconds,
                delivery_eta_seconds: self.inputs.ready.delivery_eta_seconds,
                route_known_feasible,
                enemy_identity_known: threat.0,
                known_threat_value: threat.1,
                abandonment_cost: 0.0,
            },
            source: SourceBinding {
                objective,
                kind,
                source,
                evidence,
                mission: binding.map(|b| b.mission),
            },
        }
    }

    /// Required force of a bound mission is its current known shortfall.
    fn force_for(
        &self,
        binding: Option<&OperationBinding>,
        full: f64,
        uncertain: &mut BTreeSet<UncertainInput>,
    ) -> f64 {
        match binding {
            Some(b) => match b.ready_shortfall {
                Some(gap) => gap.min(full),
                None => {
                    uncertain.insert(UncertainInput::BindingShortfallUnknown { mission: b.mission });
                    full
                }
            },
            None => full,
        }
    }
}

/// Hydrate the existing `RankingInput` from actor-legal inputs, rank it with the
/// existing pure ranker and return the result with typed source bindings.
pub fn project_candidates(
    config: &CandidateProjectionConfig,
    inputs: &CandidateInputs<'_>,
) -> Result<OperationsCandidateReport, CoreError> {
    config.validate()?;
    let snapshot = inputs.snapshot;
    snapshot.validate()?;
    let now = snapshot.tick;
    if !inputs.authority.valid()
        || inputs.authority.radius <= 0.0
        || !inputs.enemy_survey.valid()
        || inputs.enemy_survey.radius <= 0.0
    {
        return Err(CoreError::InvalidInput);
    }
    validate_facts(inputs)?;
    let alloc = allocation(now, inputs.intent)?;

    let mut bindings = BTreeMap::new();
    if inputs.bindings.len() > MAX_BINDINGS {
        return Err(CoreError::InvalidInput);
    }
    for binding in inputs.bindings {
        if !matches!(binding.kind, ObjectiveKind::DefendAsset | ObjectiveKind::Raid)
            || binding.ready_shortfall.is_some_and(|v| !v.is_finite() || v < 0.0)
        {
            return Err(CoreError::InvalidInput);
        }
        if bindings
            .insert((binding.kind, binding.target), binding)
            .is_some()
        {
            return Err(CoreError::Duplicate);
        }
    }

    let mut uncertain = BTreeSet::new();
    let mut omissions: BTreeSet<Omission> = BTreeSet::new();
    if inputs.ready.value.is_none() {
        uncertain.insert(UncertainInput::ReadyForceUnknown);
    }
    let available_caps = match &inputs.ready.capabilities {
        Some(set) => set.clone(),
        None => {
            uncertain.insert(UncertainInput::ReadyCapabilitiesUnknown);
            BTreeSet::new()
        }
    };
    if inputs.ready.delivery_eta_seconds.is_none() {
        uncertain.insert(UncertainInput::DeliveryEtaUnknown);
    }
    if inputs.travel.force_speed.is_none() {
        uncertain.insert(UncertainInput::TravelSpeedUnknown);
    }
    if alloc.basis == IntentBasis::Absent
        || matches!(alloc.basis, IntentBasis::Expired { .. })
    {
        uncertain.insert(UncertainInput::StrategyIntentUnavailable);
    }

    // Deterministic, bounded scans: sort by identity first, then cut.
    let mut units: Vec<_> = snapshot.units.iter().collect();
    units.sort_by_key(|u| u.id);
    if units.len() > MAX_SCANNED_ASSETS {
        omissions.insert(Omission::ScanBound {
            what: ScanKind::Assets,
            omitted: (units.len() - MAX_SCANNED_ASSETS) as u32,
        });
        units.truncate(MAX_SCANNED_ASSETS);
    }
    let mut contacts: Vec<_> = snapshot.contacts.iter().collect();
    contacts.sort_by_key(|c| c.id);
    if contacts.len() > MAX_SCANNED_CONTACTS {
        omissions.insert(Omission::ScanBound {
            what: ScanKind::Contacts,
            omitted: (contacts.len() - MAX_SCANNED_CONTACTS) as u32,
        });
        contacts.truncate(MAX_SCANNED_CONTACTS);
    }
    let seen: Vec<Seen<'_>> = contacts
        .iter()
        .map(|c| classify_contact(snapshot, c, config))
        .collect();

    let ctx = Context {
        inputs,
        bindings,
        available_caps,
    };
    let mut built: Vec<Built> = Vec::new();

    // Defend: own economic assets (factory, or a definition that extracts metal).
    let mut live_assets = BTreeSet::new();
    for unit in &units {
        let economic = unit.active
            && unit.health > 0.0
            && unit.speed == 0.0
            && (unit.role == UnitRole::Factory
                || inputs.extractor_definitions.contains(&unit.definition));
        if !economic {
            continue;
        }
        live_assets.insert(unit.id);
        let binding = ctx
            .bindings
            .get(&(ObjectiveKind::DefendAsset, unit.id))
            .copied();
        let source = ObjectiveSource::OwnAsset(unit.id);
        if !inputs.authority.contains(unit.position) {
            omissions.insert(Omission::IllegalTarget {
                kind: ObjectiveKind::DefendAsset,
                source,
                reason: IllegalTargetReason::OutsideAuthority,
                deadline: ctx.deadline(binding),
                mission: binding.map(|b| b.mission),
            });
            continue;
        }
        let weight = if unit.role == UnitRole::Factory {
            1.0
        } else {
            config.extractor_asset_weight
        };
        let pressure = pressure_near(unit.position, config.pressure_radius, &seen);
        let force = ctx.force_for(
            binding,
            config.defend_force_value * alloc.defense_multiplier,
            &mut uncertain,
        );
        built.push(ctx.build(
            ObjectiveKind::DefendAsset,
            source,
            EvidenceClass::OwnObserved,
            binding,
            inputs.travel.routes.get(&unit.id).copied(),
            Capability::GroundCombat,
            (
                config.defend_value * priority_weight(alloc.defense_priority) * weight,
                force,
            ),
            (!pressure.anonymous, pressure.known_value),
            (
                pressure.sources.min(u32::from(config.max_urgency)) as u8,
                Some(unit.id),
            ),
        ));
    }
    for ((kind, target), binding) in &ctx.bindings {
        if *kind == ObjectiveKind::DefendAsset && !live_assets.contains(target) {
            omissions.insert(Omission::BoundAssetUnavailable {
                target: *target,
                mission: binding.mission,
                deadline: ctx.deadline(Some(binding)),
            });
        }
    }

    // Contacts: Raid only on current, legally identified, precise evidence.
    let mut has_raid = false;
    let mut visible_targets = BTreeSet::new();
    for s in &seen {
        let c = s.contact;
        visible_targets.insert(c.id);
        let source = ObjectiveSource::Contact(c.id);
        let raid_binding = ctx.bindings.get(&(ObjectiveKind::Raid, c.id)).copied();
        if !inputs.authority.contains(c.position) {
            omissions.insert(Omission::IllegalTarget {
                kind: if s.evidence == EvidenceClass::CurrentIdentified {
                    ObjectiveKind::Raid
                } else {
                    ObjectiveKind::Recon
                },
                source,
                reason: IllegalTargetReason::OutsideAuthority,
                deadline: ctx.deadline(raid_binding),
                mission: raid_binding.map(|b| b.mission),
            });
            continue;
        }
        if s.evidence == EvidenceClass::CurrentIdentified {
            let illegal = if inputs.closed_raid_targets.contains(&c.id) {
                Some(IllegalTargetReason::ClosedTarget)
            } else if c.health_fraction == Some(0.0) {
                Some(IllegalTargetReason::ZeroHealthObserved)
            } else {
                None
            };
            if let Some(reason) = illegal {
                omissions.insert(Omission::IllegalTarget {
                    kind: ObjectiveKind::Raid,
                    source,
                    reason,
                    deadline: ctx.deadline(raid_binding),
                    mission: raid_binding.map(|b| b.mission),
                });
                continue;
            }
            let profile = s.profile.expect("identified evidence has a profile");
            let class_weight = if profile.role == UnitRole::Factory {
                1.0
            } else if c
                .identity
                .as_ref()
                .is_some_and(|name| inputs.extractor_definitions.contains(name))
            {
                config.extractor_target_weight
            } else {
                config.other_target_weight
            };
            if !(profile.combat.ground_movement
                || matches!(profile.role, UnitRole::Factory | UnitRole::Structure))
            {
                uncertain.insert(UncertainInput::TargetMobilityUnknown { contact: c.id });
            }
            // Escorts: other current contacts near the target count as threat.
            let pressure = pressure_near(c.position, config.pressure_radius, &seen);
            let force = ctx.force_for(
                raid_binding,
                config.raid_force_value * alloc.raid_multiplier,
                &mut uncertain,
            );
            has_raid = true;
            built.push(ctx.build(
                ObjectiveKind::Raid,
                source,
                EvidenceClass::CurrentIdentified,
                raid_binding,
                inputs.travel.routes.get(&c.id).copied(),
                Capability::GroundCombat,
                (
                    config.raid_value * priority_weight(alloc.raid_priority) * class_weight,
                    force,
                ),
                (!pressure.anonymous, pressure.known_value),
                (0, None),
            ));
            continue;
        }
        // Anything else is a scouting lead, not a target-specific Raid.
        let (lead_weight, identity_known) = match s.evidence {
            EvidenceClass::CurrentAnonymous | EvidenceClass::CurrentUncataloged => {
                uncertain.insert(UncertainInput::ContactIdentityUnknown { contact: c.id });
                (1.0, false)
            }
            EvidenceClass::CurrentImprecise => (0.6, true),
            _ => {
                uncertain.insert(UncertainInput::ContactEvidenceStale { contact: c.id });
                (0.8, c.identity.is_some() && s.profile.is_some())
            }
        };
        built.push(ctx.build(
            ObjectiveKind::Recon,
            source,
            s.evidence,
            raid_binding,
            inputs.travel.routes.get(&c.id).copied(),
            Capability::Recon,
            (
                config.recon_value * lead_weight,
                config.scout_force_value,
            ),
            (identity_known, 0.0),
            (0, None),
        ));
    }
    // A bound Raid target that is no longer disclosed needs evidence again.
    for ((kind, target), binding) in &ctx.bindings {
        if *kind != ObjectiveKind::Raid || visible_targets.contains(target) {
            continue;
        }
        uncertain.insert(UncertainInput::ContactEvidenceStale { contact: *target });
        built.push(ctx.build(
            ObjectiveKind::Recon,
            ObjectiveSource::Contact(*target),
            EvidenceClass::Unavailable,
            Some(binding),
            inputs.travel.routes.get(target).copied(),
            Capability::Recon,
            (config.recon_value, config.scout_force_value),
            (false, 0.0),
            (0, None),
        ));
    }
    // With no raidable target, scouting the public survey prior is the lead.
    if !has_raid {
        built.push(ctx.build(
            ObjectiveKind::Recon,
            ObjectiveSource::SurveyPrior,
            EvidenceClass::PublicPrior,
            None,
            inputs.travel.survey_route,
            Capability::Recon,
            (config.recon_value * 0.5, config.scout_force_value),
            (false, 0.0),
            (0, None),
        ));
    }

    // Withhold colliding ids, then bound by strategic value (content-determined).
    let mut by_id: BTreeMap<ObjectiveId, Vec<usize>> = BTreeMap::new();
    for (i, b) in built.iter().enumerate() {
        by_id.entry(b.source.objective).or_default().push(i);
    }
    let collided: BTreeSet<usize> = by_id
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .flat_map(|(id, v)| {
            omissions.insert(Omission::IdCollision { objective: *id });
            v.iter().copied()
        })
        .collect();
    let mut kept: Vec<Built> = built
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !collided.contains(i))
        .map(|(_, b)| b)
        .collect();
    kept.sort_by(|a, b| {
        b.candidate
            .strategic_value
            .total_cmp(&a.candidate.strategic_value)
            .then_with(|| a.source.objective.cmp(&b.source.objective))
    });
    for cut in kept.split_off(kept.len().min(MAX_PROJECTED_CANDIDATES)) {
        omissions.insert(Omission::CandidateBound {
            objective: cut.source.objective,
            kind: cut.source.kind,
            source: cut.source.source,
        });
    }
    let defer = ObjectiveSource::Defer;
    let defer_id = objective_id(ObjectiveKind::Defer, &defer);
    kept.push(Built {
        candidate: ObjectiveCandidate {
            id: defer_id,
            kind: ObjectiveKind::Defer,
            strategic_value: 0.0,
            critical_defense_urgency: 0,
            protected_asset: None,
            deadline: inputs.deadline,
            required_force_value: 0.0,
            required_capabilities: vec![],
            matched_capabilities: vec![],
            travel_eta_seconds: Some(0.0),
            delivery_eta_seconds: Some(0.0),
            route_known_feasible: Some(true),
            enemy_identity_known: true,
            known_threat_value: 0.0,
            abandonment_cost: 0.0,
        },
        source: SourceBinding {
            objective: defer_id,
            kind: ObjectiveKind::Defer,
            source: defer,
            evidence: EvidenceClass::NotApplicable,
            mission: None,
        },
    });
    kept.sort_by_key(|b| b.source.objective);
    for b in &kept {
        if b.candidate.route_known_feasible.is_none() {
            uncertain.insert(UncertainInput::RouteUnknown {
                objective: b.source.objective,
            });
        }
    }

    let available = inputs.ready.value.unwrap_or(0.0);
    let ranking_input = RankingInput {
        now,
        available_force_value: available,
        candidates: kept.iter().map(|b| b.candidate.clone()).collect(),
    };
    let report = rank_objectives(&config.ranking, &ranking_input)?;

    let by_objective: BTreeMap<ObjectiveId, &Built> =
        kept.iter().map(|b| (b.source.objective, b)).collect();
    let mut candidates = Vec::with_capacity(report.ranked.len());
    for ranked in report.ranked {
        let entry = by_objective
            .get(&ranked.id)
            .ok_or(CoreError::InvalidInput)?;
        let feasibility = classify(&ctx, &entry.source, &entry.candidate, &ranked, &mut uncertain);
        candidates.push(RankedCandidate {
            source: entry.source.clone(),
            feasibility,
            ranked,
        });
    }

    let actionable: Vec<_> = candidates
        .iter()
        .filter(|c| c.ranked.actionability == Actionability::Actionable)
        .collect();
    let combined: f64 = actionable
        .iter()
        .filter_map(|c| by_objective.get(&c.ranked.id))
        .map(|b| b.candidate.required_force_value)
        .sum();
    let contention = (actionable.len() >= 2 && inputs.ready.value.is_some() && combined > available + 1e-6)
        .then_some(ForceContention {
            available,
            combined_required: combined,
            actionable: actionable.len() as u32,
        });

    let mut omissions: Vec<_> = omissions.into_iter().collect();
    let omissions_truncated = omissions.len().saturating_sub(MAX_REPORTED_OMISSIONS) as u32;
    omissions.truncate(MAX_REPORTED_OMISSIONS);
    let mut uncertain_inputs: Vec<_> = uncertain.into_iter().collect();
    let uncertain_truncated = uncertain_inputs.len().saturating_sub(MAX_REPORTED_UNCERTAIN) as u32;
    uncertain_inputs.truncate(MAX_REPORTED_UNCERTAIN);

    Ok(OperationsCandidateReport {
        tick: now,
        authority: ProjectionAuthority::AdvisoryOnly,
        intent: alloc.basis,
        ranking_input,
        candidates,
        top_actionable: report.top_actionable,
        recommended_defer: report.recommended_defer,
        contention,
        omissions,
        omissions_truncated,
        uncertain_inputs,
        uncertain_truncated,
    })
}

fn validate_facts(inputs: &CandidateInputs<'_>) -> Result<(), CoreError> {
    let bad_route = |fact: &RouteFact| {
        matches!(fact, RouteFact::Feasible { length } if !length.is_finite() || *length < 0.0)
    };
    if inputs
        .travel
        .force_speed
        .is_some_and(|v| !v.is_finite() || v <= 0.0)
        || inputs.travel.routes.values().any(bad_route)
        || inputs.travel.survey_route.as_ref().is_some_and(bad_route)
        || inputs.travel.routes.len() > MAX_SCANNED_ASSETS + MAX_SCANNED_CONTACTS
        || inputs
            .ready
            .value
            .is_some_and(|v| !v.is_finite() || v < 0.0)
        || inputs
            .ready
            .delivery_eta_seconds
            .is_some_and(|v| !v.is_finite() || v < 0.0)
        || inputs
            .producible
            .values()
            .any(|p| p.eta_seconds.is_some_and(|v| !v.is_finite() || v < 0.0))
    {
        return Err(CoreError::InvalidInput);
    }
    Ok(())
}

fn classify(
    ctx: &Context<'_>,
    source: &SourceBinding,
    candidate: &ObjectiveCandidate,
    ranked: &RankedObjective,
    uncertain: &mut BTreeSet<UncertainInput>,
) -> Feasibility {
    let Actionability::Unactionable(reason) = ranked.actionability else {
        return match ranked.actionability {
            Actionability::HoldDefer => Feasibility::Deferred,
            _ => Feasibility::Executable,
        };
    };
    let now = ctx.inputs.snapshot.tick;
    let seconds_remaining = candidate.deadline.0.saturating_sub(now.0) as f64 / 30.0;
    match reason {
        UnactionableReason::ImpossibleDeadline => Feasibility::ImpossibleDeadline {
            deadline: candidate.deadline,
            seconds_remaining,
            effective_eta_seconds: ranked.effective_eta_seconds,
        },
        UnactionableReason::RouteInfeasible => Feasibility::RouteBlocked,
        UnactionableReason::IrrelevantSector => Feasibility::NoStrategicValue,
        UnactionableReason::BelowDeferThreshold => Feasibility::BelowDeferThreshold,
        UnactionableReason::MissingCapability | UnactionableReason::InsufficientForce => {
            let need = ranked.unmet_need.clone();
            let missing = need
                .as_ref()
                .map(|n| n.missing_capabilities.clone())
                .unwrap_or_default();
            let unmet = need.as_ref().map_or(0.0, |n| n.unmet_force_value);
            let state_unknown =
                ctx.inputs.ready.value.is_none() || ctx.inputs.ready.capabilities.is_none();
            let class = if state_unknown {
                ShortfallClass::ReadyStateUnknown
            } else if missing.is_empty() {
                ShortfallClass::ForceGap
            } else if missing
                .iter()
                .any(|cap| !ctx.inputs.producible.contains_key(cap))
            {
                ShortfallClass::UnproducibleCapability
            } else {
                let mut lead = 0.0_f64;
                for cap in &missing {
                    match ctx.inputs.producible[cap].eta_seconds {
                        Some(eta) => lead = lead.max(eta),
                        None => {
                            uncertain
                                .insert(UncertainInput::ProductionEtaUnknown { capability: *cap });
                        }
                    }
                }
                if (lead + ranked.effective_eta_seconds) > seconds_remaining {
                    ShortfallClass::ProducibleCapabilityTooLate
                } else {
                    ShortfallClass::ProducibleCapability
                }
            };
            Feasibility::Shortfall(ShortfallContext {
                objective: source.objective,
                kind: source.kind,
                source: source.source,
                mission: source.mission,
                deadline: candidate.deadline,
                seconds_remaining,
                missing_capabilities: missing,
                unmet_force_value: unmet,
                effective_eta_seconds: ranked.effective_eta_seconds,
                class,
            })
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::strategic_opening::{CategoryAmounts, StrategicPosture, StrategicReason};
    use ach_core::{CombatProfile, MissionId, OwnUnit, ResourceAmount, Visibility};

    const FACTORY: UnitId = UnitId(1);
    const EXTRACTOR: UnitId = UnitId(2);
    const ENEMY_FACTORY: UnitId = UnitId(100);
    const DEADLINE: Tick = Tick(18_000);

    fn profile(role: UnitRole, metal: f64, damage: f32, ground: bool) -> UnitProfile {
        UnitProfile {
            name: String::new(),
            health: 100.0,
            cost: ResourceAmount::new(metal, 0.0),
            build_time: 1.0,
            build_power: 0.0,
            speed: 0.0,
            range: 100.0,
            damage,
            role,
            build_options: vec![],
            combat: CombatProfile {
                ground_movement: ground,
                nominal_dps: damage,
                ..Default::default()
            },
        }
    }

    fn own(id: UnitId, def: &str, role: UnitRole, x: f32, z: f32) -> OwnUnit {
        OwnUnit {
            id,
            definition: def.into(),
            position: Point2::new(x, z),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role,
            range: 0.0,
            speed: 0.0,
        }
    }

    fn contact(id: UnitId, identity: Option<&str>, vis: Visibility, x: f32, z: f32) -> Contact {
        Contact {
            id,
            position: Point2::new(x, z),
            identity: identity.map(str::to_owned),
            health_fraction: Some(1.0),
            visibility: vis,
            age_seconds: 0.0,
            position_error: 8.0,
        }
    }

    fn mission(id: u64) -> MissionKey {
        MissionKey {
            id: MissionId(id),
            revision: 1,
        }
    }

    fn binding(kind: ObjectiveKind, target: UnitId, m: u64, expires: u64, gap: Option<f64>) -> OperationBinding {
        OperationBinding {
            kind,
            target,
            mission: mission(m),
            expires: Tick(expires),
            ready_shortfall: gap,
        }
    }

    fn intent(defense: u8, raid: u8, defense_mult: f64, raid_mult: f64) -> StrategicIntent {
        StrategicIntent {
            epoch: 1,
            revision: 1,
            posture: StrategicPosture::ApplyPressure,
            reason: StrategicReason::Assignment,
            valid_until: Tick(90_000),
            defense_priority: defense,
            raid_priority: raid,
            defense_demand_multiplier: defense_mult,
            raid_demand_multiplier: raid_mult,
            doctrine_action: None,
            caps: CategoryAmounts::default(),
        }
    }

    struct Fx {
        snapshot: ActorSnapshot,
        authority: Region,
        survey: Region,
        deadline: Tick,
        bindings: Vec<OperationBinding>,
        closed: BTreeSet<UnitId>,
        extractors: BTreeSet<String>,
        travel: PublicTravel,
        intent: Option<StrategicIntent>,
        ready: ReadyForce,
        producible: BTreeMap<Capability, ProductionFact>,
        config: CandidateProjectionConfig,
    }

    impl Fx {
        /// Two own assets, one current identified enemy factory, ample ready force.
        fn new() -> Self {
            let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(4096.0, 4096.0));
            snapshot.units = vec![
                own(FACTORY, "armfac", UnitRole::Factory, 1000.0, 1000.0),
                own(EXTRACTOR, "armmex", UnitRole::Structure, 1100.0, 1000.0),
            ];
            snapshot.contacts = vec![contact(
                ENEMY_FACTORY,
                Some("enemy_fac"),
                Visibility::LineOfSight,
                1500.0,
                1500.0,
            )];
            for (name, p) in [
                ("armfac", profile(UnitRole::Factory, 600.0, 0.0, true)),
                ("armmex", profile(UnitRole::Structure, 100.0, 0.0, true)),
                ("enemy_fac", profile(UnitRole::Factory, 600.0, 0.0, true)),
                ("enemy_mex", profile(UnitRole::Structure, 100.0, 0.0, true)),
                ("enemy_tank", profile(UnitRole::Combat, 200.0, 30.0, true)),
            ] {
                snapshot.profiles.insert(name.into(), p);
            }
            let mut travel = PublicTravel {
                force_speed: Some(50.0),
                ..Default::default()
            };
            travel
                .routes
                .insert(FACTORY, RouteFact::Feasible { length: 200.0 });
            travel
                .routes
                .insert(EXTRACTOR, RouteFact::Feasible { length: 250.0 });
            travel
                .routes
                .insert(ENEMY_FACTORY, RouteFact::Feasible { length: 800.0 });
            Self {
                snapshot,
                authority: Region {
                    center: Point2::new(2048.0, 2048.0),
                    radius: 1800.0,
                },
                survey: Region {
                    center: Point2::new(2600.0, 2600.0),
                    radius: 400.0,
                },
                deadline: DEADLINE,
                bindings: vec![],
                closed: BTreeSet::new(),
                extractors: ["armmex".to_string(), "enemy_mex".to_string()].into(),
                travel,
                intent: None,
                ready: ReadyForce {
                    value: Some(400.0),
                    capabilities: Some([Capability::GroundCombat, Capability::Recon].into()),
                    delivery_eta_seconds: Some(10.0),
                },
                producible: BTreeMap::new(),
                config: CandidateProjectionConfig::default(),
            }
        }

        fn try_report(&self) -> Result<OperationsCandidateReport, CoreError> {
            project_candidates(
                &self.config,
                &CandidateInputs {
                    snapshot: &self.snapshot,
                    authority: self.authority,
                    enemy_survey: self.survey,
                    deadline: self.deadline,
                    bindings: &self.bindings,
                    closed_raid_targets: &self.closed,
                    extractor_definitions: &self.extractors,
                    travel: &self.travel,
                    intent: self.intent.as_ref(),
                    ready: &self.ready,
                    producible: &self.producible,
                },
            )
        }

        fn report(&self) -> OperationsCandidateReport {
            self.try_report().expect("valid inputs")
        }
    }

    fn find<'a>(
        report: &'a OperationsCandidateReport,
        kind: ObjectiveKind,
        source: ObjectiveSource,
    ) -> &'a RankedCandidate {
        report
            .candidates
            .iter()
            .find(|c| c.source.kind == kind && c.source.source == source)
            .unwrap_or_else(|| panic!("missing {kind:?} {source:?}"))
    }

    fn has(report: &OperationsCandidateReport, kind: ObjectiveKind, source: ObjectiveSource) -> bool {
        report
            .candidates
            .iter()
            .any(|c| c.source.kind == kind && c.source.source == source)
    }

    const DEFEND_F: ObjectiveSource = ObjectiveSource::OwnAsset(FACTORY);
    const RAID_E: ObjectiveSource = ObjectiveSource::Contact(ENEMY_FACTORY);

    #[test]
    fn competing_defend_and_raid_have_typed_bindings_and_contend_for_force() {
        let mut fx = Fx::new();
        fx.ready.value = Some(350.0);
        let report = fx.report();
        assert_eq!(report.authority, ProjectionAuthority::AdvisoryOnly);
        assert_eq!(report.intent, IntentBasis::Absent);
        let defend = find(&report, ObjectiveKind::DefendAsset, DEFEND_F);
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        assert_eq!(defend.feasibility, Feasibility::Executable);
        assert_eq!(raid.feasibility, Feasibility::Executable);
        assert_eq!(defend.source.evidence, EvidenceClass::OwnObserved);
        assert_eq!(raid.source.evidence, EvidenceClass::CurrentIdentified);
        assert_eq!(defend.source.objective, objective_id(ObjectiveKind::DefendAsset, &DEFEND_F));
        assert_eq!(raid.source.mission, None);
        assert!(has(&report, ObjectiveKind::DefendAsset, ObjectiveSource::OwnAsset(EXTRACTOR)));
        assert!(has(&report, ObjectiveKind::Defer, ObjectiveSource::Defer));
        // Each is affordable alone, not together: the ranker does not allocate.
        let contention = report.contention.expect("actionable objectives share 350 force");
        assert_eq!(contention.available, 350.0);
        assert!(contention.combined_required > 350.0);
        assert!(contention.actionable >= 2);
        assert!(report.top_actionable.is_some());
        assert!(!report.recommended_defer);
        // The report carries the exact ranker input and agrees with a fresh ranking.
        let again = rank_objectives(&fx.config.ranking, &report.ranking_input).unwrap();
        let order: Vec<_> = report.candidates.iter().map(|c| c.ranked.id).collect();
        assert_eq!(again.ranked.iter().map(|r| r.id).collect::<Vec<_>>(), order);
        assert!(report.ranking_input.candidates.len() <= MAX_CANDIDATE_OBJECTIVES);
    }

    #[test]
    fn defer_and_recon_alternatives_without_a_legal_target() {
        let mut fx = Fx::new();
        fx.snapshot.units.clear();
        fx.snapshot.contacts = vec![contact(UnitId(101), None, Visibility::Radar, 1400.0, 1400.0)];
        let report = fx.report();
        assert!(!report.candidates.iter().any(|c| c.source.kind == ObjectiveKind::Raid));
        let lead = find(&report, ObjectiveKind::Recon, ObjectiveSource::Contact(UnitId(101)));
        assert_eq!(lead.source.evidence, EvidenceClass::CurrentAnonymous);
        assert!(has(&report, ObjectiveKind::Recon, ObjectiveSource::SurveyPrior));
        // Unknown route (none supplied) and unknown identity: defer is recommended.
        assert!(report.recommended_defer);
        assert!(matches!(lead.ranked.actionability, Actionability::Unactionable(_)));
        assert_eq!(report.candidates[0].source.kind, ObjectiveKind::Defer);
        // With a known short route the same lead becomes actionable.
        fx.travel
            .routes
            .insert(UnitId(101), RouteFact::Feasible { length: 100.0 });
        let report = fx.report();
        let lead = find(&report, ObjectiveKind::Recon, ObjectiveSource::Contact(UnitId(101)));
        assert_eq!(lead.feasibility, Feasibility::Executable);
        assert_eq!(report.top_actionable, Some(lead.source.objective));
        assert!(!report.recommended_defer);
    }

    #[test]
    fn unidentified_stale_or_imprecise_contacts_never_become_target_specific_raids() {
        let mut fx = Fx::new();
        fx.snapshot.contacts = vec![
            contact(UnitId(101), None, Visibility::Radar, 1400.0, 1400.0),
            contact(UnitId(102), Some("enemy_fac"), Visibility::Remembered, 1450.0, 1450.0),
            contact(UnitId(103), Some("enemy_fac"), Visibility::Ghost, 1500.0, 1450.0),
            contact(UnitId(104), Some("unknown_type"), Visibility::LineOfSight, 1450.0, 1500.0),
            Contact {
                position_error: 500.0,
                ..contact(UnitId(105), Some("enemy_fac"), Visibility::Radar, 1500.0, 1400.0)
            },
            Contact {
                age_seconds: 60.0,
                ..contact(UnitId(106), Some("enemy_fac"), Visibility::LineOfSight, 1550.0, 1400.0)
            },
            contact(ENEMY_FACTORY, Some("enemy_fac"), Visibility::LineOfSight, 1500.0, 1500.0),
        ];
        let report = fx.report();
        let raids: Vec<_> = report
            .candidates
            .iter()
            .filter(|c| c.source.kind == ObjectiveKind::Raid)
            .collect();
        assert_eq!(raids.len(), 1);
        assert_eq!(raids[0].source.source, RAID_E);
        for (id, evidence) in [
            (101, EvidenceClass::CurrentAnonymous),
            (102, EvidenceClass::Stale),
            (103, EvidenceClass::Stale),
            (104, EvidenceClass::CurrentUncataloged),
            (105, EvidenceClass::CurrentImprecise),
            (106, EvidenceClass::CurrentImprecise),
        ] {
            let lead = find(&report, ObjectiveKind::Recon, ObjectiveSource::Contact(UnitId(id)));
            assert_eq!(lead.source.evidence, evidence, "contact {id}");
        }
        assert!(report.uncertain_inputs.contains(&UncertainInput::ContactIdentityUnknown { contact: UnitId(101) }));
        assert!(report.uncertain_inputs.contains(&UncertainInput::ContactEvidenceStale { contact: UnitId(102) }));
        // No survey lead while an identified raid target exists.
        assert!(!has(&report, ObjectiveKind::Recon, ObjectiveSource::SurveyPrior));
    }

    #[test]
    fn missing_force_keeps_exact_objective_deadline_and_binding_context() {
        let mut fx = Fx::new();
        fx.ready.value = Some(100.0);
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        let Feasibility::Shortfall(ctx) = &raid.feasibility else {
            panic!("expected shortfall, got {:?}", raid.feasibility);
        };
        assert_eq!(ctx.class, ShortfallClass::ForceGap);
        assert_eq!(ctx.objective, raid.source.objective);
        assert_eq!(ctx.deadline, DEADLINE);
        assert_eq!(ctx.unmet_force_value, 200.0);
        assert!(ctx.missing_capabilities.is_empty());
        assert!(ctx.seconds_remaining > 599.0 && ctx.seconds_remaining <= 600.0);
        // An active binding shortens the deadline, echoes the mission and
        // narrows the requirement to its known ready shortfall.
        fx.bindings = vec![binding(ObjectiveKind::Raid, ENEMY_FACTORY, 7, 6_000, Some(120.0))];
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        let Feasibility::Shortfall(ctx) = &raid.feasibility else {
            panic!("expected shortfall");
        };
        assert_eq!(ctx.deadline, Tick(6_000));
        assert_eq!(ctx.mission, Some(mission(7)));
        assert!((ctx.unmet_force_value - 20.0).abs() < 1e-9);
        assert_eq!(raid.source.mission, Some(mission(7)));
        // An unknown binding shortfall is explicit and falls back to the full demand.
        fx.bindings[0].ready_shortfall = None;
        let report = fx.report();
        assert!(report.uncertain_inputs.contains(&UncertainInput::BindingShortfallUnknown { mission: mission(7) }));
        let Feasibility::Shortfall(ctx) = &find(&report, ObjectiveKind::Raid, RAID_E).feasibility else {
            panic!("expected shortfall");
        };
        assert_eq!(ctx.unmet_force_value, 200.0);
    }

    #[test]
    fn producible_capability_is_distinct_from_illegal_target_and_impossible_deadline() {
        let mut fx = Fx::new();
        fx.ready.capabilities = Some([Capability::Recon].into());
        fx.producible.insert(
            Capability::GroundCombat,
            ProductionFact { eta_seconds: Some(60.0) },
        );
        let class = |fx: &Fx| match &find(&fx.report(), ObjectiveKind::Raid, RAID_E).feasibility {
            Feasibility::Shortfall(ctx) => {
                assert_eq!(ctx.missing_capabilities, vec![Capability::GroundCombat]);
                assert_eq!(ctx.deadline, fx.deadline);
                ctx.class
            }
            other => panic!("expected shortfall, got {other:?}"),
        };
        assert_eq!(class(&fx), ShortfallClass::ProducibleCapability);
        fx.producible.insert(
            Capability::GroundCombat,
            ProductionFact { eta_seconds: Some(100_000.0) },
        );
        assert_eq!(class(&fx), ShortfallClass::ProducibleCapabilityTooLate);
        fx.producible.insert(Capability::GroundCombat, ProductionFact { eta_seconds: None });
        assert_eq!(class(&fx), ShortfallClass::ProducibleCapability);
        assert!(fx.report().uncertain_inputs.contains(&UncertainInput::ProductionEtaUnknown { capability: Capability::GroundCombat }));
        fx.producible.clear();
        assert_eq!(class(&fx), ShortfallClass::UnproducibleCapability);

        // Impossible deadline is its own class, even with a producible capability.
        fx.producible.insert(Capability::GroundCombat, ProductionFact { eta_seconds: Some(1.0) });
        fx.deadline = Tick(60);
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        assert!(matches!(raid.feasibility, Feasibility::ImpossibleDeadline { deadline: Tick(60), .. }));

        // Illegal targets are omissions, never shortfalls.
        let mut fx = Fx::new();
        fx.closed.insert(ENEMY_FACTORY);
        fx.snapshot.contacts.push(contact(UnitId(110), Some("enemy_fac"), Visibility::LineOfSight, 3900.0, 3900.0));
        fx.snapshot.contacts.push(Contact {
            health_fraction: Some(0.0),
            ..contact(UnitId(111), Some("enemy_fac"), Visibility::LineOfSight, 1600.0, 1500.0)
        });
        let report = fx.report();
        assert!(!report.candidates.iter().any(|c| c.source.kind == ObjectiveKind::Raid));
        for (id, reason) in [
            (ENEMY_FACTORY, IllegalTargetReason::ClosedTarget),
            (UnitId(110), IllegalTargetReason::OutsideAuthority),
            (UnitId(111), IllegalTargetReason::ZeroHealthObserved),
        ] {
            assert!(
                report.omissions.iter().any(|o| matches!(o,
                    Omission::IllegalTarget { source: ObjectiveSource::Contact(t), reason: r, deadline: DEADLINE, .. }
                    if *t == id && *r == reason)),
                "{id:?} {reason:?}"
            );
        }
    }

    #[test]
    fn unknown_route_and_delivery_facts_are_explicit_and_never_instant() {
        let known = Fx::new().report();
        let mut fx = Fx::new();
        fx.travel.routes.remove(&ENEMY_FACTORY);
        fx.travel.force_speed = None;
        fx.ready.delivery_eta_seconds = None;
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        let prior = fx.config.ranking.unknown_route_travel_seconds;
        assert!(raid.ranked.effective_eta_seconds >= 2.0 * prior);
        assert!(raid.ranked.net_score < find(&known, ObjectiveKind::Raid, RAID_E).ranked.net_score);
        assert!(raid.ranked.uncertainty_penalty > 0.0);
        for u in [
            UncertainInput::DeliveryEtaUnknown,
            UncertainInput::TravelSpeedUnknown,
            UncertainInput::RouteUnknown { objective: raid.source.objective },
        ] {
            assert!(report.uncertain_inputs.contains(&u), "{u:?}");
        }
        // Known route but unknown speed: travel is still not instant.
        fx.travel.routes.insert(ENEMY_FACTORY, RouteFact::Feasible { length: 800.0 });
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        assert!(raid.ranked.effective_eta_seconds >= 2.0 * prior);
        assert!(!report.uncertain_inputs.contains(&UncertainInput::RouteUnknown { objective: raid.source.objective }));
        // A known blocked route is its own feasibility class.
        fx.travel.routes.insert(ENEMY_FACTORY, RouteFact::Blocked);
        let report = fx.report();
        assert_eq!(find(&report, ObjectiveKind::Raid, RAID_E).feasibility, Feasibility::RouteBlocked);
    }

    #[test]
    fn strategy_priority_changes_ranking_through_the_current_intent() {
        let mut fx = Fx::new();
        fx.ready.value = Some(2000.0);
        fx.intent = Some(intent(200, 60, 1.0, 1.0));
        let defend_first = fx.report();
        assert_eq!(defend_first.intent, IntentBasis::Active { epoch: 1, revision: 1 });
        assert_eq!(
            defend_first.top_actionable,
            Some(find(&defend_first, ObjectiveKind::DefendAsset, DEFEND_F).source.objective)
        );
        fx.intent = Some(intent(60, 219, 1.0, 1.0));
        let raid_first = fx.report();
        assert_eq!(
            raid_first.top_actionable,
            Some(find(&raid_first, ObjectiveKind::Raid, RAID_E).source.objective)
        );
        assert_ne!(defend_first.top_actionable, raid_first.top_actionable);
        // Same candidates and ids; only values differ.
        let ids = |r: &OperationsCandidateReport| r.ranking_input.candidates.iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(&defend_first), ids(&raid_first));
        // A demand multiplier raises the force the objective needs.
        fx.ready.value = Some(400.0);
        fx.intent = Some(intent(60, 219, 1.0, 3.0));
        let report = fx.report();
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        assert!(matches!(&raid.feasibility,
            Feasibility::Shortfall(c) if c.class == ShortfallClass::ForceGap && (c.unmet_force_value - 500.0).abs() < 1e-9));
        // Priority zero is zero value, labelled as such.
        fx.intent = Some(intent(0, 219, 1.0, 1.0));
        let report = fx.report();
        assert_eq!(find(&report, ObjectiveKind::DefendAsset, DEFEND_F).feasibility, Feasibility::NoStrategicValue);
        // An expired intent uses the host defaults, and says so.
        let mut expired = intent(200, 60, 1.0, 1.0);
        expired.valid_until = Tick(0);
        fx.intent = Some(expired);
        let report = fx.report();
        assert_eq!(report.intent, IntentBasis::Expired { epoch: 1, revision: 1 });
        assert!(report.uncertain_inputs.contains(&UncertainInput::StrategyIntentUnavailable));
        fx.intent = None;
        let none = fx.report();
        assert_eq!(report.ranking_input, none.ranking_input);
    }

    fn rich_world() -> Fx {
        let mut fx = Fx::new();
        fx.snapshot.contacts.extend([
            contact(UnitId(101), None, Visibility::Radar, 1400.0, 1400.0),
            contact(UnitId(102), Some("enemy_fac"), Visibility::Remembered, 1450.0, 1450.0),
            contact(UnitId(103), Some("enemy_mex"), Visibility::LineOfSight, 1800.0, 1500.0),
            contact(UnitId(104), Some("enemy_tank"), Visibility::LineOfSight, 1100.0, 1100.0),
        ]);
        fx.snapshot.units.push(own(UnitId(3), "armmex", UnitRole::Structure, 900.0, 900.0));
        fx.bindings = vec![
            binding(ObjectiveKind::Raid, ENEMY_FACTORY, 5, 9_000, Some(50.0)),
            binding(ObjectiveKind::DefendAsset, FACTORY, 4, 12_000, None),
            binding(ObjectiveKind::Raid, UnitId(999), 6, 9_000, Some(10.0)),
        ];
        fx.closed.insert(UnitId(777));
        fx.intent = Some(intent(120, 150, 1.0, 1.5));
        fx
    }

    #[test]
    fn permutation_equivalence_over_every_input_enumeration() {
        let base = rich_world().report();
        assert!(base.candidates.len() >= 8);
        let contact_perms: [[usize; 5]; 4] =
            [[0, 1, 2, 3, 4], [4, 3, 2, 1, 0], [2, 4, 0, 3, 1], [1, 0, 4, 2, 3]];
        for perm in contact_perms {
            for reverse_units in [false, true] {
                for rotate_bindings in 0..3 {
                    let mut fx = rich_world();
                    let contacts = fx.snapshot.contacts.clone();
                    assert_eq!(contacts.len(), 5);
                    fx.snapshot.contacts = perm.iter().map(|&i| contacts[i].clone()).collect();
                    if reverse_units {
                        fx.snapshot.units.reverse();
                    }
                    fx.bindings.rotate_left(rotate_bindings);
                    assert_eq!(fx.report(), base, "{perm:?} {reverse_units} {rotate_bindings}");
                }
            }
        }
    }

    #[test]
    fn candidate_identity_is_stable_across_polls_fresh_observations_generation_and_kind() {
        let first = Fx::new().report();
        let mut moved = Fx::new();
        moved.snapshot.tick = Tick(90);
        moved.snapshot.contacts[0].position = Point2::new(1530.0, 1490.0);
        moved.snapshot.contacts[0].age_seconds = 1.5;
        moved.snapshot.contacts[0].health_fraction = Some(0.4);
        moved.snapshot.contacts[0].visibility = Visibility::Radar;
        moved.snapshot.contacts[0].position_error = 20.0;
        let second = moved.report();
        let repeat = Fx::new().report();
        assert_eq!(first, repeat);
        let id = |r: &OperationsCandidateReport| find(r, ObjectiveKind::Raid, RAID_E).source.objective;
        assert_eq!(id(&first), id(&second));
        assert_eq!(id(&first), objective_id(ObjectiveKind::Raid, &RAID_E));
        // A reused index with a new generation is a different entity.
        let reused = UnitId(ENEMY_FACTORY.0 + (1 << 32));
        let mut fx = Fx::new();
        fx.snapshot.contacts[0].id = reused;
        let report = fx.report();
        let gen1 = find(&report, ObjectiveKind::Raid, ObjectiveSource::Contact(reused));
        assert_ne!(gen1.source.objective, id(&first));
        assert_eq!(gen1.source.generation(), Some(1));
        assert_eq!(entity_generation(reused), 1);
        assert_eq!(entity_index(reused), 100);
        assert_eq!(find(&first, ObjectiveKind::Raid, RAID_E).source.generation(), Some(0));
        // The same entity as a scouting lead has a different, kind-preserving id.
        let mut fx = Fx::new();
        fx.snapshot.contacts[0].visibility = Visibility::Remembered;
        let report = fx.report();
        let lead = find(&report, ObjectiveKind::Recon, RAID_E);
        assert_ne!(lead.source.objective, id(&first));
        assert_eq!(lead.source.kind, ObjectiveKind::Recon);
        // Golden values pin the identity function across refactors.
        assert_eq!(objective_id(ObjectiveKind::Raid, &RAID_E), ObjectiveId(GOLDEN_RAID));
        assert_eq!(objective_id(ObjectiveKind::DefendAsset, &DEFEND_F), ObjectiveId(GOLDEN_DEFEND));
        assert_eq!(objective_id(ObjectiveKind::Defer, &ObjectiveSource::Defer), ObjectiveId(GOLDEN_DEFER));
        for source in [DEFEND_F, RAID_E, ObjectiveSource::SurveyPrior, ObjectiveSource::Defer] {
            assert_ne!(objective_id(ObjectiveKind::Recon, &source).0, 0);
        }
    }
    const GOLDEN_RAID: u64 = 8626641125045946373;
    const GOLDEN_DEFEND: u64 = 7020475666905705490;
    const GOLDEN_DEFER: u64 = 1913606198887273281;

    /// A hidden world: every enemy, wherever it is and whatever it is.
    #[derive(Clone)]
    struct Hidden {
        enemies: Vec<(UnitId, &'static str, Point2, Option<Sensed>)>,
        enemy_resources: f64,
    }
    #[derive(Clone, Copy)]
    struct Sensed {
        visibility: Visibility,
        identified: bool,
    }

    fn legal_view(hidden: &Hidden) -> ActorSnapshot {
        let mut snapshot = Fx::new().snapshot;
        snapshot.contacts.clear();
        for (id, def, position, sensed) in &hidden.enemies {
            if let Some(s) = sensed {
                snapshot.contacts.push(Contact {
                    id: *id,
                    position: *position,
                    identity: s.identified.then(|| (*def).to_owned()),
                    health_fraction: Some(1.0),
                    visibility: s.visibility,
                    age_seconds: 0.0,
                    position_error: 8.0,
                });
            }
        }
        snapshot
    }

    #[test]
    fn hidden_world_equivalence_outputs_depend_only_on_actor_visible_inputs() {
        let at = Point2::new;
        let los = Some(Sensed { visibility: Visibility::LineOfSight, identified: true });
        let blip = Some(Sensed { visibility: Visibility::Radar, identified: false });
        let world_a = Hidden {
            enemies: vec![
                (ENEMY_FACTORY, "enemy_fac", at(1500.0, 1500.0), los),
                (UnitId(101), "enemy_fac", at(1400.0, 1400.0), blip),
                (UnitId(200), "enemy_tank", at(1000.0, 1100.0), None),
            ],
            enemy_resources: 100.0,
        };
        // Differs only in state no legal sensor discloses: the true type behind
        // the anonymous blip, an unseen armed unit's place and kind, enemy stock.
        let world_b = Hidden {
            enemies: vec![
                (ENEMY_FACTORY, "enemy_fac", at(1500.0, 1500.0), los),
                (UnitId(101), "enemy_tank", at(1400.0, 1400.0), blip),
                (UnitId(200), "enemy_fac", at(3000.0, 3000.0), None),
                (UnitId(201), "enemy_tank", at(1010.0, 1010.0), None),
            ],
            enemy_resources: 99999.0,
        };
        assert_ne!(world_a.enemy_resources, world_b.enemy_resources);
        let view_a = legal_view(&world_a);
        let view_b = legal_view(&world_b);
        assert_eq!(view_a, view_b);
        let run = |snapshot: ActorSnapshot| {
            let mut fx = Fx::new();
            fx.snapshot = snapshot;
            fx.report()
        };
        assert_eq!(run(view_a), run(view_b));
        // Negative control: when the hidden armed unit becomes visible, output changes.
        let mut world_c = world_b.clone();
        world_c.enemies[3].3 = los;
        assert_ne!(run(legal_view(&world_c)), run(legal_view(&world_b)));
    }

    #[test]
    fn pressure_counts_only_current_contacts_and_unknown_identity_stays_unknown() {
        let mut fx = Fx::new();
        fx.snapshot.contacts = vec![contact(
            UnitId(104),
            Some("enemy_tank"),
            Visibility::Remembered,
            1050.0,
            1050.0,
        )];
        let urgency = |fx: &Fx| {
            let r = fx.report();
            let c = r
                .ranking_input
                .candidates
                .iter()
                .find(|c| c.id == objective_id(ObjectiveKind::DefendAsset, &DEFEND_F))
                .unwrap()
                .clone();
            (c.critical_defense_urgency, c.enemy_identity_known, c.known_threat_value)
        };
        assert_eq!(urgency(&fx), (0, true, 0.0));
        fx.snapshot.contacts[0].visibility = Visibility::LineOfSight;
        assert_eq!(urgency(&fx), (1, true, 200.0));
        fx.snapshot.contacts[0].identity = None;
        assert_eq!(urgency(&fx), (1, false, 0.0));
        // Far away is not pressure.
        fx.snapshot.contacts[0].position = Point2::new(3500.0, 3500.0);
        assert_eq!(urgency(&fx).0, 0);
    }

    #[test]
    fn disappeared_bound_targets_become_leads_or_unavailable_omissions() {
        let mut fx = Fx::new();
        fx.snapshot.contacts.clear();
        fx.bindings = vec![
            binding(ObjectiveKind::Raid, ENEMY_FACTORY, 5, 9_000, Some(50.0)),
            binding(ObjectiveKind::DefendAsset, UnitId(9), 6, 9_500, Some(10.0)),
        ];
        let report = fx.report();
        assert!(!report.candidates.iter().any(|c| c.source.kind == ObjectiveKind::Raid));
        let lead = find(&report, ObjectiveKind::Recon, RAID_E);
        assert_eq!(lead.source.evidence, EvidenceClass::Unavailable);
        assert_eq!(lead.source.mission, Some(mission(5)));
        assert_eq!(lead.ranked.deadline, Tick(9_000));
        assert!(report.omissions.contains(&Omission::BoundAssetUnavailable {
            target: UnitId(9),
            mission: mission(6),
            deadline: Tick(9_500),
        }));
        assert!(report.uncertain_inputs.contains(&UncertainInput::ContactEvidenceStale { contact: ENEMY_FACTORY }));
    }

    #[test]
    fn ready_state_unknown_is_never_zero_force_or_complete_capability() {
        let mut fx = Fx::new();
        fx.ready = ReadyForce::default();
        let report = fx.report();
        assert!(report.uncertain_inputs.contains(&UncertainInput::ReadyForceUnknown));
        assert!(report.uncertain_inputs.contains(&UncertainInput::ReadyCapabilitiesUnknown));
        let raid = find(&report, ObjectiveKind::Raid, RAID_E);
        assert!(matches!(&raid.feasibility,
            Feasibility::Shortfall(c) if c.class == ShortfallClass::ReadyStateUnknown && c.deadline == DEADLINE));
        assert_eq!(report.contention, None);
    }

    #[test]
    fn candidate_and_report_bounds_are_explicit_deterministic_and_permutation_stable() {
        let mut fx = Fx::new();
        for i in 0..120_u64 {
            fx.snapshot.contacts.push(contact(
                UnitId(200 + i),
                Some("enemy_mex"),
                Visibility::LineOfSight,
                1200.0 + i as f32,
                1300.0,
            ));
        }
        let report = fx.report();
        assert_eq!(report.ranking_input.candidates.len(), MAX_CANDIDATE_OBJECTIVES);
        let cut = report
            .omissions
            .iter()
            .filter(|o| matches!(o, Omission::CandidateBound { .. }))
            .count()
            + report.omissions_truncated as usize;
        // 2 defend + 121 raid targets offered, no survey lead; 63 kept.
        assert_eq!(cut, 123 - MAX_PROJECTED_CANDIDATES);
        assert_eq!(report.omissions.len(), MAX_REPORTED_OMISSIONS);
        let mut shuffled = fx;
        shuffled.snapshot.contacts.reverse();
        shuffled.snapshot.contacts.rotate_left(17);
        assert_eq!(shuffled.report(), report);
        // Scan bound: surplus contacts are reported, not silently dropped.
        let mut big = Fx::new();
        for i in 0..(MAX_SCANNED_CONTACTS as u64 + 5) {
            big.snapshot.contacts.push(contact(UnitId(1000 + i), None, Visibility::Radar, 1000.0, 1000.0));
        }
        let capped = big.report();
        assert!(capped.omissions.contains(&Omission::ScanBound {
            what: ScanKind::Contacts,
            omitted: 6,
        }));
        // The retained subset is chosen by identity, not by enumeration order.
        big.snapshot.contacts.reverse();
        assert_eq!(big.report(), capped);
    }

    #[test]
    fn invalid_inputs_are_rejected_not_defaulted() {
        let mut fx = Fx::new();
        fx.snapshot.schema_version = 0;
        assert!(fx.try_report().is_err());
        let mut fx = Fx::new();
        fx.bindings = vec![binding(ObjectiveKind::Raid, ENEMY_FACTORY, 1, 18_000, None); 2];
        assert_eq!(fx.try_report().unwrap_err(), CoreError::Duplicate);
        fx.bindings = vec![binding(ObjectiveKind::Recon, ENEMY_FACTORY, 1, 18_000, None)];
        assert_eq!(fx.try_report().unwrap_err(), CoreError::InvalidInput);
        let mut fx = Fx::new();
        fx.config.defend_value = f64::NAN;
        assert!(fx.try_report().is_err());
        let mut fx = Fx::new();
        fx.travel.force_speed = Some(0.0);
        assert!(fx.try_report().is_err());
        let mut fx = Fx::new();
        fx.ready.value = Some(f64::INFINITY);
        assert!(fx.try_report().is_err());
        let mut fx = Fx::new();
        fx.intent = Some(intent(100, 100, 1.0, 1.0));
        fx.intent.as_mut().unwrap().epoch = 0;
        assert!(fx.try_report().is_err());
        let mut fx = Fx::new();
        fx.authority.radius = 0.0;
        assert!(fx.try_report().is_err());
    }
}
