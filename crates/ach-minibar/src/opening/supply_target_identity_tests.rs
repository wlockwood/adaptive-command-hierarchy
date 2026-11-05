//! Scheduling identity tests. No World, tactical execution or native ACK claims.
use super::*;
use crate::opening::operations::commitment_policy_tests::{fixture, sources};
use crate::opening::{CommitmentAsset, CommitmentExposureKind, ConstructionRiskObserver};

#[test]
fn source_known_static_ghost_keeps_ground_supply_gap_of_existing_raid() {
    let (mut ops, mut team, mut s) = fixture();
    let raid = team
        .missions()
        .into_iter()
        .find(|(_, o, _, _)| o.kind == MissionKind::Raid)
        .unwrap();
    let target = raid.1.target.unwrap();
    let orders = team
        .missions()
        .into_iter()
        .map(|(id, o, _, _)| (id, o))
        .collect::<BTreeMap<_, _>>();
    let tokens = team.roster().records();
    let before = ops
        .supply_demand_views(&team, &s)
        .unwrap()
        .into_iter()
        .find(|v| v.platoon == raid.0)
        .unwrap();
    assert!(before.ready_shortfall.is_some());
    s.tick = Tick(1);
    let contact = s.contacts.iter_mut().find(|c| c.id == target).unwrap();
    contact.visibility = Visibility::Ghost;
    contact.age_seconds = 1. / 30.;
    contact.health_fraction = None;
    team.step(&s, &Default::default()).unwrap();
    ops.update(&mut team, &s).unwrap();
    let after = ops
        .supply_demand_views(&team, &s)
        .unwrap()
        .into_iter()
        .find(|v| v.platoon == raid.0)
        .unwrap();
    assert_eq!(
        after.ready_shortfall, before.ready_shortfall,
        "remembered stationary source identity is known for scheduling even while presence and recon readiness are unknown"
    );
    assert_eq!(
        team.missions()
            .into_iter()
            .map(|(id, o, _, _)| (id, o))
            .collect::<BTreeMap<_, _>>(),
        orders
    );
    assert_eq!(team.roster().records(), tokens);
    let report = ops.commitment_report().unwrap();
    assert!(
        report
            .current
            .iter()
            .all(|r| r.reason == "no_competing_legal_raid"),
        "selective allocation must retain its fresh LOS Raid admission"
    );
}

#[test]
fn unknown_asset_source_without_enemy_contacts_is_uncertain() {
    let (map, catalog) = sources();
    let (_, _, mut s) = fixture();
    s.contacts.clear();
    s.units
        .iter_mut()
        .find(|u| u.id == UnitId(2))
        .unwrap()
        .definition = "missing_asset_source".into();
    let observer = ConstructionRiskObserver::new(map, catalog);
    let result = observer
        .commitment_exposure(
            &s,
            &[CommitmentAsset {
                unit: UnitId(2),
                approach_radius: 100.,
            }],
        )
        .unwrap();
    assert_eq!(
        result[&UnitId(2)].kind,
        CommitmentExposureKind::Uncertain,
        "absence of enemy contacts cannot validate an unknown own source"
    );
}

#[test]
fn published_actor_replay_static_identity_survives_los_to_ghost_without_current_presence_claim() {
    let receipt: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/golden/ground-supply-remembered-static.json"
    ))
    .unwrap();
    let (_, _, mut s) = fixture();
    for record in receipt["records"].as_array().unwrap() {
        let contact: Contact = serde_json::from_value(record["contact"].clone()).unwrap();
        assert_eq!(contact.id, UnitId(4294967300));
        assert_eq!(contact.identity.as_deref(), Some("armmex"));
        s.contacts = vec![contact.clone()];
        assert!(known_ground_supply_target(&s, contact.id));
        if contact.visibility == Visibility::Ghost {
            assert!(!contact.current());
            assert!(s.current_contacts().next().is_none());
            assert!(contact.health_fraction.is_none());
        }
    }
}

#[test]
fn known_stationary_memory_only_and_current_mobile_classification_stays_unchanged() {
    let (_, _, mut s) = fixture();
    let id = s.contacts[0].id;
    for visibility in [Visibility::Ghost, Visibility::Remembered] {
        s.contacts[0].visibility = visibility;
        s.contacts[0].age_seconds = 300.;
        for name in ["armmex", "armlab"] {
            s.contacts[0].identity = Some(name.into());
            assert!(known_ground_supply_target(&s, id));
        }
        for identity in [None, Some("missing_source"), Some("armpw"), Some("armck")] {
            s.contacts[0].identity = identity.map(str::to_string);
            assert!(!known_ground_supply_target(&s, id), "memory {identity:?}");
        }
    }
    s.contacts[0].identity = Some("armpw".into());
    s.contacts[0].visibility = Visibility::Radar;
    assert!(
        known_ground_supply_target(&s, id),
        "existing current mobile ground classification"
    );
    s.profiles.get_mut("armpw").unwrap().combat.ground_movement = false;
    assert!(
        !known_ground_supply_target(&s, id),
        "air-only source stays unsupported"
    );
    s.contacts[0].identity = Some("armmex".into());
    s.contacts[0].visibility = Visibility::Remembered;
    s.profiles.get_mut("armmex").unwrap().speed = 10.;
    assert!(
        !known_ground_supply_target(&s, id),
        "stationary role alone cannot certify remembered mobile source"
    );
}

#[test]
fn absent_stale_or_retired_raid_does_not_gain_a_scheduling_request_from_identity_alone() {
    let (ops, mut team, mut s) = fixture();
    let raid = team
        .missions()
        .into_iter()
        .find(|(_, o, _, _)| o.kind == MissionKind::Raid)
        .unwrap()
        .0;
    team.retire_opening_platoon(raid, s.tick).unwrap();
    assert!(
        !ops.supply_demand_views(&team, &s)
            .unwrap()
            .iter()
            .any(|v| v.platoon == raid)
    );
    s.tick = Tick(1);
    team.step(&s, &Default::default()).unwrap();
    assert_eq!(
        ops.supply_demand_views(&team, &s).unwrap_err(),
        CoreError::StaleRevision
    );
}
