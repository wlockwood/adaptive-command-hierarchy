//! Bounded current-body navigation intent for explicit SettleFormation only.
//! A retained route is never a prequalification or a future-traffic certificate.
use super::*;

const MAX_PATHS:usize=128;
// Preserve every old candidate/result before the separately bounded fallback.
const MAX_CORRIDOR_PATHS:usize=16;
const MAX_TOTAL_PATHS:usize=MAX_PATHS+MAX_CORRIDOR_PATHS;
const MAX_SEGMENTS:usize=384;
const EXTRA_CLEARANCE:f32=4.;

#[derive(Clone,Debug,Serialize)]
pub struct NavigationReport {
    pub unit:UnitId,
    pub mission:MissionKey,
    pub epoch:u64,
    pub planned_at:Tick,
    pub reason:&'static str,
    pub from:Option<Point2>,
    pub waypoint:Option<Point2>,
    pub remaining:Vec<Point2>,
    pub cursor:usize,
    pub generation:u64,
    pub candidate_paths:usize,
    /// Attempted local candidate legs only; discovery/current-point/coarse fallback work is additional.
    pub segment_queries:usize,
    pub proposed:Option<(ProposalId,Tick)>,
    /// Actual final scheduler output for this exact waypoint/cursor; not a native ACK.
    pub issued:Option<(ProposalId,Tick)>,
}
#[derive(Clone)]
struct Intent {
    token:OwnershipToken,
    station:FormationStation,
    points:Vec<Point2>,
    cursor:usize,
    generation:u64,
    proposed:Option<(ProposalId,Tick)>,
    issued:Option<(ProposalId,Tick)>,
}
#[derive(Clone,Default)]
pub(crate) struct RefugeNavigationLedger {
    order:Option<MissionOrder>,
    routes:BTreeMap<UnitId,Intent>,
    reports:BTreeMap<UnitId,NavigationReport>,
    generation:u64,
}
#[derive(Default)]
struct Work {paths:usize,segments:usize,prefixes:Vec<Point2>}
fn remember_prefix(prefixes:&mut Vec<Point2>,from:Point2,point:Point2){
    if prefixes.len()<6&&point!=from&&!prefixes.contains(&point){prefixes.push(point);}
}
struct Context<'a,'t> {
    service:&'a TerrainService<'t>,
    snapshot:&'a ActorSnapshot,
    order:&'a MissionOrder,
    station:&'a FormationStation,
    guard:&'a RouteMovementGuard,
    bodies:Shapes,
    from:Point2,
    class:&'a str,
}
impl<'a,'t> Context<'a,'t> {
    fn new(service:&'a TerrainService<'t>,s:&'a ActorSnapshot,o:&'a MissionOrder,p:&'a FormationStation,g:&'a RouteMovementGuard)->Option<Self>{
        if !body_matches(s,p)||o.validate(s.tick).is_err()||s.tick>=o.deadline.min(o.expires){return None;}
        let from=s.own(p.unit)?.position;
        let class=s.own_movement_classes.get(&p.unit)?;
        let bodies=shapes(s,&BTreeSet::from([p.unit]))?;
        // Existing overlap remains the separate bounded recovery protocol.
        if !physical(&[from,from],p.radius,&bodies){return None;}
        Some(Self{service,snapshot:s,order:o,station:p,guard:g,bodies,from,class})
    }
    fn legal(&self,p:Point2)->bool{
        p.finite()&&self.order.region.contains(p)&&p.x>=self.station.radius&&p.z>=self.station.radius
            &&p.x+self.station.radius<=self.snapshot.map_size.x&&p.z+self.station.radius<=self.snapshot.map_size.z
    }
    fn admit(&self,path:&[Point2],work:&mut Work)->bool{
        self.admit_with_limit(path,work,MAX_PATHS)
    }
    fn admit_with_limit(&self,path:&[Point2],work:&mut Work,path_limit:usize)->bool{
        if !(2..=4).contains(&path.len())||work.paths>=path_limit{return false;}
        work.paths+=1;
        for (index,pair) in path.windows(2).enumerate(){
            if work.segments>=MAX_SEGMENTS{return false;}
            work.segments+=1;
            if !self.legal(pair[0])||!self.legal(pair[1])
                ||!self.guard.allows_segment(self.from,pair[0],pair[1])
                ||!physical(pair,self.station.radius,&self.bodies)
                ||self.service.segment_passable(self.class,pair[0],pair[1],self.station.radius).ok()!=Some(Some(true)){return false;}
            if index==0&&path_limit==MAX_PATHS{remember_prefix(&mut work.prefixes,self.from,pair[1]);}
        }
        true
    }
}
#[derive(Clone,Copy)]
enum Block {Circle(CircleBody),Rectangle(Rect)}
impl Block {
    fn center(self)->Point2{match self{
        Self::Circle(c)=>c.center,
        Self::Rectangle(r)=>Point2::new((r.min.x+r.max.x)*0.5,(r.min.z+r.max.z)*0.5),
    }}
    fn extent(self,radius:f32,large:bool)->(f32,f32){
        let multiplier=if large{1.5}else{1.};
        match self{
            Self::Circle(c)=>{let r=(radius+c.radius)*multiplier+EXTRA_CLEARANCE;(r,r)}
            Self::Rectangle(r)=>((r.max.x-r.min.x)*0.5+radius*multiplier+EXTRA_CLEARANCE,
                                (r.max.z-r.min.z)*0.5+radius*multiplier+EXTRA_CLEARANCE),
        }
    }
    fn probes(self,radius:f32,large:bool)->Vec<Point2>{
        let c=self.center();let(x,z)=self.extent(radius,large);
        [(-1.,-1.),(-1.,0.),(-1.,1.),(0.,-1.),(0.,1.),(1.,-1.),(1.,0.),(1.,1.)]
            .into_iter().map(|(a,b)|Point2::new(c.x+a*x,c.z+b*z)).collect()
    }
}
fn distance(a:Point2,b:Point2)->f64{(f64::from(a.x)-f64::from(b.x)).hypot(f64::from(a.z)-f64::from(b.z))}
fn cost(path:&[Point2])->f64{path.windows(2).map(|p|distance(p[0],p[1])).sum()}
fn blockers(from:Point2,to:Point2,radius:f32,bodies:&Shapes)->Vec<Block>{
    let path=[from,to];let mut out=vec![];
    for body in &bodies.circles {
        if shape::evaluate_path(&path,radius,&[],&[*body],None,0,0).admission_clear()!=Some(true){out.push(Block::Circle(*body));}
    }
    for body in &bodies.rectangles {
        if shape::evaluate_path(&path,radius,&[*body],&[],None,0,0).admission_clear()!=Some(true){out.push(Block::Rectangle(*body));}
    }
    let dx=f64::from(to.x)-f64::from(from.x);let dz=f64::from(to.z)-f64::from(from.z);
    let along=|b:Block|{let p=b.center();(f64::from(p.x)-f64::from(from.x))*dx+(f64::from(p.z)-f64::from(from.z))*dz};
    out.sort_by(|a,b|along(*a).total_cmp(&along(*b)).then_with(||a.center().x.total_cmp(&b.center().x)).then_with(||a.center().z.total_cmp(&b.center().z)));
    if out.len()>4{out=vec![out[0],out[1],out[out.len()-2],out[out.len()-1]];}
    out
}
fn candidate_paths(from:Point2,to:Point2,radius:f32,shapes:&Shapes)->Vec<Vec<Point2>>{
    let bodies=blockers(from,to,radius,shapes);
    let mut candidates:Vec<Vec<Point2>>=vec![];
    let mut add=|path:Vec<Point2>|{
        if path.windows(2).any(|p|p[0]==p[1])||candidates.contains(&path){return;}
        candidates.push(path);
    };
    for b in &bodies {for large in [false,true] {for point in b.probes(radius,large){
        add(vec![from,point,to]);
    }}}
    // Two local corners span the near/far blockers. This is a fixed set of
    // candidate paths, never an unbounded visibility-graph combination.
    for first in &bodies {for last in &bodies {for large in [false,true] {
        let a=first.center();let b=last.center();let(ax,az)=first.extent(radius,large);let(bx,bz)=last.extent(radius,large);
        let x_forward=if to.x>=from.x{1.}else{-1.};
        let z_forward=if to.z>=from.z{1.}else{-1.};
        for side in [-1.,1.] {
            if (to.x-from.x).abs()>=(to.z-from.z).abs(){
                add(vec![from,Point2::new(a.x-x_forward*ax,a.z+side*az),Point2::new(b.x+x_forward*bx,b.z+side*bz),to]);
            }else{
                add(vec![from,Point2::new(a.x+side*ax,a.z-z_forward*az),Point2::new(b.x+side*bx,b.z+z_forward*bz),to]);
            }
        }
    }}}
    candidates.sort_by(|a,b|cost(a).total_cmp(&cost(b)));
    candidates
}
fn local(c:&Context<'_,'_>,work:&mut Work)->Option<Vec<Point2>>{
    let direct=[c.from,c.station.position];
    if c.admit(&direct,work){return Some(direct.to_vec());}
    // Local probes add body connectors only; the public terrain is unchanged.
    if c.service.segment_passable(c.class,c.from,c.station.position,c.station.radius).ok()!=Some(Some(true))
        ||physical(&direct,c.station.radius,&c.bodies){return None;}
    let candidates=candidate_paths(c.from,c.station.position,c.station.radius,&c.bodies);
    let mut best=None;
    for path in candidates{
        if work.paths>=MAX_PATHS{break;}
        if c.admit(&path,work){best=Some(path);break;}
    }
    best
}
fn corridor_candidates(from:Point2,to:Point2,radius:f32,bodies:&Shapes,prefixes:&[Point2])->Option<Vec<Vec<Point2>>>{
    let mut bounds=[f32::INFINITY,f32::NEG_INFINITY,f32::INFINITY,f32::NEG_INFINITY];
    for c in &bodies.circles{
        let r=radius+c.radius+EXTRA_CLEARANCE;
        bounds[0]=bounds[0].min(c.center.x-r);bounds[1]=bounds[1].max(c.center.x+r);
        bounds[2]=bounds[2].min(c.center.z-r);bounds[3]=bounds[3].max(c.center.z+r);
    }
    for r in &bodies.rectangles{
        let extra=radius+EXTRA_CLEARANCE;
        bounds[0]=bounds[0].min(r.min.x-extra);bounds[1]=bounds[1].max(r.max.x+extra);
        bounds[2]=bounds[2].min(r.min.z-extra);bounds[3]=bounds[3].max(r.max.z+extra);
    }
    if bodies.circles.is_empty()&&bodies.rectangles.is_empty(){return Some(vec![]);}
    if !bounds.iter().all(|x|x.is_finite()){return None;}
    let mut paths=vec![];
    let mut add=|path:Vec<Point2>|{
        let mut unique=vec![];for point in path{if unique.last()!=Some(&point){unique.push(point);}}
        if (2..=4).contains(&unique.len())&&unique.iter().all(|p|p.finite())&&!paths.contains(&unique){paths.push(unique);}
    };
    for z in [bounds[2],bounds[3]]{add(vec![from,Point2::new(from.x,z),Point2::new(to.x,z),to]);}
    for x in [bounds[0],bounds[1]]{add(vec![from,Point2::new(x,from.z),Point2::new(x,to.z),to]);}
    // Prefixes are the first SIX distinct already-charged legacy first legs
    // that passed EVERY predicate in this invocation. They never prequalify
    // the extension: every leg below is charged and checked again.
    let horizontal=(to.x-from.x).abs()>=(to.z-from.z).abs();
    for point in prefixes.iter().take(6){
        for side in if horizontal{[bounds[2],bounds[3]]}else{[bounds[0],bounds[1]]}{
            let outer=if horizontal{Point2::new(point.x,side)}else{Point2::new(side,point.z)};
            add(vec![from,*point,outer,to]);
        }
    }
    debug_assert!(paths.len()<=MAX_CORRIDOR_PATHS);
    Some(paths)
}
fn corridor(c:&Context<'_,'_>,work:&mut Work)->Option<Vec<Point2>>{
    for path in corridor_candidates(c.from,c.station.position,c.station.radius,&c.bodies,&work.prefixes)?{
        if work.paths>=MAX_TOTAL_PATHS||work.segments>=MAX_SEGMENTS{break;}
        if c.admit_with_limit(&path,work,MAX_TOTAL_PATHS){return Some(path);}
    }
    None
}
pub(super) fn single_waypoint(service:&TerrainService<'_>,s:&ActorSnapshot,o:&MissionOrder,p:&FormationStation,g:&RouteMovementGuard)->Option<Point2>{
    let context=Context::new(service,s,o,p,g);let mut work=Work::default();
    if let Some(path)=context.as_ref().and_then(|c|local(c,&mut work)){return path.get(1).copied();}
    // Even the old Context-none path could use this outside fallback. Preserve
    // the complete old chain before considering any new corridor.
    if let Some(point)=super::coarse_waypoint(service,s,o,p,g){return Some(point);}
    corridor(context.as_ref()?,&mut work).and_then(|path|path.get(1).copied())
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum LocalDetourFailure { UnknownGeometry, SharedBudget, PerRouteLimit }
fn bounded_candidates(from:Point2,to:Point2,radius:f32,bodies:&Shapes)->Vec<Vec<Point2>>{
    // A known blocked direct chord cannot be admitted. Its body test belongs
    // to blocker discovery, not an extra 129th candidate path.
    if physical(&[from,to],radius,bodies){vec![vec![from,to]]}
    else{candidate_paths(from,to,radius,bodies)}
}
/// Pure current-body candidate paths; the caller owns ORIGINAL mission/terrain
/// admission. This creates no mission, command, ownership or future permission.
pub(crate) fn bounded_body_detour(
    s:&ActorSnapshot,unit:UnitId,to:Point2,radius:f32,
    remaining_paths:&mut usize,remaining_segments:&mut usize,
    mut admits:impl FnMut(Point2,Point2)->Option<bool>,
)->Result<Option<Vec<Point2>>,LocalDetourFailure>{
    let from=s.own(unit).ok_or(LocalDetourFailure::UnknownGeometry)?.position;
    let known_radius=s.profiles.get(&s.own(unit).unwrap().definition)
        .map(|p|p.combat.radius).filter(|r|r.is_finite()&&*r>0.)
        .ok_or(LocalDetourFailure::UnknownGeometry)?;
    if !from.finite()||!to.finite()||!radius.is_finite()||radius<known_radius{return Err(LocalDetourFailure::UnknownGeometry);}
    let bodies=shapes(s,&BTreeSet::from([unit])).ok_or(LocalDetourFailure::UnknownGeometry)?;
    if !physical(&[from,from],radius,&bodies)||!physical(&[to,to],radius,&bodies){return Ok(None);}
    // A coarse cross-cell NoRoute can coexist with an admissible direct chord.
    // Try exactly the same guarded direct path as the ordinary V8 controller;
    // body detours follow only when that direct physical chord is obstructed.
    let mut local_paths=0;let mut local_segments=0;let mut prefixes=vec![];
    for stage in 0..2{
      let candidates=if stage==0{bounded_candidates(from,to,radius,&bodies)}else{corridor_candidates(from,to,radius,&bodies,&prefixes).ok_or(LocalDetourFailure::UnknownGeometry)?};
      let path_limit=if stage==0{MAX_PATHS}else{MAX_TOTAL_PATHS};
      if candidates.len()>if stage==0{MAX_PATHS}else{MAX_CORRIDOR_PATHS}{return Err(LocalDetourFailure::PerRouteLimit);}
      for path in candidates{
        if local_paths>=path_limit{return Err(LocalDetourFailure::PerRouteLimit);}
        if *remaining_paths==0{return Err(LocalDetourFailure::SharedBudget);}
        *remaining_paths-=1;local_paths+=1;let mut clear=true;
        for (index,pair) in path.windows(2).enumerate(){
            if local_segments>=MAX_SEGMENTS{return Err(LocalDetourFailure::PerRouteLimit);}
            if *remaining_segments==0{return Err(LocalDetourFailure::SharedBudget);}
            *remaining_segments-=1;local_segments+=1;
            if !physical(pair,radius,&bodies){clear=false;break;}
            match admits(pair[0],pair[1]){
                Some(true)=>{},Some(false)=>{clear=false;break;},
                None=>return Err(LocalDetourFailure::UnknownGeometry),
            }
            if stage==0&&index==0{remember_prefix(&mut prefixes,from,pair[1]);}
        }
        if clear{return Ok(Some(path));}
      }
    }
    Ok(None)
}
impl RefugeNavigationLedger {
    pub fn clear(&mut self){self.routes.clear();self.reports.clear();}
    pub fn invalidate(&mut self,id:UnitId){self.routes.remove(&id);self.reports.remove(&id);}
    pub fn reports(&self)->Vec<NavigationReport>{self.reports.values().cloned().collect()}
    pub fn waypoint(&mut self,service:&TerrainService<'_>,s:&ActorSnapshot,o:&MissionOrder,p:&FormationStation,token:OwnershipToken,g:&RouteMovementGuard)->Option<Point2>{
        if self.order.as_ref()!=Some(o){
            self.routes.clear();self.reports.clear();
            if self.order.as_ref().is_some_and(|old|old.key()==o.key()){return None;}
            self.order=Some(o.clone());
        }
        let Some(c)=Context::new(service,s,o,p,g)else{
            self.invalidate(p.unit);
            self.reports.insert(p.unit,NavigationReport{unit:p.unit,mission:o.key(),epoch:token.epoch,planned_at:s.tick,reason:"current_geometry_unknown_or_invalid",from:s.own(p.unit).map(|u|u.position),waypoint:None,remaining:vec![],cursor:0,generation:self.generation,candidate_paths:0,segment_queries:0,proposed:None,issued:None});
            return None;
        };
        let mut work=Work::default();let mut reason="local_body_detour";
        if self.routes.get(&p.unit).is_some_and(|r|r.token!=token||r.station!=*p){self.invalidate(p.unit);}
        let mut retained=None;
        if let Some(r)=self.routes.get(&p.unit){
            // Advancing is monotone. A popped waypoint just outside0.5 may be
            // skipped only when the NEW actual chord and all suffix legs admit.
            for cursor in (r.cursor..r.points.len()).rev(){
                let mut path=vec![c.from];path.extend_from_slice(&r.points[cursor..]);
                if c.admit(&path,&mut work){retained=Some(cursor);break;}
            }
        }
        if let Some(cursor)=retained {
            let r=self.routes.get_mut(&p.unit).unwrap();
            if r.cursor!=cursor{r.issued=None;}
            r.cursor=cursor;r.proposed=None;
            reason="retained_current_admitted_cursor";
        }else{
            self.routes.remove(&p.unit);
            if let Some(path)=local(&c,&mut work){
                self.generation=self.generation.saturating_add(1);
                self.routes.insert(p.unit,Intent{token,station:p.clone(),points:path[1..].to_vec(),cursor:0,generation:self.generation,proposed:None,issued:None});
            }else{
                reason="bounded_local_unavailable_coarse_fallback";
                let point=super::coarse_waypoint(service,s,o,p,g);
                if point.is_some(){
                    self.reports.insert(p.unit,NavigationReport{unit:p.unit,mission:o.key(),epoch:token.epoch,planned_at:s.tick,reason,from:Some(c.from),waypoint:point,remaining:vec![],cursor:0,generation:self.generation,candidate_paths:work.paths,segment_queries:work.segments,proposed:None,issued:None});
                    return point;
                }
                if let Some(path)=corridor(&c,&mut work){
                    reason="aggregate_current_shape_corridor";
                    self.generation=self.generation.saturating_add(1);
                    self.routes.insert(p.unit,Intent{token,station:p.clone(),points:path[1..].to_vec(),cursor:0,generation:self.generation,proposed:None,issued:None});
                }else{
                    reason="bounded_all_navigation_stages_unavailable";
                    self.reports.insert(p.unit,NavigationReport{unit:p.unit,mission:o.key(),epoch:token.epoch,planned_at:s.tick,reason,from:Some(c.from),waypoint:None,remaining:vec![],cursor:0,generation:self.generation,candidate_paths:work.paths,segment_queries:work.segments,proposed:None,issued:None});
                    return None;
                }
            }
        }
        let r=self.routes.get(&p.unit).unwrap();let point=r.points[r.cursor];
        self.reports.insert(p.unit,NavigationReport{unit:p.unit,mission:o.key(),epoch:token.epoch,planned_at:s.tick,reason,from:Some(c.from),waypoint:Some(point),remaining:r.points[r.cursor..].to_vec(),cursor:r.cursor,generation:r.generation,candidate_paths:work.paths,segment_queries:work.segments,proposed:None,issued:r.issued});
        Some(point)
    }
    pub fn proposal(&mut self,id:UnitId,pid:ProposalId,command:&CoreCommand,tick:Tick){
        let CoreCommand::CombatIntent{destination:Some(point),target:None,pursuit:false,..}=command else{return;};
        if let Some(r)=self.routes.get_mut(&id).filter(|r|r.points[r.cursor]==*point){r.proposed=Some((pid,tick));if let Some(report)=self.reports.get_mut(&id){report.proposed=r.proposed;}}
    }
    pub fn issued(&mut self,o:&MissionOrder,s:&ActorSnapshot,commands:&[CommandProposal]){
        if self.order.as_ref()!=Some(o){return;}
        for p in commands{
            let id=p.command.unit();
            let CoreCommand::CombatIntent{destination:Some(point),target:None,pursuit:false,..}=&p.command else{continue;};
            if let Some(r)=self.routes.get_mut(&id).filter(|r|r.token.owner==p.owner&&r.token.epoch==p.epoch&&p.mission==Some(o.key())&&r.points[r.cursor]==*point&&r.proposed.is_some_and(|(pid,_)|pid==p.id)){
                r.issued=Some((p.id,s.tick));if let Some(report)=self.reports.get_mut(&id){report.issued=r.issued;}
            }
        }
    }
}

#[cfg(test)]
#[allow(dead_code, reason = "Frozen legacy navigation exposes helpers unused by this control subset.")]
#[expect(clippy::explicit_counter_loop, clippy::collapsible_if, reason = "Preserve the exact frozen legacy navigation negative control implementation.")]
#[path="../../tests/support/refuge_screen_navigation_v12.rs"]
mod corridor_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn four_blocker_candidate_bound_includes_direct_without_an_untried_129th_path(){
        let bodies=Shapes{rectangles:vec![],circles:[1200.,1300.,1400.,1500.].into_iter().map(|x|CircleBody{center:Point2::new(x,500.),radius:10.}).collect(),obstacles:vec![],own_rectangles:Default::default(),own_circles:Default::default()};
        let from=Point2::new(1800.,500.);let to=Point2::new(900.,500.);let paths=bounded_candidates(from,to,15.,&bodies);
        assert_eq!(paths.len(),128,"the fixed four-blocker set exercises its complete declared maximum");assert!(!paths.contains(&vec![from,to]));assert!(paths.iter().all(|p|p.len()<=4));
        let clear_from=Point2::new(1800.,800.);let clear_to=Point2::new(900.,800.);assert_eq!(bounded_candidates(clear_from,clear_to,15.,&bodies),vec![vec![clear_from,clear_to]]);
    }
    fn frame(tick:u64)->(ActorSnapshot,MissionOrder,FormationStation,OwnershipToken){
        let trace:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-navigation-410-440.json")).unwrap();
        let row=trace["frames"].as_array().unwrap().iter().find(|f|f["tick"]==tick).unwrap();
        let mut s:ActorSnapshot=serde_json::from_value(trace["snapshot_template"].clone()).unwrap();s.tick=Tick(tick);s.contacts.clear();
        for u in &mut s.units{let r=row["own"].as_array().unwrap().iter().find(|r|r["id"]==u.id.0).unwrap();u.position=serde_json::from_value(r["position"].clone()).unwrap();u.health=r["health"].as_f64().unwrap()as f32;u.active=r["active"].as_bool().unwrap();}
        s.own_kinematics=serde_json::from_value(row["actor_kinematics"].clone()).unwrap();s.own_ground_motion=serde_json::from_value(row["actor_ground_motion"].clone()).unwrap();s.own_ground_updates=serde_json::from_value(row["actor_ground_updates"].clone()).unwrap();s.own_static_occupancy=serde_json::from_value(row["actor_static_occupancy"].clone()).unwrap();s.own_route_grid=serde_json::from_value(row["actor_route_grid"].clone()).unwrap();s.validate().unwrap();
        let o:MissionOrder=serde_json::from_value(trace["order"].clone()).unwrap();let SuccessCondition::SettleFormation{stations,..}=&o.success else{panic!()};let p=stations.iter().find(|p|p.unit==UnitId(4294967296)).unwrap().clone();let r=row["controlled_ownership"].as_array().unwrap().iter().find(|r|r["unit"]==p.unit.0).unwrap();let token=OwnershipToken{owner:ControllerId(r["owner"].as_u64().unwrap()),epoch:r["epoch"].as_u64().unwrap()};(s,o,p,token)
    }
    #[test]
    fn captured411_path_is_local_current_body_clear_and_hard_work_bounded(){
        let(s,o,p,t)=frame(411);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let mut ledger=RefugeNavigationLedger::default();
        let to=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();let intent=&ledger.routes[&p.unit];let guard=RouteMovementGuard::default();let ctx=Context::new(&terrain,&s,&o,&p,&guard).unwrap();let mut path=vec![ctx.from];path.extend_from_slice(&intent.points);
        assert!(to.distance(p.position)<ctx.from.distance(p.position));assert!(cost(&path)<ctx.from.distance(p.position)as f64+128.);assert!(ctx.admit(&path,&mut Work::default()));let report=&ledger.reports[&p.unit];assert!(report.candidate_paths<=128&&report.segment_queries<=384);assert_eq!(o.deadline,Tick(1740));assert_eq!(o.expires,Tick(1800));eprintln!("SOURCE_CAPTURED411_LOCAL {path:?} cost={} original_straight={} noWorld",cost(&path),distance(ctx.from,p.position));
    }
    #[test]
    fn captured_settling_peer_does_not_revisit_a_retained_cursor_backwards(){
        let mut ledger=RefugeNavigationLedger::default();let mut previous=None;
        for tick in 411..=440{
            let(s,o,p,t)=frame(tick);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let to=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();let r=&ledger.routes[&p.unit];if let Some((generation,cursor))=previous&& generation==r.generation{assert!(r.cursor>=cursor);}
            let guard=RouteMovementGuard::default();let ctx=Context::new(&terrain,&s,&o,&p,&guard).unwrap();let mut path=vec![ctx.from];path.extend_from_slice(&r.points[r.cursor..]);assert!(ctx.admit(&path,&mut Work::default()));assert!(to.distance(p.position)<s.own(p.unit).unwrap().position.distance(p.position));previous=Some((r.generation,r.cursor));
        }
    }
    #[test]
    fn popped_intermediate_just_outside_half_unit_skips_only_new_admitted_forward_chord(){
        let(mut s,o,p,t)=frame(411);let mut ledger=RefugeNavigationLedger::default();let point={let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap()};
        let generation=ledger.routes[&p.unit].generation;let cursor=ledger.routes[&p.unit].cursor;
        s.units.iter_mut().find(|u|u.id==p.unit).unwrap().position=Point2::new(point.x+0.5003,point.z);
        let from=s.own(p.unit).unwrap().position;assert!(from.distance(point)>0.5);
        s.own_ground_motion.insert(p.unit,OwnGroundMotion{route_destination:None,drive_speed:Some(DriveSpeedInterval{lower:0.,upper:0.}),braking_only:true});
        let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let to=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();
        assert_eq!(to,p.position);assert_eq!(ledger.routes[&p.unit].generation,generation);assert!(ledger.routes[&p.unit].cursor>cursor);
        let SuccessCondition::SettleFormation{tolerance,..}=o.success else{panic!()};assert_eq!(tolerance,4.);
    }
    #[test]
    fn unknown_body_fact_and_changed_authority_invalidate_intent(){
        let(mut s,o,p,t)=frame(411);let mut ledger=RefugeNavigationLedger::default();
        {let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();}
        s.own_static_occupancy.clear();let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();assert_eq!(ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()),None);assert!(!ledger.routes.contains_key(&p.unit));
        let(s,o,p,t)=frame(411);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();let before=ledger.routes[&p.unit].generation;
        let changed=OwnershipToken{epoch:t.epoch+1,..t};ledger.waypoint(&terrain,&s,&o,&p,changed,&Default::default()).unwrap();assert!(ledger.routes[&p.unit].generation>before);assert_eq!(ledger.routes[&p.unit].issued,None);
        let mut altered=o.clone();altered.deadline=Tick(o.deadline.0+1);assert_eq!(ledger.waypoint(&terrain,&s,&altered,&p,changed,&Default::default()),None);assert!(ledger.routes.is_empty());
    }
    #[test]
    fn proposal_is_not_final_issue_and_old_epoch_cannot_claim_issue(){
        let(s,o,p,t)=frame(411);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let mut ledger=RefugeNavigationLedger::default();let to=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();let command=CoreCommand::CombatIntent{unit:p.unit,destination:Some(to),target:None,pursuit:false};ledger.proposal(p.unit,ProposalId(17),&command,s.tick);assert_eq!(ledger.reports[&p.unit].issued,None);ledger.issued(&o,&s,&[]);assert_eq!(ledger.reports[&p.unit].issued,None);
        let mut proposal=CommandProposal{id:ProposalId(17),owner:t.owner,epoch:t.epoch+1,mission:Some(o.key()),valid_until:o.expires,command};ledger.issued(&o,&s,&[proposal.clone()]);assert_eq!(ledger.reports[&p.unit].issued,None);proposal.epoch=t.epoch;ledger.issued(&o,&s,&[proposal]);assert_eq!(ledger.reports[&p.unit].issued,Some((ProposalId(17),s.tick)));
    }
    #[test]
    fn fixed_guard_and_new_corner_blocker_never_reuse_old_clearance(){
        let(mut s,o,p,t)=frame(411);let mut ledger=RefugeNavigationLedger::default();let target={let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap()};let from=s.own(p.unit).unwrap().position;let middle=Point2::new((from.x+target.x)*0.5,(from.z+target.z)*0.5);
        s.known_static_blockers=Some(std::sync::Arc::new(crate::static_blockers::StaticBlockerInventory::known(s.map_size,vec![crate::static_blockers::PublicBlocker{min:Point2::new(middle.x-4.,middle.z-4.),max:Point2::new(middle.x+4.,middle.z+4.),blocks_movement:true,crushable:false}])));
        let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let changed=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default());assert_ne!(changed,Some(target));
        let guard=RouteMovementGuard{fixed:true,..Default::default()};assert_eq!(ledger.waypoint(&terrain,&s,&o,&p,t,&guard),None);assert!(ledger.routes.is_empty());
    }
    #[test]
    fn advanced_cursor_cannot_inherit_an_old_waypoint_issue_witness(){
        let(mut s,o,p,t)=frame(411);let mut ledger=RefugeNavigationLedger::default();let point={let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap()};
        let command=CoreCommand::CombatIntent{unit:p.unit,destination:Some(point),target:None,pursuit:false};ledger.proposal(p.unit,ProposalId(17),&command,s.tick);ledger.issued(&o,&s,&[CommandProposal{id:ProposalId(17),owner:t.owner,epoch:t.epoch,mission:Some(o.key()),valid_until:o.expires,command}]);assert!(ledger.reports[&p.unit].issued.is_some());
        s.units.iter_mut().find(|u|u.id==p.unit).unwrap().position=Point2::new(point.x+0.5003,point.z);
        let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let next=ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();assert_eq!(next,p.position);assert_eq!(ledger.reports[&p.unit].issued,None);
        ledger.proposal(p.unit,ProposalId(18),&CoreCommand::CombatIntent{unit:p.unit,destination:Some(next),target:None,pursuit:false},s.tick);ledger.issued(&o,&s,&[]);assert_eq!(ledger.reports[&p.unit].issued,None,"suppressed new waypoint must not inherit old actual issue");
    }
    fn synthetic(count:usize,seed:usize)->(ActorSnapshot,MissionOrder,FormationStation,OwnershipToken){
        let(base,mut o,_,t)=frame(411);let mut s=ActorSnapshot::empty(0,Tick(411),base.map_size);s.known_terrain=base.known_terrain.clone();s.known_static_blockers=base.known_static_blockers.clone();s.own_route_grid=base.own_route_grid;
        for i in 0..count{
            let radius=[11.,18.,27.,33.][(i+seed)%4];let name=format!("synthetic-body-{radius}");let mut profile=base.profiles["armwar"].clone();profile.name=name.clone();profile.combat.radius=radius;s.profiles.insert(name.clone(),profile.clone());let id=UnitId(i as u64+1);
            let position=if i==0{Point2::new(2300.,1000.)}else{Point2::new(2200.+(i%8)as f32*80.,100.+(i/8)as f32*80.)};
            s.units.push(OwnUnit{id,definition:name.clone(),position,health:profile.health,max_health:profile.health,active:true,role:UnitRole::Combat,range:profile.range,speed:profile.speed});
            s.own_movement_classes.insert(id,"tank2".into());s.own_kinematics.insert(id,OwnKinematics{heading:0.,realized_velocity:Some(Point2::default())});
        }
        let ids=s.units.iter().map(|u|u.id).collect::<Vec<_>>();let(region,stations)=super::super::layout(&s,&ids,Point2::new(1400.,720.),96.).unwrap();let p=stations[0].clone();o.success=SuccessCondition::SettleFormation{region,stations,spacing:96.,tolerance:4.,max_speed:1.};
        // An unrelated owned body genuinely blocks the emitted unit's direct
        // chord, outside all final destinations. This is synthetic geometry, not a change to any frozen native input.
        let from=s.own(p.unit).unwrap().position;let position=Point2::new(from.x+(p.position.x-from.x)*0.25,from.z+(p.position.z-from.z)*0.25);let mut profile=base.profiles["armwar"].clone();profile.name="synthetic-foreign".into();profile.combat.radius=15.;s.profiles.insert(profile.name.clone(),profile.clone());s.units.push(OwnUnit{id:UnitId(900000),definition:profile.name,position,health:1000.,max_health:1000.,active:true,role:UnitRole::Combat,range:325.,speed:45.});s.own_movement_classes.insert(UnitId(900000),"tank2".into());s.validate().unwrap();o.validate(s.tick).unwrap();(s,o,p,t)
    }
    #[test]
    fn heterogeneous_seeded_cohorts_have_current_full_union_paths_without_tiny_clump_goals(){
        for count in [5,13,25,53]{for seed in [7,1048,1399]{
            let(s,o,p,t)=synthetic(count,seed);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let guard=RouteMovementGuard::default();let ctx=Context::new(&terrain,&s,&o,&p,&guard).unwrap();assert!(!physical(&[ctx.from,p.position],p.radius,&ctx.bodies));
            let mut ledger=RefugeNavigationLedger::default();let to=ledger.waypoint(&terrain,&s,&o,&p,t,&guard).unwrap();let r=&ledger.routes[&p.unit];let mut path=vec![ctx.from];path.extend_from_slice(&r.points);assert!(ctx.admit(&path,&mut Work::default()));assert_ne!(to,p.position);assert!(path.len()<=4);assert!(ledger.reports[&p.unit].candidate_paths<=128);let SuccessCondition::SettleFormation{stations,spacing,..}=&o.success else{panic!()};assert_eq!(stations.len(),count);assert_eq!(*spacing,96.);
        }}
    }
    #[test]
    fn local_path_source_cost_is_measured_for_small_large_groups_on_flat_map_only(){
        for count in [5,53]{
            let(s,o,p,t)=synthetic(count,7);let terrain=s.known_terrain.as_ref().unwrap().service().unwrap();let started=std::time::Instant::now();let mut examined=0;
            for _ in 0..20{let mut ledger=RefugeNavigationLedger::default();ledger.waypoint(&terrain,&s,&o,&p,t,&Default::default()).unwrap();examined=examined.max(ledger.reports[&p.unit].candidate_paths);}
            let micros=started.elapsed().as_micros();eprintln!("V8_SOURCE_NAV_COST named={count} known_bodies={} 20samples total_us={micros} mean_us={} candidate_paths={examined}; one-unit local search only, flat2x2, no World/episode/general-terrain performance",s.units.len(),micros/20);
        }
    }

}
