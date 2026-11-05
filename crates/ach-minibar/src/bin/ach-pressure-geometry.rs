//! Passive public geometry/range query. No World, enemy actor state or commands.
use ach_core::{Point2, static_blockers::{StaticBlockerInventory, PublicBlocker},
    static_footprint::{self, CircleBody, Orientation, PublicBlockerInput, StaticFootprint},
    terrain::TerrainKnowledge};
use minibar::{catalog::{load_catalog, UnitCatalog}, range_envelope::{horizontal_reach, TargetKind}};
use serde_json::{Value, json};
use std::{fs, io::{self, BufRead}, path::Path};

fn point(v: &Value) -> Result<Point2, String> {
    let x=v[0].as_f64().ok_or("point x")?; let z=v[1].as_f64().ok_or("point z")?;
    if !x.is_finite() || !z.is_finite() { return Err("finite point".into()); }
    Ok(Point2{x:x as f32,z:z as f32})
}
fn positive(v: &Value) -> bool { v.as_f64().is_some_and(|x| x.is_finite() && x>0.0) }
fn leg_time(d:f64,v:f64,a:f64,b:f64,tps:f64)->f64 { d/v+v/a+v/b+2.0/tps }
// Closed segment/AABB clipping and four-corner height bounds mirror the pure
// ConstructionRiskObserver::terrain_line_clear/interval source. Unlike current
// fire gates, this is compatibility at a hypothetical future stationary point.
fn interval(a:Point2,b:Point2,min:Point2,max:Point2)->Option<(f32,f32)> {
    let(mut enter,mut leave)=(0_f32,1_f32);
    for(start,delta,lo,hi)in[(a.x,b.x-a.x,min.x,max.x),(a.z,b.z-a.z,min.z,max.z)] {
        if delta==0.0 {if start<lo || start>hi{return None;}}
        else {let x=(lo-start)/delta;let y=(hi-start)/delta;enter=enter.max(x.min(y));leave=leave.min(x.max(y));if enter>leave{return None;}}
    }
    Some((enter,leave))
}
fn terrain_chord_clear(map:&TerrainKnowledge,from:Point2,to:Point2,sy:f32,ty:f32)->bool {
    let g=&map.heights;
    for row in 0..g.rows-1 {for col in 0..g.cols-1 {
        let i=(row*g.cols+col) as usize;
        let top=[g.values[i],g.values[i+1],g.values[i+g.cols as usize],g.values[i+g.cols as usize+1]].into_iter().fold(f32::NEG_INFINITY,f32::max);
        let min=Point2{x:if col==0{0.0}else{g.origin_x+col as f32*g.step_x},z:if row==0{0.0}else{g.origin_z+row as f32*g.step_z}};
        let max=Point2{x:if col+2==g.cols{map.map_size.x}else{g.origin_x+(col+1) as f32*g.step_x},z:if row+2==g.rows{map.map_size.z}else{g.origin_z+(row+1) as f32*g.step_z}};
        if interval(from,to,min,max).is_some_and(|(a,b)|top+0.501>=(sy+(ty-sy)*a).min(sy+(ty-sy)*b)){return false;}
    }}
    true
}
fn ballistic_solution_exists(distance:f32,dy:f32,speed:f32,gravity:f32,high:bool)->bool {
    if distance<=1e-5 || speed<=1e-5 || gravity<=1e-5{return false;}
    let squared=speed*speed;
    let disc=squared*squared-gravity*(gravity*distance*distance+2.0*dy*squared);
    if !disc.is_finite() || disc<0.0{return false;}
    let tangent=(if high{squared+disc.sqrt()}else{squared-disc.sqrt()})/(gravity*distance);
    let horizontal=speed/(1.0+tangent*tangent).sqrt();
    tangent.is_finite() && horizontal.is_finite() && horizontal>1e-5 && (distance/horizontal).is_finite()
}
fn query(q:&Value, cat:&UnitCatalog, raw:&Value, map:&TerrainKnowledge,
         blockers:&StaticBlockerInventory, model:&Value)->Result<Value,String> {
    let mover=q["mover"]["definition"].as_str().ok_or("mover definition")?;
    let target=q["target"]["definition"].as_str().ok_or("target definition")?;
    let d=cat.get(mover).ok_or("unknown mover source")?;
    let td=cat.get(target).ok_or("unknown target source")?;
    let rs=&raw["unit_catalog"][mover]; let sim=&rs["simulation"];
    if rs["floater"]!=false || raw["unit_catalog"][target]["floater"]!=false
        || rs["is_mobile"]!=true || rs["is_building"]!=false {return Err("explicit ground/mobile source facts missing".into());}
    for field in ["max_speed","acceleration","braking","turn_rate","radius","height"] {
        if !positive(&sim[field]) {return Err(format!("source {field} missing/zero"));}
    }
    if sim["turn_in_place"]!=true || d.flight.is_some() || td.flight.is_some()
        || d.strategic.build_constraints.floater || td.strategic.build_constraints.floater
        || !d.strategic.is_mobile || d.strategic.is_building
        || d.movement.collision_radius_x.is_some() || d.movement.collision_radius_z.is_some() {
        return Err("unsupported drive/body/flight/floater facts".into());
    }
    let class=d.strategic.movement_class.as_deref().ok_or("movement class unknown")?;
    let wi=q["weapon"].as_u64().ok_or("mount index")? as usize;
    let w=d.weapons.get(wi).ok_or("mount missing")?;
    let rw=&sim["weapons"][wi];
    if rw["weapon_type"]!="Cannon" || rw["range_model"]!="recoil"
        || rw["hitscan"]!=false || !rw["high_trajectory"].is_boolean()
        || !positive(&rw["projectile_speed"]) || !positive(&rw["projectile_gravity"])
        || rw["energy_cost"].as_f64()!=Some(0.0) || rw["metal_cost"].as_f64()!=Some(0.0)
        || w.paralyzer || w.interceptor!=0 || w.manual_fire || w.stockpile || w.is_shield
        || w.main_direction.is_some() || w.max_angle_difference.is_some() || w.turret_yaw_limit_degrees.is_some()
        || (w.turret && (!positive(&rw["turret_yaw_speed"]) || !positive(&rw["turret_pitch_speed"])))
        || w.firing_origin.is_some_and(|o| o[0]!=0.0 || o[2]!=0.0)
        || w.damage_against(&td.strategic.armor_class)<=0.0
        || (!w.only_target_categories.is_empty() && !w.only_target_categories.iter()
            .any(|c|td.strategic.target_categories.contains(c))) {
        return Err("unsupported mount or incompatible source target".into());
    }
    // Never fill source armor/categories or geometry from native defaults when absent in the export.
    let tr=&raw["unit_catalog"][target];
    if !(tr["armour_class"].is_string() || tr["armor_class"].is_string()) || !tr["target_categories"].is_array()
        || !positive(&tr["simulation"]["height"]) || !positive(&tr["simulation"]["radius"]) {
        return Err("target armor/category/height facts missing".into());
    }
    let start=point(&q["mover"]["position"])?; let at=point(&q["target"]["position"])?;
    let mover_id=q["mover"]["id"].as_u64().ok_or("mover id")?;
    let target_id=q["target"]["id"].as_u64().ok_or("target id")?;
    let bodies=q["bodies"].as_array().ok_or("body inventory missing")?;
    if bodies.len()>model["max_bodies"].as_u64().unwrap_or(0) as usize {return Err("body bound".into());}
    let(mut rects,mut circles,mut shot_rects,mut shot_circles,mut unknown,mut unions,mut found)=(vec![],vec![],vec![],vec![],0,0,0);
    let mut ids=std::collections::BTreeSet::new();
    for body in bodies {
        let Some(id)=body["id"].as_u64() else {unknown+=1;continue};
        if !ids.insert(id) {return Err("duplicate body identity".into());}
        if id==mover_id {continue;}
        if id==target_id {found+=1;if body["position"]!=q["target"]["position"] || body["definition"]!=q["target"]["definition"] {return Err("target body mismatch".into());}}
        let (Some(name),Ok(p))=(body["definition"].as_str(),point(&body["position"])) else {unknown+=1;continue};
        let Some(bd)=cat.get(name) else {unknown+=1;continue};
        let error=body["position_error"].as_f64().filter(|e|e.is_finite()&&*e>=0.0);
        let Some(error)=error else {unknown+=1;continue};
        if bd.strategic.is_building && !bd.strategic.is_mobile {
            if !positive(&raw["unit_catalog"][name]["simulation"]["radius"]) {unknown+=1;continue;}
            // Bound both disclosed footprint occupancy and MiniBAR's circular
            // collision proxy. Neither silently substitutes for the other.
            let circle=CircleBody{center:p,radius:bd.movement.radius+error as f32};circles.push(circle);if id!=target_id{shot_circles.push(circle);}
            if let Some(fp)=StaticFootprint::from_catalog_cells(bd.strategic.footprint[0] as u32,bd.strategic.footprint[1] as u32) {
                if let Some(r)=static_footprint::body_rect(p,fp,Orientation::UnionOfCardinals,error as f32) {rects.push(r);if id!=target_id{shot_rects.push(r);}unions+=1;} else {unknown+=1;}
            } else {unknown+=1;}
        } else if positive(&raw["unit_catalog"][name]["simulation"]["radius"])
            && bd.movement.collision_radius_x.is_none() && bd.movement.collision_radius_z.is_none() {
            let circle=CircleBody{center:p,radius:bd.movement.radius+error as f32};circles.push(circle);if id!=target_id{shot_circles.push(circle);}
        } else {unknown+=1;}
    }
    if found!=1 || unknown!=0 {return Err(format!("complete known target/body inventory unavailable: target={found}, unknown={unknown}"));}
    let service=map.service().map_err(|e|e.to_string())?;
    if map.heights.cols<2 || map.heights.rows<2 {return Err("unsupported terrain cell envelope".into());}
    let public=Some(PublicBlockerInput{inventory:blockers,class_known:true});
    // Every known feature is treated as opaque for shots, including fire-only
    // features. Unknown heights cannot silently become clear. This can refuse
    // valid high arcs over bodies; it does not overclaim compatibility.
    let shot_inventory=match &blockers.inventory {
        ach_core::static_blockers::BlockerInventory::Known{blockers:rows}=>StaticBlockerInventory::known(map.map_size,rows.iter().map(|b|PublicBlocker{blocks_movement:true,..*b}).collect()),
        _=>StaticBlockerInventory::unknown(map.map_size,"public fire inventory unknown"),
    };
    let shot_clear=|from,to,sy,ty|terrain_chord_clear(map,from,to,sy,ty)
        && static_footprint::evaluate_path_with_blockers(&[from,to],0.5,&shot_rects,&shot_circles,None,unknown,unions,
            Some(PublicBlockerInput{inventory:&shot_inventory,class_known:true})).admission_clear()==Some(true);
    let physical=|path:&[Point2],radius:f32|static_footprint::evaluate_path_with_blockers(path,radius,&rects,&circles,None,unknown,unions,public).admission_clear()==Some(true);
    let(v,a,b,tps)=(d.movement.max_speed as f64,d.movement.acceleration as f64,d.movement.braking as f64,model["ticks_per_second"].as_f64().ok_or("clock")?);
    let stop=v*v/(2.0*b)+v/tps;
    let stop_radius=d.movement.radius+stop as f32;
    // All possible initial headings stay inside this FULL clear disk, including return to origin.
    if service.passable(class,start,stop_radius).map_err(|e|e.to_string())?!=Some(true)
        || !physical(&[start,start],stop_radius) {return Err("unknown-heading stopping disk not completely clear".into());}
    let progress=q["target"]["height_scale"].as_f64().filter(|x|x.is_finite()&&*x>0.0&&*x<=1.0).ok_or("target current height scale missing")? as f32;
    let target_ground=service.elevation(at).ok_or("target height unknown")?;
    let(mid,hh)=(td.movement.collision_mid_y(),td.movement.collision_height()*0.5);
    let target_y=target_ground+mid-hh+hh*progress;
    let count=model["station_bearings"].as_u64().ok_or("bearings")?;
    if count!=16 {return Err("unsupported model station count".into());}
    let mut best:Option<Value>=None;
    for fraction in model["station_nominal_range_fractions"].as_array().ok_or("station fractions")? {
        let r=w.range*fraction.as_f64().ok_or("station fraction")? as f32;
        for i in 0..count {
            let theta=i as f32*std::f32::consts::TAU/count as f32;
            let station=Point2{x:at.x+r*theta.cos(),z:at.z+r*theta.sin()};
            let Some(ground)=service.elevation(station) else {continue};
            let sy=ground+w.firing_origin.map_or(d.movement.collision_mid_y(),|o|o[1]);
            let reach=horizontal_reach(w,sy,target_y,TargetKind::Unit);
            if !reach.is_finite() || reach<=0.0 || station.distance(at)>reach {continue;}
            // Positive-gravity parabolas through the two endpoints lie ABOVE
            // their chord: y(u)=chord(u)+g*T*T*u*(1-u)/2. A clear chord against
            // a full terrain upper envelope, plus an opaque 2D body capsule,
            // therefore conservatively certifies this supported arc's path.
            if !ballistic_solution_exists(station.distance(at),target_y-sy,w.projectile_speed,w.projectile_gravity,w.high_trajectory)
                || !shot_clear(station,at,sy,target_y) {continue;}
            let Ok(route)=service.route_with_constraints(class,start,station,d.movement.radius,&[],&[],|a,b|physical(&[a,b],d.movement.radius)) else {continue};
            // String-pull only FULL terrain/body-clear segments. Every endpoint stays explicit.
            let mut path=vec![start]; let mut cursor=0;
            while cursor+1<route.waypoints.len() {
                let next=((cursor+1)..route.waypoints.len()).rev().find(|&j|
                    service.segment_with_obstacles_passable(class,route.waypoints[cursor],route.waypoints[j],d.movement.radius,&[]).ok()==Some(Some(true))
                    && physical(&[route.waypoints[cursor],route.waypoints[j]],d.movement.radius)).ok_or("route connector inconsistent")?;
                path.push(route.waypoints[next]); cursor=next;
            }
            if path.len()<2 || path.len()>model["max_route_points"].as_u64().unwrap_or(0) as usize || !physical(&path,d.movement.radius) {continue;}
            let mut seconds=v/b+leg_time(stop,v,a,b,tps);
            let mut turns=720.0_f64;
            for pair in path.windows(2) {seconds+=leg_time(pair[0].distance(pair[1]) as f64,v,a,b,tps);}
            for points in path.windows(3) {
                let aa=((points[1].z-points[0].z) as f64).atan2((points[1].x-points[0].x) as f64);
                let bb=((points[2].z-points[1].z) as f64).atan2((points[2].x-points[1].x) as f64);
                let delta=(bb-aa).sin().atan2((bb-aa).cos()).abs().to_degrees(); turns+=delta;
            }
            seconds+=turns/d.movement.turn_rate as f64;
            if w.turret { seconds+=180.0/w.turret_yaw_speed.unwrap() as f64+180.0/w.turret_pitch_speed.unwrap() as f64; }
            let upper=(seconds*tps).ceil(); let lower=path.windows(2).map(|p|p[0].distance(p[1]) as f64).sum::<f64>()/v*tps;
            let row=json!({"status":"geometry_and_conditional_drive_supported","path":path.iter().map(|p|vec![p.x,p.z]).collect::<Vec<_>>(),
                "attack_station":[station.x,station.z],"target_position":[at.x,at.z],"target_body_included":true,
                "native_effective_range":reach,"source_y":sy,"target_y":target_y,"target_compatible":true,
                "future_public_fire_path_compatible":true,"fire_path_model":"positive_gravity_arc_above_clear_chord_v1",
                "movement_class":class,"complete_path":true,"path_clear":true,"reach_interval_ticks":[lower,upper],
                "turn_degrees_charged":turns,"unknown_heading_stopping_disk_radius":stop_radius,
                "fire_opportunity":"unknown","scope":"conditional known-public-body route to range-compatible station; no actual aim/readiness/LOS/fire/hit or future enemy-order claim"});
            if best.as_ref().is_none_or(|old|upper<old["reach_interval_ticks"][1].as_f64().unwrap_or(f64::INFINITY)) {best=Some(row);}
        }
    }
    best.ok_or_else(||"no supported clear approach station within fixed candidate budget".into())
}
fn main()->Result<(),Box<dyn std::error::Error>> {
    let args:Vec<String>=std::env::args().collect(); if args.len()!=4 {return Err("usage: ach-pressure-geometry CATALOG MAP MODEL; JSON-lines stdin".into());}
    let raw:Value=serde_json::from_slice(&fs::read(&args[1])?)?;
    let cat=load_catalog(Path::new(&args[1]))?;
    let m:Value=serde_json::from_slice(&fs::read(&args[2])?)?;
    let model:Value=serde_json::from_slice(&fs::read(&args[3])?)?;
    let map:TerrainKnowledge=serde_json::from_value(json!({"schema_version":1,"map_size":{"x":m["width"],"z":m["depth"]},"heights":m["heights"],"passability":m["passability"],"metal_nodes":[]}))?;
    map.validate()?;
    let size=map.map_size;
    let inventory=if let Some(rows)=m["static_blockers"].as_array() {
        let list:Result<Vec<PublicBlocker>,_>=rows.iter().cloned().map(|v|
            serde_json::from_value::<PublicBlocker>(v.clone()).or_else(|_|serde_json::from_value::<minibar::map::StaticBlocker>(v)
                .map(|b|PublicBlocker{min:Point2{x:b.min_x,z:b.min_z},max:Point2{x:b.max_x,z:b.max_z},blocks_movement:b.blocks_movement,crushable:b.crushable}))).collect();
        list.map(|list|StaticBlockerInventory::known(size,list)).unwrap_or_else(|_|StaticBlockerInventory::unknown(size,"unsupported public feature format"))
    } else {StaticBlockerInventory::unknown(size,"public inventory missing")};
    inventory.validate()?;
    for line in io::stdin().lock().lines() {
        let line=line?; let q:Value=serde_json::from_str(&line)?;
        let out=query(&q,&cat,&raw,&map,&inventory,&model).unwrap_or_else(|e|json!({"status":"unknown","reason":e,"fire_opportunity":"unknown"}));
        println!("{}",serde_json::to_string(&out)?);
    }
    Ok(())
}
