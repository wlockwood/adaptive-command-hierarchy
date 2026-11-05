//! Passive receipts of ORIGINAL allocation computations; never permission.
use super::*;
use ach_core::{strategic_opening::CategoryAmounts, whole_job_allocation as allocation};
pub(super) const MAX_EVALUATIONS: usize = 32768;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationStage {
    Frame,
    Input,
    Book,
    EconomicAdmission,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CurrentRefusal {
    NoInput,
    SnapshotChanged,
    AccountingChanged,
    NoController,
    Core(CoreError),
    InputChanged,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CandidateEvaluation {
    pub candidate: u64,
    pub demand: u64,
    pub definition: String,
    pub cost: Option<ResourceAmount>,
    pub outcome: allocation::Outcome,
    pub refusals: Vec<allocation::Refusal>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EconomicEvaluation {
    pub candidate: Option<u64>,
    pub builder: UnitId,
    pub definition: String,
    pub position: Point2,
    pub cost: ResourceAmount,
    pub allowed: bool,
    pub reason: EconomicResult,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EconomicResult {
    Current(CurrentRefusal),
    MissingCachedQuote,
    MissingCategory,
    MissingPreview,
    UnfundedPreview,
    OrdinaryFunded,
    TransferPreview,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WholeJobEvaluation {
    pub tick: Tick,
    pub pass_revision: u64,
    pub observed_builders: usize,
    pub stage: EvaluationStage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<CoreError>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<allocation::QuoteFrame>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps: Option<CategoryAmounts>,
    pub charges: CategoryAmounts,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headroom: Option<CategoryAmounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected_baseline: Option<ResourceAmount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending_mandatory: Option<ResourceAmount>,
    pub source_quote_counts: Option<[usize; 2]>,
    pub source_complete: Option<[bool; 2]>,
    pub demand_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub economic_unknown: Option<[Vec<crate::opening::EconomicScanUnknown>; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feedback: Option<[allocation::FeedbackReport; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<allocation::RejectedQuote>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<CandidateEvaluation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub economic: Option<EconomicEvaluation>,
}
impl OpeningHost {
    pub(super) fn evaluation_context(
        &self,
        tick: Tick,
        stage: EvaluationStage,
        input: Option<&allocation::AllocationInput>,
    ) -> WholeJobEvaluation {
        let runtime = self.macro_planner.as_ref().expect("allocation enabled");
        let caps = input
            .map(|i| i.caps)
            .or_else(|| runtime.controller.intent().map(|i| i.caps));
        let charges = input.map_or_else(|| runtime.controller.current_charges(), |i| i.charges);
        let headroom = caps
            .filter(|c| c.economy.covers(charges.economy) && c.military.covers(charges.military))
            .map(|c| CategoryAmounts {
                economy: c.economy.minus(charges.economy),
                military: c.military.minus(charges.military),
            });
        WholeJobEvaluation {
            tick,
            pass_revision: self.whole_job.revision,
            observed_builders: self.whole_job.observed_builders,
            stage,
            error: None,
            frame: input.map(|i| i.frame),
            caps,
            charges,
            headroom,
            protected_baseline: input.map(|i| i.baseline.plus(i.pending_mandatory)),
            pending_mandatory: input.map(|i| i.pending_mandatory),
            source_quote_counts: input.map(|i| i.feedback.each_ref().map(|f| f.quotes.len())),
            source_complete: input.map(|i| i.feedback.each_ref().map(|f| f.complete)),
            demand_count: input.map(|i| i.demands.len()),
            economic_unknown: self.whole_job.economic_unknown.clone(),
            feedback: None,
            rejected: vec![],
            candidates: vec![],
            economic: None,
        }
    }
    pub(super) fn record_whole_job_evaluation(&mut self, row: WholeJobEvaluation) {
        let Some(runtime) = self
            .macro_planner
            .as_mut()
            .filter(|r| r.config.whole_job_allocation)
        else {
            return;
        };
        if runtime.whole_job_evaluations.len() < runtime.whole_job_evaluation_limit {
            runtime.whole_job_evaluations.push(row);
        } else {
            runtime.whole_job_evaluations_omitted =
                runtime.whole_job_evaluations_omitted.saturating_add(1);
        }
    }
}
