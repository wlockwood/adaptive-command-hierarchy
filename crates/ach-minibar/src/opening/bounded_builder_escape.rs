//! Bounded opt-in endpoint nominations for the existing construction-safety monitor.
//! Nominations are not route, movement, acknowledgement or Build permission.
use super::ThreatDisc;
use ach_core::{Point2, Tick, UnitId};
use std::collections::BTreeMap;

pub(super) const MAX_DISCS: usize = 64;
pub(super) const MAX_CANDIDATES: usize = 96;
pub(super) const MAX_ROUTES_PER_PASS: usize = 8;
const MAX_BUILDERS: usize = 8;
const MAX_PASSES: u32 = 40;
const MAX_ROUTES: u32 = 32;
const MAX_MOVES: u32 = 16;
const LIFETIME_TICKS: u64 = 600;
const NO_MOTION_TICKS: u64 = 90;

/// Includes every source of the original body_route rectangles/frame circles:
/// public map blockers, own units and current/remembered contacts. No omission.
pub(super) fn input_capacity(size: Point2, units: usize, contacts: usize, blockers: usize) -> bool {
    size.finite() && size.x > 0. && size.z > 0.
        && (f64::from(size.x) / 16.).ceil() * (f64::from(size.z) / 16.).ceil() <= 262_144.
        && units.checked_add(contacts).and_then(|n| n.checked_add(blockers)).is_some_and(|n| n <= 512)
}

/// The original monitor's exact per-disc predicate; no averaged risk score.
pub(super) fn escapes(discs: &[ThreatDisc], a: Point2, b: Point2) -> bool {
    discs.iter().all(|d| {
        if a.distance(d.center) <= d.radius {
            (a.x - d.center.x) * (b.x - a.x) + (a.z - d.center.z) * (b.z - a.z) >= 0.
                && b.distance(d.center) + 0.1 >= a.distance(d.center)
        } else {
            super::segment_clear(std::slice::from_ref(d), a, b)
        }
    })
}

/// Incomplete deterministic full-union producer. Every rounded f32 goal is
/// checked again under the original strict endpoint/escape inequalities.
pub(super) fn nominate(discs: &[ThreatDisc], origin: Point2, size: Point2, body: f32) -> Vec<Point2> {
    if discs.is_empty() || discs.len() > MAX_DISCS || !origin.finite() || !size.finite()
        || !body.is_finite() || body <= 0. || size.x <= 2. * body || size.z <= 2. * body
        || discs.iter().any(|d| !d.center.finite() || !d.radius.is_finite() || d.radius <= 0.)
        || super::segment_clear(discs, origin, origin)
    { return vec![]; }
    let mut directions: Vec<(f64,f64)> = Vec::with_capacity(MAX_CANDIDATES);
    for turn in 0..4 {
        for (mut x,mut z) in [(1.,0.),(3.,1.),(2.,1.),(3.,2.),(1.,1.),(2.,3.),(1.,2.),(1.,3.)] {
            for _ in 0..turn { (x,z)=(-z,x); }
            let norm=f64::hypot(x,z);directions.push((x/norm,z/norm));
        }
    }
    for d in discs {
        let x=f64::from(origin.x)-f64::from(d.center.x);
        let z=f64::from(origin.z)-f64::from(d.center.z);
        let norm=x.hypot(z);
        if norm > 0. { directions.push((x/norm,z/norm)); }
    }
    let mut goals=Vec::with_capacity(MAX_CANDIDATES);
    for (vx,vz) in directions {
        let mut exit=0.0_f64;
        for d in discs {
            let x=f64::from(origin.x)-f64::from(d.center.x);
            let z=f64::from(origin.z)-f64::from(d.center.z);
            let dot=x*vx+z*vz;
            let discriminant=dot*dot-(x*x+z*z-f64::from(d.radius).powi(2));
            if discriminant >= 0. { exit=exit.max(-dot+discriminant.sqrt()); }
        }
        let goal=Point2::new((f64::from(origin.x)+vx*(exit+4.)) as f32,
            (f64::from(origin.z)+vz*(exit+4.)) as f32);
        if goal.finite() && goal.x >= body && goal.z >= body
            && goal.x <= size.x-body && goal.z <= size.z-body
            && super::segment_clear(discs,goal,goal) && escapes(discs,origin,goal)
        { goals.push(goal); }
    }
    goals.sort_by(|a,b| origin.distance(*a).total_cmp(&origin.distance(*b))
        .then_with(||a.x.total_cmp(&b.x)).then_with(||a.z.total_cmp(&b.z)));
    goals.dedup();
    goals
}

struct Work {
    epoch:u64, start:Tick, last_tick:Tick, last_motion:Tick, position:Point2,
    passes:u32, routes:u32, moves:u32, spent:bool,
}

/// Eight lifetime entries, without eviction or rearm. This limits new work and
/// emissions, not the lifetime/acknowledgement of an existing native order.
#[derive(Default)]
pub(super) struct Runtime { workers:BTreeMap<UnitId,Work> }
impl Runtime {
    pub(super) fn reconcile(&mut self, now:Tick, live:impl Fn(UnitId,u64)->bool) {
        for (&builder,w) in &mut self.workers {
            if !live(builder,w.epoch) || now <= w.last_tick
                || now.0.saturating_sub(w.start.0) >= LIFETIME_TICKS
            { w.spent=true; }
        }
    }
    pub(super) fn begin(&mut self,builder:UnitId,epoch:u64,now:Tick,position:Point2)->bool {
        if !position.finite() { return false; }
        if !self.workers.contains_key(&builder) {
            if self.workers.len() >= MAX_BUILDERS { return false; }
            self.workers.insert(builder,Work {epoch,start:now,last_tick:now,last_motion:now,position,
                passes:1,routes:0,moves:0,spent:false});
            return true;
        }
        let w=self.workers.get_mut(&builder).expect("existing escape work");
        if w.spent || w.epoch != epoch || now <= w.last_tick
            || now.0.saturating_sub(w.start.0) >= LIFETIME_TICKS
            || w.passes >= MAX_PASSES || w.routes >= MAX_ROUTES || w.moves >= MAX_MOVES
        { w.spent=true;return false; }
        if now.0.saturating_sub(w.last_motion.0) >= NO_MOTION_TICKS {w.spent=true;return false;}
        if position.distance(w.position) > 0.5 {w.last_motion=now;w.position=position;}
        w.last_tick=now;w.passes+=1;true
    }
    pub(super) fn route(&mut self,builder:UnitId)->bool {
        let Some(w)=self.workers.get_mut(&builder) else{return false};
        if w.spent || w.routes >= MAX_ROUTES {w.spent=true;return false;}
        w.routes+=1;true
    }
    pub(super) fn moved(&mut self,builder:UnitId)->bool {
        let Some(w)=self.workers.get_mut(&builder) else{return false};
        if w.spent || w.moves >= MAX_MOVES {w.spent=true;return false;}
        w.moves+=1;true
    }
    #[cfg(test)]
    pub(super) fn usage(&self,builder:UnitId)->Option<(u32,u32,u32)> {
        self.workers.get(&builder).map(|w|(w.passes,w.routes,w.moves))
    }
    #[cfg(test)]
    pub(super) fn len(&self)->usize {self.workers.len()}
}

#[cfg(test)]
mod tests {
    use super::*;
    fn disc(x:f32,z:f32,radius:f32)->ThreatDisc {ThreatDisc {center:Point2::new(x,z),radius}}
    fn origin()->Point2 {Point2::new(3000.,3000.)}
    fn size()->Point2 {Point2::new(8192.,8192.)}

    #[test]
    fn bounded_builder_escape_nomination_preserves_full_discs_and_is_deterministic() {
        let body=14.;let discs=vec![disc(3200.,3000.,1220.+32.+body+32.),disc(3250.,3100.,1400.)];
        let goals=nominate(&discs,origin(),size(),body);
        assert!(!goals.is_empty());assert!(goals.len()<=MAX_CANDIDATES);
        assert!(goals.iter().all(|g|crate::opening::segment_clear(&discs,*g,*g)&&escapes(&discs,origin(),*g)));
        let mut reversed=discs.clone();reversed.reverse();
        assert_eq!(goals,nominate(&reversed,origin(),size(),body));
        assert_eq!(discs[0].radius,1298.);
    }
    #[test]
    fn bounded_builder_escape_opposed_discs_tangency_unknown_and_capacity_refuse() {
        let at=origin();
        let opposed=[disc(at.x+100.,at.z,200.),disc(at.x-50.,at.z+87.,200.),disc(at.x-50.,at.z-87.,200.)];
        assert!(nominate(&opposed,at,size(),14.).is_empty());
        assert!(!crate::opening::segment_clear(&[disc(0.,0.,100.)],Point2::new(100.,0.),Point2::new(100.,0.)));
        assert!(nominate(&vec![disc(at.x,at.z,1300.);65],at,size(),14.).is_empty());
        assert!(nominate(&[disc(at.x,at.z,10000.)],at,size(),14.).is_empty());
        assert!(nominate(&[disc(at.x,at.z,f32::NAN)],at,size(),14.).is_empty());
        assert!(nominate(&[],at,size(),14.).is_empty());
    }
    #[test]
    fn bounded_builder_escape_cannot_enter_other_disc_or_move_inward() {
        let ds=[disc(1000.,1000.,200.),disc(1600.,1000.,200.)];let a=Point2::new(1100.,1000.);
        assert!(!escapes(&ds,a,Point2::new(1900.,1000.)));
        assert!(!escapes(&ds,a,Point2::new(900.,1000.)));
        assert!(escapes(&ds,a,Point2::new(1400.,1300.)));
    }
    #[test]
    fn bounded_builder_escape_runtime_work_and_no_progress_never_rearm() {
        let mut r=Runtime::default();let b=UnitId(1);
        assert!(r.begin(b,1,Tick(0),origin()));
        for _ in 0..32 {assert!(r.route(b));}
        assert!(!r.route(b));assert!(!r.begin(b,1,Tick(15),Point2::new(3001.,3000.)));
        let mut r=Runtime::default();assert!(r.begin(b,1,Tick(0),origin()));
        assert!(!r.begin(b,1,Tick(90),origin()));
        assert!(!r.begin(b,1,Tick(105),Point2::new(3001.,3000.)));
    }
    #[test]
    fn bounded_builder_escape_late_changed_pose_cannot_rearm_expired_motion_deadline() {
        for late in [90,105] {
            let b=UnitId(1);let mut r=Runtime::default();
            assert!(r.begin(b,1,Tick(0),origin()));
            assert!(!r.begin(b,1,Tick(late),Point2::new(3100.,3000.)));
            assert!(!r.begin(b,1,Tick(late+15),Point2::new(3200.,3000.)));
        }
    }
    #[test]
    fn bounded_builder_escape_runtime_strict_lifetime_pass_epoch_tick_and_move_bounds() {
        let b=UnitId(1);let mut r=Runtime::default();
        for n in 0..40 {assert!(r.begin(b,1,Tick(n*15),Point2::new(3000.+n as f32,3000.)));}
        assert!(!r.begin(b,1,Tick(600),Point2::new(3040.,3000.)));
        for invalid in ["epoch","tick"] {
            let mut r=Runtime::default();assert!(r.begin(b,1,Tick(0),origin()));
            assert!(!r.begin(b,if invalid=="epoch" {2}else{1},Tick(if invalid=="tick" {0}else{15}),origin()));
        }
        let mut r=Runtime::default();assert!(r.begin(b,1,Tick(0),origin()));
        for _ in 0..16 {assert!(r.moved(b));}assert!(!r.moved(b));
        let mut r=Runtime::default();for n in 0..8 {assert!(r.begin(UnitId(n),1,Tick(0),origin()));}
        assert!(!r.begin(UnitId(8),1,Tick(0),origin()));assert_eq!(r.len(),8);
    }
    #[test]
    fn bounded_builder_escape_runtime_disappearance_and_epoch_changes_burn_entries() {
        let b=UnitId(1);let mut r=Runtime::default();assert!(r.begin(b,1,Tick(0),origin()));
        r.reconcile(Tick(15),|_,_|false);
        r.reconcile(Tick(30),|_,_|true);
        assert!(!r.begin(b,1,Tick(30),Point2::new(3001.,3000.)));
        let mut r=Runtime::default();assert!(r.begin(b,1,Tick(0),origin()));
        r.reconcile(Tick(15),|_,epoch|epoch==2);
        assert!(!r.begin(b,2,Tick(30),Point2::new(3001.,3000.)));
    }
    #[test]
    fn bounded_builder_escape_capacity_counts_all_public_body_sources() {
        assert!(input_capacity(size(),1,1,510));
        for counts in [(1,1,511),(1,511,1),(511,1,1)] {
            assert!(!input_capacity(size(),counts.0,counts.1,counts.2));
        }
        assert!(!input_capacity(Point2::new(16384.,8192.),0,0,0));
        assert!(!input_capacity(size(),usize::MAX,1,0));
    }
}
