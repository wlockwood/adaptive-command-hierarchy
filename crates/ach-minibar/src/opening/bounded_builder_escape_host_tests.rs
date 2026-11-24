//! Portable current Host fixtures only; supplied poses are not native history.
use super::*;
use crate::opening::{bounded_builder_escape, ConstructionSafetyCapture, ThreatScan};

#[test]
fn bounded_builder_escape_configuration_is_optional_and_omitted_off() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/extractor_node_sites/opening.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let absent: OpeningConfig = serde_json::from_value(value.clone()).unwrap();
    let original_bytes = serde_json::to_vec(&absent).unwrap();
    value["bounded_builder_escape"] = serde_json::json!(true);
    let enabled = serde_json::from_value::<OpeningConfig>(value.clone());
    assert!(enabled.is_ok(), "bounded escape option must parse: {enabled:?}");
    value["bounded_builder_escape"] = serde_json::json!(false);
    let off: OpeningConfig = serde_json::from_value(value).unwrap();
    assert_eq!(serde_json::to_vec(&off).unwrap(), original_bytes);
}

fn fixture(enabled: bool, old_goal_clear: bool) -> (OpeningHost, ActorSnapshot) {
    let (mut h, mut s) = investment_colegality_readiness_tests::fixture_prefix(
        false, true, false, false, true, false,
    );
    h.bounded_builder_escape = enabled.then(bounded_builder_escape::Runtime::default);
    h.construction_safety = Some(ConstructionSafetyCapture::default());
    h.submitted.clear();
    s.units.retain(|u| u.id == UnitId(1));
    // Keep the supplied observation internally complete after removing prefix units.
    s.own_sight_ranges.retain(|id,_| *id == UnitId(1));
    s.own_movement_classes.retain(|id,_| *id == UnitId(1));
    s.own_kinematics.retain(|id,_| *id == UnitId(1));
    s.own_ground_motion.retain(|id,_| *id == UnitId(1));
    s.own_ground_updates.retain(|id,_| *id == UnitId(1));
    s.own_static_occupancy.retain(|id,_| *id == UnitId(1));
    h.home = s.units[0].position;
    let radius = s.profiles[&s.units[0].definition].combat.radius;
    let reach = h.siting.catalog.definitions().iter().flat_map(|d| &d.weapons)
        .filter(|w| w.damage > 0.).map(|w| w.range).fold(0., f32::max);
    let disc_radius = reach + 32. + radius + 32.;
    s.contacts = vec![Contact {
        id: UnitId(70001),
        position: Point2::new(h.home.x + if old_goal_clear { disc_radius - 80. } else { disc_radius * 0.5 }, h.home.z),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 32.,
    }];
    s.validate().expect("synthetic monitor fixture must be a legal observation");
    (h, s)
}

struct Driver { h: Option<OpeningHost>, s: ActorSnapshot }
impl Strategy for Driver {
    fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
        self.h.as_mut().unwrap().monitor_construction_safety(&self.s, emitter, &mut vec![]).unwrap();
    }
}
fn poll(h: OpeningHost, s: ActorSnapshot) -> (OpeningHost, Vec<minibar::strategy::QueuedAction>) {
    let observation = StrategyObservation { tick:s.tick.0, side:s.side,
        map_size:Vec2::new(s.map_size.x,s.map_size.z),metal:Default::default(),energy:Default::default(),
        entities:vec![],fire_intents:vec![],resource_sites:vec![] };
    let mut controller = StrategyController::new(0, StrategyCadence::EVERY_TICK, Driver { h:Some(h), s });
    let actions = controller.poll(&observation);
    (controller.strategy_mut().h.take().unwrap(), actions)
}
fn moves(actions: &[minibar::strategy::QueuedAction]) -> Vec<Point2> {
    actions.iter().filter_map(|a| match &a.action {
        minibar::strategy::StrategyAction::Move { destination, .. } => Some(Point2::new(destination.x,destination.z)),
        _ => None,
    }).collect()
}

#[test]
fn bounded_builder_escape_host_off_stays_idle_and_on_routes_after_five_failures() {
    let mut results=vec![];
    for enabled in [false,true] {
        let (h,s)=fixture(enabled,false);
        let before=s.units[0].position;
        let (h,actions)=poll(h,s.clone());
        let trace=&h.construction_safety.as_ref().unwrap().records[0].trace;
        assert_eq!(trace.goals.len(),5);
        assert!(trace.goals.iter().all(|g| !g.endpoint_clear && g.route_found.is_none()));
        assert_eq!(trace.monitor_outcome.as_deref(),Some("goals_exhausted"));
        let destinations=moves(&actions);
        if enabled {
            assert_eq!(destinations.len(),1,"{actions:?}");
            assert_ne!(destinations[0],before);
            let ThreatScan::Discs(discs)=crate::opening::scan_threats(&s,s.profiles[&s.units[0].definition].combat.radius,Some(1220.)).unwrap() else {panic!()};
            assert!(bounded_builder_escape::escapes(&discs,before,destinations[0]));
            assert_eq!(h.bounded_builder_escape.as_ref().unwrap().usage(UnitId(1)).unwrap().2,1);
        } else { assert!(actions.is_empty());assert!(h.bounded_builder_escape.is_none()); }
        assert!(h.retreating.contains(&UnitId(1)));
        results.push((h.ledger.used(AuthorizationId(1)),h.job_results(),h.submitted));
    }
    assert_eq!(serde_json::to_vec(&results[0]).unwrap(),serde_json::to_vec(&results[1]).unwrap());
}

#[test]
fn bounded_builder_escape_host_old_success_is_exact_and_spends_no_extra_work() {
    let mut outputs=vec![];let mut queries=vec![];
    for enabled in [false,true] {
        let (h,s)=fixture(enabled,true);
        crate::opening::builder_work::safety_test_calls(true);
        let (h,actions)=poll(h,s);
        queries.push(crate::opening::builder_work::safety_test_calls(true));
        assert_eq!(moves(&actions).len(),1);
        if enabled {assert_eq!(h.bounded_builder_escape.as_ref().unwrap().len(),0);}
        outputs.push(format!("{actions:?}"));
    }
    assert_eq!(outputs[0],outputs[1]);assert_eq!(queries[0],queries[1]);
}

#[test]
fn bounded_builder_escape_host_missing_terrain_class_or_owner_never_moves() {
    for missing in ["terrain","class","owner"] {
        let (mut h,mut s)=fixture(true,false);
        match missing {
            "terrain"=>s.known_terrain=None,
            "class"=>s.own_movement_classes.clear(),
            _=>{h.team=OpeningHost::new(0,&{
                let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/extractor_node_sites/opening.json");
                let mut cfg:OpeningConfig=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                cfg.resolve_paths(path.parent().unwrap());cfg
            },Arc::new(BTreeMap::new()),h.siting.clone()).unwrap().team;}
        }
        let (_,actions)=poll(h,s);assert!(actions.is_empty(),"{missing}: {actions:?}");
    }
}

#[test]
fn bounded_builder_escape_host_actual_static_and_mobile_frame_body_guards_remain() {
    for (name,active) in [("armsolar",true),("armck",false)] {
        let (h,mut s)=fixture(true,false);
        let position=s.units[0].position;
        investment_colegality_readiness_tests::add_unit(&h,&mut s,UnitId(70002),name,position);
        s.units.last_mut().unwrap().active=active;
        let (_,actions)=poll(h,s);assert!(actions.is_empty(),"{name}: {actions:?}");
    }
}

#[test]
fn bounded_builder_escape_host_move_intent_never_clears_original_unsafe_site() {
    let (h,s)=fixture(true,false);
    let site=h.home;let original=s.units[0].position;
    let (h,actions)=poll(h,s.clone());assert_eq!(moves(&actions).len(),1);
    assert_eq!(s.units[0].position,original,"nomination must not alter observation");
    let mut supplied_clear_pose=s.clone();
    supplied_clear_pose.units[0].position=Point2::new(site.x-700.,site.z);
    let cfg=&h.economic.as_ref().unwrap().safety;
    let result=crate::opening::assess_construction_site(&supplied_clear_pose,&h.siting.map,&h.siting.catalog,
        UnitId(1),"armsolar",site,BuildFacing::East,h.home,cfg,&[],&[]).unwrap();
    assert_eq!(result.status,crate::opening::ConstructionSiteStatus::UnsafeThreat);
    assert!(!result.dispatchable());
}

#[test]
fn bounded_builder_escape_host_risk_discs_cannot_narrow_actor_union_or_truncate_it() {
    for risk_count in [1,64] {
        let (mut h,s)=fixture(true,false);
        // Explicit adversarial synthetic risk facts: smaller than the current
        // anonymous full-catalog actor disc, yet covering all five old goals.
        h.risk.discs.insert(UnitId(1),vec![crate::opening::ThreatDisc {center:h.home,radius:256.};risk_count]);
        let body=s.profiles[&s.units[0].definition].combat.radius;
        let ThreatScan::Discs(full)=crate::opening::scan_threats(&s,body,Some(1220.)).unwrap() else {panic!()};
        let (h,actions)=poll(h,s);
        let trace=&h.construction_safety.as_ref().unwrap().records[0].trace;
        assert_eq!(trace.disc_provenance,Some(crate::opening::SafetyDiscProvenance::RiskRuntimeCopy));
        assert_eq!(trace.monitor_outcome.as_deref(),Some("goals_exhausted"));
        if risk_count==1 {
            let destinations=moves(&actions);assert_eq!(destinations.len(),1);
            assert!(crate::opening::segment_clear(&full,destinations[0],destinations[0]),
                "risk-only endpoint must not replace the complete actor uncertainty union");
            assert!(h.bounded_builder_escape.as_ref().unwrap().usage(UnitId(1)).unwrap().1>0);
        } else {
            assert!(actions.is_empty(),"65 complete discs must refuse rather than truncate");
            assert_eq!(h.bounded_builder_escape.as_ref().unwrap().usage(UnitId(1)),Some((1,0,0)));
        }
    }
}
