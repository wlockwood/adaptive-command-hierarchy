//! Conditional public-source geometry replay only: no World or native API.
use ach_core::{*, static_footprint::{self, CircleBody, Orientation, PublicBlockerInput, StaticFootprint}};
use std::{collections::BTreeMap,path::Path,sync::Arc};

#[test]
fn genuine_corcan_source_pressure_has_two_original_guarded_body_clear_routes_before_reach() {
    let f:serde_json::Value=serde_json::from_str(include_str!("fixtures/route-pressure-source-v1.json")).unwrap();
    let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/route-pressure-catalog-v1.json");
    let mut definitions=BTreeMap::new();
    for spawn in f["spawns"].as_array().unwrap() {
        let name=spawn["definition"].as_str().unwrap();
        definitions.insert(name.to_string(),minibar::catalog::load_unit(&path,name).unwrap());
    }
    let geometry=&f["geometry"];
    assert!(geometry["station_plus_range_and_fullarrival"].as_f64().unwrap()<geometry["rally_x"].as_f64().unwrap());
    for pin in ["shortest","safer"] {
        let mut cfg=f["bot"].clone();cfg["terrain_route_pin"]=pin.into();
        let mut bot=HierarchyBot::new(serde_json::from_value(cfg).unwrap()).unwrap();
        let mut s=ActorSnapshot::empty(0,Tick(0),serde_json::from_value(f["map_size"].clone()).unwrap());
        s.known_terrain=Some(Arc::new(serde_json::from_value(f["terrain"].clone()).unwrap()));
        s.known_static_blockers=Some(Arc::new(ach_core::static_blockers::StaticBlockerInventory::known(s.map_size,vec![])));
        let mut bodies=vec![];let mut rects=vec![];let mut mover=None;
        for (index,spawn) in f["spawns"].as_array().unwrap().iter().enumerate() {
            let name=spawn["definition"].as_str().unwrap();let d=&definitions[name];
            let p:Point2=serde_json::from_value(spawn["position"].clone()).unwrap();
            let profile=ach_minibar::profile(d);let id=UnitId(index as u64+1);
            if spawn["side"]==0 {
                s.units.push(OwnUnit {id,definition:name.into(),position:p,health:d.health,max_health:d.health,
                    active:true,role:profile.role,range:profile.range,speed:profile.speed});
                if let Some(class)=&d.strategic.movement_class {s.own_movement_classes.insert(id,class.clone());}
                if profile.role==UnitRole::Combat {mover=Some((id,p,profile.combat.radius));}
            } else {
                // Explicit conditional source snapshot, never attributed to an actual Native observation.
                s.contacts.push(Contact {id,position:p,identity:Some(name.into()),health_fraction:Some(1.),
                    visibility:Visibility::LineOfSight,age_seconds:0.,position_error:0.});
            }
            if !(spawn["side"]==0 && profile.role==UnitRole::Combat) {
                bodies.push(CircleBody {center:p,radius:profile.combat.radius});
                if d.strategic.is_building && !d.strategic.is_mobile {
                    let footprint=StaticFootprint::from_catalog_cells(d.strategic.footprint[0] as u32,d.strategic.footprint[1] as u32).unwrap();
                    rects.push(static_footprint::body_rect(p,footprint,Orientation::UnionOfCardinals,0.).unwrap());
                }
            }
            s.profiles.insert(name.into(),profile);
        }
        s.validate().unwrap();
        let (_,_,radius)=mover.unwrap();
        let actual=bot.step(&s,&AdapterFeedback::default()).unwrap();
        let report:serde_json::Value=serde_json::from_str(&actual.decision.events.iter()
            .find(|e|e.event=="terrain_navigation").expect("ordinary full-Hierarchy producer").detail).unwrap();
        let selection=&report["selections"][0];
        assert_eq!(selection["mask"],serde_json::json!([true,true]));
        assert_eq!(selection["candidates_distinct"],true);assert_eq!(selection["pin_status"],"applied");
        let update=&report["producer_evidence"]["updates"][0];
        assert_eq!(update["goal"],serde_json::json!([f["bot"]["rally"]["x"],f["bot"]["rally"]["z"]]));
        let candidates=update["candidates"].as_array().unwrap();assert_eq!(candidates.len(),2);
        for candidate in candidates {
            assert_eq!(candidate["state"],"produced");
            let points=candidate["points"].as_array().unwrap().iter().map(|v|
                Point2::new(v[0].as_f64().unwrap() as f32,v[1].as_f64().unwrap() as f32)).collect::<Vec<_>>();
            assert!(points.len()>=2);
            let physical=static_footprint::evaluate_path_with_blockers(&points,radius,&rects,&bodies,None,0,rects.len(),
                Some(PublicBlockerInput {inventory:s.known_static_blockers.as_ref().unwrap(),class_known:true}));
            assert_eq!(physical.admission_clear(),Some(true),"full current source circles + conservative static footprint unions");
        }
        let entries=&report["entries"][0]["candidates"];
        assert!(entries[0]["threat_cost"].as_f64().unwrap()>entries[1]["threat_cost"].as_f64().unwrap());
        println!("ACH1257_PRESSURE_SOURCE {}",serde_json::json!({"pin":pin,"condition":f["condition"],"geometry":geometry,
            "actual_report":report,"full_current_shapes_clear":true,"native_damage":"UNKNOWN","native_goal":"UNKNOWN"}));
    }
}
