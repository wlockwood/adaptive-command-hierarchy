//! Exactly one native strategy/emitter per side, regardless of platoon count.
use crate::*;
use ach_core::*;
#[allow(clippy::large_enum_variant)]
pub(crate) enum EpisodeHost {
    Legacy(MiniBarStrategy),
    Team(crate::team_host::MiniBarTeamStrategy),
}
impl EpisodeHost {
    pub fn legacy(&self) -> Option<&HierarchyBot> {
        match self {
            Self::Legacy(h) => Some(&h.bot),
            Self::Team(_) => None,
        }
    }
    pub fn team(&self) -> Option<&ach_core::team::TeamRuntime> {
        match self {
            Self::Team(h) => Some(&h.bot),
            _ => None,
        }
    }
    pub fn supply_snapshot(&mut self, s: ActorSnapshot) {
        match self {
            Self::Legacy(h) => h.supply_snapshot(s),
            Self::Team(h) => h.supply_snapshot(s),
        }
    }
    pub fn supply_feedback(&mut self, f: AdapterFeedback) {
        match self {
            Self::Legacy(h) => h.supply_feedback(f),
            Self::Team(h) => h.supply_feedback(f),
        }
    }
    /// The native command sequence the adapter assigned to `proposal`, while it is still awaiting its answer.
    pub fn sequence_for_proposal(&self, proposal: ProposalId) -> Option<u64> {
        match self {
            Self::Legacy(h) => h.pending.sequence_for_proposal(proposal),
            Self::Team(h) => h.pending.sequence_for_proposal(proposal),
        }
    }
    pub fn take_error(&mut self) -> Option<AdapterError> {
        match self {
            Self::Legacy(h) => h.error.take(),
            Self::Team(h) => h.error.take(),
        }
    }
    pub fn take_last(&mut self) -> Option<BotStep> {
        match self {
            Self::Legacy(h) => h.last.take(),
            Self::Team(h) => h.last.take().map(|decision| BotStep {
                commands: decision.issued.clone(),
                decision,
                policy_decision: None,
            }),
        }
    }
    pub fn finish(&mut self, w: &minibar::World, side: u8) -> Result<DecisionRecord, AdapterError> {
        match self {
            Self::Legacy(h) => h.finish(w, side),
            Self::Team(h) => h.finish(w, side),
        }
    }
    pub fn all_terminal(&self) -> bool {
        match self {
            Self::Legacy(h) => h.bot.status().terminal(),
            Self::Team(h) => h.bot.all_terminal(),
        }
    }
    pub fn formation_profile(&self) -> (u128, u128, u64, u64) {
        match self {
            Self::Legacy(h) => h.bot.formation_profile(),
            Self::Team(h) => h.bot.formation_profile(),
        }
    }
    pub fn destruction_evidence(&self) -> DestructionEvidence {
        match self {
            Self::Legacy(h) => h.bot.config.destruction_evidence,
            Self::Team(h) => h.destruction_evidence(),
        }
    }
    pub fn pre_step_los(&self) -> Option<&crate::evidence::LegalContactFrame> {
        match self {
            Self::Legacy(h) => h.pre_step_los.as_ref(),
            Self::Team(h) => h.pre_step_los.as_ref(),
        }
    }
    pub fn own_lifecycle_feedback(&self, w: &minibar::World, side: u8) -> Vec<OwnLifecycleEvent> {
        match self {
            Self::Legacy(h) => h.own_lifecycle_feedback(w, side),
            Self::Team(h) => h.own_lifecycle_feedback(w, side),
        }
    }
    pub fn feedback(
        &mut self,
        w: &minibar::World,
        side: u8,
    ) -> (Vec<CommandResult>, Vec<ProductionEvent>) {
        match self {
            Self::Legacy(h) => (
                h.pending.feedback(w, side),
                crate::runner::production_feedback(
                    w,
                    side,
                    h.bot.quartermaster.job.as_ref(),
                    &mut h.production_project,
                ),
            ),
            Self::Team(h) => (h.pending.feedback(w, side), vec![]),
        }
    }
}
impl minibar::Strategy for EpisodeHost {
    fn update(&mut self, o: &minibar::StrategyObservation, e: &mut minibar::ActionEmitter) {
        match self {
            Self::Legacy(h) => minibar::Strategy::update(h, o, e),
            Self::Team(h) => minibar::Strategy::update(h, o, e),
        }
    }
}
