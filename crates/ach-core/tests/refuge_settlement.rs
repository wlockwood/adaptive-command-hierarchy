use ach_core::{
    brains::{platoon::PlatoonController, refuge_formation as formation},
    static_blockers::*,
    terrain::*,
    *,
};
use std::{collections::BTreeMap, sync::Arc};

fn snapshot(count: usize, seed: usize) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(4096., 4096.));
    for i in 0..count {
        let kind = (i + seed) % 4;
        let radius = [11., 18., 27., 33.][kind];
        let name = format!("body-{kind}");
        let id = UnitId(i as u64 + 1);
        let position = Point2::new(500. + (i % 8) as f32 * 160., 700. + (i / 8) as f32 * 160.);
        s.units.push(OwnUnit {
            id,
            definition: name.clone(),
            position,
            health: 1000.,
            max_health: 1000.,
            active: true,
            role: UnitRole::Combat,
            range: 180.,
            speed: 40.,
        });
        s.profiles.insert(
            name.clone(),
            UnitProfile {
                name,
                health: 1000.,
                cost: ResourceAmount::new(54., 900.),
                build_time: 1.,
                build_power: 0.,
                speed: 40.,
                range: 180.,
                damage: 10.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius,
                    ..Default::default()
                },
            },
        );
        s.own_kinematics.insert(
            id,
            OwnKinematics {
                heading: 0.,
                realized_velocity: Some(Point2::new(0., 0.)),
            },
        );
        s.own_movement_classes.insert(id, "ground".into());
    }
    s.units.push(OwnUnit {
        id: UnitId(1000),
        definition: "support".into(),
        position: Point2::new(2600., 1800.),
        health: 1000.,
        max_health: 1000.,
        active: true,
        role: UnitRole::Structure,
        range: 2000.,
        speed: 0.,
    });
    s.profiles.insert(
        "support".into(),
        UnitProfile {
            name: "support".into(),
            health: 1000.,
            cost: ResourceAmount::new(500., 5000.),
            build_time: 1.,
            build_power: 0.,
            speed: 0.,
            range: 2000.,
            damage: 100.,
            role: UnitRole::Structure,
            build_options: vec![],
            combat: CombatProfile {
                radius: 20.,
                static_footprint: static_footprint::StaticFootprint::from_catalog_cells(3, 3),
                ..Default::default()
            },
        },
    );
    s.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(s.map_size, vec![])));
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 4096.,
            step_z: 4096.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "ground".into(),
            cols: 64,
            rows: 64,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 4096],
        }],
        metal_nodes: vec![],
    }));
    fixture_occupancy(&mut s);
    s
}
fn fixture_occupancy(s:&mut ActorSnapshot){
    for u in &s.units {let p=&s.profiles[&u.definition];if u.speed==0.&&matches!(u.role,UnitRole::Structure|UnitRole::Factory|UnitRole::Builder){
        if let Some(f)=p.combat.static_footprint {let r=static_footprint::body_rect(u.position,f,static_footprint::Orientation::UnionOfCardinals,0.).unwrap();s.own_static_occupancy.insert(u.id,OwnStaticOccupancy{definition:u.definition.clone(),reported_center:u.position,min:r.min,max:r.max});}
    }}
}
fn ids(s: &ActorSnapshot) -> Vec<UnitId> {
    s.units
        .iter()
        .filter(|u| u.role == UnitRole::Combat)
        .map(|u| u.id)
        .collect()
}
fn order(s: &ActorSnapshot, center: Point2) -> MissionOrder {
    let (region, stations) = formation::layout(s, &ids(s), center, 96.).unwrap();
    let mut order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(630),
        Region {
            center: Point2::new(2048., 2048.),
            radius: 2700.,
        },
    );
    order.deadline = Tick(600);
    order.rally = center;
    order.success = SuccessCondition::SettleFormation {
        region,
        stations,
        spacing: 96.,
        tolerance: 4.,
        max_speed: 1.,
    };
    order.validate(s.tick).unwrap();
    order
}
fn stations(o: &MissionOrder) -> &[FormationStation] {
    let SuccessCondition::SettleFormation { stations, .. } = &o.success else {
        panic!()
    };
    stations
}
fn place(s: &mut ActorSnapshot, o: &MissionOrder, offset: Point2) {
    for p in stations(o) {
        s.units
            .iter_mut()
            .find(|u| u.id == p.unit)
            .unwrap()
            .position = Point2::new(p.position.x + offset.x, p.position.z + offset.z);
    }
}
fn roster(s: &ActorSnapshot) -> Roster {
    let mut roster = Roster::default();
    for id in ids(s) {
        roster
            .insert(id, ControllerId(11), UnitRole::Combat)
            .unwrap();
    }
    roster
}

#[test]
fn center_reach_still_completes_but_named_body_goal_does_not() {
    let mut s = snapshot(2, 0);
    let mut o = order(&s, Point2::new(800., 838.6474));
    let SuccessCondition::SettleFormation {
        region, stations, ..
    } = &mut o.success
    else {
        panic!()
    };
    region.radius = 115.02;
    stations[0].position = Point2::new(747.5, 838.6474);
    stations[1].position = Point2::new(852.5, 838.6474);
    s.units[0].position = Point2::new(704.4243, 774.816);
    s.units[1].position = Point2::new(763.7277, 826.1478);
    let formation = formation::inspect(&o, &s, &ids(&s));
    assert!(!formation.full_bodies_inside && !formation.settled);
    assert_ne!(
        PlatoonController::default().report(&o, &s, &ids(&s)).status,
        MissionStatus::Completed
    );
    let SuccessCondition::SettleFormation { region, .. } = o.success else {
        panic!()
    };
    o.success = SuccessCondition::Reach { region };
    assert_eq!(
        PlatoonController::default().report(&o, &s, &ids(&s)).status,
        MissionStatus::Completed
    );
}
#[test]
fn actual_controller_emits_and_completes_heterogeneous_seeded_final_stations() {
    for count in [3, 7, 12, 20, 40] {
        for seed in [0, 1, 17] {
            let mut s = snapshot(count, seed);
            let o = order(&s, Point2::new(2048., 2400.));
            place(&mut s, &o, Point2::new(0., 12.));
            let (commands, report) =
                formation::commands(&o, &s, &ids(&s), &roster(&s), &BTreeMap::new(), &mut 0)
                    .unwrap();
            assert_eq!(commands.len(), count);
            assert!(
                report.held.is_empty(),
                "count={count} seed={seed}: {report:?}"
            );
            for command in commands {
                let CoreCommand::CombatIntent {
                    unit,
                    destination: Some(at),
                    target: None,
                    pursuit: false,
                } = command.command
                else {
                    panic!("{command:?}")
                };
                assert_eq!(
                    at,
                    stations(&o)
                        .iter()
                        .find(|p| p.unit == unit)
                        .unwrap()
                        .position
                );
                s.units.iter_mut().find(|u| u.id == unit).unwrap().position = at;
            }
            let report = formation::inspect(&o, &s, &ids(&s));
            assert!(report.settled, "{count}/{seed}: {report:?}");
            assert!(
                report.full_bodies_inside
                    && report.peer_spacing_clear
                    && report.physical_clear
                    && report.measured_stationary
            );
            assert_eq!(
                PlatoonController::default().report(&o, &s, &ids(&s)).status,
                MissionStatus::Completed
            );
        }
    }
}
#[test]
fn unknown_or_moving_velocity_never_means_settled() {
    let mut s = snapshot(3, 1);
    let o = order(&s, Point2::new(2048., 2400.));
    place(&mut s, &o, Point2::new(0., 0.));
    s.own_kinematics.remove(&UnitId(1));
    assert!(!formation::inspect(&o, &s, &ids(&s)).measured_stationary);
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: Some(Point2::new(2., 0.)),
        },
    );
    assert_ne!(
        PlatoonController::default().report(&o, &s, &ids(&s)).status,
        MissionStatus::Completed
    );
    s.own_kinematics
        .get_mut(&UnitId(1))
        .unwrap()
        .realized_velocity = Some(Point2::new(0., 0.));
    assert!(formation::inspect(&o, &s, &ids(&s)).settled);
}
#[test]
fn incomplete_scope_changed_source_body_and_clumps_refuse_completion() {
    let mut s = snapshot(2, 0);
    let o = order(&s, Point2::new(2048., 2400.));
    place(&mut s, &o, Point2::new(0., 0.));
    assert!(!formation::inspect(&o, &s, &[UnitId(1)]).settled);
    let before = s.clone();
    let name = s.units[0].definition.clone();
    s.profiles.get_mut(&name).unwrap().combat.radius += 1.;
    assert!(!formation::targets_clear(&s, stations(&o)));
    s = before;
    s.units[1].position = Point2::new(s.units[0].position.x + 40., s.units[0].position.z);
    let report = formation::inspect(&o, &s, &ids(&s));
    assert!(report.full_bodies_inside);
    assert!(!report.peer_spacing_clear && !report.settled);
}
#[test]
fn unknown_or_new_static_geometry_never_gets_an_unchecked_move() {
    let mut s = snapshot(3, 0);
    let o = order(&s, Point2::new(2048., 2400.));
    place(&mut s, &o, Point2::new(0., 12.));
    s.profiles
        .get_mut("support")
        .unwrap()
        .combat
        .static_footprint = None;
    let (commands, _) =
        formation::commands(&o, &s, &ids(&s), &roster(&s), &BTreeMap::new(), &mut 0).unwrap();
    assert!(
        commands
            .iter()
            .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
    s.profiles
        .get_mut("support")
        .unwrap()
        .combat
        .static_footprint = static_footprint::StaticFootprint::from_catalog_cells(3, 3);
    let at = stations(&o)[0].position;
    s.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(
        s.map_size,
        vec![PublicBlocker {
            min: Point2::new(at.x - 5., at.z - 5.),
            max: Point2::new(at.x + 5., at.z + 5.),
            blocks_movement: true,
            crushable: false,
        }],
    )));
    let (commands, _) =
        formation::commands(&o, &s, &ids(&s), &roster(&s), &BTreeMap::new(), &mut 0).unwrap();
    assert!(
        commands
            .iter()
            .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
}
fn intake(s: &ActorSnapshot) -> ach_core::team::refuge_intake::RefugeIntake {
    use ach_core::armed_refuge::*;
    let table = ArmedDefinitionTable {
        catalog_sha256: "a".repeat(64),
        definitions: BTreeMap::from([(
            "support".into(),
            vec![DefinitionWeapon {
                index: 0,
                range: 620.,
            }],
        )]),
    };
    let readiness = s
        .units
        .iter()
        .filter(|u| u.role == UnitRole::Structure && u.active && u.health > 0.)
        .map(|u| ReadinessFact {
            unit: u.id,
            definition: u.definition.clone(),
            weapon: 0,
            observed_at: s.tick,
            expires: Tick(s.tick.0 + 30),
            ready: true,
        })
        .collect::<Vec<_>>();
    ach_core::team::refuge_intake::RefugeIntake::from_owned_support_settled(
        s,
        &table,
        &ids(s),
        &readiness,
        96.,
        30,
        256,
    )
    .unwrap()
}
fn live_bot(count: usize) -> HierarchyBot {
    let config=serde_json::from_value(serde_json::json!({"mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted",
        "initial_squad_size":count.min(32),"deadline":600,"expires":630,"rally":{"x":200.,"z":200.},"arrival_radius":64.,
        "region":{"center":{"x":2048.,"z":2048.},"radius":2700.}})).unwrap();
    let mut bot = HierarchyBot::new(config).unwrap();
    bot.enable_refuge_settlement_destinations(Default::default(), true)
        .unwrap();
    bot
}
#[test]
fn real_620_range_support_has_room_for_heterogeneous_forty_without_fake_radius_growth() {
    let mut s = snapshot(40, 17);
    s.profiles.get_mut("support").unwrap().range = 620.;
    s.units.last_mut().unwrap().range = 620.;
    let mut bot = live_bot(40);
    let first = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    let order = first.decision.mission.as_ref().unwrap();
    let SuccessCondition::SettleFormation {
        region,
        stations,
        spacing,
        ..
    } = &order.success
    else {
        panic!("actual parent must ACK a feasible forty-member station goal");
    };
    assert_eq!(stations.len(), 40);
    assert_eq!(*spacing, 96.);
    assert_eq!(region.center, s.own(UnitId(1000)).unwrap().position);
    assert!(region.radius < 620.);
    assert!(formation::targets_clear(&s, stations));
    let acknowledged=bot.refuge_acknowledged_evaluation().expect("actual accepted evidence persists after transient recommendation is cleared");
    assert_eq!(acknowledged.after,order.key());
    assert_eq!(acknowledged.support,UnitId(1000));
    assert_eq!(acknowledged.evaluation.request.observed_at,Tick(0));
    assert_eq!(acknowledged.evaluation.request.withdrawing,ids(&s));
    assert!(acknowledged.readiness().iter().any(|r|r.unit==UnitId(1000)&&r.ready));
    assert_eq!(first.commands.len(), 80);
    assert!(first.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
    )));
}
#[test]
fn actual_book_needs_every_native_answer_before_even_already_occupied_station_completion() {
    let mut s = snapshot(2, 0);
    let mut bot = live_bot(2);
    let first = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    let goal = first.decision.mission.unwrap();
    assert_eq!(first.commands.len(), 4);
    place(&mut s, &goal, Point2::new(0., 0.));
    s.tick = Tick(1);
    let partial = AdapterFeedback {
        commands: first.commands[..3]
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    let pending = bot.step_with_refuge(&s, &partial, &intake(&s)).unwrap();
    assert!(
        !pending
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Completed)
    );
    assert!(pending.commands.is_empty());
    s.tick = Tick(6);
    let pending = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert!(
        !pending
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Completed),
        "ordinary report cadence cannot bypass native barrier"
    );
    s.tick = Tick(7);
    let final_answer = AdapterFeedback {
        commands: vec![CommandResult {
            proposal: first.commands[3].id,
            accepted: true,
            reason: None,
        }],
        ..Default::default()
    };
    let completed = bot
        .step_with_refuge(&s, &final_answer, &intake(&s))
        .unwrap();
    assert!(
        completed
            .decision
            .events
            .iter()
            .any(|e| e.event == "armed_refuge_reset_ready")
    );
    assert!(
        completed
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Completed
                && c.reason == TerminalReason::ObjectiveMet)
    );
    assert_eq!(completed.commands.len(), 4);
    assert!(completed.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
    )));
}
#[test]
fn actual_runtime_does_not_cut_off_deployment_while_measured_velocity_is_nonzero() {
    let mut s = snapshot(3, 1);
    let mut bot = live_bot(3);
    let first = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    let goal = first.decision.mission.unwrap();
    place(&mut s, &goal, Point2::new(0., 0.));
    s.tick = Tick(1);
    for motion in s.own_kinematics.values_mut() {
        motion.realized_velocity = Some(Point2::new(10., 0.));
    }
    let answers = AdapterFeedback {
        commands: first
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    let moving = bot.step_with_refuge(&s, &answers, &intake(&s)).unwrap();
    assert!(
        moving
            .decision
            .events
            .iter()
            .any(|e| e.event == "armed_refuge_reset_ready")
    );
    assert!(
        !moving
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Completed)
    );
    assert!(
        !moving
            .decision
            .events
            .iter()
            .any(|e| e.event == "armed_refuge_cleanup_requested")
    );
    s.tick = Tick(3);
    let moving = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert_eq!(moving.commands.len(), 3);
    assert!(moving.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            target: None,
            pursuit: false,
            ..
        }
    )));
    s.tick = Tick(4);
    for motion in s.own_kinematics.values_mut() {
        motion.realized_velocity = Some(Point2::new(0., 0.));
    }
    let settled = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert!(
        settled
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Completed)
    );
    assert_eq!(settled.commands.len(), 6);
    assert!(settled.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
    )));
}
#[test]
fn unavailable_support_reselects_a_fresh_bounded_alternative_before_any_motion() {
    let mut s = snapshot(3, 1);
    let mut backup = s.units.last().unwrap().clone();
    backup.id = UnitId(1001);
    backup.position = Point2::new(3200., 1800.);
    s.units.push(backup);
    fixture_occupancy(&mut s);
    let mut bot = live_bot(3);
    let first = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert!(
        first
            .decision
            .events
            .iter()
            .any(|e| e.event == "armed_refuge_destination_acknowledged"
                && e.detail.contains("support=1000;"))
    );
    s.tick = Tick(1);
    let answers = AdapterFeedback {
        commands: first
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    bot.step_with_refuge(&s, &answers, &intake(&s)).unwrap();
    s.tick = Tick(2);
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(1000))
        .unwrap()
        .active = false;
    let changed = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert_eq!(changed.decision.mission.as_ref().unwrap().revision, 3);
    assert!(
        changed
            .decision
            .events
            .iter()
            .any(|e| e.event == "armed_refuge_destination_acknowledged"
                && e.detail.contains("support=1001;"))
    );
    assert_eq!(changed.commands.len(), 6);
    assert!(changed.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
    )));
    assert!(
        !changed
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Failed)
    );
}
#[test]
fn changed_named_source_body_cannot_be_silently_repriced_or_rebound_as_a_new_goal() {
    let mut s = snapshot(3, 1);
    let mut bot = live_bot(3);
    let first = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    s.tick = Tick(1);
    let answers = AdapterFeedback {
        commands: first
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    bot.step_with_refuge(&s, &answers, &intake(&s)).unwrap();
    s.tick = Tick(2);
    let name = s.units[0].definition.clone();
    s.profiles.get_mut(&name).unwrap().combat.radius += 1.;
    let changed = bot
        .step_with_refuge(&s, &AdapterFeedback::default(), &intake(&s))
        .unwrap();
    assert_eq!(changed.decision.mission.as_ref().unwrap().revision, 2);
    assert!(
        changed
            .decision
            .closures
            .iter()
            .any(|c| c.status == MissionStatus::Failed
                && c.reason == TerminalReason::EvidenceUnavailable)
    );
    assert!(changed.commands.iter().all(|p| matches!(
        p.command,
        CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
    )));
}
#[test]
fn stationary_builder_rectangle_is_never_replaced_by_a_small_circle() {
    let mut s = snapshot(3, 0);
    let o = order(&s, Point2::new(2048., 2400.));
    place(&mut s, &o, Point2::new(0., 12.));
    let target = stations(&o)[0].position;
    let mut unit = s.units.last().unwrap().clone();
    unit.id = UnitId(2000);
    unit.definition = "nano".into();
    unit.role = UnitRole::Builder;
    unit.position = Point2::new(target.x + 40., target.z);
    let mut profile = s.profiles["support"].clone();
    profile.name = "nano".into();
    profile.role = UnitRole::Builder;
    profile.combat.radius = 8.;
    profile.combat.static_footprint = static_footprint::StaticFootprint::from_catalog_cells(6, 6);
    s.units.push(unit);
    s.profiles.insert("nano".into(), profile);
    fixture_occupancy(&mut s);
    assert!(
        !formation::targets_clear(&s, stations(&o)),
        "circle8 would falselyclear center40 away from footprint48"
    );
    s.profiles.get_mut("nano").unwrap().combat.static_footprint = None;
    assert!(
        !formation::targets_clear(&s, stations(&o)),
        "unknown stationary builder footprint remains unknown"
    );
}
#[test]
fn unrelated_owned_combat_is_a_body_but_not_an_extra_named_goal_member() {
    let mut s = snapshot(3, 0);
    let o = order(&s, Point2::new(2048., 2400.));
    place(&mut s, &o, Point2::new(0., 0.));
    let named = ids(&s);
    let mut extra = s.units[0].clone();
    extra.id = UnitId(99);
    extra.position = Point2::new(200., 200.);
    s.units.push(extra);
    s.own_movement_classes.insert(UnitId(99), "ground".into());
    assert!(formation::inspect(&o, &s, &named).settled);
    assert!(
        !formation::inspect(&o, &s, &ids(&s)).settled,
        "actual controlled scope must match explicit named goal"
    );
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(99))
        .unwrap()
        .position = stations(&o)[0].position;
    assert!(
        !formation::inspect(&o, &s, &named).settled,
        "unrelated owned body still obstructs the named formation"
    );
}

#[test]
fn captured_coarse_corner_never_reintroduces_visited_cell_center() {
    let fixture:serde_json::Value=serde_json::from_str(include_str!("fixtures/refuge-coarse-corner.json")).unwrap();
    let s:ActorSnapshot=serde_json::from_value(fixture["snapshot"].clone()).unwrap();
    let o:MissionOrder=serde_json::from_value(fixture["order"].clone()).unwrap();
    let guards=formation::movement_guards(&s,stations(&o));
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&guards,&mut 0).unwrap();
    assert!(report.held.is_empty());
    let q=commands.iter().find(|p|p.command.unit()==UnitId(4294967298)).unwrap();
    assert!(!matches!(q.command,CoreCommand::CombatIntent {destination:Some(at),..} if at==Point2::new(2304.,384.)),"visited near-start cell center must not reverse an already admitted outbound corner");
}

fn captured_corner() -> (ActorSnapshot,MissionOrder) {
    let fixture:serde_json::Value=serde_json::from_str(include_str!("fixtures/refuge-coarse-corner.json")).unwrap();
    (serde_json::from_value(fixture["snapshot"].clone()).unwrap(),serde_json::from_value(fixture["order"].clone()).unwrap())
}
#[test]
fn furthest_waypoint_checks_actual_body_chord_not_only_flat_map() {
    use static_footprint::{self as shape,CircleBody,Orientation};
    let (s,o)=captured_corner();let id=UnitId(4294967298);let from=s.own(id).unwrap().position;
    let radius=s.profiles[&s.own(id).unwrap().definition].combat.radius;
    let target=stations(&o).iter().find(|p|p.unit==id).unwrap().position;
    let mut rectangles=vec![];let mut circles=vec![];
    for u in s.units.iter().filter(|u|u.id!=id) {
        let p=&s.profiles[&u.definition];
        if let Some(f)=p.combat.static_footprint {rectangles.push(shape::body_rect(u.position,f,Orientation::UnionOfCardinals,0.).unwrap());}
        else {circles.push(CircleBody {center:u.position,radius:p.combat.radius});}
    }
    let clear=|to|shape::evaluate_path(&[from,to],radius,&rectangles,&circles,None,0,0).admission_clear()==Some(true);
    let layer=s.known_terrain.as_ref().unwrap().passability.iter().find(|p|p.movement_class=="tank2").unwrap();
    assert!(layer.passable.iter().all(|p|*p),"the captured map is wholly passable for this source movement class");
    assert!(!clear(target),"captured flat-map direct shortcut intersects a retained body");
    let (commands,_)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    let CoreCommand::CombatIntent {destination:Some(to),..}=commands.iter().find(|p|p.command.unit()==id).unwrap().command else {panic!()};
    assert_ne!(to,target);assert!(clear(to),"every local emitted chord retains actual body clearance");
    assert!(from.distance(to)<from.distance(Point2::new(2304.,1152.)),
        "bounded local body detour should avoid the former remote coarse corner");
}
#[test]
fn furthest_waypoint_cannot_bypass_fixed_guard_or_unknown_geometry() {
    let (mut s,o)=captured_corner();let id=UnitId(4294967298);
    let mut guards=BTreeMap::new();guards.insert(id,terrain_route_guards::RouteMovementGuard {fixed:true,..Default::default()});
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&guards,&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().any(|p|p.command==CoreCommand::CancelOrders {unit:id}));
    s.profiles.get_mut("armhlt").unwrap().combat.static_footprint=None;
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().all(|p|matches!(p.command,CoreCommand::CancelOrders {..})));
}


fn captured_rectangle_start() -> (ActorSnapshot,MissionOrder) {
    let fixture:serde_json::Value=serde_json::from_str(include_str!("fixtures/refuge-rectangle-proxy-start.json")).unwrap();
    (serde_json::from_value(fixture["snapshot"].clone()).unwrap(),serde_json::from_value(fixture["order"].clone()).unwrap())
}
#[test]
fn reported_rectangle_clear_but_actual_snapped_occupied_start_is_strictly_held() {
    use static_footprint::{self as shape,Orientation};
    let (s,o)=captured_rectangle_start();let id=UnitId(4294967301);let from=s.own(id).unwrap().position;
    let radius=s.profiles[&s.own(id).unwrap().definition].combat.radius;
    let tower=s.own(UnitId(4294967310)).unwrap();let profile=&s.profiles[&tower.definition];
    let rect=shape::body_rect(tower.position,profile.combat.static_footprint.unwrap(),Orientation::UnionOfCardinals,0.).unwrap();
    assert_eq!(shape::evaluate_path(&[from,from],radius,&[rect],&[],None,0,0).admission_clear(),Some(true));
    assert!(from.distance(tower.position)<radius+rect.min.distance(tower.position),"captured legal start is inside the overly broad enclosing circle");
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id),"actual snapped occupancy overlap needs explicit bounded recovery, never ordinary routing");
    assert!(commands.iter().any(|p|p.command==CoreCommand::CancelOrders {unit:id}));
    let actual=s.own_static_occupancy[&tower.id].rectangle();
    assert_eq!(shape::evaluate_path(&[from,from],radius,&[actual],&[],None,0,0).admission_clear(),Some(false));
}
#[test]
fn rectangle_start_fix_still_refuses_real_overlap_and_unknown_body() {
    let (mut s,o)=captured_rectangle_start();let id=UnitId(4294967301);
    s.units.iter_mut().find(|u|u.id==id).unwrap().position=Point2::new(1420.,816.);
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().any(|p|p.command==CoreCommand::CancelOrders {unit:id}));
    let (mut s,o)=captured_rectangle_start();s.profiles.get_mut("armhlt").unwrap().combat.static_footprint=None;
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().all(|p|matches!(p.command,CoreCommand::CancelOrders {..})));
}

#[test]
fn rectangle_clear_nominal_native_circle_overlap_is_still_blocked() {
    use static_footprint::{self as shape,Orientation};
    let (mut s,o)=captured_rectangle_start();let id=UnitId(4294967301);let at=Point2::new(1432.,816.);
    s.units.iter_mut().find(|u|u.id==id).unwrap().position=at;
    let tower=s.own(UnitId(4294967310)).unwrap();let p=&s.profiles[&tower.definition];
    let rect=shape::body_rect(tower.position,p.combat.static_footprint.unwrap(),Orientation::UnionOfCardinals,0.).unwrap();
    assert_eq!(shape::evaluate_path(&[at,at],15.5,&[rect],&[],None,0,0).admission_clear(),Some(true));
    assert!(at.distance(tower.position)<15.5+p.combat.radius,"native nominal circle really blocks this rectangle-clear pose");
    assert!(!formation::inspect(&o,&s,&ids(&s)).physical_clear);
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().any(|p|p.command==CoreCommand::CancelOrders {unit:id}));
}

#[test]
fn nominal_native_circle_clear_does_not_bypass_exact_rectangle_corner() {
    use static_footprint::{self as shape,Orientation};
    let (mut s,o)=captured_rectangle_start();let id=UnitId(4294967301);let at=Point2::new(1425.,841.);
    s.units.iter_mut().find(|u|u.id==id).unwrap().position=at;
    let tower=s.own(UnitId(4294967310)).unwrap();let p=&s.profiles[&tower.definition];
    assert!(at.distance(tower.position)>15.5+p.combat.radius);
    let rect=shape::body_rect(tower.position,p.combat.static_footprint.unwrap(),Orientation::UnionOfCardinals,0.).unwrap();
    assert_eq!(shape::evaluate_path(&[at,at],15.5,&[rect],&[],None,0,0).admission_clear(),Some(false));
    assert!(!formation::inspect(&o,&s,&ids(&s)).physical_clear);
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().any(|p|p.command==CoreCommand::CancelOrders {unit:id}));
}

#[test]
fn nominal_circle_union_preserves_unknown_mobile_radius_refusal() {
    let (mut s,o)=captured_rectangle_start();let id=UnitId(4294967301);
    let mut body=s.own(id).unwrap().clone();body.id=UnitId(999999);body.definition="unknown-mobile-body".into();body.role=UnitRole::Builder;body.speed=10.;body.position=Point2::new(1200.,1000.);
    let mut p=s.profiles["armflash"].clone();p.name=body.definition.clone();p.role=body.role;p.speed=body.speed;p.combat.radius=0.;
    s.profiles.insert(p.name.clone(),p);s.units.push(body);
    let (commands,report)=formation::commands(&o,&s,&ids(&s),&roster(&s),&BTreeMap::new(),&mut 0).unwrap();
    assert!(report.held.contains(&id));assert!(commands.iter().all(|p|matches!(p.command,CoreCommand::CancelOrders {..})));
}

#[test]
fn acknowledged_escape_is_stopped_on_unknown_drive_between_policy_ticks() {
    let mut s=snapshot(3,0);
    s.own_route_grid=Some(OwnRouteGrid{cell_size:16.,cols:256,rows:256});
    for p in s.profiles.values_mut().filter(|p|p.role==UnitRole::Combat){
        p.combat.ground_movement=true;p.combat.acceleration=60.;p.combat.braking=120.;
        p.combat.turn_rate_degrees=180.;p.combat.turn_in_place=true;p.combat.turn_in_place_angle_limit=90.;
    }
    for id in ids(&s){s.own_ground_motion.insert(id,OwnGroundMotion{route_destination:None,
        drive_speed:Some(DriveSpeedInterval{lower:0.,upper:0.}),braking_only:true});}
    // Explicit actor-owned native anchor differs from its nominal circle.
    let anchor=s.own_static_occupancy.get_mut(&UnitId(1000)).unwrap();
    anchor.min.x+=16.;anchor.max.x+=16.;
    for id in ids(&s){let definition=s.own(id).unwrap().definition.clone();s.own_ground_updates.insert(id,OwnGroundUpdate{observed_at:s.tick,combat_time:0.,definition,alive:true,active:true,enabled:true,powered:true,building:false,stunned:false});}
    let mut bot=live_bot(3);
    let first=bot.step_with_refuge(&s,&Default::default(),&intake(&s)).unwrap();
    assert!(matches!(first.decision.mission.as_ref().unwrap().success,SuccessCondition::SettleFormation{..}));
    s.tick=Tick(1);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=1./30.;}
    let feedback=AdapterFeedback{commands:first.commands.iter().map(|p|CommandResult{proposal:p.id,accepted:true,reason:None}).collect(),..Default::default()};
    bot.step_with_refuge(&s,&feedback,&intake(&s)).unwrap();
    // Synthetic current body disk overlaps ONLY the actual owned occupied rectangle.
    // No native World, motor fact or qualifying result is claimed by this test.
    s.units.iter_mut().find(|u|u.id==UnitId(1)).unwrap().position=Point2::new(2644.,1800.);
    s.tick=Tick(2);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=1./30.;}bot.step_with_refuge(&s,&Default::default(),&intake(&s)).unwrap();
    s.tick=Tick(3);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=1./30.;}
    let start=bot.step_with_refuge(&s,&Default::default(),&intake(&s)).unwrap();
    let initial=start.commands.iter().find(|p|p.command==CoreCommand::CancelOrders{unit:UnitId(1)}).expect("the detected overlap must first issue its real initial Cancel");
    assert!(!start.commands.iter().any(|p|p.command.unit()==UnitId(1)&&matches!(p.command,CoreCommand::CombatIntent{destination:Some(_),..})),"no recovery Move before initial Cancel ACK and source-certified stop");
    let reports=serde_json::to_value(bot.refuge_escape_reports()).unwrap();let report=reports.as_array().unwrap().iter().find(|r|r["unit"]==1).unwrap();
    assert_eq!(report["initial_cancel"]["issued"],3);assert_eq!(report["initial_cancel"]["ack"],false);assert_eq!(report["pulses"],0);assert!(report["started"].is_null()&&report["sealed_cell"].is_null()&&report["certified_next_drive"].is_null());
    s.tick=Tick(4);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=1./30.;}
    // The explicit source zero fact already existed; an ACK never supplies it.
    assert_eq!(s.own_ground_motion[&UnitId(1)].drive_speed,Some(DriveSpeedInterval{lower:0.,upper:0.}));
    let start=bot.step_with_refuge(&s,&AdapterFeedback{commands:vec![CommandResult{proposal:initial.id,accepted:true,reason:None}],..Default::default()},&intake(&s)).unwrap();
    let movement=start.commands.iter().find(|p|p.command.unit()==UnitId(1)&&matches!(p.command,CoreCommand::CombatIntent{destination:Some(_),..})).expect("actual initial Cancel ACK plus source-known stop must precede qualified Move");
    let reports=serde_json::to_value(bot.refuge_escape_reports()).unwrap();let report=reports.as_array().unwrap().iter().find(|r|r["unit"]==1).unwrap();assert_eq!(report["initial_cancel"]["ack"],true);assert_eq!(report["pulses"],1);assert_eq!(report["started"],4);
    let CoreCommand::CombatIntent{destination,..}=movement.command else{unreachable!()};
    s.tick=Tick(5);for f in s.own_ground_updates.values_mut(){f.observed_at=s.tick;f.combat_time+=1./30.;}let facts=s.own_ground_motion.get_mut(&UnitId(1)).unwrap();facts.route_destination=destination;facts.drive_speed=None;
    let step=bot.step_with_refuge(&s,&AdapterFeedback{commands:vec![CommandResult{proposal:movement.id,accepted:true,reason:None}],..Default::default()},&intake(&s)).unwrap();
    assert!(!s.tick.0.is_multiple_of(Cadences::default().execution));
    assert!(step.commands.iter().any(|p|matches!(p.command,CoreCommand::CancelOrders{unit:UnitId(1)})),"unknown drive requires a REAL off-policy-cadence Cancel: {:?}",step.commands);
    assert!(step.decision.events.iter().any(|e|e.event=="armed_refuge_recovery_tick"));
    assert!(!step.commands.iter().any(|p|p.command.unit()==UnitId(1)&&matches!(p.command,CoreCommand::CombatIntent{destination:Some(_),..})));
}
