//! Fresh assignment proof for future rescue effects. This supplements the frozen
//! v1 rescue contract; it does not accept a v1 directive or apply any effect.
use crate::{ControllerId, MissionKey, OwnershipToken, PlatoonId, Tick, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RescueUnitBinding {
    pub unit: UnitId,
    pub token: OwnershipToken,
    pub platoon: Option<PlatoonId>,
    pub mission_recipient: ControllerId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RescueAuthority {
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub parent: ControllerId,
    pub mission_expires: Tick,
    pub mission_deadline: Tick,
    pub evidence_observed_at: Tick,
    pub evidence_expires: Tick,
    pub authorization_expires: Tick,
    /// Complete original cohort, including protected units not being released.
    /// Owner need not equal parent or recipient. Expected epochs are captured
    /// when authorization is accepted; rebuilding them would erase staleness.
    pub original_cohort: Vec<RescueUnitBinding>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentRescueAuthority {
    pub now: Tick,
    pub mission: MissionKey,
    pub roster_revision: u64,
    pub parent: ControllerId,
    pub mission_active: bool,
    pub mission_expires: Tick,
    pub mission_deadline: Tick,
    /// Set only after checking current legal evidence, named members and route
    /// facts. Updating a timestamp alone must never set this true.
    pub evidence_unchanged: bool,
    pub current_cohort: Vec<RescueUnitBinding>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RescueAuthorityRefusal {
    InvalidBinding,
    StaleMission,
    StaleRoster,
    WrongParent,
    Expired,
    EvidenceChanged,
    AssignmentChanged,
    CounterOverflow,
}
impl RescueAuthority {
    pub fn revalidate(
        &self,
        current: &CurrentRescueAuthority,
    ) -> Result<(), RescueAuthorityRefusal> {
        let valid = |units: &[RescueUnitBinding]| {
            units.iter().all(|u| {
                u.unit.0 != 0
                    && u.token.owner.0 != 0
                    && u.token.epoch != 0
                    && u.mission_recipient.0 != 0
                    && u.platoon.is_none_or(|p| p.0 != 0)
            }) && !units.is_empty()
                && units.windows(2).all(|w| w[0].unit < w[1].unit)
        };
        if !valid(&self.original_cohort)
            || !valid(&current.current_cohort)
            || self.parent.0 == 0
            || self.mission.id.0 == 0
            || self.mission.revision == 0
            || self.evidence_observed_at >= self.evidence_expires
            || self.authorization_expires > self.mission_expires
            || self.authorization_expires > self.mission_deadline
            || self.authorization_expires > self.evidence_expires
        {
            return Err(RescueAuthorityRefusal::InvalidBinding);
        }
        if self.mission != current.mission || !current.mission_active {
            return Err(RescueAuthorityRefusal::StaleMission);
        }
        if self.roster_revision != current.roster_revision {
            return Err(RescueAuthorityRefusal::StaleRoster);
        }
        if self.parent != current.parent {
            return Err(RescueAuthorityRefusal::WrongParent);
        }
        if self.mission_expires != current.mission_expires
            || self.mission_deadline != current.mission_deadline
            || current.now < self.evidence_observed_at
            || current.now >= self.authorization_expires
            || current.now >= self.evidence_expires
            || current.now >= current.mission_expires
            || current.now >= current.mission_deadline
        {
            return Err(RescueAuthorityRefusal::Expired);
        }
        if !current.evidence_unchanged {
            return Err(RescueAuthorityRefusal::EvidenceChanged);
        }
        if self.original_cohort != current.current_cohort {
            return Err(RescueAuthorityRefusal::AssignmentChanged);
        }
        self.mission
            .revision
            .checked_add(1)
            .ok_or(RescueAuthorityRefusal::CounterOverflow)?;
        self.roster_revision
            .checked_add(1)
            .ok_or(RescueAuthorityRefusal::CounterOverflow)?;
        Ok(())
    }
}
