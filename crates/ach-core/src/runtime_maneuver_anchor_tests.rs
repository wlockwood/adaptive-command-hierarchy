use super::*;
fn cases() -> serde_json::Value {
    serde_json::from_str(include_str!("../tests/fixtures/maneuver-role-v2.json")).unwrap()
}
fn config(
    on: bool,
    fire: Option<&str>,
) -> (ActorSnapshot, crate::team::TeamConfig, serde_json::Value) {
    let c = cases()
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["family"] == "access" && c["arm"] == "station")
        .unwrap()
        .clone();
    let s: ActorSnapshot = serde_json::from_value(c["snapshot"].clone()).unwrap();
    let mut team = c["team"].clone();
    if on {
        team["platoons"][0]["settings"]["raid_maneuver_anchor"] =
            serde_json::json!("observed_objective");
    }
    if let Some(fire) = fire {
        team["platoons"][0]["settings"]["shared_fire_target"] = serde_json::json!(fire);
    }
    (
        s,
        serde_json::from_value(team).unwrap(),
        c["expected_step"].clone(),
    )
}
fn positioning(step: &crate::team::TeamStep) -> serde_json::Value {
    serde_json::from_str(
        &step.decision.platoons[0]
            .decision
            .events
            .iter()
            .find(|e| e.event == "combat_positioning")
            .unwrap()
            .detail,
    )
    .unwrap()
}
#[test]
fn maneuver_anchor_actual_v2_default_control_is_exact() {
    let (s, c, expected) = config(false, None);
    let step = crate::team::TeamRuntime::new(c)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    assert_eq!(
        step.decision.platoons[0]
            .decision
            .mission
            .as_ref()
            .unwrap()
            .success,
        SuccessCondition::Destroy {
            target: UnitId(4294967298)
        }
    );
    assert_eq!(serde_json::to_value(&step).unwrap(), expected);
    assert_eq!(positioning(&step)["focus"], 4294967300u64);
}
#[test]
fn maneuver_anchor_config_is_explicit_and_not_silently_ignored() {
    let (_, team, _) = config(true, None);
    let wire = serde_json::to_value(&team).unwrap();
    assert_eq!(
        wire["platoons"][0]["settings"]["raid_maneuver_anchor"],
        "observed_objective"
    );
    let (_, team, _) = config(false, None);
    assert!(
        serde_json::to_value(team).unwrap()["platoons"][0]["settings"]
            .get("raid_maneuver_anchor")
            .is_none()
    );
}
#[test]
fn maneuver_anchor_actual_v2_keeps_fire_focus_and_discloses_primary_geometry() {
    let (s, c, _) = config(true, None);
    let step = crate::team::TeamRuntime::new(c)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let report = positioning(&step);
    assert_eq!(report["focus"], 4294967300u64);
    assert_eq!(
        report["maneuver_anchor"]["objective"], 4294967298u64,
        "original Corcan must be the explicit separate geometry reference"
    );
    assert_eq!(report["maneuver_anchor"]["combat_focus"], 4294967300u64);
    assert_eq!(
        step.decision.platoons[0]
            .decision
            .mission
            .as_ref()
            .unwrap()
            .success,
        SuccessCondition::Destroy {
            target: UnitId(4294967298)
        }
    );
}

#[test]
fn maneuver_anchor_frozen_v2_crest_stays_invalid_for_initial_primary() {
    let (s, c, _) = config(true, None);
    assert!(
        Point2::new(768., 640.).distance(
            s.contacts
                .iter()
                .find(|c| c.id == UnitId(4294967298))
                .unwrap()
                .position
        ) < 850. * 0.75
    );
    let step = crate::team::TeamRuntime::new(c)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    assert!(!step.commands.iter().any(|p|matches!(p.command,CoreCommand::CombatIntent{unit:UnitId(4294967296),destination:Some(p),..}if p==Point2::new(768.,640.))));
    let r = positioning(&step);
    assert_eq!(r["maneuver_anchor"]["applied"], false);
    assert_eq!(r["maneuver_anchor"]["reason"], "incompatible_full_group");
}
#[test]
fn maneuver_anchor_phase_and_fire_eligibility_report_are_not_reanchored() {
    let (s, off, _) = config(false, None);
    let (_, on, _) = config(true, None);
    let a = crate::team::TeamRuntime::new(off)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let z = crate::team::TeamRuntime::new(on)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let a = positioning(&a);
    let z = positioning(&z);
    for k in [
        "focus",
        "phase",
        "enemy_to_own_power",
        "minimum_spacing",
        "objective_conflict",
        "height_range_unknown",
    ] {
        assert_eq!(
            a.get(k),
            z.get(k),
            "fire/eligibility semantics changed: {k}"
        );
    }
}
#[test]
fn maneuver_anchor_public_terrain_mode_is_rejected() {
    let (_, mut c, _) = config(true, None);
    c.platoons[0].settings.terrain_positioning = TerrainPositioning::TacticalHighGround;
    assert!(crate::team::TeamRuntime::new(c).is_err());
}
#[test]
fn maneuver_anchor_height_envelope_falls_back_with_typed_reason() {
    let (mut s, c, _) = config(true, None);
    s.profiles
        .get_mut("legsrail")
        .unwrap()
        .combat
        .range_envelope = Some(crate::range_envelope::PrimaryRangeEnvelope {
        version: 1,
        ballistic: false,
        nominal_range: 850.,
        mount_height: 0.,
        height_mod: 1.,
        cylinder_targeting: 0.,
        projectile_speed: 0.,
        projectile_gravity: 0.,
        height_boost_factor: 1.,
    });
    let step = crate::team::TeamRuntime::new(c)
        .unwrap()
        .step(&s, &Default::default())
        .unwrap();
    let report = positioning(&step);
    assert_eq!(
        report["maneuver_anchor"]["reason"],
        "unsupported_height_envelope"
    );
    assert_eq!(report["maneuver_anchor"]["applied"], false);
}

#[test]
fn maneuver_anchor_all_twelve_retained_default_source_controls_are_exact() {
    for bytes in [
        include_str!("../tests/fixtures/maneuver-role-v1.json"),
        include_str!("../tests/fixtures/maneuver-role-v2.json"),
    ] {
        let data: serde_json::Value = serde_json::from_str(bytes).unwrap();
        for c in data.as_array().unwrap() {
            let s: ActorSnapshot = serde_json::from_value(c["snapshot"].clone()).unwrap();
            let team = serde_json::from_value(c["team"].clone()).unwrap();
            let step = crate::team::TeamRuntime::new(team)
                .unwrap()
                .step(&s, &Default::default())
                .unwrap();
            assert_eq!(
                serde_json::to_value(step).unwrap(),
                c["expected_step"],
                "retained {}/{}",
                c["family"],
                c["arm"]
            );
        }
    }
}
fn fire_requests(step: &crate::team::TeamStep) -> Vec<(UnitId, Option<UnitId>)> {
    step.commands
        .iter()
        .filter_map(|p| match p.command {
            CoreCommand::SetFireTarget { unit, target } => Some((unit, target)),
            _ => None,
        })
        .collect()
}
#[test]
fn maneuver_anchor_actual_shared_fire_on_and_off_keep_current_combat_semantics() {
    for fire in ["off", "current_combat_focus", "mission_target_first"] {
        let (s, c, _) = config(false, Some(fire));
        let (_, z, _) = config(true, Some(fire));
        let ordinary = crate::team::TeamRuntime::new(c)
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        let anchored = crate::team::TeamRuntime::new(z)
            .unwrap()
            .step(&s, &Default::default())
            .unwrap();
        assert_eq!(
            fire_requests(&ordinary),
            fire_requests(&anchored),
            "fire channel changed: {fire}"
        );
        if fire == "off" {
            assert!(fire_requests(&anchored).is_empty());
        } else {
            assert_eq!(
                fire_requests(&anchored),
                vec![(
                    UnitId(4294967296),
                    Some(UnitId(if fire == "current_combat_focus" {
                        4294967300
                    } else {
                        4294967298
                    }))
                )]
            );
        }
    }
}
#[test]
fn maneuver_anchor_no_visible_primary_keeps_real_ordinary_fire_and_clears_anchor() {
    for visibility in [
        None,
        Some(Visibility::Radar),
        Some(Visibility::Ghost),
        Some(Visibility::Remembered),
    ] {
        let (mut s, c, _) = config(true, Some("current_combat_focus"));
        let mut runtime = crate::team::TeamRuntime::new(c).unwrap();
        let first = runtime.step(&s, &Default::default()).unwrap();
        assert_eq!(positioning(&first)["focus"], 4294967300u64);
        s.tick = Tick(15);
        if let Some(v) = visibility {
            s.contacts
                .iter_mut()
                .find(|c| c.id == UnitId(4294967298))
                .unwrap()
                .visibility = v;
        } else {
            s.contacts.retain(|c| c.id != UnitId(4294967298));
        }
        let step = runtime.step(&s, &Default::default()).unwrap();
        let report = positioning(&step);
        assert_eq!(report["focus"], 4294967300u64);
        assert_eq!(
            report["maneuver_anchor"]["objective"],
            serde_json::Value::Null
        );
        assert_eq!(report["maneuver_anchor"]["applied"], false);
        assert!(
            fire_requests(&step)
                .iter()
                .all(|(u, t)| *u == UnitId(4294967296) && *t == Some(UnitId(4294967300)))
        );
    }
}
#[test]
fn maneuver_anchor_guard_uses_original_origin_for_both_target_disks_and_minima() {
    let (s, _, _) = config(false, None);
    let r = crate::formation_slots::SlotRequest {
        unit: UnitId(4294967296),
        preferred: Point2::new(650., 768.),
        radius: 22.5,
        boundary_margin: 32.,
        firing_limit: Some((Point2::new(1264., 768.), 833.)),
        minimum_firing_distance: 637.5,
        exclusion_zones: vec![(Point2::new(992., 1344.), 637.5)],
        movement_limit: Some((Point2::new(992., 1344.), 761.)),
        path_start: Some(Point2::new(576., 768.)),
        fixed: false,
        forward_limit: None,
        allow_annulus_recovery: false,
    };
    let guard = crate::terrain_route_guards::RouteMovementGuard::from_slot_request(&r, &s);
    let start = Point2::new(576., 768.);
    assert!(guard.allows_path(start, &[start, Point2::new(600., 768.)]));
    assert!(
        !guard.allows_path(start, &[start, Point2::new(768., 640.)]),
        "primary inner band cannot be dropped"
    );
    assert!(
        !guard.allows_path(start, &[start, Point2::new(576., 400.)]),
        "secondary outer disk cannot be dropped"
    );
    assert!(
        !guard.allows_path(start, &[start, Point2::new(800., 1000.)]),
        "secondary inner band cannot be dropped"
    );
}

#[path = "runtime_objective_tempo_tests.rs"]
mod objective_tempo_tests;
