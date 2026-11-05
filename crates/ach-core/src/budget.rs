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
#[derive(Clone)]
struct Reservation {
    request: ReservationRequest,
    spent: ResourceAmount,
    committed: bool,
    canceled: bool,
}
#[derive(Clone, Default)]
pub struct BudgetLedger {
    authorizations: BTreeMap<AuthorizationId, Authorization>,
    reservations: BTreeMap<ReservationId, Reservation>,
    funding_increases: BTreeMap<AuthorizationId, crate::budget_funding::FundingIncrease>,
}
impl BudgetLedger {
    /// One exclusive root resource pool. Multiple grants cannot each reuse the
    /// same observed stock as backing. Never infer payments from held cost.
    pub fn funding_snapshot(
        &self,
        id: AuthorizationId,
    ) -> Option<crate::budget_funding::FundingSnapshot> {
        if self.authorizations.len() != 1 {
            return None;
        }
        let grant = self.authorizations.get(&id)?;
        let paid = self
            .reservations
            .values()
            .filter(|r| r.request.authorization == id)
            .fold(ResourceAmount::default(), |sum, r| {
                sum.plus(ResourceAmount::new(
                    r.spent.metal.min(r.request.amount.metal),
                    r.spent.energy.min(r.request.amount.energy),
                ))
            });
        if !paid.valid() {
            return None;
        }
        let latest = self.funding_increases.get(&id).copied();
        Some(crate::budget_funding::FundingSnapshot {
            authorization: id,
            limit: grant.limit,
            used: self.used(id),
            paid,
            expires: grant.expires,
            revision: latest.map_or(0, |r| r.revision),
            latest,
        })
    }

    pub(crate) fn validate_funding_increase(
        &self,
        request: &crate::budget_funding::FundingIncrease,
        now: Tick,
    ) -> Result<(), CoreError> {
        let snapshot = self
            .funding_snapshot(request.authorization)
            .ok_or(CoreError::Missing)?;
        if now >= snapshot.expires {
            return Err(CoreError::Expired);
        }
        if request.observed_tick != now {
            return Err(CoreError::StaleRevision);
        }
        if request.previous_limit != snapshot.limit
            || request.paid != snapshot.paid
            || Some(request.revision) != snapshot.revision.checked_add(1)
        {
            return Err(CoreError::ConflictingRevision);
        }
        let backing = request.backing().ok_or(CoreError::InvalidInput)?;
        if !request.limit.valid()
            || request.limit == snapshot.limit
            || request.limit.metal < snapshot.limit.metal
            || request.limit.energy < snapshot.limit.energy
            || (request.limit.metal > snapshot.limit.metal && request.limit.metal > backing.metal)
            || (request.limit.energy > snapshot.limit.energy
                && request.limit.energy > backing.energy)
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }

    /// Paired Strategy preflight already succeeded. No callbacks, reservations,
    /// spend mutation or fallible validation occurs between the two commits.
    pub(crate) fn commit_funding_increase(
        &mut self,
        request: crate::budget_funding::FundingIncrease,
    ) {
        self.authorizations
            .get_mut(&request.authorization)
            .expect("validated grant")
            .limit = request.limit;
        self.funding_increases
            .insert(request.authorization, request);
    }
    /// Exact authorization charge retained for this reservation. Live and
    /// completed reservations retain their full hold; cancellation releases
    /// only the unspent portion. Unknown identities remain explicitly unknown.
    pub fn reservation_charge(&self, id: ReservationId) -> Option<ResourceAmount> {
        self.reservations.get(&id).map(|r| {
            if r.canceled {
                r.spent
            } else {
                r.request.amount
            }
        })
    }

    /// Read the original grant without creating or renewing authority.
    pub fn authorization(&self, id: AuthorizationId) -> Option<&Authorization> {
        self.authorizations.get(&id)
    }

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
