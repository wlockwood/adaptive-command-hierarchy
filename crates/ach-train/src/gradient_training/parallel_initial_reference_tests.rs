//! ACH-1259 unit tests for the opt-in parallel `initial_reference` collector.
//!
//! These exercise the private slot/reduction/validation helpers directly. Native fixtures are tiny
//! (20-40 tick) scenarios written under the OS temp directory; no live run, ledger or contract is touched.
use super::*;
use std::{
    cell::RefCell,
    sync::{Arc, Barrier, Condvar},
};

type SlotResult = Result<(f64, u64), String>;

/// Scoped only to this test's calling thread, then explicitly captured by the
/// real collector before it dispatches onto its worker pool. Other tests and
/// production builds cannot see this injection or its activity destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InjectionPoint {
    Slot(usize),
    Hash(usize),
}

pub(super) struct ReferenceInjection {
    slots: Vec<usize>,
    hash: usize,
    pub(super) activity: PathBuf,
    seen: Mutex<Vec<InjectionPoint>>,
}

impl ReferenceInjection {
    pub(super) fn slot(&self, index: usize) -> Result<(), String> {
        self.seen.lock().unwrap().push(InjectionPoint::Slot(index));
        if self.slots.contains(&index) {
            Err(format!("test-only reference slot {index} failure"))
        } else {
            Ok(())
        }
    }

    pub(super) fn hash(&self, index: usize) -> Result<(), String> {
        self.seen.lock().unwrap().push(InjectionPoint::Hash(index));
        if self.hash == index {
            Err(format!("test-only reference hash {index} failure"))
        } else {
            Ok(())
        }
    }
}

thread_local! {
    static REFERENCE_INJECTION: RefCell<Option<Arc<ReferenceInjection>>> = const { RefCell::new(None) };
}

pub(super) fn current_injection() -> Option<Arc<ReferenceInjection>> {
    REFERENCE_INJECTION.with(|value| value.borrow().clone())
}

fn with_injection<T>(injection: Arc<ReferenceInjection>, run: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<ReferenceInjection>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            REFERENCE_INJECTION.with(|value| {
                value.replace(self.0.take());
            });
        }
    }
    REFERENCE_INJECTION.with(|value| assert!(value.borrow().is_none(), "nested reference injection"));
    let _restore = Restore(REFERENCE_INJECTION.with(|value| value.replace(Some(injection))));
    run()
}

fn nonce() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos()
}

fn scratch(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ach-1259-{label}-{}-{}",
        std::process::id(),
        nonce()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_episode(dir: &Path, name: &str, ticks: u64) -> PathBuf {
    let mut episode = ach_minibar::EpisodeConfig {
        name: name.into(),
        max_ticks: ticks,
        ..Default::default()
    };
    for bot in &mut episode.bots {
        bot.deadline = ach_core::Tick(12);
        bot.expires = ach_core::Tick(ticks);
    }
    let path = dir.join(format!("{name}.json"));
    fs::write(&path, serde_json::to_vec(&episode).unwrap()).unwrap();
    path
}

struct Fixture {
    dir: PathBuf,
    cases: Vec<ScenarioCase>,
    actor: DensePolicy,
    policy: PathBuf,
}

/// Three cases (20/40/20 ticks) with per-case seed overrides: [31,37,41], [43] and the defaults [17,19].
fn fixture(label: &str) -> Fixture {
    let dir = scratch(label);
    let paths: Vec<_> = [("ref-a", 20), ("ref-b", 40), ("ref-c", 20)]
        .iter()
        .map(|(name, ticks)| write_episode(&dir, name, *ticks))
        .collect();
    let cases = prepare_cases(&paths, 0).unwrap();
    let actor = platoon_policy::new_model_v3(2).unwrap();
    let policy = dir.join("initial.json");
    fs::write(&policy, actor.to_json().unwrap()).unwrap();
    Fixture {
        dir,
        cases,
        actor,
        policy,
    }
}

fn config(
    f: &Fixture,
    parallel: bool,
    workers: usize,
    schedule: EpisodeSchedule,
) -> GradientTrainingConfig {
    let mut overrides = BTreeMap::new();
    overrides.insert(f.cases[0].source.clone(), vec![31, 37, 41]);
    overrides.insert(f.cases[1].source.clone(), vec![43]);
    GradientTrainingConfig {
        algorithm: GradientAlgorithm::Ppo,
        seeds: vec![17, 19],
        scenario_seed_overrides: overrides,
        hidden: 2,
        gamma: 1.0,
        gae_lambda: 1.0,
        workers,
        initial_policy: Some(f.policy.clone()),
        reward_profile: RewardProfile::ResourceValueV1,
        actor_advantage_baseline: ActorAdvantageBaseline::InitialReference,
        episode_schedule: schedule,
        parallel_initial_reference: parallel,
        ..GradientTrainingConfig::default()
    }
}

fn rows_with(
    f: &Fixture,
    config: &GradientTrainingConfig,
    pool: &rayon::ThreadPool,
) -> Result<Vec<InitialReferenceRow>, String> {
    let total = reference_slots(config, &f.cases).len();
    let activity = Activity::with_path(None, "initial_reference", total, 1);
    collect_reference_rows(config, &f.cases, &f.actor, pool, &activity)
}

fn read_activity(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn native_metrics(f: &Fixture, config: &GradientTrainingConfig, seed: u64) -> EpisodeMetrics {
    let case = &f.cases[0];
    let mut episode = case.config.clone();
    episode.seed = seed;
    let bot = &mut episode.bots[config.side];
    bot.platoon_policy = PlatoonPolicy::Learned;
    bot.platoon_model = Some(f.actor.clone());
    case.prepared.run_metrics(&episode).unwrap()
}

fn ok(score: f64, ticks: u64) -> SlotResult {
    Ok((score, ticks))
}

#[test]
fn slots_are_case_major_with_per_case_seed_overrides() {
    let f = fixture("slots");
    let cfg = config(&f, true, 2, EpisodeSchedule::InputOrder);
    assert_eq!(
        reference_slots(&cfg, &f.cases),
        [(0, 31), (0, 37), (0, 41), (1, 43), (2, 17), (2, 19)]
    );
    // The serial collector's total (used for telemetry) equals the canonical slot count.
    assert_eq!(
        reference_slots(&config(&f, false, 1, EpisodeSchedule::InputOrder), &f.cases),
        reference_slots(&cfg, &f.cases)
    );
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn ordered_reduction_ignores_completion_order_and_keeps_exact_f64_bits() {
    let slots = [(0, 101_u64), (0, 103), (1, 107), (1, 109)];
    // Non-associative magnitudes: any completion-order accumulation or f32 narrowing would change a bit.
    let scores = [1.0e16_f64, 1.0, -1.0e16, 1.0 + f64::EPSILON];
    let expected_hashes = ["hash-0", "hash-0", "hash-1", "hash-1"];
    // Forced reverse completion: slot 3 finishes first, slot 0 last.
    let pool = worker_pool(4).unwrap();
    let barrier = Barrier::new(4);
    let turn = (Mutex::new(3_usize), Condvar::new());
    let completed = Mutex::new(Vec::new());
    let reversed: Vec<SlotResult> = execute_episode_jobs(
        &pool,
        4,
        EpisodeSchedule::LongestEstimatedWorkFirstV1,
        |index| index as u64,
        |index| {
            barrier.wait();
            let mut next = turn.0.lock().unwrap();
            while *next != index {
                next = turn.1.wait(next).unwrap();
            }
            completed.lock().unwrap().push(index);
            *next = next.saturating_sub(1);
            turn.1.notify_all();
            ok(scores[index], 10 + index as u64)
        },
    );
    assert_eq!(*completed.lock().unwrap(), [3, 2, 1, 0]);
    // Input-order dispatch with staggered sleeps (completion order is not asserted, only slot placement).
    let staggered: Vec<SlotResult> = execute_episode_jobs(
        &pool,
        4,
        EpisodeSchedule::InputOrder,
        |_| 0,
        |index| {
            std::thread::sleep(std::time::Duration::from_millis(15 * (4 - index as u64)));
            ok(scores[index], 10 + index as u64)
        },
    );
    for results in [reversed, staggered] {
        let rows =
            reduce_reference_rows(2, &slots, results, |case| Ok(format!("hash-{case}"))).unwrap();
        assert_eq!(rows.len(), 4);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row.case_index, slots[index].0);
            assert_eq!(row.seed, slots[index].1);
            assert_eq!(row.scenario_sha256, expected_hashes[index]);
            assert_eq!(row.score.to_bits(), scores[index].to_bits());
            assert_eq!(row.ticks, 10 + index as u64);
        }
        assert_eq!(rows.iter().map(|row| row.ticks).sum::<u64>(), 46);
    }
}

#[test]
fn reduction_error_precedence_matches_the_serial_walk_and_defers_hashes() {
    let slots = [(0, 1_u64), (0, 2), (1, 3), (1, 4)];
    let reduce = |results: Vec<SlotResult>, bad_hash: Option<usize>| {
        let calls = RefCell::new(Vec::new());
        let result = reduce_reference_rows(2, &slots, results, |case| {
            calls.borrow_mut().push(case);
            if Some(case) == bad_hash {
                Err(format!("hash {case}"))
            } else {
                Ok(format!("h{case}"))
            }
        });
        (result.map(|rows| rows.len()), calls.into_inner())
    };
    // An earlier native error wins over a later case's hash error, and that hash is never even read.
    let (result, calls) = reduce(
        vec![
            ok(1.0, 1),
            Err("native 0/2".into()),
            Err("native 1/3".into()),
            ok(2.0, 1),
        ],
        Some(1),
    );
    assert_eq!(result.unwrap_err(), "native 0/2");
    assert_eq!(calls, [0]);
    // A case's own hash error precedes its own native errors (serial reads the file first).
    let (result, calls) = reduce(
        vec![
            ok(1.0, 1),
            ok(2.0, 1),
            Err("native 1/3".into()),
            Err("native 1/4".into()),
        ],
        Some(1),
    );
    assert_eq!(result.unwrap_err(), "hash 1");
    assert_eq!(calls, [0, 1]);
    // Hash 0 precedes slot 0's native error.
    let (result, calls) = reduce(
        vec![Err("native 0/1".into()), ok(1.0, 1), ok(2.0, 1), ok(3.0, 1)],
        Some(0),
    );
    assert_eq!(result.unwrap_err(), "hash 0");
    assert_eq!(calls, [0]);
    // The first error in canonical order is reported even if later slots failed earlier in wall time.
    let (result, _) = reduce(
        vec![
            ok(1.0, 1),
            ok(2.0, 1),
            Err("native 1/3".into()),
            Err("native 1/4".into()),
        ],
        None,
    );
    assert_eq!(result.unwrap_err(), "native 1/3");
    // Success consumes every hash exactly once, in case order.
    let (result, calls) = reduce(vec![ok(1.0, 1), ok(2.0, 1), ok(3.0, 1), ok(4.0, 1)], None);
    assert_eq!(result.unwrap(), 4);
    assert_eq!(calls, [0, 1]);
    // A case without seeds still consumes (and can fail on) its scenario hash.
    let error = reduce_reference_rows(2, &slots[..1], vec![ok(1.0, 1)], |case| {
        if case == 1 {
            Err("hash 1".into())
        } else {
            Ok("h0".into())
        }
    })
    .unwrap_err();
    assert_eq!(error, "hash 1");
    // Structural guards never silently reorder or truncate.
    assert!(reduce_reference_rows(2, &slots, vec![ok(1.0, 1)], |_| Ok("h".into())).is_err());
    let swapped = [(1, 5_u64), (0, 6)];
    let error = reduce_reference_rows(
        2,
        &swapped,
        vec![ok(1.0, 1), ok(2.0, 1)],
        |_| Ok("h".into()),
    )
    .unwrap_err();
    assert!(error.contains("canonical"), "{error}");
}

#[test]
fn injected_slot_errors_all_run_and_the_canonical_first_error_is_reported() {
    // Speculative work is not cancelled: every slot runs exactly once even though slot 1 fails.
    let pool = worker_pool(3).unwrap();
    let slots = [(0, 1_u64), (0, 2), (1, 3), (1, 4)];
    let ran = Mutex::new(Vec::new());
    let results: Vec<SlotResult> = execute_episode_jobs(
        &pool,
        4,
        EpisodeSchedule::LongestEstimatedWorkFirstV1,
        |index| [1, 1, 9, 9][index],
        |index| {
            ran.lock().unwrap().push(index);
            match index {
                1 => Err("native slot 1".into()),
                3 => Err("native slot 3".into()),
                _ => ok(index as f64, 1),
            }
        },
    );
    let mut ran = ran.into_inner().unwrap();
    ran.sort_unstable();
    assert_eq!(ran, [0, 1, 2, 3]);
    let error = reduce_reference_rows(2, &slots, results, |_| Ok("h".into())).unwrap_err();
    assert_eq!(error, "native slot 1");
}

#[test]
fn serial_and_parallel_collectors_agree_byte_for_byte_across_workers_and_schedules() {
    let f = fixture("parity");
    let serial_pool = worker_pool(1).unwrap();
    let serial = rows_with(
        &f,
        &config(&f, false, 1, EpisodeSchedule::InputOrder),
        &serial_pool,
    )
    .unwrap();
    assert_eq!(
        serial
            .iter()
            .map(|row| (row.case_index, row.seed))
            .collect::<Vec<_>>(),
        [(0, 31), (0, 37), (0, 41), (1, 43), (2, 17), (2, 19)]
    );
    let serial_bytes = serde_json::to_vec(&serial).unwrap();
    for workers in [1, 2, 4] {
        for schedule in [
            EpisodeSchedule::InputOrder,
            EpisodeSchedule::LongestEstimatedWorkFirstV1,
        ] {
            let pool = worker_pool(workers).unwrap();
            let rows = rows_with(&f, &config(&f, true, workers, schedule), &pool).unwrap();
            assert_eq!(
                serde_json::to_vec(&rows).unwrap(),
                serial_bytes,
                "{workers} {schedule:?}"
            );
            assert_eq!(
                sha256(&serde_json::to_vec(&rows).unwrap()),
                sha256(&serial_bytes)
            );
            for (a, b) in rows.iter().zip(&serial) {
                assert_eq!(a.score.to_bits(), b.score.to_bits());
                assert_eq!(a.ticks, b.ticks);
                assert_eq!(a.scenario_sha256, b.scenario_sha256);
            }
        }
    }
    // Reference collection ignores the sampling temperature and consumes no sampler RNG: the collector has
    // no RNG input, and a tempered config produces the identical untempered-actor rows in both modes.
    for parallel in [false, true] {
        let mut tempered = config(&f, parallel, 2, EpisodeSchedule::InputOrder);
        tempered.sampling_temperature = 1.25;
        let pool = worker_pool(2).unwrap();
        assert_eq!(
            serde_json::to_vec(&rows_with(&f, &tempered, &pool).unwrap()).unwrap(),
            serial_bytes
        );
    }
    // The full serialized table (policy hash, build identity, digest, episode/tick totals) is identical;
    // only the config flag differs.
    let pool = worker_pool(3).unwrap();
    let table = |parallel| {
        let cfg = config(
            &f,
            parallel,
            3,
            EpisodeSchedule::LongestEstimatedWorkFirstV1,
        );
        serde_json::to_vec(
            &collect_initial_reference(&cfg, &f.cases, &f.actor, "fingerprint", &pool)
                .unwrap()
                .unwrap(),
        )
        .unwrap()
    };
    assert_eq!(table(false), table(true));
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn gae_baseline_collects_nothing_in_either_mode() {
    let f = fixture("gae");
    let pool = worker_pool(2).unwrap();
    let mut cfg = config(&f, false, 2, EpisodeSchedule::InputOrder);
    cfg.actor_advantage_baseline = ActorAdvantageBaseline::Gae;
    assert!(
        collect_initial_reference(&cfg, &f.cases, &f.actor, "fp", &pool)
            .unwrap()
            .is_none()
    );
    // The control is meaningless without reference credit and is rejected by shape validation.
    cfg.parallel_initial_reference = true;
    cfg.train = vec!["train.json".into()];
    cfg.development = vec!["dev.json".into()];
    let error = cfg.validate_shape().unwrap_err();
    assert!(error.contains("parallel_initial_reference"), "{error}");
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn native_and_hash_failures_keep_serial_precedence_without_artifacts() {
    // (a) case 1 fails natively (invalid scenario schema in the prepared case) and case 2's source file is gone:
    // the earlier native error is reported; case 2's hash is never needed.
    let mut native_errors = Vec::new();
    for (label, native_case, missing_case) in [
        ("native-then-hash", Some(1), Some(2)),
        ("hash-and-native-same-case", Some(1), Some(1)),
        ("hash-only", None, Some(2)),
    ] {
        let f = fixture(label);
        let mut cases = f.cases.clone();
        if let Some(index) = native_case {
            cases[index].config.schema_version = 2;
        }
        if let Some(index) = missing_case {
            fs::remove_file(&cases[index].source).unwrap();
        }
        let listing = || {
            let mut names: Vec<_> = fs::read_dir(&f.dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        let before = listing();
        let broken = Fixture {
            dir: f.dir.clone(),
            cases,
            actor: f.actor.clone(),
            policy: f.policy.clone(),
        };
        let serial_pool = worker_pool(1).unwrap();
        let serial = rows_with(
            &broken,
            &config(&broken, false, 1, EpisodeSchedule::InputOrder),
            &serial_pool,
        )
        .unwrap_err();
        for workers in [1, 3] {
            for schedule in [
                EpisodeSchedule::InputOrder,
                EpisodeSchedule::LongestEstimatedWorkFirstV1,
            ] {
                let pool = worker_pool(workers).unwrap();
                let parallel = rows_with(&broken, &config(&broken, true, workers, schedule), &pool)
                    .unwrap_err();
                assert_eq!(parallel, serial, "{label} {workers} {schedule:?}");
            }
        }
        assert_eq!(
            serial.contains("schema_version"),
            label == "native-then-hash",
            "{label}: {serial}"
        );
        native_errors.push(serial);
        // The collectors wrote no artifact beside the scenarios, whatever the outcome.
        assert_eq!(listing(), before, "{label}");
        fs::remove_dir_all(&f.dir).unwrap();
    }
    // The native-first and hash-first outcomes are distinct errors.
    assert_ne!(native_errors[0], native_errors[1]);
}

#[test]
fn parallel_failure_telemetry_counts_speculative_slots_but_serial_stops_at_the_error() {
    let f = fixture("failure-activity");
    let mut cases = f.cases.clone();
    cases[1].config.schema_version = 2;
    let broken = Fixture {
        dir: f.dir.clone(),
        cases,
        actor: f.actor.clone(),
        policy: f.policy.clone(),
    };
    for (parallel, completed, failed) in [(true, 5, 1), (false, 3, 1)] {
        let path = f.dir.join(format!("activity-{parallel}.json"));
        let cfg = config(&broken, parallel, 3, EpisodeSchedule::InputOrder);
        let activity = Activity::with_path(
            Some(path.clone()),
            "initial_reference",
            6,
            if parallel { 3 } else { 1 },
        );
        let pool = worker_pool(3).unwrap();
        assert!(
            collect_reference_rows(&cfg, &broken.cases, &broken.actor, &pool, &activity).is_err()
        );
        let value = read_activity(&path);
        assert_eq!(value["completed_episodes"], completed, "{parallel}");
        assert_eq!(value["failed_episodes"], failed, "{parallel}");
        assert_eq!(value["active_workers"], 0);
    }
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn activity_completes_only_after_reference_validation_succeeds() {
    let f = fixture("completion");
    let cfg = config(&f, true, 1, EpisodeSchedule::InputOrder);
    let path = f.dir.join("activity.json");
    let activity = Activity::with_path(Some(path.clone()), "initial_reference", 3, 1);
    let case = &f.cases[0];
    let mut rejected = native_metrics(&f, &cfg, 7);
    rejected.summary.rejected = 1;
    let mut missing = native_metrics(&f, &cfg, 7);
    missing.summary.outcomes.clear();
    let good = native_metrics(&f, &cfg, 7);
    let expected = reference_slot_result(case, &cfg, &good).unwrap();
    assert_eq!(expected.1, good.summary.ticks);
    assert_eq!(
        finish_reference_slot(
            activity.start(0, &case.source, 7, None, 1),
            case,
            &cfg,
            &rejected
        ),
        Err("initial reference episode rejected engine orders".to_string())
    );
    let value = read_activity(&path);
    assert_eq!(
        (
            value["completed_episodes"].as_u64(),
            value["failed_episodes"].as_u64()
        ),
        (Some(0), Some(1))
    );
    assert_eq!(
        finish_reference_slot(
            activity.start(1, &case.source, 7, None, 1),
            case,
            &cfg,
            &missing
        ),
        Err("initial reference omitted controlled outcome".to_string())
    );
    let value = read_activity(&path);
    assert_eq!(
        (
            value["completed_episodes"].as_u64(),
            value["failed_episodes"].as_u64()
        ),
        (Some(0), Some(2))
    );
    assert_eq!(
        finish_reference_slot(
            activity.start(2, &case.source, 7, None, 1),
            case,
            &cfg,
            &good
        ),
        Ok(expected)
    );
    let value = read_activity(&path);
    assert_eq!(
        (
            value["completed_episodes"].as_u64(),
            value["failed_episodes"].as_u64()
        ),
        (Some(1), Some(2))
    );
    assert_eq!(value["native_ticks"], expected.1);
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn telemetry_is_bounded_by_worker_capacity_and_reports_each_slot_once() {
    let f = fixture("telemetry");
    let serial = config(&f, false, 3, EpisodeSchedule::InputOrder);
    let parallel = config(&f, true, 3, EpisodeSchedule::LongestEstimatedWorkFirstV1);
    assert_eq!(
        initial_reference_capacity(&serial),
        1,
        "default telemetry keeps one worker"
    );
    assert_eq!(initial_reference_capacity(&parallel), 3);
    let path = f.dir.join("activity.json");
    let total = reference_slots(&parallel, &f.cases).len();
    let activity = Activity::with_path(Some(path.clone()), "initial_reference", total, 3);
    let pool = worker_pool(3).unwrap();
    let rows = collect_reference_rows(&parallel, &f.cases, &f.actor, &pool, &activity).unwrap();
    let value = read_activity(&path);
    assert_eq!(value["phase"], "initial_reference");
    assert_eq!(value["worker_capacity"], 3);
    assert!(value["peak_active_workers"].as_u64().unwrap() <= 3);
    assert_eq!(value["active_workers"], 0);
    assert_eq!(value["total_episodes"], total);
    assert_eq!(value["completed_episodes"], total);
    assert_eq!(value["failed_episodes"], 0);
    assert_eq!(
        value["native_ticks"].as_u64().unwrap(),
        rows.iter().map(|row| row.ticks).sum::<u64>()
    );
    let recent = value["recent_jobs"].as_array().unwrap();
    assert!(recent.len() <= 256);
    let mut indices: Vec<_> = recent
        .iter()
        .map(|job| job["job_index"].as_u64().unwrap())
        .collect();
    indices.sort_unstable();
    assert_eq!(indices, (0..total as u64).collect::<Vec<_>>());
    for job in recent {
        let index = job["job_index"].as_u64().unwrap() as usize;
        assert_eq!(job["seed"].as_u64().unwrap(), rows[index].seed);
        assert_eq!(job["native_ticks"].as_u64().unwrap(), rows[index].ticks);
        assert_eq!(job["failed"], false);
    }
    drop(activity);
    assert_eq!(read_activity(&path)["joined"], true);
    fs::remove_dir_all(&f.dir).unwrap();
}

struct StartupFailure {
    slots: &'static [usize],
    hash: usize,
    error: &'static str,
    serial_slots: &'static [usize],
    serial_completed: u64,
    serial_failed: u64,
    parallel_completed: u64,
    parallel_failed: u64,
}

// Literal expected canonical errors/counters: the case0 hash comes before its
// three slots; the case1 hash must never be consumed after a case0 slot error.
const STARTUP_FAILURES: [StartupFailure; 3] = [
    StartupFailure {
        slots: &[0], hash: 1, error: "test-only reference slot 0 failure",
        serial_slots: &[0], serial_completed: 0, serial_failed: 1,
        parallel_completed: 5, parallel_failed: 1,
    },
    StartupFailure {
        slots: &[0], hash: 0, error: "test-only reference hash 0 failure",
        serial_slots: &[], serial_completed: 0, serial_failed: 0,
        parallel_completed: 5, parallel_failed: 1,
    },
    StartupFailure {
        slots: &[1, 4], hash: 1, error: "test-only reference slot 1 failure",
        serial_slots: &[0, 1], serial_completed: 1, serial_failed: 1,
        parallel_completed: 4, parallel_failed: 2,
    },
];

fn startup_config(f: &Fixture, parallel: bool) -> GradientTrainingConfig {
    let mut cfg = config(f, parallel, 3, EpisodeSchedule::LongestEstimatedWorkFirstV1);
    // These tests intentionally exercise the frozen V1 reference path under
    // the current research-only startup contract.
    cfg.research_only = true;
    cfg.allow_unsafe_reward = true;
    cfg.train = f.cases.iter().map(|case| case.source.clone()).collect();
    cfg.development = vec![write_episode(&f.dir, "startup-dev", 20)];
    cfg.development_seeds = vec![59];
    cfg.scripted_baselines = false;
    cfg.parallel_evaluation = false; // the reference control is independent
    cfg.iterations = 1;
    cfg.epochs = 1;
    cfg.batch_size = 1;
    cfg
}

fn injected_failure(f: &Fixture, parallel: bool, index: usize) -> Arc<ReferenceInjection> {
    Arc::new(ReferenceInjection {
        slots: STARTUP_FAILURES[index].slots.to_vec(),
        hash: STARTUP_FAILURES[index].hash,
        activity: f.dir.join(format!("startup-reference-{parallel}-{index}.json")),
        seen: Mutex::new(Vec::new()),
    })
}

fn assert_startup_failure(injection: &ReferenceInjection, parallel: bool, index: usize) {
    let expected = &STARTUP_FAILURES[index];
    let seen = injection.seen.lock().unwrap();
    let mut slots: Vec<_> = seen.iter().filter_map(|point| match point {
        InjectionPoint::Slot(index) => Some(*index), _ => None,
    }).collect();
    slots.sort_unstable();
    assert_eq!(slots, if parallel { vec![0, 1, 2, 3, 4, 5] } else { expected.serial_slots.to_vec() });
    let hashes: Vec<_> = seen.iter().filter_map(|point| match point {
        InjectionPoint::Hash(index) => Some(*index), _ => None,
    }).collect();
    assert_eq!(hashes, [0], "later case hash must remain deferred");
    let activity = read_activity(&injection.activity);
    assert_eq!(activity["phase"], "initial_reference");
    assert_eq!(activity["total_episodes"], 6);
    assert_eq!(activity["active_workers"], 0);
    assert_eq!(activity["joined"], true);
    assert_eq!(activity["worker_capacity"], if parallel { 3 } else { 1 });
    assert_eq!(activity["completed_episodes"], if parallel { expected.parallel_completed } else { expected.serial_completed });
    assert_eq!(activity["failed_episodes"], if parallel { expected.parallel_failed } else { expected.serial_failed });
    assert!(current_injection().is_none(), "injection must not escape startup");
}

fn tree_contents(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, current: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { visit(root, &path, files); }
            else { files.insert(path.strip_prefix(root).unwrap().to_owned(), fs::read(path).unwrap()); }
        }
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files);
    files
}

#[test]
fn startup_new_reference_failures_preserve_canonical_errors_and_empty_output() {
    let f = fixture("startup-new-failure");
    for parallel in [false, true] {
        let cfg = startup_config(&f, parallel);
        let path = f.dir.join(format!("new-config-{parallel}.json"));
        fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
        for (index, expected) in STARTUP_FAILURES.iter().enumerate() {
            let output = f.dir.join(format!("new-output-{parallel}-{index}"));
            let injection = injected_failure(&f, parallel, index);
            let result = with_injection(injection.clone(), || run_new(&path, &output, Some(1)));
            assert_eq!(result.unwrap_err(), expected.error);
            assert!(output.is_dir(), "new-run reserves its output before initial phases");
            assert!(tree_contents(&output).is_empty(), "failed startup cannot publish a checkpoint/report/history");
            assert_startup_failure(&injection, parallel, index);
        }
    }
    fs::remove_dir_all(&f.dir).unwrap();
}

#[test]
fn startup_fork_reference_failures_preserve_source_and_absent_destination() {
    let f = fixture("startup-fork-failure");
    for parallel in [false, true] {
        let mut cfg = startup_config(&f, parallel);
        let path = f.dir.join(format!("fork-config-{parallel}.json"));
        fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
        let source = f.dir.join(format!("committed-source-{parallel}"));
        run_new(&path, &source, Some(1)).unwrap();
        let original = tree_contents(&source);
        let checkpoint: GradientCheckpoint = serde_json::from_slice(&fs::read(source.join("checkpoint.json")).unwrap()).unwrap();
        assert_eq!(checkpoint.completed_iterations, 1);
        // Fork requires the committed raw actor, not the pre-update warm start.
        let policy = f.dir.join(format!("fork-raw-actor-{parallel}.json"));
        fs::write(&policy, checkpoint.actor.to_json().unwrap()).unwrap();
        cfg.initial_policy = Some(policy);
        fs::write(&path, serde_json::to_vec(&cfg).unwrap()).unwrap();
        for (index, expected) in STARTUP_FAILURES.iter().enumerate() {
            let output = f.dir.join(format!("fork-output-{parallel}-{index}"));
            let injection = injected_failure(&f, parallel, index);
            let result = with_injection(injection.clone(), || fork_run(&source, &path, &output, Some(1)));
            assert_eq!(result.unwrap_err(), expected.error);
            assert!(!output.exists(), "fork publishes nothing before reference admission");
            assert_eq!(tree_contents(&source), original, "failed fork must preserve all source artifacts, Adam and sampler state");
            assert_startup_failure(&injection, parallel, index);
        }
    }
    fs::remove_dir_all(&f.dir).unwrap();
}
