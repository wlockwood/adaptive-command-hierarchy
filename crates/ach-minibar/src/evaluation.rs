//! Referee-only outcomes. Nothing in this module is fed to the acting core.
use ach_core::*;
use minibar::World;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Loss {
    tick: Tick,
    side: u8,
    position: Point2,
    combat: bool,
}

/// Referee-only identity history. Reinforcements do not offset destroyed units.
#[derive(Default)]
pub(crate) struct LossLedger {
    before: BTreeMap<u64, (u8, Point2, bool)>,
    destroyed: BTreeMap<u64, Loss>,
}
impl LossLedger {
    pub(crate) fn before_step(&mut self, w: &World) {
        self.before = w
            .entities
            .iter()
            .filter(|(_, u)| u.is_active())
            .map(|(id, u)| {
                (
                    id.to_raw(),
                    (
                        u.owner,
                        Point2::new(u.position.x, u.position.z),
                        w.catalog
                            .get(u.definition)
                            .is_some_and(|d| crate::observation::role(d) == UnitRole::Combat),
                    ),
                )
            })
            .collect();
    }
    pub(crate) fn after_step(&mut self, w: &World) {
        for event in &w.events {
            if let minibar::WorldEvent::EntityDestroyed { entity } = event
                && let Some(&(side, position, combat)) = self.before.get(&entity.to_raw())
            {
                self.destroyed.entry(entity.to_raw()).or_insert(Loss {
                    tick: Tick(w.tick),
                    side,
                    position,
                    combat,
                });
            }
        }
    }
    pub(crate) fn count(&self, side: u8) -> usize {
        self.destroyed
            .values()
            .filter(|loss| loss.side == side && loss.combat)
            .count()
    }
    pub(crate) fn in_region(
        &self,
        side: u8,
        region: Region,
        issued: Tick,
        deadline: Tick,
    ) -> usize {
        self.destroyed
            .values()
            .filter(|loss| {
                loss.side == side
                    && loss.combat
                    && loss.tick >= issued
                    && loss.tick <= deadline
                    && region.contains(loss.position)
            })
            .count()
    }
    pub(crate) fn contains(&self, unit: UnitId, issued: Tick, deadline: Tick) -> bool {
        self.destroyed
            .get(&unit.0)
            .is_some_and(|loss| loss.tick >= issued && loss.tick <= deadline)
    }

    pub(crate) fn contains_entity(&self, unit: UnitId) -> bool {
        self.destroyed.contains_key(&unit.0)
    }
}

pub(crate) fn objective_met(
    w: &World,
    side: u8,
    order: &MissionOrder,
    losses: &LossLedger,
    violations: usize,
) -> bool {
    match order.success {
        SuccessCondition::ProtectUntil { target, tick } => {
            w.tick == tick.0
                && tick <= order.deadline
                && w.entities
                    .get(minibar::EntityId::from_raw(target.0))
                    .is_some_and(|u| u.owner == side && u.is_active())
        }
        SuccessCondition::OccupyUntil { region, tick } => {
            w.tick >= tick.0
                && tick <= order.deadline
                && violations == 0
                && controls_region(w, side, region)
        }
        SuccessCondition::Reach { region } => {
            w.tick <= order.deadline.0 && all_reached(w, side, region)
        }
        SuccessCondition::Destroy { target } => {
            losses.contains(target, order.issued, order.deadline)
        }
        SuccessCondition::Attrition {
            region,
            min_enemy_losses,
        } => {
            losses.in_region(1 - side, region, order.issued, order.deadline)
                >= min_enemy_losses as usize
        }
    }
}

fn all_reached(w: &World, side: u8, region: Region) -> bool {
    let own: Vec<_> = w
        .entities
        .iter()
        .filter(|(_, u)| {
            u.owner == side
                && u.is_active()
                && w.catalog
                    .get(u.definition)
                    .is_some_and(|d| crate::observation::role(d) == UnitRole::Combat)
        })
        .collect();
    !own.is_empty()
        && own
            .iter()
            .all(|(_, u)| region.contains(Point2::new(u.position.x, u.position.z)))
}
pub fn combat_count(w: &World, side: u8) -> usize {
    w.entities
        .iter()
        .filter(|(_, u)| {
            u.owner == side
                && u.is_active()
                && w.catalog
                    .get(u.definition)
                    .is_some_and(|d| crate::observation::role(d) == UnitRole::Combat)
        })
        .count()
}
pub fn controls_region(w: &World, side: u8, region: Region) -> bool {
    let mut friendly = false;
    for (_, u) in w
        .entities
        .iter()
        .filter(|(_, u)| u.is_active() && u.owner < 2)
    {
        let Some(d) = w.catalog.get(u.definition) else {
            continue;
        };
        if crate::observation::role(d) != UnitRole::Combat {
            continue;
        }
        if region.contains(Point2::new(u.position.x, u.position.z)) {
            if u.owner != side {
                return false;
            }
            friendly = true;
        }
    }
    friendly
}
#[cfg(test)]
mod tests {
    use super::*;
    use minibar::{Vec2, placement::BuildFacing};

    #[test]
    fn asset_identity_survives_referee_history_without_counting_as_combat_loss() {
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-factory").unwrap();
        let original = world
            .spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East)
            .unwrap();
        let mut losses = LossLedger::default();
        losses.before_step(&world);
        assert!(world.destroy_entity(original));
        losses.after_step(&world);
        let replacement = world
            .spawn_active(0, def, Vec2::new(240.0, 200.0), BuildFacing::East)
            .unwrap();
        assert_ne!(original, replacement);
        assert_eq!(losses.count(0), 0);
        assert!(losses.contains(UnitId(original.to_raw()), Tick(0), Tick(1)));
        let region = Region {
            center: Point2::new(220.0, 200.0),
            radius: 200.0,
        };
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Defend,
            Tick(0),
            Tick(2),
            region,
        );
        order.deadline = Tick(1);
        order.target = Some(UnitId(original.to_raw()));
        order.success = SuccessCondition::ProtectUntil {
            target: UnitId(original.to_raw()),
            tick: Tick(1),
        };
        world.tick = 1;
        assert!(!objective_met(&world, 0, &order, &losses, 0));
        order.success = SuccessCondition::Destroy {
            target: UnitId(original.to_raw()),
        };
        assert!(objective_met(&world, 1, &order, &losses, 0));
    }

    #[test]
    fn destruction_proof_is_bound_to_the_exact_target_identity() {
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-factory").unwrap();
        let target = world
            .spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East)
            .unwrap();
        let distractor = world
            .spawn_active(0, def, Vec2::new(280.0, 200.0), BuildFacing::East)
            .unwrap();
        let mut losses = LossLedger::default();
        losses.before_step(&world);
        assert!(world.destroy_entity(distractor));
        losses.after_step(&world);

        assert!(losses.contains_entity(UnitId(distractor.to_raw())));
        assert!(!losses.contains_entity(UnitId(target.to_raw())));
    }

    #[test]
    fn replacing_a_destroyed_unit_does_not_erase_the_casualty() {
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-ranger").unwrap();
        let first = world
            .spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East)
            .unwrap();
        let mut losses = LossLedger::default();
        losses.before_step(&world);
        assert!(world.destroy_entity(first));
        world
            .spawn_active(0, def, Vec2::new(210.0, 200.0), BuildFacing::East)
            .unwrap();
        losses.after_step(&world);
        assert_eq!(combat_count(&world, 0), 1);
        assert_eq!(losses.count(0), 1);
        // Re-reading a frame is harmless and cannot count the same identity twice.
        losses.after_step(&world);
        assert_eq!(losses.count(0), 1);
        assert_eq!(
            losses.in_region(
                0,
                Region {
                    center: Point2::new(200.0, 200.0),
                    radius: 10.0
                },
                Tick(0),
                Tick(1)
            ),
            1
        );
        assert_eq!(
            losses.in_region(
                0,
                Region {
                    center: Point2::new(400.0, 200.0),
                    radius: 10.0
                },
                Tick(0),
                Tick(1)
            ),
            0
        );
        assert_eq!(
            losses.in_region(
                0,
                Region {
                    center: Point2::new(200.0, 200.0),
                    radius: 10.0
                },
                Tick(1),
                Tick(2)
            ),
            0
        );
    }

    #[test]
    fn referee_uses_the_typed_goal_and_its_deadline() {
        let mut world = crate::fixtures::test_world();
        let def = world.catalog.id("fixture-ranger").unwrap();
        world
            .spawn_active(0, def, Vec2::new(200.0, 200.0), BuildFacing::East)
            .unwrap();
        let foe = world
            .spawn_active(1, def, Vec2::new(240.0, 200.0), BuildFacing::West)
            .unwrap();
        let region = Region {
            center: Point2::new(200.0, 200.0),
            radius: 10.0,
        };
        let mut order = MissionOrder::new(
            MissionId(1),
            1,
            MissionKind::Withdraw,
            Tick(0),
            Tick(20),
            region,
        );
        order.deadline = Tick(10);
        order.success = SuccessCondition::Reach { region };
        let mut losses = LossLedger::default();
        world.tick = 10;
        assert!(objective_met(&world, 0, &order, &losses, 0));
        world.tick = 11;
        assert!(!objective_met(&world, 0, &order, &losses, 0));
        world.tick = 5;
        losses.before_step(&world);
        world.destroy_entity(foe);
        losses.after_step(&world);
        order.success = SuccessCondition::Attrition {
            region,
            min_enemy_losses: 1,
        };
        assert!(
            !objective_met(&world, 0, &order, &losses, 0),
            "outside-region death cannot satisfy the goal"
        );
        order.success = SuccessCondition::Attrition {
            region: Region {
                center: Point2::new(240.0, 200.0),
                radius: 10.0,
            },
            min_enemy_losses: 1,
        };
        assert!(objective_met(&world, 0, &order, &losses, 0));
        order.issued = Tick(6);
        assert!(
            !objective_met(&world, 0, &order, &losses, 0),
            "pre-order death cannot satisfy the goal"
        );
    }
}
