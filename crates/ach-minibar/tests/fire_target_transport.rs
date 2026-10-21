use ach_core::*;
use ach_minibar::{actor_snapshot, commands::PendingActions, fixtures::*};
use minibar::placement::BuildFacing;
use minibar::{
    ActionEmitter, EntityId, Strategy, StrategyAction, StrategyCadence, StrategyController,
    StrategyObservation, Vec2, World,
};
struct Transport {
    pending: PendingActions,
    snapshot: ActorSnapshot,
    proposals: Vec<CommandProposal>,
}
impl Strategy for Transport {
    fn update(&mut self, _: &StrategyObservation, e: &mut ActionEmitter) {
        for p in self.proposals.drain(..) {
            if let Err(reason) = self.pending.emit(&p, &self.snapshot, e) {
                self.pending.reject(p.id, reason.to_string());
            }
        }
    }
}
fn harness(w: &World) -> StrategyController<Transport> {
    StrategyController::new(
        0,
        StrategyCadence::EVERY_TICK,
        Transport {
            pending: PendingActions::default(),
            snapshot: actor_snapshot(w, 0).unwrap(),
            proposals: vec![],
        },
    )
}
fn p(id: u64, command: CoreCommand) -> CommandProposal {
    CommandProposal {
        id: ProposalId(id),
        owner: ControllerId(10),
        epoch: 1,
        mission: None,
        valid_until: Tick(5000),
        command,
    }
}
fn fire(id: u64, s: EntityId, t: Option<EntityId>) -> CommandProposal {
    p(
        id,
        CoreCommand::SetFireTarget {
            unit: UnitId(s.to_raw()),
            target: t.map(|id| UnitId(id.to_raw())),
        },
    )
}
fn movement(id: u64, s: EntityId, destination: Point2) -> CommandProposal {
    p(
        id,
        CoreCommand::CombatIntent {
            unit: UnitId(s.to_raw()),
            destination: Some(destination),
            target: None,
            pursuit: false,
        },
    )
}
fn spawn(w: &mut World, side: u8, name: &str, point: Vec2) -> EntityId {
    let def = w.catalog.id(name).unwrap();
    w.spawn_active(side, def, point, BuildFacing::East).unwrap()
}
fn send(
    w: &mut World,
    h: &mut StrategyController<Transport>,
    proposals: Vec<CommandProposal>,
) -> (Vec<minibar::QueuedAction>, Vec<CommandResult>) {
    h.strategy_mut().snapshot = actor_snapshot(w, 0).unwrap();
    h.strategy_mut().proposals = proposals;
    let actions = h.poll(&w.observation(0).unwrap());
    w.enqueue_actions(actions.clone());
    w.step();
    let feedback = h.strategy_mut().pending.feedback(w, 0);
    (actions, feedback)
}
#[test]
fn standalone_fire_set_clear_changes_native_target_and_has_single_action_feedback() {
    let mut w = test_world();
    let s = spawn(&mut w, 0, "fixture-ranger", Vec2::new(200., 200.));
    let near = spawn(&mut w, 1, "fixture-factory", Vec2::new(250., 250.));
    let far = spawn(&mut w, 1, "fixture-factory", Vec2::new(290., 200.));
    let mut h = harness(&w);
    let (actions, feedback) = send(&mut w, &mut h, vec![fire(1, s, Some(far))]);
    assert_eq!(actions.len(), 1);
    assert!(matches!(actions[0].action,StrategyAction::SetFireTarget{target:Some(t),..} if t==far));
    assert_eq!(
        feedback,
        vec![CommandResult {
            proposal: ProposalId(1),
            accepted: true,
            reason: None
        }]
    );
    assert_eq!(w.fire_target(s), Some(far));
    for _ in 0..2 {
        w.step();
    }
    assert!(w.entities.get(far).unwrap().health < 1000.);
    assert_eq!(w.entities.get(near).unwrap().health, 1000.);
    assert_eq!(w.weapon_shot_sequences(s), Some(vec![1]));
    let (actions, feedback) = send(&mut w, &mut h, vec![fire(2, s, None)]);
    assert_eq!(actions.len(), 1);
    assert!(matches!(
        actions[0].action,
        StrategyAction::SetFireTarget { target: None, .. }
    ));
    assert!(feedback[0].accepted);
    assert_eq!(w.fire_target(s), None);
    for _ in 0..30 {
        w.step();
    }
    assert!(w.entities.get(near).unwrap().health < 1000.);
    assert_eq!(w.entities.get(s).unwrap().position, Vec2::new(200., 200.));
}
#[test]
fn scheduler_move_cancel_then_set_order_and_receipts_are_exact() {
    let mut w = test_world();
    let s = spawn(&mut w, 0, "fixture-ranger", Vec2::new(200., 200.));
    let t = spawn(&mut w, 1, "fixture-factory", Vec2::new(600., 200.));
    let mut h = harness(&w);
    let mut r = Roster::default();
    r.insert(UnitId(s.to_raw()), ControllerId(10), UnitRole::Combat)
        .unwrap();
    let mut sched = Scheduler::default();
    sched.submit(fire(2, s, Some(t)));
    sched.submit(movement(1, s, Point2::new(220., 200.)));
    let out = sched.drain(Tick(w.tick), &r);
    let (actions, feedback) = send(&mut w, &mut h, out);
    assert_eq!(actions.len(), 2);
    assert!(matches!(actions[0].action, StrategyAction::Move { .. }));
    assert!(matches!(
        actions[1].action,
        StrategyAction::SetFireTarget { .. }
    ));
    for f in feedback {
        sched.acknowledge(f).unwrap();
    }
    sched.submit(p(
        3,
        CoreCommand::CancelOrders {
            unit: UnitId(s.to_raw()),
        },
    ));
    sched.submit(fire(4, s, Some(t)));
    let out = sched.drain(Tick(w.tick), &r);
    let (actions, feedback) = send(&mut w, &mut h, out);
    assert_eq!(actions.len(), 2);
    assert!(matches!(actions[0].action, StrategyAction::Cancel { .. }));
    assert!(matches!(
        actions[1].action,
        StrategyAction::SetFireTarget { .. }
    ));
    assert_eq!(w.fire_target(s), Some(t));
    for f in feedback {
        sched.acknowledge(f).unwrap();
    }
    sched.submit(p(
        5,
        CoreCommand::CancelOrders {
            unit: UnitId(s.to_raw()),
        },
    ));
    sched.submit(fire(6, s, Some(t)));
    assert!(sched.drain(Tick(w.tick), &r).is_empty());
}
#[test]
fn native_route_exhaustion_keeps_fire_preference_without_chasing() {
    let mut w = test_world();
    let s = spawn(&mut w, 0, "fixture-ranger", Vec2::new(200., 200.));
    let t = spawn(&mut w, 1, "fixture-factory", Vec2::new(600., 200.));
    let mut h = harness(&w);
    let (_, feedback) = send(
        &mut w,
        &mut h,
        vec![movement(1, s, Point2::new(230., 200.)), fire(2, s, Some(t))],
    );
    assert!(feedback.iter().all(|f| f.accepted));
    for _ in 0..240 {
        w.step();
    }
    assert!(w.planned_route(s).is_empty());
    assert!((w.entities.get(s).unwrap().position.x - 230.).abs() < 1.);
    assert_eq!(w.fire_target(s), Some(t));
    assert_eq!(w.attack_order(s), None);
}
#[test]
fn stale_snapshot_and_native_rejection_share_redaction_without_losing_single_receipt() {
    for race in [false, true] {
        let mut w = test_world();
        let s = spawn(&mut w, 0, "fixture-ranger", Vec2::new(200., 200.));
        let t = spawn(&mut w, 1, "fixture-factory", Vec2::new(290., 200.));
        let mut h = harness(&w);
        if race {
            h.strategy_mut().snapshot = actor_snapshot(&w, 0).unwrap();
            w.destroy_entity(t);
        } else {
            for c in &mut h.strategy_mut().snapshot.contacts {
                c.visibility = Visibility::Ghost;
            }
        }
        h.strategy_mut().proposals = vec![fire(1, s, Some(t))];
        let actions = h.poll(&w.observation(0).unwrap());
        assert_eq!(actions.len(), usize::from(race));
        w.enqueue_actions(actions);
        w.step();
        let feedback = h.strategy_mut().pending.feedback(&w, 0);
        assert_eq!(
            feedback,
            vec![CommandResult {
                proposal: ProposalId(1),
                accepted: false,
                reason: Some("target_unavailable".into())
            }]
        );
        assert!(h.strategy_mut().pending.feedback(&w, 0).is_empty());
        assert_eq!(w.fire_target(s), None);
    }
}
#[test]
fn remembered_target_and_old_nonpursuit_combat_intent_still_reject_while_clear_is_independent() {
    let mut w = test_world();
    let s = spawn(&mut w, 0, "fixture-ranger", Vec2::new(200., 200.));
    let t = spawn(&mut w, 1, "fixture-factory", Vec2::new(290., 200.));
    let mut h = harness(&w);
    for c in &mut h.strategy_mut().snapshot.contacts {
        c.visibility = Visibility::Remembered;
    }
    h.strategy_mut().proposals = vec![
        fire(1, s, Some(t)),
        fire(2, s, None),
        p(
            3,
            CoreCommand::CombatIntent {
                unit: UnitId(s.to_raw()),
                destination: None,
                target: Some(Target::Entity {
                    unit: UnitId(t.to_raw()),
                }),
                pursuit: false,
            },
        ),
    ];
    let actions = h.poll(&w.observation(0).unwrap());
    assert_eq!(actions.len(), 1);
    assert!(matches!(
        actions[0].action,
        StrategyAction::SetFireTarget { target: None, .. }
    ));
    w.enqueue_actions(actions);
    w.step();
    let feedback = h.strategy_mut().pending.feedback(&w, 0);
    assert_eq!(feedback.len(), 3);
    assert!(
        feedback
            .iter()
            .any(|f| f.proposal == ProposalId(1)
                && f.reason.as_deref() == Some("target_unavailable"))
    );
    assert!(
        feedback
            .iter()
            .any(|f| f.proposal == ProposalId(2) && f.accepted)
    );
    assert!(feedback.iter().any(|f| {
        f.proposal == ProposalId(3)
            && f.reason
                .as_ref()
                .unwrap()
                .contains("explicit focus fire requires pursuit authority")
    }));
}
