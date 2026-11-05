//! Bounded, team-scoped urgency leases. Input is a full current owned-fact snapshot.
use crate::{Tick, UnitId, opening::ConstructionId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildPriorityProjectStatus {
    Active,
    Complete,
    Canceled,
    Lost,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildPriorityCandidate {
    pub builder: UnitId,
    pub project: ConstructionId,
    /// Zero is ordinary work and never qualifies for promotion.
    pub urgency: u8,
    pub owned: bool,
    pub live: bool,
    pub safe: bool,
    pub current_assignment: bool,
    pub status: BuildPriorityProjectStatus,
    pub progress: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildPriorityReason {
    Promoted,
    Complete,
    Canceled,
    Lost,
    NewAssignment,
    Unsafe,
    Expired,
    Stalled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BuildPriorityChange {
    pub builder: UnitId,
    pub project: ConstructionId,
    pub high: bool,
    pub expires: Tick,
    pub reason: BuildPriorityReason,
}

#[derive(Clone, Debug)]
struct Lease {
    project: ConstructionId,
    expires: Tick,
    progress: f64,
    last_progress: Tick,
}

#[derive(Default, Debug)]
pub struct TemporaryBuildPriority {
    leases: BTreeMap<UnitId, Lease>,
    cooldown_until: Tick,
    last_tick: Option<Tick>,
}

impl TemporaryBuildPriority {
    pub const MAX_BUILDERS: usize = 2;
    pub const MAX_LEASE_TICKS: u64 = 900;
    pub const NO_PROGRESS_TICKS: u64 = 90;
    pub const COOLDOWN_TICKS: u64 = 300;

    /// Repeated/stale ticks cannot refresh leases or revoke newer evidence.
    /// Duplicate builder facts and nonfinite progress fail closed.
    pub fn reconcile(
        &mut self,
        now: Tick,
        candidates: &[BuildPriorityCandidate],
    ) -> Vec<BuildPriorityChange> {
        if self.last_tick.is_some_and(|old| now <= old) {
            return vec![];
        }
        self.last_tick = Some(now);
        let mut facts = BTreeMap::new();
        let mut duplicates = std::collections::BTreeSet::new();
        for candidate in candidates {
            if facts.insert(candidate.builder, candidate).is_some() {
                duplicates.insert(candidate.builder);
            }
        }
        facts.retain(|builder, _| !duplicates.contains(builder));
        let mut changes = vec![];
        let mut ended = false;
        self.leases.retain(|builder, lease| {
            let fact = facts.get(builder).copied();
            let reason = match fact {
                None => Some(BuildPriorityReason::Lost),
                Some(c)
                    if !c.owned
                        || !c.live
                        || !c.progress.is_finite()
                        || !(0.0..=1.0).contains(&c.progress) =>
                {
                    Some(BuildPriorityReason::Lost)
                }
                Some(c)
                    if c.status == BuildPriorityProjectStatus::Complete || c.progress >= 1.0 =>
                {
                    Some(BuildPriorityReason::Complete)
                }
                Some(c) if c.status == BuildPriorityProjectStatus::Canceled => {
                    Some(BuildPriorityReason::Canceled)
                }
                Some(c) if c.status == BuildPriorityProjectStatus::Lost => {
                    Some(BuildPriorityReason::Lost)
                }
                Some(c) if c.project != lease.project || !c.current_assignment => {
                    Some(BuildPriorityReason::NewAssignment)
                }
                Some(c) if !c.safe || c.urgency == 0 => Some(BuildPriorityReason::Unsafe),
                _ if now >= lease.expires => Some(BuildPriorityReason::Expired),
                Some(c) => {
                    if c.progress > lease.progress + 1e-12 {
                        lease.progress = c.progress;
                        lease.last_progress = now;
                    }
                    (now.0.saturating_sub(lease.last_progress.0) >= Self::NO_PROGRESS_TICKS)
                        .then_some(BuildPriorityReason::Stalled)
                }
            };
            if let Some(reason) = reason {
                changes.push(BuildPriorityChange {
                    builder: *builder,
                    project: lease.project,
                    high: false,
                    expires: now,
                    reason,
                });
                ended = true;
                false
            } else {
                true
            }
        });
        if ended {
            self.cooldown_until = Tick(now.0.saturating_add(Self::COOLDOWN_TICKS));
        }
        // Do not rotate high priority continuously through other jobs/builders.
        if now < self.cooldown_until {
            return changes;
        }
        let active_project = self.leases.values().next().map(|lease| lease.project);
        let mut eligible: Vec<_> = facts
            .values()
            .copied()
            .filter(|c| {
                c.urgency > 0
                    && c.owned
                    && c.live
                    && c.safe
                    && c.current_assignment
                    && c.status == BuildPriorityProjectStatus::Active
                    && c.progress.is_finite()
                    && (0.0..1.0).contains(&c.progress)
                    && active_project.is_none_or(|p| p == c.project)
            })
            .collect();
        eligible.sort_by_key(|c| (std::cmp::Reverse(c.urgency), c.project, c.builder));
        let project = active_project.or_else(|| eligible.first().map(|c| c.project));
        for c in eligible {
            if self.leases.len() >= Self::MAX_BUILDERS {
                break;
            }
            if Some(c.project) != project || self.leases.contains_key(&c.builder) {
                continue;
            }
            let expires = self
                .leases
                .values()
                .map(|lease| lease.expires)
                .min()
                .unwrap_or(Tick(now.0.saturating_add(Self::MAX_LEASE_TICKS)));
            if expires <= now {
                continue;
            }
            self.leases.insert(
                c.builder,
                Lease {
                    project: c.project,
                    expires,
                    progress: c.progress,
                    last_progress: now,
                },
            );
            changes.push(BuildPriorityChange {
                builder: c.builder,
                project: c.project,
                high: true,
                expires,
                reason: BuildPriorityReason::Promoted,
            });
        }
        changes
    }
}
