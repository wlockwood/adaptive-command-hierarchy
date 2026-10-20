//! MiniBAR host for the Adaptive Command Hierarchy.
pub mod commands;
mod evaluation;
pub mod fixtures;
pub mod observation;
pub mod replay;
pub mod runner;
pub use observation::*;
pub use runner::*;
#[derive(Debug)]
pub struct AdapterError(pub String);
impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for AdapterError {}
impl From<ach_core::CoreError> for AdapterError {
    fn from(e: ach_core::CoreError) -> Self {
        Self(e.to_string())
    }
}
pub fn err(e: impl std::fmt::Display) -> AdapterError {
    AdapterError(e.to_string())
}

/// Stateful MiniBAR strategy. The host injects an owned-data supplement and
/// redacted acknowledgments before polling; `run_episode` supplies that host.
pub struct MiniBarStrategy {
    pub bot: ach_core::HierarchyBot,
    pub pending: commands::PendingActions,
    pub(crate) production_project: Option<(ach_core::JobId, minibar::construction::ProjectId)>,
    snapshot: Option<ach_core::ActorSnapshot>,
    feedback: ach_core::AdapterFeedback,
    pub last: Option<ach_core::BotStep>,
    pub error: Option<AdapterError>,
}
impl MiniBarStrategy {
    pub fn new(bot: ach_core::HierarchyBot) -> Self {
        Self {
            bot,
            pending: commands::PendingActions::default(),
            production_project: None,
            snapshot: None,
            feedback: ach_core::AdapterFeedback::default(),
            last: None,
            error: None,
        }
    }
    pub fn supply_snapshot(&mut self, s: ach_core::ActorSnapshot) {
        self.snapshot = Some(s);
    }
    pub fn supply_feedback(&mut self, f: ach_core::AdapterFeedback) {
        self.feedback = f;
    }
    /// Consume the last engine acknowledgments and a final legal observation.
    /// This closes deadline reports without issuing a further engine order.
    pub fn finish(
        &mut self,
        world: &minibar::World,
        side: u8,
    ) -> Result<ach_core::DecisionRecord, AdapterError> {
        let snapshot = actor_snapshot(world, side)?;
        Ok(self
            .bot
            .observe_final(&snapshot, &std::mem::take(&mut self.feedback))?)
    }
}
impl minibar::Strategy for MiniBarStrategy {
    fn update(&mut self, o: &minibar::StrategyObservation, emitter: &mut minibar::ActionEmitter) {
        let Some(snapshot) = self
            .snapshot
            .take()
            .filter(|s| s.tick.0 == o.tick && s.side == o.side)
        else {
            self.error = Some(err(
                "MiniBarStrategy host must supply the current legal snapshot before polling",
            ));
            return;
        };
        match self
            .bot
            .step(&snapshot, &std::mem::take(&mut self.feedback))
        {
            Ok(out) => {
                for p in &out.commands {
                    if let Err(reason) = self
                        .bot
                        .roster
                        .authorize(p)
                        .map_err(err)
                        .and_then(|_| self.pending.emit(p, &snapshot, emitter))
                    {
                        self.pending.reject(p.id, reason.to_string());
                    }
                }
                self.last = Some(out);
            }
            Err(e) => self.error = Some(err(e)),
        }
    }
}
