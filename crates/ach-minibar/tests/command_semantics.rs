use ach_minibar::fixtures::*;
use minibar::placement::BuildFacing;
use minibar::strategy::AttackTarget;
use minibar::{EntityId, OrderMode, QueuedAction, StrategyAction, Vec2, World};
fn spawn(w: &mut World, side: u8, x: f32) -> EntityId {
    let d = w.catalog.id("fixture-ranger").unwrap();
    w.spawn_active(side, d, Vec2::new(x, 200.0), BuildFacing::East)
        .unwrap()
}
fn act(w: &mut World, seq: u64, action: StrategyAction) {
    w.enqueue_action(QueuedAction {
        side: 0,
        sequence: seq,
        apply_at_tick: w.tick,
        action,
    });
}
#[test]
fn move_replace_clears_attack_and_attack_replace_clears_move() {
    let mut w = test_world();
    let u = spawn(&mut w, 0, 200.0);
    let e = spawn(&mut w, 1, 500.0);
    act(
        &mut w,
        1,
        StrategyAction::Attack {
            entities: vec![u],
            target: AttackTarget::Entity { entity: e },
            mode: OrderMode::Replace,
        },
    );
    w.step();
    assert!(w.attack_order(u).is_some());
    act(
        &mut w,
        2,
        StrategyAction::Move {
            entities: vec![u],
            destination: Vec2::new(250.0, 200.0),
            mode: OrderMode::Replace,
        },
    );
    w.step();
    assert!(w.attack_order(u).is_none());
    assert!(!w.planned_route(u).is_empty());
    act(
        &mut w,
        3,
        StrategyAction::Attack {
            entities: vec![u],
            target: AttackTarget::Entity { entity: e },
            mode: OrderMode::Replace,
        },
    );
    w.step();
    assert!(w.planned_route(u).is_empty());
}
#[test]
fn completed_route_with_lingering_attack_pursues() {
    let mut w = test_world();
    let u = spawn(&mut w, 0, 200.0);
    let e = spawn(&mut w, 1, 500.0);
    act(
        &mut w,
        1,
        StrategyAction::Move {
            entities: vec![u],
            destination: Vec2::new(200.0, 200.0),
            mode: OrderMode::Replace,
        },
    );
    act(
        &mut w,
        2,
        StrategyAction::Attack {
            entities: vec![u],
            target: AttackTarget::Entity { entity: e },
            mode: OrderMode::Append,
        },
    );
    for _ in 0..90 {
        w.step();
    }
    assert!(w.entities.get(u).unwrap().position.x > 220.0);
}
#[test]
fn hold_after_completed_move_without_attack_does_not_pursue() {
    let mut w = test_world();
    let u = spawn(&mut w, 0, 200.0);
    spawn(&mut w, 1, 500.0);
    act(
        &mut w,
        1,
        StrategyAction::Move {
            entities: vec![u],
            destination: Vec2::new(200.0, 200.0),
            mode: OrderMode::Replace,
        },
    );
    for _ in 0..90 {
        w.step();
    }
    assert!((w.entities.get(u).unwrap().position.x - 200.0).abs() < 8.0);
}
#[test]
fn idle_auto_acquire_fires_in_range_without_chasing() {
    let mut w = test_world();
    let u = spawn(&mut w, 0, 200.0);
    let e = spawn(&mut w, 1, 280.0);
    let initial_health = w.entities.get(e).unwrap().health;
    for _ in 0..30 {
        w.step();
    }
    assert!(w.entities.get(e).unwrap().health < initial_health);
    assert!((w.entities.get(u).unwrap().position.x - 200.0).abs() < 8.0);
}
#[test]
fn extra_actor_observation_does_not_change_hash() {
    let mut a = test_world();
    let mut b = test_world();
    for w in [&mut a, &mut b] {
        spawn(w, 0, 200.0);
        spawn(w, 1, 500.0);
    }
    for _ in 0..90 {
        a.observation(0).unwrap();
        b.observation(0).unwrap();
        b.observation(0).unwrap();
        a.step();
        b.step();
        assert_eq!(a.state_hash(), b.state_hash());
    }
}
