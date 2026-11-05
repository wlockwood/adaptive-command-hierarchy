//! ACH-1093: the opt-in controller stage profile observes and never steers.
//! Driven only through the public `HierarchyBot`; no World, no native episode.
use ach_core::stage_profile;
use ach_core::*;

fn snapshot(tick: u64, offset: f32) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024.0, 512.0));
    s.resources = ResourceAmount::new(500.0, 500.0);
    for (id, at) in [(1_u64, 200.0_f32), (2, 230.0), (3, 260.0)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position: Point2::new(at + offset, 200.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 100.0,
            speed: 50.0,
        });
    }
    s.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(420.0 - offset, 220.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 10.0,
    });
    s
}

const TICKS: u64 = 80;

#[test]
fn profiling_never_changes_commands_decisions_or_reports() {
    let config = BotConfig::default();
    let mut plain = HierarchyBot::new(config.clone()).unwrap();
    let mut profiled = HierarchyBot::new(config).unwrap();
    profiled.enable_stage_profile();
    for tick in 0..TICKS {
        let s = snapshot(tick, tick as f32 * 2.0);
        let a = plain.step(&s, &AdapterFeedback::default()).unwrap();
        let b = profiled.step(&s, &AdapterFeedback::default()).unwrap();
        assert_eq!(a, b, "tick {tick}");
    }
    assert_eq!(plain.mission(), profiled.mission());
    assert!(plain.stage_profile().is_none(), "disabled is the default");
}

#[test]
fn every_step_is_counted_once_in_exactly_one_tick_class() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    bot.enable_stage_profile();
    for tick in 0..TICKS {
        bot.step(&snapshot(tick, 0.0), &AdapterFeedback::default()).unwrap();
    }
    let profile = bot.stage_profile().unwrap();
    assert_eq!(profile.steps(), TICKS);
    let report = serde_json::to_value(profile.report(Some(40))).unwrap();
    let execution = report["execution"]["steps"].as_u64().unwrap();
    let other = report["other"]["steps"].as_u64().unwrap();
    assert_eq!(execution + other, TICKS);
    assert!(execution >= 1 && other >= 1, "{execution} {other}");
    let cadence = BotConfig::default().cadences.execution;
    let expected = (0..TICKS).filter(|t| t % cadence == 0).count() as u64;
    assert!(execution >= expected, "{execution} < {expected}");
    for class in ["execution", "other"] {
        let calls = report[class]["stages"]["step_total"]["calls"].as_u64().unwrap();
        assert_eq!(calls, report[class]["steps"].as_u64().unwrap());
    }
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["scope_cost_ns"], 40);
}

#[test]
fn an_unprofiled_bot_sharing_the_thread_neither_leaks_into_nor_deactivates_the_profile() {
    let mut profiled = HierarchyBot::new(BotConfig::default()).unwrap();
    profiled.enable_stage_profile();
    let mut other = HierarchyBot::new(BotConfig::default()).unwrap();
    for tick in 0..TICKS {
        let s = snapshot(tick, 0.0);
        // The unprofiled bot advances twice per profiled step on its own tick axis.
        other.step(&snapshot(tick * 2, 0.0), &AdapterFeedback::default()).unwrap();
        other.step(&snapshot(tick * 2 + 1, 0.0), &AdapterFeedback::default()).unwrap();
        profiled.step(&s, &AdapterFeedback::default()).unwrap();
        assert!(!stage_profile::is_active(), "a finished step leaves profiling off");
    }
    assert_eq!(profiled.stage_profile().unwrap().steps(), TICKS);
}

#[test]
fn a_failed_step_releases_the_thread_local_session_and_is_not_recorded() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    bot.enable_stage_profile();
    bot.step(&snapshot(10, 0.0), &AdapterFeedback::default()).unwrap();
    // A non-advancing tick is refused by the controller before any work.
    assert!(bot.step(&snapshot(10, 0.0), &AdapterFeedback::default()).is_err());
    assert!(!stage_profile::is_active());
    assert_eq!(bot.stage_profile().unwrap().steps(), 1);
}

#[test]
fn execution_ticks_measure_the_expected_scopes_and_idle_ticks_do_not() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    bot.enable_stage_profile();
    for tick in 0..TICKS {
        bot.step(&snapshot(tick, tick as f32), &AdapterFeedback::default()).unwrap();
    }
    let report = serde_json::to_value(bot.stage_profile().unwrap().report(None)).unwrap();
    // Core stages are always measured on both classes.
    for class in ["execution", "other"] {
        for stage in ["step_total", "validate", "housekeeping", "trace_build"] {
            assert!(report[class]["stages"][stage]["total_ns"].is_number(), "{class} {stage}");
        }
    }
    // Per-execution work is never claimed on a class that did not run it: null, not zero.
    assert!(report["other"]["stages"]["execution"]["total_ns"].is_null());
    assert_eq!(report["other"]["stages"]["execution"]["calls"], 0);
    assert!(report["execution"]["stages"]["execution"]["total_ns"].is_number());
    assert!(report["scope_cost_ns"].is_null());
}

#[test]
fn the_report_is_bounded_regardless_of_run_length() {
    let mut bot = HierarchyBot::new(BotConfig::default()).unwrap();
    bot.enable_stage_profile();
    for tick in 0..400 {
        bot.step(&snapshot(tick, (tick % 50) as f32), &AdapterFeedback::default()).unwrap();
    }
    let report = bot.stage_profile().unwrap().report(Some(10));
    assert!(report.slowest_steps.len() <= stage_profile::SLOWEST_STEPS);
    assert_eq!(report.execution.step_time_histogram.len(), stage_profile::HISTOGRAM_BUCKETS);
    let bytes = serde_json::to_vec(&report).unwrap().len();
    assert!(bytes < 32 * 1024, "{bytes}");
}

#[test]
fn enabling_the_profile_leaves_the_configuration_identity_untouched() {
    let config = BotConfig::default();
    let before = serde_json::to_string(&config).unwrap();
    let mut bot = HierarchyBot::new(config.clone()).unwrap();
    bot.enable_stage_profile();
    assert_eq!(serde_json::to_string(&config).unwrap(), before);
    assert!(!before.contains("profile"), "profiling must not be a BotConfig field");
}
