//! Receipt bookkeeping for fire commands that actually left Scheduler.
use super::*;

#[derive(Default)]
pub(super) struct SharedFireLifecycle {
    // Sets might already have been applied before their receipts arrive.
    possible: BTreeMap<UnitId, BTreeMap<ProposalId, UnitId>>,
    pending: BTreeMap<ProposalId, CommandProposal>,
    accepted: BTreeMap<UnitId, ProposalId>,
}
impl SharedFireLifecycle {
    pub(super) fn issued(&mut self, proposals: &[CommandProposal]) {
        for p in proposals {
            if let CoreCommand::SetFireTarget { unit, target } = p.command {
                if let Some(target) = target {
                    self.possible.entry(unit).or_default().insert(p.id, target);
                }
                self.pending.insert(p.id, p.clone());
            }
        }
    }
    pub(super) fn acknowledge(&mut self, result: &CommandResult) {
        let Some(p) = self.pending.remove(&result.proposal) else {
            return;
        };
        let CoreCommand::SetFireTarget { unit, target } = p.command else {
            return;
        };
        if !result.accepted {
            if target.is_some()
                && let Some(sets) = self.possible.get_mut(&unit)
            {
                sets.remove(&p.id);
            }
        } else if self.accepted.get(&unit).is_none_or(|last| p.id > *last) {
            self.accepted.insert(unit, p.id);
            if let Some(sets) = self.possible.get_mut(&unit) {
                // Never reinsert an old Set pruned for contact/authority loss.
                sets.retain(|id, _| *id > p.id || (*id == p.id && target.is_some()));
            }
        }
        self.possible.retain(|_, sets| !sets.is_empty());
    }
    pub(super) fn prune(&mut self, snapshot: &ActorSnapshot, owned: &BTreeSet<UnitId>) {
        self.possible.retain(|unit, sets| {
            if !owned.contains(unit)
                || !snapshot
                    .own(*unit)
                    .is_some_and(|u| u.active && u.health > 0.)
            {
                return false;
            }
            sets.retain(|_, target| snapshot.current_contacts().any(|c| c.id == *target));
            !sets.is_empty()
        });
    }
    pub(super) fn managed(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.possible.keys().copied()
    }
    pub(super) fn may_target_other_than(&self, unit: UnitId, allowed: UnitId) -> bool {
        self.possible.get(&unit).is_some_and(|sets| sets.values().any(|target| *target != allowed))
    }
    pub(super) fn clear_pending(
        &self,
        unit: UnitId,
        token: OwnershipToken,
        mission: Option<MissionKey>,
        now: Tick,
    ) -> bool {
        self.pending.values().any(|p| {
            matches!(p.command,CoreCommand::SetFireTarget{unit:u,target:None} if u==unit)
                && p.owner == token.owner
                && p.epoch == token.epoch
                && p.mission == mission
                && p.valid_until > now
                && self
                    .possible
                    .get(&unit)
                    .is_none_or(|sets| sets.keys().all(|id| *id < p.id))
        })
    }
}
