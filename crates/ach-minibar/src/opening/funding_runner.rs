//! Optional Strategy-owned permission growth from synchronized own observations.
use super::*;
use ach_core::budget_funding::{
    CashBackedAuthorizationConfig, FundingObservation, FundingOutcome, FundingPolicy, FundingReport,
};

#[derive(Clone, Copy)]
struct OwnStorageCapture {
    side: u8,
    tick: Tick,
    capacity: ResourceAmount,
}
pub(super) struct CashFundingRuntime {
    policy: FundingPolicy,
    storage: Option<OwnStorageCapture>,
}
impl CashFundingRuntime {
    pub(super) fn new(config: CashBackedAuthorizationConfig) -> Result<Self, AdapterError> {
        Ok(Self {
            policy: FundingPolicy::new(config).map_err(err)?,
            storage: None,
        })
    }
    pub(super) fn capture(&mut self, side: u8, tick: Tick, capacity: ResourceAmount) {
        self.storage = capacity.valid().then_some(OwnStorageCapture {
            side,
            tick,
            capacity,
        });
    }
    pub(super) fn report(
        &self,
        current_limit: Option<ResourceAmount>,
        revision: u64,
    ) -> FundingReport {
        FundingReport {
            schema: "ach-cash-backed-authorization-v1".into(),
            current_limit,
            revision,
            decisions: self.policy.records().to_vec(),
            records_truncated: self.policy.records_truncated(),
        }
    }
}
impl OpeningStrategicRuntime {
    /// Called only after capture reconciles owned native payments into the ledger.
    pub(in crate::opening::runner) fn capture_funding_economy(
        &mut self,
        side: u8,
        tick: Tick,
        capacity: ResourceAmount,
    ) {
        if let Some(funding) = &mut self.funding {
            funding.capture(side, tick, capacity);
        }
    }
}
impl OpeningHost {
    pub(super) fn refresh_cash_funding(
        &mut self,
        snapshot: &ActorSnapshot,
        runtime: &mut OpeningStrategicRuntime,
        accounting_known: bool,
    ) -> Result<(), AdapterError> {
        let Some(funding) = &mut runtime.funding else {
            return Ok(());
        };
        // First bind the parent through its ordinary initial decision. Do not
        // consume a poll or synthesize a prior limit before that observation.
        if runtime.controller.current_lifetime_limit().is_none() {
            return Ok(());
        }
        let capture = funding.storage;
        let synchronized = snapshot.side == self.side
            && self.physical_tick == snapshot.tick.0
            && capture.is_some_and(|c| c.side == self.side && c.tick == snapshot.tick);
        let owned_jobs_known = self.bridge.jobs().all(|job| {
            job.state() != S::Unresolved
                && self
                    .reservations
                    .get(&job.job())
                    .is_some_and(|reservation| {
                        reservation.0 == job.job().0
                            && self
                                .ledger
                                .reservation_charge(*reservation)
                                .is_some_and(|charge| charge.valid())
                    })
        });
        let observation = FundingObservation {
            tick: snapshot.tick,
            evidence_tick: synchronized.then_some(snapshot.tick),
            ledger: self.ledger.funding_snapshot(AuthorizationId(1)),
            stocks: Some(snapshot.resources),
            capacity: capture.map(|c| c.capacity),
            accounting_known: accounting_known && owned_jobs_known && synchronized,
        };
        let Some(mut decision) = funding.policy.poll(observation) else {
            return Ok(());
        };
        if let Some(request) = decision.increase {
            // Missing/exclusive-pool facts withhold funding in the pure policy;
            // they must not turn an unknown observation into a host failure.
            runtime
                .controller
                .bind_funding_authorization(&self.ledger, AuthorizationId(1))
                .map_err(err)?;
            runtime
                .controller
                .apply_funded_authorization(&mut self.ledger, &request, snapshot.tick)
                .map_err(err)?;
            self.ledger_limit = request.limit;
            decision.outcome = FundingOutcome::Applied;
        }
        funding.policy.record(decision);
        Ok(())
    }
}
