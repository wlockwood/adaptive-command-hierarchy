//! Explicit own-unit lifecycle evidence (ACH-1222).
//!
//! A missing own unit is `Unavailable` to reserve delivery: an absent sensor row proves nothing, and a hostile
//! witnessed destruction (`WitnessedDestruction`) can never certify an OWN loss. This module adds the one thing that
//! can: an adapter-disclosed lifecycle event for a unit that was in the caller's own pre-step roster, delivered on
//! the existing feedback path under a DISTINCT typed field.
//!
//! The native API states exactly two removals: `EntityDestroyed` (no cause, no side) and `Reclaimed`. Both are kept
//! apart, and only `Destroyed` ever becomes a loss. A unit that merely disappears from the snapshot with no event,
//! a transfer, a reclaim or any cause the engine does not state stays unavailable. Nothing here reads hidden enemy
//! state, and nothing relabels old recordings: the field is omitted when empty.
use crate::{ActorSnapshot, Tick, UnitId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What the native engine reported for one removed own unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnLifecycleKind {
    /// `EntityDestroyed`. The engine states no cause, so none is recorded.
    Destroyed,
    /// Removed by a native reclaim. Not a destruction and never a loss.
    Reclaimed,
}

/// One adapter-disclosed lifecycle fact about an own unit, at the engine tick of the step that produced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnLifecycleEvent {
    /// The full generational id. A reused index with a new generation is a different unit.
    pub unit: UnitId,
    /// The side that owned the unit before the step. Must equal the observing side.
    pub side: u8,
    pub tick: Tick,
    pub kind: OwnLifecycleKind,
}

/// Events older than this (against the snapshot that delivers them) are stale and never certify anything.
pub const MAX_EVENT_AGE_TICKS: u64 = 3600;
/// Hard bound on retained certified facts. Beyond it new facts are refused and the unit stays unavailable.
pub const MAX_OWN_LIFECYCLE_FACTS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OwnLifecycleRefusal {
    WrongSide,
    /// The event is from a tick after the snapshot that carries it.
    Future,
    Stale,
    /// The snapshot lists this exact id alive: the event contradicts the legal observation.
    LiveUnit,
    /// The same fact was already recorded.
    Duplicate,
    /// A different tick or kind was already recorded for this id; the first fact is kept.
    Conflict,
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnLifecycleSummary {
    pub destroyed: u32,
    pub reclaimed: u32,
    pub duplicate: u32,
    pub refused: u32,
}

/// Bounded, validated own-loss facts. Replay-safe: a recorded id is never evicted or rewritten.
#[derive(Clone, Debug, Default)]
pub struct OwnLossLedger {
    destroyed: BTreeMap<UnitId, Tick>,
    reclaimed: BTreeSet<UnitId>,
    refusals: BTreeMap<OwnLifecycleRefusal, u64>,
}

impl OwnLossLedger {
    /// Validate and record the events a snapshot delivers. Returns what happened, never an error: a bad event is
    /// counted and ignored, it never changes another unit's fact.
    pub fn ingest(
        &mut self,
        snapshot: &ActorSnapshot,
        events: &[OwnLifecycleEvent],
    ) -> OwnLifecycleSummary {
        let mut summary = OwnLifecycleSummary::default();
        for event in events {
            match self.record(snapshot, event) {
                Ok(OwnLifecycleKind::Destroyed) => summary.destroyed += 1,
                Ok(OwnLifecycleKind::Reclaimed) => summary.reclaimed += 1,
                Err(OwnLifecycleRefusal::Duplicate) => summary.duplicate += 1,
                Err(refusal) => {
                    summary.refused += 1;
                    *self.refusals.entry(refusal).or_default() += 1;
                }
            }
        }
        summary
    }

    fn record(
        &mut self,
        snapshot: &ActorSnapshot,
        event: &OwnLifecycleEvent,
    ) -> Result<OwnLifecycleKind, OwnLifecycleRefusal> {
        if event.side != snapshot.side {
            return Err(OwnLifecycleRefusal::WrongSide);
        }
        if event.tick > snapshot.tick {
            return Err(OwnLifecycleRefusal::Future);
        }
        if snapshot.tick.0.saturating_sub(event.tick.0) > MAX_EVENT_AGE_TICKS {
            return Err(OwnLifecycleRefusal::Stale);
        }
        // The snapshot is the legal current observation. An id it lists alive was not lost by this event.
        if snapshot.own(event.unit).is_some_and(|u| u.health > 0.0) {
            return Err(OwnLifecycleRefusal::LiveUnit);
        }
        let known = self.destroyed.get(&event.unit).copied();
        let known_reclaim = self.reclaimed.contains(&event.unit);
        match event.kind {
            OwnLifecycleKind::Destroyed => {
                if known_reclaim {
                    return Err(OwnLifecycleRefusal::Conflict);
                }
                match known {
                    Some(tick) if tick == event.tick => return Err(OwnLifecycleRefusal::Duplicate),
                    Some(_) => return Err(OwnLifecycleRefusal::Conflict),
                    None => {}
                }
                if self.len() >= MAX_OWN_LIFECYCLE_FACTS {
                    return Err(OwnLifecycleRefusal::Full);
                }
                self.destroyed.insert(event.unit, event.tick);
            }
            OwnLifecycleKind::Reclaimed => {
                if known.is_some() {
                    return Err(OwnLifecycleRefusal::Conflict);
                }
                if known_reclaim {
                    return Err(OwnLifecycleRefusal::Duplicate);
                }
                if self.len() >= MAX_OWN_LIFECYCLE_FACTS {
                    return Err(OwnLifecycleRefusal::Full);
                }
                self.reclaimed.insert(event.unit);
            }
        }
        Ok(event.kind)
    }

    fn len(&self) -> usize {
        self.destroyed.len() + self.reclaimed.len()
    }

    /// True only for an explicit, validated native destruction of exactly this generational id.
    pub fn is_destroyed(&self, unit: UnitId) -> bool {
        self.destroyed.contains_key(&unit)
    }
    pub fn destroyed_at(&self, unit: UnitId) -> Option<Tick> {
        self.destroyed.get(&unit).copied()
    }
    /// Removed by a native reclaim: explicitly NOT a loss.
    pub fn is_reclaimed(&self, unit: UnitId) -> bool {
        self.reclaimed.contains(&unit)
    }
    pub fn refusals(&self) -> &BTreeMap<OwnLifecycleRefusal, u64> {
        &self.refusals
    }
}
