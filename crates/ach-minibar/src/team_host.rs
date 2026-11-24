//! One native command stream and legal observation channel for a whole team.
use crate::{AdapterError, actor_snapshot, commands::PendingActions, err};
use ach_core::{team::*, *};
use std::collections::BTreeMap;
#[path="team_input_trace.rs"]
pub mod input_trace;
#[cfg(test)]
#[path="rescue_host_tests.rs"]
mod rescue_host_tests;

struct TeamPoseHistory {
    side: u8,
    tick: Tick,
    positions: BTreeMap<UnitId, Point2>,
}

pub struct MiniBarTeamStrategy {
    pub bot: TeamRuntime,
    pub pending: PendingActions,
    pub(crate) pre_step_los: Option<crate::evidence::LegalContactFrame>,
    pub last: Option<DecisionRecord>,
    pub error: Option<AdapterError>,
    snapshot: Option<ActorSnapshot>,
    previous_own_poses: Option<TeamPoseHistory>,
    drive_tracker:crate::observation::reserve_motion::DriveTracker,
    input_trace:Option<input_trace::InputTrace>,
    own_roster: Option<crate::own_lifecycle::OwnRosterFrame>,
    known_terrain: Option<std::sync::Arc<TerrainKnowledge>>,
    feedback: AdapterFeedback,
    destruction_evidence: DestructionEvidence,
    rescue_parent:Option<crate::rescue_host::RescueParentCallback>,
    rescue_operations_parent:Option<rescue_parent_policy::RescueOperationsParent>,
}

impl MiniBarTeamStrategy {
    /// Explicit standalone withdrawal parent/executor host. Loss capacity is
    /// supplied by the parent before the original MissionBook accepts its order.
    pub fn new_withdrawal_rescue(spec:PlatoonSpec,full_replacement_cap:ResourceAmount)->Result<Self,AdapterError> {
        let evidence=spec.settings.destruction_evidence;
        Ok(Self::with_runtime(TeamRuntime::new_withdrawal_rescue(spec,full_replacement_cap)?,evidence))
    }
    pub fn set_rescue_parent(&mut self,parent:crate::rescue_host::RescueParentCallback) {
        if let Some(trace)=&mut self.input_trace {trace.unsupported_context("rescue parent callback");}
        self.rescue_operations_parent=None;
        self.rescue_parent=Some(parent);
    }
    /// Explicit opt-in Operations decision maker. Installation chooses one
    /// parent channel; a scripted callback cannot compete with this policy.
    pub fn set_rescue_operations_parent(&mut self,parent:rescue_parent_policy::RescueOperationsParent)->Result<(),AdapterError> {
        if let Some(trace)=&mut self.input_trace {trace.unsupported_context("Operations rescue parent");}
        self.rescue_parent=None;
        self.rescue_operations_parent=Some(parent);
        Ok(())
    }
    pub fn new(config: TeamConfig) -> Result<Self, AdapterError> {
        Self::with_config(config, false)
    }
    pub(crate) fn new_with_input_trace(config:TeamConfig,path:&std::path::Path)->Result<Self,AdapterError> {
        let mut host=Self::new(config.clone())?;
        host.input_trace=Some(input_trace::InputTrace::new(path,&config)?);
        Ok(host)
    }
    pub(crate) fn new_with_input_trace_capacity(config:TeamConfig,path:&std::path::Path,capacity:usize)->Result<Self,AdapterError> {
        input_trace::validate_trace_capacity(capacity)?;
        if capacity==input_trace::MAX_TRACE_BYTES {return Self::new_with_input_trace(config,path);}
        let mut host=Self::new(config.clone())?;
        host.input_trace=Some(input_trace::InputTrace::with_capacity(path,&config,capacity)?);
        Ok(host)
    }

    /// Existing opening-team semantics (including target-free Hold) through the
    /// same legal observation, command translation and feedback host.
    pub fn new_opening(config: TeamConfig) -> Result<Self, AdapterError> {
        Self::with_config(config, true)
    }

    fn with_config(config: TeamConfig, opening: bool) -> Result<Self, AdapterError> {
        let destruction_evidence =
            if config.platoons.iter().any(|platoon| {
                platoon.settings.destruction_evidence == DestructionEvidence::Witnessed
            }) {
                DestructionEvidence::Witnessed
            } else {
                DestructionEvidence::Off
            };
        let bot=if opening {
                TeamRuntime::new_opening(config)?
            } else {
                TeamRuntime::new(config)?
            };
        Ok(Self::with_runtime(bot,destruction_evidence))
    }
    fn with_runtime(bot:TeamRuntime,destruction_evidence:DestructionEvidence)->Self {
        Self {
            bot,
            pending: PendingActions::default(),
            pre_step_los: None,
            last: None,
            error: None,
            snapshot: None,
            previous_own_poses: None,
            drive_tracker:Default::default(),
            input_trace:None,
            own_roster: None,
            known_terrain: None,
            feedback: AdapterFeedback::default(),
            destruction_evidence,
            rescue_parent:None,
            rescue_operations_parent:None,
        }
    }
    fn step_with_parent(&mut self,snapshot:&ActorSnapshot,feedback:&AdapterFeedback)->Result<TeamStep,AdapterError> {
        if let Some(trace)=&mut self.input_trace {trace.input(snapshot,feedback,false);}
        let result:Result<TeamStep,AdapterError>=(|| {
        let mut step=self.bot.step(snapshot,feedback)?;
        if let Some(parent)=self.rescue_parent.as_mut()
            && let Some(request)=parent(&self.bot,snapshot)? {
                crate::rescue_host::apply_parent_request(&mut self.bot,snapshot,&mut step,request)?;
            }
        if let Some(parent)=self.rescue_operations_parent.as_mut() {
            crate::rescue_host::apply_operations_parent(&mut self.bot,snapshot,&mut step,parent)?;
        }
        Ok(step)
        })();
        if let Some(trace)=&mut self.input_trace {
            match &result {Ok(step)=>trace.output(step),Err(error)=>trace.failure(snapshot.tick,error.to_string())}
        }
        result
    }

    pub fn destruction_evidence(&self) -> DestructionEvidence {
        self.destruction_evidence
    }

    /// Called for every native step, including steps between strategy polls.
    pub fn supply_snapshot(&mut self, mut snapshot: ActorSnapshot) {
        self.drive_tracker.observe(&mut snapshot);
        let previous = self.previous_own_poses.take().filter(|frame| {
            frame.side == snapshot.side && frame.tick.0.checked_add(1) == Some(snapshot.tick.0)
        });
        let current: BTreeMap<_, _> = snapshot
            .units
            .iter()
            .filter(|unit| unit.active && unit.health > 0.0 && unit.position.finite())
            .map(|unit| (unit.id, unit.position))
            .collect();
        for (id, motion) in &mut snapshot.own_kinematics {
            motion.realized_velocity = current.get(id).and_then(|position| {
                let before = previous.as_ref()?.positions.get(id)?;
                let velocity = Point2::new(
                    (position.x - before.x) * 30.0,
                    (position.z - before.z) * 30.0,
                );
                velocity.finite().then_some(velocity)
            });
        }
        if snapshot.validate().is_ok() {
            self.known_terrain.clone_from(&snapshot.known_terrain);
            self.previous_own_poses = Some(TeamPoseHistory {
                side: snapshot.side,
                tick: snapshot.tick,
                positions: current,
            });
        }
        // The legal own roster at the START of the native step this snapshot precedes (ACH-1222).
        self.own_roster = snapshot
            .validate()
            .is_ok()
            .then(|| crate::own_lifecycle::OwnRosterFrame::from_snapshot(&snapshot));
        self.pre_step_los = (self.destruction_evidence == DestructionEvidence::Witnessed)
            .then(|| crate::evidence::LegalContactFrame::from_snapshot(&snapshot));
        self.snapshot = Some(snapshot);
    }

    pub fn supply_feedback(&mut self, mut feedback: AdapterFeedback) {
        self.drive_tracker.feedback(&feedback.commands);
        self.feedback
            .destructions
            .append(&mut feedback.destructions);
        const MAX_PENDING_DESTRUCTIONS: usize = 1024;
        let overflow = self
            .feedback
            .destructions
            .len()
            .saturating_sub(MAX_PENDING_DESTRUCTIONS);
        self.feedback.destructions.drain(..overflow);
        feedback.destructions = std::mem::take(&mut self.feedback.destructions);
        self.feedback
            .own_lifecycle
            .append(&mut feedback.own_lifecycle);
        let own_overflow = self
            .feedback
            .own_lifecycle
            .len()
            .saturating_sub(MAX_PENDING_DESTRUCTIONS);
        self.feedback.own_lifecycle.drain(..own_overflow);
        feedback.own_lifecycle = std::mem::take(&mut self.feedback.own_lifecycle);
        self.feedback = feedback;
    }

    /// Own-unit lifecycle events from the native step that just ran, certified only against the own roster
    /// this host legally knew before it (ACH-1222).
    pub fn own_lifecycle_feedback(
        &self,
        world: &minibar::World,
        side: u8,
    ) -> Vec<OwnLifecycleEvent> {
        crate::own_lifecycle::own_lifecycle_feedback(self.own_roster.as_ref(), world, side)
    }

    /// Final observations deliver feedback without dispatching new native orders.
    pub fn finish(
        &mut self,
        world: &minibar::World,
        side: u8,
    ) -> Result<DecisionRecord, AdapterError> {
        let mut snapshot = actor_snapshot(world, side)?;
        snapshot.known_terrain.clone_from(&self.known_terrain);
        let feedback = std::mem::take(&mut self.feedback);
        if let Some(trace)=&mut self.input_trace {trace.input(&snapshot,&feedback,true);}
        let result=self.bot.observe_final(&snapshot, &feedback);
        if let Some(trace)=&mut self.input_trace {
            match &result {Ok(decision)=>trace.output(&TeamStep {commands:vec![],decision:decision.clone()}),Err(error)=>trace.failure(snapshot.tick,error.to_string())}
        }
        let team = result?;
        if let Some(trace)=&mut self.input_trace {trace.complete()?;}
        let record = self.record(team, vec![], feedback);
        self.last = Some(record.clone());
        Ok(record)
    }

    fn record(
        &self,
        team: TeamDecision,
        commands: Vec<CommandProposal>,
        feedback: AdapterFeedback,
    ) -> DecisionRecord {
        Self::record_with_ownership(team, commands, feedback, self.bot.roster().records())
    }
    pub(crate) fn record_with_ownership(
        team: TeamDecision,
        commands: Vec<CommandProposal>,
        feedback: AdapterFeedback,
        ownership: Vec<OwnershipRecord>,
    ) -> DecisionRecord {
        let child_commands: usize = team
            .platoons
            .iter()
            .map(|platoon| platoon.decision.issued.len())
            .sum();
        DecisionRecord {
            schema_version: SCHEMA_VERSION,
            tick: team.tick,
            side: team.side,
            mission: None,
            reports: team
                .platoons
                .iter()
                .flat_map(|platoon| platoon.decision.reports.iter().cloned())
                .collect(),
            squads: team
                .platoons
                .iter()
                .flat_map(|platoon| platoon.decision.squads.iter().cloned())
                .collect(),
            events: team
                .operations
                .iter()
                .cloned()
                .chain(
                    team.platoons
                        .iter()
                        .flat_map(|platoon| platoon.decision.events.iter().cloned()),
                )
                .collect(),
            proposed: team
                .platoons
                .iter()
                .map(|platoon| platoon.decision.proposed)
                .sum::<usize>()
                + commands.len().saturating_sub(child_commands),
            suppressed: team
                .platoons
                .iter()
                .map(|platoon| platoon.decision.suppressed)
                .sum(),
            issued: commands,
            deferred: team
                .platoons
                .iter()
                .flat_map(|platoon| platoon.decision.deferred.iter().cloned())
                .collect(),
            feedback,
            order_acks: team
                .platoons
                .iter()
                .flat_map(|platoon| platoon.decision.order_acks.iter().cloned())
                .collect(),
            closures: team
                .platoons
                .iter()
                .flat_map(|platoon| platoon.decision.closures.iter().cloned())
                .collect(),
            ownership,
            team: Some(Box::new(team)),
        }
    }
}

impl minibar::Strategy for MiniBarTeamStrategy {
    fn update(
        &mut self,
        observation: &minibar::StrategyObservation,
        emitter: &mut minibar::ActionEmitter,
    ) {
        let Some(snapshot) = self.snapshot.take().filter(|snapshot| {
            snapshot.tick.0 == observation.tick && snapshot.side == observation.side
        }) else {
            self.error = Some(err(
                "MiniBarTeamStrategy host must supply the current legal snapshot before polling",
            ));
            return;
        };
        let feedback = std::mem::take(&mut self.feedback);
        match self.step_with_parent(&snapshot, &feedback) {
            Ok(step) => {
                for proposal in &step.commands {
                    if let Err(reason) = self
                        .bot
                        .roster()
                        .authorize(proposal)
                        .map_err(err)
                        .and_then(|_| self.pending.emit(proposal, &snapshot, emitter))
                    {
                        self.pending.reject(proposal.id, reason.to_string());
                    } else {
                        self.drive_tracker.emitted(proposal,snapshot.tick);
                    }
                }
                self.last = Some(self.record(step.decision, step.commands, feedback));
            }
            Err(error) => self.error = Some(err(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> MiniBarTeamStrategy {
        let region = Region {
            center: Point2::new(100., 100.),
            radius: 50.,
        };
        MiniBarTeamStrategy::new(TeamConfig {
            schema_version: 1,
            platoons: (1..=2)
                .map(|id| PlatoonSpec {
                    id: PlatoonId(id),
                    members: vec![UnitId(id)],
                    settings: BotConfig {
                        mission: MissionKind::Raid,
                        target: Some(UnitId(90 + id)),
                        region,
                        rally: region.center,
                        budget: ResourceAmount::default(),
                        ..Default::default()
                    },
                    priority: 1,
                    objective_region: region,
                    assembly_region: region,
                    desired_combat_value: 100.,
                })
                .collect(),
            reserve: vec![],
            reserve_region: region,
            allocation: AllocationPolicy::Fixed,
            operations_interval: 30,
            budget: ResourceAmount::default(),
        })
        .unwrap()
    }

    fn view(side: u8, tick: u64, x: f32, z: f32, alive: bool) -> ActorSnapshot {
        let mut snapshot = ActorSnapshot::empty(side, Tick(tick), Point2::new(1000., 1000.));
        snapshot.units.push(OwnUnit {
            id: UnitId(1),
            definition: "own".into(),
            position: Point2::new(x, z),
            health: if alive { 100. } else { 0. },
            max_health: 100.,
            active: alive,
            role: UnitRole::Combat,
            range: 100.,
            speed: 50.,
        });
        snapshot.own_kinematics.insert(
            UnitId(1),
            OwnKinematics {
                heading: 0.,
                realized_velocity: Some(Point2::new(999., 999.)),
            },
        );
        snapshot
    }

    #[test]
    fn team_motion_uses_adjacent_measured_pose_for_idle_sideways_and_reverse() {
        let mut host = host();
        for (tick, x, z, expected) in [
            (0, 100., 100., None),
            (1, 100., 100., Some(Point2::new(0., 0.))),
            (2, 100., 102., Some(Point2::new(0., 60.))),
            (3, 99., 102., Some(Point2::new(-30., 0.))),
        ] {
            host.supply_snapshot(view(0, tick, x, z, true));
            assert_eq!(
                host.snapshot.as_ref().unwrap().own_kinematics[&UnitId(1)].realized_velocity,
                expected
            );
        }
    }

    #[test]
    fn team_motion_history_resets_for_gaps_repeats_side_changes_deaths_and_invalid_views() {
        let mut host = host();
        for (side, tick, alive) in [
            (0, 0, true),
            (0, 2, true),
            (0, 2, true),
            (1, 3, true),
            (0, 4, false),
            (0, 5, true),
        ] {
            host.supply_snapshot(view(side, tick, 100., 100., alive));
            assert!(
                host.snapshot.as_ref().unwrap().own_kinematics[&UnitId(1)]
                    .realized_velocity
                    .is_none()
            );
        }
        let mut invalid = view(0, 6, 100., 100., true);
        invalid.resources.metal = f64::NAN;
        host.supply_snapshot(invalid);
        host.supply_snapshot(view(0, 7, 101., 100., true));
        assert!(
            host.snapshot.as_ref().unwrap().own_kinematics[&UnitId(1)]
                .realized_velocity
                .is_none()
        );
    }
}
