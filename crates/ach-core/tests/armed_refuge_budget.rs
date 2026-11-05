//! ACH-1218: a malformed refuge request is refused BEFORE any route work, and one assessment's route searches are
//! bounded in aggregate. 64 sites x 128 stations must never silently schedule 8192 searches.
use ach_core::armed_refuge::*;
use ach_core::armed_refuge_adapter::*;
use ach_core::terrain::*;
use ach_core::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn units(count: u64) -> Vec<UnitId> {
    (1..=count).map(UnitId).collect()
}

/// `count` walkers on a passable 10x10 map, a structure support (id 900), and a withdraw order.
fn fixture(count: u64) -> (ActorSnapshot, MissionOrder, ArmedDefinitionTable) {
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
    snapshot.profiles.insert(
        "walker".into(),
        UnitProfile {
            name: "walker".into(),
            health: 100.,
            cost: ResourceAmount::new(10., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 2.,
            range: 100.,
            damage: 10.,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 4.,
                ..Default::default()
            },
        },
    );
    snapshot.profiles.insert(
        "turret".into(),
        UnitProfile {
            name: "turret".into(),
            health: 100.,
            cost: ResourceAmount::new(10., 100.),
            build_time: 1.,
            build_power: 0.,
            speed: 0.,
            range: 300.,
            damage: 10.,
            role: UnitRole::Structure,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.,
                static_footprint: ach_core::static_footprint::StaticFootprint::from_catalog_cells(
                    2, 2,
                ),
                ..Default::default()
            },
        },
    );
    for id in 1..=count {
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: "walker".into(),
            position: Point2::new(100. + (id % 20) as f32 * 30., 300. + (id / 20) as f32 * 30.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 100.,
            speed: 2.,
        });
        snapshot
            .own_movement_classes
            .insert(UnitId(id), "ground".into());
    }
    snapshot.units.push(OwnUnit {
        id: UnitId(900),
        definition: "turret".into(),
        position: Point2::new(700., 500.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Structure,
        range: 300.,
        speed: 0.,
    });
    snapshot.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: snapshot.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1000.,
            step_z: 1000.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "ground".into(),
            cols: 10,
            rows: 10,
            cell_size_x: 100.,
            cell_size_z: 100.,
            passable: vec![true; 100],
        }],
        metal_nodes: vec![],
    }));
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(100),
        Region {
            center: Point2::new(500., 500.),
            radius: 500.,
        },
    );
    let table = ArmedDefinitionTable {
        catalog_sha256: "0".repeat(64),
        definitions: BTreeMap::from([(
            "turret".to_string(),
            vec![DefinitionWeapon {
                index: 0,
                range: 300.,
            }],
        )]),
    };
    (snapshot, order, table)
}

/// A site whose stations are the first `stations` walkers, placed inside a small arrival region.
fn site(index: usize, stations: usize) -> RefugeSite {
    let center = Point2::new(800. + (index % 8) as f32 * 10., 500.);
    RefugeSite {
        support: UnitId(900),
        arrival: Region {
            center,
            radius: 100.,
        },
        entry: center,
        stations: (1..=stations as u64)
            .map(|id| RefugeStation {
                unit: UnitId(id),
                position: Point2::new(
                    center.x - 55. + (id % 12) as f32 * 10.,
                    center.z - 50. + (id / 12) as f32 * 10.,
                ),
                radius: 5.,
            })
            .collect(),
        route: RefugeRoute::KnownClear,
    }
}

fn request(withdrawing: u64, sites: Vec<RefugeSite>) -> RefugeRequest {
    RefugeRequest {
        mission: MissionKey {
            id: MissionId(1),
            revision: 1,
        },
        roster_revision: 0,
        observed_at: Tick(10),
        evidence_expires: Tick(20),
        withdrawing: units(withdrawing),
        sites,
        spacing: 0.,
    }
}

#[test]
fn a_full_64_by_128_request_is_capped_at_the_aggregate_budget_and_deferred_sites_stay_unknown() {
    let (snapshot, order, table) = fixture(128);
    let request = request(128, (0..64).map(|i| site(i, 128)).collect());
    let mut budget = MAX_ROUTE_QUERIES_PER_ASSESSMENT;
    let (assessment, report) =
        assess_actor_refuges_budgeted(&snapshot, &order, &table, &request, &[], &mut budget)
            .unwrap();
    assert_eq!(report.budget, 256);
    assert_eq!(report.queries, 256, "never 8192");
    assert_eq!(budget, 0, "the caller's budget is spent in place");
    // A site stops at its first blocked station, so how many sites fit depends on the geometry; what must hold is
    // that the budget ran out, at least one site was deferred unsearched, and never all 64 were searched in full.
    assert!((1..=62).contains(&report.deferred_sites), "{report:?}");
    assert_eq!(assessment.candidates.len(), 64);
    let missing = assessment
        .candidates
        .iter()
        .filter(|c| c.failure == Some(NoUsefulSupport::ReadinessUnknown))
        .count();
    // Readiness is absent here, so every candidate reports it; the point is that deferral did not turn into a
    // recommendation or a route certificate.
    assert_eq!(missing, 64);
    assert!(assessment.recommended.is_none());
}

#[test]
fn deferred_routes_are_unknown_not_blocked_and_never_clear() {
    let (snapshot, order, _) = fixture(8);
    let site = site(0, 8);
    let mut nothing = 0usize;
    let deferred = measure_site_route_budgeted(&snapshot, &order, &site, &mut nothing);
    assert_eq!(deferred.route, RefugeRoute::Unknown);
    assert!(deferred.route_budget_deferred);
    assert!(deferred.units.is_empty(), "no search was run");
    // A budget of exactly the station count completes the site and spends exactly that many searches.
    let mut exact = 8usize;
    let done = measure_site_route_budgeted(&snapshot, &order, &site, &mut exact);
    assert_eq!(done.route, RefugeRoute::KnownClear);
    assert!(!done.route_budget_deferred);
    assert_eq!(exact, 0);
    // One short: the last station is deferred, so the whole site is unknown, not clear.
    let mut short = 7usize;
    let partial = measure_site_route_budgeted(&snapshot, &order, &site, &mut short);
    assert_eq!(partial.route, RefugeRoute::Unknown);
    assert!(partial.route_budget_deferred);
    assert_eq!(short, 0);
    // The legacy entry point is unbudgeted and unchanged.
    assert_eq!(
        measure_site_route(&snapshot, &order, &site).route,
        RefugeRoute::KnownClear
    );
}

#[test]
fn malformed_requests_are_refused_before_the_first_search_and_leave_the_budget_untouched() {
    let (snapshot, order, table) = fixture(8);
    let good = request(8, vec![site(0, 8), site(1, 8)]);
    let mut stale = good.clone();
    stale.observed_at = Tick(9);
    let mut expired = good.clone();
    expired.evidence_expires = Tick(10);
    let mut duplicate = good.clone();
    duplicate.withdrawing = vec![UnitId(1), UnitId(1)];
    let mut zero = good.clone();
    zero.withdrawing = vec![UnitId(0)];
    let mut empty = good.clone();
    empty.withdrawing.clear();
    let mut too_many_sites = good.clone();
    too_many_sites.sites = (0..65).map(|i| site(i, 1)).collect();
    let mut bad_spacing = good.clone();
    bad_spacing.spacing = f32::NAN;
    let mut bad_arrival = good.clone();
    bad_arrival.sites[1].arrival.radius = f32::NAN;
    let mut bad_station = good.clone();
    bad_station.sites[1].stations[0].radius = 0.;
    let mut too_many_stations = good.clone();
    too_many_stations.sites[1].stations =
        site(1, 8).stations.into_iter().cycle().take(129).collect();
    for (name, bad) in [
        ("stale observation", stale),
        ("expired evidence", expired),
        ("duplicate withdrawing unit", duplicate),
        ("zero unit id", zero),
        ("empty roster", empty),
        ("65 sites", too_many_sites),
        ("non-finite spacing", bad_spacing),
        ("non-finite arrival", bad_arrival),
        ("zero station radius", bad_station),
        ("129 stations", too_many_stations),
    ] {
        // The FIRST site is perfectly valid and would be searched; the defect is later or global. A refusal must
        // therefore come before any search, not after the first site's work.
        let mut budget = 256usize;
        let result =
            assess_actor_refuges_budgeted(&snapshot, &order, &table, &bad, &[], &mut budget);
        assert_eq!(result.unwrap_err(), RefugeError::InvalidFacts, "{name}");
        assert_eq!(budget, 256, "{name}: a route search ran before validation");
    }
    // A request for a different mission or roster revision is refused the same way.
    let mut wrong = good.clone();
    wrong.roster_revision = 7;
    let mut budget = 256usize;
    assert!(
        assess_actor_refuges_budgeted(&snapshot, &order, &table, &wrong, &[], &mut budget).is_err()
    );
    assert_eq!(budget, 256);
    // The good request spends exactly one search per station.
    let mut budget = 256usize;
    let (_, report) =
        assess_actor_refuges_budgeted(&snapshot, &order, &table, &good, &[], &mut budget).unwrap();
    assert_eq!((report.queries, report.deferred_sites), (16, 0));
}

#[test]
fn validate_request_is_pure_and_matches_what_assess_refuges_enforces() {
    let (snapshot, _, table) = fixture(8);
    let good = request(8, vec![site(0, 8)]);
    assert_eq!(validate_request(&snapshot, &good), Ok(()));
    let mut bad = good.clone();
    bad.observed_at = Tick(9);
    assert_eq!(
        validate_request(&snapshot, &bad),
        Err(RefugeError::InvalidFacts)
    );
    assert_eq!(
        assess_refuges(&snapshot, &table, &bad, &[]),
        Err(RefugeError::InvalidFacts)
    );
    // The public selector's behaviour for a valid request is unchanged: it still assesses and recommends nothing
    // without readiness.
    let assessment = assess_refuges(&snapshot, &table, &good, &[]).unwrap();
    assert!(assessment.recommended.is_none());
}

#[test]
fn the_default_entry_point_applies_the_default_budget() {
    let (snapshot, order, table) = fixture(128);
    let request = request(128, (0..64).map(|i| site(i, 128)).collect());
    // With the support ready, a site's route label decides its verdict: KnownClear sites can be recommended,
    // deferred (UNKNOWN) sites report missing facts. So the budget is visible in the assessment itself.
    let ready = [ReadinessFact {
        unit: UnitId(900),
        definition: "turret".into(),
        weapon: 0,
        observed_at: Tick(10),
        expires: Tick(20),
        ready: true,
    }];
    let default = assess_actor_refuges(&snapshot, &order, &table, &request, &ready).unwrap();
    let mut budget = MAX_ROUTE_QUERIES_PER_ASSESSMENT;
    let (budgeted, report) =
        assess_actor_refuges_budgeted(&snapshot, &order, &table, &request, &ready, &mut budget)
            .unwrap();
    assert!(
        default == budgeted,
        "the default entry point IS the 256-search budget"
    );
    assert_eq!(report.queries, 256);
    // An unbounded run searches more sites and therefore knows more routes.
    let mut unbounded = usize::MAX;
    let (all, all_report) =
        assess_actor_refuges_budgeted(&snapshot, &order, &table, &request, &ready, &mut unbounded)
            .unwrap();
    assert!(
        all_report.queries > report.queries,
        "{all_report:?} vs {report:?}"
    );
    assert!(
        default != all,
        "the default budget visibly limits what is searched"
    );
    let missing = |a: &ArmedRefugeAssessment| {
        a.candidates
            .iter()
            .filter(|c| c.failure == Some(NoUsefulSupport::FactsMissing))
            .count()
    };
    assert!(missing(&default) > missing(&all));
}
