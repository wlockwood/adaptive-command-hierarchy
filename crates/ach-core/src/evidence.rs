use crate::{ActorSnapshot, Point2, UnitId, WitnessedDestruction};
use std::collections::VecDeque;

/// Maximum number of witnessed unit destructions retained by one controller.
pub const MAX_WITNESSED_DESTRUCTIONS: usize = 256;

/// Bounded, idempotent storage for trusted adapter destruction events.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EvidenceBook {
    destructions: VecDeque<WitnessedDestruction>,
}

impl EvidenceBook {
    /// Keep valid events observed no later than `snapshot.tick`. An event
    /// rejected here cannot become valid just because a later snapshot advances.
    pub fn ingest(&mut self, events: &[WitnessedDestruction], snapshot: &ActorSnapshot) {
        for event in events {
            if event.tick > snapshot.tick
                || !in_map(event.position, snapshot.map_size)
                || event
                    .pre_step_position
                    .is_some_and(|p| !in_map(p, snapshot.map_size))
            {
                continue;
            }

            if let Some(existing) = self
                .destructions
                .iter_mut()
                .find(|existing| existing.victim == event.victim)
            {
                if event.tick < existing.tick {
                    *existing = *event;
                }
                continue;
            }

            if self.destructions.len() == MAX_WITNESSED_DESTRUCTIONS {
                self.destructions.pop_front();
            }
            self.destructions.push_back(*event);
        }
    }

    pub fn get(&self, victim: UnitId) -> Option<&WitnessedDestruction> {
        self.destructions
            .iter()
            .find(|event| event.victim == victim)
    }

    pub fn iter(&self) -> impl Iterator<Item = &WitnessedDestruction> {
        self.destructions.iter()
    }

    pub fn len(&self) -> usize {
        self.destructions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.destructions.is_empty()
    }
}

fn in_map(position: Point2, map_size: Point2) -> bool {
    position.finite()
        && map_size.finite()
        && position.x >= 0.0
        && position.z >= 0.0
        && position.x <= map_size.x
        && position.z <= map_size.z
}
