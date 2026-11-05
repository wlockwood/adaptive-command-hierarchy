//! ACH-1219: the armed-refuge route label honours the public map blockers. The terrain route service plans over the
//! passability mask (which omits features), so the planned line can run through one; the refuge label must then be
//! `Blocked`, and an unknown inventory must never read as `KnownClear`.
use ach_core::armed_refuge::*;
use ach_core::armed_refuge_adapter::*;
use ach_core::static_blockers::*;
use ach_core::terrain::*;
use ach_core::*;
use std::sync::Arc;

fn fixture() -> (ActorSnapshot, MissionOrder, RefugeSite) {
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

fn feature(min: (f32, f32), max: (f32, f32)) -> PublicBlocker {
    PublicBlocker {
        min: Point2::new(min.0, min.1),
        max: Point2::new(max.0, max.1),
        blocks_movement: true,
        crushable: false,
    }
}

#[test]
fn the_refuge_route_label_follows_the_public_blocker_inventory() {
    let map = Point2::new(1000., 1000.);
    let (mut snapshot, order, site) = fixture();
    // Legacy snapshot (no inventory): unchanged behaviour, and the evidence says blockers are not known.
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::KnownClear);
    assert!(!measure_site_route(&snapshot, &order, &site).public_static_blockers_known);
    // Known-empty inventory: still clear, and now the blockers are known.
    snapshot.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(map, vec![])));
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::KnownClear);
    assert!(measure_site_route(&snapshot, &order, &site).public_static_blockers_known);
    // A feature far from the planned line: still clear.
    snapshot.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(
        map,
        vec![feature((400., 800.), (440., 840.))],
    )));
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::KnownClear);
    // A feature ON the planned polyline (it runs along cell centres, z=550; the mask never saw the feature): blocked.
    snapshot.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(
        map,
        vec![feature((480., 540.), (520., 560.))],
    )));
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::Blocked);
    // An unknown inventory (overflow) is never a clear certificate.
    snapshot.known_static_blockers = Some(Arc::new(StaticBlockerInventory::unknown(
        map,
        "5000 blockers exceed the carried bound 4096",
    )));
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::Unknown);
    assert!(!measure_site_route(&snapshot, &order, &site).public_static_blockers_known);
    // A fire-only feature on the line does not block movement.
    let mut fire_only = feature((480., 540.), (520., 560.));
    fire_only.blocks_movement = false;
    snapshot.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(map, vec![fire_only])));
    assert_eq!(assess_site_route(&snapshot, &order, &site), RefugeRoute::KnownClear);
}
