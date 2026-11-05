//! Candidate-local arrived Station intent. Never a delivery or stationarity receipt.
use super::*;

#[derive(Clone, Debug, Serialize)]
pub(super) struct RequestedStationHold {
    pub unit: UnitId,
    pub owner: ControllerId,
    pub epoch: u64,
    pub mission: MissionKey,
    pub definition: String,
    pub class: String,
    pub current_pose: Point2,
    pub allocated_station: Point2,
    pub body_radius: f32,
    pub arrival_tolerance: f32,
    pub tick: Tick,
    pub valid_until: Tick,
    pub source_move: CoreCommand,
    pub status: &'static str,
    #[serde(skip)]
    proposal: CommandProposal,
}

/// Borrowed identity makes a proof unusable with another producer call/frame.
/// No cache, clock renewal, native delivery or input serialization is involved.
pub(super) struct StationProof<'a> {
    binding: &'a GroupBinding,
    snapshot: &'a ActorSnapshot,
    holds: BTreeMap<UnitId, RequestedStationHold>,
    bodies: BTreeSet<UnitId>,
}
impl StationProof<'_> {
    pub(super) fn records(&self) -> Vec<RequestedStationHold> {
        self.holds.values().cloned().collect()
    }
    pub(super) fn bodies(&self) -> &BTreeSet<UnitId> { &self.bodies }
    pub(super) fn current(&self, binding: &GroupBinding, s: &ActorSnapshot) -> bool {
        std::ptr::eq(self.binding,binding) && std::ptr::eq(self.snapshot,s)
    }
    pub(super) fn path(&self,binding:&GroupBinding,s:&ActorSnapshot,p:&CommandProposal)->Option<Vec<Point2>> {
        if !self.current(binding,s) { return None; }
        let hold=self.holds.get(&p.command.unit())?;
        (hold.proposal==*p).then(||vec![hold.current_pose,hold.current_pose])
    }
    pub(super) fn allocated_station(&self,p:&CommandProposal)->Option<Point2> {
        let hold=self.holds.get(&p.command.unit())?;
        (hold.proposal==*p).then_some(hold.allocated_station)
    }
}

pub(super) fn prove<'a>(
    binding:&'a GroupBinding,
    s:&'a ActorSnapshot,
    roster:&Roster,
    positioned:&[CommandProposal],
    report:&PositioningReport,
    held:&BTreeSet<UnitId>,
)->Option<StationProof<'a>> {
    if binding.tick!=s.tick || binding.side!=s.side || binding.map_size!=s.map_size
        || binding.original_order.validate(s.tick).is_err()
        || s.tick>=binding.original_order.deadline
        || binding.members.is_empty() || binding.members.len()>MAX_GROUP
        || !exact_commands(binding,positioned,roster) { return None; }
    let names=binding.members.iter().map(|m|m.unit).collect::<BTreeSet<_>>();
    if names.len()!=binding.members.len()
        || binding.members.iter().any(|m|m.held||m.fixed||held.contains(&m.unit))
        || report.blocked_units.iter().any(|u|names.contains(u))
        || report.travel_holds.iter().any(|u|names.contains(u)) {return None;}
    let mut allocations=BTreeMap::new();
    for &(unit,point) in &report.stations {
        if names.contains(&unit) && (!point.finite() || !order_point(&binding.original_order,point)
            || allocations.insert(unit,point).is_some()) {return None;}
    }
    if allocations.len()!=names.len() {return None;}
    // One true terrain beneficiary qualifies the whole candidate. Ordinary peers
    // retain their own unique ring allocations without inventing terrain rows.
    let accepted=report.terrain_choices.iter().any(|row| {
        names.contains(&row.unit) && row.tick==s.tick && row.allocation_accepted
            && row.selected_slot==Some(choice::STATION)
            && row.mission==binding.original_order.key()
            && row.original_mission==binding.original_order
            && row.allocated_station==allocations.get(&row.unit).copied()
            && positioned.iter().any(|p|p.command.unit()==row.unit&&p.owner==row.owner&&p.epoch==row.epoch)
    });
    if !accepted {return None;}
    let mut holds=BTreeMap::new();
    for member in &binding.members {
        let own=s.own(member.unit)?;
        let profile=s.profiles.get(&own.definition)?;
        let class=s.own_movement_classes.get(&member.unit)?;
        let p=positioned.iter().find(|p|p.command.unit()==member.unit)?;
        if !own.active || own.health<=0. || own.role!=UnitRole::Combat
            || member.position!=Some(own.position) || member.definition.as_ref()!=Some(&own.definition)
            || member.class.as_ref()!=Some(class) || member.token!=Some((p.owner,p.epoch))
            || !own.position.finite() || !profile.combat.ground_movement
            || !profile.combat.radius.is_finite() || profile.combat.radius<=0.
            || p.valid_until<=s.tick {return None;}
        match &p.command {
            CoreCommand::CombatIntent{destination:Some(_),..}=>{},
            CoreCommand::CancelOrders{..}=>{
                let source_move=member.original_request.as_ref()?;
                if !matches!(source_move,CoreCommand::CombatIntent{unit,destination:Some(to),target:None,pursuit:false}
                    if *unit==member.unit&&to.finite()) {return None;}
                let station=allocations[&member.unit];
                let dx=f64::from(own.position.x)-f64::from(station.x);
                let dz=f64::from(own.position.z)-f64::from(station.z);
                if dx.hypot(dz)>8. {return None;}
                holds.insert(member.unit,RequestedStationHold {
                    unit:member.unit,owner:p.owner,epoch:p.epoch,mission:binding.original_order.key(),
                    definition:own.definition.clone(),class:class.clone(),current_pose:own.position,
                    allocated_station:station,body_radius:profile.combat.radius,arrival_tolerance:8.,
                    tick:s.tick,valid_until:p.valid_until,source_move:source_move.clone(),
                    status:"requested_station_hold_only_not_delivery_or_physical_stationarity",proposal:p.clone(),
                });
            },
            _=>return None,
        }
    }
    let bodies=holds.keys().copied().collect();
    Some(StationProof{binding,snapshot:s,holds,bodies})
}
