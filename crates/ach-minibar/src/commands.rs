use crate::*;
use ach_core::*;
use minibar::strategy::{
    ActionCapabilities, AttackTarget, CancelTarget, FactoryQueueItem, FactoryQueueOperation,
    ReclaimTarget,
};
use minibar::{ActionEmitter, EntityId, OrderMode, StrategyAction};
use std::collections::{BTreeMap, BTreeSet};
pub fn redacted_rejection(code: minibar::ActionRejection) -> String {
    match code {
        minibar::ActionRejection::PlacementRejected => "construction_unavailable".into(),
        minibar::ActionRejection::InvalidTarget | minibar::ActionRejection::TargetNotObserved => {
            "target_unavailable".into()
        }
        _ => format!("{code:?}"),
    }
}
fn command_rejection_reason(code: minibar::ActionRejection, construction: bool) -> String {
    if construction && code != minibar::ActionRejection::PlacementRejected {
        // Non-placement construction failures stay one coarse category. No
        // hidden target liveness, blocker identity or location is disclosed.
        "construction_command_unavailable".into()
    } else {
        redacted_rejection(code)
    }
}
#[derive(Clone, Default)]
pub struct PendingActions {
    sequences: BTreeMap<u64, ProposalId>,
    remaining: BTreeMap<ProposalId, (usize, bool, Option<String>)>,
    immediate: Vec<CommandResult>,
    build_sequences: BTreeMap<u64, (JobId, UnitId, u64)>,
    owned_projects: BTreeMap<u64, (JobId, UnitId, u64)>,
    construction_proposals: BTreeSet<ProposalId>,
    builder_work_capabilities: BTreeMap<UnitId, ActionCapabilities>,
    legal_reclaim_targets: BTreeSet<UnitId>,
    build_priority_assignments: BTreeMap<UnitId, (ach_core::opening::ConstructionId, u64)>,
}
impl PendingActions {
    /// Only this Adapter's own emitted proposals; never a global Native inbox.
    /// Missing acknowledgments and unconsumed rejections are not current facts.
    pub(crate) fn has_unsettled_actions(&self) -> bool {
        !self.remaining.is_empty() || !self.sequences.is_empty() || !self.immediate.is_empty()
    }

    /// Full replacement from current owned native work, never a target oracle.
    pub fn set_build_priority_assignments(
        &mut self,
        assignments: BTreeMap<UnitId, (ach_core::opening::ConstructionId, u64)>,
    ) {
        self.build_priority_assignments = assignments;
    }
    /// Replace this tick's capabilities derived only from owned source facts.
    /// Missing entries are unknown and cannot authorize builder utility work.
    pub fn set_builder_work_capabilities(
        &mut self,
        capabilities: BTreeMap<UnitId, ActionCapabilities>,
    ) {
        self.builder_work_capabilities = capabilities;
    }

    /// Replace the host's currently disclosed reclaim IDs, including legal wrecks.
    /// This is an explicit observation boundary, never a native target oracle.
    pub fn set_legal_reclaim_targets(&mut self, targets: BTreeSet<UnitId>) {
        self.legal_reclaim_targets = targets;
    }

    pub fn emit(
        &mut self,
        p: &CommandProposal,
        s: &ActorSnapshot,
        emitter: &mut ActionEmitter,
    ) -> Result<(), AdapterError> {
        let unit = EntityId::from_raw(p.command.unit().0);
        let mut actions = vec![];
        match &p.command {
            CoreCommand::SetBuildPriority {
                builder,
                project,
                high,
                expires,
            } => {
                let assigned = self.build_priority_assignments.get(builder);
                if p.owner != ControllerId(3)
                    || !s.own(*builder).is_some_and(|u| {
                        u.active
                            && u.health > 0.
                            && matches!(u.role, UnitRole::Builder | UnitRole::Factory)
                    })
                    || (*high
                        && (assigned != Some(&(*project, p.epoch))
                            || expires.0 <= s.tick.0
                            || expires.0.saturating_sub(s.tick.0) > 900))
                    || (!*high
                        && assigned
                            .is_some_and(|(old, epoch)| *old != *project || *epoch != p.epoch))
                {
                    return Err(err("construction_unavailable"));
                }
                actions.push(StrategyAction::SetBuildPriority {
                    builder: unit,
                    project_id: project.0,
                    high: *high,
                    expires: expires.0,
                });
            }
            CoreCommand::BuilderWork { builder, work } => {
                let unavailable = || err("builder_work_unavailable");
                if p.owner != ControllerId(3)
                    || !s
                        .own(*builder)
                        .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Builder)
                {
                    return Err(unavailable());
                }
                let capabilities = self
                    .builder_work_capabilities
                    .get(builder)
                    .ok_or_else(unavailable)?;
                if !capabilities.cancel {
                    return Err(unavailable());
                }
                let action = match work {
                    BuilderWorkKind::Assist { target } => {
                        if !capabilities.assist
                            || target == builder
                            || !s.own(*target).is_some_and(|u| !u.active && u.health > 0.)
                        {
                            return Err(unavailable());
                        }
                        StrategyAction::Assist {
                            entities: vec![unit],
                            target: EntityId::from_raw(target.0),
                            mode: OrderMode::Replace,
                        }
                    }
                    BuilderWorkKind::Repair { target } => {
                        if !capabilities.repair
                            || target == builder
                            || !s.own(*target).is_some_and(|u| {
                                u.active && u.health > 0. && u.health < u.max_health
                            })
                        {
                            return Err(unavailable());
                        }
                        StrategyAction::Repair {
                            entities: vec![unit],
                            target: EntityId::from_raw(target.0),
                            mode: OrderMode::Replace,
                        }
                    }
                    BuilderWorkKind::Reclaim { target } => {
                        if !capabilities.reclaim
                            || target == builder
                            || !self.legal_reclaim_targets.contains(target)
                        {
                            return Err(unavailable());
                        }
                        StrategyAction::Reclaim {
                            entities: vec![unit],
                            target: ReclaimTarget::Entity {
                                entity: EntityId::from_raw(target.0),
                            },
                            mode: OrderMode::Replace,
                        }
                    }
                };
                // Native utility orders may otherwise coexist with old movement,
                // repair or reclaim. Validate everything before emitting either.
                // This clears builder orders, never a factory's production queue.
                actions.push(StrategyAction::Cancel {
                    target: CancelTarget::Orders { entity: unit },
                });
                actions.push(action);
            }
            CoreCommand::Build {
                definition,
                position,
                facing,
                ..
            } => {
                if !position.finite()
                    || definition.trim().is_empty()
                    || p.owner != ControllerId(3)
                    || !s.units.iter().any(|u| {
                        u.id == p.command.unit() && u.active && u.role == UnitRole::Builder
                    })
                    || !s.profiles.values().any(|profile| {
                        s.units
                            .iter()
                            .any(|u| u.id == p.command.unit() && u.definition == profile.name)
                            && profile.build_options.contains(definition)
                    })
                {
                    return Err(err("construction_unavailable"));
                }
                actions.push(StrategyAction::Build {
                    builder: unit,
                    definition: definition.clone(),
                    position: minibar::Vec2::new(position.x, position.z),
                    facing: match facing {
                        ach_core::opening::BuildFacing::South => minibar::BuildFacing::South,
                        ach_core::opening::BuildFacing::East => minibar::BuildFacing::East,
                        ach_core::opening::BuildFacing::North => minibar::BuildFacing::North,
                        ach_core::opening::BuildFacing::West => minibar::BuildFacing::West,
                    },
                    mode: OrderMode::Replace,
                });
            }
            CoreCommand::CancelConstruction { project, job, .. } => {
                if p.owner != ControllerId(3)
                    || self.owned_projects.get(&project.0)
                        != Some(&(*job, p.command.unit(), p.epoch))
                {
                    return Err(err("construction_unavailable"));
                }
                actions.push(StrategyAction::Cancel {
                    target: CancelTarget::ProjectId {
                        project_id: project.0,
                    },
                });
            }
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
        if matches!(
            p.command,
            CoreCommand::Build { .. } | CoreCommand::CancelConstruction { .. }
        ) {
            self.construction_proposals.insert(p.id);
        }
        for action in actions {
            let seq = emitter.emit(action);
            if let CoreCommand::Build { job, builder, .. } = p.command {
                self.build_sequences.insert(seq, (job, builder, p.epoch));
            }
            self.sequences.insert(seq, p.id);
        }
        Ok(())
    }
    pub fn sequence_for_proposal(&self, proposal: ProposalId) -> Option<u64> {
        self.sequences
            .iter()
            .find_map(|(&sequence, &id)| (id == proposal).then_some(sequence))
    }
    /// Trusted adapter enrollment after the opening recorder proves ownership.
    /// Enables normal project-ID cancellation even if its producer was lost.
    pub(crate) fn bind_owned_project(
        &mut self,
        project: ach_core::opening::ConstructionId,
        job: JobId,
        producer: UnitId,
        epoch: u64,
    ) -> Result<(), AdapterError> {
        let metadata = (job, producer, epoch);
        if self
            .owned_projects
            .get(&project.0)
            .is_some_and(|old| *old != metadata)
        {
            return Err(err("conflicting owned project"));
        }
        self.owned_projects.insert(project.0, metadata);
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
        for event in &world.events {
            match event {
                minibar::WorldEvent::BuildExecuted {
                    side: owner,
                    sequence,
                    project_id,
                    ..
                } if *owner == side => {
                    if let Some(metadata) = self.build_sequences.remove(sequence)
                        && let Some(project) = project_id {
                            self.owned_projects.insert(*project, metadata);
                        }
                }
                minibar::WorldEvent::ProjectCanceled { project_id, .. }
                | minibar::WorldEvent::ProjectCompleted { project_id, .. } => {
                    self.owned_projects.remove(project_id);
                }
                _ => {}
            }
        }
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
                    entry.2 = Some(command_rejection_reason(
                        code,
                        self.construction_proposals.contains(&id),
                    ));
                }
                if entry.0 == 0 {
                    let (_, accepted, reason) = self.remaining.remove(&id).expect("entry remains");
                    self.construction_proposals.remove(&id);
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

#[cfg(test)]
mod rejection_tests {
    use super::*;
    #[test]
    fn nonplacement_build_failures_are_coarse_without_claiming_a_placement_attempt() {
        use minibar::ActionRejection as R;
        assert_eq!(
            command_rejection_reason(R::PlacementRejected, true),
            "construction_unavailable"
        );
        assert_eq!(
            command_rejection_reason(R::InvalidTarget, true),
            "construction_command_unavailable"
        );
        assert_eq!(
            command_rejection_reason(R::TargetNotObserved, true),
            "construction_command_unavailable"
        );
        assert_eq!(
            command_rejection_reason(R::InvalidTarget, false),
            command_rejection_reason(R::TargetNotObserved, false)
        );
    }
}
