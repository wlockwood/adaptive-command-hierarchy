//! ACH-1221: the opt-in rescue-parent hook inside a real standalone `HierarchyBot` (orderly Withdraw). Synthetic
//! snapshots and acknowledgments only; no World. Proves the wiring (Operations-cadence consumption, mission book
//! revision, scheduler-issued cancels, ACK correlation) and that the default-off bot is untouched.
use ach_core::team::rescue::UnknownFact;
use ach_core::team::rescue_authority::RescueUnitBinding;
use ach_core::team::rescue_parent::*;
use ach_core::*;
use serde_json::json;

fn config() -> BotConfig {
    serde_json::from_value(json!({
        "mission": "withdraw",
        "platoon_policy": "coordinated",
        "orderly_withdrawal": "escorted",
        "initial_squad_size": 2,
    }))
    .unwrap()
}

/// Five combat units with distinct capabilities (as in the orderly-withdrawal tests), drifting toward the rally.
fn snapshot(tick: u64) -> ActorSnapshot {
    let mut snapshot = ActorSnapshot::empty(0, Tick(tick), Point2::new(1024.0, 1024.0));
    for (id, health, speed, range) in [
        (1_u64, 620.0_f32, 30.0_f32, 710.0_f32),
        (2, 1600.0, 42.0, 300.0),
        (3, 500.0, 45.0, 475.0),
        (4, 300.0, 90.0, 180.0),
        (5, 300.0, 75.0, 180.0),
    ] {
        let name = format!("definition-{id}");
        snapshot.units.push(OwnUnit {
            id: UnitId(id),
            definition: name.clone(),
            position: Point2::new(240.0 - tick as f32 * 0.5, 190.0 + id as f32 * 6.0),
            health,
            max_health: health,
            active: true,
            role: UnitRole::Combat,
            range,
            speed,
        });
        snapshot.profiles.insert(
            name.clone(),
            UnitProfile {
                name,
                health,
                cost: ResourceAmount::new(id as f64 * 10.0, id as f64 * 100.0),
                build_time: 1.0,
                build_power: 0.0,
                speed,
                range,
                damage: 10.0,
                role: UnitRole::Combat,
                build_options: vec![],
                combat: CombatProfile {
                    radius: 12.0,
                    nominal_dps: 10.0,
                    ..Default::default()
                },
            },
        );
    }
    snapshot
}

fn full() -> RescueParentConfig {
    RescueParentConfig {
        enforceable: ach_core::team::rescue_ledger::EnforceableBudgets {
            metal: true,
            energy: true,
        },
        ..RescueParentConfig::default()
    }
}

fn run_to(bot: &mut HierarchyBot, from: u64, to: u64) -> Vec<BotStep> {
    let mut out = vec![];
    for tick in (from..=to).step_by(3) {
        out.push(
            bot.step(&snapshot(tick), &AdapterFeedback::default())
                .unwrap(),
        );
    }
    out
}

fn post_current(bot:&mut HierarchyBot) {
    let evidence=bot.rescue_evidence().unwrap().clone().bounded_until(Tick(200)).unwrap();
    bot.post_rescue_assessment_bound(Tick(30),77,evidence).unwrap();
}
/// Explicit zero SOURCE prices and unchanged legal facts ONLY for synthetic barrier transport tests.
/// This fixture does not authorize a real priced cohort or enable budget-executor flags.
fn free_transport_snapshot(tick:u64) -> ActorSnapshot {
    let mut s=snapshot(0);s.tick=Tick(tick);
    for p in s.profiles.values_mut() {p.cost=ResourceAmount::new(0.,0.);}
    s
}
fn run_free_transport(bot:&mut HierarchyBot,from:u64,to:u64) -> Vec<BotStep> {
    (from..=to).step_by(3).map(|tick|bot.step(&free_transport_snapshot(tick),&Default::default()).unwrap()).collect()
}

fn response(bot: &HierarchyBot, id: u64) -> ParentResponse {
    let order = bot.mission().unwrap().clone();
    let units: Vec<RescueUnitBinding> = (1..=5)
        .map(|u| RescueUnitBinding {
            unit: UnitId(u),
            token: bot.roster.token(UnitId(u)).unwrap(),
            platoon: None,
            mission_recipient: order.recipient,
        })
        .collect();
    ParentResponse {
        authorization_id: AuthorizationId(id),
        directive_revision: 1,
        assessment_digest: 77,
        parent: order.parent,
        mission: order.key(),
        roster_revision: order.roster_revision,
        prices: bot.rescue_evidence().unwrap().assessment().source_prices.unwrap(),
        cohort: units,
        mission_expires: order.expires,
        mission_deadline: order.deadline,
        evidence_observed_at: Tick(30),
        evidence_expires: Tick(200),
        authorization_expires: Tick(150),
        review_tick: Tick(120),
        decision: ParentDecision::Continue,
        objective: OriginalObjective {
            success: order.success.clone(),
            cohort_retained: true,
        },
        loss_budget: ResourceAmount::new(5.0, 50.0),
    }
}

#[test]
fn the_hook_is_off_by_default_and_a_default_bot_is_unchanged_by_the_new_api() {
    let mut a = HierarchyBot::new(config()).unwrap();
    assert!(a.rescue_parent().is_none());
    assert_eq!(
        a.post_rescue_assessment(Tick(0), 1, Tick(10)),
        Err(ParentRefusal::Disabled)
    );
    // The serialized decision stream of a default bot is byte-identical to one that never heard of rescue: the new
    // field lives on the bot, not in the wire types, and no rescue event is emitted.
    let steps = run_to(&mut a, 0, 90);
    let mut b = HierarchyBot::new(config()).unwrap();
    let control = run_to(&mut b, 0, 90);
    for (step, other) in steps.iter().zip(&control) {
        assert_eq!(
            serde_json::to_vec(&step.commands).unwrap(),
            serde_json::to_vec(&other.commands).unwrap()
        );
        assert_eq!(
            serde_json::to_vec(&step.decision).unwrap(),
            serde_json::to_vec(&other.decision).unwrap()
        );
        assert!(
            step.decision
                .events
                .iter()
                .all(|e| e.event != "rescue_parent"),
            "no rescue event while disabled"
        );
    }
    assert_eq!(a.mission().unwrap().revision, 1);
}

#[test]
fn enabling_is_refused_without_orderly_withdrawal_or_for_a_platoon_worker() {
    let mut legacy: BotConfig = serde_json::from_value(json!({"mission": "withdraw"})).unwrap();
    legacy.deadline = Tick(240);
    let mut bot = HierarchyBot::new(legacy).unwrap();
    assert_eq!(
        bot.enable_rescue_parent(RescueParentConfig::default()),
        Err(CoreError::AuthorityViolation)
    );
    let mut bot = HierarchyBot::new(config()).unwrap();
    assert_eq!(bot.enable_rescue_parent(RescueParentConfig::default()), Ok(()));
    assert_eq!(
        bot.enable_rescue_parent(RescueParentConfig::default()),
        Err(CoreError::AuthorityViolation),
        "enabled once"
    );
}

#[test]
fn a_parent_continue_is_consumed_on_the_operations_cadence_acknowledged_and_barrier_acked() {
    let mut bot = HierarchyBot::new(config()).unwrap();
    bot.enable_rescue_parent(RescueParentConfig::default()).unwrap();
    run_free_transport(&mut bot, 0, 30);
    post_current(&mut bot);
    let mut response = response(&bot, 9);
    response.loss_budget=ResourceAmount::new(0.,0.); // Exact zero-cost synthetic transport cohort.
    bot.submit_rescue_response(Tick(30), response).unwrap();
    // Nothing is consumed between Operations cadences (30 ticks).
    let before = run_free_transport(&mut bot, 33, 57);
    assert_eq!(bot.mission().unwrap().revision, 1);
    assert!(before.iter().all(|s| {
        s.decision
            .events
            .iter()
            .all(|e| !e.detail.contains("Consumed"))
    }));
    assert_eq!(bot.rescue_parent().unwrap().pending_responses(), 1);

    // Tick 60 is an Operations cadence: consume, accept, revise through the mission book, issue the barrier.
    let step = bot
        .step(&free_transport_snapshot(60), &AdapterFeedback::default())
        .unwrap();
    let rescue_events: Vec<_> = step
        .decision
        .events
        .iter()
        .filter(|e| e.event == "rescue_parent")
        .map(|e| e.detail.clone())
        .collect();
    assert!(
        rescue_events.iter().any(|d| d.contains("Executed")) == false,
        "{rescue_events:?}"
    );
    assert_eq!(bot.mission().unwrap().revision, 2, "{rescue_events:?}");
    assert_eq!(step.decision.order_acks.len(), 1);
    assert_eq!(step.decision.order_acks[0].result, AckResult::Accepted);
    let cancels: Vec<_> = step
        .commands
        .iter()
        .filter(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
        .collect();
    assert_eq!(cancels.len(), 5, "one cancel per cohort unit");
    for cancel in &cancels {
        let unit = cancel.command.unit();
        let token = bot.roster.token(unit).unwrap();
        assert_eq!((cancel.owner, cancel.epoch), (token.owner, token.epoch));
        assert_eq!(cancel.mission, None);
    }
    assert!(
        bot.rescue_parent().unwrap().executed().is_empty(),
        "no ACK yet"
    );

    // Native acknowledgments arrive on the next step: exactly then the effect is executed.
    let feedback = AdapterFeedback {
        commands: cancels
            .iter()
            .map(|p| CommandResult {
                proposal: p.id,
                accepted: true,
                reason: None,
            })
            .collect(),
        ..AdapterFeedback::default()
    };
    let step = bot.step(&free_transport_snapshot(63), &feedback).unwrap();
    assert_eq!(
        bot.rescue_parent().unwrap().executed(),
        &[AuthorizationId(9)],
        "{:?}",
        step.decision
            .events
            .iter()
            .filter(|e| e.event == "rescue_parent")
            .collect::<Vec<_>>()
    );
    // The goal is the original one, the cohort is untouched, nothing was released.
    assert_eq!(bot.mission().unwrap().success, response_goal());
    assert_eq!(
        bot.rescue_parent().unwrap().original_outcome(),
        ach_core::team::rescue_ledger::OriginalOutcome::NoRelease
    );
}

fn response_goal() -> SuccessCondition {
    let bot = HierarchyBot::new(config()).unwrap();
    let _ = bot;
    SuccessCondition::Reach {
        region: Region {
            center: Point2::new(100.0, 200.0),
            radius: 24.0,
        },
    }
}

#[test]
fn a_release_response_is_refused_before_any_mutation_in_the_bot() {
    let mut bot = HierarchyBot::new(config()).unwrap();
    bot.enable_rescue_parent(RescueParentConfig::default()).unwrap();
    run_to(&mut bot, 0, 30);
    post_current(&mut bot);
    let mut release = response(&bot, 9);
    release.decision = ParentDecision::Release {
        released: vec![UnitId(4)],
        abandoned_protected: vec![],
        consent: Some(UnknownRiskConsent {
            accepted_unknown: vec![UnknownFact::LossRisk],
        }),
    };
    assert_eq!(
        bot.submit_rescue_response(Tick(30), release),
        Err(ParentRefusal::ReleaseUnsupported)
    );
    let steps = run_to(&mut bot, 33, 66);
    assert_eq!(bot.mission().unwrap().revision, 1);
    assert!(steps.iter().all(|s| {
        s.commands
            .iter()
            .all(|p| !matches!(p.command, CoreCommand::CancelOrders { .. }))
    }));
    assert!(bot.rescue_parent().unwrap().executed().is_empty());
}

#[test]
fn an_absent_parent_leaves_the_orders_running_and_the_bot_finite() {
    let mut bot = HierarchyBot::new(config()).unwrap();
    bot.enable_rescue_parent(RescueParentConfig::default()).unwrap();
    run_to(&mut bot, 0, 30);
    post_current(&mut bot);
    // Nobody ever answers: after the pending window the round closes and the mission is untouched.
    run_to(&mut bot, 33, 150);
    assert_eq!(bot.mission().unwrap().revision, 1);
    let rescue = bot.rescue_parent().unwrap();
    assert!(
        rescue
            .events()
            .any(|e| e.stage == ParentStage::PendingTimedOut)
    );
    assert!(rescue.executed().is_empty());
}

#[test]
fn pending_and_rejected_resets_suppress_tactics_in_the_live_bot() {
    let mut bot = HierarchyBot::new(config()).unwrap();
    bot.enable_rescue_parent(RescueParentConfig::default()).unwrap();
    run_free_transport(&mut bot, 0, 30);
    post_current(&mut bot);
    let mut response = response(&bot, 9);
    response.loss_budget=ResourceAmount::new(0.,0.); // Exact zero-cost synthetic transport cohort.
    bot.submit_rescue_response(Tick(30), response).unwrap();
    run_free_transport(&mut bot, 33, 57);
    let step = bot
        .step(&free_transport_snapshot(60), &AdapterFeedback::default())
        .unwrap();
    assert_eq!(
        step.commands.len(),
        5,
        "only correlated cohort cancels may dispatch in the commit step"
    );
    assert!(
        step.commands
            .iter()
            .all(|p| matches!(p.command, CoreCommand::CancelOrders { .. }))
    );
    let cancel_ids: Vec<_> = step.commands.iter().map(|p| p.id).collect();
    let pending = bot
        .step(&free_transport_snapshot(63), &AdapterFeedback::default())
        .unwrap();
    assert!(
        pending.commands.is_empty(),
        "pending barrier must suppress regenerated tactics"
    );
    let feedback = AdapterFeedback {
        commands: cancel_ids
            .into_iter()
            .map(|proposal| CommandResult {
                proposal,
                accepted: false,
                reason: None,
            })
            .collect(),
        ..Default::default()
    };
    let rejected = bot.step(&free_transport_snapshot(66), &feedback).unwrap();
    assert!(
        rejected.commands.iter().all(|p| !matches!(
            p.command,
            CoreCommand::CombatIntent {
                destination: Some(_),
                ..
            } | CoreCommand::SetFireTarget {
                target: Some(_),
                ..
            }
        )),
        "quarantine must suppress movement and fire targeting"
    );
    assert_eq!(bot.rescue_parent().unwrap().quarantined().len(), 5);
    assert!(bot.rescue_parent().unwrap().executed().is_empty());
}

#[test]
fn caller_flags_cannot_claim_a_loss_executor_in_the_real_bot() {
    let mut bot=HierarchyBot::new(config()).unwrap();
    assert_eq!(bot.enable_rescue_parent(full()),Err(CoreError::UnsupportedConstraint));
    assert!(bot.rescue_parent().is_none());
}

#[test]
fn legacy_unbound_posting_and_stale_or_failed_step_caches_are_refused() {
    let mut bot=HierarchyBot::new(config()).unwrap();
    bot.enable_rescue_parent(Default::default()).unwrap();run_to(&mut bot,0,30);
    let old=bot.rescue_evidence().unwrap().clone().bounded_until(Tick(200)).unwrap();
    assert_eq!(bot.post_rescue_assessment(Tick(30),77,Tick(200)),Err(ParentRefusal::UnboundAssessment));
    assert!(bot.post_rescue_assessment_bound(Tick(33),77,old.clone()).is_err());
    bot.step(&snapshot(33),&Default::default()).unwrap();
    assert!(bot.post_rescue_assessment_bound(Tick(33),77,old).is_err());
    let fresh=bot.rescue_evidence().unwrap().clone();
    assert!(bot.step(&snapshot(33),&Default::default()).is_err());
    assert!(bot.rescue_evidence().is_none());
    assert!(bot.post_rescue_assessment_bound(Tick(33),77,fresh).is_err());
}

#[test]
fn real_source_price_is_bound_before_unsupported_enforcement_and_cannot_be_zeroed() {
    for zero_response in [false,true] {
        let mut bot=HierarchyBot::new(config()).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();
        for tick in (0..=30).step_by(3) {let mut s=snapshot(0);s.tick=Tick(tick);bot.step(&s,&Default::default()).unwrap();}
        post_current(&mut bot);let mut answer=response(&bot,9);
        if zero_response {for (_,price) in &mut answer.prices {*price=ResourceAmount::new(0.,0.);} answer.loss_budget=ResourceAmount::new(0.,0.);}
        bot.submit_rescue_response(Tick(30),answer).unwrap();
        for tick in (33..=60).step_by(3) {let mut s=snapshot(0);s.tick=Tick(tick);bot.step(&s,&Default::default()).unwrap();}
        assert_eq!(bot.mission().unwrap().revision,1);let rescue=bot.rescue_parent().unwrap();
        assert!(rescue.executed().is_empty());assert_eq!(rescue.ledger().consumed_ids(),0);
        if zero_response {assert!(rescue.events().any(|e|e.stage==ParentStage::Refused(ParentRefusal::SourcePriceMismatch)));}
        else {assert!(rescue.events().any(|e|matches!(e.stage,ParentStage::Refused(ParentRefusal::Ledger(ach_core::team::rescue_ledger::LedgerRefusal::UnsupportedConstraint(_))))));}
    }
}

#[test]
fn pre_tactical_cache_is_current_on_off_execution_ticks_and_no_plan_is_claimed() {
    let mut bot=HierarchyBot::new(config()).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();run_to(&mut bot,0,30);
    let mut s=snapshot(31);s.units[0].health-=10.;bot.step(&s,&Default::default()).unwrap();
    let capture=bot.rescue_evidence().unwrap();assert_eq!(capture.observed_at(),Tick(31));
    assert!(!capture.assessment().tactical_plan_observed);
    let exact=capture.clone().bounded_until(Tick(200)).unwrap();
    assert!(bot.post_rescue_assessment_bound(Tick(31),77,exact).is_ok());
}

#[test]
fn actual_host_compares_full_current_facts_even_when_roles_and_escalations_are_unchanged() {
    use ach_core::terrain::{TerrainKnowledge,ElevationGrid,MovementLayer};
    for changed in 0..6 {
        let mut bot=HierarchyBot::new(config()).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();
        let mut base=snapshot(0);
        base.contacts.push(Contact {id:UnitId(99),position:Point2::new(400.,200.),identity:Some("definition-1".into()),health_fraction:None,
            visibility:Visibility::LineOfSight,age_seconds:0.,position_error:0.});
        base.known_terrain=Some(std::sync::Arc::new(TerrainKnowledge {schema_version:1,map_size:base.map_size,
            heights:ElevationGrid {cols:2,rows:2,origin_x:0.,origin_z:0.,step_x:1024.,step_z:1024.,values:vec![0.;4]},
            passability:vec![MovementLayer {movement_class:"bot".into(),cols:1,rows:1,cell_size_x:1024.,cell_size_z:1024.,passable:vec![true]}],metal_nodes:vec![]}));
        for tick in (0..=30).step_by(3) {let mut s=base.clone();s.tick=Tick(tick);bot.step(&s,&Default::default()).unwrap();}
        post_current(&mut bot);let answer=response(&bot,9);bot.submit_rescue_response(Tick(30),answer).unwrap();
        match changed {
            0=>base.units[0].health-=1.,1=>base.units[0].position.x+=1.,
            2=>base.contacts[0].position.x+=1.,3=>base.profiles.get_mut("definition-1").unwrap().cost.energy+=1.,
            4=>std::sync::Arc::make_mut(base.known_terrain.as_mut().unwrap()).heights.values[0]+=1.,
            _=>{let token=bot.roster.token(UnitId(1)).unwrap();bot.roster.transfer(UnitId(1),token,token.owner,Tick(31)).unwrap();}
        }
        for tick in (33..=60).step_by(3) {let mut s=base.clone();s.tick=Tick(tick);bot.step(&s,&Default::default()).unwrap();}
        let rescue=bot.rescue_parent().unwrap();assert_eq!(bot.mission().unwrap().revision,1,"mutation {changed}");
        assert_eq!(rescue.ledger().consumed_ids(),0);
        assert!(rescue.events().any(|e|matches!(e.stage,ParentStage::Refused(ParentRefusal::Ledger(
            ach_core::team::rescue_ledger::LedgerRefusal::Authority(ach_core::team::rescue_authority::RescueAuthorityRefusal::EvidenceChanged))))),"mutation {changed}: {:?}",rescue.events().collect::<Vec<_>>());
    }
}

#[test]
fn unavailable_full_cohort_cannot_be_recaptured_as_a_smaller_valid_assessment() {
    let mut bot=HierarchyBot::new(config()).unwrap();bot.enable_rescue_parent(Default::default()).unwrap();run_to(&mut bot,0,30);
    let mut s=snapshot(33);s.units.retain(|u|u.id!=UnitId(1));bot.step(&s,&Default::default()).unwrap();
    assert!(bot.rescue_evidence().is_none());
}
