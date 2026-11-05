//! Owned construction evidence. Acceptance is not project creation, and completion
//! is not proof that an asset has activated or generated resources.
use crate::{CoreError, JobId, ResourceAmount, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ConstructionId(pub u64);

/// Public catalog facts used only by the opening controller. This supplement
/// does not alter any learned platoon/unit input schema.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstructionCapability {
    pub build_distance: f32,
    pub footprint: [u32; 2],
    pub extracts_metal: f32,
    pub extract_range: f32,
    pub upkeep: ResourceAmount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildFacing {
    South,
    East,
    North,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionState {
    Proposed,
    Dispatched,
    Accepted,
    Ordered,
    Placed,
    Progressing,
    Completed,
    Canceled,
    Lost,
    Rejected,
    Unresolved,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConstructionEvent {
    pub job: JobId,
    pub tick: Tick,
    pub kind: ConstructionEventKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructionEventKind {
    Dispatched,
    Accepted,
    Ordered {
        project: ConstructionId,
    },
    Placed {
        project: ConstructionId,
        frame: UnitId,
    },
    Progress {
        project: ConstructionId,
        progress: f64,
        spent: ResourceAmount,
    },
    Completed {
        project: ConstructionId,
        frame: UnitId,
    },
    Activated {
        frame: UnitId,
    },
    /// Actual generation in this sample, excluding stock, refunds and transfers.
    Income {
        frame: UnitId,
        metal: f64,
        energy: f64,
    },
    Canceled {
        project: ConstructionId,
        spent: ResourceAmount,
    },
    Lost {
        project: Option<ConstructionId>,
        spent: ResourceAmount,
    },
    Rejected,
    Unresolved,
}

/// One job identity for its entire lifetime, including missing-receipt recovery.
/// No method submits commands or authorizes retries. Events are retained by tick
/// so replayed evidence is idempotent without repeated linear history scans.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstructionJob {
    job: JobId,
    builder: UnitId,
    definition: String,
    deadline: Tick,
    state: ConstructionState,
    project: Option<ConstructionId>,
    frame: Option<UnitId>,
    spent: ResourceAmount,
    progress: f64,
    activated: bool,
    productive: bool,
    dispatched: bool,
    last_tick: Option<Tick>,
    evidence: BTreeMap<Tick, Vec<ConstructionEventKind>>,
}

impl ConstructionJob {
    pub fn new(
        job: JobId,
        builder: UnitId,
        definition: String,
        deadline: Tick,
    ) -> Result<Self, CoreError> {
        if definition.trim().is_empty() {
            return Err(CoreError::InvalidInput);
        }
        Ok(Self {
            job,
            builder,
            definition,
            deadline,
            state: ConstructionState::Proposed,
            project: None,
            frame: None,
            spent: ResourceAmount::default(),
            progress: 0.0,
            activated: false,
            productive: false,
            dispatched: false,
            last_tick: None,
            evidence: BTreeMap::new(),
        })
    }

    pub fn job(&self) -> JobId {
        self.job
    }
    pub fn builder(&self) -> UnitId {
        self.builder
    }
    pub fn definition(&self) -> &str {
        &self.definition
    }
    pub fn deadline(&self) -> Tick {
        self.deadline
    }
    pub fn state(&self) -> ConstructionState {
        self.state
    }
    pub fn project(&self) -> Option<ConstructionId> {
        self.project
    }
    pub fn frame(&self) -> Option<UnitId> {
        self.frame
    }
    pub fn spent(&self) -> ResourceAmount {
        self.spent
    }
    pub fn progress(&self) -> f64 {
        self.progress
    }
    pub fn activated(&self) -> bool {
        self.activated
    }
    /// Historical evidence of positive production, retained after later loss.
    pub fn productive(&self) -> bool {
        self.productive
    }

    pub fn contains_event(&self, event: &ConstructionEvent) -> bool {
        event.job == self.job
            && self
                .evidence
                .get(&event.tick)
                .is_some_and(|events| events.contains(&event.kind))
    }
    pub fn first_income_tick(&self) -> Option<Tick> {
        self.evidence.iter().find_map(|(&tick,events)|events.iter().any(|e|matches!(e,ConstructionEventKind::Income {metal,energy,..} if *metal>0.0||*energy>0.0)).then_some(tick))
    }
    pub fn completed_tick(&self) -> Option<Tick> {
        self.evidence.iter().find_map(|(&tick, events)| {
            events
                .iter()
                .any(|e| matches!(e, ConstructionEventKind::Completed { .. }))
                .then_some(tick)
        })
    }
    pub fn productive_ticks(&self) -> u64 {
        self.evidence.values().filter(|events|events.iter().any(|e|matches!(e,ConstructionEventKind::Income {metal,energy,..} if *metal>0.0||*energy>0.0))).count() as u64
    }

    pub fn apply(&mut self, event: ConstructionEvent) -> Result<(), CoreError> {
        if event.job != self.job {
            return Err(CoreError::UnknownIdentity);
        }
        if self
            .evidence
            .get(&event.tick)
            .is_some_and(|events| events.contains(&event.kind))
        {
            return Ok(());
        }
        if self.last_tick.is_some_and(|tick| event.tick < tick) {
            return Err(CoreError::StaleRevision);
        }
        // Every branch validates completely before mutating any fields.
        self.apply_kind(&event.kind)?;
        self.last_tick = Some(event.tick);
        self.evidence
            .entry(event.tick)
            .or_default()
            .push(event.kind);
        Ok(())
    }

    fn apply_kind(&mut self, kind: &ConstructionEventKind) -> Result<(), CoreError> {
        use ConstructionEventKind as E;
        use ConstructionState as S;
        if matches!(self.state, S::Canceled | S::Lost | S::Rejected) {
            return Err(CoreError::TerminalMission);
        }
        match *kind {
            E::Dispatched => {
                if !matches!(self.state, S::Proposed | S::Dispatched) {
                    return Err(CoreError::ConflictingRevision);
                }
                self.dispatched = true;
                self.state = S::Dispatched;
            }
            E::Accepted => {
                if !matches!(self.state, S::Dispatched | S::Accepted) {
                    return Err(CoreError::MissingPrerequisite);
                }
                self.state = S::Accepted;
            }
            E::Ordered { project } => {
                if !self.dispatched || self.state == S::Completed {
                    return Err(CoreError::MissingPrerequisite);
                }
                if let Some(old) = self.project {
                    if old != project {
                        return Err(CoreError::ConflictingRevision);
                    }
                    // A repeated receipt cannot roll placed/progressing evidence back.
                    if matches!(self.state, S::Placed | S::Progressing) {
                        return Ok(());
                    }
                } else if !matches!(self.state, S::Dispatched | S::Accepted | S::Unresolved) {
                    return Err(CoreError::MissingPrerequisite);
                }
                self.project = Some(project);
                self.state = if self.frame.is_some() {
                    S::Placed
                } else {
                    S::Ordered
                };
            }
            E::Placed { project, frame } => {
                self.require_project(project)?;
                self.check_frame(frame)?;
                if !matches!(
                    self.state,
                    S::Ordered | S::Placed | S::Progressing | S::Unresolved
                ) {
                    return Err(CoreError::ConflictingRevision);
                }
                self.frame = Some(frame);
                if self.state != S::Progressing {
                    self.state = S::Placed;
                }
            }
            E::Progress {
                project,
                progress,
                spent,
            } => {
                self.require_project(project)?;
                self.check_spend(spent)?;
                if self.frame.is_none()
                    || !matches!(self.state, S::Placed | S::Progressing | S::Unresolved)
                {
                    return Err(CoreError::MissingPrerequisite);
                }
                if !progress.is_finite()
                    || !(0.0..=1.0).contains(&progress)
                    || progress < self.progress
                {
                    return Err(CoreError::InvalidInput);
                }
                self.progress = progress;
                self.spent = spent;
                self.state = S::Progressing;
            }
            E::Completed { project, frame } => {
                self.require_project(project)?;
                self.check_frame(frame)?;
                if !matches!(
                    self.state,
                    S::Ordered | S::Placed | S::Progressing | S::Completed | S::Unresolved
                ) {
                    return Err(CoreError::MissingPrerequisite);
                }
                self.frame = Some(frame);
                self.progress = 1.0;
                self.state = S::Completed;
            }
            E::Activated { frame } => {
                self.require_completed_frame(frame)?;
                self.activated = true;
            }
            E::Income {
                frame,
                metal,
                energy,
            } => {
                self.require_completed_frame(frame)?;
                if !ResourceAmount::new(metal, energy).valid() {
                    return Err(CoreError::InvalidInput);
                }
                self.productive |= metal > 0.0 || energy > 0.0;
            }
            E::Canceled { project, spent } => {
                self.require_project(project)?;
                self.check_spend(spent)?;
                if self.state == S::Completed {
                    return Err(CoreError::TerminalMission);
                }
                self.spent = spent;
                self.state = S::Canceled;
            }
            E::Lost { project, spent } => {
                if project != self.project {
                    return Err(CoreError::ConflictingRevision);
                }
                self.check_spend(spent)?;
                if project.is_none() && spent != ResourceAmount::default() {
                    return Err(CoreError::InvalidInput);
                }
                self.spent = spent;
                self.state = S::Lost;
            }
            E::Rejected => {
                if self.project.is_some() || !self.dispatched {
                    return Err(CoreError::ConflictingRevision);
                }
                self.state = S::Rejected;
            }
            E::Unresolved => {
                if self.state == S::Completed {
                    return Err(CoreError::TerminalMission);
                }
                self.state = S::Unresolved;
            }
        }
        Ok(())
    }

    fn require_project(&self, project: ConstructionId) -> Result<(), CoreError> {
        if self.project == Some(project) {
            Ok(())
        } else {
            Err(CoreError::UnknownIdentity)
        }
    }

    fn check_frame(&self, frame: UnitId) -> Result<(), CoreError> {
        if self.frame.is_some_and(|old| old != frame) {
            Err(CoreError::ConflictingRevision)
        } else {
            Ok(())
        }
    }

    fn require_completed_frame(&self, frame: UnitId) -> Result<(), CoreError> {
        if self.state != ConstructionState::Completed || self.frame != Some(frame) {
            Err(CoreError::MissingPrerequisite)
        } else {
            Ok(())
        }
    }

    fn check_spend(&self, spent: ResourceAmount) -> Result<(), CoreError> {
        if !spent.valid() || spent.metal < self.spent.metal || spent.energy < self.spent.energy {
            Err(CoreError::InvalidInput)
        } else {
            Ok(())
        }
    }

    /// Missing terminal evidence becomes unresolved; this never fabricates a
    /// cancellation/refund or starts a replacement project. Real late evidence
    /// can still reconcile this same job, with its original identities/spend.
    pub fn expire(&mut self, now: Tick) {
        if now < self.deadline
            || self.last_tick.is_some_and(|tick| now < tick)
            || matches!(
                self.state,
                ConstructionState::Completed
                    | ConstructionState::Canceled
                    | ConstructionState::Lost
                    | ConstructionState::Rejected
            )
        {
            return;
        }
        self.state = ConstructionState::Unresolved;
        self.last_tick = Some(now);
    }
}
