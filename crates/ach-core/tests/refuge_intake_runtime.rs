//! Current real bot/selector/parent source, synthetic legal facts only. No World.
use ach_core::{
    armed_refuge::*, static_blockers::*, team::refuge_intake::*, team::rescue_parent::*,
    terrain::*, *,
};
use std::{collections::BTreeMap, sync::Arc};

fn bot() -> HierarchyBot {
    let cfg = serde_json::from_value(
        serde_json::json!({"mission":"withdraw","platoon_policy":"coordinated",
        "orderly_withdrawal":"escorted","initial_squad_size":2,"deadline":300,"expires":330,
        "region":{"center":{"x":512.,"z":512.},"radius":700.}}),
    )
    .unwrap();
    let mut bot = HierarchyBot::new(cfg).unwrap();
    bot.enable_rescue_parent(Default::default()).unwrap();
    bot
}
fn snapshot(tick: u64, zero_transport_source: bool) -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024., 1024.));
    for (id, name, at, role, range, radius) in [
        (
            1,
            "walker",
            Point2::new(250., 200.),
            UnitRole::Combat,
            100.,
            8.,
        ),
        (
            2,
            "walker",
            Point2::new(250., 250.),
            UnitRole::Combat,
            100.,
            8.,
        ),
        (
            100,
            "guard",
            Point2::new(500., 200.),
            UnitRole::Structure,
            400.,
            12.,
        ),
    ] {
        let speed = if role == UnitRole::Combat { 40. } else { 0. };
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.into(),
            position: at,
            health: 100.,
            max_health: 100.,
            active: true,
            role,
            range,
            speed,
        });
        s.profiles.insert(
            name.into(),
            UnitProfile {
                name: name.into(),
                health: 100.,
                cost: if zero_transport_source && role == UnitRole::Combat {
                    ResourceAmount::new(0., 0.)
                } else {
                    ResourceAmount::new(10., 100.)
                },
                build_time: 1.,
                build_power: 0.,
                speed,
                range,
                damage: 10.,
                role,
                build_options: vec![],
                combat: CombatProfile {
                    radius,
                    nominal_dps: 10.,
                    static_footprint: if role == UnitRole::Structure {
                        ach_core::static_footprint::StaticFootprint::from_catalog_cells(2, 2)
                    } else {
                        None
                    },
                    ..Default::default()
                },
            },
        );
        if role == UnitRole::Combat {
            s.own_movement_classes.insert(UnitId(id), "ground".into());
        }
    }
    s.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(s.map_size, vec![])));
    s.known_terrain = Some(Arc::new(TerrainKnowledge {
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
            movement_class: "ground".into(),
            cols: 32,
            rows: 32,
            cell_size_x: 32.,
            cell_size_z: 32.,
            passable: vec![true; 1024],
        }],
        metal_nodes: vec![],
    }));
    s
}
fn table() -> ArmedDefinitionTable {
    ArmedDefinitionTable {
        catalog_sha256: "a".repeat(64),
        definitions: BTreeMap::from([(
            "guard".into(),
            vec![DefinitionWeapon {
                index: 0,
                range: 400.,
            }],
        )]),
    }
}
fn sites() -> Vec<RefugeSite> {
    vec![RefugeSite {
        support: UnitId(100),
        arrival: Region {
            center: Point2::new(450., 400.),
            radius: 80.,
        },
        entry: Point2::new(450., 350.),
        stations: vec![
            RefugeStation {
                unit: UnitId(1),
                position: Point2::new(420., 400.),
                radius: 8.,
            },
            RefugeStation {
                unit: UnitId(2),
                position: Point2::new(480., 400.),
                radius: 8.,
            },
        ],
        route: RefugeRoute::KnownClear,
    }]
}
fn ready(s: &ActorSnapshot, value: bool) -> Vec<ReadinessFact> {
    vec![ReadinessFact {
        unit: UnitId(100),
        definition: "guard".into(),
        weapon: 0,
        observed_at: s.tick,
        expires: Tick(s.tick.0 + 30),
        ready: value,
    }]
}
fn intake(s: &ActorSnapshot) -> RefugeIntake {
    RefugeIntake::from_adapter(s, &table(), &sites(), &ready(s, true), 24., 30, 256).unwrap()
}
fn step(bot: &mut HierarchyBot, s: &ActorSnapshot, feedback: &AdapterFeedback) -> BotStep {
    bot.step_with_refuge(s, feedback, &intake(s)).unwrap()
}
fn authorize(proposal: &RefugeParentProposal, zero_transport_source: bool) -> ParentResponse {
    proposal
        .response(RefugeAuthorization {
            authorization_id: AuthorizationId(9),
            directive_revision: 1,
            assessment_digest: 77,
            authorization_expires: Tick(50),
            review_tick: Tick(45),
            loss_budget: if zero_transport_source {
                ResourceAmount::new(0., 0.)
            } else {
                ResourceAmount::new(1., 10.)
            },
        })
        .unwrap()
}

#[test]
fn actual_intake_routes_current_public_facts_and_exposes_a_full_bound_parent_proposal() {
    let mut b = bot();
    step(&mut b, &snapshot(27, false), &Default::default());
    let e = b.refuge_evaluation().unwrap();
    assert_eq!(e.assessment.recommended, Some(0), "evaluation: {e:#?}");
    assert_eq!(e.budget.queries, 2);
    assert!(e.route.as_ref().unwrap().public_static_blockers_known);
    assert!(e.assessment.exposure_unknown);
    let proposal = b.refuge_parent_proposal().unwrap();
    assert_eq!(proposal.support, UnitId(100));
    let response = authorize(&proposal, false);
    assert_eq!(response.cohort.len(), 2);
    assert_eq!(
        response.prices,
        vec![
            (UnitId(1), ResourceAmount::new(10., 100.)),
            (UnitId(2), ResourceAmount::new(10., 100.))
        ]
    );
    assert_eq!(response.objective.success, b.mission().unwrap().success);
    assert_eq!(
        proposal.evidence().assessment().continue_escape,
        ach_core::team::rescue::Escape::Unknown
    );
    assert!(
        matches!(response.decision,ParentDecision::ReviseSameCohort {region,rally} if region==b.mission().unwrap().region && rally==Point2::new(450.,400.))
    );
}

#[test]
fn a_real_priced_candidate_reaches_unchanged_unsupported_enforcement_without_moving_the_goal() {
    let mut b = bot();
    step(&mut b, &snapshot(27, false), &Default::default());
    let original = b.mission().unwrap().clone();
    let proposal = b.refuge_parent_proposal().unwrap();
    let response = authorize(&proposal, false);
    b.post_rescue_assessment_bound(Tick(27), 77, proposal.evidence().clone())
        .unwrap();
    b.submit_rescue_response(Tick(27), response).unwrap();
    let out = step(&mut b, &snapshot(30, false), &Default::default());
    assert_eq!(b.mission(), Some(&original));
    assert!(out.decision.order_acks.is_empty());
    assert!(b.rescue_parent().unwrap().events().any(|e| matches!(
        e.stage,
        ParentStage::Refused(ParentRefusal::Ledger(
            ach_core::team::rescue_ledger::LedgerRefusal::UnsupportedConstraint(_)
        ))
    )));
}

#[test]
fn source_zero_transport_only_revises_rally_with_real_book_ack_then_exact_cancel_acks_and_original_reach_truth()
 {
    // Explicit zero SOURCE prices exercise transport only. No real priced authorization or native benefit.
    let mut b = bot();
    step(&mut b, &snapshot(27, true), &Default::default());
    let original = b.mission().unwrap().clone();
    let proposal = b.refuge_parent_proposal().unwrap();
    let response = authorize(&proposal, true);
    b.post_rescue_assessment_bound(Tick(27), 77, proposal.evidence().clone())
        .unwrap();
    b.submit_rescue_response(Tick(27), response).unwrap();
    let out = step(&mut b, &snapshot(30, true), &Default::default());
    assert_eq!(
        b.mission().unwrap().revision,
        2,
        "{:?}",
        b.rescue_parent().unwrap().events().collect::<Vec<_>>()
    );
    assert_eq!(b.mission().unwrap().rally, Point2::new(450., 400.));
    assert_eq!(b.mission().unwrap().success, original.success);
    assert_eq!(b.mission().unwrap().expires, original.expires);
    assert_eq!(b.mission().unwrap().deadline, original.deadline);
    assert_eq!(out.decision.order_acks[0].result, AckResult::Accepted);
    assert_eq!(out.commands.len(), 2);
    assert!(
        out.commands
            .iter()
            .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
    assert!(b.rescue_parent().unwrap().executed().is_empty());
    let feedback = AdapterFeedback {
        commands: out
            .commands
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    step(&mut b, &snapshot(31, true), &feedback);
    assert_eq!(b.rescue_parent().unwrap().executed(), &[AuthorizationId(9)]);
    assert_eq!(b.mission().unwrap().success, original.success);
    assert_ne!(b.status(), MissionStatus::Completed);
    let mut at_refuge = snapshot(45, true);
    at_refuge.units[0].position = Point2::new(420., 400.);
    at_refuge.units[1].position = Point2::new(480., 400.);
    step(&mut b, &at_refuge, &Default::default());
    assert_ne!(
        b.status(),
        MissionStatus::Completed,
        "arrival at this intermediate refuge cannot satisfy the original Reach"
    );
    assert_eq!(b.mission().unwrap().success, original.success);
}

#[test]
fn no_readiness_unknown_blockers_or_exhausted_budget_can_supply_a_candidate() {
    for missing in 0..7 {
        let mut s = snapshot(27, false);
        let mut facts = ready(&s, true);
        let mut budget = 256;
        match missing {
            0 => facts.clear(),
            1 => facts[0].ready = false,
            2 => s.known_static_blockers = None,
            3 => {
                s.known_static_blockers = Some(Arc::new(StaticBlockerInventory::unknown(
                    s.map_size,
                    "not enumerated",
                )))
            }
            4 => budget = 0,
            5 => budget = 1,
            _ => s.profiles.get_mut("guard").unwrap().combat.static_footprint = None,
        }
        let input =
            RefugeIntake::from_adapter(&s, &table(), &sites(), &facts, 24., 30, budget).unwrap();
        let mut b = bot();
        b.step_with_refuge(&s, &Default::default(), &input).unwrap();
        assert!(
            b.refuge_parent_proposal().is_none(),
            "missing class {missing}"
        );
        assert!(
            b.refuge_evaluation()
                .unwrap()
                .assessment
                .recommended
                .is_none()
        );
        assert!(b.refuge_evaluation().unwrap().budget.queries <= budget);
    }
}

#[test]
fn an_actual_public_feature_crossing_prevents_the_parent_candidate() {
    let mut s = snapshot(27, false);
    s.known_static_blockers = Some(Arc::new(StaticBlockerInventory::known(
        s.map_size,
        vec![PublicBlocker {
            min: Point2::new(320., 0.),
            max: Point2::new(352., 1024.),
            blocks_movement: true,
            crushable: false,
        }],
    )));
    let mut b = bot();
    step(&mut b, &s, &Default::default());
    assert!(b.refuge_parent_proposal().is_none());
    assert_eq!(
        b.refuge_evaluation().unwrap().request.sites[0].route,
        RefugeRoute::Blocked
    );
}

#[test]
fn a_candidate_outside_the_authorized_region_or_missing_a_member_never_changes_the_promise() {
    for malformed in 0..2 {
        let s = snapshot(27, false);
        let mut proposed = sites();
        if malformed == 0 {
            proposed[0].arrival.center = Point2::new(2000., 400.);
        } else {
            proposed[0].stations.pop();
        }
        let input =
            RefugeIntake::from_adapter(&s, &table(), &proposed, &ready(&s, true), 24., 30, 256)
                .unwrap();
        let mut b = bot();
        b.step_with_refuge(&s, &Default::default(), &input).unwrap();
        assert!(b.refuge_parent_proposal().is_none());
        assert_eq!(b.mission().unwrap().revision, 1);
        assert_ne!(b.mission().unwrap().rally, Point2::new(450., 400.));
    }
}

#[test]
fn stale_oversized_duplicate_wrong_identity_or_overlong_readiness_is_refused_before_intake() {
    let s = snapshot(27, false);
    for malformed in 0..5 {
        let mut facts = ready(&s, true);
        match malformed {
            0 => facts[0].observed_at = Tick(26),
            1 => facts[0].definition = "other".into(),
            2 => facts[0].expires = Tick(58),
            3 => facts.push(facts[0].clone()),
            _ => facts = vec![facts[0].clone(); 129],
        }
        assert!(RefugeIntake::from_adapter(&s, &table(), &sites(), &facts, 24., 30, 256).is_err());
    }
    let input = intake(&s);
    let mut b = bot();
    assert!(
        b.step_with_refuge(&snapshot(28, false), &Default::default(), &input)
            .is_err()
    );
    assert!(b.rescue_evidence().is_none());
    assert!(b.refuge_parent_proposal().is_none());
}

#[test]
fn fresh_readiness_is_required_during_barrier_even_after_every_cancel_ack() {
    for missing in [false, true] {
        let mut b = bot();
        step(&mut b, &snapshot(27, true), &Default::default());
        let proposal = b.refuge_parent_proposal().unwrap();
        let response = authorize(&proposal, true);
        b.post_rescue_assessment_bound(Tick(27), 77, proposal.evidence().clone())
            .unwrap();
        b.submit_rescue_response(Tick(27), response).unwrap();
        let out = step(&mut b, &snapshot(30, true), &Default::default());
        let feedback = AdapterFeedback {
            commands: out
                .commands
                .iter()
                .map(|p| CommandResult {
                    proposal: p.id,
                    accepted: true,
                    reason: None,
                })
                .collect(),
            ..Default::default()
        };
        let s = snapshot(31, true);
        if missing {
            b.step(&s, &feedback).unwrap();
        } else {
            let input =
                RefugeIntake::from_adapter(&s, &table(), &sites(), &ready(&s, false), 24., 30, 256)
                    .unwrap();
            b.step_with_refuge(&s, &feedback, &input).unwrap();
        }
        assert!(b.rescue_parent().unwrap().executed().is_empty());
        assert!(
            b.rescue_parent()
                .unwrap()
                .events()
                .any(|e| e.stage == ParentStage::AuthorityLost)
        );
    }
}

#[test]
fn table_content_is_bound_even_when_adding_an_unused_definition_keeps_the_candidate_equal() {
    let mut b = bot();
    step(&mut b, &snapshot(27, false), &Default::default());
    let old = b.refuge_parent_proposal().unwrap();
    let s = snapshot(28, false);
    let mut t = table();
    t.definitions.insert(
        "unused".into(),
        vec![DefinitionWeapon {
            index: 0,
            range: 50.,
        }],
    );
    let input =
        RefugeIntake::from_adapter(&s, &t, &sites(), &ready(&s, true), 24., 30, 256).unwrap();
    b.step_with_refuge(&s, &Default::default(), &input).unwrap();
    let current = b.refuge_parent_proposal().unwrap();
    assert_eq!(current.support, old.support);
    assert_eq!(
        old.evidence().revalidate(current.evidence(), Tick(28)),
        Err(ach_core::team::rescue_evidence::EvidenceRefusal::Changed)
    );
}

#[test]
fn attempts_to_replace_the_original_reach_are_refused_before_any_destination_ack() {
    let mut b = bot();
    step(&mut b, &snapshot(27, false), &Default::default());
    let original = b.mission().unwrap().clone();
    let proposal = b.refuge_parent_proposal().unwrap();
    let mut response = authorize(&proposal, false);
    response.objective.success = SuccessCondition::Reach {
        region: sites()[0].arrival,
    };
    b.post_rescue_assessment_bound(Tick(27), 77, proposal.evidence().clone())
        .unwrap();
    b.submit_rescue_response(Tick(27), response).unwrap();
    let out = step(&mut b, &snapshot(30, false), &Default::default());
    assert_eq!(b.mission(), Some(&original));
    assert!(out.decision.order_acks.is_empty());
    assert!(
        b.rescue_parent()
            .unwrap()
            .events()
            .any(|e| e.stage == ParentStage::Refused(ParentRefusal::ObjectiveNarrowed))
    );
}

#[test]
fn a_thirty_tick_fact_cannot_be_renewed_by_posting_exactly_one_operations_interval_early() {
    let mut b = bot();
    step(&mut b, &snapshot(30, false), &Default::default());
    let proposal = b.refuge_parent_proposal().unwrap();
    let answer = proposal
        .response(RefugeAuthorization {
            authorization_id: AuthorizationId(9),
            directive_revision: 1,
            assessment_digest: 77,
            authorization_expires: Tick(60),
            review_tick: Tick(59),
            loss_budget: ResourceAmount::new(1., 10.),
        })
        .unwrap();
    b.post_rescue_assessment_bound(Tick(30), 77, proposal.evidence().clone())
        .unwrap();
    b.submit_rescue_response(Tick(30), answer).unwrap();
    step(&mut b, &snapshot(60, false), &Default::default());
    assert_eq!(b.mission().unwrap().revision, 1);
    assert!(
        b.rescue_parent()
            .unwrap()
            .events()
            .any(|e| e.stage == ParentStage::PendingTimedOut)
    );
}

#[test]
fn autonomous_static_sites_use_complete_real_radii_and_do_not_rewrite_the_goal() {
    let mut b = bot();
    let s = snapshot(27, false);
    // No authored refuge coordinates or stations: derive candidates from owned armed support.
    let input = RefugeIntake::from_owned_support(
        &s,
        &table(),
        &[UnitId(1), UnitId(2)],
        &ready(&s, true),
        24.,
        30,
        256,
    )
    .unwrap();
    b.step_with_refuge(&s, &Default::default(), &input).unwrap();
    let e = b.refuge_evaluation().unwrap();
    assert!(e.assessment.recommended.is_some(), "{e:#?}");
    assert!(e.request.sites.len() <= 64);
    for site in &e.request.sites {
        assert_eq!(site.support, UnitId(100));
        assert_eq!(site.stations.len(), 2);
        let mut ids = site.stations.iter().map(|p| p.unit).collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, vec![UnitId(1), UnitId(2)]);
        for p in &site.stations {
            assert_eq!(p.radius, 8.);
            assert!(p.position.distance(site.arrival.center) + p.radius <= site.arrival.radius);
            assert!(p.position.distance(Point2::new(500., 200.)) > 16_f32.hypot(16.) + p.radius);
        }
        assert!(
            site.stations[0]
                .position
                .distance(site.stations[1].position)
                >= 24.
        );
    }
    let proposal = b.refuge_parent_proposal().unwrap();
    let response = authorize(&proposal, false);
    assert_eq!(response.objective.success, b.mission().unwrap().success);
    assert_eq!(b.mission().unwrap().revision, 1);
}

#[test]
fn generated_two_member_refuge_fits_the_actual_orderly_final_settlement_constraints() {
    use ach_core::brains::orderly_withdrawal::{OrderlyWithdrawal,OrderlyWithdrawalMode};
    let mut b=bot();let s=snapshot(27,false);
    let input=RefugeIntake::from_owned_support(&s,&table(),&[UnitId(1),UnitId(2)],&ready(&s,true),96.,30,256).unwrap();
    b.step_with_refuge(&s,&Default::default(),&input).unwrap();
    let e=b.refuge_evaluation().unwrap();let index=e.assessment.recommended.unwrap();let site=&e.request.sites[index];
    let mut projected=s.clone();
    projected.units.iter_mut().find(|u|u.id==UnitId(1)).unwrap().position=Point2::new(site.arrival.center.x,site.arrival.center.z-90.);
    projected.units.iter_mut().find(|u|u.id==UnitId(2)).unwrap().position=Point2::new(site.arrival.center.x+200.,site.arrival.center.z);
    let mut order=b.mission().unwrap().clone();order.revision+=1;order.rally=site.arrival.center;order.success=SuccessCondition::Reach {region:site.arrival};
    let commands=[UnitId(1),UnitId(2)].iter().enumerate().map(|(i,&unit)|CommandProposal {id:ProposalId(i as u64+1),owner:ControllerId(11),epoch:1,
        mission:Some(order.key()),valid_until:Tick(100),command:CoreCommand::CombatIntent {unit,destination:Some(order.rally),target:None,pursuit:false}}).collect();
    let mut controller=OrderlyWithdrawal::default();
    controller.redirect(&order,&projected,&[UnitId(1),UnitId(2)],false,OrderlyWithdrawalMode::Escorted,commands);
    assert!(controller.last_report().final_settlement);
    assert_eq!(controller.last_report().stations.len(),2,"generated Reach must fit the actual protected+escort final spacing, not just a nominal staging grid: {:?}",controller.last_report());
    assert!(controller.last_report().held.is_empty());
}

#[test]
fn generated_sites_are_bounded_and_require_current_static_armed_capacity() {
    for malformed in 0..7 {
        let mut s = snapshot(27, false);
        let mut t = table();
        let mut facts = ready(&s, true);
        match malformed {
            0 => facts.clear(),
            1 => facts[0].ready = false,
            2 => t
                .definitions
                .insert("guard".into(), vec![])
                .map(|_| ())
                .unwrap_or(()),
            3 => s.profiles.get_mut("guard").unwrap().combat.static_footprint = None,
            4 => {
                s.units[2].health = 0.;
                facts.clear();
            }
            5 => s.units[2].role = UnitRole::Combat,
            _ => {
                s.profiles.get_mut("walker").unwrap().combat.radius = 250.;
            }
        }
        let input =
            RefugeIntake::from_owned_support(&s, &t, &[UnitId(1), UnitId(2)], &facts, 24., 30, 256)
                .unwrap();
        let mut b = bot();
        b.step_with_refuge(&s, &Default::default(), &input).unwrap();
        assert!(
            b.refuge_parent_proposal().is_none(),
            "malformed {malformed}"
        );
    }
    let s = snapshot(27, false);
    for cohort in [
        vec![],
        vec![UnitId(1), UnitId(1)],
        vec![UnitId(1), UnitId(999)],
        vec![UnitId(1); 129],
    ] {
        assert!(
            RefugeIntake::from_owned_support(&s, &table(), &cohort, &ready(&s, true), 24., 30, 256)
                .is_err()
        );
    }
}

#[test]
fn autonomous_twenty_and_forty_member_candidates_scale_full_body_capacity_with_finite_route_work() {
    for count in [20, 40] {
        let mut s = snapshot(27, false);
        s.units.retain(|u| u.role != UnitRole::Combat);
        s.units[0].position = Point2::new(500., 500.);
        let mut cohort = vec![];
        for id in 1..=count {
            let id = UnitId(id);
            cohort.push(id);
            s.own_movement_classes.insert(id, "ground".into());
            s.units.push(OwnUnit {
                id,
                definition: "walker".into(),
                position: Point2::new(
                    100. + (id.0 % 8) as f32 * 32.,
                    100. + (id.0 / 8) as f32 * 32.,
                ),
                health: 100.,
                max_health: 100.,
                active: true,
                role: UnitRole::Combat,
                range: 100.,
                speed: 40.,
            });
        }
        let input =
            RefugeIntake::from_owned_support(&s, &table(), &cohort, &ready(&s, true), 24., 30, 256)
                .unwrap();
        let mut b = bot();
        b.step_with_refuge(&s, &Default::default(), &input).unwrap();
        let e = b.refuge_evaluation().unwrap();
        assert!(!e.request.sites.is_empty());
        assert!(e.request.sites.len() <= 64);
        assert!(e.budget.queries <= 256);
        for site in &e.request.sites {
            assert_eq!(site.stations.len(), count as usize);
            for (i, a) in site.stations.iter().enumerate() {
                assert!(a.position.distance(site.arrival.center) + a.radius <= site.arrival.radius);
                assert!(
                    site.stations
                        .iter()
                        .skip(i + 1)
                        .all(|other| a.position.distance(other.position) >= 24.)
                );
            }
        }
    }
}
