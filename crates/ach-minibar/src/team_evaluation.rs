//! Referee-only objective clocks and assignment-at-destruction accounting.
use crate::{evaluation::LossLedger, side_host::EpisodeHost, *};
use ach_core::*;
use minibar::{StrategyController, World};
use std::collections::BTreeMap;
type Objective = (u8, PlatoonId, MissionKey);
#[derive(Default)]
pub(crate) struct TeamEvaluation {
    success: BTreeMap<Objective, Option<u64>>,
    before: BTreeMap<UnitId, (u8, Option<PlatoonId>, ResourceTotals)>,
    losses: BTreeMap<(u8, Option<PlatoonId>), (usize, ResourceTotals)>,
}
impl TeamEvaluation {
    pub fn before_step(&mut self, w: &World, controllers: &[StrategyController<EpisodeHost>]) {
        self.before.clear();
        for (side, c) in controllers.iter().enumerate() {
            let Some(team) = c.strategy().team() else {
                continue;
            };
            for (id, u) in w
                .entities
                .iter()
                .filter(|(_, u)| u.owner == side as u8 && u.is_active())
            {
                let Some(platoon) = team.assignments().assignment(UnitId(id.to_raw())) else {
                    continue;
                };
                let Some(d) = w.catalog.get(u.definition) else {
                    continue;
                };
                self.before.insert(
                    UnitId(id.to_raw()),
                    (
                        side as u8,
                        platoon,
                        ResourceTotals {
                            metal: d.metal_cost as f64,
                            energy: d.energy_cost as f64,
                        },
                    ),
                );
            }
        }
    }
    pub fn after_step(
        &mut self,
        w: &World,
        controllers: &[StrategyController<EpisodeHost>],
        losses: &LossLedger,
    ) {
        for event in &w.events {
            if let minibar::WorldEvent::EntityDestroyed { entity } = event
                && let Some((side, platoon, value)) = self.before.remove(&UnitId(entity.to_raw()))
            {
                let entry = self.losses.entry((side, platoon)).or_default();
                entry.0 += 1;
                entry.1.metal += value.metal;
                entry.1.energy += value.energy;
            }
        }
        for (side, c) in controllers.iter().enumerate() {
            let Some(team) = c.strategy().team() else {
                continue;
            };
            for (platoon, order, _, _) in team.missions() {
                let key = (
                    side as u8,
                    platoon,
                    MissionKey {
                        id: order.id,
                        revision: order.revision,
                    },
                );
                let tick = self.success.entry(key).or_default();
                if tick.is_none()
                    && crate::evaluation::objective_met(w, side as u8, &order, losses, 0)
                {
                    *tick = Some(w.tick);
                }
            }
        }
    }
    pub fn finish(
        &self,
        w: &World,
        controllers: &[StrategyController<EpisodeHost>],
        losses: &LossLedger,
        initial: [ResourceTotals; 2],
        minimum: [f64; 2],
    ) -> Result<(Vec<PlatoonOutcome>, Vec<TeamOutcome>), AdapterError> {
        let mut platoons = vec![];
        let mut teams = vec![];
        for (side, c) in controllers.iter().enumerate() {
            let Some(team) = c.strategy().team() else {
                continue;
            };
            let mut success = true;
            let mut completed = true;
            for (platoon, mission, status, reason) in team.missions() {
                let key = (
                    side as u8,
                    platoon,
                    MissionKey {
                        id: mission.id,
                        revision: mission.revision,
                    },
                );
                let first = self.success.get(&key).copied().flatten();
                let objective = first.is_some()
                    || crate::evaluation::objective_met(w, side as u8, &mission, losses, 0);
                let survivors = team
                    .assignments()
                    .members(Some(platoon))
                    .iter()
                    .filter(|id| {
                        w.entities
                            .get(minibar::EntityId::from_raw(id.0))
                            .is_some_and(|u| u.is_active() && u.health > 0.)
                    })
                    .count();
                let (count, value) = self
                    .losses
                    .get(&(side as u8, Some(platoon)))
                    .copied()
                    .unwrap_or_default();
                let actor_completed = status == MissionStatus::Completed;
                success &= objective;
                completed &= actor_completed;
                platoons.push(PlatoonOutcome {
                    side: side as u8,
                    platoon,
                    mission,
                    success: objective,
                    objective_success_tick: first.or_else(|| objective.then_some(w.tick)),
                    actor_completed,
                    actor_status: status,
                    actor_reason: reason,
                    surviving_units: survivors,
                    losses: count,
                    lost_resources: value,
                });
            }
            teams.push(TeamOutcome {
                side: side as u8,
                success,
                actor_completed: completed,
                surviving_units: crate::evaluation::combat_count(w, side as u8),
                losses: losses.count(side as u8),
                reserve_losses: self.losses.get(&(side as u8, None)).map_or(0, |v| v.0),
                economy: EconomyOutcome::from(&w.teams[side]),
                combat_value: CombatValueOutcome {
                    initial: initial[side],
                    lost: losses.resources(side as u8),
                    surviving: crate::evaluation::combat_resources(w, side as u8),
                    minimum_initial_unit_value: minimum[side],
                },
                reserve_delivery: team.reserve_delivery_report().cloned(),
            });
        }
        Ok((platoons, teams))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ach_core::team::*;
    #[test]
    fn destruction_is_charged_once_to_assignment_during_reset_or_reserve() {
        for transfer in [false, true] {
            let mut w = fixtures::test_world();
            let mut spawn = |side, name, x, z| {
                let d = w.catalog.id(name).unwrap();
                w.spawn_active(
                    side,
                    d,
                    minibar::Vec2::new(x, z),
                    minibar::BuildFacing::East,
                )
                .unwrap()
            };
            let a = spawn(0, "fixture-ranger", 300., 100.);
            let b = spawn(0, "fixture-ranger", 200., 400.);
            let reserve = spawn(0, "fixture-ranger", 200., 250.);
            let home = spawn(0, "fixture-factory", 150., 400.);
            let foe = spawn(1, "fixture-factory", 800., 100.);
            let region = Region {
                center: Point2::new(512., 256.),
                radius: 700.,
            };
            let settings = |mission, target| BotConfig {
                mission,
                target: Some(UnitId(target)),
                region,
                deadline: Tick(240),
                expires: Tick(270),
                budget: ResourceAmount::default(),
                ..Default::default()
            };
            let config = TeamConfig {
                schema_version: 1,
                platoons: vec![
                    PlatoonSpec {
                        id: PlatoonId(1),
                        settings: settings(MissionKind::Raid, foe.to_raw()),
                        members: vec![UnitId(a.to_raw())],
                        priority: 1,
                        objective_region: Region {
                            center: Point2::new(800., 100.),
                            radius: 50.,
                        },
                        assembly_region: Region {
                            center: Point2::new(550., 100.),
                            radius: 60.,
                        },
                        desired_combat_value: 100.,
                    },
                    PlatoonSpec {
                        id: PlatoonId(2),
                        settings: settings(MissionKind::Defend, home.to_raw()),
                        members: vec![UnitId(b.to_raw())],
                        priority: 2,
                        objective_region: Region {
                            center: Point2::new(150., 400.),
                            radius: 50.,
                        },
                        assembly_region: Region {
                            center: Point2::new(200., 400.),
                            radius: 60.,
                        },
                        desired_combat_value: 100.,
                    },
                ],
                reserve: vec![UnitId(reserve.to_raw())],
                reserve_region: Region {
                    center: Point2::new(200., 250.),
                    radius: 60.,
                },
                allocation: AllocationPolicy::Fixed,
                operations_interval: 30,
                budget: ResourceAmount::default(),
            };
            let mut host = crate::team_host::MiniBarTeamStrategy::new(config).unwrap();
            let snapshot = actor_snapshot(&w, 0).unwrap();
            host.bot
                .step(&snapshot, &AdapterFeedback::default())
                .unwrap();
            if transfer {
                host.bot
                    .transfer_reserve(UnitId(reserve.to_raw()), PlatoonId(2), Tick(0))
                    .unwrap();
            }
            let controllers = vec![StrategyController::new(
                0,
                minibar::StrategyCadence::EVERY_TICK,
                EpisodeHost::Team(host),
            )];
            let mut eval = TeamEvaluation::default();
            let mut ledger = LossLedger::default();
            eval.before_step(&w, &controllers);
            ledger.before_step(&w);
            assert!(w.destroy_entity(reserve));
            ledger.after_step(&w);
            eval.after_step(&w, &controllers, &ledger);
            eval.after_step(&w, &controllers, &ledger);
            let key = (0, if transfer { Some(PlatoonId(2)) } else { None });
            assert_eq!(eval.losses[&key].0, 1);
            assert_eq!(
                eval.losses.values().map(|v| v.0).sum::<usize>(),
                ledger.count(0)
            );
            assert_eq!(eval.losses[&key].1, ledger.resources(0));
        }
    }
}
