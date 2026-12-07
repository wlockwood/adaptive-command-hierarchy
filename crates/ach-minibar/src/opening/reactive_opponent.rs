//! Schema 3's opponent preference observes only its own actor snapshot.
use ach_core::{ActorSnapshot, UnitRole};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    EcoGreed,
    EarlyRaider,
    TurretTurtle,
    SiegeCounter,
}

pub(super) fn choose(style: Style, seed: u64, snapshot: &ActorSnapshot) -> usize {
    if snapshot.resources.energy < 40.0 {
        return 4;
    }
    let visible = snapshot.current_contacts().collect::<Vec<_>>();
    let turret = visible.iter().any(|contact| snapshot.profile_for_contact(contact)
        .is_some_and(|profile| profile.role == UnitRole::Structure && profile.range > 0.));
    if turret {
        return 3;
    }
    if !visible.is_empty() && matches!(style, Style::EcoGreed) {
        return if seed & 1 == 0 { 1 } else { 3 };
    }
    match style {
        Style::EcoGreed => 0,
        Style::EarlyRaider => 2,
        Style::TurretTurtle => 1,
        Style::SiegeCounter => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::{ActorSnapshot, Contact, Point2, ResourceAmount, Tick, UnitId, Visibility};

    #[test]
    fn decisions_are_seeded_and_ignore_remembered_contacts() {
        let mut snapshot = ActorSnapshot::empty(1, Tick(6000), Point2::new(1000., 1000.));
        snapshot.resources = ResourceAmount::new(500., 500.);
        let baseline = choose(Style::EcoGreed, 42, &snapshot);
        assert_eq!(baseline, choose(Style::EcoGreed, 42, &snapshot));
        snapshot.contacts.push(Contact { id: UnitId(7), position: Point2::new(100., 100.),
            identity: None, health_fraction: None, visibility: Visibility::Remembered,
            age_seconds: 1., position_error: 0. });
        assert_eq!(baseline, choose(Style::EcoGreed, 42, &snapshot));
        snapshot.contacts[0].visibility = Visibility::Radar;
        assert_ne!(baseline, choose(Style::EcoGreed, 42, &snapshot));
        assert_eq!(choose(Style::EarlyRaider, 42, &snapshot), 2,
                   "the raider must still request pressure after discovering a contact");
    }

    #[test]
    fn styles_and_energy_shortage_select_distinct_preferences() {
        let mut snapshot = ActorSnapshot::empty(1, Tick(6000), Point2::new(1000., 1000.));
        snapshot.resources = ResourceAmount::new(500., 500.);
        assert_eq!(choose(Style::EcoGreed, 0, &snapshot), 0);
        assert_eq!(choose(Style::EarlyRaider, 0, &snapshot), 2);
        assert_eq!(choose(Style::TurretTurtle, 0, &snapshot), 1);
        assert_eq!(choose(Style::SiegeCounter, 0, &snapshot), 3);
        snapshot.resources.energy = 1.;
        assert_eq!(choose(Style::EarlyRaider, 0, &snapshot), 4);
    }
}
