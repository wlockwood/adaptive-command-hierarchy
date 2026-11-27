use super::*;

#[test]
fn delegated_formation_preserves_bearing_and_depth_within_the_firing_ring() {
    let (order, mut snapshot, proposals) = setup(3);
    let target = Point2::new(650.0, 900.0);
    for unit in &mut snapshot.units {
        unit.position.x = 540.0;
    }
    snapshot.contacts.push(Contact {
        id: UnitId(90),
        position: target,
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let engaged = BTreeSet::from([UnitId(1), UnitId(2), UnitId(3)]);
    let evaluate = |offset: Point2, focus: Option<UnitId>| {
        let mut requests = proposals.clone();
        let CoreCommand::CombatIntent { destination, .. } = &mut requests[0].command else {
            panic!("expected a formation move");
        };
        *destination = Some(Point2::new(target.x + offset.x, target.z + offset.z));
        let mut positioner = CombatPositioner::default();
        if let Some(focus) = focus {
            positioner.set_delegated_formation(BTreeMap::from([(UnitId(1), focus)]));
        }
        positioner.process(
            &order,
            &snapshot,
            requests,
            false,
            &engaged,
            &BTreeSet::new(),
        );
        positioner.stations[&UnitId(1)].requested
    };
    let north_offset = Point2::new(0.0, 320.0);
    let south_offset = Point2::new(0.0, -320.0);
    let delegated = Some(UnitId(90));
    let standard = evaluate(north_offset, None);
    let north = evaluate(north_offset, delegated);
    let south = evaluate(south_offset, delegated);
    assert_eq!(standard, evaluate(south_offset, None));
    assert_eq!(standard, evaluate(north_offset, Some(UnitId(91))));
    assert!(north.z > target.z && south.z < target.z);
    for point in [north, south] {
        assert!(point.distance(target) <= 180.0 * 0.98);
        assert!((point.distance(target) - 180.0 * 0.98).abs() < 0.05);
    }
    let close = evaluate(Point2::new(-150.0, 0.0), delegated);
    let far = evaluate(Point2::new(-168.0, 0.0), delegated);
    assert!((close.distance(target) - 150.0).abs() < 0.01);
    assert!((far.distance(target) - 168.0).abs() < 0.01);
    let inside = evaluate(Point2::new(-70.0, 0.0), delegated);
    assert!(inside.distance(target) >= 180.0 * 0.75);
    assert!((inside.distance(target) - 180.0 * 0.75).abs() < 0.05);
}

#[test]
fn codex_review_invalidated_cohort_is_not_reported_as_current_continuation() {
    let (order, mut snapshot, mut proposals, mut lanes) = leased_release_ingress_fixture();
    let mut positioner = CombatPositioner::default();
    positioner.configure_ingress_witnesses(true, BTreeSet::from([UnitId(1)]));
    positioner.configure_navigation_guards(true);
    positioner.set_factory_release_lanes(lanes.clone());
    positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(positioner.ingress_cohorts.contains_key(&UnitId(1)));
    snapshot.tick = Tick(snapshot.tick.0 + 15);
    lanes.tick = snapshot.tick;
    proposals[0].epoch += 1;
    proposals[0].id = ProposalId(36);
    positioner.set_factory_release_lanes(lanes);
    positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let batch = positioner.take_ingress_witnesses().unwrap();
    let row = batch
        .witnesses
        .iter()
        .find(|r| r.unit == UnitId(1))
        .unwrap();
    assert!(
        !row.eligibility.as_ref().unwrap().continuing_cohort,
        "old epoch cohort was removed before actual ingress selection"
    );
}

pub(crate) fn leased_release_ingress_fixture() -> (
    MissionOrder,
    ActorSnapshot,
    Vec<CommandProposal>,
    crate::factory_release_lanes::FactoryReleaseLanes,
) {
    use crate::factory_release_lanes::FactoryStaticBodyBounds;
    let (mut order, _, _) = setup(1);
    let (mut s, mut lanes) = crate::factory_release_lanes::tests::captured_release_fixture();
    s.tick = Tick(2550);
    let layer = &mut std::sync::Arc::make_mut(s.known_terrain.as_mut().unwrap()).passability[0];
    layer.cols = 64;
    layer.rows = 64;
    layer.cell_size_x = 64.;
    layer.cell_size_z = 64.;
    layer.passable = vec![true; 4096];
    s.units[0].position = Point2::new(1195.8756, 736.);
    s.units[1].position = Point2::new(1120., 736.);
    s.units[2].position = Point2::new(1172.8756, 736.);
    s.units[2].definition = "armrock".into();
    s.profiles.get_mut("armpw").unwrap().combat.ground_movement = true;
    let mut rocket = s.profiles["armpw"].clone();
    rocket.name = "armrock".into();
    rocket.combat.radius = 12.;
    s.profiles.insert(rocket.name.clone(), rocket);
    let mut mex = s.profiles["armlab"].clone();
    mex.name = "armmex".into();
    mex.role = UnitRole::Structure;
    mex.combat.radius = 16.;
    mex.range = 0.;
    mex.damage = 0.;
    s.profiles.insert(mex.name.clone(), mex);
    let mut asset = s.units[1].clone();
    asset.id = UnitId(30);
    asset.definition = "armmex".into();
    asset.role = UnitRole::Structure;
    asset.position = Point2::new(768., 768.);
    asset.range = 0.;
    s.units.push(asset);
    lanes.tick = s.tick;
    lanes.lanes[0].start = Point2::new(1144., 736.);
    lanes.lanes[0].end = Point2::new(1183.01, 736.);
    lanes.lanes[0].product_radius = 15.;
    lanes.static_bodies = Some(BTreeMap::from([
        (
            UnitId(10),
            FactoryStaticBodyBounds {
                min: Point2::new(1072., 688.),
                max: Point2::new(1168., 784.),
            },
        ),
        (
            UnitId(30),
            FactoryStaticBodyBounds {
                min: Point2::new(752., 752.),
                max: Point2::new(784., 784.),
            },
        ),
    ]));
    order.kind = MissionKind::Defend;
    order.region = Region {
        center: Point2::new(2048., 2048.),
        radius: 5792.6187,
    };
    order.constraints = vec![HardConstraint::StayWithin {
        region: order.region,
    }];
    order.rally = Point2::new(1009.32245, 997.83093);
    order.target = Some(UnitId(30));
    order.success = SuccessCondition::ProtectUntil {
        target: UnitId(30),
        tick: Tick(6000),
    };
    order.deadline = Tick(6000);
    order.expires = Tick(6000);
    let proposals = vec![CommandProposal {
        id: ProposalId(35),
        owner: ControllerId(1030),
        epoch: 2,
        mission: Some(order.key()),
        valid_until: Tick(6000),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(Point2::new(768., 768.)),
            target: None,
            pursuit: false,
        },
    }];
    (order, s, proposals, lanes)
}

#[test]
fn release_ingress_actual_2550_leased_defender_routes_to_final_asset_leash() {
    let (order, s, proposals, lanes) = leased_release_ingress_fixture();
    let mut positioner = CombatPositioner::default();
    positioner.configure_navigation_guards(true);
    positioner.set_factory_release_lanes(lanes.clone());
    let (commands, report) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert!(
        !report.blocked_units.contains(&UnitId(1)),
        "actual tangent-body ingress must not be treated as an impossible final station"
    );
    let station = report
        .stations
        .iter()
        .find(|(id, _)| *id == UnitId(1))
        .expect("final station remains explicit")
        .1;
    assert!(station.distance(Point2::new(768., 768.)) <= 256.);
    let CoreCommand::CombatIntent {
        destination: Some(first),
        target: None,
        pursuit: false,
        ..
    } = commands[0].command
    else {
        panic!("owner must issue a proved transit leg, not cancel")
    };
    assert_ne!(
        first, station,
        "the factory obstacle requires more than one straight leg"
    );
    assert!(crate::factory_release_lanes::quiet_segment_clear(
        &s,
        &lanes,
        UnitId(1),
        first
    ));
    let route = &report.release_ingress[0];
    assert_eq!(route.final_station, station);
    assert_eq!(route.path.first(), Some(&s.units[0].position));
    assert_eq!(route.path.last(), Some(&station));
    let guard = crate::factory_release_lanes::QuietStationGuard::new(&s, &lanes);
    assert!(
        route
            .path
            .windows(2)
            .all(|edge| guard.allows_segment(UnitId(1), edge[0], edge[1])
                && lanes.allows_transit_segment(s.units[0].position, edge[0], edge[1], 11.))
    );
    let proof = positioner.navigation_guards()[&UnitId(1)]
        .prequalified_transit
        .as_ref()
        .unwrap();
    assert_eq!(
        (
            proof.tick,
            proof.unit,
            proof.owner,
            proof.epoch,
            proof.mission,
            proof.from,
            proof.to
        ),
        (
            s.tick,
            UnitId(1),
            ControllerId(1030),
            2,
            order.key(),
            s.units[0].position,
            first
        )
    );
    let before = &proposals[0];
    let after = &commands[0];
    assert_eq!(
        (
            before.id,
            before.owner,
            before.epoch,
            before.mission,
            before.valid_until
        ),
        (
            after.id,
            after.owner,
            after.epoch,
            after.mission,
            after.valid_until
        )
    );
}

#[test]
fn release_ingress_continues_after_capsule_exit_and_reproves_current_facts() {
    let (order, mut s, mut proposals, mut lanes) = leased_release_ingress_fixture();
    let mut positioner = CombatPositioner::default();
    positioner.configure_navigation_guards(true);
    positioner.set_factory_release_lanes(lanes.clone());
    let (_, report) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let first = report
        .unwrap()
        .travel_waypoints
        .iter()
        .find(|(u, _)| *u == UnitId(1))
        .unwrap()
        .1;
    assert!(
        lanes.allows_station(first, 11.),
        "fixture first vertex must actually leave capsule"
    );
    s.units[0].position = first;
    s.tick = Tick(2565);
    lanes.tick = s.tick;
    proposals[0].id = ProposalId(36);
    positioner.set_factory_release_lanes(lanes.clone());
    let (_, report) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert!(
        !report.release_ingress.is_empty(),
        "still outside asset leash needs fresh multileg proof after capsule exit"
    );
    let proof = positioner.navigation_guards()[&UnitId(1)]
        .prequalified_transit
        .as_ref()
        .unwrap();
    assert_eq!(proof.tick, s.tick);
    assert_eq!(proof.from, first);
    // Unknown current public geometry cannot reuse the prior proof or chord.
    s.tick = Tick(2580);
    lanes.tick = s.tick;
    lanes.public_map_rectangles = None;
    positioner.set_factory_release_lanes(lanes.clone());
    let (commands, report) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(matches!(
        commands[0].command,
        CoreCommand::CancelOrders { .. }
    ));
    assert!(report.unwrap().blocked_units.contains(&UnitId(1)));
    assert!(
        positioner
            .navigation_guards()
            .get(&UnitId(1))
            .is_none_or(|g| g.prequalified_transit.is_none())
    );
    assert!(positioner.ingress_cohorts[&UnitId(1)].final_goal.is_none());
    // The failed goal must remain pending, rather than reverting next tick
    // to an unchecked straight command after the cohort left the capsule.
    s.tick = Tick(2595);
    lanes.tick = s.tick;
    positioner.set_factory_release_lanes(lanes);
    let (commands, _) = positioner.process(
        &order,
        &s,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(matches!(
        commands[0].command,
        CoreCommand::CancelOrders { .. }
    ));
}

#[test]
fn release_ingress_never_widens_actual_stay_within_or_unknown_body_proof() {
    let (mut order, s, proposals, mut lanes) = leased_release_ingress_fixture();
    for narrow in [true, false] {
        let mut positioner = CombatPositioner::default();
        positioner.configure_navigation_guards(true);
        if narrow {
            order.constraints = vec![HardConstraint::StayWithin {
                region: Region {
                    center: Point2::new(768., 768.),
                    radius: 256.,
                },
            }];
        } else {
            order.constraints.clear();
            lanes.static_bodies = None;
        }
        positioner.set_factory_release_lanes(lanes.clone());
        let (commands, report) = positioner.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let report = report.unwrap();
        assert!(report.blocked_units.contains(&UnitId(1)));
        assert!(report.release_ingress.is_empty());
        assert!(report.stations.iter().all(|(u, _)| *u != UnitId(1)));
        assert!(matches!(
            commands[0].command,
            CoreCommand::CancelOrders { .. }
        ));
    }
}

#[test]
fn release_ingress_preserves_role_permission_and_assignment_boundaries() {
    let (order, s, proposals, lanes) = leased_release_ingress_fixture();
    for mode in [
        "held",
        "no reposition",
        "assignment",
        "targeted",
        "terminal",
    ] {
        let mut order = order.clone();
        let mut proposals = proposals.clone();
        let mut positioner = CombatPositioner::default();
        positioner.configure_navigation_guards(true);
        positioner.set_factory_release_lanes(lanes.clone());
        let mut held = BTreeSet::new();
        match mode {
            "held" => {
                held.insert(UnitId(1));
            }
            "no reposition" => order
                .deviations
                .retain(|d| *d != PermittedDeviation::Reposition),
            "assignment" => positioner.set_assignment_limits(BTreeMap::from([(
                UnitId(1),
                Region {
                    center: Point2::new(768., 768.),
                    radius: 256.,
                },
            )])),
            "targeted" => {
                if let CoreCommand::CombatIntent { target, .. } = &mut proposals[0].command {
                    *target = Some(Target::Entity { unit: UnitId(99) });
                }
            }
            _ => {}
        }
        let (_, report) = positioner.process(
            &order,
            &s,
            proposals,
            mode == "terminal",
            &BTreeSet::new(),
            &held,
        );
        assert!(
            report.is_none_or(|r| r.release_ingress.is_empty()),
            "{mode}"
        );
        assert!(
            positioner
                .navigation_guards()
                .values()
                .all(|g| g.prequalified_transit.is_none()),
            "{mode}"
        );
    }
}

#[test]
fn release_lane_changes_preserve_unrelated_active_station_lease() {
    let (order, snapshot, proposals) = terrain_setup(1);
    let mut baseline = CombatPositioner::default();
    let mut changed = CombatPositioner::default();
    let engagement = BTreeSet::from([snapshot.units[0].id]);
    for positioner in [&mut baseline, &mut changed] {
        positioner.process(
            &order,
            &snapshot,
            proposals.clone(),
            false,
            &engagement,
            &BTreeSet::new(),
        );
    }
    assert!(!changed.stations.is_empty());
    let before: Vec<_> = changed
        .stations
        .iter()
        .map(|(id, s)| (*id, s.point, s.requested, s.stopped, s.owner, s.epoch))
        .collect();
    let (_, mut lanes) = crate::factory_release_lanes::tests::captured_release_fixture();
    lanes.tick = snapshot.tick;
    changed.set_factory_release_lanes(lanes);
    let after: Vec<_> = changed
        .stations
        .iter()
        .map(|(id, s)| (*id, s.point, s.requested, s.stopped, s.owner, s.epoch))
        .collect();
    assert_eq!(
        before, after,
        "lane birth must preserve unrelated active lease"
    );
    let (a, ar) = baseline.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engagement,
        &BTreeSet::new(),
    );
    let (b, br) = changed.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engagement,
        &BTreeSet::new(),
    );
    assert_eq!(a, b);
    assert_eq!(ar.unwrap().stations, br.unwrap().stations);
    changed.set_factory_release_lanes(Default::default());
    assert!(
        !changed.stations.is_empty(),
        "lane removal must preserve active lease"
    );
}

#[test]
fn release_lane_prevents_cached_defender_station_with_owner_unchanged() {
    let (mut order, _, _) = setup(1);
    let (snapshot, lanes) = crate::factory_release_lanes::tests::captured_release_fixture();
    order.kind = MissionKind::Defend;
    order.region = Region {
        center: Point2::new(2976., 3360.),
        radius: 256.,
    };
    order.target = Some(UnitId(10));
    order.deadline = Tick(10000);
    order.expires = Tick(10000);
    let proposal = CommandProposal {
        id: ProposalId(71),
        owner: ControllerId(11),
        epoch: 9,
        mission: Some(order.key()),
        valid_until: Tick(9100),
        command: CoreCommand::CombatIntent {
            unit: UnitId(1),
            destination: Some(snapshot.units[0].position),
            target: None,
            pursuit: false,
        },
    };
    let mut positioner = CombatPositioner::default();
    positioner.process(
        &order,
        &snapshot,
        vec![proposal.clone()],
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    positioner.set_factory_release_lanes(lanes.clone());
    let (out, report) = positioner.process(
        &order,
        &snapshot,
        vec![proposal.clone()],
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let station = report
        .unwrap()
        .stations
        .into_iter()
        .find(|(u, _)| *u == UnitId(1))
        .unwrap()
        .1;
    assert!(
        lanes.allows_station(station, 11.),
        "cached defender station blocks release: {station:?}"
    );
    assert!(crate::factory_release_lanes::quiet_segment_clear(
        &snapshot,
        &lanes,
        UnitId(1),
        station
    ));
    let p = &out[0];
    assert_eq!(
        (p.id, p.owner, p.epoch, p.mission, p.valid_until),
        (
            proposal.id,
            proposal.owner,
            proposal.epoch,
            proposal.mission,
            proposal.valid_until
        )
    );
    assert!(matches!(
        p.command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            target: None,
            pursuit: false,
            ..
        }
    ));
}

#[test]
fn final_firing_station_uses_its_own_public_height_after_allocation() {
    use crate::range_envelope::{PrimaryRangeEnvelope, RANGE_ENVELOPE_VERSION};
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let map = std::sync::Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
    map.heights = crate::terrain::ElevationGrid {
        cols: 9,
        rows: 9,
        origin_x: 0.,
        origin_z: 0.,
        step_x: 64.,
        step_z: 64.,
        values: (0..81)
            .map(|i| if i % 9 >= 6 { 200. } else { 0. })
            .collect(),
    };
    for layer in &mut map.passability {
        layer.passable.fill(true);
    }
    let own = snapshot.profiles.get_mut("line").unwrap();
    own.combat.range_envelope = Some(PrimaryRangeEnvelope {
        version: RANGE_ENVELOPE_VERSION,
        ballistic: true,
        nominal_range: 200.,
        mount_height: 6.,
        height_mod: 1.,
        cylinder_targeting: 0.,
        projectile_speed: 200.,
        projectile_gravity: 100.,
        height_boost_factor: -1.,
    });
    own.combat.aim_height = Some(6.);
    snapshot
        .profiles
        .get_mut("enemy")
        .unwrap()
        .combat
        .aim_height = Some(6.);
    let mut positioner = CombatPositioner::default();
    positioner.configure_navigation_guards(true);
    let (_, report) = positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    let point = report
        .stations
        .iter()
        .find(|(id, _)| *id == UnitId(1))
        .expect("a legal high firing station exists")
        .1;
    let context = crate::combat_range::CombatRangeContext::new(&snapshot);
    let target = &snapshot.contacts[0];
    let reach = context
        .primary_reach_at(&snapshot.units[0], point, target)
        .unwrap();
    let distance = point.distance(target.position);
    assert!(
        distance <= reach * 0.98 + 0.001,
        "allocatedpoint {point:?}, distance{distance}, actualreach{reach}"
    );
    assert!(
        distance + 0.001 >= reach * 0.75,
        "candidate minimum standoff remains enforced"
    );
    assert!(positioner.navigation_guards()[&UnitId(1)].height_dependent_station);
    let mut overlap = snapshot.contacts[0].clone();
    overlap.id = UnitId(9999);
    overlap.identity = Some("unknown-overlap".into());
    snapshot.contacts.push(overlap);
    let mut duplicate = CombatPositioner::default();
    let (_, other) = duplicate.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    assert_eq!(
        other.unwrap().stations,
        report.stations,
        "overlapping contacts must not change the selected target's height"
    );
}

#[test]
fn navigation_guard_capture_preserves_final_bounds_and_clears_stale_entries() {
    let (mut order, mut snapshot, proposals) = terrain_setup(1);
    order.kind = MissionKind::Defend;
    order.target = Some(UnitId(2));
    snapshot.units[0].position = Point2::new(300.0, 256.0);
    let mut asset = snapshot.units[0].clone();
    asset.id = UnitId(2);
    asset.position = Point2::new(256.0, 256.0);
    asset.role = UnitRole::Structure;
    asset.range = 0.0;
    asset.speed = 0.0;
    snapshot.units.push(asset);
    let engaged = BTreeSet::from([UnitId(1)]);
    let held = BTreeSet::new();
    let mut default = CombatPositioner::default();
    let expected = default.process(&order, &snapshot, proposals.clone(), false, &engaged, &held);
    assert!(default.navigation_guards().is_empty());

    let mut captured = CombatPositioner::default();
    captured.configure_navigation_guards(true);
    let actual = captured.process(&order, &snapshot, proposals.clone(), false, &engaged, &held);
    assert_eq!(
        serde_json::to_value(&actual).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(actual.1.unwrap().focus, Some(UnitId(99)));
    let guard = &captured.navigation_guards()[&UnitId(1)];
    assert!(!guard.fixed);
    assert_eq!(
        guard.movement_limit,
        Some((Point2::new(256.0, 256.0), 256.0))
    );
    assert_eq!(
        guard.maximum_distance,
        Some((snapshot.contacts[0].position, 200.0 * 0.98))
    );
    assert_eq!(
        guard.minimum_ranges,
        vec![(snapshot.contacts[0].position, 150.0)]
    );
    assert!(captured.navigation_guards()[&UnitId(2)].fixed);

    captured.process(&order, &snapshot, vec![], false, &engaged, &held);
    assert!(
        captured.navigation_guards().is_empty(),
        "no movers must clear the previous pass"
    );
    captured.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &BTreeSet::from([UnitId(1)]),
    );
    assert_eq!(
        captured.navigation_guards()[&UnitId(1)].forward_limit,
        Some((snapshot.units[0].position, order.region.center)),
    );
    captured.configure_navigation_guards(false);
    assert!(
        captured.navigation_guards().is_empty(),
        "disabling capture drops retained constraints"
    );
}

#[test]
fn general_height_prefers_accessible_hills_without_a_mobility_exclusion() {
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let terrain = std::sync::Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
    for layer in &mut terrain.passability {
        layer.passable.fill(true);
    }
    let mode = serde_json::from_str::<TerrainPositioning>("\"tactical_high_ground\"")
        .expect("explicit general terrain preference");
    let mut positioner = CombatPositioner::default();
    positioner.configure_terrain_positioning(mode);
    let (_, report) = positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    assert!(
        !report.unwrap().terrain_refuges.is_empty(),
        "an ordinary reachable hill must be useful even when every class can enter"
    );
}

pub(crate) fn terrain_setup(n: u64) -> (MissionOrder, ActorSnapshot, Vec<CommandProposal>) {
    let (mut terrain, _, region) = crate::terrain_positioning::tests::fixture();
    // Finer movement cells keep the actual cardinal route outside the
    // existing minimum-firing ring, not merely its endpoint/chord.
    for layer in &mut terrain.passability {
        layer.cols = 32;
        layer.rows = 32;
        layer.cell_size_x = 16.0;
        layer.cell_size_z = 16.0;
        layer.passable = vec![true; 1024];
    }
    terrain.passability[1].passable[16 * 32 + 20] = false;
    let (mut order, mut s, mut proposals) = setup(n);
    order.region = region;
    order.deadline = Tick(300);
    order.expires = Tick(600);
    s.map_size = terrain.map_size;
    s.known_terrain = Some(std::sync::Arc::new(terrain));
    s.profiles.get_mut("line").unwrap().combat.ground_movement = true;
    s.profiles.get_mut("line").unwrap().range = 200.0;
    let mut enemy = s.profiles["line"].clone();
    enemy.name = "enemy".into();
    enemy.range = 100.0;
    enemy.damage = 5.0;
    enemy.combat.nominal_dps = 5.0;
    s.profiles.insert("enemy".into(), enemy);
    for (index, u) in s.units.iter_mut().enumerate() {
        u.position = Point2::new(232.0, 256.0 - index as f32 * 80.0);
        u.range = 200.0;
        s.own_movement_classes
            .insert(u.id, "arbitrary-capable".into());
    }
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(480.0, 256.0),
        identity: Some("enemy".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    for p in &mut proposals {
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(Point2::new(450.0, 256.0));
        }
    }
    (order, s, proposals)
}
#[test]
fn terrain_refuge_reports_actual_safe_station_and_ordinary_peer_fallback() {
    let (order, s, proposals) = terrain_setup(2);
    let engaged = s.units.iter().map(|u| u.id).collect();
    let mut positioner = CombatPositioner::default();
    positioner.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    let (commands, report) =
        positioner.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
    let report = report.unwrap();
    assert!(!report.terrain_refuges.is_empty(), "{report:?}");
    assert_eq!(
        report.stations.len(),
        2,
        "hill conflict should retain ordinary mission progress"
    );
    assert!(report.stations[0].1.distance(report.stations[1].1) >= report.minimum_spacing);
    let service = s.known_terrain.as_ref().unwrap().service().unwrap();
    for (id, point) in &report.stations {
        assert_eq!(
            service.passable("arbitrary-capable", *point, 12.0).unwrap(),
            Some(true)
        );
        assert_eq!(positioner.stations[id].point, *point);
    }
    for (id, point) in &report.terrain_refuges {
        assert!(report.stations.contains(&(*id, *point)));
        assert_eq!(service.elevation(*point), Some(40.0));
    }
    for p in commands {
        if let CoreCommand::CombatIntent {
            unit,
            destination: Some(point),
            ..
        } = p.command
        {
            assert_eq!(
                service
                    .passable(&s.own_movement_classes[&unit], point, 12.0)
                    .unwrap(),
                Some(true)
            );
        }
    }
}
#[test]
fn diagnostic_station_off_keeps_legacy_commands_and_report_bytes() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let engaged = BTreeSet::from([UnitId(1)]);
    for mode in [
        TerrainPositioning::Off,
        TerrainPositioning::MobilityRefuge,
        TerrainPositioning::TacticalHighGround,
    ] {
        let mut a = CombatPositioner::default();
        let mut b = CombatPositioner::default();
        a.configure_terrain_positioning(mode);
        b.configure_terrain_positioning(mode);
        b.configure_terrain_choice(TerrainStationChoice::Off);
        for tick in [0, 15, 30] {
            snapshot.tick = Tick(tick);
            let aa = a.process(
                &order,
                &snapshot,
                proposals.clone(),
                false,
                &engaged,
                &BTreeSet::new(),
            );
            let bb = b.process(
                &order,
                &snapshot,
                proposals.clone(),
                false,
                &engaged,
                &BTreeSet::new(),
            );
            assert_eq!(
                serde_json::to_vec(&aa).unwrap(),
                serde_json::to_vec(&bb).unwrap()
            );
            if let Some(report) = aa.1 {
                assert!(report.terrain_choices.is_empty());
            }
        }
    }
}
#[test]
fn diagnostic_station_selection_reaches_real_positioner_allocation_and_retains_lease() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let engaged = BTreeSet::from([UnitId(1)]);
    let mut positioner = CombatPositioner::default();
    positioner.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    positioner.configure_terrain_choice(TerrainStationChoice::Station);
    for tick in [0, 15] {
        snapshot.tick = Tick(tick);
        let (commands, report) = positioner.process(
            &order,
            &snapshot,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        let report = report.unwrap();
        let row = &report.terrain_choices[0];
        assert_eq!(row.inputs.len(), 92);
        assert_eq!(row.selected_slot, Some(crate::terrain_choice::STATION));
        assert_eq!(row.original_mission, order);
        assert!(row.allocation_accepted);
        let point = row.allocated_station.unwrap();
        assert!(report.stations.contains(&(row.unit, point)));
        assert!(commands.iter().any(|p| p.command.unit() == row.unit));
        assert_eq!(row.retained_lease, tick == 15);
        assert!(!row.mask[1] && !row.mask[2] && !row.mask[4]);
    }
}
#[test]
fn diagnostic_station_mode_change_clears_both_lease_layers() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let engaged = BTreeSet::from([UnitId(1)]);
    let mut changed = CombatPositioner::default();
    changed.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    changed.configure_terrain_choice(TerrainStationChoice::Station);
    let (_, first) = changed.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    assert!(!first.unwrap().terrain_refuges.is_empty());
    changed.configure_terrain_choice(TerrainStationChoice::Default);
    assert!(changed.stations.is_empty());
    assert!(!changed.terrain_state.contains(UnitId(1)));
    snapshot.tick = Tick(15);
    let actual = changed.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let mut ordinary = CombatPositioner::default();
    ordinary.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    ordinary.configure_terrain_choice(TerrainStationChoice::Default);
    let expected = ordinary.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &BTreeSet::new(),
    );
    assert_eq!(
        serde_json::to_value(&actual.0).unwrap(),
        serde_json::to_value(&expected.0).unwrap()
    );
    assert_eq!(
        actual.1.as_ref().unwrap().stations,
        expected.1.as_ref().unwrap().stations
    );
    assert!(
        actual
            .1
            .unwrap()
            .terrain_choices
            .iter()
            .all(|row| !row.retained_lease)
    );
}
#[test]
fn diagnostic_retained_mobility_station_keeps_raw_ordinary_baseline_facts() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let engaged = BTreeSet::from([UnitId(1)]);
    let mut positioner = CombatPositioner::default();
    positioner.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    positioner.configure_terrain_choice(TerrainStationChoice::Station);
    let (_, first) = positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let first = first.unwrap().terrain_choices.remove(0);
    let station = first.allocated_station.unwrap();
    assert_ne!(first.original_request, station);
    snapshot.tick = Tick(15);
    let (_, second) = positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let second = second.unwrap().terrain_choices.remove(0);
    assert!(second.retained_lease);
    assert_eq!(second.original_request, first.original_request);
    assert_ne!(second.original_request, station);
    // DEFAULT's exact length and complete-path probes remain the ordinary
    // request's facts, rather than silently switching to the retained hill.
    assert_eq!(second.inputs[14], first.inputs[14]);
    assert_eq!(
        second
            .default_path
            .as_ref()
            .unwrap()
            .guaranteed_symmetric_tube_width,
        first
            .default_path
            .as_ref()
            .unwrap()
            .guaranteed_symmetric_tube_width
    );
    assert_eq!(
        second.default_path.unwrap().nominal_disclosed_threat_cost,
        first.default_path.unwrap().nominal_disclosed_threat_cost
    );
}
#[test]
fn terrain_off_missing_class_flat_and_terminal_preserve_baseline() {
    let (order, s, proposals) = terrain_setup(1);
    let engaged = s.units.iter().map(|u| u.id).collect();
    let run = |snapshot: &ActorSnapshot, mode, terminal| {
        let mut p = CombatPositioner::default();
        p.configure_terrain_positioning(mode);
        let (commands, report) = p.process(
            &order,
            snapshot,
            proposals.clone(),
            terminal,
            &engaged,
            &BTreeSet::new(),
        );
        (
            serde_json::to_value(commands).unwrap(),
            serde_json::to_value(report).unwrap(),
        )
    };
    let off = run(&s, TerrainPositioning::Off, false);
    let mut missing = s.clone();
    missing.own_movement_classes.clear();
    assert_eq!(
        off,
        run(&missing, TerrainPositioning::MobilityRefuge, false)
    );
    let mut flat = s.clone();
    std::sync::Arc::make_mut(flat.known_terrain.as_mut().unwrap())
        .heights
        .values
        .fill(0.0);
    assert_eq!(off, run(&flat, TerrainPositioning::MobilityRefuge, false));
    assert_eq!(
        run(&s, TerrainPositioning::Off, true),
        run(&s, TerrainPositioning::MobilityRefuge, true)
    );
    assert_eq!(
        off,
        run(&missing, TerrainPositioning::TacticalHighGround, false)
    );
    assert_eq!(
        off,
        run(&flat, TerrainPositioning::TacticalHighGround, false)
    );
    assert_eq!(
        run(&s, TerrainPositioning::Off, true),
        run(&s, TerrainPositioning::TacticalHighGround, true)
    );
}

#[test]
fn second_pass_occupied_refuge_restores_actual_ordinary_baseline() {
    let (order, s, proposals) = terrain_setup(1);
    let engaged = BTreeSet::from([UnitId(1)]);
    let mut on = CombatPositioner::default();
    on.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    let (_, first) = on.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let hill = first.unwrap().terrain_refuges[0].1;
    let mut occupied = s.clone();
    occupied.tick = Tick(6);
    let mut peer = occupied.units[0].clone();
    peer.id = UnitId(2);
    peer.position = hill;
    occupied.units.push(peer);
    occupied
        .own_movement_classes
        .insert(UnitId(2), "arbitrary-capable".into());
    let (_, actual) = on.process(
        &order,
        &occupied,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let actual = actual.unwrap();
    let (_, expected) = CombatPositioner::default().process(
        &order,
        &occupied,
        proposals,
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let expected = expected.unwrap();
    assert!(actual.terrain_refuges.is_empty());
    assert_eq!(actual.stations, expected.stations);
    assert!(actual.blocked_units.is_empty());
}

#[test]
fn current_mission_target_supports_approach_but_ghost_does_not() {
    let (mut order, mut s, proposals) = terrain_setup(1);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    s.units[0].position = Point2::new(208.0, 256.0);
    let engaged = BTreeSet::from([UnitId(1)]);
    let mut on = CombatPositioner::default();
    on.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    let (_, report) = on.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert_eq!(report.focus, None, "outside ordinary exchange window");
    assert!(!report.terrain_refuges.is_empty(), "{report:?}");
    s.contacts[0].visibility = Visibility::Ghost;
    s.contacts[0].age_seconds = 10.0;
    let run = |mode| {
        let mut p = CombatPositioner::default();
        p.configure_terrain_positioning(mode);
        let (commands, report) = p.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        (
            serde_json::to_value(commands).unwrap(),
            serde_json::to_value(report).unwrap(),
        )
    };
    assert_eq!(
        run(TerrainPositioning::MobilityRefuge),
        run(TerrainPositioning::Off)
    );
}

fn target_sight_setup() -> (
    MissionOrder,
    ActorSnapshot,
    Vec<CommandProposal>,
    BTreeSet<UnitId>,
) {
    let (mut order, mut s, proposals) = setup(3);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    for (i, u) in s.units.iter_mut().enumerate() {
        u.range = 475.0;
        u.position = Point2::new(600.0, 850.0 + i as f32 * 150.0);
        s.own_sight_ranges.insert(u.id, 380.0);
    }
    s.profiles.get_mut("line").unwrap().range = 475.0;
    let mut factory = s.profiles["line"].clone();
    factory.name = "factory".into();
    factory.role = UnitRole::Factory;
    factory.range = 0.0;
    factory.damage = 0.0;
    factory.speed = 0.0;
    factory.combat.nominal_dps = 0.0;
    s.profiles.insert("factory".into(), factory);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1000.0, 1000.0),
        identity: Some("factory".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    (
        order,
        s,
        proposals,
        [UnitId(1), UnitId(2), UnitId(3)].into(),
    )
}

#[test]
fn target_sight_existing_observer_job_survives_competing_contact() {
    for visibility in [Visibility::Ghost, Visibility::LineOfSight] {
        let (order, mut s, proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = Visibility::Ghost;
        s.contacts[0].health_fraction = None;
        let target = s.contacts[0].position;
        let mut positioner = CombatPositioner::default();
        positioner.configure_target_sight(true);
        positioner.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        let observer = positioner.sight_witness.as_ref().unwrap().unit;
        s.contacts[0].visibility = visibility;
        s.contacts.push(Contact {
            id: UnitId(100),
            position: Point2::new(500.0, 1000.0),
            identity: Some("line".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        let (_, report) =
            positioner.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        let report = report.unwrap();
        assert_eq!(
            report.focus,
            Some(UnitId(100)),
            "peers keep their combat focus"
        );
        assert_eq!(
            positioner.sight_witness.as_ref().map(|w| w.unit),
            Some(observer),
            "a competing contact must not repeatedly erase the observer's authorized job",
        );
        let point = report
            .stations
            .iter()
            .find(|(id, _)| *id == observer)
            .unwrap()
            .1;
        assert!(point.distance(target) <= 364.0 && point.distance(target) >= 356.25);
    }
}

#[test]
fn target_sight_retained_job_yields_to_authority_and_superior_threats() {
    for release in ["held", "revoked", "superior"] {
        let (order, mut s, mut proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = Visibility::Ghost;
        s.contacts[0].health_fraction = None;
        let mut positioner = CombatPositioner::default();
        positioner.configure_target_sight(true);
        positioner.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        let observer = positioner.sight_witness.as_ref().unwrap().unit;
        let mut held = BTreeSet::new();
        let identity = if release == "superior" {
            let mut wall = s.profiles["line"].clone();
            wall.name = "wall".into();
            wall.health = 100_000.0;
            wall.combat.nominal_dps = 10_000.0;
            s.profiles.insert("wall".into(), wall);
            "wall"
        } else {
            "line"
        };
        s.contacts.push(Contact {
            id: UnitId(100),
            position: Point2::new(500.0, 1000.0),
            identity: Some(identity.into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
        match release {
            "held" => {
                held.insert(observer);
            }
            "revoked" => {
                proposals
                    .iter_mut()
                    .find(|p| p.command.unit() == observer)
                    .unwrap()
                    .mission = None;
            }
            "superior" => {}
            _ => unreachable!(),
        }
        let (_, report) = positioner.process(&order, &s, proposals, false, &engaged, &held);
        assert!(positioner.sight_witness.is_none(), "{release}");
        if release == "superior" {
            assert_eq!(report.unwrap().phase, "screen_superior");
        }
    }
}

#[test]
fn target_sight_moves_only_one_rocket_into_legal_narrow_annulus_and_latches_it() {
    let (order, mut s, proposals, engaged) = target_sight_setup();
    let target = s.contacts[0].position;
    let mut positioner = CombatPositioner::default();
    positioner.configure_target_sight(true);
    let (_, first) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let first = first.unwrap();
    assert_eq!(
        positioner.sight_witness.as_ref().unwrap().unit,
        UnitId(2),
        "least inward travel"
    );
    assert!(first.objective_conflict.is_none());
    assert_eq!(
        first
            .stations
            .iter()
            .filter(|(_, p)| p.distance(target) <= 364.0)
            .count(),
        1
    );
    for (id, p) in &first.stations {
        let distance = p.distance(target);
        assert!(distance >= 356.25 - 0.01);
        assert!((distance - if *id == UnitId(2) { 363.98 } else { 389.5 }).abs() < 0.1);
        for (other, q) in &first.stations {
            if other != id {
                assert!(p.distance(*q) >= 96.0);
            }
        }
        s.units.iter_mut().find(|u| u.id == *id).unwrap().position = *p;
    }
    let mut renewed = proposals;
    for proposal in &mut renewed {
        proposal.epoch += 1;
    }
    let (_, again) = positioner.process(&order, &s, renewed, false, &engaged, &BTreeSet::new());
    assert_eq!(positioner.sight_witness.as_ref().unwrap().unit, UnitId(2));
    assert_eq!(positioner.sight_witness.as_ref().unwrap().epoch, 2);
    assert_eq!(
        first.stations,
        again.unwrap().stations,
        "arrival must not release and recreate the witness"
    );
    positioner.configure_target_sight(true);
    assert!(!positioner.stations.is_empty());
    positioner.configure_target_sight(false);
    assert!(positioner.sight_witness.is_none() && positioner.stations.is_empty());
}

#[test]
fn target_sight_keeps_default_outputs_and_existing_independent_observer_unchanged() {
    let (order, mut s, proposals, engaged) = target_sight_setup();
    let run = |enabled, snapshot: &ActorSnapshot| {
        let mut p = CombatPositioner::default();
        p.configure_target_sight(enabled);
        let (commands, report) = p.process(
            &order,
            snapshot,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        (commands, serde_json::to_value(report).unwrap())
    };
    let baseline = run(false, &s);
    let mut default_positioner = CombatPositioner::default();
    let (commands, report) = default_positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    assert!(
        report
            .as_ref()
            .unwrap()
            .stations
            .iter()
            .all(|(_, p)| (p.distance(s.contacts[0].position) - 389.5).abs() < 0.1)
    );
    assert_eq!(baseline, (commands, serde_json::to_value(report).unwrap()));
    let mut pawn = s.units[0].clone();
    pawn.id = UnitId(77);
    pawn.position = Point2::new(1000.0, 1200.0);
    s.units.push(pawn);
    s.own_sight_ranges.insert(UnitId(77), 300.0);
    assert_eq!(
        run(false, &s),
        run(true, &s),
        "an independent observer already covers the target"
    );
}

#[test]
fn target_sight_missing_zero_or_incompatible_sight_never_relaxes_standoff() {
    for (range, sight) in [
        (475.0, None),
        (475.0, Some(0.0)),
        (475.0, Some(350.0)),
        (710.0, Some(380.0)),
    ] {
        let (order, mut s, proposals, engaged) = target_sight_setup();
        for u in &mut s.units {
            u.range = range;
        }
        s.own_sight_ranges.clear();
        if let Some(sight) = sight {
            for u in &s.units {
                s.own_sight_ranges.insert(u.id, sight);
            }
        }
        let mut p = CombatPositioner::default();
        p.configure_target_sight(true);
        let (_, report) = p.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        assert!(p.sight_witness.is_none());
        assert_eq!(
            report.unwrap().objective_conflict,
            Some("target_sight_no_legal_observer_annulus")
        );
    }
}

#[test]
fn target_sight_memory_stays_a_search_location_until_main_force_is_exchanging() {
    for visibility in [Visibility::Ghost, Visibility::Remembered] {
        let (order, mut s, proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = visibility;
        s.contacts[0].health_fraction = None;
        s.contacts[0].position = Point2::new(1800.0, 1000.0);
        let mut off = CombatPositioner::default();
        let baseline = off.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        let mut on = CombatPositioner::default();
        on.configure_target_sight(true);
        let guarded = on.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        assert!(on.sight_witness.is_none());
        assert_eq!(baseline.0, guarded.0);
        assert_eq!(
            serde_json::to_value(baseline.1).unwrap(),
            serde_json::to_value(guarded.1).unwrap()
        );
        s.contacts[0].position = Point2::new(1000.0, 1000.0);
        // Isolate the exchange-distance gate from real ordinary goals
        // already assigned by the preceding far-contact control.
        let mut near_positioner = CombatPositioner::default();
        near_positioner.configure_target_sight(true);
        let (_, near) =
            near_positioner.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        assert!(near_positioner.sight_witness.is_some());
        assert_eq!(near.unwrap().phase, "reacquire_target_sight");
    }
}

#[test]
fn target_sight_does_not_replace_a_pawn_approaching_its_normal_inside_sight_station() {
    let (order, mut s, mut proposals, mut engaged) = target_sight_setup();
    let mut pawn = s.units[0].clone();
    pawn.id = UnitId(77);
    pawn.definition = "pawn".into();
    pawn.range = 180.0;
    pawn.position = Point2::new(600.0, 1200.0);
    let mut profile = s.profiles["line"].clone();
    profile.name = "pawn".into();
    profile.range = 180.0;
    s.profiles.insert("pawn".into(), profile);
    s.units.push(pawn);
    s.own_sight_ranges.insert(UnitId(77), 350.0);
    engaged.insert(UnitId(77));
    let mut proposal = proposals[0].clone();
    proposal.id = ProposalId(77);
    if let CoreCommand::CombatIntent { unit, .. } = &mut proposal.command {
        *unit = UnitId(77);
    }
    proposals.push(proposal);
    let mut off = CombatPositioner::default();
    let baseline = off.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let mut on = CombatPositioner::default();
    on.configure_target_sight(true);
    let guarded = on.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    assert!(on.sight_witness.is_none());
    assert_eq!(baseline.0, guarded.0);
    assert_eq!(
        serde_json::to_value(baseline.1).unwrap(),
        serde_json::to_value(guarded.1).unwrap()
    );
}

#[test]
fn target_sight_ghost_without_witness_keeps_global_geometry_and_travel() {
    for sight in [None, Some(0.0), Some(350.0)] {
        let (order, mut s, mut proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = Visibility::Ghost;
        s.contacts[0].health_fraction = None;
        s.units[0].position = Point2::new(400.0, 600.0);
        s.units[1].position = Point2::new(600.0, 600.0);
        s.units[2].position = Point2::new(600.0, 1000.0);
        for u in &mut s.units {
            u.speed = 100.0;
        }
        for (p, goal) in proposals.iter_mut().zip([
            Point2::new(800.0, 600.0),
            Point2::new(200.0, 600.0),
            Point2::new(900.0, 1000.0),
        ]) {
            if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
                *destination = Some(goal);
            }
        }
        s.own_sight_ranges.clear();
        if let Some(sight) = sight {
            for u in &s.units {
                s.own_sight_ranges.insert(u.id, sight);
            }
        }
        let mut off = CombatPositioner::default();
        let baseline = off.process(
            &order,
            &s,
            proposals.clone(),
            false,
            &engaged,
            &BTreeSet::new(),
        );
        let mut on = CombatPositioner::default();
        on.configure_target_sight(true);
        let guarded = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        assert!(on.sight_witness.is_none());
        assert_eq!(off.focus, on.focus);
        assert_eq!(off.flanks, on.flanks);
        assert_eq!(baseline.0, guarded.0);
        let base_report = baseline.1.unwrap();
        let mut guarded_report = guarded.1.unwrap();
        assert!(
            !base_report.travel_waypoints.is_empty(),
            "positive travel-avoidance control"
        );
        assert_eq!(
            guarded_report.objective_conflict,
            Some("target_sight_no_legal_observer_annulus")
        );
        // The requested diagnostic is the only difference when a legal
        // witness cannot fit; all existing motion decisions stay intact.
        guarded_report.objective_conflict = None;
        assert_eq!(
            serde_json::to_value(base_report).unwrap(),
            serde_json::to_value(guarded_report).unwrap()
        );
    }
}

#[test]
fn target_sight_redundant_ghost_observer_preserves_all_outputs_and_flanks() {
    let (order, mut s, proposals, engaged) = target_sight_setup();
    s.contacts[0].visibility = Visibility::Ghost;
    s.contacts[0].health_fraction = None;
    let mut observer = s.units[0].clone();
    observer.id = UnitId(77);
    observer.position = Point2::new(1000.0, 1200.0);
    s.units.push(observer);
    s.own_sight_ranges.insert(UnitId(77), 300.0);
    let mut off = CombatPositioner::default();
    let baseline = off.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let mut on = CombatPositioner::default();
    on.configure_target_sight(true);
    let guarded = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
    assert!(on.sight_witness.is_none());
    assert_eq!(off.focus, on.focus);
    assert_eq!(off.flanks, on.flanks);
    assert_eq!(baseline.0, guarded.0);
    assert_eq!(
        serde_json::to_value(baseline.1).unwrap(),
        serde_json::to_value(guarded.1).unwrap()
    );
}

#[test]
fn target_sight_ghost_preserves_a_matching_ordinary_station_inside_sight() {
    let (order, mut s, mut proposals, engaged) = target_sight_setup();
    s.contacts[0].visibility = Visibility::Ghost;
    s.contacts[0].health_fraction = None;
    let raw = Point2::new(1000.0, 885.0);
    if let CoreCommand::CombatIntent { destination, .. } = &mut proposals[0].command {
        *destination = Some(raw);
    }
    let mut off = CombatPositioner {
        mission: Some(order.key()),
        ..Default::default()
    };
    off.stations.insert(
        UnitId(1),
        Station {
            point: raw,
            requested: raw,
            stopped: false,
            owner: proposals[0].owner,
            epoch: proposals[0].epoch,
        },
    );
    let baseline = off.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let mut on = CombatPositioner::default();
    on.configure_target_sight(true);
    on.mission = Some(order.key());
    on.stations.insert(
        UnitId(1),
        Station {
            point: raw,
            requested: raw,
            stopped: false,
            owner: proposals[0].owner,
            epoch: proposals[0].epoch,
        },
    );

    let guarded = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
    assert!(on.sight_witness.is_none());
    assert_eq!(baseline.0, guarded.0);
    assert_eq!(
        serde_json::to_value(baseline.1).unwrap(),
        serde_json::to_value(guarded.1).unwrap()
    );
}

#[test]
fn target_sight_ghost_requires_the_prior_station_to_match_request_owner_and_epoch() {
    for mismatch in ["request", "owner", "epoch"] {
        let (order, mut s, mut proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = Visibility::Ghost;
        s.contacts[0].health_fraction = None;
        let raw = Point2::new(1000.0, 885.0);
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposals[0].command {
            *destination = Some(raw);
        }
        let mut old = Station {
            point: raw,
            requested: raw,
            stopped: false,
            owner: proposals[0].owner,
            epoch: proposals[0].epoch,
        };
        match mismatch {
            "request" => old.requested = Point2::new(900.0, 1000.0),
            "owner" => old.owner = ControllerId(old.owner.0 + 1),
            "epoch" => old.epoch += 1,
            _ => unreachable!(),
        }
        let mut on = CombatPositioner::default();
        on.configure_target_sight(true);
        on.mission = Some(order.key());
        on.stations.insert(UnitId(1), old);

        let (_, report) = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        assert!(on.sight_witness.is_some(), "{mismatch}");
        assert_eq!(
            report.unwrap().phase,
            "reacquire_target_sight",
            "{mismatch}"
        );
    }
}

#[test]
fn target_sight_ghost_probe_does_not_disable_peer_travel_or_allocate_peer_flanks() {
    let (order, mut s, mut proposals, engaged) = target_sight_setup();
    s.contacts[0].visibility = Visibility::Ghost;
    s.contacts[0].health_fraction = None;
    for (u, point) in s.units.iter_mut().zip([
        Point2::new(400.0, 600.0),
        Point2::new(600.0, 600.0),
        Point2::new(600.0, 1000.0),
    ]) {
        u.position = point;
        u.speed = 100.0;
    }
    for (p, goal) in proposals.iter_mut().zip([
        Point2::new(800.0, 600.0),
        Point2::new(200.0, 600.0),
        Point2::new(900.0, 1000.0),
    ]) {
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(goal);
        }
    }
    s.own_sight_ranges.retain(|id, _| *id == UnitId(3));
    let mut off = CombatPositioner::default();
    let baseline = off.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let mut on = CombatPositioner::default();
    on.configure_target_sight(true);
    let guarded = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
    assert_eq!(on.sight_witness.as_ref().unwrap().unit, UnitId(3));
    assert_eq!(on.focus, None);
    assert!(on.flanks.is_empty());
    let base_report = baseline.1.unwrap();
    let guarded_report = guarded.1.unwrap();
    assert_eq!(
        guarded_report.focus, None,
        "search never becomes firing focus"
    );
    let peers = |items: &Vec<(UnitId, Point2)>| {
        items
            .iter()
            .copied()
            .filter(|(id, _)| *id != UnitId(3))
            .collect::<Vec<_>>()
    };
    assert!(
        !peers(&base_report.travel_waypoints).is_empty(),
        "positive peer avoidance control"
    );
    assert_eq!(
        peers(&base_report.stations),
        peers(&guarded_report.stations)
    );
    assert_eq!(
        peers(&base_report.travel_waypoints),
        peers(&guarded_report.travel_waypoints)
    );
    for id in [UnitId(1), UnitId(2)] {
        assert_eq!(
            baseline.0.iter().find(|p| p.command.unit() == id),
            guarded.0.iter().find(|p| p.command.unit() == id)
        );
    }
}

#[test]
fn target_sight_ghost_does_not_invent_a_pawn_station_to_suppress_reacquisition() {
    let (order, mut s, mut proposals, mut engaged) = target_sight_setup();
    s.contacts[0].visibility = Visibility::Ghost;
    s.contacts[0].health_fraction = None;
    let mut pawn = s.units[0].clone();
    pawn.id = UnitId(77);
    pawn.definition = "pawn".into();
    pawn.range = 180.0;
    pawn.position = Point2::new(600.0, 1200.0);
    let mut profile = s.profiles["line"].clone();
    profile.name = "pawn".into();
    profile.range = 180.0;
    s.profiles.insert("pawn".into(), profile);
    s.own_sight_ranges.insert(pawn.id, 350.0);
    engaged.insert(pawn.id);
    let mut proposal = proposals[0].clone();
    proposal.id = ProposalId(77);
    if let CoreCommand::CombatIntent {
        unit, destination, ..
    } = &mut proposal.command
    {
        *unit = pawn.id;
        *destination = Some(pawn.position);
    }
    proposals.push(proposal);
    s.units.push(pawn);
    let mut on = CombatPositioner::default();
    on.configure_target_sight(true);
    let (_, report) = on.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
    assert_eq!(on.sight_witness.as_ref().unwrap().unit, UnitId(2));
    let report = report.unwrap();
    let pawn_station = report
        .stations
        .iter()
        .find(|(id, _)| *id == UnitId(77))
        .unwrap()
        .1;
    assert!(pawn_station.distance(s.contacts[0].position) > 350.0);
    assert_eq!(report.focus, None);
    assert_eq!(report.phase, "reacquire_target_sight");
}

#[test]
fn target_sight_reacquires_only_disclosed_stationary_named_factory_without_fire() {
    for (identity, speed, expected) in [(true, 0.0, true), (false, 0.0, false), (true, 1.0, false)]
    {
        let (order, mut s, mut proposals, engaged) = target_sight_setup();
        s.contacts[0].visibility = Visibility::Ghost;
        s.contacts[0].health_fraction = None;
        if !identity {
            s.contacts[0].identity = None;
        }
        s.profiles.get_mut("factory").unwrap().speed = speed;
        for proposal in &mut proposals {
            if let CoreCommand::CombatIntent {
                target, pursuit, ..
            } = &mut proposal.command
            {
                *target = Some(Target::Entity { unit: UnitId(99) });
                *pursuit = true;
            }
        }
        let mut p = CombatPositioner::default();
        p.configure_target_sight(true);
        let (commands, report) =
            p.process(&order, &s, proposals, false, &engaged, &BTreeSet::new());
        assert_eq!(p.sight_witness.is_some(), expected);
        if expected {
            assert_eq!(report.unwrap().phase, "reacquire_target_sight");
            let id = p.sight_witness.as_ref().unwrap().unit;
            assert!(commands.iter().any(|p| matches!(p.command, CoreCommand::CombatIntent { unit, target: None, pursuit: false, .. } if unit == id)));
        }
    }
}

#[test]
fn target_sight_respects_terminal_held_revoked_and_superior_jobs() {
    for kind in [
        "terminal",
        "expired",
        "dead",
        "held",
        "revoked",
        "not_engaged",
        "superior",
    ] {
        let (mut order, mut s, mut proposals, mut engaged) = target_sight_setup();
        if kind == "expired" {
            order.expires = Tick(0);
        }
        if kind == "dead" {
            s.contacts[0].health_fraction = Some(0.0);
        }
        if kind == "not_engaged" {
            engaged.clear();
        }
        let held = if kind == "held" {
            engaged.clone()
        } else {
            BTreeSet::new()
        };
        if kind == "revoked" {
            for proposal in &mut proposals {
                proposal.mission = None;
            }
        }
        if kind == "superior" {
            let mut enemy = s.profiles["line"].clone();
            enemy.name = "wall".into();
            enemy.health = 100000.0;
            enemy.combat.nominal_dps = 100000.0;
            s.profiles.insert("wall".into(), enemy);
            s.contacts.push(Contact {
                id: UnitId(100),
                position: Point2::new(1500.0, 1000.0),
                identity: Some("wall".into()),
                health_fraction: Some(1.0),
                visibility: Visibility::LineOfSight,
                age_seconds: 0.0,
                position_error: 0.0,
            });
        }
        let mut p = CombatPositioner::default();
        p.configure_target_sight(true);
        p.process(&order, &s, proposals, kind == "terminal", &engaged, &held);
        assert!(p.sight_witness.is_none(), "{kind}");
    }
}
fn setup(n: u64) -> (MissionOrder, ActorSnapshot, Vec<CommandProposal>) {
    let config = BotConfig {
        mission: MissionKind::Raid,
        region: Region {
            center: Point2::new(1000.0, 1000.0),
            radius: 950.0,
        },
        rally: Point2::new(200.0, 1000.0),
        ..Default::default()
    };
    let mut bot = HierarchyBot::new(config).unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(2000.0, 2000.0));
    s.profiles.insert(
        "line".into(),
        UnitProfile {
            name: "line".into(),
            health: 500.0,
            cost: ResourceAmount::default(),
            build_time: 0.0,
            build_power: 0.0,
            speed: 50.0,
            range: 180.0,
            damage: 50.0,
            role: UnitRole::Combat,
            build_options: vec![],
            combat: CombatProfile {
                radius: 12.0,
                nominal_dps: 50.0,
                ..Default::default()
            },
        },
    );
    for i in 0..n {
        s.units.push(OwnUnit {
            id: UnitId(i + 1),
            definition: "line".into(),
            position: Point2::new(400.0, 800.0 + i as f32 * 80.0),
            health: 500.0,
            max_health: 500.0,
            active: true,
            role: UnitRole::Combat,
            range: 180.0,
            speed: 50.0,
        });
    }
    let output = bot.step(&s, &AdapterFeedback::default()).unwrap();
    let order = output.decision.mission.unwrap();
    let commands = (0..n)
        .map(|i| CommandProposal {
            id: ProposalId(i + 1),
            owner: ControllerId(11),
            epoch: 1,
            mission: Some(order.key()),
            valid_until: Tick(1000),
            command: CoreCommand::CombatIntent {
                unit: UnitId(i + 1),
                destination: Some(Point2::new(900.0, 1000.0)),
                target: None,
                pursuit: false,
            },
        })
        .collect();
    (order, s, commands)
}

fn captured_recovery_state(tick: u64) -> (ActorSnapshot, BTreeSet<UnitId>, UnitId) {
    let (_, mut snapshot, _) = setup(6);
    snapshot.map_size = Point2::new(3072.0, 1536.0);
    snapshot.tick = Tick(tick);
    let (positions, focus, target) = match tick {
        345 => (
            [
                (1636.4291_f32, 590.5159_f32, 180.0_f32),
                (1813.7194_f32, 693.3727_f32, 180.0_f32),
                (1187.3984_f32, 685.54266_f32, 475.0_f32),
                (1282.008_f32, 822.77936_f32, 325.0_f32),
                (1593.9331_f32, 880.83136_f32, 180.0_f32),
                (1330.8439_f32, 1059.9823_f32, 710.0_f32),
            ],
            UnitId(4294967302),
            Point2::new(2138.7456, 594.4181),
        ),
        960 => (
            [
                (2175.109_f32, 978.52795_f32, 180.0_f32),
                (2315.0544_f32, 801.24_f32, 180.0_f32),
                (1996.4049_f32, 731.7148_f32, 475.0_f32),
                (2101.883_f32, 773.89545_f32, 325.0_f32),
                (2082.1272_f32, 911.34125_f32, 180.0_f32),
                (1907.5636_f32, 648.3934_f32, 710.0_f32),
            ],
            UnitId(4294967304),
            Point2::new(2426.904, 879.0968),
        ),
        _ => panic!("captured decision"),
    };
    for (index, (unit, (x, z, range))) in snapshot.units.iter_mut().zip(positions).enumerate() {
        unit.id = UnitId(4294967296 + index as u64);
        unit.position = Point2::new(x, z);
        unit.range = range;
    }
    snapshot.contacts.push(Contact {
        id: focus,
        position: target,
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let engagement = snapshot.units.iter().map(|u| u.id).collect();
    (snapshot, engagement, focus)
}

#[test]
fn recovery_captured_345_stays_blocked_and_960_recovers() {
    for (tick, unit, fixed_id, preferred, fixed_point, expected_recovery) in [
        (
            345,
            4294967297,
            4294967296,
            Point2::new(2010.4172, 521.4963),
            Point2::new(2064.0708, 467.10178),
            false,
        ),
        (
            960,
            4294967300,
            4294967296,
            Point2::new(2301.7456, 957.3346),
            Point2::new(2357.6326, 1009.4319),
            true,
        ),
    ] {
        let (snapshot, engagement, focus) = captured_recovery_state(tick);
        let allow = supported_annulus_recovery(
            UnitId(unit),
            Some(focus),
            &snapshot,
            &engagement,
            &BTreeSet::new(),
            &engagement,
        );
        assert_eq!(allow, expected_recovery, "captured support at {tick}");
        let target = snapshot.contacts[0].position;
        let fixed = SlotRequest {
            unit: UnitId(fixed_id),
            preferred: fixed_point,
            radius: 11.0,
            boundary_margin: 32.0,
            firing_limit: None,
            minimum_firing_distance: 0.0,
            exclusion_zones: vec![],
            movement_limit: None,
            path_start: None,
            fixed: true,
            forward_limit: None,
            allow_annulus_recovery: false,
        };
        let pawn = SlotRequest {
            unit: UnitId(unit),
            preferred,
            radius: 11.0,
            boundary_margin: 32.0,
            firing_limit: Some((target, 176.4)),
            minimum_firing_distance: 135.0,
            exclusion_zones: vec![],
            movement_limit: None,
            path_start: snapshot.own(UnitId(unit)).map(|u| u.position),
            fixed: false,
            forward_limit: None,
            allow_annulus_recovery: allow,
        };
        let result = allocate_slots(
            &[fixed, pawn],
            Region {
                center: Point2::new(1536.0, 768.0),
                radius: 2100.0,
            },
            snapshot.map_size,
            111.0,
        );
        assert_eq!(
            result.positions.contains_key(&UnitId(unit)),
            expected_recovery,
            "station at {tick}: {result:?}"
        );
        assert_eq!(result.unplaced.contains(&UnitId(unit)), !expected_recovery);
    }
}

#[test]
fn recovery_process_wires_current_support_and_mission_authority() {
    for (tick, pawn_id, peer_id, fixed_point, side) in [
        (
            345,
            4294967297,
            4294967301,
            Point2::new(2064.0708, 467.10178),
            1.0,
        ),
        (
            960,
            4294967300,
            4294967297,
            Point2::new(2357.6326, 1009.4319),
            -1.0,
        ),
    ] {
        for (mode, authority) in [
            (StationRecovery::Disabled, "current"),
            (StationRecovery::Supported, "current"),
            (StationRecovery::Supported, "expired"),
            (StationRecovery::Supported, "other mission"),
        ] {
            let (mut snapshot, _, focus) = captured_recovery_state(tick);
            snapshot
                .units
                .retain(|u| [pawn_id, peer_id, 4294967296].contains(&u.id.0));
            snapshot
                .units
                .iter_mut()
                .find(|u| u.id == UnitId(4294967296))
                .unwrap()
                .position = fixed_point;
            snapshot
                .profiles
                .get_mut("line")
                .unwrap()
                .combat
                .splash_radius = 37.5;
            let mut enemy_profile = snapshot.profiles["line"].clone();
            enemy_profile.range = if tick == 345 { 710.0 } else { 180.0 };
            snapshot.profiles.insert("enemy".into(), enemy_profile);
            snapshot.contacts[0].identity = Some("enemy".into());
            let (mut order, _, mut proposals) = setup(2);
            order.region = Region {
                center: Point2::new(1536.0, 768.0),
                radius: 2100.0,
            };
            order.rally = Point2::new(300.0, 768.0);
            order.deadline = Tick(1980);
            order.expires = Tick(2010);
            order.target = Some(UnitId(4294967306));
            order.success = SuccessCondition::Destroy {
                target: UnitId(4294967306),
            };
            for (proposal, id) in proposals.iter_mut().zip([pawn_id, peer_id]) {
                proposal.mission = Some(order.key());
                proposal.valid_until = Tick(2010);
                proposal.command = CoreCommand::CombatIntent {
                    unit: UnitId(id),
                    destination: Some(Point2::new(2400.0, 768.0)),
                    target: None,
                    pursuit: false,
                };
            }
            match authority {
                "expired" => proposals[1].valid_until = Tick(tick - 1),
                "other mission" => proposals[1].mission = None,
                _ => {}
            }
            let engagement = [UnitId(pawn_id), UnitId(peer_id)].into();
            let mut positioner = CombatPositioner {
                mission: Some(order.key()),
                focus: Some(focus),
                ..Default::default()
            };
            positioner.configure_station_recovery(mode);
            positioner.flanks.insert(UnitId(pawn_id), (side, 0));
            positioner.flanks.insert(UnitId(peer_id), (-side, 0));
            let (commands, report) = positioner.process(
                &order,
                &snapshot,
                proposals,
                false,
                &engagement,
                &BTreeSet::new(),
            );
            let report = report.unwrap();
            let should_recover =
                tick == 960 && authority == "current" && mode == StationRecovery::Supported;
            assert_eq!(report.focus, Some(focus));
            assert_eq!(
                !report.blocked_units.contains(&UnitId(pawn_id)),
                should_recover,
                "{tick} {authority}: {report:?}"
            );
            let command = &commands
                .iter()
                .find(|p| p.command.unit() == UnitId(pawn_id))
                .unwrap()
                .command;
            assert_eq!(
                matches!(command, CoreCommand::CancelOrders { .. }),
                !should_recover
            );
        }
    }
}

#[test]
fn recovery_mode_change_invalidates_stations_only_when_changed() {
    let (order, snapshot, proposals) = setup(1);
    let mut positioner = CombatPositioner::default();
    positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(!positioner.stations.is_empty());
    positioner.configure_station_recovery(StationRecovery::Disabled);
    assert!(
        !positioner.stations.is_empty(),
        "default first configuration preserves old state"
    );
    positioner.configure_station_recovery(StationRecovery::Supported);
    assert!(positioner.stations.is_empty());
    positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert!(!positioner.stations.is_empty());
    positioner.configure_station_recovery(StationRecovery::Supported);
    assert!(
        !positioner.stations.is_empty(),
        "same mode preserves stations"
    );
    positioner.configure_station_recovery(StationRecovery::Disabled);
    assert!(
        positioner.stations.is_empty(),
        "recovered preferences cannot leak to disabled mode"
    );
}

#[test]
fn recovery_requires_distinct_current_eligible_support() {
    let (base, _, focus) = captured_recovery_state(960);
    let pawn = UnitId(4294967300);
    let peer = UnitId(4294967297);
    for invalid in [
        "none",
        "self only",
        "dead",
        "inactive",
        "held",
        "nonengagement",
        "unauthorized",
        "out of range",
        "front limited",
        "unknown profile",
        "no damage",
        "remembered",
        "contact error",
        "held pawn",
    ] {
        let mut snapshot = base.clone();
        let mut engagement: BTreeSet<_> = [pawn, peer].into();
        let mut authorized: BTreeSet<_> = [pawn, peer].into();
        let mut held = BTreeSet::new();
        match invalid {
            "self only" => {
                engagement.remove(&peer);
                snapshot
                    .units
                    .iter_mut()
                    .find(|u| u.id == pawn)
                    .unwrap()
                    .position = snapshot.contacts[0].position;
            }
            "dead" => {
                snapshot
                    .units
                    .iter_mut()
                    .find(|u| u.id == peer)
                    .unwrap()
                    .health = 0.0
            }
            "inactive" => {
                snapshot
                    .units
                    .iter_mut()
                    .find(|u| u.id == peer)
                    .unwrap()
                    .active = false
            }
            "held" => {
                held.insert(peer);
            }
            "nonengagement" => {
                engagement.remove(&peer);
            }
            "unauthorized" => {
                authorized.remove(&peer);
            }
            "out of range" => {
                snapshot
                    .units
                    .iter_mut()
                    .find(|u| u.id == peer)
                    .unwrap()
                    .range = 100.0
            }
            "front limited" => {
                snapshot
                    .profiles
                    .get_mut("line")
                    .unwrap()
                    .combat
                    .front_limited = true
            }
            "unknown profile" => {
                snapshot.profiles.clear();
            }
            "no damage" => snapshot.profiles.get_mut("line").unwrap().damage = 0.0,
            "remembered" => snapshot.contacts[0].visibility = Visibility::Remembered,
            "contact error" => snapshot.contacts[0].position_error = 50.0,
            "held pawn" => {
                held.insert(pawn);
            }
            _ => {}
        }
        assert_eq!(
            supported_annulus_recovery(
                pawn,
                Some(focus),
                &snapshot,
                &engagement,
                &held,
                &authorized
            ),
            invalid == "none",
            "{invalid}"
        );
    }
}
fn points(commands: &[CommandProposal]) -> Vec<Point2> {
    commands
        .iter()
        .filter_map(|p| match p.command {
            CoreCommand::CombatIntent { destination, .. } => destination,
            _ => None,
        })
        .collect()
}
#[test]
fn advancing_line_preserves_explicit_pincer_flank_jobs() {
    let (_, mut snapshot, _) = setup(4);
    for unit in &mut snapshot.units {
        unit.position.z = 1000.0;
    }
    let config = BotConfig {
        mission: MissionKind::Raid,
        platoon_policy: PlatoonPolicy::Pincer,
        deadline: Tick(600),
        expires: Tick(700),
        region: Region {
            center: Point2::new(1000.0, 1000.0),
            radius: 950.0,
        },
        rally: Point2::new(200.0, 1000.0),
        ..Default::default()
    };
    let mut assigned = HierarchyBot::new(config.clone()).unwrap();
    let mut line = HierarchyBot::new(BotConfig {
        travel_formation: TravelFormation::Line,
        ..config
    })
    .unwrap();
    let expected = assigned
        .step(&snapshot, &AdapterFeedback::default())
        .unwrap();
    let actual = line.step(&snapshot, &AdapterFeedback::default()).unwrap();
    let plan = actual
        .decision
        .events
        .iter()
        .find(|e| e.event == "platoon_plan")
        .unwrap();
    assert!(
        plan.detail.contains("pincer"),
        "must exercise actual Pincer parent jobs"
    );
    assert_eq!(
        actual.commands, expected.commands,
        "line travel must not flatten the parent's distinct flank staging jobs"
    );
}

#[test]
fn advance_line_keeps_lateral_order_and_aoe_frontage_through_screen_staging() {
    let (_, mut snapshot, _) = setup(6);
    for (i, unit) in snapshot.units.iter_mut().enumerate() {
        unit.position.z = 500.0 + i as f32 * 165.0;
    }
    let config: BotConfig = serde_json::from_value(serde_json::json!({
        "travel_formation": "line",
        "mission": "raid",
        "platoon_policy": "screen",
        "region": {"center":{"x":1000.0,"z":1000.0},"radius":950.0},
        "rally": {"x":200.0,"z":1000.0}
    }))
    .unwrap();
    let mut bot = HierarchyBot::new(config).unwrap();
    let out = bot.step(&snapshot, &AdapterFeedback::default()).unwrap();
    let event = out
        .decision
        .events
        .iter()
        .find(|e| e.event == "combat_positioning")
        .unwrap();
    let detail: serde_json::Value = serde_json::from_str(&event.detail).unwrap();
    let stations = detail["stations"].as_array().unwrap();
    let positions: BTreeMap<u64, Point2> = stations
        .iter()
        .map(|row| {
            (
                row[0].as_u64().unwrap(),
                serde_json::from_value(row[1].clone()).unwrap(),
            )
        })
        .collect();
    assert_eq!(positions.len(), 6);
    for unit in &snapshot.units {
        let point = positions[&unit.id.0];
        let rank = (unit.id.0 - 1) as f32;
        let expected = 912.5 + (rank - 2.5) * 96.02;
        assert!(
            (point.z - expected).abs() < 0.01,
            "ordered AoE line {point:?}, expected {expected}"
        );
    }
    assert!((positions[&6].z - positions[&1].z - 480.1).abs() < 0.01);
}

#[test]
fn advance_lanes_survive_anchor_drift_and_release_on_owner_epoch_or_revision() {
    let (mut order, mut snapshot, mut proposals) = setup(4);
    for (i, u) in snapshot.units.iter_mut().enumerate() {
        u.position.z = 600.0 + i as f32 * 165.0;
    }
    let mut positioner = CombatPositioner::default();
    positioner.configure(false, false, true);
    let run =
        |p: &mut CombatPositioner, o: &MissionOrder, s: &ActorSnapshot, c: Vec<CommandProposal>| {
            p.process(o, s, c, false, &BTreeSet::new(), &BTreeSet::new())
                .1
                .unwrap()
                .stations
        };
    let first = run(&mut positioner, &order, &snapshot, proposals.clone());
    for u in &mut snapshot.units {
        u.position.z += 20.0;
    }
    for p in &mut proposals {
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(Point2::new(1200.0, 1000.0));
        }
    }
    snapshot.tick = Tick(15);
    let second = run(&mut positioner, &order, &snapshot, proposals.clone());
    assert_eq!(
        first.iter().map(|(id, p)| (*id, p.z)).collect::<Vec<_>>(),
        second.iter().map(|(id, p)| (*id, p.z)).collect::<Vec<_>>()
    );
    proposals[0].epoch += 1;
    let third = run(&mut positioner, &order, &snapshot, proposals.clone());
    assert!((third.iter().find(|(id, _)| *id == UnitId(1)).unwrap().1.z - 620.0).abs() < 0.01);
    order.revision += 1;
    let fourth = run(&mut positioner, &order, &snapshot, proposals);
    for (id, p) in fourth {
        let expected = 867.5 + (id.0 as f32 - 2.5) * 96.02;
        assert!((p.z - expected).abs() < 0.01);
    }
}
#[test]
fn advance_line_releases_a_distant_off_axis_destination_instead_of_parking() {
    let (order, mut snapshot, mut proposals) = setup(4);
    for (i, u) in snapshot.units.iter_mut().enumerate() {
        u.position = Point2::new(900.0, 600.0 + i as f32 * 165.0);
    }
    for proposal in &mut proposals {
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposal.command {
            *destination = Some(Point2::new(900.0, 1700.0));
        }
    }
    let mut line = CombatPositioner::default();
    line.configure(false, false, true);
    let a = line.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let b = CombatPositioner::default().process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert_eq!(
        a.0, b.0,
        "an off-axis job beyond the frontage must remain reachable"
    );
    for (_, point) in a.1.unwrap().stations {
        assert!(
            point.z > 1400.0,
            "must travel toward the requested destination: {point:?}"
        );
    }
}

#[test]
fn advance_line_is_relative_to_the_mission_axis_and_respects_non_raid_jobs() {
    let (mut order, mut snapshot, proposals) = setup(4);
    order.rally = Point2::new(200.0, 200.0);
    for (i, u) in snapshot.units.iter_mut().enumerate() {
        u.position = Point2::new(400.0, 400.0 + i as f32 * 200.0);
    }
    let mut positioner = CombatPositioner::default();
    positioner.configure(false, false, true);
    let (_, report) = positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    for (id, p) in report.unwrap().stations {
        let u = snapshot.own(id).unwrap();
        let expected = 300.0 + (id.0 as f32 - 2.5) * 96.02 * 2.0_f32.sqrt();
        assert!(
            ((p.z - p.x) - expected).abs() < 0.01,
            "diagonal line {id:?} {p:?}"
        );
        let _ = u;
    }
    for kind in [
        MissionKind::Hold,
        MissionKind::Defend,
        MissionKind::Withdraw,
    ] {
        order.kind = kind;
        let mut line = CombatPositioner::default();
        line.configure(false, false, true);
        let a = line.process(
            &order,
            &snapshot,
            proposals.clone(),
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        let b = CombatPositioner::default().process(
            &order,
            &snapshot,
            proposals.clone(),
            false,
            &BTreeSet::new(),
            &BTreeSet::new(),
        );
        assert_eq!(a.0, b.0, "line must not override {kind:?}");
    }
}

#[test]
fn screen_line_does_not_override_in_range_combat_with_empty_engagement_members() {
    let (order, mut snapshot, proposals) = setup(4);
    for (i, u) in snapshot.units.iter_mut().enumerate() {
        u.position.z = 600.0 + i as f32 * 165.0;
    }
    snapshot.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(560.0, 930.0),
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let mut line = CombatPositioner::default();
    line.configure(false, false, true);
    let a = line.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let b = CombatPositioner::default().process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert_eq!(
        a.0, b.0,
        "Screen can be in combat even with no assault members"
    );
}

#[test]
fn advance_line_does_not_reassemble_between_contact_glimpses_after_combat() {
    let (order, mut snapshot, proposals) = setup(4);
    for (i, u) in snapshot.units.iter_mut().enumerate() {
        u.position.z = 600.0 + i as f32 * 165.0;
    }
    snapshot.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(560.0, 930.0),
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let mut line = CombatPositioner::default();
    line.configure(false, false, true);
    line.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    snapshot.contacts.clear();
    snapshot.tick = Tick(15);
    let a = line.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let b = CombatPositioner::default().process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert_eq!(
        a.0, b.0,
        "loss of sight must not reactivate the precombat line"
    );
}

#[test]
fn waiting_platoon_has_distinct_globally_spaced_destinations() {
    let (mut order, mut s, p) = setup(6);
    order.kind = MissionKind::Hold;
    let mut positioner = CombatPositioner::default();
    let (_, report) = positioner.process(
        &order,
        &s,
        p.clone(),
        false,
        &s.units.iter().map(|u| u.id).collect(),
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    let points: Vec<_> = report.stations.iter().map(|(_, p)| *p).collect();
    assert_eq!(points.len(), 6);
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            assert!(a.distance(*b) >= 79.9, "{a:?} vs {b:?}");
        }
    }
    for u in &mut s.units {
        u.position = report
            .stations
            .iter()
            .find(|(id, _)| *id == u.id)
            .unwrap()
            .1;
    }
    s.tick = Tick(15);
    let (waiting, _) = positioner.process(&order, &s, p, false, &BTreeSet::new(), &BTreeSet::new());
    assert!(
        waiting
            .iter()
            .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
}
#[test]
fn near_station_kite_order_stops_and_remains_stopped() {
    let (mut order, mut s, mut p) = setup(1);
    order.kind = MissionKind::Hold;
    s.units[0].position = Point2::new(900.0, 1000.0);
    let mut positioner = CombatPositioner::default();
    let (first, _) = positioner.process(
        &order,
        &s,
        p.clone(),
        false,
        &s.units.iter().map(|u| u.id).collect(),
        &BTreeSet::new(),
    );
    assert!(matches!(first[0].command, CoreCommand::CancelOrders { .. }));
    s.tick = Tick(15);
    s.units[0].position.x += 3.0;
    if let CoreCommand::CombatIntent { destination, .. } = &mut p[0].command {
        *destination = Some(Point2::new(901.0, 1000.0));
    }
    let (second, _) = positioner.process(
        &order,
        &s,
        p,
        false,
        &s.units.iter().map(|u| u.id).collect(),
        &BTreeSet::new(),
    );
    assert!(matches!(
        second[0].command,
        CoreCommand::CancelOrders { .. }
    ));
}
#[test]
fn useful_front_limited_support_station_does_not_retreat() {
    let (mut order, mut s, mut p) = setup(1);
    s.units[0].range = 710.0;
    s.units[0].position = Point2::new(470.0, 1000.0);
    let profile = s.profiles.get_mut("line").unwrap();
    profile.range = 710.0;
    profile.combat.front_limited = true;
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1000.0, 1000.0),
        identity: Some("line".into()),
        health_fraction: Some(0.1),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    if let CoreCommand::CombatIntent { destination, .. } = &mut p[0].command {
        *destination = Some(Point2::new(396.5, 1000.0));
    }
    let mut positioner = CombatPositioner::default();
    positioner.set_delegated_formation(BTreeMap::from([(UnitId(1), UnitId(99))]));
    let (commands, _) = positioner.process(
        &order,
        &s,
        p,
        false,
        &s.units.iter().map(|u| u.id).collect(),
        &BTreeSet::new(),
    );
    assert!(matches!(
        commands[0].command,
        CoreCommand::CancelOrders { .. }
    ));
}
#[test]
fn comparable_enemy_is_approached_from_both_flanks_without_a_blob() {
    let (mut order, mut s, p) = setup(6);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1000.0, 1000.0),
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    // At least one main member is exchanging range; detached scouts alone must not trigger this.
    for u in &mut s.units {
        u.position.x = 850.0;
    }
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let (commands, report) = CombatPositioner::default().process(
        &order,
        &s,
        p,
        false,
        &s.units.iter().map(|u| u.id).collect(),
        &BTreeSet::new(),
    );
    let points = points(&commands);
    assert_eq!(points.len(), 6);
    assert!(points.iter().any(|p| p.z < 900.0));
    assert!(points.iter().any(|p| p.z > 1100.0));
    assert!(
        points
            .iter()
            .all(|p| p.distance(Point2::new(1000.0, 1000.0)) <= 180.0)
    );
    assert_eq!(report.unwrap().phase, "surround");
}
#[test]
fn vastly_superior_wall_does_not_receive_a_charge() {
    let (mut order, mut s, p) = setup(6);
    let mut wall = s.profiles["line"].clone();
    wall.name = "wall".into();
    wall.health = 10000.0;
    wall.range = 710.0;
    wall.combat.nominal_dps = 500.0;
    s.profiles.insert("wall".into(), wall);
    for i in 0..4 {
        s.contacts.push(Contact {
            id: UnitId(90 + i),
            position: Point2::new(1000.0, 900.0 + i as f32 * 60.0),
            identity: Some("wall".into()),
            health_fraction: Some(1.0),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.0,
            position_error: 0.0,
        });
    }
    order.target = Some(UnitId(90));
    order.success = SuccessCondition::Destroy { target: UnitId(90) };
    let engaged = s.units.iter().map(|u| u.id).collect();
    let (baseline, report) = CombatPositioner::default().process(
        &order,
        &s,
        p.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert_eq!(report.phase, "screen_superior");
    let focus = report.focus.unwrap();
    let mut positioner = CombatPositioner::default();
    positioner.set_delegated_formation(s.units.iter().map(|unit| (unit.id, focus)).collect());
    let (commands, report) = positioner.process(&order, &s, p, false, &engaged, &BTreeSet::new());
    assert_eq!(points(&commands), points(&baseline));
    assert!(points(&commands).iter().all(|p| p.x < 800.0));
    assert_eq!(report.unwrap().phase, "screen_superior");
}
fn enemy(snapshot: &mut ActorSnapshot) {
    snapshot.contacts.push(Contact {
        id: UnitId(99),
        position: Point2::new(1000.0, 1000.0),
        identity: Some("line".into()),
        health_fraction: Some(1.0),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
}
#[test]
fn flank_assignment_keeps_opposite_side_members_from_crossing_the_axis() {
    let (mut order, mut snapshot, proposals) = setup(2);
    enemy(&mut snapshot);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    // Unit IDs deliberately oppose the old alternating assignment: the
    // first unit is north of the westward focus-to-rally axis.
    snapshot.units[0].position = Point2::new(850.0, 900.0);
    snapshot.units[1].position = Point2::new(850.0, 1100.0);
    let engaged = snapshot.units.iter().map(|u| u.id).collect();
    let mut positioner = CombatPositioner::default();
    let (_, report) = positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert_eq!(report.phase, "surround");
    assert!(report.blocked_units.is_empty());
    let stations: BTreeMap<_, _> = report.stations.into_iter().collect();
    assert!(
        stations[&UnitId(1)].z < 1000.0,
        "north member must stay north"
    );
    assert!(
        stations[&UnitId(2)].z > 1000.0,
        "south member must stay south"
    );
}

#[test]
fn balanced_flank_cohort_preserves_natural_sides_despite_id_order() {
    let focus = Point2::new(2447.247, 892.0129);
    let axis = (-0.9983364, -0.0576583);
    // Signed offsets from the audited five-member encounter. The Rock's
    // +0.162 is centered; the other four have unambiguous natural sides.
    let cohort: Vec<_> = [83.974, -74.068, 0.162, -58.764, 100.528]
        .into_iter()
        .enumerate()
        .map(|(i, lateral)| {
            (
                UnitId(96 + i as u64),
                Point2::new(
                    focus.x + axis.0 * 200.0 - axis.1 * lateral,
                    focus.z + axis.1 * 200.0 + axis.0 * lateral,
                ),
            )
        })
        .collect();
    let mut first = CombatPositioner::default();
    first.prepare_flanks(cohort.clone(), focus, axis);
    for (id, expected) in [(96, 1.0), (97, -1.0), (98, -1.0), (99, -1.0), (100, 1.0)] {
        assert_eq!(first.flanks[&UnitId(id)].0, expected, "unit {id}");
    }
    assert_eq!(
        first.flanks[&UnitId(98)].1,
        0,
        "centered member takes inner slot"
    );
    let mut second = CombatPositioner::default();
    second.prepare_flanks(cohort.into_iter().rev().collect(), focus, axis);
    assert_eq!(
        first.flanks, second.flanks,
        "input order must not choose sides"
    );
}

#[test]
fn flank_survivors_keep_side_and_ordinal_after_casualty_and_displacement() {
    let (mut order, mut snapshot, mut proposals) = setup(4);
    enemy(&mut snapshot);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    for (unit, z) in snapshot
        .units
        .iter_mut()
        .zip([900.0, 1100.0, 940.0, 1060.0])
    {
        unit.position = Point2::new(850.0, z);
    }
    let engaged = snapshot.units.iter().map(|u| u.id).collect();
    let mut positioner = CombatPositioner::default();
    positioner.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let previous = positioner.flanks.clone();
    snapshot.units.remove(0);
    proposals.remove(0);
    // Even a unit displaced to the other side must retain its assignment
    // while this focus and mission remain active.
    for unit in &mut snapshot.units {
        unit.position.z = 2000.0 - unit.position.z;
    }
    snapshot.tick = Tick(15);
    positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &BTreeSet::new(),
    );
    assert!(!positioner.flanks.contains_key(&UnitId(1)));
    for unit in &snapshot.units {
        assert_eq!(positioner.flanks[&unit.id], previous[&unit.id]);
    }
}

#[test]
fn one_sided_and_centered_flank_cohorts_are_balanced_deterministically() {
    let focus = Point2::new(1000.0, 1000.0);
    let axis = (-1.0, 0.0);
    for z in [900.0, 1000.0] {
        let cohort: Vec<_> = (1..=5)
            .map(|i| (UnitId(i), Point2::new(850.0, z)))
            .collect();
        let mut a = CombatPositioner::default();
        let mut b = CombatPositioner::default();
        a.prepare_flanks(cohort.clone(), focus, axis);
        b.prepare_flanks(cohort.into_iter().rev().collect(), focus, axis);
        assert_eq!(a.flanks, b.flanks);
        let negative = a.flanks.values().filter(|(side, _)| *side < 0.0).count();
        assert!(negative == 2 || negative == 3);
        if z == 900.0 {
            assert_eq!(
                negative, 2,
                "balancing requires only two opposite-side assignments"
            );
        } else {
            assert_eq!(
                negative, 3,
                "equal-center tie consistently favors negative side"
            );
        }
    }
}

#[test]
fn held_and_useful_front_limited_members_do_not_consume_flank_slots() {
    let (mut order, mut snapshot, proposals) = setup(3);
    enemy(&mut snapshot);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    snapshot.units[0].position = Point2::new(850.0, 1100.0);
    snapshot.units[1].position = Point2::new(470.0, 1000.0);
    snapshot.units[1].definition = "support".into();
    snapshot.units[1].range = 710.0;
    snapshot.units[2].position = Point2::new(850.0, 900.0);
    let mut support = snapshot.profiles["line"].clone();
    support.name = "support".into();
    support.range = 710.0;
    support.combat.front_limited = true;
    snapshot.profiles.insert("support".into(), support);
    let engaged = snapshot.units.iter().map(|u| u.id).collect();
    let mut positioner = CombatPositioner::default();
    positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &engaged,
        &[UnitId(1)].into(),
    );
    assert_eq!(positioner.flanks.len(), 1);
    assert!(positioner.flanks.contains_key(&UnitId(3)));
}
#[test]
fn casualty_does_not_reshuffle_displaced_waiting_stations() {
    let (mut order, mut s, mut proposals) = setup(6);
    order.kind = MissionKind::Hold;
    let eligible = s.units.iter().map(|u| u.id).collect();
    let mut positioner = CombatPositioner::default();
    let (_, first) = positioner.process(
        &order,
        &s,
        proposals.clone(),
        false,
        &eligible,
        &BTreeSet::new(),
    );
    let before: BTreeMap<_, _> = first.unwrap().stations.into_iter().collect();
    for u in &mut s.units {
        u.position = before[&u.id];
    }
    s.units.remove(0);
    proposals.remove(0);
    s.tick = Tick(15);
    let (_, second) = positioner.process(&order, &s, proposals, false, &eligible, &BTreeSet::new());
    for (id, at) in second.unwrap().stations {
        assert_eq!(at, before[&id]);
    }
}
#[test]
fn regroup_and_formation_authority_are_not_overridden_by_contact() {
    let (mut order, mut s, proposals) = setup(1);
    s.units[0].position = Point2::new(850.0, 1000.0);
    enemy(&mut s);
    let (commands, report) = CombatPositioner::default().process(
        &order,
        &s,
        proposals.clone(),
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    assert_eq!(commands, proposals);
    assert_eq!(report.unwrap().focus, None);
    order
        .deviations
        .retain(|d| *d != PermittedDeviation::ChangeFormation);
    let (commands, report) = CombatPositioner::default().process(
        &order,
        &s,
        proposals.clone(),
        false,
        &[UnitId(1)].into(),
        &BTreeSet::new(),
    );
    assert_eq!(commands, proposals);
    assert_eq!(report.unwrap().focus, None);
    order
        .deviations
        .retain(|d| *d != PermittedDeviation::Reposition);
    let (commands, report) = CombatPositioner::default().process(
        &order,
        &s,
        proposals.clone(),
        false,
        &[UnitId(1)].into(),
        &BTreeSet::new(),
    );
    assert_eq!(commands, proposals);
    assert!(report.is_none());
}
#[test]
fn synchronized_wait_is_not_replaced_by_artillery_triggered_charge() {
    let (order, mut s, mut proposals) = setup(2);
    s.units[0].position = Point2::new(700.0, 1000.0);
    s.units[1].position = Point2::new(500.0, 1000.0);
    s.units[1].range = 710.0;
    enemy(&mut s);
    if let CoreCommand::CombatIntent { destination, .. } = &mut proposals[0].command {
        *destination = Some(s.units[0].position);
    }
    let eligible = [UnitId(1), UnitId(2)].into();
    let (commands, report) = CombatPositioner::default().process(
        &order,
        &s,
        proposals,
        false,
        &eligible,
        &[UnitId(1)].into(),
    );
    assert_eq!(report.unwrap().phase, "surround");
    match commands[0].command {
        CoreCommand::CancelOrders { .. } => {}
        CoreCommand::CombatIntent {
            destination: Some(p),
            ..
        } => assert!(p.x <= 700.001),
        _ => panic!("unexpected held command"),
    }
}
#[test]
fn cancelled_survivor_reserves_its_space() {
    let (mut order, mut s, mut proposals) = setup(2);
    order.kind = MissionKind::Hold;
    s.units[0].position = Point2::new(900.0, 1000.0);
    proposals[0].command = CoreCommand::CancelOrders { unit: UnitId(1) };
    let (commands, _) = CombatPositioner::default().process(
        &order,
        &s,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let p = points(&commands)[0];
    assert!(p.distance(s.units[0].position) >= 79.99);
    assert!(matches!(
        commands[0].command,
        CoreCommand::CancelOrders { .. }
    ));
}
#[test]
fn impossible_small_reach_reports_conflict_without_widening_goal() {
    let (mut order, s, mut proposals) = setup(2);
    order.kind = MissionKind::Withdraw;
    let region = Region {
        center: Point2::new(900.0, 1000.0),
        radius: 24.0,
    };
    order.success = SuccessCondition::Reach { region };
    for p in &mut proposals {
        if let CoreCommand::CombatIntent { destination, .. } = &mut p.command {
            *destination = Some(region.center);
        }
    }
    let (_, report) = CombatPositioner::default().process(
        &order,
        &s,
        proposals,
        false,
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    let report = report.unwrap();
    assert!(report.objective_conflict.is_some());
    assert_eq!(report.blocked_units.len(), 1);
    assert!(report.stations.iter().all(|(_, p)| region.contains(*p)));
}

/// ACH-878 inline controls. `transit_world` places a settled inner flank
/// member A (at its own station, so fixed), a settled opposite-flank member C
/// and a fast outer-flank member B that must cross A's station to reach its
/// own. The positive control is found by search so the negatives below stay
/// tied to a genuine conflict.
fn transit_world(b: Point2) -> (MissionOrder, ActorSnapshot, Vec<CommandProposal>) {
    let (mut order, mut snapshot, proposals) = setup(3);
    enemy(&mut snapshot);
    order.target = Some(UnitId(99));
    order.success = SuccessCondition::Destroy { target: UnitId(99) };
    let mut proposals = proposals;
    proposals.truncate(3);
    snapshot.units[0].position = Point2::new(880.0, 880.0);
    snapshot.units[1].position = b;
    snapshot.units[2].position = Point2::new(880.0, 1120.0);
    for u in &mut snapshot.units {
        u.speed = 100.0;
    }
    // Park A and C on the stations the allocator gives them.
    let engaged: BTreeSet<_> = snapshot.units.iter().map(|u| u.id).collect();
    let (_, report) = CombatPositioner::default().process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &engaged,
        &BTreeSet::new(),
    );
    let stations: BTreeMap<_, _> = report.unwrap().stations.into_iter().collect();
    snapshot.units[0].position = stations[&UnitId(1)];
    snapshot.units[2].position = stations[&UnitId(3)];
    (order, snapshot, proposals)
}

fn run_transit(
    order: &MissionOrder,
    snapshot: &ActorSnapshot,
    proposals: &[CommandProposal],
    mode: SurroundTransit,
    terminal: bool,
    engaged: &BTreeSet<UnitId>,
    held: &BTreeSet<UnitId>,
) -> (Vec<CommandProposal>, PositioningReport) {
    let mut positioner = CombatPositioner::default();
    positioner.configure_surround_transit(mode, 0);
    let (commands, report) =
        positioner.process(order, snapshot, proposals.to_vec(), terminal, engaged, held);
    (commands, report.unwrap())
}

fn conflict_world() -> (MissionOrder, ActorSnapshot, Vec<CommandProposal>) {
    for x in (500..=760).step_by(20) {
        for z in (860..=1140).step_by(20) {
            let world = transit_world(Point2::new(x as f32, z as f32));
            let engaged = world.1.units.iter().map(|u| u.id).collect();
            let (_, report) = run_transit(
                &world.0,
                &world.1,
                &world.2,
                SurroundTransit::Separated,
                false,
                &engaged,
                &BTreeSet::new(),
            );
            if report
                .travel_waypoints
                .iter()
                .any(|(id, _)| *id == UnitId(2))
            {
                return world;
            }
        }
    }
    panic!("no crossing geometry found");
}

#[test]
fn surround_transit_override_requires_a_normal_raid_surround_and_a_free_engaged_unit() {
    let (order, snapshot, proposals) = conflict_world();
    let all: BTreeSet<_> = snapshot.units.iter().map(|u| u.id).collect();
    let none = BTreeSet::new();
    let run = |mode, terminal, engaged: &BTreeSet<UnitId>, held: &BTreeSet<UnitId>| {
        run_transit(&order, &snapshot, &proposals, mode, terminal, engaged, held)
    };
    let (off_commands, off) = run(SurroundTransit::Off, false, &all, &none);
    assert!(off.travel_waypoints.is_empty());
    let (on_commands, on) = run(SurroundTransit::Separated, false, &all, &none);
    assert_eq!(on.phase, "surround");
    let waypoint = on
        .travel_waypoints
        .iter()
        .find(|(id, _)| *id == UnitId(2))
        .map(|(_, p)| *p)
        .expect("positive control");
    assert_eq!(on.stations, off.stations, "stations never move");
    assert_ne!(on_commands, off_commands);
    // The settled flank members are fixed reservations.
    assert!(on.travel_waypoints.iter().all(|(id, _)| *id == UnitId(2)));
    let foe = snapshot.contacts[0].position;
    let b = snapshot.units[1].position;
    let ring = snapshot.units[1].range * 0.75;
    assert!(
        crate::formation_slots::segment_distance(b, waypoint, foe) as f32 >= ring,
        "{waypoint:?} chord cuts the standoff ring"
    );
    // Held, unengaged, terminal and non-Raid surrounds keep the exact default.
    let only_b = [UnitId(1), UnitId(3)].into();
    let held_b = [UnitId(2)].into();
    for (label, terminal, engaged, held) in [
        ("held", false, &all, &held_b),
        ("unengaged", false, &only_b, &none),
        ("terminal", true, &all, &none),
    ] {
        let (commands, report) = run(SurroundTransit::Separated, terminal, engaged, held);
        assert!(report.travel_waypoints.is_empty(), "{label}");
        let (reference, _) = run(SurroundTransit::Off, terminal, engaged, held);
        assert_eq!(commands, reference, "{label} must equal the default");
    }
    for kind in [MissionKind::Defend, MissionKind::Hold, MissionKind::Delay] {
        let mut other = order.clone();
        other.kind = kind;
        let reference = run_transit(
            &other,
            &snapshot,
            &proposals,
            SurroundTransit::Off,
            false,
            &all,
            &none,
        );
        let actual = run_transit(
            &other,
            &snapshot,
            &proposals,
            SurroundTransit::Separated,
            false,
            &all,
            &none,
        );
        assert!(actual.1.travel_waypoints.is_empty(), "{kind:?}");
        assert_eq!(actual.0, reference.0, "{kind:?} must equal the default");
    }
}
fn residual_915() -> (
    MissionOrder,
    ActorSnapshot,
    Vec<CommandProposal>,
    CombatPositioner,
) {
    let (mut order, mut s, mut proposals) = setup(2);
    order.region = Region {
        center: Point2::new(1536., 768.),
        radius: 2100.,
    };
    order.rally = Point2::new(360., 768.);
    order.deadline = Tick(1800);
    order.expires = Tick(1830);
    order.target = Some(UnitId(20));
    s.tick = Tick(915);
    s.map_size = Point2::new(3072., 1536.);
    let p = s.profiles.get_mut("line").unwrap();
    p.speed = 87.;
    p.range = 180.;
    p.combat = CombatProfile {
        radius: 11.,
        nominal_dps: 90.,
        ground_movement: true,
        acceleration: 372.6,
        braking: 621.,
        turn_rate_degrees: 200.13,
        turn_in_place: true,
        turn_in_place_angle_limit: 90.,
        ..Default::default()
    };
    let mut factory = p.clone();
    factory.name = "factory".into();
    factory.role = UnitRole::Factory;
    factory.damage = 0.;
    factory.range = 0.;
    factory.combat.nominal_dps = 0.;
    s.profiles.insert("factory".into(), factory);
    s.contacts = vec![Contact {
        id: UnitId(20),
        position: Point2::new(2368., 768.),
        identity: Some("factory".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    }];
    let mut positioner = CombatPositioner::default();
    positioner.configure_surround_transit(SurroundTransit::Separated, 0);
    positioner.mission = Some(order.key());
    positioner.focus = Some(UnitId(20));
    for (index, position, heading, velocity, station, side, ordinal) in [
        (
            0,
            Point2::new(2320.417, 613.62994),
            2.5169294,
            Point2::new(-70.56885, 50.879517),
            Point2::new(2305.6216, 901.77106),
            -1.,
            1,
        ),
        (
            1,
            Point2::new(2393.8167, 713.7228),
            3.9004767,
            Point2::new(-3.3691406, -3.1951904),
            Point2::new(2199.0876, 769.5119),
            1.,
            0,
        ),
    ] {
        let u = &mut s.units[index];
        u.position = position;
        u.speed = 87.;
        u.range = 180.;
        s.own_kinematics.insert(
            u.id,
            OwnKinematics {
                heading,
                realized_velocity: Some(velocity),
            },
        );
        positioner.flanks.insert(u.id, (side, ordinal));
        let angle = (side * (35_f32 + ordinal as f32 * 30.)).to_radians();
        let preferred = Point2::new(2368. - 147.6 * angle.cos(), 768. - 147.6 * angle.sin());
        positioner.stations.insert(
            u.id,
            Station {
                point: station,
                requested: preferred,
                stopped: false,
                owner: proposals[index].owner,
                epoch: proposals[index].epoch,
            },
        );
        if let CoreCommand::CombatIntent { destination, .. } = &mut proposals[index].command {
            *destination = Some(station);
        }
    }
    (order, s, proposals, positioner)
}

#[test]
fn transit_v2_exact_915_moving_shooters_yield_one_actual_braking_hold() {
    let (order, s, proposals, mut positioner) = residual_915();
    let all = s.units.iter().map(|u| u.id).collect();
    let (commands, report) =
        positioner.process(&order, &s, proposals.clone(), false, &all, &BTreeSet::new());
    let report = report.unwrap();
    assert_eq!(
        serde_json::to_value(&report).unwrap()["travel_holds"],
        serde_json::json!([1])
    );

    let held: Vec<_> = commands
        .iter()
        .filter_map(|p| match p.command {
            CoreCommand::CancelOrders { unit } => Some(unit),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        vec![UnitId(1)],
        "recorded moving station chords need one physically true firing yield"
    );
    assert!(matches!(
        commands[1].command,
        CoreCommand::CombatIntent {
            destination: Some(_),
            ..
        }
    ));
    assert!(
        report.travel_waypoints.is_empty(),
        "factory focus cannot authorize outside-range detours"
    );
    assert_eq!(report.stations.len(), 2);
    assert_eq!(report.stations[0].1, Point2::new(2305.6216, 901.77106));
    assert_eq!(commands[0].owner, proposals[0].owner);
    assert_eq!(commands[0].epoch, proposals[0].epoch);
}

#[test]
fn transit_v2_unarmed_focus_cannot_authorize_outside_detours() {
    let (mut order, mut s, proposals) = conflict_world();
    let all = s.units.iter().map(|u| u.id).collect();
    order.target = Some(s.contacts[0].id);
    let name = s.contacts[0].identity.clone().unwrap();
    let profile = s.profiles.get_mut(&name).unwrap();
    profile.role = UnitRole::Factory;
    profile.damage = 0.;
    profile.combat.nominal_dps = 0.;
    profile.range = 0.;
    let (_, report) = run_transit(
        &order,
        &s,
        &proposals,
        SurroundTransit::Separated,
        false,
        &all,
        &BTreeSet::new(),
    );
    assert!(
        report.travel_waypoints.is_empty(),
        "unarmed factory is not evidence for a combat-focus detour"
    );
}

#[test]
fn transit_v2_holds_are_revalidated_and_release_without_latched_station_changes() {
    let (order, mut s, proposals, mut positioner) = residual_915();
    let all = s.units.iter().map(|u| u.id).collect();
    let (_, report) =
        positioner.process(&order, &s, proposals.clone(), false, &all, &BTreeSet::new());
    assert_eq!(report.unwrap().travel_holds, vec![UnitId(1)]);
    // The passing unit reaches its original allocated station: no stale
    // hold survives the now-clear outgoing station path.
    s.tick = Tick(930);
    s.units[1].position = Point2::new(2199.0876, 769.5119);
    s.own_kinematics
        .get_mut(&UnitId(2))
        .unwrap()
        .realized_velocity = Some(Point2::new(0., 0.));
    let (commands, report) =
        positioner.process(&order, &s, proposals.clone(), false, &all, &BTreeSet::new());
    let report = report.unwrap();
    assert!(report.travel_holds.is_empty());
    assert!(
        serde_json::to_value(&report)
            .unwrap()
            .get("travel_holds")
            .is_none()
    );
    assert!(
        matches!(commands[0].command,CoreCommand::CombatIntent{destination:Some(p),..} if p==Point2::new(2305.6216,901.77106))
    );
}

#[test]
fn transit_v2_established_shooting_hold_releases_on_current_target_loss() {
    let (order, mut s, proposals, mut positioner) = residual_915();
    let all = s.units.iter().map(|u| u.id).collect();
    let (_, report) =
        positioner.process(&order, &s, proposals.clone(), false, &all, &BTreeSet::new());
    assert_eq!(report.unwrap().travel_holds, vec![UnitId(1)]);
    s.tick = Tick(930);
    s.contacts.clear();
    let (commands, report) =
        positioner.process(&order, &s, proposals, false, &all, &BTreeSet::new());
    let report = report.unwrap();
    assert_eq!(report.focus, None);
    assert!(report.travel_holds.is_empty());
    assert!(
        serde_json::to_value(&report)
            .unwrap()
            .get("travel_holds")
            .is_none()
    );
    assert!(
        matches!(
            commands[0].command,
            CoreCommand::CombatIntent {
                destination: Some(_),
                ..
            }
        ),
        "lost firing utility must release the actual CancelOrders"
    );
}

#[test]
fn transit_v2_missing_motion_front_limits_and_lifecycle_never_invent_a_stop() {
    for case in [
        "missing_motion",
        "unknown_velocity",
        "unsafe_braking",
        "front_limited",
        "held",
        "unengaged",
        "terminal",
        "off",
        "expired",
        "non_raid",
        "target_lost",
        "out_of_range",
        "authority",
    ] {
        let (mut order, mut s, proposals, mut positioner) = residual_915();
        let mut all: BTreeSet<_> = s.units.iter().map(|u| u.id).collect();
        let mut held = BTreeSet::new();
        let mut terminal = false;
        match case {
            "missing_motion" => s.own_kinematics.clear(),
            "unknown_velocity" => {
                s.own_kinematics
                    .get_mut(&UnitId(1))
                    .unwrap()
                    .realized_velocity = None;
            }
            "unsafe_braking" => {
                s.profiles.get_mut("line").unwrap().combat.braking = 1.;
            }
            "front_limited" => {
                s.profiles.get_mut("line").unwrap().combat.front_limited = true;
            }
            "held" => held = all.clone(),
            "unengaged" => all.clear(),
            "terminal" => terminal = true,
            "off" => positioner.configure_surround_transit(SurroundTransit::Off, 0),
            "expired" => s.tick = order.expires,
            "non_raid" => order.kind = MissionKind::Defend,
            "target_lost" => s.contacts.clear(),
            "out_of_range" => {
                s.units[0].position = Point2::new(1900., 600.);
                s.units[1].position = Point2::new(1900., 900.);
            }
            "authority" => {
                order.region = Region {
                    center: Point2::new(100., 100.),
                    radius: 100.,
                };
            }
            _ => unreachable!(),
        }
        let (_, report) = positioner.process(&order, &s, proposals, terminal, &all, &held);
        assert!(
            report.unwrap().travel_holds.is_empty(),
            "{case}: no legal utility/safety proof, no shooting yield"
        );
    }
}

#[test]
fn transit_v2_exact_915_yield_is_independent_of_proposal_and_observation_order() {
    let (order, mut s, mut proposals, mut positioner) = residual_915();
    s.units.reverse();
    proposals.reverse();
    let all = s.units.iter().map(|u| u.id).collect();
    let (commands, report) =
        positioner.process(&order, &s, proposals, false, &all, &BTreeSet::new());
    assert_eq!(report.unwrap().travel_holds, vec![UnitId(1)]);
    assert_eq!(
        commands
            .iter()
            .filter(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
            .count(),
        1
    );
}
#[test]
fn actual_895_positioner_issues_the_earlier_safe_shooting_cancel() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/ach895-yield.json")).unwrap();
    for case in fixture["cases"].as_array().unwrap() {
        let mut positioner = CombatPositioner::default();
        positioner.configure_surround_transit(
            SurroundTransit::Separated,
            case["reaction_frames"].as_u64().unwrap(),
        );
        let order: MissionOrder = serde_json::from_value(case["mission"].clone()).unwrap();
        positioner.mission = Some(order.key());
        positioner.focus = Some(UnitId(case["focus_id"].as_u64().unwrap()));
        let mut snapshot = ActorSnapshot::empty(
            0,
            Tick(case["tick"].as_u64().unwrap()),
            serde_json::from_value(case["map"].clone()).unwrap(),
        );
        snapshot.profiles = serde_json::from_value(case["profiles"].clone()).unwrap();
        snapshot.contacts.push(Contact {
            id: positioner.focus.unwrap(),
            identity: Some(case["focus_identity"].as_str().unwrap().into()),
            position: serde_json::from_value(case["focus"].clone()).unwrap(),
            health_fraction: Some(1.),
            visibility: Visibility::LineOfSight,
            age_seconds: 0.,
            position_error: 0.,
        });
        let mut proposals = Vec::new();
        let mut expected_stations = BTreeMap::new();
        for (index, row) in case["requests"].as_array().unwrap().iter().enumerate() {
            let u: OwnUnit = serde_json::from_value(row["unit"].clone()).unwrap();
            let motion = &row["motion"];
            snapshot.own_kinematics.insert(
                u.id,
                OwnKinematics {
                    heading: motion["heading"].as_f64().unwrap() as f32,
                    realized_velocity: Some(
                        serde_json::from_value(motion["velocity"].clone()).unwrap(),
                    ),
                },
            );
            let point: Point2 = serde_json::from_value(row["goal"].clone()).unwrap();
            expected_stations.insert(u.id, point);
            let owned = case["ownership"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["unit"].as_u64().unwrap() == u.id.0)
                .unwrap();
            let owner = ControllerId(owned["owner"].as_u64().unwrap());
            let epoch = owned["epoch"].as_u64().unwrap();
            let (side, ordinal) = match index {
                0 => (-1., 1),
                1 => (-1., 0),
                2 => (1., 0),
                _ => (1., 1),
            };
            positioner.flanks.insert(u.id, (side, ordinal));
            let angle = (side * (35_f32 + ordinal as f32 * 30.)).to_radians();
            let f = snapshot.contacts[0].position;
            let requested = Point2::new(
                f.x - u.range * 0.82 * angle.cos(),
                f.z - u.range * 0.82 * angle.sin(),
            );
            positioner.stations.insert(
                u.id,
                Station {
                    point,
                    requested,
                    stopped: row["fixed"].as_bool().unwrap(),
                    owner,
                    epoch,
                },
            );
            proposals.push(CommandProposal {
                id: ProposalId(index as u64 + 1),
                owner,
                epoch,
                mission: Some(order.key()),
                valid_until: order.expires,
                command: CoreCommand::CombatIntent {
                    unit: u.id,
                    destination: Some(point),
                    target: None,
                    pursuit: false,
                },
            });
            snapshot.units.push(u);
        }
        let all = snapshot.units.iter().map(|u| u.id).collect();
        let (commands, report) = positioner.process(
            &order,
            &snapshot,
            proposals.clone(),
            false,
            &all,
            &BTreeSet::new(),
        );
        let report = report.unwrap();
        assert_eq!(
            report.travel_holds,
            vec![UnitId(4_294_967_297)],
            "{}",
            case["name"]
        );
        assert!(commands.iter().any(
            |p| matches!(p.command,CoreCommand::CancelOrders{unit} if unit==UnitId(4_294_967_297))
        ));
        assert_eq!(
            report.stations.into_iter().collect::<BTreeMap<_, _>>(),
            expected_stations,
            "station ownership/geometry is retained"
        );
        for (before, after) in proposals.iter().zip(commands.iter()) {
            assert_eq!(before.owner, after.owner);
            assert_eq!(before.epoch, after.epoch);
        }
    }
}
fn deterministic_choice_mode() -> crate::terrain_station_capture::TerrainStationChoice {
    #[cfg(terrain_station_red)]
    {
        crate::terrain_station_capture::TerrainStationChoice::Default
    }
    #[cfg(not(terrain_station_red))]
    {
        serde_json::from_str("\"deterministic\"").unwrap()
    }
}

#[test]
fn deterministic_station_real_positioner_keeps_valid_default_and_command_authority() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (mut order, snapshot, proposals) = terrain_setup(1);
    order.constraints.push(HardConstraint::NoPursuit);
    let original_order = order.clone();
    let mut ordinary = CombatPositioner::default();
    ordinary.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    ordinary.configure_terrain_choice(TerrainStationChoice::Default);
    let expected = ordinary.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    let mut automatic = CombatPositioner::default();
    automatic.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    automatic.configure_terrain_choice(deterministic_choice_mode());
    let actual = automatic.process(
        &order,
        &snapshot,
        proposals.clone(),
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    assert_eq!(
        serde_json::to_value(&actual.0).unwrap(),
        serde_json::to_value(&expected.0).unwrap()
    );
    let report = actual.1.unwrap();
    assert!(report.terrain_refuges.is_empty());
    assert!(
        report
            .terrain_choices
            .iter()
            .all(|r| r.selected_slot == Some(crate::terrain_choice::DEFAULT))
    );
    for command in actual.0 {
        let before = proposals
            .iter()
            .find(|p| p.command.unit() == command.command.unit())
            .unwrap();
        assert_eq!(
            (command.owner, command.epoch, command.mission),
            (before.owner, before.epoch, before.mission)
        );
        assert!(matches!(
            command.command,
            CoreCommand::CombatIntent {
                target: None,
                pursuit: false,
                ..
            } | CoreCommand::CancelOrders { .. }
        ));
    }
    assert_eq!(order, original_order);
}

#[test]
fn deterministic_station_height_guard_still_prevents_later_route_override() {
    let (mut order, mut snapshot, proposals) = terrain_setup(1);
    order.constraints.push(HardConstraint::NoPursuit);
    snapshot
        .profiles
        .get_mut("line")
        .unwrap()
        .combat
        .range_envelope = Some(crate::range_envelope::PrimaryRangeEnvelope {
        version: 1,
        ballistic: false,
        nominal_range: 200.,
        mount_height: 10.,
        height_mod: 1.,
        cylinder_targeting: 1.,
        projectile_speed: 0.,
        projectile_gravity: 0.,
        height_boost_factor: 0.,
    });
    snapshot
        .profiles
        .get_mut("enemy")
        .unwrap()
        .combat
        .aim_height = Some(10.);
    let mut positioner = CombatPositioner::default();
    positioner.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
    positioner.configure_terrain_choice(deterministic_choice_mode());
    positioner.configure_navigation_guards(true);
    let (commands, _) = positioner.process(
        &order,
        &snapshot,
        proposals,
        false,
        &BTreeSet::from([UnitId(1)]),
        &BTreeSet::new(),
    );
    assert!(positioner.navigation_guards()[&UnitId(1)].height_dependent_station);
    let mut roster = Roster::default();
    roster
        .insert(UnitId(1), ControllerId(11), UnitRole::Combat)
        .unwrap();
    let mut nav = crate::terrain_navigation::TerrainNavigator::default();
    let (after, report) = nav.process_with_guards(
        crate::terrain_navigation::TerrainNavigation::Safer,
        None,
        &order,
        &snapshot,
        &roster,
        commands.clone(),
        &BTreeSet::new(),
        positioner.navigation_guards(),
    );
    assert_eq!(
        serde_json::to_value(&after).unwrap(),
        serde_json::to_value(&commands).unwrap()
    );
    assert!(report.selections.is_empty());
}

#[test]
fn deterministic_station_real_allocator_accepts_fallback_then_rejects_peer_conflict() {
    use crate::terrain_station_capture::TerrainStationChoice;
    let (order, mut snapshot, proposals) = terrain_setup(1);
    let run = |snapshot: &ActorSnapshot, mode| {
        let mut positioner = CombatPositioner::default();
        positioner.configure_terrain_positioning(TerrainPositioning::MobilityRefuge);
        positioner.configure_terrain_choice(mode);
        let result = positioner.process(
            &order,
            snapshot,
            proposals.clone(),
            false,
            &BTreeSet::from([UnitId(1)]),
            &BTreeSet::new(),
        );
        (positioner, result)
    };
    let (_, (_, initial)) = run(&snapshot, TerrainStationChoice::Station);
    let ordinary = initial.unwrap().terrain_choices[0].original_request;
    let terrain = std::sync::Arc::make_mut(snapshot.known_terrain.as_mut().unwrap());
    let layer = &mut terrain.passability[0];
    layer.cols = 128;
    layer.rows = 128;
    layer.cell_size_x = 4.;
    layer.cell_size_z = 4.;
    layer.passable = vec![true; 128 * 128];
    let cell = (ordinary.z / 4.).floor() as usize * 128 + (ordinary.x / 4.).floor() as usize;
    layer.passable[cell] = false;
    let (_, (_, diagnostic)) = run(&snapshot, TerrainStationChoice::Station);
    let diagnostic = diagnostic.unwrap();
    let producer = &diagnostic.terrain_choices[0];
    assert!(
        !producer.mask[crate::terrain_choice::DEFAULT],
        "real ordinary endpoint must be inadmissible"
    );
    assert!(
        producer.mask[crate::terrain_choice::STATION],
        "real alternate must be proved"
    );
    assert!(
        producer.allocation_accepted,
        "real positioner must accept the alternate"
    );
    let station = producer.allocated_station.unwrap();
    let (positioner, (commands, report)) = run(&snapshot, deterministic_choice_mode());
    let report = report.unwrap();
    let row = &report.terrain_choices[0];
    assert!(
        row.allocation_accepted,
        "automatic choice must survive the actual allocator"
    );
    assert_eq!(row.allocated_station, Some(station));
    assert_eq!(row.original_mission, order);
    assert_eq!(row.reason, Some("default_unavailable_station_admitted"));
    assert!(positioner.terrain_state.contains(UnitId(1)));
    for command in &commands {
        assert_eq!(
            (command.owner, command.epoch, command.mission),
            (ControllerId(11), 1, Some(order.key()))
        );
        assert!(matches!(
            command.command,
            CoreCommand::CombatIntent {
                target: None,
                pursuit: false,
                ..
            } | CoreCommand::CancelOrders { .. }
        ));
    }
    // A nonmoving actual peer reserves the station in the final allocator.
    // The producer may propose it; proposal/lease is not final acceptance.
    let mut peer = snapshot.own(UnitId(1)).unwrap().clone();
    peer.id = UnitId(2);
    peer.position = station;
    snapshot.units.push(peer);
    snapshot
        .own_movement_classes
        .insert(UnitId(2), "arbitrary-capable".into());
    let (rejected, (actual_commands, actual)) = run(&snapshot, deterministic_choice_mode());
    let actual = actual.unwrap();
    let row = &actual.terrain_choices[0];
    assert_eq!(row.selected_slot, Some(crate::terrain_choice::STATION));
    assert!(!row.allocation_accepted);
    assert_eq!(row.allocated_station, None);
    assert_eq!(
        row.reason,
        Some("station_rejected_by_final_positioner_allocation")
    );
    assert!(!rejected.terrain_state.contains(UnitId(1)));
    let (_, (fallback, _)) = run(&snapshot, TerrainStationChoice::Default);
    assert_eq!(
        serde_json::to_value(actual_commands).unwrap(),
        serde_json::to_value(fallback).unwrap()
    );
}
