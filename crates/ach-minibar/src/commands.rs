use crate::*;
use ach_core::*;
use minibar::strategy::{AttackTarget, CancelTarget, FactoryQueueItem, FactoryQueueOperation};
use minibar::{ActionEmitter, EntityId, OrderMode, StrategyAction};
use std::collections::BTreeMap;
pub fn redacted_rejection(code: minibar::ActionRejection) -> String {
    match code {
        minibar::ActionRejection::InvalidTarget | minibar::ActionRejection::TargetNotObserved => {
            "target_unavailable".into()
        }
        _ => format!("{code:?}"),
    }
}
#[derive(Default)]
pub struct PendingActions {
    sequences: BTreeMap<u64, ProposalId>,
    remaining: BTreeMap<ProposalId, (usize, bool, Option<String>)>,
    immediate: Vec<CommandResult>,
}
impl PendingActions {
    pub fn emit(
        &mut self,
        p: &CommandProposal,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
    ) -> Result<(), AdapterError> {
        let unit = EntityId::from_raw(p.command.unit().0);
        let mut actions = vec![];
        match &p.command {
            CoreCommand::CombatIntent {
                destination,
                target,
                pursuit,
                ..
            } => {
                if target.is_some() && !*pursuit {
                    return Err(err(
                        "explicit focus fire requires pursuit authority; formation baseline uses automatic fire",
                    ));
                }
                if let Some(d) = destination {
                    actions.push(StrategyAction::Move {
                        entities: vec![unit],
                        destination: minibar::Vec2::new(d.x, d.z),
                        mode: OrderMode::Replace,
                    });
                }
                if let Some(t) = target {
                    let target = match t {
                        Target::Entity { unit } => {
                            if !s.current_contacts().any(|c| c.id == *unit) {
                                return Err(err("target_unavailable"));
                            }
                            AttackTarget::Entity {
                                entity: EntityId::from_raw(unit.0),
                            }
                        }
                        Target::Ground { position } => AttackTarget::Ground {
                            position: minibar::Vec2::new(position.x, position.z),
                        },
                    };
                    actions.push(StrategyAction::Attack {
                        entities: vec![unit],
                        target,
                        mode: if destination.is_some() {
                            OrderMode::Append
                        } else {
                            OrderMode::Replace
                        },
                    });
                } else if destination.is_none() {
                    actions.push(StrategyAction::Cancel {
                        target: CancelTarget::Orders { entity: unit },
                    });
                }
            }
            CoreCommand::SetFireTarget { target, .. } => {
                if target.is_some_and(|id| !s.current_contacts().any(|c| c.id == id)) {
                    return Err(err("target_unavailable"));
                }
                actions.push(StrategyAction::SetFireTarget {
                    entities: vec![unit],
                    target: target.map(|id| EntityId::from_raw(id.0)),
                });
            }
            CoreCommand::QueueProduction { definition, .. } => {
                actions.push(StrategyAction::FactoryQueue {
                    factory: unit,
                    operation: FactoryQueueOperation::Append {
                        item: FactoryQueueItem {
                            definition: definition.clone(),
                            count: 1,
                        },
                    },
                })
            }
            CoreCommand::CancelProduction { .. } => actions.push(StrategyAction::Cancel {
                target: CancelTarget::FactoryCurrent { entity: unit },
            }),
            CoreCommand::CancelOrders { .. } => actions.push(StrategyAction::Cancel {
                target: CancelTarget::Orders { entity: unit },
            }),
        }
        self.remaining.insert(p.id, (actions.len(), true, None));
        for action in actions {
            let seq = emitter.emit(action);
            self.sequences.insert(seq, p.id);
        }
        Ok(())
    }
    pub fn reject(&mut self, p: ProposalId, reason: String) {
        self.immediate.push(CommandResult {
            proposal: p,
            accepted: false,
            reason: Some(reason),
        });
    }
    pub fn feedback(&mut self, world: &minibar::World, side: u8) -> Vec<CommandResult> {
        let mut result = std::mem::take(&mut self.immediate);
        for d in world
            .action_decisions
            .iter()
            .filter(|d| d.queued.side == side)
        {
            if let Some(id) = self.sequences.remove(&d.queued.sequence)
                && let Some(entry) = self.remaining.get_mut(&id)
            {
                entry.0 = entry.0.saturating_sub(1);
                if let Err(code) = d.result {
                    entry.1 = false;
                    entry.2 = Some(redacted_rejection(code));
                }
                if entry.0 == 0 {
                    let (_, accepted, reason) = self.remaining.remove(&id).expect("entry remains");
                    result.push(CommandResult {
                        proposal: id,
                        accepted,
                        reason,
                    });
                }
            }
        }
        result
    }
}
