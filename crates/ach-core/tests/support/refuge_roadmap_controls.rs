//! Private navigation-module controls using checked-in source fixtures only.
use super::*;
fn fixture()->serde_json::Value{serde_json::from_str(include_str!("../fixtures/refuge-roadmap-53-v1.json")).unwrap()}
fn source()->(ActorSnapshot,MissionOrder){let v=fixture();(serde_json::from_value(v["snapshot"].clone()).unwrap(),serde_json::from_value(v["order"].clone()).unwrap())}
fn guard(s:&ActorSnapshot)->RouteMovementGuard{
    let mut g=RouteMovementGuard::default();for c in s.current_contacts(){if let Some(p)=s.profile_for_contact(c).filter(|p|p.range>0.&&p.damage>0.){g.minimum_ranges.push((c.position,p.range+c.position_error));}}g
}
#[test]
fn refuge_roadmap_all_311_legacy_successes_are_byte_exact_before_new_discovery(){
    let v=fixture();let(s,o)=source();let service=s.known_terrain.as_ref().unwrap().service().unwrap();let g=guard(&s);
    let rows=v["legacy_successes"].as_array().unwrap();assert_eq!(rows.len(),311);
    for row in rows{
        let id=UnitId(row["unit"].as_u64().unwrap());let expected=row["path"].as_array().unwrap().iter().map(|p|Point2::new(p[0].as_f64().unwrap()as f32,p[1].as_f64().unwrap()as f32)).collect::<Vec<_>>();
        let from=s.own(id).unwrap().position;let class=&s.own_movement_classes[&id];let radius=s.profiles[&s.own(id).unwrap().definition].combat.radius;
        let(mut paths,mut legs)=(8192,24576);let mut discovery=DiscoveryBudget::with_limit(0);let mut cache=None;
        let actual=bounded_body_detour_with_roadmap(&s,id,*expected.last().unwrap(),radius,radius,o.region,&mut paths,&mut legs,&mut discovery,&mut cache,|a,b|{
            if !o.region.contains(a)||!o.region.contains(b)||!g.allows_segment(from,a,b){return Some(false);}
            let terrain=service.segment_passable(class,a,b,radius).ok().flatten();if terrain!=Some(true){return terrain;}
            crate::terrain_choice_facts::measure_path_shapes(&s,id,radius,&[a,b]).admission_clear()
        }).unwrap().unwrap();
        assert_eq!(actual,expected,"legacy support={} unit={id:?}",row["support"]);
        assert_eq!(8192-paths,row["paths"].as_u64().unwrap()as usize);assert_eq!(24576-legs,row["legs"].as_u64().unwrap()as usize);
        assert_eq!(discovery.used(),0);assert!(cache.is_none());
    }
}
fn stations(v:&serde_json::Value,s:&ActorSnapshot)->Vec<FormationStation>{
    v["stations"].as_array().unwrap().iter().map(|p|{let unit=UnitId(p["unit"].as_u64().unwrap());FormationStation{unit,definition:s.own(unit).unwrap().definition.clone(),radius:p["radius"].as_f64().unwrap()as f32,position:serde_json::from_value(p["position"].clone()).unwrap()}}).collect()
}
fn settled(s:&ActorSnapshot,mut o:MissionOrder,row:&serde_json::Value)->(MissionOrder,Vec<FormationStation>){
    let stations=stations(row,s);o.success=SuccessCondition::SettleFormation{region:serde_json::from_value(row["arrival"].clone()).unwrap(),stations:stations.clone(),spacing:96.,tolerance:4.,max_speed:1.};(o,stations)
}
#[test]
fn refuge_roadmap_executor_debits_old_successes_and_never_renews_same_tick(){
    let(s,o)=source();let v=fixture();let(o,stations)=settled(&s,o,&v["sites"][0]);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();
    let mut ledger=RefugeNavigationLedger::default();assert!(ledger.begin_discovery_tick(s.tick));ledger.discovery=DiscoveryBudget::with_limit(0);ledger.discovery_paths=0;ledger.discovery_segments=0;
    let token=OwnershipToken{owner:o.recipient,epoch:1};let g=guard(&s);let mut paths=0;let mut legs=0;
    for p in stations.iter().take(2){assert!(ledger.waypoint(&terrain,&s,&o,p,token,&g).is_some(),"new-ledger exhaustion must never veto old success");let report=&ledger.reports[&p.unit];paths+=report.candidate_paths;legs+=report.segment_queries;}
    assert_eq!((ledger.charged_paths,ledger.charged_segments),(paths,legs));assert_eq!((ledger.discovery_paths,ledger.discovery_segments),(0,0));
    let mut changed=o.clone();changed.revision+=1;ledger.waypoint(&terrain,&s,&changed,&stations[0],token,&g);assert_eq!(ledger.discovery.remaining(),0);assert_eq!(ledger.discovery_paths,0);assert!(ledger.charged_paths>paths);
    ledger.clear();assert!(ledger.begin_discovery_tick(s.tick));assert_eq!(ledger.discovery.remaining(),0);
    assert!(ledger.begin_discovery_tick(Tick(s.tick.0+1)));assert_eq!(ledger.discovery.remaining(),MAX_DISCOVERY_OPERATIONS);assert!(!ledger.begin_discovery_tick(s.tick));
}

#[test]
fn refuge_roadmap_real_long_executor_suffix_and_final_issue_remain_current(){
    let(mut s,o)=source();let v=fixture();let(o,stations)=settled(&s,o,&v["sites"][2]);let token=OwnershipToken{owner:o.recipient,epoch:1};
    let guards=super::super::movement_guards(&s,&stations);let mut chosen=None;
    for p in &stations{
        let mut ledger=RefugeNavigationLedger::default();let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();
        if let Some(point)=ledger.waypoint(&terrain,&s,&o,p,token,&guards[&p.unit])
            && ledger.routes.get(&p.unit).is_some_and(|r|r.roadmap&&r.points.len()+1>4){chosen=Some((p.clone(),ledger,point));break;}

    }
    let(p,mut ledger,point)=chosen.expect("actual generator and executor must retain a noncollinear >4point chain");let g=&guards[&p.unit];
    let original=ledger.routes[&p.unit].clone();let mut path=vec![s.own(p.unit).unwrap().position];path.extend_from_slice(&original.points);
    let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let context=Context::new(&terrain,&s,&o,&p,g).unwrap();
    assert!(!context.admit(&path,&mut Work::default()));assert!(context.admit_roadmap(&path,&mut Work::default()));
    let extra=64-path.len();let mut sixty_four=vec![path[0]];for i in 1..=extra{let f=i as f32/(extra+1)as f32;sixty_four.push(Point2::new(path[0].x+(path[1].x-path[0].x)*f,path[0].z+(path[1].z-path[0].z)*f));}sixty_four.extend_from_slice(&path[1..]);
    assert_eq!(sixty_four.len(),64);assert!(context.admit_roadmap(&sixty_four,&mut Work::default()));sixty_four.insert(1,path[0]);assert!(!context.admit_roadmap(&sixty_four,&mut Work::default()));
    let command=CoreCommand::CombatIntent{unit:p.unit,destination:Some(point),target:None,pursuit:false};ledger.proposal(p.unit,ProposalId(101),&command,s.tick);ledger.issued(&o,&s,&[]);assert!(ledger.routes[&p.unit].issued.is_none());
    let mut proposal=CommandProposal{id:ProposalId(101),owner:token.owner,epoch:token.epoch+1,mission:Some(o.key()),valid_until:o.expires,command};ledger.issued(&o,&s,&[proposal.clone()]);assert!(ledger.routes[&p.unit].issued.is_none());proposal.epoch=token.epoch;ledger.issued(&o,&s,&[proposal]);assert_eq!(ledger.routes[&p.unit].issued,Some((ProposalId(101),s.tick)));
    s.units.iter_mut().find(|u|u.id==p.unit).unwrap().position=point;s.tick=Tick(s.tick.0+1);
    let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,token,g).unwrap();let retained=&ledger.routes[&p.unit];assert_eq!(retained.generation,original.generation);assert!(retained.cursor>0);assert_eq!(retained.issued,None);
    let mut current_path=vec![point];current_path.extend_from_slice(&retained.points[retained.cursor..]);let context=Context::new(&terrain,&s,&o,&p,g).unwrap();assert!(context.admit_roadmap(&current_path,&mut Work::default()));
    let fixed=RouteMovementGuard{fixed:true,..g.clone()};assert_eq!(ledger.waypoint(&terrain,&s,&o,&p,token,&fixed),None);assert!(!ledger.routes.contains_key(&p.unit));
    let mut changed=o.clone();changed.deadline=Tick(o.deadline.0+1);assert_eq!(ledger.waypoint(&terrain,&s,&changed,&p,token,g),None);
}
