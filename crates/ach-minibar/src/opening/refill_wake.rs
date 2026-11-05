//! One-shot work-selection wakeups from owned, validated host facts.
//! This changes decision timing only; selectors still authorize all work.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReadyJob {
    builder: UnitId,
    project: Option<ach_core::opening::ConstructionId>,
    frame: Option<UnitId>,
    state: S,
}

#[derive(Default)]
pub(super) struct RefillWake {
    jobs: BTreeMap<JobId, ReadyJob>,
    builders: BTreeSet<UnitId>,
    last_tick: Option<Tick>,
}

impl RefillWake {
    pub(super) fn observe(
        &mut self,
        snapshot: &ActorSnapshot,
        bridge: &OpeningBridge,
        retreating: &BTreeSet<UnitId>,
        clearing_exits: &BTreeSet<UnitId>,
    ) -> bool {
        if self.last_tick.is_some_and(|tick| snapshot.tick <= tick) {
            return false;
        }
        self.last_tick = Some(snapshot.tick);
        let awaiting_activation = bridge
            .jobs()
            .filter(|j| j.state() == S::Completed && !j.activated())
            .map(|j| j.builder())
            .collect::<BTreeSet<_>>();
        let builders = snapshot
            .units
            .iter()
            .filter(|u| {
                u.active
                    && u.health > 0.
                    && u.role == UnitRole::Builder
                    && !bridge.builder_busy(u.id)
                    && !awaiting_activation.contains(&u.id)
                    && !retreating.contains(&u.id)
                    && !clearing_exits.contains(&u.id)
            })
            .map(|u| u.id)
            .collect::<BTreeSet<_>>();
        let mut changed = builders.difference(&self.builders).next().is_some();
        self.builders = builders;
        for job in bridge.jobs().filter(|job| {
            (job.state() == S::Completed && job.activated())
                || matches!(job.state(), S::Canceled | S::Lost | S::Rejected)
        }) {
            let ready = ReadyJob {
                builder: job.builder(),
                project: job.project(),
                frame: job.frame(),
                state: job.state(),
            };
            if self.jobs.get(&job.job()) != Some(&ready) {
                self.jobs.insert(job.job(), ready);
                changed = true;
            }
        }
        changed
    }
}
