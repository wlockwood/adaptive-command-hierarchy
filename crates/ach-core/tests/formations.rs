use ach_core::*;
fn assignment() -> SquadAssignment {
    SquadAssignment {
        units: vec![UnitId(1), UnitId(2)],
        key: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        squad: SquadId(1),
        revision: 1,
        kind: MissionKind::Hold,
        anchor: Point2::new(200.0, 200.0),
        region: Region {
            center: Point2::new(200.0, 200.0),
            radius: 150.0,
        },
        rally: Point2::new(100.0, 200.0),
        target: Some(UnitId(7)),
        deadline: Tick(200),
        expires: Tick(300),
        may_retreat: true,
        preset_revision: 1,
    }
}
fn view(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(512.0, 512.0));
    for id in 1..=2 {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "fixture".into(),
            position: Point2::new(200.0, 200.0 + id as f32 * 20.0),
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 120.0,
            speed: 60.0,
        });
    }
    s.contacts.push(Contact {
        id: UnitId(7),
        position: Point2::new(260.0, 200.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 20.0,
    });
    s
}
#[test]
fn five_modes_have_finite_bounded_geometry() {
    for mode in [
        FormationMode::Charge,
        FormationMode::Hold,
        FormationMode::Orbit,
        FormationMode::Encircle,
        FormationMode::Kite,
    ] {
        let a = assignment();
        let mut f = FormationExecutor::default();
        f.select(mode, &a, &a.units, Tick(0));
        let out = f.execute(&view(3));
        assert_eq!(out.intents.len(), 2);
        for i in out.intents {
            assert!(a.region.contains(i.destination));
            assert!(i.destination.finite());
        }
    }
}
#[test]
fn same_mode_and_deadline_revision_preserve_orbit_phase() {
    let mut a = assignment();
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Orbit, &a, &a.units, Tick(0));
    f.execute(&view(9));
    let before = f.state.clone().unwrap();
    f.select(FormationMode::Orbit, &a, &a.units, Tick(9));
    assert_eq!(f.state.as_ref().unwrap().phase, before.phase);
    a.revision = 2;
    a.key.revision = 2;
    a.deadline = Tick(220);
    f.select(FormationMode::Orbit, &a, &a.units, Tick(9));
    let after = f.state.as_ref().unwrap();
    assert_eq!(after.phase, before.phase);
    assert_eq!(after.mode_started, before.mode_started);
    assert_eq!(after.slots, before.slots);
    a.anchor.x += 20.0;
    f.select(FormationMode::Orbit, &a, &a.units, Tick(12));
    assert_eq!(f.state.as_ref().unwrap().mode_started, Tick(12));
}
#[test]
fn casualties_and_reinforcements_preserve_surviving_slots() {
    let a = assignment();
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Encircle, &a, &a.units, Tick(0));
    let old = f.state.as_ref().unwrap().slots[&UnitId(2)];
    f.select(
        FormationMode::Encircle,
        &a,
        &[UnitId(2), UnitId(3)],
        Tick(9),
    );
    assert_eq!(f.state.as_ref().unwrap().slots[&UnitId(2)], old);
    assert!(!f.state.as_ref().unwrap().slots.contains_key(&UnitId(1)));
}
#[test]
fn dwell_emergency_and_state_roundtrip() {
    let a = assignment();
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Orbit, &a, &a.units, Tick(0));
    f.select(FormationMode::Charge, &a, &a.units, Tick(3));
    assert_eq!(f.state.as_ref().unwrap().accepted, FormationMode::Orbit);
    f.interrupt(FormationMode::Kite, Tick(4), Tick(8));
    f.execute(&view(9));
    assert_eq!(f.state.as_ref().unwrap().accepted, FormationMode::Orbit);
    let state: FormationState =
        serde_json::from_str(&serde_json::to_string(f.state.as_ref().unwrap()).unwrap()).unwrap();
    let mut restored = FormationExecutor { state: Some(state) };
    for n in 10..60 {
        assert_eq!(f.execute(&view(n)), restored.execute(&view(n)));
    }
}
#[test]
fn hold_mission_can_kite_and_drift_is_measured() {
    let a = assignment();
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Kite, &a, &a.units, Tick(0));
    assert_eq!(f.execute(&view(3)).accepted, FormationMode::Kite);
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Hold, &a, &a.units, Tick(0));
    let out = f.execute(&view(3));
    assert!(out.quality < 1.0);
    assert_eq!(out.blocker, Some(Blocker::ExecutionDrift));
}

#[test]
fn selector_clock_is_distinct_from_execution_clock() {
    let a = assignment();
    let mut controller = brains::squad::SquadController::default();
    let mut s = view(0);
    s.contacts[0].identity = Some("foe".into());
    s.profiles.insert(
        "foe".into(),
        UnitProfile {
            name: "foe".into(),
            health: 100.0,
            cost: ResourceAmount::default(),
            build_time: 1.0,
            build_power: 0.0,
            speed: 30.0,
            range: 50.0,
            damage: 5.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: Default::default(),
        },
    );
    assert_eq!(
        controller.update(&a, &s).report.requested,
        FormationMode::Kite
    );
    s.tick = Tick(3);
    s.profiles.get_mut("foe").unwrap().range = 300.0;
    assert_eq!(
        controller.update(&a, &s).report.requested,
        FormationMode::Kite
    );
    s.tick = Tick(15);
    assert_eq!(
        controller.update(&a, &s).report.requested,
        FormationMode::Hold
    );
}

#[test]
fn interrupted_state_cannot_restore_a_superseded_assignment() {
    let mut a = assignment();
    let mut f = FormationExecutor::default();
    f.select(FormationMode::Orbit, &a, &a.units, Tick(0));
    f.interrupt(FormationMode::Kite, Tick(3), Tick(12));
    a.key.revision = 2;
    a.revision = 2;
    a.deadline = Tick(250);
    f.select(FormationMode::Orbit, &a, &a.units, Tick(6));
    f.execute(&view(15));
    assert_eq!(f.state.as_ref().unwrap().assignment.key, a.key);
}
