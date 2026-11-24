//! Private opt-in complete Station target roles. No native delivery proof.
use super::*;
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Member {
    pub token: OwnershipToken,
    definition: String,
    class: String,
    range: f32,
    prepared_position: Point2,
    prepared_fire_eligible: bool,
}
#[derive(Clone)]
pub(crate) struct RolePlan {
    pub(super) binding: Arc<coherent_execution::GroupBinding>,
    order: MissionOrder,
    p: Contact,
    target_profile: UnitProfile,
    own_profiles: BTreeMap<String,UnitProfile>,
    pub(super) profile_signature: Vec<u8>,
    pub members: BTreeMap<UnitId,Member>,
    prepared: Tick,
    pub valid_until: Tick,
}
fn exact_target<'a>(s:&'a ActorSnapshot,order:&MissionOrder)->Option<&'a Contact> {
    let target=order.target?;
    if order.kind!=MissionKind::Raid || !matches!(order.success,SuccessCondition::Destroy{target:t}if t==target)
        || s.tick>=order.deadline.min(order.expires) {return None;}
    s.current_contacts().find(|c|c.id==target && c.visibility==Visibility::LineOfSight
        && c.age_seconds==0. && c.position_error==0. && c.health_fraction.is_some_and(|h|h>0.)
        && c.identity.is_some() && order.region.contains(c.position) && s.profile_for_contact(c).is_some())
}
/// Exact deduplicated profile/range cache binding, bounded before any owned
/// profile copies. Oversize/encoding failure makes only this role unavailable.
fn profile_signature(s:&ActorSnapshot,p:&Contact,names:&BTreeSet<UnitId>)->Option<Vec<u8>> {
    struct Bounded(Vec<u8>);
    impl std::io::Write for Bounded {
        fn write(&mut self,bytes:&[u8])->std::io::Result<usize>{
            if self.0.len().saturating_add(bytes.len())>1024*1024 {return Err(std::io::Error::other("role profile binding exceeds1MiB"));}
            self.0.extend_from_slice(bytes);Ok(bytes.len())
        }
        fn flush(&mut self)->std::io::Result<()>{Ok(())}
    }
    let mut profiles=BTreeMap::new();profiles.insert(p.identity.as_ref()?,s.profile_for_contact(p)?);
    let mut bindings=vec![];
    for id in names {let u=s.own(*id)?;profiles.insert(&u.definition,s.profiles.get(&u.definition)?);bindings.push((*id,&u.definition,u.range));}
    let mut out=Bounded(Vec::new());serde_json::to_writer(&mut out,&(p.id,&p.identity,bindings,profiles)).ok()?;Some(out.0)
}
impl RolePlan {
    #[expect(clippy::too_many_arguments, reason = "Preparing a role requires independent current membership, engagement, ownership, and hold authorities.")]
    pub(super) fn prepare(binding:Arc<coherent_execution::GroupBinding>,order:&MissionOrder,s:&ActorSnapshot,
        roster:&Roster,names:&BTreeSet<UnitId>,engagement:&BTreeSet<UnitId>,held:&BTreeSet<UnitId>,
        commands:&[CommandProposal],cadence:u64)->Option<Self> {
        if names.is_empty() || names.len()>64 || cadence==0 || commands.len()!=names.len() {return None;}
        let p=exact_target(s,order)?;
        let profile_signature=profile_signature(s,p,names)?;
        let target_profile=s.profile_for_contact(p)?.clone();
        let mut members=BTreeMap::new();
        let mut own_profiles=BTreeMap::new();
        let mut any_fire=false;
        let next_refresh=s.tick.0.checked_div(cadence)?.checked_add(1)?.checked_mul(cadence)?;
        let mut valid_until=Tick(next_refresh).min(order.deadline).min(order.expires);
        for id in names {
            let own=s.own(*id)?;let profile=s.profiles.get(&own.definition)?;
            let command=commands.iter().find(|c|c.command.unit()==*id)?;
            let token=roster.token(*id)?;
            if !own.active || own.health<=0. || own.role!=UnitRole::Combat || !engagement.contains(id)
                || held.contains(id) || profile.combat.front_limited || profile.combat.range_envelope.is_some()
                || !profile.combat.ground_movement || !profile.combat.radius.is_finite() || profile.combat.radius<=0.
                || !own.range.is_finite() || own.range<=0. || profile.role!=UnitRole::Combat
                || !profile.range.is_finite() || profile.range<=0. || !profile.damage.is_finite() || profile.damage<=0.
                || command.owner!=token.owner || command.epoch!=token.epoch || command.mission!=Some(order.key())
                || command.valid_until<=s.tick || roster.authorize(command).is_err() {return None;}
            valid_until=valid_until.min(command.valid_until);
            let eligible=crate::shared_fire_target::eligible_shooter(s,own,engagement,held,p);any_fire|=eligible;
            own_profiles.entry(own.definition.clone()).or_insert_with(||profile.clone());
            members.insert(*id,Member{token,definition:own.definition.clone(),class:s.own_movement_classes.get(id)?.clone(),range:own.range,
                prepared_position:own.position,prepared_fire_eligible:eligible});
        }
        (any_fire && valid_until>s.tick).then(||Self{binding,order:order.clone(),p:p.clone(),target_profile,own_profiles,profile_signature,members,prepared:s.tick,valid_until})
    }
    fn current<'a>(&self,s:&'a ActorSnapshot,roster:&Roster,order:Option<&MissionOrder>,names:&BTreeSet<UnitId>,
        engagement:&BTreeSet<UnitId>,held:&BTreeSet<UnitId>)->Option<&'a Contact> {
        if s.tick<self.prepared || s.tick>=self.valid_until || order!=Some(&self.order)
            || names.len()!=self.members.len() || !names.iter().eq(self.members.keys()) {return None;}
        let p=exact_target(s,&self.order)?;
        if p.id!=self.p.id || p.identity!=self.p.identity || p.position!=self.p.position
            || s.profile_for_contact(p)!=Some(&self.target_profile) {return None;}
        self.members.iter().all(|(id,m)|roster.token(*id)==Some(m.token) && engagement.contains(id) && !held.contains(id)
            && s.own(*id).is_some_and(|u|u.active&&u.health>0.&&u.role==UnitRole::Combat&&u.definition==m.definition && u.range==m.range
                && s.profiles.get(&u.definition)==self.own_profiles.get(&m.definition) && s.own_movement_classes.get(id)==Some(&m.class))).then_some(p)
    }
}

/// This is cleanup intent for actually issued role Sets, never target authority.
/// One last possible Set and one last Clear ID per unit, <=64 units total.
#[derive(Clone)]
struct Possible {
    token:OwnershipToken,target:UnitId,last_set:ProposalId,clear:Option<ProposalId>,cleanup:bool,
}
#[derive(Default)]
pub(crate) struct RoleState {
    pub active:Option<RolePlan>,
    possible:BTreeMap<UnitId,Possible>,
}
impl RoleState {
    pub(super) fn finish_observation(&mut self) {self.active=None;for p in self.possible.values_mut(){p.cleanup=true;}}
    pub(super) fn can_prepare(&self,names:&BTreeSet<UnitId>)->bool {
        self.possible.keys().copied().chain(names.iter().copied()).collect::<BTreeSet<_>>().len()<=64
    }
    pub(super) fn install(&mut self,role:Option<RolePlan>) {self.active=role;}
    #[expect(clippy::too_many_arguments, reason = "Role cleanup checks independent membership, engagement, ownership, and hold authorities.")]
    pub(super) fn reconcile(&mut self,s:&ActorSnapshot,roster:&Roster,order:Option<&MissionOrder>,
        names:&BTreeSet<UnitId>,engagement:&BTreeSet<UnitId>,held:&BTreeSet<UnitId>,enabled:bool)->BTreeMap<UnitId,UnitId> {
        // Capture role-owned possible Set intent before the old lifecycle's
        // contact prune. Do not let lost contacts or late Set ACKs erase it.
        self.possible.retain(|id,p|{
            let Some(current)=roster.token(*id)else{return false;};
            if current.owner!=p.token.owner || !s.own(*id).is_some_and(|u|u.health>0.) {return false;}
            // Same controller retains a native cleanup obligation across its
            // own token rotation. It must use current authority, not revive P.
            if current.epoch!=p.token.epoch {p.token=current;p.clear=None;p.cleanup=true;}
            true
        });
        let current=enabled.then(||self.active.as_ref().and_then(|r|r.current(s,roster,order,names,engagement,held))).flatten();
        if current.is_none() {self.active=None;}
        let mut targets=BTreeMap::new();
        if let(Some(role),Some(p))=(&self.active,current) {
            for(id,m)in &role.members {
                if s.own(*id).is_some_and(|u|if s.tick==role.prepared&&u.position==m.prepared_position {m.prepared_fire_eligible}
                    else {crate::shared_fire_target::eligible_shooter(s,u,engagement,held,p)}) {targets.insert(*id,p.id);}
            }
        }
        for(id,p)in &mut self.possible {p.cleanup=targets.get(id)!=Some(&p.target);}
        targets
    }
    pub(super) fn pending_clears(&self)->Vec<UnitId> {self.possible.iter().filter_map(|(id,p)|(p.cleanup&&p.clear.is_some()).then_some(*id)).collect()}
    pub(super) fn cleanup(&self,s:&ActorSnapshot,_roster:&Roster,_targets:&BTreeMap<UnitId,UnitId>)->Vec<UnitId> {
        self.possible.iter().filter_map(|(id,p)|(p.cleanup&&p.clear.is_none()&&s.own(*id).is_some_and(|u|u.active)).then_some(*id)).collect()
    }
    pub(super) fn needs_cleanup(&self,id:UnitId)->bool {self.possible.get(&id).is_some_and(|p|p.cleanup)}
    pub(super) fn issued(&mut self,commands:&[CommandProposal]) {
        for command in commands {
            match command.command {
                CoreCommand::SetFireTarget{unit,target:Some(target)}
                    if self.active.as_ref().is_some_and(|r|r.p.id==target&&r.members.get(&unit).is_some_and(|m|
                        m.token.owner==command.owner&&m.token.epoch==command.epoch&&command.mission==Some(r.order.key()))) => {
                        debug_assert!(self.possible.contains_key(&unit)||self.possible.len()<64);
                        self.possible.insert(unit,Possible{token:OwnershipToken{owner:command.owner,epoch:command.epoch},target,last_set:command.id,clear:None,cleanup:false});
                    }
                CoreCommand::SetFireTarget{unit,target:None}=>{
                    if let Some(p)=self.possible.get_mut(&unit)
                        && p.token.owner==command.owner&&p.token.epoch==command.epoch {p.clear=Some(command.id);}
                }
                _=>{}
            }
        }
    }
    pub(super) fn acknowledge(&mut self,result:&CommandResult) {
        // Set ACKs do not install permission or recreate a record, including
        // rejected/suppressed Sets and ACKs arriving after role invalidation.
        self.possible.retain(|_,p|!(result.accepted&&p.clear==Some(result.proposal)&&result.proposal>p.last_set));
        if !result.accepted {for p in self.possible.values_mut(){if p.clear==Some(result.proposal){p.clear=None;}}}
    }
}
