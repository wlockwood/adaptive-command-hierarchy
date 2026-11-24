//! Staged, bounded delivery lifecycle. Effects are requests, never live proposals.
//! The caller must atomically validate/commit this delta with the roster delta.
use super::reserve_delivery_geometry::StepQualification;
use super::reserve_delivery_types::*;
use super::SpatialAnchorObservation;
use crate::{OwnershipToken, Point2, ProposalId, Tick, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryOutcome {
    Open,
    Joined,
    LostBeforeJoin,
    FailedBeforeJoin,
    AbortedBeforeJoin,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CleanupState {
    NotRequired,
    Required,
    Pending,
    CompleteAwaitingParent,
    Blocked,
    AuthorityLost,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OwnDeliveryFact {
    Alive {
        position: Point2,
        active: bool,
        observed_value: Option<f64>,
    },
    Destroyed,
    Unavailable,
}
#[derive(Clone, Debug, PartialEq)]
pub struct EpisodeObservation {
    pub key: EpisodeKey,
    pub current_token: Option<OwnershipToken>,
    pub binding: Option<MissionBinding>,
    pub own: OwnDeliveryFact,
    /// Current legal own hull heading; missing cannot establish turn progress.
    pub heading: Option<f32>,
    pub anchor: Option<Point2>,
    pub spatial_anchor: Option<SpatialAnchorObservation>,
    pub authority: Fact<DeliveryAuthority>,
    pub step: Option<StepQualification>,
    pub requalification: Option<QualifiedCandidate>,
    /// Current D3 invalidation reason, independently of destination cadence.
    pub step_blocker: Option<DeliveryReason>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct AdmittedEpisode {
    pub key: EpisodeKey,
    pub batch: BatchId,
    pub binding: MissionBinding,
    pub transferred_at: Tick,
    pub admitted_value: f64,
    pub rendezvous: Point2,
    pub captured_anchor: Point2,
    pub spatial_anchor: Option<SpatialAnchorObservation>,
    pub waypoints: Vec<Point2>,
    pub guard_origin: Point2,
    pub initial_position: Point2,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IssuedControl {
    pub key: ControlKey,
    pub proposal: ProposalId,
    pub token: OwnershipToken,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlFeedback {
    pub issued: IssuedControl,
    pub accepted: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct MissionValueObservation {
    pub binding: MissionBinding,
    /// Current legal health-adjusted source values for assigned members.
    /// Missing facts are Unknown, never zero. Dead facts may be Known(0).
    pub member_values: Vec<(UnitId, Fact<f64>)>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct LedgerFrame {
    pub tick: Tick,
    pub missions: Vec<MissionValueObservation>,
    pub observations: Vec<EpisodeObservation>,
    /// Already prepared by the authoritative owner. No physical transfer occurs here.
    pub admissions: Vec<AdmittedEpisode>,
    pub issued: Vec<IssuedControl>,
    pub feedback: Vec<ControlFeedback>,
    pub final_observation: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub enum DeliveryEffect {
    Move {
        key: ControlKey,
        token: OwnershipToken,
        destination: Point2,
        valid_until: Tick,
    },
    Cancel {
        key: ControlKey,
        token: OwnershipToken,
        valid_until: Tick,
    },
    ClearFire {
        key: ControlKey,
        token: OwnershipToken,
        valid_until: Tick,
    },
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeliverySummary {
    pub transfers: u64,
    /// Order: open, joined, lost, failed, aborted; exact count partition.
    pub counts: [u64; 5],
    pub admitted_values: [f64; 5],
    pub pending_value: f64,
    pub cleanup_required: u64,
    pub cleanup_pending: u64,
    pub cleanup_complete_awaiting_parent: u64,
    pub cleanup_blocked: u64,
    pub cleanup_authority_lost: u64,
}
#[derive(Clone, Debug, PartialEq)]
struct Barrier {
    purpose: ControlPurpose,
    revision: u64,
    deadline: Tick,
    proposals: [Option<ProposalId>; 2],
    acknowledgments: [Option<bool>; 2],
}
#[derive(Clone, Debug, PartialEq)]
pub struct EpisodeRecord {
    pub admission: AdmittedEpisode,
    pub outcome: DeliveryOutcome,
    pub reason: Option<DeliveryReason>,
    /// Sorted/deduplicated simultaneous terminal diagnostics, excluding primary.
    /// Captured at closure; later observations cannot rewrite this history.
    pub terminal_context: Vec<DeliveryReason>,
    pub cleanup: CleanupState,
    pub joined_at: Option<Tick>,
    pub ended_at: Option<Tick>,
    pub observed_value: Option<f64>,
    pub paused: bool,
    pub reset_ready: bool,
    pub reset_ready_at: Option<Tick>,
    pub stopped: bool,
    join_stop_ready: bool,
    control_revision: u64,
    destination_revision: u64,
    captured_anchor: Point2,
    rendezvous: Point2,
    waypoints: Vec<Point2>,
    waypoint_cursor: usize,
    last_destination_review: Tick,
    last_route_rebuild: Tick,
    replans: u8,
    barrier: Option<Barrier>,
    confirmation: Option<(Tick, Option<SpatialAnchorObservation>)>,
    pub(crate) joined_anchor_confirmation: Option<[SpatialAnchorObservation; 2]>,
    progress: (Point2, Tick),
    turn: Option<TurnProgress>,
    lifetime: Tick,
}
#[derive(Clone, Debug, PartialEq)]
struct TurnProgress {
    destination_revision: u64,
    cursor: usize,
    goal: Point2,
    best_error: f32,
    heading: f32,
    observed_at: Tick,
    improved_at: Tick,
}

fn valid_spatial_observation(
    proof: &SpatialAnchorObservation,
    key: EpisodeKey,
    binding: &MissionBinding,
    position: Point2,
    anchor: Point2,
) -> bool {
    proof.tick == binding.observed_at
        && proof.member.unit != key.unit
        && binding.assigned.contains(&proof.member.unit)
        && proof.member.owner.0 != 0
        && proof.member.epoch != 0
        && proof.source_position == position
        && proof.member_position == anchor
}

#[derive(Clone, Debug, PartialEq)]
struct DemandAge {
    recipient: crate::PlatoonId,
    mission: crate::MissionKey,
    first_unmet: Option<Tick>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DeferRecord {
    pub recipient: crate::PlatoonId,
    pub mission: crate::MissionKey,
    pub reason: DeliveryReason,
    pub first_tick: Tick,
    pub last_tick: Tick,
    pub observations: u64,
    pub closed_at: Option<Tick>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    revision: u64,
    last_frame: Option<LedgerFrame>,
    episodes: Vec<EpisodeRecord>,
    demand_ages: Vec<DemandAge>,
    defers: Vec<DeferRecord>,
}
#[derive(Debug)]
pub struct LedgerDelta {
    base_revision: u64,
    staged: Ledger,
    pub effects: Vec<DeliveryEffect>,
    pub summary: DeliverySummary,
    pub ignored_feedback: u64,
    pub demands: Vec<DemandView>,
}
fn err(reason: DeliveryReason) -> DeliveryError {
    DeliveryError(reason)
}
fn increment(value: u64) -> Result<u64, DeliveryError> {
    value
        .checked_add(1)
        .ok_or(err(DeliveryReason::CounterOverflow))
}
fn key_order(key: EpisodeKey) -> (UnitId, crate::ControllerId, u64, crate::MissionKey) {
    (
        key.unit,
        key.receiver_token.owner,
        key.receiver_token.epoch,
        key.mission,
    )
}
impl EpisodeRecord {
    pub fn turn_progress_at(&self) -> Option<Tick> {
        self.turn.as_ref().map(|t| t.improved_at)
    }
    fn progress_at(&self) -> Tick {
        self.turn
            .as_ref()
            .map_or(self.progress.1, |t| self.progress.1.max(t.improved_at))
    }
    fn observe_turn(&mut self, position: Point2, heading: Option<f32>, now: Tick) {
        let mut cursor = self.waypoint_cursor;
        while cursor + 1 < self.waypoints.len() && position.distance(self.waypoints[cursor]) <= 8. {
            cursor += 1;
        }
        let Some(goal) = self.waypoints.get(cursor).copied() else {
            self.turn = None;
            return;
        };
        let same = self.turn.as_ref().is_some_and(|t| {
            t.destination_revision == self.destination_revision
                && t.cursor == cursor
                && t.goal == goal
        });
        if !same {
            self.turn = None;
        }
        let Some(heading) = heading.filter(|h| h.is_finite()) else {
            return;
        };
        let bearing = (goal.z - position.z).atan2(goal.x - position.x);
        let error = |h: f32| {
            ((bearing - h + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI)
                .abs()
        };
        let current = error(heading);
        if !same {
            self.turn = Some(TurnProgress {
                destination_revision: self.destination_revision,
                cursor,
                goal,
                best_error: current,
                heading,
                observed_at: now,
                improved_at: self.progress.1,
            });
            return;
        }
        let previous = self.turn.as_mut().unwrap();
        // A new best must include actual heading improvement at this SAME
        // current bearing. Position drift alone, observation gaps and an
        // oscillation back to a previous best cannot refresh this clock.
        if previous.observed_at.0.checked_add(1) == Some(now.0)
            && current < previous.best_error
            && current < error(previous.heading)
        {
            previous.improved_at = now;
        }
        previous.best_error = previous.best_error.min(current);
        previous.heading = heading;
        previous.observed_at = now;
    }
    pub fn destination_review_at(&self) -> Tick {
        self.last_destination_review
    }
    pub fn destination_revision(&self) -> u64 {
        self.destination_revision
    }
    pub fn replans(&self) -> u8 {
        self.replans
    }
    pub fn tactical_eligible_at(&self, now: Tick) -> bool {
        self.outcome == DeliveryOutcome::Joined && self.joined_at.is_some_and(|tick| now > tick)
    }
    fn control(&self, purpose: ControlPurpose, part: ControlPart, revision: u64) -> ControlKey {
        ControlKey {
            episode: self.admission.key,
            control_revision: revision,
            destination_revision: self.destination_revision,
            purpose,
            part,
        }
    }
    fn barrier(
        &mut self,
        purpose: ControlPurpose,
        now: Tick,
        effects: &mut Vec<DeliveryEffect>,
    ) -> Result<(), DeliveryError> {
        let revision = increment(self.control_revision)?;
        let deadline = Tick(
            now.0
                .checked_add(30)
                .ok_or(err(DeliveryReason::CounterOverflow))?,
        );
        self.control_revision = revision;
        self.barrier = Some(Barrier {
            purpose,
            revision,
            deadline,
            proposals: [None; 2],
            acknowledgments: [None; 2],
        });
        self.stopped = false;
        self.join_stop_ready = false;
        self.confirmation = None;
        effects.push(DeliveryEffect::Cancel {
            key: self.control(purpose, ControlPart::Cancel, revision),
            token: self.admission.key.receiver_token,
            valid_until: deadline,
        });
        effects.push(DeliveryEffect::ClearFire {
            key: self.control(purpose, ControlPart::ClearFire, revision),
            token: self.admission.key.receiver_token,
            valid_until: deadline,
        });
        Ok(())
    }
    fn authority_reason(
        &self,
        observation: &EpisodeObservation,
        binding: &MissionBinding,
        now: Tick,
    ) -> Option<DeliveryReason> {
        let Fact::Known(authority) = &observation.authority else {
            return Some(DeliveryReason::AuthorityUnknown);
        };
        if authority.binding != *binding
            || authority.unit != self.admission.key.unit
            || authority.token != self.admission.key.receiver_token
            || authority.observed_at != now
            || authority.guard_origin != self.admission.guard_origin
            || authority.constraints_validated.validated != Fact::Known(true)
            || authority.constraints_validated.provenance.is_empty()
            || authority.guard.height_dependent_station
            || !authority.mission_region.valid()
            || !authority.config_region.valid()
        {
            return Some(DeliveryReason::AuthorityInvalid);
        }
        if let OwnDeliveryFact::Alive { position, .. } = observation.own
            && (!authority.mission_region.contains(position)
                || !authority.config_region.contains(position)
                || !authority
                    .guard
                    .allows_segment(authority.guard_origin, position, position))
            {
                return Some(DeliveryReason::AuthorityInvalid);
            }
        None
    }
    /// Facts present on the closure observation, captured before primary
    /// precedence can clear a pending barrier. These grant no control authority.
    fn terminal_facts(
        &self,
        frame: &LedgerFrame,
        observation: Option<&EpisodeObservation>,
        token_matches: bool,
    ) -> Vec<DeliveryReason> {
        let mut reasons = Vec::new();
        if observation.is_none_or(|o| o.own == OwnDeliveryFact::Unavailable) {
            reasons.push(DeliveryReason::OwnObservationUnavailable);
        }
        if let Some(obs) = observation {
            if obs.own == OwnDeliveryFact::Destroyed {
                reasons.push(DeliveryReason::LostBeforeJoin);
            }
            if !token_matches {
                reasons.push(DeliveryReason::ExternalTransfer);
            }
            if matches!(obs.own, OwnDeliveryFact::Alive { active: false, .. }) {
                reasons.push(DeliveryReason::LiveInactive);
            }
            if let Some(binding) = &obs.binding {
                if binding.mission != self.admission.key.mission {
                    reasons.push(DeliveryReason::MissionRevised);
                }
                if binding.roster_revision != self.admission.binding.roster_revision {
                    reasons.push(DeliveryReason::RosterRevised);
                }
                if !binding.active {
                    reasons.push(DeliveryReason::MissionTerminal);
                }
                if frame.tick >= binding.expires {
                    reasons.push(DeliveryReason::Expiry);
                }
                if frame.tick >= binding.deadline {
                    reasons.push(DeliveryReason::Deadline);
                }
                if let Some(reason) = self.authority_reason(obs, binding, frame.tick) {
                    reasons.push(reason);
                }
            }
            if let Some(reason) = obs.step_blocker {
                reasons.push(reason);
            }
            if self.reset_ready {
                match (obs.own, obs.anchor) {
                    (OwnDeliveryFact::Alive { position, .. }, Some(anchor))
                        if anchor.finite()
                            && position.distance(anchor) > 128.0
                            && position.distance(self.progress.0) < 8.0
                            && frame.tick.0.saturating_sub(self.progress.1.0) >= 90 =>
                    {
                        reasons.push(DeliveryReason::ProgressBlocked)
                    }
                    (_, None) => reasons.push(DeliveryReason::NoObservableAnchor),
                    _ => (),
                }
            }
        }
        if frame.tick >= self.admission.binding.expires {
            reasons.push(DeliveryReason::Expiry);
        }
        if frame.tick >= self.admission.binding.deadline || frame.tick >= self.lifetime {
            reasons.push(DeliveryReason::Deadline);
        }
        if let Some(barrier) = &self.barrier
            && matches!(
                barrier.purpose,
                ControlPurpose::InitialReset | ControlPurpose::Stop
            ) {
                let rejected = frame.feedback.iter().any(|feedback| {
                    if feedback.accepted
                        || frame.tick >= barrier.deadline
                        || feedback.issued.token != self.admission.key.receiver_token
                    {
                        return false;
                    }
                    let index = match feedback.issued.key.part {
                        ControlPart::Cancel => 0,
                        ControlPart::ClearFire => 1,
                        _ => return false,
                    };
                    if feedback.issued.key
                        != self.control(barrier.purpose, feedback.issued.key.part, barrier.revision)
                    {
                        return false;
                    }
                    match barrier.proposals[index] {
                        Some(proposal) => proposal == feedback.issued.proposal,
                        None => {
                            frame.issued.contains(&feedback.issued)
                                && feedback.issued.proposal.0 != 0
                        }
                    }
                });
                if rejected
                    || barrier.acknowledgments.contains(&Some(false))
                    || frame.tick >= barrier.deadline
                {
                    reasons.push(if barrier.purpose == ControlPurpose::InitialReset {
                        DeliveryReason::ResetFailed
                    } else {
                        DeliveryReason::StopFailed
                    });
                }
            }
        reasons.sort_unstable();
        reasons.dedup();
        reasons
    }
    fn close(&mut self, outcome: DeliveryOutcome, reason: DeliveryReason, now: Tick, live: bool) {
        if self.outcome != DeliveryOutcome::Open {
            return;
        }
        self.outcome = outcome;
        self.reason = Some(reason);
        self.ended_at = Some(now);
        self.paused = true;
        self.confirmation = None;
        self.barrier = None;
        self.cleanup = if reason == DeliveryReason::ExternalTransfer {
            CleanupState::AuthorityLost
        } else if live {
            CleanupState::Required
        } else {
            CleanupState::NotRequired
        };
    }
}
impl LedgerDelta {
    /// Called after D1 plans from this delta's coherent demand view. The entire
    /// metadata update is staged on a clone, so capacity/counter errors preserve it.
    pub fn record_deferrals(&mut self, deferrals: &[DeferredDemand]) -> Result<(), DeliveryError> {
        let mut next = self.staged.clone();
        let now = next
            .last_frame
            .as_ref()
            .map(|f| f.tick)
            .ok_or(err(DeliveryReason::StalePlan))?;
        let mut active = std::collections::BTreeSet::new();
        for defer in deferrals {
            if !self.demands.iter().any(|d| d.binding == defer.binding)
                || defer.reasons.is_empty()
                || defer.reasons.windows(2).any(|w| w[0] >= w[1])
            {
                return Err(err(DeliveryReason::StalePlan));
            }
            for reason in &defer.reasons {
                let key = (defer.binding.recipient, defer.binding.mission, *reason);
                if !active.insert(key) {
                    return Err(err(DeliveryReason::StalePlan));
                }
                if let Some(existing) = next.defers.iter_mut().find(|r| {
                    r.recipient == key.0
                        && r.mission == key.1
                        && r.reason == key.2
                        && r.closed_at.is_none()
                }) {
                    if existing.last_tick != now {
                        existing.observations = increment(existing.observations)?;
                        existing.last_tick = now;
                    }
                } else {
                    if next.defers.len() >= MAX_DEFERS {
                        return Err(err(DeliveryReason::CapacityExceeded));
                    }
                    next.defers.push(DeferRecord {
                        recipient: key.0,
                        mission: key.1,
                        reason: key.2,
                        first_tick: now,
                        last_tick: now,
                        observations: 1,
                        closed_at: None,
                    });
                }
            }
        }
        for record in &mut next.defers {
            if record.closed_at.is_none()
                && !active.contains(&(record.recipient, record.mission, record.reason))
            {
                record.closed_at = Some(now);
            }
        }
        self.staged = next;
        Ok(())
    }
}
impl Ledger {
    pub fn defer_records(&self) -> &[DeferRecord] {
        &self.defers
    }
    fn derive_demands(&mut self, frame: &LedgerFrame) -> Result<Vec<DemandView>, DeliveryError> {
        let mut seen = std::collections::BTreeSet::new();
        let mut result = vec![];
        for mission in &frame.missions {
            mission.binding.validate()?;
            if mission.binding.observed_at != frame.tick
                || !seen.insert((mission.binding.recipient, mission.binding.mission))
                || mission.member_values.windows(2).any(|w| w[0].0 >= w[1].0)
                || mission
                    .member_values
                    .iter()
                    .any(|(u, _)| !mission.binding.assigned.contains(u))
            {
                return Err(err(DeliveryReason::StalePlan));
            }
            let mut joined = 0.0_f64;
            let mut unknown = false;
            let mut eligible = vec![];
            for unit in &mission.binding.assigned {
                // Closed failed/aborted members never re-enter J through cleanup.
                let excluded = self.episodes.iter().any(|e| {
                    e.admission.key.unit == *unit
                        && e.admission.binding.recipient == mission.binding.recipient
                        && e.outcome != DeliveryOutcome::Joined
                });
                if excluded {
                    continue;
                }
                eligible.push(*unit);
                match mission
                    .member_values
                    .iter()
                    .find(|(u, _)| u == unit)
                    .map(|(_, v)| v)
                {
                    Some(Fact::Known(value)) if value.is_finite() && *value >= 0.0 => {
                        joined += value;
                        if !joined.is_finite() {
                            return Err(err(DeliveryReason::CounterOverflow));
                        }
                    }
                    Some(Fact::Known(_)) => return Err(err(DeliveryReason::SourceValueInvalid)),
                    Some(value @ Fact::Unknown(_)) => {
                        value.validate()?;
                        unknown = true;
                    }
                    None => unknown = true,
                }
            }
            let p = self.pending_value(mission.binding.recipient, mission.binding.mission)?;
            let gap = (mission.binding.desired_value - joined).max(0.0);
            let effective = (gap - p).max(0.0);
            let index = if let Some(index) = self.demand_ages.iter().position(|a| {
                a.recipient == mission.binding.recipient && a.mission == mission.binding.mission
            }) {
                index
            } else {
                if self.demand_ages.len() >= MAX_DEFERS {
                    return Err(err(DeliveryReason::CapacityExceeded));
                }
                self.demand_ages.push(DemandAge {
                    recipient: mission.binding.recipient,
                    mission: mission.binding.mission,
                    first_unmet: None,
                });
                self.demand_ages.len() - 1
            };
            let age = &mut self.demand_ages[index];
            if !unknown && gap <= VALUE_DUST {
                age.first_unmet = None;
            } else if age.first_unmet.is_none() {
                age.first_unmet = Some(frame.tick);
            }
            let first_unmet = age.first_unmet.unwrap_or(frame.tick);
            let uncertain = || Fact::unknown(vec![DeliveryReason::JoinedValueUnknown]);
            result.push(DemandView {
                binding: mission.binding.clone(),
                joined_value: if unknown {
                    uncertain()
                } else {
                    Fact::Known(joined)
                },
                pending_value: p,
                observed_gap: if unknown {
                    uncertain()
                } else {
                    Fact::Known(if gap <= VALUE_DUST { 0.0 } else { gap })
                },
                effective_demand: if unknown {
                    uncertain()
                } else {
                    Fact::Known(if effective <= VALUE_DUST {
                        0.0
                    } else {
                        effective
                    })
                },
                first_unmet,
                batch_open: self.episodes.iter().any(|e| {
                    e.outcome == DeliveryOutcome::Open
                        && e.admission.binding.recipient == mission.binding.recipient
                        && e.admission.key.mission == mission.binding.mission
                }),
                paused: self.mission_paused(mission.binding.recipient, mission.binding.mission),
                eligible_members: eligible,
            });
        }
        result.sort_by_key(|d| (d.binding.recipient, d.binding.mission));
        Ok(result)
    }
    /// The destination this ledger will require for `key`'s next Move, given the unit's observed position:
    /// the route cursor advanced past every waypoint already within 8 units. Read-only, mirrors `prepare`
    /// so the runtime can qualify exactly that step.
    pub fn next_destination(&self, key: EpisodeKey, position: Point2) -> Option<Point2> {
        let record = self.episodes.iter().find(|e| e.admission.key == key)?;
        let mut cursor = record.waypoint_cursor;
        while cursor + 1 < record.waypoints.len()
            && position.distance(record.waypoints[cursor]) <= 8.0
        {
            cursor += 1;
        }
        record.waypoints.get(cursor).copied()
    }
    /// A changed destination may be searched only after a real current stop
    /// barrier has completed. This query grants no transfer or move authority.
    pub fn requalification_due(&self, key: EpisodeKey, now: Tick, anchor: Point2) -> bool {
        self.episodes.iter().any(|record| {
            record.admission.key == key
                && record.outcome == DeliveryOutcome::Open
                && record.reset_ready
                && record.stopped
                && record.join_stop_ready
                && record.barrier.is_none()
                && now
                    .0
                    .checked_sub(record.last_destination_review.0)
                    .is_some_and(|age| age >= 60)
                && anchor.distance(record.captured_anchor) >= 128.0
        })
    }
    /// Retain ACK correlations for the exact pending reset/stop/cleanup only.
    /// Moves do not grant a barrier transition and need no retained ACK entry.
    pub fn control_pending(&self, control: IssuedControl, now: Tick) -> bool {
        self.episodes.iter().any(|record| {
            record.admission.key == control.key.episode
                && record.admission.key.receiver_token == control.token
                && control.proposal.0 != 0
                && record.barrier.as_ref().is_some_and(|barrier| {
                    let part = match control.key.part {
                        ControlPart::Cancel => 0,
                        ControlPart::ClearFire => 1,
                        ControlPart::Movement => return false,
                    };
                    now < barrier.deadline
                        && control.key.control_revision == barrier.revision
                        && control.key.destination_revision == record.destination_revision
                        && control.key.purpose == barrier.purpose
                        && barrier.proposals[part]
                            .is_none_or(|proposal| proposal == control.proposal)
                        && matches!(
                            control.key.part,
                            ControlPart::Cancel | ControlPart::ClearFire
                        )
                })
        })
    }
    pub fn records(&self) -> &[EpisodeRecord] {
        &self.episodes
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn pending_value(
        &self,
        recipient: crate::PlatoonId,
        mission: crate::MissionKey,
    ) -> Result<f64, DeliveryError> {
        let mut sum = 0.0;
        for record in &self.episodes {
            if record.outcome == DeliveryOutcome::Open
                && record.admission.binding.recipient == recipient
                && record.admission.key.mission == mission
            {
                sum += record.admission.admitted_value;
                if !sum.is_finite() {
                    return Err(err(DeliveryReason::CounterOverflow));
                }
            }
        }
        Ok(sum)
    }
    pub fn mission_paused(&self, recipient: crate::PlatoonId, mission: crate::MissionKey) -> bool {
        self.episodes.iter().any(|r| {
            r.paused
                && r.admission.binding.recipient == recipient
                && r.admission.key.mission == mission
        })
    }
    pub fn summary(&self) -> Result<DeliverySummary, DeliveryError> {
        let mut result = DeliverySummary::default();
        // Episodes are kept in stable EpisodeKey order. Check the complete
        // admitted total independently of outcome bins: two finite bins can
        // overflow when combined, even though each bin alone remains finite.
        let mut admitted_total = 0.0_f64;
        for record in &self.episodes {
            admitted_total += record.admission.admitted_value;
            if !admitted_total.is_finite() {
                return Err(err(DeliveryReason::CounterOverflow));
            }
            result.transfers = increment(result.transfers)?;
            let index = match record.outcome {
                DeliveryOutcome::Open => 0,
                DeliveryOutcome::Joined => 1,
                DeliveryOutcome::LostBeforeJoin => 2,
                DeliveryOutcome::FailedBeforeJoin => 3,
                DeliveryOutcome::AbortedBeforeJoin => 4,
            };
            result.counts[index] = increment(result.counts[index])?;
            result.admitted_values[index] += record.admission.admitted_value;
            if !result.admitted_values[index].is_finite() {
                return Err(err(DeliveryReason::CounterOverflow));
            }
            match record.cleanup {
                CleanupState::NotRequired => (),
                CleanupState::Required => {
                    result.cleanup_required = increment(result.cleanup_required)?
                }
                CleanupState::Pending => {
                    result.cleanup_pending = increment(result.cleanup_pending)?
                }
                CleanupState::CompleteAwaitingParent => {
                    result.cleanup_complete_awaiting_parent =
                        increment(result.cleanup_complete_awaiting_parent)?
                }
                CleanupState::Blocked => {
                    result.cleanup_blocked = increment(result.cleanup_blocked)?
                }
                CleanupState::AuthorityLost => {
                    result.cleanup_authority_lost = increment(result.cleanup_authority_lost)?
                }
            }
        }
        result.pending_value = result.admitted_values[0];
        Ok(result)
    }
    /// Single-use checked delta. Preparation stages every fallible transition.
    pub fn prepare(&self, frame: &LedgerFrame) -> Result<LedgerDelta, DeliveryError> {
        if let Some(previous) = &self.last_frame {
            if previous == frame {
                return Ok(LedgerDelta {
                    base_revision: self.revision,
                    staged: self.clone(),
                    effects: vec![],
                    summary: self.summary()?,
                    ignored_feedback: 0,
                    demands: self.clone().derive_demands(frame)?,
                });
            }
            if frame.tick <= previous.tick {
                return Err(err(DeliveryReason::StalePlan));
            }
        }
        if frame.final_observation && !frame.admissions.is_empty() {
            return Err(err(DeliveryReason::AuthorityInvalid));
        }
        let mut staged = self.clone();
        staged.revision = increment(self.revision)?;
        let mut effects = vec![];
        for admission in &frame.admissions {
            if let Some(existing) = staged
                .episodes
                .iter()
                .find(|e| e.admission.key == admission.key)
            {
                if existing.admission == *admission {
                    continue;
                }
                return Err(err(DeliveryReason::StalePlan));
            }
            if staged.episodes.len() >= MAX_EPISODES {
                return Err(err(DeliveryReason::CapacityExceeded));
            }
            admission.binding.validate()?;
            if admission.key.unit.0 == 0
                || admission.key.receiver_token.owner.0 == 0
                || admission.key.receiver_token.epoch == 0
                || admission.key.mission != admission.binding.mission
                || !admission.binding.live()
                || admission.binding.observed_at != frame.tick
                || admission.transferred_at != frame.tick
                || admission.batch.0 == 0
                || !admission.admitted_value.is_finite()
                || admission.admitted_value <= 0.0
                || !admission.captured_anchor.finite()
                || !admission.guard_origin.finite()
                || admission.waypoints.is_empty()
                || admission.waypoints.iter().any(|p| !p.finite())
                || admission.waypoints.last() != Some(&admission.rendezvous)
                || admission.rendezvous.distance(admission.captured_anchor) > 128.0
                || !admission.rendezvous.finite()
                || !admission.initial_position.finite()
                || !admission.binding.assigned.contains(&admission.key.unit)
                || admission.spatial_anchor.as_ref().is_some_and(|proof| {
                    !valid_spatial_observation(
                        proof,
                        admission.key,
                        &admission.binding,
                        admission.initial_position,
                        admission.captured_anchor,
                    )
                })
                || staged.episodes.iter().any(|e| {
                    e.admission.key.unit == admission.key.unit
                        && e.outcome != DeliveryOutcome::Joined
                })
            {
                return Err(err(DeliveryReason::AuthorityInvalid));
            }
            if staged.episodes.iter().any(|e| {
                e.admission.binding.recipient == admission.binding.recipient
                    && e.admission.key.mission == admission.key.mission
                    && (e.paused
                        || (e.outcome == DeliveryOutcome::Open
                            && (e.admission.batch != admission.batch
                                || e.admission.transferred_at != frame.tick)))
            }) {
                return Err(err(
                    if staged.mission_paused(admission.binding.recipient, admission.key.mission) {
                        DeliveryReason::DeliveryPaused
                    } else {
                        DeliveryReason::OpenBatch
                    },
                ));
            }
            if staged.episodes.iter().any(|e| {
                e.admission.batch == admission.batch
                    && (e.admission.binding.recipient != admission.binding.recipient
                        || e.admission.key.mission != admission.key.mission)
            }) || staged
                .episodes
                .iter()
                .filter(|e| e.admission.batch == admission.batch)
                .count()
                >= MAX_BATCH_UNITS
            {
                return Err(err(DeliveryReason::CapacityExceeded));
            }
            let lifetime = Tick(
                frame
                    .tick
                    .0
                    .checked_add(900)
                    .ok_or(err(DeliveryReason::CounterOverflow))?,
            );
            staged.episodes.push(EpisodeRecord {
                admission: admission.clone(),
                outcome: DeliveryOutcome::Open,
                reason: None,
                terminal_context: vec![],
                cleanup: CleanupState::NotRequired,
                joined_at: None,
                ended_at: None,
                observed_value: None,
                paused: false,
                reset_ready: false,
                reset_ready_at: None,
                stopped: false,
                join_stop_ready: false,
                control_revision: 0,
                destination_revision: 0,
                captured_anchor: admission.captured_anchor,
                rendezvous: admission.rendezvous,
                waypoints: admission.waypoints.clone(),
                waypoint_cursor: 0,
                last_destination_review: frame.tick,
                last_route_rebuild: frame.tick,
                replans: 0,
                barrier: None,
                confirmation: None,
                joined_anchor_confirmation: None,
                progress: (admission.initial_position, frame.tick),
                turn: None,
                lifetime,
            });
        }
        staged.episodes.sort_by_key(|e| key_order(e.admission.key));
        let mut observation_keys = std::collections::BTreeSet::new();
        for obs in &frame.observations {
            if obs.heading.is_some_and(|h| !h.is_finite()) {
                return Err(err(DeliveryReason::MovementFactsUnknown));
            }
            if !observation_keys.insert(key_order(obs.key))
                || !staged.episodes.iter().any(|e| e.admission.key == obs.key)
            {
                return Err(err(DeliveryReason::StalePlan));
            }
            if let Some(binding) = &obs.binding {
                binding.validate()?;
                if binding.observed_at != frame.tick {
                    return Err(err(DeliveryReason::StalePlan));
                }
            }
            if let OwnDeliveryFact::Alive {
                position,
                observed_value,
                ..
            } = obs.own
                && (!position.finite() || observed_value.is_some_and(|v| !v.is_finite() || v < 0.0)) {
                    return Err(err(DeliveryReason::SourceValueInvalid));
                }
        }
        let mut issued_ids = std::collections::BTreeMap::new();
        for record in &staged.episodes {
            if let Some(barrier) = &record.barrier {
                for (index, proposal) in barrier.proposals.iter().enumerate() {
                    if let Some(proposal) = proposal {
                        issued_ids.insert(
                            *proposal,
                            record.control(
                                barrier.purpose,
                                if index == 0 {
                                    ControlPart::Cancel
                                } else {
                                    ControlPart::ClearFire
                                },
                                barrier.revision,
                            ),
                        );
                    }
                }
            }
        }
        for issued in &frame.issued {
            if issued.proposal.0 == 0 {
                return Err(err(DeliveryReason::StalePlan));
            }
            if issued_ids
                .insert(issued.proposal, issued.key)
                .is_some_and(|previous| previous != issued.key)
            {
                return Err(err(DeliveryReason::StalePlan));
            }
        }
        let mut ignored = u64::try_from(
            frame
                .feedback
                .iter()
                .filter(|f| {
                    !staged
                        .episodes
                        .iter()
                        .any(|e| e.admission.key == f.issued.key.episode)
                })
                .count(),
        )
        .map_err(|_| err(DeliveryReason::CounterOverflow))?;
        let mut closure_facts = Vec::new();
        for record in &mut staged.episodes {
            let obs = frame
                .observations
                .iter()
                .find(|o| o.key == record.admission.key);
            let alive = obs.is_some_and(|o| matches!(o.own, OwnDeliveryFact::Alive { .. }));
            let active =
                obs.is_some_and(|o| matches!(o.own, OwnDeliveryFact::Alive { active: true, .. }));
            let token_matches = obs.is_some_and(|o| {
                o.current_token == Some(record.admission.key.receiver_token)
                    && o.binding.as_ref().is_some_and(|b| {
                        b.recipient == record.admission.binding.recipient
                            && b.assigned.contains(&record.admission.key.unit)
                    })
            });
            if record.outcome == DeliveryOutcome::Open {
                closure_facts.push((
                    record.admission.key,
                    record.terminal_facts(frame, obs, token_matches),
                ));
            }
            // Terminal precedence: authoritative death before mission/authority aborts.
            if obs.is_some_and(|o| o.own == OwnDeliveryFact::Destroyed) {
                record.close(
                    DeliveryOutcome::LostBeforeJoin,
                    DeliveryReason::LostBeforeJoin,
                    frame.tick,
                    false,
                );
            } else if obs.is_none() {
                record.close(
                    DeliveryOutcome::FailedBeforeJoin,
                    DeliveryReason::OwnObservationUnavailable,
                    frame.tick,
                    true,
                );
            } else if !token_matches {
                record.turn = None;
                record.close(
                    DeliveryOutcome::AbortedBeforeJoin,
                    DeliveryReason::ExternalTransfer,
                    frame.tick,
                    alive,
                );
                if record.cleanup != CleanupState::NotRequired {
                    record.cleanup = CleanupState::AuthorityLost;
                    record.barrier = None;
                }
            } else if record.outcome == DeliveryOutcome::Open {
                let binding = obs
                    .and_then(|o| o.binding.as_ref())
                    .ok_or(err(DeliveryReason::AuthorityUnknown))?;
                let reason = if binding.mission != record.admission.key.mission {
                    Some(DeliveryReason::MissionRevised)
                } else if binding.roster_revision != record.admission.binding.roster_revision {
                    Some(DeliveryReason::RosterRevised)
                } else if !binding.active {
                    Some(DeliveryReason::MissionTerminal)
                } else if frame.tick >= binding.expires {
                    Some(DeliveryReason::Expiry)
                } else if frame.tick >= binding.deadline || frame.tick >= record.lifetime {
                    Some(DeliveryReason::Deadline)
                } else {
                    None
                };
                let reason = reason.or_else(|| {
                    // Unavailable own evidence cannot supply a movement guard.
                    // Preserve its explicit unavailable outcome below instead
                    // of relabeling that absence as an authority failure.
                    alive
                        .then(|| {
                            record.authority_reason(
                                obs.expect("token check requires observation"),
                                binding,
                                frame.tick,
                            )
                        })
                        .flatten()
                });
                if let Some(reason) = reason {
                    record.close(
                        DeliveryOutcome::AbortedBeforeJoin,
                        reason,
                        frame.tick,
                        alive,
                    );
                } else if !alive {
                    record.close(
                        DeliveryOutcome::FailedBeforeJoin,
                        DeliveryReason::OwnObservationUnavailable,
                        frame.tick,
                        true,
                    );
                } else if !active {
                    record.close(
                        DeliveryOutcome::FailedBeforeJoin,
                        DeliveryReason::LiveInactive,
                        frame.tick,
                        true,
                    );
                }
            }
            // Binding receipt precedes feedback; stale/unissued ACK never grants readiness.
            for issued in frame
                .issued
                .iter()
                .filter(|i| i.key.episode == record.admission.key)
            {
                let Some(barrier) = &mut record.barrier else {
                    continue;
                };
                let index = match issued.key.part {
                    ControlPart::Cancel => 0,
                    ControlPart::ClearFire => 1,
                    _ => continue,
                };
                if issued.key.purpose != barrier.purpose
                    || issued.key.control_revision != barrier.revision
                    || issued.key.destination_revision != record.destination_revision
                    || issued.token != record.admission.key.receiver_token
                    || issued.proposal.0 == 0
                {
                    continue;
                }
                if barrier.proposals[index].is_some_and(|p| p != issued.proposal) {
                    return Err(err(DeliveryReason::StalePlan));
                }
                barrier.proposals[index] = Some(issued.proposal);
            }
            for feedback in frame
                .feedback
                .iter()
                .filter(|f| f.issued.key.episode == record.admission.key)
            {
                let Some(barrier) = &mut record.barrier else {
                    ignored = increment(ignored)?;
                    continue;
                };
                let index = match feedback.issued.key.part {
                    ControlPart::Cancel => 0,
                    ControlPart::ClearFire => 1,
                    _ => {
                        ignored = increment(ignored)?;
                        continue;
                    }
                };
                if feedback.issued.key.purpose != barrier.purpose
                    || feedback.issued.key.control_revision != barrier.revision
                    || feedback.issued.key.destination_revision != record.destination_revision
                    || feedback.issued.token != record.admission.key.receiver_token
                    || barrier.proposals[index] != Some(feedback.issued.proposal)
                    || frame.tick >= barrier.deadline
                {
                    ignored = increment(ignored)?;
                    continue;
                }
                if barrier.acknowledgments[index].is_some_and(|a| a != feedback.accepted) {
                    return Err(err(DeliveryReason::StalePlan));
                }
                barrier.acknowledgments[index] = Some(feedback.accepted);
            }
            if let Some(barrier) = &record.barrier {
                let failed = barrier.acknowledgments.contains(&Some(false))
                    || frame.tick >= barrier.deadline;
                let complete = barrier.acknowledgments == [Some(true); 2];
                let purpose = barrier.purpose;
                if failed {
                    record.barrier = None;
                    if purpose == ControlPurpose::Cleanup {
                        record.cleanup = CleanupState::Blocked;
                    } else {
                        record.close(
                            DeliveryOutcome::FailedBeforeJoin,
                            if purpose == ControlPurpose::InitialReset {
                                DeliveryReason::ResetFailed
                            } else {
                                DeliveryReason::StopFailed
                            },
                            frame.tick,
                            alive,
                        );
                    }
                } else if complete {
                    record.barrier = None;
                    record.stopped = true;
                    if purpose == ControlPurpose::Stop {
                        record.join_stop_ready = true;
                    }
                    if purpose == ControlPurpose::InitialReset {
                        record.reset_ready = true;
                        record.reset_ready_at = Some(frame.tick);
                    }
                    if purpose == ControlPurpose::Cleanup {
                        record.cleanup = CleanupState::CompleteAwaitingParent;
                    }
                }
            }
            if record.outcome != DeliveryOutcome::Open {
                if record.cleanup == CleanupState::Required
                    && token_matches
                    && active
                    && !frame.final_observation
                {
                    record.barrier(ControlPurpose::Cleanup, frame.tick, &mut effects)?;
                    record.cleanup = CleanupState::Pending;
                }
                continue;
            }
            let obs = obs.ok_or(err(DeliveryReason::OwnObservationUnavailable))?;
            if let OwnDeliveryFact::Alive { observed_value, .. } = obs.own {
                record.observed_value = observed_value;
            }
            if !record.reset_ready {
                if record.barrier.is_none() && !frame.final_observation {
                    record.barrier(ControlPurpose::InitialReset, frame.tick, &mut effects)?;
                }
                continue;
            }
            if record.barrier.is_some() {
                continue;
            }
            let OwnDeliveryFact::Alive { position, .. } = obs.own else {
                continue;
            };
            let Some(anchor) = obs.anchor.filter(|p| p.finite()) else {
                record.close(
                    DeliveryOutcome::FailedBeforeJoin,
                    DeliveryReason::NoObservableAnchor,
                    frame.tick,
                    true,
                );
                continue;
            };
            if record.admission.spatial_anchor.is_some() != obs.spatial_anchor.is_some()
                || obs.spatial_anchor.as_ref().is_some_and(|proof| {
                    !obs.binding.as_ref().is_some_and(|binding| {
                        valid_spatial_observation(proof, obs.key, binding, position, anchor)
                    })
                })
            {
                return Err(err(DeliveryReason::AuthorityInvalid));
            }
            if position.distance(record.progress.0) >= 8.0 {
                record.progress = (position, frame.tick);
            }
            record.observe_turn(position, obs.heading, frame.tick);
            if position.distance(anchor) > 128.0 && frame.tick.0 - record.progress_at().0 >= 90 {
                record.close(
                    DeliveryOutcome::FailedBeforeJoin,
                    DeliveryReason::ProgressBlocked,
                    frame.tick,
                    true,
                );
                continue;
            }
            let review_due = frame.tick.0 - record.last_destination_review.0 >= 60;
            let destination_changed = anchor.distance(record.captured_anchor) >= 128.0;
            if review_due && destination_changed && (!record.stopped || !record.join_stop_ready) {
                if !frame.final_observation {
                    record.barrier(ControlPurpose::Stop, frame.tick, &mut effects)?;
                }
                continue;
            }
            if let Some(candidate) = &obs.requalification {
                candidate.validate()?;
                if !record.stopped
                    || !record.join_stop_ready
                    || !review_due
                    || candidate.unit != record.admission.key.unit
                    || candidate.source_token != record.admission.key.receiver_token
                    || candidate.recipient
                        != *obs
                            .binding
                            .as_ref()
                            .ok_or(err(DeliveryReason::AuthorityUnknown))?
                    || candidate.authority.guard_origin != record.admission.guard_origin
                    || candidate.anchor != anchor
                    || candidate.anchor_member
                        != obs.spatial_anchor.as_ref().map(|proof| proof.member.unit)
                {
                    return Err(err(DeliveryReason::StalePlan));
                }
                if candidate.rendezvous != record.rendezvous {
                    if record.replans >= 2 {
                        record.close(
                            DeliveryOutcome::FailedBeforeJoin,
                            DeliveryReason::ReplanLimit,
                            frame.tick,
                            true,
                        );
                        continue;
                    }
                    if !destination_changed {
                        return Err(err(DeliveryReason::AuthorityInvalid));
                    }
                    record.destination_revision = increment(record.destination_revision)?;
                    record.replans = record
                        .replans
                        .checked_add(1)
                        .ok_or(err(DeliveryReason::CounterOverflow))?;
                    record.captured_anchor = anchor;
                    record.rendezvous = candidate.rendezvous;
                    record.last_destination_review = frame.tick;
                    record.progress = (position, frame.tick);
                } else if frame.tick.0 - record.last_route_rebuild.0 < 60 {
                    return Err(err(DeliveryReason::StalePlan));
                }
                if destination_changed {
                    record.captured_anchor = anchor;
                    record.last_destination_review = frame.tick;
                }
                record.waypoints = candidate.waypoints.clone();
                record.turn = None;
                record.waypoint_cursor = 0;
                record.last_route_rebuild = frame.tick;
                record.confirmation = None;
            } else if review_due && destination_changed {
                // Remain stopped; a current, completely qualified replacement
                // is required. Old anchor/route evidence cannot be refreshed.
                continue;
            }
            if position.distance(anchor) <= 128.0 {
                if !record.stopped || !record.join_stop_ready {
                    if !frame.final_observation {
                        record.barrier(ControlPurpose::Stop, frame.tick, &mut effects)?;
                    }
                    continue;
                }
                if let Some((first, first_anchor)) = &record.confirmation {
                    if frame
                        .tick
                        .0
                        .checked_sub(first.0)
                        .is_some_and(|ticks| ticks >= 15)
                    {
                        record.outcome = DeliveryOutcome::Joined;
                        record.joined_at = Some(frame.tick);
                        record.ended_at = Some(frame.tick);
                        record.joined_anchor_confirmation =
                            first_anchor.clone().zip(obs.spatial_anchor.clone()).map(
                                |(start, end)| [start, end],
                            );
                        record.confirmation = None;
                    }
                } else {
                    record.confirmation = Some((frame.tick, obs.spatial_anchor.clone()));
                }
                continue;
            }
            record.confirmation = None;
            if position.distance(record.progress.0) >= 8.0 {
                record.progress = (position, frame.tick);
            }
            if frame.tick.0 - record.progress_at().0 >= 90 {
                record.close(
                    DeliveryOutcome::FailedBeforeJoin,
                    DeliveryReason::ProgressBlocked,
                    frame.tick,
                    true,
                );
                continue;
            }
            if obs.step_blocker.is_some() {
                if !record.stopped && !frame.final_observation {
                    record.barrier(ControlPurpose::Stop, frame.tick, &mut effects)?;
                }
                continue;
            }
            let Some(step) = &obs.step else {
                if !record.stopped && !frame.final_observation {
                    record.barrier(ControlPurpose::Stop, frame.tick, &mut effects)?;
                }
                continue;
            };
            while record.waypoint_cursor + 1 < record.waypoints.len()
                && position.distance(record.waypoints[record.waypoint_cursor]) <= 8.0
            {
                record.waypoint_cursor += 1;
            }
            if step.destination != record.waypoints[record.waypoint_cursor]
                || step.authority.guard_origin != record.admission.guard_origin
            {
                return Err(err(DeliveryReason::AuthorityInvalid));
            }
            if obs.authority != Fact::Known(step.authority.clone())
                || step.authority.unit != record.admission.key.unit
                || step.authority.token != record.admission.key.receiver_token
                || step.authority.observed_at != frame.tick
                || step.authority.binding.mission != record.admission.key.mission
                || step.authority.binding.roster_revision
                    != record.admission.binding.roster_revision
                || step.authority.binding.recipient != record.admission.binding.recipient
                || step.from != position
            {
                return Err(err(DeliveryReason::StalePlan));
            }
            if frame.final_observation {
                continue;
            }
            let revision = increment(record.control_revision)?;
            let binding = obs
                .binding
                .as_ref()
                .ok_or(err(DeliveryReason::AuthorityUnknown))?;
            let valid_until = Tick(
                frame
                    .tick
                    .0
                    .checked_add(15)
                    .ok_or(err(DeliveryReason::CounterOverflow))?
                    .min(binding.expires.0)
                    .min(binding.deadline.0)
                    .min(record.lifetime.0),
            );
            record.control_revision = revision;
            record.stopped = false;
            record.join_stop_ready = false;
            effects.push(DeliveryEffect::Move {
                key: record.control(ControlPurpose::Move, ControlPart::Movement, revision),
                token: record.admission.key.receiver_token,
                destination: step.destination,
                valid_until,
            });
        }
        // Capture only this closure tick; later observations and exact repeated
        // frames cannot rewrite sticky outcome diagnostics. Primary precedence
        // stays in the transition code above, independent of enum display order.
        for record in &mut staged.episodes {
            if record.ended_at == Some(frame.tick) && record.outcome != DeliveryOutcome::Joined
                && let Some((_, facts)) = closure_facts
                    .iter()
                    .find(|(key, _)| *key == record.admission.key)
                {
                    record.terminal_context = facts
                        .iter()
                        .copied()
                        .filter(|reason| Some(*reason) != record.reason)
                        .collect();
                }
        }
        // Later in-loop failures need cleanup in this same observation, too.
        for record in &mut staged.episodes {
            if record.cleanup != CleanupState::Required || frame.final_observation {
                continue;
            }
            let Some(obs) = frame
                .observations
                .iter()
                .find(|o| o.key == record.admission.key)
            else {
                continue;
            };
            if obs.current_token == Some(record.admission.key.receiver_token)
                && obs.binding.as_ref().is_some_and(|b| {
                    b.recipient == record.admission.binding.recipient
                        && b.assigned.contains(&record.admission.key.unit)
                })
                && matches!(obs.own, OwnDeliveryFact::Alive { active: true, .. })
            {
                record.barrier(ControlPurpose::Cleanup, frame.tick, &mut effects)?;
                record.cleanup = CleanupState::Pending;
            }
        }
        let demands = staged.derive_demands(frame)?;
        staged.last_frame = Some(frame.clone());
        let summary = staged.summary()?;
        Ok(LedgerDelta {
            base_revision: self.revision,
            staged,
            effects,
            summary,
            ignored_feedback: ignored,
            demands,
        })
    }
    /// Revalidate before the authoritative owner's joint commit. A stale delta
    /// refuses without mutation; after this check no ledger transition can fail.
    pub fn validate_delta(&self, delta: &LedgerDelta) -> Result<(), DeliveryError> {
        if delta.base_revision != self.revision {
            Err(err(DeliveryReason::StalePlan))
        } else {
            Ok(())
        }
    }
    pub fn commit(&mut self, delta: LedgerDelta) -> Result<(), DeliveryError> {
        self.validate_delta(&delta)?;
        *self = delta.staged;
        Ok(())
    }
}
