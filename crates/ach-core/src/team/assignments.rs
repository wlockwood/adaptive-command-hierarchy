use crate::{ControllerId, CoreError, OwnershipToken, PlatoonId, Roster, Tick, UnitId, UnitRole};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssignmentTransfer {
    pub unit: UnitId,
    pub from: Option<PlatoonId>,
    pub to: Option<PlatoonId>,
    pub old_owner: ControllerId,
    pub new_owner: ControllerId,
    pub old_epoch: u64,
    pub new_epoch: u64,
    pub tick: Tick,
}

/// One requested ownership change in a prepared batch: an unassigned reserve unit to a receiving platoon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchTransferRequest {
    pub unit: UnitId,
    pub expected: OwnershipToken,
    pub destination: PlatoonId,
    pub destination_owner: ControllerId,
}

/// A completely validated batch. Committing it cannot fail and performs no further checks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PreparedBatch {
    transfers: Vec<(AssignmentTransfer, OwnershipToken)>,
    new_bindings: Vec<(ControllerId, PlatoonId)>,
}
impl PreparedBatch {
    pub fn token(&self, unit: UnitId) -> Option<OwnershipToken> {
        self.transfers
            .iter()
            .find(|(transfer, _)| transfer.unit == unit)
            .map(|(_, token)| *token)
    }
}

/// Team membership and controller bindings, backed by one authoritative roster.
#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub struct TeamAssignments {
    assignments: BTreeMap<UnitId, Option<PlatoonId>>,
    controllers: BTreeMap<ControllerId, Option<PlatoonId>>,
    history: Vec<AssignmentTransfer>,
}

impl TeamAssignments {
    /// Bind a controller once; `None` identifies a reserve controller.
    pub fn bind_controller(
        &mut self,
        owner: ControllerId,
        platoon: Option<PlatoonId>,
    ) -> Result<(), CoreError> {
        if owner.0 == 0 || platoon.is_some_and(|id| id.0 == 0) {
            return Err(CoreError::InvalidInput);
        }
        if self.controllers.contains_key(&owner) {
            return Err(CoreError::Duplicate);
        }
        self.controllers.insert(owner, platoon);
        Ok(())
    }

    pub fn register(
        &mut self,
        unit: UnitId,
        platoon: Option<PlatoonId>,
        roster: &Roster,
    ) -> Result<(), CoreError> {
        if self.assignments.contains_key(&unit) {
            return Err(CoreError::Duplicate);
        }
        Self::require_combat(unit, roster)?;
        let token = roster.token(unit).ok_or(CoreError::Missing)?;
        self.require_binding(token.owner, platoon)?;
        self.assignments.insert(unit, platoon);
        Ok(())
    }

    /// Distinguish an unregistered unit (`None`) from reserve (`Some(None)`).
    pub fn assignment(&self, unit: UnitId) -> Option<Option<PlatoonId>> {
        self.assignments.get(&unit).copied()
    }

    pub fn members(&self, platoon: Option<PlatoonId>) -> BTreeSet<UnitId> {
        self.assignments
            .iter()
            .filter_map(|(&unit, &membership)| (membership == platoon).then_some(unit))
            .collect()
    }

    /// Exact registered controller binding; None means unregistered.
    pub fn controller_platoon(&self, owner: ControllerId) -> Option<Option<PlatoonId>> {
        self.controllers.get(&owner).copied()
    }

    pub fn history(&self) -> &[AssignmentTransfer] {
        &self.history
    }

    /// Atomically advance roster ownership and membership after validating both bindings.
    /// Native order reset and acknowledgment remain the team runtime's responsibility.
    #[allow(clippy::too_many_arguments)]
    pub fn transfer(
        &mut self,
        unit: UnitId,
        expected: OwnershipToken,
        destination: Option<PlatoonId>,
        destination_owner: ControllerId,
        tick: Tick,
        roster: &mut Roster,
    ) -> Result<AssignmentTransfer, CoreError> {
        let source = self.assignment(unit).ok_or(CoreError::Missing)?;
        Self::require_combat(unit, roster)?;
        let current = roster.token(unit).ok_or(CoreError::Missing)?;
        if current != expected {
            return Err(CoreError::NotOwner);
        }
        self.require_binding(current.owner, source)?;
        self.require_binding(destination_owner, destination)?;
        if self.history.last().is_some_and(|last| tick < last.tick) {
            return Err(CoreError::InvalidInput);
        }
        if source == destination && current.owner == destination_owner {
            return Err(CoreError::Duplicate);
        }

        // Roster checks epoch overflow before changing its token. All registry
        // validation precedes this call, so a rejected transfer changes neither.
        let ack = roster.transfer(unit, expected, destination_owner, tick)?;
        let transfer = AssignmentTransfer {
            unit,
            from: source,
            to: destination,
            old_owner: current.owner,
            new_owner: ack.token.owner,
            old_epoch: current.epoch,
            new_epoch: ack.token.epoch,
            tick,
        };
        self.assignments.insert(unit, destination);
        self.history.push(transfer.clone());
        Ok(transfer)
    }

    /// Validate a whole reserve-to-platoon batch against the authoritative roster and registry WITHOUT
    /// changing either. `new_bindings` are controllers the batch will create (new squad owners). Every
    /// ownership, binding, epoch and ordering check runs here; `commit_batch` then cannot fail.
    pub(crate) fn prepare_batch(
        &self,
        roster: &Roster,
        requests: &[BatchTransferRequest],
        new_bindings: &[(ControllerId, PlatoonId)],
        tick: Tick,
    ) -> Result<PreparedBatch, CoreError> {
        if requests.is_empty() {
            return Err(CoreError::InvalidInput);
        }
        if self.history.last().is_some_and(|last| tick < last.tick) {
            return Err(CoreError::InvalidInput);
        }
        let mut created = BTreeMap::new();
        for &(owner, platoon) in new_bindings {
            if owner.0 == 0
                || platoon.0 == 0
                || self.controllers.contains_key(&owner)
                || created.insert(owner, platoon).is_some()
            {
                return Err(CoreError::InvalidInput);
            }
        }
        let mut seen = BTreeSet::new();
        let mut transfers = Vec::with_capacity(requests.len());
        for request in requests {
            if !seen.insert(request.unit) {
                return Err(CoreError::Duplicate);
            }
            if self.assignment(request.unit) != Some(None) {
                return Err(CoreError::AuthorityViolation);
            }
            Self::require_combat(request.unit, roster)?;
            let current = roster.token(request.unit).ok_or(CoreError::Missing)?;
            if current != request.expected {
                return Err(CoreError::NotOwner);
            }
            self.require_binding(current.owner, None)?;
            let destination_ok = self.controllers.get(&request.destination_owner)
                == Some(&Some(request.destination))
                || created.get(&request.destination_owner) == Some(&request.destination);
            if !destination_ok {
                return Err(CoreError::AuthorityViolation);
            }
            let new_epoch = current
                .epoch
                .checked_add(1)
                .ok_or(CoreError::InvalidInput)?;
            let new_token = OwnershipToken {
                owner: request.destination_owner,
                epoch: new_epoch,
            };
            transfers.push((
                AssignmentTransfer {
                    unit: request.unit,
                    from: None,
                    to: Some(request.destination),
                    old_owner: current.owner,
                    new_owner: new_token.owner,
                    old_epoch: current.epoch,
                    new_epoch,
                    tick,
                },
                new_token,
            ));
        }
        Ok(PreparedBatch {
            transfers,
            new_bindings: new_bindings.to_vec(),
        })
    }

    /// Apply a batch from `prepare_batch`. Infallible by construction: the caller must hold the same
    /// registry and roster that were validated, with no mutation in between.
    pub(crate) fn commit_batch(&mut self, prepared: PreparedBatch, roster: &mut Roster) {
        for (owner, platoon) in prepared.new_bindings {
            self.controllers.insert(owner, Some(platoon));
        }
        for (transfer, token) in prepared.transfers {
            roster.commit_prepared_transfer(transfer.unit, token);
            self.assignments.insert(transfer.unit, transfer.to);
            self.history.push(transfer);
        }
    }

    fn require_combat(unit: UnitId, roster: &Roster) -> Result<(), CoreError> {
        match roster.role(unit) {
            Some(UnitRole::Combat) => Ok(()),
            Some(_) => Err(CoreError::AuthorityViolation),
            None => Err(CoreError::Missing),
        }
    }

    fn require_binding(
        &self,
        owner: ControllerId,
        platoon: Option<PlatoonId>,
    ) -> Result<(), CoreError> {
        if self.controllers.get(&owner) == Some(&platoon) {
            Ok(())
        } else {
            Err(CoreError::AuthorityViolation)
        }
    }
}

#[cfg(test)]
mod batch_tests {
    use super::*;
    use crate::OwnershipRecord;

    fn registry() -> (TeamAssignments, Roster) {
        let mut roster = Roster::default();
        let mut assignments = TeamAssignments::default();
        assignments
            .bind_controller(ControllerId(1024), None)
            .unwrap();
        assignments
            .bind_controller(ControllerId(1025), Some(PlatoonId(1)))
            .unwrap();
        for unit in [1, 2, 3] {
            roster
                .insert(UnitId(unit), ControllerId(1024), UnitRole::Combat)
                .unwrap();
            assignments.register(UnitId(unit), None, &roster).unwrap();
        }
        (assignments, roster)
    }
    fn request(unit: u64, roster: &Roster) -> BatchTransferRequest {
        BatchTransferRequest {
            unit: UnitId(unit),
            expected: roster.token(UnitId(unit)).unwrap(),
            destination: PlatoonId(1),
            destination_owner: ControllerId(1025),
        }
    }
    type AssignmentSnapshot = (Vec<OwnershipRecord>, Vec<(UnitId, Option<Option<PlatoonId>>)>, usize);

    fn snapshot(
        a: &TeamAssignments,
        r: &Roster,
    ) -> AssignmentSnapshot {
        (
            r.records(),
            (1..=3)
                .map(|u| (UnitId(u), a.assignment(UnitId(u))))
                .collect(),
            a.history().len(),
        )
    }

    #[test]
    fn a_batch_with_one_bad_member_changes_nothing_and_a_good_batch_commits_together() {
        let (mut assignments, mut roster) = registry();
        let before = snapshot(&assignments, &roster);
        let mut stale = request(2, &roster);
        stale.expected.epoch += 1;
        for bad in [
            vec![request(1, &roster), stale],
            vec![request(1, &roster), request(1, &roster)],
            vec![
                request(1, &roster),
                BatchTransferRequest {
                    destination_owner: ControllerId(7),
                    ..request(2, &roster)
                },
            ],
            vec![
                request(1, &roster),
                BatchTransferRequest {
                    destination: PlatoonId(9),
                    ..request(2, &roster)
                },
            ],
        ] {
            assert!(
                assignments
                    .prepare_batch(&roster, &bad, &[], Tick(5))
                    .is_err()
            );
            assert_eq!(
                snapshot(&assignments, &roster),
                before,
                "preparation never mutates"
            );
        }
        assert!(
            assignments
                .prepare_batch(&roster, &[], &[], Tick(5))
                .is_err()
        );
        let good = [request(1, &roster), request(2, &roster)];
        let prepared = assignments
            .prepare_batch(&roster, &good, &[], Tick(5))
            .unwrap();
        assert_eq!(
            snapshot(&assignments, &roster),
            before,
            "a prepared batch is still unapplied"
        );
        let expected_token = prepared.token(UnitId(1)).unwrap();
        assignments.commit_batch(prepared, &mut roster);
        assert_eq!(roster.token(UnitId(1)), Some(expected_token));
        assert_eq!(expected_token.epoch, 2);
        assert_eq!(assignments.assignment(UnitId(2)), Some(Some(PlatoonId(1))));
        assert_eq!(assignments.assignment(UnitId(3)), Some(None));
        assert_eq!(assignments.history().len(), 2);
    }

    #[test]
    fn new_squad_owners_are_bound_only_by_the_commit_and_epoch_overflow_is_refused_up_front() {
        let (mut assignments, roster) = registry();
        let created = [(ControllerId(2000), PlatoonId(1))];
        let request = BatchTransferRequest {
            destination_owner: ControllerId(2000),
            ..request(1, &roster)
        };
        assert!(
            assignments
                .prepare_batch(&roster, &[request], &[], Tick(1))
                .is_err(),
            "unbound owner"
        );
        assert!(
            assignments
                .prepare_batch(
                    &roster,
                    &[request],
                    &[(ControllerId(1025), PlatoonId(1))],
                    Tick(1)
                )
                .is_err(),
            "an already-bound controller cannot be re-created"
        );
        let prepared = assignments
            .prepare_batch(&roster, &[request], &created, Tick(1))
            .unwrap();
        assert!(
            assignments
                .bind_controller(ControllerId(2000), Some(PlatoonId(1)))
                .is_ok(),
            "still unbound before commit"
        );
        // That bind consumed the id; a stale preparation must now be refused rather than double-bind.
        assert!(
            assignments
                .prepare_batch(&roster, &[request], &created, Tick(1))
                .is_err()
        );
        drop(prepared);
    }

    #[test]
    fn an_exhausted_epoch_refuses_the_whole_batch_before_any_change() {
        let (assignments, mut roster) = registry();
        let exhausted = OwnershipToken {
            owner: ControllerId(1024),
            epoch: u64::MAX,
        };
        roster.commit_prepared_transfer(UnitId(2), exhausted);
        let before = snapshot(&assignments, &roster);
        let batch = [request(1, &roster), request(2, &roster)];
        assert_eq!(
            assignments
                .prepare_batch(&roster, &batch, &[], Tick(1))
                .unwrap_err(),
            CoreError::InvalidInput
        );
        assert_eq!(snapshot(&assignments, &roster), before);
    }
}

#[cfg(test)]
mod opening_refusal {
    use super::super::*;
    #[test]
    fn the_new_allocation_mode_is_refused_for_opening_teams_and_never_a_default() {
        assert_eq!(AllocationPolicy::default(), AllocationPolicy::Fixed);
        let config = TeamConfig {
            schema_version: 1,
            platoons: vec![],
            reserve: vec![],
            reserve_region: crate::Region {
                center: crate::Point2::new(0., 0.),
                radius: 10.,
            },
            allocation: AllocationPolicy::ReserveByDeliveryV1,
            operations_interval: 15,
            budget: crate::ResourceAmount::default(),
        };
        assert_eq!(
            config.validate_opening().unwrap_err(),
            crate::CoreError::UnsupportedConstraint
        );
        assert!(TeamRuntime::new_opening(config).is_err());
    }
}

#[path = "assignment_transaction.rs"]
mod transaction;
pub use transaction::{MAX_REASSIGNMENT_UNITS, PreparedReassignment, ReassignmentRequest};
