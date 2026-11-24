//! Goal-specific finite nomination after old Storage; no movement permission.
use super::*;

const AXIS_LINES:usize=20;
const ENDPOINT_PROBES:usize=32;
const ENDPOINT_FEET:usize=4;
const COVER_TARGETS:usize=12;
#[derive(Clone,Copy)]
struct Ranked {distance:f64,coordinate:f32}

fn reserve_goal_scratch(w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    // Additional vectors coexist with all old graph/shape/route scratch.
    // The failed old builder has already returned and dropped its allocations.
    let slots=2*GAPS+ENDPOINT_PROBES+2*AXIS_LINES+BODIES;
    w.charge(slots)?;
    let extra=2*GAPS*std::mem::size_of::<f32>()
        +ENDPOINT_PROBES*std::mem::size_of::<Ranked>()
        +2*AXIS_LINES*std::mem::size_of::<f32>()
        +BODIES*std::mem::size_of::<Rect>();
    let bytes=w.base_scratch.checked_add(extra).ok_or(LocalDetourFailure::DiscoveryStorage)?;
    if bytes>SCRATCH_BYTES{return Err(LocalDetourFailure::DiscoveryStorage);}
    w.shared.peak_scratch=w.shared.peak_scratch.max(bytes);Ok(())
}

fn append_catalog_rectangles(s:&ActorSnapshot,b:&mut Shapes,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    w.charge(BODIES+b.rectangles.len())?;
    let mut rectangles=Vec::with_capacity(BODIES);
    rectangles.extend_from_slice(&b.rectangles);
    for u in &s.units{
        w.charge(1+map_lookup_work(s.profiles.len()))?;
        if u.health<=0.{continue;}
        let profile=s.profiles.get(&u.definition).ok_or(LocalDetourFailure::UnknownGeometry)?;
        let fixed=matches!(profile.role,UnitRole::Factory|UnitRole::Structure)||(profile.role==UnitRole::Builder&&profile.speed==0.);
        if !fixed{continue;}
        let footprint=profile.combat.static_footprint.ok_or(LocalDetourFailure::UnknownGeometry)?;
        let rect=shape::body_rect(u.position,footprint,Orientation::UnionOfCardinals,0.)
            .ok_or(LocalDetourFailure::UnknownGeometry)?;
        // Existing snapped rectangles retain their indices and all bodies.
        // Nominal catalog rectangles only constrain this new proposal family.
        push(&mut rectangles,rect,BODIES,w)?;
    }
    b.rectangles=rectangles;Ok(())
}

fn rank_candidate(v:&mut Vec<Ranked>,item:Ranked,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    let(mut lo,mut hi)=(0,v.len());
    while lo<hi{w.charge(1)?;let mid=(lo+hi)/2;
        let order=v[mid].distance.total_cmp(&item.distance).then(v[mid].coordinate.total_cmp(&item.coordinate));
        if order==Ordering::Less{lo=mid+1;}else{hi=mid;}
    }
    if lo>=ENDPOINT_PROBES{return Ok(());}
    if v.len()==ENDPOINT_PROBES{w.charge(1)?;v.pop();}
    w.charge(v.len()-lo+1)?;
    if v.capacity()<ENDPOINT_PROBES{return Err(LocalDetourFailure::DiscoveryStorage);}
    v.insert(lo,item);Ok(())
}

fn add_line(v:&mut Vec<f32>,value:f32,w:&mut Discovery<'_>)->Result<(),LocalDetourFailure>{
    w.charge(v.len()+1)?;
    if v.contains(&value)||v.len()>=AXIS_LINES{return Ok(());}
    sorted_unique(v,value,AXIS_LINES,w,|a,b|a.total_cmp(&b))
}

#[expect(clippy::too_many_arguments, reason = "Geometry, endpoints, and separately charged search budgets stay explicit at this internal boundary.")]
fn goal_lines(coordinates:&[f32],horizontal:bool,from:Point2,to:Point2,median:f64,radius:f32,
    region:Region,size:Point2,bodies:&Shapes,paths:&mut usize,legs:&mut usize,w:&mut Discovery<'_>)
    ->Result<Vec<f32>,LocalDetourFailure>{
    let axis=|p:Point2|if horizontal{p.z}else{p.x};
    let mut selected=Vec::with_capacity(AXIS_LINES);
    for (endpoint,origin)in[(from,true),(to,false)]{
        let mut ranked=Vec::with_capacity(ENDPOINT_PROBES);
        for &coordinate in coordinates{
            w.charge(1)?;
            let delta=(f64::from(coordinate)-f64::from(axis(endpoint))).abs();
            // A conservative scalar shortlist avoids probing the mover's own
            // inflated circle; the full point/leg predicates remain mandatory.
            if origin&&(delta<=2.*f64::from(radius)+0.5||delta>0.75*median){continue;}
            rank_candidate(&mut ranked,Ranked{distance:delta,coordinate},w)?;
        }
        let mut admitted=0;
        for item in ranked{
            w.charge(1)?;
            let foot=if horizontal{Point2::new(endpoint.x,item.coordinate)}else{Point2::new(item.coordinate,endpoint.z)};
            if !foot.finite()||!region.contains(foot)||foot.x<radius||foot.z<radius||foot.x+radius>size.x||foot.z+radius>size.z{continue;}
            passes(1,paths,legs)?;
            w.charge(bodies.circles.len()+bodies.rectangles.len()+1)?;
            if physical(&[foot,foot],radius,bodies){add_line(&mut selected,item.coordinate,w)?;admitted+=1;}
            if admitted>=ENDPOINT_FEET{break;}
        }
    }
    let lo=f64::from(axis(from).min(axis(to)))-0.75*median;
    let hi=f64::from(axis(from).max(axis(to)))+0.75*median;
    for index in 1..=COVER_TARGETS{
        let target=lo+(hi-lo)*index as f64/(COVER_TARGETS+1)as f64;
        let mut best:Option<Ranked>=None;
        for &coordinate in coordinates{w.charge(1)?;let item=Ranked{distance:(f64::from(coordinate)-target).abs(),coordinate};
            if best.is_none_or(|b|item.distance.total_cmp(&b.distance).then(item.coordinate.total_cmp(&b.coordinate))==Ordering::Less){best=Some(item);}
        }
        if let Some(item)=best{add_line(&mut selected,item.coordinate,w)?;}
    }
    while selected.len()<AXIS_LINES{
        let mut best:Option<Ranked>=None;
        for &coordinate in coordinates{
            w.charge(selected.len()+1)?;if selected.contains(&coordinate){continue;}
            let item=Ranked{distance:(f64::from(coordinate)-f64::from(axis(from))).abs().min((f64::from(coordinate)-f64::from(axis(to))).abs()),coordinate};
            if best.is_none_or(|b|item.distance.total_cmp(&b.distance).then(item.coordinate.total_cmp(&b.coordinate))==Ordering::Less){best=Some(item);}
        }
        let Some(item)=best else{break;};add_line(&mut selected,item.coordinate,w)?;
    }
    Ok(selected)
}

impl Roadmap {
    #[expect(clippy::too_many_arguments, reason = "The bounded builder takes one immutable geometry snapshot and independently charged search budgets.")]
    pub(crate) fn build_goal_directed(s:&ActorSnapshot,region:Region,radius:f32,unit:UnitId,to:Point2,paths:&mut usize,legs:&mut usize,shared:&mut DiscoveryBudget,prior_used:usize)->Result<Self,LocalDetourFailure>{
        // Refuse before shape-discovery allocations when public inputs exceed
        // this new family's capacity. The unchanged legacy path ran first.
        if s.units.len().saturating_add(s.contacts.len())>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        let inventory=s.known_static_blockers.as_ref().ok_or(LocalDetourFailure::UnknownGeometry)?;
        let crate::static_blockers::BlockerInventory::Known{blockers}= &inventory.inventory else{return Err(LocalDetourFailure::UnknownGeometry)};
        if blockers.len()>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        let mut w=Discovery::continuing(shared,prior_used)?;
        reserve_goal_scratch(&mut w)?;
        // Precharge the bounded source shape collection/validation passes.
        // Includes inventory/filter/obstacle-copy passes and conservative
        // bounded Vec growth/move work, in addition to explicit map/scans below.
        w.charge(16*(s.units.len()+s.contacts.len()+blockers.len()))?;
        let mut bodies=checked_shape_collection(s,&mut w,||shapes(s,&BTreeSet::new()))?;
        if bodies.circles.len()>BODIES||bodies.rectangles.len()>BODIES{return Err(LocalDetourFailure::DiscoveryStorage);}
        append_catalog_rectangles(s,&mut bodies,&mut w)?;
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
        w.charge(map_lookup_work(bodies.own_circles.len()))?;
        let index=*bodies.own_circles.get(&unit).ok_or(LocalDetourFailure::UnknownGeometry)?;
        let from=bodies.circles[index].center;
        let(mut x,mut z)=(Vec::with_capacity(GAPS),Vec::with_capacity(GAPS));
        for g in gaps{w.charge(1)?;
            sorted_unique(&mut x,(g.x*1000.).round()/1000.,GAPS,&mut w,|a,b|a.total_cmp(&b))?;
            sorted_unique(&mut z,(g.z*1000.).round()/1000.,GAPS,&mut w,|a,b|a.total_cmp(&b))?;
        }
        let h=goal_lines(&z,true,from,to,median,radius,region,s.map_size,&bodies,paths,legs,&mut w)?;
        let v=goal_lines(&x,false,from,to,median,radius,region,s.map_size,&bodies,paths,legs,&mut w)?;
        let mut rm=Self{lanes:Vec::with_capacity(LINES),runs:Vec::with_capacity(RUNS),nodes:Vec::with_capacity(BASE_NODES),lookup:Vec::with_capacity(BASE_NODES),nearest:median,bodies,goal_scope:Some((unit,to))};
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
}
