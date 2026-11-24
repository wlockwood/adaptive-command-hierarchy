use ach_core::team::rescue_evidence::*;
use ach_core::*;
use ach_core::brains::orderly_withdrawal::{OrderlyWithdrawalReport, WithdrawalRole, WithdrawalEscalation};
use ach_core::team::rescue_authority::RescueUnitBinding;
use ach_core::team::rescue_ledger::{EffectTicket,EffectPhase};
use ach_core::armed_refuge::{ReadinessFact,RefugeRoute};
use ach_core::armed_refuge_adapter::RefugeRouteEvidence;

fn fixture(tick:u64) -> (MissionOrder,ActorSnapshot,OrderlyWithdrawalReport,Vec<RescueUnitBinding>) {
    let mut order=MissionOrder::new(MissionId(7),1,MissionKind::Withdraw,Tick(0),Tick(300),
        Region {center:Point2::new(250.,250.),radius:300.});
    order.rally=Point2::new(100.,100.);
    order.roster_revision=u64::from(u32::MAX)+2;
    order.success=SuccessCondition::Reach {region:Region {center:order.rally,radius:20.}};
    let mut snapshot=ActorSnapshot::empty(0,Tick(tick),Point2::new(500.,500.));
    snapshot.profiles.insert("mobile".into(),UnitProfile {name:"mobile".into(),health:100.,
        cost:ResourceAmount::new(10.,100.),build_time:1.,build_power:0.,speed:10.,range:100.,
        damage:9.,role:UnitRole::Combat,build_options:vec![],
        combat:CombatProfile {radius:5.,..Default::default()}});
    for id in [1,2] { snapshot.units.push(OwnUnit {id:UnitId(id),definition:"mobile".into(),
        position:Point2::new(100.+id as f32,100.),health:100.,max_health:100.,active:true,
        role:UnitRole::Combat,range:100.,speed:10.}); }
    let report=OrderlyWithdrawalReport {mission:Some(order.key()),tick:Tick(tick),active:true,
        roles:[(UnitId(1),WithdrawalRole::Protected),(UnitId(2),WithdrawalRole::Escort)].into(),
        ticks_to_deadline:300-tick,..Default::default()};
    let cohort=[1,2].map(|id|RescueUnitBinding {unit:UnitId(id),token:OwnershipToken {
        owner:ControllerId(10+id),epoch:1},platoon:None,mission_recipient:order.recipient}).to_vec();
    (order,snapshot,report,cohort)
}
fn capture(o:&MissionOrder,s:&ActorSnapshot,r:&OrderlyWithdrawalReport,c:&[RescueUnitBinding])
    ->CapturedRescueEvidence {CapturedRescueEvidence::capture(o,o,s,r,c,Default::default(),Tick(100)).unwrap()}

#[test]
fn real_prices_wide_identity_and_unknown_options_are_not_invented_bounds() {
    let (o,s,r,c)=fixture(10);let a=capture(&o,&s,&r,&c).assessment();
    assert_eq!(a.roster_revision,u64::from(u32::MAX)+2);
    assert_eq!(a.source_prices.unwrap(),vec![(UnitId(1),ResourceAmount::new(10.,100.)),(UnitId(2),ResourceAmount::new(10.,100.))]);
    assert_eq!(a.continue_escape,ach_core::team::rescue::Escape::Unknown);
    assert_eq!(a.loss_risk,ach_core::team::rescue::LossRisk::Unknown);
    assert_eq!(a.loss_value,ach_core::team::rescue::LossValue::Unknown);
}
#[test]
fn timestamp_only_refresh_has_equal_content_but_never_extends_old_currency() {
    let (o,s,r,c)=fixture(10);let old=capture(&o,&s,&r,&c);
    let (_,s,r,_)=fixture(11);let fresh=capture(&o,&s,&r,&c);
    assert!(old.same_substance(&fresh));assert_eq!(old.revalidate(&fresh,Tick(11)),Ok(()));
    let (_,s,r,_)=fixture(100);
    let newer=CapturedRescueEvidence::capture(&o,&o,&s,&r,&c,Default::default(),Tick(200)).unwrap();
    assert!(old.same_substance(&newer));
    assert_eq!(old.revalidate(&newer,Tick(100)),Err(EvidenceRefusal::Stale));
}
#[test]
fn health_position_mobility_profile_and_epoch_changes_invalidate_full_content() {
    let (o,s,r,c)=fixture(10);let old=capture(&o,&s,&r,&c);
    for change in 0..5 {
        let (_,mut s,r,mut c)=fixture(11);
        match change {0=>s.units[0].health-=1.,1=>s.units[0].position.x+=1.,
            2=>s.units[0].speed=0.,3=>s.profiles.get_mut("mobile").unwrap().cost.energy+=1.,
            _=>c[0].token.epoch+=1}
        assert_eq!(old.revalidate(&capture(&o,&s,&r,&c),Tick(11)),Err(EvidenceRefusal::Changed));
    }
}
#[test]
fn legal_contact_identity_error_age_and_public_geometry_are_substantive() {
    let (o,mut s,r,c)=fixture(10);
    s.contacts.push(Contact {id:UnitId(99),position:Point2::new(200.,200.),identity:None,
        health_fraction:None,visibility:Visibility::Radar,age_seconds:0.,position_error:10.});
    let old=capture(&o,&s,&r,&c);
    for change in 0..4 {
        let mut fresh=s.clone();fresh.tick=Tick(11);let mut report=r.clone();report.tick=Tick(11);
        match change {0=>fresh.contacts[0].identity=Some("mobile".into()),
            1=>fresh.contacts[0].position_error=20.,2=>fresh.contacts[0].age_seconds=1.,
            _=>fresh.known_static_blockers=Some(std::sync::Arc::new(ach_core::static_blockers::StaticBlockerInventory::known(fresh.map_size,vec![])))}
        assert_eq!(old.revalidate(&capture(&o,&fresh,&report,&c),Tick(11)),Err(EvidenceRefusal::Changed));
    }
}
#[test]
fn terrain_height_and_passability_changes_are_not_hidden_by_map_pointer_or_digest() {
    use ach_core::terrain::*;
    let (o,mut s,r,c)=fixture(10);
    let terrain=TerrainKnowledge {schema_version:1,map_size:s.map_size,
        heights:ElevationGrid {cols:2,rows:2,origin_x:0.,origin_z:0.,step_x:500.,step_z:500.,values:vec![0.;4]},
        passability:vec![MovementLayer {movement_class:"bot".into(),cols:1,rows:1,cell_size_x:500.,cell_size_z:500.,passable:vec![true]}],metal_nodes:vec![]};
    s.known_terrain=Some(std::sync::Arc::new(terrain.clone()));let old=capture(&o,&s,&r,&c);
    for height in [true,false] {
        let mut t=terrain.clone();if height {t.heights.values[0]=1.;} else {t.passability[0].passable[0]=false;}
        let mut s=s.clone();s.tick=Tick(11);s.known_terrain=Some(std::sync::Arc::new(t));
        let mut r=r.clone();r.tick=Tick(11);
        assert_eq!(old.revalidate(&capture(&o,&s,&r,&c),Tick(11)),Err(EvidenceRefusal::Changed));
    }
}
#[test]
fn exact_report_and_complete_cohort_are_required_before_posting() {
    let (o,s,r,c)=fixture(10);
    for change in 0..3 {let mut bad=r.clone();match change {0=>bad.tick=Tick(9),
        1=>bad.mission=None,_=>bad.active=false};
        assert!(matches!(CapturedRescueEvidence::capture(&o,&o,&s,&bad,&c,Default::default(),Tick(100)),Err(EvidenceRefusal::MissingReport)));}
    assert!(matches!(CapturedRescueEvidence::capture(&o,&o,&s,&r,&c[..1],Default::default(),Tick(100)),Err(EvidenceRefusal::Cohort)));
}
#[test]
fn supplied_readiness_and_unknown_route_are_captured_without_pretending_escape() {
    let (o,s,r,c)=fixture(10);
    let fact=ReadinessFact {unit:UnitId(1),definition:"mobile".into(),weapon:0,observed_at:Tick(10),expires:Tick(80),ready:true};
    let first=CapturedRescueEvidence::capture(&o,&o,&s,&r,&c,SuppliedRescueFacts {readiness:std::slice::from_ref(&fact),..Default::default()},Tick(100)).unwrap();
    assert_eq!(first.expires(),Tick(80));
    let mut changed=fact;changed.ready=false;
    let second=CapturedRescueEvidence::capture(&o,&o,&s,&r,&c,SuppliedRescueFacts {readiness:&[changed],..Default::default()},Tick(100)).unwrap();
    assert!(!first.same_substance(&second));
    let route=RefugeRouteEvidence {observed_at:Tick(10),route:RefugeRoute::Unknown,scope:"actual incomplete query",public_static_blockers_known:false,
        exposure_unknown:true,unknown_current_threats:1,units:vec![],route_budget_deferred:true,
        local_budget_deferred:false,coarse_queries:0,local_candidate_paths:0,local_segment_checks:0,
        discovery_operations:0,discovery_scratch_capacity_bytes:0,
        failed_unit:None,failure:None,coarse_failure:None};
    let queried=CapturedRescueEvidence::capture(&o,&o,&s,&r,&c,SuppliedRescueFacts {route:Some(&route),..Default::default()},Tick(100)).unwrap();
    assert!(!capture(&o,&s,&r,&c).same_substance(&queried));
    assert_eq!(queried.assessment().continue_escape,ach_core::team::rescue::Escape::Unknown);
}
#[test]
fn missing_source_profile_remains_unknown_not_a_free_price() {
    let (o,mut s,r,c)=fixture(10);s.profiles.clear();
    assert!(capture(&o,&s,&r,&c).assessment().source_prices.is_none());
}
fn ticket(o:&MissionOrder)->EffectTicket {EffectTicket {authorization_id:AuthorizationId(9),phase:EffectPhase::Continue,
    mission_before:o.key(),mission_revision_after:o.revision+1,roster_revision_before:o.roster_revision,
    roster_revision_after:o.roster_revision,release:None}}
#[test]
fn only_exact_acknowledged_expected_revision_advances_without_erasing_other_facts() {
    let (o,s,r,c)=fixture(10);let mut old=capture(&o,&s,&r,&c);let mut after=o.clone();after.revision=2;
    let expected=old.expect_revision(&ticket(&o),&after).unwrap();
    let mut book=MissionBook::default();book.apply(o.clone(),Tick(10));let ack=book.apply(after.clone(),Tick(10));
    old.advance_acknowledged(expected,&ack).unwrap();
    let (_,s,mut r,_)=fixture(11);r.mission=Some(after.key());
    let current=CapturedRescueEvidence::capture(&o,&after,&s,&r,&c,Default::default(),Tick(100)).unwrap();
    assert_eq!(old.revalidate(&current,Tick(11)),Ok(()));
    let mut changed=s.clone();changed.units[0].health-=1.;
    let current=CapturedRescueEvidence::capture(&o,&after,&changed,&r,&c,Default::default(),Tick(100)).unwrap();
    assert_eq!(old.revalidate(&current,Tick(11)),Err(EvidenceRefusal::Changed));
    after.revision=3;r.mission=Some(after.key());
    let unrelated=CapturedRescueEvidence::capture(&o,&after,&s,&r,&c,Default::default(),Tick(100)).unwrap();
    assert_eq!(old.revalidate(&unrelated,Tick(11)),Err(EvidenceRefusal::Changed));
}
#[test]
fn wrong_ack_goal_or_owner_is_refused_and_expected_delta_is_bound_to_its_capture() {
    let (o,s,r,c)=fixture(10);let old=capture(&o,&s,&r,&c);let mut after=o.clone();after.revision=2;
    for change in 0..3 {let mut wrong=after.clone();match change {0=>wrong.parent=ControllerId(99),
        1=>wrong.success=SuccessCondition::Reach {region:wrong.region},_=>wrong.roster_revision+=1};
        assert!(old.expect_revision(&ticket(&o),&wrong).is_err());}
    let expected=old.expect_revision(&ticket(&o),&after).unwrap();let (_,s,r,_)=fixture(11);
    let mut other=capture(&o,&s,&r,&c);
    assert_eq!(other.advance_acknowledged(expected,&OrderAck {proposed:after.key(),active_revision:Some(2),result:AckResult::Accepted}),Err(EvidenceRefusal::Revision));
    let expected=old.expect_revision(&ticket(&o),&after).unwrap();let mut old=old;
    assert_eq!(old.advance_acknowledged(expected,&OrderAck {proposed:after.key(),active_revision:Some(2),result:AckResult::Duplicate}),Err(EvidenceRefusal::Revision));
}
#[test]
fn escalation_station_and_bounds_changes_are_not_hidden() {
    let (o,s,r,c)=fixture(10);let old=capture(&o,&s,&r,&c);
    let mut report=r.clone();report.escalations.push(WithdrawalEscalation::UnknownForce);
    assert!(!old.same_substance(&capture(&o,&s,&report,&c)));
    report=r.clone();report.stations.insert(UnitId(1),Point2::new(110.,110.));
    assert!(!old.same_substance(&capture(&o,&s,&report,&c)));
    let oversized=vec![c[0];129];
    assert!(matches!(CapturedRescueEvidence::capture(&o,&o,&s,&r,&oversized,Default::default(),Tick(100)),Err(EvidenceRefusal::Bound)));
}
#[test]
fn original_mission_is_valid_and_its_goal_and_identity_cannot_be_substituted() {
    let (o,s,r,c)=fixture(10);
    for change in 0..6 {
        let mut original=o.clone();
        match change {0=>original.kind=MissionKind::Hold,1=>original.revision=0,
            2=>original.revision=2,3=>original.region.radius = -1.,
            4=>original.target=Some(UnitId(99)),_=>original.issued=Tick(11)}
        assert!(matches!(CapturedRescueEvidence::capture(&original,&o,&s,&r,&c,
            Default::default(),Tick(100)),Err(EvidenceRefusal::Invalid)),"change {change}");
    }
    let mut zero=o.clone();zero.id=MissionId(0);let mut report=r.clone();report.mission=Some(zero.key());
    assert!(matches!(CapturedRescueEvidence::capture(&zero,&zero,&s,&report,&c,
        Default::default(),Tick(100)),Err(EvidenceRefusal::Invalid)));
}

#[test]
fn pre_tactical_unknown_plan_is_distinct_from_an_observed_empty_plan() {
    use ach_core::brains::orderly_withdrawal::{OrderlyWithdrawal,OrderlyWithdrawalMode};
    let (o,s,_,c)=fixture(10);let observation=OrderlyWithdrawal::default().observe_current(&o,&s,&[UnitId(1),UnitId(2)],false,OrderlyWithdrawalMode::Escorted);
    let unknown=CapturedRescueEvidence::capture_observation(&o,&o,&s,&observation,&c,Default::default(),Tick(100)).unwrap();
    let known=CapturedRescueEvidence::capture(&o,&o,&s,observation.report(),&c,Default::default(),Tick(100)).unwrap();
    assert!(!unknown.assessment().tactical_plan_observed);assert!(known.assessment().tactical_plan_observed);
    assert!(!unknown.same_substance(&known));
}
