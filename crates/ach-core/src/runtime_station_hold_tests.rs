//! Real retained Core inputs; no World. Synthetic continuations are named explicitly.
use super::*;
use crate::team::{TeamConfig, TeamRuntime, TeamStep};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all="snake_case")]
enum InputRecord {
    Header { config: TeamConfig },
    Input { final_observation: bool, reuse_terrain: bool, reuse_blockers: bool,
        snapshot: ActorSnapshot, feedback: AdapterFeedback },
    Output { step: TeamStep },
    Complete,
}

fn embedded_prefix(arm:&str)->&'static str {
    match arm {
        "f-station"=>include_str!("../tests/fixtures/station-hold-f-prefix.json"),
        "p-station"=>include_str!("../tests/fixtures/station-hold-p-prefix.json"),
        _=>panic!("unknown retained source fixture"),
    }
}

fn actual_arrival(arm: &str) -> (TeamRuntime, ActorSnapshot, AdapterFeedback, TeamStep) {
    let input:Vec<InputRecord>=serde_json::from_str(embedded_prefix(arm)).unwrap();
    let mut team=None;let mut terrain=None;let mut blockers=None;let mut pending=None;
    for record in input {
        match record {
            InputRecord::Header{config}=>team=Some(TeamRuntime::new(config).unwrap()),
            InputRecord::Input{final_observation,reuse_terrain,reuse_blockers,mut snapshot,feedback}=>{
                if reuse_terrain {snapshot.known_terrain.clone_from(&terrain);}
                if reuse_blockers {snapshot.known_static_blockers.clone_from(&blockers);}
                terrain.clone_from(&snapshot.known_terrain);blockers.clone_from(&snapshot.known_static_blockers);
                assert!(!final_observation,"arrival must be an actual decision input");
                let step=team.as_mut().unwrap().step(&snapshot,&feedback).unwrap();
                if snapshot.tick==Tick(60) {return(team.unwrap(),snapshot,feedback,step);}
                pending=Some(step);
            }
            InputRecord::Output{step}=>{
                assert_eq!(serde_json::to_vec(&pending.take().unwrap()).unwrap(),serde_json::to_vec(&step).unwrap(),"all outputs before actual arrival must retain exact V20 bytes");
            }
            InputRecord::Complete=>break,
        }
    }
    panic!("missing actual tick60 input")
}

fn row(step:&TeamStep)->serde_json::Value {
    let child=step.decision.platoons.iter().find(|p|p.platoon==PlatoonId(1)).unwrap();
    let event=child.decision.events.iter().find(|e|e.event=="coherent_terrain_execution").unwrap();
    serde_json::from_str(&event.detail).unwrap()
}
#[expect(clippy::excessive_precision, reason = "Preserve exact captured native coordinates in this regression fixture.")]
fn assert_arrival(arm:&str){
    let (_,s,_,step)=actual_arrival(arm);
    assert_eq!(s.own(UnitId(4294967296)).unwrap().position,Point2::new(639.6654052734375,576.));
    let value=row(&step);
    assert_eq!(value["selected"],"station","a source-proved arrived Station must not become Default walkoff");
    assert!(value["mask"][3].as_bool().unwrap());
    assert_eq!(value["prepared_commands"][0]["command"]["kind"],"cancel_orders");
    assert_eq!(value["requested_station_holds"][0]["unit"],"4294967296");
}
#[test]fn actual_f_station_arrival_remains_station(){assert_arrival("f-station");}
#[test]fn actual_p_station_arrival_remains_station(){assert_arrival("p-station");}

struct HoldFixture {
    s:ActorSnapshot,binding:GroupBinding,roster:Roster,commands:Vec<CommandProposal>,report:PositioningReport,
}
fn hold_fixture()->HoldFixture {
    let (_,s,_,step)=actual_arrival("f-station");
    let mut value=row(&step);
    // Event detail deliberately renders integer identities as strings for JS.
    // Decode that source wire before constructing typed test-only fixture data.
    fn numeric_ids(value:&mut serde_json::Value){
        match value {
            serde_json::Value::String(s)=>if let Ok(n)=s.parse::<u64>(){*value=n.into();},
            serde_json::Value::Array(a)=>for v in a {numeric_ids(v);},
            serde_json::Value::Object(m)=>for v in m.values_mut(){numeric_ids(v);},
            _=>{},
        }
    }
    numeric_ids(&mut value);
    let child=step.decision.platoons.iter().find(|p|p.platoon==PlatoonId(1)).unwrap();
    let order=child.decision.mission.clone().unwrap();
    let commands:Vec<CommandProposal>=serde_json::from_value(value["prepared_commands"].clone()).unwrap();
    let members=value["bindings"].as_array().unwrap().iter().map(|m|MemberBinding {
        unit:serde_json::from_value(m["unit"].clone()).unwrap(),
        token:Some(serde_json::from_value(m["token"].clone()).unwrap()),
        class:Some(m["class"].as_str().unwrap().into()),
        position:Some(serde_json::from_value(m["position"].clone()).unwrap()),
        definition:Some(m["definition"].as_str().unwrap().into()),held:false,fixed:false,
        original_request:Some(serde_json::from_value(m["original_request"].clone()).unwrap()),
    }).collect::<Vec<_>>();
    let mut roster=Roster::default();
    for m in &members {roster.insert(m.unit,m.token.unwrap().0,UnitRole::Combat).unwrap();}
    let binding=GroupBinding {tick:s.tick,side:s.side,map_size:s.map_size,original_order:order.clone(),
        actor_frame:bounded_frame(&s).unwrap(),configuration:vec![],membership_layout:BTreeMap::new(),members};
    let mut positioning:serde_json::Value=serde_json::from_str(&child.decision.events.iter().find(|e|e.event=="combat_positioning").unwrap().detail).unwrap();
    numeric_ids(&mut positioning);
    let stations:Vec<(UnitId,Point2)>=serde_json::from_value(positioning["stations"].clone()).unwrap();
    let rail=UnitId(4294967296);let point=stations.iter().find(|(u,_)|*u==rail).unwrap().1;
    let report=PositioningReport {phase:"surround",focus:Some(UnitId(4294967299)),maneuver_anchor:None,
        minimum_spacing:96.,enemy_to_own_power:Some(0.25),blocked_units:vec![],objective_conflict:None,
        stations,travel_waypoints:vec![],travel_holds:vec![],terrain_refuges:vec![(rail,point)],
        height_range_unknown:vec![],release_ingress:vec![],
        terrain_choices:vec![crate::terrain_station_capture::StationSelectionRecord {
            schema:"ach-terrain-station-selection-v1",tick:s.tick,unit:rail,mission:order.key(),
            original_request:point,original_mission:order,owner:ControllerId(1027),epoch:1,
            inputs:vec![],mask:[true,false,false,true,false],requested:crate::terrain_station_capture::TerrainStationChoice::Station,
            selected_slot:Some(3),candidate_station:Some(point),proposed_station:Some(point),allocated_station:Some(point),
            allocation_accepted:true,retained_lease:true,default_path:None,station_path:None,reason:None,
        }],
    };
    HoldFixture{s,binding,roster,commands,report}
}
fn proof(f:&HoldFixture)->Option<station_hold::StationProof<'_>> {
    station_hold::prove(&f.binding,&f.s,&f.roster,&f.commands,&f.report,&BTreeSet::new())
}
fn reach(f:&HoldFixture,guards:&BTreeMap<UnitId,crate::terrain_route_guards::RouteMovementGuard>)->Reach {
    let proof=proof(f);
    facts_with_station_holds(&f.binding,&f.s,&f.roster,&TerrainNavigator::default(),false,&f.commands,guards,proof.as_ref()).reach
}

#[test]fn station_hold_ordinary_peer_needs_allocation_not_a_terrain_row(){
    let mut f=hold_fixture();let peer=UnitId(4294967297);
    let pose=f.s.own(peer).unwrap().position;
    f.report.stations.iter_mut().find(|(u,_)|*u==peer).unwrap().1=pose;
    f.commands.iter_mut().find(|p|p.command.unit()==peer).unwrap().command=CoreCommand::CancelOrders{unit:peer};
    assert_eq!(f.report.terrain_choices.len(),1);
    assert_eq!(proof(&f).unwrap().records().len(),2);
    assert_eq!(reach(&f,&BTreeMap::new()),Reach::Reachable);
}

#[test]fn station_hold_rejects_generic_cancel_and_wrong_allocation_or_group_scope(){
    for variant in 0..12 {
        let mut f=hold_fixture();let rail=UnitId(4294967296);
        match variant {
            0=>f.binding.members[0].original_request=Some(CoreCommand::CancelOrders{unit:rail}),
            1=>f.report.stations.retain(|(u,_)|*u!=rail),
            2=>f.report.stations.push((rail,Point2::new(640.,576.))),
            3=>f.report.blocked_units.push(rail),
            4=>f.report.travel_holds.push(rail),
            5=>f.binding.members[0].held=true,
            6=>f.binding.members[0].fixed=true,
            7=>f.binding.members[0].class=Some("other".into()),
            8=>f.binding.members[0].definition=Some("other".into()),
            9=>f.binding.members[0].token=Some((ControllerId(1027),2)),
            10=>f.report.terrain_choices.clear(),
            _=>f.report.terrain_choices[0].original_mission.revision+=1,
        }
        assert!(proof(&f).is_none(),"variant{variant}");
    }
}

#[test]fn station_hold_exact_arrival_expiry_and_borrowed_context_boundaries(){
    let mut f=hold_fixture();let rail=UnitId(4294967296);
    let pose=f.s.own(rail).unwrap().position;
    f.report.stations.iter_mut().find(|(u,_)|*u==rail).unwrap().1=Point2::new(pose.x+8.,pose.z);
    f.report.terrain_choices[0].allocated_station=Some(Point2::new(pose.x+8.,pose.z));
    assert!(proof(&f).is_some());
    let over_eight={
        let point=&mut f.report.stations.iter_mut().find(|(u,_)|*u==rail).unwrap().1;
        point.x+=0.01;*point
    };
    f.report.terrain_choices[0].allocated_station=Some(over_eight);
    assert!(order_point(&f.binding.original_order,over_eight));
    assert!(proof(&f).is_none(),"matching allocation identity stays valid; only the distance crosses eight");
    let mut f=hold_fixture();f.commands[0].valid_until=f.s.tick;
    assert!(proof(&f).is_none());
    let f=hold_fixture();let p=proof(&f).unwrap();
    assert!(p.path(&f.binding,&f.s,&f.commands[0]).is_some());
    let same_values=f.s.clone();assert!(p.path(&f.binding,&same_values,&f.commands[0]).is_none());
    let same_binding=f.binding.clone();assert!(p.path(&same_binding,&f.s,&f.commands[0]).is_none());
    let mut changed=f.commands[0].clone();changed.id=ProposalId(99999);
    assert!(p.path(&f.binding,&f.s,&changed).is_none());
}

#[test]fn station_hold_zero_motion_still_requires_current_body_terrain_threat_and_order_proof(){
    let f=hold_fixture();assert_eq!(reach(&f,&BTreeMap::new()),Reach::Reachable);
    for variant in 0..5 {
        let mut f=hold_fixture();
        match variant {
            0=>f.s.known_terrain=None,
            1=>{let map=Arc::make_mut(f.s.known_terrain.as_mut().unwrap());for layer in &mut map.passability {layer.passable.fill(false);}},
            2=>f.s.known_static_blockers=None,
            3=>{let mut body=f.s.units[1].clone();body.id=UnitId(99999);body.position=f.s.units[0].position;f.s.units.push(body);},
            _=>{f.s.contacts[0].identity=None;},
        }
        assert_eq!(reach(&f,&BTreeMap::new()),Reach::Unknown,"variant{variant}");
    }
    let f=hold_fixture();let mut guards=BTreeMap::new();
    guards.insert(UnitId(4294967296),crate::terrain_route_guards::RouteMovementGuard {
        maximum_distance:Some((Point2::new(0.,0.),f32::NAN)),..Default::default()});
    assert_eq!(reach(&f,&guards),Reach::Unknown);
    let mut f=hold_fixture();f.binding.original_order.region=Region{center:Point2::new(0.,0.),radius:1.};
    assert!(proof(&f).is_none());
}

#[test]fn station_hold_body_is_reserved_for_other_member_path(){
    let f=hold_fixture();let p=proof(&f).unwrap();let rail=UnitId(4294967296);let peer=UnitId(4294967297);
    let at=f.s.own(rail).unwrap().position;let path=[Point2::new(at.x-64.,at.z),Point2::new(at.x+64.,at.z)];
    let radius=f.s.profiles[&f.s.own(peer).unwrap().definition].combat.radius;
    assert!(body_certified(&f.s,peer,radius,&path,&f.binding),"legacy moving-group exclusion control");
    assert!(!body_certified_with_holds(&f.s,peer,radius,&path,&f.binding,p.bodies()),"requested hold is a real occupied current body");
}

#[test]fn station_hold_repeated_synthetic_arrival_does_not_reopen_route_alternatives(){
    let (mut team,mut s,_,first)=actual_arrival("f-station");
    assert_eq!(row(&first)["selected"],"station");
    // Explicitly synthetic continuation of the real input pose; no physical claim.
    for tick in [75,90,105] {
        s.tick=Tick(tick);
        let next=team.step(&s,&AdapterFeedback::default()).unwrap();let r=row(&next);
        assert_eq!(r["selected"],"station");
        assert!(r["mask"][3].as_bool().unwrap());
        assert!(!r["requested_station_holds"].as_array().unwrap().is_empty());
        assert_eq!(r["mask"][1],false);assert_eq!(r["mask"][2],false);
    }
}

#[test]fn station_hold_arrival_cancel_reissues_normal_original_p_fire_preference(){
    for arm in ["f-station","p-station"] {
        let (_,_,_,step)=actual_arrival(arm);
        let rail=UnitId(4294967296);let original=UnitId(4294967298);
        let cancel=step.commands.iter().find(|p|matches!(p.command,CoreCommand::CancelOrders{unit} if unit==rail)).expect("requested arrival must issue a real Cancel");
        let preference=step.commands.iter().find(|p|matches!(p.command,CoreCommand::SetFireTarget{unit,target:Some(t)} if unit==rail&&t==original)).expect("existing MissionTargetFirst channel must reissue P after Cancel invalidates its cache");
        assert_eq!((preference.owner,preference.epoch,preference.mission),(cancel.owner,cancel.epoch,cancel.mission));
        assert!(preference.id>cancel.id,"the separate preference applies after the Cancel");
    }
}

#[test]fn station_hold_embedded_prefixes_are_bounded_complete_and_portable(){
    for arm in ["f-station","p-station"] {
        let raw=embedded_prefix(arm);
        assert!(raw.len()<=1024*1024,"bounded source-only prefix");
        let records:Vec<serde_json::Value>=serde_json::from_str(raw).unwrap();
        assert_eq!(records.len(),122);
        assert!(records[0].get("header").is_some());
        let mut inputs=0;let mut outputs=0;
        for record in records.iter().skip(1) {
            if let Some(input)=record.get("input") {
                assert_eq!(input["sequence"],inputs+1);
                assert_eq!(input["snapshot"]["tick"],inputs);
                assert_eq!(input["final_observation"],false);
                inputs+=1;
            } else {
                let output=record.get("output").expect("only original input/output records");
                assert_eq!(output["sequence"],outputs+1);
                assert_eq!(inputs,outputs+1);
                outputs+=1;
            }
        }
        assert_eq!((inputs,outputs),(61,60));
        assert_eq!(records.last().unwrap()["input"]["snapshot"]["tick"],60);
    }
}
