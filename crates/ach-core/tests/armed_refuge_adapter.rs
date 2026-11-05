use ach_core::armed_refuge::*;
use ach_core::armed_refuge_adapter::*;
use ach_core::*;
#[test]
fn absent_public_map_and_class_remain_unknown_instead_of_a_route_certificate() {
    let snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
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
    let site = RefugeSite {
        support: UnitId(3),
        arrival: Region {
            center: Point2::new(600., 500.),
            radius: 24.,
        },
        entry: Point2::new(580., 500.),
        stations: vec![RefugeStation {
            unit: UnitId(1),
            position: Point2::new(600., 500.),
            radius: 8.,
        }],
        route: RefugeRoute::KnownClear,
    };
    assert_eq!(
        assess_site_route(&snapshot, &order, &site),
        RefugeRoute::Unknown
    );
}
#[test]
fn routes_outside_authorized_region_are_blocked_before_map_access() {
    let snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
    let order = MissionOrder::new(
        MissionId(1),
        1,
        MissionKind::Withdraw,
        Tick(0),
        Tick(100),
        Region {
            center: Point2::new(500., 500.),
            radius: 100.,
        },
    );
    let site = RefugeSite {
        support: UnitId(3),
        arrival: Region {
            center: Point2::new(900., 500.),
            radius: 24.,
        },
        entry: Point2::new(580., 500.),
        stations: vec![RefugeStation {
            unit: UnitId(1),
            position: Point2::new(900., 500.),
            radius: 8.,
        }],
        route: RefugeRoute::KnownClear,
    };
    assert_eq!(
        assess_site_route(&snapshot, &order, &site),
        RefugeRoute::Blocked
    );
}

#[test]
fn unsupported_parent_constraints_are_never_treated_as_route_permission() {
    let snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
    let mut order = MissionOrder::new(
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
    order.constraints.push(HardConstraint::WithinAuthorization {
        authorization: AuthorizationId(5),
    });
    let site = RefugeSite {
        support: UnitId(3),
        arrival: Region {
            center: Point2::new(600., 500.),
            radius: 24.,
        },
        entry: Point2::new(580., 500.),
        stations: vec![],
        route: RefugeRoute::KnownClear,
    };
    assert_eq!(
        assess_site_route(&snapshot, &order, &site),
        RefugeRoute::Blocked
    );
}

fn routed_fixture() -> (ActorSnapshot, MissionOrder, RefugeSite) {
    use ach_core::terrain::*;
    let mut snapshot = ActorSnapshot::empty(0, Tick(10), Point2::new(1000., 1000.));
    snapshot.units.push(OwnUnit {
        id: UnitId(1),
        definition: "walker".into(),
        position: Point2::new(100., 500.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Combat,
        range: 100.,
        speed: 2.,
    });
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
                radius: 8.,
                ..Default::default()
            },
        },
    );
    snapshot
        .own_movement_classes
        .insert(UnitId(1), "ground".into());
    snapshot.known_terrain = Some(std::sync::Arc::new(TerrainKnowledge {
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
    let site = RefugeSite {
        support: UnitId(3),
        arrival: Region {
            center: Point2::new(900., 500.),
            radius: 24.,
        },
        entry: Point2::new(880., 500.),
        stations: vec![RefugeStation {
            unit: UnitId(1),
            position: Point2::new(900., 500.),
            radius: 8.,
        }],
        route: RefugeRoute::KnownClear,
    };
    (snapshot, order, site)
}

#[test]
fn modeled_route_discloses_public_blocker_and_exposure_limits() {
    let (snapshot, order, site) = routed_fixture();
    let report = measure_site_route(&snapshot, &order, &site);
    assert_eq!(report.route, RefugeRoute::KnownClear);
    assert!(!report.public_static_blockers_known);
    assert!(report.exposure_unknown);
    assert!(report.scope.contains("disclosed"));
}

#[test]
fn unknown_static_footprint_never_becomes_a_positive_refuge_route() {
    let (mut snapshot, order, site) = routed_fixture();
    let mut body = snapshot.units[0].clone();
    body.id = UnitId(2);
    body.role = UnitRole::Structure;
    body.position = Point2::new(500., 900.);
    snapshot.units.push(body);
    assert_eq!(
        assess_site_route(&snapshot, &order, &site),
        RefugeRoute::Unknown
    );
}
