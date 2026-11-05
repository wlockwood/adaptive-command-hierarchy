//! Prepared non-reserve assignment prerequisite. Not a rescue authorization or child transaction.
//! A capsule borrows the actual registry and roster until same-step commit/drop, preventing
//! mutation between validation and commit. No mission, worker, command, ID allocator or outcome changes.
use super::*;

pub const MAX_REASSIGNMENT_UNITS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReassignmentRequest {
    pub unit: UnitId,
    pub expected: OwnershipToken,
    /// Exact registered source, including explicit reserve (None).
    pub source: Option<PlatoonId>,
    pub destination: Option<PlatoonId>,
    pub destination_owner: ControllerId,
}

/// Preparation changes nothing. Dropping aborts; consuming commit applies exactly once.
/// This is assignment atomicity only: the caller still needs a prepared full mission/child/reset transaction.
#[must_use = "drop to abort or commit within the same host transaction"]
pub struct PreparedReassignment<'a> {
    assignments: &'a mut TeamAssignments,
    roster: &'a mut Roster,
    prepared: PreparedBatch,
}
impl PreparedReassignment<'_> {
    /// A prospective token for local child construction; it is not current ownership yet.
    pub fn planned_token(&self, unit: UnitId) -> Option<OwnershipToken> {
        self.prepared.token(unit)
    }
    pub fn planned_transfers(&self) -> impl Iterator<Item = &AssignmentTransfer> {
        self.prepared.transfers.iter().map(|(transfer, _)| transfer)
    }
    /// No fallible operation follows the first mutation. The actual checked objects remain borrowed.
    pub fn commit(self) -> Vec<AssignmentTransfer> {
        let receipts = self
            .prepared
            .transfers
            .iter()
            .map(|(transfer, _)| transfer.clone())
            .collect();
        self.assignments.commit_batch(self.prepared, self.roster);
        receipts
    }
}

impl TeamAssignments {
    /// Prepare the entire exact-source reassignment before changing ownership, bindings or history.
    /// Existing reserve admission keeps its separate restricted `prepare_batch` API unchanged.
    pub fn prepare_reassignment<'a>(
        &'a mut self,
        roster: &'a mut Roster,
        requests: &[ReassignmentRequest],
        new_bindings: &[(ControllerId, PlatoonId)],
        tick: Tick,
    ) -> Result<PreparedReassignment<'a>, CoreError> {
        if requests.is_empty()
            || requests.len() > MAX_REASSIGNMENT_UNITS
            || new_bindings.len() > MAX_REASSIGNMENT_UNITS
            || self.history.last().is_some_and(|last| tick < last.tick)
        {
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
            if request.unit.0 == 0
                || request.source.is_some_and(|p| p.0 == 0)
                || request.destination.is_some_and(|p| p.0 == 0)
                || request.destination_owner.0 == 0
            {
                return Err(CoreError::InvalidInput);
            }
            if !seen.insert(request.unit) {
                return Err(CoreError::Duplicate);
            }
            if self.assignment(request.unit) != Some(request.source) {
                return Err(CoreError::AuthorityViolation);
            }
            Self::require_combat(request.unit, roster)?;
            let current = roster.token(request.unit).ok_or(CoreError::Missing)?;
            if current != request.expected {
                return Err(CoreError::NotOwner);
            }
            self.require_binding(current.owner, request.source)?;
            let bound =
                self.controllers.get(&request.destination_owner) == Some(&request.destination);
            let proposed = request.destination.is_some_and(|destination| {
                created.get(&request.destination_owner) == Some(&destination)
            });
            if !bound && !proposed {
                return Err(CoreError::AuthorityViolation);
            }
            if request.source == request.destination && current.owner == request.destination_owner {
                return Err(CoreError::Duplicate);
            }
            let epoch = current
                .epoch
                .checked_add(1)
                .ok_or(CoreError::InvalidInput)?;
            let token = OwnershipToken {
                owner: request.destination_owner,
                epoch,
            };
            transfers.push((
                AssignmentTransfer {
                    unit: request.unit,
                    from: request.source,
                    to: request.destination,
                    old_owner: current.owner,
                    new_owner: token.owner,
                    old_epoch: current.epoch,
                    new_epoch: epoch,
                    tick,
                },
                token,
            ));
        }
        Ok(PreparedReassignment {
            assignments: self,
            roster,
            prepared: PreparedBatch {
                transfers,
                new_bindings: new_bindings.to_vec(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_exhausted_epoch_refuses_the_whole_group_before_any_mutation() {
        let mut a = TeamAssignments::default();
        let mut r = Roster::default();
        a.bind_controller(ControllerId(11), Some(PlatoonId(1)))
            .unwrap();
        a.bind_controller(ControllerId(21), Some(PlatoonId(2)))
            .unwrap();
        for id in [1, 2] {
            r.insert(UnitId(id), ControllerId(11), UnitRole::Combat)
                .unwrap();
            a.register(UnitId(id), Some(PlatoonId(1)), &r).unwrap();
        }
        r.commit_prepared_transfer(
            UnitId(2),
            OwnershipToken {
                owner: ControllerId(11),
                epoch: u64::MAX,
            },
        );
        let before = r.records();
        let requests = [1, 2].map(|id| ReassignmentRequest {
            unit: UnitId(id),
            expected: r.token(UnitId(id)).unwrap(),
            source: Some(PlatoonId(1)),
            destination: Some(PlatoonId(2)),
            destination_owner: ControllerId(21),
        });
        assert_eq!(
            a.prepare_reassignment(&mut r, &requests, &[], Tick(10))
                .err(),
            Some(CoreError::InvalidInput)
        );
        assert_eq!(r.records(), before);
        assert!(a.history().is_empty());
        assert_eq!(a.members(Some(PlatoonId(1))).len(), 2);
    }
}
