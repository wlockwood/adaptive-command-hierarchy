//! Passive capture tests use public synthetic observations; never World.
use super::*;

#[test]
fn construction_safety_capture_configuration_is_optional_and_omitted_off() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extractor_node_sites/opening.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let absent: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    let original_bytes = serde_json::to_vec(&absent).unwrap();
    value["capture_construction_safety"] = serde_json::json!(true);
    let enabled = serde_json::from_value::<OpeningConfig>(value.clone());
    assert!(
        enabled.is_ok(),
        "default-off passive construction-safety capture must be accepted: {enabled:?}"
    );
    value["capture_construction_safety"] = serde_json::json!(false);
    let off: OpeningConfig = serde_json::from_value(value).unwrap();
    assert_eq!(serde_json::to_vec(&off).unwrap(), original_bytes);
}

use crate::opening::construction_safety_capture::*;
use crate::opening::{builder_work, security, ThreatDisc, ThreatScan};

fn fixture() -> (OpeningHost, ActorSnapshot) {
    let (h, mut s) = investment_colegality_readiness_tests::fixture_prefix(false, true, false, false, true, false);
    s.contacts.clear();
    s.contacts.push(Contact { id: UnitId(777), position: Point2::new(2000., 768.), identity: None,
        health_fraction: None, visibility: Visibility::Radar, age_seconds: 0., position_error: 32. });
    (h,s)
}

#[test]
fn construction_safety_capture_original_scan_provenance_unknown_bound_and_counts_match() {
    let (_, s) = fixture();
    builder_work::safety_test_calls(true);
    let original = crate::opening::scan_threats(&s, 14., Some(1220.)).unwrap();
    let off_calls = builder_work::safety_test_calls(true);
    let mut capture = SafetyThreatScan::new(Some(1220.), SafetyBoundProvenance::ClosedCatalogDamagingMaximum);
    let captured = builder_work::scan_threats_with_capture(&s, 14., Some(1220.), Some(&mut capture)).unwrap();
    let on_calls = builder_work::safety_test_calls(true);
    assert_eq!(original, captured);
    assert_eq!(off_calls, on_calls);
    assert_eq!(off_calls, (1,0));
    assert_eq!(capture.contacts.len(),1);
    assert_eq!(capture.contacts[0].range_provenance, SafetyRangeProvenance::ProvidedUnknownBound);
    assert_eq!(capture.contacts[0].contact.identity,None);
    assert_eq!(capture.discs[0].radius,1220.+32.+14.+32.);
    let mut unbounded = SafetyThreatScan::new(None,SafetyBoundProvenance::ExplicitCallerArgument);
    assert!(matches!(builder_work::scan_threats_with_capture(&s,14.,None,Some(&mut unbounded)).unwrap(),ThreatScan::UnboundedUnknown));
    assert!(unbounded.unbounded_unknown);
    assert_eq!(unbounded.provided_unknown_reach,None);
    assert!(unbounded.discs.is_empty());
    assert_eq!(unbounded.contacts[0].range_provenance,SafetyRangeProvenance::UnboundedUnknown);
}

#[test]
fn construction_safety_capture_identified_profile_and_invalid_scan_preserve_original_result() {
    let (_, mut s)=fixture();
    s.contacts[0].identity=Some("armpw".into());s.contacts[0].visibility=Visibility::LineOfSight;
    let mut capture=SafetyThreatScan::new(None,SafetyBoundProvenance::ExplicitCallerArgument);
    let result=builder_work::scan_threats_with_capture(&s,14.,None,Some(&mut capture)).unwrap();
    assert!(matches!(result,ThreatScan::Discs(_)));
    assert_eq!(capture.contacts[0].range_provenance,SafetyRangeProvenance::IdentifiedActorProfile);
    assert_eq!(capture.contacts[0].resolved_range,Some(s.profiles["armpw"].range));
    assert!(crate::opening::scan_threats(&s,f32::NAN,Some(1220.)).is_err());
    assert!(builder_work::scan_threats_with_capture(&s,f32::NAN,Some(1220.),Some(&mut capture)).is_err());
}

#[test]
fn construction_safety_capture_each_original_short_circuit_executes_once() {
    let site=Point2::new(1000.,1000.);let builder=Point2::new(1400.,1000.);
    let at_site=ThreatDisc { center:site, radius:1. };
    let at_builder=ThreatDisc { center:builder, radius:1. };
    for (body, footprint, expected, checks) in [
        (vec![],vec![at_site],SafetyRefusalBranch::SiteFootprint,1),
        (vec![at_site],vec![],SafetyRefusalBranch::SiteCenter,2),
        (vec![at_builder],vec![],SafetyRefusalBranch::BuilderCenter,3),
        (vec![],vec![],SafetyRefusalBranch::NotReached,3),
    ] {
        builder_work::safety_test_calls(true);
        let off=security::construction_threat_sites_clear(&body,&footprint,site,builder,None);
        let off_calls=builder_work::safety_test_calls(true);
        let mut trace=ConstructionSafetyTrace::default();
        let on=security::construction_threat_sites_clear(&body,&footprint,site,builder,Some(&mut trace));
        let on_calls=builder_work::safety_test_calls(true);
        assert_eq!(off,on);assert_eq!(off_calls,on_calls);assert_eq!(on_calls,(0,checks));
        assert_eq!(trace.refusal_branch,expected);
    }
}

#[test]
fn construction_safety_capture_real_assessor_result_and_query_counts_are_exact_on_off() {
    let (h,s)=fixture();let mut trace=ConstructionSafetyTrace::default();
    let cfg=&h.economic.as_ref().unwrap().safety;
    builder_work::safety_test_calls(true);
    let off=crate::opening::assess_construction_site(&s,&h.siting.map,&h.siting.catalog,UnitId(1),"armrad",Point2::new(1552.,768.),BuildFacing::East,h.home,cfg,&[],&[]).unwrap();
    let off_calls=builder_work::safety_test_calls(true);
    let on=security::assess_construction_site_with_capture(&s,&h.siting.map,&h.siting.catalog,UnitId(1),"armrad",Point2::new(1552.,768.),BuildFacing::East,h.home,cfg,&[],&[],Some(&mut trace)).unwrap();
    let on_calls=builder_work::safety_test_calls(true);
    assert_eq!(serde_json::to_vec(&off).unwrap(),serde_json::to_vec(&on).unwrap());
    assert_eq!(off_calls,on_calls);assert_eq!(off_calls,(2,1));
    assert_eq!(on.status,crate::opening::ConstructionSiteStatus::UnsafeThreat);
    assert_eq!(trace.refusal_branch,SafetyRefusalBranch::SiteFootprint);
    assert_eq!(trace.builder_position,Some(Point2::new(1400.,768.)));
    assert_eq!(trace.actual_site,Some(Point2::new(1552.,768.)));
    assert_eq!(trace.body_scan.as_ref().unwrap().provided_unknown_reach,Some(1220.));
    assert_eq!(trace.site_scan.as_ref().unwrap().provided_unknown_reach,Some(1220.));
    let mut invalid=s.clone();invalid.contacts[0].position.x=f32::NAN;
    assert!(crate::opening::assess_construction_site(&invalid,&h.siting.map,&h.siting.catalog,UnitId(1),"armrad",Point2::new(1552.,768.),BuildFacing::East,h.home,cfg,&[],&[]).is_err());
    assert!(security::assess_construction_site_with_capture(&invalid,&h.siting.map,&h.siting.catalog,UnitId(1),"armrad",Point2::new(1552.,768.),BuildFacing::East,h.home,cfg,&[],&[],Some(&mut trace)).is_err());
}

#[test]
fn construction_safety_capture_bounds_invalid_values_and_pretty_charge_are_explicit() {
    let mut capture=ConstructionSafetyCapture::default();
    assert!(serde_json::to_value(&capture).unwrap().get("records").is_none());
    for i in 0..17 { capture.record_mandatory_refusal(Tick(i),JobId(i+1),UnitId(1),"armrad",crate::opening::ConstructionSiteStatus::UnsafeThreat,ConstructionSafetyTrace::default()); }
    assert_eq!(capture.records.len(),16);assert!(capture.truncated);assert_eq!(capture.dropped_records,1);
    assert!(capture.charged_record_bytes<=16*64*1024);
    for r in &capture.records {
        let data=serde_json::to_vec_pretty(r).unwrap();
        assert!(data.len()+32*data.split(|b|*b==b'\n').count()+2<=64*1024);
    }
    let mut invalid=ConstructionSafetyCapture::default();
    let trace=ConstructionSafetyTrace{body_radius:Some(f32::NAN),..Default::default()};
    invalid.record_monitor(Tick(1),UnitId(1),trace);
    assert_eq!(invalid.invalid_records,1);assert!(invalid.records.is_empty());
    let mut large=ConstructionSafetyCapture::default();
    let trace=ConstructionSafetyTrace{monitor_outcome:Some("x".repeat(128*1024)),..Default::default()};
    large.record_monitor(Tick(1),UnitId(1),trace);
    assert_eq!(large.oversized_records,1);assert!(large.records.is_empty());
}

#[test]
fn construction_safety_capture_contact_disc_string_caps_do_not_change_original_scans() {
    let (_,mut s)=fixture();let c=s.contacts[0].clone();
    s.contacts=(0..17).map(|i|{let mut c=c.clone();c.id=UnitId(1000+i);c}).collect();
    s.contacts[0].identity=Some("x".repeat(129));
    let mut scan=SafetyThreatScan::new(Some(1220.),SafetyBoundProvenance::ExplicitCallerArgument);
    let out=builder_work::scan_threats_with_capture(&s,14.,Some(1220.),Some(&mut scan)).unwrap();
    assert!(matches!(out,ThreatScan::Discs(ref d) if d.len()==17));
    assert_eq!(scan.contacts.len(),16);assert_eq!(scan.discs.len(),16);
    assert_eq!(scan.contacts_omitted,1);assert_eq!(scan.discs_omitted,1);assert_eq!(scan.strings_omitted,1);
    let mut cap=ConstructionSafetyCapture::default();let trace=ConstructionSafetyTrace{body_scan:Some(scan),..Default::default()};
    cap.record_mandatory_refusal(Tick(1),JobId(1),UnitId(1),"armrad",crate::opening::ConstructionSiteStatus::UnsafeThreat,trace);
    assert!(cap.truncated);assert_eq!(cap.contacts_omitted,1);assert_eq!(cap.discs_omitted,1);assert_eq!(cap.strings_omitted,1);
}

#[test]
fn construction_safety_capture_monitor_unbounded_and_untested_goals_stay_distinct() {
    let (_,s)=fixture();
    let mut trace=ConstructionSafetyTrace { goals_not_evaluated:5,..Default::default() };
    trace.body_scan=Some(SafetyThreatScan::new(None,SafetyBoundProvenance::ExplicitCallerArgument));
    builder_work::scan_threats_with_capture(&s,14.,None,trace.body_scan.as_mut()).unwrap();
    trace.monitor_outcome=Some("scan_unbounded".into());trace.disc_provenance=Some(SafetyDiscProvenance::ActorScan);
    let mut cap=ConstructionSafetyCapture::default();cap.record_monitor(Tick(1),UnitId(1),trace);
    assert!(cap.records[0].trace.goals.is_empty());assert_eq!(cap.records[0].trace.goals_not_evaluated,5);
    let mut risk=ConstructionSafetyTrace { goals_not_evaluated:5,..Default::default() };
    risk.copy_escape_discs(&[ThreatDisc {center:Point2::new(2.,3.),radius:4.}],SafetyDiscProvenance::RiskRuntimeCopy);
    risk.goal(0,Point2::new(4.,5.),false);
    assert_eq!(risk.goals[0].route_found,None);
    risk.goal(1,Point2::new(6.,7.),true);risk.route_result(true,Some(Point2::new(8.,9.)));
    assert_eq!(risk.goals_not_evaluated,3);assert_eq!(risk.goals[1].selection,"selected");
    assert!(risk.body_scan.is_none());assert_eq!(risk.disc_provenance,Some(SafetyDiscProvenance::RiskRuntimeCopy));
}

struct CaptureDriver { host: OpeningHost, snapshot: ActorSnapshot, monitor: bool }
impl Strategy for CaptureDriver {
    fn update(&mut self,_: &StrategyObservation,emitter: &mut ActionEmitter) {
        let mut issued=vec![];
        if self.monitor { self.host.monitor_construction_safety(&self.snapshot,emitter,&mut issued).unwrap(); }
        else {
            let mut step=self.host.plans[0].clone();step.definition="armrad".into();step.position=Point2::new(1552.,768.);
            assert!(!self.host.admit_construction(&self.snapshot,0,UnitId(1),&step,emitter,&mut issued).unwrap());
        }
    }
}
fn original_state(h: &OpeningHost)->Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"jobs":h.job_results(),"plans":h.plans,"economic":h.economic_decisions,
      "investment":h.investment.decisions,"submitted":h.submitted,"retreating":h.retreating,"assignments":h.assignments,
      "used":h.ledger.used(AuthorizationId(1))})).unwrap()
}
#[test]
fn construction_safety_capture_actual_host_refusal_monitor_commands_and_state_match_off() {
    for monitor in [false,true] {
        let mut states=vec![];let mut outputs=vec![];let mut calls=vec![];
        for enabled in [false,true] {
            let (mut h,mut s)=fixture();h.construction_safety=enabled.then(ConstructionSafetyCapture::default);
            if monitor { h.submitted.clear();s.tick=Tick(4500);s.units.retain(|u|u.id==UnitId(1)); }
            let mut controller=StrategyController::new(0,StrategyCadence::EVERY_TICK,CaptureDriver{host:h,snapshot:s.clone(),monitor});
            let observation=StrategyObservation {tick:s.tick.0,side:0,map_size:Vec2::new(s.map_size.x,s.map_size.z),metal:Default::default(),energy:Default::default(),entities:vec![],fire_intents:vec![],resource_sites:vec![]};
            builder_work::safety_test_calls(true);
            let actions=controller.poll(&observation);calls.push(builder_work::safety_test_calls(true));
            outputs.push(format!("{actions:?}"));let h=&controller.strategy().host;states.push(original_state(h));
            if enabled {
                let cap=h.construction_safety.as_ref().unwrap();assert_eq!(cap.records.len(),1);assert!(!cap.truncated);
                if monitor { assert_eq!(cap.records[0].trace.goals.len(),5);assert_eq!(cap.records[0].trace.goals_not_evaluated,0); }
                else { assert_eq!(cap.records[0].trace.refusal_branch,SafetyRefusalBranch::SiteFootprint); }
            } else { assert!(h.construction_safety.is_none()); }
        }
        assert_eq!(states[0],states[1]);assert_eq!(outputs[0],outputs[1]);assert_eq!(calls[0],calls[1]);
    }
}

#[test]
fn construction_safety_capture_monitor_nonattempt_and_dedup_counters_are_actual() {
    for threatened in [false,true] {
        let (mut h,mut s)=fixture();h.construction_safety=Some(ConstructionSafetyCapture::default());
        h.submitted.clear();s.units.retain(|u|u.id==UnitId(1));
        if !threatened { s.contacts.clear(); }
        let mut controller=StrategyController::new(0,StrategyCadence::EVERY_TICK,CaptureDriver{host:h,snapshot:s.clone(),monitor:true});
        let mut observation=StrategyObservation {tick:s.tick.0,side:0,map_size:Vec2::new(s.map_size.x,s.map_size.z),metal:Default::default(),energy:Default::default(),entities:vec![],fire_intents:vec![],resource_sites:vec![]};
        assert!(controller.poll(&observation).is_empty());
        let capture=controller.strategy().host.construction_safety.as_ref().unwrap();
        assert_eq!(capture.monitor_unsubmitted_prefix_passes,1);
        assert_eq!(capture.monitor_unsubmitted_prefix_attempts,u64::from(threatened));
        assert_eq!(capture.records.len(),usize::from(threatened));
        observation.tick+=15;controller.strategy_mut().snapshot.tick=Tick(observation.tick);
        assert!(controller.poll(&observation).is_empty());
        let capture=controller.strategy().host.construction_safety.as_ref().unwrap();
        assert_eq!(capture.monitor_unsubmitted_prefix_passes,2);
        assert_eq!(capture.monitor_unsubmitted_prefix_attempts,2*u64::from(threatened));
        assert_eq!(capture.records.len(),usize::from(threatened),"only the first actual monitor attempt is retained");
        assert!(!capture.truncated);
    }
}
