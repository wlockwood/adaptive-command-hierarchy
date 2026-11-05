//! Real host/parent/controller dispatch with legal synthetic observations; no World.
use super::*;
use crate::rescue_host::RescueHostRequest;
use ach_core::team::{rescue::UnknownFact::*, rescue_parent::*};

fn fixture() -> (MiniBarTeamStrategy, ActorSnapshot) {
    let settings: BotConfig = serde_json::from_value(serde_json::json!({
        "mission":"withdraw","platoon_policy":"coordinated","orderly_withdrawal":"escorted",
        "deadline":300,"expires":330,"region":{"center":{"x":512.,"z":512.},"radius":700.},
        "rally":{"x":700.,"z":700.},"arrival_radius":30.,"budget":{"metal":0.,"energy":0.}}))
    .unwrap();
    let arrival = Region {
        center: settings.rally,
        radius: 30.,
    };
    let spec = PlatoonSpec {
        id: PlatoonId(1),
        settings,
        members: vec![UnitId(1), UnitId(2)],
        priority: 1,
        objective_region: arrival,
        assembly_region: arrival,
        desired_combat_value: 20.,
    };
    let host =
        MiniBarTeamStrategy::new_withdrawal_rescue(spec, ResourceAmount::new(30., 300.)).unwrap();
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1024., 1024.));
    for (id, speed) in [(1, 20.), (2, 80.)] {
        let name = format!("unit{id}");
        s.profiles.insert(
            name.clone(),
            UnitProfile {
                name: name.clone(),
                health: 100.,
                cost: ResourceAmount::new(id as f64 * 10., id as f64 * 100.),
                build_time: 1.,
                build_power: 0.,
                speed,
                range: 100.,
                damage: 10.,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 5.,
                    nominal_dps: 10.,
                    ..Default::default()
                },
            },
        );
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: name,
            position: Point2::new(100. + id as f32 * 50., 100.),
            health: 100.,
            max_health: 100.,
            active: true,
            role: UnitRole::Combat,
            range: 100.,
            speed,
        });
    }
    (host, s)
}

#[test]
fn explicit_host_parent_commits_and_emits_only_new_epoch_native_controls_same_step() {
    let (mut host, mut s) = fixture();
    host.set_rescue_parent(Box::new(|team, s| {
        if s.tick != Tick(0) {
            return Ok(None);
        }
        let evidence = team.rescue_capture(PlatoonId(1), s)?;
        let order = evidence.active();
        let response = ParentResponse {
            authorization_id: AuthorizationId(5),
            directive_revision: 1,
            assessment_digest: 12,
            parent: order.parent,
            mission: order.key(),
            roster_revision: order.roster_revision,
            cohort: evidence.cohort().to_vec(),
            mission_expires: order.expires,
            mission_deadline: order.deadline,
            evidence_observed_at: s.tick,
            evidence_expires: evidence.expires(),
            authorization_expires: Tick(100),
            review_tick: Tick(90),
            objective: OriginalObjective {
                success: order.success.clone(),
                cohort_retained: true,
            },
            prices: evidence.assessment().source_prices.unwrap(),
            loss_budget: ResourceAmount::new(30., 300.),
            decision: ParentDecision::Release {
                released: vec![UnitId(2)],
                abandoned_protected: vec![UnitId(1)],
                consent: Some(UnknownRiskConsent {
                    accepted_unknown: vec![
                        PursuerForce,
                        PursuerPosition,
                        PathSafety,
                        DestinationSupport,
                        SupportArrival,
                        EscapeBounds,
                        LossRisk,
                        LossValue,
                    ],
                }),
            },
        };
        Ok(Some(RescueHostRequest {
            source: PlatoonId(1),
            evidence,
            response,
            child: RescueGroupOrder {
                platoon: PlatoonId(2),
                arrival: Region {
                    center: Point2::new(600., 600.),
                    radius: 30.,
                },
                deadline: Tick(90),
                expires: Tick(100),
            },
            residual: RescueGroupOrder {
                platoon: PlatoonId(3),
                arrival: Region {
                    center: Point2::new(700., 700.),
                    radius: 30.,
                },
                deadline: Tick(90),
                expires: Tick(100),
            },
        }))
    }));
    let first = host.step_with_parent(&s, &Default::default()).unwrap();
    assert_eq!(first.commands.len(), 4);
    assert_eq!(first.decision.transfers.len(), 2);
    assert_eq!(first.decision.rescue.as_ref().unwrap().len(), 1);
    assert_eq!(
        first.decision.rescue.as_ref().unwrap()[0]
            .native_reset_pending
            .len(),
        2
    );
    for p in &first.commands {
        assert_eq!(p.epoch, 2);
        host.bot.roster().authorize(p).unwrap();
        assert!(matches!(
            p.command,
            CoreCommand::CancelOrders { .. } | CoreCommand::SetFireTarget { target: None, .. }
        ));
    }
    assert_eq!(host.bot.missions().len(), 2);
    let feedback = AdapterFeedback {
        commands: first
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
    s.tick = Tick(1);
    let next = host.step_with_parent(&s, &feedback).unwrap();
    assert!(
        next.decision.transfers.is_empty(),
        "same-step transfer receipts must not be emitted again on the next observation"
    );
    assert!(host.bot.rescue_reports()[0].reset_ready);
}

#[test]
fn absent_parent_preserves_whole_original_and_never_manufactures_release_receipts() {
    let (mut host, s) = fixture();
    let step = host.step_with_parent(&s, &Default::default()).unwrap();
    assert!(step.decision.transfers.is_empty());
    assert!(step.decision.rescue.is_none());
    assert_eq!(host.bot.missions().len(), 1);
}

fn policy_delegation(
    s: &ActorSnapshot,
) -> ach_core::team::rescue_parent_policy::RescuePolicyDelegation {
    use ach_core::team::rescue_parent_policy::*;
    let arrival = Region {
        center: Point2::new(700., 700.),
        radius: 30.,
    };
    RescuePolicyDelegation {
        source: PlatoonId(1),
        authorization: AuthorizationId(77),
        parent: ControllerId(2),
        released: vec![UnitId(2)],
        abandoned_protected: vec![UnitId(1)],
        child: RescueGroupOrder {
            platoon: PlatoonId(2),
            arrival,
            deadline: Tick(270),
            expires: Tick(290),
        },
        residual: RescueGroupOrder {
            platoon: PlatoonId(3),
            arrival,
            deadline: Tick(270),
            expires: Tick(290),
        },
        valid_until: Tick(290),
        review_after_ticks: 30,
        operations_interval: 15,
        fallback: UnknownFallback::RetainOriginal,
        priority: NamedSalvagePriority {
            maximum_abandoned: s.profiles["unit1"].cost,
            minimum_salvaged: s.profiles["unit2"].cost,
            justification:
                "Explicit named salvage when original escort cannot reach its finite objective"
                    .into(),
        },
        unknown_consent: Some(all_unknown_risk_consent()),
    }
}
fn disclose_public_route(s: &mut ActorSnapshot) {
    use ach_core::terrain::*;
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
    for u in &s.units {
        s.own_movement_classes.insert(u.id, "BOT".into());
    }
    s.contacts.push(Contact {
        id: UnitId(9),
        position: Point2::new(70., 100.),
        identity: Some("unit1".into()),
        health_fraction: Some(1.),
        visibility: Visibility::LineOfSight,
        age_seconds: 0.,
        position_error: 0.,
    });
}

#[test]
fn deterministic_operations_parent_consumes_actual_assessment_and_commits_release_without_scripted_tick()
 {
    let (mut host, mut s) = fixture();
    disclose_public_route(&mut s);
    s.profiles.get_mut("unit1").unwrap().speed = 0.;
    s.units[0].speed = 0.;
    s.profiles.get_mut("unit2").unwrap().speed = 140.;
    s.units[1].speed = 140.;
    host.set_rescue_operations_parent(
        ach_core::team::rescue_parent_policy::RescueOperationsParent::new(policy_delegation(&s))
            .unwrap(),
    )
    .unwrap();
    let step = host.step_with_parent(&s, &Default::default()).unwrap();
    assert_eq!(step.decision.transfers.len(), 2);
    let events = &step.decision.operations;
    assert!(
        events
            .iter()
            .any(|e| e.event == "rescue_assessment_consumed")
    );
    assert!(
        events
            .iter()
            .any(|e| e.event == "rescue_parent_release_named")
    );
    assert!(events.iter().any(|e| e.event == "rescue_split_committed"));
    assert!(step.commands.iter().all(|p| p.epoch == 2));
}

#[test]
fn deterministic_parent_missing_route_records_pending_then_explicit_unresolved_retention() {
    let (mut host, mut s) = fixture();
    s.profiles.get_mut("unit1").unwrap().speed = 0.;
    s.units[0].speed = 0.;
    host.set_rescue_operations_parent(
        ach_core::team::rescue_parent_policy::RescueOperationsParent::new(policy_delegation(&s))
            .unwrap(),
    )
    .unwrap();
    let first = host.step_with_parent(&s, &Default::default()).unwrap();
    assert!(
        first
            .decision
            .operations
            .iter()
            .any(|e| e.event == "rescue_parent_pending")
    );
    assert!(first.decision.transfers.is_empty());
    s.tick = Tick(30);
    let last = host.step_with_parent(&s, &Default::default()).unwrap();
    assert!(
        last.decision
            .operations
            .iter()
            .any(|e| e.event == "rescue_parent_retain_unresolved")
    );
    assert!(last.decision.transfers.is_empty());
    assert_eq!(host.bot.missions().len(), 1);
}

#[test]
fn unavailable_named_candidate_during_pending_review_never_crashes_host_or_silently_changes_names()
{
    let (mut host, mut s) = fixture();
    s.profiles.get_mut("unit1").unwrap().speed = 0.;
    s.units[0].speed = 0.;
    host.set_rescue_operations_parent(
        ach_core::team::rescue_parent_policy::RescueOperationsParent::new(policy_delegation(&s))
            .unwrap(),
    )
    .unwrap();
    host.step_with_parent(&s, &Default::default()).unwrap();
    s.units.retain(|u| u.id != UnitId(2));
    s.tick = Tick(30);
    let step = host.step_with_parent(&s, &Default::default()).unwrap();
    assert!(step.decision.transfers.is_empty());
    assert!(
        step.decision
            .operations
            .iter()
            .any(|e| e.event == "rescue_parent_input_unavailable")
    );
}
