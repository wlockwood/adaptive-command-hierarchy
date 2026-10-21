use crate::*;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Channel {
    Primary,
    FireTarget,
}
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
    last: BTreeMap<(UnitId, Channel), CommandProposal>,
    invalidated_fire: BTreeSet<ProposalId>,
    pub suppressed: usize,
    pub rejected: usize,
    mission: Option<MissionKey>,
    region: Option<Region>,
}
impl Scheduler {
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
    pub fn submit(&mut self, p: CommandProposal) {
        self.pending.push(p);
    }
    pub fn drain(&mut self, now: Tick, r: &Roster) -> Vec<CommandProposal> {
        let mut output = vec![];
        self.pending.sort_by_key(|p| p.id);
        let mut pending = std::mem::take(&mut self.pending);
        for p in pending.drain(..) {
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
            let duplicate = if key.1 == Channel::FireTarget {
                // A newer Set/Clear supersedes an older equivalent delivery.
                // Only the latest noninvalidated fire state can suppress a request.
                self.last
                    .get(&key)
                    .into_iter()
                    .chain(self.inflight.iter().filter_map(|(id, old)| {
                        (!self.invalidated_fire.contains(id) && cache_key(old) == key)
                            .then_some(old)
                    }))
                    .max_by_key(|old| old.id)
                    .is_some_and(|old| equivalent(old, &p))
            } else {
                // Preserve the qualified Primary-channel suppression semantics.
                self.last.get(&key).is_some_and(|old| equivalent(old, &p))
                    || self.inflight.values().any(|old| equivalent(old, &p))
            };
            if duplicate {
                self.suppressed += 1;
                continue;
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
                self.invalidate_fire_where(|old| old.command.unit() == unit);
            }
            self.inflight.insert(p.id, p.clone());
            output.push(p);
        }
        self.pending = pending;
        output
    }
    pub fn acknowledge(&mut self, result: CommandResult) -> Result<(), CoreError> {
        let p = self
            .inflight
            .remove(&result.proposal)
            .ok_or(CoreError::Missing)?;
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
