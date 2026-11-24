use super::*;
use crate::coherent_terrain::{CoherentTerrainChoice as Choice,CoherentTerrainExecution,StationTargetRole};
#[test]
fn role_config_red_accepts_explicit_opt_in() {
 let value=serde_json::json!({"choice":"station","station_target_role":"original_objective_group_v1"});
 let parsed=serde_json::from_value::<crate::coherent_terrain::CoherentTerrainExecution>(value);
 assert!(parsed.is_ok(), "new explicit role must be accepted: {parsed:?}");
}

#[test]fn role_review_same_owner_epoch_rotation_retains_cleanup_with_current_token(){
 let(mut b,mut s,_,_,n)=issued();s.tick=Tick(136);let id=*n.first().unwrap();let old=b.roster.token(id).unwrap();let new=b.roster.transfer(id,old,old.owner,s.tick).unwrap().token;
 s.contacts.iter_mut().find(|c|c.id==UnitId(4294967299)).unwrap().position=Point2::new(1060.,800.);
 let clear=b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299))));
 assert!(clear.iter().any(|p|p.command==CoreCommand::SetFireTarget{unit:id,target:None}&&p.epoch==new.epoch&&p.owner==new.owner),"same owner rotated epoch must clear with current authority");
 assert!(b.station_roles.active.is_none());
}
#[test]fn role_review_foreign_handoff_never_uses_stale_cleanup_authority(){
 let(mut b,mut s,_,_,n)=issued();s.tick=Tick(136);let id=*n.first().unwrap();let old=b.roster.token(id).unwrap();b.roster.transfer(id,old,ControllerId(999),s.tick).unwrap();
 assert!(!b.shared_fire_proposals(&s,false,None).iter().any(|p|p.command.unit()==id));
}
#[test]fn role_review_lease_ends_at_next_aligned_execution_refresh(){
 let(mut b,mut s,o,c,n)=scene(true,Choice::Station);s.tick=Tick(137);b.config.cadences.execution=15;
 let p=prepare(&b,&s,&o,c,&n,&BTreeSet::new());assert!(p.role.is_some());assert_eq!(p.role.as_ref().unwrap().valid_until,Tick(150));
}
#[test]fn role_review_delayed_accepted_clear_retires_without_replacing_pending_identity(){
 let(mut b,mut s,_,_,_)=issued();s.tick=Tick(136);s.contacts.retain(|c|c.id!=UnitId(4294967298));
 b.scheduler.invalidate_fire_targets(&s,&b.roster);
 let clear=b.shared_fire_proposals(&s,false,None);assert_eq!(clear.len(),2);
 for p in &clear {b.scheduler.submit(p.clone());}let delivered=b.scheduler.drain(s.tick,&b.roster);assert_eq!(delivered,clear);b.shared_fire.issued(&delivered);b.station_roles.issued(&delivered);
 for tick in [137,138,139] {s.tick=Tick(tick);b.scheduler.invalidate_fire_targets(&s,&b.roster);let next=b.shared_fire_proposals(&s,false,None);assert!(next.is_empty(),"pending correlated Clear must not be replaced");assert!(b.scheduler.drain(s.tick,&b.roster).is_empty());}
 for p in delivered {let ack=CommandResult{proposal:p.id,accepted:true,reason:None};b.scheduler.acknowledge(ack.clone()).unwrap();b.shared_fire.acknowledge(&ack);b.station_roles.acknowledge(&ack);}
 s.tick=Tick(140);assert!(b.shared_fire_proposals(&s,false,None).is_empty());
}
#[test]fn role_review_alive_inactive_then_reactivated_preserves_cleanup_intent(){
 let(mut b,mut s,_,_,n)=issued();let id=*n.first().unwrap();s.tick=Tick(136);s.units.iter_mut().find(|u|u.id==id).unwrap().active=false;
 s.contacts.iter_mut().find(|c|c.id==UnitId(4294967299)).unwrap().position=Point2::new(1060.,800.);
 assert!(!b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299)))).iter().any(|p|p.command.unit()==id));
 s.tick=Tick(137);s.units.iter_mut().find(|u|u.id==id).unwrap().active=true;
 assert!(b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299)))).iter().any(|p|p.command==CoreCommand::SetFireTarget{unit:id,target:None}),"alive inactive is not death/foreign authority and must not erase cleanup intent");
}
#[test]fn role_review_full_hierarchybot_step_commits_station_and_finally_issues_p_fire(){
 let(mut b,s,_,_,_)=scene(true,Choice::Station);let step=b.step(&s,&AdapterFeedback::default()).unwrap();
 assert!(b.station_roles.active.is_some(),"full real runtime step must consume selected role");
 assert_eq!(step.commands.iter().filter(|p|matches!(p.command,CoreCommand::SetFireTarget{target:Some(UnitId(4294967298)),..})).count(),2);
 assert_eq!(step.commands.iter().filter(|p|!matches!(p.command,CoreCommand::SetFireTarget{..})).count(),2);
 println!("ROLE_FULL_STEP_RESULT={}",serde_json::to_string(&step).unwrap());
}
#[test]fn role_review_full_default_step_bytes_and_next_proposal_are_identical(){
 let(mut a,s,_,_,_)=scene(false,Choice::Default);let(mut b,t,_,_,_)=scene(true,Choice::Default);
 let x=a.step(&s,&Default::default()).unwrap();let y=b.step(&t,&Default::default()).unwrap();
 assert!(!x.commands.is_empty());assert_eq!(serde_json::to_vec(&x).unwrap(),serde_json::to_vec(&y).unwrap());assert_eq!(a.next_proposal,b.next_proposal);assert!(b.station_roles.active.is_none());
}
#[test]fn role_review_actual_profile_change_invalidates_private_station_cache_binding(){
 let(mut b,mut s,o,c,n)=scene(true,Choice::Station);let p=prepare(&b,&s,&o,c.clone(),&n,&BTreeSet::new());assert!(p.role.is_some());
 let old=p.positioner.objective_role_signature_for_test().unwrap().to_vec();let committed=p.commit(&mut b,&o,&s).unwrap();b.station_roles.install(committed.role);
 s.profiles.get_mut("legsrail").unwrap().damage+=1.;let p=prepare(&b,&s,&o,c,&n,&BTreeSet::new());assert!(p.role.is_some());
 let new=p.positioner.objective_role_signature_for_test().unwrap();assert_ne!(old,new,"same target/pose/epoch still cannot inherit old profile cache binding");
}

fn scene(role:bool,choice:Choice)->(HierarchyBot,ActorSnapshot,MissionOrder,Vec<CommandProposal>,BTreeSet<UnitId>) {
 let fixture:serde_json::Value=serde_json::from_str(include_str!("../tests/fixtures/station_target_roles/actual135.json")).unwrap();
 let s:ActorSnapshot=serde_json::from_value(fixture["input"]["snapshot"].clone()).unwrap();
 let child=&fixture["actual_output"]["decision"]["platoons"][0]["decision"];
 let order:MissionOrder=serde_json::from_value(child["mission"].clone()).unwrap();
 let detail:serde_json::Value=serde_json::from_str(child["events"].as_array().unwrap().iter().find(|e|e["event"]=="coherent_terrain_execution").unwrap()["detail"].as_str().unwrap()).unwrap();
 let mut c:BotConfig=serde_json::from_value(fixture["header"]["config"]["platoons"][0]["settings"].clone()).unwrap();
 c.coherent_terrain_execution=Some(CoherentTerrainExecution{choice,station_target_role:role.then_some(StationTargetRole::OriginalObjectiveGroupV1)});
 let mut commands=vec![];let mut names=BTreeSet::new();
 for (i,m)in detail["bindings"].as_array().unwrap().iter().enumerate() {
  let id=UnitId(m["unit"].as_str().unwrap().parse().unwrap());names.insert(id);
  let mut command=m["original_request"].clone();command["unit"]=serde_json::json!(id.0);
  commands.push(CommandProposal{id:ProposalId(i as u64+1),owner:ControllerId(m["token"][0].as_u64().unwrap()),epoch:m["token"][1].as_u64().unwrap(),mission:Some(order.key()),valid_until:order.expires,command:serde_json::from_value(command).unwrap()});
 }
 let members=BTreeMap::from([(SquadId(1),names.iter().copied().collect())]);
 let owner=commands[0].owner;
 let binding=PlatoonBinding{assigned:names.clone(),blocked:BTreeSet::new(),members,owners:BTreeMap::from([(SquadId(1),owner)]),scout_owner:ControllerId(500)};
 let mut bot=HierarchyBot::subordinate(c,binding,order.clone(),&s,false).unwrap();
 for command in &commands {bot.roster.insert(command.command.unit(),command.owner,UnitRole::Combat).unwrap();}
 bot.plan_intents=BTreeMap::from([(SquadId(1),ExecutionIntent::Assault)]);bot.next_proposal=100;
 (bot,s,order,commands,names)
}
fn prepare(bot:&HierarchyBot,s:&ActorSnapshot,o:&MissionOrder,commands:Vec<CommandProposal>,names:&BTreeSet<UnitId>,held:&BTreeSet<UnitId>)->coherent_execution::CoherentPrepared {
 bot.prepare_coherent_terrain(bot.config.coherent_terrain_execution.as_ref().unwrap(),o,s,commands,names,held,BTreeMap::new()).unwrap()
}
fn selected(p:&coherent_execution::CoherentPrepared)->String {serde_json::to_value(&p.record).unwrap()["selected"].as_str().unwrap().into()}
fn install()->(HierarchyBot,ActorSnapshot,MissionOrder,Vec<CommandProposal>,BTreeSet<UnitId>) {
 let(mut b,s,o,c,n)=scene(true,Choice::Station);let p=prepare(&b,&s,&o,c.clone(),&n,&BTreeSet::new());
 assert_eq!(selected(&p),"station","new complete Station must select actual candidate");assert!(p.role.is_some());
 let committed=p.commit(&mut b,&o,&s).unwrap();b.station_roles.install(committed.role);
 (b,s,o,committed.commands,n)
}
fn issued()->(HierarchyBot,ActorSnapshot,MissionOrder,Vec<CommandProposal>,BTreeSet<UnitId>) {
 let(mut b,s,o,movement,n)=install();
 let fire=b.shared_fire_proposals(&s,true,Some(Some(UnitId(4294967299))));
 assert_eq!(fire.len(),2);assert!(fire.iter().all(|p|matches!(p.command,CoreCommand::SetFireTarget{target:Some(UnitId(4294967298)),..})));
 b.scheduler.set_mission(Some(o.key()));b.scheduler.set_region(Some(o.region));
 for p in movement.iter().chain(&fire){b.scheduler.submit(p.clone());}
 let all=b.scheduler.drain(s.tick,&b.roster);assert!(fire.iter().all(|p|all.contains(p)));assert!(movement.iter().all(|p|all.contains(p)));
 b.shared_fire.issued(&all);b.station_roles.issued(&all);
 (b,s,o,all,n)
}
#[test]fn role_config_defaults_omit_and_prerequisites_fail_closed(){
 let d=serde_json::to_value(CoherentTerrainExecution::default()).unwrap();assert!(d.get("station_target_role").is_none());
 for choice in [Choice::Shortest,Choice::Safer,Choice::Deterministic,Choice::Refuse] {
  let(b,_,_,_,_)=scene(true,Choice::Default);let mut c=b.config;c.coherent_terrain_execution.as_mut().unwrap().choice=choice;assert!(HierarchyBot::new(c).is_err());
 }
 for case in 0..3 {let(b,_,_,_,_)=scene(true,Choice::Default);let mut c=b.config;match case{0=>c.shared_fire_target=SharedFireTarget::Off,1=>c.raid_maneuver_anchor=RaidManeuverAnchor::CombatFocus,_=>c.combat_execution=CombatExecution::Synchronized};assert!(HierarchyBot::new(c).is_err());}
}
#[test]fn role_actual135_old_policy_still_rejects_and_new_selected_commit_fires_p(){
 let(b,s,o,c,n)=scene(false,Choice::Station);let old=prepare(&b,&s,&o,c,&n,&BTreeSet::new());assert_eq!(selected(&old),"default");assert!(old.role.is_none());
 let(mut b,s,o,commands,n)=issued();assert!(commands.iter().any(|p|!matches!(p.command,CoreCommand::SetFireTarget{..})));
 println!("ROLE_SEAM_RESULT={}",serde_json::json!({"scope":"PRIVATE_SOURCE_ONLY_NO_ACK_OR_NATIVE","tick":s.tick,"members":n,"commands":commands,"mission":o}));
 b.station_roles.finish_observation();assert!(b.station_roles.active.is_none());
}
#[test]fn role_actual135_current_p_eligible_f_ineligible(){
 let(_,s,_,_,n)=scene(false,Choice::Default);let p=s.current_contacts().find(|c|c.id==UnitId(4294967298)).unwrap();let f=s.current_contacts().find(|c|c.id==UnitId(4294967299)).unwrap();
 for id in &n {let u=s.own(*id).unwrap();assert!(crate::shared_fire_target::eligible_shooter(&s,u,&n,&BTreeSet::new(),p));assert!(!crate::shared_fire_target::eligible_shooter(&s,u,&n,&BTreeSet::new(),f));}
}
#[test]fn role_explicit_default_nonempty_bytes_and_proposal_identity_match(){
 let(b0,s,o,c,n)=scene(false,Choice::Default);let p0=prepare(&b0,&s,&o,c,&n,&BTreeSet::new());
 let(b1,s1,o1,c1,n1)=scene(true,Choice::Default);let p1=prepare(&b1,&s1,&o1,c1,&n1,&BTreeSet::new());
 assert!(p0.role.is_none()&&p1.role.is_none());assert!(!p0.commands.is_empty());
 assert_eq!(serde_json::to_vec(&p0.record).unwrap(),serde_json::to_vec(&p1.record).unwrap());
 assert_eq!(p0.commands,p1.commands);assert_eq!(b0.next_proposal,b1.next_proposal);
}
#[test]fn role_f_safety_retains_minimum_segments_and_independent_disk_refusal(){
 use crate::formation_slots::SlotRequest;use crate::terrain_positioning::SecondaryCompatibility as C;
 let f=Point2::new(1000.,500.);let mut r=SlotRequest{unit:UnitId(1),preferred:Point2::new(300.,500.),radius:10.,boundary_margin:32.,firing_limit:Some((f,833.)),minimum_firing_distance:637.5,exclusion_zones:vec![],movement_limit:None,path_start:Some(Point2::new(100.,500.)),fixed:false,forward_limit:None,allow_annulus_recovery:false};
 let region=Region{center:Point2::new(1000.,1000.),radius:2000.};let map=Point2::new(2048.,2048.);
 let old=C::new(&r,RaidManeuverAnchor::ObservedObjectiveTempo);let safe=C::objective_safety(&r,f,true).unwrap();
 assert!(!old.allows_endpoint(Point2::new(100.,500.),region,map));assert!(safe.allows_endpoint(Point2::new(100.,500.),region,map));assert!(!safe.allows_endpoint(Point2::new(900.,500.),region,map));
 r.movement_limit=Some((Point2::new(100.,500.),200.));assert!(C::objective_safety(&r,f,true).is_none());r.movement_limit=None;assert!(C::objective_safety(&r,f,false).is_none());
 r.exclusion_zones.push((Point2::new(200.,500.),80.));let safe=C::objective_safety(&r,f,true).unwrap();assert!(!safe.allows_endpoint(Point2::new(250.,500.),region,map));
}
#[test]fn role_group_held_foreign_and_unsupported_fail_complete(){
 for case in 0..5 {let(mut b,mut s,o,c,n)=scene(true,Choice::Station);let mut held=BTreeSet::new();match case{
 0=>{held.insert(*n.first().unwrap());},1=>{let id=*n.first().unwrap();let token=b.roster.token(id).unwrap();b.roster.transfer(id,token,ControllerId(900),s.tick).unwrap();},
 2=>s.profiles.get_mut("legsrail").unwrap().combat.front_limited=true,
 3=>{s.own_movement_classes.remove(n.first().unwrap());},_=>s.units.retain(|u|u.id!=*n.first().unwrap())};
 let p=prepare(&b,&s,&o,c,&n,&held);assert!(p.role.is_none());assert_ne!(selected(&p),"station","case{case}");}
}
#[test]fn role_missing_or_nonexact_p_and_no_current_shooter_unavailable(){
 for case in 0..6 {let(b,mut s,o,c,n)=scene(true,Choice::Station);let p=s.contacts.iter_mut().find(|c|c.id==UnitId(4294967298)).unwrap();match case{
 0=>p.visibility=Visibility::Radar,1=>p.age_seconds=1.,2=>p.position_error=1.,3=>p.identity=None,4=>p.health_fraction=None,_=>{for u in &mut s.units {if n.contains(&u.id){u.range=1.;}}}}
 let p=prepare(&b,&s,&o,c,&n,&BTreeSet::new());assert!(p.role.is_none());assert_eq!(selected(&p),"default");}
}
#[test]fn role_stale_commit_never_installs_partial_role(){
 for case in 0..4 {let(mut b,mut s,mut o,c,n)=scene(true,Choice::Station);let p=prepare(&b,&s,&o,c,&n,&BTreeSet::new());assert!(p.role.is_some());match case{
 0=>s.tick=Tick(136),1=>o.deadline=Tick(o.deadline.0-1),2=>{let id=*n.first().unwrap();let token=b.roster.token(id).unwrap();b.roster.transfer(id,token,ControllerId(99),s.tick).unwrap();},_=>{b.members.get_mut(&SquadId(1)).unwrap().pop();}}
 assert!(p.commit(&mut b,&o,&s).is_err());assert!(b.station_roles.active.is_none());}
}
#[test]fn role_off_cadence_loss_cleans_before_old_contact_prune_and_no_late_ack_revival(){
 let(mut b,mut s,_,all,_)=issued();s.tick=Tick(136);s.contacts.retain(|c|c.id!=UnitId(4294967298));
 let clear=b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299))));assert_eq!(clear.len(),2);assert!(clear.iter().all(|p|matches!(p.command,CoreCommand::SetFireTarget{target:None,..})));assert!(b.station_roles.active.is_none());
 b.station_roles.issued(&clear);for p in &all {b.station_roles.acknowledge(&CommandResult{proposal:p.id,accepted:true,reason:None});}assert!(b.station_roles.active.is_none());
 for p in &clear {b.station_roles.acknowledge(&CommandResult{proposal:p.id,accepted:true,reason:None});}
 assert!(b.shared_fire_proposals(&s,false,None).is_empty());
}
#[test]fn role_current_pose_range_checked_every_observation(){
 let(mut b,mut s,_,_,n)=issued();s.tick=Tick(136);let id=*n.first().unwrap();s.units.iter_mut().find(|u|u.id==id).unwrap().position=Point2::new(40.,40.);
 let fire=b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299))));assert!(fire.iter().any(|p|matches!(p.command,CoreCommand::SetFireTarget{unit,target:None}if unit==id)));assert!(!fire.iter().any(|p|matches!(p.command,CoreCommand::SetFireTarget{target:Some(_),..})));
}
#[test]fn role_lease_and_p_profile_identity_generation_fail_without_renewal(){
 for case in 0..5 {let(mut b,mut s,_,_,_)=issued();s.tick=Tick(136);match case{
 0=>s.tick=Tick(150),1=>s.profiles.get_mut("corlab").unwrap().health+=1.,2=>s.contacts.iter_mut().find(|c|c.id==UnitId(4294967298)).unwrap().id=UnitId(8589934594),3=>s.contacts.iter_mut().find(|c|c.id==UnitId(4294967298)).unwrap().visibility=Visibility::Remembered,_=>{s.contacts.iter_mut().find(|c|c.id==UnitId(4294967298)).unwrap().position.x+=1.;}}
 let clear=b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299))));assert!(b.station_roles.active.is_none());assert!(clear.iter().all(|p|matches!(p.command,CoreCommand::SetFireTarget{target:None,..})));assert_eq!(clear.len(),2,"case{case}");}
}
#[test]fn role_suppressed_and_rejected_sets_never_create_authority_or_erase_cleanup(){
 let(mut b,mut s,_,_,_)=install();let pending=b.shared_fire_proposals(&s,true,Some(Some(UnitId(4294967299))));
 b.station_roles.issued(&[]);s.tick=Tick(136);s.contacts.retain(|c|c.id!=UnitId(4294967298));assert!(b.shared_fire_proposals(&s,false,None).is_empty());
 for p in pending {b.station_roles.acknowledge(&CommandResult{proposal:p.id,accepted:true,reason:None});}assert!(b.station_roles.active.is_none());
 let(mut b,mut s,_,all,_)=issued();for p in all {b.station_roles.acknowledge(&CommandResult{proposal:p.id,accepted:false,reason:None});}s.tick=Tick(136);s.contacts.retain(|c|c.id!=UnitId(4294967298));assert_eq!(b.shared_fire_proposals(&s,false,None).len(),2);
}
#[test]fn role_rejected_clear_retries_bounded_owned_cleanup(){
 let(mut b,mut s,_,_,_)=issued();s.tick=Tick(136);s.contacts.retain(|c|c.id!=UnitId(4294967298));let clear=b.shared_fire_proposals(&s,false,None);b.station_roles.issued(&clear);
 for p in clear {b.station_roles.acknowledge(&CommandResult{proposal:p.id,accepted:false,reason:None});}s.tick=Tick(137);assert_eq!(b.shared_fire_proposals(&s,false,None).len(),2);assert!(b.station_roles.active.is_none());
}
#[test]fn role_default_fallback_cleans_same_p_before_fresh_ordinary_authorization(){
 let(mut b,mut s,_,_,_)=issued();s.tick=Tick(136);b.config.coherent_terrain_execution.as_mut().unwrap().choice=Choice::Default;
 let clear=b.shared_fire_proposals(&s,false,Some(Some(UnitId(4294967299))));assert_eq!(clear.len(),2);assert!(b.station_roles.active.is_none());assert!(clear.iter().all(|p|matches!(p.command,CoreCommand::SetFireTarget{target:None,..})));
}
