use ach_core::{ActorSnapshot, Tick, UnitId, UnitRole};
use minibar::WorldCatalog;
use std::collections::{BTreeMap, VecDeque};

/// Only previously observed own units can contribute to this rolling loss total.
pub(super) struct OwnLossTracker {
    owned: BTreeMap<UnitId, f64>,
    losses: VecDeque<(Tick, f64)>,
    spend: VecDeque<(Tick, f64)>,
    spend_invalid: bool,
}

impl Default for OwnLossTracker {
    fn default() -> Self {
        Self { owned: BTreeMap::new(), losses: VecDeque::new(),
               spend: VecDeque::from([(Tick(0), 0.)]), spend_invalid: false }
    }
}

impl OwnLossTracker {
    pub(super) fn observe_own(&mut self, own: &[(UnitId, f64)]) {
        self.owned.extend(own.iter().copied().filter(|(_, cost)| cost.is_finite() && *cost >= 0.));
    }

    pub(super) fn capture(&mut self, tick: Tick, own: &[(UnitId, f64)], destroyed: &[UnitId]) {
        for id in destroyed {
            if let Some(cost) = self.owned.remove(id) {
                self.losses.push_back((tick, cost));
            }
        }
        while self.losses.front().is_some_and(|(when, _)| tick.0.saturating_sub(when.0) > 1800) {
            self.losses.pop_front();
        }
        self.owned = own.iter().copied().filter(|(_, cost)| cost.is_finite() && *cost >= 0.).collect();
    }

    pub(super) fn recent_metal(&self, tick: Tick) -> f64 {
        self.losses.iter().filter(|(when, _)| tick.0.saturating_sub(when.0) <= 1800)
            .map(|(_, cost)| cost).sum()
    }

    pub(super) fn record_metal_spend(&mut self, tick: Tick, spent: f64) {
        if !spent.is_finite() || spent < 0. || self.spend.back().is_some_and(|(previous_tick, previous)|
            tick < *previous_tick || spent < *previous) {
            self.spend_invalid = true;
            return;
        }
        if self.spend.is_empty() && tick.0 > 0 {
            self.spend.push_back((Tick(0), 0.));
        }
        if self.spend.back().is_some_and(|(previous_tick, _)| *previous_tick == tick) {
            self.spend.pop_back();
        }
        self.spend.push_back((tick, spent));
        while self.spend.len() > 2 && tick.0.saturating_sub(self.spend[1].0.0) >= 150 {
            self.spend.pop_front();
        }
    }

    pub(super) fn metal_spend_rate(&self, tick: Tick) -> Option<f64> {
        if self.spend_invalid { return None; }
        let (last_tick, last_spent) = *self.spend.back()?;
        let (first_tick, first_spent) = *self.spend.front()?;
        if last_tick != tick { return None; }
        let elapsed = last_tick.0.saturating_sub(first_tick.0);
        Some(if elapsed == 0 { 0. } else { (last_spent - first_spent) * 30. / elapsed as f64 })
    }
}

/// Count only the actor's units and currently disclosed, identified contacts.
pub(super) fn actor_counts(snapshot: &ActorSnapshot, catalog: &WorldCatalog) -> (u32, f64, u32, u32) {
    let economy = |name: &str| catalog.get_by_name(name).is_some_and(|(_, definition)| {
        let facts = &definition.strategic;
        facts.is_building && (facts.extracts_metal > 0. || facts.metal_make > 0.
            || facts.energy_make > 0. || facts.energy_upkeep < 0.)
    });
    let friendly_economy = snapshot.units.iter().filter(|unit|
        unit.active && unit.health > 0. && economy(&unit.definition)).count() as u32;
    let friendly_combat = snapshot.units.iter().filter(|unit|
        unit.active && unit.health > 0. && unit.role == UnitRole::Combat)
        .filter_map(|unit| snapshot.profiles.get(&unit.definition)).map(|profile| profile.cost.metal).sum();
    let hostile_combat = snapshot.current_contacts().filter(|contact|
        contact.identity.as_ref().and_then(|name| snapshot.profiles.get(name))
            .is_some_and(|profile| profile.role == UnitRole::Combat || profile.damage > 0. || profile.combat.nominal_dps > 0.)).count() as u32;
    let hostile_economy = snapshot.current_contacts().filter(|contact|
        contact.identity.as_ref().is_some_and(|name| snapshot.profiles.contains_key(name) && economy(name))).count() as u32;
    (friendly_economy, friendly_combat, hostile_combat, hostile_economy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_previously_owned_destroyed_units_enter_the_recent_loss_window() {
        let mut tracker = OwnLossTracker::default();
        tracker.observe_own(&[(UnitId(1), 50.0)]);
        tracker.capture(Tick(2), &[], &[UnitId(999), UnitId(1)]);
        assert_eq!(tracker.recent_metal(Tick(2)), 50.0);
        tracker.capture(Tick(3), &[], &[UnitId(1)]);
        assert_eq!(tracker.recent_metal(Tick(3)), 50.0);
        assert_eq!(tracker.recent_metal(Tick(1803)), 0.0);
    }

    #[test]
    fn metal_spend_rate_uses_observed_own_cumulative_spend() {
        let mut tracker = OwnLossTracker::default();
        tracker.record_metal_spend(Tick(0), 0.);
        tracker.record_metal_spend(Tick(150), 50.);
        assert!((tracker.metal_spend_rate(Tick(150)).unwrap() - 10.).abs() < 1e-9);
    }
}
