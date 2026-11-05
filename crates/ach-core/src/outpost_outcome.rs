//! Pure evidence contract for one outpost attempt (ACH-1091): one builder, one
//! accepted construction job/project, one exact completed extractor and its first
//! attributable income, followed by exact-asset defense.
//!
//! This is validation and accounting only. It issues no order, reads no simulator
//! and defines no reward: an accepted order is not a project, a project is not a
//! completed extractor, and a completed extractor is not income. Metal and energy
//! are never combined, and unknown outcomes can claim neither a refund nor a result.
use crate::{JobId, ResourceAmount, Tick, UnitId};
use serde::{Deserialize, Serialize};

pub const OUTPOST_OUTCOME_VERSION: u32 = 1;

/// Tolerance shared with `ResourceAmount::covers`.
const EPSILON: f64 = 1e-7;

/// Native project identity, distinct from the controller's `JobId`.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct NativeProjectId(pub u64);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutpostEvidence {
    pub version: u32,
    pub case_id: String,
    /// Original deadline; no evidence may be later.
    pub horizon: Tick,
    /// The episode's one builder.
    pub builder: UnitId,
    /// `None` is the matched no-build baseline.
    pub build: Option<BuildEvidence>,
    pub losses: LossReport,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildEvidence {
    pub job: JobId,
    pub builder: UnitId,
    pub definition: String,
    /// Tick the engine accepted the Build order. Acceptance alone is not progress.
    pub accepted: Tick,
    pub reserved: ResourceAmount,
    /// Cumulative spend, ordered by tick, monotone in each resource.
    pub spend: Vec<SpendSample>,
    /// Authorization given back; only valid after observed project removal.
    pub released: Option<ResourceAmount>,
    pub project: Option<ProjectEvidence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpendSample {
    pub tick: Tick,
    pub cumulative: ResourceAmount,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectEvidence {
    pub project: NativeProjectId,
    pub job: JobId,
    pub builder: UnitId,
    pub placed: Tick,
    pub frame: Option<UnitId>,
    pub status: ProjectStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProjectStatus {
    /// Known to be still under construction at the horizon.
    Open,
    /// Cancelled; a release is valid only when the removal was observed.
    Canceled { tick: Tick, removal_confirmed: bool },
    /// The builder was lost and the frame was left behind.
    Orphaned { tick: Tick },
    /// No trusted evidence either way.
    Unknown,
    Completed {
        tick: Tick,
        extractor: ExtractorEvidence,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractorEvidence {
    pub asset: UnitId,
    pub project: NativeProjectId,
    pub definition: String,
    /// Tick the extractor was trusted active and powered, if ever.
    pub activated: Option<Tick>,
    pub income: Vec<IncomeSample>,
    pub defense: Option<DefenseEvidence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IncomeAttribution {
    PerExtractor,
    /// Team totals cannot show that this extractor produced anything.
    TeamTotal,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IncomeSample {
    pub tick: Tick,
    pub extractor: UnitId,
    pub attribution: IncomeAttribution,
    pub metal: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefenseEvidence {
    /// The exact asset the Defend contract names.
    pub protected: UnitId,
    pub started: Tick,
    /// The asset alive at the horizon; must be `protected` itself.
    pub survivor: Option<UnitId>,
    pub lost: Option<Tick>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LossReport {
    pub constructor: ResourceAmount,
    pub support: ResourceAmount,
    pub static_assets: ResourceAmount,
    pub constructor_lost: Option<Tick>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutpostOutcome {
    NoBuildBaseline,
    /// Accepted but not placed, or placed and still open at the horizon.
    Incomplete,
    Canceled,
    Orphaned,
    Unknown,
    /// Completed, but no positive income was attributed to this extractor.
    CompletedUnproductive,
    ProductiveSurvivalUnknown,
    ProductiveSurviving,
    ProductiveLost,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutpostReport {
    pub version: u32,
    pub outcome: OutpostOutcome,
    pub spent: ResourceAmount,
    pub released: ResourceAmount,
    pub attributed_metal: f64,
    pub completed: Option<Tick>,
    pub first_income: Option<Tick>,
    pub asset_lost: Option<Tick>,
    pub losses: LossReport,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum OutpostError {
    UnsupportedVersion,
    EmptyCaseId,
    InvalidNumber(&'static str),
    BuilderMismatch,
    JobMismatch,
    ProjectMismatch,
    DefinitionMismatch,
    AssetMismatch,
    SubstitutedAsset,
    ContradictoryDefense,
    ForeignIncome,
    TeamTotalIncome,
    SpendWithoutProject,
    NonMonotoneSpend,
    SpendExceedsReservation,
    TickOrder(&'static str),
    IncomeBeforeCompletion,
    IncomeBeforeActivation,
    IncomeAfterLoss,
    ConstructorLostBeforeCompletion,
    OrphanWithoutBuilderLoss,
    UnconfirmedRefund,
    RefundExceedsUnspent,
}

impl std::fmt::Display for OutpostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for OutpostError {}

impl OutpostEvidence {
    /// Checks every internal consistency rule; see `evaluate` for the accounting.
    pub fn validate(&self) -> Result<(), OutpostError> {
        if self.version != OUTPOST_OUTCOME_VERSION {
            return Err(OutpostError::UnsupportedVersion);
        }
        if self.case_id.is_empty() {
            return Err(OutpostError::EmptyCaseId);
        }
        self.validate_numbers()?;
        self.validate_identity()?;
        self.validate_spend()?;
        self.validate_time()?;
        self.validate_release()
    }

    fn validate_numbers(&self) -> Result<(), OutpostError> {
        let amounts = [
            (self.losses.constructor, "losses"),
            (self.losses.support, "losses"),
            (self.losses.static_assets, "losses"),
        ];
        for (amount, field) in amounts {
            if !amount.valid() {
                return Err(OutpostError::InvalidNumber(field));
            }
        }
        let Some(build) = &self.build else {
            return Ok(());
        };
        if !build.reserved.valid() {
            return Err(OutpostError::InvalidNumber("reserved"));
        }
        if build.spend.iter().any(|sample| !sample.cumulative.valid()) {
            return Err(OutpostError::InvalidNumber("spend"));
        }
        if build.released.is_some_and(|released| !released.valid()) {
            return Err(OutpostError::InvalidNumber("released"));
        }
        if let Some(extractor) = build.extractor()
            && extractor
                .income
                .iter()
                .any(|sample| !sample.metal.is_finite() || sample.metal < 0.0)
        {
            return Err(OutpostError::InvalidNumber("income"));
        }
        Ok(())
    }

    fn validate_identity(&self) -> Result<(), OutpostError> {
        let Some(build) = &self.build else {
            return Ok(());
        };
        if build.builder != self.builder {
            return Err(OutpostError::BuilderMismatch);
        }
        let Some(project) = &build.project else {
            return Ok(());
        };
        if project.builder != build.builder {
            return Err(OutpostError::BuilderMismatch);
        }
        if project.job != build.job {
            return Err(OutpostError::JobMismatch);
        }
        let ProjectStatus::Completed { extractor, .. } = &project.status else {
            return Ok(());
        };
        if extractor.project != project.project {
            return Err(OutpostError::ProjectMismatch);
        }
        if extractor.definition != build.definition {
            return Err(OutpostError::DefinitionMismatch);
        }
        for sample in &extractor.income {
            if sample.attribution == IncomeAttribution::TeamTotal {
                return Err(OutpostError::TeamTotalIncome);
            }
            if sample.extractor != extractor.asset {
                return Err(OutpostError::ForeignIncome);
            }
        }
        if let Some(defense) = &extractor.defense {
            if defense.protected != extractor.asset {
                return Err(OutpostError::AssetMismatch);
            }
            if defense
                .survivor
                .is_some_and(|survivor| survivor != defense.protected)
            {
                return Err(OutpostError::SubstitutedAsset);
            }
            if defense.survivor.is_some() && defense.lost.is_some() {
                return Err(OutpostError::ContradictoryDefense);
            }
        }
        Ok(())
    }

    fn validate_spend(&self) -> Result<(), OutpostError> {
        let Some(build) = &self.build else {
            return Ok(());
        };
        if build.project.is_none() && !build.spend.is_empty() {
            return Err(OutpostError::SpendWithoutProject);
        }
        for pair in build.spend.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if b.tick < a.tick
                || b.cumulative.metal + EPSILON < a.cumulative.metal
                || b.cumulative.energy + EPSILON < a.cumulative.energy
            {
                return Err(OutpostError::NonMonotoneSpend);
            }
        }
        if let Some(last) = build.spend.last()
            && !build.reserved.covers(last.cumulative)
        {
            return Err(OutpostError::SpendExceedsReservation);
        }
        Ok(())
    }

    fn validate_time(&self) -> Result<(), OutpostError> {
        if self.ticks().any(|tick| tick > self.horizon) {
            return Err(OutpostError::TickOrder("evidence after the horizon"));
        }
        let Some(build) = &self.build else {
            return Ok(());
        };
        if let Some(project) = &build.project {
            if project.placed < build.accepted {
                return Err(OutpostError::TickOrder(
                    "project placed before the order was accepted",
                ));
            }
            let resolved = match &project.status {
                ProjectStatus::Canceled { tick, .. }
                | ProjectStatus::Orphaned { tick }
                | ProjectStatus::Completed { tick, .. } => Some(*tick),
                ProjectStatus::Open | ProjectStatus::Unknown => None,
            };
            if resolved.is_some_and(|tick| tick < project.placed) {
                return Err(OutpostError::TickOrder(
                    "project resolved before it was placed",
                ));
            }
            if build
                .spend
                .iter()
                .any(|sample| sample.tick < project.placed)
            {
                return Err(OutpostError::TickOrder(
                    "spend before the project was placed",
                ));
            }
            // A cancel charges its sunk cost at the resolution tick; nothing
            // can be spent on a project after it has been resolved.
            if resolved.is_some_and(|tick| build.spend.iter().any(|sample| sample.tick > tick)) {
                return Err(OutpostError::TickOrder(
                    "spend after the project was resolved",
                ));
            }
            match &project.status {
                ProjectStatus::Completed { tick, extractor } => {
                    self.validate_extractor_time(*tick, extractor)?;
                }
                ProjectStatus::Orphaned { tick }
                    if self.losses.constructor_lost.is_none_or(|lost| lost > *tick) =>
                {
                    return Err(OutpostError::OrphanWithoutBuilderLoss);
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn validate_extractor_time(
        &self,
        completed: Tick,
        extractor: &ExtractorEvidence,
    ) -> Result<(), OutpostError> {
        if self
            .losses
            .constructor_lost
            .is_some_and(|lost| lost < completed)
        {
            return Err(OutpostError::ConstructorLostBeforeCompletion);
        }
        if extractor.activated.is_some_and(|tick| tick < completed) {
            return Err(OutpostError::TickOrder("activation before completion"));
        }
        let lost = extractor.defense.and_then(|defense| defense.lost);
        if let Some(defense) = &extractor.defense {
            if defense.started < completed {
                return Err(OutpostError::TickOrder("defense started before completion"));
            }
            if defense.lost.is_some_and(|tick| tick < defense.started) {
                return Err(OutpostError::TickOrder("defense lost before it started"));
            }
        }
        if extractor
            .income
            .windows(2)
            .any(|pair| pair[1].tick < pair[0].tick)
        {
            return Err(OutpostError::TickOrder("income samples out of order"));
        }
        for sample in &extractor.income {
            if sample.tick < completed {
                return Err(OutpostError::IncomeBeforeCompletion);
            }
            match extractor.activated {
                Some(activated) if sample.tick >= activated => {}
                _ => return Err(OutpostError::IncomeBeforeActivation),
            }
            if lost.is_some_and(|lost| sample.tick > lost) {
                return Err(OutpostError::IncomeAfterLoss);
            }
        }
        Ok(())
    }

    fn validate_release(&self) -> Result<(), OutpostError> {
        let Some(build) = &self.build else {
            return Ok(());
        };
        let Some(released) = build.released else {
            return Ok(());
        };
        let confirmed = matches!(
            build.project.as_ref().map(|project| &project.status),
            Some(ProjectStatus::Canceled {
                removal_confirmed: true,
                ..
            })
        );
        if !confirmed {
            return Err(OutpostError::UnconfirmedRefund);
        }
        let unspent = build.reserved.minus(build.spent());
        if !unspent.covers(released) {
            return Err(OutpostError::RefundExceedsUnspent);
        }
        Ok(())
    }

    /// Every tick the evidence carries, for the horizon check.
    fn ticks(&self) -> impl Iterator<Item = Tick> + '_ {
        let mut ticks = Vec::new();
        ticks.extend(self.losses.constructor_lost);
        if let Some(build) = &self.build {
            ticks.push(build.accepted);
            ticks.extend(build.spend.iter().map(|sample| sample.tick));
            if let Some(project) = &build.project {
                ticks.push(project.placed);
                match &project.status {
                    ProjectStatus::Canceled { tick, .. } | ProjectStatus::Orphaned { tick } => {
                        ticks.push(*tick)
                    }
                    ProjectStatus::Completed { tick, extractor } => {
                        ticks.push(*tick);
                        ticks.extend(extractor.activated);
                        ticks.extend(extractor.income.iter().map(|sample| sample.tick));
                        if let Some(defense) = &extractor.defense {
                            ticks.push(defense.started);
                            ticks.extend(defense.lost);
                        }
                    }
                    ProjectStatus::Open | ProjectStatus::Unknown => {}
                }
            }
        }
        ticks.into_iter()
    }
}

impl BuildEvidence {
    fn spent(&self) -> ResourceAmount {
        self.spend
            .last()
            .map_or_else(ResourceAmount::default, |sample| sample.cumulative)
    }

    fn extractor(&self) -> Option<&ExtractorEvidence> {
        match &self.project.as_ref()?.status {
            ProjectStatus::Completed { extractor, .. } => Some(extractor),
            _ => None,
        }
    }
}

/// Validates the evidence and classifies it. Pure: nothing is mutated or inferred
/// beyond the facts given, and no outcome is converted into a reward.
pub fn evaluate(evidence: &OutpostEvidence) -> Result<OutpostReport, OutpostError> {
    evidence.validate()?;
    let mut report = OutpostReport {
        version: OUTPOST_OUTCOME_VERSION,
        outcome: OutpostOutcome::NoBuildBaseline,
        spent: ResourceAmount::default(),
        released: ResourceAmount::default(),
        attributed_metal: 0.0,
        completed: None,
        first_income: None,
        asset_lost: None,
        losses: evidence.losses,
    };
    let Some(build) = &evidence.build else {
        return Ok(report);
    };
    report.spent = build.spent();
    report.released = build.released.unwrap_or_default();
    let Some(project) = &build.project else {
        report.outcome = OutpostOutcome::Incomplete;
        return Ok(report);
    };
    report.outcome = match &project.status {
        ProjectStatus::Open => OutpostOutcome::Incomplete,
        ProjectStatus::Unknown => OutpostOutcome::Unknown,
        ProjectStatus::Canceled {
            removal_confirmed, ..
        } => {
            if *removal_confirmed {
                OutpostOutcome::Canceled
            } else {
                OutpostOutcome::Unknown
            }
        }
        ProjectStatus::Orphaned { .. } => OutpostOutcome::Orphaned,
        ProjectStatus::Completed { tick, extractor } => {
            report.completed = Some(*tick);
            report.attributed_metal = extractor.income.iter().map(|sample| sample.metal).sum();
            report.first_income = extractor
                .income
                .iter()
                .find(|sample| sample.metal > 0.0)
                .map(|sample| sample.tick);
            report.asset_lost = extractor.defense.and_then(|defense| defense.lost);
            if report.attributed_metal <= 0.0 {
                OutpostOutcome::CompletedUnproductive
            } else {
                match extractor.defense {
                    Some(defense) if defense.lost.is_some() => OutpostOutcome::ProductiveLost,
                    Some(defense) if defense.survivor.is_some() => {
                        OutpostOutcome::ProductiveSurviving
                    }
                    _ => OutpostOutcome::ProductiveSurvivalUnknown,
                }
            }
        }
    };
    Ok(report)
}
