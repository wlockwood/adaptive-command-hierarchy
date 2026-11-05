//! Passive, opt-in referee evidence. Controllers never read these records.
use super::OpeningEvidence;
use ach_core::{Tick, UnitId};
use serde::{Deserialize, Serialize};

pub const MAX_CONSTRUCTION_TRACE_RECORDS: usize = 250_000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpeningTargetDamage {
    pub tick: Tick,
    pub target: UnitId,
    /// Native CombatDamage carries no shooter attribution; never infer it
    /// from a preceding launch or an enemy being nearby.
    pub attacker: Option<UnitId>,
    pub amount: f64,
    pub remaining_health: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpeningConstructionTrace {
    pub events: Vec<OpeningEvidence>,
    pub damage: Vec<OpeningTargetDamage>,
    /// Missing rows after this flag are unavailable, never evidence of absence.
    pub truncated: bool,
}
impl OpeningConstructionTrace {
    fn has_capacity(&mut self) -> bool {
        if self.events.len() + self.damage.len() < MAX_CONSTRUCTION_TRACE_RECORDS {
            true
        } else {
            self.truncated = true;
            false
        }
    }
    pub(super) fn event(&mut self, event: OpeningEvidence) {
        if self.has_capacity() {
            self.events.push(event);
        }
    }
    pub(super) fn damage(
        &mut self,
        tick: Tick,
        target: UnitId,
        amount: f64,
        remaining_health: f64,
    ) {
        if self.has_capacity() {
            self.damage.push(OpeningTargetDamage {
                tick,
                target,
                attacker: None,
                amount,
                remaining_health,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::opening::{ConstructionEvent, ConstructionEventKind};
    use ach_core::{JobId, ResourceAmount};
    #[test]
    fn construction_trace_retains_progress_and_income_without_inventing_attackers() {
        let mut trace = OpeningConstructionTrace::default();
        for kind in [
            ConstructionEventKind::Progress {
                project: ach_core::opening::ConstructionId(2),
                progress: 0.25,
                spent: ResourceAmount::new(10., 50.),
            },
            ConstructionEventKind::Income {
                frame: UnitId(3),
                metal: 1.,
                energy: 0.,
            },
        ] {
            trace.event(OpeningEvidence {
                side: 0,
                event: ConstructionEvent {
                    job: JobId(1),
                    tick: Tick(30),
                    kind,
                },
            });
        }
        trace.damage(Tick(31), UnitId(3), 10., 90.);
        assert_eq!(trace.events.len(), 2);
        assert_eq!(trace.damage[0].target, UnitId(3));
        assert!(trace.damage[0].attacker.is_none());
        assert!(!trace.truncated);
    }
    #[test]
    fn construction_trace_joint_cap_records_missingness() {
        let mut trace = OpeningConstructionTrace::default();
        for n in 0..MAX_CONSTRUCTION_TRACE_RECORDS {
            trace.damage(Tick(n as u64), UnitId(1), 1., 1.);
        }
        assert!(!trace.truncated);
        trace.event(OpeningEvidence {
            side: 0,
            event: ConstructionEvent {
                job: JobId(1),
                tick: Tick(300),
                kind: ConstructionEventKind::Dispatched,
            },
        });
        assert!(trace.truncated);
        assert!(trace.events.is_empty());
        assert_eq!(trace.damage.len(), MAX_CONSTRUCTION_TRACE_RECORDS);
    }
}
