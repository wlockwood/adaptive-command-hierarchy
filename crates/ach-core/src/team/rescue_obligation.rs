//! Immutable named replacement-price basis, not executable rescue authority.
//! Keep one seal for the lifetime of the ORIGINAL obligation. Reviews and new
//! authorization IDs do not create additional replacement capacity. Exact
//! evidence currency, loss enforcement, replay, native reset and child commit
//! remain separate requirements; this module neither advances nor spends them.
use super::*;
use crate::team::{TeamAssignments, rescue_parent::ParentResponse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObligationRefusal {
    Bound,
    Stale,
    OriginalScopeChanged,
    PopulationChanged,
    SourcePricesChanged,
    BudgetNotExactFullReplacement,
    MissionCap,
    UnsupportedOriginal,
    InvalidSource,
    InvalidSplit,
    MissingConsent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SealedReplacementUnit {
    pub binding: RescueUnitBinding,
    pub definition: String,
    pub replacement: ResourceAmount,
}

/// Constructed only from complete legal capture plus the authoritative mission,
/// assignment registry and roster. The private seal has no renewal/reprice API.
#[derive(Debug)]
pub struct OriginalRescueObligation {
    original: MissionOrder,
    side: u8,
    platoon: PlatoonId,
    units: Vec<SealedReplacementUnit>,
    total: ResourceAmount,
}

/// A validated dry-run only. This does not allocate IDs, construct workers,
/// authorize abandonment, consume a ledger ticket or commit a transfer.
#[derive(Debug)]
pub struct PreparedNamedRescuePlan {
    original: MissionOrder,
    response: ParentResponse,
    evidence: CapturedRescueEvidence,
    released: Vec<SealedReplacementUnit>,
    retained: Vec<SealedReplacementUnit>,
    abandoned_value: ResourceAmount,
    child: MissionOrder,
    residual: MissionOrder,
}
impl PreparedNamedRescuePlan {
    pub fn response(&self) -> &ParentResponse { &self.response }
    pub fn original(&self) -> &MissionOrder {
        &self.original
    }
    pub fn released(&self) -> &[SealedReplacementUnit] {
        &self.released
    }
    pub fn retained(&self) -> &[SealedReplacementUnit] {
        &self.retained
    }
    pub fn abandoned_value(&self) -> ResourceAmount {
        self.abandoned_value
    }
    pub fn child(&self) -> &MissionOrder {
        &self.child
    }
    pub fn residual(&self) -> &MissionOrder {
        &self.residual
    }
    #[allow(clippy::too_many_arguments)]
    pub fn revalidate(
        &self,
        seal: &OriginalRescueObligation,
        evidence: &CapturedRescueEvidence,
        book: &MissionBook,
        assignments: &TeamAssignments,
        roster: &Roster,
        now: Tick,
    ) -> Result<(), ObligationRefusal> {
        if seal.original != self.original || self.evidence.revalidate(evidence, now).is_err() {
            return Err(ObligationRefusal::Stale);
        }
        seal.prepare_named_split(
            evidence,
            book,
            assignments,
            roster,
            &self.response,
            self.child.clone(),
            self.residual.clone(),
            now,
        )
        .map(|_| ())
    }
}
/// Read-only outcome of the ORIGINAL named Reach promise, independent of any
/// survivor child, assignment transfer or reduced current roster.
#[derive(Debug)]
pub struct OriginalReachProgress {
    pub mission: MissionKey,
    pub arrived: Vec<UnitId>,
    pub missing: Vec<UnitId>,
    pub terminal: Option<MissionClosure>,
}

impl OriginalRescueObligation {
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_named_split(
        &self,
        evidence: &CapturedRescueEvidence,
        book: &MissionBook,
        assignments: &TeamAssignments,
        roster: &Roster,
        response: &ParentResponse,
        child: MissionOrder,
        residual: MissionOrder,
        now: Tick,
    ) -> Result<PreparedNamedRescuePlan, ObligationRefusal> {
        use crate::brains::orderly_withdrawal::WithdrawalRole;
        use crate::team::rescue::UnknownFact::*;
        use crate::team::rescue_parent::ParentDecision;
        // The immutable whole-original promise and exact source prices are
        // validated even though the prospective children use smaller rosters.
        self.validate_round(evidence, book, assignments, roster, response, now)?;
        if evidence.active().revision.checked_add(1).is_none()
            || self
                .units
                .iter()
                .any(|u| u.binding.token.epoch.checked_add(1).is_none())
        {
            return Err(ObligationRefusal::InvalidSplit);
        }
        if !matches!(self.original.success, SuccessCondition::Reach { .. }) {
            return Err(ObligationRefusal::UnsupportedOriginal);
        }
        let ParentDecision::Release {
            released,
            abandoned_protected,
            consent,
        } = &response.decision
        else {
            return Err(ObligationRefusal::InvalidSplit);
        };
        if released.is_empty()
            || released.len() >= self.units.len()
            || abandoned_protected.len() > MAX_RESCUE_COHORT
            || !released.windows(2).all(|w| w[0] < w[1])
            || !abandoned_protected.windows(2).all(|w| w[0] < w[1])
        {
            return Err(ObligationRefusal::InvalidSplit);
        }
        let Some(consent) = consent else {
            return Err(ObligationRefusal::MissingConsent);
        };
        let required = [
            PursuerForce,
            PursuerPosition,
            PathSafety,
            DestinationSupport,
            SupportArrival,
            EscapeBounds,
            LossRisk,
            LossValue,
        ];
        if consent.accepted_unknown.len() > 9
            || consent
                .accepted_unknown
                .iter()
                .enumerate()
                .any(|(i, v)| consent.accepted_unknown[..i].contains(v))
            || required
                .iter()
                .any(|fact| !consent.accepted_unknown.contains(fact))
        {
            return Err(ObligationRefusal::MissingConsent);
        }
        let protected = evidence
            .substance
            .withdrawal
            .roles
            .iter()
            .filter(|(_, role)| **role == WithdrawalRole::Protected)
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        // This bounded shape releases escorts from ALL original protected
        // obligations. Partial protection-link reassignment needs another API.
        if protected.is_empty()
            || protected != *abandoned_protected
            || released.iter().any(|id| {
                protected.contains(id) || !self.units.iter().any(|u| u.binding.unit == *id)
            })
        {
            return Err(ObligationRefusal::InvalidSplit);
        }
        let next_roster = self
            .original
            .roster_revision
            .checked_add(1)
            .ok_or(ObligationRefusal::InvalidSplit)?;
        let active = evidence.active();
        let (released, retained): (Vec<_>, Vec<_>) = self
            .units
            .iter()
            .cloned()
            .partition(|u| released.contains(&u.binding.unit));
        let group_value = |units: &[SealedReplacementUnit]| {
            units
                .iter()
                .fold(ResourceAmount::default(), |sum, u| sum.plus(u.replacement))
        };
        let released_value = group_value(&released);
        let retained_value = group_value(&retained);
        for (order, value) in [(&child, released_value), (&residual, retained_value)] {
            let mut allowed = active.clone();
            allowed.id = order.id;
            allowed.revision = 1;
            allowed.recipient = order.recipient;
            allowed.roster_revision = next_roster;
            allowed.issued = now;
            allowed.expires = order.expires;
            allowed.deadline = order.deadline;
            allowed.rally = order.rally;
            allowed.success = order.success.clone();
            // Partition the one sealed replacement basis by exact named IDs.
            // Copying the original cap into BOTH children would renew capacity.
            // This numeric prerequisite is still not a loss enforcer.
            allowed.max_expected_loss_metal = value.metal;
            if order != &allowed
                || order.validate(now).is_err()
                || order.id.0 == 0
                || order.id == self.original.id
                || order.recipient.0 == 0
                || assignments.controller_platoon(order.recipient).is_some()
                || order.deadline <= now
                || order.deadline > response.review_tick
                || order.expires > response.authorization_expires
            {
                return Err(ObligationRefusal::InvalidSplit);
            }
        }
        if child.id == residual.id
            || child.recipient == residual.recipient
            || !matches!(child.success, SuccessCondition::Reach { .. })
            || residual.success != self.original.success
        {
            return Err(ObligationRefusal::InvalidSplit);
        }
        let abandoned_value = self
            .units
            .iter()
            .filter(|u| protected.contains(&u.binding.unit))
            .fold(ResourceAmount::default(), |sum, u| sum.plus(u.replacement));
        Ok(PreparedNamedRescuePlan {
            original: self.original.clone(),
            response: response.clone(),
            evidence: evidence.clone(),
            released,
            retained,
            abandoned_value,
            child,
            residual,
        })
    }
    pub fn observe_original_reach(
        &self,
        snapshot: &ActorSnapshot,
    ) -> Result<OriginalReachProgress, ObligationRefusal> {
        let SuccessCondition::Reach { region } = self.original.success else {
            return Err(ObligationRefusal::UnsupportedOriginal);
        };
        if snapshot.side != self.side
            || snapshot.tick < self.original.issued
            || snapshot
                .units
                .iter()
                .map(|u| u.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != snapshot.units.len()
        {
            return Err(ObligationRefusal::InvalidSource);
        }
        let mut arrived = vec![];
        let mut missing = vec![];
        for sealed in &self.units {
            let Some(unit) = snapshot.own(sealed.binding.unit) else {
                missing.push(sealed.binding.unit);
                continue;
            };
            if unit.definition != sealed.definition
                || !unit.position.finite()
                || !unit.health.is_finite()
                || !unit.max_health.is_finite()
                || unit.health < 0.
                || unit.max_health <= 0.
                || unit.health > unit.max_health
            {
                return Err(ObligationRefusal::InvalidSource);
            }
            if unit.active && unit.health > 0. && region.contains(unit.position) {
                arrived.push(unit.id);
            }
        }
        let terminal = if snapshot.tick >= self.original.deadline {
            Some(MissionClosure {
                mission: self.original.key(),
                status: MissionStatus::Failed,
                reason: TerminalReason::DeadlineExceeded,
            })
        } else if arrived.len() == self.units.len() {
            Some(MissionClosure {
                mission: self.original.key(),
                status: MissionStatus::Completed,
                reason: TerminalReason::ObjectiveMet,
            })
        } else {
            None
        };
        Ok(OriginalReachProgress {
            mission: self.original.key(),
            arrived,
            missing,
            terminal,
        })
    }
    pub fn seal(
        evidence: &CapturedRescueEvidence,
        book: &MissionBook,
        assignments: &TeamAssignments,
        roster: &Roster,
        now: Tick,
    ) -> Result<Self, ObligationRefusal> {
        Self::fresh_capture(evidence, now)?;
        let original = evidence.original();
        if original != evidence.active() {
            // Never manufacture the original promise from an already revised
            // or reduced current roster. Capture at initial scope acceptance.
            return Err(ObligationRefusal::OriginalScopeChanged);
        }
        if original.kind != MissionKind::Withdraw
            || !matches!(
                original.success,
                SuccessCondition::Reach { .. } | SuccessCondition::OccupyUntil { .. }
            )
        {
            return Err(ObligationRefusal::UnsupportedOriginal);
        }
        original
            .validate(now)
            .map_err(|_| ObligationRefusal::UnsupportedOriginal)?;
        let cohort = evidence.cohort();
        if cohort.is_empty()
            || cohort.len() > MAX_RESCUE_COHORT
            || !cohort.windows(2).all(|w| w[0].unit < w[1].unit)
        {
            return Err(ObligationRefusal::Bound);
        }
        let platoon = cohort[0]
            .platoon
            .ok_or(ObligationRefusal::UnsupportedOriginal)?;
        if platoon.0 == 0
            || cohort
                .iter()
                .any(|b| b.platoon != Some(platoon) || b.mission_recipient != original.recipient)
        {
            return Err(ObligationRefusal::PopulationChanged);
        }
        let units = Self::source_units(evidence)?;
        // Sum once in canonical full-ID order. No tolerant comparison or
        // health discount: replacement price is separate from current health.
        let total = units
            .iter()
            .fold(ResourceAmount::default(), |sum, u| sum.plus(u.replacement));
        if !total.valid() {
            return Err(ObligationRefusal::InvalidSource);
        }
        if original.max_expected_loss_metal < total.metal {
            return Err(ObligationRefusal::MissionCap);
        }
        let seal = Self {
            original: original.clone(),
            side: evidence.substance.snapshot.side,
            platoon,
            units,
            total,
        };
        seal.validate_population(book, assignments, roster, now)?;
        Ok(seal)
    }

    pub fn original(&self) -> &MissionOrder {
        &self.original
    }
    pub fn total(&self) -> ResourceAmount {
        self.total
    }
    pub fn units(&self) -> &[SealedReplacementUnit] {
        &self.units
    }

    /// Current membership gate for a host to call AFTER any delivery/reconcile
    /// and immediately before generation/dispatch. It is scope validation only,
    /// not evidence currency or native stop/cleanup authorization.
    pub fn validate_population(
        &self,
        book: &MissionBook,
        assignments: &TeamAssignments,
        roster: &Roster,
        now: Tick,
    ) -> Result<(), ObligationRefusal> {
        let active = book
            .active()
            .ok_or(ObligationRefusal::OriginalScopeChanged)?;
        if book.state().terminal() {
            return Err(ObligationRefusal::Stale);
        }
        self.validate_order(active, now)?;
        let ids = self.units.iter().map(|u| u.binding.unit).collect();
        if assignments.members(Some(self.platoon)) != ids
            || assignments.controller_platoon(active.recipient) != Some(Some(self.platoon))
            || self.units.iter().any(|u| {
                let b = u.binding;
                assignments.assignment(b.unit) != Some(Some(self.platoon))
                    || assignments.controller_platoon(b.token.owner) != Some(Some(self.platoon))
                    || roster.token(b.unit) != Some(b.token)
                    || roster.role(b.unit) != Some(UnitRole::Combat)
            })
        {
            return Err(ObligationRefusal::PopulationChanged);
        }
        Ok(())
    }

    /// Validate one NEW parent round against the SAME original price basis.
    /// The caller still must use the ledger's actual authorization/replay gates
    /// and exact capture revalidation. Passing this never sets enforceable flags.
    #[allow(clippy::too_many_arguments)]
    pub fn validate_round(
        &self,
        evidence: &CapturedRescueEvidence,
        book: &MissionBook,
        assignments: &TeamAssignments,
        roster: &Roster,
        response: &ParentResponse,
        now: Tick,
    ) -> Result<(), ObligationRefusal> {
        if response.cohort.len() > MAX_RESCUE_COHORT || response.prices.len() > MAX_RESCUE_COHORT {
            return Err(ObligationRefusal::Bound);
        }
        Self::fresh_capture(evidence, now)?;
        if evidence.original() != &self.original
            || book.active() != Some(evidence.active())
            || evidence.substance.snapshot.side != self.side
        {
            return Err(ObligationRefusal::OriginalScopeChanged);
        }
        self.validate_population(book, assignments, roster, now)?;
        if evidence.cohort() != self.units.iter().map(|u| u.binding).collect::<Vec<_>>() {
            return Err(ObligationRefusal::PopulationChanged);
        }
        let current =
            Self::source_units(evidence).map_err(|_| ObligationRefusal::SourcePricesChanged)?;
        let prices = self
            .units
            .iter()
            .map(|u| (u.binding.unit, u.replacement))
            .collect::<Vec<_>>();
        if current != self.units || response.prices != prices {
            return Err(ObligationRefusal::SourcePricesChanged);
        }
        if response.authorization_id.0 == 0
            || response.directive_revision == 0
            || response.parent != self.original.parent
            || response.mission != evidence.active().key()
            || response.roster_revision != self.original.roster_revision
            || response.cohort != evidence.cohort()
            || response.mission_expires != self.original.expires
            || response.mission_deadline != self.original.deadline
            || response.objective.success != self.original.success
            || !response.objective.cohort_retained
        {
            return Err(ObligationRefusal::OriginalScopeChanged);
        }
        if response.evidence_observed_at != evidence.observed_at()
            || response.evidence_expires != evidence.expires()
            || response.authorization_expires > evidence.expires()
            || response.authorization_expires > self.original.expires.min(self.original.deadline)
            || response.authorization_expires <= now
            || response.review_tick <= now
            || response.review_tick > response.authorization_expires
        {
            return Err(ObligationRefusal::Stale);
        }
        if !response.loss_budget.valid() || response.loss_budget != self.total {
            return Err(ObligationRefusal::BudgetNotExactFullReplacement);
        }
        Ok(())
    }

    fn validate_order(&self, active: &MissionOrder, now: Tick) -> Result<(), ObligationRefusal> {
        if now >= self.original.expires.min(self.original.deadline) {
            return Err(ObligationRefusal::Stale);
        }
        active
            .validate(now)
            .map_err(|_| ObligationRefusal::UnsupportedOriginal)?;
        if active.revision < self.original.revision
            || !active.region.valid()
            || active.region.center.distance(self.original.region.center) + active.region.radius
                > self.original.region.radius
        {
            return Err(ObligationRefusal::OriginalScopeChanged);
        }
        // Allow precisely the already-supported acknowledged same-cohort
        // narrowing. No cap, expiry, doctrine, goal, roster or parent changes.
        let mut allowed = self.original.clone();
        allowed.revision = active.revision;
        allowed.region = active.region;
        allowed.rally = active.rally;
        for c in &mut allowed.constraints {
            if let HardConstraint::StayWithin { region } = c {
                if *region == self.original.region {
                    *region = active.region;
                }
            }
        }
        if &allowed != active {
            return Err(ObligationRefusal::OriginalScopeChanged);
        }
        if active.max_expected_loss_metal < self.total.metal {
            return Err(ObligationRefusal::MissionCap);
        }
        Ok(())
    }

    fn fresh_capture(e: &CapturedRescueEvidence, now: Tick) -> Result<(), ObligationRefusal> {
        if e.observed_at() != now || now >= e.expires() {
            return Err(ObligationRefusal::Stale);
        }
        if e.cohort().len() > MAX_RESCUE_COHORT {
            return Err(ObligationRefusal::Bound);
        }
        Ok(())
    }
    fn source_units(
        e: &CapturedRescueEvidence,
    ) -> Result<Vec<SealedReplacementUnit>, ObligationRefusal> {
        e.cohort()
            .iter()
            .map(|binding| {
                let own = e
                    .substance
                    .snapshot
                    .own(binding.unit)
                    .ok_or(ObligationRefusal::InvalidSource)?;
                let profile = e
                    .substance
                    .snapshot
                    .profiles
                    .get(&own.definition)
                    .ok_or(ObligationRefusal::InvalidSource)?;
                if own.definition.is_empty()
                    || own.definition.len() > 128
                    || !profile.cost.valid()
                    || own.role != UnitRole::Combat
                    || !own.active
                    || own.health <= 0.
                {
                    return Err(ObligationRefusal::InvalidSource);
                }
                Ok(SealedReplacementUnit {
                    binding: *binding,
                    definition: own.definition.clone(),
                    replacement: profile.cost,
                })
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "rescue_obligation_tests.rs"]
mod tests;
