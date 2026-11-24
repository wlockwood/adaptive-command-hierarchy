//! Finite nomination only. Every returned leg still needs original admission.
//! This module is a child of navigation; no future body clearance is assumed.
#[cfg(test)]
#[allow(dead_code, reason = "Storage replay uses only the storage subset of shared source facts.")]
#[expect(clippy::field_reassign_with_default, reason = "Preserve the frozen source-storage replay implementation.")]
#[path="../../tests/support/refuge_native53_storage_v1.rs"]
mod native53_storage_tests;
use super::*;
use std::cmp::Ordering;
#[path="refuge_formation_goal_roadmap.rs"]
mod goal_directed;

pub const MAX_DISCOVERY_OPERATIONS:usize=4_194_304;
pub const MAX_ROUTE_DISCOVERY_OPERATIONS:usize=262_144;
pub const MAX_ROADMAP_POINTS:usize=64;
const BODIES:usize=128;
const GAPS:usize=512;
const LINES:usize=96;
const RUNS:usize=8192;
const BASE_NODES:usize=512;
const VERTICES:usize=704;
const EDGES:usize=4096;
const HEAP:usize=4096;
const ATTEMPTS:usize=16;
const SCRATCH_BYTES:usize=2*1024*1024;
const NONE:usize=usize::MAX;

#[derive(Clone,Debug)]
pub struct DiscoveryBudget {remaining:usize,used:usize,peak_scratch:usize}
impl Default for DiscoveryBudget {fn default()->Self{Self::with_limit(MAX_DISCOVERY_OPERATIONS)}}
impl DiscoveryBudget {
    pub fn with_limit(limit:usize)->Self{Self{remaining:limit.min(MAX_DISCOVERY_OPERATIONS),used:0,peak_scratch:0}}
    pub fn remaining(&self)->usize{self.remaining}
    pub fn used(&self)->usize{self.used}
    pub fn peak_scratch_bytes(&self)->usize{self.peak_scratch}
}
struct Discovery<'a> {shared:&'a mut DiscoveryBudget,used:usize,base_scratch:usize}
impl<'a> Discovery<'a> {
    fn new(shared:&'a mut DiscoveryBudget)->Result<Self,LocalDetourFailure>{Self::continuing(shared,0)}
    fn continuing(shared:&'a mut DiscoveryBudget,used:usize)->Result<Self,LocalDetourFailure>{
        let mut w=Self{shared,used,base_scratch:0};w.charge(32)?;
        // All vectors below have these fixed capacities before their first
        // insert. This sum includes simultaneously live graph + route scratch.
        // A further512KiB conservatively reserves bounded shape collection,
        // BTreeMap nodes, vector headers and simultaneously live temporaries.
        let bytes=512*1024+LINES*std::mem::size_of::<Lane>()+RUNS*std::mem::size_of::<Run>()
            +BASE_NODES*(std::mem::size_of::<Point2>()+std::mem::size_of::<usize>())
            +GAPS*std::mem::size_of::<Point2>()+BODIES*(std::mem::size_of::<f64>()+std::mem::size_of::<CircleBody>())
            +4*BODIES*std::mem::size_of::<(f64,f64)>()+2*LINES*std::mem::size_of::<f32>()
            +VERTICES*(std::mem::size_of::<Point2>()+4*std::mem::size_of::<usize>()+std::mem::size_of::<f64>()+std::mem::size_of::<LanePoint>())
            +EDGES*std::mem::size_of::<Edge>()+HEAP*std::mem::size_of::<HeapItem>()
            +2*LINES*std::mem::size_of::<Foot>()+(MAX_ROADMAP_POINTS+2*ATTEMPTS)*std::mem::size_of::<usize>();
        if bytes>SCRATCH_BYTES{return Err(LocalDetourFailure::DiscoveryStorage);}
        w.base_scratch=bytes;
        w.shared.peak_scratch=w.shared.peak_scratch.max(bytes);Ok(w)
    }
    fn charge(&mut self,n:usize)->Result<(),LocalDetourFailure>{
        if n>self.shared.remaining||n>MAX_ROUTE_DISCOVERY_OPERATIONS.saturating_sub(self.used){return Err(LocalDetourFailure::DiscoveryBudget);}
        self.shared.remaining-=n;self.shared.used+=n;self.used+=n;Ok(())
    }
}
fn push<T>(v:&mut Vec<T>,item:T,limit:usize,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    w.charge(1)?;if v.len()>=limit||v.capacity()<limit{return Err(LocalDetourFailure::DiscoveryStorage);}v.push(item);Ok(())
}
fn passes(n:usize,paths:&mut usize,legs:&mut usize)->Result<(),LocalDetourFailure>{
    if *paths<n||*legs<n{return Err(LocalDetourFailure::SharedBudget);}*paths-=n;*legs-=n;Ok(())
}
fn point_cmp(a:Point2,b:Point2)->Ordering{a.x.total_cmp(&b.x).then_with(||a.z.total_cmp(&b.z))}
fn sorted_unique<T:Copy>(v:&mut Vec<T>,value:T,limit:usize,w:&mut Discovery<'_>,cmp:impl Fn(T,T)->Ordering)->Result<(),LocalDetourFailure>{
    let(mut lo,mut hi)=(0,v.len());
    while lo<hi{w.charge(1)?;let mid=(lo+hi)/2;match cmp(v[mid],value){Ordering::Less=>lo=mid+1,Ordering::Greater=>hi=mid,Ordering::Equal=>return Ok(())}}
    if v.len()>=limit||v.capacity()<limit{return Err(LocalDetourFailure::DiscoveryStorage);}
    w.charge(v.len()-lo+1)?;v.insert(lo,value);Ok(())
}
fn line_coordinate(v:&mut Vec<f32>,other_lines:usize,value:f32,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    let(mut lo,mut hi)=(0,v.len());while lo<hi{w.charge(1)?;let m=(lo+hi)/2;match v[m].total_cmp(&value){Ordering::Less=>lo=m+1,Ordering::Greater=>hi=m,Ordering::Equal=>return Ok(())}}
    // The combined H+V limit is checked BEFORE either line set mutates.
    if v.len().saturating_add(other_lines)>=LINES||v.capacity()<LINES{return Err(LocalDetourFailure::DiscoveryStorage);}
    w.charge(v.len()-lo+1)?;v.insert(lo,value);Ok(())
}
// Conservative BTreeMap comparison/node-shift bounds. The source collector's
// maps use bounded scalar IDs or source definition keys; no data-dependent
// comparison loop is hidden behind a single nominal collector pass. These
// are logical key comparisons/node moves, not byte-level CPU instructions.
fn map_lookup_work(n:usize)->usize{11*(usize::BITS as usize-n.max(1).leading_zeros()as usize+1)}
fn map_insert_work(n:usize)->usize{32*(usize::BITS as usize-n.max(1).leading_zeros()as usize+1)}
fn collect_precharged(own_fixed:usize,own_units:usize,map_work:usize,w:&mut Discovery<'_>,collect:impl FnOnce()->Option<Shapes>)->Result<Shapes,LocalDetourFailure>{
    w.charge(own_fixed*own_units)?;
    w.charge(map_work)?;
    collect().ok_or(LocalDetourFailure::UnknownGeometry)
}
fn checked_shape_collection(s:&ActorSnapshot,w:&mut Discovery<'_>,collect:impl FnOnce()->Option<Shapes>)->Result<Shapes,LocalDetourFailure>{
    let inventory=s.known_static_blockers.as_ref().ok_or(LocalDetourFailure::UnknownGeometry)?;
    let crate::static_blockers::BlockerInventory::Known{blockers}=&inventory.inventory else{return Err(LocalDetourFailure::UnknownGeometry)};
    if s.units.len().saturating_add(s.contacts.len())>BODIES||blockers.len()>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
    let(mut rectangles,mut circles,mut own_count,mut own_fixed)=(0usize,0usize,0usize,0usize);
    for b in blockers{w.charge(1)?;if b.blocks_movement{if rectangles>=BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}rectangles+=1;}}
    for unit in &s.units{w.charge(1)?;if unit.health<=0.{continue;}
        w.charge(map_lookup_work(s.profiles.len()))?;
        let profile=s.profiles.get(&unit.definition).ok_or(LocalDetourFailure::UnknownGeometry)?;
        let fixed=matches!(profile.role,UnitRole::Factory|UnitRole::Structure)||(profile.role==UnitRole::Builder&&profile.speed==0.);
        if circles>=BODIES||fixed&&rectangles>=BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}circles+=1;own_count+=1;if fixed{rectangles+=1;own_fixed+=1;}
    }
    // Includes comparisons for stale/noncurrent contacts skipped by the source iterator.
    w.charge(s.contacts.len())?;
    for contact in s.current_contacts(){w.charge(1+map_lookup_work(s.profiles.len()))?;let profile=s.profile_for_contact(contact).ok_or(LocalDetourFailure::UnknownGeometry)?;
        let fixed=matches!(profile.role,UnitRole::Factory|UnitRole::Structure)||(profile.role==UnitRole::Builder&&profile.speed==0.);
        if circles>=BODIES||fixed&&rectangles>=BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}circles+=1;if fixed{rectangles+=1;}
    }
    // OwnStaticOccupancy::valid_for calls ActorSnapshot::own (a linear scan)
    // and another profile lookup for EVERY fixed own body. Precharge the full
    // upper bound, not only the outer shape-collection passes.
    let maps=(circles+own_fixed)*map_lookup_work(s.profiles.len())
        +own_fixed*map_lookup_work(s.own_static_occupancy.len())
        +own_count*map_insert_work(own_count)+own_fixed*map_insert_work(own_fixed);
    // The actual collector is invoked only after the total across ALL sources
    // fits. Production supplies the unchanged current-shape collector below.
    collect_precharged(own_fixed,s.units.len(),maps,w,collect)
}

#[derive(Clone,Copy)]
struct Lane {horizontal:bool,c:f32,first:usize,end:usize}
#[derive(Clone,Copy)]
struct Run {lo:f64,hi:f64}
pub(crate) struct Roadmap {lanes:Vec<Lane>,runs:Vec<Run>,nodes:Vec<Point2>,lookup:Vec<usize>,nearest:f64,bodies:Shapes,goal_scope:Option<(UnitId,Point2)>}
impl Roadmap {
    pub(super) fn build(s:&ActorSnapshot,region:Region,radius:f32,paths:&mut usize,legs:&mut usize,shared:&mut DiscoveryBudget)->Result<Self,LocalDetourFailure>{
        // Refuse before shape-discovery allocations when public inputs exceed
        // this new family's capacity. The unchanged legacy path ran first.
        if s.units.len().saturating_add(s.contacts.len())>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        let inventory=s.known_static_blockers.as_ref().ok_or(LocalDetourFailure::UnknownGeometry)?;
        let crate::static_blockers::BlockerInventory::Known{blockers}= &inventory.inventory else{return Err(LocalDetourFailure::UnknownGeometry)};
        if blockers.len()>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        let mut w=Discovery::new(shared)?;
        // Precharge the bounded source shape collection/validation passes.
        // Includes inventory/filter/obstacle-copy passes and conservative
        // bounded Vec growth/move work, in addition to explicit map/scans below.
        w.charge(16*(s.units.len()+s.contacts.len()+blockers.len()))?;
        let bodies=checked_shape_collection(s,&mut w,||shapes(s,&BTreeSet::new()))?;
        if bodies.circles.len()>BODIES||bodies.rectangles.len()>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        for c in &bodies.circles{w.charge(1)?;if !c.center.finite()||!c.radius.is_finite()||c.radius<0.{return Err(LocalDetourFailure::UnknownGeometry);}}
        for r in &bodies.rectangles{w.charge(1)?;if !r.min.finite()||!r.max.finite()||r.min.x>r.max.x||r.min.z>r.max.z{return Err(LocalDetourFailure::UnknownGeometry);}}
        let n=bodies.own_circles.len();if n<2{return Err(LocalDetourFailure::PerRouteLimit);}
        let total=bodies.circles.len()+bodies.rectangles.len();
        let mut owned=Vec::with_capacity(BODIES);
        for index in bodies.own_circles.values(){w.charge(1)?;push(&mut owned,bodies.circles[*index],BODIES,&mut w)?;}
        let mut nearest=Vec::with_capacity(BODIES);
        // Counted insertion preserves repeated nearest-distance samples.
        for (i,a) in owned.iter().enumerate(){
            let mut best=f64::INFINITY;
            for (j,b)in owned.iter().enumerate(){w.charge(1)?;if i!=j{best=best.min(distance(a.center,b.center));}}
            let mut at=nearest.len();while at>0{w.charge(1)?;if nearest[at-1]<=best{break;}at-=1;}
            w.charge(nearest.len()-at+1)?;if nearest.len()>=BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}nearest.insert(at,best);
        }
        let mid=nearest.len()/2;let median=if nearest.len()%2==0{(nearest[mid-1]+nearest[mid])*0.5}else{nearest[mid]};
        if !median.is_finite()||median<=0.{return Err(LocalDetourFailure::UnknownGeometry);}
        passes((n*(n-1)/2).div_ceil(total),paths,legs)?;
        let mut gaps=Vec::with_capacity(GAPS);
        for i in 0..owned.len(){for j in i+1..owned.len(){
            w.charge(1)?;let(a,b)=(owned[i],owned[j]);let d=distance(a.center,b.center);
            if d<=1.5*median&&d-f64::from(a.radius+b.radius+2.*radius)>0.{
                push(&mut gaps,Point2::new((a.center.x+b.center.x)*0.5,(a.center.z+b.center.z)*0.5),GAPS,&mut w)?;
            }
        }}
        let mut h=Vec::with_capacity(LINES);let mut v=Vec::with_capacity(LINES);
        for g in gaps{w.charge(1)?;line_coordinate(&mut h,v.len(),(g.z*1000.).round()/1000.,&mut w)?;line_coordinate(&mut v,h.len(),(g.x*1000.).round()/1000.,&mut w)?;}
        let mut rm=Self{lanes:Vec::with_capacity(LINES),runs:Vec::with_capacity(RUNS),nodes:Vec::with_capacity(BASE_NODES),lookup:Vec::with_capacity(BASE_NODES),nearest:median,bodies,goal_scope:None};
        for (horizontal,coordinates)in[(true,&h),(false,&v)]{for c in coordinates{
            w.charge(1)?;passes(1,paths,legs)?;
            let first=rm.runs.len();rm.free_runs(horizontal,*c,region,s.map_size,radius,&mut w)?;
            let end=rm.runs.len();push(&mut rm.lanes,Lane{horizontal,c:*c,first,end},LINES,&mut w)?;
        }}
        passes((h.len()*v.len()).div_ceil(total),paths,legs)?;
        for (hi,z)in h.iter().enumerate(){for (vi,x)in v.iter().enumerate(){
            w.charge(1)?;
            if rm.run_of(hi,f64::from(*x),&mut w)?.is_some()&&rm.run_of(h.len()+vi,f64::from(*z),&mut w)?.is_some(){
                let id=rm.nodes.len();push(&mut rm.nodes,Point2::new(*x,*z),BASE_NODES,&mut w)?;
                let mut at=rm.lookup.len();while at>0{w.charge(1)?;if point_cmp(rm.nodes[rm.lookup[at-1]],rm.nodes[id])!=Ordering::Greater{break;}at-=1;}
                w.charge(rm.lookup.len()-at+1)?;if rm.lookup.len()>=BASE_NODES{return Err(LocalDetourFailure::DiscoveryStorage);}rm.lookup.insert(at,id);
            }
        }}
        Ok(rm)
    }
    fn run_of(&self,lane:usize,t:f64,w:&mut Discovery<'_>)->Result<Option<usize>,LocalDetourFailure>{
        let l=self.lanes[lane];for i in l.first..l.end{w.charge(1)?;let r=self.runs[i];if r.lo<=t&&t<=r.hi{return Ok(Some(i));}}Ok(None)
    }
    fn free_runs(&mut self,horizontal:bool,c:f32,region:Region,size:Point2,radius:f32,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
        let(cc,extent,axis)=if horizontal{(region.center.z,size.z,region.center.x)}else{(region.center.x,size.x,region.center.z)};
        let lim=f64::from(region.radius+0.01);let offset=f64::from(c)-f64::from(cc);
        if offset.abs()>lim||c<radius||c+radius>extent{return Ok(());}
        let span=(lim*lim-offset*offset).max(0.).sqrt();
        let long=if horizontal{size.x}else{size.z};let lo=f64::from(radius).max(f64::from(axis)-span);let hi=f64::from(long-radius).min(f64::from(axis)+span);
        let mut blocked=Vec::with_capacity(2*BODIES);
        for b in &self.bodies.circles{
            w.charge(1)?;let(center,cross)=if horizontal{(b.center.x,b.center.z)}else{(b.center.z,b.center.x)};
            let rho=f64::from(b.radius)+f64::from(radius);let delta=(f64::from(c)-f64::from(cross)).abs();
            if delta<=rho{let e=(rho*rho-delta*delta).max(0.).sqrt();sorted_unique(&mut blocked,(f64::from(center)-e,f64::from(center)+e),2*BODIES,w,|a,b|a.0.total_cmp(&b.0).then_with(||a.1.total_cmp(&b.1)))?;}
        }
        for r in &self.bodies.rectangles{
            w.charge(1)?;let(a,b,cross_a,cross_b)=if horizontal{(r.min.x,r.max.x,r.min.z,r.max.z)}else{(r.min.z,r.max.z,r.min.x,r.max.x)};
            let delta=(f64::from(cross_a)-f64::from(c)).max(0.).max(f64::from(c)-f64::from(cross_b));let rr=f64::from(radius);
            if delta<=rr{let e=(rr*rr-delta*delta).max(0.).sqrt();sorted_unique(&mut blocked,(f64::from(a)-e,f64::from(b)+e),2*BODIES,w,|a,b|a.0.total_cmp(&b.0).then_with(||a.1.total_cmp(&b.1)))?;}
        }
        let mut merged:Vec<(f64,f64)>=Vec::with_capacity(2*BODIES);
        for (a,b)in blocked{w.charge(1)?;if let Some(last)=merged.last_mut().filter(|last|a<=last.1){last.1=last.1.max(b);}else{push(&mut merged,(a,b),2*BODIES,w)?;}}
        let mut cursor=lo;for(a,b)in merged{w.charge(1)?;if cursor<=a-0.5{push(&mut self.runs,Run{lo:cursor,hi:a-0.5},RUNS,w)?;}cursor=cursor.max(b+0.5);}
        if cursor<=hi{push(&mut self.runs,Run{lo:cursor,hi},RUNS,w)?;}Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame()->(ActorSnapshot,MissionOrder){let v:serde_json::Value=serde_json::from_str(include_str!("../../tests/fixtures/refuge-roadmap-53-v1.json")).unwrap();(serde_json::from_value(v["snapshot"].clone()).unwrap(),serde_json::from_value(v["order"].clone()).unwrap())}
    #[test]
    fn refuge_roadmap_frame_discovery_is_counted_and_storage_bounded(){
        let(s,o)=frame();let(mut paths,mut legs)=(8192,24576);let mut budget=DiscoveryBudget::default();
        let rm=Roadmap::build(&s,o.region,15.5,&mut paths,&mut legs,&mut budget).unwrap();
        assert_eq!(rm.lanes.len(),48);assert_eq!(rm.nodes.len(),251);assert_eq!((8192-paths,24576-legs),(79,79));
        assert!(budget.used()>0&&budget.used()<=MAX_ROUTE_DISCOVERY_OPERATIONS);assert!(budget.peak_scratch_bytes()<=SCRATCH_BYTES);
    }
    #[test]
    fn refuge_roadmap_zero_operation_and_oversized_input_refuse_before_graph_allocations(){
        let(mut s,o)=frame();let(mut paths,mut legs)=(8192,24576);let mut budget=DiscoveryBudget::with_limit(0);
        assert!(matches!(Roadmap::build(&s,o.region,15.5,&mut paths,&mut legs,&mut budget),Err(LocalDetourFailure::DiscoveryBudget)));assert_eq!(budget.used(),0);assert_eq!((paths,legs),(8192,24576));
        let unit=s.units[0].clone();s.units.resize(129,unit);let mut budget=DiscoveryBudget::default();
        assert!(matches!(Roadmap::build(&s,o.region,15.5,&mut paths,&mut legs,&mut budget),Err(LocalDetourFailure::DiscoveryStorage)));assert_eq!(budget.used(),0);assert_eq!(budget.peak_scratch_bytes(),0);
    }
    #[test]
    fn refuge_roadmap_fixed_vector_and_heap_limits_never_grow_after_exhaustion(){
        for limit in [GAPS,LINES,RUNS,BASE_NODES,VERTICES,EDGES,MAX_ROADMAP_POINTS]{
            let mut budget=DiscoveryBudget::default();let mut w=Discovery::new(&mut budget).unwrap();let mut v=vec![0usize;limit];let capacity=v.capacity();
            assert!(matches!(push(&mut v,1,limit,&mut w),Err(LocalDetourFailure::DiscoveryStorage)));assert_eq!(v.len(),limit);assert_eq!(v.capacity(),capacity);
        }
        let mut budget=DiscoveryBudget::default();let mut w=Discovery::new(&mut budget).unwrap();let mut heap=Vec::with_capacity(HEAP);
        for i in 0..HEAP{heap_push(&mut heap,HeapItem{distance:i as f64,sequence:i,vertex:0},&mut w).unwrap();}
        let capacity=heap.capacity();assert!(matches!(heap_push(&mut heap,HeapItem{distance:-1.,sequence:HEAP,vertex:0},&mut w),Err(LocalDetourFailure::DiscoveryStorage)));assert_eq!(heap.len(),HEAP);assert_eq!(heap.capacity(),capacity);
        let mut previous=-1.;while let Some(item)=heap_pop(&mut heap,&mut w).unwrap(){assert!(item.distance>=previous);previous=item.distance;}
    }
    #[test]
    fn refuge_roadmap_total_static_rectangle_overflow_refuses_before_collector(){
        let(mut s,_)=frame();let fixed=s.units.iter().filter(|u|{let p=&s.profiles[&u.definition];u.health>0.&&(matches!(p.role,UnitRole::Factory|UnitRole::Structure)||(p.role==UnitRole::Builder&&p.speed==0.))}).count();assert!(fixed>0&&fixed<BODIES);
        let map_size=s.map_size;let inventory=|count:usize|crate::static_blockers::StaticBlockerInventory::known(map_size,(0..count).map(|i|crate::static_blockers::PublicBlocker{min:Point2::new(8.+i as f32*2.,8.),max:Point2::new(9.+i as f32*2.,9.),blocks_movement:true,crushable:false}).collect());
        s.known_static_blockers=Some(std::sync::Arc::new(inventory(BODIES-fixed)));
        let mut budget=DiscoveryBudget::default();let mut w=Discovery::new(&mut budget).unwrap();
        let bodies=checked_shape_collection(&s,&mut w,||shapes(&s,&BTreeSet::new())).unwrap();assert_eq!(bodies.rectangles.len(),BODIES);
        s.known_static_blockers=Some(std::sync::Arc::new(inventory(BODIES-fixed+1)));
        let mut budget=DiscoveryBudget::default();let mut w=Discovery::new(&mut budget).unwrap();
        let called=std::cell::Cell::new(false);
        let result=checked_shape_collection(&s,&mut w,||{called.set(true);panic!("collector must not allocate129rectangles")});
        assert!(matches!(result,Err(LocalDetourFailure::DiscoveryStorage)));assert!(!called.get());
    }
    #[test]
    fn refuge_roadmap_horizontal_and_vertical_lines_share_one_preinsertion_cap(){
        let mut budget=DiscoveryBudget::default();let mut w=Discovery::new(&mut budget).unwrap();let mut h=Vec::with_capacity(LINES);let mut v=Vec::with_capacity(LINES);
        for i in 0..48{line_coordinate(&mut h,v.len(),i as f32,&mut w).unwrap();line_coordinate(&mut v,h.len(),i as f32,&mut w).unwrap();}
        assert_eq!(h.len()+v.len(),LINES);let before=(h.clone(),v.clone());
        assert!(matches!(line_coordinate(&mut h,v.len(),100.,&mut w),Err(LocalDetourFailure::DiscoveryStorage)));assert_eq!((h.clone(),v.clone()),before);
        line_coordinate(&mut h,v.len(),0.,&mut w).unwrap();assert_eq!(h.len()+v.len(),LINES);
        assert!(matches!(line_coordinate(&mut v,h.len(),100.,&mut w),Err(LocalDetourFailure::DiscoveryStorage)));assert_eq!((h,v),before);
    }
    #[test]
    fn refuge_roadmap_nested_own_lookup_scan_is_reserved_before_collector(){
        let(s,_)=frame();let fixed=s.units.iter().filter(|u|{let p=&s.profiles[&u.definition];u.health>0.&&(matches!(p.role,UnitRole::Factory|UnitRole::Structure)||(p.role==UnitRole::Builder&&p.speed==0.))}).count();
        let required=fixed*s.units.len();assert!(required>0);let mut budget=DiscoveryBudget::with_limit(32+required-1);let mut w=Discovery::new(&mut budget).unwrap();let called=std::cell::Cell::new(false);
        let result=collect_precharged(fixed,s.units.len(),0,&mut w,||{called.set(true);panic!("nested linear scans require full reservation before any collection")});
        assert!(matches!(result,Err(LocalDetourFailure::DiscoveryBudget)));assert!(!called.get());
        let mut budget=DiscoveryBudget::with_limit(32+required);let mut w=Discovery::new(&mut budget).unwrap();
        let result=collect_precharged(fixed,s.units.len(),0,&mut w,||None);assert!(matches!(result,Err(LocalDetourFailure::UnknownGeometry)));assert_eq!(budget.used(),32+required);
    }
}

#[derive(Clone,Copy)]
struct Foot {vertex:usize}
#[derive(Clone,Copy)]
struct LanePoint {run:usize,t:f64,vertex:usize}
#[derive(Clone,Copy)]
struct Edge {to:usize,distance:f64,next:usize}
#[derive(Clone,Copy)]
struct HeapItem {distance:f64,sequence:usize,vertex:usize}
fn heap_cmp(a:HeapItem,b:HeapItem)->Ordering{a.distance.total_cmp(&b.distance).then(a.sequence.cmp(&b.sequence))}
fn heap_push(heap:&mut Vec<HeapItem>,value:HeapItem,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    push(heap,value,HEAP,w)?;let mut i=heap.len()-1;
    while i>0{w.charge(1)?;let p=(i-1)/2;if heap_cmp(heap[p],heap[i])!=Ordering::Greater{break;}w.charge(1)?;heap.swap(i,p);i=p;}Ok(())
}
fn heap_pop(heap:&mut Vec<HeapItem>,w:&mut Discovery<'_>)->Result<Option<HeapItem>,LocalDetourFailure>{
    w.charge(1)?;if heap.is_empty(){return Ok(None);}let value=heap[0];let last=heap.pop().unwrap();if heap.is_empty(){return Ok(Some(value));}heap[0]=last;let mut i=0;
    loop{w.charge(1)?;let left=2*i+1;if left>=heap.len(){break;}let right=left+1;let mut child=left;if right<heap.len(){w.charge(1)?;if heap_cmp(heap[right],heap[left])==Ordering::Less{child=right;}}
        w.charge(1)?;if heap_cmp(heap[i],heap[child])!=Ordering::Greater{break;}w.charge(1)?;heap.swap(i,child);i=child;
    }Ok(Some(value))
}
fn vertex(points:&mut Vec<Point2>,lookup:&mut Vec<usize>,p:Point2,w:&mut Discovery<'_>)->Result<usize,LocalDetourFailure>{
    let(mut lo,mut hi)=(0,lookup.len());while lo<hi{w.charge(1)?;let m=(lo+hi)/2;match point_cmp(points[lookup[m]],p){Ordering::Less=>lo=m+1,Ordering::Greater=>hi=m,Ordering::Equal=>return Ok(lookup[m])}}
    let id=points.len();push(points,p,VERTICES,w)?;if lookup.len()>=VERTICES{return Err(LocalDetourFailure::DiscoveryStorage);}w.charge(lookup.len()-lo+1)?;lookup.insert(lo,id);Ok(id)
}
fn edge(edges:&mut Vec<Edge>,heads:&mut[usize],tails:&mut[usize],from:usize,to:usize,points:&[Point2],w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    let index=edges.len();push(edges,Edge{to,distance:distance(points[from],points[to]),next:NONE},EDGES,w)?;
    w.charge(1)?;if tails[from]==NONE{heads[from]=index;}else{edges[tails[from]].next=index;}tails[from]=index;Ok(())
}

impl Roadmap {
    pub(super) fn reusable_for(&self,unit:UnitId,to:Point2)->bool{
        self.goal_scope.is_none_or(|scope|scope==(unit,to))
    }
    fn physical_without(&self,circle:usize,rectangle:Option<usize>,path:&[Point2],radius:f32)->bool{
        let (before,after)=rectangle.map_or((self.bodies.rectangles.as_slice(),&[][..]),|i|(&self.bodies.rectangles[..i],&self.bodies.rectangles[i+1..]));
        shape::evaluate_path(path,radius,before,&self.bodies.circles[..circle],None,0,0).admission_clear()==Some(true)
            &&shape::evaluate_path(path,radius,after,&self.bodies.circles[circle+1..],None,0,0).admission_clear()==Some(true)
    }
    // Keep shared and per-route work ledgers explicit at this admission boundary.
    #[expect(clippy::too_many_arguments, reason = "Shared and per-route work ledgers stay explicit at this admission boundary.")]
    pub(super) fn route(&self,unit:UnitId,to:Point2,radius:f32,paths:&mut usize,legs:&mut usize,local_paths:&mut usize,local_legs:&mut usize,shared:&mut DiscoveryBudget,discovery_used:usize,mut admits:impl FnMut(Point2,Point2)->Option<bool>)->Result<Vec<Point2>,LocalDetourFailure>{
        if self.goal_scope.is_some_and(|scope|scope!=(unit,to)){return Err(LocalDetourFailure::UnknownGeometry);}
        let mut w=Discovery::continuing(shared,discovery_used)?;
        w.charge(map_lookup_work(self.bodies.own_circles.len())+map_lookup_work(self.bodies.own_rectangles.len()))?;
        let circle=*self.bodies.own_circles.get(&unit).ok_or(LocalDetourFailure::UnknownGeometry)?;
        let rectangle=self.bodies.own_rectangles.get(&unit).map(|(i,_)|*i);
        let from=self.bodies.circles[circle].center;
        if *local_paths+2>MAX_TOTAL_PATHS||*local_legs+2>MAX_SEGMENTS{return Err(LocalDetourFailure::PerRouteLimit);}
        passes(2,paths,legs)?;*local_paths+=2;*local_legs+=2;
        let mut points=Vec::with_capacity(VERTICES);let mut lookup=Vec::with_capacity(VERTICES);
        w.charge(self.nodes.len()+self.lookup.len())?;points.extend_from_slice(&self.nodes);lookup.extend_from_slice(&self.lookup);
        let origin=vertex(&mut points,&mut lookup,from,&mut w)?;let goal=vertex(&mut points,&mut lookup,to,&mut w)?;
        let mut origins=Vec::with_capacity(LINES);let mut goals=Vec::with_capacity(LINES);
        for (i,lane)in self.lanes.iter().enumerate(){for (p,list,is_origin)in[(from,&mut origins,true),(to,&mut goals,false)]{
            w.charge(1)?;let t=if lane.horizontal{p.x}else{p.z};if self.run_of(i,f64::from(t),&mut w)?.is_none(){continue;}
            let foot=if lane.horizontal{Point2::new(t,lane.c)}else{Point2::new(lane.c,t)};let d=distance(p,foot);if is_origin&&d>0.75*self.nearest{continue;}
            if self.goal_scope.is_some(){
                passes(1,paths,legs)?;w.charge(self.bodies.circles.len()+self.bodies.rectangles.len()+1)?;
                let path=if is_origin{[from,foot]}else{[foot,to]};
                if !self.physical_without(circle,rectangle,&path,radius){continue;}
            }
            let id=vertex(&mut points,&mut lookup,foot,&mut w)?;push(list,Foot{vertex:id},LINES,&mut w)?;
        }}
        let mut sorted=Vec::with_capacity(LINES);
        for foot in origins{sorted_unique(&mut sorted,foot,LINES,&mut w,|a,b|point_cmp(points[a.vertex],points[b.vertex]))?;}let origins=sorted;
        w.charge(2*VERTICES)?;let mut heads=vec![NONE;VERTICES];let mut tails=vec![NONE;VERTICES];let mut edges=Vec::with_capacity(EDGES);let mut lane_points=Vec::with_capacity(VERTICES);
        for (i,lane)in self.lanes.iter().enumerate(){
            lane_points.clear();for (id,p)in points.iter().enumerate(){w.charge(1)?;
                let(on,t)=if lane.horizontal{(p.z==lane.c,p.x)}else{(p.x==lane.c,p.z)};if !on{continue;}
                if let Some(run)=self.run_of(i,f64::from(t),&mut w)?{sorted_unique(&mut lane_points,LanePoint{run,t:f64::from(t),vertex:id},VERTICES,&mut w,|a,b|a.t.total_cmp(&b.t).then(a.vertex.cmp(&b.vertex)))?;}
            }
            for pair in lane_points.windows(2){w.charge(1)?;if pair[0].run==pair[1].run{edge(&mut edges,&mut heads,&mut tails,pair[0].vertex,pair[1].vertex,&points,&mut w)?;edge(&mut edges,&mut heads,&mut tails,pair[1].vertex,pair[0].vertex,&points,&mut w)?;}}
        }
        for f in origins{w.charge(1)?;if f.vertex!=origin{edge(&mut edges,&mut heads,&mut tails,origin,f.vertex,&points,&mut w)?;}}
        for f in goals{w.charge(1)?;if f.vertex!=goal{edge(&mut edges,&mut heads,&mut tails,f.vertex,goal,&points,&mut w)?;}}
        let mut blocked=Vec::with_capacity(ATTEMPTS);let mut heap=Vec::with_capacity(HEAP);w.charge(2*VERTICES)?;
        let mut distances=vec![f64::INFINITY;VERTICES];let mut prev=vec![NONE;VERTICES];let mut chain=Vec::with_capacity(MAX_ROADMAP_POINTS);
        for _ in 0..ATTEMPTS{
            w.charge(2*VERTICES+1)?;distances.fill(f64::INFINITY);prev.fill(NONE);heap.clear();distances[origin]=0.;let mut seq=0;
            heap_push(&mut heap,HeapItem{distance:0.,sequence:seq,vertex:origin},&mut w)?;
            while let Some(u)=heap_pop(&mut heap,&mut w)?{
                w.charge(1)?;
                if u.distance>distances[u.vertex]{continue;}
                if u.vertex==goal{break;}
                let mut e=heads[u.vertex];while e!=NONE{
                    w.charge(1)?;let next=edges[e];e=next.next;let mut refused=false;
                    for &(a,b)in &blocked{w.charge(1)?;if (a==u.vertex&&b==next.to)||(b==u.vertex&&a==next.to){refused=true;break;}}
                    if refused{continue;}let d=u.distance+next.distance;w.charge(1)?;
                    if d<distances[next.to]{distances[next.to]=d;prev[next.to]=u.vertex;seq+=1;heap_push(&mut heap,HeapItem{distance:d,sequence:seq,vertex:next.to},&mut w)?;}
                }
            }
            if !distances[goal].is_finite(){return Err(LocalDetourFailure::PerRouteLimit);}
            chain.clear();let mut at=goal;push(&mut chain,at,MAX_ROADMAP_POINTS,&mut w)?;
            while at!=origin{w.charge(1)?;at=prev[at];if at==NONE{return Err(LocalDetourFailure::PerRouteLimit);}push(&mut chain,at,MAX_ROADMAP_POINTS,&mut w)?;}
            w.charge(chain.len())?;chain.reverse();
            // Check both budgets before spending either; preserve per-route failure priority.
            if *local_paths>=MAX_TOTAL_PATHS{return Err(LocalDetourFailure::PerRouteLimit);}
            if *paths==0{return Err(LocalDetourFailure::SharedBudget);}
            *paths-=1;*local_paths+=1;
            let mut bad=None;
            for pair in chain.windows(2){w.charge(1)?;
                if *local_legs>=MAX_SEGMENTS{return Err(LocalDetourFailure::PerRouteLimit);}
                if *legs==0{return Err(LocalDetourFailure::SharedBudget);}
                *legs-=1;*local_legs+=1;
                let(a,b)=(points[pair[0]],points[pair[1]]);
                if !self.physical_without(circle,rectangle,&[a,b],radius){bad=Some((pair[0],pair[1]));break;}
                match admits(a,b){Some(true)=>{},Some(false)=>{bad=Some((pair[0],pair[1]));break;},None=>return Err(LocalDetourFailure::UnknownGeometry)}
            }
            if let Some(pair)=bad{push(&mut blocked,pair,ATTEMPTS,&mut w)?;}else{
                let mut result=Vec::with_capacity(MAX_ROADMAP_POINTS);for id in &chain{w.charge(1)?;push(&mut result,points[*id],MAX_ROADMAP_POINTS,&mut w)?;}return Ok(result);
            }
        }
        Err(LocalDetourFailure::PerRouteLimit)
    }
}
