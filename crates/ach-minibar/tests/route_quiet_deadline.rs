//! Source-only initial sensor/producer/cache screen. Never constructs World.
use ach_core::{*,static_footprint::{self,CircleBody,Orientation,PublicBlockerInput,StaticFootprint},terrain_route_policy::*};
use minibar::{sensors::{self,SensorUnit,Detection},Vec2};
use std::{collections::BTreeMap,path::Path,sync::Arc};

fn terrain_los(map:&TerrainKnowledge,from:Vec2,from_y:f32,to:Vec2,to_y:f32)->bool {
    let distance=from.distance(to);let spacing=(map.heights.step_x.min(map.heights.step_z)*0.5).max(0.5);
    let steps=(distance/spacing).ceil().max(1.) as u32;
    if steps>4096 {return false;}
    let Ok(service)=map.service() else{return false;};
    for step in 1..steps {
        let along=step as f32/steps as f32;
        let p=Point2::new(from.x+(to.x-from.x)*along,from.z+(to.z-from.z)*along);
        let Some(h)=service.elevation(p) else{return false;};
        if h>=from_y+(to_y-from_y)*along-1e-4 {return false;}
    }
    true
}

#[test]
fn quiet_initial_source_sight_full_shapes_actual_producer_cache_and_colegal_deadline() {
    let f:serde_json::Value=serde_json::from_str(include_str!("fixtures/route-quiet-source-v1.json")).unwrap();
    let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/route-quiet-catalog-v1.json");
    let terrain:TerrainKnowledge=serde_json::from_value(f["terrain"].clone()).unwrap();
    terrain.validate().unwrap();
    let spawns=f["spawns"].as_array().unwrap();let mut definitions=BTreeMap::new();let mut sensors=vec![];
    for (i,spawn) in spawns.iter().enumerate() {
        let name=spawn["definition"].as_str().unwrap();let d=minibar::catalog::load_unit(&path,name).unwrap();
        assert_eq!(d.strategic.energy_make,0.);assert_eq!(d.strategic.wind_generator,0.);assert_eq!(d.strategic.tidal_generator,0.);
        let p:Point2=serde_json::from_value(spawn["position"].clone()).unwrap();
        let ground=terrain.service().unwrap().elevation(p).unwrap();
        sensors.push(SensorUnit::from_definition(i as u64+1,spawn["side"].as_u64().unwrap() as u8,Vec2::new(p.x,p.z),ground,&d));
        definitions.insert(name.to_string(),d);
    }
    assert_eq!(minibar::WorldConfig::default().base_income,minibar::economy::Resources::ZERO);
    let mover=&definitions["armmanni"];let defender=&definitions["corcan"];
    assert_eq!(mover.movement.turn_rate,19.91);assert_eq!(mover.movement.max_speed,42.);
    assert!(defender.weapons.iter().filter(|w|w.damage>0.).all(|w|w.energy_cost>0.));
    assert!(mover.weapons.iter().filter(|w|w.damage>0.).all(|w|w.energy_cost>0.));
    let mut common_deadline=None;
    for pin in ["shortest","safer"] {
        let mut cfg=f["bot"].clone();cfg["terrain_route_pin"]=pin.into();
        let mut bot=HierarchyBot::new(serde_json::from_value(cfg).unwrap()).unwrap();
        let mut s=ActorSnapshot::empty(0,Tick(0),serde_json::from_value(f["map_size"].clone()).unwrap());
        s.resources=ResourceAmount::new(0.,0.);s.known_terrain=Some(Arc::new(terrain.clone()));
        s.known_static_blockers=Some(Arc::new(ach_core::static_blockers::StaticBlockerInventory::known(s.map_size,vec![])));
        let mut circles=vec![];let mut rectangles=vec![];
        for (i,spawn) in spawns.iter().enumerate() {
            let name=spawn["definition"].as_str().unwrap();let d=&definitions[name];let profile=ach_minibar::profile(d);
            let id=UnitId(i as u64+1);let p:Point2=serde_json::from_value(spawn["position"].clone()).unwrap();
            if spawn["side"]==0 {
                s.units.push(OwnUnit{id,definition:name.into(),position:p,health:d.health,max_health:d.health,active:true,
                    role:profile.role,range:profile.range,speed:profile.speed});
                if let Some(class)=&d.strategic.movement_class {s.own_movement_classes.insert(id,class.clone());}
                s.profiles.insert(name.into(),profile.clone());
            }else{
                let detection=sensors::detect(0,&sensors[i],&sensors,|a,ay,b,by|terrain_los(&terrain,a,ay,b,by)).expect("actual source sensor coverage");
                let identified=detection==Detection::Los;
                if name=="corcan" {assert!(identified,"genuine initial optical coverage, no future-only identity");}
                else {assert_eq!(detection,Detection::Radar,"other initial contacts remain anonymous");}
                s.contacts.push(Contact{id,position:p,identity:identified.then(||name.into()),health_fraction:identified.then_some(1.),
                    visibility:if identified{Visibility::LineOfSight}else{Visibility::Radar},age_seconds:0.,position_error:if identified{0.}else{8.}});
                if identified{s.profiles.insert(name.into(),profile.clone());}
            }
            if !(spawn["side"]==0 && profile.role==UnitRole::Combat) {
                circles.push(CircleBody{center:p,radius:profile.combat.radius});
                if d.strategic.is_building && !d.strategic.is_mobile {
                    let fp=StaticFootprint::from_catalog_cells(d.strategic.footprint[0] as u32,d.strategic.footprint[1] as u32).unwrap();
                    rectangles.push(static_footprint::body_rect(p,fp,Orientation::UnionOfCardinals,0.).unwrap());
                }
            }
        }
        s.validate().unwrap();
        let actual=bot.step(&s,&AdapterFeedback::default()).unwrap();
        let report:serde_json::Value=serde_json::from_str(&actual.decision.events.iter().find(|e|e.event=="terrain_navigation").unwrap().detail).unwrap();
        let selection=&report["selections"][0];assert_eq!(selection["mask"],serde_json::json!([true,true]));
        assert_eq!(selection["candidates_distinct"],true);assert_eq!(selection["pin_status"],"applied");
        assert_eq!(selection["inputs"][5].as_f64().unwrap() as f32,0.42_f32);
        let candidates=report["producer_evidence"]["updates"][0]["candidates"].as_array().unwrap();
        for candidate in candidates {
            assert_eq!(candidate["state"],"produced");
            let points=candidate["points"].as_array().unwrap().iter().map(|p|Point2::new(p[0].as_f64().unwrap() as f32,p[1].as_f64().unwrap() as f32)).collect::<Vec<_>>();
            let clear=static_footprint::evaluate_path_with_blockers(&points,mover.movement.radius,&rectangles,&circles,None,0,rectangles.len(),
                Some(PublicBlockerInput{inventory:s.known_static_blockers.as_ref().unwrap(),class_known:true}));
            assert_eq!(clear.admission_clear(),Some(true));
        }
        let facts:Vec<RouteCandidateFacts>=serde_json::from_value(report["entries"][0]["candidates"].clone()).unwrap();
        let speed=f64::from(mover.movement.max_speed);let acceleration=f64::from(mover.movement.acceleration);
        let deadline=(30.*(facts[1].length/speed+speed/(2.*acceleration))).ceil() as u64+15;
        assert!(deadline>0 && deadline<=30000);assert!(deadline as f64>30.*facts[1].length/speed);
        if let Some(prior)=common_deadline {assert_eq!(deadline,prior);}else{common_deadline=Some(deadline);}
        let frozen=route_features(&RoutePolicyInput{mission:MissionKind::Withdraw,speed:mover.movement.max_speed,radius:mover.movement.radius,
            remaining_ticks:deadline,map_size:s.map_size,start_elevation:Some(terrain.service().unwrap().elevation(s.units[0].position).unwrap()),
            known_threats:report["known_threats"].as_u64().unwrap() as usize,unknown_threats:report["unknown_threats"].as_u64().unwrap() as usize,
            shortest:Some(&facts[0]),safer:Some(&facts[1])}).unwrap();
        assert_eq!(frozen.action_mask,[true,true],"original mask at frozen deadline, no route search rerun");
        s.tick=Tick(15);let cached=bot.step(&s,&AdapterFeedback::default()).unwrap();
        let cache:serde_json::Value=serde_json::from_str(&cached.decision.events.iter().find(|e|e.event=="terrain_navigation").unwrap().detail).unwrap();
        assert_eq!(cache["searches"],0);assert!(cache["cache_hits"].as_u64().unwrap()>0);
        assert_eq!(cache["producer_evidence"]["updates"][0]["reused"],true);
        for path in cache["producer_evidence"]["updates"][0]["candidates"].as_array().unwrap(){assert_eq!(path["state"],"not_produced");}
        println!("ACH1257_QUIET_SOURCE {}",serde_json::json!({"pin":pin,"source_initial_report":report,"actual_cache_report":cache,
            "frozen_deadline":deadline,"frozen_original_features":frozen,"original_safer_distance_eta_ticks":30.*facts[1].length/speed,
            "source_common_acceleration_ticks":30.*speed/(2.*acceleration),"execution_cadence":15,
            "all_full_current_source_shapes_clear":true,"initial_identified_corcan_uses_real_sensor_rule":true,
            "no_search_rerun_for_deadline":true,"native_goal":"UNKNOWN","native_delay":"UNKNOWN","world_steps":0}));
    }
}
