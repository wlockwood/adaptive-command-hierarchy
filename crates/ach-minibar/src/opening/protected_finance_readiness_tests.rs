// Source-conditional finance and observer-loss controls; no native rollout.
// Explicit supplied paid-history/current-state premises, NOT native reachability.
// All final offers, category caps, parent admission and quote feedback below are
// produced by ordinary prepare_opening/OpeningHost methods, never authored.

fn protected_finance_add(h: &OpeningHost, s: &mut ActorSnapshot, id: UnitId, name: &str, position: Point2) {
    let d = h.siting.catalog.get_by_name(name).unwrap().1;
    s.units.push(OwnUnit {
        id, definition:name.into(), position, health:d.health, max_health:d.health,
        active:true, role:crate::observation::role(d), range:s.profiles[name].range,
        speed:d.movement.max_speed,
    });
    if let Some(class)=&d.strategic.movement_class {s.own_movement_classes.insert(id,class.clone());}
    s.own_sight_ranges.insert(id,d.strategic.sight_distance.unwrap_or(0.));
    s.own_kinematics.insert(id,OwnKinematics {
        heading:minibar::BuildFacing::East.heading(),realized_velocity:None,
    });
}

fn protected_finance_history(h: &mut OpeningHost, s: &mut ActorSnapshot, index:usize) {
    let step=h.plans[index].clone();
    let id=JobId(1+index as u64);
    let frame=UnitId(100+index as u64);
    let cost=s.profiles[&step.definition].cost;
    h.ledger.reserve(ReservationRequest {
        id:ReservationId(id.0),authorization:AuthorizationId(1),owner:ControllerId(3),amount:cost,
    },Tick(0)).unwrap();
    h.ledger.commit(ReservationId(id.0),Tick(0)).unwrap();
    h.ledger.record_spend(ReservationId(id.0),cost).unwrap();
    h.reservations.insert(id,ReservationId(id.0));
    h.submitted.insert(index);
    let producer=if step.kind==OpeningStepKind::Produce {
        // This source program has exact source Lab positions for both producers.
        let p=h.plans[..index].iter().position(|p|
            p.definition=="armlab" && p.position==step.position).unwrap();
        UnitId(100+p as u64)
    } else {UnitId(1)};
    let submission=ConstructionSubmission {
        job:id,builder:producer,definition:step.definition.clone(),deadline:h.limit,
        proposal:ProposalId(id.0),sequence:id.0,tick:Tick(0),
    };
    if step.kind==OpeningStepKind::Produce {h.bridge.register_production(submission).unwrap();}
    else {h.bridge.register(submission).unwrap();}
    let project=ach_core::opening::ConstructionId(id.0);
    for (tick,event) in [
        (1,E::Accepted),(2,E::Ordered{project}),(3,E::Placed{project,frame}),
        (4,E::Progress{project,progress:1.,spent:cost}),
    ] {h.bridge.record(id,Tick(tick),event).unwrap();}
    if step.kind==OpeningStepKind::Produce {
        h.bridge.ingest(Tick(5),&[minibar::WorldEvent::FactoryReleased {
            factory:minibar::EntityId::from_raw(producer.0),entity:minibar::EntityId::from_raw(frame.0),
        }]).unwrap();
    } else {h.bridge.record(id,Tick(5),E::Completed{project,frame}).unwrap();}
    h.bridge.record(id,Tick(6),E::Activated{frame}).unwrap();
    let position=if step.kind==OpeningStepKind::Produce {
        Point2::new(1400.+(index-8) as f32*64.,1000.)
    } else {step.position};
    protected_finance_add(h,s,frame,&step.definition,position);
}

fn protected_finance_fixture(full:bool) -> (OpeningHost,ActorSnapshot) {
    let path=Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/protected_finance_conditional/opening.json");
    let mut cfg:OpeningConfig=serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg.resolve_paths(path.parent().unwrap());
    let prepared=crate::opening::prepare_opening(&cfg).unwrap();
    assert_eq!(prepared.preview().sides[0].host_jobs.len(),12);
    let siting=Arc::new(crate::opening::DefenseSiting::new(prepared.map.clone(),prepared.catalog.clone()));
    let capabilities=Arc::new(prepared.catalog.definitions().iter().map(|d|(
        d.name.clone(),ach_core::opening::ConstructionCapability {
            build_distance:d.strategic.build_distance,
            footprint:[d.strategic.footprint[0] as u32,d.strategic.footprint[1] as u32],
            extracts_metal:d.strategic.extracts_metal,extract_range:d.strategic.extract_range,
            upkeep:ResourceAmount::new(d.strategic.metal_upkeep.max(0.) as f64,d.strategic.energy_upkeep.max(0.) as f64),
        })).collect());
    let mut h=OpeningHost::from_prepared(0,&prepared.effective,capabilities,siting,
        &prepared.preview().sides[0],prepared.host_wind()).unwrap();
    // Source-conditional snapshot only: these supplied history ticks/stocks are
    // deliberately NOT presented as a cash-conserving native trajectory.
    let mut s=ActorSnapshot::empty(0,Tick(6300),Point2::new(prepared.map.width,prepared.map.depth));
    s.resources=ResourceAmount::new(50.,1000.);
    s.known_terrain=Some(crate::terrain_knowledge::from_compiled_map(&prepared.map).unwrap());
    for d in prepared.catalog.definitions() {s.profiles.insert(d.name.clone(),crate::observation::profile(d));}
    protected_finance_add(&h,&mut s,UnitId(1),"armcom",cfg.starts[0].position);
    for index in 0..if full {12} else {8} {protected_finance_history(&mut h,&mut s,index);}
    h.income=ResourceAmount::default();
    h.upkeep=ResourceAmount::default();
    h.capacity=cfg.total_starting_storage;
    for unit in &s.units {
        let d=h.siting.catalog.get_by_name(&unit.definition).unwrap().1;
        h.income=h.income.plus(ResourceAmount::new(d.strategic.metal_make as f64,
            d.strategic.energy_make as f64+(-d.strategic.energy_upkeep as f64).max(0.)));
        h.upkeep=h.upkeep.plus(ResourceAmount::new(d.strategic.metal_upkeep.max(0.) as f64,
            d.strategic.energy_upkeep.max(0.) as f64));
        if d.strategic.extracts_metal>0. {
            let node=h.siting.map.metal_nodes.iter().find(|n|
                unit.position==Point2::new(n.x,n.z)).unwrap();
            h.income.metal+=f64::from(d.strategic.extracts_metal)*f64::from(node.yield_value);
        }
        if unit.id!=UnitId(1) {h.capacity=h.capacity.plus(ResourceAmount::new(
            d.strategic.metal_storage as f64,d.strategic.energy_storage as f64));}
    }
    h.team.step(&s,&AdapterFeedback::default()).unwrap();
    h.operations.as_mut().unwrap().update(&mut h.team,&s).unwrap();
    h.refresh_strategic(&s).unwrap();
    (h,s)
}

#[test]
fn source_conditional_protected_finance_early_phase_actual_parent_can_fund_first_mex_without_transfer() {
    let (mut h,s)=protected_finance_fixture(false);
    let report=h.macro_planner.as_ref().unwrap().report();
    assert!(!report.bootstrap_ready);
    let proof=report.bootstrap_economy.as_ref().unwrap();
    assert!(proof.construction_ready);
    assert_eq!(proof.unreserved_cost,ResourceAmount::new(282.,3700.));
    assert_eq!(h.ledger.used(AuthorizationId(1)),ResourceAmount::new(1730.,3030.));
    let intent=report.current_intent.as_ref().expect("first typed parent refusal: no current intent");
    assert_eq!(intent.caps.economy.metal,188.,"actual early phase must have100% free Economy");
    assert_eq!(intent.caps.military.metal,0.);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s,false).unwrap();
    eprintln!("PROTECTED_FINANCE_EARLY parent={report:?} census={:?} book={:?}",h.investment.census,h.whole_job.input);
    let (&index,offer)=h.economic_steps.iter().next().expect("first typed source refusal: inspect actual PROTECTED_FINANCE_EARLY census");
    assert_eq!(offer.definition,"armmex");
    assert!(!h.whole_job_selected_transfer(&s,index));
    assert!(h.strategic_offer_allowed(&s,offer));
}

#[test]
fn source_conditional_protected_finance_full_phase_actual_banks_must_protect_real_fundable_pawn() {
    let (mut h,s)=protected_finance_fixture(true);
    let report=h.macro_planner.as_ref().unwrap().report();
    assert!(report.bootstrap_ready);
    assert_eq!(h.ledger.used(AuthorizationId(1)),ResourceAmount::new(2012.,6730.));
    let intent=report.current_intent.as_ref().expect("first typed parent refusal: no current intent");
    assert_eq!(intent.caps.economy.metal,47.);
    assert_eq!(intent.caps.military.metal,141.);
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s,false).unwrap();
    eprintln!("PROTECTED_FINANCE_FULL parent={report:?} census={:?} unknown={:?} book={:?}",
        h.investment.census,h.whole_job.economic_unknown,h.whole_job.input);
    let input=h.whole_job.input.as_ref().expect("first typed refusal: no current source bank");
    assert!(input.feedback.iter().all(|f|f.complete),"first typed completeness refusal: see PROTECTED_FINANCE_FULL");
    let decision=ach_core::whole_job_allocation::prepare_quote_book(input).unwrap().recommend().unwrap();
    eprintln!("PROTECTED_FINANCE_FULL_DECISION={decision:?}");
    let transfer=decision.transfer.as_ref().expect("first typed allocation refusal: see PROTECTED_FINANCE_FULL_DECISION");
    assert_eq!(transfer.quote.key.definition,"armmex");
    assert_eq!(transfer.amount,ResourceAmount::new(3.,0.));
    let donor=transfer.protected_donor.as_ref().expect("first typed refusal: no current fundable donor quote");
    assert_eq!(donor.key.definition,"armpw");
    assert_eq!(donor.cost,ResourceAmount::new(54.,900.));
    assert!(input.caps.military.minus(input.charges.military).covers(donor.cost));
    assert!(decision.after.military.minus(input.charges.military).covers(donor.cost));
}

#[test]
fn source_conditional_protected_finance_missing_paid_observer_cannot_manufacture_complete_economy() {
    let (mut h,mut s)=protected_finance_fixture(true);
    let radar=UnitId(100);
    assert_eq!(s.own(radar).unwrap().definition,"armrad");
    let definition=h.siting.catalog.get_by_name("armrad").unwrap().1;
    let removed_income=ResourceAmount::new(definition.strategic.metal_make as f64,
        definition.strategic.energy_make as f64+(-definition.strategic.energy_upkeep as f64).max(0.));
    let removed_upkeep=ResourceAmount::new(definition.strategic.metal_upkeep.max(0.) as f64,
        definition.strategic.energy_upkeep.max(0.) as f64);
    let removed_capacity=ResourceAmount::new(definition.strategic.metal_storage as f64,
        definition.strategic.energy_storage as f64);
    // Real newer own-loss observation: no stale owned metadata, no same-tick
    // Team::step, no authored quote-knowledge or manual roster removal.
    s.tick=Tick(s.tick.0+90);
    // Historical construction completion/payment remains exact. This fixture
    // supplied direct bridge history, not a native BuildExecuted frame mapping;
    // an uncorrelated EntityDestroyed callback cannot prove a job transition.
    assert_eq!(h.bridge.job(JobId(1)).unwrap().state(),S::Completed);
    s.units.retain(|u|u.id!=radar);
    s.own_sight_ranges.remove(&radar);
    s.own_kinematics.remove(&radar);
    s.own_movement_classes.remove(&radar);
    s.own_ground_motion.remove(&radar);
    s.own_ground_updates.remove(&radar);
    s.own_static_occupancy.remove(&radar);
    h.income=h.income.minus(removed_income);
    h.upkeep=h.upkeep.minus(removed_upkeep);
    h.capacity=h.capacity.minus(removed_capacity);
    s.validate().unwrap();
    h.team.step(&s,&AdapterFeedback::default()).unwrap();
    assert!(h.team.roster().token(radar).is_none(),"ordinary Team synchronization retires lost observer token");
    h.operations.as_mut().unwrap().update(&mut h.team,&s).unwrap();
    h.refresh_strategic(&s).unwrap();
    h.begin_whole_job_frame(&s).unwrap();
    h.append_economic_work(&s,false).unwrap();
    eprintln!("PROTECTED_FINANCE_OBSERVER_NEGATIVE unknown={:?} census={:?}",h.whole_job.economic_unknown,h.investment.census);
    let input=h.whole_job.input.as_ref().expect("typed parent refusal may precede quote collection after observer loss");
    assert!(!input.feedback[0].complete);
}
