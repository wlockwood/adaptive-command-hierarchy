use super::*;
use crate::{runtime::PlatoonBinding, *};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct PlatoonRuntime {
    pub spec: PlatoonSpec,
    pub worker: HierarchyBot,
    pub groups: BTreeMap<SquadId, Vec<UnitId>>,
    pub owners: BTreeMap<SquadId, ControllerId>,
    pub scout_owner: ControllerId,
}

impl PlatoonRuntime {
    /// Construct a new named rescue worker on PRIVATE draft registries. Every
    /// existing member advances its real token through the ordinary transfer.
    /// The caller publishes the worker and registries only in one joint commit.
    pub(super) fn released_group(
        mut spec: PlatoonSpec,
        order: MissionOrder,
        ids: &mut ControllerIds,
        assignments: &mut TeamAssignments,
        roster: &mut Roster,
        snapshot: &ActorSnapshot,
    ) -> Result<Self, CoreError> {
        assignments.bind_controller(order.recipient, Some(spec.id))?;
        let scout_owner=ids.allocate()?;
        assignments.bind_controller(scout_owner, Some(spec.id))?;
        spec.members.sort();
        let mut groups=BTreeMap::new();let mut owners=BTreeMap::new();
        for (index,members) in spec.members.chunks(spec.settings.initial_squad_size).enumerate() {
            let squad=SquadId(index as u64+1);let owner=ids.allocate()?;
            assignments.bind_controller(owner,Some(spec.id))?;
            groups.insert(squad,members.to_vec());owners.insert(squad,owner);
            for &unit in members {
                let expected=roster.token(unit).ok_or(CoreError::Missing)?;
                assignments.transfer(unit,expected,Some(spec.id),owner,snapshot.tick,roster)?;
            }
        }
        let binding=PlatoonBinding {assigned:spec.members.iter().copied().collect(),blocked:spec.members.iter().copied().collect(),
            members:groups.clone(),owners:owners.clone(),scout_owner};
        let mut worker=HierarchyBot::subordinate(spec.settings.clone(),binding,order,snapshot,false)?;
        worker.enable_named_rescue_subordinate()?;
        Ok(Self {spec,worker,groups,owners,scout_owner})
    }
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        spec: PlatoonSpec,
        mission: MissionId,
        ids: &mut ControllerIds,
        assignments: &mut TeamAssignments,
        roster: &mut Roster,
        snapshot: &ActorSnapshot,
        opening: bool,
    ) -> Result<Self, CoreError> {
        Self::new_with_loss_cap(spec,mission,ids,assignments,roster,snapshot,opening,None)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new_with_loss_cap(
        mut spec:PlatoonSpec,mission:MissionId,ids:&mut ControllerIds,assignments:&mut TeamAssignments,
        roster:&mut Roster,snapshot:&ActorSnapshot,opening:bool,loss_cap:Option<f64>,
    )->Result<Self,CoreError> {
        let recipient = ids.allocate()?;
        assignments.bind_controller(recipient, Some(spec.id))?;
        let scout_owner = ids.allocate()?;
        assignments.bind_controller(scout_owner, Some(spec.id))?;
        let mut groups = BTreeMap::new();
        let mut owners = BTreeMap::new();
        spec.members.sort();
        for (index, group) in spec
            .members
            .chunks(spec.settings.initial_squad_size)
            .enumerate()
        {
            let squad = SquadId(index as u64 + 1);
            let owner = ids.allocate()?;
            assignments.bind_controller(owner, Some(spec.id))?;
            owners.insert(squad, owner);
            groups.insert(squad, group.to_vec());
            for &unit in group {
                roster.insert(unit, owner, UnitRole::Combat)?;
                assignments.register(unit, Some(spec.id), roster)?;
            }
        }
        spec.settings.rally = spec.assembly_region.center;
        spec.settings.arrival_radius = spec.assembly_region.radius;
        let mut order = crate::brains::operations::OperationsController
            .order(&spec.settings, snapshot, None, None)
            .ok_or(CoreError::Missing)?;
        order.id = mission;
        order.recipient = recipient;
        order.priority = spec.priority;
        order.roster_revision = 1;
        if let Some(cap)=loss_cap {order.max_expected_loss_metal=cap;}
        // Hold is an opening-only TeamConfig capability. Keep transit authority
        // broad while assigning occupation to the actual requested site.
        opening_objective(&spec, &mut order);
        let binding = PlatoonBinding {
            assigned: spec.members.iter().copied().collect(),
            blocked: BTreeSet::new(),
            members: groups.clone(),
            owners: owners.clone(),
            scout_owner,
        };
        let worker =
            HierarchyBot::subordinate(spec.settings.clone(), binding, order, snapshot, opening)?;
        Ok(Self {
            spec,
            worker,
            groups,
            owners,
            scout_owner,
        })
    }

    pub fn binding(&self, assigned: BTreeSet<UnitId>) -> PlatoonBinding {
        let members = self
            .groups
            .iter()
            .map(|(&id, units)| {
                (
                    id,
                    units
                        .iter()
                        .copied()
                        .filter(|u| assigned.contains(u))
                        .collect(),
                )
            })
            .collect();
        PlatoonBinding {
            assigned,
            blocked: BTreeSet::new(),
            members,
            owners: self.owners.clone(),
            scout_owner: self.scout_owner,
        }
    }

    pub fn receive(
        &mut self,
        unit: UnitId,
        ids: &mut ControllerIds,
        assignments: &mut TeamAssignments,
    ) -> Result<ControllerId, CoreError> {
        let squad = if let Some((&squad, _)) = self
            .groups
            .iter()
            .find(|(_, members)| members.len() < self.spec.settings.initial_squad_size)
        {
            squad
        } else {
            let squad = SquadId(self.groups.keys().next_back().map_or(Ok(1), |id| {
                id.0.checked_add(1).ok_or(CoreError::InvalidInput)
            })?);
            let owner = ids.allocate()?;
            assignments.bind_controller(owner, Some(self.spec.id))?;
            self.groups.insert(squad, vec![]);
            self.owners.insert(squad, owner);
            squad
        };
        self.groups
            .get_mut(&squad)
            .ok_or(CoreError::Missing)?
            .push(unit);
        Ok(self.owners[&squad])
    }

    pub fn remove(&mut self, unit: UnitId) {
        for members in self.groups.values_mut() {
            members.retain(|id| *id != unit);
        }
    }
}

pub(super) fn opening_objective(spec: &PlatoonSpec, order: &mut MissionOrder) {
    if spec.settings.mission == MissionKind::Hold && spec.settings.target.is_none() {
        order.success = SuccessCondition::OccupyUntil {
            region: spec.objective_region,
            tick: spec.settings.deadline,
        };
    }
}
