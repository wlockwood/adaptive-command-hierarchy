//! Opt-in persistent-move bridge. Track only dispatched, accepted moves. A retry
//! is CancelOrders -> exact accepted ACK -> replay, retaining native guards.
//! Pending/rejected cancellation never claims a stopped unit or a rescue.
use crate::progress_recovery::*;
use crate::progress_watch::*;
use crate::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize)]
pub struct ProgressRecoveryEvent {
    pub unit: UnitId,
    pub status: &'static str,
    pub tick: Tick,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResetAck {
    Pending,
    Accepted,
    Rejected,
}
#[derive(Clone, Debug)]
struct Barrier {
    proposal: ProposalId,
    ack: ResetAck,
    stop: Option<RecoveryStop>,
}
#[derive(Clone, Debug)]
struct UnitRecovery {
    movement: CommandProposal,
    recovery: ProgressRecovery,
    barrier: Option<Barrier>,
    closed: bool,
}
#[derive(Clone, Debug, Default)]
pub struct ProgressRecoveryRuntime {
    pending: BTreeMap<UnitId, CommandProposal>,
    units: BTreeMap<UnitId, UnitRecovery>,
}
impl ProgressRecoveryRuntime {
    pub fn issued(&mut self, proposals: &[CommandProposal]) {
        for p in proposals {
            let unit = p.command.unit();
            if self
                .units
                .get(&unit)
                .and_then(|s| s.barrier.as_ref())
                .is_some_and(|b| b.proposal == p.id)
            {
                continue;
            }
            match p.command {
                CoreCommand::CombatIntent {
                    destination: Some(_),
                    target: None,
                    pursuit: false,
                    ..
                } => {
                    if self.pending.len() < 128 || self.pending.contains_key(&unit) {
                        self.pending.insert(unit, p.clone());
                    }
                }
                CoreCommand::CancelOrders { .. }
                | CoreCommand::CombatIntent {
                    destination: None,
                    target: None,
                    ..
                } => {
                    self.pending.remove(&unit);
                    self.units.remove(&unit);
                }
                _ => {}
            }
        }
    }
    pub fn acknowledge(&mut self, result: &CommandResult) {
        for state in self.units.values_mut() {
            if let Some(barrier) = state
                .barrier
                .as_mut()
                .filter(|b| b.proposal == result.proposal)
            {
                // A rejected reset cannot be repaired by redelivering a later
                // conflicting ACK for the same proposal identity.
                if barrier.ack == ResetAck::Pending {
                    barrier.ack = if result.accepted {
                        ResetAck::Accepted
                    } else {
                        ResetAck::Rejected
                    };
                }
                return;
            }
        }
        let Some(unit) = self
            .pending
            .iter()
            .find_map(|(u, p)| (p.id == result.proposal).then_some(*u))
        else {
            return;
        };
        let Some(p) = self.pending.remove(&unit) else {
            return;
        };
        if !result.accepted {
            return;
        }
        if let Some(state) = self.units.get_mut(&unit) {
            if p.id > state.movement.id {
                if p.command != state.movement.command
                    || p.mission != state.movement.mission
                    || p.owner != state.movement.owner
                    || p.epoch != state.movement.epoch
                {
                    state.recovery = ProgressRecovery::default();
                    state.barrier = None;
                    state.closed = false;
                }
                state.movement = p;
            }
        } else if self.units.len() < 128 {
            self.units.insert(
                unit,
                UnitRecovery {
                    movement: p,
                    recovery: Default::default(),
                    barrier: None,
                    closed: false,
                },
            );
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        roster: &Roster,
        commands: Vec<CommandProposal>,
        held: &BTreeSet<UnitId>,
        next_proposal: &mut u64,
    ) -> Result<(Vec<CommandProposal>, Vec<ProgressRecoveryEvent>), CoreError> {
        let mut next = self.clone();
        let mut proposal_counter = *next_proposal;
        let output = next.advance(
            order,
            snapshot,
            roster,
            commands,
            held,
            &mut proposal_counter,
        )?;
        *self = next;
        *next_proposal = proposal_counter;
        Ok(output)
    }
    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        order: &MissionOrder,
        snapshot: &ActorSnapshot,
        roster: &Roster,
        mut commands: Vec<CommandProposal>,
        held: &BTreeSet<UnitId>,
        next_proposal: &mut u64,
    ) -> Result<(Vec<CommandProposal>, Vec<ProgressRecoveryEvent>), CoreError> {
        let mut events = vec![];
        if order.kind != MissionKind::Withdraw
            || order.validate(snapshot.tick).is_err()
            || snapshot.tick >= order.deadline
            || !order.deviations.contains(&PermittedDeviation::Reposition)
        {
            return Ok((commands, events));
        }
        self.units.retain(|unit, state| {
            state.movement.mission == Some(order.key())
                && roster.authorize(&state.movement).is_ok()
                && snapshot
                    .own(*unit)
                    .is_some_and(|u| u.active && u.health > 0. && u.role == UnitRole::Combat)
        });
        self.pending.retain(|unit, p| {
            p.mission == Some(order.key())
                && roster.authorize(p).is_ok()
                && snapshot
                    .own(*unit)
                    .is_some_and(|u| u.active && u.health > 0.)
        });
        for (&unit, state) in &mut self.units {
            let CoreCommand::CombatIntent {
                destination: Some(goal),
                ..
            } = state.movement.command
            else {
                continue;
            };
            let Some(own) = snapshot.own(unit) else {
                continue;
            };
            // This batch has just passed the current movement/terrain/spacing
            // pipeline. A cached accepted destination alone is insufficient:
            // replay only a new matching proposal carrying current authority.
            let fresh_replay = commands
                .iter()
                .find(|p| {
                    p.id > state.movement.id
                        && p.owner == state.movement.owner
                        && p.epoch == state.movement.epoch
                        && p.mission == Some(order.key())
                        && p.command == state.movement.command
                        && p.valid_until > snapshot.tick
                        && roster.authorize(p).is_ok()
                        && order.region.contains(own.position)
                        && order.region.contains(goal)
                        && order.constraints.iter().all(|c| match c {
                            HardConstraint::StayWithin { region } => {
                                region.contains(own.position) && region.contains(goal)
                            }
                            HardConstraint::NoPursuit => true,
                            _ => false,
                        })
                })
                .cloned();
            // Existing hold/cancel commands retain authority; never replay a
            // stale move across a changed goal or an intentional formation hold.
            let superseded = commands.iter().any(|p| {
                p.command.unit() == unit
                    && !matches!(p.command, CoreCommand::SetFireTarget { .. })
                    && p.command != state.movement.command
            });
            if superseded && state.barrier.is_none() {
                continue;
            }
            if state.closed {
                commands.retain(|p| {
                    p.command.unit() != unit
                        || matches!(p.command, CoreCommand::SetFireTarget { .. })
                });
                continue;
            }
            let stop_ack = state
                .barrier
                .as_ref()
                .filter(|b| b.ack == ResetAck::Accepted)
                .and_then(|b| b.stop);
            let action = state
                .recovery
                .observe(
                    ProgressSample {
                        unit,
                        mission: order.key(),
                        token: OwnershipToken {
                            owner: state.movement.owner,
                            epoch: state.movement.epoch,
                        },
                        tick: snapshot.tick,
                        position: own.position,
                        goal,
                        arrival_tolerance: 8.,
                        moving: true,
                        alive: true,
                        intentional_hold: held.contains(&unit).then_some(ProgressHold::Formation),
                    },
                    stop_ack,
                )
                .map_err(|_| CoreError::InvalidInput)?;
            let mut status = None;
            match action {
                RecoveryAction::Reissue { .. } => {
                    let id = fresh_id(next_proposal)?;
                    commands.retain(|p| {
                        p.command.unit() != unit
                            || matches!(p.command, CoreCommand::SetFireTarget { .. })
                    });
                    commands.push(cancel(id, &state.movement, order));
                    state.barrier = Some(Barrier {
                        proposal: id,
                        ack: ResetAck::Pending,
                        stop: None,
                    });
                    status = Some("reissue_reset_requested");
                }
                RecoveryAction::StopRequired { request } => {
                    let reuse = state
                        .barrier
                        .as_mut()
                        .filter(|b| b.ack != ResetAck::Rejected);
                    if let Some(barrier) = reuse {
                        barrier.stop = Some(request);
                    } else {
                        let id = fresh_id(next_proposal)?;
                        commands.push(cancel(id, &state.movement, order));
                        state.barrier = Some(Barrier {
                            proposal: id,
                            ack: ResetAck::Pending,
                            stop: Some(request),
                        });
                    }
                    status = Some("stop_ack_pending");
                }
                RecoveryAction::Escalated { .. } => {
                    state.closed = true;
                    status = Some("stalled_unit_stop_ack_escalated");
                }
                RecoveryAction::AwaitStop { .. } => {
                    status = Some("stop_ack_pending");
                }
                _ => {}
            }
            if let Some(barrier) = state.barrier.as_ref() {
                let stop = barrier.stop.is_some();
                let id = barrier.proposal;
                commands.retain(|p| {
                    p.command.unit() != unit
                        || p.id == id
                        || matches!(p.command, CoreCommand::SetFireTarget { .. })
                });
                if !stop && barrier.ack == ResetAck::Accepted && !held.contains(&unit) {
                    if let Some(mut replay) = fresh_replay {
                        replay.id = fresh_id(next_proposal)?;
                        replay.valid_until =
                            replay.valid_until.min(order.expires).min(order.deadline);
                        commands.push(replay);
                        state.barrier = None;
                        status = Some("move_reissued_after_reset_ack");
                    } else {
                        status = Some("fresh_guarded_move_pending");
                    }
                }
            }
            if let Some(status) = status {
                events.push(ProgressRecoveryEvent {
                    unit,
                    status,
                    tick: snapshot.tick,
                });
            }
        }
        Ok((commands, events))
    }
}
fn fresh_id(next: &mut u64) -> Result<ProposalId, CoreError> {
    *next = next.checked_add(1).ok_or(CoreError::InvalidInput)?;
    Ok(ProposalId(*next))
}
fn cancel(id: ProposalId, movement: &CommandProposal, order: &MissionOrder) -> CommandProposal {
    CommandProposal {
        id,
        owner: movement.owner,
        epoch: movement.epoch,
        mission: Some(order.key()),
        valid_until: order.expires.min(order.deadline),
        command: CoreCommand::CancelOrders {
            unit: movement.command.unit(),
        },
    }
}
