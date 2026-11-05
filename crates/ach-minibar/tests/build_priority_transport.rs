//! Transport-only: no World/physics or episode stepping.
use ach_core::{opening::ConstructionId, *};
use ach_minibar::commands::PendingActions;
use minibar::{ActionEmitter, EntityId, QueuedAction, Strategy, StrategyCadence, StrategyController, StrategyObservation, Vec2};
use std::collections::BTreeMap;

struct Emit { pending: PendingActions, snapshot: ActorSnapshot, proposal: CommandProposal, error: Option<String> }
impl Strategy for Emit {
    fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
        self.error = self.pending.emit(&self.proposal, &self.snapshot, emitter).err().map(|e| e.to_string());
    }
}
fn emit(high: bool, owner: u64, epoch: u64, project: u64, expires: u64, bound: bool) -> (Vec<QueuedAction>, Option<String>) {
    let mut pending = PendingActions::default();
    if bound { pending.set_build_priority_assignments(BTreeMap::from([(UnitId(1), (ConstructionId(10), 1))])); }
    let mut snapshot = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    snapshot.units.push(OwnUnit { id: UnitId(1), definition: "builder".into(), position: Point2::new(20., 20.),
        health: 100., max_health: 100., active: true, role: UnitRole::Builder, range: 0., speed: 0. });
    let proposal = CommandProposal { id: ProposalId(1), owner: ControllerId(owner), epoch,
        mission: None, valid_until: Tick(10), command: CoreCommand::SetBuildPriority {
            builder: UnitId(1), project: ConstructionId(project), high, expires: Tick(expires) } };
    let mut controller = StrategyController::new(0, StrategyCadence::EVERY_TICK, Emit { pending, snapshot, proposal, error: None });
    let actions = controller.poll(&StrategyObservation { tick: 0, side: 0, map_size: Vec2::new(1000.,1000.),
        metal: Default::default(), energy: Default::default(), entities: vec![], fire_intents: vec![], resource_sites: vec![] });
    (actions, controller.strategy().error.clone())
}

#[test]
fn exact_priority_action_preserves_builder_project_lease_and_does_not_cancel_work() {
    let (actions, error) = emit(true, 3, 1, 10, 900, true);
    assert!(error.is_none());
    assert_eq!(actions.len(), 1);
    assert!(matches!(actions[0].action, minibar::StrategyAction::SetBuildPriority {
        builder, project_id: 10, high: true, expires: 900
    } if builder == EntityId::from_raw(1)));
}

#[test]
fn priority_rejects_foreign_controller_wrong_epoch_project_expiry_and_unbound_actor() {
    for (owner, epoch, project, expires, bound) in [(9,1,10,900,true), (3,2,10,900,true),
        (3,1,20,900,true), (3,1,10,901,true), (3,1,10,0,true), (3,1,10,900,false)] {
        let (actions, error) = emit(true, owner, epoch, project, expires, bound);
        assert!(actions.is_empty());
        assert!(error.is_some());
    }
}

#[test]
fn clear_is_idempotent_after_owned_project_disappears_but_cannot_clear_another_assignment() {
    let (actions, error) = emit(false, 3, 1, 10, 0, false);
    assert!(error.is_none());
    assert!(matches!(actions[0].action, minibar::StrategyAction::SetBuildPriority { high: false, .. }));
    assert!(emit(false, 3, 1, 20, 0, true).0.is_empty());
}
