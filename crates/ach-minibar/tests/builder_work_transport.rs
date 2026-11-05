//! Pure transport checks through StrategyController's emitter, no World/physics.
use ach_core::*;
use ach_minibar::commands::PendingActions;
use minibar::{
    strategy::{ActionCapabilities, CancelTarget, ReclaimTarget},
    ActionEmitter, EntityId, OrderMode, QueuedAction, Strategy, StrategyCadence,
    StrategyController, StrategyObservation, Vec2,
};
use std::collections::{BTreeMap, BTreeSet};

fn snapshot() -> ActorSnapshot {
    let mut s = ActorSnapshot::empty(0, Tick(0), Point2::new(1000., 1000.));
    for (id, role, active, health) in [
        (1, UnitRole::Builder, true, 100.),
        (2, UnitRole::Structure, false, 30.),
        (3, UnitRole::Combat, true, 50.),
    ] {
        s.units.push(OwnUnit {
            id: UnitId(id),
            definition: format!("unit{id}"),
            position: Point2::new(100. + id as f32 * 20., 100.),
            health,
            max_health: 100.,
            active,
            role,
            range: 0.,
            speed: 0.,
        });
    }
    s
}
fn capabilities() -> ActionCapabilities {
    ActionCapabilities {
        assist: true,
        repair: true,
        reclaim: true,
        cancel: true,
        ..Default::default()
    }
}
fn pending() -> PendingActions {
    let mut p = PendingActions::default();
    p.set_builder_work_capabilities(BTreeMap::from([(UnitId(1), capabilities())]));
    p
}
struct Emit {
    pending: PendingActions,
    s: ActorSnapshot,
    p: CommandProposal,
    error: Option<String>,
}
impl Strategy for Emit {
    fn update(&mut self, _: &StrategyObservation, emitter: &mut ActionEmitter) {
        self.error = self
            .pending
            .emit(&self.p, &self.s, emitter)
            .err()
            .map(|e| e.to_string());
    }
}
fn emit(
    pending: PendingActions,
    s: ActorSnapshot,
    work: BuilderWorkKind,
    owner: u64,
) -> (Vec<QueuedAction>, Option<String>) {
    let p = CommandProposal {
        id: ProposalId(7),
        owner: ControllerId(owner),
        epoch: 1,
        mission: None,
        valid_until: Tick(10),
        command: CoreCommand::BuilderWork {
            builder: UnitId(1),
            work,
        },
    };
    let mut controller = StrategyController::new(
        0,
        StrategyCadence::EVERY_TICK,
        Emit {
            pending,
            s,
            p,
            error: None,
        },
    );
    let observation = StrategyObservation {
        tick: 0,
        side: 0,
        map_size: Vec2::new(1000., 1000.),
        metal: Default::default(),
        energy: Default::default(),
        entities: vec![],
        fire_intents: vec![],
        resource_sites: vec![],
    };
    let actions = controller.poll(&observation);
    (actions, controller.strategy().error.clone())
}
fn cancelled_first(actions: &[QueuedAction]) {
    assert_eq!(actions.len(), 2);
    assert!(
        matches!(actions[0].action,minibar::StrategyAction::Cancel{target:CancelTarget::Orders{entity}} if entity==EntityId::from_raw(1))
    );
    assert!(actions[0].sequence < actions[1].sequence);
}

#[test]
fn assist_and_repair_cancel_old_orders_before_exact_native_translation() {
    let (actions, error) = emit(
        pending(),
        snapshot(),
        BuilderWorkKind::Assist { target: UnitId(2) },
        3,
    );
    assert!(error.is_none());
    cancelled_first(&actions);
    assert!(
        matches!(&actions[1].action,minibar::StrategyAction::Assist{entities,target,mode:OrderMode::Replace} if entities==&vec![EntityId::from_raw(1)]&&*target==EntityId::from_raw(2))
    );
    let (actions, error) = emit(
        pending(),
        snapshot(),
        BuilderWorkKind::Repair { target: UnitId(3) },
        3,
    );
    assert!(error.is_none());
    cancelled_first(&actions);
    assert!(
        matches!(&actions[1].action,minibar::StrategyAction::Repair{entities,target,mode:OrderMode::Replace} if entities==&vec![EntityId::from_raw(1)]&&*target==EntityId::from_raw(3))
    );
}

#[test]
fn reclaim_requires_explicit_current_disclosure_and_translates_without_a_private_lookup() {
    let work = BuilderWorkKind::Reclaim { target: UnitId(99) };
    let (actions, error) = emit(pending(), snapshot(), work.clone(), 3);
    assert!(error.is_some());
    assert!(actions.is_empty());
    let mut p = pending();
    p.set_legal_reclaim_targets(BTreeSet::from([UnitId(99)]));
    let (actions, error) = emit(p, snapshot(), work.clone(), 3);
    assert!(error.is_none());
    cancelled_first(&actions);
    assert!(
        matches!(&actions[1].action,minibar::StrategyAction::Reclaim{entities,target:ReclaimTarget::Entity{entity},mode:OrderMode::Replace} if entities==&vec![EntityId::from_raw(1)]&&*entity==EntityId::from_raw(99))
    );
    let mut p = pending();
    p.set_legal_reclaim_targets(BTreeSet::from([UnitId(99)]));
    p.set_legal_reclaim_targets(BTreeSet::new());
    assert!(
        emit(p, snapshot(), work, 3).0.is_empty(),
        "replacement set revokes old disclosure"
    );
}

#[test]
fn wrong_owner_inactive_builder_and_unproven_native_capabilities_emit_nothing() {
    let work = BuilderWorkKind::Repair { target: UnitId(3) };
    assert!(emit(pending(), snapshot(), work.clone(), 4).0.is_empty());
    let mut s = snapshot();
    s.units[0].active = false;
    assert!(emit(pending(), s, work.clone(), 3).0.is_empty());
    let mut s = snapshot();
    s.units[0].role = UnitRole::Combat;
    assert!(emit(pending(), s, work.clone(), 3).0.is_empty());
    assert!(emit(PendingActions::default(), snapshot(), work.clone(), 3)
        .0
        .is_empty());
    for caps in [
        ActionCapabilities {
            repair: false,
            ..capabilities()
        },
        ActionCapabilities {
            cancel: false,
            ..capabilities()
        },
    ] {
        let mut p = pending();
        p.set_builder_work_capabilities(BTreeMap::from([(UnitId(1), caps)]));
        assert!(emit(p, snapshot(), work.clone(), 3).0.is_empty());
    }
}

#[test]
fn assist_and_repair_refuse_foreign_wrong_lifecycle_healthy_and_self_targets() {
    for work in [
        BuilderWorkKind::Assist { target: UnitId(99) },
        BuilderWorkKind::Repair { target: UnitId(99) },
        BuilderWorkKind::Assist { target: UnitId(3) },
        BuilderWorkKind::Repair { target: UnitId(2) },
        BuilderWorkKind::Repair { target: UnitId(1) },
    ] {
        let (actions, error) = emit(pending(), snapshot(), work, 3);
        assert!(actions.is_empty());
        assert!(error.is_some());
    }
    let mut s = snapshot();
    s.units[2].health = 100.;
    assert!(emit(
        pending(),
        s,
        BuilderWorkKind::Repair { target: UnitId(3) },
        3
    )
    .0
    .is_empty());
    let mut p = pending();
    p.set_builder_work_capabilities(BTreeMap::from([(
        UnitId(1),
        ActionCapabilities {
            assist: false,
            ..capabilities()
        },
    )]));
    assert!(emit(
        p,
        snapshot(),
        BuilderWorkKind::Assist { target: UnitId(2) },
        3
    )
    .0
    .is_empty());
}
