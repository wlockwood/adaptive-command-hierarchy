//! ACH-1044: frozen, versioned parent authorization contract for retaining
//! escorts versus releasing named survivors.
//!
//! Pure data, validation and deterministic evaluation. Nothing here reads a
//! snapshot, issues a command, wires into Operations/runtime or runs natively:
//! `validate_directive` only decides whether a typed parent directive is
//! acceptable, and `AcceptedRescue::effect_at` only names the effect an
//! executor *would* be authorized to carry out. The default policy mode is
//! `Disabled`, so legacy behavior is unchanged. The existing event-only
//! `WithdrawalEscalation` list is carried as assessment context; it never
//! authorizes anything by itself.
//!
//! There is no hidden-data channel: evidence is typed by an observation-legal
//! `EvidenceSource` enum that has no referee/ground-truth variant, and every
//! struct denies unknown fields.
use crate::brains::orderly_withdrawal::WithdrawalEscalation;
use crate::{
    AuthorizationId, ControllerId, CoreError, MissionKey, Point2, Region, ResourceAmount, Tick,
    UnitId,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const RESCUE_SCHEMA_VERSION: u32 = 1;
const MAX_TEXT: usize = 512;
const EPS: f64 = 1e-7;

/// Default is `Disabled`: no directive is accepted and nothing is released.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RescuePolicyMode {
    #[default]
    Disabled,
    ParentAuthorized,
}

// ---------------------------------------------------------------- assessment

/// Closed interval of non-negative finite numbers (resource amounts or, for
/// probabilities, values in [0, 1]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    pub low: f64,
    pub high: f64,
}
impl Interval {
    pub const fn new(low: f64, high: f64) -> Self {
        Self { low, high }
    }
    fn valid(self) -> bool {
        self.low.is_finite() && self.high.is_finite() && self.low >= 0.0 && self.low <= self.high
    }
    fn probability(self) -> bool {
        self.valid() && self.high <= 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Escape {
    KnownFeasible,
    KnownBlocked,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitLossProbability {
    pub unit: UnitId,
    pub probability: Interval,
}

/// Uncalibrated tactical scores are not probabilities: there is deliberately
/// no field that could carry one. Risk stays `Unknown` until a versioned model
/// supplies intervals over the declared horizon.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LossRisk {
    Unknown,
    CalibratedIntervals {
        model_id: String,
        horizon_ticks: u64,
        per_unit: Vec<UnitLossProbability>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BoundBasis {
    ConservativeBound { justification: String },
    CalibratedModel { model_id: String },
}

/// Total replacement loss (metal and energy kept separate) for an option over
/// the declared horizon, as supported bounds, not a point estimate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceLossBounds {
    pub horizon_ticks: u64,
    pub basis: BoundBasis,
    pub metal: Interval,
    pub energy: Interval,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LossValue {
    Unknown,
    Bounds(ResourceLossBounds),
}

/// Observation-legal evidence kinds only. No referee or ground-truth variant
/// exists; native outcomes may evaluate a decision afterward but cannot be cited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSource {
    OwnSnapshot,
    IdentifiedContact,
    RadarContact,
    OwnProfile,
    CatalogCost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegalEvidenceRef {
    pub source: EvidenceSource,
    pub observed_at: Tick,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OptionAssessment {
    pub escape: Escape,
    pub loss_risk: LossRisk,
    pub loss_value: LossValue,
    pub evidence: Vec<LegalEvidenceRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownFact {
    PursuerForce,
    PursuerPosition,
    PathSafety,
    DestinationSupport,
    SupportArrival,
    OwnProfile,
    EscapeBounds,
    LossRisk,
    LossValue,
}

/// Separate-resource replacement price of one own unit (catalog cost, not
/// remaining health).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitValue {
    pub unit: UnitId,
    pub replacement: ResourceAmount,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueAssessment {
    pub schema_version: u32,
    pub mission: MissionKey,
    pub roster_revision: u32,
    pub observed_at: Tick,
    pub evidence_expires: Tick,
    pub protected: Vec<UnitId>,
    pub escorts: Vec<UnitId>,
    pub candidate_survivors: Vec<UnitId>,
    pub unit_values: Vec<UnitValue>,
    pub continue_escort: OptionAssessment,
    pub release_survivors: OptionAssessment,
    pub uncertainty: Vec<UnknownFact>,
    pub escalation: Vec<WithdrawalEscalation>,
}

impl RescueAssessment {
    /// Deterministic FNV-1a digest of the canonical JSON. Directives bind to it.
    pub fn digest(&self) -> u64 {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    fn named(&self) -> BTreeSet<UnitId> {
        self.protected
            .iter()
            .chain(&self.escorts)
            .chain(&self.candidate_survivors)
            .copied()
            .collect()
    }

    /// Structural and freshness validation against the current context.
    pub fn validate(&self, ctx: &RescueContext) -> Result<(), RescueRefusal> {
        use RescueRefusal as R;
        if self.schema_version != RESCUE_SCHEMA_VERSION {
            return Err(R::UnsupportedSchema);
        }
        if self.mission != ctx.mission {
            return Err(R::StaleMission);
        }
        if self.roster_revision != ctx.roster_revision {
            return Err(R::StaleRosterRevision);
        }
        if self.observed_at > ctx.now {
            return Err(R::EvidenceFromFuture);
        }
        if self.evidence_expires <= self.observed_at {
            return Err(invalid("evidence window is empty"));
        }
        if ctx.now >= self.evidence_expires {
            return Err(R::EvidenceStale);
        }
        if self.protected.is_empty() || self.candidate_survivors.is_empty() {
            return Err(invalid("protected and candidate survivors must be named"));
        }
        for list in [&self.protected, &self.escorts, &self.candidate_survivors] {
            if list.iter().any(|u| u.0 == 0) || !unique(list) {
                return Err(invalid("duplicate or zero unit id"));
            }
        }
        let protected: BTreeSet<_> = self.protected.iter().collect();
        if self
            .escorts
            .iter()
            .chain(&self.candidate_survivors)
            .any(|u| protected.contains(u))
        {
            return Err(R::NamedSetsOverlap);
        }
        for unit in self.named() {
            ctx.member(unit)?;
        }
        let named = self.named();
        let mut valued = BTreeSet::new();
        for value in &self.unit_values {
            if !named.contains(&value.unit)
                || !valued.insert(value.unit)
                || !value.replacement.valid()
            {
                return Err(invalid("unit value is unnamed, duplicated or invalid"));
            }
        }
        let total = self
            .unit_values
            .iter()
            .fold(ResourceAmount::default(), |a, v| a.plus(v.replacement));
        let all_valued = valued == named;
        let mut horizons = BTreeSet::new();
        for option in [&self.continue_escort, &self.release_survivors] {
            self.validate_option(option, &named, all_valued, total, &mut horizons)?;
        }
        if horizons.len() > 1 {
            return Err(invalid("options use different horizons"));
        }
        let mut seen = BTreeSet::new();
        if !self.uncertainty.iter().all(|f| seen.insert(*f)) {
            return Err(invalid("duplicate uncertainty fact"));
        }
        let any = |f: &dyn Fn(&OptionAssessment) -> bool| {
            f(&self.continue_escort) || f(&self.release_survivors)
        };
        for (flag, fact) in [
            (
                any(&|o| o.escape == Escape::Unknown),
                UnknownFact::EscapeBounds,
            ),
            (
                any(&|o| o.loss_risk == LossRisk::Unknown),
                UnknownFact::LossRisk,
            ),
            (
                any(&|o| o.loss_value == LossValue::Unknown),
                UnknownFact::LossValue,
            ),
            (!all_valued, UnknownFact::OwnProfile),
        ] {
            if flag != seen.contains(&fact) {
                return Err(invalid(
                    "uncertainty list must declare exactly the unknown option facts",
                ));
            }
        }
        Ok(())
    }

    fn validate_option(
        &self,
        option: &OptionAssessment,
        named: &BTreeSet<UnitId>,
        all_valued: bool,
        total: ResourceAmount,
        horizons: &mut BTreeSet<u64>,
    ) -> Result<(), RescueRefusal> {
        for e in &option.evidence {
            if e.key.is_empty() || e.key.len() > MAX_TEXT || e.observed_at > self.observed_at {
                return Err(invalid("evidence reference is empty or from the future"));
            }
        }
        let claims = option.escape != Escape::Unknown
            || option.loss_risk != LossRisk::Unknown
            || option.loss_value != LossValue::Unknown;
        if claims && option.evidence.is_empty() {
            return Err(invalid("a known claim needs legal evidence"));
        }
        if let LossRisk::CalibratedIntervals {
            model_id,
            horizon_ticks,
            per_unit,
        } = &option.loss_risk
        {
            let mut seen = BTreeSet::new();
            if model_id.is_empty()
                || model_id.len() > MAX_TEXT
                || *horizon_ticks == 0
                || per_unit.is_empty()
                || per_unit.iter().any(|p| {
                    !named.contains(&p.unit) || !seen.insert(p.unit) || !p.probability.probability()
                })
            {
                return Err(invalid("calibrated risk is malformed"));
            }
            horizons.insert(*horizon_ticks);
        }
        if let LossValue::Bounds(b) = &option.loss_value {
            let basis_ok = match &b.basis {
                BoundBasis::ConservativeBound { justification } => {
                    !justification.is_empty() && justification.len() <= MAX_TEXT
                }
                BoundBasis::CalibratedModel { model_id } => {
                    !model_id.is_empty() && model_id.len() <= MAX_TEXT
                }
            };
            if !basis_ok
                || b.horizon_ticks == 0
                || !b.metal.valid()
                || !b.energy.valid()
                || !all_valued
                || b.metal.high > total.metal + EPS
                || b.energy.high > total.energy + EPS
            {
                return Err(invalid(
                    "loss bounds need a basis, a horizon, valued units and must not exceed the named units' replacement value",
                ));
            }
            horizons.insert(b.horizon_ticks);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- directive

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RescueDecision {
    ContinueEscort,
    ReleaseNamedSurvivors,
    ReplanGroup,
}

/// There is no default energy-to-metal conversion: absent weights, resources
/// are compared separately.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Valuation {
    SeparateResources,
    ParentWeights {
        metal_weight: f64,
        energy_weight: f64,
        units: String,
        provenance: String,
        valid_from: Tick,
        valid_until: Tick,
    },
}

/// Explicit order for protected assets that remain after a partial release.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidualOrder {
    pub allowed_region: Region,
    pub destination: Point2,
}

/// Preauthorized action at `latest_review_tick` while facts stay unknown. It
/// must carry its own geometry/consent: it can never be another wait.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UnknownFallback {
    ReplanGroup {
        allowed_region: Region,
        destination: Point2,
    },
    ReleaseNamedWithExplicitUnknownRiskConsent {
        released_survivors: Vec<UnitId>,
        abandoned_protected: Vec<UnitId>,
        allowed_region: Region,
        destination: Point2,
        residual: Option<ResidualOrder>,
        /// Must cover every fact in the assessment's uncertainty list.
        accepted_unknown: Vec<UnknownFact>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueDirective {
    pub schema_version: u32,
    pub authorization_id: AuthorizationId,
    pub parent: ControllerId,
    pub mission: MissionKey,
    pub roster_revision: u32,
    pub directive_revision: u32,
    pub issued: Tick,
    pub expires: Tick,
    pub assessment_digest: u64,
    pub protected: Vec<UnitId>,
    pub released_survivors: Vec<UnitId>,
    pub decision: RescueDecision,
    pub allowed_region: Region,
    pub authorized_destination: Point2,
    pub residual: Option<ResidualOrder>,
    pub latest_review_tick: Tick,
    pub loss_budget: ResourceAmount,
    pub valuation: Valuation,
    pub unknown_fallback: Option<UnknownFallback>,
    pub abandoned_protected: Vec<UnitId>,
    pub reason: String,
}

// ------------------------------------------------------------------ context

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedMember {
    pub unit: UnitId,
    pub alive: bool,
    /// Able to move now. A disabled protected unit may be named; a disabled
    /// unit cannot be a released survivor.
    pub mobile: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeaseView {
    pub unit: UnitId,
    pub holder: ControllerId,
    pub mission: MissionKey,
    pub expires: Tick,
}

/// Current authority facts supplied by the caller (legal own state only).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RescueContext {
    pub now: Tick,
    /// Controller that currently owns the mission and the unit leases.
    pub parent: ControllerId,
    pub mission: MissionKey,
    pub roster_revision: u32,
    /// Highest directive revision already accepted for this mission (0 = none).
    pub last_directive_revision: u32,
    pub consumed_authorizations: Vec<AuthorizationId>,
    pub members: Vec<ObservedMember>,
    pub leases: Vec<LeaseView>,
}
impl RescueContext {
    fn member(&self, unit: UnitId) -> Result<&ObservedMember, RescueRefusal> {
        let m = self
            .members
            .iter()
            .find(|m| m.unit == unit)
            .ok_or(RescueRefusal::UnknownUnit(unit))?;
        if m.alive {
            Ok(m)
        } else {
            Err(RescueRefusal::DeadUnit(unit))
        }
    }

    /// Units must be observed, alive (and mobile if `mobile`), and hold an
    /// active lease for this parent and mission through `through`.
    fn check_units(
        &self,
        units: &[UnitId],
        mobile: bool,
        through: Tick,
    ) -> Result<(), RescueRefusal> {
        for &unit in units {
            if mobile && !self.member(unit)?.mobile {
                return Err(RescueRefusal::UnavailableSurvivor(unit));
            }
            self.member(unit)?;
            let lease = self
                .leases
                .iter()
                .find(|l| l.unit == unit)
                .ok_or(RescueRefusal::MissingLease(unit))?;
            if lease.holder != self.parent || lease.mission != self.mission {
                return Err(RescueRefusal::LeaseWrongHolder(unit));
            }
            if lease.expires <= self.now {
                return Err(RescueRefusal::LeaseNotActive(unit));
            }
            if lease.expires < through {
                return Err(RescueRefusal::LeaseShorterThanDirective(unit));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- refusals

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RescueRefusal {
    PolicyDisabled,
    UnsupportedSchema,
    WrongParent,
    StaleMission,
    StaleRosterRevision,
    StaleDirectiveRevision,
    ReplayedAuthorization,
    DirectiveNotYetValid,
    DirectiveExpired,
    InvalidWindow,
    EvidenceStale,
    EvidenceFromFuture,
    DigestMismatch,
    EmptyReason,
    NamedSetsOverlap,
    ProtectedMismatch,
    UnknownUnit(UnitId),
    DeadUnit(UnitId),
    UnavailableSurvivor(UnitId),
    MissingLease(UnitId),
    LeaseWrongHolder(UnitId),
    LeaseNotActive(UnitId),
    LeaseShorterThanDirective(UnitId),
    InvalidAssessment(String),
    InvalidGeometry,
    InvalidValuation,
    IncompleteRelease,
    ResidualOrderMissing,
    ResidualOrderUnexpected,
    /// The decision conflicts with the option comparison.
    DecisionNotSupported(OptionVerdict),
    UnknownRiskNeedsFallback,
    FallbackInvalid,
    FallbackDoesNotCoverUncertainty,
    ReviewTickInvalid,
    BudgetBelowBounds,
}
impl RescueRefusal {
    pub fn core_error(&self) -> CoreError {
        use RescueRefusal as R;
        match self {
            R::UnsupportedSchema => CoreError::UnsupportedSchema,
            R::WrongParent | R::LeaseWrongHolder(_) => CoreError::NotOwner,
            R::StaleMission | R::StaleRosterRevision | R::StaleDirectiveRevision => {
                CoreError::StaleRevision
            }
            R::ReplayedAuthorization => CoreError::Duplicate,
            R::DirectiveExpired
            | R::EvidenceStale
            | R::LeaseNotActive(_)
            | R::LeaseShorterThanDirective(_) => CoreError::Expired,
            R::UnknownUnit(_) | R::DeadUnit(_) => CoreError::UnknownIdentity,
            R::MissingLease(_) | R::PolicyDisabled => CoreError::AuthorityViolation,
            R::UnavailableSurvivor(_) => CoreError::MissingPrerequisite,
            R::BudgetBelowBounds => CoreError::BudgetUnavailable,
            R::DecisionNotSupported(_)
            | R::UnknownRiskNeedsFallback
            | R::FallbackDoesNotCoverUncertainty => CoreError::UnsupportedConstraint,
            _ => CoreError::InvalidInput,
        }
    }
}
impl std::fmt::Display for RescueRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for RescueRefusal {}

fn invalid(why: &str) -> RescueRefusal {
    RescueRefusal::InvalidAssessment(why.to_string())
}
fn unique(units: &[UnitId]) -> bool {
    units.iter().collect::<BTreeSet<_>>().len() == units.len()
}
fn geometry_ok(region: Region, destination: Point2) -> bool {
    region.valid() && region.radius > 0.0 && destination.finite() && region.contains(destination)
}

// -------------------------------------------------------- option comparison

/// Result of comparing the two options over the one declared horizon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OptionVerdict {
    /// Only retaining the escort is known to be able to escape.
    RetainOnlyFeasible,
    /// Only releasing named survivors is known to be able to escape.
    ReleaseOnlyFeasible,
    NoFeasibleOption,
    /// Escape or loss bounds are unknown for at least one option.
    UnknownBasis,
    /// Retain's supported bounds are no worse in both resources and better in one.
    RetainDominates,
    ReleaseDominates,
    /// Resources trade off or intervals overlap: the parent must choose
    /// deliberately (or supply a valuation that decides).
    ParentChoiceRequired,
}

fn weighted(bounds: &ResourceLossBounds, wm: f64, we: f64) -> Interval {
    Interval::new(
        bounds.metal.low * wm + bounds.energy.low * we,
        bounds.metal.high * wm + bounds.energy.high * we,
    )
}

/// `a` robustly dominates `b`: no worse in every compared dimension (upper
/// bound of `a` within lower bound of `b`) and strictly better in at least one.
fn dominates(a: &[Interval], b: &[Interval]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.high <= y.low + EPS)
        && a.iter().zip(b).any(|(x, y)| x.high + EPS < y.low)
}

/// Pure comparison of an already-validated assessment. Escape feasibility is a
/// mission constraint that precedes resource comparison; resources are compared
/// as bounds, never as point estimates, and never converted without weights.
pub fn compare_options(a: &RescueAssessment, valuation: &Valuation) -> OptionVerdict {
    let (c, r) = (&a.continue_escort, &a.release_survivors);
    match (c.escape, r.escape) {
        (Escape::KnownBlocked, Escape::KnownBlocked) => return OptionVerdict::NoFeasibleOption,
        (Escape::KnownBlocked, Escape::KnownFeasible) => return OptionVerdict::ReleaseOnlyFeasible,
        (Escape::KnownFeasible, Escape::KnownBlocked) => return OptionVerdict::RetainOnlyFeasible,
        (Escape::KnownFeasible, Escape::KnownFeasible) => {}
        _ => return OptionVerdict::UnknownBasis,
    }
    let (LossValue::Bounds(cb), LossValue::Bounds(rb)) = (&c.loss_value, &r.loss_value) else {
        return OptionVerdict::UnknownBasis;
    };
    let (cs, rs) = match valuation {
        Valuation::SeparateResources => (vec![cb.metal, cb.energy], vec![rb.metal, rb.energy]),
        Valuation::ParentWeights {
            metal_weight,
            energy_weight,
            ..
        } => (
            vec![weighted(cb, *metal_weight, *energy_weight)],
            vec![weighted(rb, *metal_weight, *energy_weight)],
        ),
    };
    if dominates(&cs, &rs) {
        OptionVerdict::RetainDominates
    } else if dominates(&rs, &cs) {
        OptionVerdict::ReleaseDominates
    } else {
        OptionVerdict::ParentChoiceRequired
    }
}

// ------------------------------------------------------- directive acceptance

/// Typed plan for releasing named survivors. This is data, not a command: an
/// integration must revalidate it, acknowledge a new mission revision and
/// update roster/leases before any executor acts on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleasePlan {
    pub mission: MissionKey,
    pub roster_revision: u32,
    pub directive_revision: u32,
    pub authorization_id: AuthorizationId,
    pub from_unknown_risk_fallback: bool,
    pub released_survivors: Vec<UnitId>,
    pub abandoned_protected: Vec<UnitId>,
    pub allowed_region: Region,
    pub destination: Point2,
    pub residual: Option<ResidualOrder>,
    pub expires: Tick,
}
impl ReleasePlan {
    /// Fallback and delayed releases must be rechecked against the then-current
    /// roster, leases and revisions before execution.
    pub fn revalidate(&self, ctx: &RescueContext) -> Result<(), RescueRefusal> {
        if self.mission != ctx.mission {
            return Err(RescueRefusal::StaleMission);
        }
        if self.roster_revision != ctx.roster_revision {
            return Err(RescueRefusal::StaleRosterRevision);
        }
        if ctx.now >= self.expires {
            return Err(RescueRefusal::DirectiveExpired);
        }
        ctx.check_units(&self.released_survivors, true, self.expires)?;
        ctx.check_units(&self.abandoned_protected, false, self.expires)
    }
}

/// What an executor would be authorized to do at a tick. `Preserve` states
/// never abandon anyone and leave current legal orders alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RescueEffect {
    ContinueBounded {
        until: Tick,
        allowed_region: Region,
        destination: Point2,
    },
    Replan {
        allowed_region: Region,
        destination: Point2,
    },
    Release(ReleasePlan),
    /// Review deadline passed with no preauthorized fallback (only possible
    /// when no fact was unknown): preserve current orders, no abandonment.
    ReviewDue,
    /// Expired directives cannot start or extend a release.
    Expired,
    /// No acceptable directive: preserve current legal orders; report that the
    /// parent authority is unresolved. Never abandon.
    UnresolvedParentAuthority,
}

pub fn effect_without_directive() -> RescueEffect {
    RescueEffect::UnresolvedParentAuthority
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AcceptedRescue {
    directive: RescueDirective,
    verdict: OptionVerdict,
}
impl AcceptedRescue {
    pub fn directive(&self) -> &RescueDirective {
        &self.directive
    }
    pub fn verdict(&self) -> OptionVerdict {
        self.verdict
    }

    pub fn effect_at(&self, now: Tick) -> RescueEffect {
        let d = &self.directive;
        if now < d.issued {
            return RescueEffect::UnresolvedParentAuthority;
        }
        if now >= d.expires {
            return RescueEffect::Expired;
        }
        let release = |from_fallback, released, abandoned, region, destination, residual| {
            RescueEffect::Release(ReleasePlan {
                mission: d.mission,
                roster_revision: d.roster_revision,
                directive_revision: d.directive_revision,
                authorization_id: d.authorization_id,
                from_unknown_risk_fallback: from_fallback,
                released_survivors: released,
                abandoned_protected: abandoned,
                allowed_region: region,
                destination,
                residual,
                expires: d.expires,
            })
        };
        match d.decision {
            RescueDecision::ReleaseNamedSurvivors => release(
                false,
                d.released_survivors.clone(),
                d.abandoned_protected.clone(),
                d.allowed_region,
                d.authorized_destination,
                d.residual,
            ),
            RescueDecision::ReplanGroup => RescueEffect::Replan {
                allowed_region: d.allowed_region,
                destination: d.authorized_destination,
            },
            RescueDecision::ContinueEscort if now < d.latest_review_tick => {
                RescueEffect::ContinueBounded {
                    until: d.latest_review_tick,
                    allowed_region: d.allowed_region,
                    destination: d.authorized_destination,
                }
            }
            RescueDecision::ContinueEscort => match &d.unknown_fallback {
                Some(UnknownFallback::ReplanGroup {
                    allowed_region,
                    destination,
                }) => RescueEffect::Replan {
                    allowed_region: *allowed_region,
                    destination: *destination,
                },
                Some(UnknownFallback::ReleaseNamedWithExplicitUnknownRiskConsent {
                    released_survivors,
                    abandoned_protected,
                    allowed_region,
                    destination,
                    residual,
                    ..
                }) => release(
                    true,
                    released_survivors.clone(),
                    abandoned_protected.clone(),
                    *allowed_region,
                    *destination,
                    *residual,
                ),
                None => RescueEffect::ReviewDue,
            },
        }
    }
}

/// Everything about a release shape that does not depend on which path (direct
/// or fallback) names it.
#[allow(clippy::too_many_arguments)]
fn check_release_shape(
    ctx: &RescueContext,
    assessment: &RescueAssessment,
    protected: &[UnitId],
    released: &[UnitId],
    abandoned: &[UnitId],
    region: Region,
    destination: Point2,
    residual: Option<ResidualOrder>,
    expires: Tick,
) -> Result<(), RescueRefusal> {
    use RescueRefusal as R;
    if released.is_empty() || abandoned.is_empty() {
        return Err(R::IncompleteRelease);
    }
    if !unique(released) || !unique(abandoned) {
        return Err(R::NamedSetsOverlap);
    }
    let prot: BTreeSet<_> = protected.iter().collect();
    if released.iter().any(|u| prot.contains(u)) {
        return Err(R::NamedSetsOverlap);
    }
    if abandoned.iter().any(|u| !prot.contains(u)) {
        return Err(R::ProtectedMismatch);
    }
    let candidates: BTreeSet<_> = assessment.candidate_survivors.iter().collect();
    if released.iter().any(|u| !candidates.contains(u)) {
        return Err(R::UnknownUnit(
            *released.iter().find(|u| !candidates.contains(u)).unwrap(),
        ));
    }
    if !geometry_ok(region, destination) {
        return Err(R::InvalidGeometry);
    }
    let remaining = protected.iter().any(|u| !abandoned.contains(u));
    match (remaining, residual) {
        (true, None) => return Err(R::ResidualOrderMissing),
        (false, Some(_)) => return Err(R::ResidualOrderUnexpected),
        (true, Some(o)) if !geometry_ok(o.allowed_region, o.destination) => {
            return Err(R::InvalidGeometry);
        }
        _ => {}
    }
    ctx.check_units(released, true, expires)?;
    ctx.check_units(abandoned, false, expires)
}

/// Decide whether a parent directive is acceptable. No state changes: the
/// caller records the authorization id and revision only when integrating.
pub fn validate_directive(
    mode: RescuePolicyMode,
    ctx: &RescueContext,
    assessment: &RescueAssessment,
    d: &RescueDirective,
) -> Result<AcceptedRescue, RescueRefusal> {
    use RescueRefusal as R;
    if mode == RescuePolicyMode::Disabled {
        return Err(R::PolicyDisabled);
    }
    if d.schema_version != RESCUE_SCHEMA_VERSION {
        return Err(R::UnsupportedSchema);
    }
    if d.parent != ctx.parent {
        return Err(R::WrongParent);
    }
    if d.mission != ctx.mission {
        return Err(R::StaleMission);
    }
    if d.roster_revision != ctx.roster_revision {
        return Err(R::StaleRosterRevision);
    }
    if ctx.consumed_authorizations.contains(&d.authorization_id) {
        return Err(R::ReplayedAuthorization);
    }
    if d.directive_revision == 0 || d.directive_revision <= ctx.last_directive_revision {
        return Err(R::StaleDirectiveRevision);
    }
    if d.expires <= d.issued {
        return Err(R::InvalidWindow);
    }
    if d.issued > ctx.now {
        return Err(R::DirectiveNotYetValid);
    }
    if ctx.now >= d.expires {
        return Err(R::DirectiveExpired);
    }
    assessment.validate(ctx)?;
    if d.assessment_digest != assessment.digest() {
        return Err(R::DigestMismatch);
    }
    if d.reason.trim().is_empty() || d.reason.len() > MAX_TEXT {
        return Err(R::EmptyReason);
    }
    // Named sets: exact protected set, observed, alive, leased.
    if !unique(&d.protected)
        || d.protected.iter().collect::<BTreeSet<_>>()
            != assessment.protected.iter().collect::<BTreeSet<_>>()
    {
        return Err(R::ProtectedMismatch);
    }
    ctx.check_units(&d.protected, false, d.expires)?;
    if !geometry_ok(d.allowed_region, d.authorized_destination) {
        return Err(R::InvalidGeometry);
    }
    if !d.loss_budget.valid() {
        return Err(R::BudgetBelowBounds);
    }
    match &d.valuation {
        Valuation::SeparateResources => {}
        Valuation::ParentWeights {
            metal_weight,
            energy_weight,
            units,
            provenance,
            valid_from,
            valid_until,
        } => {
            let ok = metal_weight.is_finite()
                && energy_weight.is_finite()
                && *metal_weight >= 0.0
                && *energy_weight >= 0.0
                && (*metal_weight > 0.0 || *energy_weight > 0.0)
                && !units.is_empty()
                && !provenance.is_empty()
                && units.len() <= MAX_TEXT
                && provenance.len() <= MAX_TEXT
                && *valid_from <= d.issued
                && *valid_until >= d.expires;
            if !ok {
                return Err(R::InvalidValuation);
            }
        }
    }
    if d.latest_review_tick <= ctx.now || d.latest_review_tick > d.expires {
        return Err(R::ReviewTickInvalid);
    }

    // Decision shape.
    match d.decision {
        RescueDecision::ReleaseNamedSurvivors => check_release_shape(
            ctx,
            assessment,
            &d.protected,
            &d.released_survivors,
            &d.abandoned_protected,
            d.allowed_region,
            d.authorized_destination,
            d.residual,
            d.expires,
        )?,
        RescueDecision::ContinueEscort | RescueDecision::ReplanGroup => {
            if !d.released_survivors.is_empty() || !d.abandoned_protected.is_empty() {
                return Err(R::IncompleteRelease);
            }
            if d.residual.is_some() {
                return Err(R::ResidualOrderUnexpected);
            }
        }
    }

    // Option comparison constrains the decision.
    let verdict = compare_options(assessment, &d.valuation);
    use OptionVerdict as V;
    let supported = match (verdict, d.decision) {
        (_, RescueDecision::ReplanGroup) => true,
        (V::NoFeasibleOption, _) => false,
        (V::RetainOnlyFeasible | V::RetainDominates, RescueDecision::ReleaseNamedSurvivors) => {
            false
        }
        (V::ReleaseOnlyFeasible | V::ReleaseDominates, RescueDecision::ContinueEscort) => false,
        _ => true,
    };
    if !supported {
        return Err(R::DecisionNotSupported(verdict));
    }
    // The chosen option's supported loss upper bound must fit the budget.
    let chosen = match d.decision {
        RescueDecision::ContinueEscort => Some(&assessment.continue_escort),
        RescueDecision::ReleaseNamedSurvivors => Some(&assessment.release_survivors),
        RescueDecision::ReplanGroup => None,
    };
    if let Some(LossValue::Bounds(b)) = chosen.map(|o| &o.loss_value)
        && !d
            .loss_budget
            .covers(ResourceAmount::new(b.metal.high, b.energy.high))
    {
        return Err(R::BudgetBelowBounds);
    }

    // Unknown facts demand a preauthorized, self-contained fallback (and, for a
    // direct release, explicit consent naming exactly this release).
    let unknown = !assessment.uncertainty.is_empty();
    if unknown && d.unknown_fallback.is_none() {
        return Err(R::UnknownRiskNeedsFallback);
    }
    if let Some(fallback) = &d.unknown_fallback {
        match fallback {
            UnknownFallback::ReplanGroup {
                allowed_region,
                destination,
            } => {
                if !geometry_ok(*allowed_region, *destination) {
                    return Err(R::FallbackInvalid);
                }
                if unknown && d.decision == RescueDecision::ReleaseNamedSurvivors {
                    return Err(R::UnknownRiskNeedsFallback);
                }
            }
            UnknownFallback::ReleaseNamedWithExplicitUnknownRiskConsent {
                released_survivors,
                abandoned_protected,
                allowed_region,
                destination,
                residual,
                accepted_unknown,
            } => {
                check_release_shape(
                    ctx,
                    assessment,
                    &d.protected,
                    released_survivors,
                    abandoned_protected,
                    *allowed_region,
                    *destination,
                    *residual,
                    d.expires,
                )
                .map_err(|_| R::FallbackInvalid)?;
                let accepted: BTreeSet<_> = accepted_unknown.iter().collect();
                if assessment.uncertainty.iter().any(|f| !accepted.contains(f)) {
                    return Err(R::FallbackDoesNotCoverUncertainty);
                }
                if unknown && d.decision == RescueDecision::ReleaseNamedSurvivors {
                    let same = |a: &[UnitId], b: &[UnitId]| {
                        a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>()
                    };
                    if !same(released_survivors, &d.released_survivors)
                        || !same(abandoned_protected, &d.abandoned_protected)
                    {
                        return Err(R::FallbackInvalid);
                    }
                }
            }
        }
    }
    Ok(AcceptedRescue {
        directive: d.clone(),
        verdict,
    })
}
