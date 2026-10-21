//! MiniBAR host for the Adaptive Command Hierarchy.
pub mod commands;
mod evaluation;
mod evidence;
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
    pub(crate) pre_step_los: Option<evidence::LegalContactFrame>,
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
            pre_step_los: None,
            feedback: ach_core::AdapterFeedback::default(),
            last: None,
            error: None,
        }
    }
    pub fn supply_snapshot(&mut self, s: ach_core::ActorSnapshot) {
        self.pre_step_los = (self.bot.config.destruction_evidence
            == ach_core::DestructionEvidence::Witnessed)
            .then(|| evidence::LegalContactFrame::from_snapshot(&s));
        self.snapshot = Some(s);
    }
    pub fn supply_feedback(&mut self, mut f: ach_core::AdapterFeedback) {
        // Commands/production retain their current replacement semantics.
        // Observation events survive delayed polls and final-observation delivery.
        self.feedback.destructions.append(&mut f.destructions);
        const MAX_PENDING_DESTRUCTIONS: usize = 1024;
        let overflow = self
            .feedback
            .destructions
            .len()
            .saturating_sub(MAX_PENDING_DESTRUCTIONS);
        self.feedback.destructions.drain(..overflow);
        f.destructions = std::mem::take(&mut self.feedback.destructions);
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

#[cfg(test)]
mod witnessed_host_tests {
    use super::*;
    use ach_core::*;

    #[test]
    fn pending_witnesses_accumulate_until_polled_and_remain_bounded() {
        let mut host = MiniBarStrategy::new(HierarchyBot::new(BotConfig::default()).unwrap());
        for victim in 1..=1040 {
            host.supply_feedback(AdapterFeedback {
                destructions: vec![WitnessedDestruction {
                    victim: UnitId(victim),
                    tick: Tick(victim),
                    position: Point2::new(100.0, 100.0),
                    pre_step_position: None,
                    role: UnitRole::Combat,
                }],
                ..Default::default()
            });
        }
        host.supply_feedback(AdapterFeedback::default());
        assert_eq!(host.feedback.destructions.len(), 1024);
        assert_eq!(
            host.feedback.destructions.first().unwrap().victim,
            UnitId(17)
        );
        assert_eq!(
            host.feedback.destructions.last().unwrap().victim,
            UnitId(1040)
        );
    }
}
