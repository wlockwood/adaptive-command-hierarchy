use crate::*;
use std::collections::BTreeMap;
#[derive(Clone, Debug)]
pub struct Authorization {
    pub id: AuthorizationId,
    pub limit: ResourceAmount,
    pub expires: Tick,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ReservationRequest {
    pub id: ReservationId,
    pub authorization: AuthorizationId,
    pub owner: ControllerId,
    pub amount: ResourceAmount,
}
struct Reservation {
    request: ReservationRequest,
    spent: ResourceAmount,
    committed: bool,
    canceled: bool,
}
#[derive(Default)]
pub struct BudgetLedger {
    authorizations: BTreeMap<AuthorizationId, Authorization>,
    reservations: BTreeMap<ReservationId, Reservation>,
}
impl BudgetLedger {
    pub fn grant(&mut self, a: Authorization) -> Result<(), CoreError> {
        if !a.limit.valid() || self.authorizations.contains_key(&a.id) {
            return Err(CoreError::InvalidInput);
        }
        self.authorizations.insert(a.id, a);
        Ok(())
    }
    pub fn reserve(
        &mut self,
        r: ReservationRequest,
        now: Tick,
    ) -> Result<ReservationId, CoreError> {
        if !r.amount.valid() {
            return Err(CoreError::InvalidInput);
        }
        if let Some(old) = self.reservations.get(&r.id) {
            return if old.request == r && !old.canceled {
                Ok(r.id)
            } else {
                Err(CoreError::ConflictingRevision)
            };
        }
        let a = self
            .authorizations
            .get(&r.authorization)
            .ok_or(CoreError::Missing)?;
        if now >= a.expires {
            return Err(CoreError::Expired);
        }
        if !a.limit.covers(self.used(a.id).plus(r.amount)) {
            return Err(CoreError::BudgetUnavailable);
        }
        let id = r.id;
        self.reservations.insert(
            id,
            Reservation {
                request: r,
                spent: ResourceAmount::default(),
                committed: false,
                canceled: false,
            },
        );
        Ok(id)
    }
    pub fn commit(&mut self, id: ReservationId, now: Tick) -> Result<(), CoreError> {
        let r = self.reservations.get_mut(&id).ok_or(CoreError::Missing)?;
        if r.canceled {
            return Err(CoreError::Expired);
        }
        if !r.committed && now >= self.authorizations[&r.request.authorization].expires {
            return Err(CoreError::Expired);
        }
        r.committed = true;
        Ok(())
    }
    pub fn cancel(&mut self, id: ReservationId) -> Result<ResourceAmount, CoreError> {
        let r = self.reservations.get_mut(&id).ok_or(CoreError::Missing)?;
        if r.canceled {
            return Ok(ResourceAmount::default());
        }
        r.canceled = true;
        Ok(r.request.amount.minus(r.spent))
    }
    pub fn record_spend(
        &mut self,
        id: ReservationId,
        cumulative: ResourceAmount,
    ) -> Result<(), CoreError> {
        let r = self.reservations.get_mut(&id).ok_or(CoreError::Missing)?;
        if !r.committed
            || !cumulative.valid()
            || !r.request.amount.covers(cumulative)
            || !cumulative.covers(r.spent)
        {
            return Err(CoreError::InvalidInput);
        }
        if r.canceled && cumulative != r.spent {
            return Err(CoreError::Expired);
        }
        r.spent = cumulative;
        Ok(())
    }
    pub fn used(&self, id: AuthorizationId) -> ResourceAmount {
        self.reservations
            .values()
            .filter(|r| r.request.authorization == id)
            .fold(ResourceAmount::default(), |sum, r| {
                sum.plus(if r.canceled {
                    r.spent
                } else {
                    r.request.amount
                })
            })
    }
}
