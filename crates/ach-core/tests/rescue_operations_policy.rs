use ach_core::terrain::{ElevationGrid, MovementLayer};
use ach_core::{
    team::{rescue_parent_policy::*, *},
    *,
};

fn fixture(slow_speed: f32) -> (TeamRuntime, ActorSnapshot, RescuePolicyDelegation) {
    let settings: BotConfig = serde_json::from_value(serde_json::json!({
        "mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted",
        "deadline":900,"expires":930,"budget":{"metal":0.,"energy":0.},
        "region":{"center":{"x":512.,"z":512.},"radius":720.},
        "rally":{"x":700.,"z":500.},"arrival_radius":60.
    }))
    .unwrap();
    let arrival = Region {
        center: settings.rally,
        radius: 60.,
    };
    let spec = PlatoonSpec {
        id: PlatoonId(1),
        settings,
        members: vec![UnitId(1), UnitId(2)],
        priority: 1,
        objective_region: arrival,
        assembly_region: arrival,
        desired_combat_value: 405.,
    };
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    for (id, speed, cost) in [
        (1, slow_speed, ResourceAmount::new(135., 2200.)),
        (2, 90., ResourceAmount::new(270., 3100.)),
    ] {
        let name = format!("unit{id}");
        s.profiles.insert(
            name.clone(),
            UnitProfile {
                name: name.clone(),
                health: 100.,
                cost,
                build_time: 1.,
                build_power: 0.,
                speed,
                range: 200.,
                damage: 10.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 8.,
                    nominal_dps: 10.,
                    ..Default::default()
                },
            },
        );
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name,
            position: Point2::new(100. + id as f32 * 40., 500.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            speed,
            range: 200.,
        });
        s.own_movement_classes.insert(UnitId(id), "BOT".into());
    }
    s.known_terrain = Some(std::sync::Arc::new(TerrainKnowledge {
        schema_version: 1,
        map_size: s.map_size,
        heights: ElevationGrid {
            cols: 2,
            rows: 2,
            origin_x: 0.,
            origin_z: 0.,
            step_x: 1024.,
            step_z: 1024.,
            values: vec![0.; 4],
        },
        passability: vec![MovementLayer {
            movement_class: "BOT".into(),
            cols: 16,
            rows: 16,
            cell_size_x: 64.,
            cell_size_z: 64.,
            passable: vec![true; 256],
        }],
        metal_nodes: vec![],
    }));
    s.known_static_blockers = Some(std::sync::Arc::new(
        static_blockers::StaticBlockerInventory::known(s.map_size, vec![]),
    ));
    s.contacts.push(Contact {
        id: UnitId(9),
        position: Point2::new(70., 500.),
        identity: Some("unit1".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
    let delegation=RescuePolicyDelegation {
        source:PlatoonId(1),authorization:AuthorizationId(19),parent:ControllerId(2),
        released:vec![UnitId(2)],abandoned_protected:vec![UnitId(1)],
        child:RescueGroupOrder {platoon:PlatoonId(2),arrival,deadline:Tick(800),expires:Tick(850)},
        residual:RescueGroupOrder {platoon:PlatoonId(3),arrival,deadline:Tick(800),expires:Tick(850)},
        valid_until:Tick(850),review_after_ticks:60,operations_interval:15,
        fallback:UnknownFallback::RetainOriginal,
        priority:NamedSalvagePriority {maximum_abandoned:ResourceAmount::new(135.,2200.),minimum_salvaged:ResourceAmount::new(270.,3100.),
            justification:"Preserve named Warrior when the original artillery arrival becomes impossible; residual still owes original Reach".into()},
        unknown_consent:Some(all_unknown_risk_consent()),
    };
    (
        TeamRuntime::new_withdrawal_rescue(spec, ResourceAmount::new(405., 5300.)).unwrap(),
        s,
        delegation,
    )
}
fn evaluate(
    team: &mut TeamRuntime,
    s: &ActorSnapshot,
    policy: &mut RescueOperationsParent,
) -> RescuePolicyEvaluation {
    team.step(s, &Default::default()).unwrap();
    let evidence = team.rescue_capture(PlatoonId(1), s).unwrap();
    policy.evaluate(&evidence).unwrap().unwrap()
}

#[test]
fn late_escalation_review_never_exceeds_child_authority_and_expired_child_plan_retains_original() {
    for now in [795, 810] {
        let (mut team, mut s, d) = fixture(40.);
        let mut p = RescueOperationsParent::new(d).unwrap();
        assert_eq!(
            evaluate(&mut team, &s, &mut p).decision,
            RescuePolicyDecision::RetainEscort
        );
        s.tick = Tick(now);
        let late = evaluate(&mut team, &s, &mut p);
        assert_eq!(late.decision, RescuePolicyDecision::RetainUnresolved);
        assert!(late.response.is_none());
        assert!(p.is_finished());
        if now < 800 {
            assert!(late.latest_review_tick < Tick(800));
        }
    }
}

#[test]
fn stationary_builder_route_uses_footprint_and_missing_footprint_stays_unknown() {
    for footprint in [
        Some(static_footprint::StaticFootprint {
            cells_x: 6,
            cells_z: 6,
        }),
        None,
    ] {
        let (mut team, mut s, d) = fixture(0.);
        s.profiles.insert(
            "nanostructure".into(),
            UnitProfile {
                name: "nanostructure".into(),
                health: 100.,
                cost: ResourceAmount::new(100., 100.),
                build_time: 1.,
                build_power: 1.,
                speed: 0.,
                range: 0.,
                damage: 0.,
                role: UnitRole::Builder,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 4.,
                    static_footprint: footprint,
                    ..Default::default()
                },
            },
        );
        s.units.push(OwnUnit {
            id: UnitId(3),
            definition: "nanostructure".into(),
            position: Point2::new(400., 520.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Builder,
            speed: 0.,
            range: 0.,
        });
        let mut p = RescueOperationsParent::new(d).unwrap();
        let result = evaluate(&mut team, &s, &mut p);
        let mover = result
            .assessment
            .mobility
            .iter()
            .find(|m| m.unit == UnitId(2))
            .unwrap();
        if footprint.is_some() {
            assert!(
                mover
                    .public_route_length
                    .is_some_and(|length| length > 520.),
                "circle-only straight chord understates the static builder footprint"
            );
        } else {
            assert!(mover.public_route_length.is_none());
            assert_eq!(result.decision, RescuePolicyDecision::Pending);
        }
    }
}

#[test]
fn viable_escort_retained_and_values_are_replacement_not_health_discounted() {
    let (mut team, mut s, d) = fixture(40.);
    s.units[0].health = 5.;
    let mut p = RescueOperationsParent::new(d).unwrap();
    let e = evaluate(&mut team, &s, &mut p);
    assert_eq!(e.decision, RescuePolicyDecision::RetainEscort);
    assert!(e.response.is_none());
    assert_eq!(
        e.assessment.protected_value,
        ResourceAmount::new(135., 2200.)
    );
    assert_eq!(
        e.assessment.released_value,
        ResourceAmount::new(270., 3100.)
    );
    assert_eq!(e.assessment.loss_risk, rescue::LossRisk::Unknown);
    assert_eq!(e.assessment.release_escape, rescue::Escape::Unknown);
}

#[test]
fn impossible_original_and_routed_mobile_named_survivor_produces_executable_release() {
    let (mut team, s, d) = fixture(0.);
    let mut p = RescueOperationsParent::new(d.clone()).unwrap();
    let e = evaluate(&mut team, &s, &mut p);
    assert_eq!(e.decision, RescuePolicyDecision::ReleaseNamed);
    assert!(e.assessment.original_deadline_impossible);
    let evidence = team.rescue_capture(PlatoonId(1), &s).unwrap();
    team.prepare_survivor_release(
        PlatoonId(1),
        &s,
        &evidence,
        e.response.unwrap(),
        d.child,
        d.residual,
    )
    .unwrap()
    .commit();
    assert_eq!(team.rescue_reports()[0].released, vec![UnitId(2)]);
    assert_eq!(
        team.rescue_reports()[0].full_replacement_cap,
        ResourceAmount::new(405., 5300.)
    );
}

#[test]
fn unknown_contact_waits_finite_review_then_uses_explicit_named_unknown_fallback() {
    let (mut team, mut s, mut d) = fixture(0.);
    d.fallback = UnknownFallback::ReleaseNamedWithConsent;
    s.contacts[0] = Contact {
        id: UnitId(9),
        position: Point2::new(70., 500.),
        identity: None,
        health_fraction: None,
        visibility: Visibility::Radar,
        age_seconds: 0.,
        position_error: 50.,
    };
    let mut p = RescueOperationsParent::new(d).unwrap();
    let first = evaluate(&mut team, &s, &mut p);
    assert_eq!(first.decision, RescuePolicyDecision::Pending);
    assert_eq!(first.latest_review_tick, Tick(60));
    s.tick = Tick(60);
    let last = evaluate(&mut team, &s, &mut p);
    assert_eq!(last.decision, RescuePolicyDecision::ReleaseNamed);
    assert!(
        last.assessment
            .unknown
            .contains(&rescue::UnknownFact::PursuerForce)
    );
    assert_eq!(last.assessment.loss_risk, rescue::LossRisk::Unknown);
}

#[test]
fn missing_route_never_turns_unknown_fallback_into_blanket_release_or_indefinite_wait() {
    let (mut team, mut s, mut d) = fixture(0.);
    d.fallback = UnknownFallback::ReleaseNamedWithConsent;
    s.known_terrain = None;
    let mut p = RescueOperationsParent::new(d).unwrap();
    assert_eq!(
        evaluate(&mut team, &s, &mut p).decision,
        RescuePolicyDecision::Pending
    );
    s.tick = Tick(60);
    assert_eq!(
        evaluate(&mut team, &s, &mut p).decision,
        RescuePolicyDecision::RetainUnresolved
    );
    s.tick = Tick(75);
    team.step(&s, &Default::default()).unwrap();
    assert!(
        p.evaluate(&team.rescue_capture(PlatoonId(1), &s).unwrap())
            .unwrap()
            .is_none()
    );
}

#[test]
fn tradeoff_without_matching_explicit_separate_caps_cannot_authorize_release() {
    let (mut team, s, mut d) = fixture(0.);
    d.priority.maximum_abandoned.energy = 2199.;
    let mut p = RescueOperationsParent::new(d).unwrap();
    let e = evaluate(&mut team, &s, &mut p);
    assert_eq!(e.decision, RescuePolicyDecision::RetainUnresolved);
    assert!(e.response.is_none());
}

#[test]
fn missing_consent_wrong_parent_and_stale_evidence_fail_closed() {
    let (mut team, mut s, mut d) = fixture(0.);
    d.unknown_consent = None;
    let mut p = RescueOperationsParent::new(d.clone()).unwrap();
    assert_eq!(
        evaluate(&mut team, &s, &mut p).decision,
        RescuePolicyDecision::RetainUnresolved
    );
    d.parent = ControllerId(999);
    let mut wrong = RescueOperationsParent::new(d).unwrap();
    let e = team.rescue_capture(PlatoonId(1), &s).unwrap();
    assert!(wrong.evaluate(&e).is_err());
    s.tick = Tick(15);
    team.step(&s, &Default::default()).unwrap();
    assert!(
        p.evaluate(&e).unwrap().is_none(),
        "deduplicate old observations rather than refreshing consent"
    );
}

#[test]
fn progressing_retention_keeps_assessing_then_responds_to_later_actual_stall() {
    let (mut team, mut s, d) = fixture(40.);
    let mut p = RescueOperationsParent::new(d).unwrap();
    assert_eq!(
        evaluate(&mut team, &s, &mut p).decision,
        RescuePolicyDecision::RetainEscort
    );
    s.tick = Tick(60);
    s.units[0].position.x += 60.;
    assert_eq!(
        evaluate(&mut team, &s, &mut p).decision,
        RescuePolicyDecision::RetainEscort
    );
    assert!(
        !p.is_finished(),
        "a healthy retain review must not retire the parent before later changes"
    );
    s.tick = Tick(150);
    let last = evaluate(&mut team, &s, &mut p);
    assert!(last.assessment.protected_stalled);
    assert_eq!(last.decision, RescuePolicyDecision::ReleaseNamed);
}

#[test]
fn missing_current_profile_is_pending_unknown_with_one_nonrenewable_review_window() {
    let (mut team, mut s, d) = fixture(40.);
    team.step(&s, &Default::default()).unwrap();
    let baseline = team.rescue_capture(PlatoonId(1), &s).unwrap();
    s.profiles.remove("unit1");
    let mut p = RescueOperationsParent::new(d).unwrap();
    // TeamRuntime's tactical path requires profiles. Exercise the legal
    // assessment boundary with its actual current prefix builder instead of
    // falsely claiming a malformed-profile native host can run tactics.
    let assess = |p: &mut RescueOperationsParent, s: &ActorSnapshot| {
        use ach_core::brains::orderly_withdrawal::{OrderlyWithdrawal, OrderlyWithdrawalMode};
        let observation = OrderlyWithdrawal::default().observe_current(
            baseline.active(),
            s,
            &[UnitId(1), UnitId(2)],
            false,
            OrderlyWithdrawalMode::Escorted,
        );
        let evidence = rescue_evidence::CapturedRescueEvidence::capture_observation(
            baseline.original(),
            baseline.active(),
            s,
            &observation,
            baseline.cohort(),
            Default::default(),
            baseline.expires(),
        )
        .unwrap();
        p.evaluate(&evidence).unwrap().unwrap()
    };
    let first = assess(&mut p, &s);
    assert_eq!(first.decision, RescuePolicyDecision::Pending);
    assert!(
        first
            .assessment
            .unknown
            .contains(&rescue::UnknownFact::OwnProfile)
    );
    assert!(!first.assessment.source_prices_complete);
    assert_eq!(first.latest_review_tick, Tick(60));
    s.tick = Tick(30);
    assert_eq!(assess(&mut p, &s).latest_review_tick, Tick(60));
    s.tick = Tick(60);
    assert_eq!(
        assess(&mut p, &s).decision,
        RescuePolicyDecision::RetainUnresolved
    );
    assert!(p.is_finished());
}

#[test]
fn unsplit_rescue_original_never_completes_from_one_arrived_survivor_and_one_missing_dead_or_disabled_name()
 {
    for unavailable in ["missing", "dead", "disabled"] {
        let (mut team, mut s, _) = fixture(40.);
        team.step(&s, &Default::default()).unwrap();
        if unavailable == "missing" {
            s.units.retain(|u| u.id != UnitId(1));
            s.own_movement_classes.remove(&UnitId(1));
        } else {
            let u = s.units.iter_mut().find(|u| u.id == UnitId(1)).unwrap();
            u.active = false;
            if unavailable == "dead" {
                u.health = 0.;
            }
        }
        s.units
            .iter_mut()
            .find(|u| u.id == UnitId(2))
            .unwrap()
            .position = Point2::new(700., 500.);
        s.tick = Tick(30);
        let step = team.step(&s, &Default::default()).unwrap();
        assert_ne!(
            team.missions()[0].2,
            MissionStatus::Completed,
            "{unavailable} original name must retain its obligation"
        );
        assert!(
            step.decision
                .platoons
                .iter()
                .flat_map(|p| &p.decision.closures)
                .all(|c| c.status != MissionStatus::Completed)
        );
        s.tick = Tick(900);
        team.step(&s, &Default::default()).unwrap();
        assert_eq!(team.missions()[0].2, MissionStatus::Failed);
        assert_eq!(team.missions()[0].3, Some(TerminalReason::DeadlineExceeded));
    }
}
