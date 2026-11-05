use ach_core::armed_refuge::*;
use ach_core::*;
use std::collections::BTreeMap;

fn fixture() -> (
    ActorSnapshot,
    ArmedDefinitionTable,
    RefugeRequest,
    Vec<ReadinessFact>,
) {
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1024., 1024.));
    snapshot.units = vec![OwnUnit {
        id: UnitId(1),
        definition: "guard".into(),
        position: Point2::new(500., 500.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Structure,
        range: 900.,
        speed: 0.,
    }];
    let table = ArmedDefinitionTable {
        catalog_sha256: "a".repeat(64),
        definitions: BTreeMap::from([(
            "guard".into(),
            vec![DefinitionWeapon {
                index: 0,
                range: 200.,
            }],
        )]),
    };
    let request = RefugeRequest {
        mission: MissionKey {
            id: MissionId(3),
            revision: 1,
        },
        roster_revision: u64::from(u32::MAX) + 1,
        observed_at: Tick(10),
        evidence_expires: Tick(20),
        withdrawing: vec![UnitId(2)],
        sites: vec![RefugeSite {
            support: UnitId(1),
            arrival: Region {
                center: Point2::new(600., 500.),
                radius: 20.,
            },
            entry: Point2::new(620., 500.),
            stations: vec![RefugeStation {
                unit: UnitId(2),
                position: Point2::new(600., 500.),
                radius: 8.,
            }],
            route: RefugeRoute::KnownClear,
        }],
        spacing: 24.,
    };
    let ready = vec![ReadinessFact {
        unit: UnitId(1),
        definition: "guard".into(),
        weapon: 0,
        observed_at: Tick(10),
        expires: Tick(20),
        ready: true,
    }];
    (snapshot, table, request, ready)
}

#[test]
fn current_armed_static_support_recommends_covered_site_preserving_u64_identity() {
    let (snapshot, table, request, ready) = fixture();
    let assessment = assess_refuges(&snapshot, &table, &request, &ready).unwrap();
    assert_eq!(assessment.recommended, Some(0));
    assert_eq!(assessment.roster_revision, request.roster_revision);
    assert_eq!(assessment.candidates[0].margin, Some(80.));
    assert!(assessment.exposure_unknown);
}

#[test]
fn range_role_and_positive_health_never_substitute_for_weapon_facts_or_readiness() {
    let (snapshot, mut table, request, ready) = fixture();
    table.definitions.clear();
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready)
            .unwrap()
            .no_useful_support,
        Some(NoUsefulSupport::FactsMissing)
    );
    let (snapshot, table, request, _) = fixture();
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &[])
            .unwrap()
            .recommended,
        None
    );
    let mut stale = fixture().3;
    stale[0].expires = snapshot.tick;
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &stale)
            .unwrap()
            .no_useful_support,
        Some(NoUsefulSupport::ReadinessUnknown)
    );
}

#[test]
fn mobile_self_and_dead_support_are_not_available() {
    for variation in 0..3 {
        let (mut snapshot, table, mut request, ready) = fixture();
        match variation {
            0 => snapshot.units[0].role = UnitRole::Combat,
            1 => request.withdrawing.push(UnitId(1)),
            _ => snapshot.units[0].health = 0.,
        }
        assert_eq!(
            assess_refuges(&snapshot, &table, &request, &ready)
                .unwrap()
                .recommended,
            None
        );
    }
}

#[test]
fn blocked_unknown_routes_and_overlapping_station_bodies_are_not_recommended() {
    let (snapshot, table, mut request, ready) = fixture();
    for route in [RefugeRoute::Blocked, RefugeRoute::Unknown] {
        request.sites[0].route = route;
        assert_eq!(
            assess_refuges(&snapshot, &table, &request, &ready)
                .unwrap()
                .recommended,
            None
        );
    }
    request.sites[0].route = RefugeRoute::KnownClear;
    request.withdrawing.push(UnitId(4));
    let mut station = request.sites[0].stations[0];
    station.unit = UnitId(4);
    request.sites[0].stations.push(station);
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready)
            .unwrap()
            .no_useful_support,
        Some(NoUsefulSupport::CapacityInsufficient)
    );
}

#[test]
fn exact_range_boundary_is_covered_but_protruding_body_is_not() {
    let (snapshot, table, mut request, ready) = fixture();
    request.sites[0].arrival.center.x = 680.;
    request.sites[0].entry.x = 700.;
    request.sites[0].stations[0].position.x = 680.;
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready)
            .unwrap()
            .recommended,
        Some(0)
    );
    request.sites[0].arrival.center.x += 0.1;
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready)
            .unwrap()
            .recommended,
        None
    );
}

#[test]
fn malformed_or_stale_request_is_refused() {
    let (snapshot, table, mut request, ready) = fixture();
    request.evidence_expires = snapshot.tick;
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready),
        Err(RefugeError::InvalidFacts)
    );
    request.evidence_expires = Tick(20);
    request.withdrawing.push(UnitId(2));
    assert_eq!(
        assess_refuges(&snapshot, &table, &request, &ready),
        Err(RefugeError::InvalidFacts)
    );
}

#[test]
fn exported_table_loader_checks_catalog_pin_and_never_uses_unknown_weapon_ranges() {
    let json = serde_json::json!({"format":"ach-armed-definition-table", "schema_version":1,
        "source":{"catalog":{"sha256":"a".repeat(64)}}, "definitions": {
            "guard":{"weapons":[{"index":0,"status":"eligible","range":200.}, {"index":1,"status":"unknown","range":900.}]},
            "radar":{"weapons":[]}
        }}).to_string();
    let table = ArmedDefinitionTable::from_export_json(&json, &"a".repeat(64)).unwrap();
    assert_eq!(
        table.definitions["guard"],
        vec![DefinitionWeapon {
            index: 0,
            range: 200.
        }]
    );
    assert_eq!(table.definitions["radar"], vec![]);
    assert!(ArmedDefinitionTable::from_export_json(&json, &"b".repeat(64)).is_err());
}

#[test]
fn unknown_exported_definition_without_weapon_rows_remains_unknown() {
    let json = serde_json::json!({"format":"ach-armed-definition-table","schema_version":1,
    "source":{"catalog":{"sha256":"a".repeat(64)}},"definitions":{
        "missing":{"status":"unknown","unsupported_or_unknown_weapon_facts":true,"weapons":[]},
        "radar":{"status":"rejected","unsupported_or_unknown_weapon_facts":false,"weapons":[]}
    }})
    .to_string();
    let table = ArmedDefinitionTable::from_export_json(&json, &"a".repeat(64)).unwrap();
    assert!(!table.definitions.contains_key("missing"));
    assert!(table.definitions["radar"].is_empty());
}
