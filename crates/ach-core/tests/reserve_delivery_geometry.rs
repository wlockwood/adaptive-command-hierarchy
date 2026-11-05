use ach_core::team::reserve_delivery_geometry::*;
use ach_core::team::reserve_delivery_types::*;
use ach_core::terrain::*;
use ach_core::terrain_route_guards::RouteMovementGuard;
use ach_core::*;
use std::sync::Arc;
fn profile(name: &str, radius: f32) -> UnitProfile {
    UnitProfile {
        name: name.into(),
        health: 100.0,
        cost: ResourceAmount::new(50.0, 0.0),
        build_time: 1.0,
        build_power: 0.0,
        speed: 30.0,
        range: 30.0,
        damage: 10.0,
        role: UnitRole::Combat,
        build_options: vec![],
        combat: CombatProfile {
            radius,
            ground_movement: true,
            acceleration: 30.,
            braking: 60.,
            turn_rate_degrees: 180.,
            turn_in_place: true,
            turn_in_place_angle_limit: 90.,
            ..Default::default()
        },
    }
}
fn fixture() -> (ActorSnapshot, DeliveryAuthority) {
    let mut s = ActorSnapshot::empty(0, Tick(1), Point2 { x: 512.0, z: 512.0 });
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        s.map_size,
        vec![],
    )));
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.0,
            origin_z: 0.0,
            step_x: 512.0,
            step_z: 512.0,
            values: vec![0.0; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "ground".into(),
            cols: 32,
            rows: 32,
            cell_size_x: 16.0,
            cell_size_z: 16.0,
            passable: vec![true; 1024],
        }],
        metal_nodes: vec![],
    }));
    s.profiles.insert("tank".into(), profile("tank", 4.0));
    for (id, x) in [(1, 32.0), (2, 256.0)] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: "tank".into(),
            position: Point2 { x, z: 32.0 },
            health: 100.0,
            max_health: 100.0,
            active: true,
            role: UnitRole::Combat,
            range: 30.0,
            speed: 30.0,
        });
    }
    s.own_movement_classes.insert(UnitId(1), "ground".into());
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
    s.own_ground_motion.insert(
        UnitId(1),
        OwnGroundMotion {
            route_destination: None,
            drive_speed: Some(DriveSpeedInterval {
                lower: 0.,
                upper: 0.,
            }),
            braking_only: true,
        },
    );
    let region = Region {
        center: Point2 { x: 256.0, z: 256.0 },
        radius: 400.0,
    };
    let a = DeliveryAuthority {
        binding: MissionBinding {
            side: 0,
            recipient: PlatoonId(1),
            mission: MissionKey {
                id: MissionId(1),
                revision: 1,
            },
            roster_revision: 1,
            observed_at: Tick(1),
            assignment_generation: 1,
            active: true,
            deadline: Tick(2000),
            expires: Tick(2000),
            desired_value: 100.0,
            assigned: vec![UnitId(2)],
            kind: RecipientKind::Defend,
            priority: 1,
        },
        unit: UnitId(1),
        token: OwnershipToken {
            owner: ControllerId(5),
            epoch: 1,
        },
        guard_origin: s.units[0].position,
        guard: RouteMovementGuard::default(),
        mission_region: region,
        config_region: region,
        observed_at: Tick(1),
        constraints_validated: ConstraintEvidence {
            validated: Fact::Known(true),
            provenance: vec!["synthetic".into()],
        },
    };
    (s, a)
}
fn step<'a>(s: &'a ActorSnapshot, a: &'a DeliveryAuthority) -> CurrentStepInput<'a> {
    CurrentStepInput {
        snapshot: s,
        authority: a,
        expected_token: a.token,
        destination: Point2 { x: 256.0, z: 32.0 },
    }
}
#[test]
fn boundary_start_uses_radial_recovery_before_grid_route() {
    let (mut s, mut a) = fixture();
    s.units[0].position = Point2::new(400., 192.);
    s.units[1].position = Point2::new(200., 250.);
    let center = Point2::new(128., 256.);
    a.guard_origin = s.units[0].position;
    a.guard.maximum_distance = Some((center, 256.));
    s.own_kinematics.insert(
        UnitId(1),
        OwnKinematics {
            heading: 0.,
            realized_velocity: None,
        },
    );
    let p = &mut s.profiles.get_mut("tank").unwrap().combat;
    p.ground_movement = true;
    p.acceleration = 372.6;
    p.braking = 621.;
    p.turn_rate_degrees = 200.13;
    p.turn_in_place = true;
    p.turn_in_place_angle_limit = 90.;
    let q = qualify(&GeometryInput {
        snapshot: &s,
        authority: &a,
        source_token: a.token,
        eligible_members: &[UnitId(2)],
        protected_asset: None,
    })
    .unwrap();
    let start = s.units[0].position;
    let first = *q
        .candidate
        .waypoints
        .iter()
        .find(|p| p.distance(start) > 8.)
        .unwrap();
    let cross =
        (first.x - start.x) * (center.z - start.z) - (first.z - start.z) * (center.x - start.x);
    assert!(
        cross.abs() < 0.05,
        "first command must follow radial inward recovery, got {first:?}"
    );
    assert!(first.distance(start) > 8.);
}
#[test]
fn observed_native_route_head_is_checked_and_realized_zero_is_not_drive_zero() {
    let (mut s, mut a) = fixture();
    s.units[0].position = Point2::new(400., 192.);
    a.guard_origin = s.units[0].position;
    a.guard.maximum_distance = Some((Point2::new(128., 256.), 256.));
    let p = &mut s.profiles.get_mut("tank").unwrap().combat;
    p.acceleration = 372.6;
    p.braking = 621.;
    p.turn_rate_degrees = 200.13;
    s.own_kinematics.get_mut(&UnitId(1)).unwrap().heading = (-80.052_f32).to_radians();
    let destination = Point2::new(369., 199.3);
    let input = |s: &ActorSnapshot| {
        validate_step(&CurrentStepInput {
            snapshot: s,
            authority: &a,
            expected_token: a.token,
            destination,
        })
    };
    assert!(input(&s).is_ok());
    s.own_ground_motion
        .get_mut(&UnitId(1))
        .unwrap()
        .route_destination = Some(Point2::new(288., 160.));
    assert_eq!(
        input(&s),
        Err(DeliveryError(DeliveryReason::MotionEnvelopeUnsafe))
    );
    s.own_ground_motion.clear();
    s.own_kinematics
        .get_mut(&UnitId(1))
        .unwrap()
        .realized_velocity = Some(Point2::new(0., 0.));
    assert_eq!(
        qualify(&GeometryInput {
            snapshot: &s,
            authority: &a,
            source_token: a.token,
            eligible_members: &[UnitId(2)],
            protected_asset: None
        }),
        Err(DeliveryError(DeliveryReason::MovementFactsUnknown))
    );
}
#[test]
fn qualifies_exact_waypoints_and_rejects_defaulted_constraint_authority() {
    let (s, mut a) = fixture();
    let input = GeometryInput {
        snapshot: &s,
        authority: &a,
        source_token: a.token,
        eligible_members: &[UnitId(2)],
        protected_asset: None,
    };
    let q = qualify(&input).unwrap();
    assert_eq!(q.candidate.anchor, s.units[1].position);
    assert_eq!(q.candidate.waypoints.last(), Some(&q.candidate.rendezvous));
    a.constraints_validated.validated = Fact::unknown(vec![DeliveryReason::ConstraintUnknown]);
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::ConstraintUnknown))
    );
}

#[test]
fn an_actual_height_dependent_firing_station_guard_remains_unsupported() {
    let (s, mut authority) = fixture();
    authority.guard.height_dependent_station = true;
    assert_eq!(
        qualify(&GeometryInput {
            snapshot: &s,
            authority: &authority,
            source_token: authority.token,
            eligible_members: &[UnitId(2)],
            protected_asset: None
        }),
        Err(DeliveryError(DeliveryReason::GuardUnknown))
    );
    assert_eq!(
        validate_step(&step(&s, &authority)),
        Err(DeliveryError(DeliveryReason::GuardUnknown))
    );
}
#[test]
fn checks_full_chord_static_body_and_current_guard() {
    let (mut s, mut a) = fixture();
    let mut p = profile("structure", 20.0);
    p.role = UnitRole::Structure;
    p.combat.static_footprint =
        Some(static_footprint::StaticFootprint::from_catalog_cells(2, 2).unwrap());
    s.profiles.insert("structure".into(), p);
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: "structure".into(),
        position: Point2 { x: 144.0, z: 32.0 },
        health: 100.0,
        max_health: 100.0,
        active: true,
        role: UnitRole::Structure,
        range: 0.0,
        speed: 0.0,
    });
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
    s.units.pop();
    a.guard.fixed = true;
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::AuthorityInvalid))
    );
}
#[test]
fn current_threat_and_uncertainty_invalidate_chord_without_review_cadence() {
    let (mut s, a) = fixture();
    s.profiles.insert("enemy".into(), profile("enemy", 4.0));
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2 { x: 144.0, z: 32.0 },
        identity: Some("enemy".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::KnownThreatIntersection))
    );
    s.contacts[0].identity = None;
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::RouteThreatUnknown))
    );
    s.contacts[0].position.z = 400.0;
    assert!(matches!(
        validate_step(&step(&s, &a)).unwrap().exposure,
        Fact::Unknown(_)
    ));
}
#[test]
fn assembly_or_arriving_unit_cannot_supply_its_own_anchor() {
    let (s, a) = fixture();
    assert_eq!(
        qualify(&GeometryInput {
            snapshot: &s,
            authority: &a,
            source_token: a.token,
            eligible_members: &[UnitId(1)],
            protected_asset: None
        }),
        Err(DeliveryError(DeliveryReason::AuthorityInvalid))
    );
    assert_eq!(
        qualify(&GeometryInput {
            snapshot: &s,
            authority: &a,
            source_token: a.token,
            eligible_members: &[],
            protected_asset: None
        }),
        Err(DeliveryError(DeliveryReason::NoObservableAnchor))
    );
}
#[test]
fn nondamaging_disclosed_enemy_structure_remains_a_physical_body() {
    let (mut s, a) = fixture();
    let mut p = profile("enemy_static", 20.0);
    p.role = UnitRole::Structure;
    p.combat.static_footprint =
        Some(static_footprint::StaticFootprint::from_catalog_cells(2, 2).unwrap());
    p.damage = 0.0;
    s.profiles.insert("enemy_static".into(), p);
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2 { x: 144.0, z: 32.0 },
        identity: Some("enemy_static".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
}
#[test]
fn unsupported_height_station_guard_is_explicit_unknown() {
    let (s, mut a) = fixture();
    a.guard.height_dependent_station = true;
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::GuardUnknown))
    );
}
#[test]
fn holdback_uses_full_unknown_health_cost_and_does_not_drop_unknown_relevant_contact() {
    let (mut s, a) = fixture();
    s.profiles.insert("enemy".into(), profile("enemy", 4.0));
    s.contacts.push(Contact {
        id: UnitId(99),
        position: Point2 { x: 144.0, z: 32.0 },
        identity: Some("enemy".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.0,
        position_error: 0.0,
    });
    let defenses = vec![ProtectedDefense {
        binding: a.binding.clone(),
        objective: Region {
            center: s.units[1].position,
            radius: 128.0,
        },
    }];
    let h = holdback_view(&s, &defenses, &[UnitId(1)]).unwrap();
    assert_eq!(h.protected_value, Fact::Known(50.0));
    s.contacts[0].identity = None;
    let h = holdback_view(&s, &defenses, &[UnitId(1)]).unwrap();
    assert!(matches!(h.protected_value, Fact::Unknown(_)));
}

#[test]
fn absent_or_unknown_public_inventory_cannot_qualify_delivery() {
    let (mut s, a) = fixture();
    for inventory in [
        None,
        Some(Arc::new(static_blockers::StaticBlockerInventory::unknown(
            s.map_size, "overflow",
        ))),
    ] {
        s.known_static_blockers = inventory;
        assert_eq!(
            validate_step(&step(&s, &a)),
            Err(DeliveryError(DeliveryReason::TerrainUnknown))
        );
        assert!(
            qualify(&GeometryInput {
                snapshot: &s,
                authority: &a,
                source_token: a.token,
                eligible_members: &[UnitId(2)],
                protected_asset: None
            })
            .is_err()
        );
    }
}

#[test]
fn public_blocker_invalidates_current_chord_and_initial_route_detours() {
    let (mut s, a) = fixture();
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        s.map_size,
        vec![static_blockers::PublicBlocker {
            min: Point2::new(128., 0.),
            max: Point2::new(160., 64.),
            blocks_movement: true,
            crushable: true,
        }],
    )));
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
    let q = qualify(&GeometryInput {
        snapshot: &s,
        authority: &a,
        source_token: a.token,
        eligible_members: &[UnitId(2)],
        protected_asset: None,
    })
    .unwrap();
    let mut from = s.units[0].position;
    for to in &q.candidate.waypoints {
        let facts = terrain_choice_facts::measure_path_shapes(
            &s,
            UnitId(1),
            q.candidate.body_radius,
            &[from, *to],
        );
        assert_eq!(facts.admission_clear(), Some(true));
        from = *to;
    }
}

#[test]
fn building_rectangle_and_missing_footprint_are_not_clear_circle_paths() {
    let (mut s, a) = fixture();
    let mut building = profile("lab", 42.);
    building.role = UnitRole::Factory;
    building.combat.static_footprint =
        Some(static_footprint::StaticFootprint::from_catalog_cells(6, 6).unwrap());
    s.profiles.insert("lab".into(), building);
    s.units.push(OwnUnit {
        id: UnitId(3),
        definition: "lab".into(),
        position: Point2::new(144., 81.),
        health: 100.,
        max_health: 100.,
        active: true,
        role: UnitRole::Factory,
        range: 0.,
        speed: 0.,
    });
    // Path z=32 is 49 from the building center: circle42+mover4 clears,
    // but the footprint half-extent48 plus mover4 intersects.
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
    s.profiles.get_mut("lab").unwrap().combat.static_footprint = None;
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::MovementFactsUnknown))
    );
}

#[test]
fn disclosed_enemy_rectangle_uses_orientation_union_and_position_error() {
    let (mut s, a) = fixture();
    let mut factory = profile("enemy-factory", 42.);
    factory.role = UnitRole::Factory;
    factory.damage = 0.;
    factory.combat.static_footprint =
        Some(static_footprint::StaticFootprint::from_catalog_cells(6, 2).unwrap());
    s.profiles.insert("enemy-factory".into(), factory);
    s.contacts.push(Contact {
        id: UnitId(90),
        position: Point2::new(144., 100.),
        identity: Some("enemy-factory".into()),
        health_fraction: None,
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 21.,
    });
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
    s.contacts[0].position_error = 0.;
    assert!(validate_step(&step(&s, &a)).is_ok());
}

#[test]
fn fire_only_public_feature_does_not_block_movement_but_closed_endpoint_does() {
    let (mut s, a) = fixture();
    let feature = static_blockers::PublicBlocker {
        min: Point2::new(252., 28.),
        max: Point2::new(264., 40.),
        blocks_movement: false,
        crushable: false,
    };
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        s.map_size,
        vec![feature],
    )));
    assert!(validate_step(&step(&s, &a)).is_ok());
    s.known_static_blockers = Some(Arc::new(static_blockers::StaticBlockerInventory::known(
        s.map_size,
        vec![static_blockers::PublicBlocker {
            blocks_movement: true,
            ..feature
        }],
    )));
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
}

fn source_static_ghost(s: &mut ActorSnapshot, position: Point2) -> UnitId {
    let mut p = profile("unarmed-memory", 1.);
    p.role = UnitRole::Factory;
    p.speed = 0.;
    p.range = 0.;
    p.damage = 0.;
    p.combat.nominal_dps = 0.;
    p.combat.immutable_unarmed_static = true;
    p.combat.static_footprint = static_footprint::StaticFootprint::from_catalog_cells(2, 6);
    s.profiles.insert(p.name.clone(), p);
    let id = UnitId(99);
    s.contacts.push(Contact {
        id,
        identity: Some("unarmed-memory".into()),
        position,
        health_fraction: None,
        visibility: Visibility::Ghost,
        age_seconds: 7.,
        position_error: 0.,
    });
    id
}
#[test]
fn certified_unarmed_ghost_is_not_an_unknown_shooter_but_keeps_its_body() {
    let (mut s, a) = fixture();
    source_static_ghost(&mut s, Point2::new(440., 440.));
    assert_eq!(
        validate_step(&step(&s, &a)).unwrap().exposure,
        Fact::Known(false),
        "distant empty-weapon immutable static ghost must not invent a shooter"
    );
    // This chord misses the nominal radius1 circle but crosses the source
    // rectangle's cardinal union. Last-known static geometry remains binding.
    s.contacts[0].position = Point2::new(160., 60.);
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::TerrainInvalid))
    );
}
#[test]
fn ghost_shape_unknown_and_uncertified_or_armed_ghosts_still_refuse() {
    let (mut s, a) = fixture();
    source_static_ghost(&mut s, Point2::new(440., 440.));
    let mut legacy = s.clone();
    legacy
        .profiles
        .get_mut("unarmed-memory")
        .unwrap()
        .combat
        .immutable_unarmed_static = false;
    assert!(
        matches!(
            validate_step(&step(&legacy, &a)).unwrap().exposure,
            Fact::Unknown(_)
        ),
        "legacy/full-BAR uncertainty stays unknown"
    );
    let mut armed = s.clone();
    armed.profiles.get_mut("unarmed-memory").unwrap().damage = 1.;
    assert!(matches!(
        validate_step(&step(&armed, &a)).unwrap().exposure,
        Fact::Unknown(_)
    ));
    let mut remembered = s.clone();
    remembered.contacts[0].visibility = Visibility::Remembered;
    assert!(
        matches!(
            validate_step(&step(&remembered, &a)).unwrap().exposure,
            Fact::Unknown(_)
        ),
        "ordinary memory is not a pinned static Ghost"
    );
    s.profiles
        .get_mut("unarmed-memory")
        .unwrap()
        .combat
        .static_footprint = None;
    assert_eq!(
        validate_step(&step(&s, &a)),
        Err(DeliveryError(DeliveryReason::MovementFactsUnknown))
    );
}
#[test]
fn certified_ghost_does_not_hide_unknown_new_contacts() {
    let (mut s, a) = fixture();
    source_static_ghost(&mut s, Point2::new(440., 440.));
    s.contacts.push(Contact {
        id: UnitId(100),
        identity: None,
        position: Point2::new(100., 32.),
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 32.,
    });
    assert!(validate_step(&step(&s, &a)).is_err());
}
