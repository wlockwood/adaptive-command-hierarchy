use crate::*;
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Scheduler {
    pending: Vec<CommandProposal>,
    inflight: BTreeMap<ProposalId, CommandProposal>,
    last: BTreeMap<UnitId, CommandProposal>,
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
        self.mission = key;
    }
    pub fn submit(&mut self, p: CommandProposal) {
        self.pending.push(p);
    }
    pub fn drain(&mut self, now: Tick, r: &Roster) -> Vec<CommandProposal> {
        let mut output = vec![];
        self.pending.sort_by_key(|p| p.id);
        for p in self.pending.drain(..) {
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
            if self
                .last
                .get(&p.command.unit())
                .is_some_and(|old| equivalent(old, &p))
                || self.inflight.values().any(|old| equivalent(old, &p))
            {
                self.suppressed += 1;
                continue;
            }
            self.inflight.insert(p.id, p.clone());
            output.push(p);
        }
        output
    }
    pub fn acknowledge(&mut self, result: CommandResult) -> Result<(), CoreError> {
        let p = self
            .inflight
            .remove(&result.proposal)
            .ok_or(CoreError::Missing)?;
        if result.accepted {
            self.last.insert(p.command.unit(), p);
        } else {
            self.last.remove(&p.command.unit());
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
