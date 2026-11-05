use ach_core::{strategic_opening::*, team::*, *};

fn amount(n: f64) -> ResourceAmount {
    ResourceAmount::new(n, n)
}
fn input(tick: u64) -> StrategicInput {
    StrategicInput {
        tick: Tick(tick),
        horizon: Tick(9000),
        stocks: amount(100.),
        net_energy_flow: 10.,
        lifetime_limit: amount(1000.),
        lifetime_used: amount(200.),
        baseline_charge: Some(amount(200.)),
        category_charges: Some(CategoryAmounts::default()),
        bootstrap_ready: true,
        bootstrap_economy: None,
        defense_shortfall: Some(0.),
        raid_shortfall: Some(0.),
        visible_opportunity: true,
        urgent_defense: false,
        anonymous_contacts: 0,
    }
}
fn controller(assignment: StrategicAssignment) -> StrategicController {
    StrategicController::new(StrategicOpeningConfig {
        assignment,
        ..Default::default()
    })
    .unwrap()
}
fn sync(c: &StrategicController, mut i: StrategicInput) -> StrategicInput {
    i.category_charges = Some(c.current_charges());
    i.lifetime_used = i.baseline_charge.unwrap().plus(c.current_charges().total());
    i
}

#[test]
fn assignments_change_enforced_shares_and_mission_preferences() {
    let mut econ = controller(StrategicAssignment::EconomyFirst);
    let mut military = controller(StrategicAssignment::MilitaryFirst);
    let e = econ.decide(input(0)).unwrap().intent.unwrap();
    let m = military.decide(input(0)).unwrap().intent.unwrap();
    assert_eq!(e.posture, StrategicPosture::ExpandEconomy);
    assert_eq!(m.posture, StrategicPosture::ApplyPressure);
    assert_eq!(e.caps.economy, amount(600.));
    assert_eq!(m.caps.economy, amount(200.));
    assert!(m.raid_priority > e.raid_priority);
    assert!(
        econ.admit(JobId(1), MacroCategory::Economy, amount(500.), Tick(0))
            .allowed()
    );
    assert!(
        !military
            .admit(JobId(1), MacroCategory::Economy, amount(500.), Tick(0))
            .allowed()
    );
}

#[test]
fn persisted_round_caps_and_idempotent_admissions_conserve_the_original_authority() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    let first = c.decide(input(0)).unwrap().intent.unwrap();
    for (job, cost) in [(1, 300.), (2, 250.)] {
        assert!(
            c.admit(JobId(job), MacroCategory::Economy, amount(cost), Tick(0))
                .allowed()
        );
    }
    assert!(matches!(
        c.admit(JobId(1), MacroCategory::Economy, amount(300.), Tick(0)),
        AdmissionOutcome::AlreadyAdmitted { .. }
    ));
    for tick in 1..150 {
        let i = sync(&c, input(tick));
        let d = c.decide(i).unwrap();
        assert_eq!(d.intent.unwrap().caps, first.caps);
    }
    assert!(
        !c.admit(JobId(3), MacroCategory::Economy, amount(100.), Tick(149))
            .allowed()
    );
    assert!(
        c.admit(JobId(4), MacroCategory::Military, amount(200.), Tick(149))
            .allowed()
    );
    assert!(
        !c.admit(JobId(5), MacroCategory::Military, amount(1.), Tick(149))
            .allowed()
    );
    assert_eq!(c.current_charges().total(), amount(750.));
    let next = c.decide(sync(&c, input(150))).unwrap().intent.unwrap();
    assert!(amount(1000.).covers(amount(200.).plus(next.caps.total())));
    assert_eq!(next.caps.economy, amount(587.5));
}

#[test]
fn cancellation_frees_only_actual_ledger_release_and_unknown_work_stays_held() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    c.decide(input(0)).unwrap();
    c.admit(JobId(1), MacroCategory::Economy, amount(400.), Tick(0));
    c.reconcile_charge(JobId(1), None).unwrap();
    assert_eq!(c.current_charges().economy, amount(400.));
    assert!(
        !c.admit(JobId(2), MacroCategory::Economy, amount(1.), Tick(0))
            .allowed()
    );
    let unknown = c.decide(sync(&c, input(150))).unwrap();
    assert_eq!(unknown.reason, StrategicReason::UnknownAccounting);
    c.reconcile_charge(JobId(1), Some(amount(75.))).unwrap();
    let d = c.decide(sync(&c, input(151))).unwrap().intent.unwrap();
    assert_eq!(d.caps.economy, amount(618.75));
    assert_eq!(c.current_charges().economy, amount(75.));
    assert!(amount(1000.).covers(amount(200.).plus(d.caps.total())));
    assert!(c.reconcile_charge(JobId(1), Some(amount(401.))).is_err());
}

#[test]
fn feedback_changes_posture_with_dwell_and_critical_interruptions() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    c.decide(input(0)).unwrap();
    let mut defense = input(150);
    defense.defense_shortfall = Some(20.);
    assert_eq!(
        c.decide(defense.clone()).unwrap().intent.unwrap().posture,
        StrategicPosture::ExpandEconomy
    );
    defense.tick = Tick(300);
    assert_eq!(
        c.decide(defense).unwrap().intent.unwrap().posture,
        StrategicPosture::ReinforceDefense
    );
    let mut stress = input(301);
    stress.net_energy_flow = -10.;
    stress.stocks.energy = 0.;
    let recovery = c.decide(stress).unwrap().intent.unwrap();
    assert_eq!(recovery.posture, StrategicPosture::RecoverEnergy);
    assert_eq!(recovery.caps.military, amount(0.));
    let mut urgent = input(302);
    urgent.urgent_defense = true;
    assert_eq!(
        c.decide(urgent).unwrap().intent.unwrap().posture,
        StrategicPosture::ReinforceDefense
    );
}

#[test]
fn missing_feedback_and_accounting_block_commitment_without_freeing_charge() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    c.decide(input(0)).unwrap();
    c.admit(JobId(1), MacroCategory::Economy, amount(200.), Tick(0));
    let mut missing = sync(&c, input(1));
    missing.defense_shortfall = None;
    assert_eq!(
        c.decide(missing).unwrap().reason,
        StrategicReason::UnknownFeedback
    );
    assert!(
        !c.admit(JobId(2), MacroCategory::Economy, amount(1.), Tick(1))
            .allowed()
    );
    let mismatch = input(2);
    assert_eq!(
        c.decide(mismatch).unwrap().reason,
        StrategicReason::UnknownAccounting
    );
    assert_eq!(c.current_charges().economy, amount(200.));
    let mut missing = sync(&c, input(3));
    missing.category_charges = None;
    assert_eq!(
        c.decide(missing).unwrap().reason,
        StrategicReason::UnknownAccounting
    );
}

#[test]
fn bootstrap_expiry_stale_ticks_invalid_numbers_and_job_reuse_fail_closed() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    let mut i = input(0);
    i.bootstrap_ready = false;
    c.decide(i).unwrap();
    assert!(
        !c.admit(JobId(1), MacroCategory::Economy, amount(1.), Tick(0))
            .allowed()
    );
    c.decide(input(1)).unwrap();
    assert!(
        c.admit(JobId(1), MacroCategory::Economy, amount(5.), Tick(1))
            .allowed()
    );
    assert!(
        !c.admit(JobId(1), MacroCategory::Military, amount(5.), Tick(1))
            .allowed()
    );
    assert!(
        !c.admit(JobId(0), MacroCategory::Economy, amount(5.), Tick(1))
            .allowed()
    );
    assert!(
        !c.admit(JobId(2), MacroCategory::Economy, amount(f64::NAN), Tick(1))
            .allowed()
    );
    assert!(
        !c.admit(JobId(2), MacroCategory::Economy, amount(5.), Tick(151))
            .allowed()
    );
    assert_eq!(c.decide(input(0)).unwrap_err(), CoreError::StaleRevision);
    let mut invalid = sync(&c, input(2));
    invalid.net_energy_flow = f64::NAN;
    assert_eq!(c.decide(invalid).unwrap_err(), CoreError::InvalidInput);
    let expired = c.decide(sync(&c, input(9000))).unwrap();
    assert_eq!(expired.reason, StrategicReason::Expired);
    assert!(
        !c.admit(JobId(2), MacroCategory::Economy, amount(5.), Tick(9000))
            .allowed()
    );
}

#[test]
fn anonymous_contacts_do_not_create_pressure_and_hidden_world_is_absent_from_the_boundary() {
    let mut a = controller(StrategicAssignment::MilitaryFirst);
    let mut b = controller(StrategicAssignment::MilitaryFirst);
    let mut legal = input(0);
    legal.visible_opportunity = false;
    legal.anonymous_contacts = 9;
    assert_eq!(a.decide(legal.clone()).unwrap(), b.decide(legal).unwrap());
    assert_ne!(a.intent().unwrap().posture, StrategicPosture::ApplyPressure);
}

#[test]
fn record_truncation_never_changes_control_or_charges() {
    let mut bounded = StrategicController::new(StrategicOpeningConfig {
        max_records: 1,
        ..Default::default()
    })
    .unwrap();
    let mut full = controller(StrategicAssignment::EconomyFirst);
    for tick in [0, 150, 300, 450] {
        assert_eq!(
            bounded.decide(input(tick)).unwrap(),
            full.decide(input(tick)).unwrap()
        );
    }
    assert!(bounded.records_truncated());
    assert_eq!(bounded.records().len(), 1);
    assert_eq!(
        bounded.admit(JobId(1), MacroCategory::Economy, amount(200.), Tick(450)),
        full.admit(JobId(1), MacroCategory::Economy, amount(200.), Tick(450))
    );
}

#[test]
fn config_bounds_reject_invalid_cadence_and_record_capacity() {
    for cfg in [
        StrategicOpeningConfig {
            decision_interval_ticks: 0,
            ..Default::default()
        },
        StrategicOpeningConfig {
            max_records: 0,
            ..Default::default()
        },
        StrategicOpeningConfig {
            minimum_posture_hold_ticks: 90001,
            ..Default::default()
        },
    ] {
        assert!(StrategicController::new(cfg).is_err());
    }
}

fn area() -> Region {
    Region {
        center: Point2::new(50., 50.),
        radius: 70.,
    }
}
fn team_snapshot(tick: u64) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(100., 100.));
    for (id, role) in [(1, UnitRole::Builder), (5, UnitRole::Combat)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: format!("{role:?}"),
            position: Point2::new(40., 40.),
            health: 100.,
            max_health: 100.,
            active: true,
            role,
            range: if role == UnitRole::Combat { 20. } else { 0. },
            speed: 10.,
        });
    }
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(70., 70.),
        identity: Some("enemy".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s
}
fn opening_team() -> TeamRuntime {
    TeamRuntime::new_opening(TeamConfig {
        schema_version: 1,
        platoons: vec![],
        reserve: vec![],
        reserve_region: area(),
        allocation: AllocationPolicy::ReserveByShortfall,
        operations_interval: 1,
        budget: ResourceAmount::default(),
    })
    .unwrap()
}
fn raid_spec() -> PlatoonSpec {
    PlatoonSpec {
        id: PlatoonId(1),
        members: vec![],
        priority: 1,
        objective_region: area(),
        assembly_region: area(),
        desired_combat_value: 100.,
        settings: BotConfig {
            mission: MissionKind::Raid,
            target: Some(UnitId(99)),
            region: area(),
            rally: Point2::new(40., 40.),
            deadline: Tick(600),
            expires: Tick(900),
            budget: ResourceAmount::default(),
            ..Default::default()
        },
    }
}

#[test]
fn allocation_metadata_preserves_mission_revision_membership_and_epoch() {
    let mut team = opening_team();
    let s = team_snapshot(0);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    team.add_opening_platoon(raid_spec(), &s).unwrap();
    team.transfer_reserve(UnitId(5), PlatoonId(1), Tick(0))
        .unwrap();
    let mission = team.missions()[0].1.clone();
    let token = team.roster().token(UnitId(5));
    assert!(!team.opening_member_ready(UnitId(5)));
    for _ in 0..3 {
        team.update_opening_allocation(PlatoonId(1), 180, 250., Tick(0))
            .unwrap();
    }
    assert_eq!(team.missions()[0].1, mission);
    assert_eq!(team.roster().token(UnitId(5)), token);
    assert_eq!(
        team.assignments().assignment(UnitId(5)),
        Some(Some(PlatoonId(1)))
    );
    assert!(!team.opening_member_ready(UnitId(5)));
    assert_eq!(
        team.update_opening_allocation(PlatoonId(1), 180, f64::NAN, Tick(0)),
        Err(CoreError::InvalidInput)
    );
    assert_eq!(
        team.update_opening_allocation(PlatoonId(1), 180, 200., Tick(1)),
        Err(CoreError::AuthorityViolation)
    );
    assert_eq!(team.missions()[0].1, mission);
    team.retire_opening_platoon(PlatoonId(1), Tick(0)).unwrap();
    assert!(
        team.update_opening_allocation(PlatoonId(1), 180, 200., Tick(0))
            .is_err()
    );
}

#[test]
fn terminal_objectives_reject_metadata_updates() {
    let mut team = opening_team();
    let s = team_snapshot(0);
    team.step(&s, &AdapterFeedback::default()).unwrap();
    team.add_opening_platoon(raid_spec(), &s).unwrap();
    let mut lost = s;
    lost.tick = Tick(600);
    team.observe_final(&lost, &AdapterFeedback::default())
        .unwrap();
    assert!(team.missions()[0].2.terminal());
    assert_eq!(
        team.update_opening_allocation(PlatoonId(1), 180, 200., Tick(600)),
        Err(CoreError::TerminalMission)
    );
}

fn allocator_snapshot(tick: u64) -> ActorSnapshot {
    use ach_core::terrain::*;
    let mut s = team_snapshot(tick);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(5))
        .unwrap()
        .definition = "combat".into();
    s.profiles.insert(
        "combat".into(),
        UnitProfile {
            name: "combat".into(),
            health: 100.,
            cost: ResourceAmount::new(100., 1200.),
            build_time: 1.,
            build_power: 0.,
            speed: 10.,
            range: 20.,
            damage: 5.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 1.,
                nominal_dps: 5.,
                ..Default::default()
            },
        },
    );
    s.own_movement_classes.insert(UnitId(5), "bot".into());
    s.contacts.push(Contact {
        id: UnitId(98),
        position: Point2::new(70., 70.),
        identity: Some("enemy".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    s.known_terrain = Some(std::sync::Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 11,
            rows: 11,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 10.,
            step_z: 10.,
            values: vec![0.; 121],
        },
        passability: vec![MovementLayer {
            movement_class: "bot".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 10.,
            cell_size_z: 10.,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }));
    s
}

#[test]
fn metadata_changes_real_reserve_order_only_when_explicitly_enabled() {
    for update in [false, true] {
        let mut team = opening_team();
        let mut first = allocator_snapshot(0);
        first.units.retain(|u| u.id != UnitId(5));
        first.own_movement_classes.remove(&UnitId(5));
        team.step(&first, &AdapterFeedback::default()).unwrap();
        let mut a = raid_spec();
        a.priority = 120;
        let mut b = raid_spec();
        b.id = PlatoonId(2);
        b.priority = 80;
        b.settings.target = Some(UnitId(98));
        team.add_opening_platoon(a, &first).unwrap();
        team.add_opening_platoon(b, &first).unwrap();
        let keys: Vec<_> = team
            .missions()
            .iter()
            .map(|(_, order, _, _)| order.key())
            .collect();
        if update {
            team.update_opening_allocation(PlatoonId(2), 180, 250., Tick(0))
                .unwrap();
        }
        let out = team
            .step(&allocator_snapshot(1), &AdapterFeedback::default())
            .unwrap();
        assert_eq!(
            team.assignments().assignment(UnitId(5)),
            Some(Some(PlatoonId(if update { 2 } else { 1 })))
        );
        assert_eq!(out.decision.transfers.len(), 1);
        assert_eq!(
            team.missions()
                .iter()
                .map(|(_, order, _, _)| order.key())
                .collect::<Vec<_>>(),
            keys
        );
    }
}

#[test]
fn stored_energy_funds_temporary_outflow_until_the_eight_second_forecast_is_short() {
    let mut buffered = controller(StrategicAssignment::MilitaryFirst);
    let mut plenty = input(0);
    plenty.net_energy_flow = -10.;
    plenty.stocks.energy = 100.;
    assert_eq!(
        buffered.decide(plenty).unwrap().intent.unwrap().posture,
        StrategicPosture::ApplyPressure
    );
    let mut short = controller(StrategicAssignment::MilitaryFirst);
    let mut empty = input(0);
    empty.net_energy_flow = -10.;
    empty.stocks.energy = 79.;
    assert_eq!(
        short.decide(empty).unwrap().intent.unwrap().posture,
        StrategicPosture::RecoverEnergy
    );
}

#[test]
fn ledger_charge_is_full_hold_until_cancellation_then_only_actual_spend() {
    let mut ledger = BudgetLedger::default();
    ledger
        .grant(Authorization {
            id: AuthorizationId(1),
            limit: amount(1000.),
            expires: Tick(9000),
        })
        .unwrap();
    ledger
        .reserve(
            ReservationRequest {
                id: ReservationId(7),
                authorization: AuthorizationId(1),
                owner: ControllerId(3),
                amount: amount(400.),
            },
            Tick(0),
        )
        .unwrap();
    assert_eq!(
        ledger.reservation_charge(ReservationId(7)),
        Some(amount(400.))
    );
    ledger.commit(ReservationId(7), Tick(0)).unwrap();
    ledger.record_spend(ReservationId(7), amount(75.)).unwrap();
    assert_eq!(
        ledger.reservation_charge(ReservationId(7)),
        Some(amount(400.))
    );
    assert_eq!(ledger.cancel(ReservationId(7)).unwrap(), amount(325.));
    assert_eq!(
        ledger.reservation_charge(ReservationId(7)),
        Some(amount(75.))
    );
    assert_eq!(ledger.reservation_charge(ReservationId(999)), None);
    assert_eq!(ledger.used(AuthorizationId(1)), amount(75.));
}

#[test]
fn componentwise_caps_and_unclassified_baseline_growth_fail_closed() {
    let mut c = controller(StrategicAssignment::EconomyFirst);
    c.decide(input(0)).unwrap();
    assert!(
        c.admit(
            JobId(1),
            MacroCategory::Economy,
            ResourceAmount::new(200., 550.),
            Tick(0)
        )
        .allowed()
    );
    assert!(
        !c.admit(
            JobId(2),
            MacroCategory::Economy,
            ResourceAmount::new(10., 60.),
            Tick(0)
        )
        .allowed()
    );
    assert!(
        c.admit(
            JobId(3),
            MacroCategory::Military,
            ResourceAmount::new(50., 200.),
            Tick(0)
        )
        .allowed()
    );
    let next = c.decide(sync(&c, input(150))).unwrap().intent.unwrap();
    assert!(amount(1000.).covers(amount(200.).plus(next.caps.total())));

    let mut unexplained = controller(StrategicAssignment::EconomyFirst);
    unexplained.decide(input(0)).unwrap();
    let mut extra = input(1);
    extra.baseline_charge = Some(amount(300.));
    extra.lifetime_used = amount(300.);
    assert_eq!(
        unexplained.decide(extra).unwrap().reason,
        StrategicReason::UnknownAccounting
    );
    assert!(
        !unexplained
            .admit(JobId(1), MacroCategory::Economy, amount(1.), Tick(1))
            .allowed()
    );
}
