use crate::{AdapterError, err};
use ach_core::opening::{
    ConstructionEvent, ConstructionEventKind as E, ConstructionId, ConstructionJob,
    ConstructionState as S,
};
use ach_core::{CommandResult, JobId, ProposalId, ResourceAmount, Tick, UnitId};
use minibar::{World, WorldEvent};
use std::collections::{BTreeMap, BTreeSet};
#[path = "production.rs"]
mod production;

pub struct ConstructionSubmission {
    pub job: JobId,
    pub builder: UnitId,
    pub definition: String,
    pub deadline: Tick,
    pub proposal: ProposalId,
    pub sequence: u64,
    pub tick: Tick,
}

#[derive(Clone)]
pub struct OpeningBridge {
    side: u8,
    jobs: BTreeMap<JobId, ConstructionJob>,
    sequences: BTreeMap<u64, JobId>,
    proposals: BTreeMap<ProposalId, JobId>,
    command_feedback: BTreeMap<ProposalId, CommandResult>,
    placement_rejections: BTreeMap<JobId, Tick>,
    projects: BTreeMap<u64, JobId>,
    frames: BTreeMap<UnitId, JobId>,
    leases: BTreeMap<UnitId, JobId>,
    generation: BTreeMap<UnitId, ResourceAmount>,
    buffered: Vec<ConstructionEvent>,
    last_ingest: Option<Tick>,
    seen: BTreeSet<String>,
    receipts: BTreeMap<u64, (UnitId, Option<ConstructionId>)>,
    factory_jobs: BTreeMap<UnitId, JobId>,
}
impl OpeningBridge {
    pub fn new(side: u8) -> Result<Self, AdapterError> {
        if side > 1 {
            return Err(err("invalid opening side"));
        }
        Ok(Self {
            side,
            jobs: Default::default(),
            sequences: Default::default(),
            proposals: Default::default(),
            command_feedback: Default::default(),
            placement_rejections: Default::default(),
            projects: Default::default(),
            frames: Default::default(),
            leases: Default::default(),
            generation: Default::default(),
            buffered: vec![],
            last_ingest: None,
            seen: Default::default(),
            receipts: Default::default(),
            factory_jobs: Default::default(),
        })
    }
    pub fn register(&mut self, s: ConstructionSubmission) -> Result<(), AdapterError> {
        if self.jobs.contains_key(&s.job)
            || self.leases.contains_key(&s.builder)
            || self.sequences.contains_key(&s.sequence)
            || self.proposals.contains_key(&s.proposal)
            || s.tick >= s.deadline
        {
            return Err(err("construction identity, lease or deadline conflict"));
        }
        let job = ConstructionJob::new(s.job, s.builder, s.definition, s.deadline)?;
        self.jobs.insert(s.job, job);
        self.sequences.insert(s.sequence, s.job);
        self.proposals.insert(s.proposal, s.job);
        self.leases.insert(s.builder, s.job);
        self.record(s.job, s.tick, E::Dispatched)
    }
    pub fn builder_busy(&self, builder: UnitId) -> bool {
        self.leases.contains_key(&builder)
    }
    pub fn job(&self, id: JobId) -> Option<&ConstructionJob> {
        self.jobs.get(&id)
    }
    pub fn jobs(&self) -> impl Iterator<Item = &ConstructionJob> {
        self.jobs.values()
    }
    /// Coarse placement refusal for a proven owned proposal, without blocker details.
    pub fn placement_rejection_tick(&self, job: JobId) -> Option<Tick> {
        self.placement_rejections.get(&job).copied()
    }
    /// Ingest final command feedback through this bridge's owned proposal mapping.
    /// Lifecycle validation succeeds before any placement evidence is published.
    pub fn capture_command_feedback(
        &mut self,
        tick: Tick,
        commands: &[CommandResult],
    ) -> Result<(), AdapterError> {
        for command in commands {
            let Some(&job) = self.proposals.get(&command.proposal) else {
                continue;
            };
            if let Some(previous) = self.command_feedback.get(&command.proposal) {
                if previous != command {
                    return Err(err("conflicting construction command feedback"));
                }
                continue;
            }
            self.record(
                job,
                tick,
                if command.accepted {
                    E::Accepted
                } else {
                    E::Rejected
                },
            )?;
            if !command.accepted && command.reason.as_deref() == Some("construction_unavailable") {
                self.placement_rejections.insert(job, tick);
            }
            self.command_feedback
                .insert(command.proposal, command.clone());
        }
        Ok(())
    }
    pub fn generation(&self) -> &BTreeMap<UnitId, ResourceAmount> {
        &self.generation
    }
    pub fn drain_events(&mut self) -> Vec<ConstructionEvent> {
        std::mem::take(&mut self.buffered)
    }
    pub fn owns_project(&self, job: JobId, project: ConstructionId) -> bool {
        self.projects.get(&project.0) == Some(&job)
    }
    pub fn record(&mut self, job: JobId, tick: Tick, kind: E) -> Result<(), AdapterError> {
        let state = self
            .jobs
            .get_mut(&job)
            .ok_or_else(|| err("unknown construction job"))?;
        let event = ConstructionEvent { job, tick, kind };
        if state.contains_event(&event) {
            return Ok(());
        }
        state.apply(event.clone())?;
        if matches!(
            state.state(),
            S::Completed | S::Canceled | S::Lost | S::Rejected
        ) {
            if self.leases.get(&state.builder()) == Some(&job) {
                self.leases.remove(&state.builder());
            }
        }
        self.buffered.push(event);
        Ok(())
    }
    /// Native public events are filtered through proven side/job identities.
    /// Can be called several times for one tick; identical events are idempotent.
    pub fn ingest(&mut self, tick: Tick, events: &[WorldEvent]) -> Result<(), AdapterError> {
        if self.last_ingest.is_some_and(|last| tick < last) {
            return Err(err("stale native construction events"));
        }
        if self.last_ingest != Some(tick) {
            self.seen.clear();
            self.last_ingest = Some(tick);
        }
        // ProjectOrdered precedes BuildExecuted natively; only the correlated
        // execution receipt proves this job's project identity.
        for event in events {
            if let WorldEvent::BuildExecuted {
                side,
                sequence,
                builder,
                project_id,
            } = event
            {
                if *side != self.side {
                    continue;
                }
                let Some(&job) = self.sequences.get(sequence) else {
                    continue;
                };
                let receipt = (UnitId(builder.to_raw()), project_id.map(ConstructionId));
                if let Some(old) = self.receipts.get(sequence) {
                    if *old != receipt {
                        return Err(err("conflicting native execution receipt"));
                    }
                    continue;
                }
                if self.jobs[&job].builder() != UnitId(builder.to_raw()) {
                    return Err(err("builder receipt mismatch"));
                }
                if let Some(project) = project_id {
                    if self.projects.get(project).is_some_and(|id| *id != job) {
                        return Err(err("project receipt conflict"));
                    }
                    self.record(
                        job,
                        tick,
                        E::Ordered {
                            project: ConstructionId(*project),
                        },
                    )?;
                    self.projects.insert(*project, job);
                } else {
                    self.record(job, tick, E::Rejected)?;
                }
                self.receipts.insert(*sequence, receipt);
            }
        }
        for event in events {
            let key = serde_json::to_string(event).map_err(err)?;
            if !self.seen.insert(key) {
                continue;
            }
            if matches!(event, WorldEvent::FactoryReleased { .. }) {
                self.ingest_factory_release(tick, event)?;
            }
            match event {
                WorldEvent::ProjectPlaced { project_id, entity } => {
                    if let Some(&job) = self.projects.get(project_id) {
                        self.record(
                            job,
                            tick,
                            E::Placed {
                                project: ConstructionId(*project_id),
                                frame: UnitId(entity.to_raw()),
                            },
                        )?;
                        self.frames.insert(UnitId(entity.to_raw()), job);
                    }
                }
                WorldEvent::ProjectCompleted { project_id, entity } => {
                    if let Some(&job) = self.projects.get(project_id) {
                        self.record(
                            job,
                            tick,
                            E::Completed {
                                project: ConstructionId(*project_id),
                                frame: UnitId(entity.to_raw()),
                            },
                        )?;
                        self.frames.insert(UnitId(entity.to_raw()), job);
                    }
                }
                WorldEvent::EntityActivated { entity } => {
                    if let Some(&job) = self.frames.get(&UnitId(entity.to_raw())) {
                        self.record(
                            job,
                            tick,
                            E::Activated {
                                frame: UnitId(entity.to_raw()),
                            },
                        )?;
                    }
                }
                WorldEvent::ProjectCanceled {
                    project_id,
                    side,
                    spent_metal,
                    spent_energy,
                } if *side == self.side => {
                    if let Some(&job) = self.projects.get(project_id) {
                        self.record(
                            job,
                            tick,
                            E::Canceled {
                                project: ConstructionId(*project_id),
                                spent: ResourceAmount::new(*spent_metal, *spent_energy),
                            },
                        )?;
                    }
                }
                WorldEvent::ProjectLost {
                    project_id,
                    side,
                    spent_metal,
                    spent_energy,
                    ..
                } if *side == self.side => {
                    if let Some(&job) = self.projects.get(project_id) {
                        self.record(
                            job,
                            tick,
                            E::Lost {
                                project: Some(ConstructionId(*project_id)),
                                spent: ResourceAmount::new(*spent_metal, *spent_energy),
                            },
                        )?;
                    }
                }
                WorldEvent::ResourceGenerated {
                    entity,
                    side,
                    metal,
                    energy,
                } if *side == self.side => {
                    let amount = ResourceAmount::new(*metal, *energy);
                    if !amount.valid() {
                        return Err(err("invalid native generation evidence"));
                    }
                    let unit = UnitId(entity.to_raw());
                    if let Some(&job) = self.frames.get(&unit) {
                        self.record(
                            job,
                            tick,
                            E::Income {
                                frame: unit,
                                metal: *metal,
                                energy: *energy,
                            },
                        )?;
                    }
                    let total = self.generation.entry(unit).or_default();
                    *total = total.plus(amount);
                }
                WorldEvent::EntityDestroyed { entity } => {
                    let unit = UnitId(entity.to_raw());
                    if let Some(&job) = self.frames.get(&unit) {
                        let state = &self.jobs[&job];
                        self.record(
                            job,
                            tick,
                            E::Lost {
                                project: state.project(),
                                spent: state.spent(),
                            },
                        )?;
                    }
                    // Builder death does not prove that its valuable frame died.
                    if let Some(job) = self.leases.remove(&unit) {
                        let state = &self.jobs[&job];
                        if state.project().is_none() {
                            self.record(
                                job,
                                tick,
                                E::Lost {
                                    project: None,
                                    spent: state.spent(),
                                },
                            )?;
                        } else {
                            self.record(job, tick, E::Unresolved)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    /// Must run after every physical step, including the final one. Progress is
    /// sampled only after the event channel established an owned project ID.
    pub fn capture_step(
        &mut self,
        world: &World,
        commands: &[CommandResult],
    ) -> Result<(), AdapterError> {
        let tick = Tick(world.tick);
        self.capture_command_feedback(tick, commands)?;
        // Capture ordered/placed before sampling spend, then completion/activation.
        self.capture_factories(world, tick)?;
        let initial: Vec<_> = world
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    WorldEvent::BuildExecuted { .. } | WorldEvent::ProjectPlaced { .. }
                )
            })
            .cloned()
            .collect();
        self.ingest(tick, &initial)?;
        let active: Vec<_> = self.projects.iter().map(|(&p, &j)| (p, j)).collect();
        for (project, job) in active {
            let state = &self.jobs[&job];
            if state.frame().is_none()
                || matches!(
                    state.state(),
                    S::Completed | S::Canceled | S::Lost | S::Rejected
                )
            {
                continue;
            }
            if let Some(native) = world.construction.get(project) {
                let spent = ResourceAmount::new(
                    native.spec.cost.metal * native.progress,
                    native.spec.cost.energy * native.progress,
                );
                if native.progress != state.progress() || spent != state.spent() {
                    self.record(
                        job,
                        tick,
                        E::Progress {
                            project: ConstructionId(project),
                            progress: native.progress,
                            spent,
                        },
                    )?;
                }
            }
        }
        self.ingest(tick, &world.events)?;
        let expired: Vec<_> = self
            .jobs
            .values()
            .filter(|j| {
                tick >= j.deadline()
                    && !matches!(
                        j.state(),
                        S::Completed | S::Canceled | S::Lost | S::Rejected | S::Unresolved
                    )
            })
            .map(|j| j.job())
            .collect();
        for job in expired {
            self.record(job, tick, E::Unresolved)?;
        }
        Ok(())
    }
}
