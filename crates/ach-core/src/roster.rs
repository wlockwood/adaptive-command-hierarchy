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
#[derive(Default)]
pub struct Roster {
    owners: BTreeMap<UnitId, OwnershipToken>,
    roles: BTreeMap<UnitId, UnitRole>,
}
impl Roster {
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
    pub fn remove(&mut self, unit: UnitId) {
        self.owners.remove(&unit);
        self.roles.remove(&unit);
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
    pub fn authorize(&self, p: &CommandProposal) -> Result<(), CoreError> {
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
}
