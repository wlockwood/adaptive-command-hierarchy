//! Passive, opt-in compact evidence for factory products and the owner decisions around them (ACH-1214).
//!
//! The controllers never read this; it is written beside the run, outside observations and rewards. It exists so a
//! compact future run can say WHY a full-work product stayed unreleased without a whole replay. It records:
//! * native facts exactly as the construction bridge and the engine event stream reported them (job, project, frame,
//!   progress, Placed/Completed/Activated ticks, the engine's `FactoryReleased`);
//! * own-side geometry from the actor snapshot (positions, headings are not needed), with body radii taken from the
//!   public unit profile and labelled as such;
//! * the controller context as it was RECORDED (owner, epoch, platoon, mission key, mission kind and status, and the
//!   decision record's issued commands, positioning blocked units, stations and travel waypoints);
//! * an explicit list of what could not be provided.
//!
//! It never infers a branch (held, engaged, no-route), a collision reason, a shooter or an enemy fact, and it has no
//! authority: nothing here yields or moves a unit. Rows are bounded; after truncation, absence is `unavailable`,
//! never evidence that nothing was blocking.
use ach_core::opening::{ConstructionEvent, ConstructionEventKind, ConstructionId};
use ach_core::{ControllerId, JobId, MissionKey, Point2, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const RELEASE_TRACE_SCHEMA: u32 = 2;
const MAX_PRODUCTS: usize = 512;
const MAX_WITNESSES: usize = 512;

/// Hard ceilings. The config flag that enables the trace is separate and defaults to off.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReleaseTraceSettings {
    /// A row is also written every this many ticks while a full-work product stays unreleased.
    pub sample_interval: u64,
    pub max_rows: usize,
    /// Estimated serialized bytes of all rows.
    pub max_bytes: usize,
    /// Own bodies within contact distance plus this margin are listed as blocker candidates.
    pub contact_margin: f32,
}
impl Default for ReleaseTraceSettings {
    fn default() -> Self {
        Self {
            sample_interval: 30,
            max_rows: 4096,
            max_bytes: 1 << 20,
            contact_margin: 1.0,
        }
    }
}
impl ReleaseTraceSettings {
    pub fn validate(&self) -> Result<(), String> {
        let ok = (1..=3600).contains(&self.sample_interval)
            && (1..=65_536).contains(&self.max_rows)
            && (1024..=16 << 20).contains(&self.max_bytes)
            && self.contact_margin.is_finite()
            && (0.0..=64.0).contains(&self.contact_margin);
        if ok {
            Ok(())
        } else {
            Err("invalid release trace settings".into())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProductKey {
    pub side: u8,
    pub job: JobId,
    pub project: ConstructionId,
    /// The product's unit id (the construction frame).
    pub frame: UnitId,
    pub factory: UnitId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductPhase {
    Placed,
    /// Progress reached 1.0 and no Completed/Activated history exists yet. NOT a release.
    FullProgressUnreleased,
    /// Exact Placed, Completed and Activated history for this job, project and frame.
    ReleasedWitnessed,
    Canceled,
    Lost,
}

/// Compact, always-kept summary of one tracked product (separate from the bounded detail rows).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProductRecord {
    pub key: ProductKey,
    pub phase: ProductPhase,
    pub placed_tick: Tick,
    pub last_progress: Option<f64>,
    pub last_progress_tick: Option<Tick>,
    pub full_progress_tick: Option<Tick>,
    pub completed_tick: Option<Tick>,
    pub activated_tick: Option<Tick>,
    /// The engine's own `FactoryReleased` for this frame, when it was reported.
    pub engine_factory_released_tick: Option<Tick>,
    pub closed_tick: Option<Tick>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowReason {
    FirstFullProgress,
    BlockersChanged,
    ControllerChanged,
    Periodic,
    ReleaseWitness,
    Closed,
    Final,
}

/// An own body from the actor snapshot. `radius` comes from the public unit profile (`None` = unavailable).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BodyFact {
    pub unit: UnitId,
    pub definition: String,
    pub role: String,
    pub position: Point2,
    pub radius: Option<f32>,
    pub active: bool,
}

/// What the controller layer actually held for a unit. `None` means that fact was unavailable, never "none".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ControllerFact {
    pub unit: Option<UnitId>,
    pub owner: Option<ControllerId>,
    pub epoch: Option<u64>,
    pub platoon: Option<u64>,
    pub mission: Option<MissionKey>,
    pub mission_kind: Option<String>,
    pub mission_status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockerFact {
    pub body: BodyFact,
    /// center distance minus both radii; `None` when a radius is unavailable. <= margin means contact or overlap.
    pub gap: Option<f32>,
    pub controller: ControllerFact,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IssuedFact {
    pub id: u64,
    pub owner: u64,
    pub epoch: u64,
    pub mission: Option<MissionKey>,
    pub unit: UnitId,
    pub kind: String,
    pub destination: Option<Point2>,
}

/// Decision-record context exactly as recorded for the related units; nothing is derived from it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DecisionContext {
    pub tick: Tick,
    /// Final top-level issued commands (after reauthorization) naming a related unit.
    pub issued_final: Vec<IssuedFact>,
    /// Child-platoon proposals naming a related unit that did NOT reach the final issued list.
    pub child_proposals_not_final: Vec<IssuedFact>,
    pub blocked_units_recorded: Vec<UnitId>,
    pub stations_recorded: Vec<(UnitId, Point2)>,
    /// `None` = no positioning report in that record; `Some(vec![])` = reported, empty.
    pub travel_waypoints_recorded: Option<Vec<Point2>>,
    #[serde(default)]
    pub travel_waypoints_by_unit: Option<Vec<(UnitId, Point2)>>,
    pub positioning_phase_recorded: Option<String>,
    /// The child's own `ingress_witness` event (ACH-1223), kept as recorded for related units.
    /// `None` = none recorded, never "nothing was refused".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ingress_batch_recorded: Option<IngressBatchFact>,
}

/// One child execution's passive factory station/ingress witnesses, exactly as the controller layer
/// recorded them. Witness bodies stay the recorded JSON (core's typed `IngressWitness`); nothing is
/// derived here, and a witness whose unit/owner/epoch/mission is not the current one is dropped, not repaired.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IngressBatchFact {
    pub schema: u64,
    pub entry: String,
    pub tick: Tick,
    pub movers: u64,
    /// Witnesses the controller layer dropped at its own bound.
    pub dropped: u64,
    pub related_roster: Vec<UnitId>,
    pub witnesses: Vec<serde_json::Value>,
    /// Related-unit witnesses removed because they named another owner/epoch/mission than the current one.
    #[serde(default)]
    pub stale_dropped: u64,
}

/// Actual retained decision from one child scope. A due record with no
/// positioning report stays explicitly empty; it is not a guessed branch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordedExecutionContext {
    pub platoon: u64,
    pub age_ticks: u64,
    pub context: DecisionContext,
    pub mission_recorded: Option<MissionKey>,
    pub ownership_recorded: Vec<ach_core::OwnershipRecord>,
    pub binding_matches_current: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReleaseRow {
    pub tick: Tick,
    pub reason: RowReason,
    pub product: ProductKey,
    pub phase: ProductPhase,
    pub progress: Option<f64>,
    pub product_body: Option<BodyFact>,
    pub blockers: Vec<BlockerFact>,
    pub product_controller: ControllerFact,
    pub decision: Option<DecisionContext>,
    /// Ticks between the attached decision record and this row (`None` when no decision is attached).
    pub decision_age_ticks: Option<u64>,
    #[serde(default)]
    pub execution_contexts: Vec<RecordedExecutionContext>,
    /// Facts this row could not provide, by name.
    pub unavailable: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReleaseTraceReport {
    pub schema_version: u32,
    pub settings: ReleaseTraceSettings,
    pub products: Vec<ProductRecord>,
    pub rows: Vec<ReleaseRow>,
    /// Rows were dropped (cap reached). Missing rows after this are unavailable, never proof of no blockage.
    pub truncated: bool,
    pub rows_dropped: u64,
    pub products_dropped: u64,
    pub notes: Vec<String>,
}

/// One tick of one side's inputs, all of it already recorded elsewhere in the run.
pub struct TickInput<'a> {
    pub tick: Tick,
    pub side: u8,
    /// Construction events drained for this side this tick.
    pub events: &'a [ConstructionEvent],
    /// Frames the engine reported `FactoryReleased` this tick.
    pub engine_released_frames: &'a [UnitId],
    /// The factory unit each job was built by, for the jobs in `events`.
    pub job_builders: &'a BTreeMap<JobId, UnitId>,
    pub factories: &'a BTreeSet<UnitId>,
    pub bodies: &'a [BodyFact],
    pub controllers: &'a BTreeMap<UnitId, ControllerFact>,
}

type ControllerState = (UnitId, Option<ControllerId>, Option<u64>, Option<MissionKey>);

#[derive(Debug)]
struct Tracked {
    record: ProductRecord,
    last_row_tick: Option<Tick>,
    last_blockers: Vec<UnitId>,
    last_controllers: Vec<ControllerState>,
}

#[derive(Debug)]
pub struct ReleaseTrace {
    settings: ReleaseTraceSettings,
    tracked: BTreeMap<ProductKey, Tracked>,
    products_closed: Vec<ProductRecord>,
    rows: Vec<ReleaseRow>,
    bytes: usize,
    truncated: bool,
    rows_dropped: u64,
    products_dropped: u64,
    latest_decision: Option<DecisionContext>,
    executions: BTreeMap<u64, DecisionContext>,
    execution_missions: BTreeMap<u64, Option<MissionKey>>,
    execution_ownership: BTreeMap<u64, Vec<ach_core::OwnershipRecord>>,
    related: BTreeSet<UnitId>,
    notes: Vec<String>,
}

impl ReleaseTrace {
    pub fn new(settings: ReleaseTraceSettings) -> Result<Self, String> {
        settings.validate()?;
        Ok(Self {
            settings,
            tracked: BTreeMap::new(),
            products_closed: Vec::new(),
            rows: Vec::new(),
            bytes: 0,
            truncated: false,
            rows_dropped: 0,
            products_dropped: 0,
            latest_decision: None,
            executions: BTreeMap::new(),
            execution_missions: BTreeMap::new(),
            execution_ownership: BTreeMap::new(),
            related: BTreeSet::new(),
            notes: Vec::new(),
        })
    }

    /// Cheap pre-check for the runner: building snapshot-derived inputs is only worth doing when a product is
    /// tracked or one is being placed this tick.
    pub fn needs_inputs(&self, events: &[ConstructionEvent]) -> bool {
        !self.tracked.is_empty()
            || events
                .iter()
                .any(|e| matches!(e.kind, ConstructionEventKind::Placed { .. }))
    }

    /// True while a full-work product is unreleased: the only time decision context is worth extracting.
    pub fn wants_decisions(&self) -> bool {
        self.tracked
            .values()
            .any(|t| t.record.phase == ProductPhase::FullProgressUnreleased)
    }

    /// Extract the related units' context from one serialized `DecisionRecord`. Pure reading; nothing is inferred.
    pub fn decision_json(&mut self, record: &serde_json::Value) {
        self.decision_json_with_cadences(record, &BTreeMap::new());
    }

    /// The host supplies the actual current configured cadence for each child,
    /// rather than this recorder guessing a default. Actual positioning/issued
    /// evidence can also identify an initial execution outside that cadence.
    pub fn decision_json_with_cadences(
        &mut self,
        record: &serde_json::Value,
        cadences: &BTreeMap<u64, u64>,
    ) {
        let Some(tick) = record.get("tick").and_then(serde_json::Value::as_u64) else {
            return;
        };
        let children = record
            .pointer("/team/platoons")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let prior = self.latest_decision.clone();
        let mut captured = false;
        for child in children {
            let Some(platoon) = child.get("platoon").and_then(id_of) else {
                continue;
            };
            let has_positioning = child
                .pointer("/decision/events")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|events| {
                    events.iter().any(|event| {
                        matches!(
                            event.get("event").and_then(serde_json::Value::as_str),
                            Some("combat_positioning" | "ingress_witness")
                        )
                    })
                });
            let has_command = child
                .pointer("/decision/issued")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|commands| {
                    commands
                        .iter()
                        .any(|command| issued_fact(command, &self.related).is_some())
                });
            let due = cadences
                .get(&platoon)
                .is_some_and(|cadence| *cadence > 0 && tick.is_multiple_of(*cadence));
            if !(has_positioning || due || (has_command && !cadences.contains_key(&platoon))) {
                continue;
            }
            if !self.executions.contains_key(&platoon) && self.executions.len() >= MAX_WITNESSES {
                self.truncated = true;
                if !self.notes.iter().any(|note| {
                    note == "execution context capacity reached; missing scopes are unavailable"
                }) {
                    self.notes.push(
                        "execution context capacity reached; missing scopes are unavailable".into(),
                    );
                }
                continue;
            }
            let mut scoped = record.clone();
            let mission = child.pointer("/decision/mission").and_then(|mission| {
                Some(MissionKey {
                    id: ach_core::MissionId(mission.get("id").and_then(id_of)?),
                    revision: mission.get("revision")?.as_u64()?.try_into().ok()?,
                })
            });
            scoped["team"]["platoons"] = serde_json::json!([child]);
            self.capture_decision_json(&scoped);
            if let Some(context) = self.latest_decision.clone() {
                self.executions.insert(platoon, context);
                self.execution_missions.insert(platoon, mission);
                // Child ownership is captured at that child's execution. The
                // parent snapshot may already reflect a later opening handoff.
                let ownership = scoped
                    .pointer("/team/platoons/0/decision/ownership")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|owner| {
                        let unit = UnitId(owner.get("unit").and_then(id_of)?);
                        self.related.contains(&unit).then_some(())?;
                        Some(ach_core::OwnershipRecord {
                            unit,
                            owner: ControllerId(owner.get("owner").and_then(id_of)?),
                            epoch: owner.get("epoch")?.as_u64()?,
                        })
                    })
                    .take(MAX_WITNESSES)
                    .collect();
                self.execution_ownership.insert(platoon, ownership);
                captured = true;
            }
        }
        if !captured {
            // Parent-only construction/utility commands remain separately
            // inspectable. Empty intervening ticks erase no execution witness.
            let has_command = record
                .get("issued")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|commands| {
                    commands
                        .iter()
                        .any(|command| issued_fact(command, &self.related).is_some())
                });
            if has_command {
                let mut scoped = record.clone();
                scoped["team"] = serde_json::json!({"platoons":[]});
                self.capture_decision_json(&scoped);
            } else {
                self.latest_decision = prior;
            }
        }
    }

    /// Reads core's `IngressWitnessBatch` wire (schema 1). An unknown schema or a malformed event is
    /// unavailable, not guessed. Only related units' witnesses are kept, bounded.
    fn ingress_batch(&self, event: &serde_json::Value) -> Option<IngressBatchFact> {
        let detail = event
            .get("detail")?
            .as_str()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())?;
        let schema = detail.get("schema")?.as_u64().filter(|schema| *schema == 1)?;
        let unit_of = |value: &serde_json::Value| value.get("unit").and_then(id_of).map(UnitId);
        Some(IngressBatchFact {
            schema,
            entry: detail.get("entry")?.as_str()?.to_owned(),
            tick: Tick(detail.get("tick")?.as_u64()?),
            movers: detail.get("movers")?.as_u64()?,
            dropped: detail.get("dropped")?.as_u64()?,
            related_roster: detail
                .get("roster")?
                .as_array()?
                .iter()
                .filter_map(|unit| id_of(unit).map(UnitId))
                .filter(|unit| self.related.contains(unit))
                .take(MAX_WITNESSES)
                .collect(),
            witnesses: detail
                .get("witnesses")?
                .as_array()?
                .iter()
                .filter(|witness| unit_of(witness).is_some_and(|unit| self.related.contains(&unit)))
                .take(MAX_WITNESSES)
                .cloned()
                .collect(),
            stale_dropped: 0,
        })
    }

    fn capture_decision_json(&mut self, record: &serde_json::Value) {
        if self.related.is_empty() {
            return;
        }
        let tick = record
            .get("tick")
            .and_then(serde_json::Value::as_u64)
            .map(Tick);
        let Some(tick) = tick else { return };
        let mut context = DecisionContext {
            tick,
            ..DecisionContext::default()
        };
        let top_ids: BTreeSet<u64> = record
            .get("issued")
            .and_then(serde_json::Value::as_array)
            .map(|list| list.iter().filter_map(|c| id_of(c.get("id")?)).collect())
            .unwrap_or_default();
        if let Some(list) = record.get("issued").and_then(serde_json::Value::as_array) {
            for command in list {
                if let Some(fact) = issued_fact(command, &self.related) {
                    context.issued_final.push(fact);
                }
            }
        }
        let platoons = record
            .pointer("/team/platoons")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        for platoon in &platoons {
            let child = platoon.get("decision");
            if let Some(list) = child
                .and_then(|d| d.get("issued"))
                .and_then(serde_json::Value::as_array)
            {
                for command in list {
                    let id = command.get("id").and_then(id_of);
                    if id.is_some_and(|id| !top_ids.contains(&id))
                        && let Some(fact) = issued_fact(command, &self.related)
                    {
                        context.child_proposals_not_final.push(fact);
                    }
                }
            }
            let events = child
                .and_then(|d| d.get("events"))
                .and_then(serde_json::Value::as_array);
            for event in events.into_iter().flatten() {
                if event.get("event").and_then(serde_json::Value::as_str) == Some("ingress_witness") {
                    context.ingress_batch_recorded = self.ingress_batch(event);
                    continue;
                }
                if event.get("event").and_then(serde_json::Value::as_str)
                    != Some("combat_positioning")
                {
                    continue;
                }
                let Some(detail) = event
                    .get("detail")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                else {
                    continue;
                };
                context.positioning_phase_recorded = detail
                    .get("phase")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned);
                for unit in detail
                    .get("blocked_units")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(unit) = unit
                        .as_u64()
                        .map(UnitId)
                        .filter(|u| self.related.contains(u))
                    {
                        context.blocked_units_recorded.push(unit);
                    }
                }
                for station in detail
                    .get("stations")
                    .and_then(serde_json::Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let unit = station
                        .get(0)
                        .and_then(serde_json::Value::as_u64)
                        .map(UnitId);
                    let point = station.get(1).and_then(point_of);
                    if let (Some(unit), Some(point)) = (unit, point)
                        && self.related.contains(&unit)
                    {
                        context.stations_recorded.push((unit, point));
                    }
                }
                let waypoints: Vec<(UnitId, Point2)> = detail
                    .get("travel_waypoints")
                    .and_then(serde_json::Value::as_array)
                    .map(|list| {
                        list.iter()
                            .filter_map(|entry| {
                                let unit = entry.get(0).and_then(id_of).map(UnitId)?;
                                let point = entry.get(1).and_then(point_of)?;
                                self.related.contains(&unit).then_some((unit, point))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                context.travel_waypoints_recorded =
                    Some(waypoints.iter().map(|(_, point)| *point).collect());
                context.travel_waypoints_by_unit = Some(waypoints);
            }
        }
        context.blocked_units_recorded.sort();
        context.blocked_units_recorded.dedup();
        self.latest_decision = Some(context);
    }

    /// Feed one side's tick. Cheap when nothing is tracked.
    pub fn observe(&mut self, input: TickInput<'_>) {
        for event in input.events {
            self.apply_event(&input, event);
        }
        for frame in input.engine_released_frames {
            for tracked in self.tracked.values_mut() {
                if tracked.record.key.side == input.side
                    && tracked.record.key.frame == *frame
                    && tracked.record.engine_factory_released_tick.is_none()
                {
                    tracked.record.engine_factory_released_tick = Some(input.tick);
                }
            }
        }
        let keys: Vec<ProductKey> = self
            .tracked
            .keys()
            .copied()
            .filter(|k| k.side == input.side)
            .collect();
        for key in keys {
            self.sample(&input, key);
        }
    }

    fn apply_event(&mut self, input: &TickInput<'_>, event: &ConstructionEvent) {
        let side = input.side;
        match &event.kind {
            ConstructionEventKind::Placed { project, frame } => {
                let Some(factory) = input
                    .job_builders
                    .get(&event.job)
                    .copied()
                    .filter(|f| input.factories.contains(f))
                else {
                    return;
                };
                let key = ProductKey {
                    side,
                    job: event.job,
                    project: *project,
                    frame: *frame,
                    factory,
                };
                if self.tracked.contains_key(&key) {
                    return;
                }
                if self.tracked.len() + self.products_closed.len() >= MAX_PRODUCTS {
                    self.products_dropped = self.products_dropped.saturating_add(1);
                    self.truncated = true;
                    return;
                }
                self.related.insert(*frame);
                self.related.insert(factory);
                self.tracked.insert(
                    key,
                    Tracked {
                        record: ProductRecord {
                            key,
                            phase: ProductPhase::Placed,
                            placed_tick: event.tick,
                            last_progress: None,
                            last_progress_tick: None,
                            full_progress_tick: None,
                            completed_tick: None,
                            activated_tick: None,
                            engine_factory_released_tick: None,
                            closed_tick: None,
                        },
                        last_row_tick: None,
                        last_blockers: Vec::new(),
                        last_controllers: Vec::new(),
                    },
                );
            }
            ConstructionEventKind::Progress {
                project, progress, ..
            } => {
                for t in self.tracked.values_mut().filter(|t| {
                    t.record.key.side == side
                        && t.record.key.job == event.job
                        && t.record.key.project == *project
                }) {
                    t.record.last_progress = Some(*progress);
                    t.record.last_progress_tick = Some(event.tick);
                    if *progress >= 1.0
                        && t.record.full_progress_tick.is_none()
                        && t.record.completed_tick.is_none()
                    {
                        t.record.full_progress_tick = Some(event.tick);
                        t.record.phase = ProductPhase::FullProgressUnreleased;
                    }
                }
            }
            ConstructionEventKind::Completed { project, frame } => {
                for t in self.tracked.values_mut().filter(|t| {
                    t.record.key.side == side
                        && t.record.key.job == event.job
                        && t.record.key.project == *project
                        && t.record.key.frame == *frame
                }) {
                    t.record.completed_tick = Some(event.tick);
                }
            }
            ConstructionEventKind::Activated { frame } => {
                for t in self
                    .tracked
                    .values_mut()
                    .filter(|t| t.record.key.side == side && t.record.key.frame == *frame)
                {
                    t.record.activated_tick = Some(event.tick);
                }
            }
            ConstructionEventKind::Canceled { .. } | ConstructionEventKind::Lost { .. } => {
                let phase = if matches!(event.kind, ConstructionEventKind::Canceled { .. }) {
                    ProductPhase::Canceled
                } else {
                    ProductPhase::Lost
                };
                for t in self
                    .tracked
                    .values_mut()
                    .filter(|t| t.record.key.side == side && t.record.key.job == event.job)
                {
                    // A loss never erases an exact release, including one reported in the same tick.
                    let witnessed = t.record.phase == ProductPhase::ReleasedWitnessed
                        || (t.record.completed_tick.is_some() && t.record.activated_tick.is_some());
                    if !witnessed && t.record.closed_tick.is_none() {
                        t.record.phase = phase;
                        t.record.closed_tick = Some(event.tick);
                    }
                }
            }
            _ => {}
        }
    }

    fn sample(&mut self, input: &TickInput<'_>, key: ProductKey) {
        let Some(tracked) = self.tracked.get_mut(&key) else {
            return;
        };
        // Exact release witness: Placed (tracked), Completed for this project and frame, and Activated afterwards.
        if tracked.record.phase != ProductPhase::ReleasedWitnessed
            && let (Some(done), Some(active)) =
                (tracked.record.completed_tick, tracked.record.activated_tick)
            && done >= tracked.record.placed_tick
            && active >= done
        {
            tracked.record.phase = ProductPhase::ReleasedWitnessed;
            tracked.record.closed_tick = Some(input.tick);
            self.write_row(input, key, RowReason::ReleaseWitness);
            self.close(key);
            return;
        }
        if tracked.record.closed_tick.is_some() {
            self.write_row(input, key, RowReason::Closed);
            self.close(key);
            return;
        }
        if tracked.record.phase != ProductPhase::FullProgressUnreleased {
            return;
        }
        let first = tracked.last_row_tick.is_none();
        let due = tracked.last_row_tick.is_some_and(|last| {
            input.tick.0.saturating_sub(last.0) >= self.settings.sample_interval
        });
        let (blockers, product_body) = self.blockers_of(input, &key);
        let ids: Vec<UnitId> = blockers.iter().map(|b| b.body.unit).collect();
        let controllers: Vec<_> = std::iter::once(key.frame)
            .chain(ids.iter().copied())
            .map(|u| {
                let c = input.controllers.get(&u).cloned().unwrap_or_default();
                (u, c.owner, c.epoch, c.mission)
            })
            .collect();
        let tracked = self.tracked.get_mut(&key).expect("tracked above");
        let blockers_changed = ids != tracked.last_blockers;
        let controller_changed = controllers != tracked.last_controllers;
        let reason = if first {
            Some(RowReason::FirstFullProgress)
        } else if blockers_changed {
            Some(RowReason::BlockersChanged)
        } else if controller_changed {
            Some(RowReason::ControllerChanged)
        } else if due {
            Some(RowReason::Periodic)
        } else {
            None
        };
        tracked.last_blockers = ids.clone();
        tracked.last_controllers = controllers;
        self.related.extend(ids);
        if let Some(reason) = reason {
            let _ = product_body;
            self.write_row(input, key, reason);
        }
    }

    fn blockers_of(
        &self,
        input: &TickInput<'_>,
        key: &ProductKey,
    ) -> (Vec<BlockerFact>, Option<BodyFact>) {
        let product = input.bodies.iter().find(|b| b.unit == key.frame).cloned();
        let Some(p) = &product else {
            return (Vec::new(), None);
        };
        let mut out = Vec::new();
        for body in input.bodies {
            if body.unit == key.frame || body.unit == key.factory || !body.active {
                continue;
            }
            let center = distance(p.position, body.position);
            let gap = match (p.radius, body.radius) {
                (Some(a), Some(b)) => Some(center - (a + b)),
                _ => None,
            };
            // Without both radii only an overlapping center can be listed honestly.
            let near = match gap {
                Some(g) => g <= self.settings.contact_margin,
                None => center <= self.settings.contact_margin,
            };
            if near {
                out.push(BlockerFact {
                    body: body.clone(),
                    gap,
                    controller: input
                        .controllers
                        .get(&body.unit)
                        .cloned()
                        .unwrap_or_default(),
                });
            }
        }
        out.sort_by_key(|b| b.body.unit);
        (out, product)
    }

    fn write_row(&mut self, input: &TickInput<'_>, key: ProductKey, reason: RowReason) {
        let (blockers, product_body) = self.blockers_of(input, &key);
        self.tracked.get_mut(&key).expect("tracked").last_row_tick = Some(input.tick);
        let mut unavailable = Vec::new();
        if product_body.is_none() {
            unavailable.push("product body in the actor snapshot".to_string());
        }
        if product_body.as_ref().is_some_and(|b| b.radius.is_none()) {
            unavailable.push("product body radius (blocker gaps unavailable)".to_string());
        }
        let controller = input.controllers.get(&key.frame).cloned();
        if controller.is_none() {
            unavailable
                .push("product controller context (not yet owned or not reported)".to_string());
        }
        let related: BTreeSet<UnitId> = std::iter::once(key.frame)
            .chain(std::iter::once(key.factory))
            .chain(blockers.iter().map(|blocker| blocker.body.unit))
            .collect();
        let platoons: BTreeSet<u64> = related
            .iter()
            .filter_map(|unit| input.controllers.get(unit).and_then(|c| c.platoon))
            .collect();
        let execution_contexts: Vec<RecordedExecutionContext> = platoons
            .iter()
            .filter_map(|platoon| {
                let context = self
                    .executions
                    .get(platoon)
                    .filter(|context| context.tick <= input.tick)?;
                let ownership_recorded: Vec<ach_core::OwnershipRecord> = self
                    .execution_ownership
                    .get(platoon)
                    .into_iter()
                    .flatten()
                    .filter(|owner| related.contains(&owner.unit))
                    .cloned()
                    .collect();
                let mission_recorded = self.execution_missions.get(platoon).copied().flatten();
                let subjects: Vec<_> = related
                    .iter()
                    .filter_map(|unit| {
                        input
                            .controllers
                            .get(unit)
                            .filter(|current| current.platoon == Some(*platoon))
                    })
                    .collect();
                let binding_matches_current = !subjects.is_empty()
                    && subjects.iter().all(|current| {
                        current.mission.is_some()
                            && current.mission == mission_recorded
                            && ownership_recorded.iter().any(|old| {
                                Some(old.unit) == current.unit
                                    && Some(old.owner) == current.owner
                                    && Some(old.epoch) == current.epoch
                            })
                    });
                let mut context = filter_context(context, &related);
                if !binding_matches_current {
                    context.positioning_phase_recorded = None;
                    context.travel_waypoints_recorded = None;
                    context.travel_waypoints_by_unit = None;
                    context.stations_recorded.clear();
                    context.blocked_units_recorded.clear();
                    context.ingress_batch_recorded = None;
                } else if let Some(batch) = &mut context.ingress_batch_recorded {
                    let before = batch.witnesses.len();
                    batch
                        .witnesses
                        .retain(|witness| batch.tick==context.tick && witness_matches_current(witness, input.controllers, context.tick));
                    batch.stale_dropped = (before - batch.witnesses.len()) as u64;
                }
                Some(RecordedExecutionContext {
                    platoon: *platoon,
                    age_ticks: input.tick.0 - context.tick.0,
                    context,
                    mission_recorded,
                    ownership_recorded,
                    binding_matches_current,
                })
            })
            .collect();
        if execution_contexts.iter().any(|context| {
            context
                .context
                .ingress_batch_recorded
                .as_ref()
                .is_some_and(|batch| batch.stale_dropped > 0)
        }) {
            unavailable.push("ingress witness names a different owner/epoch/mission than the current unit; dropped as unavailable".into());
        }
        if execution_contexts
            .iter()
            .any(|context| !context.binding_matches_current)
        {
            unavailable.push("retained child execution lacks matching unit/owner/epoch/mission; phase and waypoints unavailable".into());
        }
        let scoped_decision = if execution_contexts.len() == 1 {
            Some(execution_contexts[0].context.clone())
        } else if execution_contexts.len() > 1 {
            unavailable.push("multiple execution scopes: inspect execution_contexts; no aggregate phase is authoritative".into());
            None
        } else {
            if !platoons.is_empty() {
                unavailable.push("actual execution context for current owner platoon".into());
            }
            self.latest_decision.as_ref().map(|context| {
                let mut context = filter_context(context, &related);
                // A global fallback is only a parent command witness. It must
                // never borrow an unrelated child's positioning phase.
                context.positioning_phase_recorded = None;
                context.blocked_units_recorded.clear();
                context.stations_recorded.clear();
                context.travel_waypoints_recorded = None;
                context.travel_waypoints_by_unit = None;
                context.ingress_batch_recorded = None;
                context
            })
        };
        let (decision, age) = match &scoped_decision {
            Some(d) if d.tick <= input.tick => (Some(d.clone()), Some(input.tick.0 - d.tick.0)),
            _ => {
                unavailable.push("decision context".to_string());
                (None, None)
            }
        };
        let tracked = self.tracked.get(&key).expect("tracked");
        let row = ReleaseRow {
            tick: input.tick,
            reason,
            product: key,
            phase: tracked.record.phase,
            progress: tracked.record.last_progress,
            product_body,
            blockers,
            product_controller: controller.unwrap_or_default(),
            decision,
            decision_age_ticks: age,
            execution_contexts,
            unavailable,
        };
        let cost = serde_json::to_vec(&row).map_or(512, |v| v.len());
        if self.rows.len() >= self.settings.max_rows
            || self.bytes.saturating_add(cost) > self.settings.max_bytes
        {
            self.truncated = true;
            self.rows_dropped = self.rows_dropped.saturating_add(1);
            return;
        }
        self.bytes += cost;
        self.rows.push(row);
    }

    fn close(&mut self, key: ProductKey) {
        if let Some(t) = self.tracked.remove(&key) {
            self.products_closed.push(t.record);
        }
    }

    /// Final rows for products still open at the last tick, then the compact report.
    pub fn finish(mut self, last_inputs: &[TickInput<'_>], last_tick: Tick) -> ReleaseTraceReport {
        let keys: Vec<ProductKey> = self.tracked.keys().copied().collect();
        for key in keys {
            if let Some(input) = last_inputs.iter().find(|i| i.side == key.side)
                && self
                    .tracked
                    .get(&key)
                    .is_some_and(|t| t.record.phase == ProductPhase::FullProgressUnreleased)
            {
                self.write_row(input, key, RowReason::Final);
            }
        }
        let mut products: Vec<ProductRecord> = self
            .tracked
            .into_values()
            .map(|t| t.record)
            .chain(self.products_closed)
            .collect();
        products.sort_by_key(|p| p.key);
        if self.truncated {
            self.notes.push("rows were dropped at the cap; absence after truncation is unavailable, not proof of no blockage".into());
        }
        self.notes
            .push(format!("observed through tick {}", last_tick.0));
        ReleaseTraceReport {
            schema_version: RELEASE_TRACE_SCHEMA,
            settings: self.settings,
            products,
            rows: self.rows,
            truncated: self.truncated,
            rows_dropped: self.rows_dropped,
            products_dropped: self.products_dropped,
            notes: self.notes,
        }
    }
}

fn filter_context(context: &DecisionContext, units: &BTreeSet<UnitId>) -> DecisionContext {
    let mut result = context.clone();
    result
        .issued_final
        .retain(|command| units.contains(&command.unit));
    result
        .child_proposals_not_final
        .retain(|command| units.contains(&command.unit));
    result
        .blocked_units_recorded
        .retain(|unit| units.contains(unit));
    result
        .stations_recorded
        .retain(|(unit, _)| units.contains(unit));
    if let Some(batch) = &mut result.ingress_batch_recorded {
        batch.witnesses.retain(|witness| {
            witness
                .get("unit")
                .and_then(id_of)
                .is_some_and(|unit| units.contains(&UnitId(unit)))
        });
        batch.related_roster.retain(|unit| units.contains(unit));
    }
    if let Some(waypoints) = &mut result.travel_waypoints_by_unit {
        waypoints.retain(|(unit, _)| units.contains(unit));
        result.travel_waypoints_recorded =
            Some(waypoints.iter().map(|(_, point)| *point).collect());
    }
    result
}

impl ReleaseTraceReport {
    /// Combine the per-side reports of one run. Rows are ordered by (tick, side, product); nothing is re-derived.
    pub fn merge(reports: Vec<ReleaseTraceReport>) -> ReleaseTraceReport {
        let settings = reports
            .first()
            .map_or_else(ReleaseTraceSettings::default, |r| r.settings);
        let mut merged = ReleaseTraceReport {
            schema_version: RELEASE_TRACE_SCHEMA,
            settings,
            products: Vec::new(),
            rows: Vec::new(),
            truncated: false,
            rows_dropped: 0,
            products_dropped: 0,
            notes: Vec::new(),
        };
        for report in reports {
            merged.products.extend(report.products);
            merged.rows.extend(report.rows);
            merged.truncated |= report.truncated;
            merged.rows_dropped = merged.rows_dropped.saturating_add(report.rows_dropped);
            merged.products_dropped = merged
                .products_dropped
                .saturating_add(report.products_dropped);
            for note in report.notes {
                if !merged.notes.contains(&note) {
                    merged.notes.push(note);
                }
            }
        }
        merged.products.sort_by_key(|p| p.key);
        merged
            .rows
            .sort_by_key(|r| (r.tick, r.product.side, r.product.job, r.reason as u8));
        merged
    }
}

fn distance(a: Point2, b: Point2) -> f32 {
    ((a.x - b.x).powi(2) + (a.z - b.z).powi(2)).sqrt()
}
/// A recorded witness belongs to the current unit only if its recorded owner, epoch and mission equal
/// the current controller's. A witness with no owner (the unit had no proposal) can only be checked
/// against the mission; the caller's ownership binding still gates it. Unknown stays unavailable.
fn witness_matches_current(
    witness: &serde_json::Value,
    controllers: &BTreeMap<UnitId, ControllerFact>,
    execution_tick: Tick,
) -> bool {
    if witness.get("tick").and_then(serde_json::Value::as_u64)!=Some(execution_tick.0) {
        return false;
    }
    let Some(unit) = witness.get("unit").and_then(id_of).map(UnitId) else {
        return false;
    };
    let Some(current) = controllers.get(&unit) else {
        return false;
    };
    let mission = witness.get("mission").and_then(|mission| {
        Some(MissionKey {
            id: ach_core::MissionId(mission.get("id").and_then(id_of)?),
            revision: mission.get("revision")?.as_u64()?.try_into().ok()?,
        })
    });
    if mission.is_none() || mission != current.mission {
        return false;
    }
    match witness.get("owner") {
        None | Some(serde_json::Value::Null) => true,
        Some(owner) => {
            owner.as_u64().or_else(|| id_of(owner)).map(ControllerId) == current.owner
                && witness.get("epoch").and_then(serde_json::Value::as_u64) == current.epoch
                && current.owner.is_some()
        }
    }
}

fn id_of(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
}
fn point_of(value: &serde_json::Value) -> Option<Point2> {
    Some(Point2 {
        x: value.get("x")?.as_f64()? as f32,
        z: value.get("z")?.as_f64()? as f32,
    })
}
fn issued_fact(command: &serde_json::Value, related: &BTreeSet<UnitId>) -> Option<IssuedFact> {
    let body = command.get("command")?;
    let unit = id_of(body.get("unit").or_else(|| body.get("builder"))?).map(UnitId)?;
    if !related.contains(&unit) {
        return None;
    }
    Some(IssuedFact {
        id: command.get("id").and_then(id_of)?,
        owner: command.get("owner").and_then(id_of)?,
        epoch: command.get("epoch").and_then(serde_json::Value::as_u64)?,
        mission: command.get("mission").and_then(|m| {
            Some(MissionKey {
                id: ach_core::MissionId(id_of(m.get("id")?)?),
                revision: m.get("revision")?.as_u64()? as u32,
            })
        }),
        unit,
        kind: body
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown")
            .to_owned(),
        destination: body.get("destination").and_then(point_of),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_review_ingress_tick_must_equal_its_actual_execution_tick() {
        for (tick,batch_tick) in [(2549,2550),(2551,2550),(2550,2549),(2550,2551)] {
            let mut witness=witness_json(29,1042,3,5,serde_json::json!({"stage":"no_candidate","unplaced":true}));
            witness["tick"]=serde_json::json!(tick);
            let mut event=batch_event(vec![witness],1);
            let mut detail:serde_json::Value=serde_json::from_str(event["detail"].as_str().unwrap()).unwrap();
            detail["tick"]=serde_json::json!(batch_tick);
            event["detail"]=detail.to_string().into();
            let row=witnessed_row(witnessed_record(vec![event]),&controllers(1042,3));
            let batch=row.execution_contexts[0].context.ingress_batch_recorded.as_ref().unwrap();
            assert!(batch.witnesses.is_empty(),"mismatched per-unit tick {tick} cannot describe execution2550");
            assert_eq!(batch.stale_dropped,1);
        }
    }
    use ach_core::ResourceAmount;

    const FACTORY: UnitId = UnitId(10);
    const PRODUCT: UnitId = UnitId(31);
    const PEER: UnitId = UnitId(29);
    const FAR: UnitId = UnitId(77);

    fn event(job: u64, tick: u64, kind: ConstructionEventKind) -> ConstructionEvent {
        ConstructionEvent {
            job: JobId(job),
            tick: Tick(tick),
            kind,
        }
    }
    fn placed(job: u64, tick: u64) -> ConstructionEvent {
        event(
            job,
            tick,
            ConstructionEventKind::Placed {
                project: ConstructionId(34),
                frame: PRODUCT,
            },
        )
    }
    fn progress(job: u64, tick: u64, value: f64) -> ConstructionEvent {
        event(
            job,
            tick,
            ConstructionEventKind::Progress {
                project: ConstructionId(34),
                progress: value,
                spent: ResourceAmount::default(),
            },
        )
    }
    fn completed(job: u64, tick: u64) -> ConstructionEvent {
        event(
            job,
            tick,
            ConstructionEventKind::Completed {
                project: ConstructionId(34),
                frame: PRODUCT,
            },
        )
    }
    fn activated(job: u64, tick: u64) -> ConstructionEvent {
        event(
            job,
            tick,
            ConstructionEventKind::Activated { frame: PRODUCT },
        )
    }
    fn body(unit: UnitId, definition: &str, x: f32, radius: Option<f32>, active: bool) -> BodyFact {
        BodyFact {
            unit,
            definition: definition.into(),
            role: "combat".into(),
            position: Point2 { x, z: 3360.0 },
            radius,
            active,
        }
    }
    fn standard_bodies() -> Vec<BodyFact> {
        vec![
            body(FACTORY, "armlab", 2976.0, Some(42.0), true),
            body(PRODUCT, "armpw", 2923.0, Some(11.0), false),
            body(PEER, "armpw", 2901.0, Some(11.0), true),
            body(FAR, "armpw", 2000.0, Some(11.0), true),
        ]
    }
    fn controllers(peer_owner: u64, peer_epoch: u64) -> BTreeMap<UnitId, ControllerFact> {
        let mut map = BTreeMap::new();
        map.insert(
            PEER,
            ControllerFact {
                unit: Some(PEER),
                owner: Some(ControllerId(peer_owner)),
                epoch: Some(peer_epoch),
                platoon: Some(5),
                mission: Some(MissionKey {
                    id: ach_core::MissionId(5),
                    revision: 1,
                }),
                mission_kind: Some("defend".into()),
                mission_status: Some("active".into()),
            },
        );
        map
    }
    struct Fixture {
        builders: BTreeMap<JobId, UnitId>,
        factories: BTreeSet<UnitId>,
    }
    impl Fixture {
        fn new() -> Self {
            Self {
                builders: BTreeMap::from([(JobId(14), FACTORY)]),
                factories: BTreeSet::from([FACTORY]),
            }
        }
    }
    fn step(
        trace: &mut ReleaseTrace,
        fx: &Fixture,
        tick: u64,
        events: &[ConstructionEvent],
        bodies: &[BodyFact],
        controllers: &BTreeMap<UnitId, ControllerFact>,
    ) {
        trace.observe(TickInput {
            tick: Tick(tick),
            side: 0,
            events,
            engine_released_frames: &[],
            job_builders: &fx.builders,
            factories: &fx.factories,
            bodies,
            controllers,
        });
    }
    fn finish(
        trace: ReleaseTrace,
        fx: &Fixture,
        tick: u64,
        bodies: &[BodyFact],
        controllers: &BTreeMap<UnitId, ControllerFact>,
    ) -> ReleaseTraceReport {
        let input = TickInput {
            tick: Tick(tick),
            side: 0,
            events: &[],
            engine_released_frames: &[],
            job_builders: &fx.builders,
            factories: &fx.factories,
            bodies,
            controllers,
        };
        trace.finish(&[input], Tick(tick))
    }
    fn trace() -> ReleaseTrace {
        ReleaseTrace::new(ReleaseTraceSettings::default()).unwrap()
    }

    #[test]
    fn settings_are_validated() {
        assert!(ReleaseTraceSettings::default().validate().is_ok());
        for bad in [
            ReleaseTraceSettings {
                sample_interval: 0,
                ..Default::default()
            },
            ReleaseTraceSettings {
                max_rows: 0,
                ..Default::default()
            },
            ReleaseTraceSettings {
                max_bytes: 10,
                ..Default::default()
            },
            ReleaseTraceSettings {
                contact_margin: f32::NAN,
                ..Default::default()
            },
            ReleaseTraceSettings {
                contact_margin: -1.0,
                ..Default::default()
            },
        ] {
            assert!(ReleaseTrace::new(bad).is_err());
        }
    }

    #[test]
    fn progress_one_without_release_is_not_a_release_and_lists_only_own_active_bodies_in_contact() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(&mut t, &fx, 4600, &[placed(14, 4600)], &bodies, &map);
        step(&mut t, &fx, 4932, &[progress(14, 4932, 1.0)], &bodies, &map);
        assert!(t.wants_decisions());
        let report = finish(t, &fx, 9000, &bodies, &map);
        let product = &report.products[0];
        assert_eq!(product.phase, ProductPhase::FullProgressUnreleased);
        assert_eq!(
            (
                product.full_progress_tick,
                product.completed_tick,
                product.activated_tick
            ),
            (Some(Tick(4932)), None, None)
        );
        assert_eq!(report.rows[0].reason, RowReason::FirstFullProgress);
        let blockers: Vec<UnitId> = report.rows[0]
            .blockers
            .iter()
            .map(|b| b.body.unit)
            .collect();
        assert_eq!(
            blockers,
            vec![PEER],
            "the factory, the product itself, inactive bodies and far bodies are never blockers"
        );
        assert_eq!(
            report.rows[0].blockers[0].gap,
            Some(0.0),
            "radii 11 + 11 are exactly tangent at separation 22"
        );
        assert_eq!(report.rows.last().unwrap().reason, RowReason::Final);
        assert!(
            report
                .rows
                .iter()
                .all(|r| r.phase == ProductPhase::FullProgressUnreleased)
        );
    }

    #[test]
    fn an_exact_owned_release_witness_closes_the_product_and_a_later_loss_cannot_erase_it() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(&mut t, &fx, 100, &[placed(14, 100)], &bodies, &map);
        step(&mut t, &fx, 300, &[progress(14, 300, 1.0)], &bodies, &map);
        step(
            &mut t,
            &fx,
            301,
            &[completed(14, 301), activated(14, 301)],
            &bodies,
            &map,
        );
        step(
            &mut t,
            &fx,
            500,
            &[event(
                14,
                500,
                ConstructionEventKind::Lost {
                    project: Some(ConstructionId(34)),
                    spent: ResourceAmount::default(),
                },
            )],
            &bodies,
            &map,
        );
        let report = finish(t, &fx, 600, &bodies, &map);
        assert_eq!(report.products[0].phase, ProductPhase::ReleasedWitnessed);
        assert_eq!(
            (
                report.products[0].completed_tick,
                report.products[0].activated_tick
            ),
            (Some(Tick(301)), Some(Tick(301)))
        );
        assert!(
            report
                .rows
                .iter()
                .any(|r| r.reason == RowReason::ReleaseWitness)
        );
    }

    #[test]
    fn a_loss_reported_in_the_same_tick_as_a_real_release_does_not_erase_it() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1, 1);
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &map,
        );
        let lost = event(
            14,
            200,
            ConstructionEventKind::Lost {
                project: Some(ConstructionId(34)),
                spent: ResourceAmount::default(),
            },
        );
        step(
            &mut t,
            &fx,
            200,
            &[completed(14, 200), activated(14, 200), lost],
            &bodies,
            &map,
        );
        let report = finish(t, &fx, 300, &bodies, &map);
        assert_eq!(report.products[0].phase, ProductPhase::ReleasedWitnessed);
    }

    #[test]
    fn a_loss_before_any_completion_closes_the_product_as_lost_without_a_witness() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1, 1);
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &map,
        );
        let lost = event(
            14,
            150,
            ConstructionEventKind::Lost {
                project: Some(ConstructionId(34)),
                spent: ResourceAmount::default(),
            },
        );
        step(&mut t, &fx, 150, &[lost], &bodies, &map);
        let report = finish(t, &fx, 300, &bodies, &map);
        assert_eq!(report.products[0].phase, ProductPhase::Lost);
        assert_eq!(report.products[0].closed_tick, Some(Tick(150)));
        assert!(report.rows.iter().any(|r| r.reason == RowReason::Closed));
    }

    #[test]
    fn an_inactive_body_in_contact_is_not_listed_as_a_blocker() {
        let fx = Fixture::new();
        let mut t = trace();
        let mut bodies = standard_bodies();
        bodies.push(body(UnitId(41), "armrock", 2925.0, Some(12.0), false)); // overlapping but inactive
        let map = controllers(1, 1);
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &map,
        );
        let report = finish(t, &fx, 200, &bodies, &map);
        let listed: Vec<UnitId> = report.rows[0]
            .blockers
            .iter()
            .map(|b| b.body.unit)
            .collect();
        assert_eq!(listed, vec![PEER]);
    }

    #[test]
    fn completion_alone_is_not_a_witness_and_activation_alone_is_not_either() {
        for events in [vec![completed(14, 200)], vec![activated(14, 200)]] {
            let fx = Fixture::new();
            let mut t = trace();
            let bodies = standard_bodies();
            let map = controllers(1, 1);
            step(
                &mut t,
                &fx,
                100,
                &[placed(14, 100), progress(14, 100, 1.0)],
                &bodies,
                &map,
            );
            step(&mut t, &fx, 200, &events, &bodies, &map);
            let report = finish(t, &fx, 300, &bodies, &map);
            assert_ne!(report.products[0].phase, ProductPhase::ReleasedWitnessed);
        }
    }

    #[test]
    fn a_completed_or_activated_event_for_another_project_frame_or_side_is_not_a_witness() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1, 1);
        step(&mut t, &fx, 100, &[placed(14, 100)], &bodies, &map);
        let wrong_project = event(
            14,
            150,
            ConstructionEventKind::Completed {
                project: ConstructionId(99),
                frame: PRODUCT,
            },
        );
        let wrong_frame = event(
            14,
            150,
            ConstructionEventKind::Activated { frame: UnitId(555) },
        );
        let other_job = completed(15, 150);
        step(
            &mut t,
            &fx,
            150,
            &[wrong_project, wrong_frame, other_job],
            &bodies,
            &map,
        );
        let other_side_events = [completed(14, 151), activated(14, 151)];
        t.observe(TickInput {
            tick: Tick(151),
            side: 1,
            events: &other_side_events,
            engine_released_frames: &[],
            job_builders: &fx.builders,
            factories: &fx.factories,
            bodies: &bodies,
            controllers: &map,
        });
        let report = finish(t, &fx, 200, &bodies, &map);
        assert_eq!(report.products[0].phase, ProductPhase::Placed);
        assert_eq!(
            (
                report.products[0].completed_tick,
                report.products[0].activated_tick
            ),
            (None, None)
        );
    }

    #[test]
    fn jobs_not_built_by_a_factory_are_ignored() {
        let fx = Fixture {
            builders: BTreeMap::from([(JobId(14), UnitId(500))]),
            factories: BTreeSet::from([FACTORY]),
        };
        let mut t = trace();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 101, 1.0)],
            &bodies,
            &BTreeMap::new(),
        );
        let report = finish(t, &fx, 200, &bodies, &BTreeMap::new());
        assert!(report.products.is_empty() && report.rows.is_empty());
    }

    #[test]
    fn missing_optional_facts_stay_unavailable_and_never_become_blockers_by_guesswork() {
        let fx = Fixture::new();
        let mut t = trace();
        let no_product_body: Vec<BodyFact> = standard_bodies()
            .into_iter()
            .filter(|b| b.unit != PRODUCT)
            .collect();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 101, 1.0)],
            &no_product_body,
            &BTreeMap::new(),
        );
        let report = finish(t, &fx, 200, &no_product_body, &BTreeMap::new());
        let row = &report.rows[0];
        assert!(row.blockers.is_empty() && row.product_body.is_none());
        for needle in [
            "product body in the actor snapshot",
            "product controller context",
            "decision context",
        ] {
            assert!(
                row.unavailable.iter().any(|u| u.starts_with(needle)),
                "{needle}"
            );
        }
        assert_eq!(row.decision_age_ticks, None);
        // Without radii only an overlapping center can be listed; a near but not overlapping body is not guessed.
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = vec![
            body(PRODUCT, "armpw", 2923.0, None, false),
            body(PEER, "armpw", 2901.0, None, true),
            body(UnitId(40), "armpw", 2923.5, None, true),
        ];
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 101, 1.0)],
            &bodies,
            &BTreeMap::new(),
        );
        let report = finish(t, &fx, 200, &bodies, &BTreeMap::new());
        let listed: Vec<UnitId> = report.rows[0]
            .blockers
            .iter()
            .map(|b| b.body.unit)
            .collect();
        assert_eq!(listed, vec![UnitId(40)]);
        assert_eq!(report.rows[0].blockers[0].gap, None);
        assert!(
            report.rows[0]
                .unavailable
                .iter()
                .any(|u| u.contains("radius"))
        );
    }

    #[test]
    fn a_blocker_owner_epoch_or_mission_change_writes_a_row_and_unchanged_state_only_repeats_periodically()
     {
        let fx = Fixture::new();
        let mut t = ReleaseTrace::new(ReleaseTraceSettings {
            sample_interval: 30,
            ..Default::default()
        })
        .unwrap();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &controllers(1042, 2),
        );
        step(&mut t, &fx, 110, &[], &bodies, &controllers(1042, 2));
        step(&mut t, &fx, 120, &[], &bodies, &controllers(1042, 2));
        step(&mut t, &fx, 125, &[], &bodies, &controllers(1042, 3)); // epoch changed
        step(&mut t, &fx, 140, &[], &bodies, &controllers(1042, 3));
        step(&mut t, &fx, 156, &[], &bodies, &controllers(1042, 3)); // 31 ticks after the last row
        let mut moved = bodies.clone();
        moved[2].position.x = 2800.0; // the peer leaves contact
        step(&mut t, &fx, 157, &[], &moved, &controllers(1042, 3));
        let report = finish(t, &fx, 158, &moved, &controllers(1042, 3));
        let reasons: Vec<(u64, RowReason)> =
            report.rows.iter().map(|r| (r.tick.0, r.reason)).collect();
        assert_eq!(
            reasons,
            vec![
                (100, RowReason::FirstFullProgress),
                (125, RowReason::ControllerChanged),
                (156, RowReason::Periodic),
                (157, RowReason::BlockersChanged),
                (158, RowReason::Final),
            ]
        );
    }

    #[test]
    fn rows_are_bounded_and_truncation_never_loses_the_compact_product_records() {
        let fx = Fixture::new();
        let settings = ReleaseTraceSettings {
            max_rows: 2,
            sample_interval: 1,
            ..Default::default()
        };
        let mut t = ReleaseTrace::new(settings).unwrap();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &controllers(1, 1),
        );
        for tick in 101..120 {
            step(&mut t, &fx, tick, &[], &bodies, &controllers(1, 1));
        }
        step(
            &mut t,
            &fx,
            120,
            &[completed(14, 120), activated(14, 120)],
            &bodies,
            &controllers(1, 1),
        );
        let report = finish(t, &fx, 121, &bodies, &controllers(1, 1));
        assert_eq!(report.rows.len(), 2);
        assert!(report.truncated && report.rows_dropped > 0);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.contains("unavailable, not proof of no blockage"))
        );
        assert_eq!(
            report.products[0].phase,
            ProductPhase::ReleasedWitnessed,
            "the witness survives row truncation"
        );
        let tiny = ReleaseTraceSettings {
            max_bytes: 1024,
            ..Default::default()
        };
        let mut t = ReleaseTrace::new(tiny).unwrap();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &controllers(1, 1),
        );
        for tick in 101..400 {
            step(
                &mut t,
                &fx,
                tick,
                &[],
                &bodies,
                &controllers(1, 1 + tick % 2),
            );
        }
        let report = finish(t, &fx, 400, &bodies, &controllers(1, 1));
        assert!(report.truncated);
        assert!(
            serde_json::to_vec(&report.rows).unwrap().len() <= 1024 + 600,
            "the byte ceiling holds within one row"
        );
    }

    #[test]
    fn the_product_count_is_bounded() {
        let mut fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        for n in 0..(MAX_PRODUCTS as u64 + 3) {
            fx.builders.insert(JobId(1000 + n), FACTORY);
            let e = event(
                1000 + n,
                10,
                ConstructionEventKind::Placed {
                    project: ConstructionId(n),
                    frame: UnitId(5000 + n),
                },
            );
            step(&mut t, &fx, 10, &[e], &bodies, &BTreeMap::new());
        }
        let report = finish(t, &fx, 20, &bodies, &BTreeMap::new());
        assert_eq!(report.products.len(), MAX_PRODUCTS);
        assert_eq!(report.products_dropped, 3);
        assert!(report.truncated);
    }

    #[test]
    fn engine_factory_released_is_recorded_separately_from_the_construction_witness() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &BTreeMap::new(),
        );
        t.observe(TickInput {
            tick: Tick(140),
            side: 0,
            events: &[],
            engine_released_frames: &[PRODUCT],
            job_builders: &fx.builders,
            factories: &fx.factories,
            bodies: &bodies,
            controllers: &BTreeMap::new(),
        });
        let report = finish(t, &fx, 150, &bodies, &BTreeMap::new());
        assert_eq!(
            report.products[0].engine_factory_released_tick,
            Some(Tick(140))
        );
        assert_eq!(
            report.products[0].phase,
            ProductPhase::FullProgressUnreleased,
            "an engine event is not the exact witness"
        );
    }

    fn record_json() -> serde_json::Value {
        serde_json::json!({
            "tick": 2550, "side": 0,
            "issued": [
                {"command": {"kind": "cancel_orders", "unit": "31"}, "epoch": 2, "id": "35", "mission": {"id": "1", "revision": 1}, "owner": "1030", "valid_until": 6000},
                {"command": {"kind": "cancel_orders", "unit": "99999"}, "epoch": 1, "id": "36", "mission": null, "owner": "3", "valid_until": 6000}
            ],
            "team": {"platoons": [{"platoon": "5", "decision": {
                "mission":{"id":"5","revision":1},
                "ownership":[{"unit":"29","owner":"1042","epoch":3},{"unit":"31","owner":"1030","epoch":2}],
                "issued": [
                    {"command": {"kind": "cancel_orders", "unit": "31"}, "epoch": 2, "id": "35", "mission": {"id": "1", "revision": 1}, "owner": "1030", "valid_until": 6000},
                    {"command": {"kind": "combat_intent", "unit": "29", "destination": {"x": 900.0, "z": 736.0}, "pursuit": false, "target": null}, "epoch": 3, "id": "99", "mission": null, "owner": "1042", "valid_until": 6000}
                ],
                "events": [
                    {"event": "combat_positioning", "tier": "unit", "unit": null, "detail": "{\"blocked_units\":[29,12345],\"phase\":\"formation\",\"stations\":[[29,{\"x\":700.0,\"z\":736.0}],[555,{\"x\":1.0,\"z\":1.0}]],\"travel_waypoints\":[]}"}
                ]}}]}
        })
    }

    #[test]
    fn decision_context_keeps_final_and_child_only_commands_apart_and_filters_to_related_units() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        t.decision_json(&record_json());
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let report = finish(t, &fx, 2560, &bodies, &controllers(1042, 3));
        let row = report
            .rows
            .iter()
            .find(|r| r.tick == Tick(2552))
            .expect("a controller-change row");
        let decision = row
            .decision
            .as_ref()
            .expect("the 2550 record attaches to the 2552 row");
        assert_eq!(row.decision_age_ticks, Some(2));
        assert_eq!(decision.tick, Tick(2550));
        assert_eq!(decision.issued_final.len(), 1, "unit 99999 is not related");
        assert_eq!(
            (
                decision.issued_final[0].id,
                decision.issued_final[0].owner,
                decision.issued_final[0].epoch,
                decision.issued_final[0].kind.as_str()
            ),
            (35, 1030, 2, "cancel_orders")
        );
        assert_eq!(
            decision.issued_final[0].mission,
            Some(MissionKey {
                id: ach_core::MissionId(1),
                revision: 1
            })
        );
        assert_eq!(decision.child_proposals_not_final.len(), 1);
        assert_eq!(decision.child_proposals_not_final[0].id, 99);
        assert_eq!(
            decision.child_proposals_not_final[0].destination,
            Some(Point2 { x: 900.0, z: 736.0 })
        );
        assert_eq!(
            decision.blocked_units_recorded,
            vec![PEER],
            "unit 12345 is not related"
        );
        assert_eq!(
            decision.stations_recorded,
            vec![(PEER, Point2 { x: 700.0, z: 736.0 })]
        );
        assert_eq!(decision.travel_waypoints_recorded, Some(vec![]));
        assert_eq!(
            decision.positioning_phase_recorded.as_deref(),
            Some("formation")
        );
    }

    #[test]
    fn execution_report_survives_empty_off_cadence_record_with_truthful_age() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        t.decision_json(&record_json());
        t.decision_json(&serde_json::json!({"tick":2551,"side":0,"issued":[],
            "team":{"platoons":[{"platoon":"5","decision":{"issued":[],"events":[]}}]}}));
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let report = finish(t, &fx, 2560, &bodies, &controllers(1042, 3));
        let row = report.rows.iter().find(|r| r.tick == Tick(2552)).unwrap();
        let context = row.decision.as_ref().unwrap();
        assert_eq!(
            context.tick,
            Tick(2550),
            "empty off-cadence record must not erase actual execution"
        );
        assert_eq!(row.decision_age_ticks, Some(2));
        assert_eq!(
            context.positioning_phase_recorded.as_deref(),
            Some("formation")
        );
    }

    #[test]
    fn unrelated_platoon_cannot_overwrite_blocker_execution_phase() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        let mut record = record_json();
        record["team"]["platoons"].as_array_mut().unwrap().push(serde_json::json!({
            "platoon":"99","decision":{"issued":[],"events":[{"event":"combat_positioning",
                "detail":"{\"phase\":\"screen_superior\",\"stations\":[[99999,{\"x\":1,\"z\":1}]],\"blocked_units\":[],\"travel_waypoints\":[]}"}]}}));
        t.decision_json(&record);
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let report = finish(t, &fx, 2560, &bodies, &controllers(1042, 3));
        let row = report.rows.iter().find(|r| r.tick == Tick(2552)).unwrap();
        assert_eq!(
            row.decision
                .as_ref()
                .unwrap()
                .positioning_phase_recorded
                .as_deref(),
            Some("formation")
        );
    }

    #[test]
    fn actual_positioning_waypoint_tuples_are_preserved_and_scoped_to_unit() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        let mut record = record_json();
        let detail = &mut record["team"]["platoons"][0]["decision"]["events"][0]["detail"];
        let mut parsed: serde_json::Value = serde_json::from_str(detail.as_str().unwrap()).unwrap();
        parsed["travel_waypoints"] =
            serde_json::json!([[29,{"x":2800.0,"z":3400.0}],[99999,{"x":9.0,"z":9.0}]]);
        *detail = serde_json::Value::String(parsed.to_string());
        t.decision_json(&record);
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let report = finish(t, &fx, 2560, &bodies, &controllers(1042, 3));
        let row = report.rows.iter().find(|r| r.tick == Tick(2552)).unwrap();
        assert_eq!(
            row.decision.as_ref().unwrap().travel_waypoints_recorded,
            Some(vec![Point2 {
                x: 2800.0,
                z: 3400.0
            }])
        );
    }

    #[test]
    fn configured_execution_cadence_preserves_phase_across_an_off_tick_command_and_records_empty_due_tick()
     {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        let cadences = BTreeMap::from([(5, 15)]);
        t.decision_json_with_cadences(&record_json(), &cadences);
        let mut off = record_json();
        off["tick"] = 2551.into();
        off["team"]["platoons"][0]["decision"]["events"] = serde_json::json!([]);
        t.decision_json_with_cadences(&off, &cadences);
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let context = t.rows.last().unwrap().execution_contexts.first().unwrap();
        assert_eq!(context.context.tick, Tick(2550));
        assert_eq!(context.age_ticks, 2);
        assert_eq!(
            context.context.positioning_phase_recorded.as_deref(),
            Some("formation")
        );
        let empty = serde_json::json!({"tick":2565,"issued":[],"team":{"platoons":[
                {"platoon":"5","decision":{"issued":[],"events":[],"mission":{"id":"5","revision":1},
                    "ownership":[{"unit":"29","owner":"1042","epoch":4}]}}]}});
        t.decision_json_with_cadences(&empty, &cadences);
        step(&mut t, &fx, 2566, &[], &bodies, &controllers(1042, 4));
        let context = t.rows.last().unwrap().execution_contexts.first().unwrap();
        assert_eq!(context.context.tick, Tick(2565));
        assert_eq!(context.age_ticks, 1);
        assert_eq!(
            context.context.positioning_phase_recorded, None,
            "empty due record is unknown, never an inferred held/no-route branch"
        );
    }

    #[test]
    fn final_actor_input_flushes_exact_horizon_pose_and_retained_execution_age() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        let map = controllers(1042, 2);
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &map,
        );
        t.decision_json(&record_json());
        let report = finish(t, &fx, 2560, &bodies, &map);
        let row = report
            .rows
            .iter()
            .find(|row| row.reason == RowReason::Final)
            .unwrap();
        assert_eq!(row.tick, Tick(2560));
        assert_eq!(
            row.product_body.as_ref().unwrap().position,
            Point2 { x: 2923., z: 3360. }
        );
        assert_eq!(row.decision_age_ticks, Some(10));
        assert_eq!(row.execution_contexts[0].context.tick, Tick(2550));
    }

    #[test]
    fn changed_owner_epoch_mission_or_new_member_cannot_inherit_retained_phase_or_waypoint() {
        for changed in ["owner", "epoch", "mission", "new_member"] {
            let fx = Fixture::new();
            let mut t = trace();
            let mut bodies = standard_bodies();
            let map = controllers(1042, 2);
            step(
                &mut t,
                &fx,
                2500,
                &[placed(14, 2500), progress(14, 2500, 1.0)],
                &bodies,
                &map,
            );
            let mut record = record_json();
            // A later parent snapshot is not the child's execution witness.
            record["ownership"] = serde_json::json!([{"unit":"77","owner":"1042","epoch":3}]);
            t.decision_json(&record);
            let mut changed_map = controllers(1042, 3);
            match changed {
                "owner" => changed_map.get_mut(&PEER).unwrap().owner = Some(ControllerId(999)),
                "epoch" => changed_map.get_mut(&PEER).unwrap().epoch = Some(4),
                "mission" => {
                    changed_map
                        .get_mut(&PEER)
                        .unwrap()
                        .mission
                        .as_mut()
                        .unwrap()
                        .revision = 2
                }
                _ => {
                    bodies
                        .iter_mut()
                        .find(|body| body.unit == PEER)
                        .unwrap()
                        .position
                        .x = 2000.;
                    bodies
                        .iter_mut()
                        .find(|body| body.unit == FAR)
                        .unwrap()
                        .position
                        .x = 2901.;
                    let mut new = changed_map[&PEER].clone();
                    new.unit = Some(FAR);
                    changed_map.insert(FAR, new);
                }
            }
            step(&mut t, &fx, 2552, &[], &bodies, &changed_map);
            let report = finish(t, &fx, 2560, &bodies, &changed_map);
            let row = report
                .rows
                .iter()
                .find(|row| row.tick == Tick(2552))
                .unwrap();
            let context = row.decision.as_ref().unwrap();
            assert_eq!(
                context.positioning_phase_recorded, None,
                "{changed} cannot borrow phase"
            );
            assert_eq!(
                context.travel_waypoints_recorded, None,
                "{changed} cannot borrow waypoint authority"
            );
        }
    }

    #[test]
    fn a_decision_newer_than_the_row_is_not_attached_and_no_branch_is_inferred() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            2500,
            &[placed(14, 2500), progress(14, 2500, 1.0)],
            &bodies,
            &controllers(1, 1),
        );
        t.decision_json(&record_json()); // tick 2550
        step(&mut t, &fx, 2510, &[], &bodies, &controllers(1, 2));
        let report = finish(t, &fx, 2520, &bodies, &controllers(1, 2));
        let row = report.rows.iter().find(|r| r.tick == Tick(2510)).unwrap();
        assert!(row.decision.is_none() && row.unavailable.iter().any(|u| u == "decision context"));
        let text = serde_json::to_string(&report).unwrap();
        for forbidden in [
            "shooter",
            "attacker",
            "collision_reason",
            "no_route",
            "held",
            "engaged",
            "yield",
        ] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn inputs_are_only_built_when_a_product_is_tracked_or_being_placed() {
        let fx = Fixture::new();
        let mut t = trace();
        assert!(!t.needs_inputs(&[progress(14, 1, 0.5)]));
        assert!(t.needs_inputs(&[placed(14, 1)]));
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100)],
            &standard_bodies(),
            &BTreeMap::new(),
        );
        assert!(
            t.needs_inputs(&[]),
            "a tracked product keeps the inputs needed"
        );
    }

    #[test]
    fn merging_the_two_sides_orders_rows_and_sums_the_bounds() {
        let fx = Fixture::new();
        let bodies = standard_bodies();
        let map = controllers(1, 1);
        let mut a = trace();
        step(
            &mut a,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &map,
        );
        let a = finish(a, &fx, 200, &bodies, &map);
        let mut b = ReleaseTrace::new(ReleaseTraceSettings {
            max_rows: 1,
            sample_interval: 1,
            ..Default::default()
        })
        .unwrap();
        let fx1 = Fixture {
            builders: BTreeMap::from([(JobId(1000014), FACTORY)]),
            factories: BTreeSet::from([FACTORY]),
        };
        let ev = [
            event(
                1000014,
                90,
                ConstructionEventKind::Placed {
                    project: ConstructionId(34),
                    frame: PRODUCT,
                },
            ),
            event(
                1000014,
                90,
                ConstructionEventKind::Progress {
                    project: ConstructionId(34),
                    progress: 1.0,
                    spent: ResourceAmount::default(),
                },
            ),
        ];
        for tick in 90..93 {
            b.observe(TickInput {
                tick: Tick(tick),
                side: 1,
                events: if tick == 90 { &ev } else { &[] },
                engine_released_frames: &[],
                job_builders: &fx1.builders,
                factories: &fx1.factories,
                bodies: &bodies,
                controllers: &map,
            });
        }
        let b = b.finish(&[], Tick(93));
        assert!(b.truncated);
        let merged = ReleaseTraceReport::merge(vec![a, b]);
        assert_eq!(merged.products.len(), 2);
        assert!(merged.truncated && merged.rows_dropped > 0);
        let ticks: Vec<(u64, u8)> = merged
            .rows
            .iter()
            .map(|r| (r.tick.0, r.product.side))
            .collect();
        let mut sorted = ticks.clone();
        sorted.sort();
        assert_eq!(ticks, sorted);
        assert_eq!(ReleaseTraceReport::merge(vec![]).rows.len(), 0);
    }

    #[test]
    fn the_report_round_trips_through_json() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(
            &mut t,
            &fx,
            100,
            &[placed(14, 100), progress(14, 100, 1.0)],
            &bodies,
            &controllers(7, 1),
        );
        let report = finish(t, &fx, 120, &bodies, &controllers(7, 1));
        let text = serde_json::to_string(&report).unwrap();
        assert_eq!(
            serde_json::from_str::<ReleaseTraceReport>(&text).unwrap(),
            report
        );
    }

    // ---- ACH-1223: typed factory station/ingress witnesses ----

    /// Mirrors core's `IngressWitnessBatch` wire after the runtime's id stringification.
    fn witness_json(unit: u64, owner: u64, epoch: u64, mission_id: u64, stage: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "unit": unit.to_string(), "owner": owner, "epoch": epoch,
            "mission": {"id": mission_id.to_string(), "revision": 1}, "tick": 2550,
            "decision": stage,
            "route": {"query_issued": true, "length_cap": 1024.0, "measured_length": 1514.2, "accepted": false},
            "unknown": []
        })
    }

    fn batch_event(witnesses: Vec<serde_json::Value>, schema: u64) -> serde_json::Value {
        let detail = serde_json::json!({
            "schema": schema, "tick": 2550, "mission": {"id": "5", "revision": 1}, "entry": "evaluated",
            "lanes_present": true, "movers": 1, "roster": [29, 77], "witnesses": witnesses, "dropped": 0
        });
        serde_json::json!({"event": "ingress_witness", "tier": "unit", "unit": null, "detail": detail.to_string()})
    }

    fn witnessed_record(events: Vec<serde_json::Value>) -> serde_json::Value {
        let mut record = record_json();
        record["team"]["platoons"][0]["decision"]["events"] = serde_json::Value::Array(events);
        record
    }

    fn over_cap() -> serde_json::Value {
        serde_json::json!({"stage": "ingress_refused", "refusal": {"kind": "route_length_over_cap"}})
    }

    fn witnessed_row(record: serde_json::Value, now: &BTreeMap<UnitId, ControllerFact>) -> ReleaseRow {
        witnessed_row_with(record, &controllers(1042, 2), now)
    }

    fn witnessed_row_with(
        record: serde_json::Value,
        before: &BTreeMap<UnitId, ControllerFact>,
        now: &BTreeMap<UnitId, ControllerFact>,
    ) -> ReleaseRow {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(&mut t, &fx, 2500, &[placed(14, 2500), progress(14, 2500, 1.0)], &bodies, before);
        t.decision_json(&record);
        step(&mut t, &fx, 2552, &[], &bodies, now);
        finish(t, &fx, 2560, &bodies, now).rows.into_iter().find(|r| r.tick == Tick(2552)).expect("row")
    }

    #[test]
    fn matching_ingress_witness_is_retained_for_related_units_only() {
        let record = witnessed_record(vec![batch_event(
            vec![witness_json(29, 1042, 3, 5, over_cap()), witness_json(99999, 7, 1, 5, over_cap())],
            1,
        )]);
        let row = witnessed_row(record, &controllers(1042, 3));
        let batch = row.execution_contexts[0].context.ingress_batch_recorded.as_ref().expect("batch");
        assert_eq!((batch.schema, batch.entry.as_str(), batch.tick, batch.movers), (1, "evaluated", Tick(2550), 1));
        assert_eq!(batch.witnesses.len(), 1, "unit 99999 is not a related unit");
        assert_eq!(batch.witnesses[0]["decision"]["refusal"]["kind"], "route_length_over_cap");
        assert_eq!(batch.witnesses[0]["route"]["measured_length"], 1514.2);
        assert_eq!(batch.related_roster, vec![UnitId(29)]);
        assert_eq!(batch.stale_dropped, 0);
        // The single-scope decision exposes the same recorded batch.
        assert_eq!(row.decision.as_ref().unwrap().ingress_batch_recorded.as_ref(), Some(batch));
    }

    #[test]
    fn ingress_witness_for_another_owner_epoch_or_mission_is_dropped_not_repaired() {
        for (name, witness) in [
            ("old owner", witness_json(29, 1030, 3, 5, over_cap())),
            ("old epoch", witness_json(29, 1042, 2, 5, over_cap())),
            ("other mission", witness_json(29, 1042, 3, 6, over_cap())),
        ] {
            let record = witnessed_record(vec![batch_event(vec![witness], 1)]);
            let row = witnessed_row(record, &controllers(1042, 3));
            let batch = row.execution_contexts[0].context.ingress_batch_recorded.as_ref().expect(name);
            assert!(batch.witnesses.is_empty(), "{name}");
            assert_eq!(batch.stale_dropped, 1, "{name}");
            assert!(row.unavailable.iter().any(|u| u.contains("ingress witness names a different")), "{name}");
        }
    }

    #[test]
    fn ingress_witness_needs_the_execution_binding_and_a_known_schema() {
        // The current epoch moved on after the child executed: the whole scope is unavailable.
        let record = witnessed_record(vec![batch_event(vec![witness_json(29, 1042, 3, 5, over_cap())], 1)]);
        let row = witnessed_row(record.clone(), &controllers(1042, 4));
        assert!(row.execution_contexts[0].context.ingress_batch_recorded.is_none());
        assert!(!row.execution_contexts[0].binding_matches_current);
        // An unknown schema is unavailable, never guessed.
        let record = witnessed_record(vec![batch_event(vec![witness_json(29, 1042, 3, 5, over_cap())], 2)]);
        let row = witnessed_row(record, &controllers(1042, 3));
        assert!(row.execution_contexts[0].context.ingress_batch_recorded.is_none());
    }

    #[test]
    fn a_witness_event_alone_opens_the_scope_and_survives_an_off_cadence_record() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(&mut t, &fx, 2500, &[placed(14, 2500), progress(14, 2500, 1.0)], &bodies, &controllers(1042, 2));
        let cadences = BTreeMap::from([(5, 15)]);
        // The positioner ran without producing a positioning report: only the witness batch exists. The
        // tick is off the configured cadence and the child issued nothing, so only the event can open the scope.
        let mut record = witnessed_record(vec![batch_event(vec![witness_json(29, 1042, 3, 5, over_cap())], 1)]);
        record["tick"] = 2551.into();
        // The batch and each row were recorded by this same actual execution.
        let detail=&mut record["team"]["platoons"][0]["decision"]["events"][0]["detail"];
        let mut batch:serde_json::Value=serde_json::from_str(detail.as_str().unwrap()).unwrap();
        batch["tick"]=2551.into();batch["witnesses"][0]["tick"]=2551.into();
        *detail=batch.to_string().into();
        record["team"]["platoons"][0]["decision"]["issued"] = serde_json::json!([]);
        record["issued"] = serde_json::json!([]);
        t.decision_json_with_cadences(&record, &cadences);
        let mut off = record_json();
        off["tick"] = 2552.into();
        off["team"]["platoons"][0]["decision"]["events"] = serde_json::json!([]);
        off["team"]["platoons"][0]["decision"]["issued"] = serde_json::json!([]);
        off["issued"] = serde_json::json!([]);
        t.decision_json_with_cadences(&off, &cadences);
        step(&mut t, &fx, 2553, &[], &bodies, &controllers(1042, 3));
        let context = t.rows.last().unwrap().execution_contexts.first().expect("scope opened by the witness event alone");
        assert_eq!(context.context.tick, Tick(2551));
        assert_eq!(context.age_ticks, 2);
        assert_eq!(context.context.ingress_batch_recorded.as_ref().unwrap().witnesses.len(), 1);
    }

    #[test]
    fn a_witness_never_leaks_through_the_parent_only_fallback() {
        // No current platoon for the related unit: only the parent-command fallback is available.
        let mut map = controllers(1042, 3);
        map.get_mut(&PEER).unwrap().platoon = None;
        let record = witnessed_record(vec![batch_event(vec![witness_json(29, 1042, 3, 5, over_cap())], 1)]);
        let row = witnessed_row_with(record, &controllers(1042, 2), &map);
        assert!(row.execution_contexts.is_empty());
        assert!(row.decision.as_ref().is_none_or(|d| d.ingress_batch_recorded.is_none()));
    }

    #[test]
    fn no_witness_means_no_field_on_the_wire() {
        let fx = Fixture::new();
        let mut t = trace();
        let bodies = standard_bodies();
        step(&mut t, &fx, 2500, &[placed(14, 2500), progress(14, 2500, 1.0)], &bodies, &controllers(1042, 2));
        t.decision_json(&record_json());
        step(&mut t, &fx, 2552, &[], &bodies, &controllers(1042, 3));
        let report = finish(t, &fx, 2560, &bodies, &controllers(1042, 3));
        assert!(!serde_json::to_string(&report).unwrap().contains("ingress"));
        let row = report.rows.iter().find(|r| r.tick == Tick(2552)).unwrap();
        assert!(row.execution_contexts[0].context.ingress_batch_recorded.is_none());
    }

    #[test]
    fn witness_without_a_recorded_owner_is_checked_against_the_mission_only() {
        let mut none = witness_json(29, 0, 0, 5, serde_json::json!({"stage": "no_proposal", "command": null}));
        none["owner"] = serde_json::Value::Null;
        none["epoch"] = serde_json::Value::Null;
        let record = witnessed_record(vec![batch_event(vec![none.clone()], 1)]);
        let row = witnessed_row(record, &controllers(1042, 3));
        assert_eq!(row.execution_contexts[0].context.ingress_batch_recorded.as_ref().unwrap().witnesses.len(), 1);
        none["mission"]["id"] = "9".into();
        let record = witnessed_record(vec![batch_event(vec![none], 1)]);
        let row = witnessed_row(record, &controllers(1042, 3));
        assert_eq!(row.execution_contexts[0].context.ingress_batch_recorded.as_ref().unwrap().stale_dropped, 1);
    }
}
