use ach_core::{CoreError, MissionKind, Point2, policy::DensePolicy, terrain_route_policy::*};

fn candidate() -> RouteCandidateFacts {
    RouteCandidateFacts {
        length: 50.0,
        threat_cost: 0.0,
        maximum_elevation: Some(12.0),
        minimum_width: Some(8.0),
        waypoints: 2,
    }
}

fn input<'a>(route: &'a RouteCandidateFacts) -> RoutePolicyInput<'a> {
    RoutePolicyInput {
        mission: MissionKind::Raid,
        speed: 5.0,
        radius: 2.0,
        remaining_ticks: 600,
        map_size: Point2::new(60.0, 80.0),
        start_elevation: Some(12.0),
        known_threats: 0,
        unknown_threats: 0,
        shortest: Some(route),
        safer: Some(route),
    }
}

fn value(features: &RouteFeatures, name: &str) -> f32 {
    features.inputs[INPUT_NAMES.iter().position(|item| *item == name).unwrap()]
}

#[test]
fn equal_logits_choose_shortest_and_masked_shortest_cannot_win() {
    let route = candidate();
    let model = zeroed_route_model(0).unwrap();
    let mut facts = route_features(&input(&route)).unwrap();
    assert_eq!(select_route(&model, &facts).unwrap(), Some(0));
    facts.action_mask[0] = false;
    assert_eq!(select_route(&model, &facts).unwrap(), Some(1));
    facts.action_mask[1] = false;
    assert_eq!(select_route(&model, &facts).unwrap(), None);
}

#[test]
fn missing_evidence_is_distinct_from_known_zero_and_features_round_trip() {
    let route = candidate();
    let known = route_features(&input(&route)).unwrap();
    let unknown_route = RouteCandidateFacts {
        maximum_elevation: None,
        minimum_width: None,
        ..route
    };
    let mut unknown_input = input(&unknown_route);
    unknown_input.unknown_threats = 1;
    let unknown = route_features(&unknown_input).unwrap();
    assert_eq!(value(&known, "shortest_elevation_delta_map_fraction"), 0.0);
    assert_eq!(
        value(&unknown, "shortest_elevation_delta_map_fraction"),
        1.0
    );
    assert_eq!(value(&unknown, "shortest_elevation_known"), 0.0);
    assert_eq!(value(&known, "shortest_threat_exposure_complete"), 1.0);
    assert_eq!(value(&unknown, "shortest_threat_exposure_complete"), 0.0);
    assert_eq!(value(&unknown, "shortest_width_known"), 0.0);
    let json = serde_json::to_string(&unknown).unwrap();
    assert_eq!(
        serde_json::from_str::<RouteFeatures>(&json).unwrap(),
        unknown
    );
}

#[test]
fn candidate_distance_and_eta_use_map_and_deadline_and_all_values_are_bounded() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    assert_eq!(value(&features, "shortest_length_map_fraction"), 0.5);
    assert_eq!(value(&features, "shortest_eta_deadline_fraction"), 0.5);
    assert_eq!(features.action_mask, [true, true]);
    assert!(
        features
            .inputs
            .iter()
            .all(|v| v.is_finite() && (-1.0..=1.0).contains(v))
    );
    let mut absent = input(&route);
    absent.shortest = None;
    absent.safer = None;
    let features = route_features(&absent).unwrap();
    assert_eq!(features.action_mask, [false, false]);
    assert_eq!(
        select_route(&zeroed_route_model(4).unwrap(), &features).unwrap(),
        None
    );
}

#[test]
fn impossible_body_deadline_and_stationary_candidates_are_masked() {
    let route = candidate();
    let mut facts = input(&route);
    facts.radius = 5.0;
    assert_eq!(route_features(&facts).unwrap().action_mask, [false, false]);
    facts.radius = 2.0;
    facts.remaining_ticks = 299;
    assert_eq!(route_features(&facts).unwrap().action_mask, [false, false]);
    facts.remaining_ticks = 600;
    facts.speed = 0.0;
    assert_eq!(route_features(&facts).unwrap().action_mask, [false, false]);
}

#[test]
fn invalid_geometry_and_unbounded_waypoint_counts_are_rejected() {
    for length in [-1.0, f64::NAN, f64::INFINITY] {
        let route = RouteCandidateFacts {
            length,
            ..candidate()
        };
        assert_eq!(route_features(&input(&route)), Err(CoreError::InvalidInput));
    }
    for route in [
        RouteCandidateFacts {
            threat_cost: -1.0,
            ..candidate()
        },
        RouteCandidateFacts {
            maximum_elevation: Some(f32::NAN),
            ..candidate()
        },
        RouteCandidateFacts {
            minimum_width: Some(-1.0),
            ..candidate()
        },
        RouteCandidateFacts {
            waypoints: usize::MAX,
            ..candidate()
        },
    ] {
        assert_eq!(route_features(&input(&route)), Err(CoreError::InvalidInput));
    }
    let route = candidate();
    let mut facts = input(&route);
    facts.map_size.x = 0.0;
    assert_eq!(route_features(&facts), Err(CoreError::InvalidInput));
}

#[test]
fn schema_order_and_forged_features_are_checked_even_when_all_actions_masked() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    let model = zeroed_route_model(0).unwrap();
    let mut reordered = model.clone();
    reordered.input_names.swap(0, 1);
    assert_eq!(
        validate_route_model(&reordered),
        Err(CoreError::InvalidInput)
    );
    reordered = model.clone();
    reordered.action_names.reverse();
    assert_eq!(
        validate_route_model(&reordered),
        Err(CoreError::InvalidInput)
    );
    let platoon = DensePolicy::zeroed(
        "ach-platoon-features-v1",
        model.input_names.clone(),
        model.action_names.clone(),
        0,
    )
    .unwrap();
    assert_eq!(
        validate_route_model(&platoon),
        Err(CoreError::UnsupportedSchema)
    );
    let mut forged = features.clone();
    forged.schema_version = 2;
    forged.action_mask = [false; 2];
    assert_eq!(
        select_route(&model, &forged),
        Err(CoreError::UnsupportedSchema)
    );
    forged = features;
    forged.inputs[0] = f32::NAN;
    assert_eq!(select_route(&model, &forged), Err(CoreError::InvalidInput));
}

#[test]
fn masked_logit_overflow_does_not_disable_the_legal_route() {
    let route = candidate();
    let mut features = route_features(&input(&route)).unwrap();
    features.action_mask = [false, true];
    let mut model = zeroed_route_model(0).unwrap();
    // The disabled action's row would overflow if it were evaluated.
    model.parameters[..INPUT_NAMES.len() + 1].fill(f32::MAX);
    assert_eq!(select_route(&model, &features).unwrap(), Some(1));
}

fn biased_model(first: f32, second: f32) -> DensePolicy {
    let mut model = zeroed_route_model(0).unwrap();
    model.parameters[0] = first;
    model.parameters[INPUT_NAMES.len() + 1] = second;
    model
}

#[test]
fn sampled_route_uses_two_masked_probabilities_and_half_open_draw_boundaries() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    let model = zeroed_route_model(0).unwrap();
    for (draw, expected) in [(0.0, 0), (0.499, 0), (0.5, 1), (1.0 - f64::EPSILON, 1)] {
        let decision = sample_route(&model, &features, 1.0, draw).unwrap();
        assert_eq!(decision.schema_version, 1);
        assert_eq!(decision.temperature, 1.0);
        assert_eq!(decision.mask, [true, true]);
        assert_eq!(decision.action, Some(expected));
        assert_eq!(decision.probabilities, [0.5, 0.5]);
        assert_eq!(decision.log_probability, Some(0.5_f64.ln()));
        assert_eq!(
            sample_route(&model, &features, 1.0, draw).unwrap(),
            decision
        );
    }
    assert_eq!(select_route(&model, &features).unwrap(), Some(0));
    let biased = biased_model(0.0, 9.0_f32.ln());
    let decision = sample_route(&biased, &features, 2.0, 0.5).unwrap();
    assert!((decision.probabilities[1] - 0.75).abs() < 1e-7);
    assert_eq!(decision.action, Some(1));
    assert_eq!(
        decision.log_probability,
        Some(decision.probabilities[1].ln())
    );
}

#[test]
fn sampled_route_keeps_the_existing_f32_forward_instead_of_the_generic_f64_forward() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    let mut model = biased_model(100_000_000.0, 0.5);
    model.parameters[1 + 4] = 1.0;
    model.parameters[1 + 11] = -100_000_000.0;
    // Ordered f32 accumulation loses the +1 before cancellation: logits [0,0.5].
    // Replacing it with generic f64 accumulation produces [1,0.5] and flips greedy.
    assert_eq!(select_route(&model, &features).unwrap(), Some(1));
    let decision = sample_route(&model, &features, 1.0, 0.5).unwrap();
    assert!((decision.probabilities[1] - 1.0 / (1.0 + (-0.5_f64).exp())).abs() < 1e-12);
    assert_eq!(decision.action, Some(1));
}

#[test]
fn sampled_route_preserves_forced_empty_and_disabled_overflow_contracts() {
    let route = candidate();
    let mut features = route_features(&input(&route)).unwrap();
    let mut model = zeroed_route_model(0).unwrap();
    model.parameters[..INPUT_NAMES.len() + 1].fill(f32::MAX);
    features.action_mask = [false, true];
    let forced = sample_route(&model, &features, f64::from_bits(1), 0.0).unwrap();
    assert_eq!(forced.action, Some(1));
    assert_eq!(forced.probabilities, [0.0, 1.0]);
    assert_eq!(forced.log_probability, Some(0.0));
    assert_eq!(select_route(&model, &features).unwrap(), Some(1));
    features.action_mask = [false, false];
    let empty = sample_route(&model, &features, 1.0, 0.75).unwrap();
    assert_eq!(empty.action, None);
    assert_eq!(empty.probabilities, [0.0, 0.0]);
    assert_eq!(empty.log_probability, None);
    for decision in [&forced, &empty] {
        let bytes = serde_json::to_vec(decision).unwrap();
        assert_eq!(
            serde_json::from_slice::<SampledRouteDecision>(&bytes).unwrap(),
            *decision
        );
    }
    features.inputs[0] = f32::NAN;
    assert_eq!(
        sample_route(&model, &features, 1.0, 0.0),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn sampled_route_handles_extreme_finite_logits_and_temperatures_without_nan_or_zero_mass_choice() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    for temperature in [f64::from_bits(1), f64::MIN_POSITIVE, 1.0, f64::MAX] {
        let equal = sample_route(
            &biased_model(f32::MAX, f32::MAX),
            &features,
            temperature,
            0.5,
        )
        .unwrap();
        assert_eq!(equal.probabilities, [0.5, 0.5]);
        for (first, second) in [(f32::MAX, -f32::MAX), (-f32::MAX, f32::MAX)] {
            for draw in [0.0, 0.5, 1.0 - f64::EPSILON] {
                let decision =
                    sample_route(&biased_model(first, second), &features, temperature, draw)
                        .unwrap();
                assert!(
                    decision
                        .probabilities
                        .iter()
                        .all(|p| p.is_finite() && *p >= 0.0 && *p <= 1.0)
                );
                assert!((decision.probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-12);
                assert!(decision.probabilities[decision.action.unwrap()] > 0.0);
                assert!(decision.log_probability.unwrap().is_finite());
            }
        }
    }
    let mut overflow = zeroed_route_model(0).unwrap();
    overflow.parameters[..INPUT_NAMES.len() + 1].fill(f32::MAX);
    assert_eq!(
        sample_route(&overflow, &features, 1.0, 0.5),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn sampled_route_rejects_invalid_draw_temperature_features_and_model_family() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    let model = zeroed_route_model(0).unwrap();
    for temperature in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            sample_route(&model, &features, temperature, 0.0),
            Err(CoreError::InvalidInput)
        );
    }
    for draw in [-1.0, 1.0, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            sample_route(&model, &features, 1.0, draw),
            Err(CoreError::InvalidInput)
        );
    }
    let mut wrong = model.clone();
    wrong.feature_schema = "ach-platoon-features-v1".into();
    assert_eq!(
        sample_route(&wrong, &features, 1.0, 0.0),
        Err(CoreError::UnsupportedSchema)
    );
    wrong = model.clone();
    wrong.action_names.reverse();
    assert_eq!(
        sample_route(&wrong, &features, 1.0, 0.0),
        Err(CoreError::InvalidInput)
    );
    let mut forged = features.clone();
    forged.inputs.pop();
    assert_eq!(
        sample_route(&model, &forged, 1.0, 0.0),
        Err(CoreError::InvalidInput)
    );
    forged = features.clone();
    forged.schema_version = 2;
    assert_eq!(
        sample_route(&model, &forged, 1.0, 0.0),
        Err(CoreError::UnsupportedSchema)
    );
    forged = features.clone();
    forged.inputs[11] = 0.0;
    assert_eq!(
        sample_route(&model, &forged, 1.0, 0.0),
        Err(CoreError::InvalidInput)
    );
}

#[test]
fn sampled_route_decisions_round_trip_and_reject_forged_or_nonfinite_serde_values() {
    let route = candidate();
    let features = route_features(&input(&route)).unwrap();
    let decision = sample_route(&zeroed_route_model(2).unwrap(), &features, 1.0, 0.75).unwrap();
    let bytes = serde_json::to_vec(&decision).unwrap();
    assert_eq!(
        serde_json::from_slice::<SampledRouteDecision>(&bytes).unwrap(),
        decision
    );
    let original = serde_json::to_value(&decision).unwrap();
    for (field, value) in [
        ("schema_version", serde_json::json!(2)),
        ("temperature", serde_json::json!(0)),
        ("mask", serde_json::json!([false, false])),
        ("probabilities", serde_json::json!([0.5, 0.4])),
        ("probabilities", serde_json::json!([-0.5, 1.5])),
        ("action", serde_json::json!(2)),
        ("action", serde_json::Value::Null),
        ("log_probability", serde_json::json!(0.0)),
        ("log_probability", serde_json::Value::Null),
        ("extra", serde_json::json!(true)),
    ] {
        let mut forged = original.clone();
        forged[field] = value;
        assert!(
            serde_json::from_value::<SampledRouteDecision>(forged).is_err(),
            "accepted forged {field}"
        );
    }
    for field in ["temperature", "probabilities", "log_probability"] {
        let mut forged = decision.clone();
        match field {
            "temperature" => forged.temperature = f64::INFINITY,
            "probabilities" => forged.probabilities[0] = f64::NAN,
            _ => forged.log_probability = Some(f64::NEG_INFINITY),
        }
        assert!(
            serde_json::to_vec(&forged).is_err(),
            "serialized nonfinite {field}"
        );
    }
}
