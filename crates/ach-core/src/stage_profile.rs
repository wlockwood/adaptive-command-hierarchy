//! Opt-in, observe-only controller stage timers and counters (ACH-1093).
//!
//! Principle: observe, never steer. Timers read only the host monotonic clock.
//! Counters read data the controller already holds. Nothing here feeds back
//! into decisions, RNG, command order or any state hash, and no referee field
//! is reachable from this module.
//!
//! Disabled is the default. While no [`Session`] is active on the current
//! thread, [`scope`] and [`count`] perform one thread-local bool read and
//! never call `Instant::now`. A bot opts in with
//! `HierarchyBot::enable_stage_profile`; the configuration (and therefore its
//! identity fingerprint) is untouched.
//!
//! Timing scopes are inclusive and may nest (for example `allocate_slots`
//! runs inside `combat_positioning`); stage totals therefore must not be
//! summed. Output size is bounded by construction: two tick classes, a fixed
//! stage and counter set, a 24-bucket step-time histogram, and at most
//! [`SLOWEST_STEPS`] slowest-step rows, regardless of episode length.
use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    time::Instant,
};

pub const SCHEMA_VERSION: u32 = 1;
pub const HISTOGRAM_BUCKETS: usize = 24;
pub const SLOWEST_STEPS: usize = 16;

/// A timed controller scope. Order is stable; `name` is the wire name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// Whole `HierarchyBot::step` including validation and record build.
    StepTotal,
    Validate,
    /// Feedback acknowledgment, destruction witnesses, reconcile, legal targets, roster registration.
    Housekeeping,
    /// Strategy, deadlines/expiry, operations, reports, quartermaster and supply proposals.
    Cadence,
    /// Platoon live-member map, planner (and inference when Learned), intents.
    PlatoonPlan,
    /// The whole execution-cadence block.
    Execution,
    /// Per-squad formation select/execute, unit proposals and per-squad navigation redirects.
    SquadLoop,
    CombatPositioning,
    TerrainNavigation,
    Scout,
    SharedFire,
    SchedulerDrain,
    /// Final `DecisionRecord` assembly (roster records, feedback clone).
    TraceBuild,
    /// Nested in combat positioning.
    AllocateSlots,
    /// Nested in combat positioning.
    SteerTravel,
    /// Nested in combat positioning.
    FiringYields,
    /// Nested in terrain navigation: one grid search.
    RouteSearch,
    /// Event/report JSON construction and serialization (`plan_detail`), anywhere in the step.
    PlanDetail,
}

pub const STAGES: usize = 18;
pub const ALL_STAGES: [Stage; STAGES] = [
    Stage::StepTotal,
    Stage::Validate,
    Stage::Housekeeping,
    Stage::Cadence,
    Stage::PlatoonPlan,
    Stage::Execution,
    Stage::SquadLoop,
    Stage::CombatPositioning,
    Stage::TerrainNavigation,
    Stage::Scout,
    Stage::SharedFire,
    Stage::SchedulerDrain,
    Stage::TraceBuild,
    Stage::AllocateSlots,
    Stage::SteerTravel,
    Stage::FiringYields,
    Stage::RouteSearch,
    Stage::PlanDetail,
];

impl Stage {
    pub fn name(self) -> &'static str {
        match self {
            Self::StepTotal => "step_total",
            Self::Validate => "validate",
            Self::Housekeeping => "housekeeping",
            Self::Cadence => "cadence",
            Self::PlatoonPlan => "platoon_plan",
            Self::Execution => "execution",
            Self::SquadLoop => "squad_loop",
            Self::CombatPositioning => "combat_positioning",
            Self::TerrainNavigation => "terrain_navigation",
            Self::Scout => "scout",
            Self::SharedFire => "shared_fire",
            Self::SchedulerDrain => "scheduler_drain",
            Self::TraceBuild => "trace_build",
            Self::AllocateSlots => "allocate_slots",
            Self::SteerTravel => "steer_travel",
            Self::FiringYields => "firing_yields",
            Self::RouteSearch => "route_search",
            Self::PlanDetail => "plan_detail",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

/// Work counters. Counts are totals of the named event, not times.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Counter {
    /// `travel_separation::closest_approach` evaluations (suspect S1).
    ClosestApproach,
    /// `ActorSnapshot::own` linear lookups (suspect S3).
    OwnLookups,
    /// Slot requests passed to the allocator (suspect S2).
    AllocationRequests,
    /// Bytes of event/report JSON produced by `plan_detail` (suspect S6).
    PlanDetailBytes,
}

pub const COUNTERS: usize = 4;
pub const ALL_COUNTERS: [Counter; COUNTERS] = [
    Counter::ClosestApproach,
    Counter::OwnLookups,
    Counter::AllocationRequests,
    Counter::PlanDetailBytes,
];

impl Counter {
    pub fn name(self) -> &'static str {
        match self {
            Self::ClosestApproach => "closest_approach_calls",
            Self::OwnLookups => "own_lookups",
            Self::AllocationRequests => "allocation_requests",
            Self::PlanDetailBytes => "plan_detail_bytes",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickClass {
    /// `initial` or `tick % cadences.execution == 0`.
    Execution,
    Other,
}

/// Per-step scratch shared by all scopes on this thread.
#[derive(Clone, Copy, Debug)]
struct Scratch {
    ns: [u64; STAGES],
    calls: [u32; STAGES],
    counters: [u64; COUNTERS],
}

impl Scratch {
    const fn new() -> Self {
        Self {
            ns: [0; STAGES],
            calls: [0; STAGES],
            counters: [0; COUNTERS],
        }
    }
}

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
    static SCRATCH: RefCell<Scratch> = const { RefCell::new(Scratch::new()) };
}

/// RAII timing scope. Inert (no clock read) unless a [`Session`] is active.
#[must_use = "a scope measures until it is dropped"]
pub struct Scope {
    stage: Stage,
    start: Option<Instant>,
}

/// Open a timing scope. Costs one thread-local bool read when disabled.
#[inline]
pub fn scope(stage: Stage) -> Scope {
    let start = ACTIVE.with(Cell::get).then(Instant::now);
    Scope { stage, start }
}

impl Drop for Scope {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.start {
            let ns = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
            let index = self.stage.index();
            SCRATCH.with(|cell| {
                let mut scratch = cell.borrow_mut();
                scratch.ns[index] = scratch.ns[index].saturating_add(ns);
                scratch.calls[index] = scratch.calls[index].saturating_add(1);
            });
        }
    }
}

/// Add to a work counter. Costs one thread-local bool read when disabled.
#[inline]
pub fn count(counter: Counter, amount: u64) {
    if ACTIVE.with(Cell::get) {
        SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let index = counter.index();
            scratch.counters[index] = scratch.counters[index].saturating_add(amount);
        });
    }
}

/// True while a profiling session is active on this thread.
pub fn is_active() -> bool {
    ACTIVE.with(Cell::get)
}

/// One step's measurements.
#[derive(Clone, Debug)]
pub struct StepSample {
    ns: [u64; STAGES],
    calls: [u32; STAGES],
    counters: [u64; COUNTERS],
}

impl StepSample {
    pub fn stage_ns(&self, stage: Stage) -> u64 {
        self.ns[stage.index()]
    }
    pub fn stage_calls(&self, stage: Stage) -> u32 {
        self.calls[stage.index()]
    }
    pub fn counter(&self, counter: Counter) -> u64 {
        self.counters[counter.index()]
    }
}

/// Activates profiling on this thread until finished or dropped. Not
/// re-entrant: a nested `begin` is inert and `finish` returns `None`.
pub struct Session {
    owner: bool,
    start: Instant,
}

impl Session {
    pub fn begin() -> Self {
        let owner = !ACTIVE.with(Cell::get);
        if owner {
            SCRATCH.with(|cell| *cell.borrow_mut() = Scratch::new());
            ACTIVE.with(|active| active.set(true));
        }
        Self {
            owner,
            start: Instant::now(),
        }
    }
    pub fn finish(self) -> Option<StepSample> {
        if !self.owner {
            return None;
        }
        let total = u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let index = Stage::StepTotal.index();
            scratch.ns[index] = total;
            scratch.calls[index] = 1;
            Some(StepSample {
                ns: scratch.ns,
                calls: scratch.calls,
                counters: scratch.counters,
            })
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.owner {
            ACTIVE.with(|active| active.set(false));
        }
    }
}

/// Facts about the step known to the controller from its own legal snapshot.
#[derive(Clone, Copy, Debug)]
pub struct StepMeta {
    pub tick: u64,
    pub units: usize,
    pub contacts: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct StageAcc {
    calls: u64,
    total_ns: u64,
    max_step_ns: u64,
}

#[derive(Clone, Debug)]
struct ClassAcc {
    steps: u64,
    histogram: [u64; HISTOGRAM_BUCKETS],
    stages: [StageAcc; STAGES],
    counters: [u64; COUNTERS],
}

impl Default for ClassAcc {
    fn default() -> Self {
        Self {
            steps: 0,
            histogram: [0; HISTOGRAM_BUCKETS],
            stages: [StageAcc::default(); STAGES],
            counters: [0; COUNTERS],
        }
    }
}

#[derive(Clone, Debug)]
struct SlowStep {
    meta: StepMeta,
    class: TickClass,
    ns: [u64; STAGES],
    calls: [u32; STAGES],
    counters: [u64; COUNTERS],
}

/// Histogram bucket for a step time: bucket 0 is below 1,024 ns; bucket `i`
/// holds `[2^(9+i), 2^(10+i))` ns; the last bucket is unbounded above.
pub fn histogram_bucket(step_ns: u64) -> usize {
    let units = step_ns >> 10;
    ((u64::BITS - units.leading_zeros()) as usize).min(HISTOGRAM_BUCKETS - 1)
}

/// Bounded accumulation for one controller (one side).
#[derive(Clone, Debug, Default)]
pub struct StageProfile {
    execution: ClassAcc,
    other: ClassAcc,
    slowest: Vec<SlowStep>,
}

impl StageProfile {
    pub fn record(&mut self, class: TickClass, meta: StepMeta, sample: &StepSample) {
        let acc = match class {
            TickClass::Execution => &mut self.execution,
            TickClass::Other => &mut self.other,
        };
        acc.steps += 1;
        acc.histogram[histogram_bucket(sample.ns[Stage::StepTotal.index()])] += 1;
        for index in 0..STAGES {
            let stage = &mut acc.stages[index];
            stage.calls += u64::from(sample.calls[index]);
            stage.total_ns = stage.total_ns.saturating_add(sample.ns[index]);
            stage.max_step_ns = stage.max_step_ns.max(sample.ns[index]);
        }
        for index in 0..COUNTERS {
            acc.counters[index] = acc.counters[index].saturating_add(sample.counters[index]);
        }
        let ns = sample.ns[Stage::StepTotal.index()];
        let qualifies = self.slowest.len() < SLOWEST_STEPS
            || self
                .slowest
                .last()
                .is_some_and(|last| ns > last.ns[Stage::StepTotal.index()]);
        if qualifies {
            self.slowest.push(SlowStep {
                meta,
                class,
                ns: sample.ns,
                calls: sample.calls,
                counters: sample.counters,
            });
            // Slowest first; earlier tick wins ties so the table is stable.
            self.slowest.sort_by(|a, b| {
                b.ns[Stage::StepTotal.index()]
                    .cmp(&a.ns[Stage::StepTotal.index()])
                    .then(a.meta.tick.cmp(&b.meta.tick))
            });
            self.slowest.truncate(SLOWEST_STEPS);
        }
    }

    pub fn steps(&self) -> u64 {
        self.execution.steps + self.other.steps
    }

    /// Build the bounded report. `scope_cost_ns` is the measured cost of one
    /// empty scope (see [`measure_scope_cost_ns`]); pass `None` to omit it.
    pub fn report(&self, scope_cost_ns: Option<u64>) -> StageProfileReport {
        let total_calls: u64 = [&self.execution, &self.other]
            .iter()
            .flat_map(|class| class.stages.iter())
            .map(|stage| stage.calls)
            .sum();
        StageProfileReport {
            schema_version: SCHEMA_VERSION,
            clock: "std::time::Instant (host monotonic); inclusive nested scopes; stage totals must not be summed",
            execution: class_report(&self.execution),
            other: class_report(&self.other),
            slowest_steps: self.slowest.iter().map(slow_report).collect(),
            histogram_bucket_ns: "bucket 0: <1024; bucket i: [2^(9+i), 2^(10+i)); last bucket unbounded",
            scope_cost_ns,
            estimated_instrumentation_ns: scope_cost_ns.map(|cost| cost.saturating_mul(total_calls)),
        }
    }
}

fn class_report(class: &ClassAcc) -> ClassReport {
    ClassReport {
        steps: class.steps,
        step_time_histogram: class.histogram.to_vec(),
        stages: ALL_STAGES
            .iter()
            .map(|stage| {
                let acc = class.stages[stage.index()];
                // A scope that never ran in this class is unmeasured: null, not 0.
                let measured = acc.calls > 0;
                (
                    stage.name(),
                    StageReport {
                        calls: acc.calls,
                        total_ns: measured.then_some(acc.total_ns),
                        max_step_ns: measured.then_some(acc.max_step_ns),
                    },
                )
            })
            .collect(),
        counters: ALL_COUNTERS
            .iter()
            .map(|counter| (counter.name(), class.counters[counter.index()]))
            .collect(),
    }
}

fn slow_report(step: &SlowStep) -> SlowStepReport {
    SlowStepReport {
        tick: step.meta.tick,
        execution_tick: step.class == TickClass::Execution,
        own_units: step.meta.units,
        contacts: step.meta.contacts,
        step_ns: step.ns[Stage::StepTotal.index()],
        stage_ns: ALL_STAGES
            .iter()
            .filter(|stage| step.calls[stage.index()] > 0)
            .map(|stage| (stage.name(), step.ns[stage.index()]))
            .collect(),
        counters: ALL_COUNTERS
            .iter()
            .map(|counter| (counter.name(), step.counters[counter.index()]))
            .collect(),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StageReport {
    pub calls: u64,
    pub total_ns: Option<u64>,
    /// Largest single-step total for this stage (not a single-call maximum).
    pub max_step_ns: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ClassReport {
    pub steps: u64,
    pub step_time_histogram: Vec<u64>,
    pub stages: BTreeMap<&'static str, StageReport>,
    pub counters: BTreeMap<&'static str, u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SlowStepReport {
    pub tick: u64,
    pub execution_tick: bool,
    pub own_units: usize,
    pub contacts: usize,
    pub step_ns: u64,
    pub stage_ns: BTreeMap<&'static str, u64>,
    pub counters: BTreeMap<&'static str, u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StageProfileReport {
    pub schema_version: u32,
    pub clock: &'static str,
    pub histogram_bucket_ns: &'static str,
    pub execution: ClassReport,
    pub other: ClassReport,
    pub slowest_steps: Vec<SlowStepReport>,
    /// Measured cost of one empty scope on this host; `null` when not measured.
    pub scope_cost_ns: Option<u64>,
    /// `scope_cost_ns` times total scope entries; an estimate of added work, not a measurement.
    pub estimated_instrumentation_ns: Option<u64>,
}

/// Measured cost of one empty enabled scope (two clock reads plus a scratch
/// update), in nanoseconds. Runs a private session; safe to call from tests.
pub fn measure_scope_cost_ns(iterations: u32) -> u64 {
    let iterations = iterations.max(1);
    let session = Session::begin();
    if !session.owner {
        return 0;
    }
    let start = Instant::now();
    for _ in 0..iterations {
        let _scope = scope(Stage::PlanDetail);
    }
    let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
    drop(session);
    elapsed / u64::from(iterations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_step(work: impl FnOnce()) -> StepSample {
        let session = Session::begin();
        work();
        session.finish().expect("owning session")
    }

    #[test]
    fn disabled_scopes_and_counters_record_nothing_and_read_no_clock() {
        assert!(!is_active());
        {
            let scoped = scope(Stage::Validate);
            assert!(scoped.start.is_none());
        }
        count(Counter::OwnLookups, 9);
        let sample = run_step(|| {});
        assert_eq!(sample.stage_calls(Stage::Validate), 0);
        assert_eq!(sample.counter(Counter::OwnLookups), 0);
        assert!(!is_active());
    }

    #[test]
    fn enabled_scopes_count_calls_and_nest_inclusively() {
        let sample = run_step(|| {
            let outer = scope(Stage::CombatPositioning);
            for _ in 0..3 {
                let _inner = scope(Stage::AllocateSlots);
                count(Counter::AllocationRequests, 5);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            drop(outer);
        });
        assert_eq!(sample.stage_calls(Stage::AllocateSlots), 3);
        assert_eq!(sample.counter(Counter::AllocationRequests), 15);
        assert!(sample.stage_ns(Stage::AllocateSlots) >= 3_000_000);
        assert!(sample.stage_ns(Stage::CombatPositioning) >= sample.stage_ns(Stage::AllocateSlots));
        assert!(sample.stage_ns(Stage::StepTotal) >= sample.stage_ns(Stage::CombatPositioning));
        assert!(!is_active());
    }

    #[test]
    fn session_state_is_cleared_between_steps_and_nesting_is_inert() {
        let first = run_step(|| {
            let _scope = scope(Stage::Scout);
            count(Counter::ClosestApproach, 4);
        });
        assert_eq!(first.counter(Counter::ClosestApproach), 4);
        let second = run_step(|| {
            let nested = Session::begin();
            assert!(nested.finish().is_none());
            assert!(is_active(), "an inert nested session must not deactivate");
        });
        assert_eq!(second.counter(Counter::ClosestApproach), 0);
        assert_eq!(second.stage_calls(Stage::Scout), 0);
    }

    #[test]
    fn dropped_session_deactivates_after_an_early_return() {
        fn fails() -> Result<(), ()> {
            let _session = Session::begin();
            Err(())
        }
        assert!(fails().is_err());
        assert!(!is_active());
    }

    #[test]
    fn histogram_buckets_are_bounded() {
        assert_eq!(histogram_bucket(0), 0);
        assert_eq!(histogram_bucket(1023), 0);
        assert_eq!(histogram_bucket(1024), 1);
        assert_eq!(histogram_bucket(2048), 2);
        assert_eq!(histogram_bucket(u64::MAX), HISTOGRAM_BUCKETS - 1);
    }

    fn synthetic(step_ns: u64, tick: u64) -> (StepMeta, StepSample) {
        let mut ns = [0; STAGES];
        let mut calls = [0; STAGES];
        ns[Stage::StepTotal.index()] = step_ns;
        calls[Stage::StepTotal.index()] = 1;
        (
            StepMeta {
                tick,
                units: 128,
                contacts: 12,
            },
            StepSample {
                ns,
                calls,
                counters: [1; COUNTERS],
            },
        )
    }

    #[test]
    fn output_size_is_independent_of_episode_length() {
        let mut short = StageProfile::default();
        let mut long = StageProfile::default();
        for tick in 0..40u64 {
            let (meta, sample) = synthetic(1_000 + tick * 97, tick);
            short.record(TickClass::Other, meta, &sample);
        }
        for tick in 0..50_000u64 {
            let (meta, sample) = synthetic(1_000 + (tick * 7919) % 100_000, tick);
            let class = if tick % 15 == 0 {
                TickClass::Execution
            } else {
                TickClass::Other
            };
            long.record(class, meta, &sample);
        }
        let short_report = short.report(Some(50));
        let long_report = long.report(Some(50));
        assert_eq!(short_report.slowest_steps.len(), SLOWEST_STEPS);
        assert_eq!(long_report.slowest_steps.len(), SLOWEST_STEPS);
        let short_bytes = serde_json::to_vec(&short_report).unwrap().len();
        let long_bytes = serde_json::to_vec(&long_report).unwrap().len();
        assert!(long_bytes < 32 * 1024, "{long_bytes}");
        // Same structure; only digit counts differ.
        assert!(long_bytes < short_bytes * 2, "{short_bytes} vs {long_bytes}");
        let slowest: Vec<u64> = long_report.slowest_steps.iter().map(|s| s.step_ns).collect();
        assert!(slowest.windows(2).all(|pair| pair[0] >= pair[1]));
        assert_eq!(long.steps(), 50_000);
    }

    #[test]
    fn unmeasured_stages_serialize_as_null_not_zero() {
        let mut profile = StageProfile::default();
        let (meta, sample) = synthetic(5_000, 3);
        profile.record(TickClass::Other, meta, &sample);
        let value = serde_json::to_value(profile.report(None)).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert!(value["scope_cost_ns"].is_null());
        assert!(value["other"]["stages"]["step_total"]["total_ns"].is_number());
        assert!(value["other"]["stages"]["steer_travel"]["total_ns"].is_null());
        assert_eq!(value["other"]["stages"]["steer_travel"]["calls"], 0);
        assert!(value["execution"]["stages"]["step_total"]["total_ns"].is_null());
        assert_eq!(value["execution"]["steps"], 0);
    }

    #[test]
    fn scope_cost_is_measured_and_session_is_released() {
        let cost = measure_scope_cost_ns(2_000);
        assert!(cost < 1_000_000);
        assert!(!is_active());
    }
}
