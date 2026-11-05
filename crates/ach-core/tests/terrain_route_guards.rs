use ach_core::{Point2, terrain_route_guards::RouteMovementGuard};

fn p(x: f32, z: f32) -> Point2 {
    Point2::new(x, z)
}

#[test]
fn defend_leash_rejects_a_wall_detour_outside_256() {
    let guard = RouteMovementGuard {
        movement_limit: Some((p(0., 0.), 256.)),
        ..Default::default()
    };
    assert!(!guard.allows_path(p(100., 0.), &[p(100., 300.), p(200., 0.)]));
    assert!(guard.allows_path(p(100., 0.), &[p(100., 100.), p(200., 0.)]));
}

#[test]
fn every_segment_respects_minimum_range_even_with_legal_endpoints() {
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(p(0., 0.), 10.)],
        ..Default::default()
    };
    assert!(!guard.allows_path(p(-20., 0.), &[p(-20., 20.), p(20., -20.)]));
    assert!(guard.allows_path(p(-20., 0.), &[p(-20., 20.), p(20., 20.)]));
}

#[test]
fn exclusion_escape_uses_original_origin_on_every_segment() {
    let guard = RouteMovementGuard {
        minimum_ranges: vec![(p(0., 0.), 10.)],
        ..Default::default()
    };
    assert!(guard.allows_path(p(5., 0.), &[p(7., 0.), p(12., 0.)]));
    assert!(!guard.allows_path(p(5., 0.), &[p(12., 0.), p(-12., 0.)]));
    assert!(!guard.allows_path(p(5., 0.), &[p(4., 0.), p(12., 0.)]));
}

#[test]
fn outer_rings_relax_only_to_original_origin() {
    for guard in [
        RouteMovementGuard {
            movement_limit: Some((p(0., 0.), 10.)),
            ..Default::default()
        },
        RouteMovementGuard {
            maximum_distance: Some((p(0., 0.), 10.)),
            ..Default::default()
        },
    ] {
        assert!(guard.allows_path(p(12., 0.), &[p(11., 0.), p(9., 0.)]));
        assert!(!guard.allows_path(p(12., 0.), &[p(11., 0.), p(13., 0.)]));
        assert!(!guard.allows_path(p(5., 0.), &[p(11., 0.), p(8., 0.)]));
    }
}

#[test]
fn forward_limit_uses_original_start_projection() {
    let guard = RouteMovementGuard {
        forward_limit: Some((p(0., 0.), p(10., 0.))),
        ..Default::default()
    };
    assert!(guard.allows_path(p(2., 0.), &[p(1., 10.), p(2., 20.)]));
    assert!(!guard.allows_path(p(2., 0.), &[p(1., 10.), p(3., 20.)]));
    assert!(!guard.allows_path(p(-2., 0.), &[p(1., 0.)]));
}

#[test]
fn fixed_units_cannot_move() {
    let guard = RouteMovementGuard {
        fixed: true,
        ..Default::default()
    };
    assert!(guard.allows_path(p(1., 1.), &[p(1., 1.)]));
    assert!(!guard.allows_path(p(1., 1.), &[p(1.01, 1.)]));
}

#[test]
fn invalid_geometry_and_caps_fail_closed_even_on_empty_paths() {
    let origin = p(1., 1.);
    for cap in [-1., f32::NAN, f32::INFINITY] {
        for guard in [
            RouteMovementGuard {
                movement_limit: Some((origin, cap)),
                ..Default::default()
            },
            RouteMovementGuard {
                maximum_distance: Some((origin, cap)),
                ..Default::default()
            },
            RouteMovementGuard {
                minimum_ranges: vec![(origin, cap)],
                ..Default::default()
            },
        ] {
            assert!(!guard.allows_path(origin, &[]));
        }
    }
    for bad in [p(f32::NAN, 0.), p(0., f32::INFINITY)] {
        assert!(!RouteMovementGuard::default().allows_path(bad, &[]));
        assert!(!RouteMovementGuard::default().allows_path(origin, &[bad]));
        let guard = RouteMovementGuard {
            forward_limit: Some((origin, bad)),
            ..Default::default()
        };
        assert!(!guard.allows_path(origin, &[]));
        let guard = RouteMovementGuard {
            minimum_ranges: vec![(bad, 1.)],
            ..Default::default()
        };
        assert!(!guard.allows_path(origin, &[]));
    }
}
