//! Bounded permission backed by paid costs and current own stored resources.
//! No predicted income, cash transfer, engine command or new authorization ID.
use crate::{AuthorizationId, CoreError, ResourceAmount, Tick};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CashBackedAuthorizationConfig {
    pub max_limit: ResourceAmount,
    #[serde(default = "default_interval")]
    pub interval_ticks: u64,
    #[serde(default = "default_increment")]
    pub minimum_increment: ResourceAmount,
    #[serde(default = "default_records")]
    pub max_records: usize,
}
fn default_interval() -> u64 {
    150
}
fn default_increment() -> ResourceAmount {
    ResourceAmount::new(25., 250.)
}
fn default_records() -> usize {
    128
}
impl CashBackedAuthorizationConfig {
    pub fn validate(&self) -> Result<(), CoreError> {
        if !self.max_limit.valid()
            || self.max_limit == ResourceAmount::default()
            || !self.minimum_increment.valid()
            || self.minimum_increment.metal <= 0.
            || self.minimum_increment.energy <= 0.
            || !(1..=9000).contains(&self.interval_ticks)
            || !(1..=4096).contains(&self.max_records)
        {
            return Err(CoreError::InvalidInput);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FundingIncrease {
    pub authorization: AuthorizationId,
    pub revision: u64,
    pub observed_tick: Tick,
    pub previous_limit: ResourceAmount,
    pub limit: ResourceAmount,
    /// Known payments capped per reservation to the original source-priced hold.
    pub paid: ResourceAmount,
    pub stocks: ResourceAmount,
    pub capacity: ResourceAmount,
}
impl FundingIncrease {
    pub fn backing(&self) -> Option<ResourceAmount> {
        if !self.paid.valid() || !self.stocks.valid() || !self.capacity.valid() {
            return None;
        }
        let total = self.paid.plus(ResourceAmount::new(
            self.stocks.metal.min(self.capacity.metal),
            self.stocks.energy.min(self.capacity.energy),
        ));
        total.valid().then_some(total)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FundingSnapshot {
    pub authorization: AuthorizationId,
    pub limit: ResourceAmount,
    pub used: ResourceAmount,
    pub paid: ResourceAmount,
    pub expires: Tick,
    pub revision: u64,
    pub latest: Option<FundingIncrease>,
}
impl FundingSnapshot {
    fn valid(&self) -> bool {
        self.authorization.0 != 0
            && self.limit.valid()
            && self.used.valid()
            && self.paid.valid()
            && self.limit.covers(self.used)
            && self.used.covers(self.paid)
            && match self.latest {
                Some(last) => {
                    last.authorization == self.authorization
                        && last.revision == self.revision
                        && last.limit == self.limit
                }
                None => self.revision == 0,
            }
    }
}

#[derive(Clone, Debug)]
pub struct FundingObservation {
    pub tick: Tick,
    /// Bound by the owning adapter to reconciled own resource/spend data.
    pub evidence_tick: Option<Tick>,
    pub ledger: Option<FundingSnapshot>,
    pub stocks: Option<ResourceAmount>,
    pub capacity: Option<ResourceAmount>,
    pub accounting_known: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FundingOutcome {
    UnknownAccounting,
    NoIncrease,
    Proposed,
    Applied,
    Expired,
    Stale,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FundingDecision {
    pub tick: Tick,
    pub evidence_tick: Option<Tick>,
    pub accounting_known: bool,
    pub outcome: FundingOutcome,
    pub ledger: Option<FundingSnapshot>,
    pub stocks: Option<ResourceAmount>,
    pub capacity: Option<ResourceAmount>,
    pub backing: Option<ResourceAmount>,
    pub increase: Option<FundingIncrease>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FundingReport {
    pub schema: String,
    pub current_limit: Option<ResourceAmount>,
    pub revision: u64,
    pub decisions: Vec<FundingDecision>,
    pub records_truncated: bool,
}

pub struct FundingPolicy {
    config: CashBackedAuthorizationConfig,
    last_poll: Option<Tick>,
    bound: Option<(AuthorizationId, Tick)>,
    last_paid: Option<ResourceAmount>,
    records: Vec<FundingDecision>,
    truncated: bool,
}
impl FundingPolicy {
    pub fn new(config: CashBackedAuthorizationConfig) -> Result<Self, CoreError> {
        config.validate()?;
        Ok(Self {
            config,
            last_poll: None,
            bound: None,
            last_paid: None,
            records: vec![],
            truncated: false,
        })
    }
    pub fn records(&self) -> &[FundingDecision] {
        &self.records
    }
    pub fn records_truncated(&self) -> bool {
        self.truncated
    }
    pub fn record(&mut self, decision: FundingDecision) {
        if self.records.len() < self.config.max_records {
            self.records.push(decision);
        } else {
            self.truncated = true;
        }
    }
    pub fn poll(&mut self, observation: FundingObservation) -> Option<FundingDecision> {
        let tick = observation.tick;
        let mut row = FundingDecision {
            tick,
            evidence_tick: observation.evidence_tick,
            accounting_known: observation.accounting_known,
            outcome: FundingOutcome::UnknownAccounting,
            ledger: observation.ledger.filter(FundingSnapshot::valid),
            stocks: observation.stocks.filter(|v| v.valid()),
            capacity: observation.capacity.filter(|v| v.valid()),
            backing: None,
            increase: None,
        };
        if self.last_poll.is_some_and(|last| tick < last) {
            row.outcome = FundingOutcome::Stale;
            return Some(row);
        }
        if self
            .last_poll
            .is_some_and(|last| tick.0 - last.0 < self.config.interval_ticks)
        {
            return None;
        }
        self.last_poll = Some(tick);
        let (Some(snapshot), Some(stocks), Some(capacity)) = (row.ledger, row.stocks, row.capacity)
        else {
            return Some(row);
        };
        if !observation.accounting_known
            || observation.evidence_tick != Some(tick)
            || self
                .bound
                .is_some_and(|b| b != (snapshot.authorization, snapshot.expires))
            || self
                .last_paid
                .is_some_and(|paid| !snapshot.paid.covers(paid))
            || !self.config.max_limit.covers(snapshot.limit)
        {
            return Some(row);
        }
        self.bound = Some((snapshot.authorization, snapshot.expires));
        self.last_paid = Some(snapshot.paid);
        if tick >= snapshot.expires {
            row.outcome = FundingOutcome::Expired;
            return Some(row);
        }
        let Some(revision) = snapshot.revision.checked_add(1) else {
            return Some(row);
        };
        let mut quote = FundingIncrease {
            authorization: snapshot.authorization,
            revision,
            observed_tick: tick,
            previous_limit: snapshot.limit,
            limit: snapshot.limit,
            paid: snapshot.paid,
            stocks,
            capacity,
        };
        let Some(backing) = quote.backing() else {
            return Some(row);
        };
        row.backing = Some(backing);
        let metal = backing.metal.min(self.config.max_limit.metal);
        let energy = backing.energy.min(self.config.max_limit.energy);
        if metal - snapshot.limit.metal >= self.config.minimum_increment.metal {
            quote.limit.metal = metal;
        }
        if energy - snapshot.limit.energy >= self.config.minimum_increment.energy {
            quote.limit.energy = energy;
        }
        if quote.limit == snapshot.limit {
            row.outcome = FundingOutcome::NoIncrease;
        } else {
            row.outcome = FundingOutcome::Proposed;
            row.increase = Some(quote);
        }
        Some(row)
    }
}
