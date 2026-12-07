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

/// Counts are derived only from current identified contacts with disclosed profiles.
#[derive(Default)]
pub(super) struct HostileCountsV3 {
    pub turrets: u32,
    pub mobile_combat: u32,
    pub commander_seen: bool,
    pub economy: u32,
}

pub(super) fn hostile_counts_v3(snapshot: &ActorSnapshot, catalog: &WorldCatalog) -> HostileCountsV3 {
    let mut counts = HostileCountsV3::default();
    for contact in snapshot.current_contacts() {
        let Some(name) = contact.identity.as_ref() else { continue };
        let Some(profile) = snapshot.profiles.get(name) else { continue };
        let Some((_, definition)) = catalog.get_by_name(name) else { continue };
        let facts = &definition.strategic;
        if facts.armor_class.eq_ignore_ascii_case("commanders") {
            counts.commander_seen = true;
            continue;
        }
        let armed = profile.damage > 0. || profile.combat.nominal_dps > 0.;
        if facts.is_building && armed {
            counts.turrets += 1;
        }
        if facts.is_mobile && profile.role == UnitRole::Combat && armed {
            counts.mobile_combat += 1;
        }
        if facts.is_building && (facts.extracts_metal > 0. || facts.metal_make > 0.
            || facts.energy_make > 0. || facts.energy_upkeep < 0.
            || facts.wind_generator > 0. || facts.tidal_generator > 0.) {
            counts.economy += 1;
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::{Contact, Point2, Visibility};

    #[test]
    fn typed_hostiles_exclude_armed_commander_and_stale_or_anonymous_contacts() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/bar-opening/wind-inputs/catalog.json");
        let catalog = WorldCatalog::new(minibar::catalog::load_catalog(&path).unwrap()
            .units.into_values().collect()).unwrap();
        let mut snapshot = ActorSnapshot::empty(0, Tick(20), Point2::new(2048., 2048.));
        for name in ["armcom", "armllt", "armpw", "armmex", "armwin", "armck"] {
            let definition = catalog.get_by_name(name).unwrap().1;
            snapshot.profiles.insert(name.into(), crate::observation::profile(definition));
        }
        let contact = |id, identity: Option<&str>, visibility| Contact {
            id: UnitId(id), position: Point2::new(100., 100.),
            identity: identity.map(str::to_owned), health_fraction: Some(1.),
            visibility, age_seconds: 0., position_error: 0.,
        };
        snapshot.contacts.push(contact(1, Some("armcom"), Visibility::LineOfSight));
        let counts = hostile_counts_v3(&snapshot, &catalog);
        assert_eq!((counts.turrets, counts.mobile_combat, counts.commander_seen, counts.economy), (0, 0, true, 0));
        snapshot.contacts.extend([
            contact(2, Some("armllt"), Visibility::LineOfSight),
            contact(3, Some("armpw"), Visibility::Radar),
            contact(4, Some("armmex"), Visibility::LineOfSight),
            contact(5, Some("armllt"), Visibility::Remembered),
            contact(6, None, Visibility::Radar),
            contact(7, Some("armwin"), Visibility::LineOfSight),
        ]);
        snapshot.profiles.get_mut("armck").unwrap().damage = 10.;
        snapshot.contacts.push(contact(8, Some("armck"), Visibility::LineOfSight));
        let counts = hostile_counts_v3(&snapshot, &catalog);
        assert_eq!((counts.turrets, counts.mobile_combat, counts.commander_seen, counts.economy), (1, 1, true, 2));
        snapshot.profiles.remove("armpw");
        assert_eq!(hostile_counts_v3(&snapshot, &catalog).mobile_combat, 0);
    }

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
