//! Referee-only outcomes. Nothing in this module is fed to the acting core.
use crate::ResourceTotals;
use ach_core::*;
use minibar::World;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Loss {
    tick: Tick,
    side: u8,
    position: Point2,
    combat: bool,
    resources: ResourceTotals,
}

/// Referee-only identity history. Reinforcements do not offset destroyed units.
#[derive(Default)]
pub(crate) struct LossLedger {
    before: BTreeMap<u64, (u8, Point2, bool, ResourceTotals)>,
    before_tick: Option<u64>,
    destroyed: BTreeMap<u64, Loss>,
}
impl LossLedger {
    pub(crate) fn before_step(&mut self, w: &World) {
        self.before_tick = Some(w.tick);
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
                        w.catalog
                            .get(u.definition)
                            .map_or(ResourceTotals::default(), |d| ResourceTotals {
                                metal: d.metal_cost as f64,
                                energy: d.energy_cost as f64,
                            }),
                    ),
                )
            })
            .collect();
    }
    pub(crate) fn after_step(&mut self, w: &World) {
        for event in &w.events {
            if let minibar::WorldEvent::EntityDestroyed { entity } = event
                && let Some(&(side, position, combat, resources)) =
                    self.before.get(&entity.to_raw())
            {
                self.destroyed.entry(entity.to_raw()).or_insert(Loss {
                    tick: Tick(w.tick),
                    side,
                    position,
                    combat,
                    resources,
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
    pub(crate) fn resources(&self, side: u8) -> ResourceTotals {
        self.destroyed
            .values()
            .filter(|loss| loss.side == side && loss.combat)
            .fold(ResourceTotals::default(), |mut total, loss| {
                total.metal += loss.resources.metal;
                total.energy += loss.resources.energy;
                total
            })
    }
    /// Combat losses not present in the initial identity-backed roster.
    pub(crate) fn reinforcement_resources(&self, side: u8, initial_roster: &BTreeSet<u64>) -> ResourceTotals {
        self.destroyed.iter()
            .filter(|(id, loss)| loss.side == side && loss.combat && !initial_roster.contains(id))
            .fold(ResourceTotals::default(), |mut total, (_, loss)| {
                total.metal += loss.resources.metal;
                total.energy += loss.resources.energy;
                total
            })
    }
    pub(crate) fn noncombat_count(&self, side: u8) -> usize {
        self.destroyed.values().filter(|loss| loss.side == side && !loss.combat).count()
    }
    pub(crate) fn noncombat_resources(&self, side: u8) -> ResourceTotals {
        self.destroyed.values().filter(|loss| loss.side == side && !loss.combat)
            .fold(ResourceTotals::default(), |mut total, loss| {
                total.metal += loss.resources.metal;
                total.energy += loss.resources.energy;
                total
            })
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
        SuccessCondition::SettleFormation { ref stations, .. } => {
            if w.tick >= order.deadline.0
                || w.tick >= order.expires.0
                || losses.before_tick.and_then(|t| t.checked_add(1)) != Some(w.tick)
            {
                return false;
            }
            let Ok(mut snapshot) = crate::actor_snapshot(w, side) else {
                return false;
            };
            let Ok(terrain) = crate::terrain_knowledge::from_compiled_map(&w.map) else {
                return false;
            };
            snapshot.known_terrain = Some(terrain);
            snapshot.known_static_blockers =
                Some(crate::terrain_knowledge::static_blocker_inventory(&w.map));
            if crate::observation::disclose_static_footprints(&w.catalog, &mut snapshot).is_err() {
                return false;
            }
            for unit in &snapshot.units {
                if let Some((old_side, from, _, _)) = losses
                    .before
                    .get(&unit.id.0)
                    .filter(|(old_side, _, _, _)| *old_side == side)
                {
                    let _ = old_side;
                    if let Some(motion) = snapshot.own_kinematics.get_mut(&unit.id) {
                        motion.realized_velocity = Some(Point2::new(
                            (unit.position.x - from.x) * 30.,
                            (unit.position.z - from.z) * 30.,
                        ));
                    }
                }
            }
            let controlled = stations.iter().map(|p| p.unit).collect::<Vec<_>>();
            ach_core::brains::refuge_formation::inspect(order, &snapshot, &controlled).settled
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

pub(crate) fn combat_resources(w: &World, side: u8) -> ResourceTotals {
    w.entities
        .iter()
        .filter(|(_, unit)| unit.owner == side && unit.is_active())
        .filter_map(|(_, unit)| w.catalog.get(unit.definition))
        .filter(|def| crate::observation::role(def) == UnitRole::Combat)
        .fold(ResourceTotals::default(), |mut total, def| {
            total.metal += def.metal_cost as f64;
            total.energy += def.energy_cost as f64;
            total
        })
}

/// Resource cost weighted by health of active combat units. This is a damage
/// proxy, not a forecast of combat effectiveness or readiness to execute orders.
/// Invalid or unavailable health/cost facts make the whole measurement unknown.
pub(crate) fn combat_health_weighted_resources(w: &World, side: u8) -> Option<ResourceTotals> {
    health_weighted_resources(w, side, None)
}

/// Bind the initial roster to stable generational entity identities so later
/// reinforcements cannot replace a damaged or destroyed original.
pub(crate) fn initial_combat_roster(w: &World, side: u8) -> Option<BTreeSet<u64>> {
    let mut roster = BTreeSet::new();
    for (id, unit) in w.entities.iter().filter(|(_, unit)| unit.owner == side && unit.is_active()) {
        let def = w.catalog.get(unit.definition)?;
        if crate::observation::role(def) == UnitRole::Combat {
            roster.insert(id.to_raw());
        }
    }
    Some(roster)
}

pub(crate) fn initial_combat_health_weighted_resources(
    w: &World,
    side: u8,
    roster: &BTreeSet<u64>,
) -> Option<ResourceTotals> {
    health_weighted_resources(w, side, Some(roster))
}

fn health_weighted_resources(w: &World, side: u8, roster: Option<&BTreeSet<u64>>) -> Option<ResourceTotals> {
    let mut total = ResourceTotals::default();
    for (id, unit) in w.entities.iter().filter(|(_, unit)| unit.owner == side && unit.is_active()) {
        if roster.is_some_and(|ids| !ids.contains(&id.to_raw())) { continue; }
        let def = w.catalog.get(unit.definition)?;
        if crate::observation::role(def) != UnitRole::Combat { continue; }
        let max_health = f64::from(def.health);
        let metal = f64::from(def.metal_cost);
        let energy = f64::from(def.energy_cost);
        if !max_health.is_finite() || max_health <= 0.0 || !unit.health.is_finite()
            || !metal.is_finite() || metal < 0.0 || !energy.is_finite() || energy < 0.0 {
            return None;
        }
        let health = (unit.health / max_health).clamp(0.0, 1.0);
        total.metal += metal * health;
        total.energy += energy * health;
    }
    Some(total)
}

pub(crate) fn minimum_combat_value(w: &World, side: u8) -> f64 {
    w.entities
        .iter()
        .filter(|(_, unit)| unit.owner == side && unit.is_active())
        .filter_map(|(_, unit)| w.catalog.get(unit.definition))
        .filter(|def| crate::observation::role(def) == UnitRole::Combat)
        .map(|def| def.metal_cost as f64 + def.energy_cost as f64 / 60.0)
        .reduce(f64::min)
        .unwrap_or(0.0)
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
    fn readiness_weights_remaining_health_and_noncombat_losses_are_not_erased() {
        let mut combat = crate::fixtures::synthetic_unit("readiness-combat", 100.0);
        combat.metal_cost = 100.0;
        combat.energy_cost = 600.0;
        let mut builder = crate::fixtures::synthetic_unit("readiness-builder", 0.0);
        builder.strategic.is_builder = true;
        builder.metal_cost = 80.0;
        builder.energy_cost = 120.0;
        let catalog = std::sync::Arc::new(minibar::WorldCatalog::new(vec![combat, builder]).unwrap());
        let mut world = World::new(crate::fixtures::flat_map(1024.0, 512.0), catalog, minibar::WorldConfig::default()).unwrap();
        let fighter = world.spawn_active(0, world.catalog.id("readiness-combat").unwrap(), Vec2::new(200.0, 200.0), BuildFacing::East).unwrap();
        let original = world.spawn_active(0, world.catalog.id("readiness-builder").unwrap(), Vec2::new(300.0, 200.0), BuildFacing::East).unwrap();
        let initial_roster = initial_combat_roster(&world, 0).unwrap();
        let mut losses = LossLedger::default();
        losses.before_step(&world);
        world.entities.get_mut(fighter).unwrap().health = 50.0;
        assert!(world.destroy_entity(original));
        losses.after_step(&world);
        world.spawn_active(0, world.catalog.id("readiness-builder").unwrap(), Vec2::new(400.0, 200.0), BuildFacing::East).unwrap();
        world.spawn_active(0, world.catalog.id("readiness-combat").unwrap(), Vec2::new(500.0, 200.0), BuildFacing::East).unwrap();
        let readiness = combat_health_weighted_resources(&world, 0).unwrap();
        assert_eq!(readiness, ResourceTotals { metal: 125.0, energy: 750.0 });
        assert_eq!(initial_combat_health_weighted_resources(&world, 0, &initial_roster), Some(ResourceTotals { metal: 25.0, energy: 150.0 }));
        assert_eq!(losses.noncombat_count(0), 1);
        assert_eq!(losses.noncombat_resources(0), ResourceTotals { metal: 80.0, energy: 120.0 });
        assert_eq!(losses.count(0), 0);
        let replacement = world.spawn_active(0, world.catalog.id("readiness-combat").unwrap(), Vec2::new(600.0, 200.0), BuildFacing::East).unwrap();
        losses.before_step(&world);
        assert!(world.destroy_entity(fighter));
        assert!(world.destroy_entity(replacement));
        losses.after_step(&world);
        assert_eq!(losses.resources(0), ResourceTotals { metal: 200.0, energy: 1200.0 });
        assert_eq!(losses.reinforcement_resources(0, &initial_roster), ResourceTotals { metal: 100.0, energy: 600.0 });
    }

    #[test]
    fn source_costs_include_unarmed_combat_and_exclude_builders() {
        let mut expensive = crate::fixtures::synthetic_unit("expensive", 100.0);
        expensive.metal_cost = 250.0;
        expensive.energy_cost = 6000.0;
        let mut recon = crate::fixtures::synthetic_unit("recon", 0.0);
        recon.weapons.clear();
        recon.metal_cost = 30.0;
        recon.energy_cost = 120.0;
        let mut builder = crate::fixtures::synthetic_unit("builder", 0.0);
        builder.strategic.is_builder = true;
        builder.metal_cost = 999.0;
        let catalog = std::sync::Arc::new(
            minibar::WorldCatalog::new(vec![expensive, recon, builder]).unwrap(),
        );
        let mut world = World::new(
            crate::fixtures::flat_map(1024.0, 512.0),
            catalog,
            minibar::WorldConfig::default(),
        )
        .unwrap();
        let mut expensive_id = None;
        for (index, name) in ["expensive", "recon", "builder"].into_iter().enumerate() {
            let id = world
                .spawn_active(
                    0,
                    world.catalog.id(name).unwrap(),
                    Vec2::new(200.0 + 100.0 * index as f32, 200.0),
                    BuildFacing::East,
                )
                .unwrap();
            if name == "expensive" {
                expensive_id = Some(id);
            }
        }
        assert_eq!(
            combat_resources(&world, 0),
            ResourceTotals {
                metal: 280.0,
                energy: 6120.0
            }
        );
        let mut ledger = LossLedger::default();
        ledger.before_step(&world);
        world.destroy_entity(expensive_id.unwrap());
        ledger.after_step(&world);
        ledger.after_step(&world);
        assert_eq!(
            ledger.resources(0),
            ResourceTotals {
                metal: 250.0,
                energy: 6000.0
            }
        );
        assert_eq!(
            combat_resources(&world, 0),
            ResourceTotals {
                metal: 30.0,
                energy: 120.0
            }
        );
    }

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
        assert_eq!(
            losses.resources(0),
            ResourceTotals {
                metal: 40.0,
                energy: 20.0
            }
        );
        assert_eq!(
            combat_resources(&world, 0),
            ResourceTotals {
                metal: 40.0,
                energy: 20.0
            }
        );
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
