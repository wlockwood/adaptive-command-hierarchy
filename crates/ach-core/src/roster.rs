use crate::*;
use std::collections::BTreeMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnershipToken {
    pub owner: ControllerId,
    pub epoch: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct TransferAck {
    pub unit: UnitId,
    pub token: OwnershipToken,
    pub tick: Tick,
}
#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub struct Roster {
    owners: BTreeMap<UnitId, OwnershipToken>,
    roles: BTreeMap<UnitId, UnitRole>,
    projects: BTreeMap<crate::opening::ConstructionId, (JobId, u64)>,
    priority_assignments: BTreeMap<UnitId, (crate::opening::ConstructionId, u64)>,
}
impl Roster {
    /// Passive evidence must refuse before allocating an over-limit roster.
    pub fn records_bounded(&self,limit:usize)->Option<Vec<OwnershipRecord>> {
        (self.owners.len()<=limit).then(||self.records())
    }
    pub fn records(&self) -> Vec<OwnershipRecord> {
        self.owners
            .iter()
            .map(|(&unit, t)| OwnershipRecord {
                unit,
                owner: t.owner,
                epoch: t.epoch,
            })
            .collect()
    }
    pub fn insert(
        &mut self,
        unit: UnitId,
        owner: ControllerId,
        role: UnitRole,
    ) -> Result<(), CoreError> {
        if role != UnitRole::Combat && owner != ControllerId(3) {
            return Err(CoreError::AuthorityViolation);
        }
        if self.owners.contains_key(&unit) {
            return Err(CoreError::Duplicate);
        }
        self.owners.insert(unit, OwnershipToken { owner, epoch: 1 });
        self.roles.insert(unit, role);
        Ok(())
    }
    pub fn token(&self, unit: UnitId) -> Option<OwnershipToken> {
        self.owners.get(&unit).copied()
    }
    pub fn role(&self, unit: UnitId) -> Option<UnitRole> {
        self.roles.get(&unit).copied()
    }
    pub fn remove(&mut self, unit: UnitId) {
        self.priority_assignments.remove(&unit);
        self.owners.remove(&unit);
        self.roles.remove(&unit);
    }
    /// Remove absent units without materializing a record or removal vector.
    /// Projects retain their independent lifetime, as with `remove`.
    pub(crate) fn retain_units(&mut self, mut keep: impl FnMut(UnitId) -> bool) {
        self.owners.retain(|unit, _| {
            if keep(*unit) { true } else {
                self.priority_assignments.remove(unit);
                self.roles.remove(unit);
                false
            }
        });
    }
    pub fn transfer(
        &mut self,
        unit: UnitId,
        from: OwnershipToken,
        to: ControllerId,
        now: Tick,
    ) -> Result<TransferAck, CoreError> {
        if self
            .roles
            .get(&unit)
            .is_some_and(|r| *r != UnitRole::Combat)
            && to != ControllerId(3)
        {
            return Err(CoreError::AuthorityViolation);
        }
        let token = self.owners.get_mut(&unit).ok_or(CoreError::Missing)?;
        if *token != from {
            return Err(CoreError::NotOwner);
        }
        *token = OwnershipToken {
            owner: to,
            epoch: token.epoch.checked_add(1).ok_or(CoreError::InvalidInput)?,
        };
        Ok(TransferAck {
            unit,
            token: *token,
            tick: now,
        })
    }
    /// Infallible commit of a transfer that `TeamAssignments::prepare_batch` already validated against
    /// this roster. It checks nothing itself: a caller must not reach it without that preparation.
    pub(crate) fn commit_prepared_transfer(&mut self, unit: UnitId, token: OwnershipToken) {
        if let Some(current) = self.owners.get_mut(&unit) {
            *current = token;
        }
    }
    pub fn authorize(&self, p: &CommandProposal) -> Result<(), CoreError> {
        if let CoreCommand::SetBuildPriority { builder, project, high, .. } = p.command {
            if p.owner != ControllerId(3) || !matches!(self.role(builder), Some(UnitRole::Builder | UnitRole::Factory)) {
                return Err(CoreError::AuthorityViolation);
            }
            if self.token(builder) != Some(OwnershipToken { owner: p.owner, epoch: p.epoch }) {
                return Err(CoreError::NotOwner);
            }
            let assignment = self.priority_assignments.get(&builder);
            return if (assignment == Some(&(project, p.epoch)) && (!high || self.projects.contains_key(&project)))
                || (!high && assignment.is_none()) { Ok(()) } else { Err(CoreError::NotOwner) };
        }
        if let CoreCommand::CancelConstruction { project, job, .. } = p.command {
            return if p.owner == ControllerId(3)
                && self.projects.get(&project) == Some(&(job, p.epoch))
            {
                Ok(())
            } else {
                Err(CoreError::NotOwner)
            };
        }
        if matches!(
            p.command,
            CoreCommand::Build { .. } | CoreCommand::BuilderWork { .. }
        ) && (p.owner != ControllerId(3)
            || self.role(p.command.unit()) != Some(UnitRole::Builder))
        {
            return Err(CoreError::AuthorityViolation);
        }
        if self.token(p.command.unit())
            == Some(OwnershipToken {
                owner: p.owner,
                epoch: p.epoch,
            })
        {
            Ok(())
        } else {
            Err(CoreError::NotOwner)
        }
    }
    /// Trusted host enrollment after an owned native project receipt. Project
    /// authority survives its builder; detaching/loss never makes deletion free.
    pub fn register_construction(
        &mut self,
        project: crate::opening::ConstructionId,
        job: JobId,
        epoch: u64,
    ) -> Result<(), CoreError> {
        if epoch == 0 {
            return Err(CoreError::InvalidInput);
        }
        if let Some(old) = self.projects.get(&project) {
            return if *old == (job, epoch) {
                Ok(())
            } else {
                Err(CoreError::ConflictingRevision)
            };
        }
        self.projects.insert(project, (job, epoch));
        Ok(())
    }
    pub fn forget_construction(&mut self, project: crate::opening::ConstructionId) {
        self.projects.remove(&project);
        self.priority_assignments.retain(|_, (assigned, _)| *assigned != project);
    }
    /// Trusted host enrollment from current owned native builder/factory work.
    pub fn register_build_priority_assignment(&mut self, builder: UnitId, project: crate::opening::ConstructionId, epoch: u64) -> Result<(), CoreError> {
        if !self.projects.contains_key(&project) || self.token(builder) != Some(OwnershipToken { owner: ControllerId(3), epoch })
            || !matches!(self.role(builder), Some(UnitRole::Builder | UnitRole::Factory)) { return Err(CoreError::NotOwner); }
        self.priority_assignments.insert(builder, (project, epoch));
        Ok(())
    }
    pub fn forget_build_priority_assignment(&mut self, builder: UnitId) {
        self.priority_assignments.remove(&builder);
    }
}
