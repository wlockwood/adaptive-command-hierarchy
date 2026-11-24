//! Pure host/Core capture checks. No World or native movement is constructed.
use super::super::MiniBarTeamStrategy;
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
static SERIAL: AtomicU64 = AtomicU64::new(0);
fn path(label: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "ach-team-input-{label}-{}-{}-{}.jsonl",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ))
}
fn config() -> TeamConfig {
    let region = Region {
        center: Point2::new(128., 128.),
        radius: 180.,
    };
    let mut config=TeamConfig {
        schema_version: 1,
        platoons: vec![PlatoonSpec {
            id: PlatoonId(1),
            members: vec![UnitId(1)],
            settings: BotConfig {
                mission: MissionKind::Raid,
                target: Some(UnitId(90)),
                region,
                rally: Point2::new(64., 64.),
                budget:ResourceAmount::default(),
                product:"own".into(),
                ..Default::default()
            },
            priority: 1,
            objective_region: region,
            assembly_region: region,
            desired_combat_value: 10.,
        }],
        reserve: vec![],
        reserve_region: region,
        allocation: AllocationPolicy::Fixed,
        operations_interval: 30,
        budget: ResourceAmount::default(),
    };
    // Supplied-force TeamConfig requires two simultaneous legal objectives.
    let mut guard=config.platoons[0].clone();
    guard.id=PlatoonId(2);guard.members=vec![UnitId(2)];
    guard.settings.mission=MissionKind::Defend;guard.settings.target=Some(UnitId(3));
    config.platoons.push(guard);
    config
}
fn snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(256., 256.));
    s.units.push(OwnUnit {
        id: UnitId(1),
        definition: "own".into(),
        position: Point2::new(64., 64.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 40.,
        speed: 10.,
    });
    let mut guard=s.units[0].clone();guard.id=UnitId(2);guard.position=Point2::new(96.,64.);
    s.units.push(guard);
    let profile = UnitProfile {
        name: "own".into(),
        health: 100.,
        cost: ResourceAmount::new(10., 0.),
        build_time: 1.,
        build_power: 0.,
        speed: 10.,
        range: 40.,
        damage: 1.,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius: 2.,
            ground_movement: true,
            acceleration: 10.,
            braking: 20.,
            turn_rate_degrees: 180.,
            ..Default::default()
        },
    };
    let mut target = profile.clone();
    target.name = "target".into();
    target.role = UnitRole::Structure;
    target.speed = 0.;
    target.range = 0.;
    target.damage = 0.;
    s.profiles.insert("own".into(), profile);
    s.profiles.insert("target".into(), target);
    s.units.push(OwnUnit {id:UnitId(3),definition:"target".into(),position:Point2::new(96.,96.),
        health:100.,max_health:100.,active:true,role:UnitRole::Structure,range:0.,speed:0.});
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(192., 192.),
        identity: Some("target".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
    s.own_ground_motion.insert(
        UnitId(1),
        OwnGroundMotion {
            drive_speed: None,
            route_destination: None,
            braking_only: true,
        },
    );
    s.own_movement_classes.insert(UnitId(1), "bot".into());
    s
}
fn terrain() -> Arc<TerrainKnowledge> {
    Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: Point2::new(256., 256.),
        heights: terrain::ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 256.,
            step_z: 256.,
            values: vec![0.; 4],
        },
        passability: vec![terrain::MovementLayer {
            movement_class: "bot".into(),
            cols: 16,
            rows: 16,
            cell_size_x: 16.,
            cell_size_z: 16.,
            passable: vec![true; 256],
        }],
        metal_nodes: vec![],
    })
}
#[test]
fn post_adapter_trace_replays_exact_outputs_and_honest_public_context_changes() {
    let path = path("roundtrip");
    let mut plain = MiniBarTeamStrategy::new(config()).unwrap();
    let mut captured = MiniBarTeamStrategy::new_with_input_trace(config(), &path).unwrap();
    let terrain = terrain();
    let blockers = Arc::new(static_blockers::StaticBlockerInventory::known(
        Point2::new(256., 256.),
        vec![],
    ));
    let mut feedback = AdapterFeedback::default();
    for tick in 0..4 {
        let mut s = snapshot(tick);
        if tick != 2 {
            s.known_terrain = Some(if tick < 2 {
                terrain.clone()
            } else {
                Arc::new((*terrain).clone())
            });
            s.known_static_blockers = Some(blockers.clone());
        }
        plain.supply_snapshot(s.clone());
        captured.supply_snapshot(s);
        let a = plain.snapshot.take().unwrap();
        let b = captured.snapshot.take().unwrap();
        assert_eq!(a, b);
        let before = plain.step_with_parent(&a, &feedback).unwrap();
        let after = captured.step_with_parent(&b, &feedback).unwrap();
        assert_eq!(before, after);
        feedback.commands = before
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect();
    }
    captured.input_trace.as_mut().unwrap().complete().unwrap();
    drop(captured);
    let report = replay(&path).unwrap();
    assert_eq!(report.verified_inputs, 4);
    assert_eq!(report.verified_outputs, 4);
    assert!(report.failure_error.is_none());
    let records: Vec<Record> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let inputs: Vec<_> = records
        .iter()
        .filter_map(|r| {
            if let Record::Input {
                snapshot,
                reuse_terrain,
                ..
            } = r
            {
                Some((snapshot, reuse_terrain))
            } else {
                None
            }
        })
        .collect();
    assert!(!inputs[0].1 && *inputs[1].1 && !inputs[2].1 && !inputs[3].1);
    assert_eq!(
        inputs[1].0.own_kinematics[&UnitId(1)].realized_velocity,
        Some(Point2::new(0., 0.))
    );
    assert!(
        inputs[1].0.own_ground_motion[&UnitId(1)]
            .drive_speed
            .is_some()
    );
    std::fs::remove_file(path).unwrap();
}
#[test]
fn exact_core_failure_replays_without_world_or_forged_outcome() {
    let path = path("failure");
    let mut captured = MiniBarTeamStrategy::new_with_input_trace(config(), &path).unwrap();
    let initial = snapshot(0);
    captured
        .step_with_parent(&initial, &Default::default())
        .unwrap();
    let mut changed = snapshot(1);
    // Finite and serializable, but deliberately rejected by Core validation.
    changed.units[0].health=101.;
    let failure = captured
        .step_with_parent(&changed, &Default::default())
        .unwrap_err()
        .to_string();
    drop(captured);
    let report = replay(&path).unwrap();
    assert_eq!(report.failure_tick, Some(Tick(1)));
    assert_eq!(report.failure_error, Some(failure));
    assert_eq!(report.verified_outputs, 1);
    assert_eq!(report.worlds_constructed, 0);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn record_bound_marks_truncation_and_cannot_report_a_successful_trace() {
    let path = path("bound");
    let cfg = config();
    let header = encode(
        &Record::Header {
            schema: 1,
            config: cfg.clone(),
            context: "standard TeamRuntime::new; no external pre-step setters".into(),
            trace_limit_bytes: None,
        },
        MAX_RECORD_BYTES,
    )
    .unwrap()
    .len()
        + 1;
    let limit = header + RESERVE_BYTES + 128;
    let mut writer = InputTrace::with_limit(&path, &cfg, limit).unwrap();
    writer.input(&snapshot(0), &Default::default(), false);
    assert!(writer.complete().is_err());
    drop(writer);
    assert!(std::fs::metadata(&path).unwrap().len() <= limit as u64);
    assert!(replay(&path).unwrap_err().to_string().contains("truncated"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn explicit_default_capacity_preserves_legacy_header_and_trace_bytes() {
    #[derive(Serialize)]
    #[serde(rename_all = "snake_case")]
    enum LegacyHeader {
        Header { schema: u32, config: TeamConfig, context: String },
    }
    let a = path("default-capacity");
    let b = path("explicit-default-capacity");
    let cfg = config();
    let mut expected = serde_json::to_vec(&LegacyHeader::Header {
        schema: 1, config: cfg.clone(),
        context: "standard TeamRuntime::new; no external pre-step setters".into(),
    }).unwrap();
    expected.push(b'\n');
    expected.extend_from_slice(b"\"complete\"\n");
    let mut old = InputTrace::new(&a, &cfg).unwrap();
    let mut explicit = InputTrace::with_capacity(&b, &cfg, MAX_TRACE_BYTES).unwrap();
    old.complete().unwrap();explicit.complete().unwrap();drop(old);drop(explicit);
    assert_eq!(std::fs::read(&a).unwrap(), expected);
    assert_eq!(std::fs::read(&b).unwrap(), expected);
    std::fs::remove_file(a).unwrap();std::fs::remove_file(b).unwrap();
}

#[test]
fn capacity_bounds_refuse_before_file_or_episode_construction() {
    for capacity in [0, RESERVE_BYTES, MAX_SUPPORTED_TRACE_BYTES + 1] {
        let p = path("invalid-capacity");
        assert!(InputTrace::with_capacity(&p, &config(), capacity).is_err());
        assert!(!p.exists());
        // Even the scenario's unsupported schema/team setup is not touched.
        let c = crate::EpisodeConfig {schema_version: 99, ..Default::default()};
        assert!(crate::run_episode_with_team_input_trace_capacity(&c, &p, capacity)
            .err().unwrap().to_string().contains("trace capacity"));
        assert!(!p.exists());
    }
}

#[test]
fn nondefault_capacity_is_bound_and_requires_explicit_replay_admission() {
    let p = path("bound-capacity");
    let capacity = MAX_TRACE_BYTES + 1024;
    let mut trace = InputTrace::with_capacity(&p, &config(), capacity).unwrap();
    trace.complete().unwrap();drop(trace);
    let first = std::fs::read_to_string(&p).unwrap().lines().next().unwrap().to_owned();
    let header: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(header["header"]["trace_limit_bytes"], capacity);
    assert!(replay(&p).unwrap_err().to_string().contains("capacity"));
    assert!(replay_with_capacity(&p, capacity).is_ok());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn greater_than_legacy_capacity_roundtrips_core_only_with_bounded_temporary_data() {
    struct Remove(std::path::PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
    }
    let file = Remove(path("large-explicit-capacity"));
    let capacity = MAX_TRACE_BYTES + 32 * 1024 * 1024;
    let mut writer = InputTrace::with_capacity(&file.0, &config(), capacity).unwrap();
    let mut runtime = TeamRuntime::new(config()).unwrap();
    let mut s = snapshot(0);
    // Valid unused known profiles stress serialization only, not units/World.
    // One record remains far below the unchanged4MiB ceiling.
    let profile = s.profiles["own"].clone();
    for index in 0..64 {
        let name = format!("capacity-fixture-{index}-{}", "x".repeat(4096));
        let mut extra = profile.clone();extra.name = name.clone();
        s.profiles.insert(name, extra);
    }
    s.validate().unwrap();
    let feedback = AdapterFeedback::default();
    let mut count = 0;
    while writer.written <= MAX_TRACE_BYTES + 1024 * 1024 {
        assert!(count < 512, "temporary stress fixture must terminate");
        s.tick = Tick(count);
        let step = runtime.step(&s, &feedback).unwrap();
        writer.input(&s, &feedback, false);writer.output(&step);
        assert!(writer.problem.is_none(), "large fixture must not truncate");
        count += 1;
    }
    writer.complete().unwrap();drop(writer);
    let bytes = std::fs::metadata(&file.0).unwrap().len();
    assert!(bytes > MAX_TRACE_BYTES as u64 && bytes <= capacity as u64);
    assert!(replay(&file.0).is_err());
    let report = replay_with_capacity(&file.0, capacity).unwrap();
    assert_eq!((report.verified_inputs, report.verified_outputs), (count, count));
    assert_eq!(report.worlds_constructed, 0);
    assert!(report.failure_error.is_none());
}

#[test]
fn greater_file_capacity_never_relaxes_the_record_bound_or_truncation_failure() {
    let p = path("large-record-still-refused");
    let mut trace = InputTrace::with_capacity(&p, &config(), MAX_SUPPORTED_TRACE_BYTES).unwrap();
    let mut s = snapshot(0);
    s.profiles.get_mut("own").unwrap().name = "x".repeat(MAX_RECORD_BYTES + 1);
    trace.input(&s, &Default::default(), false);
    assert!(trace.complete().is_err());drop(trace);
    assert!(std::fs::metadata(&p).unwrap().len() < 32 * 1024);
    assert!(replay_with_capacity(&p, MAX_SUPPORTED_TRACE_BYTES).unwrap_err().to_string().contains("truncated"));
    std::fs::remove_file(p).unwrap();
}
#[test]
fn changed_output_and_unsupported_parent_context_are_refused() {
    let path = path("tamper");
    let mut captured = MiniBarTeamStrategy::new_with_input_trace(config(), &path).unwrap();
    captured
        .step_with_parent(&snapshot(0), &Default::default())
        .unwrap();
    captured.input_trace.as_mut().unwrap().complete().unwrap();
    drop(captured);
    let mut records: Vec<Record> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    for record in &mut records {
        if let Record::Output { step, .. } = record {
            step.decision.tick = Tick(999);
        }
    }
    let text = records
        .iter()
        .map(|r| serde_json::to_string(r).unwrap() + "\n")
        .collect::<String>();
    std::fs::write(&path, text).unwrap();
    assert!(replay(&path).is_err());
    std::fs::remove_file(&path).unwrap();
    let mut writer = InputTrace::new(&path, &config()).unwrap();
    writer.unsupported_context("unserializable parent callback");
    assert!(writer.complete().is_err());
    drop(writer);
    assert!(replay(&path).is_err());
    std::fs::remove_file(path).unwrap();
}
