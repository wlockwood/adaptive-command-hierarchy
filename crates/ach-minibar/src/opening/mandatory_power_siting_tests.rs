//! Pure DTO/config controls. Checked-in data only; no World or child process.
use super::*;

fn goal(definition: &str, radius: serde_json::Value) -> OpeningBuildStep {
    serde_json::from_value(serde_json::json!({
        "kind":"build", "definition":definition, "position":{"x":512.,"z":512.},
        "facing":"east", "deadline_ticks":6000, "producer_definition":"armcom",
        "after":[], "siting":{"safe_power":{"max_displacement":radius}}
    })).expect("explicit bounded SafePower must deserialize")
}
fn config(step: OpeningBuildStep) -> OpeningConfig {
    let mut c: OpeningConfig = serde_json::from_str(include_str!(
        "../../../../examples/bar-opening/expansion/open-rolling.json"
    )).unwrap();
    c.adaptive_energy = None;
    c.plans[0] = vec![step];
    c
}

#[test]
fn safe_power_dto_round_trips_explicit_goal() {
    let step = goal("armsolar", serde_json::json!(384.));
    let wire = serde_json::to_value(&step).unwrap();
    assert_eq!(wire["siting"], serde_json::json!({"safe_power":{"max_displacement":384.}}));
    assert!(config(step).validate().is_ok());
}
#[test]
fn safe_power_legacy_policy_wire_is_exact() {
    for name in ["coverage", "approach"] {
        let policy: OpeningSitePolicy = serde_json::from_value(serde_json::json!(name)).unwrap();
        assert_eq!(serde_json::to_value(policy).unwrap(), serde_json::json!(name));
    }
    let c: OpeningConfig = serde_json::from_str(include_str!(
        "../../../../examples/bar-opening/expansion/open-rolling.json"
    )).unwrap();
    assert!(c.plans.iter().flatten().all(|s| s.siting.is_none()));
}
#[test]
fn safe_power_radius_is_finite_positive_and_bounded() {
    for radius in [0., -1., 512.01] {
        assert!(config(goal("armsolar", serde_json::json!(radius))).validate().is_err());
    }
    assert!(config(goal("armsolar", serde_json::json!(512.))).validate().is_ok());
}
#[test]
fn safe_power_rejects_non_power_and_production() {
    for name in ["armmex", "armlab", "armllt", "armpw"] {
        assert!(config(goal(name, serde_json::json!(384.))).validate().is_err());
    }
    let mut step = goal("armsolar", serde_json::json!(384.));
    step.kind = OpeningStepKind::Produce;
    assert!(config(step).validate().is_err());
}
#[test]
fn safe_power_rejects_legacy_energy_materializer() {
    let mut c = config(goal("armsolar", serde_json::json!(384.)));
    let old: OpeningConfig = serde_json::from_str(include_str!(
        "../../../../examples/bar-opening/expansion/open-rolling.json"
    )).unwrap();
    c.adaptive_energy = old.adaptive_energy;
    assert!(c.validate().is_err(), "materializer must not silently erase the explicit goal");
}
#[test]
fn safe_power_wind_never_inherits_permission_from_none() {
    assert!(config(goal("armwin", serde_json::json!(384.))).validate().is_err(),
        "SafePower Wind requires a separately validated source wind contract");
}
#[test]
fn safe_power_rejects_unknown_goal_payload_fields() {
    let value = serde_json::json!({"safe_power":{"max_displacement":384.,"ignore_threat":true}});
    assert!(serde_json::from_value::<OpeningSitePolicy>(value).is_err());
}

fn runtime_step() -> OpeningBuildStep {goal("armsolar",serde_json::json!(384.))}
fn begin(r:&mut mandatory_power_siting::Runtime,tick:u64,builder:u64,epoch:u64)->bool {
    r.begin(0,UnitId(builder),epoch,Tick(tick),&runtime_step(),Point2::new(100.,512.),Point2::new(200.,512.),Tick(9000))
}
#[test]
fn safe_power_ledger_fixed_vocabulary_four_passes_no_rearm() {
    let mut r=mandatory_power_siting::Runtime::default();let mut seen=vec![];
    for tick in [0,30,60,90] {
        assert!(begin(&mut r,tick,1,1));
        while let Some(p)=r.next(0) {seen.push(p);r.clear(0);}
        assert!(!begin(&mut r,tick,1,1));
    }
    assert_eq!(seen.len(),25);
    assert!(seen.iter().all(|p|p.distance(Point2::new(512.,512.))<=384.01));
    assert!(!begin(&mut r,120,1,1));assert!(!begin(&mut r,180,1,1));
}
#[test]
fn safe_power_ledger_identity_deadline_and_backwards_tick_spend() {
    for (tick,builder,epoch) in [(30,2,1),(30,1,2),(1800,1,1)] {
        let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,0,1,1));
        assert!(!begin(&mut r,tick,builder,epoch));assert!(!begin(&mut r,1830,1,1));
    }
    let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,30,1,1));
    assert!(!begin(&mut r,0,1,1));assert!(!begin(&mut r,60,1,1));
}
#[test]
fn safe_power_revalidation_counts_against_total_and_freezes_nomination() {
    let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,0,1,1));
    let p=r.next(0).unwrap();r.select(0,p);
    for tick in (30..1800).step_by(30) {
        assert!(begin(&mut r,tick,1,1));assert_eq!(r.next(0),Some(p));assert_eq!(r.next(0),None);r.select(0,p);
    }
    assert!(!begin(&mut r,1800,1,1));
    // Sixty lifetime passes are a tighter bound than64 on this trace.
    r.record_stop(0,Tick(1800),JobId(1));
    assert_eq!(r.report.records.last().unwrap().assessment_charges,60);
    assert!(r.report.records.last().unwrap().spent);
}
#[test]
fn safe_power_report_checks_capacity_before_copy_and_has_small_fixed_wire() {
    let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,0,1,1));
    for _ in 0..257 {r.record(0,Tick(u64::MAX),JobId(u64::MAX),Point2::new(f32::MAX,f32::MAX),Some(crate::opening::ConstructionSiteStatus::NeedsReposition),true,false);}
    assert_eq!(r.report.records.len(),256);assert_eq!(r.report.dropped_records,1);
    for row in &r.report.records {
        let b=serde_json::to_vec_pretty(row).unwrap();
        assert!(b.len()+32*b.split(|c|*c==b'\n').count()+2<=2048);
    }
}
#[test]
fn safe_power_explicit_wind_contract_reuses_original_preparation_without_materializing() {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut c=config(goal("armwin",serde_json::json!(384.)));
    let mut value=serde_json::to_value(&c.plans[0][0]).unwrap();
    value["siting"]["safe_power"]["wind_contract_path"]=serde_json::json!("../wind-inputs/wind-contract.json");
    c.plans[0][0]=serde_json::from_value(value).unwrap();
    c.plans[1].clear();c.continued_production=false;c.resolve_paths(&root);
    assert!(c.validate().is_ok());
    let p=crate::opening::prepare_opening(&c).unwrap();
    assert!(p.preview().wind.contract_applied);
    assert_eq!(p.preview().wind.world_output,p.preview().wind.host_expected_output as f64);
    assert!(p.preview().sides[0].energy.is_none());
    assert_eq!(serde_json::to_value(&p.preview().sides[0].bootstrap_jobs).unwrap(),serde_json::to_value(&c.plans[0]).unwrap());
    // Same public accessor used by both real CLI copy/manifest consumers.
    // No World: retained-copy admission must refuse missing or changed Wind.
    let dir=std::env::temp_dir().join(format!("ach-safe-power-wind-copies-{}",std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&c.catalog_path,dir.join("catalog.json")).unwrap();
    std::fs::copy(&c.map_path,dir.join("map.json")).unwrap();
    assert!(p.preview().inputs.verify_copies(&dir).is_err());
    std::fs::copy(c.wind_contract_path().unwrap(),dir.join("wind-contract.json")).unwrap();
    p.preview().inputs.verify_copies(&dir).unwrap();
    std::fs::write(dir.join("wind-contract.json"),b"changed").unwrap();
    assert!(p.preview().inputs.verify_copies(&dir).unwrap_err().to_string().contains("frozen wind-contract.json differs"));
    let mut map:serde_json::Value=serde_json::from_slice(&std::fs::read(&c.map_path).unwrap()).unwrap();
    map["wind_min"]=serde_json::json!(0.);map["wind_max"]=serde_json::json!(0.);
    let mut cold=c.clone();cold.map_path=dir.join("cold-map.json");
    std::fs::write(&cold.map_path,serde_json::to_vec(&map).unwrap()).unwrap();
    assert!(crate::opening::prepare_opening(&cold).err().unwrap().to_string().contains("Wind refused"));
    for name in ["catalog.json","map.json","wind-contract.json","cold-map.json"] {std::fs::remove_file(dir.join(name)).unwrap();}
    std::fs::remove_dir(&dir).unwrap();
    let mut other=c.plans[0][0].clone();let mut value=serde_json::to_value(&other).unwrap();
    value["siting"]["safe_power"]["wind_contract_path"]=serde_json::json!("different-contract.json");
    other=serde_json::from_value(value).unwrap();other.after=Some(vec![]);c.plans[0].push(other);
    assert!(c.validate().is_err());
}


// Synthetic current public facts, original Host/controller; no World or native history.
fn power_host(enabled:bool)->(OpeningHost,ActorSnapshot) {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/bar-opening/expansion");
    let mut step=goal("armsolar",serde_json::json!(384.));step.position=Point2::new(1552.,768.);
    if !enabled {step.siting=None;}
    let mut c=config(step);c.starts[0].position=Point2::new(1300.,900.);
    c.plans[1].clear();c.continued_production=false;c.builder_scheduling=Default::default();
    c.resolve_paths(&root);
    let prepared=crate::opening::prepare_opening(&c).unwrap();
    let siting=Arc::new(crate::opening::DefenseSiting::new(prepared.map.clone(),prepared.catalog.clone()));
    let capabilities=Arc::new(prepared.catalog.definitions().iter().map(|d|(d.name.clone(),
        ach_core::opening::ConstructionCapability {build_distance:d.strategic.build_distance,
            footprint:[d.strategic.footprint[0] as u32,d.strategic.footprint[1] as u32],
            extracts_metal:d.strategic.extracts_metal,extract_range:d.strategic.extract_range,
            upkeep:ResourceAmount::new(d.strategic.metal_upkeep.max(0.) as f64,d.strategic.energy_upkeep.max(0.) as f64)})).collect());
    let h=OpeningHost::from_prepared(0,&prepared.effective,capabilities,siting,&prepared.preview().sides[0],prepared.host_wind()).unwrap();
    let mut s=ActorSnapshot::empty(0,Tick(30),c.map_size);s.resources=ResourceAmount::new(1000.,1000.);
    s.known_terrain=Some(crate::terrain_knowledge::from_compiled_map(&prepared.map).unwrap());
    for d in prepared.catalog.definitions() {s.profiles.insert(d.name.clone(),crate::observation::profile(d));}
    let d=prepared.catalog.get_by_name("armcom").unwrap().1;
    s.units.push(OwnUnit{id:UnitId(1),definition:"armcom".into(),position:c.starts[0].position,
        health:d.health,max_health:d.health,active:true,role:UnitRole::Builder,range:0.,speed:d.movement.max_speed});
    s.own_sight_ranges.insert(UnitId(1),d.strategic.sight_distance.unwrap());
    s.own_movement_classes.insert(UnitId(1),d.strategic.movement_class.clone().unwrap());
    s.validate().unwrap();(h,s)
}
struct PowerDriver {host:Option<OpeningHost>}
impl Strategy for PowerDriver {
    fn update(&mut self,obs:&StrategyObservation,emitter:&mut ActionEmitter) {
        self.host.as_mut().unwrap().update(obs,emitter);
    }
}
fn power_poll(mut h:OpeningHost,s:ActorSnapshot)->(OpeningHost,Vec<minibar::QueuedAction>) {
    let obs=StrategyObservation{tick:s.tick.0,side:0,map_size:Vec2::new(s.map_size.x,s.map_size.z),
        metal:minibar::ResourceObservation{stored:s.resources.metal,capacity:1000.,income_per_second:0.,expense_per_second:0.},
        energy:minibar::ResourceObservation{stored:s.resources.energy,capacity:1000.,income_per_second:0.,expense_per_second:0.},
        entities:vec![],fire_intents:vec![],resource_sites:vec![]};
    h.snapshot=Some(s);
    let mut c=StrategyController::new(0,StrategyCadence::EVERY_TICK,PowerDriver{host:Some(h)});
    let actions=c.poll(&obs);assert!(c.strategy().host.as_ref().unwrap().error.is_none(),"{:?}",c.strategy().host.as_ref().unwrap().error);
    (c.strategy_mut().host.take().unwrap(),actions)
}
fn build_count(actions:&[minibar::QueuedAction])->usize {
    actions.iter().filter(|a|matches!(&a.action,minibar::strategy::StrategyAction::Build{..})).count()
}
#[test]
fn safe_power_actual_host_unsafe_fixed_site_has_safe_alternate_original_admission() {
    let mut results=vec![];
    for enabled in [false,true] {
        let (h,mut s)=power_host(enabled);
        s.contacts.push(Contact{id:UnitId(70001),position:Point2::new(2800.,768.),identity:None,
            health_fraction:None,visibility:Visibility::Radar,age_seconds:0.,position_error:32.});
        let result=crate::opening::assess_construction_site(&s,&h.siting.map,&h.siting.catalog,UnitId(1),"armsolar",
            Point2::new(1552.,768.),BuildFacing::East,h.home,&h.economic.as_ref().unwrap().safety,&[],&[]).unwrap();
        assert_eq!(result.status,crate::opening::ConstructionSiteStatus::UnsafeThreat);
        let (h,actions)=power_poll(h,s.clone());
        if enabled {
            assert_eq!(build_count(&actions),1,"{actions:?}; {:?}",h.safe_power_siting.as_ref().unwrap().report);
            let selected=h.sites[&JobId(1)].0;assert_ne!(selected,Point2::new(1552.,768.));
            let result=crate::opening::assess_construction_site(&s,&h.siting.map,&h.siting.catalog,UnitId(1),"armsolar",
                selected,BuildFacing::East,h.home,&h.economic.as_ref().unwrap().safety,&[],&[]).unwrap();
            assert!(result.dispatchable());
            assert_eq!(h.bridge.job(JobId(1)).unwrap().definition(),"armsolar");
            assert_eq!(h.ledger.used(AuthorizationId(1)),s.profiles["armsolar"].cost);
            assert_eq!(h.reservations_for(None)[0].position,selected);
        } else {assert_eq!(build_count(&actions),0);assert!(h.safe_power_siting.is_none());}
        results.push(h.plans[0].position);
    }
    assert_eq!(results,[Point2::new(1552.,768.);2]);
}

#[test]
fn safe_power_captures_preferred_footprint_after_an_earlier_unsafe_candidate() {
    struct RefusalDriver {
        host: OpeningHost,
        snapshot: ActorSnapshot,
        step: OpeningBuildStep,
    }
    impl Strategy for RefusalDriver {
        fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
            assert!(!self.host.admit_construction(
                &self.snapshot, 0, UnitId(1), &self.step, emitter, &mut Vec::new(),
            ).unwrap());
        }
    }
    let (mut h, mut s) = power_host(true);
    h.construction_safety = Some(Default::default());
    let step = h.plans[0].clone();
    s.contacts.push(Contact {
        id: UnitId(70001),
        position: Point2::new(2800., 768.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 32.,
    });
    let preferred = step.position;
    h.last_site_status.insert(0, crate::opening::ConstructionSiteStatus::UnsafeThreat);
    let obs = StrategyObservation { tick: s.tick.0, side: 0,
        map_size: Vec2::new(s.map_size.x, s.map_size.z),
        metal: minibar::ResourceObservation { stored: s.resources.metal, capacity: 1000., income_per_second: 0., expense_per_second: 0. },
        energy: minibar::ResourceObservation { stored: s.resources.energy, capacity: 1000., income_per_second: 0., expense_per_second: 0. },
        entities: vec![], fire_intents: vec![], resource_sites: vec![],
    };
    let mut controller = StrategyController::new(0, StrategyCadence::EVERY_TICK,
        RefusalDriver { host: h, snapshot: s, step });
    assert!(controller.poll(&obs).is_empty());
    let capture = controller.strategy().host.construction_safety.as_ref().unwrap();
    assert!(capture.records.iter().any(|row| row.job == Some(JobId(1))
        && row.trace.requested_site == Some(preferred)
        && row.trace.refusal_branch == crate::opening::SafetyRefusalBranch::SiteFootprint));
}
#[test]
fn safe_power_actual_host_full_union_and_unsafe_builder_never_build() {
    for enemy in [Point2::new(1300.,900.),Point2::new(25.,900.)] {
        let (h,mut s)=power_host(true);
        s.contacts.push(Contact{id:UnitId(70001),position:enemy,identity:None,health_fraction:None,
            visibility:Visibility::Radar,age_seconds:0.,position_error:32.});
        let (h,actions)=power_poll(h,s);assert_eq!(build_count(&actions),0);
        assert!(h.bridge.jobs().next().is_none());assert_eq!(h.ledger.used(AuthorizationId(1)),ResourceAmount::default());
    }
}
#[test]
fn safe_power_actual_host_source_cash_and_lifetime_cost_are_not_waived() {
    let (mut h,mut s)=power_host(true);s.resources=ResourceAmount::default();
    let (next,actions)=power_poll(h,s);h=next;assert_eq!(build_count(&actions),0);assert!(h.bridge.jobs().next().is_none());
    let (mut h,s)=power_host(true);h.ledger_limit=ResourceAmount::new(1.,1.);
    h.ledger=BudgetLedger::default();h.ledger.grant(Authorization{id:AuthorizationId(1),limit:h.ledger_limit,expires:h.limit}).unwrap();
    let (h,actions)=power_poll(h,s);assert_eq!(build_count(&actions),0);
    assert!(h.safe_power_siting.as_ref().unwrap().report.records.is_empty());
}

#[test]
fn safe_power_64_total_includes_rejected_candidates_and_selected_rechecks() {
    let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,0,1,1));
    for _ in 0..7 {assert!(r.next(0).is_some());r.clear(0);}
    let p=r.next(0).unwrap();r.select(0,p);
    for tick in (30..=1680).step_by(30) {assert!(begin(&mut r,tick,1,1));assert_eq!(r.next(0),Some(p));r.select(0,p);}
    assert!(!begin(&mut r,1710,1,1));r.record_stop(0,Tick(1710),JobId(1));
    assert_eq!(r.report.records.last().unwrap().assessment_charges,64);
    assert!(r.report.records.last().unwrap().spent);assert!(!begin(&mut r,1740,1,1));
}
#[test]
fn safe_power_selected_site_is_reassessed_without_nomination_reset() {
    let mut r=mandatory_power_siting::Runtime::default();assert!(begin(&mut r,0,1,1));
    let p=r.next(0).unwrap();r.select(0,p);assert!(!begin(&mut r,0,1,1));
    assert!(begin(&mut r,30,1,1));assert_eq!(r.next(0),Some(p));r.clear(0);
    assert!(!begin(&mut r,30,1,1));assert!(begin(&mut r,60,1,1));
    assert_ne!(r.next(0),Some(p));
    r.record(0,Tick(60),JobId(1),p,None,false,false);
    assert_eq!(r.report.records[0].assessment_charges,3);assert_eq!(r.report.records[0].passes,2);
}

#[test]
fn safe_power_none_has_no_runtime_report_and_legacy_actions_repeat_exactly() {
    let mut outputs=vec![];
    for _ in 0..2 {
        let (h,s)=power_host(false);
        assert!(h.safe_power_siting.is_none());
        crate::opening::builder_work::safety_test_calls(true);
        let (h,actions)=power_poll(h,s);
        let calls=crate::opening::builder_work::safety_test_calls(true);
        assert_eq!(build_count(&actions),1);
        assert!(h.safe_power_siting.is_none());
        outputs.push((format!("{actions:?}"),calls,serde_json::to_vec(&h.job_results()).unwrap()));
    }
    assert_eq!(outputs[0],outputs[1]);
}

struct OwnershipLossDriver {host:Option<OpeningHost>,snapshot:ActorSnapshot,step:OpeningBuildStep}
impl Strategy for OwnershipLossDriver {
    fn update(&mut self,_:&StrategyObservation,emitter:&mut ActionEmitter) {
        let h=self.host.as_mut().unwrap();let mut issued=vec![];
        // A defensive direct entry under actual current missing-roster facts.
        // This is a source control, not a Native disappearance/reappearance trace.
        for _ in 0..2 {
            assert!(h.choose_safe_power(&self.snapshot,0,UnitId(1),&self.step,emitter,&mut issued).unwrap().is_none());
        }
        assert!(issued.is_empty());
    }
}
#[test]
fn safe_power_current_ownership_loss_records_one_stop_without_admission_or_rearm() {
    let (mut h,mut s)=power_host(true);h.team.step(&s,&AdapterFeedback::default()).unwrap();
    let token=h.team.roster().token(UnitId(1)).unwrap();assert_eq!(token.owner,ControllerId(3));
    let step=h.plans[0].clone();
    assert!(h.safe_power_siting.as_mut().unwrap().begin(0,UnitId(1),token.epoch,s.tick,&step,h.home,s.units[0].position,h.limit));
    s.tick=Tick(60);s.units.clear();s.own_sight_ranges.clear();s.own_movement_classes.clear();s.validate().unwrap();
    h.team.step(&s,&AdapterFeedback::default()).unwrap();assert!(h.team.roster().token(UnitId(1)).is_none());
    let mut c=StrategyController::new(0,StrategyCadence::EVERY_TICK,OwnershipLossDriver{host:Some(h),snapshot:s.clone(),step:step.clone()});
    crate::opening::builder_work::safety_test_calls(true);
    let actions=c.poll(&StrategyObservation{tick:60,side:0,map_size:Vec2::new(s.map_size.x,s.map_size.z),
        metal:Default::default(),energy:Default::default(),entities:vec![],fire_intents:vec![],resource_sites:vec![]});
    assert!(actions.is_empty());assert_eq!(crate::opening::builder_work::safety_test_calls(true),(0,0));
    let h=c.strategy_mut().host.as_mut().unwrap();let r=h.safe_power_siting.as_mut().unwrap();
    assert_eq!(r.report.records.len(),1);let row=&r.report.records[0];
    assert!(row.spent);assert!(!row.admission_attempted);assert!(!row.admitted);assert_eq!(row.assessment_charges,0);
    assert!(!r.begin(0,UnitId(1),token.epoch,Tick(90),&step,h.home,Point2::new(1300.,900.),h.limit));
    assert!(h.bridge.jobs().next().is_none());assert_eq!(h.ledger.used(AuthorizationId(1)),ResourceAmount::default());
}
