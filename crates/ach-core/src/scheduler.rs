use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(test)]
#[path = "../tests/support/refuge_pair_scheduler_v10.rs"]
mod paired_v10_scheduler;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Channel {
    Primary,
    FireTarget,
}
/// Ticks past `valid_until` after which an unacknowledged in-flight proposal is
/// forgotten (10 minutes of simulated time at 30 ticks per second).
const INFLIGHT_GRACE_TICKS: u64 = 18_000;
fn cache_key(p: &CommandProposal) -> (UnitId, Channel) {
    (
        p.command.unit(),
        if matches!(p.command, CoreCommand::SetFireTarget { .. }) {
            Channel::FireTarget
        } else {
            Channel::Primary
        },
    )
}
#[derive(Default)]
pub struct Scheduler {
    pending: Vec<CommandProposal>,
    inflight: BTreeMap<ProposalId, CommandProposal>,
    // Invalidated proposals remain indexed until ACK/pruning: they still own
    // receipt bookkeeping even when they cannot suppress a fresh delivery.
    inflight_by_key: BTreeMap<(UnitId, Channel), BTreeSet<ProposalId>>,
    last: BTreeMap<(UnitId, Channel), CommandProposal>,
    invalidated_fire: BTreeSet<ProposalId>,
    invalidated_primary: BTreeSet<ProposalId>,
    paired_cancel_ids: BTreeSet<ProposalId>,
    solo_initial_cancel_ids: BTreeSet<ProposalId>,
    pub suppressed: usize,
    pub rejected: usize,
    mission: Option<MissionKey>,
    region: Option<Region>,
}
impl Scheduler {
    fn inflight_for_key(
        &self,
        key: (UnitId, Channel),
    ) -> impl DoubleEndedIterator<Item = &CommandProposal> {
        self.inflight_by_key
            .get(&key)
            .into_iter()
            .flat_map(|ids| ids.iter())
            .map(|id| &self.inflight[id])
    }

    fn remove_inflight_index(&mut self, id: ProposalId, key: (UnitId, Channel)) {
        if let Some(ids) = self.inflight_by_key.get_mut(&key) {
            ids.remove(&id);
            if ids.is_empty() {
                self.inflight_by_key.remove(&key);
            }
        }
    }

    fn insert_inflight(&mut self, p: CommandProposal) {
        let id = p.id;
        let key = cache_key(&p);
        if let Some(previous) = self.inflight.insert(id, p) {
            self.remove_inflight_index(id, cache_key(&previous));
        }
        self.inflight_by_key.entry(key).or_default().insert(id);
    }

    fn remove_inflight(&mut self, id: ProposalId) -> Option<CommandProposal> {
        let p = self.inflight.remove(&id)?;
        self.remove_inflight_index(id, cache_key(&p));
        Some(p)
    }

    pub fn set_region(&mut self, region: Option<Region>) {
        self.region = region;
    }
    pub fn set_mission(&mut self, key: Option<MissionKey>) {
        self.invalidate_fire_where(|p| p.mission.is_some() && p.mission != key);
        self.mission = key;
    }
    /// Re-evaluate fire delivery on every legal snapshot, including off-cadence
    /// contact loss. This invalidates cache state; it emits no native command.
    pub fn invalidate_fire_targets(&mut self, s: &ActorSnapshot, r: &Roster) {
        let mission = self.mission;
        self.invalidate_fire_where(|p| {
            s.tick >= p.valid_until || r.authorize(p).is_err()
                || (p.mission.is_some() && p.mission != mission)
                || !s.own(p.command.unit()).is_some_and(|u|u.active && u.health > 0.)
                || matches!(p.command,CoreCommand::SetFireTarget {target:Some(target),..} if !s.current_contacts().any(|c|c.id==target))
        });
    }
    fn invalidate_fire_where(&mut self, invalid: impl Fn(&CommandProposal) -> bool) {
        self.last
            .retain(|(_, channel), p| *channel != Channel::FireTarget || !invalid(p));
        self.invalidated_fire
            .extend(self.inflight.iter().filter_map(|(id, p)| {
                (cache_key(p).1 == Channel::FireTarget && invalid(p)).then_some(*id)
            }));
    }
    fn invalidate_fire_for_unit(&mut self, unit: UnitId) {
        let key = (unit, Channel::FireTarget);
        self.last.remove(&key);
        self.invalidated_fire.extend(
            self.inflight_by_key
                .get(&key)
                .into_iter()
                .flatten()
                .copied(),
        );
    }
    pub fn submit(&mut self, p: CommandProposal) {
        self.pending.push(p);
    }
    pub(crate) fn discard_pending_units(&mut self, blocked: &BTreeSet<UnitId>) {
        let before = self.pending.len();
        self.pending
            .retain(|p| !blocked.contains(&p.command.unit()));
        self.suppressed += before - self.pending.len();
    }
    /// A rescue reset is an acknowledged barrier, not another tactical order.
    /// Preserve only its correlated cancels (and explicit fire cleanup) while
    /// the affected cohort is barred from issuing new commands.
    pub(crate) fn gate_pending_units(
        &mut self,
        gated: &BTreeSet<UnitId>,
        allowed: &BTreeSet<ProposalId>,
    ) {
        let before = self.pending.len();
        self.pending.retain(|p| {
            !gated.contains(&p.command.unit())
                || allowed.contains(&p.id)
                || matches!(p.command, CoreCommand::SetFireTarget { target: None, .. })
        });
        self.suppressed += before - self.pending.len();
    }
    /// One opt-in recovery barrier reset. Keep inflight ACK bookkeeping, but
    /// old accepted/late Primary results cannot suppress a genuinely NEW hold.
    pub(crate) fn forget_primary_cache(&mut self, units: &BTreeSet<UnitId>) {
        self.last
            .retain(|(id, ch), _| *ch != Channel::Primary || !units.contains(id));
        for unit in units {
            self.invalidated_primary.extend(
                self.inflight_by_key
                    .get(&(*unit, Channel::Primary))
                    .into_iter()
                    .flatten()
                    .copied(),
            );
        }
    }
    pub(crate) fn pending_cancel_ids(
        &self,
        units: &BTreeSet<UnitId>,
    ) -> BTreeMap<ProposalId, UnitId> {
        self.pending
            .iter()
            .filter(|p| {
                units.contains(&p.command.unit())
                    && matches!(p.command, CoreCommand::CancelOrders { .. })
            })
            .map(|p| (p.id, p.command.unit()))
            .collect()
    }
    /// Fail closed without resurrecting a proposal removed by a higher gate.
    /// Identity, owner, epoch and mission remain the actual controller's.
    pub(crate) fn cancel_pending_recovery_moves(
        &mut self,
        units: &BTreeSet<UnitId>,
        current: &BTreeSet<ProposalId>,
    ) -> BTreeMap<UnitId, ProposalId> {
        let mut converted = BTreeMap::new();
        for p in &mut self.pending {
            if units.contains(&p.command.unit())
                && current.contains(&p.id)
                && matches!(
                    p.command,
                    CoreCommand::CombatIntent {
                        destination: Some(_),
                        target: None,
                        pursuit: false,
                        ..
                    }
                )
            {
                let unit = p.command.unit();
                p.command = CoreCommand::CancelOrders { unit };
                converted.insert(unit, p.id);
            }
        }
        converted
    }
    /// Current pair gate only. This tags existing proposals; it never creates
    /// or restores a command removed by another control layer.
    pub(crate) fn mark_paired_cancel_delivery(&mut self, ids: BTreeSet<ProposalId>) {
        self.paired_cancel_ids = ids;
    }
    /// A solo initial stop requires its own native answer. Only the exact
    /// pending proposal can bypass duplicate suppression for this drain.
    pub(crate) fn mark_solo_initial_cancel_delivery(&mut self, ids: BTreeSet<ProposalId>) {
        self.solo_initial_cancel_ids = ids;
    }
    /// Forget in-flight proposals whose acknowledgement never arrived. Without
    /// this a lost ack leaks the entry forever and lets it suppress a genuinely
    /// new equivalent command. The grace period is far longer than any normal
    /// native acknowledgement latency, so qualified late-feedback handling is
    /// unchanged.
    fn prune_stale_inflight(&mut self, now: Tick) {
        let cutoff = now.0.saturating_sub(INFLIGHT_GRACE_TICKS);
        if cutoff == 0 || self.inflight.is_empty() {
            return;
        }
        let stale: Vec<ProposalId> = self
            .inflight
            .iter()
            .filter(|(_, p)| p.valid_until.0 < cutoff)
            .map(|(id, _)| *id)
            .collect();
        for id in stale {
            self.remove_inflight(id);
            self.invalidated_fire.remove(&id);
            self.invalidated_primary.remove(&id);
        }
    }
    pub fn drain(&mut self, now: Tick, r: &Roster) -> Vec<CommandProposal> {
        self.prune_stale_inflight(now);
        let solo_initial_cancels = std::mem::take(&mut self.solo_initial_cancel_ids);
        let mut output = vec![];
        self.pending.sort_by_key(|p| p.id);
        let mut pending = std::mem::take(&mut self.pending);
        for p in pending.drain(..) {
            let paired_cancel = self.paired_cancel_ids.remove(&p.id);
            let invalid_destination = matches!(&p.command,CoreCommand::CombatIntent{destination:Some(d),..}if !d.finite()||(p.mission.is_some()&&self.region.is_some_and(|r|!r.contains(*d))));
            // The first bridge only qualifies bounded movement plus native
            // automatic fire. Explicit pursuit needs a future bounded lease.
            let unsupported_pursuit =
                matches!(p.command, CoreCommand::CombatIntent { pursuit: true, .. });
            if now >= p.valid_until
                || invalid_destination
                || unsupported_pursuit
                || r.authorize(&p).is_err()
                || (p.mission.is_some() && p.mission != self.mission)
            {
                self.rejected += 1;
                continue;
            }
            let key = cache_key(&p);
            let supersedes_inflight_move = paired_cancel
                && matches!(p.command, CoreCommand::CancelOrders { .. })
                && self
                    .last
                    .get(&key)
                    .into_iter()
                    .chain(self.inflight_for_key(key))
                    .filter(|old| {
                        old.owner == p.owner && old.epoch == p.epoch && old.mission == p.mission
                    })
                    .max_by_key(|old| old.id)
                    .is_some_and(|old| {
                        old.id < p.id
                            && self.inflight.contains_key(&old.id)
                            && matches!(
                                old.command,
                                CoreCommand::CombatIntent {
                                    destination: Some(_),
                                    target: None,
                                    pursuit: false,
                                    ..
                                }
                            )
                    });
            let duplicate = if key.1 == Channel::FireTarget {
                // A newer Set/Clear supersedes an older equivalent delivery.
                // Only the latest noninvalidated fire state can suppress a request.
                self.last
                    .get(&key)
                    .into_iter()
                    .chain(
                        self.inflight_for_key(key)
                            .filter(|old| !self.invalidated_fire.contains(&old.id)),
                    )
                    .max_by_key(|old| old.id)
                    .is_some_and(|old| equivalent(old, &p))
            } else {
                // Preserve the qualified Primary-channel suppression semantics.
                self.last.get(&key).is_some_and(|old| equivalent(old, &p))
                    || self.inflight_for_key(key).any(|old| {
                        !self.invalidated_primary.contains(&old.id) && equivalent(old, &p)
                    })
            };
            let solo_initial_cancel = solo_initial_cancels.contains(&p.id)
                && matches!(p.command, CoreCommand::CancelOrders { .. });
            if duplicate && !supersedes_inflight_move && !solo_initial_cancel {
                self.suppressed += 1;
                continue;
            }
            if supersedes_inflight_move {
                self.invalidated_primary.extend(
                    self.inflight_by_key
                        .get(&key)
                        .into_iter()
                        .flatten()
                        .filter_map(|id| {
                            let old = &self.inflight[id];
                            (old.owner == p.owner
                                && old.epoch == p.epoch
                                && old.mission == p.mission
                                && *id < p.id)
                                .then_some(*id)
                        }),
                );
                if self.last.get(&key).is_some_and(|old| {
                    old.owner == p.owner
                        && old.epoch == p.epoch
                        && old.mission == p.mission
                        && old.id < p.id
                }) {
                    self.last.remove(&key);
                }
            }
            if matches!(
                p.command,
                CoreCommand::CancelOrders { .. }
                    | CoreCommand::CombatIntent {
                        destination: None,
                        target: None,
                        pursuit: false,
                        ..
                    }
            ) {
                let unit = p.command.unit();
                self.invalidate_fire_for_unit(unit);
            }
            self.insert_inflight(p.clone());
            output.push(p);
        }
        self.pending = pending;
        self.paired_cancel_ids.clear();
        output
    }
    pub fn acknowledge(&mut self, result: CommandResult) -> Result<(), CoreError> {
        let p = self
            .remove_inflight(result.proposal)
            .ok_or(CoreError::Missing)?;
        if self.invalidated_primary.remove(&result.proposal) {
            return Ok(());
        }
        if self.invalidated_fire.remove(&result.proposal) {
            return Ok(());
        }
        let key = cache_key(&p);
        if key.1 == Channel::FireTarget && self.last.get(&key).is_some_and(|old| old.id > p.id) {
            return Ok(());
        }
        if result.accepted {
            self.last.insert(key, p);
        } else {
            self.last.remove(&key);
        }
        Ok(())
    }
}
fn equivalent(a: &CommandProposal, b: &CommandProposal) -> bool {
    if a.owner != b.owner || a.epoch != b.epoch || a.mission != b.mission {
        return false;
    }
    match (&a.command, &b.command) {
        (
            CoreCommand::CombatIntent {
                unit: au,
                destination: ad,
                target: at,
                pursuit: ap,
            },
            CoreCommand::CombatIntent {
                unit: bu,
                destination: bd,
                target: bt,
                pursuit: bp,
            },
        ) => {
            au == bu
                && at == bt
                && ap == bp
                && match (ad, bd) {
                    (Some(a), Some(b)) => a.distance(*b) <= 4.0,
                    (None, None) => true,
                    _ => false,
                }
        }
        _ => a.command == b.command,
    }
}

#[cfg(test)]
mod transfer_emission_gate {
    use super::*;
    #[test]
    fn lost_acknowledgements_are_pruned_and_stop_suppressing_new_commands() {
        let mut roster = Roster::default();
        roster
            .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
            .unwrap();
        let make = |id, until| CommandProposal {
            id: ProposalId(id),
            owner: ControllerId(11),
            epoch: 1,
            mission: None,
            valid_until: Tick(until),
            command: CoreCommand::CancelOrders { unit: UnitId(1) },
        };
        let mut scheduler = Scheduler::default();
        scheduler.submit(make(1, 30));
        assert_eq!(scheduler.drain(Tick(0), &roster).len(), 1);
        // The acknowledgement is lost: an equivalent command stays suppressed
        // while the original is plausibly still in flight.
        scheduler.submit(make(2, 60));
        assert!(scheduler.drain(Tick(31), &roster).is_empty());
        // Long after expiry the stale entry is forgotten and cannot suppress.
        let later = 30 + INFLIGHT_GRACE_TICKS + 10;
        scheduler.submit(make(3, later + 30));
        assert_eq!(scheduler.drain(Tick(later), &roster).len(), 1);
        assert_eq!(scheduler.inflight.len(), 1);
    }
    #[test]
    fn pending_transfer_proposals_never_enter_native_inflight_or_duplicate_cache() {
        let mut roster = Roster::default();
        roster
            .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
            .unwrap();
        let make = |id| CommandProposal {
            id: ProposalId(id),
            owner: ControllerId(11),
            epoch: 1,
            mission: None,
            valid_until: Tick(30),
            command: CoreCommand::CancelOrders { unit: UnitId(1) },
        };
        let mut scheduler = Scheduler::default();
        scheduler.submit(make(1));
        scheduler.discard_pending_units(&BTreeSet::from([UnitId(1)]));
        assert!(scheduler.drain(Tick(0), &roster).is_empty());
        assert_eq!(
            scheduler.acknowledge(CommandResult {
                proposal: ProposalId(1),
                accepted: true,
                reason: None
            }),
            Err(CoreError::Missing)
        );
        scheduler.submit(make(2));
        assert_eq!(scheduler.drain(Tick(1), &roster), vec![make(2)]);
    }
}

#[cfg(test)]
#[path = "../tests/support/scheduler_inflight_index.rs"]
mod inflight_index_tests;
