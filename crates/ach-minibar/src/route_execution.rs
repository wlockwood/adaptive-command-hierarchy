//! Capture-only correlation of route selections with native acceptance and observed own motion (ACH-1220).
//!
//! A compact route selection says what the navigator chose and, through `final_issued`, that the core host authorized
//! a proposal. It does not say the engine accepted the order, applied it, or that the unit moved. This recorder joins
//! those facts without changing any of them:
//! * the selection and its exact identity (selection id, unit, owner, epoch, mission id and revision, proposal id);
//! * core authorization (`final_issued`) and the native command sequence the adapter assigned to that proposal;
//! * the engine's answer for that proposal (accepted, rejected, or still pending), keyed by side and proposal id;
//! * what became of the order (superseded by a later selection, canceled, a token or mission change, the unit gone);
//! * consecutive own poses after acceptance. A pose pair counts only for adjacent ticks; a gap is counted, never
//!   bridged. A desired velocity, an order, or a command acknowledgment is never displacement.
//!
//! It records what happened and infers nothing: a sample is not proof the complete route executed, an unobserved
//! cause (a peer hold, a physical block) stays unavailable, and a result that matches no row is counted, not
//! guessed. Rows and samples are bounded and truncation is disclosed. It reads no enemy or hidden state and is never
//! an input to observations, rewards, controllers or the RNG.
use crate::compact_route_selections;
use ach_core::{ActorSnapshot, CommandResult, CoreCommand, DecisionRecord, Point2, ProposalId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const EXECUTION_SCHEMA: &str = "ach-route-execution-capture-v1";
/// Selection rows retained per trace. Further selections are counted in `dropped_rows`, never silently lost.
pub const MAX_ROWS: usize = 256;
pub const HEAD_SAMPLES: usize = 8;
pub const TAIL_SAMPLES: usize = 8;
/// Serialized size bound for the whole trace; rows are dropped from the end (and counted) beyond it.
pub const MAX_TRACE_BYTES: usize = 1 << 20;
/// Two poses closer than this are the same place (a zero step).
pub const ZERO_STEP: f32 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseSample {
    pub tick: u64,
    pub x: f32,
    pub z: f32,
}

/// Core authorization of the selection's proposal. `NotIssued` covers every reason the final host did not release it
/// this tick (suppressed duplicate, authority refusal, deferral); the reason is not recorded because it is not known.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum OrderAuthorization {
    NotIssued,
    Issued {
        proposal_id: u64,
        tick: u64,
        owner: u64,
        epoch: u64,
        destination: Option<Point2>,
        /// The adapter's native command sequence for this proposal, if the adapter had assigned one.
        native_sequence: Option<u64>,
    },
}

/// The engine's answer for the proposal. Only the FIRST answer counts; later ones are tallied separately.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum NativeReceipt {
    /// Nothing issued, so there is nothing to acknowledge.
    NotApplicable,
    /// Issued and not yet answered.
    Pending,
    Accepted {
        tick: u64,
    },
    Rejected {
        tick: u64,
        reason: Option<String>,
    },
}

/// What became of the order. `Active` means nothing has ended it yet, not that it is executing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum Fate {
    Active,
    /// A later selection for the same unit replaced it.
    SupersededBySelection {
        selection_id: u64,
        tick: u64,
    },
    /// Another movement proposal (not a route selection) replaced it.
    SupersededByProposal {
        proposal_id: u64,
        tick: u64,
    },
    Canceled {
        proposal_id: u64,
        tick: u64,
    },
    /// The unit's ownership token is no longer the one the order was issued under.
    TokenChanged {
        owner: u64,
        epoch: u64,
        tick: u64,
    },
    /// The mission revision the order was issued under is no longer current.
    MissionRevised {
        revision: u64,
        tick: u64,
    },
    MissionChanged {
        mission_id: Option<u64>,
        revision: Option<u64>,
        tick: u64,
    },
    /// Passive capture could not retain another unanswered replacement. No further motion is attributed.
    CaptureLimit {
        tick: u64,
    },
    /// The unit is absent or dead in an own snapshot.
    UnitMissing {
        tick: u64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// The own pose at the tick the order was issued, before any acknowledgment.
    pub issue_pose: Option<PoseSample>,
    /// Adjacent-tick pose pairs observed after acceptance.
    pub consecutive_pairs: u32,
    /// Pairs whose displacement was below `ZERO_STEP`.
    pub zero_steps: u32,
    /// Snapshots whose tick was not the successor of the previous sample; never bridged.
    pub gaps: u32,
    /// Sum of adjacent-pair displacements. Not the route length and not a completion claim.
    pub path_length: f32,
    pub max_step: f32,
    pub first: Option<PoseSample>,
    pub last: Option<PoseSample>,
    /// Straight-line displacement from `first` to `last`.
    pub net_displacement: Option<f32>,
    pub head: Vec<PoseSample>,
    pub tail: Vec<PoseSample>,
    /// Samples that fit neither `head` nor `tail`.
    pub omitted_samples: u32,
}

/// One row per route selection, with its identity copied exactly from the selection record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteExecutionRow {
    pub side: u8,
    pub selection_id: u64,
    pub unit: u64,
    pub selection_tick: u64,
    pub mission_key: u64,
    pub mission_id: Option<u64>,
    pub mission_revision: Option<u64>,
    pub owner: u64,
    pub epoch: u64,
    pub refresh_index: u32,
    pub applied_action: Option<usize>,
    /// `applied`, `fallback_this_refresh`, `ended` or `unpinned`, exactly as selected (forced arms stay visible).
    pub pin_status: String,
    pub navigator_proposal_id: Option<u64>,
    pub proposed_waypoint: Option<Point2>,
    pub authorization: OrderAuthorization,
    pub native: NativeReceipt,
    pub fate: Fate,
    pub motion: Motion,
    /// Identical answers delivered again.
    pub duplicate_acks: u32,
    /// A different answer for an already-answered proposal; the first answer is kept.
    pub conflicting_acks: u32,
    /// An answer that arrived after the order had already ended.
    pub late_acks: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteExecutionTrace {
    pub schema: String,
    pub rows: Vec<RouteExecutionRow>,
    pub row_limit: usize,
    /// Selections that did not fit the row bound, plus rows dropped to respect the byte bound.
    pub dropped_rows: u64,
    pub selections_seen: u64,
    /// Native results that matched no issued route proposal for that side (wrong side, other commands, unknown id).
    pub unmatched_native_results: u64,
}

#[derive(Default)]
pub struct RouteExecutionRecorder {
    rows: Vec<RouteExecutionRow>,
    index: BTreeMap<(u8, u64), usize>,
    proposals: BTreeMap<(u8, u64), usize>,
    pending_effects: BTreeMap<(u8, u64), Vec<(usize, Fate)>>,
    last_native_tick: BTreeMap<u8, u64>,
    last_poses: BTreeMap<u8, (u64, BTreeMap<u64, Point2>)>,
    dropped_rows: u64,
    selections_seen: u64,
    unmatched: u64,
}

impl RouteExecutionRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call with each own snapshot BEFORE the controller polls, so the issue-tick pose is known when the row is made.
    pub fn on_snapshot(&mut self, side: u8, snapshot: &ActorSnapshot) {
        if snapshot.side != side {
            return;
        }
        let poses: BTreeMap<u64, Point2> = snapshot
            .units
            .iter()
            .filter(|u| u.health > 0.0 && u.position.finite())
            .map(|u| (u.id.0, u.position))
            .collect();
        let tick = snapshot.tick.0;
        let rows: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row.side == side && matches!(row.authorization, OrderAuthorization::Issued { .. })
            })
            .map(|(idx, _)| idx)
            .collect();
        for idx in rows {
            let row = &mut self.rows[idx];
            if row.fate != Fate::Active {
                continue;
            }
            match poses.get(&row.unit) {
                None => row.fate = Fate::UnitMissing { tick },
                // Motion is observed only after the engine accepted the order, from that tick on.
                Some(at) => {
                    if let NativeReceipt::Accepted { tick: accepted } = row.native
                        && tick >= accepted
                    {
                        sample(&mut row.motion, tick, *at);
                    }
                }
            }
        }
        self.last_poses.insert(side, (tick, poses));
    }

    /// Call after the controller step with its decision record. `native_sequence` is the adapter's command sequence
    /// lookup (`PendingActions::sequence_for_proposal`).
    pub fn on_decision(
        &mut self,
        side: u8,
        record: &DecisionRecord,
        native_sequence: &dyn Fn(ProposalId) -> Option<u64>,
    ) {
        if record.side != side {
            return;
        }
        let tick = record.tick.0;
        let selections = compact_route_selections(record);
        let answered: BTreeSet<u64> = self
            .proposals
            .iter()
            .filter_map(|((s, proposal), idx)| {
                (*s == side && self.rows[*idx].native != NativeReceipt::Pending)
                    .then_some(*proposal)
            })
            .collect();
        // End orders that something else ended, before this record's own selections are registered.
        let active: Vec<(u64, usize)> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row.side == side && matches!(row.authorization, OrderAuthorization::Issued { .. })
            })
            .map(|(idx, row)| (row.unit, idx))
            .collect();
        for (unit, idx) in active {
            if self.rows[idx].fate != Fate::Active {
                continue;
            }
            let row = &mut self.rows[idx];
            if let Some(own) = record.ownership.iter().find(|o| o.unit.0 == unit)
                && (own.owner.0 != row.owner || own.epoch != row.epoch)
            {
                row.fate = Fate::TokenChanged {
                    owner: own.owner.0,
                    epoch: own.epoch,
                    tick,
                };
                continue;
            }
            let current_mission = record
                .mission
                .as_ref()
                .map(|m| (m.id.0, u64::from(m.revision)));
            if current_mission.map(|m| m.0) != row.mission_id {
                row.fate = Fate::MissionChanged {
                    mission_id: current_mission.map(|m| m.0),
                    revision: current_mission.map(|m| m.1),
                    tick,
                };
                continue;
            }
            if let Some((_, revision)) = current_mission
                && Some(revision) != row.mission_revision
            {
                row.fate = Fate::MissionRevised { revision, tick };
                continue;
            }
            let own_proposal = match row.authorization {
                OrderAuthorization::Issued { proposal_id, .. } => proposal_id,
                OrderAuthorization::NotIssued => continue,
            };
            for proposal in record.issued.iter().filter(|p| p.command.unit().0 == unit) {
                if proposal.id.0 == own_proposal {
                    continue;
                }
                if answered.contains(&proposal.id.0) {
                    continue; // a repeated, already-answered route proposal is not a fresh replacement
                }
                let effect = match proposal.command {
                    CoreCommand::CancelOrders { .. } => Some(Fate::Canceled {
                        proposal_id: proposal.id.0,
                        tick,
                    }),
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        ..
                    } => Some(
                        match selections
                            .iter()
                            .find(|s| s.final_issued.as_ref().is_some_and(|p| p.id == proposal.id))
                        {
                            Some(s) => Fate::SupersededBySelection {
                                selection_id: s.selection.selection_id,
                                tick,
                            },
                            None => Fate::SupersededByProposal {
                                proposal_id: proposal.id.0,
                                tick,
                            },
                        },
                    ),
                    _ => None,
                };
                if let Some(effect) = effect {
                    if self.pending_effects.len() >= MAX_ROWS
                        && !self.pending_effects.contains_key(&(side, proposal.id.0))
                    {
                        row.fate = Fate::CaptureLimit { tick };
                    } else {
                        let effects = self
                            .pending_effects
                            .entry((side, proposal.id.0))
                            .or_default();
                        if !effects.iter().any(|(target, _)| *target == idx) {
                            effects.push((idx, effect));
                        }
                    }
                }
            }
        }
        for compact in selections {
            let sel = &compact.selection;
            self.selections_seen += 1;
            if self.index.contains_key(&(side, sel.selection_id)) {
                continue; // the same selection delivered again
            }
            if self.rows.len() >= MAX_ROWS {
                self.dropped_rows += 1;
                continue;
            }
            let authorization = match &compact.final_issued {
                Some(p) => OrderAuthorization::Issued {
                    proposal_id: p.id.0,
                    tick,
                    owner: p.owner.0,
                    epoch: p.epoch,
                    destination: match p.command {
                        CoreCommand::CombatIntent { destination, .. } => destination,
                        _ => None,
                    },
                    native_sequence: native_sequence(p.id),
                },
                None => OrderAuthorization::NotIssued,
            };
            let issued = matches!(authorization, OrderAuthorization::Issued { .. });
            let mut row = RouteExecutionRow {
                side,
                selection_id: sel.selection_id,
                unit: sel.unit,
                selection_tick: sel.tick,
                mission_key: sel.mission_key,
                mission_id: sel.mission_id,
                mission_revision: sel.mission_revision,
                owner: sel.owner,
                epoch: sel.epoch,
                refresh_index: sel.refresh_index,
                applied_action: sel.applied_action,
                pin_status: sel.pin_status.clone(),
                navigator_proposal_id: sel.proposal_id,
                proposed_waypoint: sel.proposed_waypoint,
                authorization,
                native: if issued {
                    NativeReceipt::Pending
                } else {
                    NativeReceipt::NotApplicable
                },
                fate: Fate::Active,
                motion: Motion::default(),
                duplicate_acks: 0,
                conflicting_acks: 0,
                late_acks: 0,
            };
            if let Some((at, poses)) = self.last_poses.get(&side)
                && *at == tick
                && let Some(pose) = poses.get(&sel.unit)
            {
                row.motion.issue_pose = Some(PoseSample {
                    tick,
                    x: pose.x,
                    z: pose.z,
                });
            }
            let idx = self.rows.len();
            if let OrderAuthorization::Issued { proposal_id, .. } = &row.authorization {
                self.proposals.insert((side, *proposal_id), idx);
            }
            self.index.insert((side, sel.selection_id), idx);
            self.rows.push(row);
        }
    }

    /// Call with the engine's answers for this side after each native step.
    pub fn on_native_results(&mut self, side: u8, tick: u64, results: &[CommandResult]) {
        if self
            .last_native_tick
            .get(&side)
            .is_some_and(|last| tick < *last)
        {
            self.unmatched += results.len() as u64;
            return;
        }
        self.last_native_tick.insert(side, tick);
        for result in results {
            let own_row = self.proposals.get(&(side, result.proposal.0)).copied();
            if own_row.is_some_and(|idx| self.rows[idx].selection_tick > tick) {
                self.unmatched += 1;
                continue;
            }
            if self
                .pending_effects
                .get(&(side, result.proposal.0))
                .is_some_and(|effects| {
                    effects.iter().any(|(_, fate)| match fate {
                        Fate::Canceled { tick: issued, .. }
                        | Fate::SupersededByProposal { tick: issued, .. }
                        | Fate::SupersededBySelection { tick: issued, .. } => tick < *issued,
                        _ => false,
                    })
                })
            {
                self.unmatched += 1;
                continue;
            }
            if let Some(effects) = self.pending_effects.remove(&(side, result.proposal.0)) {
                if result.accepted {
                    for (idx, mut fate) in effects {
                        if self.rows[idx].fate == Fate::Active {
                            match &mut fate {
                                Fate::Canceled { tick: at, .. }
                                | Fate::SupersededByProposal { tick: at, .. }
                                | Fate::SupersededBySelection { tick: at, .. } => *at = tick,
                                _ => unreachable!(),
                            }
                            self.rows[idx].fate = fate;
                        }
                    }
                }
            }
            let Some(&idx) = self.proposals.get(&(side, result.proposal.0)) else {
                self.unmatched += 1;
                continue;
            };
            let row = &mut self.rows[idx];
            let late = row.fate != Fate::Active;
            row.late_acks += u32::from(late);
            match &row.native {
                NativeReceipt::Pending => {
                    row.native = if result.accepted {
                        NativeReceipt::Accepted { tick }
                    } else {
                        NativeReceipt::Rejected {
                            tick,
                            reason: result.reason.clone(),
                        }
                    };
                }
                NativeReceipt::Accepted { .. } | NativeReceipt::NotApplicable => {
                    if matches!(row.native, NativeReceipt::Accepted { .. }) && result.accepted {
                        row.duplicate_acks += 1;
                    } else {
                        row.conflicting_acks += 1;
                    }
                }
                NativeReceipt::Rejected { .. } => {
                    if result.accepted {
                        row.conflicting_acks += 1;
                    } else {
                        row.duplicate_acks += 1;
                    }
                }
            }
        }
    }

    pub fn finish(self) -> RouteExecutionTrace {
        let mut trace = RouteExecutionTrace {
            schema: EXECUTION_SCHEMA.into(),
            rows: self.rows,
            row_limit: MAX_ROWS,
            dropped_rows: self.dropped_rows,
            selections_seen: self.selections_seen,
            unmatched_native_results: self.unmatched,
        };
        for row in &mut trace.rows {
            let motion = &mut row.motion;
            motion.net_displacement = match (motion.first, motion.last) {
                (Some(a), Some(b)) => Some(((b.x - a.x).powi(2) + (b.z - a.z).powi(2)).sqrt()),
                _ => None,
            };
        }
        while serde_json::to_vec(&trace).map_or(true, |bytes| bytes.len() > MAX_TRACE_BYTES) {
            if trace.rows.pop().is_none() {
                break;
            }
            trace.dropped_rows += 1;
        }
        trace
    }
}

/// Record one pose for an accepted, still-active order. Adjacent ticks form a displacement; anything else is a gap.
fn sample(motion: &mut Motion, tick: u64, at: Point2) {
    let sample = PoseSample {
        tick,
        x: at.x,
        z: at.z,
    };
    if let Some(last) = motion.last {
        if last.tick + 1 == tick {
            let step = ((at.x - last.x).powi(2) + (at.z - last.z).powi(2)).sqrt();
            motion.consecutive_pairs += 1;
            motion.path_length += step;
            motion.max_step = motion.max_step.max(step);
            if step < ZERO_STEP {
                motion.zero_steps += 1;
            }
        } else if tick > last.tick {
            motion.gaps += 1;
        } else {
            return; // not monotone: ignored, never reordered
        }
    }
    motion.last = Some(sample);
    motion.first.get_or_insert(sample);
    if motion.head.len() < HEAD_SAMPLES {
        motion.head.push(sample);
    } else {
        motion.tail.push(sample);
        if motion.tail.len() > TAIL_SAMPLES {
            motion.tail.remove(0);
            motion.omitted_samples += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::terrain_choice_capture::SelectionRecord;
    use ach_core::{
        CommandProposal, ControllerId, DecisionEvent, MissionId, MissionKey, MissionKind,
        MissionOrder, OwnUnit, OwnershipRecord, Region, Tick, Tier, UnitId, UnitRole,
    };

    const GOLDEN: &str = include_str!("../tests/golden/route_execution_row.json");

    fn selection(
        id: u64,
        unit: u64,
        tick: u64,
        epoch: u64,
        revision: u64,
        proposal: u64,
    ) -> SelectionRecord {
        SelectionRecord {
            schema: "ach-route-selection-capture-v1".into(),
            selection_id: id,
            unit,
            tick,
            mission_key: 100,
            mission_id: Some(4),
            owner: 11,
            epoch,
            refresh_index: 0,
            inputs: vec![0.0; 31],
            mask: [true, true],
            polyline_hashes: [Some(1), Some(2)],
            candidates_distinct: true,
            rule_choice: Some(0),
            applied_action: Some(1),
            pin_status: "applied".into(),
            proposal_id: Some(proposal),
            mission_revision: Some(revision),
            proposed_waypoint: Some(Point2::new(300.0, 200.0)),
            path_facts: None,
        }
    }

    fn command(proposal: u64, unit: u64, epoch: u64, revision: u32) -> CommandProposal {
        CommandProposal {
            id: ProposalId(proposal),
            owner: ControllerId(11),
            epoch,
            mission: Some(MissionKey {
                id: MissionId(4),
                revision,
            }),
            valid_until: Tick(500),
            command: CoreCommand::CombatIntent {
                unit: UnitId(unit),
                destination: Some(Point2::new(300.0, 200.0)),
                target: None,
                pursuit: false,
            },
        }
    }

    fn decision(
        side: u8,
        tick: u64,
        selections: Vec<SelectionRecord>,
        issued: Vec<CommandProposal>,
        ownership: Vec<(u64, u64)>,
        revision: Option<u32>,
    ) -> DecisionRecord {
        let events = if selections.is_empty() {
            vec![]
        } else {
            vec![DecisionEvent {
                tier: Tier::Unit,
                event: "terrain_navigation".into(),
                mission: None,
                unit: None,
                detail: serde_json::json!({ "selections": selections }).to_string(),
            }]
        };
        let mission = revision.map(|revision| {
            let mut order = MissionOrder::new(
                MissionId(4),
                revision,
                MissionKind::Raid,
                Tick(0),
                Tick(1000),
                Region {
                    center: Point2::new(300.0, 200.0),
                    radius: 400.0,
                },
            );
            order.revision = revision;
            order
        });
        DecisionRecord {
            schema_version: 1,
            tick: Tick(tick),
            side,
            mission,
            reports: vec![],
            squads: vec![],
            events,
            proposed: issued.len(),
            suppressed: 0,
            issued,
            deferred: vec![],
            feedback: Default::default(),
            order_acks: vec![],
            closures: vec![],
            ownership: ownership
                .into_iter()
                .map(|(unit, epoch)| OwnershipRecord {
                    unit: UnitId(unit),
                    owner: ControllerId(11),
                    epoch,
                })
                .collect(),
            team: None,
        }
    }

    fn snapshot(side: u8, tick: u64, units: &[(u64, f32, f32)]) -> ActorSnapshot {
        let mut s = ActorSnapshot::empty(side, Tick(tick), Point2::new(2000.0, 2000.0));
        for &(id, x, z) in units {
            s.units.push(OwnUnit {
                id: UnitId(id),
                definition: "walker".into(),
                position: Point2::new(x, z),
                health: 10.0,
                max_health: 10.0,
                active: true,
                role: UnitRole::Combat,
                range: 1.0,
                speed: 1.0,
            });
        }
        s
    }

    fn ack(proposal: u64, accepted: bool) -> CommandResult {
        CommandResult {
            proposal: ProposalId(proposal),
            accepted,
            reason: (!accepted).then(|| "engine_rejected".into()),
        }
    }

    const SEQ: &dyn Fn(ProposalId) -> Option<u64> = &|id| Some(1000 + id.0);

    /// A selection at tick 90 for unit 1 with proposal 9, then `ticks` of own poses moving 5 units per tick.
    fn accepted_and_moving(ticks: u64) -> RouteExecutionRecorder {
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 91, &[ack(9, true)]);
        for i in 0..ticks {
            r.on_snapshot(
                0,
                &snapshot(0, 91 + i, &[(1, 105.0 + 5.0 * i as f32, 100.0)]),
            );
        }
        r
    }

    #[test]
    fn a_selection_is_joined_to_its_authorization_native_sequence_acceptance_and_consecutive_motion()
     {
        let trace = accepted_and_moving(4).finish();
        assert_eq!(trace.rows.len(), 1);
        let row = &trace.rows[0];
        assert_eq!(
            (row.selection_id, row.unit, row.owner, row.epoch),
            (77, 1, 11, 3)
        );
        assert_eq!((row.mission_id, row.mission_revision), (Some(4), Some(2)));
        assert_eq!(row.navigator_proposal_id, Some(9));
        assert_eq!(
            row.authorization,
            OrderAuthorization::Issued {
                proposal_id: 9,
                tick: 90,
                owner: 11,
                epoch: 3,
                destination: Some(Point2::new(300.0, 200.0)),
                native_sequence: Some(1009),
            }
        );
        assert_eq!(row.native, NativeReceipt::Accepted { tick: 91 });
        assert_eq!(row.fate, Fate::Active);
        let motion = &row.motion;
        assert_eq!(
            motion.issue_pose,
            Some(PoseSample {
                tick: 90,
                x: 100.0,
                z: 100.0
            })
        );
        assert_eq!(motion.first.unwrap().tick, 91);
        assert_eq!(motion.consecutive_pairs, 3);
        assert!((motion.path_length - 15.0).abs() < 1e-4);
        assert!((motion.max_step - 5.0).abs() < 1e-4);
        assert!((motion.net_displacement.unwrap() - 15.0).abs() < 1e-4);
        assert_eq!((motion.zero_steps, motion.gaps), (0, 0));
        assert_eq!(trace.unmatched_native_results, 0);
    }

    #[test]
    fn an_accepted_order_with_no_observed_movement_is_zero_steps_not_a_claim_about_why() {
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 91, &[ack(9, true)]);
        for tick in 91..95 {
            r.on_snapshot(0, &snapshot(0, tick, &[(1, 100.0, 100.0)])); // a peer-held or blocked unit looks the same
        }
        let row = &r.finish().rows[0];
        assert_eq!(row.native, NativeReceipt::Accepted { tick: 91 });
        assert_eq!(
            (row.motion.consecutive_pairs, row.motion.zero_steps),
            (3, 3)
        );
        assert_eq!(row.motion.net_displacement, Some(0.0));
        assert_eq!(
            row.fate,
            Fate::Active,
            "nothing here proves a hold, a block or a failure"
        );
    }

    #[test]
    fn a_rejected_order_is_preserved_and_later_motion_is_never_credited_to_it() {
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 91, &[ack(9, false)]);
        for i in 0..3 {
            r.on_snapshot(
                0,
                &snapshot(0, 91 + i, &[(1, 110.0 + 9.0 * i as f32, 100.0)]),
            );
        }
        let row = &r.finish().rows[0];
        assert_eq!(
            row.native,
            NativeReceipt::Rejected {
                tick: 91,
                reason: Some("engine_rejected".into())
            }
        );
        assert_eq!(row.motion.consecutive_pairs, 0);
        assert!(row.motion.first.is_none());
    }

    #[test]
    fn not_issued_unmatched_wrong_side_and_wrong_id_results_are_counted_and_never_guessed() {
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        // A selection the final host did not authorize (suppressed or deferred): NotIssued, nothing to acknowledge.
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        // The navigator's own proposal id is not an issued proposal: its answer matches no row.
        r.on_native_results(0, 91, &[ack(9, true), ack(555, true)]);
        let trace = r.finish();
        let row = &trace.rows[0];
        assert_eq!(row.authorization, OrderAuthorization::NotIssued);
        assert_eq!(row.native, NativeReceipt::NotApplicable);
        assert_eq!(trace.unmatched_native_results, 2);
        // Side isolation: an answer for side 0's proposal delivered as side 1's never touches side 0's row.
        let mut r = accepted_and_moving(0);
        r.on_native_results(1, 92, &[ack(9, false)]);
        let trace = r.finish();
        assert_eq!(trace.unmatched_native_results, 1);
        assert_eq!(trace.rows[0].native, NativeReceipt::Accepted { tick: 91 });
    }

    #[test]
    fn duplicate_conflicting_and_late_answers_are_tallied_and_the_first_answer_stands() {
        let mut r = accepted_and_moving(2);
        r.on_native_results(0, 93, &[ack(9, true)]); // identical again
        r.on_native_results(0, 94, &[ack(9, false)]); // contradicts the first answer
        let row = r.finish().rows.remove(0);
        assert_eq!(row.native, NativeReceipt::Accepted { tick: 91 });
        assert_eq!(
            (row.duplicate_acks, row.conflicting_acks, row.late_acks),
            (1, 1, 0)
        );
        // An answer that arrives after the order was canceled is late; it still records the engine's answer once.
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        let cancel = CommandProposal {
            id: ProposalId(10),
            owner: ControllerId(11),
            epoch: 3,
            mission: None,
            valid_until: Tick(500),
            command: CoreCommand::CancelOrders { unit: UnitId(1) },
        };
        r.on_decision(
            0,
            &decision(0, 91, vec![], vec![cancel], vec![(1, 3)], Some(2)),
            SEQ,
        );
        r.on_native_results(0, 91, &[ack(10, true)]);
        r.on_native_results(0, 92, &[ack(9, true)]);
        r.on_snapshot(0, &snapshot(0, 92, &[(1, 130.0, 100.0)]));
        r.on_snapshot(0, &snapshot(0, 93, &[(1, 140.0, 100.0)]));
        let row = r.finish().rows.remove(0);
        assert_eq!(
            row.fate,
            Fate::Canceled {
                proposal_id: 10,
                tick: 91
            }
        );
        assert_eq!(row.native, NativeReceipt::Accepted { tick: 92 });
        assert_eq!(row.late_acks, 1);
        assert_eq!(
            row.motion.consecutive_pairs, 0,
            "motion after a cancel is not this order's"
        );
    }

    #[test]
    fn a_later_selection_ends_the_earlier_order_and_pin_status_is_preserved_per_row() {
        let mut r = accepted_and_moving(2);
        let mut second = selection(78, 1, 120, 3, 2, 12);
        second.refresh_index = 1;
        second.pin_status = "fallback_this_refresh".into();
        r.on_decision(
            0,
            &decision(
                0,
                120,
                vec![second],
                vec![command(12, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 120, &[ack(12, true)]);
        let trace = r.finish();
        assert_eq!(trace.rows.len(), 2);
        assert_eq!(
            trace.rows[0].fate,
            Fate::SupersededBySelection {
                selection_id: 78,
                tick: 120
            }
        );
        assert_eq!(trace.rows[0].pin_status, "applied");
        assert_eq!(trace.rows[1].pin_status, "fallback_this_refresh");
        assert_eq!(trace.rows[1].refresh_index, 1);
        assert_eq!(trace.rows[1].fate, Fate::Active);
        // The same selection delivered again is idempotent.
        let mut r = accepted_and_moving(0);
        let again = decision(
            0,
            90,
            vec![selection(77, 1, 90, 3, 2, 9)],
            vec![command(9, 1, 3, 2)],
            vec![(1, 3)],
            Some(2),
        );
        r.on_decision(0, &again, SEQ);
        assert_eq!(r.finish().rows.len(), 1);
    }

    #[test]
    fn a_new_epoch_a_new_mission_revision_another_movement_or_a_missing_unit_ends_the_order() {
        // Ownership token changed (a reset or transfer).
        let mut r = accepted_and_moving(1);
        r.on_decision(
            0,
            &decision(0, 100, vec![], vec![], vec![(1, 4)], Some(2)),
            SEQ,
        );
        assert_eq!(
            r.finish().rows[0].fate,
            Fate::TokenChanged {
                owner: 11,
                epoch: 4,
                tick: 100
            }
        );
        // Mission revision changed.
        let mut r = accepted_and_moving(1);
        r.on_decision(
            0,
            &decision(0, 100, vec![], vec![], vec![(1, 3)], Some(3)),
            SEQ,
        );
        assert_eq!(
            r.finish().rows[0].fate,
            Fate::MissionRevised {
                revision: 3,
                tick: 100
            }
        );
        // A different movement proposal for the unit.
        let mut r = accepted_and_moving(1);
        r.on_decision(
            0,
            &decision(
                0,
                100,
                vec![],
                vec![command(20, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 100, &[ack(20, true)]);
        assert_eq!(
            r.finish().rows[0].fate,
            Fate::SupersededByProposal {
                proposal_id: 20,
                tick: 100
            }
        );
        // The unit disappears from the own snapshot.
        let mut r = accepted_and_moving(1);
        r.on_snapshot(0, &snapshot(0, 95, &[]));
        assert_eq!(r.finish().rows[0].fate, Fate::UnitMissing { tick: 95 });
        // A proposal that merely repeats the order's own id changes nothing.
        let mut r = accepted_and_moving(1);
        r.on_decision(
            0,
            &decision(
                0,
                100,
                vec![],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        assert_eq!(r.finish().rows[0].fate, Fate::Active);
    }

    #[test]
    fn a_tick_gap_is_counted_never_bridged_and_a_displacement_needs_adjacent_ticks() {
        let mut r = RouteExecutionRecorder::new();
        r.on_snapshot(0, &snapshot(0, 90, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 91, &[ack(9, true)]);
        for (tick, x) in [
            (91, 110.0),
            (92, 120.0),
            (95, 200.0),
            (96, 210.0),
            (94, 150.0),
        ] {
            r.on_snapshot(0, &snapshot(0, tick, &[(1, x, 100.0)]));
        }
        let row = r.finish().rows.remove(0);
        // 91->92 and 95->96 are adjacent pairs; 92->95 is a gap; the out-of-order 94 is ignored.
        assert_eq!((row.motion.consecutive_pairs, row.motion.gaps), (2, 1));
        assert!(
            (row.motion.path_length - 20.0).abs() < 1e-4,
            "{}",
            row.motion.path_length
        );
        assert_eq!(row.motion.last.unwrap().tick, 96);
    }

    #[test]
    fn rows_samples_and_bytes_are_bounded_and_truncation_is_disclosed() {
        let mut r = RouteExecutionRecorder::new();
        let selections: Vec<_> = (0..(MAX_ROWS as u64 + 5))
            .map(|i| selection(1000 + i, 1 + i, 90, 3, 2, 5000 + i))
            .collect();
        r.on_decision(
            0,
            &decision(0, 90, selections, vec![], vec![], Some(2)),
            SEQ,
        );
        let trace = r.finish();
        assert_eq!(trace.rows.len(), MAX_ROWS);
        assert_eq!(trace.dropped_rows, 5);
        assert_eq!(trace.selections_seen, MAX_ROWS as u64 + 5);
        assert!(serde_json::to_vec(&trace).unwrap().len() <= MAX_TRACE_BYTES);
        // Samples: head and tail are kept, the middle is counted.
        let row = &accepted_and_moving(40).finish().rows[0];
        assert_eq!(
            (row.motion.head.len(), row.motion.tail.len()),
            (HEAD_SAMPLES, TAIL_SAMPLES)
        );
        assert_eq!(
            row.motion.omitted_samples,
            40 - (HEAD_SAMPLES + TAIL_SAMPLES) as u32
        );
        assert_eq!(row.motion.consecutive_pairs, 39);
        assert_eq!(row.motion.tail.last().unwrap().tick, 130);
    }

    #[test]
    fn the_wire_form_is_pinned_by_a_golden_row_shared_with_the_python_audit() {
        let trace = accepted_and_moving(3).finish();
        let actual = serde_json::to_value(&trace.rows[0]).unwrap();
        let golden: serde_json::Value = serde_json::from_str(GOLDEN).unwrap();
        assert_eq!(
            actual, golden,
            "regenerate the golden row only with the audit tool and its tests"
        );
        // Unknown keys are refused when a row is read back.
        let mut bad = golden.clone();
        bad["blocked_by"] = "peer".into();
        assert!(serde_json::from_value::<RouteExecutionRow>(bad).is_err());
        let round: RouteExecutionRow = serde_json::from_value(golden).unwrap();
        assert_eq!(round, trace.rows[0]);
    }

    #[test]
    fn the_issue_pose_comes_only_from_the_snapshot_of_the_decision_tick() {
        let mut r = RouteExecutionRecorder::new();
        // The last own snapshot is from tick 89, not the decision's tick 90: no issue pose may be claimed.
        r.on_snapshot(0, &snapshot(0, 89, &[(1, 100.0, 100.0)]));
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        assert!(r.finish().rows[0].motion.issue_pose.is_none());
    }

    #[test]
    fn an_unissued_or_rejected_selection_does_not_replace_native_motion() {
        for issued in [false, true] {
            let mut r = accepted_and_moving(1);
            r.on_decision(
                0,
                &decision(
                    0,
                    92,
                    vec![selection(78, 1, 92, 3, 2, 12)],
                    if issued {
                        vec![command(12, 1, 3, 2)]
                    } else {
                        vec![]
                    },
                    vec![(1, 3)],
                    Some(2),
                ),
                SEQ,
            );
            if issued {
                r.on_native_results(0, 93, &[ack(12, false)]);
            }
            r.on_snapshot(0, &snapshot(0, 92, &[(1, 110.0, 100.0)]));
            r.on_snapshot(0, &snapshot(0, 93, &[(1, 115.0, 100.0)]));
            let trace = r.finish();
            assert_eq!(trace.rows[0].fate, Fate::Active);
            assert_eq!(trace.rows[0].motion.consecutive_pairs, 2);
            assert_eq!(trace.rows[1].motion.consecutive_pairs, 0);
        }
    }

    #[test]
    fn cancellation_or_superseding_movement_requires_an_accepted_native_answer() {
        for cancel in [true, false] {
            for accepted in [true, false] {
                let mut r = accepted_and_moving(1);
                let mut replacement = command(12, 1, 3, 2);
                if cancel {
                    replacement.command = CoreCommand::CancelOrders { unit: UnitId(1) };
                }
                r.on_decision(
                    0,
                    &decision(0, 92, vec![], vec![replacement], vec![(1, 3)], Some(2)),
                    SEQ,
                );
                assert_eq!(
                    r.rows[0].fate,
                    Fate::Active,
                    "authorization is not application"
                );
                r.on_native_results(0, 93, &[ack(12, accepted)]);
                r.on_snapshot(0, &snapshot(0, 93, &[(1, 115.0, 100.0)]));
                r.on_snapshot(0, &snapshot(0, 94, &[(1, 120.0, 100.0)]));
                let row = r.finish().rows.remove(0);
                if accepted {
                    assert_eq!(
                        row.fate,
                        if cancel {
                            Fate::Canceled {
                                proposal_id: 12,
                                tick: 93,
                            }
                        } else {
                            Fate::SupersededByProposal {
                                proposal_id: 12,
                                tick: 93,
                            }
                        }
                    );
                    assert_eq!(row.motion.consecutive_pairs, 0);
                } else {
                    assert_eq!(row.fate, Fate::Active);
                    assert_eq!(row.motion.consecutive_pairs, 1);
                }
            }
        }
    }

    #[test]
    fn a_changed_mission_id_ends_attribution_even_at_the_same_revision() {
        let mut r = accepted_and_moving(1);
        let mut changed = decision(0, 92, vec![], vec![], vec![(1, 3)], Some(2));
        changed.mission.as_mut().unwrap().id = MissionId(99);
        r.on_decision(0, &changed, SEQ);
        assert_ne!(r.rows[0].fate, Fate::Active);
        r.on_snapshot(0, &snapshot(0, 93, &[(1, 120.0, 100.0)]));
        assert_eq!(r.finish().rows[0].motion.consecutive_pairs, 0);
    }

    #[test]
    fn proposed_without_issuance_is_not_a_native_replacement_and_old_acks_cannot_revive() {
        let mut r = accepted_and_moving(1);
        let mut d = decision(0, 92, vec![], vec![], vec![(1, 3)], Some(2));
        d.proposed = 1; // a proposal that never passed the final host
        r.on_decision(0, &d, SEQ);
        assert!(r.pending_effects.is_empty());
        assert_eq!(r.rows[0].fate, Fate::Active);
        r.on_decision(
            0,
            &decision(
                0,
                93,
                vec![selection(78, 1, 93, 3, 2, 12)],
                vec![command(12, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 94, &[ack(12, true)]);
        r.on_native_results(0, 95, &[ack(9, true)]); // late duplicate cannot take over
        r.on_native_results(0, 92, &[ack(12, false)]); // out-of-order answer is ignored
        r.on_snapshot(0, &snapshot(0, 94, &[(1, 120.0, 100.0)]));
        r.on_snapshot(0, &snapshot(0, 95, &[(1, 125.0, 100.0)]));
        let trace = r.finish();
        assert_eq!(trace.rows[0].late_acks, 1);
        assert_eq!(trace.rows[0].motion.consecutive_pairs, 0);
        assert_eq!(trace.rows[1].native, NativeReceipt::Accepted { tick: 94 });
        assert_eq!(trace.rows[1].motion.consecutive_pairs, 1);
        assert_eq!(trace.unmatched_native_results, 1);
    }

    #[test]
    fn an_ack_before_issue_is_ignored_and_unanswered_replacements_are_bounded() {
        let mut r = RouteExecutionRecorder::new();
        r.on_decision(
            0,
            &decision(
                0,
                90,
                vec![selection(77, 1, 90, 3, 2, 9)],
                vec![command(9, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            ),
            SEQ,
        );
        r.on_native_results(0, 89, &[ack(9, true)]);
        assert_eq!(r.rows[0].native, NativeReceipt::Pending);
        r.on_native_results(0, 91, &[ack(9, true)]);
        for id in 10..(10 + MAX_ROWS as u64 + 1) {
            let d = decision(
                0,
                92,
                vec![],
                vec![command(id, 1, 3, 2)],
                vec![(1, 3)],
                Some(2),
            );
            r.on_decision(0, &d, SEQ);
            r.on_decision(0, &d, SEQ); // duplicate diagnostics cannot multiply retained effects
        }
        assert_eq!(r.pending_effects.len(), MAX_ROWS);
        assert!(r.pending_effects.values().all(|effects| effects.len() == 1));
        assert_eq!(r.rows[0].fate, Fate::CaptureLimit { tick: 92 });
    }

    #[test]
    fn an_early_cancel_receipt_cannot_end_an_order_before_the_cancel_was_issued() {
        let mut r = accepted_and_moving(1);
        let mut cancel = command(12, 1, 3, 2);
        cancel.command = CoreCommand::CancelOrders { unit: UnitId(1) };
        r.on_decision(
            0,
            &decision(0, 100, vec![], vec![cancel], vec![(1, 3)], Some(2)),
            SEQ,
        );
        r.on_native_results(0, 95, &[ack(12, true)]);
        assert_eq!(r.rows[0].fate, Fate::Active);
        r.on_native_results(0, 101, &[ack(12, true)]);
        assert_eq!(
            r.finish().rows[0].fate,
            Fate::Canceled {
                proposal_id: 12,
                tick: 101
            }
        );
    }
}
