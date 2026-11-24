//! Finite nominations only. Every attempt still calls original live admission.
use super::*;

const MAX_POINTS: usize = 25;
const MAX_ROWS: usize = 256;
const MAX_ASSESSMENTS: u32 = 64;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafePowerRecord {
    pub tick: Tick,
    pub job: JobId,
    pub builder: UnitId,
    pub epoch: u64,
    pub position: Point2,
    pub status: Option<super::super::ConstructionSiteStatus>,
    pub admitted: bool,
    pub passes: u32,
    pub assessment_charges: u32,
    pub admission_attempted: bool,
    pub spent: bool,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct SafePowerReport {
    pub records: Vec<SafePowerRecord>,
    pub dropped_records: u64,
}
pub(super) struct Work {
    builder: UnitId,
    epoch: u64,
    anchor: Point2,
    radius: f32,
    facing: BuildFacing,
    definition: String,
    deadline_ticks: u64,
    expires: Tick,
    last_seen: Tick,
    last_pass: Option<Tick>,
    points: Vec<Point2>,
    cursor: usize,
    passes: u32,
    assessments: u32,
    remaining: usize,
    pub(super) selected: Option<Point2>,
    spent: bool,
    stop_reported: bool,
}
#[derive(Default)]
pub(super) struct Runtime {
    entries: BTreeMap<usize, Work>,
    pub(super) report: SafePowerReport,
}
fn points(anchor: Point2, radius: f32, builder: Point2, home: Point2) -> Vec<Point2> {
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let directions = [(1.,0.),(0.,1.),(-1.,0.),(0.,-1.),(d,d),(-d,d),(-d,-d),(d,-d)];
    let mut points = Vec::with_capacity(MAX_POINTS);
    points.push((0, anchor));
    for fraction in [1. / 3., 2. / 3., 1.] {
        for (x,z) in directions {
            points.push((points.len(), Point2::new(anchor.x+x*radius*fraction, anchor.z+z*radius*fraction)));
        }
    }
    points.sort_by(|(i,a),(j,b)| {
        (a.distance(builder)+a.distance(home)).total_cmp(&(b.distance(builder)+b.distance(home)))
            .then_with(|| i.cmp(j))
    });
    points.into_iter().map(|(_,p)|p).collect()
}
impl Runtime {
    pub(super) fn position(&self, index: usize) -> Option<Point2> {
        self.entries.get(&index).and_then(|w| w.selected)
    }
    pub(super) fn spend(&mut self, index: usize) {
        if let Some(w)=self.entries.get_mut(&index) { w.spent=true; }
    }
    #[expect(clippy::too_many_arguments, reason = "The search window pins builder, plan, geometry, and deadline together.")]
    pub(super) fn begin(&mut self, index: usize, builder: UnitId, epoch: u64, now: Tick,
        step: &OpeningBuildStep, home: Point2, builder_position: Point2, limit: Tick) -> bool {
        let Some(OpeningSitePolicy::SafePower { max_displacement:radius, .. })=&step.siting else {return false;};
        if !radius.is_finite() || *radius<=0. || *radius>512. || !step.position.finite()
            || !home.finite() || !builder_position.finite() {self.spend(index); return false;}
        if !self.entries.contains_key(&index) {
            if self.entries.len()>=64 { return false; }
            self.entries.insert(index, Work {builder,epoch,anchor:step.position,radius:*radius,
                facing:step.facing,definition:step.definition.clone(),deadline_ticks:step.deadline_ticks,
                expires:Tick(now.0.saturating_add(1800.min(step.deadline_ticks))).min(limit),
                last_seen:now,last_pass:None,points:points(step.position,*radius,builder_position,home),
                cursor:0,passes:0,assessments:0,remaining:0,selected:None,spent:false,stop_reported:false});
        }
        let w=self.entries.get_mut(&index).expect("inserted bounded goal");
        if w.builder!=builder || w.epoch!=epoch || w.anchor!=step.position || w.radius!=*radius
            || w.facing!=step.facing || w.definition!=step.definition || w.deadline_ticks!=step.deadline_ticks
            || now<w.last_seen || now>=w.expires { w.spent=true; }
        w.last_seen=now;
        if w.spent || !now.0.is_multiple_of(30) || w.last_pass==Some(now) { return false; }
        if w.assessments>=MAX_ASSESSMENTS || (w.selected.is_none()&&(w.passes>=4 || w.cursor>=MAX_POINTS)) {
            w.spent=true;return false;
        }
        w.last_pass=Some(now);
        if w.selected.is_some() {w.remaining=1;} else {w.passes+=1; w.remaining=8;}
        true
    }
    /// Charge BEFORE original assessment; results/permission are never retained.
    pub(super) fn next(&mut self,index:usize)->Option<Point2> {
        let w=self.entries.get_mut(&index)?;
        if w.spent || w.remaining==0 || w.assessments>=MAX_ASSESSMENTS {return None;}
        let p=if let Some(p)=w.selected {p} else {*w.points.get(w.cursor)?};
        if w.selected.is_none() {w.cursor+=1;}
        w.remaining-=1;w.assessments+=1;
        Some(p)
    }
    pub(super) fn select(&mut self,index:usize,p:Point2) {
        if let Some(w)=self.entries.get_mut(&index) {w.selected=Some(p);w.remaining=0;}
    }
    pub(super) fn clear(&mut self,index:usize) {
        if let Some(w)=self.entries.get_mut(&index) {
            w.selected=None;
            if w.cursor>=MAX_POINTS || w.assessments>=MAX_ASSESSMENTS {w.spent=true;}
        }
    }
    pub(super) fn record_stop(&mut self,index:usize,tick:Tick,job:JobId) {
        let position=self.entries.get(&index).filter(|w|w.spent&&!w.stop_reported).map(|w|w.selected.unwrap_or(w.anchor));
        if let Some(position)=position {self.record(index,tick,job,position,None,false,false);}
    }
    #[expect(clippy::too_many_arguments, reason = "The bounded siting receipt records identity, geometry, and admission outcome together.")]
    pub(super) fn record(&mut self,index:usize,tick:Tick,job:JobId,position:Point2,
        status:Option<super::super::ConstructionSiteStatus>,admission_attempted:bool,admitted:bool) {
        if let Some(w)=self.entries.get_mut(&index)&& w.spent {w.stop_reported=true;}
        // Pre-copy capacity check. Fixed scalars/enums only: no actor/strings/routes.
        if self.report.records.len()>=MAX_ROWS {
            self.report.dropped_records=self.report.dropped_records.saturating_add(1);return;
        }
        let Some(w)=self.entries.get(&index) else {return;};
        self.report.records.push(SafePowerRecord {tick,job,builder:w.builder,epoch:w.epoch,position,
            status,admitted,admission_attempted,passes:w.passes,assessment_charges:w.assessments,spent:w.spent});
    }
}

impl OpeningHost {
    pub(super) fn choose_safe_power(&mut self,s:&ActorSnapshot,index:usize,builder:UnitId,
        step:&OpeningBuildStep,emitter:&mut ActionEmitter,issued:&mut Vec<CommandProposal>)
        ->Result<Option<(Point2,bool)>,AdapterError> {
        if index>=self.initial_plan_len || self.economic.is_none() {return Ok(None);}
        let job=JobId(1+index as u64+u64::from(self.side)*1_000_000);
        let Some(token)=self.team.roster().token(builder).filter(|t|t.owner==ControllerId(3)) else {
            if let Some(r)=&mut self.safe_power_siting {r.spend(index);r.record_stop(index,s.tick,job);}
            return Ok(None);
        };
        let Some(unit)=s.own(builder).filter(|u|u.active) else {return Ok(None);};
        let Some(runtime)=&mut self.safe_power_siting else {return Ok(None);};
        if !runtime.begin(index,builder,token.epoch,s.tick,step,self.home,unit.position,self.limit) {
            runtime.record_stop(index,s.tick,job);return Ok(None);
        }
        for _ in 0..8 {
            let Some(position)=self.safe_power_siting.as_mut().and_then(|r|r.next(index)) else {break;};
            let was_selected=self.safe_power_siting.as_ref().and_then(|r|r.position(index))==Some(position);
            let mut candidate=step.clone();candidate.position=position;
            let inside=position.finite() && position.x>=0. && position.z>=0.
                && position.x<s.map_size.x && position.z<s.map_size.z;
            let eligible=inside && self.strategic_job_allowed(s,index,&candidate)?;
            let admitted=eligible && self.admit_construction(s,index,builder,&candidate,emitter,issued)?;
            let status=if eligible && !self.last_egress_block.contains_key(&index) {
                self.last_site_status.get(&index).copied()
            } else {None};
            let pin=admitted || matches!(status,Some(super::super::ConstructionSiteStatus::NeedsReposition|super::super::ConstructionSiteStatus::NeedsEscort));
            let runtime=self.safe_power_siting.as_mut().expect("goal runtime retained");
            if pin {runtime.select(index,position);} else {runtime.clear(index);}
            runtime.record(index,s.tick,job,position,status,eligible,admitted);
            if pin {return Ok(Some((position,admitted)));}
            // Only this abandoned goal's request is stale; original admission
            // will create a fresh request if another current site needs escort.
            self.security_requests.remove(&job);
            if was_selected {break;}
        }
        Ok(None)
    }
}
