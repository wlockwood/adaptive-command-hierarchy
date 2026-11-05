//! Explicit parent refusal delivery. Does not choose a terrain action or finish a mission.
use crate::*;
use serde::{Deserialize, Serialize};

pub const MAX_REFUSAL_TICKS: u64 = 900;

/// A finite diagnostic authorization from the parent, never inferred from a failed route.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainRefusalRequest {
    pub unit: UnitId,
    pub mission: MissionKey,
    pub parent: ControllerId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub starts: Tick,
    pub until: Tick,
}
impl TerrainRefusalRequest {
    pub fn validate(&self) -> Result<(), CoreError> {
        if self.epoch == 0
            || self
                .until
                .0
                .checked_sub(self.starts.0)
                .is_none_or(|duration| duration == 0 || duration > MAX_REFUSAL_TICKS)
        {
            Err(CoreError::InvalidInput)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalStatus {
    Pending,
    AwaitingIssue,
    AwaitingAcknowledgments,
    AwaitingStopObservation,
    ObservedStopped,
    Rejected,
    Expired,
    AuthorityEnded,
    EpisodeEnded,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TerrainRefusalRecord {
    pub schema: &'static str,
    pub tick: Tick,
    pub request: TerrainRefusalRequest,
    pub status: RefusalStatus,
    pub gated: bool,
    pub original_mission: Option<MissionOrder>,
    pub cancel: Option<ProposalId>,
    pub clear_fire: Option<ProposalId>,
    pub cancel_accepted_at: Option<Tick>,
    pub clear_fire_accepted_at: Option<Tick>,
    pub stopped_observation_ticks: Option<[Tick; 2]>,
    pub deliveries: Vec<RefusalDelivery>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RefusalDelivery {
    pub proposal: CommandProposal,
    pub issued_at: Option<Tick>,
    pub acknowledged_at: Option<Tick>,
    pub result: Option<CommandResult>,
}

#[derive(Clone, Debug, Default)]
pub struct TerrainRefusal {
    request: Option<TerrainRefusalRequest>,
    original: Option<MissionOrder>,
    resets: Vec<Reset>,
    last_tick: Option<Tick>,
    zero_pose: Option<(Tick, Point2)>,
    stopped: Option<[Tick; 2]>,
    terminal: Option<RefusalStatus>,
}
#[derive(Clone, Debug)]
struct Reset {
    proposal: CommandProposal,
    issued: Option<Tick>,
    answer: Option<Result<Tick, ()>>,
    acknowledged_at: Option<Tick>,
    result: Option<CommandResult>,
}
impl TerrainRefusal {
    /// Persistent protocol state remains configured when public BotConfig changes.
    pub(crate) fn configured(&self) -> bool { self.request.is_some() }
    pub fn configure(&mut self, request: TerrainRefusalRequest) -> Result<(), CoreError> {
        request.validate()?;
        if self.request.is_some() {
            return Err(CoreError::Duplicate);
        }
        self.request = Some(request);
        Ok(())
    }
    /// Only the first answer AFTER actual issue can settle a correlated reset.
    /// Unknown, pre-issue, same-tick, late and conflicting duplicate ACKs cannot revive it.
    pub fn acknowledge(&mut self, now: Tick, result: &CommandResult) {
        if self.terminal.is_some()
            || self.last_tick.is_some_and(|tick| now <= tick)
            || self.request.as_ref().is_none_or(|r| now >= r.until)
        {
            return;
        }
        if let Some(reset) = self
            .resets
            .iter_mut()
            .find(|r| r.proposal.id == result.proposal)
            && reset.issued.is_some_and(|tick| now > tick)
            && reset.answer.is_none()
        {
            reset.answer = Some(if result.accepted { Ok(now) } else { Err(()) });
            reset.acknowledged_at = Some(now);
            reset.result = Some(result.clone());
        }
    }
    /// Call with FINAL scheduler output, never with selected/proposed commands.
    pub fn issued(&mut self, now: Tick, commands: &[CommandProposal]) {
        if self.terminal.is_some() || self.last_tick != Some(now) {
            return;
        }
        for reset in &mut self.resets {
            if reset.issued.is_none() && commands.iter().any(|p| p == &reset.proposal) {
                reset.issued = Some(now);
            }
        }
    }
    pub fn process(
        &mut self,
        order: Option<&MissionOrder>,
        snapshot: &ActorSnapshot,
        roster: &Roster,
        next_proposal: &mut u64,
        final_observation: bool,
    ) -> Result<(Vec<CommandProposal>, Option<TerrainRefusalRecord>), CoreError> {
        if self.request.is_none() {
            return Ok((vec![], None));
        }
        let mut next = self.clone();
        let mut counter = *next_proposal;
        let output = next.advance(order, snapshot, roster, &mut counter, final_observation)?;
        *self = next;
        *next_proposal = counter;
        Ok(output)
    }
    fn advance(
        &mut self,
        order: Option<&MissionOrder>,
        s: &ActorSnapshot,
        roster: &Roster,
        counter: &mut u64,
        final_observation: bool,
    ) -> Result<(Vec<CommandProposal>, Option<TerrainRefusalRecord>), CoreError> {
        if self.last_tick.is_some_and(|tick| s.tick <= tick) {
            return Err(CoreError::InvalidInput);
        }
        self.last_tick = Some(s.tick);
        let request = self.request.as_ref().ok_or(CoreError::Missing)?;
        let mut commands = vec![];
        if self.terminal.is_none() {
            if final_observation {
                self.terminal = Some(RefusalStatus::EpisodeEnded);
            } else if s.tick >= request.until {
                self.terminal = Some(RefusalStatus::Expired);
            } else if s.tick >= request.starts {
                let valid = order.is_some_and(|order| {
                    order.key() == request.mission
                        && order.parent == request.parent
                        && order.validate(s.tick).is_ok()
                        && request.until <= order.deadline
                        && request.until <= order.expires
                        && order.deviations.contains(&PermittedDeviation::Reposition)
                }) && roster.token(request.unit)
                    == Some(OwnershipToken {
                        owner: request.owner,
                        epoch: request.epoch,
                    })
                    && s.own(request.unit).is_some_and(|u| {
                        u.active
                            && u.health.is_finite()
                            && u.health > 0.
                            && u.position.finite()
                            && u.role == UnitRole::Combat
                    });
                if !valid
                    || self
                        .original
                        .as_ref()
                        .is_some_and(|original| Some(original) != order)
                {
                    self.terminal = Some(RefusalStatus::AuthorityEnded);
                } else if self.original.is_none() {
                    self.original = order.cloned();
                    let end = counter.checked_add(2).ok_or(CoreError::InvalidInput)?;
                    for (id, command) in [
                        (
                            ProposalId(*counter + 1),
                            CoreCommand::CancelOrders { unit: request.unit },
                        ),
                        (
                            ProposalId(end),
                            CoreCommand::SetFireTarget {
                                unit: request.unit,
                                target: None,
                            },
                        ),
                    ] {
                        let proposal = CommandProposal {
                            id,
                            owner: request.owner,
                            epoch: request.epoch,
                            mission: Some(request.mission),
                            valid_until: request.until,
                            command,
                        };
                        commands.push(proposal.clone());
                        self.resets.push(Reset {
                            proposal,
                            issued: None,
                            answer: None,
                            acknowledged_at: None,
                            result: None,
                        });
                    }
                    *counter = end;
                }
            }
        }
        let accepted = |index: usize| {
            self.resets
                .get(index)
                .and_then(|r| r.answer)
                .and_then(Result::ok)
        };
        let cancel_accepted_at = accepted(0);
        let clear_fire_accepted_at = accepted(1);
        let status = if let Some(terminal) = self.terminal {
            terminal
        } else if s.tick < request.starts {
            RefusalStatus::Pending
        } else if self
            .resets
            .iter()
            .any(|r| matches!(r.answer, Some(Err(()))))
        {
            RefusalStatus::Rejected
        } else if self.resets.iter().any(|r| r.issued.is_none()) {
            RefusalStatus::AwaitingIssue
        } else if let Some(ack) = cancel_accepted_at
            .zip(clear_fire_accepted_at)
            .map(|(a, b)| a.max(b))
        {
            let zero = s
                .own_kinematics
                .get(&request.unit)
                .and_then(|k| k.realized_velocity)
                .is_some_and(|v| v.x == 0. && v.z == 0.);
            let pose = s.own(request.unit).ok_or(CoreError::Missing)?.position;
            self.stopped = if s.tick > ack && zero {
                self.zero_pose
                    .filter(|(tick, point)| {
                        tick.0.checked_add(1) == Some(s.tick.0) && *point == pose
                    })
                    .map(|(tick, _)| [tick, s.tick])
            } else {
                None
            };
            self.zero_pose = (s.tick > ack && zero).then_some((s.tick, pose));
            if self.stopped.is_some() {
                RefusalStatus::ObservedStopped
            } else {
                RefusalStatus::AwaitingStopObservation
            }
        } else {
            RefusalStatus::AwaitingAcknowledgments
        };
        let gated = self.terminal.is_none() && s.tick >= request.starts;
        Ok((
            commands,
            Some(TerrainRefusalRecord {
                schema: "ach-terrain-refusal-v1",
                tick: s.tick,
                request: request.clone(),
                status,
                gated,
                original_mission: self.original.clone(),
                cancel: self.resets.first().map(|r| r.proposal.id),
                clear_fire: self.resets.get(1).map(|r| r.proposal.id),
                cancel_accepted_at,
                clear_fire_accepted_at,
                stopped_observation_ticks: self.stopped,
                deliveries: self
                    .resets
                    .iter()
                    .map(|reset| RefusalDelivery {
                        proposal: reset.proposal.clone(),
                        issued_at: reset.issued,
                        acknowledged_at: reset.acknowledged_at,
                        result: reset.result.clone(),
                    })
                    .collect(),
            }),
        ))
    }
}
