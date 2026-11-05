use ach_core::{brains::orderly_withdrawal::*, *};

fn fixture() -> (
    MissionOrder,
    ActorSnapshot,
    Vec<UnitId>,
    Vec<CommandProposal>,
) {
    let region = Region {
        center: Point2::new(500.0, 500.0),
        radius: 700.0,
    };
    let mut order = MissionOrder::new(
        MissionId(7),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(1000),
        region,
    );
    order.rally = Point2::new(900.0, 500.0);
    order.success = SuccessCondition::Reach {
        region: Region {
            center: order.rally,
            radius: 100.0,
        },
    };
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000.0, 1000.0));
    // Deliberately arbitrary definition names: selection must use capabilities.
    for (id, health, speed, range) in [
        (1, 620.0, 30.0, 710.0),
        (2, 1600.0, 42.0, 300.0),
        (3, 500.0, 45.0, 475.0),
        (4, 300.0, 90.0, 180.0),
        (5, 300.0, 75.0, 180.0),
    ] {
        let name = format!("definition-{id}");
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.clone(),
            position: Point2::new(300.0, 400.0 + id as f32 * 35.0),
            health,
            max_health: health,
            active: true,
            role: UnitRole::Combat,
            range,
            speed,
        });
        snapshot.profiles.insert(
            name.clone(),
            UnitProfile {
                name,
                health,
                cost: ResourceAmount::new(id as f64 * 10.0, id as f64 * 100.0),
                build_time: 1.0,
                build_power: 0.0,
                speed,
                range,
                damage: 10.0,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 12.0,
                    nominal_dps: 10.0,
                    ..Default::default()
                },
            },
        );
    }
    let roster: Vec<_> = snapshot.units.iter().map(|u| u.id).collect();
    let commands = roster
        .iter()
        .map(|&unit| CommandProposal {
            id: ProposalId(unit.0),
            owner: ControllerId(11),
            epoch: 2,
            mission: Some(order.key()),
            valid_until: Tick(50),
            command: CoreCommand::CombatIntent {
                unit,
                destination: Some(order.rally),
                target: None,
                pursuit: false,
            },
        })
        .collect();
    (order, snapshot, roster, commands)
}

fn destination(command: &CommandProposal) -> Option<Point2> {
    match command.command {
        CoreCommand::CombatIntent { destination, .. } => destination,
        _ => None,
    }
}

#[test]
fn capabilities_assign_artillery_warrior_support_and_paced_screen_without_metadata_changes() {
    let (order, snapshot, roster, commands) = fixture();
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    let report = executor.last_report();
    assert_eq!(report.roles[&UnitId(1)], WithdrawalRole::Protected);
    assert_eq!(report.roles[&UnitId(2)], WithdrawalRole::Escort);
    assert_eq!(report.roles[&UnitId(3)], WithdrawalRole::Support);
    assert_eq!(report.roles[&UnitId(4)], WithdrawalRole::Screen);
    assert_eq!(report.roles[&UnitId(5)], WithdrawalRole::Screen);
    for (before, after) in commands.iter().zip(&result) {
        let mut expected = before.clone();
        expected.command = after.command.clone();
        assert_eq!(expected, *after);
        let at = destination(after).unwrap();
        assert!(at.distance(snapshot.units[0].position) <= 180.0);
        assert!(order.region.contains(at));
    }
    for (index, a) in result.iter().enumerate() {
        for b in &result[index + 1..] {
            assert!(destination(a).unwrap().distance(destination(b).unwrap()) >= 96.0);
        }
    }
}

#[test]
fn legacy_completion_expiry_and_uncontrolled_commands_are_exact_passthrough() {
    let (order, mut snapshot, roster, commands) = fixture();
    let mut executor = OrderlyWithdrawal::default();
    assert_eq!(
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            false,
            OrderlyWithdrawalMode::default(),
            commands.clone()
        ),
        commands
    );
    assert_eq!(
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            true,
            OrderlyWithdrawalMode::Escorted,
            commands.clone()
        ),
        commands
    );
    assert_eq!(
        executor.redirect(
            &order,
            &snapshot,
            &[],
            false,
            OrderlyWithdrawalMode::Escorted,
            commands.clone()
        ),
        commands
    );
    snapshot.tick = order.expires;
    assert_eq!(
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            false,
            OrderlyWithdrawalMode::Escorted,
            commands.clone()
        ),
        commands
    );
}

#[test]
fn fire_preferences_and_existing_targets_are_preserved() {
    let (order, snapshot, roster, mut commands) = fixture();
    if let CoreCommand::CombatIntent { target, .. } = &mut commands[0].command {
        *target = Some(Target::Ground {
            position: Point2::new(200.0, 300.0),
        });
    }
    commands.push(CommandProposal {
        id: ProposalId(99),
        command: CoreCommand::SetFireTarget {
            unit: UnitId(2),
            target: Some(UnitId(88)),
        },
        ..commands[0].clone()
    });
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    assert_eq!(result.last(), commands.last());
    match (&result[0].command, &commands[0].command) {
        (
            CoreCommand::CombatIntent { target: a, .. },
            CoreCommand::CombatIntent { target: b, .. },
        ) => assert_eq!(a, b),
        _ => panic!("movement should remain a combat intent"),
    }
}

#[test]
fn escort_casualty_reassigns_cover_without_reselecting_protected_unit() {
    let (order, mut snapshot, roster, commands) = fixture();
    let mut executor = OrderlyWithdrawal::default();
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    snapshot.units[1].active = false;
    snapshot.units[1].health = 0.0;
    snapshot.tick = Tick(20);
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert_eq!(
        executor.last_report().roles[&UnitId(1)],
        WithdrawalRole::Protected
    );
    assert!(!executor.last_report().roles.contains_key(&UnitId(2)));
    assert_eq!(
        executor
            .last_report()
            .roles
            .values()
            .filter(|r| **r == WithdrawalRole::Escort)
            .count(),
        1
    );
}

#[test]
fn immobility_and_unknown_radar_escalate_without_authorizing_abandonment() {
    let (mut order, mut snapshot, roster, commands) = fixture();
    order.deviations.push(PermittedDeviation::EmergencyRetreat);
    snapshot.units[0].speed = 0.0;
    snapshot.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(240.0, 435.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 40.0,
    });
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert_eq!(executor.last_report().unknown_current_contacts, 1);
    assert!(
        executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::ProtectedImmobile)
    );
    assert!(
        executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::UnknownForce)
    );
    assert_eq!(
        executor.last_report().roles[&UnitId(1)],
        WithdrawalRole::Protected
    );
    assert!(
        destination(&result[3])
            .unwrap()
            .distance(snapshot.units[0].position)
            < 180.0
    );
}

#[test]
fn stalled_protected_group_requires_parent_decision_and_roles_survive_contact_loss() {
    let (order, mut snapshot, roster, commands) = fixture();
    let mut executor = OrderlyWithdrawal::default();
    snapshot.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(100.0, 435.0),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.0,
        position_error: 40.0,
    });
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    let roles = executor.last_report().roles.clone();
    snapshot.contacts.clear();
    snapshot.tick = Tick(110);
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert_eq!(roles, executor.last_report().roles);
    assert!(
        executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::ProtectedStalled)
    );
    assert_eq!(executor.last_report().unknown_current_contacts, 0);
}

#[test]
fn overwhelming_observed_pressure_escalates_instead_of_authorizing_sacrifice() {
    let (order, mut snapshot, roster, commands) = fixture();
    let mut hostile = snapshot.profiles["definition-2"].clone();
    hostile.range = 900.0;
    hostile.combat.nominal_dps = 10000.0;
    snapshot.profiles.insert("observed-enemy".into(), hostile);
    snapshot.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(250.0, 435.0),
        identity: Some("observed-enemy".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert!(
        executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::ObservedPressure)
    );
    assert_eq!(executor.last_report().known_hostile_nominal_dps, 10000.0);
    assert!(executor.last_report().emergency_release_requires_parent);
    assert_eq!(
        executor.last_report().roles[&UnitId(1)],
        WithdrawalRole::Protected
    );
    for command in result {
        if let Some(at) = destination(&command) {
            assert!(at.distance(snapshot.units[0].position) <= 180.0);
        }
    }
}

#[test]
fn narrow_authorized_arrival_holds_instead_of_stacking_or_leaving_bounds() {
    let (mut order, mut snapshot, roster, commands) = fixture();
    order.region = Region {
        center: Point2::new(310.0, 450.0),
        radius: 25.0,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    order.rally = order.region.center;
    order.success = SuccessCondition::Reach {
        region: order.region,
    };
    for unit in &mut snapshot.units {
        unit.position = order.region.center;
    }
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert!(
        executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::StationBlocked)
    );
    for command in result {
        if let Some(at) = destination(&command) {
            assert!(order.region.contains(at));
        }
    }
    assert!(!executor.last_report().held.is_empty());
}

#[test]
fn settled_protected_unit_inside_reach_region_is_not_stalled_while_group_arrives() {
    let (order, mut snapshot, roster, mut commands) = fixture();
    snapshot.units[0].position = Point2::new(810.0, 500.0);
    // Other members remain outside Reach: parent completion must remain false.
    assert!(
        matches!(order.success, SuccessCondition::Reach { region } if region.contains(snapshot.units[0].position) && !region.contains(snapshot.units[1].position))
    );
    for command in &mut commands {
        command.valid_until = Tick(500);
    }
    let mut executor = OrderlyWithdrawal::default();
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    snapshot.tick = Tick(110);
    executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert!(
        !executor
            .last_report()
            .escalations
            .contains(&WithdrawalEscalation::ProtectedStalled)
    );
}

#[test]
fn captured_arrival_handover_respects_native_spacing_inset_and_current_envelope() {
    for count in [5, 6] {
        let (mut order, mut snapshot, mut roster, mut commands) = fixture();
        order.rally = Point2::new(300.0, 300.0);
        order.success = SuccessCondition::Reach {
            region: Region {
                center: order.rally,
                radius: 128.0,
            },
        };
        // Frozen old-case final own positions, mapped to fixture capability order.
        let positions = [
            (387.02316, 429.46982),
            (413.14816, 371.1463),
            (339.54364, 230.13293),
            (293.62863, 428.18463),
            (219.59073, 293.6284),
        ];
        for (unit, (x, z)) in snapshot.units.iter_mut().zip(positions) {
            unit.position = Point2::new(x, z);
        }
        for profile in snapshot.profiles.values_mut() {
            profile.combat.radius = 32.0;
        }
        for proposal in &mut commands {
            proposal.valid_until = Tick(500);
            if let CoreCommand::CombatIntent { destination, .. } = &mut proposal.command {
                *destination = Some(order.rally);
            }
        }
        if count == 6 {
            let mut extra = snapshot.units[3].clone();
            extra.id = UnitId(6);
            extra.position = Point2::new(430.0, 410.0);
            snapshot.units.push(extra);
            roster.push(UnitId(6));
            let mut proposal = commands[3].clone();
            proposal.id = ProposalId(6);
            proposal.command = CoreCommand::CombatIntent {
                unit: UnitId(6),
                destination: Some(order.rally),
                target: None,
                pursuit: false,
            };
            commands.push(proposal);
        }
        let mut executor = OrderlyWithdrawal::default();
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            false,
            OrderlyWithdrawalMode::Escorted,
            commands.clone(),
        );
        for at in executor.last_report().stations.values() {
            assert!(at.distance(order.rally) <= 110.0);
            assert!(at.distance(snapshot.units[0].position) <= 180.0);
        }
        // Intermediate holds must resolve once the protected unit advances;
        // the complete final group fits in the unchanged parent Reach circle.
        snapshot.units[0].position = order.rally;
        snapshot.tick = Tick(20);
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            false,
            OrderlyWithdrawalMode::Escorted,
            commands,
        );
        let report = executor.last_report();
        assert_eq!(report.stations.len(), count);
        assert!(report.held.is_empty());
        for (&id, at) in &report.stations {
            assert!(at.distance(order.rally) <= 110.0);
            for (&other, other_at) in &report.stations {
                if other > id {
                    assert!(at.distance(*other_at) >= 96.0);
                }
            }
        }
    }
}

#[test]
fn active_partial_arrival_can_resume_settlement_but_completed_order_cannot() {
    let (order, mut snapshot, roster, mut commands) = fixture();
    snapshot.units[0].position = Point2::new(810.0, 500.0);
    commands[0].command = CoreCommand::CancelOrders { unit: UnitId(1) };
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands.clone(),
    );
    assert!(executor.last_report().final_settlement);
    assert!(
        executor
            .last_report()
            .resumed_for_settlement
            .contains(&UnitId(1))
    );
    assert_eq!(destination(&result[0]), Some(order.rally));
    assert_eq!(
        executor.redirect(
            &order,
            &snapshot,
            &roster,
            true,
            OrderlyWithdrawalMode::Escorted,
            commands.clone()
        ),
        commands
    );
}

#[test]
fn occupied_supported_rally_reserves_factory_structure_and_garrison_disks() {
    let (mut order, mut snapshot, mut roster, mut commands) = fixture();
    order.region = Region {
        center: Point2::new(1536.0, 768.0),
        radius: 2100.0,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    order.rally = Point2::new(340.0, 1266.0);
    order.success = SuccessCondition::Reach {
        region: Region {
            center: order.rally,
            radius: 128.0,
        },
    };
    snapshot.map_size = Point2::new(3072.0, 1536.0);
    for (index, unit) in snapshot.units.iter_mut().enumerate() {
        unit.position = Point2::new(400.0 + index as f32 * 12.0, 1266.0);
    }
    for profile in snapshot.profiles.values_mut() {
        profile.combat.radius = 32.0;
    }
    let mut extra = snapshot.units[3].clone();
    extra.id = UnitId(6);
    snapshot.units.push(extra);
    roster.push(UnitId(6));
    let mut proposal = commands[3].clone();
    proposal.id = ProposalId(6);
    proposal.command = CoreCommand::CombatIntent {
        unit: UnitId(6),
        destination: Some(order.rally),
        target: None,
        pursuit: false,
    };
    commands.push(proposal);
    for proposal in &mut commands {
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposal.command {
            *destination = Some(order.rally);
        }
    }
    // Actual supported-B base/garrison geometry. The last sensor deliberately
    // has no profile, exercising the shared default radius rather than zero.
    for (id, role, at, radius) in [
        (90, UnitRole::Factory, Point2::new(336.0, 1264.0), 64.0),
        (91, UnitRole::Combat, Point2::new(480.0, 1236.0), 32.0),
        (92, UnitRole::Structure, Point2::new(370.0, 1116.0), 32.0),
        (93, UnitRole::Structure, Point2::new(490.0, 1366.0), 16.0),
    ] {
        let definition = format!("fixed-{id}");
        let mut unit = snapshot.units[0].clone();
        unit.id = UnitId(id);
        unit.definition = definition.clone();
        unit.role = role;
        unit.position = at;
        unit.speed = 0.0;
        snapshot.units.push(unit);
        if id != 93 {
            let mut profile = snapshot.profiles["definition-1"].clone();
            profile.name = definition.clone();
            profile.role = role;
            profile.combat.radius = radius;
            snapshot.profiles.insert(definition, profile);
        }
    }
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    let report = executor.last_report();
    assert_eq!(report.fixed_reservations.len(), 4);
    assert_eq!(report.stations.len() + report.held.len(), 6);
    for (&id, at) in &report.stations {
        assert!(at.distance(order.rally) <= 110.0);
        assert!(at.distance(snapshot.units[0].position) <= 180.0);
        for fixed in snapshot.units.iter().filter(|u| !roster.contains(&u.id)) {
            let radius = snapshot
                .profiles
                .get(&fixed.definition)
                .map_or(16.0, |p| p.combat.radius.max(8.0));
            assert!(at.distance(fixed.position) >= 96.0_f32.max(32.0 + radius + 8.0));
        }
        for (&other, other_at) in &report.stations {
            if other > id {
                assert!(at.distance(*other_at) >= 96.0);
            }
        }
    }
    if !report.held.is_empty() {
        assert!(
            report
                .escalations
                .contains(&WithdrawalEscalation::StationBlocked)
        );
    }
    for command in &result {
        if report.held.contains(&command.command.unit()) {
            assert_eq!(destination(command), None);
        }
    }
    assert!(matches!(order.success,SuccessCondition::Reach { region } if region.radius == 128.0));
}

#[test]
fn other_mission_and_expired_leases_are_never_rewritten() {
    let (order, snapshot, roster, mut commands) = fixture();
    commands[0].mission = Some(MissionKey {
        id: order.id,
        revision: 9,
    });
    commands[1].valid_until = snapshot.tick;
    let before = commands.clone();
    let mut executor = OrderlyWithdrawal::default();
    let result = executor.redirect(
        &order,
        &snapshot,
        &roster,
        false,
        OrderlyWithdrawalMode::Escorted,
        commands,
    );
    assert_eq!(before[0], result[0]);
    assert_eq!(before[1], result[1]);
}

#[test]
fn current_observation_is_fresh_pre_tactical_and_preserves_actual_controller_state() {
    let (o,mut s,ids,commands)=fixture();let mut observed=OrderlyWithdrawal::default();
    observed.redirect(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted,commands.clone());
    let before=observed.last_report().clone();let mut control=observed.clone();
    s.tick=Tick(120);s.units[0].health=500.;s.units[0].speed=0.;
    for _ in 0..3 {
        let view=observed.observe_current(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted);
        assert_eq!(view.report().tick,Tick(120));assert_eq!(view.report().mission,Some(o.key()));
        assert!(!view.tactical_plan_observed());assert!(view.report().stations.is_empty());
        assert!(view.report().held.is_empty());assert!(!view.report().final_settlement);
        assert!(view.report().fixed_reservations.is_empty());
        assert_eq!(view.report().protected_health_fraction,Some(500./620.));
        assert!(view.report().escalations.contains(&WithdrawalEscalation::ProtectedImmobile));
        assert!(view.report().escalations.contains(&WithdrawalEscalation::ProtectedStalled));
        assert_eq!(observed.last_report(),&before);
    }
    for tick in [120,121,190] {
        s.tick=Tick(tick);let mut commands=commands.clone();for p in &mut commands {p.valid_until=Tick(500);}
        let a=observed.redirect(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted,commands.clone());
        let b=control.redirect(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted,commands);
        assert_eq!(a,b);assert_eq!(observed.last_report(),control.last_report());
    }
}

#[test]
fn prefix_observation_matches_redirect_evidence_without_claiming_its_planned_stations() {
    let (o,s,ids,commands)=fixture();let mut controller=OrderlyWithdrawal::default();
    let observation=controller.observe_current(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted);
    controller.redirect(&o,&s,&ids,false,OrderlyWithdrawalMode::Escorted,commands);
    let mut actual=controller.last_report().clone();actual.stations.clear();actual.fixed_reservations.clear();actual.held.clear();
    actual.final_settlement=false;actual.resumed_for_settlement.clear();
    actual.escalations.retain(|e|*e!=WithdrawalEscalation::StationBlocked);
    assert_eq!(&actual,observation.report());
    assert!(!controller.last_report().stations.is_empty());
}
