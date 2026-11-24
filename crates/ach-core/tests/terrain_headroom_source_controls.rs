//! Actual Core replay controls, without World, terminal rewards, or native claims.
//! The checked-in source-unit projection is portable; no historical run path is read.
use ach_core::{terrain::*, terrain_navigation::*, *};
use std::{collections::BTreeSet, sync::Arc};

const UNIT: &str = include_str!("fixtures/terrain-source-control-armpw-v1.json");

fn setup(unknown_terrain: bool, split: usize) -> (ActorSnapshot, MissionOrder, Roster, CommandProposal) {
    let fixture: serde_json::Value = serde_json::from_str(UNIT).unwrap();
    let d = &fixture["unit"];
    let number = |key: &str| d[key].as_f64().unwrap() as f32;
    let simulation = &d["simulation"];
    let speed = simulation["max_speed"].as_f64().unwrap() as f32;
    let radius = simulation["radius"].as_f64().unwrap() as f32;
    let weapons = simulation["weapons"].as_array().unwrap();
    let range = weapons.iter().map(|w| w["range"].as_f64().unwrap() as f32).fold(0., f32::max);
    let size = Point2::new(1024., 768.);
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), size);
    if !unknown_terrain {
        snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
            schema_version: 1, map_size: size,
            heights: ElevationGrid { cols: 2, rows: 2, origin_x: 0., origin_z: 0., step_x: 1024., step_z: 768., values: vec![0.;4] },
            passability: vec![MovementLayer { movement_class: d["movement_class"].as_str().unwrap().into(),
                cols: 16, rows: 12, cell_size_x: 64., cell_size_z: 64., passable: vec![true;192] }],
            metal_nodes: vec![],
        }));
    }
    snapshot.units.push(OwnUnit { id: UnitId(1), definition: "armpw".into(), position: Point2::new(160.,384.),
        health: number("health"), max_health: number("health"), active: true, role: UnitRole::Combat, range, speed });
    // A source-backed projection for a pure navigation control. Combat is never
    // simulated here; all omitted source combat facts stay their DTO unknown/default.
    snapshot.profiles.insert("armpw".into(), UnitProfile { name: "armpw".into(), health: number("health"),
        cost: ResourceAmount::new(d["metal_cost"].as_f64().unwrap(),d["energy_cost"].as_f64().unwrap()),
        build_time: d["build_time"].as_f64().unwrap(), build_power: 0., speed, range,
        damage: weapons.iter().map(|w|w["damage"].as_f64().unwrap() as f32).sum(),
        role: UnitRole::Combat, build_options: vec![], combat: CombatProfile { radius, ground_movement:true, ..Default::default() } });
    snapshot.own_movement_classes.insert(UnitId(1), d["movement_class"].as_str().unwrap().into());
    if !unknown_terrain {
        snapshot.contacts.push(Contact { id: UnitId(99), position: Point2::new(512.,384.), identity:None,
            health_fraction:None,visibility:Visibility::Radar,age_seconds:0.,position_error:32. });
    }
    let mut order = MissionOrder::new(MissionId(10 + split as u64),1,MissionKind::Raid,Tick(0),Tick(3000),
        Region {center:Point2::new(512.,384.),radius:800.});
    order.deadline=Tick(2900);
    order.target=Some(UnitId(99)); order.success=SuccessCondition::Destroy {target:UnitId(99)};
    let mut roster=Roster::default(); roster.insert(UnitId(1),ControllerId(10),UnitRole::Combat).unwrap();
    let command=CommandProposal {id:ProposalId(7),owner:ControllerId(10),epoch:1,mission:Some(order.key()),valid_until:Tick(2999),
        command:CoreCommand::CombatIntent {unit:UnitId(1),destination:Some(Point2::new(864.,384.)),target:None,pursuit:false}};
    assert!(snapshot.validate().is_ok());
    (snapshot,order,roster,command)
}

#[test]
fn source_controls_emit_actual_six_arm_replays_without_scores_or_world() {
    let arms=[("pinned_shortest",TerrainRoutePin::Shortest), ("pinned_safer",TerrainRoutePin::Safer),
        ("gated_safer",TerrainRoutePin::Off), ("off",TerrainRoutePin::Off),
        ("shortest_twin",TerrainRoutePin::Shortest), ("safer_twin",TerrainRoutePin::Safer)];
    let mut records=vec![];
    for (split_index,split) in ["train","development","held_out"].iter().enumerate() {
        for unknown_terrain in [true,false] {
            let kind=if unknown_terrain {"unknown_terrain"} else {"unknown_threat"};
            let mut arm_records=vec![];
            for (arm,pin) in arms {
                let (mut snapshot,order,roster,command)=setup(unknown_terrain,split_index);
                let mut navigator=TerrainNavigator::default();
                navigator.configure_route_capture(pin,arm!="off");
                let mode=if arm=="off" {TerrainNavigation::Off} else {TerrainNavigation::Safer};
                let mut updates=vec![];
                for tick in [10,100,190] {
                    snapshot.tick=Tick(tick);
                    let (commands,report)=navigator.process(mode,None,&order,&snapshot,&roster,vec![command.clone()],&BTreeSet::new());
                    assert_eq!(roster.records().len(),1);
                    assert_eq!(commands.len(),1);
                    if arm=="off" || unknown_terrain {
                        assert_eq!(commands,vec![command.clone()]);
                        assert!(report.entries.is_empty()); assert!(report.selections.is_empty()); assert_eq!(report.searches,0);
                        assert_eq!(report.unavailable.as_deref(),if arm=="off" {None} else {Some("terrain_unknown")});
                    } else {
                        assert_eq!(report.known_threats,0); assert_eq!(report.unknown_threats,1);
                        let row=&report.selections[0];
                        assert_eq!(row.inputs.len(),31); assert_eq!(row.inputs[15],0.); assert_eq!(row.inputs[25],0.);
                        assert!(!row.candidates_distinct); assert_eq!(row.polyline_hashes[0],row.polyline_hashes[1]);
                        assert_eq!(row.pin_status,"unpinned"); assert_eq!(row.mask,[true,true]);
                    }
                    updates.push(serde_json::json!({"tick":tick,"actual_commands":commands,"actual_report":report}));
                }
                let value=serde_json::json!({"schema":"ach-route-source-control-replay-v1","evidence_kind":"source_replay",
                    "split":split,"control_kind":kind,"arm":arm,"native_calls":0,"world_steps":0,
                    "controlled_roster":roster.records(),"snapshot_units":snapshot.units,"snapshot_contacts":snapshot.contacts,
                    "mission":order,"updates":updates,"terminal_reward":"not_applicable_source_replay",
                    "execution_claim":"pure_source_only_no_native_acceptance_or_motion"});
                // The replay wire intentionally has no raw_score/terminal_state_hash/native outcome fields.
                assert!(value.get("raw_score").is_none());
                arm_records.push(value.clone()); records.push(value);
            }
            for (a,b) in [(0,4),(1,5)] {
                assert_eq!(arm_records[a]["updates"],arm_records[b]["updates"]);
                assert_eq!(arm_records[a]["controlled_roster"],arm_records[b]["controlled_roster"]);
            }
        }
    }
    assert_eq!(records.len(),36);
    for record in records { println!("ACH1257_SOURCE_REPLAY {}",serde_json::to_string(&record).unwrap()); }
}

#[test]
fn passive_capture_preserves_commands_searches_and_original_report_and_does_not_search_on_cache_hits() {
    let (mut snapshot,order,roster,command)=setup(false,0);
    let mut old=TerrainNavigator::default();
    let mut captured=TerrainNavigator::default();
    old.configure_route_capture(TerrainRoutePin::Safer,true);
    captured.configure_route_capture(TerrainRoutePin::Safer,true);
    captured.configure_headroom_capture(true);
    for tick in [10,25,100] {
        snapshot.tick=Tick(tick);
        let (a,ra)=old.process(TerrainNavigation::Safer,None,&order,&snapshot,&roster,vec![command.clone()],&BTreeSet::new());
        let (b,rb)=captured.process(TerrainNavigation::Safer,None,&order,&snapshot,&roster,vec![command.clone()],&BTreeSet::new());
        assert_eq!(a,b);
        let mut normal=serde_json::to_value(&rb).unwrap(); normal.as_object_mut().unwrap().remove("producer_evidence");
        assert_eq!(serde_json::to_value(&ra).unwrap(),normal);
        let evidence=rb.producer_evidence.as_ref().unwrap();
        assert!(!evidence.overflow); assert_eq!(evidence.roster.len(),1); assert_eq!(evidence.input_commands,vec![command.clone()]);
        let update=&evidence.updates[0];
        assert_eq!(update.searches_before,0); assert_eq!(update.searches_after,0);
        for candidate in &update.candidates {
            if tick==25 {
                assert!(update.reused);
                assert!(matches!(candidate,ach_core::terrain_route_diagnostics::CandidateGeometry::NotProduced {..}));
            } else {
                assert!(!update.reused);
                assert!(matches!(candidate,ach_core::terrain_route_diagnostics::CandidateGeometry::Produced {points} if points.len()==2));
            }
        }
    }
}

#[test]
fn passive_capture_input_caps_refuse_before_collecting_and_bounded_roster_never_truncates() {
    let (mut snapshot,_,mut roster,command)=setup(false,0);
    roster.insert(UnitId(2),ControllerId(10),UnitRole::Combat).unwrap();
    assert!(roster.records_bounded(1).is_none());
    assert_eq!(roster.records_bounded(2).unwrap().len(),2);
    let template=snapshot.units[0].clone();
    for id in 2..=17 {let mut unit=template.clone();unit.id=UnitId(id);snapshot.units.push(unit);}
    let evidence=ach_core::terrain_route_diagnostics::RouteProducerEvidence::begin(&snapshot,&roster,&[command]);
    assert!(evidence.overflow);
    assert!(evidence.roster.is_empty() && evidence.own_units.is_empty() && evidence.input_commands.is_empty());
}

#[test]
fn capture_keeps_exact_passed_fixed_guard_mission_and_pause_facts_without_replacing_the_guard() {
    use std::collections::BTreeMap;
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (snapshot,order,roster,command)=setup(false,0);
    let guard=RouteMovementGuard {fixed:true,minimum_ranges:vec![(Point2::new(512.,384.),180.)],
        movement_limit:Some((Point2::new(160.,384.),20.)),..Default::default()};
    let guards=BTreeMap::from([(UnitId(1),guard.clone())]);
    let paused=BTreeSet::from([UnitId(1)]);
    let mut nav=TerrainNavigator::default();nav.configure_headroom_capture(true);
    let (actual,report)=nav.process_with_guards(TerrainNavigation::Safer,None,&order,&snapshot,&roster,
        vec![command.clone()],&paused,&guards);
    let (old,old_report)=TerrainNavigator::default().process_with_guards(TerrainNavigation::Safer,None,&order,&snapshot,&roster,
        vec![command],&paused,&guards);
    assert_eq!(actual,old);assert_eq!(report.searches,old_report.searches);
    let evidence=report.producer_evidence.unwrap();
    assert!(!evidence.overflow);assert_eq!(evidence.paused_units,vec![1]);
    assert_eq!(serde_json::to_value(evidence.mission.unwrap()).unwrap(),serde_json::to_value(order).unwrap());
    assert_eq!(evidence.passed_guards,vec![(1,serde_json::to_value(guard).unwrap())]);
}

#[test]
fn source_study_refuses_multiple_route_proposals_and_guard_overflow_before_copying_context() {
    use std::collections::BTreeMap;
    use ach_core::terrain_route_guards::RouteMovementGuard;
    let (snapshot,order,roster,command)=setup(false,0);
    let duplicate=ach_core::terrain_route_diagnostics::RouteProducerEvidence::begin(&snapshot,&roster,&[command.clone(),command.clone()]);
    assert!(duplicate.overflow && duplicate.input_commands.is_empty());
    let guard=RouteMovementGuard {minimum_ranges:vec![(Point2::new(512.,384.),180.);65],..Default::default()};
    let mut evidence=ach_core::terrain_route_diagnostics::RouteProducerEvidence::begin(&snapshot,&roster,&[command]);
    evidence.observe_context(&order,&BTreeSet::new(),&BTreeMap::from([(UnitId(1),guard)]));
    assert!(evidence.overflow && evidence.passed_guards.is_empty() && evidence.mission.is_none());
}
